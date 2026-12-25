//! cli/mod.rs (v3.4)
//!
//! CLI hub: argument types, dispatch, and the session/bundle entry points.
//! `main.rs` delegates to `run()`. Script-argument resolution is shared by
//! `run`, `dev`, `tools`, and `export`.
//!
//! Resolution order is load-bearing: directory first, then exact file, then
//! extensionless-with-sibling-`.lua`. A directory containing `main.lua` wins
//! over a same-named sibling `.lua`.

#[cfg(not(target_os = "emscripten"))]
pub mod export;
#[cfg(not(target_os = "emscripten"))]
pub mod font_bake;
#[cfg(not(target_os = "emscripten"))]
pub mod init;
#[cfg(not(target_os = "emscripten"))]
pub mod loveify;
#[cfg(not(target_os = "emscripten"))]
pub mod macos_app;
#[cfg(not(target_os = "emscripten"))]
pub mod refresh;
#[cfg(not(target_os = "emscripten"))]
pub mod shim;
#[cfg(not(target_os = "emscripten"))]
pub mod templates;
#[cfg(not(target_os = "emscripten"))]
pub mod update;

#[cfg(not(target_os = "emscripten"))]
use self::export::ExportTarget;
use crate::core::vfs::{Bundle, BundleBacked, FsBacked};
use crate::{Error, Result};
#[cfg(not(target_os = "emscripten"))]
use clap::{Parser, Subcommand};
use std::path::Path;
use std::process::ExitCode;

/// Accepts a `.lua` file, a directory containing `main.lua`, or an
/// extensionless name with a sibling `.lua`. Errors carry the offending path.
pub fn resolve_script_path(arg: &str) -> Result<String, String> {
    let path = Path::new(arg);
    if path.is_dir() {
        let main = path.join("main.lua");
        if main.exists() {
            return main
                .to_str()
                .map(String::from)
                .ok_or_else(|| format!("non-utf8 path: {}", main.display()));
        }
        return Err(format!(
            "no main.lua found in directory '{}'. Create a main.lua there, or pass a .lua file directly.",
            path.display()
        ));
    }
    if path.is_file() {
        return Ok(arg.to_string());
    }
    let with_lua = path.with_extension("lua");
    if with_lua.is_file() {
        return with_lua
            .to_str()
            .map(String::from)
            .ok_or_else(|| format!("non-utf8 path: {}", with_lua.display()));
    }
    Err(format!(
        "script not found: '{}'. Pass a .lua file, a directory with main.lua, or a name with a sibling .lua.",
        arg
    ))
}

/// `usagi --help` footer. Bare URLs (clap strips OSC 8 hyperlink escapes
/// from help text); most modern terminals auto-linkify them anyway.
#[cfg(not(target_os = "emscripten"))]
const AFTER_HELP: &str = "\
Manual: https://usagiengine.com
Book:   https://book.usagiengine.com
Run with no command to open a launcher window: drop a .lua file or a project folder onto it to start dev mode.";

