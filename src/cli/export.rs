//! cli/export.rs (v4.1)
//!
//! `usagi export`: builds the bundle, resolves a runtime template (cache,
//! `--template-path`, `--template-url`, or the host binary), fuses or stages,
//! and zips the result.
//!
//! Invariants:
//! - `--target all` logs per-target failures and keeps going; it only errors
//!   when every target failed. The portable `.usagi` bundle needs no template.
//! - Windows exports patch the PE subsystem from console (3) to GUI (2) after
//!   fusing, so shipped games don't pop a console. The CLI binary itself stays
//!   console-subsystem.
//! - macOS stages `<display>.app/Contents/MacOS/<slug>`; `bundle_id` is the
//!   same string save data namespaces on.
//! - Zip entries preserve the unix exec bit and the source mtime.
//! - Web canvas dims mirror the native scale rule: 2x at or below twice the
//!   default resolution, 1x above.
//! - `game_id` keys off the path hint, not the display name, so renaming a
//!   game doesn't migrate its save data.
//! - luajit selects the runtime template; the web target ignores it.
//! - Host-fuse inherits this binary's backend, so a mismatched request is refused rather than mislabeled.
//!
//! Android (v4.2):
//!
//! Target selection
//! - `--target android` is explicit-only: it never joins `--target all`.
//!   Unlike every other target it has no downloadable runtime template — the
//!   runtime IS the engine checkout, cross-compiled to `libusagi.so` — so it
//!   requires `--engine-path <usagi-checkout>`.
//!
//! Toolchain preflight (runs before any build step)
//! - Verifies the rustup targets (aarch64-linux-android,
//!   armv7-linux-androideabi, x86_64-linux-android), the SDK platform
//!   (`platforms;android-34`), and the NDK. A missing piece is reported by
//!   name together with the exact install command (`rustup target add ...`,
//!   `sdkmanager "platforms;android-34"`, NDK via Android Studio or
//!   sdkmanager) instead of letting cargo fail deep inside a build script.
//!
//! Cross-compilation (all three ABIs, every export)
//! - arm64-v8a for modern devices, armeabi-v7a for 32-bit phones (incl. Go
//!   editions), x86_64 for emulators. An APK installs on a device only if it
//!   carries a lib dir matching one of that device's ABIs, so shipping a
//!   subset is not an option — all three are built and packed, one
//!   `lib/<abi>/libusagi.so` per ABI.
//! - The cdylib is linked with `-Wl,-z,max-page-size=16384` via RUSTFLAGS.
//!   Android 15+ devices may run 16 KB-page kernels, which require 16 KB
//!   alignment on every ELF LOAD segment; lld's aarch64 default is 4 KB.
//!   The flag rides RUSTFLAGS because rustc drives the cdylib's final link —
//!   by then raylib/lua are static archives, so no C-side flag can reach it.
//!
//! Dependency packing (per ABI)
//! - Every non-system `NEEDED` entry on the built `libusagi.so` is copied out
//!   of the NDK sysroot and packed into `lib/<abi>/`. In practice that means
//!   `libc++_shared.so`, which some rustc/NDK combinations link dynamically.
//!   A `NEEDED` the APK doesn't carry is a load-time crash. The scanner reads
//!   ELF64 (aarch64, x86_64) and ELF32 arm (v7a).
//!
//! APK assembly (in-process, no external build tools)
//! - Assembled by the `apk` crate — the same machinery cargo-apk uses. No
//!   aapt2 / apksigner / gradle.
//! - Binary `AndroidManifest.xml` compiled against the framework resource
//!   table from the SDK's `android.jar`.
//! - `libusagi.so` under `lib/<abi>/` for each of the three ABIs.
//! - The fused bundle as `assets/game.usagi`.
//!
//! Signing
//! - APK Signature Scheme v2 with the crate's bundled debug key, so
//!   `adb install -r` works out of the box and successive exports replace
//!   each other.
//!
//! SDK levels (both are first-ship choices, not architecture)
//! - minSdk 28: bionic binds eagerly at dlopen, so a cdylib referencing a
//!   bionic symbol newer than the device's API level dies with
//!   `UnsatisfiedLinkError` before any engine code runs; the Rust std
//!   references `getrandom` (API 28) on every android target, so minSdk 24
//!   would have promised Android 7–8.x a runtime that could never load.
//! - targetSdk 29: the icon-less manifest ships no `resources.arsc`, and
//!   API 30+ requires one.
//!
//! Runtime behavior
//! - The NativeActivity reads `game.usagi` from APK assets and
//!   `internalDataPath` for saves (see `core/platform/android.rs`); nothing
//!   here ships source files or a CLI into the APK.

use crate::bundle::Bundle;
use crate::cli;
use crate::game_id;
use crate::macos_app;
use crate::templates;
use crate::{Error, Result};
use clap::ValueEnum;
use std::path::{Path, PathBuf};

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum ExportTarget {
    /// All platform zips plus the portable `.usagi` bundle.
    All,
    /// Portable `.usagi` bundle file (run with `usagi run`).
    Bundle,
    /// Linux x86_64 fused exe, packaged as `<name>-linux.zip`.
    Linux,
    /// Linux aarch64 (ARM64) fused exe: Raspberry Pi, ARM SBCs/handhelds, ARM VMs.
    #[value(name = "linux-aarch64")]
    LinuxAarch64,
    /// macOS aarch64 fused exe, packaged as `<name>-macos.zip`.
    Macos,
    /// Windows x86_64 fused exe, packaged as `<name>-windows.zip`.
    Windows,
    /// Web export: index.html + usagi.{js,wasm} + game.usagi.
    Web,
    /// Android APK (`<name>-android.apk`): NativeActivity + `libusagi.so`
    /// (arm64-v8a, armeabi-v7a, x86_64) + the game bundle as an APK asset.
    /// Builds the runtime
    /// from an engine source checkout (`--engine-path`) with the Android
    /// NDK; signs with a bundled debug key. Never part of `--target all`.
    Android,
    /// Fuse against the running binary regardless of host platform, for devs
    /// outside the published-template set. Named `<name>-<os>-<arch>.zip`.
    Host,
}

/// CLI-level export knobs. Bundled so `run` stays under clippy's arity
/// threshold as the flag set grows.
pub struct Flags<'a> {
    pub template_path: Option<&'a str>,
    pub template_url: Option<&'a str>,
    pub no_cache: bool,
    pub web_shell: Option<&'a str>,
    /// Select the LuaJIT runtime template. Ignored for the web target.
    /// For the android target it selects the engine's Lua backend feature.
    pub luajit: bool,
    /// Engine source checkout used to cross-compile the Android runtime.
    /// Required by `--target android`; rejected everywhere else, where the
    /// runtime comes from a template instead.
    pub engine_path: Option<&'a str>,
}

