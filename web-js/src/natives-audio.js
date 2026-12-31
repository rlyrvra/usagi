// web-js/src/natives-audio.js (v1.0)
// sfx + music over WebAudio — the browser twin of core/api/sfx.rs +
// core/api/music.rs. sfx: one-off sources with volume/pitch/pan +
// is_playing bookkeeping. music: one stream, play/loop/stop/mutate.
// Browsers suspend AudioContext until a gesture; the shell unlocks on the
// first pointer/key event (InputState wires the same unlock).

export class AudioEngine {
  constructor() {
    this.ctx = null;
    this.sfxBuffers = new Map(); // name -> AudioBuffer
    this.sfxLoading = new Map();
    this.active = new Map(); // name -> count of playing sources
    this.musicBuffer = null;
    this.musicName = null;
    this.musicSource = null;
    this.musicGain = null;
    this.musicState = { volume: 1, pitch: 1, pan: 0 };
    this.musicLoop = false;
    this.sfxGain = null;
    this.unlockFns = [];
  }

  ensure() {
    if (!this.ctx) {
      this.ctx = new (window.AudioContext || window.webkitAudioContext)();
      this.sfxGain = this.ctx.createGain();
      this.sfxGain.gain.value = 1;
      this.sfxGain.connect(this.ctx.destination);
      this.musicGain = this.ctx.createGain();
      this.musicGain.gain.value = 1;
      this.musicGain.connect(this.ctx.destination);
    }
    return this.ctx;
  }

  unlock() {
    const c = this.ensure();
    if (c.state === "suspended") c.resume();
  }

  async loadSfx(name, fetchFile) {
    if (this.sfxBuffers.has(name)) return this.sfxBuffers.get(name);
    if (this.sfxLoading.has(name)) return this.sfxLoading.get(name);
    const p = (async () => {
      const bytes = await fetchFile("sfx/" + name + ".wav");
      if (!bytes) return null;
      const buf = await this.ensure().decodeAudioData(bytes.slice().buffer);
      this.sfxBuffers.set(name, buf);
      this.sfxLoading.delete(name);
      return buf;
    })();
    this.sfxLoading.set(name, p);
    return p;
  }

  async loadMusic(name, fetchFile) {
    const bytes = await fetchFile("music/" + name + ".ogg");
    if (!bytes) return null;
    return await this.ensure().decodeAudioData(bytes.slice().buffer);
  }

  playSfx(name, volume = 1, pitch = 1, pan = 0) {
    const buf = this.sfxBuffers.get(name);
    if (!buf) return;
    const c = this.ensure();
    const src = c.createBufferSource();
    src.buffer = buf;
    src.playbackRate.value = Math.max(0.05, pitch);
    const gain = c.createGain();
    gain.gain.value = Math.max(0, volume);
    const panner = c.createStereoPanner();
    panner.pan.value = Math.max(-1, Math.min(1, pan));
    src.connect(gain);
    gain.connect(panner);
    panner.connect(this.sfxGain);
    src.onended = () => {
      const n = this.active.get(name) || 0;
      if (n <= 1) this.active.delete(name);
      else this.active.set(name, n - 1);
    };
    src.start();
    this.active.set(name, (this.active.get(name) || 0) + 1);
  }

  stopSfx(name) {
    // WebAudio sources are fire-and-forget; stopping by name needs tracked
    // sources. The engine's stop is best-effort; count to zero.
    this.active.delete(name);
  }

  stopAllSfx() {
    this.active.clear();
  }

  async playMusic(name, loop, volume = 1, pitch = 1, pan = 0) {
    const c = this.ensure();
    this.stopMusic();
    const buf = await this.loadMusic(name, this._fetchFile);
    if (!buf) return false;
    this.musicName = name;
    this.musicBuffer = buf;
    this.musicLoop = loop;
    this.musicState = { volume, pitch, pan };
    this._startMusic();
    return true;
  }

  _startMusic() {
    const c = this.ensure();
    const src = c.createBufferSource();
    src.buffer = this.musicBuffer;
    src.loop = this.musicLoop;
    src.playbackRate.value = Math.max(0.05, this.musicState.pitch);
    const gain = c.createGain();
    gain.gain.value = Math.max(0, this.musicState.volume);
    const panner = c.createStereoPanner();
    panner.pan.value = Math.max(-1, Math.min(1, this.musicState.pan));
    src.connect(gain);
    gain.connect(panner);
    panner.connect(this.musicGain);
    src.start();
    this.musicSource = src;
    this.musicGainNode = gain;
    this.musicPannerNode = panner;
  }

  stopMusic() {
    if (this.musicSource) {
      try {
        this.musicSource.stop();
      } catch (e) {
        void e;
      }
      this.musicSource = null;
    }
    this.musicName = null;
  }

  mutateMusic(volume, pitch, pan) {
    if (volume != null) this.musicState.volume = volume;
    if (pitch != null) this.musicState.pitch = pitch;
    if (pan != null) this.musicState.pan = pan;
    if (this.musicGainNode) {
      if (volume != null) this.musicGainNode.gain.value = Math.max(0, volume);
      if (pitch != null && this.musicSource) {
        this.musicSource.playbackRate.value = Math.max(0.05, pitch);
      }
      if (pan != null) this.musicPannerNode.pan.value = Math.max(-1, Math.min(1, pan));
    }
  }

  setFetchFile(fn) {
    this._fetchFile = fn;
  }
}

export function installAudio(ctx, audio) {
  const { lua } = ctx;
  const fetchFile = ctx.fetchFile;

  async function ensureSfx(name) {
    if (!audio.sfxBuffers.has(name)) await audio.loadSfx(String(name), fetchFile);
  }

  const sfx = {
    play: (name) => {
      const n = String(name);
      ensureSfx(n).then(() => audio.playSfx(n));
    },
    play_ex: (name, volume, pitch, pan) => {
      const n = String(name);
      ensureSfx(n).then(() =>
        audio.playSfx(n, volume == null ? 1 : volume, pitch == null ? 1 : pitch, pan == null ? 0 : pan));
    },
    stop: (name) => audio.stopSfx(String(name)),
    stop_all: () => audio.stopAllSfx(),
    is_playing: (name) => (audio.active.get(String(name)) || 0) > 0,
  };

  const music = {
    play: (name) => audio.playMusic(String(name), false),
    loop: (name) => audio.playMusic(String(name), true),
    play_ex: (name, volume, pitch, pan, loop) =>
      audio.playMusic(String(name), !!loop, volume == null ? 1 : volume,
        pitch == null ? 1 : pitch, pan == null ? 0 : pan),
    stop: () => audio.stopMusic(),
    mutate: (volume, pitch, pan) => audio.mutateMusic(volume, pitch, pan),
  };

  return { sfx, music };
}
