import "../vendor/wasmoon.js";

// web-js/src/natives-input.js (v1.0)
// The `input` global — DOM events feeding the same state shapes as
// core/input: an 11-action mask + direct keyboard bitmasks + mouse + touch.
// Actions map from keyboard (WASD/arrows/keys per the engine default keymap)
// and gamepads (standard mapping). pressed/released are edge captures taken
// between frames, exactly one frame wide.

// Action bits (core/input/action.rs): 1..11
export const ACTION_LEFT = 1, ACTION_RIGHT = 2, ACTION_UP = 3, ACTION_DOWN = 4,
  ACTION_BTN1 = 5, ACTION_BTN2 = 6, ACTION_BTN3 = 7, ACTION_BTN4 = 8,
  ACTION_BTN5 = 9, ACTION_BTN6 = 10, ACTION_START = 11;
export const MOUSE_LEFT = 0, MOUSE_RIGHT = 1, MOUSE_MIDDLE = 2;
export const MAX_TOUCHES = 8;

// The engine's default keymap (README "input"): left/right/up/down + 6
// buttons + start. Keyboard defaults mirror the mapping doc: arrows or WASD;
// Z/J/N/1 -> BTN1, X/K/M/2 -> BTN2, C/L/,/3, V/:/./4, B/;/5, START=Enter/Space.
const KEYMAP = {
  1: ["ArrowLeft", "KeyA"],
  2: ["ArrowRight", "KeyD"],
  3: ["ArrowUp", "KeyW"],
  4: ["ArrowDown", "KeyS"],
  5: ["KeyZ", "KeyJ", "Digit1"],
  6: ["KeyX", "KeyK", "Digit2"],
  7: ["KeyC", "KeyL", "Digit3"],
  8: ["KeyV", "Semicolon", "Digit4"],
  9: ["KeyB", "Quote", "Digit5"],
  10: ["KeyN", "Period", "Digit6"],
  11: ["Enter", "Space", "Backspace"],
};

// KEY_* table — raylib KeyboardKey values (core/input/keys.rs order). The
// game only round-trips these constants back into key_held/key_pressed, so
// stable internal ids are contract-equivalent.
// numeric ids: 1 + index in KEY_TABLE (must match the shell's keyTableObj)
export function keyIds() {
  const ids = {};
  KEY_TABLE.forEach((name, i) => { ids[name] = 1 + i; });
  return ids;
}
export const KEY_TABLE = [
  "KEY_A", "KEY_B", "KEY_C", "KEY_D", "KEY_E", "KEY_F", "KEY_G", "KEY_H",
  "KEY_I", "KEY_J", "KEY_K", "KEY_L", "KEY_M", "KEY_N", "KEY_O", "KEY_P",
  "KEY_Q", "KEY_R", "KEY_S", "KEY_T", "KEY_U", "KEY_V", "KEY_W", "KEY_X",
  "KEY_Y", "KEY_Z", "KEY_0", "KEY_1", "KEY_2", "KEY_3", "KEY_4", "KEY_5",
  "KEY_6", "KEY_7", "KEY_8", "KEY_9", "KEY_F1", "KEY_F2", "KEY_F3", "KEY_F4",
  "KEY_F5", "KEY_F6", "KEY_F7", "KEY_F8", "KEY_F9", "KEY_F10", "KEY_F11",
  "KEY_F12", "KEY_SPACE", "KEY_ENTER", "KEY_ESCAPE", "KEY_TAB", "KEY_BACKSPACE",
  "KEY_DELETE", "KEY_LEFT", "KEY_RIGHT", "KEY_UP", "KEY_DOWN", "KEY_LSHIFT",
  "KEY_RSHIFT", "KEY_LCTRL", "KEY_RCTRL", "KEY_LALT", "KEY_RALT", "KEY_BACKTICK",
  "KEY_MINUS", "KEY_EQUAL", "KEY_LBRACKET", "KEY_RBRACKET", "KEY_BACKSLASH",
  "KEY_SEMICOLON", "KEY_APOSTROPHE", "KEY_COMMA", "KEY_PERIOD", "KEY_SLASH",
];

