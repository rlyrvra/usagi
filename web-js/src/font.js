// web-js/src/font.js (v1.0)
// The engine font loader, browser twin of core/assets/font.rs.
// Two fonts: the bundled monogram atlas (engine UI) and the user font
// (font.png at project root, glyph metadata in a "usagi-font" zTXt chunk).
// Metrics: { line_height, glyphs: { "<cp>": {x,y,w,h,advance,ox,oy} } }.

// Scan a PNG byte stream for the zTXt chunk and inflate its text.
// DecompressionStream("deflate") inflates zlib envelopes (RFC 1950), which is
// exactly what PNG zTXt carries. The CRC is not verified (matches the
// engine's chunk scan posture).
async function extractMetadata(pngBytes, keyword) {
  const dv = new DataView(pngBytes.buffer, pngBytes.byteOffset, pngBytes.byteLength);
  // signature 8 bytes, then chunks: len(4) type(4) data(len) crc(4)
  let off = 8;
  while (off + 8 <= pngBytes.length) {
    const len = dv.getUint32(off);
    const type = String.fromCharCode(
      dv.getUint8(off + 4), dv.getUint8(off + 5), dv.getUint8(off + 6), dv.getUint8(off + 7),
    );
    if (type === "zTXt") {
      const data = pngBytes.subarray(off + 8, off + 8 + len);
      // keyword\0 compression_method deflate_data
      let kEnd = data.indexOf(0);
      if (kEnd < 0) throw new Error("zTXt: no keyword terminator");
      const kw = new TextDecoder("latin1").decode(data.subarray(0, kEnd));
      if (kw === keyword) {
        const comp = data[kEnd + 1];
        if (comp !== 0) throw new Error("zTXt: unsupported compression method " + comp);
        const zdata = data.subarray(kEnd + 2);
        const ds = new DecompressionStream("deflate");
        const stream = new Blob([zdata]).stream().pipeThrough(ds);
        const buf = await new Response(stream).arrayBuffer();
        return new TextDecoder("latin1").decode(buf);
      }
    }
    off += 12 + len; // len + type + data + crc
  }
  throw new Error("no " + keyword + " zTXt chunk");
}

export class Font {
  constructor(atlasImage, meta, texture) {
    this.image = atlasImage;
    void atlasImage;
    this.meta = meta;
    this.texture = texture; // THREE texture
    this.lineHeight = meta.line_height || 12;
    this.baseSize = this.lineHeight;
    this.glyphs = new Map();
    for (const [cp, g] of Object.entries(meta.glyphs || {})) {
      this.glyphs.set(Number(cp), g);
    }
    this.imgW = atlasImage.width || meta.atlas_w;
    this.imgH = atlasImage.height || meta.atlas_h;
  }

  glyph(cp) {
    return this.glyphs.get(cp) || null;
  }

  // The engine's measure contract: pixel width, height = line height.
  measure(text, fontSize) {
    const scale = (fontSize || this.baseSize) / this.baseSize;
    let w = 0;
    let maxH = 0;
    const str = String(text == null ? "" : text);
    for (const ch of str) {
      if (ch === "\n") {
        maxH += this.lineHeight * scale;
        w = Math.max(w, 0);
        continue;
      }
      const cp = ch.codePointAt(0);
      const g = this.glyph(cp);
      if (g) {
        w += g.advance * scale;
        maxH = Math.max(maxH, (g.h || 0) * scale);
      }
    }
    return [Math.round(w), Math.round(maxH > 0 ? Math.max(maxH, this.lineHeight * scale) : this.lineHeight * scale)];
  }
}

// Loads a font atlas (image already decoded into an ImageBitmap/canvas).
export async function loadFont(imageBytes, makeTexture) {
  const json = await extractMetadata(imageBytes, "usagi-font");
  let meta;
  try {
    meta = JSON.parse(json);
  } catch (e) {
    throw new Error("font metadata JSON: " + e.message);
  }
  const bmp = await decodePng(imageBytes);
  const tex = makeTexture(bmp.canvas);
  return new Font(bmp.canvas, meta, tex);
}

// Decode PNG bytes -> canvas (2d). Returns { canvas }.
export async function decodePng(bytes) {
  const blob = new Blob([bytes], { type: "image/png" });
  const bmp = await createImageBitmap(blob);
  const canvas = document.createElement("canvas");
  canvas.width = bmp.width;
  canvas.height = bmp.height;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  ctx.drawImage(bmp, 0, 0);
  bmp.close && bmp.close();
  return { canvas };
}

// Read back pixels (RGBA8) — for palette.png override + get_px.
export function canvasPixels(canvas) {
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  const img = ctx.getImageData(0, 0, canvas.width, canvas.height);
  return img.data;
}

export { extractMetadata };
