// web-js/src/renderer.js (v1.1)
// The ThreeJS renderer: the browser twin of the engine's raylib draw stack.
//
// Frame shape (mirrors session/frame.rs run_draw + blit_and_overlay):
//   1. game draws into an RT at GAME_W x GAME_H, painter's order, y-down
//   2. flash + transition overlays in RT pixels, camera identity (after _draw)
//   3. blit the RT to the canvas: letterbox + pixel-perfect scale, the
//      gfx.shader_set full-screen shader, shake on the blit rect only.
//
// Batching discipline (mirrors rlgl): every draw appends into preallocated
// typed arrays; drawing into a batch flushes all OTHER pending batches
// first, so painter's order survives across texture and family switches.
//
// Camera (mirrors draw_context.rs): screen = (world - offset) * zoom,
// applied as the projection at flush time (the modelview is a uniform at
// flush); camera changes flush pending batches first.
import * as THREE from "../vendor/three.module.min.js";

const SHAPE_VERTS = 262144; // vertex capacity of the shape batch
const QUAD_VERTS = 131072; // vertex capacity per texture batch

function makeDynamic(geom, name, itemSize, verts) {
  const arr = new Float32Array(verts * itemSize);
  const attr = new THREE.BufferAttribute(arr, itemSize);
  attr.setUsage(THREE.DynamicDrawUsage);
  geom.setAttribute(name, attr);
  return attr;
}

// One triangle batch over a single texture (null texture = pure shapes).
class TriBatch {
  constructor(texture, geomSize) {
    this.texture = texture;
    this.geom = new THREE.BufferGeometry();
    const v = geomSize || SHAPE_VERTS;
    this.pos = makeDynamic(this.geom, "position", 3, v);
    this.col = makeDynamic(this.geom, "color", 4, v);
    this.uv = makeDynamic(this.geom, "uv", 2, v);
    this.geom.setDrawRange(0, 0);
    this.n = 0; // vertex count
    this.mesh = new THREE.Mesh(
      this.geom,
      new THREE.MeshBasicMaterial({
        vertexColors: true,
        transparent: true,
        depthTest: false,
        depthWrite: false,
        side: THREE.DoubleSide,
        map: texture || null,
        toneMapped: false,
      }),
    );
    this.mesh.frustumCulled = false;
    this.mesh.renderOrder = 0;
  }
  reset() {
    this.n = 0;
    this.geom.setDrawRange(0, 0);
  }
  push(x, y, u, v, r, g, b, a) {
    const i = this.n;
    this.pos.array[i * 3] = x;
    this.pos.array[i * 3 + 1] = y;
    this.pos.array[i * 3 + 2] = 0;
    this.col.array[i * 4] = r;
    this.col.array[i * 4 + 1] = g;
    this.col.array[i * 4 + 2] = b;
    this.col.array[i * 4 + 3] = a;
    this.uv.array[i * 2] = u;
    this.uv.array[i * 2 + 1] = v;
    this.n = i + 1;
  }
  // `renderer.render` with the batch live; `cam` = {x, y, zoom} or null
  // (identity — overlay draws speak RT pixels).
  flush(renderer, scene, camera, cam) {
    if (this.n === 0) return;
    if (!this.mesh.parent) scene.add(this.mesh);
    this.geom.setDrawRange(0, this.n);
    this.pos.needsUpdate = true;
    this.col.needsUpdate = true;
    this.uv.needsUpdate = true;
    if (cam) {
      camera.position.set(cam.x, cam.y, 0);
      camera.zoom = cam.zoom;
    } else {
      camera.position.set(0, 0, 0);
      camera.zoom = 1;
    }
    camera.updateProjectionMatrix();
    renderer.render(scene, camera);
    this.reset();
  }
}

