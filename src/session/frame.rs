//! session/frame.rs (v1.7)
//!
//! One frame, top to bottom: quit guard, gamepad probe, reload, recolor tick,
//! fullscreen reconcile, hotkeys, dt clamp, focus gate, pause transition, input
//! sample + swallow, axis snapshot, cursor, elapsed, music, update/draw, shader
//! drain, recorder, pixel snapshot, blit + overlays, diagnostics.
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
        let capture_swallow = self.pause.open || self.pause.just_closed();
        self.input_swallow.update(&sampled, capture_swallow);
        self.input_swallow.apply(&mut sampled);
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
        if self.pause.just_opened() {
            self.music.borrow_mut().pause();
        }
        if self.pause.just_closed() && !self.focus_paused {
            self.music.borrow_mut().resume();
        }
        self.music.borrow_mut().update();
        if self.pause.open {
            self.run_draw(dt, fps);
            self.draw_paused(&menu_labels);
        } else if self.focus_paused {
            self.run_draw(dt, fps);
        } else {
            self.effects.borrow_mut().tick(dt);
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
            self.run_draw(dt, fps);
        }
        self.shader
            .borrow_mut()
            .apply_pending(&mut self.rl, &self.thread, self.vfs.as_ref());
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
        self.blit_and_overlay(screen_w, screen_h);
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
        let Self {
            rl,
            thread,
            rt,
            draw,
            last_error,
            show_fps,
            font,
            ..
        } = self;
        let mut d_rt = rl.begin_texture_mode(thread, rt);
        begin_rt_blend();
        let draw_ptr = &mut d_rt as *mut _ as *mut _;
        {
            let _guard = crate::core::draw_context::DrawScope::set(draw_ptr);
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
        if *show_fps {
            d_rt.draw_text_ex(
                font,
                &format!("FPS: {}", fps),
                Vector2::new(0.0, 0.0),
                crate::core::assets::font::MONOGRAM_SIZE as f32,
                0.0,
                Color::GREEN,
            );
        }
        end_rt_blend();
    }

    /// Blits the game RT to the window over a true-black background, then draws
    /// the error overlay outside the shader scope so it isn't warped.
    fn blit_and_overlay(&mut self, screen_w: i32, screen_h: i32) {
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
            let mut sm = self.shader.borrow_mut();
            if let Some(shader) = sm.active_shader_mut() {
                let mut s = d.begin_shader_mode(shader);
                draw_render_target(
                    &mut s,
                    &mut self.rt,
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
                    &mut self.rt,
                    screen_w,
                    screen_h,
                    res,
                    self.config.pixel_perfect,
                    self.config.screen_fit,
                    shake,
                    rotation,
                );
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
}
