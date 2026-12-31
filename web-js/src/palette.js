// web-js/src/palette.js (v1.0)
// The active color palette — the browser twin of core/palette/mod.rs.
// Slot rules: 1-based; slot 0 is true white; negative/past-end is magenta.
// Default: Pico-8. A palette.png at the project root overrides (row-major).

export const PICO8 = [
  [0, 0, 0], // 1 BLACK
  [29, 43, 83], // 2 DARK_BLUE
  [126, 37, 83], // 3 DARK_PURPLE
  [0, 135, 81], // 4 DARK_GREEN
  [171, 82, 54], // 5 BROWN
  [95, 87, 79], // 6 DARK_GRAY
  [194, 195, 199], // 7 LIGHT_GRAY
  [255, 241, 232], // 8 WHITE
  [255, 0, 77], // 9 RED
  [255, 163, 0], // 10 ORANGE
  [255, 236, 39], // 11 YELLOW
  [0, 228, 54], // 12 GREEN
  [41, 173, 255], // 13 BLUE
  [131, 118, 156], // 14 INDIGO
  [255, 119, 168], // 15 PINK
  [255, 204, 170], // 16 PEACH
];

const TRUE_WHITE = [255, 255, 255];
const MAGENTA = [255, 0, 255];

export class Palette {
  constructor() {
    this.colors = PICO8.map((c) => c.slice()); // 1-based slot 1..16
    this.engineColors = PICO8.map((c) => c.slice()); // UI overlays stay readable
    this.override = null; // custom palette name or null
    this.custom = new Map(); // name -> colors
  }

  slot(i) {
    if (i === 0) return TRUE_WHITE;
    if (typeof i !== "number" || !Number.isFinite(i) || i < 1 || i > this.colors.length) {
      return MAGENTA;
    }
    return this.colors[i - 1] || MAGENTA;
  }

  engineSlot(i) {
    if (i === 0) return TRUE_WHITE;
    if (i < 1 || i > 16) return MAGENTA;
    return this.engineColors[i - 1];
  }

  define(name, colors) {
    this.custom.set(name, colors);
  }

  use(name) {
    if (!this.custom.has(name)) return false;
    this.colors = this.custom.get(name).map((c) => c.slice());
    this.override = name;
    return true;
  }

  reset() {
    this.colors = PICO8.map((c) => c.slice());
    this.override = null;
  }

  active() {
    return this.override;
  }

  names() {
    return [...this.custom.keys()].sort();
  }

  // reverse lookup: exact rgb -> 1-based slot (0 for true white), else nil
  index_of(r, g, b) {
    if (r === 255 && g === 255 && b === 255) return 0;
    for (let i = 0; i < this.colors.length; i++) {
      const c = this.colors[i];
      if (c[0] === r && c[1] === g && c[2] === b) return i + 1;
    }
    return null;
  }

  colorsOf(name) {
    const src = name == null ? this.colors : this.custom.get(name);
    if (!src) return null;
    return src.map((c) => rgbHex(c));
  }

  // palette.png override: row-major RGB pixels, any rectangular size.
  loadFromPixels(pixels) {
    const colors = [];
    for (let i = 0; i + 2 < pixels.length; i += 3) {
      colors.push([pixels[i], pixels[i + 1], pixels[i + 2]]);
    }
    this.colors = colors.length > 0 ? colors : PICO8.map((c) => c.slice());
    this.override = "palette.png";
  }
}

export function rgbHex(c) {
  const h = (n) => Math.round(n).toString(16).padStart(2, "0");
  return "#" + h(c[0]) + h(c[1]) + h(c[2]);
}

// Accepts "#rrggbb", "0xRRGGBB", a dense number 1..n (0xRRGGBB integer), or
// a palette slot number. Returns [r, g, b]. (The shim's safe_color contract.)
export function parseColor(v) {
  if (typeof v === "number") {
    if (v >= 0 && v <= 255 && Number.isInteger(v)) return null; // slot number
    const r = (v >> 16) & 0xff, g = (v >> 8) & 0xff, b = v & 0xff;
    return [r, g, b];
  }
  if (typeof v === "string") {
    let s = v.trim();
    if (s[0] === "#") s = s.slice(1);
    if (s.startsWith("0x")) s = s.slice(2);
    if (s.length === 6) {
      const n = parseInt(s, 16);
      if (!Number.isNaN(n)) return [(n >> 16) & 0xff, (n >> 8) & 0xff, n & 0xff];
    }
  }
  return null;
}
