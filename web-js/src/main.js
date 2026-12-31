// web-js/src/main.js (v1.0)
// The shell orchestrator: manifest -> assets -> VM -> boot -> rAF frame loop.
// Frame order mirrors session/frame.rs: effect tick (real dt), input sample,
// __usagi_tick seam, _update(scaled dt, hitstop-gated), _draw(dt), flash +
// transition overlays, blit (+ shader, shake on dest).
import "../vendor/wasmoon.js";
const LuaFactory = () => globalThis.wasmoon.LuaFactory;
import { Renderer } from "./renderer.js";
import { Palette } from "./palette.js";
import { loadFont, decodePng } from "./font.js";
import { Assets } from "./assets.js";
import { parseConfig } from "./config.js";
import { InputState, installInput, KEY_TABLE, MOUSE_LEFT, MOUSE_RIGHT, MOUSE_MIDDLE } from "./natives-input.js";
import { AudioEngine, installAudio } from "./natives-audio.js";
import { installUsagi } from "./natives-usagi.js";
import { installEffect, Effects } from "./natives-effect.js";
import { installGfx } from "./natives-gfx.js";
import { boot, fetchRuntimeModules } from "./boot.js";
import { preprocess } from "./preprocess.js";

const errOverlay = document.getElementById("usagi-error");
const errText = document.getElementById("usagi-error-text");
const bootLog = document.getElementById("usagi-bootlog");
const fpsLabel = document.getElementById("usagi-fps");

function showError(title, detail) {
  errOverlay.style.display = "flex";
  errText.textContent = title + "\n\n" + detail;
  console.error(title, detail);
}
function log(msg) {
  bootLog.textContent += msg + "\n";
}

