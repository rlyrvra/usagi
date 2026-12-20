//! core/splash.rs (v1.0)
//!
//! The boot splash (0002 "additions" row, docs/0003 P2.12): an animated
//! "MADE WITH USAGI ENGINE" gate before the game's first frame. Owned by the
//! session as a plain field; the frame loop checks it before the pause menu
//! and the update/draw path, so while it plays the game simply does not run
//! yet — no `_update`/`_draw`, no tick seam, no pause menu, no recorder.
//!
//! Timing is wall-clock (the raw clamped frame dt, never scaled dt): the
//! splash plays at real speed even under `effect.slow_mo`, matching the
//! transition's rule. Any input skips straight to the fade-out — the skip is
//! edge-based (a press, not a hold) and reads the same snapshot Lua sees.
//!
//! Choreography (seconds, reference resolution 320x180; the draw glue scales
//! by the real resolution):
//! - 0.00-0.45 logo hop: one parabolic arc, 12 game-px peak, landing squash
//!   0.45-0.60 (y-scale dips to 0.85 and back)
//! - 0.20-0.55+ logo alpha ramps in over the first 0.2 s, holds
//! - 0.55-0.95 "MADE WITH" / "USAGI ENGINE" fade in under the logo
//! - 1.30-1.80 everything fades out; 1.80 deactivates and the game starts
//!
//! Pure math lives here (unit-tested in `tests.rs`); the draw glue is
//! `session/frame.rs::run_splash_frame` — same split as `effect.rs` /
//! `run_draw`. Colors are the engine's built-in Pico-8 slots via
//! `engine_color`, so a game's `palette.png` cannot warp the splash.

/// One boot splash. Created active at session construction; `tick`/`skip`
/// advance it, the frame loop stops consulting it once `active()` is false.
/// F5 deliberately does NOT reset it (session lifetime, not VM lifetime):
/// the splash plays once per launch, a hard reset behind it re-runs `_init`
/// without replaying the branding.
#[derive(Debug, Clone, Copy)]
pub struct Splash {
    /// Elapsed wall-clock seconds since the splash started.
    t: f32,
    active: bool,
}

impl Splash {
    /// Logo alpha ramp-in duration.
    pub const FADE_IN: f32 = 0.20;
    /// The hop lands here (parabola from 0 to this).
    pub const HOP: f32 = 0.45;
    /// Landing squash window end (`HOP..SQUASH_END` compresses y-scale).
    pub const SQUASH_END: f32 = 0.60;
    /// Text fade-in starts.
    pub const TEXT_START: f32 = 0.55;
    /// Text is fully in here.
    pub const TEXT_IN: f32 = 0.95;
    /// The whole splash begins fading out.
    pub const FADE_START: f32 = 1.30;
    /// Total duration; inactive at and past this.
    pub const TOTAL: f32 = 1.80;
    /// Hop arc height at the reference resolution, in game pixels.
    pub const HOP_HEIGHT: f32 = 12.0;
    /// Deepest y-scale during the landing squash.
    pub const SQUASH_MIN: f32 = 0.85;

    pub fn new() -> Self {
        Self {
            t: 0.0,
            active: true,
        }
    }

    /// Advances by real (unscaled) dt and deactivates at `TOTAL`.
    pub fn tick(&mut self, dt: f32) {
        self.t += dt.max(0.0);
        if self.t >= Self::TOTAL {
            self.active = false;
        }
    }

    /// Any-input skip: jump to the fade-out so the branding still lands
    /// gracefully instead of hard-cutting. No-op once already fading.
    pub fn skip(&mut self) {
        if self.active && self.t < Self::FADE_START {
            self.t = Self::FADE_START;
        }
    }

    pub fn active(&self) -> bool {
        self.active
    }

    /// Elapsed seconds. Test/diagnostic visibility: the draw glue reads the
    /// choreography getters, not the raw clock.
    #[cfg(test)]
    pub(crate) fn t(&self) -> f32 {
        self.t
    }

    /// The out-phase fraction 0..1: 0 before `FADE_START`, 1 at `TOTAL`.
    /// Both alphas multiply by `(1 - fade)` so text and logo share one exit.
    fn fade(&self) -> f32 {
        if self.t <= Self::FADE_START {
            0.0
        } else {
            ((self.t - Self::FADE_START) / (Self::TOTAL - Self::FADE_START)).min(1.0)
        }
    }

    /// Logo alpha 0..255: ramps in over `FADE_IN`, holds, fades with the
    /// shared out-phase.
    pub fn logo_alpha(&self) -> u8 {
        let a = if self.t < Self::FADE_IN {
            self.t / Self::FADE_IN
        } else {
            1.0
        };
        ((a * (1.0 - self.fade()) * 255.0).round().clamp(0.0, 255.0)) as u8
    }

    /// Text alpha 0..255: invisible until `TEXT_START`, ramps to full at
    /// `TEXT_IN`, fades with the shared out-phase.
    pub fn text_alpha(&self) -> u8 {
        let a = if self.t < Self::TEXT_START {
            0.0
        } else if self.t < Self::TEXT_IN {
            (self.t - Self::TEXT_START) / (Self::TEXT_IN - Self::TEXT_START)
        } else {
            1.0
        };
        ((a * (1.0 - self.fade()) * 255.0).round().clamp(0.0, 255.0)) as u8
    }

    /// Hop arc offset in game pixels at the reference resolution (negative
    /// = up). Zero outside the hop window: a clean parabola from rest to
    /// rest, peak `-HOP_HEIGHT` at the midpoint.
    pub fn hop_offset(&self) -> f32 {
        if self.t >= Self::HOP {
            return 0.0;
        }
        let u = (self.t / Self::HOP).clamp(0.0, 1.0);
        -Self::HOP_HEIGHT * 4.0 * u * (1.0 - u)
    }

    /// Landing squash as a y-scale multiplier: 1.0 except inside the
    /// `HOP..SQUASH_END` window, where a half-sine dips to `SQUASH_MIN` and
    /// back — the logo reads as landing, not stopping.
    pub fn squash(&self) -> f32 {
        if self.t < Self::HOP || self.t >= Self::SQUASH_END {
            return 1.0;
        }
        let u = (self.t - Self::HOP) / (Self::SQUASH_END - Self::HOP);
        1.0 - (1.0 - Self::SQUASH_MIN) * (std::f32::consts::PI * u).sin()
    }

    /// Idle float after landing, in game pixels at the reference resolution:
    /// a slow, small sine so the hold does not read as a frozen frame.
    /// Zero during the hop (the parabola owns the motion) and shrunk to
    /// nothing by the shared fade (the caller multiplies by alpha).
    pub fn bob(&self) -> f32 {
        if self.t < Self::HOP {
            return 0.0;
        }
        ((self.t - Self::HOP) * std::f32::consts::TAU * 0.8).sin()
    }
}

impl Default for Splash {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