/// Top-level entry from `Command::Export`. Validates flag combinations, builds
/// the bundle, then dispatches to the target-specific path.
pub fn run(
    path_arg: &str,
    output: Option<&str>,
    target: ExportTarget,
    flags: Flags<'_>,
) -> Result<()> {
    let script_path = PathBuf::from(cli::resolve_script_path(path_arg)?);
    // Canonicalize so `usagi export .` from inside the project dir gives
    // the dir's name, not "main" (project_name keys off the script's
    // parent, and "." has no file_name).
    let script_path = script_path.canonicalize().unwrap_or(script_path);
    let bundle = Bundle::from_project(&script_path).map_err(|e| {
        Error::Cli(format!(
            "building bundle from {}: {e}",
            script_path.display()
        ))
    })?;
    let path_hint = path_name_hint(&script_path).to_owned();
    let template_target = template_target_for(target);
    if template_target.is_none() && (flags.template_path.is_some() || flags.template_url.is_some())
    {
        return Err(Error::Cli(
            "--template-path / --template-url only apply to \
             --target {linux,macos,windows,web}"
                .into(),
        ));
    }
    if flags.web_shell.is_some() && !target_produces_web(target) {
        return Err(Error::Cli(
            "--web-shell only applies to --target {web,all}".into(),
        ));
    }
    if target == ExportTarget::Android && flags.engine_path.is_none() {
        return Err(Error::Cli(
            "--target android builds the runtime from the engine source: \
             pass --engine-path <usagi-checkout>"
                .into(),
        ));
    }
    if target != ExportTarget::Android && flags.engine_path.is_some() {
        return Err(Error::Cli(
            "--engine-path only applies to --target android".into(),
        ));
    }
    if flags.luajit && target_produces_web(target) {
        crate::msg::warn!(
            "--luajit ignored for the web target: the wasm runtime ships one Lua backend"
        );
    }
    if flags.luajit && (flags.template_path.is_some() || flags.template_url.is_some()) {
        crate::msg::warn!(
            "--luajit ignored: an explicit template supplies the runtime, so its backend is whatever you built"
        );
    }
    let web_shell_override = resolve_web_shell_override(&script_path, flags.web_shell)?;
    // Read the project config once for the whole export (game_id, icon,
    // name, and any future bundle metadata all consume this struct).
    // Failures fall back to defaults so a broken project file doesn't
    // fail the export.
    let project_config = crate::config::Config::read_for_export(&script_path);
    let project_name =
        crate::project_name::ProjectName::resolve(project_config.name.as_deref(), Some(&path_hint));
    // GameId keys off the path hint (or the configured game_id), not the
    // display name, so renaming the game doesn't migrate save data.
    let bundle_id = game_id::resolve_for_export(&project_config, &path_hint, &bundle);
    // Slice the configured sprite tile (or use the embedded default) and
    // pack it as a multi-resolution ICNS for the macOS bundle. Errors are
    // logged and the export continues without an icon.
    let app_icns: Option<Vec<u8>> =
        match crate::icon::resolve_icns_for_export(&project_config, &script_path) {
            Ok(bytes) => Some(bytes),
            Err(e) => {
                crate::msg::warn!("icon: {e}; macOS bundle will ship without an icon");
                None
            }
        };
    let opts = Opts {
        template_path: flags.template_path,
        template_url: flags.template_url,
        no_cache: flags.no_cache,
        web_shell_override: web_shell_override.as_deref(),
        // CFBundleIdentifier and platform package identifiers want a
        // plain string; we hand the inner str off here rather than
        // pass `GameId` through every export-target helper.
        bundle_id: bundle_id.as_str(),
        icns_bytes: app_icns.as_deref(),
        resolution: project_config.resolution,
        luajit: flags.luajit,
    };
    let out_path = output
        .map(PathBuf::from)
        .unwrap_or_else(|| default_output_path(&project_name, target));
    match target {
        ExportTarget::All => export_all(&bundle, &project_name, &out_path, &opts),
        ExportTarget::Bundle => write_bundle(&bundle, &out_path),
        ExportTarget::Linux
        | ExportTarget::LinuxAarch64
        | ExportTarget::Macos
        | ExportTarget::Windows
        | ExportTarget::Web => {
            let target_kind = template_target.expect("validated above");
            export_one_target(&bundle, &project_name, target_kind, &opts, &out_path)
        }
        ExportTarget::Host => {
            let want = if flags.luajit { "luajit" } else { "lua55" };
            let have = crate::core::lua::backend_name();
            if want != have {
                return Err(Error::Cli(format!(
                    "--target host fuses the running binary ({have}), but this export requests {want}. \
                     Run it from a {want} build of usagi, or drop --luajit."
                )));
            }
            export_from_host_exe(
                &bundle,
                &project_name,
                host_packaging_target(),
                &opts,
                &out_path,
            )
        }
        ExportTarget::Android => export_android(
            &bundle,
            &project_name,
            flags.engine_path.expect("validated above"),
            flags.luajit,
            &out_path,
        ),
    }
}

/// Inputs flowing from the CLI into per-target export steps, grouped so call
/// sites stay readable as the option set grows.
struct Opts<'a> {
    template_path: Option<&'a str>,
    template_url: Option<&'a str>,
    no_cache: bool,
    web_shell_override: Option<&'a Path>,
    /// Pre-resolved id, the same string the save layer keys off, so save data
    /// and CFBundleIdentifier stay aligned.
    bundle_id: &'a str,
    /// Pre-encoded ICNS for the macOS bundle. `None` ships without an icon;
    /// other targets ignore it.
    icns_bytes: Option<&'a [u8]>,
    /// Game render dimensions. Only the web export reads this, to template the
    /// canvas backing-store; native runtimes resolve it at boot.
    resolution: crate::config::Resolution,
    /// Requested Lua backend for the runtime template. Forced off for wasm.
    luajit: bool,
}

/// Builds every cross-platform zip plus the portable `.usagi` bundle. The host
/// target fuses against the running binary (offline); the others come from the
/// cache, downloading on first use.
///
/// Per-target failures are logged and the loop keeps going: a dev checkout
/// exporting an unpublished version 404s on the network templates, but the
/// host-fuse zip and the bundle should still land. Only fails if all failed.
fn export_all(
    bundle: &Bundle,
    project_name: &crate::project_name::ProjectName,
    out_dir: &Path,
    opts: &Opts,
) -> Result<()> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| Error::Cli(format!("creating export dir {}: {e}", out_dir.display())))?;
    // --target all walks every platform via the cache; per-target archive
    // overrides don't apply.
    let inner = Opts {
        template_path: None,
        template_url: None,
        no_cache: opts.no_cache,
        web_shell_override: opts.web_shell_override,
        bundle_id: opts.bundle_id,
        icns_bytes: opts.icns_bytes,
        resolution: opts.resolution,
        luajit: opts.luajit,
    };
    let slug = project_name.slug();
    let mut succeeded = 0;
    let mut last_err: Option<Error> = None;
    for target in templates::Target::ALL {
        let zip = out_dir.join(format!("{slug}-{}.zip", target.as_str()));
        match export_one_target(bundle, project_name, target, &inner, &zip) {
            Ok(()) => succeeded += 1,
            Err(e) => {
                crate::msg::warn!("skipping {target:?}: {e}");
                last_err = Some(e);
            }
        }
    }
    // On hosts with no published template (FreeBSD, or any OS/arch pair
    // `Target::host()` doesn't cover), also fuse a host-only zip so the dev
    // gets a runnable export for their own machine without knowing about
    // `--target host`. macOS Intel and aarch64 Linux are *not* in this set:
    // the macOS release is universal and linux-aarch64 is published.
    if templates::Target::host().is_none() {
        if opts.luajit == host_is_luajit() {
            let zip = out_dir.join(format!("{slug}-{}.zip", host_platform_string()));
            match export_from_host_exe(bundle, project_name, host_packaging_target(), &inner, &zip)
            {
                Ok(()) => succeeded += 1,
                Err(e) => {
                    crate::msg::warn!("skipping host: {e}");
                    last_err = Some(e);
                }
            }
        } else {
            crate::msg::warn!(
                "skipping host zip: this binary is {}, the export requests {}",
                crate::core::lua::backend_name(),
                if opts.luajit { "luajit" } else { "lua55" },
            );
        }
    }
    // The portable bundle never depends on a runtime template, so it stands
    // on its own as a successful artifact.
    write_bundle(bundle, &out_dir.join(format!("{slug}.usagi")))?;
    if succeeded == 0
        && let Some(e) = last_err
    {
        return Err(e);
    }
    crate::msg::info!("export ready at {}/", out_dir.display());
    Ok(())
}

