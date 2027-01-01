//! session/frame.rs (v1.7)
//!
//! One frame, top to bottom: quit guard, gamepad probe, reload, recolor tick,
//! fullscreen reconcile, hotkeys, dt clamp, focus gate, boot splash gate,
//! pause transition, input sample + swallow, axis snapshot, cursor, elapsed,
//! music, update/draw, shader drain, recorder, pixel snapshot, blit +
//! overlays, diagnostics.
//!
//! Ordering is load-bearing:
//! - The swallow mask is captured while the pause menu is open or just closed
//!   and applied before the snapshot reaches Lua, so a menu-exit press never
//!   leaks into `_update`.
//! - `axis_edges.snapshot` runs *after* this frame's pressed/released reads.
//! - Effects tick with real dt; only `_update` sees scaled dt, and hitstop gates
//!   it entirely. `_draw` always runs, including under pause and focus loss.
//! - Shader requests drain after `_draw`, before the blit. The recorder and the
//!   pixel snapshot read the finished RT; the blit is last.
//!
//! Never call `window_should_close` on emscripten: raylib's web backend
//! implements it as `emscripten_sleep(12)`, burning most of a 60 Hz budget and
//! making this frame an Asyncify suspension ancestor. The browser owns window
//! lifecycle; quit flows through the explicit flags.
//!
//! `run_draw` enters texture mode, then hands the borrow to the persistent gfx
//! closures through `DrawScope`. The guard drops before the overlay draws touch
//! the handle directly, so no stale pointer outlives the Lua call.
//!
//! Shake moves only the blit's destination rect, never the RT contents, so the
//! error overlay stays steady. It is suppressed while the pause menu is open.

use super::Session;
use super::helpers::{begin_rt_blend, end_rt_blend};
use crate::core::effect::TransitionOverlay;
use crate::core::input;
use crate::core::lua::record_err;
use crate::core::palette::color;
use crate::core::platform::render::{draw_error_overlay, draw_render_target, game_view_transform};
use sola_raylib::prelude::*;

/// Cap per-frame dt so a stalled loop (backgrounded tab, laptop sleep, debugger
/// pause) resumes with one normal step instead of a huge jump.
const MAX_FRAME_DT: f32 = 0.1;

/// Fixed-timestep cap (P2.11): max `_update` steps per rendered frame when
/// `config.fixed_update` is set. Bounds the spiral of death: a pathological
/// frame drops the remainder (logged once per overrun episode) instead of
/// stalling the loop.
pub(super) const MAX_STEPS: u32 = 5;

/// Frames of GPU→CPU readback to keep running after the last `gfx.get_px` call.
/// 600 frames is 10s at 60Hz — long enough that menus, scene transitions, and
/// pause-resume never gap, short enough that a game abandoning `get_px` stops
/// paying readback within 10s. On expiry the snapshot is dropped so a resumed
/// `get_px` returns nils (the "no snapshot yet" contract) instead of stale
/// data from before the gap.
const SCREEN_PX_TTL_FRAMES: u64 = 600;

