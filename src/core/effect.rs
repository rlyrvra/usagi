//! core/effect.rs (v4.1)
//!
//! Engine juice: hitstop, screen shake, flash, slow motion, and the
//! scene `transition`. Owned by the session as `Rc<RefCell<Effects>>`; the
//! Lua `effect.*` API mutates that cell.
//!
//! Stacking rule, the four timers: longest duration wins, latest magnitude
//! wins. Spam-calling is safe and yields the union of the calls. The
//! transition is NOT stacked: a new `effect.transition` replaces the one in
//! flight (scene switches are intentional, not additive).
//!
//! Timing: `tick` takes real wall-clock dt, never scaled dt — the
//! transition plays at real time so a slow-mo scene switch still finishes.
//! Hitstop gates `_update` only — `_draw` and effect decay keep running, so
//! a long hitstop still expires on schedule.
//!
//! Shake offsets are in *game pixels* and are applied to the RT blit, not to
//! the RT contents. Flash alpha decays linearly from 255 to 0. The
//! transition draws after `_draw`, in game pixels, on the RT (so captures
//! and the post shader see it).

/// Scene transition kinds. `Wipe*` names the direction the cover ENTERS
/// from: `WipeLeft` slides in from the right edge moving left (the scene
/// reads as wiping to the left), `WipeUp` enters from the bottom edge
/// moving up. The out phase continues the same motion, revealing behind
/// the edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionKind {
    Fade,
    WipeLeft,
    WipeRight,
    WipeUp,
    WipeDown,
    Iris,
}

impl TransitionKind {
    /// Parses the Lua `kind` string; the error names the valid set.
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "fade" => Ok(Self::Fade),
            "wipe_left" => Ok(Self::WipeLeft),
            "wipe_right" => Ok(Self::WipeRight),
            "wipe_up" => Ok(Self::WipeUp),
            "wipe_down" => Ok(Self::WipeDown),
            "iris" => Ok(Self::Iris),
            _ => Err(format!(
                "kind must be one of fade, wipe_left, wipe_right, wipe_up, wipe_down, iris, got '{s}'"
            )),
        }
    }
}

/// One in-flight scene transition. `seconds` is the per-phase duration
/// (in = out = `phase_dur`); total time = `phase_dur * 2 + hold`.
#[derive(Debug, Clone, Copy)]
pub struct Transition {
    pub kind: TransitionKind,
    pub color_index: i32,
    pub t: f32,
    pub phase_dur: f32,
    pub hold: f32,
    /// Iris center in game pixels; `None` resolves to the screen center at
    /// draw time (the API layer does not know the resolution).
    pub iris: Option<(f32, f32)>,
}

impl Transition {
    /// True during the hold window: the screen is fully covered, so the
    /// game can swap scenes underneath without a visible pop.
    pub fn covered(&self) -> bool {
        self.t >= self.phase_dur && self.t < self.phase_dur + self.hold + f32::EPSILON
    }

    /// Coverage fraction 0..1 for the geometric kinds (wipes, iris).
    /// In-phase ramps 0 -> 1; hold stays 1; out ramps 1 -> 0.
    fn coverage(&self) -> f32 {
        if self.t < self.phase_dur {
            (self.t / self.phase_dur).min(1.0)
        } else if self.t < self.phase_dur + self.hold {
            1.0
        } else {
            (1.0 - (self.t - self.phase_dur - self.hold) / self.phase_dur).max(0.0)
        }
    }

    /// Fade alpha 0..255 for the fade kind.
    fn fade_alpha(&self) -> u8 {
        ((self.coverage() * 255.0).round().clamp(0.0, 255.0)) as u8
    }
}

/// The draw-side description of the transition overlay for one frame.
/// Everything is pre-computed so `run_draw` just blits shapes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TransitionOverlay {
    Fade {
        color_index: i32,
        alpha: u8,
    },
    /// Full-coverage rect in game pixels: (x, y, w, h).
    Wipe {
        color_index: i32,
        rect: (f32, f32, f32, f32),
    },
    /// Ring cover: everything outside `inner_r` of `center`.
    Iris {
        color_index: i32,
        center: (f32, f32),
        inner_r: f32,
    },
}

pub struct Effects {
    hitstop_left: f32,
    shake_left: f32,
    shake_total: f32,
    shake_intensity: f32,
    flash_left: f32,
    flash_total: f32,
    flash_color_index: i32,
    slow_mo_left: f32,
    slow_mo_scale: f32,
    transition: Option<Transition>,
    rng: Xorshift32,
}

impl Effects {
    pub fn new() -> Self {
        Self {
            hitstop_left: 0.0,
            shake_left: 0.0,
            shake_total: 0.0,
            shake_intensity: 0.0,
            flash_left: 0.0,
            flash_total: 0.0,
            flash_color_index: 0,
            slow_mo_left: 0.0,
            slow_mo_scale: 1.0,
            transition: None,
            rng: Xorshift32::new(0xdeadbeef),
        }
    }

    /// Decays every timer by real dt. Runs once per frame, gated on the pause
    /// overlay being closed so the menu genuinely freezes the world.
    pub fn tick(&mut self, dt: f32) {
        self.hitstop_left = (self.hitstop_left - dt).max(0.0);
        self.shake_left = (self.shake_left - dt).max(0.0);
        self.flash_left = (self.flash_left - dt).max(0.0);
        self.slow_mo_left = (self.slow_mo_left - dt).max(0.0);
        if self.slow_mo_left == 0.0 {
            self.slow_mo_scale = 1.0;
        }
        if let Some(tr) = self.transition.as_mut() {
            tr.t += dt;
            if tr.t >= tr.phase_dur * 2.0 + tr.hold {
                self.transition = None;
            }
        }
    }