export class Renderer {
  constructor(canvas) {
    this.canvas = canvas;
    this.renderer = new THREE.WebGLRenderer({
      canvas,
      antialias: false,
      alpha: false,
      preserveDrawingBuffer: true, // screenshot/toDataURL need the buffer preserved
      powerPreference: "high-performance",
    });
    this.renderer.autoClear = false;
    this.renderer.setClearColor(0x000000, 1);
    // raylib passes colors through 1:1: no sRGB conversion anywhere.
    this.renderer.outputColorSpace = THREE.LinearSRGBColorSpace;
    this.gameW = 320;
    this.gameH = 180;
    this.rt = null; // created on configure()
    this.rtScene = new THREE.Scene();
    // y-down ortho: (left, right, top, bottom) = (0, W, 0, H) maps y=0 to
    // the top edge, y=H to the bottom edge.
    this.rtCamera = new THREE.OrthographicCamera(0, 1, 0, 1, -1000, 1000);
    // The shape batch (no texture; vertex colors only).
    this.shapes = new TriBatch(null, SHAPE_VERTS);
    // Texture batches keyed by texture (sprites, font, images).
    this.texMap = new Map();
    // Camera stack state (mirror of draw_context.rs CameraStack).
    this.cam = { x: 0, y: 0, zoom: 1.0 };
    this.camStack = [];
    // Blit pass state.
    this.blitScene = new THREE.Scene();
    this.blitCamera = new THREE.OrthographicCamera(0, 1, 0, 1, -10, 10);
    this.blitMesh = null;
    this.blitShader = null; // {material} when gfx.shader_set
    this.view = { scale: 1, tx: 0, ty: 0 };
    this.shake = { dx: 0, dy: 0 };
    this.pixelPerfect = "auto";
    this.overlayOps = [];
    this.sheetTexture = null;
    this.stats = { flushes: 0 };
  }

  configure(gameW, gameH, canvasW, canvasH, pixelPerfect) {
    this.gameW = gameW;
    this.gameH = gameH;
    this.pixelPerfect = pixelPerfect || "auto";
    this.renderer.setPixelRatio(1);
    this.renderer.setSize(canvasW, canvasH, false);
    this.rtCamera.left = 0;
    this.rtCamera.right = gameW;
    this.rtCamera.top = 0;
    this.rtCamera.bottom = gameH;
    this.rtCamera.updateProjectionMatrix();
    if (this.rt) this.rt.dispose();
    this.rt = new THREE.WebGLRenderTarget(gameW, gameH, {
      minFilter: THREE.NearestFilter,
      magFilter: THREE.NearestFilter,
      depthBuffer: false,
      stencilBuffer: false,
      generateMipmaps: false,
    });
    // the blit quad: a 2-triangle quad repositioned per frame
    const g = new THREE.BufferGeometry();
    g.setAttribute(
      "position",
      new THREE.BufferAttribute(
        new Float32Array([0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 0, 0, 1, 1, 0, 0, 1, 0]),
        3,
      ),
    );
    g.setAttribute(
      "uv",
      new THREE.BufferAttribute(
        new Float32Array([0, 1, 1, 1, 1, 0, 0, 1, 1, 0, 0, 0]),
        2,
      ),
    );
    this.blitMesh = new THREE.Mesh(g, this._defaultBlitMaterial());
    this.blitMesh.frustumCulled = false;
    this.blitScene.add(this.blitMesh);
    this.updateView();
  }

  // game_view_transform (Letterbox, pixel-perfect Auto default) from
  // platform/render.rs.
  updateView() {
    const sw = this.canvas.width;
    const sh = this.canvas.height;
    let scale = Math.min(sw / this.gameW, sh / this.gameH);
    const int = Math.floor(scale + 0.02);
    if (this.pixelPerfect === "on") scale = Math.max(1, int);
    else if (this.pixelPerfect === "auto" && int >= 1 && scale - int <= 0.15 * int) scale = int;
    if (scale < 1) scale = 1;
    const footW = this.gameW * scale;
    const footH = this.gameH * scale;
    this.view = {
      scale,
      tx: Math.floor(sw / 2) - footW / 2,
      ty: Math.floor(sh / 2) - footH / 2,
    };
  }