/// Resolves a runtime for `target` from one of: explicit `--template-path`
/// archive, explicit `--template-url` download, the running binary (when
/// `target` matches the host, no network), or the shared cache.
fn export_one_target(
    bundle: &Bundle,
    project_name: &crate::project_name::ProjectName,
    target: templates::Target,
    opts: &Opts,
    out_path: &Path,
) -> Result<()> {
    // The wasm runtime ships one backend; --luajit is a no-op there.
    let luajit = opts.luajit && target != templates::Target::Wasm;
    if let Some(p) = opts.template_path {
        let path = Path::new(p);
        // A directory is treated as a pre-extracted template; a file goes
        // through extract first. This is what makes local web iteration
        // ergonomic (`--template-path target/wasm32-.../release`).
        if path.is_dir() {
            return export_from_runtime_dir(bundle, project_name, path, target, opts, out_path);
        }
        return export_from_archive(bundle, project_name, path, target, opts, out_path);
    }
    if let Some(url) = opts.template_url {
        let dl = tempfile::tempdir()
            .map_err(|e| Error::Cli(format!("creating download tmpdir: {e}")))?;
        let archive = dl.path().join(archive_name_from_url(url));
        crate::msg::info!("downloading {url}");
        templates::download_with_verify(url, &archive)?;
        return export_from_archive(bundle, project_name, &archive, target, opts, out_path);
    }
    if templates::Target::host() == Some(target) && luajit == host_is_luajit() {
        return export_from_host_exe(bundle, project_name, target, opts, out_path);
    }
    let cache_root = templates::cache_dir()?;
    let base = templates::template_base();
    let runtime_dir = templates::ensure_cached(
        &cache_root,
        &base,
        crate::core::version::VERSION,
        target,
        opts.no_cache,
        luajit,
    )?;
    export_from_runtime_dir(bundle, project_name, &runtime_dir, target, opts, out_path)
}

/// Fuses against the currently-running binary: no network, no cache lookup.
fn export_from_host_exe(
    bundle: &Bundle,
    project_name: &crate::project_name::ProjectName,
    target: templates::Target,
    opts: &Opts,
    out_path: &Path,
) -> Result<()> {
    let current_exe =
        std::env::current_exe().map_err(|e| Error::Cli(format!("locating current exe: {e}")))?;
    let stage =
        tempfile::tempdir().map_err(|e| Error::Cli(format!("creating zip stage dir: {e}")))?;
    let staged_exe = staged_binary_path(
        stage.path(),
        project_name,
        target,
        opts.bundle_id,
        opts.icns_bytes,
    )?;
    fuse_exe(bundle, &current_exe, &staged_exe, target)?;
    ensure_parent(out_path)?;
    zip_dir(stage.path(), out_path)?;
    crate::msg::info!(
        "wrote {} (target: {target:?}, host fuse, {} game file(s), {} bundle bytes)",
        out_path.display(),
        bundle.file_count(),
        bundle.total_bytes(),
    );
    Ok(())
}

/// Extracts `archive` to a tempdir, then delegates to `export_from_runtime_dir`.
fn export_from_archive(
    bundle: &Bundle,
    project_name: &crate::project_name::ProjectName,
    archive: &Path,
    target: templates::Target,
    opts: &Opts,
    out_path: &Path,
) -> Result<()> {
    if !archive.is_file() {
        return Err(Error::Cli(format!(
            "template archive not found: {}",
            archive.display()
        )));
    }
    let scratch = tempfile::tempdir()
        .map_err(|e| Error::Cli(format!("creating template scratch dir: {e}")))?;
    let extract_dir = scratch.path().join("extracted");
    templates::extract(archive, &extract_dir)?;
    export_from_runtime_dir(bundle, project_name, &extract_dir, target, opts, out_path)
}

/// Fuses a bundle onto the runtime in `runtime_dir` (a tempdir from
/// `--template-path`/`url`, or the shared cache) and zips the result.
/// `web_shell_override` only applies to the web target.
fn export_from_runtime_dir(
    bundle: &Bundle,
    project_name: &crate::project_name::ProjectName,
    runtime_dir: &Path,
    target: templates::Target,
    opts: &Opts,
    out_path: &Path,
) -> Result<()> {
    let runtime = templates::locate(runtime_dir, target)?;
    let stage =
        tempfile::tempdir().map_err(|e| Error::Cli(format!("creating zip stage dir: {e}")))?;
    match runtime {
        templates::Runtime::Native { exe } => {
            let staged_exe = staged_binary_path(
                stage.path(),
                project_name,
                target,
                opts.bundle_id,
                opts.icns_bytes,
            )?;
            fuse_exe(bundle, &exe, &staged_exe, target)?;
        }
        templates::Runtime::Web { js, wasm, html } => {
            let html_src = opts.web_shell_override.unwrap_or(&html);
            stage_web_shell(
                html_src,
                &stage.path().join("index.html"),
                opts.resolution,
                project_name.display(),
            )?;
            stage_file(&js, &stage.path().join("usagi.js"))?;
            stage_file(&wasm, &stage.path().join("usagi.wasm"))?;
            bundle
                .write_to_path(&stage.path().join("game.usagi"))
                .map_err(|e| Error::Cli(format!("staging game.usagi: {e}")))?;
        }
    }
    ensure_parent(out_path)?;
    zip_dir(stage.path(), out_path)?;
    crate::msg::info!(
        "wrote {} (target: {target:?}, {} game file(s), {} bundle bytes)",
        out_path.display(),
        bundle.file_count(),
        bundle.total_bytes(),
    );
    Ok(())
}

fn fuse_exe(
    bundle: &Bundle,
    base_exe: &Path,
    out_path: &Path,
    target: templates::Target,
) -> Result<()> {
    bundle
        .fuse(base_exe, out_path)
        .map_err(|e| Error::Cli(format!("fusing bundle onto {}: {e}", base_exe.display())))?;
    if target == templates::Target::Windows {
        // The shipped CLI runtime is console-subsystem so `usagi run`
        // / `usagi dev` and friends print to the terminal. Exported
        // games shouldn't pop up a black console window, so flip the
        // PE subsystem byte from CONSOLE (3) to WINDOWS_GUI (2)
        // here, after the bundle has been fused.
        patch_windows_subsystem_to_gui(out_path)?;
    }
    crate::msg::info!(
        "fused {} ({} file(s), {} bytes bundled)",
        out_path.display(),
        bundle.file_count(),
        bundle.total_bytes(),
    );
    Ok(())
}

/// Rewrites the PE optional header's `Subsystem` field from CUI (3, console)
/// to GUI (2, windowed), so exported games don't pop a console while the
/// engine's CLI binary stays console-subsystem at the source level.
///
/// Layout per the Microsoft PE spec: `e_lfanew` at DOS offset 0x3C points at
/// the PE signature; after the 4-byte signature and the 20-byte COFF File
/// Header comes the Optional Header, whose Subsystem field sits at 0x44 for
/// both PE32 and PE32+.
fn patch_windows_subsystem_to_gui(path: &Path) -> Result<()> {
    let mut bytes = std::fs::read(path)
        .map_err(|e| Error::Cli(format!("reading {} for PE patch: {e}", path.display())))?;
    if bytes.len() < 0x40 || &bytes[0..2] != b"MZ" {
        return Err(Error::Cli(format!(
            "{} is not a PE file (missing MZ header)",
            path.display()
        )));
    }
    let pe_offset = u32::from_le_bytes(
        bytes[0x3C..0x40]
            .try_into()
            .expect("4-byte slice at 0x3C is always convertible"),
    ) as usize;
    if bytes.len() < pe_offset + 4 || &bytes[pe_offset..pe_offset + 4] != b"PE\0\0" {
        return Err(Error::Cli(format!(
            "{} missing PE signature at offset {pe_offset:#x}",
            path.display()
        )));
    }
    let subsystem_offset = pe_offset + 4 + 20 + 0x44;
    if bytes.len() < subsystem_offset + 2 {
        return Err(Error::Cli(format!(
            "{} truncated before PE Optional Header subsystem field",
            path.display()
        )));
    }
    bytes[subsystem_offset] = 0x02;
    bytes[subsystem_offset + 1] = 0x00;
    std::fs::write(path, &bytes)
        .map_err(|e| Error::Cli(format!("writing {} after PE patch: {e}", path.display())))?;
    Ok(())
}