    pub fn frozen(&self) -> bool {
        self.hitstop_left > 0.0
    }

    pub fn time_scale(&self) -> f32 {
        if self.slow_mo_left > 0.0 {
            self.slow_mo_scale
        } else {
            1.0
        }
    }

    /// (dx, dy) in game pixels. Magnitude decays linearly; angle is randomized
    /// per call.
    pub fn shake_offset(&mut self) -> (f32, f32) {
        if self.shake_left <= 0.0 || self.shake_total <= 0.0 {
            return (0.0, 0.0);
        }
        let decay = self.shake_left / self.shake_total;
        let mag = self.shake_intensity * decay;
        let angle = self.rng.next_f32() * std::f32::consts::TAU;
        (angle.cos() * mag, angle.sin() * mag)
    }

    /// `(palette_index, alpha)` for the full-screen overlay drawn after `_draw`.
    pub fn flash_overlay(&self) -> Option<(i32, u8)> {
        if self.flash_left <= 0.0 || self.flash_total <= 0.0 {
            return None;
        }
        let decay = self.flash_left / self.flash_total;
        let alpha = (decay * 255.0).round().clamp(0.0, 255.0) as u8;
        Some((self.flash_color_index, alpha))
    }

    pub fn hitstop(&mut self, time: f32) {
        let t = time.max(0.0);
        if t > self.hitstop_left {
            self.hitstop_left = t;
        }
    }

    pub fn screen_shake(&mut self, time: f32, intensity: f32) {
        let t = time.max(0.0);
        if t > self.shake_left {
            self.shake_left = t;
            self.shake_total = t;
        }
        self.shake_intensity = intensity.max(0.0);
    }

    pub fn flash(&mut self, time: f32, color_index: i32) {
        let t = time.max(0.0);
        if t > self.flash_left {
            self.flash_left = t;
            self.flash_total = t;
        }
        self.flash_color_index = color_index;
    }

    pub fn slow_mo(&mut self, time: f32, scale: f32) {
        let t = time.max(0.0);
        if t > self.slow_mo_left {
            self.slow_mo_left = t;
        }
        self.slow_mo_scale = scale.max(0.0);
    }

    /// Starts (or replaces) the scene transition. `seconds` is the
    /// per-phase duration; `hold` the fully-covered window between.
    pub fn start_transition(
        &mut self,
        kind: TransitionKind,
        color_index: i32,
        seconds: f32,
        hold: f32,
        iris: Option<(f32, f32)>,
    ) {
        self.transition = Some(Transition {
            kind,
            color_index,
            t: 0.0,
            phase_dur: seconds.max(0.0),
            hold: hold.max(0.0),
            iris,
        });
    }

    pub fn transition_covered(&self) -> bool {
        self.transition.is_some_and(|tr| tr.covered())
    }

    pub fn cancel_transition(&mut self) {
        self.transition = None;
    }

    /// The frame's transition overlay, pre-computed for `run_draw`.
    /// Resolution (w, h) comes from the caller because `Effects` does not
    /// know the game resolution.
    pub fn transition_overlay(&self, w: f32, h: f32) -> Option<TransitionOverlay> {
        let tr = self.transition.as_ref()?;
        match tr.kind {
            TransitionKind::Fade => Some(TransitionOverlay::Fade {
                color_index: tr.color_index,
                alpha: tr.fade_alpha(),
            }),
            TransitionKind::WipeLeft => {
                let f = tr.coverage();
                Some(TransitionOverlay::Wipe {
                    color_index: tr.color_index,
                    rect: (w * (1.0 - f), 0.0, w * f, h),
                })
            }
            TransitionKind::WipeRight => {
                let f = tr.coverage();
                Some(TransitionOverlay::Wipe {
                    color_index: tr.color_index,
                    rect: (0.0, 0.0, w * f, h),
                })
            }
            TransitionKind::WipeUp => {
                let f = tr.coverage();
                Some(TransitionOverlay::Wipe {
                    color_index: tr.color_index,
                    rect: (0.0, h * (1.0 - f), w, h * f),
                })
            }
            TransitionKind::WipeDown => {
                let f = tr.coverage();
                Some(TransitionOverlay::Wipe {
                    color_index: tr.color_index,
                    rect: (0.0, 0.0, w, h * f),
                })
            }
            TransitionKind::Iris => {
                let f = tr.coverage();
                // Max distance from the iris center to a screen corner: the
                // cover must reach every corner at coverage 0. Default
                // center = the screen middle.
                let (cx, cy) = tr.iris.unwrap_or((w * 0.5, h * 0.5));
                let dx = cx.max(w - cx);
                let dy = cy.max(h - cy);
                let r_max = (dx * dx + dy * dy).sqrt();
                let inner = r_max * (1.0 - f);
                if inner <= 0.5 {
                    // Ring degenerates below half a pixel; a rect covers.
                    Some(TransitionOverlay::Wipe {
                        color_index: tr.color_index,
                        rect: (0.0, 0.0, w, h),
                    })
                } else {
                    Some(TransitionOverlay::Iris {
                        color_index: tr.color_index,
                        center: (cx, cy),
                        inner_r: inner,
                    })
                }
            }
        }
    }

    /// Clears every timer. Used on game reset so a long `hitstop(100)` from the
    /// previous run can't freeze the fresh one.
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

impl Default for Effects {
    fn default() -> Self {
        Self::new()
    }
}

/// xorshift32, used only for shake angle. Inlined to avoid pulling `rand` in
/// for one f32 per frame.
struct Xorshift32(u32);

impl Xorshift32 {
    fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / (1u32 << 24) as f32
    }
}

#[cfg(test)]
mod tests;
