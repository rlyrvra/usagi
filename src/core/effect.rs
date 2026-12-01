//! core/effect.rs (v4.0)
//!
//! Engine juice: hitstop, screen shake, flash, slow motion. Owned by the
//! session as `Rc<RefCell<Effects>>`; the Lua `effect.*` API mutates that cell.
//!
//! Stacking rule, all four effects: longest duration wins, latest magnitude
//! wins. Spam-calling is safe and yields the union of the calls.
//!
//! Timing: `tick` takes real wall-clock dt, never scaled dt. Hitstop gates
//! `_update` only — `_draw` and effect decay keep running, so a long hitstop
//! still expires on schedule.
//!
//! Shake offsets are in *game pixels* and are applied to the RT blit, not to
//! the RT contents. Flash alpha decays linearly from 255 to 0.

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