fn write_bundle(bundle: &Bundle, out_path: &Path) -> Result<()> {
    bundle
        .write_to_path(out_path)
        .map_err(|e| Error::Cli(format!("writing bundle to {}: {e}", out_path.display())))?;
    crate::msg::info!(
        "wrote {} ({} file(s), {} bytes)",
        out_path.display(),
        bundle.file_count(),
        bundle.total_bytes(),
    );
    Ok(())
}

fn stage_file(src: &Path, dst: &Path) -> Result<()> {
    std::fs::copy(src, dst).map_err(|e| {
        Error::Cli(format!(
            "staging {}: {e}",
            dst.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("<unknown>")
        ))
    })?;
    Ok(())
}

/// Substitutes the canvas backing-store dims and the `<title>` in the web
/// shell. The bundled shell's aspect-ratio CSS reads the canvas attrs at load
/// time, so replacing `width="640" height="360"` (the default's 2x store) is
/// enough to specialize layout. Custom shells without those attrs pass
/// through unchanged; users running their own HTML own their markup.
fn stage_web_shell(
    src: &Path,
    dst: &Path,
    res: crate::config::Resolution,
    display_name: &str,
) -> Result<()> {
    let html = std::fs::read_to_string(src)
        .map_err(|e| Error::Cli(format!("reading {}: {e}", src.display())))?;
    let (cw, ch) = web_canvas_dims(res);
    let mut rendered = html.replace(
        r#"width="640" height="360""#,
        &format!(r#"width="{cw}" height="{ch}""#),
    );
    rendered = rendered.replace(
        "<title>Usagi</title>",
        &format!("<title>{display_name}</title>"),
    );
    std::fs::write(dst, rendered)
        .map_err(|e| Error::Cli(format!("writing {}: {e}", dst.display())))?;
    Ok(())
}

/// Canvas backing-store dims, mirroring the native window-scale rule: 2x for
/// default-and-smaller games, 1x above so the shell doesn't push past
/// reasonable embed sizes.
fn web_canvas_dims(res: crate::config::Resolution) -> (i32, i32) {
    let scale = if res.w.max(res.h) > crate::config::Resolution::DEFAULT.w * 2.0 {
        1.0
    } else {
        2.0
    };
    ((res.w * scale) as i32, (res.h * scale) as i32)
}

fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| Error::Cli(format!("creating output dir {}: {e}", parent.display())))?;
    }
    Ok(())
}

fn target_produces_web(target: ExportTarget) -> bool {
    matches!(target, ExportTarget::All | ExportTarget::Web)
}

/// Maps the CLI target enum to the template-module enum. `None` for targets
/// that don't use templates (`all`, `bundle`).
fn template_target_for(target: ExportTarget) -> Option<templates::Target> {
    match target {
        ExportTarget::Linux => Some(templates::Target::Linux),
        ExportTarget::LinuxAarch64 => Some(templates::Target::LinuxAarch64),
        ExportTarget::Macos => Some(templates::Target::Macos),
        ExportTarget::Windows => Some(templates::Target::Windows),
        ExportTarget::Web => Some(templates::Target::Wasm),
        // Android builds its runtime from source, not from a template.
        ExportTarget::Android => None,
        _ => None,
    }
}

/// Shell source precedence: `--web-shell`, then a sibling `shell.html` next to
/// the script, otherwise None (the template's default shell is used).
fn resolve_web_shell_override(script_path: &Path, flag: Option<&str>) -> Result<Option<PathBuf>> {
    if let Some(p) = flag {
        let path = PathBuf::from(p);
        if !path.is_file() {
            return Err(Error::Cli(format!(
                "--web-shell file not found: {}",
                path.display()
            )));
        }
        return Ok(Some(path));
    }
    let auto = script_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("shell.html");
    Ok(auto.is_file().then_some(auto))
}