async function main() {
  const canvas = document.getElementById("usagi-canvas");
  const renderer = new Renderer(canvas);
  const palette = new Palette();
  const assets = new Assets("/");
  const audio = new AudioEngine();
  const effects = new Effects();
  const isDev = new URLSearchParams(location.search).get("dev") !== "0";

  // ---- manifest ----
  let manifest;
  try {
    const res = await fetch("/__manifest");
    manifest = await res.json();
  } catch (e) {
    showError("manifest fetch failed", String(e));
    return;
  }
  assets.setManifest(manifest);
  log("manifest: " + (manifest.modules ? Object.keys(manifest.modules).length : 0) + " modules, " +
    (manifest.sprites || []).length + " sprites, " + (manifest.data || []).length + " data files");

  // ---- config ----
  const confText = await assets.fetchText("usagi.conf");
  const config = parseConfig(confText);
  const gameW = config.game_width;
  const gameH = config.game_height;
  const spriteSize = config.sprite_size || 16;
  log("config: " + config.name + " " + gameW + "x" + gameH + " sprite_size=" + spriteSize);

  renderer.configure(gameW, gameH, window.innerWidth, window.innerHeight, config.pixel_perfect);
  window.addEventListener("resize", () => renderer.onCanvasResize());

  // ---- assets ----
  const sheetTex = await assets.loadSheet(decodePng, (img) => renderer.makeTexture(img));
  renderer.sheetTexture = sheetTex;
  log("sprites.png: " + assets.sheetW + "x" + assets.sheetH);
  await assets.loadNamedImages(decodePng, (img) => renderer.makeTexture(img));
  log("images: " + assets.images.size + " named");

  // ---- font (user font.png first, bundled monogram fallback) ----
  let font = null;
  const userFont = await assets.fetchBytes("font.png");
  if (userFont) {
    try {
      font = await loadFont(userFont, (img) => renderer.makeTexture(img));
      log("font.png: baseSize " + font.baseSize + ", " + font.glyphs.size + " glyphs");
    } catch (e) {
      log("font.png: " + e.message + " (falling back to bundled)");
    }
  }
  if (!font) {
    try {
      const bundled = await (await fetch("/runtime-font/monogram.png")).arrayBuffer();
      font = await loadFont(new Uint8Array(bundled), (img) => renderer.makeTexture(img));
      log("bundled monogram: baseSize " + font.baseSize);
    } catch (e) {
      log("bundled font missing: " + e.message);
    }
  }

  // ---- input ----
  const input = new InputState(canvas, renderer);
  input.setGameSize(gameW, gameH);
  input.audioUnlock = () => audio.unlock();
  renderer.input = input;
  renderer.audio = audio;

  // ---- VM ----
  log("VM: creating (wasmoon, Lua 5.4 wasm)");
  const factory = new (globalThis.wasmoon.LuaFactory)("/vendor/glue.wasm");
  const lua = await factory.createEngine();
  window.__usagi = { lua, renderer, palette, assets, ctx: null };
  log("VM: ready");

  // print -> console
  lua.global.set("print", (...args) => {
    console.log(...args.map((a) => (typeof a === "string" ? a : JSON.stringify(a))));
    log("print: " + args.map((a) => (typeof a === "string" ? a : JSON.stringify(a))).join(" "));
  });
  lua.global.set("__on_lua_error", (where, err) => {
    showError("Lua error in " + where, String(err));
  });

  // ---- persistence ----
  const gameId = config.game_id || "unnamed";
  const dataStore = new Map();
  const saveKey = (slot) => "usagi:" + gameId + (slot ? ":" + slot : "");
  const saveStore = (key, value) => {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  };
  const loadStore = (key) => localStorage.getItem(key);
  const saveSlots = () => {
    const slots = [];
    const prefix = "usagi:" + gameId + ":";
    for (let i = 0; i < localStorage.length; i++) {
      const k = localStorage.key(i);
      if (k && k.startsWith(prefix)) slots.push(k.slice(prefix.length));
    }
    return slots.sort();
  };

  // ---- module map ----
  const projectModules = manifest.modules; // name -> path
  const moduleSources = new Map();
  const dataCache = new Map();
  const shaderCache = new Map();
  const buffers = new Map();
  const consoleCommands = new Map();
  const ctx = {
    lua,
    renderer,
    palette,
    assets,
    font,
    input,
    spriteSize,
    fetchFile: (p) => assets.fetchBytes(p),
    fetchData: async (p) => {
      const key = "data/" + p;
      if (dataStore.has(key)) return new TextEncoder().encode(dataStore.get(key));
      if (dataCache.has(key)) return dataCache.get(key);
      const bytes = await assets.fetchBytes(key);
      dataCache.set(key, bytes);
      return bytes;
    },
    // SYNC data reads for the usagi natives: data/ preloads at boot
    readData: (p) => {
      const key = "data/" + p;
      if (dataStore.has(key)) return new TextEncoder().encode(dataStore.get(key));
      return dataCache.get(key) || null;
    },
    dataStore,
    saveStore,
    loadStore,
    saveSlots,
    saveKey,
    config,
    consoleCommands,
    quitRequested: false,
    moduleSources,
    shaderCache,
    buffers,
    nextBufferId: 1,
    particlesEnabled: false,
    canvas,
  };

  // preload data/ now (the usagi.read_* natives are sync, VFS-style)
  {
    const dataFiles = manifest.data || [];
    const BATCH = 8;
    for (let i = 0; i < dataFiles.length; i += BATCH) {
      await Promise.all(dataFiles.slice(i, i + BATCH).map(async (p) => {
        const bytes = await assets.fetchBytes("data/" + p);
        if (bytes) dataCache.set("data/" + p, bytes);
      }));
    }
    log("data preloaded: " + dataCache.size + " files");
  }
  audio.setFetchFile((p) => assets.fetchBytes(p));

  // pre-warm the shader cache (gfx.shader_set is synchronous from Lua)
  for (const sh of manifest.shaders || []) {
    const src = await assets.fetchText("shaders/" + sh + ".fs");
    if (src != null) shaderCache.set(sh, src);
  }

  // ---- natives ----
  renderer.pendingClear = [0, 0, 0, 1];
  const gfxFns = installGfx(ctx);
  const inputParts = installInput(ctx);
  const usagiFns = installUsagi(ctx);
  const effectFns = installEffect(ctx, effects);
  const audioParts = installAudio(ctx, audio);


  // install impl proxies as JS globals for the boot chunk (key lists ride
  // alongside: proxies cannot be pairs()-walked, key reads can)
  lua.global.set("__gfx_impl", gfxFns.fns);
  lua.global.set("__gfx_keys", Object.keys(gfxFns.fns));
  lua.global.set("__gfx_constants", gfxFns.constants);
  lua.global.set("__gfx_const_keys", Object.keys(gfxFns.constants));
  lua.global.set("__input_impl", inputParts.G);
  lua.global.set("__input_keys", Object.keys(inputParts.G));
  lua.global.set("__input_constants", inputParts.constants);
  lua.global.set("__input_const_keys", Object.keys(inputParts.constants));
  const keyObj = keyTableObj();
  lua.global.set("__key_table", keyObj);
  lua.global.set("__key_keys", Object.keys(keyObj));
  lua.global.set("__usagi_impl", usagiFns);
  lua.global.set("__usagi_keys", Object.keys(usagiFns));
  lua.global.set("__effect_impl", effectFns);
  lua.global.set("__effect_keys", Object.keys(effectFns));
  lua.global.set("__sfx_impl", audioParts.sfx);
  lua.global.set("__sfx_keys", Object.keys(audioParts.sfx));
  lua.global.set("__music_impl", audioParts.music);
  lua.global.set("__music_keys", Object.keys(audioParts.music));
  lua.global.set("__camera_impl", {
    native_set: (x, y) => renderer.camSet(x, y),
    native_push: () => renderer.camPush(),
    native_pop: () => renderer.camPop(),
    native_offset: () => {
      const c = renderer.camOffset();
      return LuaMultiReturn.of(c.x, c.y);
    },
    native_set_zoom: (z) => renderer.camSetZoom(z),
    native_zoom: () => renderer.camZoom(),
  });
  lua.global.set("__game_w", gameW);
  lua.global.set("__game_h", gameH);
  lua.global.set("__sprite_size", spriteSize);
  lua.global.set("__is_dev", isDev);

  // ---- runtime modules ----
  const runtimeModules = await fetchRuntimeModules((p) => assets.fetchText(p));
  log("runtime modules: " + runtimeModules.size + " fetched");

  // ---- project modules: fetch all sources now (preprocess at require time) ----
  let fetched = 0;
  const fetchStart = performance.now();
  const modPaths = Object.entries(projectModules);
  const BATCH = 24;
  bootLog.textContent += "fetching modules: 0/" + modPaths.length + "\n";
  for (let i = 0; i < modPaths.length; i += BATCH) {
    const slice = modPaths.slice(i, i + BATCH);
    await Promise.all(
      slice.map(async ([name, path]) => {
        const src = await assets.fetchText(path);
        if (src == null) {
          console.warn("module fetch failed:", path);
          return;
        }
        moduleSources.set(name, preprocess(src));
        fetched++;
      }),
    );
    bootLog.textContent += "modules " + Math.min(i + BATCH, modPaths.length) + "/" + modPaths.length + "\n";
  }
  log("modules preprocessed: " + fetched + " in " + Math.round(performance.now() - fetchStart) + "ms");

  // main.lua source
  const mainPath = projectModules["main"] || "main.lua";
  let mainSource = moduleSources.get("main");
  if (mainSource == null) {
    mainSource = preprocess(await assets.fetchText(mainPath));
    moduleSources.set("main", mainSource);
  }

  // ---- boot ----
  try {
    const luaJsonSource = await (await fetch("/src/lua_json.lua")).text();
    await boot({
      lua,
      runtimeModules,
      projectModules,
      mainSource,
      moduleSources,
      luaJsonSource,
    });
  } catch (e) {
    showError("boot failed", String(e));
    return;
  }
  log("boot: main.lua loaded + _init called");

  // ---- frame loop ----
  const MAX_FRAME_DT = 0.1;
  let last = performance.now();
  let frames = 0;
  let fpsT = last;
  let fps = 0;
  let quitShown = false;

  function frame(now) {
    if (ctx.quitRequested && !quitShown) {
      quitShown = true;
      log("quit requested");
      showError("Game quit", "usagi.quit() was called by the game.");
      return;
    }
    const rawDt = Math.min((now - last) / 1000, MAX_FRAME_DT);
    last = now;
    // effect tick on real dt
    effects.tick(rawDt);
    // input sample + action edges
    input.sample();
    // dt for _update: slow-mo scaled, hitstop gates entirely
    const scaledDt = effects.frozen() ? 0 : rawDt * effects.timeScale();
    try {
      lua.global.set("__frame_dt", scaledDt);
      lua.global.set("__frame_dt_raw", rawDt);
      lua.doStringSync(`
__usagi_tick.run(__frame_dt)
local upd = _update
if upd then
  local ok, err = xpcall(upd, function(e) return debug.traceback(tostring(e), 2) end, __frame_dt)
  if not ok then __on_lua_error("_update", err) end
end
`);
      input.endFrame();
      // usagi.elapsed mirrors the engine (updated once per frame)
      lua.doStringSync(`usagi.elapsed = usagi.elapsed + __frame_dt_raw`);
      // _draw always runs
      renderer.beginFrame(rgbaOf(renderer.pendingClear));
      lua.doStringSync(`
local dr = _draw
if dr then
  local ok, err = xpcall(dr, function(e) return debug.traceback(tostring(e), 2) end, __frame_dt_raw)
  if not ok then __on_lua_error("_draw", err) end
end
`);
      // flash + transition overlays (RT pixels, camera identity)
      const fl = effects.flashOverlay();
      if (fl) {
        renderer.queueOverlay({
          kind: "rect", x: 0, y: 0, w: gameW, h: gameH,
          col: overlayCol(palette, fl[0], fl[1]),
        });
      }
      const tr = effects.transitionOverlay(gameW, gameH);
      if (tr) renderer.queueOverlay(tr);
      // flush pending batches + overlays into the RT, then blit
      renderer.flushAll();
      renderer.drawOverlays();
      const shake = effects.shakeOffset();
      renderer.shake.dx = shake[0];
      renderer.shake.dy = shake[1];
      renderer.endFrame();
    } catch (e) {
      showError("frame error", String(e && e.stack ? e.stack : e));
      return;
    }
    frames++;
    if (now - fpsT > 1000) {
      fps = Math.round((frames * 1000) / (now - fpsT));
      frames = 0;
      fpsT = now;
      if (isDev && fpsLabel) {
        fpsLabel.textContent = "fps " + fps + " · flushes " + renderer.stats.flushes;
        renderer.stats.flushes = 0;
      }
    }
    requestAnimationFrame(frame);
  }
  window.__usagi = { renderer, lua, ctx, effects, input, assets };
  requestAnimationFrame(frame);
  log("frame loop running");

  function rgbaOf(c) {
    return { r: c[0], g: c[1], b: c[2], a: c[3] };
  }
}

function keyTableObj() {
  const obj = {};
  KEY_TABLE.forEach((name, i) => {
    obj[name] = 1 + i; // stable ids; the game round-trips them only
  });
  obj.MOUSE_LEFT = MOUSE_LEFT;
  obj.MOUSE_RIGHT = MOUSE_RIGHT;
  obj.MOUSE_MIDDLE = MOUSE_MIDDLE;
  return obj;
}

function overlayCol(palette, colorIdx, alpha) {
  const c = palette.slot(colorIdx);
  return [c[0] / 255, c[1] / 255, c[2] / 255, alpha / 255];
}

main().catch((e) => showError("boot failed", String(e && e.stack ? e.stack : e)));
