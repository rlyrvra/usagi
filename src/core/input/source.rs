//! core/input/source.rs (v1.0)
//!
//! Which device most recently fired a bound action. Drives glyph selection so
//! games render the label for what the player just used.

/// Which source most recently fired a bound action. Drives `mapping_for` so
/// games render the glyph for what the player just used.
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub enum InputSource {
    #[default]
    Keyboard,
    Gamepad,
}

impl InputSource {
    /// Lowercase name exposed as `input.last_source()` / `input.SOURCE_*`.
    pub fn as_str(self) -> &'static str {
        match self {
            InputSource::Keyboard => "keyboard",
            InputSource::Gamepad => "gamepad",
        }
    }
}