  onCanvasResize() {
    this.renderer.setSize(window.innerWidth, window.innerHeight, false);
    this.updateView();
  }

  // ---- camera (draw_context.rs port) ----
  camSet(x, y) {
    this.flushAll();
    this.cam.x = Math.floor(x);
    this.cam.y = Math.floor(y);
  }
  camSetZoom(z) {
    this.flushAll();
    this.cam.zoom = Math.min(20, Math.max(0.05, z));
  }
  camPush() {
    this.flushAll();
    this.camStack.push({ x: this.cam.x, y: this.cam.y, zoom: this.cam.zoom });
  }
  camPop() {
    if (this.camStack.length === 0) {
      throw new Error("camera.pop: nothing to pop (push/pop are unbalanced)");
    }
    this.flushAll();
    this.cam = this.camStack.pop();
  }
  camOffset() {
    return { x: this.cam.x, y: this.cam.y };
  }
  camZoom() {
    return this.cam.zoom;
  }
  worldToRt(x, y) {
    return { x: (x - this.cam.x) * this.cam.zoom, y: (y - this.cam.y) * this.cam.zoom };
  }
  rtToWorld(x, y) {
    return { x: x / this.cam.zoom + this.cam.x, y: y / this.cam.zoom + this.cam.y };
  }

  // ---- flush discipline ----
  _flushBatch(batch, cam) {
    batch.flush(this.renderer, this.rtScene, this.rtCamera, cam);
    this.stats.flushes++;
  }
  flushOthers(except, cam) {
    if (this.shapes !== except) this._flushBatch(this.shapes, cam);
    for (const b of this.texMap.values()) {
      if (b !== except) this._flushBatch(b, cam);
    }
  }
  flushAll() {
    const cam = this.cam;
    this._flushBatch(this.shapes, cam);
    for (const b of this.texMap.values()) this._flushBatch(b, cam);
  }

  // ---- shape primitives (world px; camera applied at flush) ----
  _shapeQuad(x1, y1, x2, y2, x3, y3, x4, y4, col) {
    this.flushOthers(this.shapes, this.cam);
    const s = this.shapes;
    const V = [[x1, y1], [x2, y2], [x3, y3], [x1, y1], [x3, y3], [x4, y4]];
    for (const [x, y] of V) s.push(x, y, 0, 0, col[0], col[1], col[2], col[3]);
  }

  _shapeTri(x1, y1, x2, y2, x3, y3, col) {
    this.flushOthers(this.shapes, this.cam);
    const s = this.shapes;
    s.push(x1, y1, 0, 0, col[0], col[1], col[2], col[3]);
    s.push(x2, y2, 0, 0, col[0], col[1], col[2], col[3]);
    s.push(x3, y3, 0, 0, col[0], col[1], col[2], col[3]);
  }

  rectFill(x, y, w, h, col) {
    this._shapeQuad(x, y, x + w, y, x + w, y + h, x, y + h, col);
  }

  rectStroke(x, y, w, h, t, col) {
    this._shapeQuad(x, y, x + w, y, x + w, y + t, x, y + t, col);
    this._shapeQuad(x, y + h - t, x + w, y + h - t, x + w, y + h, x, y + h, col);
    this._shapeQuad(x, y + t, x + t, y + t, x + t, y + h - t, x, y + h - t, col);
    this._shapeQuad(x + w - t, y + t, x + w, y + t, x + w, y + h - t, x + w - t, y + h - t, col);
  }

  triFill(x1, y1, x2, y2, x3, y3, col) {
    this._shapeTri(x1, y1, x2, y2, x3, y3, col);
  }

  lineQuad(x1, y1, x2, y2, t, col) {
    const dx = x2 - x1;
    const dy = y2 - y1;
    const len = Math.sqrt(dx * dx + dy * dy) || 1;
    const nx = (-dy / len) * t;
    const ny = (dx / len) * t;
    const hx = nx * 0.5;
    const hy = ny * 0.5;
    this._shapeQuad(x1 - hx, y1 - hy, x1 + hx, y1 + hy, x2 + hx, y2 + hy, x2 - hx, y2 - hy, col);
  }