impl Session {
    /// Runs a single frame. Returns false when the session should stop; on web
    /// the return value is ignored, since the browser owns the loop's lifetime.
    pub(super) fn frame(&mut self) -> bool {
        // Web: see header — window_should_close sleeps.
        #[cfg(not(target_os = "emscripten"))]
        let window_closed = self.rl.window_should_close();
        #[cfg(target_os = "emscripten")]
        let window_closed = false;
        if window_closed || self.should_quit || self.lua_quit_requested.get() {
            return false;
        }
        self.gamepad_probe.poll(&self.rl);
        if self.reload {
            // No filesystem watcher on the web/Android runtimes; their
            // bundles are immutable so there is nothing to reload.
            #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
            self.maybe_reload_assets();
        }
        self.recolor.borrow_mut().tick();
        self.apply_lua_fullscreen_request();
        self.handle_global_shortcuts();
        let dt = self.rl.get_frame_time().min(MAX_FRAME_DT);
        let focused = self.rl.is_window_focused();
        if self.config.pause_on_focus_lost {
            if !focused {
                if !self.pause.open && !self.focus_paused {
                    self.focus_paused = true;
                    self.music.borrow_mut().pause();
                }
            } else if self.focus_paused {
                self.focus_paused = false;
                if !self.pause.open {
                    self.music.borrow_mut().resume();
                }
            }
        } else if self.focus_paused {
            // Config disabled mid-session is unlikely, but recover cleanly.
            self.focus_paused = false;
            if !self.pause.open {
                self.music.borrow_mut().resume();
            }
        }
        // Snapshot the pause-menu labels once per frame. Used by both
        // `pause.update` here and `pause.draw` via `draw_paused` below; the
        // old code cloned twice per paused frame.
        let menu_labels = if self.pause.open {
            crate::features::menu_items::snapshot_labels(&self.menu_items)
        } else {
            Vec::new()
        };
        let virtual_actions = match self.touch_overlay.as_mut() {
            Some(overlay) => {
                let images = self.images.borrow();
                overlay.update(&self.rl, &images)
            }
            None => input::VirtualActions::default(),
        };
        if self.config.pause_menu {
            let pause_action = self.pause.update(
                &mut self.rl,
                crate::features::pause::PauseFrame {
                    settings: &self.settings,
                    maps: crate::features::pause::Maps {
                        keymap: &self.keymap,
                        pad_map: &self.pad_map,
                    },
                    menu_items: &menu_labels,
                },
                &self.axis_edges,
                virtual_actions,
                dt,
            );
            if let Some(action) = pause_action {
                self.apply_pause_action(action);
            }
        }
        if self.should_quit {
            return false;
        }
        let screen_w = self.rl.get_screen_width();
        let screen_h = self.rl.get_screen_height();
        let fps = self.rl.get_fps();
        // One-shot display/scaling diagnostic, logged once the window size has
        // settled rather than during setup.
        if !self.display_logged && self.elapsed.get() > 0.05 {
            self.display_logged = true;
            let res = self.config.resolution;
            let dpi = self.rl.get_window_scale_dpi();
            let vt = game_view_transform(
                screen_w,
                screen_h,
                res,
                self.config.pixel_perfect,
                self.config.screen_fit,
                self.settings.rotation,
            );
            crate::msg::info!(
                "display: game {}x{}, window {}x{} logical, {}x{} framebuffer, dpi {:.2}x{:.2}, pixel_perfect {:?}, fit {:?}, scale {:.2}x{:.2}",
                res.w as i32,
                res.h as i32,
                screen_w,
                screen_h,
                self.rl.get_render_width(),
                self.rl.get_render_height(),
                dpi.x,
                dpi.y,
                self.config.pixel_perfect,
                self.config.screen_fit,
                vt.scale_x,
                vt.scale_y,
            );
        }
        // Window-size change diagnostic. On Android the surface settles
        // LATE (orientation lock, inset/immersive relayouts) and raylib's
        // frozen-screen bug class made silent phantom-geometry possible:
        // every resize now logs the recomputed fit transform, so a field
        // report can be diagnosed from `adb logcat` alone.
        if self.last_window != (screen_w, screen_h) {
            let res = self.config.resolution;
            let vt = game_view_transform(
                screen_w,
                screen_h,
                res,
                self.config.pixel_perfect,
                self.config.screen_fit,
                self.settings.rotation,
            );
            crate::msg::info!(
                "display: window resized to {}x{}, game {}x{}, fit {:?}, scale {:.2}x{:.2}",
                screen_w,
                screen_h,
                res.w as i32,
                res.h as i32,
                self.config.screen_fit,
                vt.scale_x,
                vt.scale_y,
            );
            self.last_window = (screen_w, screen_h);
        }
        let prior_state = self.input_bridge.state.get();
        let mut sampled = input::InputState::sample(
            &self.rl,
            input::SampleConfig {
                res: self.config.resolution,
                pixel_perfect: self.config.pixel_perfect,
                screen_fit: self.config.screen_fit,
                rotation: self.settings.rotation,
            },
            input::SampleContext {
                keymap: &self.keymap,
                pad_map: &self.pad_map,
                axes: &self.axis_edges,
                touch: &mut self.touch_tracker,
                virtual_actions,
                prior_source: prior_state.last_source(),
                prior_pad: prior_state.last_pad(),
            },
        );
        let console_open = self.console.borrow().is_open();
        let capture_swallow = self.pause.open || self.pause.just_closed() || console_open;
        // The console owns the keys while it is open: the line editor and the
        // Ctrl+key toggle must see the RAW presses. The swallow's job is to
        // keep typed keys from Lua, not to starve the console - masking the
        // toggle key into the snapshot stripped its pressed edge before the
        // toggle or the editor ever saw it, so the console opened once and
        // could never be closed (nor typed into). `raw` is the pre-swallow
        // snapshot; the Lua bridge below still gets the swallowed one.
        let raw = sampled;
        self.input_swallow.update(&sampled, capture_swallow);
        self.input_swallow.apply(&mut sampled);
        // Console toggle (P2.4): Ctrl + the configured key, read from the RAW
        // snapshot this frame (dev builds only; the toggle is the dev gate).
        // The old path read last frame's swallowed bridge state, one frame
        // late AND edge-stripped while open. The toggle key is excluded from
        // the editor below and stripped from the Lua snapshot, so the toggle
        // press never reaches either.
        let ctrl_down = self.rl.is_key_down(KeyboardKey::KEY_LEFT_CONTROL)
            || self.rl.is_key_down(KeyboardKey::KEY_RIGHT_CONTROL);
        if self.dev
            && self.console_key_code > 0
            && raw.key_pressed(self.console_key_code)
            && ctrl_down
        {
            self.console.borrow_mut().toggle();
        }
        // The gate below must match the state the toggle just produced (the
        // opening press opens the console THIS frame).
        let console_open = self.console.borrow().is_open();
        self.input_bridge.state.set(sampled);
        // After this frame's pressed/released reads.
        self.axis_edges.snapshot(&self.rl);
        // Deferred from Lua; applied while `&mut rl` is free of the RT borrow.
        if let Some(visible) = self.input_bridge.pending_cursor.take() {
            input::set_mouse_visible(&mut self.rl, visible);
        }
        // The pad index rides the snapshot this frame just sampled.
        if let Some((strength, duration)) = self.input_bridge.pending_rumble.take()
            && let Some(pad) = self.input_bridge.state.get().last_pad()
        {
            self.rl
                .set_gamepad_vibration(pad, strength, strength, duration);
        }
        // Best-effort mirror: a script that clobbered `usagi` must not tear down
        // the session.
        self.elapsed.set(self.elapsed.get() + dt as f64);
        let _ = self.usagi_tbl.set("elapsed", self.elapsed.get());
        // Boot splash gate (P2.12): while the splash plays, the game does not
        // run yet - no pause menu, no `_update`/`_draw`, no tick seam, no
        // recorder, no readback. Input IS sampled above: any press skips.
        // `usagi.elapsed` keeps ticking (wall-clock, as documented); the game
        // loop's dt starts fresh when the gate opens.
        if self.config.splash && self.splash.active() {
            return self.run_splash_frame(dt, screen_w, screen_h);
        }
        if self.pause.just_opened() {
            self.music.borrow_mut().pause();
        }
        if self.pause.just_closed() && !self.focus_paused {
            self.music.borrow_mut().resume();
        }
        self.music.borrow_mut().update();
        if console_open {
            // The console gate (P2.4): _update is paused (same gate as the
            // pause menu; hitstop semantics unchanged), _draw keeps running
            // so the world stays visually alive behind the buffer. Typed
            // keys were sampled above; feed the RAW snapshot to the line
            // editor here (the swallow masks them from Lua, not from the
            // console) and run the eval seam. The console key itself is
            // never a character: it belongs to the toggle.
            let console_key = self.console_key_code;
            let submitted = self
                .console
                .borrow_mut()
                .handle_keys(|code| code != console_key && raw.key_pressed(code));
            if let Some(line) = submitted {
                self.console_eval(&line);
            }
            self.run_draw(dt, fps);
        } else if self.pause.open {
            self.run_draw(dt, fps);
            self.draw_paused(&menu_labels);
        } else if self.focus_paused {
            self.run_draw(dt, fps);
        } else {
            let update_t = std::time::Instant::now();
            self.effects.borrow_mut().tick(dt);
            // Duck ramp (P2.2): wall-clock like the other real-time effects;
            // re-apply into the libraries only when a level actually moved.
            if self.buses.borrow_mut().tick(dt) {
                let b = self.buses.borrow();
                let sfx_level = b.level(crate::core::assets::audio::buses::Bus::Sfx);
                let music_level = b.level(crate::core::assets::audio::buses::Bus::Music);
                drop(b);
                self.sfx.borrow_mut().apply_bus(sfx_level);
                self.music.borrow_mut().apply_bus(music_level);
            }
            let frozen = self.effects.borrow().frozen();
            let scaled_dt = dt * self.effects.borrow().time_scale();
            if !frozen {
                match self.config.fixed_update {
                    // Fixed timestep (P2.11, opt-in): `_update` runs N times
                    // per rendered frame with the constant step dt; the
                    // subsystem seam steps with it (timer.after(2) is 120
                    // steps at 1/60 regardless of frame rate). _draw gets
                    // the leftover fraction for interpolation. Unset = the
                    // historical variable-dt path, bit-for-bit.
                    Some(step) => {
                        let (steps, alpha, overran) = self.stepper.advance(scaled_dt, step);
                        for _ in 0..steps {
                            self.run_subsystem_ticks(step);
                            self.run_update(step);
                        }
                        if self.stepper.overrun_log_due(overran) {
                            crate::msg::warn!(
                                "fixed_update: dropped the frame remainder (ran {steps} x {step:.4}s after a {dt:.4}s frame; MAX_STEPS = {MAX_STEPS})"
                            );
                        }
                        self.draw_alpha = Some(alpha);
                    }
                    None => {
                        // Engine-shipped Lua subsystems tick with the same
                        // scaled dt `_update` receives, immediately before
                        // it, and skip under hitstop together with it
                        // (session/mod.rs `tick_run`).
                        self.run_subsystem_ticks(scaled_dt);
                        self.run_update(scaled_dt);
                        self.draw_alpha = None;
                    }
                }
            }
            self.sections.0 = update_t.elapsed().as_secs_f32() * 1000.0;
            let draw_t = std::time::Instant::now();
            self.run_draw(dt, fps);
            self.sections.1 = draw_t.elapsed().as_secs_f32() * 1000.0;
        }
        self.shader
            .borrow_mut()
            .apply_pending(&mut self.rl, &self.thread, self.vfs.as_ref());
        // Render-target creation drain (P3.1): same discipline as the shader
        // manager's pending loads - the frame loop owns &mut rl.
        let created = self
            .targets
            .borrow_mut()
            .apply_pending(&mut self.rl, &self.thread);
        for name in &created {
            crate::msg::info!("target '{name}' created");
        }
        // Per-sprite shader load drain (P3.3): same discipline.
        let sprite_loaded = self.sprite_shaders.borrow_mut().apply_pending(
            &mut self.rl,
            &self.thread,
            self.vfs.as_ref(),
        );
        for name in &sprite_loaded {
            crate::msg::info!("sprite shader '{name}' loaded");
        }
        // Recorder/captures are desktop-only; the Android bundle is
        // immutable (no dev mode) and there is no captures dir.
        #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
        if self.is_recorder_enabled() {
            self.recorder
                .capture(&self.rt, dt, self.config.resolution, self.config.gif_length);
        }
        // TTL-gated readback. `get_px` sets the latch; consuming it here
        // starts (or refreshes) the TTL. While the TTL is hot, readback runs
        // every frame so a `get_px` at frame N still sees frame N-1's content.
        // When the TTL expires, the snapshot is dropped so a resumed `get_px`
        // returns nils instead of stale pixels from before the gap.
        if self.screen_px_used.get() {
            self.screen_px_used.set(false);
            self.screen_px_ttl = SCREEN_PX_TTL_FRAMES;
        }
        if self.screen_px_ttl > 0 {
            *self.screen_pixels.borrow_mut() =
                crate::core::pixels::Pixels::from_render_texture(&self.rt);
            self.screen_px_ttl -= 1;
        } else if self.screen_pixels.borrow().is_some() {
            *self.screen_pixels.borrow_mut() = None;
        }
        let blit_t = std::time::Instant::now();
        self.blit_and_overlay(screen_w, screen_h);
        // P2.9: assemble the profiler snapshot (sections + drained counters).
        // One-frame-old by the time the next overlay draws it, like FPS.
        let (draw_calls, batches, gpu_dispatches, texture_binds) = self.diag.drain_counters();
        self.diag.note_counters(draw_calls, batches, texture_binds);
        let (steps, acc) = self.stepper.readout();
        self.profiler_snap = crate::core::diag::ProfilerSnapshot {
            update_ms: self.sections.0,
            draw_ms: self.sections.1,
            blit_ms: blit_t.elapsed().as_secs_f32() * 1000.0,
            draw_calls,
            batches,
            gpu_dispatches,
            texture_binds,
            fixed_steps: steps,
            fixed_acc: acc,
            lua_heap_kb: (self.lua.used_memory() / 1024) as u32,
        };
        // Heap overshoot guard: one used_memory() read + branch in the
        // healthy path; force-collects (and logs) only when the heap has
        // sustained far above its recent low-water mark. Runs after
        // everything this frame allocated so the reading is end-of-frame.
        self.gc_guard.tick(&self.lua);
        self.diag.record(dt, &self.lua);
        true
    }