/// Path-derived name hint: parent directory when the script is `main.lua`
/// (`examples/spr/main.lua` -> `spr`), file stem otherwise. Feeds both
/// `ProjectName` and `GameId` resolution.
fn path_name_hint(script_path: &Path) -> &str {
    let stem = script_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("game");
    if stem == "main" {
        script_path
            .parent()
            .and_then(|parent| parent.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or(stem)
    } else {
        stem
    }
}

fn default_output_path(
    project_name: &crate::project_name::ProjectName,
    target: ExportTarget,
) -> PathBuf {
    let slug = project_name.slug();
    match target {
        // Project-agnostic so one gitignore entry covers any game.
        ExportTarget::All => PathBuf::from("export"),
        ExportTarget::Bundle => PathBuf::from(format!("{slug}.usagi")),
        ExportTarget::Linux => PathBuf::from(format!("{slug}-linux.zip")),
        ExportTarget::LinuxAarch64 => PathBuf::from(format!("{slug}-linux-aarch64.zip")),
        ExportTarget::Macos => PathBuf::from(format!("{slug}-macos.zip")),
        ExportTarget::Windows => PathBuf::from(format!("{slug}-windows.zip")),
        ExportTarget::Web => PathBuf::from(format!("{slug}-web.zip")),
        ExportTarget::Android => PathBuf::from(format!("{slug}-android.apk")),
        ExportTarget::Host => PathBuf::from(format!("{slug}-{}.zip", host_platform_string())),
    }
}

fn host_platform_string() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// True when the running binary was compiled against LuaJIT. Host-fuse exports
/// inherit this binary's interpreter, so a mismatch must not ship mislabeled.
fn host_is_luajit() -> bool {
    crate::core::lua::backend_name() == "luajit"
}

fn host_packaging_target() -> templates::Target {
    if cfg!(target_os = "macos") {
        templates::Target::Macos
    } else if cfg!(target_os = "windows") {
        templates::Target::Windows
    } else {
        // Flat-binary-in-a-zip layout, also right for FreeBSD etc.
        templates::Target::Linux
    }
}

fn staged_exe_name(slug: &str, target: templates::Target) -> String {
    match target {
        templates::Target::Windows => format!("{slug}.exe"),
        _ => slug.to_owned(),
    }
}

/// Where the fused binary lands in `stage`. macOS gets the `.app` layout
/// (Info.plist + PkgInfo + optional icns written as side effects); other
/// native targets stay flat at the stage root.
fn staged_binary_path(
    stage: &Path,
    project_name: &crate::project_name::ProjectName,
    target: templates::Target,
    bundle_id: &str,
    icns_bytes: Option<&[u8]>,
) -> Result<PathBuf> {
    match target {
        templates::Target::Macos => macos_app::stage_app_layout(
            stage,
            project_name.display(),
            project_name.slug(),
            bundle_id,
            icns_bytes,
        ),
        _ => Ok(stage.join(staged_exe_name(project_name.slug(), target))),
    }
}

/// Local filename for a downloaded template, preserving the URL's extension so
/// `templates::extract` can dispatch by suffix.
fn archive_name_from_url(url: &str) -> String {
    let trimmed = url.split(['?', '#']).next().unwrap_or(url);
    let last = trimmed.rsplit('/').next().unwrap_or("");
    if last.ends_with(".tar.gz") || last.ends_with(".tgz") || last.ends_with(".zip") {
        last.to_owned()
    } else {
        "template.tar.gz".to_owned()
    }
}

/// Zips every file under `src_dir`, preserving the unix executable bit so a
/// fused binary stays runnable after unzip.
fn zip_dir(src_dir: &Path, out_zip: &Path) -> Result<()> {
    let f = std::fs::File::create(out_zip)
        .map_err(|e| Error::Cli(format!("creating {}: {e}", out_zip.display())))?;
    let mut w = zip::ZipWriter::new(f);
    walk_into_zip(src_dir, src_dir, &mut w)?;
    w.finish()
        .map_err(|e| Error::Cli(format!("finalizing {}: {e}", out_zip.display())))?;
    Ok(())
}

fn walk_into_zip(root: &Path, dir: &Path, w: &mut zip::ZipWriter<std::fs::File>) -> Result<()> {
    for entry in std::fs::read_dir(dir)
        .map_err(|e| Error::Cli(format!("read_dir {}: {e}", dir.display())))?
    {
        let entry = entry.map_err(|e| Error::Cli(format!("read_dir entry: {e}")))?;
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .map_err(|e| Error::Cli(format!("strip_prefix: {e}")))?
            .to_string_lossy()
            .replace('\\', "/");
        if path.is_dir() {
            walk_into_zip(root, &path, w)?;
        } else {
            let mode = exec_mode_of(&path);
            let mut opts: zip::write::SimpleFileOptions =
                zip::write::SimpleFileOptions::default().unix_permissions(mode);
            if let Some(dt) = entry_modified_time(&path) {
                opts = opts.last_modified_time(dt);
            }
            w.start_file(&rel, opts)
                .map_err(|e| Error::Cli(format!("zip start_file {rel}: {e}")))?;
            let mut f = std::fs::File::open(&path)
                .map_err(|e| Error::Cli(format!("open {}: {e}", path.display())))?;
            std::io::copy(&mut f, w).map_err(|e| Error::Cli(format!("zip copy {rel}: {e}")))?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn exec_mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|m| m.permissions().mode() & 0o7777)
        .unwrap_or(0o644)
}

#[cfg(not(unix))]
fn exec_mode_of(_path: &Path) -> u32 {
    0o644
}

/// Source mtime as a zip timestamp. Without this, entries default to the DOS
/// epoch (1980-01-01). Best-effort: any failure falls through to that default.
fn entry_modified_time(path: &Path) -> Option<zip::DateTime> {
    let mtime = std::fs::metadata(path).ok()?.modified().ok()?;
    let odt = time::OffsetDateTime::from(mtime);
    let pdt = time::PrimitiveDateTime::new(odt.date(), odt.time());
    zip::DateTime::try_from(pdt).ok()
}

// ==================== Android (NativeActivity) ====================
//
// `--target android` cross-compiles the engine checkout into `libusagi.so`
// and assembles a NativeActivity APK around it, entirely in-process: the
// `apk` crate compiles the binary manifest against the framework resource
// table from the SDK's `android.jar` and writes the v2 signature block with
// its bundled debug key. No aapt2, no apksigner, no gradle.

/// minSdk / the NDK API level the runtime is compiled against.
///
/// Floor is 28 (Android 9.0), v4.2. The engine's Rust std references
/// bionic symbols that only exist from API 28 (notably `getrandom`, used
/// for hashmap seeding), and bionic resolves symbols eagerly at dlopen —
/// so a cdylib built against API 24 cannot load on anything older than
/// 28 no matter what the manifest promised. Keeping minSdk honest also
/// matches the v2-only signature's practical floor. The NDK clang wrapper
/// (`aarch64-linux-android28-clang`) keys off the same number.
const ANDROID_API_LEVEL: u32 = 28;

/// targetSdk. Ceiling 29 for the icon-less first ship: API 30+ devices
/// reject APKs without `resources.arsc`, which only the icon path of the
/// `apk` crate writes. Raising this later means shipping an icon.
const ANDROID_TARGET_SDK: u32 = 29;

/// The ABIs one Android export ships (v4.2: was arm64-v8a only).
///
/// An APK installs on a device only if `lib/<abi>/` matches one of the
/// device's ABIs — an arm64-only APK is refused on 32-bit phones with
/// "app isn't compatible with your phone" (the Android 13 Go report),
/// which is why armeabi-v7a is in the loop. x86_64 costs one build and
/// covers emulators/desktop containers.
struct AndroidAbi {
    /// APK lib dir + `apk` crate target.
    target: apk::Target,
    /// Rust target triple (`rustup target add ...`).
    rust_triple: &'static str,
    /// NDK clang wrapper prefix. The v7a wrapper carries the `a` that the
    /// Rust triple drops: `armv7a-linux-androideabi28-clang`.
    clang_triple: &'static str,
    /// Sysroot lib subdir for support libs (`libc++_shared.so`), which is
    /// also not the Rust triple for v7a: `arm-linux-androideabi`.
    sysroot_triple: &'static str,
}

const ANDROID_ABIS: [AndroidAbi; 3] = [
    AndroidAbi {
        target: apk::Target::Arm64V8a,
        rust_triple: "aarch64-linux-android",
        clang_triple: "aarch64-linux-android",
        sysroot_triple: "aarch64-linux-android",
    },
    AndroidAbi {
        target: apk::Target::ArmV7a,
        rust_triple: "armv7-linux-androideabi",
        clang_triple: "armv7a-linux-androideabi",
        sysroot_triple: "arm-linux-androideabi",
    },
    AndroidAbi {
        target: apk::Target::X86_64,
        rust_triple: "x86_64-linux-android",
        clang_triple: "x86_64-linux-android",
        sysroot_triple: "x86_64-linux-android",
    },
];

/// The engine crate's cdylib name (`[lib] name = "usagi"`).
const ANDROID_LIB_NAME: &str = "libusagi.so";

/// The shared-library name NativeActivity loads via the
/// `android.app.lib_name` meta-data entry.
const ANDROID_ACTIVITY_LIB: &str = "usagi";

/// NDK lookup, mirroring `raylib-sys`'s build-script chain so both sides of
/// the build agree on one NDK: `ANDROID_NDK_HOME`, then `ANDROID_NDK_ROOT`,
/// then the newest `ndk/<version>` under `ANDROID_HOME` / `ANDROID_SDK_ROOT`
/// (plus the legacy `ndk-bundle`), else the Android Studio default location.
fn find_android_ndk() -> Result<PathBuf> {
    let probe = |p: &Path| {
        p.join("toolchains/llvm/prebuilt").is_dir()
            || p.join("build/cmake/android.toolchain.cmake").is_file()
    };
    for key in ["ANDROID_NDK_HOME", "ANDROID_NDK_ROOT"] {
        if let Ok(v) = std::env::var(key) {
            let p = PathBuf::from(&v);
            if probe(&p) {
                return Ok(p);
            }
            crate::msg::warn!("{key}={v} does not look like an NDK root; probing other locations");
        }
    }
    let sdk = std::env::var("ANDROID_HOME")
        .or_else(|_| std::env::var("ANDROID_SDK_ROOT"))
        .ok();
    let mut roots: Vec<PathBuf> = sdk.iter().map(PathBuf::from).collect();
    if let Some(home) = std::env::var("HOME").ok().map(PathBuf::from) {
        roots.push(home.join("Android/Sdk"));
        roots.push(home.join("Library/Android/sdk"));
    }
    for root in roots {
        for dir_key in ["ndk", "ndk-bundle"] {
            let base = root.join(dir_key);
            if dir_key == "ndk-bundle" && base.is_dir() && probe(&base) {
                return Ok(base);
            }
            let mut versions: Vec<(u32, PathBuf)> = Vec::new();
            if let Ok(rd) = std::fs::read_dir(&base) {
                for entry in rd.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let major = name
                        .split(['.', '-'])
                        .next()
                        .and_then(|s| s.parse::<u32>().ok());
                    if probe(&entry.path())
                        && let Some(v) = major
                    {
                        versions.push((v, entry.path()));
                    }
                }
            }
            if let Some((_, p)) = versions.into_iter().max_by_key(|(v, _)| *v) {
                return Ok(p);
            }
        }
    }
    Err(Error::Cli(
        "could not locate the Android NDK. Set ANDROID_NDK_HOME (or \
         ANDROID_NDK_ROOT) to your NDK install, or install it via \
         Android Studio / `sdkmanager \"ndk;27.0.12077973\"`."
            .into(),
    ))
}

/// Host tag under `<ndk>/toolchains/llvm/prebuilt/`.
fn android_host_tag() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows-x86_64"
    } else if cfg!(target_os = "macos") {
        "darwin-x86_64"
    } else {
        "linux-x86_64"
    }
}