  circFill(x, y, r, col, segs) {
    this.flushOthers(this.shapes, this.cam);
    const n = segs || Math.max(8, Math.min(48, Math.floor(r * 1.2 + 8)));
    const s = this.shapes;
    const step = (Math.PI * 2) / n;
    for (let i = 0; i < n; i++) {
      const a0 = i * step;
      const a1 = (i + 1) * step;
      s.push(x, y, 0, 0, col[0], col[1], col[2], col[3]);
      s.push(x + Math.cos(a0) * r, y + Math.sin(a0) * r, 0, 0, col[0], col[1], col[2], col[3]);
      s.push(x + Math.cos(a1) * r, y + Math.sin(a1) * r, 0, 0, col[0], col[1], col[2], col[3]);
    }
  }

  circRing(x, y, r, t, col, segs) {
    this.flushOthers(this.shapes, this.cam);
    const n = segs || Math.max(12, Math.min(64, Math.floor(r * 1.6 + 10)));
    const s = this.shapes;
    const step = (Math.PI * 2) / n;
    const r0 = Math.max(0.5, r - t * 0.5);
    const r1 = r + t * 0.5;
    for (let i = 0; i < n; i++) {
      const a0 = i * step;
      const a1 = (i + 1) * step;
      const c0 = Math.cos(a0), s0 = Math.sin(a0), c1 = Math.cos(a1), s1 = Math.sin(a1);
      const x00 = x + c0 * r0, y00 = y + s0 * r0;
      const x01 = x + c1 * r0, y01 = y + s1 * r0;
      const x11 = x + c1 * r1, y11 = y + s1 * r1;
      const x10 = x + c0 * r1, y10 = y + s0 * r1;
      s.push(x00, y00, 0, 0, col[0], col[1], col[2], col[3]);
      s.push(x01, y01, 0, 0, col[0], col[1], col[2], col[3]);
      s.push(x11, y11, 0, 0, col[0], col[1], col[2], col[3]);
      s.push(x00, y00, 0, 0, col[0], col[1], col[2], col[3]);
      s.push(x11, y11, 0, 0, col[0], col[1], col[2], col[3]);
      s.push(x10, y10, 0, 0, col[0], col[1], col[2], col[3]);
    }
  }

  polyFill(points, col) {
    const n = points.length;
    if (n < 3) return;
    for (let i = 1; i < n - 1; i++) {
      this._shapeTri(points[0][0], points[0][1], points[i][0], points[i][1], points[i + 1][0], points[i + 1][1], col);
    }
  }

  // rotated ellipse fill (fan); rotation pivots at (x, y)
  ellipseFill(x, y, rx, ry, rot, col, segs) {
    this.flushOthers(this.shapes, this.cam);
    const n = segs || 24;
    const s = this.shapes;
    const step = (Math.PI * 2) / n;
    const cs = rot === 0 ? 1 : Math.cos(rot);
    const sn = rot === 0 ? 0 : Math.sin(rot);
    const pt = (a) => {
      const lx = Math.cos(a) * rx, ly = Math.sin(a) * ry;
      return [x + lx * cs - ly * sn, y + lx * sn + ly * cs];
    };
    for (let i = 0; i < n; i++) {
      const A = pt(i * step), B = pt((i + 1) * step);
      s.push(x, y, 0, 0, col[0], col[1], col[2], col[3]);
      s.push(A[0], A[1], 0, 0, col[0], col[1], col[2], col[3]);
      s.push(B[0], B[1], 0, 0, col[0], col[1], col[2], col[3]);
    }
  }