#[cfg(not(target_os = "emscripten"))]
#[derive(Parser)]
#[command(
    name = "usagi",
    version = crate::core::version::DISPLAY,
    about = "Rapid 2D game prototyping with Lua",
    after_help = AFTER_HELP
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[cfg(not(target_os = "emscripten"))]
#[derive(Subcommand)]
enum Command {
    /// Run a game (no live-reload). Defaults to the current directory.
    Run {
        /// Path to a .lua file or a directory with main.lua. Defaults to ".".
        path: Option<String>,
        /// Launch in fullscreen, overriding the player's saved setting.
        #[arg(long)]
        fullscreen: bool,
    },
    /// Run a game with live-reload on save. F5 resets state. Defaults to
    /// the current directory.
    Dev {
        /// Path to a .lua file or a directory with main.lua. Defaults to ".".
        path: Option<String>,
        /// Launch in fullscreen, overriding the player's saved setting.
        #[arg(long)]
        fullscreen: bool,
    },
    /// Bootstrap a new project (main.lua, .luarc.json, .gitignore, LSP
    /// stubs, embedded docs). Defaults to the current directory.
    Init {
        /// Directory to initialize. Defaults to ".". Created if missing.
        path: Option<String>,
    },
    /// Open the Usagi tools window (jukebox, tile picker). Defaults to
    /// the current directory.
    Tools {
        /// Path to the game project (dir or .lua file). Defaults to ".".
        /// Tools use this to locate sprites.png, sfx/, etc.
        path: Option<String>,
    },
    /// Inspect or wipe the local template cache.
    Templates {
        #[command(subcommand)]
        cmd: TemplatesCmd,
    },
    /// Export a game as shippable artifacts (zips per platform + `.usagi`
    /// bundle). Defaults to the current directory.
    Export {
        /// Path to a .lua file or a directory with main.lua. Defaults to ".".
        path: Option<String>,
        /// Output path. Defaults to `export/` for `all`,
        /// `<name>.usagi` for `bundle`, `<name>-<target>.zip` otherwise
        /// (`<name>-android.apk` for the android target).
        #[arg(short, long)]
        output: Option<String>,
        /// What to produce. `all` (default) emits every platform zip, the
        /// portable `.usagi` bundle, and the Android APK (template-mode;
        /// skipped with a warning when the android runtime for this engine
        /// version isn't published yet). `bundle` writes only the bundle.
        /// `linux` / `macos` / `windows` / `web` write one platform zip.
        /// `android` writes only the APK. Templates auto-fetch by version on
        /// first use; override with `--template-path` or `--template-url`.
        #[arg(long, value_enum, default_value_t = ExportTarget::All)]
        target: ExportTarget,
        /// Android only: engine source checkout the Android runtime is
        /// cross-compiled from with the Android NDK. Optional since wave-2
        /// C4: without it, the export packs a prebuilt runtime template
        /// (`usagi-<version>-android[-luajit].tar.gz` from your release
        /// page, auto-fetched like the desktop templates) — no NDK needed.
        /// Pass this when you want the runtime rebuilt from your own
        /// checkout (fork work, uncommitted changes, a different engine
        /// version than the published template). Not honored by
        /// `--target all`, whose android leg is template-mode only.
        #[arg(long)]
        engine_path: Option<String>,
        /// Local template, either a release archive (`.tar.gz` for
        /// linux/macos/web, `.zip` for windows) or an already-extracted
        /// directory containing the runtime files. Pointing at the local
        /// wasm build dir is the easy way to test web exports while
        /// iterating: `--template-path target/wasm32-unknown-emscripten/release`.
        #[arg(long, conflicts_with = "template_url")]
        template_path: Option<String>,
        /// HTTP(S) URL to fetch a release-archive template from. Useful
        /// for forks, mirrors, and air-gapped registries.
        #[arg(long)]
        template_url: Option<String>,
        /// Bypass the local template cache and re-download.
        #[arg(long)]
        no_cache: bool,
        /// Custom HTML shell for the web export (the page that hosts the
        /// canvas). Defaults to `<project>/shell.html` when present,
        /// otherwise the shell baked into the web template. Ignored
        /// for non-web targets.
        #[arg(long)]
        web_shell: Option<String>,
        /// Select the LuaJIT runtime template. Ignored for the web target
        /// (the wasm runtime ships one Lua backend) and when an explicit
        /// `--template-path` / `--template-url` supplies the runtime.
        #[arg(long)]
        luajit: bool,
        /// Android only (wave-2 C2): a PEM file holding the release
        /// certificate and the unencrypted PKCS#8 private key (concatenate
        /// `cert.pem` then `key.pem`; generate with `openssl req -newkey
        /// rsa:2048 -new -nodes -x509 -days 3650 -keyout key.pem -out
        /// cert.pem`). Without it, the APK is signed with the bundled debug
        /// key, which is perfect for `adb install -r` dev loops but not for
        /// Play. Applies to `--target android` and to the android leg of
        /// `--target all`. Any explicit `--template-path` archive is
        /// trusted as-is; network-fetched templates are sha256-verified.
        #[arg(long, value_name = "PEM_FILE")]
        android_keystore: Option<String>,
    },
    /// Update the usagi binary in place to the latest GitHub release.
    Update,
    /// Re-sync engine-managed files (USAGI.md, meta/usagi.lua,
    /// .luarc.json) from the running engine version. Interactive by
    /// default; never touches main.lua or .gitignore.
    Refresh {
        /// Path to the project root. Defaults to ".".
        path: Option<String>,
        /// Skip prompts and overwrite all engine-managed files that differ.
        #[arg(short, long, conflicts_with = "dry_run")]
        yes: bool,
        /// Report what would change without writing anything.
        #[arg(long, conflicts_with = "yes")]
        dry_run: bool,
    },
    /// Font asset commands.
    Font {
        #[command(subcommand)]
        cmd: FontCmd,
    },
    /// Scan a project and pack the shim package for a target into it:
    /// only the shim functions the project calls, plus the always-required
    /// core. Non-invasive (game files stay read-only; re-runs are the
    /// guarded update path). See docs/0114; `usagi loveify` below stays
    /// the v2.1 port command until the alias flip.
    Shim {
        /// Target shim name (love2d, pico8). `usagi shim --list` shows them.
        target: Option<String>,
        /// Path to the Usagi project (directory with main.lua). Defaults
        /// to the current directory.
        src: Option<String>,
        /// Destination. Defaults to the source project itself (in place).
        dst: Option<String>,
        /// Scan + report only; write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Overwrite despite the user-edited guard.
        #[arg(long)]
        force: bool,
        /// List registered targets and exit.
        #[arg(long)]
        list: bool,
    },
    /// Pack the Love2D shim package into an Usagi project under the
    /// historical name. The non-invasive builder behind `usagi shim
    /// love2d`: scans the project, packs only the shim functions it
    /// calls plus the always-required core, writes the guarded update
    /// manifest, and ships the syntax_conversion.md guide. The old
    /// one-shot invasive port path is retired (docs/0114 P5); the name
    /// and positionals survive, and the destination is now optional
    /// (defaults to the project itself, in place).
    Loveify {
        /// Path to the Usagi project (directory with main.lua).
        src: String,
        /// Destination. Defaults to the source project itself (in
        /// place). An explicit destination must be an Usagi project
        /// copy (it needs a main.lua to receive the require lines).
        dst: Option<String>,
    },
}

