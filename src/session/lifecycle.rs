//! session/lifecycle.rs (v1.9)
//!
//! Session construction and API installation: `Session::new`, `install_apis`
//! (the F5 rebuild entry), and the two shared registration helpers.
//!
//! Boot order is load-bearing:
//! 1. VM, then core APIs (`setup_api`, `require`, data readers) — top-level
//!    `usagi.read_json` must resolve when the chunk runs.
//! 2. Text config seeds `usagi.GAME_W/GAME_H/SPRITE_SIZE` before `load_script`;
//!    `_config()` cannot seed them, which is why it is deprecated.
//! 3. `load_script`, then the authoritative `Config::resolve`, then game_id and
//!    settings — all before the window opens, so fullscreen applies without a
//!    visible windowed frame.
//! 4. Window, RT, assets, fonts, input, audio.
//! 5. Game APIs, then `_init` — games call `music.play` / `sfx.play` from
//!    `_init`, so every persistent closure must already exist.
//! 6. Cache `_update` / `_draw`, baseline the reload mtimes.
//!
//! `install_core_apis` + `install_game_apis` are shared with the F5 rebuild, so
//! boot and reset cannot drift. Anything registered outside them does not
//! survive F5.
//!
//! Fonts and the audio device are leaked to `'static` so Lua closures can hold
//! them; `user_font` aliases the bundled font when the project ships none.
//! Input and axis state are seeded once before `_init` so frame 1 compares
//! against real values rather than zeros.
//!
//! Web: fullscreen is forced off at load (raylib's emscripten toggle aborts the
//! wasm, and the browser requires a gesture), the window is not resizable (the
//! shell's CSS scales the canvas), and `set_target_fps` is skipped — raylib
//! paces with `emscripten_sleep`, which would park the wasm inside the frame
//! callback.
//!
//! Field drop order lives with the `Session` declaration in `mod.rs`: GPU
//! resources before `rl`.

use super::Session;
use super::helpers;
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
use super::reload::ReloadSnapshot;
#[cfg(not(target_os = "emscripten"))]
// Filesystem watcher: desktop-only (see `reload_watcher.rs`); the web and
// Android runtimes run immutable bundles.
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
use super::reload_watcher;
use crate::core::api::input::InputBridge;
use crate::core::api::{register_data_api, register_shader_api, setup_api};
use crate::core::assets::{
    MusicLibrary, SfxLibrary, SpriteLibrary, SpriteSheet, install_require, load_script,
};
use crate::core::config::Config;
use crate::core::effect::Effects;
use crate::core::input;
use crate::core::lua::{new_lua, record_err};
use crate::core::recolor::RecolorCache;
use crate::core::shader::ShaderManager;
use crate::core::vfs::VirtualFs;
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
use crate::features::capture::Recorder;
use crate::features::pause::PauseMenu;
use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::rc::Rc;

/// Resolves the `console_key` config value against KEY_TABLE. Unknown names
/// warn once and fall back to the backtick; empty is impossible (parse
/// rejects it) but kept safe here too.
fn resolve_console_key(name: &str) -> u32 {
    for (n, key) in crate::core::input::KEY_TABLE {
        if n.eq_ignore_ascii_case(name) {
            return *key as u32;
        }
    }
    crate::msg::warn!("console_key: unknown KEY_TABLE name '{name}'; falling back to KEY_BACKTICK");
    crate::core::input::KEY_TABLE
        .iter()
        .find(|(n, _)| *n == "KEY_BACKTICK")
        .map(|(_, k)| *k as u32)
        .unwrap_or(96)
}