  // ellipse ring: centered stroke (circ_ex semantics: stroke centered on r)
  ellipseRing(x, y, rx, ry, t, col, segs) {
    this.flushOthers(this.shapes, this.cam);
    const n = segs || 32;
    const s = this.shapes;
    const step = (Math.PI * 2) / n;
    const r0 = 1 - t / (2 * Math.max(0.5, rx));
    const r1 = 1 + t / (2 * Math.max(0.5, rx));
    const pt = (a, k) => [x + Math.cos(a) * rx * k, y + Math.sin(a) * ry * k];
    for (let i = 0; i < n; i++) {
      const a0 = i * step, a1 = (i + 1) * step;
      const A = pt(a0, r0), B = pt(a1, r0), C = pt(a1, r1), D = pt(a0, r1);
      const V = [A, B, C, A, C, D];
      for (const [px, py] of V) s.push(px, py, 0, 0, col[0], col[1], col[2], col[3]);
    }
  }

  // gradient triangle: per-vertex t in 0..1 mixed between ca and cb
  _shapeTriGrad(a, b, c, ts, ca, cb) {
    this.flushOthers(this.shapes, this.cam);
    const s = this.shapes;
    const pts = [a, b, c];
    for (let i = 0; i < 3; i++) {
      const t = ts[i];
      s.push(pts[i][0], pts[i][1], 0, 0,
        ca[0] + (cb[0] - ca[0]) * t,
        ca[1] + (cb[1] - ca[1]) * t,
        ca[2] + (cb[2] - ca[2]) * t,
        ca[3] + (cb[3] - ca[3]) * t);
    }
  }

  // ---- textured quads (sprites / text / images) ----
  _batchFor(tex) {
    let b = this.texMap.get(tex);
    if (!b) {
      b = new TriBatch(tex, QUAD_VERTS);
      this.texMap.set(tex, b);
    }
    return b;
  }

  quad(tex, sx, sy, sw, sh, texW, texH, dx, dy, dw, dh, rot, flipX, flipY, col) {
    const b = this._batchFor(tex);
    this.flushOthers(b, this.cam);
    const hw = dw / 2, hh = dh / 2;
    const cx = dx + hw, cy = dy + hh;
    const cs = rot === 0 ? 1 : Math.cos(rot);
    const sn = rot === 0 ? 0 : Math.sin(rot);
    let u0 = sx / texW, v0 = sy / texH, u1 = (sx + sw) / texW, v1 = (sy + sh) / texH;
    if (flipX) { const t = u0; u0 = u1; u1 = t; }
    if (flipY) { const t = v0; v0 = v1; v1 = t; }
    const corners = [
      [-hw, -hh, u0, v0],
      [hw, -hh, u1, v0],
      [hw, hh, u1, v1],
      [-hw, hh, u0, v1],
    ];
    for (const idx of [0, 1, 2, 0, 2, 3]) {
      const [lx, ly, u, v] = corners[idx];
      const wx = rot === 0 ? cx + lx : cx + lx * cs - ly * sn;
      const wy = rot === 0 ? cy + ly : cy + lx * sn + ly * cs;
      b.push(wx, wy, u, v, col[0], col[1], col[2], col[3]);
    }
  }

  // ---- clip (scissor in RT pixels) ----
  clipBegin(x, y, w, h) {
    this.flushAll();
    const gl = this.renderer.getContext();
    gl.enable(gl.SCISSOR_TEST);
    const glY = this.gameH - (y + h);
    gl.scissor(Math.floor(x), Math.floor(glY), Math.max(0, Math.ceil(w)), Math.max(0, Math.ceil(h)));
  }
  clipEnd() {
    const gl = this.renderer.getContext();
    gl.disable(gl.SCISSOR_TEST);
  }

  // ---- frame ----
  beginFrame(clearCol) {
    this.overlayOps = [];
    this.renderer.setRenderTarget(this.rt);
    this.renderer.setScissorTest(false);
    if (!this._clearColor) this._clearColor = new THREE.Color();
    this._clearColor.setRGB(clearCol[0], clearCol[1], clearCol[2]);
    this.renderer.setClearColor(this._clearColor, 1);
    this.renderer.clear(true, false, false);
  }

  queueOverlay(op) {
    this.overlayOps.push(op);
  }