    /// Pause overlay onto the RT, after `_draw`. `menu_labels` is the snapshot
    /// `frame()` already took for `pause.update`; passing it through avoids a
    /// second allocation per paused frame. The destructure keeps the borrow
    /// split local.
    fn draw_paused(&mut self, menu_labels: &[String]) {
        let family = self.input_bridge.state.get().gamepad_family();
        let last_source = self.input_bridge.state.get().last_source();
        let res = self.config.resolution;
        let Self {
            rl,
            thread,
            rt,
            pause,
            font,
            settings,
            keymap,
            pad_map,
            ..
        } = self;
        let mut d_rt = rl.begin_texture_mode(thread, rt);
        let frame = crate::features::pause::PauseFrame {
            settings,
            maps: crate::features::pause::Maps { keymap, pad_map },
            menu_items: menu_labels,
        };
        pause.draw(&mut d_rt, font, frame, family, last_source, res);
    }

    fn run_update(&mut self, dt: f32) {
        let Self {
            update, last_error, ..
        } = self;
        let Some(update_fn) = update.as_ref() else {
            return;
        };
        record_err(last_error, "_update", update_fn.call::<()>(dt));
    }

    /// Runs the engine-shipped Lua subsystems' tickers through the seam
    /// (`__usagi_tick`, installed by `setup_api`). Cached per VM like
    /// `_update`; a missing seam (never in practice — it ships with
    /// `setup_api`) or a game that clobbered the global degrades to a skip,
    /// matching the best-effort mirror rule for engine-owned globals.
    fn run_subsystem_ticks(&mut self, dt: f32) {
        let Self {
            tick_run,
            last_error,
            ..
        } = self;
        let Some(tick_fn) = tick_run.as_ref() else {
            return;
        };
        record_err(last_error, "__usagi_tick", tick_fn.call::<()>(dt));
    }

