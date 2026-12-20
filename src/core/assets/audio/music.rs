//! core/assets/audio/music.rs (v1.1)
//!
//! Streamed music. Bytes are intentionally leaked: raylib's decoders hold a raw
//! pointer into the buffer and re-read it on every `update_stream`. `update`
//! must run every frame or playback drops out.
//!
//! Effective volume = user level × game modulator. `play` / `loop_` reset the
//! modulators; `play_with` / `mutate` install them. Reload drops `current`
//! first so the old stream unloads cleanly, and preserves the user volume.

use crate::core::assets::MusicLibrary;
use crate::core::vfs::VirtualFs;
use sola_raylib::prelude::*;
use std::collections::HashMap;

impl<'a> MusicLibrary<'a> {
    pub fn empty() -> Self {
        Self {
            tracks: HashMap::new(),
            manifest: HashMap::new(),
            current: None,
            volume: 1.0,
            game_volume: 1.0,
            bus: 1.0,
            game_pitch: 1.0,
            game_pan: 0.0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub fn load(audio: &'a RaylibAudio, vfs: &dyn VirtualFs) -> Self {
        let mut tracks = HashMap::new();
        for (stem, ext) in vfs.music_entries() {
            let Some(bytes) = vfs.read_music(&stem, &ext) else {
                continue;
            };
            // LoadMusicStreamFromMemory stores a raw pointer into this buffer
            // (stb_vorbis_open_memory, dr_mp3, dr_flac all do) and re-reads it
            // on every UpdateMusicStream. It does not copy. Dropping `bytes`
            // would dangle that pointer: the decoder returns 0 frames forever
            // and raylib's refill loop spins holding the audio mutex. Leak to
            // program lifetime — the data would have lived that long anyway.
            let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
            let type_tag = format!(".{ext}");
            match audio.new_music_from_memory(&type_tag, leaked) {
                Ok(music) => {
                    tracks.insert(stem, music);
                }
                Err(e) => crate::msg::err!("failed to load music '{stem}.{ext}': {e}"),
            }
        }
        Self {
            tracks,
            manifest: vfs.music_manifest(),
            current: None,
            volume: 1.0,
            game_volume: 1.0,
            bus: 1.0,
            game_pitch: 1.0,
            game_pan: 0.0,
        }
    }

    pub fn reload_if_changed(&mut self, audio: &'a RaylibAudio, vfs: &dyn VirtualFs) -> bool {
        let new_manifest = vfs.music_manifest();
        if new_manifest == self.manifest {
            return false;
        }
        // Drop `current` first so the old Music value unloads cleanly.
        self.current = None;
        let prior = self.volume;
        *self = Self::load(audio, vfs);
        self.set_volume(prior);
        true
    }

    pub fn play(&mut self, name: &str) {
        self.reset_game_modulators();
        self.start(name, false);
    }

    pub fn play_with(&mut self, name: &str, volume: f32, pitch: f32, pan: f32, looping: bool) {
        self.game_volume = volume.clamp(0.0, 1.0);
        self.game_pitch = pitch.max(0.01);
        self.game_pan = pan.clamp(-1.0, 1.0);
        self.start(name, looping);
    }

    /// Replaces (does not stack) the modulator state on the current track.
    /// No-op when nothing is playing.
    pub fn mutate(&mut self, volume: f32, pitch: f32, pan: f32) {
        self.game_volume = volume.clamp(0.0, 1.0);
        self.game_pitch = pitch.max(0.01);
        self.game_pan = pan.clamp(-1.0, 1.0);
        self.apply_to_current();
    }

    fn reset_game_modulators(&mut self) {
        self.game_volume = 1.0;
        self.game_pitch = 1.0;
        self.game_pan = 0.0;
    }

    fn apply_to_current(&mut self) {
        let Some(name) = self.current.as_deref() else {
            return;
        };
        let Some(track) = self.tracks.get_mut(name) else {
            return;
        };
        track.set_volume(self.volume * self.game_volume * self.bus);
        track.set_pitch(self.game_pitch);
        track.set_pan(self.game_pan);
    }

    pub fn pause(&mut self) {
        let Some(name) = self.current.as_deref() else {
            return;
        };
        let Some(track) = self.tracks.get_mut(name) else {
            return;
        };
        track.pause_stream();
    }

    pub fn resume(&mut self) {
        let Some(name) = self.current.as_deref() else {
            return;
        };
        let Some(track) = self.tracks.get_mut(name) else {
            return;
        };
        track.resume_stream();
    }

    pub fn loop_(&mut self, name: &str) {
        self.reset_game_modulators();
        self.start(name, true);
    }

    fn start(&mut self, name: &str, looping: bool) {
        if !self.tracks.contains_key(name) {
            return;
        }
        // Stop whatever was playing, even if it's the same track.
        if let Some(current) = self.current.take()
            && let Some(track) = self.tracks.get(&current)
        {
            track.stop_stream();
        }
        let Some(track) = self.tracks.get_mut(name) else {
            return;
        };
        // raylib has no SetMusicLooping; the struct field is read directly at
        // end-of-stream. sola-raylib's Music derefs to ffi::Music via AsMut.
        track.as_mut().looping = looping;
        track.play_stream();
        self.current = Some(name.to_string());
        self.apply_to_current();
    }

    pub fn stop(&mut self) {
        if let Some(current) = self.current.take()
            && let Some(track) = self.tracks.get(&current)
        {
            track.stop_stream();
        }
    }

    /// Must run every frame or the active stream's buffer underruns.
    pub fn update(&mut self) {
        let Some(name) = self.current.as_deref() else {
            return;
        };
        let Some(track) = self.tracks.get_mut(name) else {
            return;
        };
        track.update_stream();
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn track_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.tracks.keys().cloned().collect();
        names.sort();
        names
    }

    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    pub fn set_volume(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        self.volume = v;
        // Idle tracks get the bare user volume; the current one keeps its
        // game modulator so ducking survives a pause-menu adjustment. The
        // bus (P2.2) multiplies into both.
        for (name, track) in self.tracks.iter() {
            let scale = if Some(name.as_str()) == self.current.as_deref() {
                self.game_volume * self.bus
            } else {
                self.bus
            };
            track.set_volume(v * scale);
        }
    }

    /// Pushes the bus level (P2.2) and re-applies it to the live track: a
    /// duck ramp must be audible while it moves, so unlike sfx (per-call
    /// multiply) this lands on the stream immediately.
    pub fn apply_bus(&mut self, v: f32) {
        self.bus = v.clamp(0.0, 1.0);
        self.apply_to_current();
    }

    /// The current bus level (tests).
    #[cfg(test)]
    pub(crate) fn bus(&self) -> f32 {
        self.bus
    }
}