  // Overlays: camera identity, RT pixels, right before the blit.
  drawOverlays() {
    const identity = null;
    for (const op of this.overlayOps) {
      if (op.kind === "rect") {
        this.flushOthers(this.shapes, identity);
        const s = this.shapes;
        const c = op.col;
        const V = [
          [op.x, op.y], [op.x + op.w, op.y], [op.x + op.w, op.y + op.h], [op.x, op.y + op.h],
        ];
        for (const [x, y] of V) s.push(x, y, 0, 0, c[0], c[1], c[2], c[3]);
      } else if (op.kind === "iris") {
        this.flushOthers(this.shapes, identity);
        this._irisRing(op.cx, op.cy, op.r, op.col);
      }
    }
    this._flushBatch(this.shapes, identity);
    for (const b of this.texMap.values()) this._flushBatch(b, identity);
    this.overlayOps = [];
  }

  // engine: draw_ring(center, inner_r, 4096, ...) — the cover ring
  _irisRing(cx, cy, innerR, col) {
    const s = this.shapes;
    const n = 72;
    const step = (Math.PI * 2) / n;
    const r0 = innerR;
    const r1 = 4096;
    for (let i = 0; i < n; i++) {
      const a0 = i * step, a1 = (i + 1) * step;
      const c0 = Math.cos(a0), s0 = Math.sin(a0), c1 = Math.cos(a1), s1 = Math.sin(a1);
      s.push(cx + c0 * r0, cy + s0 * r0, 0, 0, col[0], col[1], col[2], col[3]);
      s.push(cx + c1 * r0, cy + s1 * r0, 0, 0, col[0], col[1], col[2], col[3]);
      s.push(cx + c1 * r1, cy + s1 * r1, 0, 0, col[0], col[1], col[2], col[3]);
      s.push(cx + c0 * r0, cy + s0 * r0, 0, 0, col[0], col[1], col[2], col[3]);
      s.push(cx + c1 * r1, cy + s1 * r1, 0, 0, col[0], col[1], col[2], col[3]);
      s.push(cx + c0 * r1, cy + s0 * r1, 0, 0, col[0], col[1], col[2], col[3]);
    }
  }

  endFrame() {
    this.renderer.setRenderTarget(null);
    this.renderer.setScissorTest(false);
    this.renderer.setViewport(0, 0, this.canvas.width, this.canvas.height);
    const sw = this.canvas.width;
    const sh = this.canvas.height;
    this.blitCamera.left = 0;
    this.blitCamera.right = sw;
    this.blitCamera.top = 0;
    this.blitCamera.bottom = sh;
    this.blitCamera.updateProjectionMatrix();
    const s = this.view.scale;
    const w = this.gameW * s;
    const h = this.gameH * s;
    const x0 = this.view.tx + this.shake.dx;
    const y0 = this.view.ty + this.shake.dy;
    const pos = this.blitMesh.geometry.attributes.position.array;
    pos[0] = x0; pos[1] = y0; pos[2] = 0;
    pos[3] = x0 + w; pos[4] = y0; pos[5] = 0;
    pos[6] = x0 + w; pos[7] = y0 + h; pos[8] = 0;
    pos[9] = x0; pos[10] = y0; pos[11] = 0;
    pos[12] = x0 + w; pos[13] = y0 + h; pos[14] = 0;
    pos[15] = x0; pos[16] = y0 + h; pos[17] = 0;
    this.blitMesh.geometry.attributes.position.needsUpdate = true;
    this.blitMesh.material = this.blitShader ? this.blitShader.material : this._defaultBlitMaterial();
    this.renderer.clear(true, false, false);
    this.renderer.render(this.blitScene, this.blitCamera);
  }

  _defaultBlitMaterial() {
    if (!this._defaultBlit) {
      this._defaultBlit = new THREE.MeshBasicMaterial({
        map: this.rt ? this.rt.texture : null,
        toneMapped: false,
        transparent: false,
        depthTest: false,
        depthWrite: false,
        // the y-down ortho (top < bottom) flips winding: cull nothing
        side: THREE.DoubleSide,
      });
    }
    if (this._defaultBlit.map !== (this.rt && this.rt.texture)) {
      this._defaultBlit.map = this.rt ? this.rt.texture : null;
      this._defaultBlit.needsUpdate = true;
    }
    return this._defaultBlit;
  }