/// SDK root discovery. Only two variables: cargo-ndk's docs and Android
/// Studio both set one of these.
fn find_android_sdk() -> Result<PathBuf> {
    for key in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(v) = std::env::var(key) {
            let p = PathBuf::from(v);
            if p.is_dir() {
                return Ok(p);
            }
        }
    }
    if let Some(home) = std::env::var("HOME").ok().map(PathBuf::from) {
        for p in [home.join("Android/Sdk"), home.join("Library/Android/sdk")] {
            if p.is_dir() {
                return Ok(p);
            }
        }
    }
    Err(Error::Cli(
        "could not locate the Android SDK. Set ANDROID_HOME to the SDK \
         install (it needs `platforms/android-<N>/android.jar`, installable \
         via `sdkmanager \"platforms;android-34\"`)."
            .into(),
    ))
}

/// The framework resource table the manifest compiler resolves `android:*`
/// attribute IDs against. Highest installed platform wins.
fn find_android_platform_jar(sdk: &Path) -> Result<PathBuf> {
    let platforms = sdk.join("platforms");
    let mut best: Option<(u32, PathBuf)> = None;
    if let Ok(rd) = std::fs::read_dir(&platforms) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(level) = name
                .strip_prefix("android-")
                .and_then(|s| s.parse::<u32>().ok())
            else {
                continue;
            };
            let jar = entry.path().join("android.jar");
            if jar.is_file() && best.as_ref().is_none_or(|(b, _)| level > *b) {
                best = Some((level, jar));
            }
        }
    }
    best.map(|(_, jar)| jar).ok_or_else(|| {
        Error::Cli(
            "no platforms/android-<N>/android.jar under the SDK. Install \
             one with `sdkmanager \"platforms;android-34\"` (any N >= 24 \
             works; the manifest only needs the framework attribute table)."
                .into(),
        )
    })
}

/// Fails fast when the Rust Android stdlibs are missing, instead of letting
/// cargo produce a linker-arch error mid-build. Skips when rustup itself is
/// absent (custom toolchain setups): cargo's own error carries the diagnosis.
fn ensure_rust_android_target() -> Result<()> {
    let has_rustup = std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|p| p.join("rustup").is_file()))
        .unwrap_or(false);
    let wanted: Vec<&str> = ANDROID_ABIS.iter().map(|a| a.rust_triple).collect();
    if !has_rustup {
        crate::msg::warn!(
            "rustup not found; assuming the {} stdlibs are installed",
            wanted.join(", ")
        );
        return Ok(());
    }
    let out = std::process::Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        .map_err(|e| Error::Cli(format!("running rustup: {e}")))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let installed: Vec<&str> = stdout.lines().map(str::trim).collect();
    let missing: Vec<&str> = wanted
        .iter()
        .filter(|t| !installed.contains(t))
        .copied()
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(Error::Cli(format!(
        "the Android stdlib{} {} not installed. Run:\n  \
         rustup target add {}",
        if missing.len() == 1 { "is" } else { "s are" },
        missing.join(", "),
        missing.join(" ")
    )))
}

/// Cross-compiles the engine checkout to `libusagi.so` for every ABI the
/// export ships (v4.2: arm64-v8a + armeabi-v7a + x86_64).
///
/// Drives `cargo build` directly with the NDK's API-level clang wrappers —
/// the same env cargo-ndk sets (linker, CC/CXX/AR/RANLIB), so the engine's
/// C dependencies (vendored Lua, raylib's C via raylib-sys) compile against
/// the NDK sysroot. No cargo-ndk install required. One cargo invocation per
/// ABI; cargo caches per triple, so only the first build of each pays the
/// full cost.
///
/// `--luajit` maps to `--no-default-features --features luajit`, mirroring
/// how template exports select a backend; the default build keeps the
/// checkout's own `lua55` default. Returns `(apk target, .so path)` pairs
/// in ABI order.
fn build_android_runtime(
    engine_dir: &Path,
    ndk: &Path,
    luajit: bool,
) -> Result<Vec<(apk::Target, PathBuf)>> {
    let bin = ndk
        .join("toolchains/llvm/prebuilt")
        .join(android_host_tag())
        .join("bin");
    if !bin.is_dir() {
        return Err(Error::Cli(format!(
            "NDK toolchain binaries missing at {}: not a complete NDK install",
            bin.display()
        )));
    }

    let mut built = Vec::new();
    for abi in &ANDROID_ABIS {
        let clang = bin.join(format!("{0}{ANDROID_API_LEVEL}-clang", abi.clang_triple));
        let clangxx = bin.join(format!("{0}{ANDROID_API_LEVEL}-clang++", abi.clang_triple));
        if !clang.is_file() {
            return Err(Error::Cli(format!(
                "NDK clang wrapper {} missing (NDK r19+ required: it ships \
                 per-API-level wrappers)",
                clang.display()
            )));
        }

        let mut cmd = std::process::Command::new("cargo");
        cmd.arg("build")
            .arg("--release")
            .arg("--lib")
            .arg("--target")
            .arg(abi.rust_triple)
            .arg("--manifest-path")
            .arg(engine_dir.join("Cargo.toml"));
        if luajit {
            cmd.arg("--no-default-features")
                .arg("--features")
                .arg("luajit");
        }
        // The env names cargo reads are derived from the Rust triple with
        // `-` -> `_`, uppercased (CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER).
        let target_env = abi.rust_triple.replace('-', "_").to_uppercase();
        let cc_env = abi.rust_triple.replace('-', "_");
        cmd.env("ANDROID_NDK_ROOT", ndk)
            .env(format!("CARGO_TARGET_{target_env}_LINKER"), &clang)
            .env(format!("CC_{cc_env}"), &clang)
            .env(format!("CXX_{cc_env}"), &clangxx)
            .env(format!("AR_{cc_env}"), bin.join("llvm-ar"))
            .env(format!("RANLIB_{cc_env}"), bin.join("llvm-ranlib"));
        // 16 KB page-size devices (see the v4.1 header note): the flag must
        // be on the cdylib's final link, which rustc drives, so it rides
        // RUSTFLAGS. Pre-existing RUSTFLAGS are appended, not discarded. The
        // target-scoped cargo-config variable is cleared because cargo
        // refuses to run when RUSTFLAGS and CARGO_TARGET_*_RUSTFLAGS are
        // both set.
        let mut rustflags = std::env::var("RUSTFLAGS").unwrap_or_default();
        if !rustflags.is_empty() {
            rustflags.push(' ');
        }
        rustflags.push_str("-C link-arg=-Wl,-z,max-page-size=16384");
        cmd.env("RUSTFLAGS", rustflags)
            .env_remove(format!("CARGO_TARGET_{target_env}_RUSTFLAGS"))
            .env_remove("CARGO_ENCODED_RUSTFLAGS");

        crate::msg::info!(
            "building android runtime ({}{}, API {ANDROID_API_LEVEL})...",
            abi.rust_triple,
            if luajit { ", luajit" } else { ", lua55" }
        );
        let status = cmd
            .status()
            .map_err(|e| Error::Cli(format!("running cargo build for android: {e}")))?;
        if !status.success() {
            return Err(Error::Cli(format!(
                "android runtime build failed for {}. Check that the engine \
                 checkout compiles for android (its raylib-sys Android arm \
                 needs the NDK env above), and that the NDK (r19+) is complete.",
                abi.rust_triple
            )));
        }

        let so = engine_dir
            .join("target")
            .join(abi.rust_triple)
            .join("release")
            .join(ANDROID_LIB_NAME);
        if !so.is_file() {
            return Err(Error::Cli(format!(
                "build succeeded but {} is missing (wrong [lib] name, or \
                 [lib] crate-type without cdylib?)",
                so.display()
            )));
        }
        built.push((abi.target, so));
    }
    Ok(built)
}

/// Dynamic-section tags the NEEDED scan reads. Only the handful the
/// launcher question needs, kept next to the parser for readability.
const DT_NEEDED: u64 = 1;
const DT_STRTAB: u64 = 5;
const DT_STRSZ: u64 = 10;
const DT_NULL: u64 = 0;
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;

