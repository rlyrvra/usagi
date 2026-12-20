//! core/assets/audio/sfx.rs (v1.3)
//!
//! 8-voice pools per sound: idle voice first, round-robin steal when all busy.
//!
//! Field order is load-bearing: `VoicePool.aliases` must drop before `base`.
//! Aliases point into `base`'s sample buffer, whose address is stable because
//! `base` is boxed.

use crate::core::assets::SfxLibrary;
use crate::core::vfs::VirtualFs;
use sola_raylib::prelude::*;
use std::cell::Cell;
use std::collections::HashMap;

/// Per-SFX voice pool size. Overflow steals round-robin.
const SFX_VOICES_PER_SOUND: usize = 8;

fn load_pool<'a>(audio: &'a RaylibAudio, stem: &str, bytes: &[u8]) -> Option<VoicePool<'a>> {
    let wave = audio
        .new_wave_from_memory(".wav", bytes)
        .map_err(|e| crate::msg::err!("failed to decode sfx '{stem}': {e}"))
        .ok()?;
    let base = audio
        .new_sound_from_wave(&wave)
        .map_err(|e| crate::msg::err!("failed to create sfx '{stem}': {e}"))
        .ok()?;
    Some(VoicePool::new(stem, base))
}

/// One playable slot. The pool's first voice owns the decoded samples; the
/// rest are aliases sharing those samples with their own playback state.
trait Voice {
    fn is_playing(&self) -> bool;
    fn play(&self);
    fn stop(&self);
    fn set_volume(&self, v: f32);
    fn set_pitch(&self, p: f32);
    fn set_pan(&self, p: f32);
}

macro_rules! impl_voice {
    ($t:ty) => {
        impl Voice for $t {
            fn is_playing(&self) -> bool {
                <$t>::is_playing(self)
            }
            fn play(&self) {
                <$t>::play(self)
            }
            fn stop(&self) {
                <$t>::stop(self)
            }
            fn set_volume(&self, v: f32) {
                <$t>::set_volume(self, v)
            }
            fn set_pitch(&self, p: f32) {
                <$t>::set_pitch(self, p)
            }
            fn set_pan(&self, p: f32) {
                <$t>::set_pan(self, p)
            }
        }
    };
}

impl_voice!(Sound<'_>);
impl_voice!(SoundAlias<'_, '_>);

pub struct VoicePool<'a> {
    /// Must stay declared before `base`: aliases point into `base`'s sample
    /// buffer and have to drop first.
    aliases: Vec<SoundAlias<'a, 'a>>,
    base: Box<Sound<'a>>,
    next_steal: Cell<usize>,
}

impl<'a> VoicePool<'a> {
    fn new(stem: &str, base: Sound<'a>) -> Self {
        let base = Box::new(base);
        let mut aliases = Vec::with_capacity(SFX_VOICES_PER_SOUND - 1);
        for i in 1..SFX_VOICES_PER_SOUND {
            match base.alias() {
                Ok(a) => {
                    // SAFETY: `base` is boxed, so its sample buffer has a
                    // stable address for the pool's lifetime, and the field
                    // order above guarantees aliases drop first.
                    aliases.push(unsafe {
                        std::mem::transmute::<SoundAlias<'_, 'a>, SoundAlias<'a, 'a>>(a)
                    });
                }
                Err(e) => {
                    crate::msg::err!(
                        "sfx '{stem}': only allocated {got}/{want} voices: {e}",
                        got = i,
                        want = SFX_VOICES_PER_SOUND,
                    );
                    break;
                }
            }
        }
        Self {
            aliases,
            base,
            next_steal: Cell::new(0),
        }
    }

    fn voices(&self) -> impl Iterator<Item = &dyn Voice> {
        std::iter::once(&*self.base as &dyn Voice)
            .chain(self.aliases.iter().map(|a| a as &dyn Voice))
    }