  // gfx.shader_set: build/replace the blit shader. The game ships desktop
  // GLSL 330 fragment shaders (in/out syntax, out vec4 finalColor); three's
  // ShaderMaterial would inject its own output declaration and clash, so
  // this rides RawShaderMaterial + GLSL3: three prepends only "#version 300
  // es", everything else comes verbatim from the game's file (minus the
  // version line) + the precision lines ES requires.
  setBlitShader(fragSource) {
    if (fragSource === null) {
      this.blitShader = null;
      return;
    }
    let src = fragSource.replace(/^\s*#version\s+330\s*\n/, "");
    src = "precision highp float;\nprecision highp sampler2D;\n" + src;
    const vertex = [
      "precision highp float;",
      "in vec3 position;",
      "in vec2 uv;",
      "uniform mat4 projectionMatrix;",
      "uniform mat4 modelViewMatrix;",
      "out vec2 fragTexCoord;",
      "void main() {",
      "  fragTexCoord = uv;",
      "  gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);",
      "}",
    ].join("\n");
    const uniforms = {
      texture0: { value: this.rt.texture },
      u_resolution: { value: [this.gameW, this.gameH] },
      u_time: { value: 0 },
    };
    const mat = new THREE.RawShaderMaterial({
      vertexShader: vertex,
      fragmentShader: src,
      glslVersion: THREE.GLSL3,
      uniforms,
      toneMapped: false,
      transparent: false,
      depthTest: false,
      depthWrite: false,
      side: THREE.DoubleSide,
    });
    this.blitShader = { material: mat, uniforms };
  }

  setShaderUniform(name, value) {
    if (!this.blitShader) return;
    const u = this.blitShader.material.uniforms[name];
    const isArray = Array.isArray(value);
    if (!u) {
      let v = value;
      if (isArray && value.length === 2) v = new THREE.Vector2(value[0], value[1]);
      else if (isArray && value.length === 3) v = new THREE.Vector3(value[0], value[1], value[2]);
      else if (isArray && value.length >= 4) v = new THREE.Vector4(value[0], value[1], value[2], value[3]);
      this.blitShader.material.uniforms[name] = { value: v };
    } else {
      if (u.value && u.value.isVector2 && isArray) u.value.set(value[0], value[1]);
      else if (u.value && u.value.isVector3 && isArray) u.value.set(value[0], value[1], value[2]);
      else if (u.value && u.value.isVector4 && isArray) u.value.set(value[0], value[1], value[2], value[3]);
      else u.value = value;
    }
    if (name === "u_time") this.blitShader.material.uniforms.u_time.value = value;
  }

  // one RT pixel (gfx.get_px). x,y in RT pixels (y-down). Returns null off
  // screen; the caller owns the "first frame" nil contract.
  readRtPixel(x, y) {
    if (!this.rt) return null;
    if (x < 0 || y < 0 || x >= this.gameW || y >= this.gameH) return null;
    const buf = new Uint8Array(4);
    // three's readRenderTargetPixels is GL-bottom-up: flip y
    this.renderer.readRenderTargetPixels(this.rt, x, this.gameH - 1 - y, 1, 1, buf);
    return [buf[0], buf[1], buf[2], buf[3]];
  }

  makeTexture(image) {
    const tex = new THREE.Texture(image);
    tex.magFilter = THREE.NearestFilter;
    tex.minFilter = THREE.NearestFilter;
    tex.generateMipmaps = false;
    tex.wrapS = THREE.ClampToEdgeWrapping;
    tex.wrapT = THREE.ClampToEdgeWrapping;
    tex.colorSpace = THREE.NoColorSpace;
    // our uv math is top-down (v0 = sy / texH): the image rows must not flip
    tex.flipY = false;
    tex.needsUpdate = true;
    return tex;
  }
}