// DOM KeyboardEvent.code -> KEY_* name
const CODE_TO_KEY = {
  Space: "KEY_SPACE", Enter: "KEY_ENTER", Escape: "KEY_ESCAPE", Tab: "KEY_TAB",
  Backspace: "KEY_BACKSPACE", Delete: "KEY_DELETE",
  ArrowLeft: "KEY_LEFT", ArrowRight: "KEY_RIGHT", ArrowUp: "KEY_UP", ArrowDown: "KEY_DOWN",
  ShiftLeft: "KEY_LSHIFT", ShiftRight: "KEY_RSHIFT",
  ControlLeft: "KEY_LCTRL", ControlRight: "KEY_RCTRL",
  AltLeft: "KEY_LALT", AltRight: "KEY_RALT",
  Backquote: "KEY_BACKTICK", Minus: "KEY_MINUS", Equal: "KEY_EQUAL",
  BracketLeft: "KEY_LBRACKET", BracketRight: "KEY_RBRACKET", Backslash: "KEY_BACKSLASH",
  Semicolon: "KEY_SEMICOLON", Quote: "KEY_APOSTROPHE",
  Comma: "KEY_COMMA", Period: "KEY_PERIOD", Slash: "KEY_SLASH",
};
for (let i = 0; i < 26; i++) {
  CODE_TO_KEY["Key" + String.fromCharCode(65 + i)] = "KEY_" + String.fromCharCode(65 + i);
}
for (let i = 0; i <= 9; i++) {
  CODE_TO_KEY["Digit" + i] = "KEY_" + i;
}
for (let i = 1; i <= 12; i++) {
  CODE_TO_KEY["F" + i] = "KEY_F" + i;
}

export class InputState {
  constructor(canvas, renderer) {
    this.canvas = canvas;
    this.renderer = renderer; // worldToRt/rtToWorld for mouse coords
    this.keyIds = keyIds();
    this.gameW = 320;
    this.gameH = 180;
    this.keysHeld = new Set(); // KEY_* names
    this.keysPressed = new Set();
    this.keysReleased = new Set();
    this.actionsHeld = new Set();
    this.actionsPressed = new Set();
    this.actionsReleased = new Set();
    this.mouseX = 0;
    this.mouseY = 0;
    this.mouseInGame = true;
    this.mouseButtons = new Set();
    this.mousePressed = new Set();
    this.mouseReleased = new Set();
    this.scrollX = 0;
    this.scrollY = 0;
    this.touches = new Map(); // idx -> {x, y}
    this.touchPressed = new Set();
    this.touchReleased = new Set();
    this.mouseVisible = true;
    this.lastSource = "keyboard";
    this.gamepads = [];
    this._detached = false;
    this._bind();
    this.prevGamepad = new Set();
    this.gamepadPressed = new Set();
    this.gamepadReleased = new Set();
  }

  setGameSize(w, h) {
    this.gameW = w;
    this.gameH = h;
  }

