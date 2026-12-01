//! cli/export.rs (v3.1)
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
    pub luajit: bool,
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

#[cfg(test)]
mod tests;