    fn pick(&self) -> Option<&dyn Voice> {
        if let Some(idle) = self.voices().find(|s| !s.is_playing()) {
            return Some(idle);
        }
        let len = self.aliases.len() + 1;
        let idx = self.next_steal.get() % len;
        self.next_steal.set(idx + 1);
        self.voices().nth(idx)
    }

    fn play(&self, volume: f32, pitch: f32, pan: f32) {
        let Some(voice) = self.pick() else { return };
        voice.set_volume(volume);
        voice.set_pitch(pitch);
        voice.set_pan(pan);
        voice.play();
    }

    fn set_volume(&self, v: f32) {
        for voice in self.voices() {
            voice.set_volume(v);
        }
    }

    fn stop(&self) {
        for voice in self.voices() {
            voice.stop();
        }
    }

    fn is_playing(&self) -> bool {
        self.voices().any(|s| s.is_playing())
    }
}

impl<'a> SfxLibrary<'a> {
    pub fn empty() -> Self {
        Self {
            pools: HashMap::new(),
            manifest: HashMap::new(),
            volume: 1.0,
            bus: 1.0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pools.is_empty()
    }

    pub fn load(audio: &'a RaylibAudio, vfs: &dyn VirtualFs) -> Self {
        let mut pools = HashMap::new();
        for stem in vfs.sfx_stems() {
            if let Some(bytes) = vfs.read_sfx(&stem)
                && let Some(pool) = load_pool(audio, &stem, &bytes)
            {
                pools.insert(stem, pool);
            }
        }
        Self {
            pools,
            manifest: vfs.sfx_manifest(),
            volume: 1.0,
            bus: 1.0,
        }
    }

    pub fn reload_if_changed(&mut self, audio: &'a RaylibAudio, vfs: &dyn VirtualFs) -> bool {
        let new_manifest = vfs.sfx_manifest();
        if new_manifest == self.manifest {
            return false;
        }
        let prior = self.volume;
        *self = Self::load(audio, vfs);
        self.set_volume(prior);
        true
    }

    pub fn play(&self, name: &str) {
        if let Some(pool) = self.pools.get(name) {
            pool.play(self.volume * self.bus, 1.0, 0.0);
        }
    }

    /// Per-call volume multiplies the library level and the bus (P2.2:
    /// final = call x master x bus). Pitch is a raw multiplier (1.0 =
    /// identity); pan is -1..1, matching raylib.
    pub fn play_with(&self, name: &str, volume: f32, pitch: f32, pan: f32) {
        if let Some(pool) = self.pools.get(name) {
            let v = volume.clamp(0.0, 1.0) * self.volume * self.bus;
            pool.play(v, pitch.max(0.01), pan.clamp(-1.0, 1.0));
        }
    }

    pub fn stop(&self, name: &str) {
        if let Some(pool) = self.pools.get(name) {
            pool.stop();
        }
    }

    pub fn stop_all(&self) {
        for pool in self.pools.values() {
            pool.stop();
        }
    }

    pub fn is_playing(&self, name: &str) -> bool {
        self.pools.get(name).is_some_and(|pool| pool.is_playing())
    }

    pub fn len(&self) -> usize {
        self.pools.len()
    }

    pub fn sorted_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.pools.keys().cloned().collect();
        names.sort();
        names
    }

    pub fn contains(&self, name: &str) -> bool {
        self.pools.contains_key(name)
    }

    pub fn set_volume(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        self.volume = v;
        for pool in self.pools.values() {
            pool.set_volume(v);
        }
    }

    /// Pushes the bus level (P2.2). Stored only - the multiplication happens
    /// at play time, so an in-flight duck does not need to re-touch every
    /// voice pool each tick.
    pub fn apply_bus(&mut self, v: f32) {
        self.bus = v.clamp(0.0, 1.0);
    }

    /// The current bus level (tests).
    #[cfg(test)]
    pub(crate) fn bus(&self) -> f32 {
        self.bus
    }
}
