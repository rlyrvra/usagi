//! core/assets/audio/buses.rs (v1.0)
//!
//! Bus levels between the game's call volume and the raylib voice (P2.2):
//! `final = call x master(user level) x bus`. Two buses in v1 — `sfx` and
//! `music` — owned by the session behind an `Rc<RefCell<>>` so the Lua
//! `audio.*` closures and the frame-loop duck ramp share one fact.
//!
//! The libraries never read this struct directly: the session applies bus
//! values into the sfx/music libraries (`apply_bus`) — at play time for sfx
//! (short sounds: per-call multiply), at apply time for music (streams need
//! the live re-apply when a ramp moves).
//!
//! Pure logic, unit-tested in `tests.rs`: clamps, the duck ramp reaching its
//! target exactly, and mute persistence.

/// Which bus a call targets. `parse` names the valid set on error, matching
/// the house style for stringly-typed ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bus {
    Sfx,
    Music,
}

impl Bus {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "sfx" => Ok(Self::Sfx),
            "music" => Ok(Self::Music),
            _ => Err(format!("bus must be \"sfx\" or \"music\", got '{s}'")),
        }
    }
}

/// An in-flight duck: ramp `bus` toward `target` over `seconds`, then hold.
/// Linear ramp (the ear reads it as a smooth fade); restarts from the
/// current level when a new duck replaces it (latest call wins, like the
/// effect timers).
#[derive(Debug, Clone, Copy)]
struct Duck {
    bus: Bus,
    from: f32,
    target: f32,
    t: f32,
    seconds: f32,
}

impl Duck {
    /// The ramped level for elapsed time `t`; exact at the end.
    fn level(&self) -> f32 {
        if self.seconds <= 0.0 || self.t >= self.seconds {
            return self.target;
        }
        self.from + (self.target - self.from) * (self.t / self.seconds)
    }
}

/// The two bus levels plus the duck state. Values clamp to `0..=1` at every
/// entry point (set, mute, duck target).
#[derive(Debug, Default, Clone)]
pub struct Buses {
    sfx: f32,
    music: f32,
    /// Remembered level per bus for `mute` -> `unmute` restore.
    muted: Option<(Bus, f32)>,
    duck: Option<Duck>,
}

impl Buses {
    pub fn new() -> Self {
        Self {
            sfx: 1.0,
            music: 1.0,
            muted: None,
            duck: None,
        }
    }

    fn level_of(&self, bus: Bus) -> f32 {
        match bus {
            Bus::Sfx => self.sfx,
            Bus::Music => self.music,
        }
    }

    fn set_level(&mut self, bus: Bus, v: f32) {
        let v = v.clamp(0.0, 1.0);
        match bus {
            Bus::Sfx => self.sfx = v,
            Bus::Music => self.music = v,
        }
    }

    /// The current level of `bus` (the ramped value while a duck runs).
    pub fn level(&self, bus: Bus) -> f32 {
        match self.duck {
            Some(d) if d.bus == bus => d.level(),
            _ => self.level_of(bus),
        }
    }

    /// Sets `bus` to `v` directly. Cancels any duck on that bus (a hand set
    /// is an intentional override).
    pub fn set(&mut self, bus: Bus, v: f32) {
        if self.duck.is_some_and(|d| d.bus == bus) {
            self.duck = None;
        }
        self.set_level(bus, v);
    }

    /// Ramps `bus` toward `target` over `seconds` (linear). Replaces any
    /// in-flight duck on the same bus from the current level. A zero-second
    /// duck lands immediately (no lingering duck state).
    pub fn duck(&mut self, bus: Bus, target: f32, seconds: f32) {
        let from = self.level(bus);
        let target = target.clamp(0.0, 1.0);
        if seconds <= 0.0 {
            if self.duck.is_some_and(|d| d.bus == bus) {
                self.duck = None;
            }
            self.set_level(bus, target);
            return;
        }
        self.duck = Some(Duck {
            bus,
            from,
            target,
            t: 0.0,
            seconds,
        });
    }

    /// Mutes `bus` (level 0), remembering the prior level for `unmute`.
    /// Muting an already-muted bus keeps the first remembered level, so
    /// mute/mute/unmute restores honestly.
    pub fn mute(&mut self, bus: Bus) {
        if self.muted.as_ref().is_none_or(|(b, _)| *b != bus) {
            self.muted = Some((bus, self.level(bus)));
        }
        self.set(bus, 0.0);
    }

    /// Restores the level remembered by `mute` (1.0 when there was none).
    pub fn unmute(&mut self, bus: Bus) {
        let restore = match self.muted.take_if(|(b, _)| *b == bus) {
            Some((_, v)) if v > 0.0 => v,
            _ => 1.0,
        };
        self.set(bus, restore);
    }

    /// Advances the duck ramp by real dt. Returns true when either bus level
    /// CHANGED this tick (the caller re-applies into the libraries only then
    /// — a silent frame costs one compare, not two library writes).
    pub fn tick(&mut self, dt: f32) -> bool {
        let Some(d) = self.duck.as_mut() else {
            return false;
        };
        let before = d.level();
        d.t += dt.max(0.0);
        let after = d.level();
        if d.t >= d.seconds {
            // Ramp finished: land the target as the plain bus level and drop
            // the duck (future reads stop branching through it).
            let bus = d.bus;
            let target = d.target;
            self.duck = None;
            self.set_level(bus, target);
        }
        (before - after).abs() > f32::EPSILON
    }

    /// True while `bus` has a duck in flight (debug/testing aid).
    pub fn ducking(&self, bus: Bus) -> bool {
        self.duck.is_some_and(|d| d.bus == bus)
    }
}

#[cfg(test)]
mod tests;
