// web-js/src/natives-effect.js (v1.0)
// The `effect` global — the juice engine, ported 1:1 from core/effect.rs.
// Stacking rule: longest duration wins, latest magnitude wins. The
// transition replaces (not stacks). Timing runs on real dt; hitstop gates
// _update only; shake moves the blit dest; flash + transition draw on the
// RT after _draw (in game pixels).
import { parseColor } from "./palette.js";

const TAU = Math.PI * 2;

class Xorshift32 {
  constructor(seed) {
    this.s = Math.max(1, seed >>> 0);
  }
  nextU32() {
    let x = this.s;
    x ^= x << 13;
    x ^= x >>> 17;
    x ^= x << 5;
    this.s = x >>> 0;
    return this.s;
  }
  nextF32() {
    return (this.nextU32() >>> 8) / (1 << 24);
  }
}

export class Effects {
  constructor() {
    this.reset();
  }
  reset() {
    this.hitstopLeft = 0;
    this.shakeLeft = 0;
    this.shakeTotal = 0;
    this.shakeIntensity = 0;
    this.flashLeft = 0;
    this.flashTotal = 0;
    this.flashColor = 0;
    this.slowMoLeft = 0;
    this.slowMoScale = 1;
    this.transition = null;
    this.rng = new Xorshift32(0xdeadbeef);
  }
  tick(dt) {
    this.hitstopLeft = Math.max(0, this.hitstopLeft - dt);
    this.shakeLeft = Math.max(0, this.shakeLeft - dt);
    this.flashLeft = Math.max(0, this.flashLeft - dt);
    this.slowMoLeft = Math.max(0, this.slowMoLeft - dt);
    if (this.slowMoLeft === 0) this.slowMoScale = 1;
    if (this.transition) {
      const tr = this.transition;
      tr.t += dt;
      if (tr.t >= tr.phaseDur * 2 + tr.hold) this.transition = null;
    }
  }
  frozen() {
    return this.hitstopLeft > 0;
  }
  timeScale() {
    return this.slowMoLeft > 0 ? this.slowMoScale : 1;
  }
  shakeOffset() {
    if (this.shakeLeft <= 0 || this.shakeTotal <= 0) return [0, 0];
    const decay = this.shakeLeft / this.shakeTotal;
    const mag = this.shakeIntensity * decay;
    const angle = this.rng.nextF32() * TAU;
    return [Math.cos(angle) * mag, Math.sin(angle) * mag];
  }
  flashOverlay() {
    if (this.flashLeft <= 0 || this.flashTotal <= 0) return null;
    const decay = this.flashLeft / this.flashTotal;
    const alpha = Math.round(decay * 255);
    return [this.flashColor, alpha];
  }
  hitstop(t) {
    const v = Math.max(0, t);
    if (v > this.hitstopLeft) this.hitstopLeft = v;
  }
  screenShake(t, intensity) {
    const v = Math.max(0, t);
    if (v > this.shakeLeft) {
      this.shakeLeft = v;
      this.shakeTotal = v;
    }
    this.shakeIntensity = Math.max(0, intensity);
  }
  flash(t, color) {
    const v = Math.max(0, t);
    if (v > this.flashLeft) {
      this.flashLeft = v;
      this.flashTotal = v;
    }
    this.flashColor = color;
  }
  slowMo(t, scale) {
    const v = Math.max(0, t);
    if (v > this.slowMoLeft) this.slowMoLeft = v;
    this.slowMoScale = Math.max(0, scale);
  }
  startTransition(kind, color, seconds, hold, iris) {
    this.transition = {
      kind,
      color,
      t: 0,
      phaseDur: Math.max(0, seconds),
      hold: Math.max(0, hold),
      iris: iris || null,
    };
  }
  transitionCovered() {
    const tr = this.transition;
    if (!tr) return false;
    return tr.t >= tr.phaseDur && tr.t < tr.phaseDur + tr.hold + Number.EPSILON;
  }
  cancelTransition() {
    this.transition = null;
  }
  // coverage fraction for geometric kinds
  coverage(tr) {
    if (tr.t < tr.phaseDur) return Math.min(1, tr.t / tr.phaseDur);
    if (tr.t < tr.phaseDur + tr.hold) return 1;
    return Math.max(0, 1 - (tr.t - tr.phaseDur - tr.hold) / tr.phaseDur);
  }
  // The frame's overlay draw op, in game pixels (w,h = RT size).
  transitionOverlay(w, h) {
    const tr = this.transition;
    if (!tr) return null;
    const col = this.overlayCol(tr.color, 255);
    if (tr.kind === "fade") {
      const a = Math.round(this.coverage(tr) * 255);
      return { kind: "rect", x: 0, y: 0, w, h, col: this.overlayCol(tr.color, a) };
    }
    const f = this.coverage(tr);
    if (tr.kind === "wipe_left") return { kind: "rect", x: w * (1 - f), y: 0, w: w * f, h, col };
    if (tr.kind === "wipe_right") return { kind: "rect", x: 0, y: 0, w: w * f, h, col };
    if (tr.kind === "wipe_up") return { kind: "rect", x: 0, y: h * (1 - f), w, h: h * f, col };
    if (tr.kind === "wipe_down") return { kind: "rect", x: 0, y: 0, w, h: h * f, col };
    if (tr.kind === "iris") {
      const cx = tr.iris ? tr.iris[0] : w * 0.5;
      const cy = tr.iris ? tr.iris[1] : h * 0.5;
      const dx = Math.max(cx, w - cx);
      const dy = Math.max(cy, h - cy);
      const rMax = Math.sqrt(dx * dx + dy * dy);
      const inner = rMax * (1 - f);
      if (inner <= 0.5) return { kind: "rect", x: 0, y: 0, w, h, col };
      return { kind: "iris", cx, cy, r: inner, col };
    }
    return null;
  }
  overlayCol(colorIdx, alpha) {
    // engine overlays resolve through the engine palette (slot fallback magenta)
    const c = parseColor(colorIdx);
    if (c) return [c[0] / 255, c[1] / 255, c[2] / 255, alpha / 255];
    return [colorIdx / 255, colorIdx / 255, colorIdx / 255, alpha / 255];
  }
}

