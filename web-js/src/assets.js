// web-js/src/assets.js (v1.0)
// Project assets over HTTP: sprites.png sheet, named images (sprites/*.png),
// font.png (+ bundled monogram fallback), shaders, music/sfx bytes.
// The manifest endpoint lists what exists so has_img/img_size answer without
// network stalls.

export class Assets {
  constructor(baseUrl, fetchImpl) {
    this.baseUrl = baseUrl;
    this.fetchImpl = fetchImpl || ((u) => fetch(u));
    this.sheetW = 0;
    this.sheetH = 0;
    this.images = new Map(); // name -> {texture, w, h, canvas}
    this.manifest = { sprites: [], modules: {}, data: [], shaders: [] };
  }

  setManifest(m) {
    this.manifest = m;
  }

  url(path) {
    // absolute paths ("/runtime-lua/...") bypass the project base
    if (path.startsWith("/")) return encodePath(path);
    return this.baseUrl + encodePath(path);
  }

  async fetchBytes(path) {
    const res = await this.fetchImpl(this.url(path));
    if (!res.ok) return null;
    return new Uint8Array(await res.arrayBuffer());
  }

  async fetchText(path) {
    const res = await this.fetchImpl(this.url(path));
    if (!res.ok) return null;
    return await res.text();
  }

  async loadSheet(decodePng, makeTexture) {
    const bytes = await this.fetchBytes("sprites.png");
    if (!bytes) return null;
    const { canvas } = await decodePng(bytes);
    this.sheetW = canvas.width;
    this.sheetH = canvas.height;
    this.sheetCanvas = canvas;
    return makeTexture(canvas);
  }

  async loadNamedImages(decodePng, makeTexture) {
    const names = this.manifest.sprites || [];
    for (const name of names) {
      const bytes = await this.fetchBytes("sprites/" + name + ".png");
      if (!bytes) continue;
      const { canvas } = await decodePng(bytes);
      this.images.set(name, {
        texture: makeTexture(canvas),
        w: canvas.width,
        h: canvas.height,
        canvas,
      });
    }
  }
}

function encodePath(p) {
  return p
    .split("/")
    .map((s) => encodeURIComponent(s))
    .join("/");
}