/// APIs that must exist before `load_script`: base tables, `require`, the
/// data readers, and `usagi.menu_item`. Shared by boot and the hard-reset VM
/// rebuild.
fn install_core_apis(
    lua: &Lua,
    dev: bool,
    vfs: &Rc<dyn VirtualFs>,
    menu_items: &crate::features::menu_items::MenuItemStore,
) -> crate::Result<()> {
    setup_api(lua, dev)?;
    install_require(lua, vfs.clone())?;
    register_data_api(lua, vfs.clone())?;
    // Menu items register with the core APIs, not the game APIs, so a
    // top-level `usagi.menu_item` call in the entry chunk (or in a module it
    // requires) works on the first boot. That placement is what makes
    // replace-by-label meaningful: the registration re-runs on every save.
    // F5 re-runs this installer against the fresh VM, so the bindings
    // survive the reset exactly like the game-API ones.
    crate::features::menu_items::register_api(lua, menu_items)?;
    Ok(())
}

/// The persistent APIs, registered against the session's shared handles once
/// they exist. Also seeds `usagi.GAME_W/GAME_H/SPRITE_SIZE`. Shared by
/// `Session::new` and the hard-reset VM rebuild, so everything registered here
/// survives F5 and is callable from `_init`.
#[allow(clippy::too_many_arguments)]
fn install_game_apis(
    lua: &Lua,
    user_font: &'static Font,
    console: &std::rc::Rc<std::cell::RefCell<crate::features::console::Console>>,
    dev_flag: bool,
    targets: &crate::core::api::gfx::target::SharedTargets,
    sprite_shaders: &crate::core::api::gfx::sprite_shader::SharedSpriteShaders,
    input_bridge: &InputBridge,
    game_id: &crate::core::persistence::game_id::GameId,
    sfx: &Rc<std::cell::RefCell<SfxLibrary<'static>>>,
    music: &Rc<std::cell::RefCell<MusicLibrary<'static>>>,
    shader: &Rc<std::cell::RefCell<ShaderManager>>,
    effects: &Rc<std::cell::RefCell<Effects>>,
    buses: &Rc<std::cell::RefCell<crate::core::assets::Buses>>,
    fullscreen_state: &Rc<std::cell::Cell<bool>>,
    lua_quit_requested: &Rc<std::cell::Cell<bool>>,
    config: &Config,
    gfx_tbl: &LuaTable,
    sprites: &Rc<std::cell::RefCell<SpriteSheet>>,
    images: &Rc<std::cell::RefCell<SpriteLibrary>>,
    recolor: &Rc<std::cell::RefCell<RecolorCache>>,
    screen_pixels: &Rc<std::cell::RefCell<Option<crate::core::pixels::Pixels>>>,
    screen_px_used: &Rc<std::cell::Cell<bool>>,
    last_clear: &Rc<std::cell::Cell<i32>>,
    clock: &Rc<std::cell::Cell<f64>>,
    fx: &Rc<std::cell::RefCell<crate::core::api::gfx::fx::FxStore>>,
    thread: &RaylibThread,
) -> crate::Result<()> {
    use crate::core::api;
    api::usagi::register_usagi_measure_text(lua, user_font)?;
    api::input::register_input_api(lua, input_bridge)?;
    api::usagi::register_save_api(lua, game_id.clone())?;
    api::sfx::register_sfx_api(lua, sfx)?;
    api::music::register_music_api(lua, music)?;
    api::effect::register_effect_api(lua, effects)?;
    api::audio::register_audio_api(lua, buses.clone(), sfx.clone(), music.clone())?;
    register_shader_api(lua, shader)?;
    let gfx_ctx = api::gfx::GfxCtx {
        sprites,
        images,
        recolor,
        screen_pixels,
        screen_px_used,
        last_clear,
        thread,
        font: user_font,
        sprite_size: config.sprite_size,
        clock,
        res: (config.resolution.w, config.resolution.h),
        targets,
        sprite_shaders,
        fx,
    };
    api::gfx::register(lua, gfx_tbl, &gfx_ctx)?;
    api::usagi::register_fullscreen_api(lua, fullscreen_state)?;
    api::usagi::register_quit_api(lua, lua_quit_requested)?;
    crate::core::api::usagi_console::register_console_api(lua, console, dev_flag)?;
    helpers::seed_dimensions(lua, config)?;
    Ok(())
}