  _bind() {
    const on = (el, ev, fn, opts) => el.addEventListener(ev, fn, opts || undefined);
    this._detach = () => {
      this._detached = true;
      window.removeEventListener("keydown", kd);
      window.removeEventListener("keyup", ku);
      window.removeEventListener("pointerdown", pd);
      window.removeEventListener("pointerup", pu);
      window.removeEventListener("pointermove", pm);
      window.removeEventListener("wheel", wh);
      window.removeEventListener("gamepadconnected", gc);
      window.removeEventListener("gamepaddisconnected", gd);
    };
    const self = this;
    const kd = (e) => {
      if (e.repeat) return;
      const name = CODE_TO_KEY[e.code];
      if (name) {
        const id = self.keyIds[name];
        if (!self.keysHeld.has(id)) {
          self.keysHeld.add(id);
          self.keysPressed.add(id);
          self.lastSource = "keyboard";
        }
        // keep the browser from scrolling the page on arrows/space
        if (["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Space", "Tab"].includes(e.code)) {
          e.preventDefault();
        }
      }
    };
    const ku = (e) => {
      const name = CODE_TO_KEY[e.code];
      const id = name ? self.keyIds[name] : null;
      if (id && self.keysHeld.has(id)) {
        self.keysHeld.delete(id);
        self.keysReleased.add(id);
      }
    };
    const toGame = (e) => {
      // canvas pixel -> game pixel (invert the view transform, then camera)
      const rect = self.canvas.getBoundingClientRect();
      const sx = (e.clientX - rect.left) * (self.canvas.width / rect.width);
      const sy = (e.clientY - rect.top) * (self.canvas.height / rect.height);
      const v = self.renderer ? self.renderer.view : { scale: 1, tx: 0, ty: 0 };
      const gx = (sx - v.tx) / v.scale;
      const gy = (sy - v.ty) / v.scale;
      const inside = gx >= 0 && gy >= 0 && gx < self.gameW && gy < self.gameH;
      return [gx, gy, inside];
    };
    const pd = (e) => {
      const [gx, gy, inside] = toGame(e);
      self.mouseX = gx;
      self.mouseY = gy;
      self.mouseInGame = inside;
      if (!inside) return;
      const btn = e.button === 2 ? MOUSE_RIGHT : e.button === 1 ? MOUSE_MIDDLE : MOUSE_LEFT;
      if (!self.mouseButtons.has(btn)) {
        self.mouseButtons.add(btn);
        self.mousePressed.add(btn);
        self.lastSource = e.pointerType === "touch" ? "touch" : "mouse";
      }
      if (e.pointerType === "touch") {
        const idx = Math.min(self.touches.size, MAX_TOUCHES - 1);
        self.touches.set(idx, { x: gx, y: gy });
        self.touchPressed.add(idx);
      }
      e.preventDefault();
    };
    const pu = (e) => {
      const [gx, gy] = toGame(e);
      self.mouseX = gx;
      self.mouseY = gy;
      const btn = e.button === 2 ? MOUSE_RIGHT : e.button === 1 ? MOUSE_MIDDLE : MOUSE_LEFT;
      if (self.mouseButtons.has(btn)) {
        self.mouseButtons.delete(btn);
        self.mouseReleased.add(btn);
      }
      if (e.pointerType === "touch") {
        // remove the nearest touch slot
        let best = -1, bestD = Infinity;
        for (const [idx, t] of self.touches) {
          const d = (t.x - gx) ** 2 + (t.y - gy) ** 2;
          if (d < bestD) { bestD = d; best = idx; }
        }
        if (best >= 0) {
          self.touches.delete(best);
          self.touchReleased.add(best);
        }
      }
    };
    const pm = (e) => {
      const [gx, gy, inside] = toGame(e);
      self.mouseX = gx;
      self.mouseY = gy;
      self.mouseInGame = inside;
    };
    const wh = (e) => {
      self.scrollX += e.deltaX;
      self.scrollY += e.deltaY;
      e.preventDefault();
    };
    const gc = () => { self.lastSource = "gamepad"; };
    const gd = () => {};
    on(window, "keydown", kd);
    on(window, "keyup", ku);
    on(self.canvas, "pointerdown", pd);
    on(window, "pointerup", pu);
    on(window, "pointermove", pm);
    on(self.canvas, "wheel", wh, { passive: false });
    on(window, "gamepadconnected", gc);
    on(window, "gamepaddisconnected", gd);
    // hide the OS cursor when the game asks
    this.canvas.style.cursor = "default";
    // first gesture unlocks audio
    const unlock = () => {
      if (self.audioUnlock) self.audioUnlock();
      window.removeEventListener("pointerdown", unlock);
      window.removeEventListener("keydown", unlock);
    };
    on(window, "pointerdown", unlock);
    on(window, "keydown", unlock);
  }

  // Per-frame sample: reads gamepad edges, then flips pressed/released sets.
  // Called once per frame BEFORE _update (the engine samples in the frame).
  sample() {
    // gamepads: standard mapping -> actions + edges
    const pads = navigator.getGamepads ? navigator.getGamepads() : [];
    const now = new Set();
    for (const p of pads) {
      if (!p || !p.connected) continue;
      const b = p.buttons;
      const anyBtn = (i) => b[i] && b[i].pressed;
      if (anyBtn(14) || (p.axes[0] < -0.4)) now.add(ACTION_LEFT);
      if (anyBtn(15) || (p.axes[0] > 0.4)) now.add(ACTION_RIGHT);
      if (anyBtn(13) || (p.axes[1] < -0.4)) now.add(ACTION_UP);
      if (anyBtn(12) || (p.axes[1] > 0.4)) now.add(ACTION_DOWN);
      if (anyBtn(0)) now.add(ACTION_BTN1);
      if (anyBtn(1)) now.add(ACTION_BTN2);
      if (anyBtn(2)) now.add(ACTION_BTN3);
      if (anyBtn(3)) now.add(ACTION_BTN4);
      if (anyBtn(4) || anyBtn(10)) now.add(ACTION_BTN5);
      if (anyBtn(5) || anyBtn(11)) now.add(ACTION_BTN6);
      if (anyBtn(9) || anyBtn(8)) now.add(ACTION_START);
    }
    for (const k of now) if (!this.prevGamepad.has(k)) this.gamepadPressed.add(k);
    for (const k of this.prevGamepad) if (!now.has(k)) this.gamepadReleased.add(k);
    this.prevGamepad = now;
    // keyboard -> action mask (actions OR gamepad)
    const kb = new Set();
    for (const [action, codes] of Object.entries(KEYMAP)) {
      for (const c of codes) {
        const name = CODE_TO_KEY[c];
        const id = name ? this.keyIds[name] : null;
        if (id && this.keysHeld.has(id)) {
          kb.add(Number(action));
          break;
        }
      }
    }
    this.actionsHeld = new Set([...kb, ...now]);
    for (const k of kb) if (!this.prevKb || !this.prevKb.has(k)) this.actionsPressed.add(k);
    for (const k of this.prevKb || []) if (!kb.has(k)) this.actionsReleased.add(k);
    this.prevKb = kb;
    for (const k of this.gamepadPressed) this.actionsPressed.add(k);
    for (const k of this.gamepadReleased) this.actionsReleased.add(k);
    this.gamepadPressed.clear();
    this.gamepadReleased.clear();
  }