/// The shared libraries every Android device ships. Anything else in the
/// cdylib's `NEEDED` list must travel inside the APK — today that means
/// `libc++_shared.so`, which some rustc/NDK combinations link dynamically.
fn is_android_system_lib(name: &str) -> bool {
    matches!(
        name,
        "libc.so"
            | "libm.so"
            | "libdl.so"
            | "liblog.so"
            | "libandroid.so"
            | "libEGL.so"
            | "libGLESv1_CM.so"
            | "libGLESv2.so"
            | "libGLESv3.so"
            | "libOpenMAXAL.so"
            | "libOpenSLES.so"
            | "libvulkan.so"
            | "libnativewindow.so"
            | "libjnigraphics.so"
            | "libaaudio.so"
            | "libamidi.so"
            | "libcamera2ndk.so"
            | "libmediandk.so"
            | "libneuralnetworks.so"
            | "libbinder_ndk.so"
            | "libstdc++.so"
            | "libz.so"
    )
}

/// Reads the `NEEDED` shared-library names out of an ELF cdylib.
///
/// Hand-rolled rather than a new dependency: program headers → PT_DYNAMIC →
/// DT_NEEDED / DT_STRTAB / DT_STRSZ, with the string-table virtual address
/// translated through PT_LOAD segments exactly like a loader would. It only
/// answers "what does this `.so` need at dlopen time" — not a general ELF
/// parser. Accepts ELF32 and ELF64, little-endian — v4.2 added ELF32 for
/// the armeabi-v7a cdylib (the v4.1 ship was aarch64/ELF64 only).
fn elf_needed_so_names(so: &Path) -> Result<Vec<String>> {
    let bytes = std::fs::read(so)
        .map_err(|e| Error::Cli(format!("reading {} for NEEDED scan: {e}", so.display())))?;
    let err = |what: &str| Error::Cli(format!("NEEDED scan of {}: {what}", so.display()));

    if bytes.len() < 52 || !bytes.starts_with(b"\x7fELF") {
        return Err(err("not an ELF file"));
    }
    // EI_CLASS: 1 = ELFCLASS32, 2 = ELFCLASS64; EI_DATA: 1 = little-endian.
    if !matches!(bytes[4], 1 | 2) || bytes[5] != 1 {
        return Err(err("unsupported ELF class or endianness"));
    }
    let is64 = bytes[4] == 2;
    let u16_at = |o: usize| u16::from_le_bytes([bytes[o], bytes[o + 1]]);
    let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    let u64_at = |o: usize| u64::from_le_bytes(bytes[o..o + 8].try_into().unwrap());
    // Field offsets differ between the Elf32_Ehdr (4-byte e_phoff) and
    // Elf64_Ehdr (8-byte e_phoff); dynamic entries are 8/16 bytes.
    let (phoff, phentsize, phnum, dyn_entry) = if is64 {
        (
            u64_at(32) as usize,
            u16_at(54) as usize,
            u16_at(56) as usize,
            16usize,
        )
    } else {
        (
            u32_at(28) as usize,
            u16_at(42) as usize,
            u16_at(44) as usize,
            8usize,
        )
    };

    // PT_LOAD segments (vaddr → file offset), plus the PT_DYNAMIC location.
    let mut loads: Vec<(u64, u64, u64)> = Vec::new(); // (vaddr, filesz, offset)
    let mut dynamic: Option<(usize, usize)> = None; // (offset, size)
    for i in 0..phnum {
        let base = phoff + i * phentsize;
        let ph_size = if is64 { 56 } else { 32 };
        if base
            .checked_add(ph_size)
            .is_none_or(|end| end > bytes.len())
        {
            return Err(err("program headers run past EOF"));
        }
        let p_type = u32_at(base);
        // p_offset / p_vaddr / p_filesz land at 8/16/32 in Elf64_Phdr and
        // 4/8/16 in Elf32_Phdr.
        let (p_offset, p_vaddr, p_filesz) = if is64 {
            (u64_at(base + 8), u64_at(base + 16), u64_at(base + 32))
        } else {
            (
                u32_at(base + 4) as u64,
                u32_at(base + 8) as u64,
                u32_at(base + 16) as u64,
            )
        };
        if p_type == PT_LOAD {
            loads.push((p_vaddr, p_filesz, p_offset));
        } else if p_type == PT_DYNAMIC {
            dynamic = Some((p_offset as usize, p_filesz as usize));
        }
    }
    let Some((dyn_off, dyn_size)) = dynamic else {
        return Err(err("no PT_DYNAMIC segment"));
    };
    let strtab_vaddr_to_offset = |vaddr: u64| -> Option<usize> {
        loads
            .iter()
            // `<=` admits a zero-size string table that sits exactly at the
            // segment's end; any real content is re-validated below against
            // DT_STRSZ and EOF before a single byte is read.
            .find(|(v, filesz, _)| vaddr >= *v && vaddr - v <= *filesz)
            .map(|(v, _, off)| (vaddr - v + off) as usize)
    };

    // Walk the dynamic entries (16-byte Elf64_Dyn / 8-byte Elf32_Dyn) until
    // DT_NULL or the segment end.
    let dyn_end = (dyn_off.saturating_add(dyn_size)).min(bytes.len());
    let mut needed: Vec<usize> = Vec::new();
    let mut strtab_vaddr = None;
    let mut strsz = 0usize;
    let mut i = dyn_off;
    while i + dyn_entry <= dyn_end {
        let (tag, val) = if is64 {
            (u64_at(i), u64_at(i + 8))
        } else {
            (u32_at(i) as u64, u32_at(i + 4) as u64)
        };
        match tag {
            DT_NEEDED => needed.push(val as usize),
            DT_STRTAB => strtab_vaddr = Some(val),
            DT_STRSZ => strsz = val as usize,
            DT_NULL => break,
            _ => {}
        }
        i += dyn_entry;
    }
    let Some(strtab_vaddr) = strtab_vaddr else {
        return Err(err("no DT_STRTAB entry"));
    };
    let strtab = strtab_vaddr_to_offset(strtab_vaddr)
        .ok_or_else(|| err("DT_STRTAB points outside every PT_LOAD"))?;
    if strtab.saturating_add(strsz) > bytes.len() {
        return Err(err("dynamic string table runs past EOF"));
    }

    Ok(needed
        .into_iter()
        .filter_map(|off| {
            let start = strtab + off;
            if start >= strtab + strsz {
                return None;
            }
            let end = bytes[start..strtab + strsz]
                .iter()
                .position(|&b| b == 0)
                .map(|p| start + p)?;
            String::from_utf8(bytes[start..end].to_vec()).ok()
        })
        .collect())
}