    fn run_draw(&mut self, dt: f32, fps: u32) {
        self.run_draw_alpha(dt, fps, self.draw_alpha);
    }

    /// `run_draw` with the interpolation alpha. The variable-dt path keeps
    /// today's ONE-arg `_draw(dt)` call bit-for-bit (no trailing nil); the
    /// fixed path passes `(dt, alpha)` as two args.
    fn run_draw_alpha(&mut self, dt: f32, fps: u32, alpha: Option<f32>) {
        let flash_overlay = self.effects.borrow().flash_overlay();
        let res = self.config.resolution;
        // The transition overlay is pre-computed under the same borrow as
        // the flash (one read of the effect state per frame); drawn after
        // `_draw`'s flash below, in game pixels, on the RT — captures and
        // the post shader see it, shake does not move it.
        let transition_overlay = self.effects.borrow().transition_overlay(res.w, res.h);
        // Snapshot the console state before the draw borrow (the caret and
        // open flag come from the session; the borrow ends here).
        let console_open = self.console.borrow().is_open();
        let caret_on = (self.rl.get_time() * 2.0).fract() < 1.0;
        let res = self.config.resolution;
        let Self {
            rl,
            thread,
            rt,
            draw,
            last_error,
            debug_overlay,
            profiler_snap,
            font,
            fx,
            images,
            elapsed,
            ..
        } = self;
        // `font` is `&mut &'static Font` out of the destructure; flatten it
        // so both overlay calls can take the reference by value.
        #[allow(clippy::explicit_auto_deref)]
        let font: &Font = font;
        // repr(transparent): the rs handle derefs to the raw ffi struct the
        // target stack stores as its passive return path. Copied before the
        // texture mode borrows the RT mutably.
        let main_rt_raw = **rt;
        let mut d_rt = rl.begin_texture_mode(thread, rt);
        begin_rt_blend();
        let draw_ptr = &mut d_rt as *mut _ as *mut _;
        // The usagi_shapes store empties fast (Fire lifetimes < 1.1s), so
        // the borrow here is one bool check on the common frame.
        let fx_live = !fx.borrow().is_empty();
        {
            let _guard = crate::core::draw_context::DrawScope::set(draw_ptr, main_rt_raw);
            if let Some(draw_fn) = draw.as_ref() {
                match alpha {
                    // Fixed timestep: alpha = leftover/step for
                    // prev + (curr - prev) * alpha interpolation.
                    Some(a) => {
                        record_err(last_error, "_draw", draw_fn.call::<()>((dt, a)));
                    }
                    // Variable dt: today's one-arg call, unchanged.
                    None => {
                        record_err(last_error, "_draw", draw_fn.call::<()>(dt));
                    }
                }
            }
            // usagi_shapes Fire/Follow render (docs/usagi_shapes.md): on
            // top of the game's own drawing, with the camera still live
            // (world coordinates) and before the flash/transition
            // overlays cover it. Rust-only — no Lua closure runs here.
            // Empty store = zero work (the with_draw closure never runs).
            if fx_live {
                let _ = crate::core::draw_context::with_draw(|d| {
                    fx.borrow_mut()
                        .render(d, font, &images.borrow(), elapsed.get());
                });
            }
        }
        // Overlay draws bypass the guard: no Lua closure can run here.
        if let Some((idx, alpha)) = flash_overlay {
            let mut c = color(idx);
            c.a = alpha;
            d_rt.draw_rectangle(0, 0, res.w as i32, res.h as i32, c);
        }
        if let Some(overlay) = transition_overlay {
            match overlay {
                TransitionOverlay::Fade { color_index, alpha } => {
                    let mut c = color(color_index);
                    c.a = alpha;
                    d_rt.draw_rectangle(0, 0, res.w as i32, res.h as i32, c);
                }
                TransitionOverlay::Wipe { color_index, rect } => {
                    let mut c = color(color_index);
                    c.a = 255;
                    d_rt.draw_rectangle(
                        rect.0.round() as i32,
                        rect.1.round() as i32,
                        rect.2.round() as i32,
                        rect.3.round() as i32,
                        c,
                    );
                }
                TransitionOverlay::Iris {
                    color_index,
                    center,
                    inner_r,
                } => {
                    let c = color(color_index);
                    d_rt.draw_ring(
                        Vector2::new(center.0, center.1),
                        inner_r,
                        4096.0,
                        0.0,
                        360.0,
                        72,
                        c,
                    );
                }
            }
        }
        match debug_overlay {
            super::DebugOverlay::Fps => {
                d_rt.draw_text_ex(
                    font,
                    &format!("FPS: {}", fps),
                    Vector2::new(0.0, 0.0),
                    crate::core::assets::font::MONOGRAM_SIZE as f32,
                    0.0,
                    Color::GREEN,
                );
            }
            super::DebugOverlay::Profiler => {
                let summary = self.diag.last_summary;
                crate::features::profiler::draw(&mut d_rt, profiler_snap, &summary, font, fps);
            }
            super::DebugOverlay::Off => {}
        }
        if console_open {
            // Console overlay (P2.4): after _draw, before the blit, in game
            // pixels. The caret blinks on a 500ms wall-clock cycle computed
            // above (before the draw borrow).
            crate::features::console::draw(
                &mut d_rt,
                &self.console.borrow(),
                font,
                (res.w, res.h),
                caret_on,
            );
        }
        end_rt_blend();
    }