#[cfg(not(target_os = "emscripten"))]
#[derive(Subcommand)]
enum FontCmd {
    /// Bake a TTF/OTF into a single PNG with embedded glyph metadata
    /// for use as a custom font. Drop the output next to your
    /// project's main.lua and the engine loads it automatically. Pass
    /// the font's natural design size for crispest output (e.g., 15
    /// for monogram, 18 for Silver, 8 for Misaki); FreeType-hinted
    /// rendering means most pixel fonts look right at their design
    /// size and slightly fuzzy at other sizes.
    Bake {
        /// Path to the .ttf or .otf file to bake.
        ttf: String,
        /// Pixel size to rasterize at.
        size: u32,
        /// Output PNG path. Defaults to `font.png` in the current
        /// directory so the result is immediately a project drop-in.
        #[arg(short, long, default_value = "font.png")]
        out: String,
        /// Which scripts to include, comma-separated. Use `all`
        /// (default) for every supported script, `none` to start
        /// empty, or any combination of: latin, latin-ext, greek,
        /// cyrillic, punct, arrows, math (alias: math-ops),
        /// box-drawing (alias: box), geometric (alias: shapes),
        /// symbols (alias: misc-symbols), cjk-punct, hiragana,
        /// katakana, hangul (alias: korean), cjk (alias: han),
        /// halfwidth. Prefix a
        /// name with `-` to subtract, e.g. `--scripts all,-cjk` to
        /// drop the Han ideographs. The cmap filter drops codepoints
        /// the font doesn't cover, so unused scripts cost nothing.
        #[arg(long, default_value = "all", conflicts_with = "no_cjk")]
        scripts: String,
        /// Deprecated alias for `--scripts all,-cjk`. Will be removed
        /// in a future major release.
        #[arg(long, hide_short_help = true)]
        no_cjk: bool,
    },
}

#[cfg(not(target_os = "emscripten"))]
#[derive(Subcommand)]
enum TemplatesCmd {
    /// Show what's cached and total disk usage.
    List,
    /// Wipe every cached template.
    Clear,
}