/// Copies every non-system `NEEDED` library out of the NDK sysroot so the
/// APK carries it next to `libusagi.so`. A missing `NEEDED` library is the
/// same launch crash as the 4 KB-alignment one (`UnsatisfiedLinkError` on
/// `System.loadLibrary`), and the framework names it exactly that way in
/// logcat, so this runs before assembly rather than after install.
///
/// Returns `(soname, source path)` pairs for `apk::Apk::add_lib`, resolved
/// against the sysroot directory of the ABI that built the cdylib (v4.2:
/// the sysroot triple is not always the Rust triple — v7a libs live under
/// `arm-linux-androideabi`).
fn stage_android_support_libs(
    so: &Path,
    ndk: &Path,
    abi: &AndroidAbi,
) -> Result<Vec<(String, PathBuf)>> {
    let needed = match elf_needed_so_names(so) {
        Ok(names) => names,
        Err(e) => {
            // Unparsable ELF should not happen for any Android target, but
            // the failure mode it guards against is so cheap to hedge that
            // a scan failure falls back to packing the one realistic
            // dynamic dependency rustc can add.
            crate::msg::warn!("{e}; packing libc++_shared.so defensively");
            vec!["libc++_shared.so".to_owned()]
        }
    };
    let mut out = Vec::new();
    for name in needed {
        if is_android_system_lib(&name) {
            continue;
        }
        let tag = android_host_tag();
        let candidates = [
            // NDK r19+: per-target sysroot libs under the toolchain.
            ndk.join("toolchains/llvm/prebuilt")
                .join(tag)
                .join("sysroot/usr/lib")
                .join(abi.sysroot_triple)
                .join(&name),
            // Legacy layout (pre-r19 NDKs), for completeness.
            ndk.join("sysroot/usr/lib")
                .join(abi.sysroot_triple)
                .join(&name),
        ];
        let src = candidates.iter().find(|p| p.is_file()).ok_or_else(|| {
            Error::Cli(format!(
                "{} needs {name} at load time but it is missing from the NDK \
                 sysroot (looked under toolchains/llvm/prebuilt/*/sysroot/\
                 usr/lib/{}). Update the NDK; r19+ ships libc++_shared.so.",
                ANDROID_LIB_NAME, abi.sysroot_triple
            ))
        })?;
        crate::msg::info!(
            "packing {name} for {} (NEEDED by {ANDROID_LIB_NAME}, not a system lib)",
            abi.target.android_abi()
        );
        out.push((name, src.clone()));
    }
    Ok(out)
}

/// `com.usagi.<slug>` — the manifest needs a valid Java package; slugs are
/// file-system friendly, Java packages are not. Lowercase everything, map
/// every non `[a-z0-9_]` byte to `_`, and fall back to `game` when nothing
/// meaningful survives (empty, or all underscores — a slug of pure
/// punctuation contributes no identity). Prefix `_` when the result starts
/// with a digit (Java identifiers can't).
fn sanitize_java_package_part(slug: &str) -> String {
    let part: String = slug
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let degenerate = part.is_empty() || part.chars().all(|c| c == '_');
    let part = if degenerate { "game".to_owned() } else { part };
    if part.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("_{part}")
    } else {
        part
    }
}

/// The NativeActivity manifest. Package is derived from the game slug (the
/// same string `game_id` keys off, so reinstalling a renamed game installs
/// a distinct app, matching save-data behavior). `hasCode=false` because a
/// NativeActivity APK ships no DEX; `configChanges` hands rotation and
/// density changes to the running session instead of recreating the
/// Activity mid-frame; the `android.app.lib_name` meta-data points the
/// framework at `usagi`, the cdylib exported by the build.
fn build_android_manifest(project_name: &crate::project_name::ProjectName) -> apk::AndroidManifest {
    let package = format!(
        "com.usagi.{}",
        sanitize_java_package_part(project_name.slug())
    );
    let mut manifest = apk::AndroidManifest::default();
    manifest.package = Some(package);
    manifest.version_code = Some(1);
    manifest.version_name = Some("1.0".into());
    manifest.sdk = apk::manifest::Sdk {
        min_sdk_version: Some(ANDROID_API_LEVEL),
        target_sdk_version: Some(ANDROID_TARGET_SDK),
        max_sdk_version: None,
    };
    // No uses-feature declaration: every API-24+ device ships GLES 2.0
    // drivers, and the `apk` crate's manifest compiler chokes on the
    // float-typed android:glEsVersion attribute ("invalid digit found in
    // string" — its Integer branch can't parse the hex float encoding
    // aapt2 uses for it). Re-add once that's fixed upstream.
    manifest.application.label = Some(project_name.display().to_owned());
    manifest.application.has_code = Some(false);
    manifest.application.activities = vec![apk::manifest::Activity {
        name: Some("android.app.NativeActivity".into()),
        exported: Some(true),
        // Required for launcher activities since API 31; the intent filter
        // alone is not enough there.
        config_changes: Some(
            "orientation|screenSize|screenLayout|keyboardHidden|density|uiMode".into(),
        ),
        meta_data: vec![apk::manifest::MetaData {
            name: "android.app.lib_name".into(),
            value: ANDROID_ACTIVITY_LIB.into(),
        }],
        intent_filters: vec![apk::manifest::IntentFilter {
            actions: vec!["android.intent.action.MAIN".into()],
            categories: vec!["android.intent.category.LAUNCHER".into()],
            data: vec![],
        }],
        ..Default::default()
    }];
    manifest
}

/// Full android export: build runtime, stage the bundle, assemble + sign
/// the APK. v4.2 packs one `lib/<abi>/libusagi.so` per ABI (arm64-v8a,
/// armeabi-v7a, x86_64) so the same APK installs on modern devices, 32-bit
/// phones (incl. Android Go editions), and emulators.
fn export_android(
    bundle: &Bundle,
    project_name: &crate::project_name::ProjectName,
    engine_path: &str,
    luajit: bool,
    out_path: &Path,
) -> Result<()> {
    let engine_dir = PathBuf::from(engine_path);
    if !engine_dir.join("Cargo.toml").is_file() {
        return Err(Error::Cli(format!(
            "--engine-path {} is not an engine checkout (no Cargo.toml)",
            engine_dir.display()
        )));
    }

    let ndk = find_android_ndk()?;
    ensure_rust_android_target()?;
    let libs = build_android_runtime(&engine_dir, &ndk, luajit)?;
    let android_jar = find_android_platform_jar(&find_android_sdk()?)?;

    // The bundle ships as `assets/game.usagi`; the runtime reads it back
    // through the AAssetManager (core/platform/android.rs).
    let stage =
        tempfile::tempdir().map_err(|e| Error::Cli(format!("creating apk stage dir: {e}")))?;
    bundle
        .write_to_path(&stage.path().join("game.usagi"))
        .map_err(|e| Error::Cli(format!("staging game.usagi: {e}")))?;

    let manifest = build_android_manifest(project_name);
    ensure_parent(out_path)?;
    let mut apk = apk::Apk::new(out_path.to_path_buf(), manifest, true)
        .map_err(|e| Error::Cli(format!("creating apk {}: {e}", out_path.display())))?;
    apk.add_res(None, &android_jar)
        .map_err(|e| Error::Cli(format!("compiling android manifest: {e}")))?;
    // Every `NEEDED` the device won't satisfy must ride in the APK; see the
    // v4.1 header note. Staged per ABI (the sysroot layout differs per arch)
    // right before its `add_lib`, so the failure points at the sysroot, not
    // at a cryptic on-device `UnsatisfiedLinkError`.
    for (target, so) in &libs {
        apk.add_lib(*target, so)
            .map_err(|e| Error::Cli(format!("adding {ANDROID_LIB_NAME}: {e}")))?;
        // The pairs came from ANDROID_ABIS, so the lookup always hits.
        let abi = ANDROID_ABIS
            .iter()
            .find(|a| a.target == *target)
            .expect("abi came from ANDROID_ABIS");
        for (name, lib) in stage_android_support_libs(so, &ndk, abi)? {
            apk.add_lib(*target, &lib)
                .map_err(|e| Error::Cli(format!("adding {name}: {e}")))?;
        }
    }
    apk.add_directory(stage.path(), Path::new("assets"))
        .map_err(|e| Error::Cli(format!("adding assets: {e}")))?;
    // None = the `apk` crate's bundled debug key. Deterministic across
    // exports, so `adb install -r` replaces the previous build.
    apk.finish(None)
        .map_err(|e| Error::Cli(format!("signing apk: {e}")))?;

    crate::msg::info!(
        "wrote {} (target: android, ABIs: {}, {} game file(s), {} bundle bytes)",
        out_path.display(),
        ANDROID_ABIS
            .iter()
            .map(|a| a.target.android_abi())
            .collect::<Vec<_>>()
            .join(", "),
        bundle.file_count(),
        bundle.total_bytes(),
    );
    crate::msg::info!("install with: adb install -r {}", out_path.display());
    crate::msg::info!("logs visible via: adb logcat -s usagi");
    Ok(())
}

#[cfg(test)]
mod tests;
