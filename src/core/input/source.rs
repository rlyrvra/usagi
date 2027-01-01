//! core/input/source.rs (v1.1)
//!
//! Which device most recently fired a bound action. Drives glyph selection so
//! games render the label for what the player just used. Touch joins
//! keyboard/gamepad in v1.1: the touch overlay (and raw finger slots) report
//! held fingers each frame, and a held finger IS the active source — the
//! overlay draws its own glyphs, so `mapping_for` returns no label for Touch.

/// Which source most recently fired a bound action. Drives `mapping_for` so
/// games render the glyph for what the player just used.
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub enum InputSource {
    #[default]
    Keyboard,
    Gamepad,
    Touch,
}

impl InputSource {
    /// Lowercase name exposed as `input.last_source()` / `input.SOURCE_*`.
    pub fn as_str(self) -> &'static str {
        match self {
            InputSource::Keyboard => "keyboard",
            InputSource::Gamepad => "gamepad",
            InputSource::Touch => "touch",
        }
    }
}