/// Binary entry point. Web runs the preloaded bundle; native detects a fused
/// bundle first, otherwise parses and dispatches the CLI.
pub fn run() -> ExitCode {
    #[cfg(target_os = "emscripten")]
    {
        return finish(start_session("/game.usagi", false, false));
    }
    #[cfg(not(target_os = "emscripten"))]
    {
        if let Some(bundle) = Bundle::load_from_current_exe() {
            let force_fullscreen = std::env::args().any(|a| a == "--fullscreen");
            return finish(run_bundled(bundle, force_fullscreen));
        }
        let cli = Cli::parse();
        let result = match cli.command {
            None => crate::features::launcher::run(),
            Some(Command::Run { path, fullscreen }) => {
                start_session(path.as_deref().unwrap_or("."), false, fullscreen)
            }
            Some(Command::Dev { path, fullscreen }) => {
                start_session(path.as_deref().unwrap_or("."), true, fullscreen)
            }
            Some(Command::Init { path }) => init::run(path.as_deref().unwrap_or(".")),
            Some(Command::Tools { path }) => {
                crate::features::tools::run(Some(path.as_deref().unwrap_or(".")))
            }
            Some(Command::Templates { cmd }) => run_templates_cmd(cmd),
            Some(Command::Export {
                path,
                output,
                target,
                template_path,
                template_url,
                no_cache,
                web_shell,
                luajit,
                engine_path,
                android_keystore,
            }) => export::run(
                path.as_deref().unwrap_or("."),
                output.as_deref(),
                target,
                export::Flags {
                    template_path: template_path.as_deref(),
                    template_url: template_url.as_deref(),
                    no_cache,
                    web_shell: web_shell.as_deref(),
                    luajit,
                    engine_path: engine_path.as_deref(),
                    android_keystore: android_keystore.as_deref(),
                },
            ),
            Some(Command::Update) => update::run(),
            Some(Command::Refresh { path, yes, dry_run }) => {
                refresh::run(path.as_deref().unwrap_or("."), yes, dry_run)
            }
            Some(Command::Font { cmd }) => run_font_cmd(cmd),
            Some(Command::Shim {
                target,
                src,
                dst,
                dry_run,
                force,
                list,
            }) => {
                if list {
                    shim::list().map_err(crate::Error::Cli)
                } else {
                    let Some(target) = target else {
                        return finish(Err(crate::Error::Cli(
                            "usagi shim needs a target - see `usagi shim --list`".into(),
                        )));
                    };
                    let src = src.as_deref().unwrap_or(".");
                    let command_line = match dst.as_deref() {
                        Some(d) => format!("usagi shim {target} {src} {d}"),
                        None => format!("usagi shim {target} {src}"),
                    };
                    shim::pack(&target, src, dst.as_deref(), dry_run, force, &command_line)
                        .map_err(crate::Error::Cli)
                }
            }
            Some(Command::Loveify { src, dst }) => {
                loveify::run(&src, dst.as_deref()).map_err(crate::Error::Cli)
            }
        };
        finish(result)
    }
}

fn finish(result: Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            crate::msg::err!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn start_session(path_arg: &str, dev: bool, force_fullscreen: bool) -> Result<()> {
    if Path::new(path_arg)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("usagi"))
    {
        if dev {
            return Err(Error::Cli(
                "live-reload (`usagi dev`) only works on source projects, not .usagi bundles"
                    .into(),
            ));
        }
        let bundle = Bundle::load_from_path(Path::new(path_arg))
            .map_err(|e| Error::Cli(format!("loading bundle from {path_arg}: {e}")))?;
        return run_bundled(bundle, force_fullscreen);
    }
    let script_path = resolve_script_path(path_arg)?;
    let vfs = std::rc::Rc::new(FsBacked::from_script_path(Path::new(&script_path)));
    crate::session::run(vfs, dev, force_fullscreen)
}

fn run_bundled(bundle: Bundle, force_fullscreen: bool) -> Result<()> {
    let vfs = std::rc::Rc::new(BundleBacked::new(bundle));
    crate::session::run(vfs, false, force_fullscreen)
}

#[cfg(not(target_os = "emscripten"))]
fn run_font_cmd(cmd: FontCmd) -> Result<()> {
    match cmd {
        FontCmd::Bake {
            ttf,
            size,
            out,
            scripts,
            no_cjk,
        } => {
            let spec = if no_cjk {
                eprintln!("warning: --no-cjk is deprecated; use --scripts all,-cjk instead");
                "all,-cjk".to_string()
            } else {
                scripts
            };
            let selected = font_bake::parse_scripts(&spec).map_err(crate::Error::Cli)?;
            font_bake::run(
                std::path::Path::new(&ttf),
                size,
                std::path::Path::new(&out),
                &selected,
            )
            .map_err(crate::Error::Cli)
        }
    }
}

#[cfg(not(target_os = "emscripten"))]
fn run_templates_cmd(cmd: TemplatesCmd) -> Result<()> {
    let root = templates::cache_templates_root()?;
    match cmd {
        TemplatesCmd::List => templates::list_cache(&root),
        TemplatesCmd::Clear => templates::clear_cache(&root),
    }
}

#[cfg(test)]
mod tests;