    /// Blits the game RT to the window over a true-black background, then draws
    /// the error overlay outside the shader scope so it isn't warped.
    fn blit_and_overlay(&mut self, screen_w: i32, screen_h: i32) {
        // The shader chain runs BEFORE the window draw: both need &mut rl,
        // and the chain's final output replaces the main RT as the blit
        // source (shake and the view transform compose with the FINAL blit,
        // unchanged from the single path).
        //
        // The boot splash skips the chain: the game's post shader has not
        // received uniforms yet (its _draw has never run), so a chain pass
        // that divides by a zero uniform NaNs the whole frame black - the
        // splash must stay engine-owned branding.
        let chain_len = if self.splash.active() {
            0
        } else {
            self.shader.borrow().chain_len()
        };
        // Option<RenderTexture2D>: the chain's last output, or None (the
        // no-chain path blits the main RT below).
        let chain_src = if chain_len > 0 {
            self.run_shader_chain(chain_len, self.config.resolution)
        } else {
            None
        };
        let shake = if self.pause.open {
            (0.0, 0.0)
        } else {
            self.effects.borrow_mut().shake_offset()
        };
        let mut d = self.rl.begin_drawing(&self.thread);
        d.clear_background(Color::BLACK);
        let res = self.config.resolution;
        let rotation = self.settings.rotation;
        // Fill the unshaken viewport with the last `gfx.clear` color so the
        // strips exposed by the shifted RT read as the game's background.
        // Letterbox bars stay black.
        if shake != (0.0, 0.0) {
            let vt = game_view_transform(
                screen_w,
                screen_h,
                res,
                self.config.pixel_perfect,
                self.config.screen_fit,
                rotation,
            );
            // Stretch fills the window; letterbox/cover center a scaled
            // footprint (cover's can overflow the window).
            let (rect_x, rect_y, foot_w, foot_h) = if self.config.screen_fit
                == crate::config::ScreenFit::Stretch
            {
                (0, 0, screen_w, screen_h)
            } else {
                let (fw, fh) = crate::core::platform::render::footprint(res, vt.scale(), rotation);
                (
                    vt.top_left_x as i32,
                    vt.top_left_y as i32,
                    fw as i32,
                    fh as i32,
                )
            };
            d.draw_rectangle(rect_x, rect_y, foot_w, foot_h, color(self.last_clear.get()));
        }
        {
            if let Some(final_tex) = chain_src {
                // The chain's last output replaces the main RT as the blit
                // source (a passive texture handle; forgotten right after
                // the draw - the temps own the unload).
                draw_render_target(
                    &mut d,
                    &final_tex,
                    screen_w,
                    screen_h,
                    res,
                    self.config.pixel_perfect,
                    self.config.screen_fit,
                    shake,
                    rotation,
                );
            } else {
                // Passive handle over the main RT's texture: repr-
                // transparent read + rewrap; forgotten after the draw (the
                // session's rt owner does the unload).
                let main_tex = unsafe {
                    let raw: ffi::RenderTexture2D =
                        std::ptr::read(&self.rt as *const RenderTexture2D as *const _);
                    Texture2D::from_raw(raw.texture)
                };
                let mut sm = self.shader.borrow_mut();
                // Splash frames skip the single post shader too (same zero-
                // uniform NaN hazard as the chain gate above).
                let single = if self.splash.active() {
                    None
                } else {
                    sm.active_shader_mut()
                };
                if let Some(shader) = single {
                    let mut s = d.begin_shader_mode(shader);
                    draw_render_target(
                        &mut s,
                        &main_tex,
                        screen_w,
                        screen_h,
                        res,
                        self.config.pixel_perfect,
                        self.config.screen_fit,
                        shake,
                        rotation,
                    );
                } else {
                    draw_render_target(
                        &mut d,
                        &main_tex,
                        screen_w,
                        screen_h,
                        res,
                        self.config.pixel_perfect,
                        self.config.screen_fit,
                        shake,
                        rotation,
                    );
                }
                std::mem::forget(main_tex);
            }
        }
        if let Some(ref err) = self.last_error {
            draw_error_overlay(&mut d, self.font, err, screen_w, screen_h);
        }
        if let Some(overlay) = &self.touch_overlay {
            let images = self.images.borrow();
            overlay.draw(&mut d, &images);
        }
    }

