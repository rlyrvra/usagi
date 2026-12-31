# 0119 — The Web-JS Target: Usagi Syntax on ThreeJS

Status: Active - Maintainers. Written: v3.3.4 (the graduation series)
Delivers: the plan this series is named after. The runtime lives in
`web-js/`; the flagship proof is `kwak-survivors` (`usagi-rewrite/`) running
in a desktop browser on ThreeJS with its Lua unchanged.

## Contents

- [The goal: graduation, not rewrite](#the-goal-graduation-not-rewrite)
- [Host selection: ThreeJS vs Phaser vs PixiJS](#host-selection-threejs-vs-phaser-vs-pixijs)
- [The Lua VM in the browser](#the-lua-vm-in-the-browser)
- [Architecture](#architecture)
- [Boot parity with the native engine](#boot-parity-with-the-native-engine)
- [The API contract the JS side implements](#the-api-contract-the-js-side-implements)
- [Renderer mapping](#renderer-mapping)
- [Capability tiers on web](#capability-tiers-on-web)
- [Milestones](#milestones)
- [Risks and mitigations](#risks-and-mitations)
- [How to run](#how-to-run)
- [What would change our mind](#what-would-change-our-mind)

## The goal: graduation, not rewrite

The engine already ships a web target: the whole Rust core + sola-raylib
compiled to emscripten, Lua 5.5 interpreter riding along. It works, and it
is the floor of what "web" means: a wasm binary, an older GL context, one
implementation of every subsystem, no browser-native tooling story.

The graduation asks the opposite question: keep the game's Lua (the
flagship is 913 files / ~180k lines - a rewrite is out of the question),
and swap the runtime under it for the stack the browser is actually good
at - WebGL2 rendering, DOM input, WebAudio, normal JS tooling. Same trick
as the ImpactJS shim (0105) and the LOVE2D shim (0115), with the arrows
reversed: those ran foreign game models on usagi; this runs usagi games on
a foreign host.

The invariant that makes this possible: **the game writes Usagi Engine
syntax and nothing else.** `main.lua` defines `_init` / `_update` / `_draw`;
every engine touch goes through `gfx`, `input`, `sfx`, `music`, `usagi`,
`effect`, `camera`, `tile`, `evolved`, and the runtime pure-Lua helpers.
If a browser runtime implements those surfaces faithfully, the game cannot
tell the difference. That is the whole bet, and it is the same bet the
LOVE2D shim already won from the other direction.

## Host selection: ThreeJS vs Phaser vs PixiJS

The candidates, against the one job that matters here - faithfully
implementing an immediate-mode, raylib-flavored 2D API at 60 fps:

| Candidate | Model | Fit for `gfx.*` immediate 2D | Shader story | Verdict |
| --- | --- | --- | --- | --- |
| **ThreeJS** | a 3D scene renderer you drive directly | you own the frame: build vertex buffers, draw - the same shape as raylib's immediate-to-batch pipeline | `ShaderMaterial` + `WebGLRenderTarget`: the blit-shader model maps 1:1 | **chosen** |
| Phaser | a game framework (scenes, loader, physics, tweens) | it wants to own the loop, the scene graph and the asset pipeline; embedding a Lua-driven immediate renderer means fighting the framework's reason to exist | its Filter system is tuned for full-screen effects, not per-batch materials | rejected: a framework is not a renderer |
| PixiJS | a 2D display-list renderer | sprites batch automatically, but arbitrary `gfx.rect/circ/line/poly` floods go through `Graphics`, which re-tessellates per frame - the expensive path, every frame | Filter-based; no render-target-equivalent of the engine's blit+shader contract | viable fallback backend; documented, not built |

The deciding detail: the game draws **hundreds of small vector primitives
per frame** (measured: `circ_fill` x211, `rect_fill` x154, `line` x126,
`text` x278 per 10 minutes of play is only the `gfx.*` direct-call count -
the dandelion/gfx_batch layers multiply it). PixiJS is unbeatable at
batching thousands of *sprites*, but its fast paths assume retained
sprites; our draw calls are fire-and-forget immediates. ThreeJS is the
honest match for "rebuild a vertex buffer every frame, one draw call per
batch family" because that is precisely what you do with ThreeJS anyway.
It also carries the maturity the graduation is buying: the largest WebGL2
community, the cleanest render-target + post-process story, and a surface
we can keep growing into (the `g3d` global maps onto real ThreeJS geometry
later).

The sprite/text/quads path is a ~200-line dynamic quad batcher - small
enough that a PixiJS backend could ride the same command layer later
without the game seeing a difference. That is the recorded escape hatch.

## The Lua VM in the browser

| Candidate | Engine | Language | Speed class | Interop |
| --- | --- | --- | --- | --- |
| **wasmoon** | Lua 5.4, wasm | wasm interpreter | same class as the emscripten build (the current web target) | JS functions install as Lua globals; tables copy across the bridge per call |
| fengari | Lua 5.3, pure JS | JS interpreter | 5-10x slower than wasm Lua for logic-heavy code | best-in-class (js.global) |
| wasm Lua 5.5 | Lua 5.5, wasm | wasm interpreter | same as wasmoon | would need a hand-rolled binding layer |

**Chosen: wasmoon (vendored UMD + glue.wasm).** The numeric model matters
most: the engine's default flavor is Lua 5.5 (5.3+ integers, `//`, `goto`),
and the game's `lib/compat.lua` already normalizes the 5.1 (LuaJIT)
differences - so a 5.4 VM runs the exact source the 5.5 flavor runs, while
fengari's 5.3 also would but slower. Speed decides between the two wasm
options: the flagship is logic-heavy (ECS sweeps, spatial grids, collision)
and the current wasm build already runs it acceptably; fengari would
regress that. The game is 5.1-safe by construction (it ships for LuaJIT),
so 5.4 is strictly inside its supported range.

What the VM side must reproduce (all of it is load-bearing in the engine):

- `package.searchers[2]` - the VFS searcher: dotted module name, chunk
  name, `preprocess()` first (see below), `package.preload` untouched.
- `preprocess()` - the compound-assignment pass (`+=`, `-=`, `*=`, `/=`,
  `%=`), line-anchored, long-string/comment aware. Ported 1:1 from
  `src/core/preprocess.rs` into `web-js/preprocess.js`; the Rust tests'
  verdicts are the acceptance test for the port.
- The callback contract: `_init()`, `_update(dt)`, `_draw(dt)` - called
  through pcall with the error overlay on failure, dt clamped to 0.1.
- `print` -> devtools console. `os`/`io` posture: the engine bans `io` in
  game code; the web VM keeps `os.time/date` (saves name runs with them)
  and nothing else that would lie about a filesystem.

## Architecture

```
kwak-survivors Lua (unchanged: main.lua + core/ systems/ lib/ ui/ ...)
        |  require -> package.searchers[2] (module map, preprocessed)
        v
usagi runtime/*.lua  (VERBATIM from the engine repo: tick, timer, tween,
  anim, physics, camera, spatial, rng, tile, nav, draw, preload, i18n,
  evolved, util, usagi.dump)
        |  (camera needs camera.native_*; everything else pure Lua)
        v
native halves - implemented in JS (web-js/src/*.js)
  gfx      primitives + batching + palette + font/text + clip + caps
  input    DOM events -> action mask + keys + mouse + touch
  audio    WebAudio: sfx (wav, decodeAudioData), music (ogg, loop, buses)
  usagi    config (usagi.conf), data/ JSON+text, save/load, measure_text,
           elapsed, platform/dev flags, quit, fullscreen
  effect   hitstop, screen_shake, flash, slow_mo, transition (frame-loop juice)
  camera   camera.native_push/pop/set/zoom/offset (the modelview half)
        |
        v
three.js renderer (web-js/src/renderer.js)
  ShapeBatch   dynamic BufferGeometry, triangles + lines, per-color verts
  SpriteBatch  atlas quads (sprites.png + named images), tint/flip/rotate
  TextBatch    font.png glyph quads + zTXt metrics (measure_text)
  BlitRT       game renders into an RT; blit scales letterboxed, applies
               the full-screen shader (gfx.shader_set) and shake
        |
        v
shell.html  (canvas, resize, pixel-perfect scale, loading UI, error overlay)
```

Draw calls never allocate per call on the JS side: every `gfx.*` draw
appends into preallocated Float32Array scratch and the batches flush at
frame end in submission order. This is the engine's own draw-context
discipline (painter's order is the invariant; batching must never reorder
within a family, and family flushes happen at the same seam the native
engine flushes them).

## Boot parity with the native engine

The boot sequence mirrors `src/core/api/mod.rs setup_api` in order, because
the runtime modules self-register against each other at eval time:

1. VM created; `gfx`/`input` constants installed (palette slots, action
   masks, KEY_* table, MOUSE_*, MAX_TOUCHES).
2. `sfx`/`music`/`usagi` tables installed (`GAME_W`/`GAME_H`/`SPRITE_SIZE`
   from usagi.conf; `PLATFORM` = "web"; `IS_DEV` true under the dev shell;
   `measure_text`; `dump` from runtime/usagi.lua).
3. `util` from runtime/util.lua.
4. `evolved` lazy proxy (first field access evals runtime/evolved.lua -
   same heap-shape trick as the native boot).
5. `__usagi_tick` seam, then `timer`, `tween`, `anim`, `physics`, `camera`
   (+ the JS `camera.native_*` half), `spatial`, `rng`, `tile`, `nav`,
   `draw`, `preload`, `i18n` - each verbatim from runtime/.
6. The VFS require searcher installed; `main.lua` loaded and run
   (preprocessed).
7. `_init()` called once through pcall; the rAF frame loop starts:
   `__usagi_tick` -> input sample -> `_update(dt)` (hitstop/slow-mo scaled)
   -> `_draw(dt)` -> batch flush -> blit (+ shader, shake, flash overlay).

## The API contract the JS side implements

The measured surface (grep of `usagi-rewrite/`, the flagship) - not the
whole engine cheatsheet. Everything below is P0; anything not listed is a
documented stub that raises or no-ops exactly as its meta stub says.

- **gfx**: COLOR_* (17), text, text_ex, measure_text, rect, rect_fill,
  rect_ex, circ, circ_fill, circ_ex, elli_ex, line, line_ex, tri_fill,
  px, polyline_ex, poly_ex, spr, img, has_img, img_size, sspr family
  (via runtime/draw.lua over img_sspr_ex), clear, clip_begin, clip_end,
  palette_colors (runtime/draw.lua dep), get_px (P1), the CPU batch family
  (texts, rects, rects_fill, circs_fill, lines, sspr_batch,
  img_sspr_batch), the buffer family (buffer, buffer_addr, buf:put,
  buf:pack, sspr_batch_buf, img_sspr_batch_buf), gpu_caps, shader_set,
  shader_uniform, sprite_shader_load/set (accept + no-op until P2),
  gpu_part_init/spawn/draw (P2 particle pool).
- **input**: mouse, mouse_over, mouse_held/pressed/released, mouse_scroll,
  set_mouse_visible, mouse_visible, pressed/held/released (actions),
  mapping_for, last_source, key_held/key_pressed/key_released, touch
  family (pointer events), the 11 actions + KEY_* + MOUSE_* constants,
  rumble (no-op).
- **sfx / music**: play, play_ex (volume/pitch/pan), stop, stop_all,
  is_playing; music.play/loop/play_ex/stop/mutate. WebAudio graphs:
  one gain per bus, pitch via playbackRate, pan via StereoPanner.
- **usagi**: GAME_W/GAME_H/SPRITE_SIZE/PLATFORM/IS_DEV/IS_RELEASE/elapsed/
  wall_time, measure_text, read_json/read_text/write_json/write_text
  (data/ prefix rule; writes land in the save namespace), to_json,
  save/load/save_slots/save_delete (localStorage, game_id namespaced),
  quit, toggle_fullscreen, is_fullscreen, console_cmd/menu_item (dev
  shell), dump (runtime/usagi.lua), conf.
- **effect**: hitstop (gates dt), screen_shake (blit dest), flash (overlay),
  slow_mo (dt scale), stop, transition/transition_covered/
  transition_cancel.
- **camera**: the JS half of runtime/camera.lua - native_push/pop/set/
  set_zoom/offset/zoom; the Lua half runs unchanged.
- **runtime modules**: tick, timer, tween, anim, physics, spatial, rng,
  tile, nav, draw, preload, i18n, evolved, util - all verbatim engine
  files, zero forks.

## Renderer mapping

| Engine native | ThreeJS implementation |
| --- | --- |
| RT ("texture mode" draw + blit) | `WebGLRenderTarget` at GAME_W x GAME_H; blit quad to canvas with letterbox + integer-ish scale |
| game_view_transform | the blit quad's scale/offset math, ported from `game_view_transform` |
| shake (blit dest) | blit quad offset |
| modelview stack (camera.native_*) | a transform matrix stack baked into batched vertices at append time |
| `rect/tri/poly/circ/line/elli` fills | ShapeBatch: one dynamic BufferGeometry (triangles), vertex colors, alpha |
| `line/line_ex/polyline_ex` | ShapeBatch line strip: thick lines as quads (perpendicular expansion), thin as GL_LINES |
| `spr/sspr/img*` (+`_ex`) | SpriteBatch: per-vertex uv/color/rotation/flip quads; one draw call per texture |
| sprites.png grid | atlas: one texture, `gfx.spr` indexes the SPRITE_SIZE grid |
| named images (`gfx.img`) | `sprites/*.png` fetched at boot, registered in the same atlas |
| `spr_swapped` (recolor swaps) | palette-swap done as per-vertex tint is NOT enough - swaps remap palette slots; implemented as per-draw palette texture rows (P1; P0 = identity swap table) |
| font.png + zTXt metrics | TextBatch glyph quads; `usagi.measure_text` from the same metrics; bundled monogram.png fallback |
| clip_begin/clip_end | scissor rect stack on the RT |
| `gfx.shader_set` blit shader | full-screen ShaderMaterial on the blit quad; `#version 330` auto-translated to `#version 300 es` + precision line (the game's inkwell_crt.fs already uses in/out syntax) |
| `gfx.shader_uniform` | uniform map applied to the blit material per frame |
| gpu compute (GL 4.3 only) | `gpu_caps().compute = false` on web; `gfx.compute_*` raises with the catchable message per the gpu_caps pattern |
| GPU particle pool | P2: WebGL2 vertex-pulling (state in a float texture), same spec format |

## Capability tiers on web

The gpu_caps pattern decides: probe, report, degrade gracefully.

| Tier | gpu_caps() on web | Effect |
| --- | --- | --- |
| compute | false | gfx_batch.lua takes its CPU batch path (the game was built for this branch); `gfx.compute_*` raises the catchable error |
| particles | true from P2 / false in P0 | P0: GP.init no-ops exactly as it does on GLES2 desktop today; P2: real pool |
| backend | "webgl2" | `gfx.gpu_caps().backend` reports the truth |

## Milestones

- **M1 - vertical slice.** `web-js/` serves a hello-world project:
  preprocess + require + boot + `_init/_update/_draw` + shapes/text/sprite
  draws + input + one sfx. Headless-browser smoke: screenshot differs from
  blank, no console errors, FPS printed.
- **M2 - the flagship boots.** kwak-survivors `usagi-rewrite/` reaches its
  main menu on the runtime. Every missing native raises with its real name
  so gaps are enumerable, then filled in contract order.
- **M3 - gameplay.** A run plays: spawn, move, shoot, XP, level-up menu,
  pause, game over, save/load. The CPU batch path + camera + text carry
  the frame.
- **M4 - the flagship's juice.** inkwell_crt blit shader live via the
  adapter; screen shake, hitstop, flash, slow_mo; music + sfx buses;
  P2 particle pool if the frame budget allows.

## Risks and mitigations

| Risk | Mitigation |
| --- | --- |
| Lua->JS bridge overhead per draw call (the game makes thousands per frame) | natives append into preallocated typed arrays; the batchers are the command buffer; no per-call allocation, no per-call table copies on the hot paths |
| Interpreter speed vs LuaJIT (the game is JIT-tuned) | the accepted baseline is the current wasm web build's speed class - this target matches it; the game's own fixed-timestep + pooling keeps frame logic bounded; measure first, optimize only where the profile says |
| wasmoon table-copy cost on batch APIs (`gfx.texts(entries)` etc.) | the game's CPU batch path passes pooled tables; copies are bounded per call; if profiling flags a family, that family gets a packed-string side door (buf:pack exists for exactly this) |
| GLSL translation drift (inkwell_crt.fs) | translate only the header line + precision; the game's shaders already use ES-compatible in/out; the _es.fs variants are the fallback oracle |
| save/data persistence semantics | localStorage namespace `usagi:<game_id>:<slot>`; writes through usagi.write_json land in the same namespace (no real filesystem on web, matching the emscripten build's MEMFS posture) |
| 180k lines boot time over HTTP | serve the tree as-is (one request per file, cached); a packed single-file module map is the P1 optimization, not a correctness one |

## How to run

```sh
cd usagi/web-js
npm run serve -- /path/to/project   # static server + module map
# open http://localhost:8123/       # shell.html boots the project
```

The dev shell prints boot-stage timings and per-frame FPS; the error
overlay mirrors the native one (pcall failure -> overlay + console).

## What would change our mind

- A profile showing the bridge cost dominating frames after the batcher
  work -> the packed-string side door (buf:pack) generalizes into a
  Lua-side command recorder; the renderer contract does not change.
- PixiJS's Graphics tessellation getting a retained-geometry fast path ->
  the alternate backend rides the same command layer (recorded escape
  hatch above).
- A Lua 5.5 wasm binding layer maturing -> swap the VM under the same
  bridge; the boot sequence is VM-agnostic by design.
