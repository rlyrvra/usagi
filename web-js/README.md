# web-js — the browser runtime (ThreeJS + wasmoon)

The web-js target: kwak-survivors-class games run in a desktop browser on
ThreeJS with their Lua unchanged. The plan and the decisions live in
`docs/0119-web-js-target.md` (ThreeJS over Phaser/PixiJS, wasmoon over
fengari, boot parity with `setup_api`).

## Run

```sh
cd web-js
node server.mjs <project-dir> [--port 8123]
# open http://localhost:8123/
```

The server serves the project at `/`, the runtime at `/src` + `/vendor`,
the engine's `runtime/*.lua` verbatim at `/runtime-lua/`, the bundled font
at `/runtime-font/`, and generates `/__manifest` (module map, sprites,
data, shaders).

## Layout

| Path | What |
| --- | --- |
| `shell.html` | canvas + fps + boot log + the error overlay |
| `server.mjs` | the dev server + manifest generator |
| `src/preprocess.js` | the compound-assignment pass, ported from `src/core/preprocess.rs` (same verdicts, see `src/test_preprocess.mjs`) |
| `src/boot.js` | the boot sequence: tables + constants, runtime modules in `setup_api` order, camera native half, evolved lazy proxy, VFS require searcher |
| `src/lua_json.lua` | pure-Lua JSON decoder/encoder (configs + saves must be pairs()-safe real tables; the wasmoon object bridge exposes JS objects as js_proxy userdata, which pairs cannot walk) |
| `src/renderer.js` | the ThreeJS renderer: shape/texture batches, RT + blit (view transform, shake, blit shader), camera model `screen = (world - offset) * zoom` |
| `src/natives-gfx.js` | the `gfx` surface the flagship actually calls (shapes, sprites, text, batching, buffer family, palette, gpu_caps, shader_set) |
| `src/natives-input.js` | DOM events -> the 11-action mask + KEY_* + mouse + touch |
| `src/natives-audio.js` | WebAudio sfx/music (decodeAudioData, volume/pitch/pan) |
| `src/natives-usagi.js` | config, data/ IO, saves (localStorage), measure_text, quit |
| `src/natives-effect.js` | hitstop / screen_shake / flash / slow_mo / transition, ported 1:1 from `core/effect.rs` |
| `vendor/` | three.module.min.js + three.core.min.js (r180), wasmoon UMD + glue.wasm (1.16) |

## The wasmoon interop rules (learned the hard way)

- JS objects arrive in Lua as `js_proxy` userdata: key reads work, `pairs`
  and `rawget` do not. Build game-facing tables in Lua BY KEY from a JS
  key list; never `pairs` a proxy.
- JS `null` crossing the bridge throws (`PromiseTypeExtension.pushValue`
  probes `.then` on null). Return `undefined` for nil, including inside
  `LuaMultiReturn.of`.
- Multi-returns need `LuaMultiReturn.of(...)`, not arrays.
- `LuaFactory` takes the wasm URI, not the binary.

## Known limits (stated, per the workflow's closing-note rule)

- `gpu_caps().compute` is false; the game's CPU batch path runs (the
  branch it was built for). `gfx.compute_*` raises the catchable error.
- The GPU particle pool reports `particles == false` in this commit; the
  game's `GP` no-ops exactly as on GLES2 desktop. The WebGL2 pool is P2.
- `sprite_shader_*` accepts and no-ops (accent path).
- `gfx.get_px` / `get_spr_px` / recolor swaps: P1.
- Tested headless (Chromium + swiftshader) at ~30-48 fps on the M1 slice;
  real-GPU numbers come with the flagship run.