/// Fetches the subsystem tick seam's `run` function from the VM
/// (`__usagi_tick.run`). Best-effort: `None` when the global is missing or
/// was clobbered — the frame loop degrades to a skip, like the `usagi`
/// mirror. Shared by boot and the F5 VM swap so they cannot drift.
pub(super) fn subsystem_tick_run(lua: &Lua) -> Option<LuaFunction> {
    lua.globals()
        .get::<LuaTable>("__usagi_tick")
        .ok()
        .and_then(|t| t.get::<Option<LuaFunction>>("run").ok().flatten())
}

impl Session {
    pub(super) fn new(
        vfs: Rc<dyn VirtualFs>,
        dev: bool,
        // On web the browser owns the window, so the CLI --fullscreen flag
        // never reaches native window setup; only native targets read it.
        #[cfg_attr(target_os = "emscripten", allow(unused_variables))] force_fullscreen: bool,
    ) -> crate::Result<Self> {
        crate::msg::info!("usagi v{}", crate::core::version::DISPLAY);
        let reload = dev && vfs.supports_reload();
        let lua = new_lua();
        // Created before the core APIs so `usagi.menu_item` exists before the
        // entry chunk runs (top-level registration re-runs on every save).
        let menu_items = crate::features::menu_items::new_store();
        install_core_apis(&lua, dev, &vfs, &menu_items)?;
        if std::env::var_os("USAGI_HEAP_TRACE").is_some() {
            crate::msg::dbg!(
                "[heap-trace] after core apis: {kb} KB",
                kb = lua.used_memory() / 1024
            );
        }

        // Read the text sources once; they feed both the pre-script seed and
        // the authoritative resolve below.
        let text_config = Config::read_text_sources(vfs.as_ref(), true);
        helpers::seed_dimensions(&lua, &Config::from_text(&text_config))?;

        let mut last_error: Option<String> = None;
        record_err(
            &mut last_error,
            "initial load",
            load_script(&lua, vfs.as_ref()),
        );
        let config = Config::resolve(&lua, &text_config, Some(&mut last_error));
        // Project default bindings (`bind_<action>` in usagi.conf) install
        // once, before any frame samples input.
        crate::core::input::install_conf_bindings(&config.bindings);

        let project_name_hint = vfs.project_name_hint();
        let resolved_game_id = crate::core::persistence::game_id::GameId::resolve(
            config.game_id.as_deref(),
            project_name_hint.as_deref(),
            vfs.as_bundle(),
        );
        let project_name = crate::core::persistence::project_name::ProjectName::resolve(
            config.name.as_deref(),
            project_name_hint.as_deref(),
        );

        #[allow(unused_mut)]
        let mut settings = crate::core::persistence::settings::load(&resolved_game_id);
        // See header: a stale `true` in localStorage must not reach the toggle.
        #[cfg(target_os = "emscripten")]
        {
            settings.fullscreen = false;
        }
        // First run uses the project's default; after that the player's saved
        // choice wins. CLI --fullscreen overrides both.
        #[cfg(not(target_os = "emscripten"))]
        if !crate::core::persistence::settings::exists(&resolved_game_id) {
            settings.fullscreen = config.initial_fullscreen;
        }
        #[cfg(not(target_os = "emscripten"))]
        if force_fullscreen {
            settings.fullscreen = true;
        }

        let keymap = crate::core::persistence::keymap::load(&resolved_game_id);
        let pad_map = crate::core::persistence::pad_map::load(&resolved_game_id);
        #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
        let capture_prefix = resolved_game_id.short_name().to_string();

        let res = config.resolution;
        // Backing-store size. Native re-sizes to a display-relative integer
        // scale below; web keeps this and lets the shell's CSS upscale.
        let win_scale = 2.0;
        let mut builder = sola_raylib::init();
        builder
            .size((res.w * win_scale) as i32, (res.h * win_scale) as i32)
            .title(project_name.display());
        // USAGI_VSYNC=0 disables the swap interval: the per-second frame
        // summary then reports true frame cost instead of the vsync-locked
        // 16.67ms — the honest measurement mode for perf work (the same
        // env-var diagnostics family as USAGI_VERBOSE).
        let vsync = std::env::var_os("USAGI_VSYNC")
            .map(|v| v != "0" && v != "false")
            .unwrap_or(true);
        if vsync {
            builder.vsync();
        }
        let log_level = if std::env::var_os("USAGI_RAYLIB_VERBOSE").is_some() {
            TraceLogLevel::LOG_INFO
        } else {
            TraceLogLevel::LOG_WARNING
        };
        builder.log_level(log_level);
        #[cfg(not(target_os = "emscripten"))]
        {
            builder.resizable();
            // macOS reports logical points; elsewhere fractional scaling would
            // re-smear the integer-scaled frame.
            #[cfg(target_os = "macos")]
            builder.highdpi();
        }
        let (mut rl, thread) = builder.build();

        match (config.icon, vfs.read_sprites()) {
            (Some(n), Some(bytes)) => crate::core::platform::icon::apply_from_sprites(
                &mut rl,
                &bytes,
                n,
                config.sprite_size,
            ),
            _ => crate::core::platform::icon::apply(&mut rl),
        }

        #[cfg(not(target_os = "emscripten"))]
        if settings.fullscreen {
            rl.toggle_borderless_windowed();
        } else {
            let mon = sola_raylib::window::get_current_monitor();
            let mw = sola_raylib::window::get_monitor_width(mon);
            let mh = sola_raylib::window::get_monitor_height(mon);
            let scale = helpers::initial_window_scale(res, mw, mh);
            let w = res.w as i32 * scale as i32;
            let h = res.h as i32 * scale as i32;
            if w > mw || h > mh {
                rl.maximize_window();
            } else {
                rl.set_window_size(w, h);
                let pos = sola_raylib::window::get_monitor_position(mon);
                rl.set_window_position(pos.x as i32 + (mw - w) / 2, pos.y as i32 + (mh - h) / 2);
            }
        }
        // See header: raylib paces with emscripten_sleep on web. The conf
        // may cap (or raise) the pacing above vsync; unset keeps the
        // historical 60 (D1, v4.3). USAGI_VSYNC=0 (honest measurement mode)
        // also uncaps the pacing, or the 60fps limiter just re-caps what
        // the vsync override freed.
        #[cfg(not(target_os = "emscripten"))]
        {
            let honest = std::env::var_os("USAGI_VSYNC")
                .map(|v| v == "0" || v == "false")
                .unwrap_or(false);
            rl.set_target_fps(if honest {
                0
            } else {
                config.max_fps.unwrap_or(60)
            });
        }
        // Immersive fullscreen (v4.3, A4): hide the status/navigation bars.
        // The glue re-applies it on every APP_CMD_RESUME, so this only has
        // to run once at boot; desktop is untouched (cfg'd out).
        #[cfg(target_os = "android")]
        crate::core::platform::android::set_immersive(true);
        #[cfg(not(target_os = "emscripten"))]
        rl.set_window_min_size(res.w as i32, res.h as i32);
        rl.set_exit_key(None);

        let rt: RenderTexture2D = rl
            .load_render_texture(&thread, res.w as u32, res.h as u32)
            .unwrap();
        // Pin POINT so the blit stays crisp; don't ride on a default.
        rt.texture()
            .set_texture_filter(&thread, TextureFilter::TEXTURE_FILTER_POINT);

        let sprites = Rc::new(std::cell::RefCell::new(SpriteSheet::load(
            &mut rl,
            &thread,
            vfs.as_ref(),
        )));
        let images = Rc::new(std::cell::RefCell::new(SpriteLibrary::load(
            &mut rl,
            &thread,
            vfs.as_ref(),
            config.sprite_atlas,
        )));
        let screen_pixels: Rc<std::cell::RefCell<Option<crate::core::pixels::Pixels>>> =
            Rc::new(std::cell::RefCell::new(None));
        let screen_px_used: Rc<std::cell::Cell<bool>> = Rc::new(std::cell::Cell::new(false));
        let last_clear_rc: Rc<std::cell::Cell<i32>> = Rc::new(std::cell::Cell::new(0));
        let recolor = Rc::new(std::cell::RefCell::new(RecolorCache::new()));

        helpers::load_palette_from_vfs(vfs.as_ref());

        let font: &'static Font = &*Box::leak(Box::new(crate::core::assets::font::load_bundled(
            &mut rl, &thread,
        )));
        let user_font: &'static Font =
            match crate::core::assets::font::load_user(&mut rl, &thread, vfs.as_ref()) {
                Some(f) => &*Box::leak(Box::new(f)),
                None => font,
            };

        let input_bridge = InputBridge::new();
        let mut axis_edges = input::AxisEdgeTracker::new();
        let mut touch_tracker = input::FingerTracker::new();
        // Seed so `_init` reads real values, not zeroed defaults.
        input_bridge.state.set(input::InputState::sample(
            &rl,
            input::SampleConfig {
                res,
                pixel_perfect: config.pixel_perfect,
                screen_fit: config.screen_fit,
                rotation: settings.rotation,
            },
            input::SampleContext {
                keymap: &keymap,
                pad_map: &pad_map,
                axes: &axis_edges,
                touch: &mut touch_tracker,
                virtual_actions: input::VirtualActions::default(),
                prior_source: input::InputSource::default(),
                prior_pad: None,
            },
        ));
        // So frame 1 edge-detects against frame 0, not zeros.
        axis_edges.snapshot(&rl);

        let game_id = resolved_game_id;
        let audio: Option<&'static RaylibAudio> = RaylibAudio::init_audio_device()
            .map_err(|e| crate::msg::err!("audio init failed: {}", e))
            .ok()
            .map(|a| &*Box::leak(Box::new(a)));
        let (mut sfx, mut music) = match audio {
            Some(a) => (
                SfxLibrary::load(a, vfs.as_ref()),
                MusicLibrary::load(a, vfs.as_ref()),
            ),
            None => (SfxLibrary::empty(), MusicLibrary::empty()),
        };
        sfx.set_volume(settings.sfx_volume);
        music.set_volume(settings.music_volume);
        let sfx = Rc::new(std::cell::RefCell::new(sfx));
        let music = Rc::new(std::cell::RefCell::new(music));

        let shader = Rc::new(std::cell::RefCell::new(ShaderManager::new()));
        let effects = Rc::new(std::cell::RefCell::new(Effects::new()));
        // Bus levels (P2.2): the audio API and the frame-loop duck ramp
        // share this cell; the libraries receive applied values.
        let buses = Rc::new(std::cell::RefCell::new(crate::core::assets::Buses::new()));
        // Dev console (P2.4): shared between the frame loop (eval seam), the
        // print shim, and `usagi.console_cmd`. Exists on every target (the
        // TOGGLE is dev-gated); the web/Android runtimes never open it
        // (bundles are immutable, no dev mode).
        let console = Rc::new(std::cell::RefCell::new(
            crate::features::console::Console::new(),
        ));
        // Resolve the console toggle key now: an unknown name warns and
        // falls back to the backtick (0 disables the console entirely).
        let console_key_code = resolve_console_key(&config.console_key);
        // Render targets (P3.1): the shared registry; creation defers to the
        // frame loop (it owns &mut rl), like the shader manager's loads.
        let targets = Rc::new(std::cell::RefCell::new(
            crate::core::targets::TargetRegistry::new(),
        ));
        let _ = &targets;
        // Per-sprite shaders (P3.3): the shared pool; loads defer to the
        // frame loop the same way.
        let sprite_shaders = Rc::new(std::cell::RefCell::new(
            crate::core::sprite_shaders::SpriteShaderRegistry::new(),
        ));
        // v4.4: the overlay exists on this device when the policy lists its
        // platform OR asks for touch detection. Detect-only starts dormant:
        // hidden at boot, shown permanently on the first real touch (see
        // TouchOverlay::update). A policy that targets other platforms
        // neither builds nor warns here — that is the point of the scoping.
        let touch_policy = config.show_touch_controls;
        let overlay_planned = touch_policy.enabled_on_current_platform();
        let touch_overlay = if overlay_planned && !config.touch_buttons.is_empty() {
            let dormant = touch_policy.detect && !touch_policy.platforms.matches_current();
            let images_borrow = images.borrow();
            let overlay = input::TouchOverlay::new(
                &config.touch_buttons,
                &images_borrow,
                config.touch_scale,
                config.touch_opacity,
                dormant,
            );
            drop(images_borrow);
            if overlay.is_empty() {
                crate::msg::warn!(
                    "show_touch_controls = {} but no sprites/touch_*.png found; no overlay drawn",
                    touch_policy.describe()
                );
                None
            } else {
                Some(overlay)
            }
        } else {
            if overlay_planned {
                crate::msg::warn!(
                    "show_touch_controls = {} but touch_buttons is empty; no overlay drawn",
                    touch_policy.describe()
                );
            }
            None
        };
        let fullscreen_state = Rc::new(std::cell::Cell::new(settings.fullscreen));
        let lua_quit_requested = Rc::new(std::cell::Cell::new(false));
        // The engine clock: created here so the gfx registrations below share
        // the same Rc the session will own (see GfxCtx::clock).
        let elapsed = Rc::new(std::cell::Cell::new(0.0_f64));
        // The usagi_shapes effect store: seeded from the same clock, owned
        // by the session, rendered inside the frame's draw scope (frame.rs).
        let fx = Rc::new(std::cell::RefCell::new(
            crate::core::api::gfx::fx::FxStore::new(Rc::clone(&elapsed)),
        ));

        let usagi_tbl: LuaTable = lua.globals().get("usagi")?;
        let gfx_tbl: LuaTable = lua.globals().get("gfx")?;
        install_game_apis(
            &lua,
            user_font,
            &console,
            dev,
            &targets,
            &sprite_shaders,
            &input_bridge,
            &game_id,
            &sfx,
            &music,
            &shader,
            &effects,
            &buses,
            &fullscreen_state,
            &lua_quit_requested,
            &config,
            &gfx_tbl,
            &sprites,
            &images,
            &recolor,
            &screen_pixels,
            &screen_px_used,
            &last_clear_rc,
            &elapsed,
            &fx,
            &thread,
        )?;

        if std::env::var_os("USAGI_HEAP_TRACE").is_some() {
            crate::msg::dbg!(
                "[heap-trace] after game apis: {kb} KB",
                kb = lua.used_memory() / 1024
            );
        }

        if let Ok(init) = lua.globals().get::<LuaFunction>("_init") {
            record_err(&mut last_error, "_init", init.call::<()>(()));
        }
        // One full collect at the boot boundary: the eval pass leaves
        // one-time chunk closures and scratch tables in the nursery; a
        // single collect (~1ms, once) drops the startup heap reading to
        // the true steady-state baseline the snapshot reports.
        let _ = lua.gc_collect();
        if std::env::var_os("USAGI_HEAP_TRACE").is_some() {
            crate::msg::dbg!(
                "[heap-trace] after _init: {kb} KB",
                kb = lua.used_memory() / 1024
            );
        }
        let update: Option<LuaFunction> = lua.globals().get("_update").ok();
        let draw: Option<LuaFunction> = lua.globals().get("_draw").ok();
        let tick_run = subsystem_tick_run(&lua);

        #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
        let gif_length = config.gif_length;
        #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
        let reload_watcher = if reload {
            vfs.watch_root()
                .and_then(|root| match reload_watcher::ReloadWatcher::new(root) {
                    Ok(w) => Some(w),
                    Err(e) => {
                        crate::msg::warn!("file watcher init failed: {e}; hot reload disabled");
                        None
                    }
                })
        } else {
            None
        };
        // The reload manifest, captured after `_init` ran — boot-time `data/`
        // writes are inside the initial snapshot, so they cannot echo a
        // reload (session/reload.rs v2.2, the reload-storm fix).
        #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
        let reload_snapshot = if reload {
            vfs.watch_root()
                .map(ReloadSnapshot::capture)
                .unwrap_or_default()
        } else {
            Default::default()
        };

        // Armed with the heap after `_init` ran — the first honest
        // low-water sample the session has. The frame loop ticks it every
        // frame from there (session/frame.rs).
        let gc_guard = crate::core::lua::HeapGuard::new((lua.used_memory() / 1024) as f64);

        Ok(Self {
            rt,
            sprites,
            images,
            recolor,
            font,
            user_font,
            lua,
            usagi_tbl,
            update,
            draw,
            tick_run,
            stepper: super::FixedStepper::new(),
            draw_alpha: None,
            splash: crate::core::splash::Splash::new(),
            splash_logo: None,
            console,
            debug_overlay: super::DebugOverlay::Off,
            profiler_snap: crate::core::diag::ProfilerSnapshot::default(),
            console_key_code,
            sections: (0.0, 0.0),
            targets,
            sprite_shaders,
            chain_temps: Vec::new(),
            screen_pixels,
            screen_px_used,
            screen_px_ttl: 0,
            audio,
            sfx,
            music,
            last_error,
            display_logged: false,
            last_window: (0, 0),
            config,
            elapsed,
            fx,
            effects,
            buses,
            last_clear: last_clear_rc,
            pause: PauseMenu::new(),
            input_bridge,
            gamepad_probe: input::GamepadProbe::new(),
            axis_edges,
            touch_tracker,
            touch_overlay,
            input_swallow: input::InputSwallow::new(),
            focus_paused: false,
            #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
            recorder: Recorder::new(gif_length),
            #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
            captures_dir: crate::features::capture::default_captures_dir(),
            #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
            capture_prefix,
            settings,
            keymap,
            pad_map,
            menu_items,
            fullscreen_state,
            lua_quit_requested,
            game_id,
            should_quit: false,
            dev,
            shader,
            vfs,
            reload,
            #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
            reload_watcher,
            #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
            pending_lua: std::collections::BTreeSet::new(),
            #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
            reload_snapshot,
            diag: crate::core::diag::Sampler::new(),
            gc_guard,
            thread,
            rl,
        })
    }

    /// Installs every persistent API on `lua` via the same shared helpers as
    /// `Session::new`, so boot and the hard-reset rebuild can't drift.
    pub(super) fn install_apis(&self, lua: &Lua) -> crate::Result<()> {
        install_core_apis(lua, self.dev, &self.vfs, &self.menu_items)?;
        let gfx_tbl: LuaTable = lua.globals().get("gfx")?;
        install_game_apis(
            lua,
            self.user_font,
            &self.console,
            self.dev,
            &self.targets,
            &self.sprite_shaders,
            &self.input_bridge,
            &self.game_id,
            &self.sfx,
            &self.music,
            &self.shader,
            &self.effects,
            &self.buses,
            &self.fullscreen_state,
            &self.lua_quit_requested,
            &self.config,
            &gfx_tbl,
            &self.sprites,
            &self.images,
            &self.recolor,
            &self.screen_pixels,
            &self.screen_px_used,
            &self.last_clear,
            &self.elapsed,
            &self.fx,
            &self.thread,
        )
    }
}
