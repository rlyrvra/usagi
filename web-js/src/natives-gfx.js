// web-js/src/natives-gfx.js (v1.1)
// The `gfx` global — the browser twin of core/api/gfx + the draw primitives.
// Color = palette slot (1-based; 0 = true white; out of range = magenta);
// alpha optional 1.0; thickness optional 1; tint = COLOR_TRUE_WHITE identity.
// Multi-returns ride wasmoon's LuaMultiReturn. Batch entry shapes per
// meta/gfx.lua. All draws defer through the renderer's batches.
import "../vendor/wasmoon.js";
const LuaMultiReturn = () => globalThis.wasmoon.LuaMultiReturn;
import { parseColor } from "./palette.js";

const IDENTITY = [1, 1, 1, 1];
const dvScratch = new DataView(new ArrayBuffer(4));

export function installGfx(ctx) {
  const { renderer, palette, assets } = ctx;

  function colF(colorIdx, alpha) {
    const a = alpha == null ? 1 : alpha;
    const c = palette.slot(colorIdx);
    return [c[0] / 255, c[1] / 255, c[2] / 255, a];
  }
  function num(v, dflt) {
    if (typeof v === "number" && !Number.isNaN(v)) return v;
    return dflt != null ? dflt : 0;
  }
  // Lua 1..n tables may arrive as JS arrays or objects keyed 1..n; both ok.
  function seq(t) {
    if (Array.isArray(t)) return t;
    if (t && typeof t === "object") {
      const keys = Object.keys(t)
        .map(Number)
        .filter((k) => Number.isInteger(k) && k >= 1)
        .sort((a, b) => a - b);
      const out = [];
      for (let i = 0; i < keys.length; i++) {
        if (keys[i] !== i + 1) break;
        out.push(t[keys[i]]);
      }
      return out;
    }
    return [];
  }
  function bufId(b) {
    if (typeof b === "number") return b;
    if (b && typeof b === "object" && b.handle != null) return b.handle;
    return null;
  }

  const G = {};

  // ---- clear ----
  G.clear = (colorIdx, alpha) => {
    const c = colF(colorIdx == null ? 1 : colorIdx, alpha == null ? 1 : alpha);
    renderer.pendingClear = c;
  };

  // ---- shapes ----
  G.rect = (x, y, w, h, colorIdx, alpha) =>
    renderer.rectStroke(num(x), num(y), num(w), num(h), 1, colF(colorIdx, alpha));
  G.rect_fill = (x, y, w, h, colorIdx, alpha) =>
    renderer.rectFill(num(x), num(y), num(w), num(h), colF(colorIdx, alpha));
  G.rect_ex = (x, y, w, h, thickness, colorIdx, alpha) =>
    renderer.rectStroke(num(x), num(y), num(w), num(h), Math.max(1, num(thickness, 1)), colF(colorIdx, alpha));
  G.rect_rot_fill = (x, y, w, h, rotation, colorIdx, alpha) => {
    const c = colF(colorIdx, alpha);
    const cx = num(x) + num(w) / 2, cy = num(y) + num(h) / 2;
    const cs = Math.cos(rotation || 0), sn = Math.sin(rotation || 0);
    const hw = num(w) / 2, hh = num(h) / 2;
    const corner = (dx, dy) => [cx + dx * cs - dy * sn, cy + dx * sn + dy * cs];
    const p1 = corner(-hw, -hh), p2 = corner(hw, -hh), p3 = corner(hw, hh), p4 = corner(-hw, hh);
    renderer._shapeQuad(p1[0], p1[1], p2[0], p2[1], p3[0], p3[1], p4[0], p4[1], c);
  };
  G.circ = (x, y, r, colorIdx, alpha) =>
    renderer.circRing(num(x), num(y), num(r), 1, colF(colorIdx, alpha));
  G.circ_fill = (x, y, r, colorIdx, alpha) =>
    renderer.circFill(num(x), num(y), num(r), colF(colorIdx, alpha));
  G.circ_ex = (x, y, r, thickness, colorIdx, alpha) =>
    renderer.circRing(num(x), num(y), num(r), Math.max(1, num(thickness, 1)), colF(colorIdx, alpha));
  G.elli = (x, y, rx, ry, colorIdx, alpha) =>
    renderer.circRing(num(x), num(y), Math.max(num(rx), num(ry)), 1, colF(colorIdx, alpha));
  G.elli_fill = (x, y, rx, ry, colorIdx, alpha) =>
    renderer.ellipseFill(num(x), num(y), num(rx), num(ry), 0, colF(colorIdx, alpha));
  G.elli_ex = (x, y, rx, ry, thickness, colorIdx, alpha) =>
    renderer.ellipseRing(num(x), num(y), num(rx), num(ry), Math.max(1, num(thickness, 1)), colF(colorIdx, alpha));
  G.elli_rot_fill = (x, y, rx, ry, rotation, colorIdx, alpha) =>
    renderer.ellipseFill(num(x), num(y), num(rx), num(ry), rotation || 0, colF(colorIdx, alpha));
  G.line = (x1, y1, x2, y2, colorIdx, alpha) =>
    renderer.lineQuad(num(x1), num(y1), num(x2), num(y2), 1, colF(colorIdx, alpha));
  G.line_ex = (x1, y1, x2, y2, thickness, colorIdx, alpha) =>
    renderer.lineQuad(num(x1), num(y1), num(x2), num(y2), Math.max(1, num(thickness, 1)), colF(colorIdx, alpha));
  G.tri = (x1, y1, x2, y2, x3, y3, colorIdx, alpha) => {
    const c = colF(colorIdx, alpha);
    renderer.lineQuad(num(x1), num(y1), num(x2), num(y2), 1, c);
    renderer.lineQuad(num(x2), num(y2), num(x3), num(y3), 1, c);
    renderer.lineQuad(num(x3), num(y3), num(x1), num(y1), 1, c);
  };
  G.tri_fill = (x1, y1, x2, y2, x3, y3, colorIdx, alpha) =>
    renderer.triFill(num(x1), num(y1), num(x2), num(y2), num(x3), num(y3), colF(colorIdx, alpha));
  G.px = (x, y, colorIdx, alpha) =>
    renderer.rectFill(num(x), num(y), 1, 1, colF(colorIdx, alpha));
  G.poly_ex = (points, thickness, colorIdx, alpha) => {
    const pts = seq(points);
    const t = Math.max(1, num(thickness, 1));
    const c = colF(colorIdx, alpha);
    for (let i = 0; i + 1 < pts.length; i++) {
      const a = pts[i], b = pts[i + 1];
      const ax = num(a[0] != null ? a[0] : a.x), ay = num(a[1] != null ? a[1] : a.y);
      const bx = num(b[0] != null ? b[0] : b.x), by = num(b[1] != null ? b[1] : b.y);
      renderer.lineQuad(ax, ay, bx, by, t, c);
    }
  };
  G.polyline_ex = (points, thickness, colorIdx, alpha) => G.poly_ex(points, thickness, colorIdx, alpha);
  G.poly_fill = (points, colorIdx, alpha) => {
    const pts = seq(points).map((p) => [num(p[0] != null ? p[0] : p.x), num(p[1] != null ? p[1] : p.y)]);
    renderer.polyFill(pts, colF(colorIdx, alpha));
  };
  G.poly_grad = (points, colorA, colorB, angle, alpha) => {
    // gradient fill: project each vertex on the angle axis, two-stop color
    const pts = seq(points).map((p) => [num(p[0] != null ? p[0] : p.x), num(p[1] != null ? p[1] : p.y)]);
    if (pts.length < 3) return;
    const ca = colF(colorA, alpha), cb = colF(colorB, alpha);
    const cs = Math.cos(angle || 0), sn = Math.sin(angle || 0);
    let minT = Infinity, maxT = -Infinity;
    for (const [x, y] of pts) {
      const t = x * cs + y * sn;
      if (t < minT) minT = t;
      if (t > maxT) maxT = t;
    }
    const span = maxT - minT || 1;
    for (let i = 1; i + 1 < pts.length; i++) {
      const tri = [pts[0], pts[i], pts[i + 1]];
      const ts = tri.map(([x, y]) => (x * cs + y * sn - minT) / span);
      renderer._shapeTriGrad(tri[0], tri[1], tri[2], ts, ca, cb);
    }
  };

  // ---- sprites ----
  const SS = () => ctx.spriteSize;
  function sheetRect(index) {
    const ss = SS();
    const i = index - 1;
    const cols = Math.max(1, Math.floor(assets.sheetW / ss));
    return [(i % cols) * ss, Math.floor(i / cols) * ss, ss, ss];
  }
  function sheetQuad(sx, sy, sw, sh, dx, dy, dw, dh, flipX, flipY, rotation, tintIdx, alpha) {
    if (!renderer.sheetTexture) return;
    const a = alpha == null ? 1 : alpha;
    let c;
    if (tintIdx == null || tintIdx === 0) c = [1, 1, 1, a];
    else {
      const t = palette.slot(tintIdx);
      c = [t[0] / 255, t[1] / 255, t[2] / 255, a];
    }
    renderer.quad(renderer.sheetTexture, sx, sy, sw, sh, assets.sheetW, assets.sheetH,
      dx, dy, dw, dh, rotation || 0, !!flipX, !!flipY, c);
  }
  function imgEntry(name) {
    const n = String(name);
    return assets.images.get(n) || assets.images.get(n.replace(/\.png$/, ""));
  }
  function imgQuad(img, sx, sy, sw, sh, dx, dy, dw, dh, flipX, flipY, rotation, tintIdx, alpha) {
    const a = alpha == null ? 1 : alpha;
    let c;
    if (tintIdx == null || tintIdx === 0) c = [1, 1, 1, a];
    else {
      const t = palette.slot(tintIdx);
      c = [t[0] / 255, t[1] / 255, t[2] / 255, a];
    }
    renderer.quad(img.texture, sx, sy, sw, sh, img.w, img.h, dx, dy, dw, dh,
      rotation || 0, !!flipX, !!flipY, c);
  }

  G.spr = (index, x, y, alpha) => {
    const [sx, sy, ss, ss2] = sheetRect(index);
    sheetQuad(sx, sy, ss, ss2, num(x), num(y), ss, ss2, false, false, 0, 0, alpha);
  };
  G.spr_ex = (index, x, y, flipX, flipY, rotation, tint, alpha) => {
    const [sx, sy, ss, ss2] = sheetRect(index);
    sheetQuad(sx, sy, ss, ss2, num(x), num(y), ss, ss2, !!flipX, !!flipY, rotation || 0, tint, alpha);
  };
  G.sspr = (sx, sy, sw, sh, dx, dy, alpha) =>
    sheetQuad(num(sx), num(sy), num(sw), num(sh), num(dx), num(dy), num(sw), num(sh), false, false, 0, 0, alpha);
  G.sspr_ex = (sx, sy, sw, sh, dx, dy, dw, dh, flipX, flipY, rotation, tint, alpha) =>
    sheetQuad(num(sx), num(sy), num(sw), num(sh), num(dx), num(dy),
      num(dw, num(sw)), num(dh, num(sh)), !!flipX, !!flipY, rotation || 0, tint, alpha);

  G.img = (name, x, y, alpha) => {
    const img = imgEntry(name);
    if (!img) return;
    imgQuad(img, 0, 0, img.w, img.h, num(x), num(y), img.w, img.h, false, false, 0, 0, alpha);
  };
  G.img_ex = (name, x, y, flipX, flipY, rotation, tint, alpha) => {
    const img = imgEntry(name);
    if (!img) return;
    imgQuad(img, 0, 0, img.w, img.h, num(x), num(y), img.w, img.h, !!flipX, !!flipY, rotation || 0, tint, alpha);
  };
  G.img_sspr = (name, sx, sy, sw, sh, dx, dy, alpha) => {
    const img = imgEntry(name);
    if (!img) return;
    imgQuad(img, num(sx), num(sy), num(sw), num(sh), num(dx), num(dy), num(sw), num(sh), false, false, 0, 0, alpha);
  };
  G.img_sspr_ex = (name, sx, sy, sw, sh, dx, dy, dw, dh, flipX, flipY, rotation, tint, alpha) => {
    const img = imgEntry(name);
    if (!img) return;
    imgQuad(img, num(sx), num(sy), num(sw), num(sh), num(dx), num(dy), num(dw), num(dh),
      !!flipX, !!flipY, rotation || 0, tint, alpha);
  };
  G.has_img = (name) => (imgEntry(name) ? true : false);
  G.img_size = (name) => {
    const img = imgEntry(name);
    const MR = globalThis.wasmoon.LuaMultiReturn;
    return img ? MR.of(img.w, img.h) : MR.of(undefined, undefined);
  };

  // ---- batching ----
  function flatPairs(positions) {
    const flat = seq(positions);
    const out = [];
    for (let i = 0; i + 1 < flat.length; i += 2) out.push([num(flat[i]), num(flat[i + 1])]);
    return out;
  }

  G.texts = (entries) => {
    for (const e of seq(entries)) drawText(String(e[0] == null ? "" : e[0]), num(e[1]), num(e[2]), e[3], e[4]);
  };
  G.rects = (entries) => {
    for (const e of seq(entries)) renderer.rectStroke(num(e[0]), num(e[1]), num(e[2]), num(e[3]), 1, colF(e[4], e[5]));
  };
  G.rects_fill = (entries) => {
    for (const e of seq(entries)) renderer.rectFill(num(e[0]), num(e[1]), num(e[2]), num(e[3]), colF(e[4], e[5]));
  };
  G.rects_ex = (entries) => {
    for (const e of seq(entries)) renderer.rectStroke(num(e[0]), num(e[1]), num(e[2]), num(e[3]), Math.max(1, num(e[4], 1)), colF(e[5], e[6]));
  };
  G.circs = (entries) => {
    for (const e of seq(entries)) renderer.circRing(num(e[0]), num(e[1]), num(e[2]), 1, colF(e[3], e[4]));
  };
  G.circs_fill = (entries) => {
    for (const e of seq(entries)) renderer.circFill(num(e[0]), num(e[1]), num(e[2]), colF(e[3], e[4]));
  };
  G.circs_ex = (entries) => {
    for (const e of seq(entries)) renderer.circRing(num(e[0]), num(e[1]), num(e[2]), Math.max(1, num(e[3], 1)), colF(e[4], e[5]));
  };
  G.ellis = (entries) => {
    for (const e of seq(entries)) renderer.ellipseRing(num(e[0]), num(e[1]), num(e[2]), num(e[3]), 1, colF(e[4], e[5]));
  };
  G.ellis_fill = (entries) => {
    for (const e of seq(entries)) renderer.ellipseFill(num(e[0]), num(e[1]), num(e[2]), num(e[3]), 0, colF(e[4], e[5]));
  };
  G.lines = (entries) => {
    for (const e of seq(entries)) renderer.lineQuad(num(e[0]), num(e[1]), num(e[2]), num(e[3]), 1, colF(e[4], e[5]));
  };
  G.lines_ex = (entries) => {
    for (const e of seq(entries)) renderer.lineQuad(num(e[0]), num(e[1]), num(e[2]), num(e[3]), Math.max(1, num(e[4], 1)), colF(e[5], e[6]));
  };
  G.tris_fill = (entries) => {
    for (const e of seq(entries)) renderer.triFill(num(e[0]), num(e[1]), num(e[2]), num(e[3]), num(e[4]), num(e[5]), colF(e[6], e[7]));
  };
  G.pxs = (entries) => {
    for (const e of seq(entries)) renderer.rectFill(num(e[0]), num(e[1]), 1, 1, colF(e[2], e[3]));
  };

  G.sspr_batch = (sx, sy, sw, sh, positions, dw, dh, flipX, flipY, rotation, tint, alpha) => {
    for (const [px, py] of flatPairs(positions)) {
      sheetQuad(num(sx), num(sy), num(sw), num(sh), px, py, num(dw), num(dh), !!flipX, !!flipY, rotation || 0, tint, alpha);
    }
  };
  G.img_sspr_batch = (name, sx, sy, sw, sh, positions, dw, dh, flipX, flipY, rotation, tint, alpha) => {
    const img = imgEntry(name);
    if (!img) return;
    for (const [px, py] of flatPairs(positions)) {
      imgQuad(img, num(sx), num(sy), num(sw), num(sh), px, py, num(dw), num(dh), !!flipX, !!flipY, rotation || 0, tint, alpha);
    }
  };

  // ---- fill-buffer batching ----
  G.buffer = (capacity) => {
    const id = ctx.nextBufferId++;
    ctx.buffers.set(id, new Float32Array(Math.max(2, num(capacity, 2) * 2)));
    return id;
  };
  G.buffer_addr = (b) => ctx.buffers.get(bufId(b)) || null;
  G.buffer_put = (b, slot, x, y) => {
    const buf = ctx.buffers.get(bufId(b));
    if (buf && slot * 2 + 1 < buf.length) {
      buf[slot * 2] = x;
      buf[slot * 2 + 1] = y;
    }
  };
  G.buffer_pack = (b, bytes) => {
    const buf = ctx.buffers.get(bufId(b));
    if (!buf || typeof bytes !== "string") return;
    const n = Math.min(Math.floor(bytes.length / 4), buf.length);
    // little-endian f32 fields (string.pack "<f")
    for (let i = 0; i < n; i++) {
      const b0 = bytes.charCodeAt(i * 4) & 0xff;
      const b1 = bytes.charCodeAt(i * 4 + 1) & 0xff;
      const b2 = bytes.charCodeAt(i * 4 + 2) & 0xff;
      const b3 = bytes.charCodeAt(i * 4 + 3) & 0xff;
      dvScratch.setUint8(0, b0);
      dvScratch.setUint8(1, b1);
      dvScratch.setUint8(2, b2);
      dvScratch.setUint8(3, b3);
      buf[i] = dvScratch.getFloat32(0, true);
    }
  };
  G.buffer_free = (b) => { ctx.buffers.delete(bufId(b)); };
  G.sspr_batch_buf = (b, count, sx, sy, sw, sh, dw, dh, flipX, flipY, rotation, tint, alpha) => {
    const buf = ctx.buffers.get(bufId(b));
    if (!buf) return;
    for (let i = 0; i < count; i++) {
      sheetQuad(num(sx), num(sy), num(sw), num(sh), buf[i * 2], buf[i * 2 + 1],
        num(dw), num(dh), !!flipX, !!flipY, rotation || 0, tint, alpha);
    }
  };
  G.img_sspr_batch_buf = (name, b, count, sx, sy, sw, sh, dw, dh, flipX, flipY, rotation, tint, alpha) => {
    const img = imgEntry(name);
    const buf = ctx.buffers.get(bufId(b));
    if (!buf || !img) return;
    for (let i = 0; i < count; i++) {
      imgQuad(img, num(sx), num(sy), num(sw), num(sh), buf[i * 2], buf[i * 2 + 1],
        num(dw), num(dh), !!flipX, !!flipY, rotation || 0, tint, alpha);
    }
  };
  G.gpu_pxs_draw = (b, count, size) => {
    const buf = ctx.buffers.get(bufId(b));
    if (!buf) return;
    const s = num(size, 1);
    for (let i = 0; i < count; i++) renderer.rectFill(buf[i * 2], buf[i * 2 + 1], s, s, IDENTITY);
  };
  G.gpu_sspr_draw = (b, count, sx, sy, sw, sh, dw, dh, flipX, flipY, tint, alpha) => {
    const buf = ctx.buffers.get(bufId(b));
    if (!buf) return;
    for (let i = 0; i < count; i++) {
      sheetQuad(num(sx), num(sy), num(sw), num(sh), buf[i * 2], buf[i * 2 + 1],
        num(dw), num(dh), !!flipX, !!flipY, 0, tint, alpha);
    }
  };

  // ---- text ----
  function drawText(str, x, y, colorIdx, alpha) {
    const f = ctx.font;
    if (!f) return;
    const c = colF(colorIdx == null ? 8 : colorIdx, alpha);
    let penX = x, penY = y;
    for (const ch of String(str)) {
      if (ch === "\n") {
        penX = x;
        penY += f.lineHeight;
        continue;
      }
      const g = f.glyph(ch.codePointAt(0));
      if (!g) continue;
      renderer.quad(f.texture, g.x, g.y, g.w, g.h, f.imgW, f.imgH,
        penX + g.ox, penY + g.oy, g.w, g.h, 0, false, false, c);
      penX += g.advance;
    }
  }
  G.text = (str, x, y, colorIdx, alpha) => drawText(str, num(x), num(y), colorIdx, alpha);
  G.text_ex = (str, x, y, scale, rotation, colorIdx, alpha, spacing) => {
    const f = ctx.font;
    if (!f) return;
    const s = num(scale, 1);
    const c = colF(colorIdx == null ? 8 : colorIdx, alpha);
    const sp = num(spacing, 0);
    const rot = rotation || 0;
    if (rot !== 0) {
      // rotated text: per-glyph quads with a pen transform
      const cs = Math.cos(rot), sn = Math.sin(rot);
      let penX = 0, penY = 0;
      for (const ch of String(str)) {
        if (ch === "\n") {
          penX = 0;
          penY += f.lineHeight * s;
          continue;
        }
        const g = f.glyph(ch.codePointAt(0));
        if (!g) continue;
        const wx = num(x) + penX * cs - penY * sn;
        const wy = num(y) + penX * sn + penY * cs;
        renderer.quad(f.texture, g.x, g.y, g.w, g.h, f.imgW, f.imgH,
          wx + g.ox * s * cs, wy + g.ox * s * sn, g.w * s, g.h * s, rot, false, false, c);
        penX += (g.advance + sp) * s;
      }
      return;
    }
    let penX = num(x), penY = num(y);
    for (const ch of String(str)) {
      if (ch === "\n") {
        penX = num(x);
        penY += f.lineHeight * s;
        continue;
      }
      const g = f.glyph(ch.codePointAt(0));
      if (!g) continue;
      renderer.quad(f.texture, g.x, g.y, g.w, g.h, f.imgW, f.imgH,
        penX + g.ox * s, penY + g.oy * s, g.w * s, g.h * s, 0, false, false, c);
      penX += (g.advance + sp) * s;
    }
  };

  // ---- pixel reads ----
  function pxFromCanvas(canvas, x, y, texW, texH) {
    x = Math.floor(num(x, 0));
    y = Math.floor(num(y, 0));
    if (x < 0 || y < 0 || x >= texW || y >= texH) return null;
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    const d = ctx.getImageData(x, y, 1, 1).data;
    if (d[3] < 8) return null; // fully transparent: the four-nil contract
    return [d[0], d[1], d[2], d[3]];
  }
  const MR = globalThis.wasmoon.LuaMultiReturn;
  const NIL4 = () => MR.of(undefined, undefined, undefined, undefined);
  G.get_img_px = (name, x, y) => {
    const img = imgEntry(name);
    if (!img) return NIL4();
    const px = pxFromCanvas(img.canvas, x, y, img.w, img.h);
    if (!px) return NIL4();
    return MR.of(px[0], px[1], px[2], palette.index_of(px[0], px[1], px[2]));
  };
  G.get_spr_px = (index, x, y) => {
    const c = assets.sheetCanvas;
    if (!c || !renderer.sheetTexture) return NIL4();
    const px = pxFromCanvas(c, x, y, assets.sheetW, assets.sheetH);
    if (!px) return NIL4();
    return MR.of(px[0], px[1], px[2], palette.index_of(px[0], px[1], px[2]));
  };
  G.get_px = (x, y) => {
    // reads the most recently rendered RT (expensive on web, matching the
    // engine's contract). Off-screen or pre-first-frame: four nils.
    const rtPix = renderer.readRtPixel(num(x, 0), num(y, 0));
    if (!rtPix) return NIL4();
    return MR.of(rtPix[0], rtPix[1], rtPix[2], palette.index_of(rtPix[0], rtPix[1], rtPix[2]));
  };

  // ---- clip ----
  G.clip_begin = (x, y, w, h) => renderer.clipBegin(num(x), num(y), num(w), num(h));
  G.clip_end = () => renderer.clipEnd();

  // ---- palette ----
  G.palette_define = (name, colors) => {
    palette.define(String(name), seq(colors).map((v) => {
      if (typeof v === "string") return parseColor(v) || [255, 0, 255];
      if (typeof v === "number") return [(v >> 16) & 0xff, (v >> 8) & 0xff, v & 0xff];
      return [255, 0, 255];
    }));
  };
  G.palette_use = (name) => {
    if (!palette.use(String(name))) {
      throw new Error("gfx.palette_use: unknown palette '" + name + "'");
    }
  };
  G.palette_reset = () => palette.reset();
  G.palette_active = () => palette.active();
  G.palette_names = () => palette.names();
  G.palette_colors = (name) => palette.colorsOf(name == null ? null : String(name));

  // ---- GPU caps + compute (raise per the gpu_caps pattern) ----
  G.gpu_caps = () => ({
    backend: "webgl2",
    compute: false,
    particles: ctx.particlesEnabled === true,
    compute_group: 0,
    compute_invocations: 0,
  });
  G.compute_load = () => {
    throw new Error(
      "gfx.compute_load: compute shaders are a desktop GL 4.3 feature; " +
      "this target reports gfx.gpu_caps().compute == false",
    );
  };
  G.compute_uniform = () => {};
  G.compute_dispatch = () => {};
  G.ssbo_create = () => {
    throw new Error(
      "gfx.ssbo_create: SSBOs are a desktop GL 4.3 feature; use gfx.buffer on this target",
    );
  };

  // ---- shader_set (sync; sources pre-warmed at boot) ----
  G.shader_set = (name) => {
    if (name == null || name === "none" || name === "") {
      renderer.setBlitShader(null);
      return;
    }
    const n = String(name);
    const src = ctx.shaderCache.get(n);
    if (!src) {
      throw new Error("gfx.shader_set: shader '" + n + "' not found (shaders/" + n + ".fs)");
    }
    renderer.setBlitShader(src);
  };
  G.shader_uniform = (name, value) => {
    renderer.setShaderUniform(String(name), value);
  };
  // accent path: accepted, no-op on this target (the engine's per-sprite
  // shader pool is a GL-desktop surface; sprites draw untinted-shader)
  G.sprite_shader_load = (name) => {
    void name;
    return true;
  };
  G.sprite_shader_set = (name) => {
    void name;
    return true;
  };
  G.sprite_shader_uniform = () => {};
  G.sprite_shader_clear = () => {};

  // ---- GPU particle pool (P0: disabled; GP.no-ops via gpu_caps().particles=false) ----
  G.gpu_part_init = () => {
    throw new Error(
      "gfx.gpu_part_init: the GPU particle pool is a desktop GL 3.3+ feature; " +
      "this target reports gfx.gpu_caps().particles == false",
    );
  };
  G.gpu_part_spawn = () => {};
  G.gpu_part_draw = () => {};
  G.gpu_part_free = () => {};
  G.gpu_part_count = () => 0;
  G.gpu_part_clear = () => {};
  G.gpu_part_time_scale = () => {};

  const constants = {
    COLOR_TRUE_WHITE: 0,
    COLOR_BLACK: 1,
    COLOR_DARK_BLUE: 2,
    COLOR_DARK_PURPLE: 3,
    COLOR_DARK_GREEN: 4,
    COLOR_BROWN: 5,
    COLOR_DARK_GRAY: 6,
    COLOR_LIGHT_GRAY: 7,
    COLOR_WHITE: 8,
    COLOR_RED: 9,
    COLOR_ORANGE: 10,
    COLOR_YELLOW: 11,
    COLOR_GREEN: 12,
    COLOR_BLUE: 13,
    COLOR_INDIGO: 14,
    COLOR_PINK: 15,
    COLOR_PEACH: 16,
  };
  return { fns: G, constants };
}