const KINDS = new Set(["fade", "wipe_left", "wipe_right", "wipe_up", "wipe_down", "iris"]);

export function installEffect(ctx, effects) {
  const G = {
    hitstop: (t) => effects.hitstop(t),
    screen_shake: (t, intensity) => effects.screenShake(t, intensity),
    flash: (t, color) => effects.flash(t, color),
    slow_mo: (t, scale) => effects.slowMo(t, scale),
    stop: () => {
      // stop all running effects (transitions stay: they are scene intent)
      effects.hitstopLeft = 0;
      effects.shakeLeft = 0;
      effects.flashLeft = 0;
      effects.slowMoLeft = 0;
      effects.slowMoScale = 1;
    },
    transition: (seconds, kind, color, opts) => {
      const k = String(kind || "fade");
      if (!KINDS.has(k)) {
        throw new Error(
          "effect.transition: kind must be one of fade, wipe_left, wipe_right, wipe_up, wipe_down, iris, got '" +
            k + "'",
        );
      }
      const hold = opts && typeof opts === "object" && opts.hold != null ? opts.hold : 0;
      const iris = opts && typeof opts === "object" && opts.iris != null
        ? [opts.iris.x != null ? opts.iris.x : opts.iris[0], opts.iris.y != null ? opts.iris.y : opts.iris[1]]
        : null;
      effects.startTransition(k, color == null ? 1 : color, seconds, hold, iris);
    },
    transition_covered: () => effects.transitionCovered(),
    transition_cancel: () => effects.cancelTransition(),
  };
  return G;
}