    /// The shader-chain blit loop (P3.2): sequential full-screen passes over
    /// ping-ponged intermediates at the game resolution. Pass i reads the
    /// previous output (the main RT for pass 0) and writes an intermediate
    /// (or, for the last pass, the RT the caller blits to screen - the final
    /// output lands in a temp either way; the blit picks it up). Uniforms
    /// drained at apply_pending per pass; shake and the view transform
    /// compose with the FINAL screen blit, unchanged from the single path.
    fn run_shader_chain(
        &mut self,
        chain_len: usize,
        res: crate::config::Resolution,
    ) -> Option<Texture2D> {
        // Ensure the intermediate pool exists. The pool holds the rs owner
        // handles (unload-on-drop, declared before rl); each pass reads and
        // writes through passive ffi copies (repr(transparent)).
        while self.chain_temps.len() < chain_len {
            match self
                .rl
                .load_render_texture(&self.thread, res.w as u32, res.h as u32)
            {
                Ok(tex) => {
                    tex.texture()
                        .set_texture_filter(&self.thread, TextureFilter::TEXTURE_FILTER_POINT);
                    self.chain_temps.push(tex);
                }
                Err(e) => {
                    crate::msg::err!("shader chain: intermediate creation failed: {e}");
                    return None;
                }
            }
        }
        // The source is tracked by slot: None = the main RT, Some(i) =
        // intermediate i (the previous pass's output). The rs owners stay in
        // the temps vec / the session field, which own the unload.
        let mut src_slot: Option<usize> = None;
        for i in 0..chain_len {
            let mut sm = self.shader.borrow_mut();
            let Some(shader) = sm.chain_pass(i) else {
                break;
            };
            let shader_ptr = shader as *mut Shader;
            // repr(transparent): read the ffi struct out of the owner (a
            // passive copy - the rs owner keeps its unload-on-drop).
            let (rt_w, rt_h, rt_tex): (i32, i32, ffi::Texture2D) = match src_slot {
                Some(idx) => {
                    let o = &self.chain_temps[idx];
                    let raw: ffi::RenderTexture2D =
                        unsafe { std::ptr::read(o as *const RenderTexture2D as *const _) };
                    (raw.texture.width, raw.texture.height, raw.texture)
                }
                None => {
                    let raw: ffi::RenderTexture2D =
                        unsafe { std::ptr::read(&self.rt as *const RenderTexture2D as *const _) };
                    (raw.texture.width, raw.texture.height, raw.texture)
                }
            };
            let (src_w, src_h) = (rt_w as f32, rt_h as f32);
            let src_tex_raw = rt_tex;
            drop(sm);
            unsafe {
                // repr(transparent): the owner derefs to the raw ffi struct
                // BeginTextureMode takes; the borrow is short-lived.
                let dst_owner = &mut self.chain_temps[i];
                let mut dst_raw = **dst_owner;
                let (dst_w, dst_h) = (dst_raw.texture.width as f32, dst_raw.texture.height as f32);
                let mut d = self.rl.begin_texture_mode(&self.thread, &mut dst_raw);
                let mut s = d.begin_shader_mode(&mut *shader_ptr);
                // Full-screen copy: src texture over dst's full extent. The
                // Texture2D handle is built raw and forgotten - dropping it
                // would unload a texture the temps own.
                let src_handle = Texture2D::from_raw(src_tex_raw);
                s.draw_texture_pro(
                    &src_handle,
                    Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: src_w,
                        height: src_h,
                    },
                    Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: dst_w,
                        height: dst_h,
                    },
                    Vector2::new(0.0, 0.0),
                    0.0,
                    Color::WHITE,
                );
                std::mem::forget(src_handle);
            }
            // The next pass reads what this pass wrote.
            src_slot = Some(i);
        }
        // The final output slot, returned as a PASSIVE Texture2D handle
        // (raw, built via from_raw): the owner in the temps vec keeps the
        // unload, so the caller must forget this handle after the blit
        // (dropping it would unload the chain's output mid-session).
        src_slot.map(|i| {
            let o = &self.chain_temps[i];
            let raw: ffi::RenderTexture2D =
                unsafe { std::ptr::read(o as *const RenderTexture2D as *const _) };
            unsafe { Texture2D::from_raw(raw.texture) }
        })
    }

    /// The console eval seam (P2.4): delegates to the free-standing
    /// `features::console::eval` so headless tests drive the exact
    /// production path.
    fn console_eval(&mut self, line: &str) {
        crate::features::console::eval(&self.lua, &self.console, line);
    }

    /// One splash frame (P2.12): tick or skip, draw the choreography onto the
    /// RT in game pixels (crisp through the normal blit; captures and the
    /// post shader see it too), then run the post-frame tail minus the parts
    /// the game owns: no recorder (captures start with the game), no readback
    /// snapshot (no Lua ran; a `get_px` latched by `_init` stays pending until
    /// the gate opens). Errors surface through the blit's overlay like any
    /// frame - a broken `_init` is visible behind the fade.
    fn run_splash_frame(&mut self, dt: f32, screen_w: i32, screen_h: i32) -> bool {
        // Skip on any input (edge-based, the same snapshot Lua would read);
        // otherwise advance with the raw clamped frame dt (wall clock - the
        // splash plays at real speed under slow-mo, matching the transition).
        if self.input_bridge.state.get().any_pressed() {
            self.splash.skip();
        } else {
            self.splash.tick(dt);
        }
        if self.splash.active() {
            let res = self.config.resolution;
            // Lazy logo decode: the embedded 16x16 icon, POINT-filtered, one
            // texture per session. Failure is non-fatal (text-only splash).
            if self.splash_logo.is_none()
                && let Ok(img) =
                    Image::load_image_from_mem(".png", crate::core::platform::icon::ICON_PNG)
                && let Ok(tex) = self.rl.load_texture_from_image(&self.thread, &img)
            {
                tex.set_texture_filter(&self.thread, TextureFilter::TEXTURE_FILTER_POINT);
                self.splash_logo = Some(tex);
            }
            let logo_a = self.splash.logo_alpha();
            let text_a = self.splash.text_alpha();
            let hop = self.splash.hop_offset();
            let squash = self.splash.squash();
            let bob = self.splash.bob();
            // Scale the choreography with the resolution: the logo is 16px
            // source art; the reference height is 180 game pixels. Text sizes
            // stay integer multiples of the font's native size so the pixel
            // font stays crisp.
            let logo_px = ((res.w / 80.0).round().max(2.0) * 16.0).min(res.h * 0.4);
            let unit = (res.h / 180.0).max(1.0);
            let logo_cx = res.w / 2.0;
            let logo_cy = res.h * 0.40 + (hop + bob) * unit;
            let text_unit = ((logo_px / 64.0).round() as i32).max(1) as f32;
            let made_size = crate::core::assets::font::MONOGRAM_SIZE as f32 * text_unit;
            let title_size = made_size * 2.0;
            let line1_y = res.h * 0.62;
            let line2_y = line1_y + made_size * 1.5;
            let Self {
                rl,
                thread,
                rt,
                splash_logo,
                font,
                ..
            } = self;
            // `font` is `&mut &'static Font` out of the destructure; flatten
            // it so both draw_text_ex calls can take the reference by value.
            #[allow(clippy::explicit_auto_deref)]
            let font: &Font = font;
            let mut d_rt = rl.begin_texture_mode(thread, rt);
            begin_rt_blend();
            d_rt.clear_background(Color::BLACK);
            if logo_a > 0
                && let Some(tex) = splash_logo.as_ref()
            {
                // Center-origin dest rect: the landing squash scales around
                // the middle, not the corner.
                let dst_w = logo_px;
                let dst_h = logo_px * squash;
                d_rt.draw_texture_pro(
                    tex,
                    Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: tex.width as f32,
                        height: tex.height as f32,
                    },
                    Rectangle {
                        x: logo_cx,
                        y: logo_cy,
                        width: dst_w,
                        height: dst_h,
                    },
                    Vector2::new(dst_w / 2.0, dst_h / 2.0),
                    0.0,
                    Color::new(255, 255, 255, logo_a),
                );
            }
            if text_a > 0 {
                let made = "MADE WITH";
                let title = "USAGI ENGINE";
                let m1 = font.measure_text(made, made_size, 0.0);
                let m2 = font.measure_text(title, title_size, 0.0);
                d_rt.draw_text_ex(
                    font,
                    made,
                    Vector2::new((res.w - m1.x) / 2.0, line1_y),
                    made_size,
                    0.0,
                    Color::new(194, 195, 199, text_a),
                );
                d_rt.draw_text_ex(
                    font,
                    title,
                    Vector2::new((res.w - m2.x) / 2.0, line2_y),
                    title_size,
                    0.0,
                    Color::new(255, 255, 255, text_a),
                );
            }
            end_rt_blend();
        }
        self.shader
            .borrow_mut()
            .apply_pending(&mut self.rl, &self.thread, self.vfs.as_ref());
        self.blit_and_overlay(screen_w, screen_h);
        self.gc_guard.tick(&self.lua);
        self.diag.record(dt, &self.lua);
        true
    }
}
