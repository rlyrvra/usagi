//! core/input/touch.rs (v1.0)
//!
//! Previous-frame touch-held bitmask for edge detection. `snapshot` must run
//! once per frame *after* that frame's `InputState::sample`, matching the
//! `AxisEdgeTracker` contract — the stored mask means "what was true at frame
//! end". Kept separate from `InputState` because the tracker is read via `&`
//! by `sample` while `InputState` stays `Copy`.

pub struct TouchEdgeTracker {
    prev_held: u32,
}

impl TouchEdgeTracker {
    pub fn new() -> Self {
        Self { prev_held: 0 }
    }

    pub(super) fn prev_held(&self) -> u32 {
        self.prev_held
    }

    pub fn snapshot(&mut self, current_held: u32) {
        self.prev_held = current_held;
    }
}

impl Default for TouchEdgeTracker {
    fn default() -> Self {
        Self::new()
    }
}