  // called after _update: clears the edge sets so _draw never sees stale edges
  endFrame() {
    this.keysPressed.clear();
    this.keysReleased.clear();
    this.actionsPressed.clear();
    this.actionsReleased.clear();
    this.mousePressed.clear();
    this.mouseReleased.clear();
    this.touchPressed.clear();
    this.touchReleased.clear();
    this.scrollX = 0;
    this.scrollY = 0;
  }
}

export function installInput(ctx) {
  const { input, lua } = ctx;
  const G = {
    pressed: (action) => input.actionsPressed.has(action),
    held: (action) => input.actionsHeld.has(action),
    released: (action) => input.actionsReleased.has(action),
    mapping_for: (action) => {
      const codes = KEYMAP[action] || [];
      return codes.length > 0 ? codes[0].replace("Key", "").replace("Digit", "") : "unbound";
    },
    last_source: () => input.lastSource,
    key_held: (key) => input.keysHeld.has(key),
    key_pressed: (key) => input.keysPressed.has(key),
    key_released: (key) => input.keysReleased.has(key),
    mouse: () => globalThis.wasmoon.LuaMultiReturn.of(Math.floor(input.mouseX), Math.floor(input.mouseY)),
    mouse_over: () => input.mouseInGame,
    mouse_held: (btn) => input.mouseButtons.has(btn),
    mouse_pressed: (btn) => input.mousePressed.has(btn),
    mouse_released: (btn) => input.mouseReleased.has(btn),
    mouse_scroll: () => globalThis.wasmoon.LuaMultiReturn.of(input.scrollX, input.scrollY),
    set_mouse_visible: (visible) => {
      input.mouseVisible = !!visible;
      ctx.canvas.style.cursor = visible ? "default" : "none";
    },
    mouse_visible: () => input.mouseVisible,
    touch_count: () => input.touches.size,
    touch: (idx) => {
      const t = input.touches.get(idx);
      const MR = globalThis.wasmoon.LuaMultiReturn;
      return t ? MR.of(Math.floor(t.x), Math.floor(t.y)) : MR.of(undefined, undefined);
    },
    touch_held: (idx) => input.touches.has(idx),
    touch_pressed: (idx) => input.touchPressed.has(idx),
    touch_released: (idx) => input.touchReleased.has(idx),
    rumble: () => {}, // no-op: gamepad rumble is a native-only surface
  };
  const constants = {
    LEFT: ACTION_LEFT, RIGHT: ACTION_RIGHT, UP: ACTION_UP, DOWN: ACTION_DOWN,
    BTN1: ACTION_BTN1, BTN2: ACTION_BTN2, BTN3: ACTION_BTN3, BTN4: ACTION_BTN4,
    BTN5: ACTION_BTN5, BTN6: ACTION_BTN6, START: ACTION_START,
    MOUSE_LEFT, MOUSE_RIGHT, MOUSE_MIDDLE, MAX_TOUCHES,
    SOURCE_KEYBOARD: "keyboard", SOURCE_GAMEPAD: "gamepad",
  };
  for (const [name, val] of Object.entries(G)) {
    lua.global.set("input_" + name, val);
  }
  void constants;
  return { G, constants, KEY_TABLE };
}
