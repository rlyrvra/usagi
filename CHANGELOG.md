# Usagi Engine Changelog

## v3.3.11 - January 2, 2027

- **fix (ci)**: the check failures on rustc 1.99 — the 3_3_10 series was
  green on build + tests but failed `cargo fmt --check` and
  `cargo clippy --all-targets -- -D warnings` on the CI toolchain
  (rustc 1.99.0 / rustfmt 1.10.0-stable / clippy 0.1.99): four rustfmt
  re-wraps (the vb flush-time modelview row now fits `mv.m11` on the
  first line, the overlay test re-export tree, the phone-shape cell
  `assert!`, the honest-vsync `set_target_fps` ternary) plus clippy's
  `doc_lazy_continuation` (the vb module doc's flush-point list ran into
  the painter-order paragraph) and `collapsible_if` (`flush_pending`
  collapses to the edition-2024 let-chain
  `if let Some(st) = st.as_mut() && st.quads > 0`). Formatting-only: no
  statement, order, or safety comment moved — the 0123 pixel-hash
  identity contract does not budge. Green on the CI toolchain: fmt +
  clippy on both flavors, 948 tests (lua55) / 949 (luajit), release
  builds on both flavors. Story: `docs/0125`.

## v3.3.10 - January 2, 2027

- **perf (engine)**: the baked-particle Android lag — "lags pretty hard
  whenever the particle system uses the baked route" (v3.3.9 on Android 14,
  both kwak-survivors and be-the-bullet; Windows fine, which is how the
  previous layers hid). The atlas (0121) collapsed texture binds and the
  ordered queue (0122) removed flush-per-particle; what remained was the
  per-GROUP round trip in the sprite vertex buffer: one
  `img_sspr_batch_buf` call per live (image, frame) archetype, each one
  `rlDrawRenderBatchActive` + `glBufferData` + attrib setup + draw —
  measured ~400/frame on the isolated bake bench. The stale "GLES2 has no
  VAO" comment kept everyone from noticing Android RUNS the vb fast path
  (ES3 drivers report the extension) and pays each round trip at mobile
  driver prices.

  Fix: vb.rs v2.0 cross-call quad accumulation — `queue_batch` appends
  consecutive same-signature calls (texture + modelview + sprite shader)
  into one window, `flush_pending` renders it as ONE upload + draw, and a
  painter-order barrier network (with_draw entry, the batch-buf append twin
  with_draw_deferred, sprite-shader bind/unbind, the target switch, the
  DrawScope drop with scissor and camera still live) keeps arrival order
  exact. Measured (isolated bench, USAGI_VSYNC=0, independent agent
  verification): batches 311 -> 21 per frame (÷14.8; ÷12.1 at 1500
  particles), true frame cost −19.2% (−12.0% at 1500), binds/Lua draws
  unchanged, the procedural path byte-identical, and the deterministic
  pixel-hash grid is IDENTICAL across binaries for 3000+ frames — painter
  order proven, not asserted. be-the-bullet itself (real bake, ~800 live):
  144-165 -> 55-69 batches. Game side needs nothing: the atlas re-packs at
  load, `bake_particles.py` output is unchanged. Story: `docs/0123`.

- **fix (touch)**: the overlay regression — v3.3.4 fine, v3.3.9 "garbled
  mess" of 64-device-px buttons on the 1900x1200 device. The 3.3.5
  screen-fit fix made window size honest (0120) and exposed the overlay's
  sprite-size × touch_scale raw-window-pixel sizing; v3.3.4 had only looked
  right because the old bug inflated it ~2.97x by accident. Overlay v1.4:
  one CELL = 16% of the smaller window dimension clamped to [48, 220] px,
  × touch_scale (still a pure multiplier) — 0.16 × 1200 = 192 px
  reproduces the v3.3.4-era look by contract. Clusters keep their
  geometry at every window size; sprites aspect-fit centered in the cell
  (64 px and 128 px art packs render identically); hit rects are the full
  cell. Verified on-device-shape Xvfb (D-pad cross + face diamond + START
  fully onscreen at 192 px) and three new layout tests. Story: `docs/0124`.

- **diag**: `USAGI_VSYNC=0` disables the swap interval AND the 60 fps
  pacing — the per-second summary then reports true frame cost instead of
  the vsync-locked 16.67 ms floor that hid this whole optimization on
  desktop. Same env-var diagnostics family as USAGI_VERBOSE /
  USAGI_RAYLIB_VERBOSE.

- **bench**: `examples/perf/baked_bench` — the isolated dandelion system
  (gfx_batch, dandelion, dandelion_shapes, dandelion_baked, camera,
  camera_pan, zoom, juice verbatim from be-the-bullet) over 14 synthetic
  pages mirroring the real bake distribution (2x 1980x1980 boss pages,
  wide strips, 1 px motes; 9.33 MP), a steady-population driver with the
  real spawn mix, and a deterministic pixel-hash mode (fixed dt + seeded
  rng + the `gfx.get_px` grid) that turns painter-order regressions into
  compareable integers. `scripts/gen_baked_bench.py` regenerates the data.

## v3.3.8 - v3.3.9 - January 2, 2027

- **fix (engine)**: the luajit dispatch lock's `9 @ "usagi/evolved.lua":3440`
  abort — the evolved machinery recorded an "inner loop in root trace"
  (LJ_TRERR_LINNER) INSIDE the dispatch on the v3.3.7 Windows MSVC build,
  while the same suite ran 946-green in the release sandbox. Decoded against
  the vendored fork's `lj_record.c`: a root trace that enters an inner loop
  aborts LINNER and the recorder restarts at the loop (bounded warmup, not
  poison) — but the trace had to START in the query-build chain
  (`cache_query_flat` → `cache_query_chunks` → the match fns) to reach the
  fragment-scan `for` at 3439. That chain runs ~100+ calls during spawn
  setup, so it enters the monitored window with partially depleted hot
  counters; whether the 109-call threshold crosses in interpreted setup
  (uncollected) or inside the window (collected by the lock) is a
  razor-thin call-count boundary any environment can flip — the Linux
  sandbox crossed one call earlier than the Windows build. The same latent
  class exists for the chunk iterator (entry traces racing its scan loop)
  and the structural walker `__chunk_with_fragment` (the 3_3_8 jit.dump run
  caught it firing twice during setup alone, `LINNER @ 3172`).

  Fix: Rule-3 boundary completion, not threshold tuning. The query
  build/match chain, the fragment scans, the chunk iterator and the
  structural walker are all `jit.off`ed — once-per-epoch orchestration whose
  real work (execute callbacks, storage moves) compiles on its own traces. A
  trace can no longer start in or inline through any of them, so no LINNER
  can land inside the machinery on ANY platform — the failure is removed by
  construction. Trade: game `for ... in evolved.execute(query)` loops hit a
  bounded CJITOFF at the NOJIT iterator and blacklist to interpreted loop
  control; hot per-frame iteration belongs in `evolved.process_with`, which
  was already the guidance. Story: `docs/0118` (Rule 3's "boundary
  completed" + the healthy-report note).

- **test (luajit)**: the dispatch lock
  `evolved_dispatch_stays_jit_compilable_no_dispatch_abort` now drives two
  structural epochs mid-window (spawn at frame 2000, destroy at 2100 inside
  the recorded 4000-frame loop) — the flat cache invalidates and rebuilds
  UNDER the recorder, which is the exact sweep path that reached the
  fragment scan in the field. Behind the NOJIT boundaries the epochs must
  stay poison-free; without the fix, this phase reproduces the sweep
  deterministically. The pre-existing asserts are untouched (the transient
  joins and leaves mid-run, so the prologue total and the final execute
  still see exactly 4000 payloads and the original 64 entities).

## v3.3.7 - January 2, 2027

- **fix (game)**: the ordered-queue frame corruption — "it happens when
  there is a bind. It's just supposed to be a line not cover the screen"
  (kwak-survivors on v3.3.6, the baked-particles build). Decoded in the
  sandbox, not inferred: gfx_batch v1.3's pooled run shells kept the
  PREVIOUS life's entries in `o.e` (a `circ_fill` life's 5-field rows
  under a `line_ex` life's 7-field rows), the engine's batch fns read the
  whole list via `raw_len` (ghost draws at stale coordinates — the giant
  bars — plus nil-field errors), and the failed flush aborted mid-drain,
  tearing the order queue permanently (`order[i]` nil while `n_order`
  stood; 28 -> 375 entries in a 30 s run; batched drawing dead). v1.3.1
  (kwak repo): per-shell entry pools keep every list EXACT
  (`#o.e == o.n`), and the flush drain is total (`pcall` per entry — an
  engine-side draw error can never tear the queue again). Zero
  steady-state allocation, the GC contract holds. Full story:
  `docs/0122-batch-queue-corruption.md`.

- **fix (engine)**: the batch-entry errors name the fn, the entry and the
  field. The field report surfaced only mlua's bare `error converting
  Lua nil to i32 (...)`; attributing it cost the whole investigation.
  Every batch entry read in `shape.rs` and `paths.rs` now goes through
  `fe`/`fe_entry`/`fe_err`, so the same dirty list errors as
  `gfx.lines_ex: entry 2 field 6: converting Lua nil to i32 (...)`.
  Same behavior (a catchable Lua error), a diagnosable message; four
  unit tests lock the helpers. The named-image atlas is NOT implicated:
  the harness corrupted identically with `sprite_atlas = false`, and
  baked-only frames drew clean atlas sub-rects throughout.

- **diag**: the corruption reproduced under Xvfb + llvmpipe with a
  harness interleaving baked and procedural reality cuts; the doc
  carries the frame-capture + per-entry-dump decode chain and the
  before/after verification.



- **perf (gfx)**: the named-image atlas — "having many named images drops
  fps" fixed at the driver level. Every `sprites/<name>.png` was its own GL
  texture, so the baked-particles system (134 `dfx_*.png` in kwak-survivors)
  paid one texture bind + one draw call per archetype per frame; Android's
  GLES driver pays for binds that desktop GL 4.3 hides. The library now
  packs every image into 2048x2048 atlas pages at load (shelf packer, 1px
  pad, point-filter exact): measured on the bench harness, identical Lua
  structure, texture binds **134 -> 37 per frame**, boot uploads N -> ~4.
  Oversize images stay standalone, the g3d repeat-wrap paths lazily upload
  full-size textures from the CPU mirror, `img_size` and every pixel API
  keep native semantics, the palette re-bake recomposes dirty pages from
  the mirrors (one `UpdateTexture` per page), and `sprite_atlas = false`
  is the kill switch back to the pre-atlas GPU shape. Full story:
  `docs/0121-named-image-perf.md`.

- **perf (game)**: the batch flush regression — `gfx_batch` v1.1 forced a
  flush per interleaved particle (baked sprite next to procedural shapes),
  so mixed VFX streams serialized into one draw per particle. v1.3 keeps an
  ordered merge queue of prim runs + sprite groups and emits in arrival
  order: painter's exact order with no flush dance, adjacent same-kind runs
  merged. Both games' copies updated (kwak-survivors 89fcdae,
  be-the-bullet 5ea1558); desktop GPU-twin runs stay eager.

- **diag (session)**: the per-second frame summary now reports per-frame
  draw calls, engine batches AND texture binds —
  `draws 135/frame (batches 134, binds 37)` — so the next "many named
  images drops fps" report is diagnosable from `adb logcat` alone.

- **feat (input)**: the default-bindings override — `bind_<action>` keys in
  `usagi.conf` (`bind_btn3 = KEY_LSHIFT, KEY_U`), for projects that disable
  the built-in pause menu. Comma-separated `KEY_*` tokens (first = primary),
  row-wise merge across frontmatter/conf, tokens validated through
  `KEY_TABLE` at install, the pause menu's runtime remap layers on top
  unchanged. Locked by 6 tests.

- **feat (input)**: `Input.last_source()` reports **touch** — a held finger
  slot is the active source (the overlay draws its own glyphs, so
  `mapping_for` returns none for Touch), and the source strings surface as
  constants (`input.SOURCE_KEYBOARD/GAMEPAD/TOUCH`).

## v3.3.5 - December 31, 2026

- **feat (web-js)**: the browser runtime — usagi syntax on ThreeJS
  (`docs/0119-web-js-target.md` is the plan; `web-js/README.md` is the
  manual). A wasmoon (Lua 5.4 wasm) VM runs the game's Lua unchanged over
  the engine's `runtime/*.lua` loaded verbatim in `setup_api` order; the
  native halves (`gfx`, `input`, `sfx`/`music`, `usagi`, `effect`,
  `camera.native_*`) are JS over a ThreeJS renderer (shape/texture batches,
  RT + letterbox blit + the `gfx.shader_set` full-screen shader via
  RawShaderMaterial GLSL3, the `screen = (world - offset) * zoom` camera
  model). Proven against two real projects: the ImpactJS shim demo runs at
  ~38 fps headless, and kwak-survivors (391 modules, ~180k lines) reaches
  live combat — menu, intro dialog, name entry, enemies, melee arcs,
  damage numbers, combo counter, XP, the game's own profiler — with the
  game's Lua untouched. The preprocess port passes the Rust tests'
  verdicts (`web-js/src/test_preprocess.mjs`). The web VM is a third
  flavor: no JIT, so a no-op `jit` surface keeps LuaJIT-tuned code running;
  `gpu_caps()` reports compute/particles false and the game's CPU batch
  path carries the frame.

- **fix (android)**: the 16:10 full-bleed regression — USAGI SURVIVORS
  (854x480, any `screen_fit`) rendered against a phantom display on
  Android 14 (1920x1200 tablet): top cropped, black band at the bottom,
  all three fit modes identical. Root cause chain (engine-independent,
  three layers compounding): raylib freezes `CORE.Window.screen` at the
  `InitWindow()` request, its hidden Android adaptation layer bakes
  `screenScale`/`renderOffset`/viewport/ortho from whatever window size
  the surface creation happened to see, and `AndroidCommandCallback` has
  no `APP_CMD_WINDOW_RESIZED` case — so the orientation-lock settle and
  the immersive relayout (window = display minus insets, 1920x796 on the
  field device) were never re-adopted. Pixel-solved from the screenshot
  against the game's known menu geometry (uniform 2.2482 = 1920/854,
  top-left (0, -141.6) = cover on 1920x796) and reproduced pixel-identical
  on desktop (Xvfb 1920x796 + fullscreen). The fix lives in the sola fork
  (v1.7): `sola_android_sync_window()` re-adopts the live ANativeWindow
  size (screen == display == window, identity scale matrix, pass-through
  framebuffer setup, buffers re-geometry'd, viewport re-derived) and is
  wired into both `APP_CMD_INIT_WINDOW` branches plus a new
  `APP_CMD_WINDOW_RESIZED` case. New doc:
  `docs/0120-android-screen-fit.md` — the 9-landmark decode table, the
  layer-by-layer root cause, the fit contract, and the device
  verification recipe.

- **diag (session)**: every window-size change (including the first
  frame) now logs `display: window resized to WxH, game WxH, fit ...,
  scale XxY` with the recomputed view transform — a field report can be
  diagnosed from `adb logcat` alone, and a late Android settle can no
  longer produce silent phantom geometry (the one-shot boot line only
  fired once and missed the settles).

- **test (render)**: the fit golden matrix (v2.1) — exact golden values
  for 11 aspect pairings (16:9 games into 16:10 / inset 1920x796 / 16:9 /
  5:4 / tall / ultrawide windows, portrait games both orientations,
  square games) x letterbox / cover / stretch, plus pixel-perfect
  flooring uniformity, the sub-1.0 clamp semantics (uniform clamps,
  stretch does not), the field-regression row (cover on 1920x796 =
  uniform 1920/854, top-left (0, -141.577)), and rotation-90 ==
  swapped-resolution fit for every shape and mode. A fit regression now
  fails with specific numbers, not "looks wrong on my device".
## v3.3.4 - December 29, 2026

- **fix (luajit)**: the luajit flavor's argument validators are generated
  fixed-arity chunks (the lua55 shape) — the shared `_usagi_wrap` runtime
  loop is gone. The loop called `select(i, ...)` with the loop variable,
  which LuaJIT cannot compile (dynamic VARG, NYI): every trace that inlined
  a wrapped engine call aborted at `usagi/wrap.lua:7`, the loop's penalties
  escalated to a blacklist, and then every trace in the game touching any
  engine call aborted with "blacklisted @ usagi/wrap.lua:7" (the field
  report: x13135 aborts, plus the same cascade blacklisting game-side system
  loops like the evolved execute loop). Measured on a host LuaJIT against a
  real C crossing: the generated chunk compiles at the same ns/call as the
  unwrapped raw closure with zero aborts (the old loop paid ~250+ ns/call
  interpreted or collapsed into the blacklist above). Locked by
  `wrapped_bindings_stay_jit_compilable_no_wrap_abort` (1.5M wrapped calls
  under `jit.attach`, zero validator aborts). New doc:
  `docs/0117-luajit-jit-friendly-guide.md` — the abort-number decode table,
  the full cascade case study, the abort taxonomy, and the measurement
  workflow.

- **perf (luajit)**: `runtime/evolved.lua` — the system dispatch is
  fixed-arity and `jit.off`ed at the shells. The generic
  `__system_process`/`__query_execute` carried the payload through `...`:
  the execute call spread it as a dynamic VARG (NYI: bytecode VARG), every
  prologue/epilogue ran in a vararg xpcall frame (NYI: return to lower
  frame on the way back), and the abort penalties blacklisted the execute
  loop itself — the game-side field report's "blacklisted @
  evolved.lua:6245" + "NYI: bytecode 71 @ evolved.lua:6246" rows. The
  fixed-arity forms (`__system_process0/1`, `__query_execute0/1`, 0/1-payload
  fast paths in `evolved.process_with`/`evolved.process`, fixed-arity
  `evolved.get` for 1–4 fragments, fixed-arity chunk-tree walkers) compile;
  the shells are `jit.off`ed so no trace crosses the xpcall boundary.
  Verified by the game's headless harness: the dispatch abort classes and
  the blacklist disappear, with only the bounded warmup
  "JIT compilation disabled" burst left at the shells. Decoded in
  `docs/0118-luajit-jit-abort-field-guide.md` (new) — the second field
  report's abort classes, the rules each produces (side-trace register
  inheritance, sweep traces, the pcall boundary, the fixed-arity idiom,
  closure hoisting), the vendored LuaJIT's bytecode-number table
  (51 = FNEW, 71 = VARG — not the stock-2.1 numbers), and the healthy-report
  signature. `docs/0117` links it; game-side per-file fixes live in
  `kwak-survivors@rewrite` → `usagi-rewrite/doc/0002-writing-jit-friendly-lua.md`.

The history of Usagi releases and what changed in each release. It only contains
dev-facing changes, not those related to developing the engine itself.

## v3.3.1 - v3.3.3 - December 27, 2026

The probe reports both engine flavors AND the packed shim fully green
(189 pass / 0 fail on each leg), the scanner stops counting mentions as
calls, and the shim runs on real LOVE 11.5.

- **fix (love2d shim v3.1.1, verified on real LOVE 11.5)**: the shim now
  runs end to end on the runtime it targets — the probe project packed
  through `usagi shim love2d` scores 189 pass / 0 fail under
  `love-11.5-x86_64` (was: a hard `Invalid canvas setting name:
  depthstencil` crash at load). Fixes: core's game canvas drops the
  invalid `newCanvas` `depthstencil` key (LOVE 11.x newCanvas accepts only
  width/height/layers/mipmaps/format/type/dpiscale/msaa/readable) and
  attaches the per-frame depth buffer via `setCanvas({ canvas,
  depthstencil = true })`, the documented boolean form that g3d's
  `setDepthMode` needs; `gfx.target_new` drops the invalid `filter` key
  (create plain, then `setFilter`); `gfx.target_px` uses the 6-arg
  `newImageData(slice, mipmap, x, y, w, h)` with 1-based slice/mipmap;
  g3d's projection unpacks `to_view`'s triple explicitly (the old wrapper
  collapsed it to a number and the clip read indexed it) and its depth
  compare is `"lequal"` (LOVE's CompareMode; `"lessequal"` raised
  "Invalid comparison function"); g3d.capsule's `ring` builds vertices
  with its real parameter (the old `cyy`-named parameter left every
  vertex's y reading a nil global); the gfx buffer's metatable carries
  `__index = buf_meta` (methods were on the metatable table, so `buf:put`
  read nil while the method existed); the GPU particle pool's fragment
  stage is a real `effect()` (LOVE cannot parse a bare `void main()`
  pixel stage) and its Mesh format rows are `{name, "float", N}` (the
  `floatvecN` type names are invalid); the pool's vertex map is 1-based;
  core's per-frame `get_px` snapshot runs after the canvas detach (LOVE
  refuses `Canvas:newImageData` on the active target); and the sprite
  shader loader translates the engine's raylib-GLSL dialect
  (`texture(texture0, ...)`, `finalColor =` into LOVE's `effect()`
  fragment (Texel + return, semicolons preserved).
- **fix (probe v1.8)**: the android API probe runs green on the engine
  AND packed under the shim. Engine-side rows fixed: the evolved
  builder's system callback is chunk-shaped `(chunk, entities, count)`
  (the probe counted invocations), `tile.new` takes the full
  `(tile_w, tile_h, cols, rows)` signature and tile-index checks use
  `is_solid` (`solid_at` is pixels), `spatial.insert_circle`/`query_circle`
  are module functions (the grid is plain data), `anim.new_machine` clip
  defs are name-keyed with a `frames` array, the compute row declares and
  sets a used uniform (an unused uniform is stripped, so the engine's
  lookup error is the contract — asserted catchably), the SSBO payload
  packs through the flavor-safe `pack_f` helper (Lua 5.5 rejects the
  `"<6f"` count-prefixed form; LuaJIT has no `string.pack`), the
  target-family roundtrip runs INSIDE `_draw` (the engine refuses `gfx.*`
  outside the draw scope) and reads pixels as channels against the
  palette-resolved color (`COLOR_*` are palette slot indices), the
  palette row unpacks its pcall correctly, the camera section lands the
  camera back at identity after the follow row (the offset was riding
  every later frame and shoving the probe text off-center), the
  `sfx.is_playing` cold-HAL timeout lands as SKIP (device timing, not a
  regression), and FAIL rows echo the untruncated error to stdout.
  Shim-side row adaptations: the write rows accept the shim's documented
  write-refusal contract, and the buffer rows accept the shim's
  table-wrapper FFI buffer shape.
- **feat (scanner)**: the packing scanner counts CALLS, not mentions —
  the call-adjacency rule (docs/0114 scanner section 2): a qualified
  `dom.name` counts when followed by `(`, `"`, `'`, `{`, `,`, `)`, `]`
  or a single `=` (assignment); anything else is a reference, reported
  in a new `references (not counted)` section so the decision stays
  auditable. The pending scan carries the same rule plus the left
  boundary (a `fx.` needle no longer matches inside `gfx.`/`sfx.` — the
  probe project's 320 phantom pending rows were all substrings).
  End-of-line mentions look one line ahead so multi-line calls count.
- **feat (registry)**: target.json gains per-domain `tables` — the ENGINE
  global table(s) a module publishes into. Detection keys on the engine
  table; attribution maps `(table, name)` to the first declaring module,
  so the wave modules (shapes/fx/ambient/faux3/palette/gpupart/gpudraw)
  attach to the shared `gfx` table and still pack individually on their
  own members' calls (the probe's pack grew from 22 to 28 domains and
  301 to 402 functions; a bare-table dynamic access packs every module
  publishing into that table).

## v3.3.0 - December 26, 2026

The shim catches up with the whole engine surface, the Android LuaJIT
template builds again, and the Android probe covers every declared API.

- **fix (android luajit)**: the 32-bit luajit flavor compiles again —
  mlua::Integer is i64 on 64-bit flavors but i32 on 32-bit luajit targets
  (lua_Integer = ptrdiff_t), which broke fx.rs's FxId::Num widen and
  palette's dense-array gate on armv7. Both sites are flavor-agnostic now;
  release-android.yml's armv7 leg resumes.
- **feat (love2d shim v3.1.0)**: the 0115 registry's pending wave surface
  lands as eight extension domains packed on use — shapes (the wave-1
  draw surface: outlines, special fills, batches), fx (the effects core:
  glow/ribbon/bolt + the Fire store + trail), ambient (the ten clock
  ambients verbatim), faux3 (the iso solids), palette (whole-palette theme
  swaps with the sheet/image re-bake), gpupart (the GPU particle pool REAL
  over LÖVE's glsl3 vertex shaders — closed-form kinematics, zero
  per-frame CPU after spawn, live palette resolution; gpu_caps().particles
  flips true), gpudraw (the GPU batch draws over the gfx.buffer staging
  form; the SSBO form keeps the engine's no-compute error) and g3d (the
  true-3D global: the camera math ported, every solid builder, near-plane
  clip + painter sort, textured draws through Mesh + replaceTransform +
  setDepthMode on the depthstencil canvas). The image fx
  (img_quad/img_outline/dissolve), target_exists and tris_ex close the
  last gfx gaps; the evolved ECS ships verbatim.
- **feat (love2d shim v3.1.0, subsystems)**: the eight stub domains
  graduate — timer/tween/anim/nav/physics verbatim from runtime/,
  rng through the compat layer's bit ops, audio as bus state over the
  pools, camera gaining set_zoom/view/bounds/follow/tick. Core wires the
  runtime/tick.lua seam order (timer -> tween -> anim -> physics, scaled
  dt, inside the hitstop gate) plus the fx/ambient clock lanes and the fx
  render seam after the game's _draw.
- **examples (android probe v1.7)**: the meta audit is closed — every
  function meta/*.lua declares is probed (evolved ECS, the camera extras,
  the wave-1 outline families, render targets, the palette family, the
  GPU family with probe-then-call semantics, g3d raw prims, draw.flush);
  gated rows SKIP naming the backend instead of failing on devices
  without compute.

## v3.2.0 - December 26, 2026

The shim overhaul: the loveify feature becomes the shimming feature of
docs/0114 — non-invasive, tree-shaken, multi-target, idempotent — with
the compat layer, the package decomposition, the builder, the alias flip,
and the pico8 target. The migration plan's six phases all landed.

Features:
- compat v1.0.0 (0114 P0): `lib/compat.lua`, the shared runtime layer
  required once at the top of main.lua. Unifies bit ops across LuaJIT
  (signed 32), Lua 5.2 (unsigned 32) and Lua 5.3+/5.5 (signed 64) with a
  pure-Lua unsigned-32 fallback, back-fills `math.atan2`/`math.log10`/
  `table.unpack`/`math.idiv`, ports the `load`-with-env signature onto
  5.1, and carries the goto emulation (`compat.has_goto` probe,
  `goto_load` top-level block state machine, `goto_pcall`/`goto_jump`) and
  the loop-continue idiom (`continue`/`pcontinue` — a pcall'd IIFE return
  that preserves loop state on every runtime). Two review findings beyond
  the plan's five notes landed with the acceptance tests: Lua 5.5 no
  longer defaults an explicit-nil `load` env (the shipped compat_load
  forwards env only when supplied), and the goto block-probe compiled as
  a statement chunk (now `return function(...) ... end`).
- the monolith decomposition (0114 P1): the 4,932-line v2.18
  `usagi_shim.lua` became the package — `init.lua` (the bootstrap: the
  shared registry environment), `core.lua` (the orchestrator: palette,
  canvas/scale, font state, config, PACKED_ORDER-driven globals install,
  the byte-verbatim Love callback wiring), and twenty `domains/*.lua`
  modules, extract-verbatim (the only departures are the documented
  top-level `local`-to-registry drops). The monolith moved to
  `legacy/usagi_shim_v2.18.lua` as the behavior oracle: the surface
  oracle test deep-compares all twenty domain tables of the split
  package against it on both engine flavors, and wiring/load provenance
  is asserted headlessly (boot callbacks, the chained input handlers
  after love.load, the byte-matched efx pre-seeds).
- `syntax_conversion.md` (0114 P2): the per-target conversion guide that
  replaces the invasive rewrite — the exact Lua 5.5 → LuaJIT conversion
  for compound assignments, floor division, the five bitwise operators
  (compat route vs LuaJIT-only route), string.pack, `<const>`/`<close>`,
  the goto story, plus a worked example. Ships into every pack.
- the builder (0114 P3): `usagi shim <target> <src> [dst]` with
  `--dry-run` / `--force` / `--list`. Scans the project with a
  comment/string-aware scanner (qualified + method forms for outbound
  targets, bare-globals mode for inbound ones; dynamic access marks the
  whole domain and is named in the report; registry-unknown names
  surface as pending rows), packs core + used domains (+ declared and
  core deps) byte-verbatim with PACKED_ORDER as the single generated
  line, writes the sha256 manifest last, and enforces the update
  contract: equal-version no-op, grown-call delta pack, newer-manifest
  refusal, user-edited refusal (--force overrides loudly), targets never
  mix. The default destination is the project itself; main.lua is never
  written; font.png is created only when absent.
- the alias flip (0114 P5): `usagi loveify` is now the love2d target
  pack under its historical name — non-invasive, re-runnable, and
  self-teaching. The invasive v2.1 port path (project copy, compound-
  assignment rewrite, monolith drop, require prepend) is retired; the
  justfile recipe copies the project then packs the copy in place.
- pico8 packs (0114 P6): the inbound target registers data-only
  (`examples/shims/pico8/target.json`, shim v1.0.0, five domains
  decomposed verbatim from the 271-line monolith — bare-globals
  domains as plain require-able chunks) and packs through the same
  builder; the engine-path test requires the packed package through the
  real VFS searcher (globals live, `sgn(0) == 1` and friends preserved),
  and legacy `pico8.lua` shadowing the packed package is warned, never
  deleted.

Docs:
- docs/0113 shim-maintenance: the registry rows move to the packaged
  versions (loveify v3.0.0, pico8 v1.0.0); the ≤ v2.18 baseline rule
  records the re-home.
- docs/0114 shim-package-architecture: Active, with the implementation
  record for all six phases and the registry-environment realization.
- docs/0115 shim-love2d: re-baselined at shim v3.0.0 (Identity, source
  dir, installer, Current state = the packed layout and the non-invasive
  flow; the registry's function set unchanged).
- docs/0116 shim-pico8: the Packing section (target.json, the
  decomposition, the inbound scan mode, the packed layout, the shadow
  warning, the engine-path verification).
- README: "Porting to Love2D" rewritten for the pack flow (in place by
  default, the two require lines by hand, the guarded update path, the
  copy-then-pack variant, the corrected shader status per 0115);
  examples/shims/loveify/README.md matches the package.

## v3.1.0 - December 26, 2026

The shapes-and-effects cycle: usagi_shapes waves 2-4 land on top of wave
1's core — the remaining 2D effects (the composite explosion, the image
fx, the procedural ambients), the faux 3D solids, and the fork's first
true 3D surface (`g3d`) — plus the web-build fix the wave-1 CI surfaced.

Features:
- usagi_shapes wave 2 (docs/0112): the remaining 2D effects. The composite
  `gfx.explosion(x, y, size)` (orange sparks + gray debris + red shockwave
  + a fast white flash, four precomputed pushes from one call), the image
  fx `gfx.shatter` (Fire; a 2..5 x 2..5 grid of spinning, falling shards),
  `gfx.img_quad` (one rlgl textured quad bent to four corners, winding
  normalized), `gfx.img_outline` (a 1px palette-exact silhouette stamped
  from the image's edge pixels), `gfx.dissolve` (deterministic per-pixel
  hash mask, reload-stable), `gfx.poly_grad` (Sutherland-Hodgman band
  slices along the gradient axis, exact shared edges), and the clock-driven
  ambients `gfx.beam`, `gfx.aura`, `gfx.fire`, `gfx.smoke`, `gfx.water`,
  `gfx.rain`, `gfx.snow`, `gfx.starfield` — pure clock+phase functions, no
  RNG anywhere, so a live reload cannot jump.
- usagi_shapes wave 3 (docs/0112): the faux 3D solids `gfx.iso_box`,
  `gfx.iso_pyramid`, `gfx.cylinder`, `gfx.cone` — screen-space objects
  shaded from the ONE palette color (tops lighten, sides darken), every
  face a single mesh on the shared fill path.
- usagi_shapes wave 4 (docs/0112): the `g3d` global table — true 3D drawn
  into the game's render target through the stock pipeline, depth-tested
  on desktop GL, web GLES and Android GLES with no platform gates. A
  default camera (0, 6, 9) looking at the origin means the first call
  shows something; `g3d.camera` persists like the 2D camera. The surface:
  `line`, `tri_fill`, `cube`, `box`, `sphere`, `cylinder`, `cone`,
  `pyramid`, `capsule`, `torus` (24x12 mesh), `plane`, `grid`,
  `floor` (REPEAT-wrapped scrolling ground), `extrude` (the shared ear
  clip made solid), `lathe`, `tube` (parallel-transport sweep),
  `terrain`, `planet` (textured UV sphere), `billboard`. Custom mesh
  emission disables backface culling for its duration and resets the
  ambient texture to the default afterwards — raylib's untextured
  primitives ride whatever texture is bound (the invisible-cube lesson,
  caught by the new smoke).
- The usagi_shapes demo grows pages: TAB (or BTN5) cycles the wave-1
  sheet, wave 2, faux 3D, and g3d. Two smoke probes gate the surface in
  CI terms: `USAGI_SHAPES_SMOKE=1` (unchanged sheet rows + the fire band)
  and the new `USAGI_SHAPES3D_SMOKE=1` (cube-center, sky, and scene
  activity rows — the center probe doubles as the depth proof: the cube
  sits in front of a wall drawn first). Page 1's HUD stays probe-clean
  (a HUD string over the probe row flips the read and cascades) and the
  live bolt parks during the smoke — its clock-seeded branch jitter could
  dip into the fire band and make the pre-fire check flaky.
- The Android API probe grows the v1.7 rows: every new family gets a row
  (the wave-1 fills, the Draw/Fire/Follow kinds, the wave-2 ambients and
  image fx, the faux 3D solids, and the whole g3d surface), 144 pass /
  0 fail on desktop GL.
- The README cheatsheet gains the shapes & effects and 3D sections; the
  demo ships three sprites (the transparent gem for the 2D fx, the opaque
  checker ground for `g3d.floor`, the opaque planet map for `g3d.planet`).

Fixes:
- The web build compiled the emscripten-only save backend against
  file-scope helpers it never imported (`slot_key_suffix`,
  `validate_slot`) — E0425 x4 on wasm only (the desktop builds skip the
  `mod web` block, so it hid until the emscripten CI job). The backend
  now imports both helpers explicitly; the doc comment on the JS-shim
  extern block became a plain comment (rustdoc does not document foreign
  modules); `slot_suffix` gained the same `not(emscripten)` gate its
  callers already had, clearing the wasm dead-code warning.
- `examples/usagi_shapes` fired `gfx.shockwave` with `gfx.COLOR_CYAN` — a
  color the 17-slot palette never had (arg #4 arrived nil and the wrap
  validator refused it) — and called the Draw-kind `gfx.bolt` from
  `_update`, which the draw-scope guard correctly refused. The demo now
  uses `COLOR_BLUE` and the arm-and-draw bolt pattern the doc documents.

Documentation:

- **The shim-maintenance doc set (docs/0113-0116).** `0113-shim-maintenance.md`
  is the new entry point for everything shim-related: the shim registry
  (loveify/love2d = Active as the graduation pathway; pico8, impactjs =
  Semi-Active), the outbound/inbound taxonomy, the maintenance triggers
  (T1-T6), the shim-local workflow, the SHIM-SEMVER protocol, the API
  registry format, and the packed-shim update contract. Shim maintenance is
  decoupled from the main engine workflow — 0001's loveify stub artifacts
  are replaced by a one-row registry record (T1), and `README_DEV.md`'s
  subsystem checklist points at the registry instead of the shim code.
- `0114-shim-package-architecture.md` specifies the shimming-feature
  overhaul: the invasive `usagi loveify` copy/rewrite becomes a
  non-invasive, tree-shaken shim packer (`usagi shim <target>`; loveify
  kept as an alias) — the monolith splits into a core orchestrator +
  per-domain modules, `lib/compat.lua` fixes LuaJIT/Lua 5.2/5.3+ stdlib
  gaps at require time (bit ops, atan2, floor division, a top-level goto
  state machine + the pcontinue loop idiom, with review notes on the v1
  reference), a shipped `syntax_conversion.md` guide replaces code
  rewriting, the scanner packs only the functions the project calls, and
  the `usagi_shim/manifest.json` version check makes re-runs safe
  (create + overwrite-inside-the-package only, never delete). Phased
  migration P0-P6 with a byte-order oracle on the notetris port.
- `0115-shim-love2d.md` centralizes the Love2D shim (Active): the full
  supported-API registry per domain with status (real / approx / stub /
  no-op / pending) and since-versions baselined at shim v2.18, the
  engine-since-then pending rows (usagi_shapes waves + g3d), the
  Lua-syntax conversion table, the intentionally-not-shimmed list, the
  known gaps, and the `just loveify` + `love .` verification recipe.
  Corrects the stale example-README claim that the shader calls are
  no-op stubs (`gfx.shader_set`/`shader_uniform` and the sprite-shader
  family are real ports).
- `0116-shim-pico8.md` seeds the inbound pico8 shim doc (Semi-Active):
  covered/missing tables with blocking reasons, preserved index/color
  conventions, packing notes.
- `docs/README.md` indexes the four new docs; `docs/0010-glossary.md`
  locks the shim vocabulary (shim, outbound/inbound, shim package, core
  orchestrator, domain module, packing scan, shim manifest, SHIM-SEMVER,
  graduation); `examples/shims/loveify/README.md` slims onto 0115
  (one home per fact) and fixes the stale line count.

## v3.0.0 - v3.0.1 - December 26, 2026

The dev cycle started as v2.5.0 and lands as 3.0.0: the engine-scope
additions — the shipped ECS (docs/0107 superseding the 0002 games-bring-
their-own boundary), the finished native level editor (docs/0108, the
Weltmeister feature set inside the engine), and the ImpactJS compatibility
surface riding it — change what the engine IS, not just what it has.

Features:
- The engine ships an ECS (docs/0107, superseding the 0002 boundary):
  [evolved.lua](https://github.com/BlackMATov/evolved.lua) v1.13.0 (MIT,
  by Matvey Cherevko) vendored unmodified at `runtime/evolved.lua` and
  loaded by `setup_api` as the `evolved` global on both flavors (lua55 +
  luajit). Archetype storage with SoA chunk arrays, include/exclude/variant
  queries, systems via `evolved.process`, fragment hooks, builders, debug
  mode. Pull-based and game-owned: the engine never ticks the world and the
  Rust core never learns about entities. Headless coverage: the entity
  round trip, system stepping, hooks, and the builder surface. The ImpactJS
  shim's ECS re-home and the native editor (docs/0108) build on this.
- The native level editor attempt (docs/0108, the Weltmeister feature set
  folded into Usagi): `examples/impactjs/editor.lua` + the pure
  `editor_lib.lua` model helpers — tile paint/erase with a brush strip,
  entity place/grab/move/delete in center coords (Player/Coin), the
  collision layer as a paintable + overlayable layer, camera pan, grid +
  cell highlight, and level persistence through `usagi.save` slots plus a
  `usagi.to_json` export that pastes straight into the game demo's
  `data/level_test.json`. Library research (hand-rolled immediate UI vs
  Slab vs Tiled vs Rust GUIs) and the E2.1-E2.7 roadmap live in 0108. The
  model contract is headless-tested on both flavors.
- usagi_shapes wave 1 (docs/usagi_shapes.md): the fork's shape surface -
  the star already has a name. Eight fills (`rect_rot_fill`,
  `elli_rot_fill`, `taper_fill`, `star_fill`, `chord_fill`, `arrow`,
  `spline_ex`, `spline_fill`) built on the one-mesh winding-normalized
  core, plus the three effect kinds: Draw (`glow`, `ribbon`, `bolt`),
  Fire (`burst`, `shockwave`, `slash`, `popup` - the engine plays them
  out and removes them, cap 256, no Lua tick) and Follow (`trail` - the
  newest 32 points over a 0.35s window, dissolving when calls stop).
  Engine-owned time/randomness/memory; renders on top of the game's own
  drawing with the camera live. Demo: examples/usagi_shapes (smoke:
  USAGI_SHAPES_SMOKE=1).
- camera.view() (3.0): the visible world rect (x, y, w, h) at the
  current offset AND zoom - the culling pattern helper. The engine
  culls nothing for you by design (a draw outside the view is a cheap
  clipped batch entry); scenes with thousands of entities gate their
  own queue. Documented in meta/camera.lua v1.1 with the anti-flicker
  flush contract, analyzed in docs/0111-camera-view.md. The camera
  example demos it (key 5/BTN4) with a live drawn/skipped counter, and
  its smoke gained the jump row (the flicker regression: a camera jump
  renders at the new offset on the very next frame) and the culling row.
- Boot heap (3.0): the startup snapshot's lua-heap-after-init dropped
  1993 -> 1477 KB on the bunnymark baseline. evolved.lua now loads
  lazily (a proxy global that evals the real module on first field
  access and redirects itself - games that never touch the ECS never
  pay its ~650 KB eval), one full GC pass pins the boot-boundary
  baseline, and USAGI_HEAP_TRACE=1 prints the per-stage attribution
  (docs/0104 section 6b records the budget and the binding-surface
  trade-off).
- Camera zoom (3.0): `camera.set_zoom(z)` plus the `camera.zoom` mirror -
  the view scale rides the RT modelview as `S(zoom) * T(-offset)` (screen =
  (world - offset) * zoom; the zoom pivots at the camera position). zoom != 1
  trades the pixel grid for view coverage (tools, HD2D); pixel-perfect games
  stay at 1.0. The follow and bounds math speak the scaled view
  (GAME_W / zoom world pixels), and `world_to_screen` / `screen_to_world`
  round-trip through the zoom. Two engine fixes rode in with it: the frame's
  batch now flushes inside the draw-scope drop while the camera matrix is
  still live (rlgl uploads the modelview uniform at flush time - clearing
  first baked identity and the camera never reached the RT), and the
  translation sign is -offset (the device report called the +offset build
  "controls are reversed"). Headless: the composition matrix asserts the
  (60,60)@cam(40,0)z2 -> (40,120) mapping; on-GPU: the camera example's
  USAGI_CAMERA_SMOKE self-run (translation + zoom rows, both PASS).
- `usagi.write_json(path, t)` / `usagi.write_text(path, s)` — dev-only
  writes into the project's `data/` subtree (docs/0003 P2.14, the 0108 E2.2
  engine diff): the write-side counterpart of the data readers, sharing
  their path rules (`data/` prefix, `..`/backslash/absolute refusal, parent
  dirs created) and the save-table shape validator, so `read_json` reads
  back exactly what `write_json` wrote. Dev-only by construction, not by
  flag: writes ride the disk-backed vfs and every other backend (bundle,
  web, the loveify shim) refuses loudly, so shipped builds can never write
  into themselves. The level editor's SAVE uses it to write the game demo's
  `level_test.json` directly — edit, save, run, no console paste.
- The native level editor, completed (docs/0108, the Weltmeister port
  finished through the E2.2-E2.6 roadmap): undo/redo (a cursor ring of
  plain-data snapshots, one commit per stroke/place/delete/drag/layer op/
  resize, CTRL+Z / CTRL+Y), the direct save with graceful fallback, a layer
  picker (add/remove/reorder with the collision layer protected, per-layer
  editor-view visibility), integer zoom 1..4 (+/-/wheel, `img_sspr_ex`
  scaled cells), sheet navigation for multi-row tilesets, the entity
  inspector (`editor_lib.ENTITY_FIELDS` — jump/accelGround/value/w-h for
  the demo, settings = the fragments the spawn merges), map resize with
  entity clamping, SHIFT+drag rectangle fill, and a collision overlay that
  draws autotile-style connected outlines. The shim honors the inspector's
  per-entity size at spawn and the demo scores the coin's value fragment —
  the editor-to-game seam runs end to end. Headless model coverage on both
  flavors.
- `ig.Font` real bitmap metrics (docs/0106 P3, the font parity row): the
  shim loads Impact's actual font format - marker row 0, per-glyph widths
  from marker distances, height = image height - 1 - scanned via
  `gfx.get_img_px`, glyphs blitted via `gfx.img_sspr`, exact
  `widthOf`/`widthForLine` with LEFT/RIGHT/CENTER align. The demo ships
  `font_default.png` (95 ASCII glyphs baked from Silver, generator in
  `scripts/gen_ig_font.py`); the metrics scan is headless-tested. The
  "approximate font" gap in docs/0105 closes.
- `ig_shim` v2.0 - the ImpactJS compatibility shim re-homed on the
  engine-shipped ECS (docs/0105 + docs/0107): every `ig.Entity` instance is
  a facade over a real evolved entity - pos/vel/size/scalars live as
  fragments (proxy tables keep `self.pos.x` spelling), ig.Game iterates the
  world through one include query (facades from the chunk components), the
  check/collideWith contract runs over the ECS-derived roster, and
  mid-iteration spawn/remove defer to the step end. The demo's main.lua is
  unchanged line for line - the porting surface held. Headless sim
  coverage (facade/fragment round trips, integrator + trace, check/kill/
  sweep, deferred spawn) on both flavors.
- `gfx.palette_*` - whole-palette theme swaps (docs/0003 P2.13):
  `palette_define` registers a named theme (dense 1..n color array,
  0xRRGGBB integers or `#rgb`/`#rrggbb` strings), `palette_use` swaps the
  ACTIVE palette 1:1 by slot index - slots keep their meaning, every
  palette-resolved color (shapes, text tints, particles) re-points
  immediately, and the sprite sheet + named images RE-BAKE to the new
  palette (each pixel resolves to its slot and re-emits the new RGB there;
  chained switches stay exact; off-palette and transparent pixels pass
  through) so plain sprite draws follow the theme with no per-theme
  branches. `palette_reset` returns to the boot palette (pico8 /
  `palette.png`, pinned at boot and on its reload); `palette_active` /
  `palette_names` / `palette_colors` read the state back (the editor
  picker rows). Switches refuse inside `_draw` (catchable); the recolor
  cache clears per switch; F5 wipes the registry and re-bakes to base;
  engine UI stays engine-color-pinned. Example:
  `examples/sprites/palette_themes` (day/sunset/night/matrix cycle with a
  `USAGI_PALETTE_SMOKE` pixel probe).
- ImpactJS compatibility shim (docs/0105, the attempt lives in
  `examples/impactjs/`): Impact's game model — `ig.Class` (per-class
  extend/inject closures + self-binding `parent` callables + per-instance
  deep-copied defaults), `ig.Game`/`ig.Entity` (the integrator, tile
  trace, check/collideWith contract), `ig.CollisionMap`, `ig.BackgroundMap`,
  `ig.Animation(Sheet)`, `ig.Input` (Impact's dot-call syntax, direct-key
  bindings + the fixed-pad-action bridge), `ig.Timer`, `ig.Image`/`ig.Font`
  (approximate)/`ig.Sound`/`ig.Music`, Weltmeister-JSON level loading —
  all on the usagi surface (gfx/input/sfx/music/camera/usagi), no engine
  internals. Ships with a playable demo (walker + coins + tilemap from
  `data/level_test.json` + camera follow) whose sim is verified: level
  load, gravity + floor/platform resolution (standing, vel 0), and the
  spawn/remove contract pass under a real window. Module headers
  (`ig.module/...`) are accepted no-ops. The feature-parity plan and the
  porting-friction analysis live in docs/0106.
- `gfx.sprite_shader_*` — per-sprite shader scopes (docs/0003 P3.3): a
  session pool of named shaders (`shaders/<name>.fs` with the `_es`
  fallback, optional `.vs`; loads defer one frame like `target_new`) plus
  an emit-time scope — `sprite_shader_set` binds a loaded shader to
  everything drawn until `sprite_shader_set(nil)`, the engine's
  BeginShaderMode equivalent across the vb fast path, immediate draws,
  shapes, and text. The scope persists across frames (the DrawScope drop
  resets the GL binding so the engine overlays draw under the default
  program, the next scope entry re-binds — the camera pattern) and
  survives target switches (program state is context-global); F5 clears
  the scope while the pool keeps the shaders. The vb fast path binds the
  scope's program per flush (MVP set when the shader declares it) and
  restores the TRACKED state instead of blanket-default, so an active
  scope survives its own flushes; consecutive same-shader draws stay
  batched, the switch point is the only flush. Uniforms apply immediately
  in the 2-arg active form or the 3-arg by-name form (the same additive
  routing as `gfx.shader_uniform`); `sprite_shader_active()` reads back.
  Ships with meta stubs, a real shim port (setShader-scoped with the
  DrawScope entry/drop mirrors), `examples/gpu/sprite_shader/` (wave A/B
  scene + a constant-color `USAGI_SPRITE_SHADER_SMOKE` that verifies the
  quad through the custom program via `get_px`), android probe rows in
  the deferred-poll pattern, README "Sprite Shaders", and headless
  registry/api coverage on both flavors. Skip/risk: no live reload for
  the pool in v1.
- loveify shim sync to the landed v2.5.0 surface: the shim now covers every
  public name in `meta/*.lua` (audited; was 38 short). Real ports where Love
  can follow: `gfx.target_*` (Love canvases; `target_new` eager, the shim's
  own canvas stack, the engine's clip force-end rule, `target_px` per-call
  GPU->CPU readback) and `input.rumble`/`input.rumble_stop` (Joystick
  `:setVibration`, clamped, silent false without a pad). Documented
  approximations: `gfx.shader_chain` runs as its last pass (Love's setShader
  is single-pass) and `usagi.console_cmd` keeps the engine's validation
  registry (Love has no console UI). Accepted no-ops with a one-time
  `[SHIM]` note: the desktop-GL family (compute, SSBOs, the GPU batch
  draws, the particle pool, image/sheet binding) behind placeholder tokens
  that keep ported code running, with `gfx.gpu_caps().compute` staying
  false - the same probe-and-fallback signal the GL-3.3 stub targets use.
  Plus a regression test that compiles the shim through the engine's own
  Lua (load-only), so a broken chunk can no longer reach a loveified
  project.
- `gfx.shader_chain` — ordered multi-pass post (docs/0003 P3.2): up to 4
  named passes applied in order at blit time over ping-ponged intermediates
  at the game resolution (created lazily, reused across frames; the pool
  holds the unload-on-drop handles before RaylibHandle per the invariant).
  Mutual exclusivity with `gfx.shader_set` (last call wins; a chain request
  cancels a pending set and clears a live chain, and vice versa); `nil`
  returns to the single-shader semantics. Per-pass uniform routing via the
  additive 3-arg `gfx.shader_uniform(pass, name, value)` (falls back to the
  single shader when the first arg does not name a chain pass; unknown
  passes drop the uniform like unknown uniform names always have). Each
  pass resolves its `_es` variants independently; shake and the view
  transform compose with the FINAL blit unchanged. Live reload rebuilds the
  chain on any pass's source change, preserving per-pass cached uniforms.
  The manager's loader is refactored into load_active (shared by the single
  and chain paths; a missing pass skips instead of dropping the whole
  chain). Ships with the meta stubs (shader_chain + the shader_uniform
  overload doc), the shader example's chain scene (BTN3 toggles crt ->
  gameboy with per-pass uniforms), the README "Shader Chains" section, and
  headless state-machine coverage (`core/shader/tests.rs`: cap + empty
  validation, mutual exclusivity, chain_len only after apply, per-pass
  uniform drain). The 2-pass ordering + `_es` per pass are GL behavior
  (the example scene exercises them).
- `gfx.target_*` — named render targets (docs/0003 P3.1): `target_new(name,
  w, h, opts?)` queues a creation (max 8 concurrent, POINT default,
  `filter = "linear"` opt-in, re-creation replaces; the frame loop drains
  the queue with the live handle, the shader-manager discipline),
  `target_begin`/`target_end` switch the framebuffer with a flush
  round-trip (raylib's EndTextureMode always restores the DEFAULT
  framebuffer, so the return path is an explicit re-bind, not nesting — the
  stack is seeded at DrawScope entry and cleared on drop, so an unclosed
  target can never eat a frame), `target_draw` blits the target into the
  current scope at native size, `target_size` reads dimensions, and
  `target_px` reads a pixel back (per-call GPU-to-CPU copy; the TTL cache
  is the recorded follow-up). Locked decisions: targets speak their own
  pixels (the camera does not follow — BeginTextureMode resets the
  modelview; `target_end` re-applies the camera for the main RT), clip
  state force-ends on a switch (a scissor rect in the old RT's pixels must
  not survive), and begin-while-open is a catchable naming error. The
  registry is a session field with its owner handles declared before
  `RaylibHandle` (the drop-order invariant). Ships with meta stubs,
  `examples/gpu/render_target/` (minimap + portal pair, linear A/B, clip
  composition, USAGI_TARGET_SMOKE probe), the examples index row + justfile
  line, the README "Render Targets" section, and headless registry coverage
  (`core/targets/tests.rs`: validation, the cap naming itself, replace
  semantics, unknown-name misses).
- Console (Lua REPL) — the dev console (docs/0003 P2.4): Ctrl+~ toggles
  (`console_key` in config renames the key; Ctrl is fixed so a plain key
  never collides with game bindings; unknown names warn and fall back at
  boot). While open the game's `_update` is paused (the pause gate, hitstop
  semantics unchanged), `_draw` keeps running behind the buffer, and typed
  input is swallowed before it reaches Lua. Eval seam
  (`features::console::eval`, free-standing so headless tests drive the
  exact production path): expressions print their values (the line is
  retried with `return` prepended), statements log `ok`, errors land in the
  buffer - the console can never kill the session. `usagi.console_cmd(name,
  state_key)` stores STRING keys (reload-safe re-binding): `/heal 99`
  resolves `State["heal"]` at invocation time and calls it with the argument
  string; same name replaces in place; validation errors name the rule.
  `print` routes into the 200-line scrollback on dev builds (stdout keeps
  flowing). Line editor: printable keys + Backspace/Enter/Up/Down history,
  lowercase v1 (the input snapshot carries no shift state - documented).
  The `~` key now CYCLES the debug overlay: off -> FPS -> profiler -> off
  (the old boolean show_fps is replaced by the enum). Ships with the
  README "Console (Lua REPL)" section + the conf key list row, an android-
  independent headless suite (`core/api/tests/console.rs`, 11 tests:
  typing/backspace/submit incl. same-frame full-line semantics, history
  recall, buffer cap, expression/statement/command/error paths through the
  real VM, command validation + replacement, print routing dev/release
  split), and `examples/perf/console/`.
- Profiler overlay — the second stop on the `~` cycle (docs/0003 P2.9,
  dev builds): per-frame section times (update / draw / blit, stamped
  inline in the frame loop), the rolling 1s summary (avg / p50 / p99 / max
  / over-budget, read from diag::Sampler's flush - no second sampling
  path), the emit counters (draw primitives via the `with_draw` choke
  point, fast-path batches via the vb flush, GPU dispatches via the
  compute dispatch site - atomics drained once per frame), the Lua heap,
  and the fixed-step readouts when `fixed_update` is set (steps/frame +
  leftover accumulator fraction - the spiral-of-death diagnostic). Sampling
  follows the overlay (`Sampler::set_enabled`) - visible means sampled,
  without `USAGI_VERBOSE=1`; the env var stays sticky. GPU timing is
  explicitly out (GL timer queries would cost a sync per read - the
  recorded rejection). The overlay draws in game pixels inside the RT
  (captures see it; the dev capture policy is unchanged).
- `rng.*` — seeded PRNG streams separate from `math.random` (which stays
  untouched, engine FX included; the two never fight over one sequence).
  `rng.new(seed?)` returns a xoshiro128** stream: four 32-bit state words,
  scrambler `rotl(s * 5, 7) * 9`; one 32-bit seed expands through
  splitmix32 (near seeds give unrelated streams) and the all-zero stuck
  state is refused at seed and restore time. `r:next()` floats in [0, 1),
  `r:int(a, b)` inclusive integers, `r:pick(t)` (nil for empty) /
  `r:shuffle(t)` (in-place Fisher-Yates) on dense arrays, `r:state()` /
  `r:set_state(s)` for bit-identical replays (malformed state is a
  catchable error naming the rule). Same seed = same sequence across
  platforms and both Lua flavors. Pull-based, no tick registration;
  streams are plain data (four numeric fields, no closures) that sit in
  game state and survive live reload. Ships with `meta/rng.lua`, a
  loveify shim stub (a real port routes through LuaJIT's `bit` library —
  recorded follow-up), `examples/systems/rng/` (supersedes the loose
  `examples/systems/rng.lua`), an android probe row, and headless
  coverage (`core/api/tests/rng.rs`: seed reproducibility, state
  round-trip, int bounds + integrality, pick/shuffle multiset
  preservation, malformed-state errors, math.random isolation).
- `tile.*` — boolean-solidity tile grids for collision and line of sight.
  `tile.new(tile_w, tile_h, cols, rows)` builds the map;
  `tile.set_solid(m, tx, ty, solid?)` (default true) / `tile.set_row(m, ty,
  solids)` / `tile.from_grid(m, grid)` (one shape: flat row-major array,
  length cols*rows) fill it; `tile.is_solid(m, tx, ty)` reads tile coords
  with out-of-bounds = SOLID (walls at the edges by default — the
  documented anti-void default); `tile.solid_at(m, x, y)` converts world
  px through the half-open tile rule; `tile.query_rect(m, rect)` returns
  the dense deduped array of overlapped solid tiles (`{ tx, ty }`, OOB
  walls included); `tile.raycast(m, x0, y0, x1, y1)` is Amanatides & Woo
  DDA — first solid tile or nil, start-inside-solid returns immediately,
  exact corner crossings check both adjacent tiles (x-side first). No
  coupling to SPRITE_SIZE; renders nothing; pull-based (no tick
  registration). Per-tile cost/one-way tiles are recorded follow-ups.
  Maps are plain data (numbers + one flat boolean array) that sit in
  game state and survive live reload. Ships with `meta/tile.lua`, a
  loveify shim port (pure Lua, no engine dependency),
  `examples/systems/tile_collision/`, an android probe row, and headless
  coverage (`core/api/tests/tile.rs`: bounds solidity, from_grid/set_row
  shapes, solid_at conversions, query_rect across tile borders incl.
  edge overhang, raycast corner cases incl. diagonal crossing, shape
  errors).
- `nav.*` — A* pathfinding over a small cost grid, pull-based like spatial
  (no tick registration, no per-frame cost unless called).
  `nav.grid(cols, rows)` builds a 1-based tile grid at cost 1;
  `nav.set_cost(g, tx, ty, cost)` sets per-tile cost (finite > 0 or
  math.huge = blocked, out-of-bounds sets error);
  `nav.cost(g, tx, ty)` reads back (out of bounds = math.huge);
  `nav.path(g, from, to, opts?)` runs A* over a binary-heap open set —
  entering a tile costs 1 straight / sqrt(2) diagonal times the tile cost,
  octile heuristic (admissible for costs >= 1), 8-dir by default with the
  corner-cut guard (a diagonal needs BOTH orthogonal neighbors open;
  `opts.reject_diagonal_corners = false` lifts it; `opts.diagonal = false`
  for 4-dir), returns the dense array of `{ x, y }` tiles start -> goal
  inclusive or nil when unreachable (walled off / blocked / out-of-bounds
  endpoint; a self-path short-circuits to one tile). `opts.limit` (default
  2000) caps node expansions and exceeding it ERRORS naming the limit so a
  bad call cannot stall a frame. Static costs v1 (recorded decision:
  re-pathing per decision tick is affordable); path smoothing left to
  games; A* scratch lives on the grid (`g._scratch`), generation-stamped
  per call so repeated path calls reuse the same arrays. Ships with
  `meta/nav.lua`, a loveify shim stub, `examples/systems/nav/` (enemies
  pathing around obstacles + a cost-field debug view), an android probe
  row, and headless coverage (`core/api/tests/nav.rs`: provable optima on
  known grids (5x5 open = 5 tiles, walled = 7, 4-dir = 9), corner-cut
  guard both ways, unreachable/blocked/OOB -> nil, budget guard naming the
  limit, mud-cost routing, shape errors, scratch reset + reload survival).
- `physics.*` — arcade rigid-body stepping on the subsystem seam (self-
  registers after anim: timer -> tween -> anim -> physics), with the same
  scaled dt the game receives so slow-mo slows bodies and hitstop and the
  pause menu freeze them. `physics.new(opts?)` builds a plain-data world
  (`gravity`, `accumulator`, `fixed` = 1/60, `paused`, `broad` spatial
  grid; opts = `{ gravity_y = 300, cell = 64 }`); `physics.body(world,
  kind, shape, opts?)` registers rect (`{x, y, w, h}` top-left + size) or
  circle (`{x, y, r}` center) bodies with vx/vy, bounciness, friction,
  layer, static, mask (nil = all layers), and a module-stamped id;
  `physics.step(world, dt?)` accumulates dt and simulates in fixed slices
  — integrate gravity, refresh the broad phase, discover contacts
  (spatial query per dynamic body, `util.*_overlap` gates, minimum-
  translation push-out generalized from the mouse_physics solver), then
  up to 8 positional passes with best-effort rest; velocity response
  reflects the normal component times bounciness and scales the
  tangential by (1 - friction); two dynamic bodies split the push half/
  half (arcade rules, no mass). `physics.collisions(world, body)` reports
  this step's contacts (`{ other, nx, ny }`, cleared next step);
  `physics.destroy(world)` empties the spatial grid and removes the world
  from the tick (plain-array registry, not weak keys: determinism beats
  GC elegance — documented). When config.fixed_update is set the seam
  passes the fixed step and the accumulator is a pass-through (one
  accumulator, not two). Ships with `meta/physics.lua`, a loveify shim
  stub, `examples/systems/physics/` (platformer controller + bouncy
  bullet pool + pushable crates under fixed_update = 1/60), an android
  probe row, and headless coverage (`core/api/tests/physics.rs`: gravity
  landing with no tunneling, exact 0.8 restitution on one axis, layer
  masking both directions, static immobility, report shape + clearing,
  bit-exact fixed-step determinism across boots, accumulator pass-through
  exactness, destroy removing the world from the seam and grid).

- `audio.*` — bus levels between the game's call volume and the voices
  (docs/0003 P2.2): `final = call x master x bus`, two buses (`sfx`,
  `music`), everything clamped to 0..1. `audio.bus_volume(bus, v)` sets
  (audible immediately, cancels that bus's duck), `audio.bus(bus)` reads the
  ramped value, `audio.duck(bus, to, seconds)` ramps linearly then holds
  (restarts from the current level; zero-second ducks land instantly),
  `audio.mute`/`audio.unmute` persist and restore the pre-mute level (first
  memory wins on double mute), `audio.buses()` snapshots both. The sfx bus
  multiplies per play call; the music bus re-applies to the live stream so
  ramps are audible; ramps tick wall-clock like `effect.transition`. The
  libraries own a `bus` field pushed via `apply_bus` (Buses cell shared
  between the Lua closures and the frame-loop ramp tick), so
  `music.mutate` semantics are unchanged and the bus composes on top.
  Ships with `meta/audio.lua` + the meta/README row, a loveify shim stub
  (documented no-op per policy), `examples/audio/buses/` (live meters,
  ducks, mute memory, USAGI_AUDIO_SMOKE probe), an android probe row, the
  examples index row + justfile line, the README "Audio buses" section, and
  headless coverage (buses pure math in `assets/audio/buses/tests.rs`:
  clamps, exact ramp landing, instant ducks, per-bus duck cancellation,
  mute memory; the Lua surface in `core/api/tests/audio.rs`: set/read/
  clamp, mute persistence through the shared cell, tick-driven ramp into
  the library, validation errors).
- Boot splash — the animated "MADE WITH USAGI ENGINE" gate before the game's
  first frame (docs/0003 P2.12; default on, `splash = false` opts out). Pure
  state machine (`core/splash.rs`: hop + landing squash + text fade + shared
  fade-out, wall-clock timing like the transition, unit-tested phase math) +
  a frame-loop gate: while it plays the game does not run (no pause, no
  `_update`/`_draw`, no seam, no recorder, no readback; reload machinery
  keeps running so saves during the splash apply), any input skips to the
  fade via the new `InputState::any_pressed` edge signal (keys, actions,
  mouse, touch — virtual presses ride actions), the logo is the embedded
  default icon decoded lazily (zero cost when disabled, POINT filter,
  decode failure = text-only splash), and the draw lands on the RT in game
  pixels through the normal blit with fixed engine colors so custom
  palettes cannot warp it. Config-only surface: no new Lua API, no meta
  stub, no probe row. Ships with `examples/basics/splash.lua` (the
  music-after-the-gate pattern + the gate timing on screen), the examples
  index row + justfile line, the README splash section, and headless
  coverage (`core/splash/tests.rs`: boundary-exact alphas, parabola peak and
  landing windows, skip-to-fade semantics incl. no-op past the fade, huge-dt
  deactivation, negative-dt clamp).
- `camera.*` — world-to-screen view state, the Phase 2 flagship (docs/0003
  P2.1). One integer offset applied by the engine as a single modelview
  translation per frame (verified: rlgl bakes the modelview per-vertex at
  batch submission, so sprites, shapes, text, the gfx.buffer fast path, and
  the gpu custom draws all pick it up from one choke point with no per-site
  math; the integer contract keeps the pixel grid intact). Lua surface:
  `camera.set` (two-number or table form), `camera.push`/`pop` nested views
  with catchable underflow, `camera.follow(target, { deadzone, lerp,
  instant })` with a sub-pixel fractional view state (six 1/360 ticks land
  exactly where one 1/60 tick lands, so the feel is frame-rate independent
  under `fixed_update`), first-tick snap, `camera.bounds` view-rect clamping
  (worlds smaller than the view center), `camera.x`/`camera.y` mirrors, and
  `screen_to_world`/`world_to_screen` conversions. Live reload edits the
  follow feel (Lua-side state tables); F5 resets to the identity view.
  Ships with `meta/camera.lua`, a loveify shim stub (documented no-op per
  policy; a love.graphics.translate port is the recorded follow-up),
  `examples/systems/camera/` (follow modes, deadzone box, mouse picking,
  USAGI_CAMERA_SMOKE pixel probe), an android probe row, the examples index
  row + justfile line, and headless coverage (`core/api/tests/camera.rs`:
  set/push/pop/reset, integer floor, matrix layout against rlgl's
  column-major convention, mirror honesty, snap + deadzone hold + lerp
  sequences, dt-equivalence at 1/60 vs 6x1/360, bounds clamp + centering,
  round trips, seam registration order, both flavors).
- `timer.*` — callback scheduling in game time, shipped as the first
  engine-shipped Lua subsystem. `timer.after(sec, fn)` fires once after sec
  game-seconds; `timer.after_frames(n, fn)` counts engine ticks; `timer.every(sec,
  fn, opts?)` repeats with optional `{ count = n, immediate = true }`;
  `timer.cancel(id)` / `timer.clear()` / `timer.pause_all()` / `timer.resume_all()` /
  `timer.count()` manage the queue. Tickers run through the new internal
  subsystem seam (`__usagi_tick`) immediately before `_update` with the same
  scaled dt, so timers slow down under `effect.slow_mo` and freeze under
  hitstop and the pause menu like game code does; errors surface through the
  same overlay/log path as an `_update` error. Pending timers survive live
  reload (module identity); F5 resets them with the VM. Ships with
  `meta/timer.lua`, a loveify shim stub (documented no-op per policy),
  `examples/systems/timer/`, two android probe rows, and headless coverage
  (`core/api/tests/timer.rs`: fire frames, count-limited repeats, cancel/clear
  from callbacks, pause gating, chained zero-second deferral, reload
  survival, seam single-registration).
- `tween.*` — value animation on the same seam (ticks after timer, before
  _update). `tween.to(target, field, opts)` animates one or several numeric
  fields with `{ to, time, ease, on_done }`; eases are `util.ease` names
  resolved every tick (reload-safe, unknown names error once at call time);
  last-wins on overlapping fields (fully-stolen tweens remove themselves);
  `tween.stop(id)` / `tween.stop_all(target)` / `tween.count(target)`.
  Ships with `meta/tween.lua`, a loveify shim stub, `examples/systems/tween/`,
  an android probe row, and headless coverage (`core/api/tests/tween.rs`:
  landing exactness, mid-flight ease values, last-wins field takeover,
  on_done ordering, call-time ease validation, reload survival).
- `anim.*` — sprite-clip machines on the same seam (ticks after tween).
  `anim.new_machine(defs)` builds plain-table machines (dumpable, no
  closures) from `{ frames, fps, loop, on_complete }` clips;
  `anim.play(m, name, owner?)` restarts at frame 1 and stores the owner
  table `on_complete` string keys resolve against at fire time (missing
  keys error naming them); `anim.auto(m)` / `anim.halt(m)` register /
  unregister with the seam (weak registry, idempotent); `anim.update(m, dt)`
  advances manually; `anim.frame(m)` / `anim.done(m)` read state. Ships
  with `meta/anim.lua`, a loveify shim stub, `examples/sprites/anim/`
  (4-direction walker + one-shot explosion with a generated teach sheet),
  an android probe row, and headless coverage (`core/api/tests/anim.rs`:
  fps mapping, loop vs one-shot, on_complete key resolution, auto/manual
  side by side, weak registry, dumpability, reload survival).
- `spatial.*` — uniform-grid broad phase, pull-based (no tick registration,
  no per-frame cost unless called). `spatial.new(cell_w, cell_h)`,
  `insert`/`insert_circle` (any non-nil id; circles bucket by bounding
  square), `move` (O(cells touched), errors on unknown ids), `remove`
  (nil-safe), `query_rect`/`query_circle` returning a dense deduped
  candidate array (broad phase only - refine with util.*_overlap), `count`.
  Signed grid: negative coordinates hash consistently. Ships with
  `meta/spatial.lua`, a loveify shim PORT (pure Lua, no engine dependency),
  `examples/systems/spatial/`, an android probe row, and headless coverage
  (`core/api/tests/spatial.rs`: bookkeeping, cross-cell dedup, negative
  coords, candidate semantics, shape errors, a 10k-insert/1k-query budget
  test, reload survival).
- `gfx.clip_begin(x, y, w, h)` / `gfx.clip_end()` — scissor inside the game
  RT in game pixels; stack depth 1 (a nested begin is a catchable error
  naming the rule), rect clamped to the RT bounds, frame-end auto-close
  rides the DrawScope drop so a leaked scissor can never clip the blit.
  Pure GL state (BeginScissorMode) - works on every platform including
  GLES2/WebGL2, no caps interaction. Ships with meta/gfx.lua v1.1, a
  loveify shim port (love.graphics.setScissor), the systems/clip example
  (minimap panel, scrolling ticker, nesting-error demo, and a
  USAGI_CLIP_SMOKE pixel probe), an android probe row, and headless
  state tests.
- `input.rumble(strength, duration)` / `input.rumble_stop()` — gamepad
  vibration through the fork's SetGamepadVibration, deferred to the frame
  boundary like set_mouse_visible (the Lua closure has no &mut
  RaylibHandle). Enhancement-only deviation from the error-on-unsupported
  discipline (recorded in the stub + README): returns false on web,
  Android, macOS, without a gamepad, or with duration <= 0 - never raises.
  strength clamps to 0..1; concurrent calls take the max remaining
  duration with the latest strength. Ships with meta/input.lua v1.1, headless
  boolean-contract tests, and an android probe row (asserts graceful false
  on a vibration-less platform).
- `effect.transition(seconds, kind, color?, opts?)` — scene-transition
  cover drawn on the game RT after `_draw` (captures and the post shader see
  it; shake does not move it). Kinds: fade, wipe_left/right/up/down (cover
  enters from the named edge, out-phase continues the same motion), iris
  (closes to a circle at opts.iris, default screen center, drawn as a ring
  so no shader dependency). Timing: seconds is the per-phase duration, opts
  = { hold, iris }; the transition decays with REAL dt so slow-mo never
  stretches a switch. Poll `effect.transition_covered()` for the exact hold
  window and swap scenes underneath; `effect.transition_cancel()` /
  `effect.stop()` / F5 clear it; a new call replaces the in-flight one.
  Ships with meta/effect.lua v1.1, a shim implementation (full timing
  contract, every kind renders as a fade there - documented), the
  examples/games/transition/ teach example, an android probe row, and unit
  coverage (core/effect/tests.rs: phase math, exact covered window, wipe
  geometry, iris geometry + default center, replace/cancel/reset,
  real-time decay under slow-mo).
- Save slots — `usagi.save(t, slot?)` / `usagi.load(slot?)` write and read
  named slots beside the base save (`save-<slot>.json` on desktop,
  `usagi.save.<game_id>.<slot>` under localStorage on web); slot names
  validate against [a-z0-9_-]{1,32} (a bad slot is a catchable error
  naming the rule); `usagi.save_slots()` lists sorted slot names (desktop
  scans the save dir, web enumerates the key prefix through a new
  usagi_save_list JS bridge); `usagi.save_delete(slot?)` is nil-safe
  (nil deletes the base save). Slotless calls keep today's behavior
  bit-for-bit: same paths, same keys, same shape rules. The SaveInspector
  still inspects the base save (slot picker = recorded follow-up). Ships
  with a meta stub update (usagi.lua v1.6), a slot-aware loveify shim,
  `examples/systems/save_slots/`, two android probe rows, and slot
  contract tests (charset rule, file derivation).
- `draw.*` — per-frame draw queue with layers, z, and the top-down y-sort
  (Pure Lua on the immediate renderer; same-call batches still batch).
  `draw.layers(...)` declares order once; `draw.queue(entry)` takes
  descriptors (img/spr/rect_fill/circ_fill/text/custom) validated at the
  queue site; custom entries resolve `owner[key](entry)` at flush (keys,
  not closures; owner defaults to globals); `draw.flush()` sorts
  (layer, z, y, insertion) and consumes the queue; `draw.clear(layer?)` /
  `draw.count()`. Queue from _draw when fixed_update is set. Ships with
  `meta/draw.lua`, a loveify shim port, `examples/systems/draw_sort/`, an
  android probe row, and headless coverage (`core/api/tests/draw.rs`: the
  full sort matrix, custom resolution + missing-key error, queue
  validation, clear semantics, the outside-_draw guard).
- `preload.*` — frame-spread data loading for hitch-free loading screens.
  `preload.new(paths)` + `preload.step(loader, budget?)` (default 1
  path/call, no-op after done) + `preload.progress` + `preload.state`;
  results land in `loader.results` keyed by path (usagi.read_json /
  read_text semantics); read errors are captured into `loader.errors[path]`
  instead of throwing. Ships with `meta/preload.lua`, a loveify shim port,
  `examples/systems/preload/`, an android probe row, and headless coverage
  (`core/api/tests/preload.rs`: per-step budget, progress math, error
  capture, json-vs-text decoding, shape errors).
- `i18n.*` — locale string tables with a fallback chain (load order),
  dot paths, and {{var}} interpolation; missing keys render as `[key]`
  (visible, greppable, never blank). `i18n.load(locales)` reads data/ JSON
  via usagi.read_json; `i18n.locale(code?)`; `i18n.t(key, vars?)`;
  `i18n.locales()`. Locale files ride live reload (the load call re-runs
  on save). Ships with `meta/i18n.lua`, a loveify shim port,
  `examples/ui/i18n/` (evolving the localization example's pattern), an
  android probe row (against a shipped strings file), and headless
  coverage (`core/api/tests/i18n.rs`: fallback chain, interpolation,
  missing-key rendering, locale validation, reload refresh, load errors).
- `config.fixed_update` — opt-in fixed timestep (docs/0003 P2.11). Unset
  (default) the frame loop is today's variable-dt path bit for bit — games
  that already hand-roll their own fixed timestep inside `_update` are
  unaffected. Set to seconds per step (decimal or a `num/den` fraction,
  `fixed_update = 1/60`) in `usagi.conf` / frontmatter: `_update` runs N
  times per rendered frame with dt exactly the step, the engine subsystem
  seam (`__usagi_tick`) steps once per step instead of per frame (a 2 s
  `timer.after` is 120 steps at 1/60 regardless of frame rate), and `_draw`
  receives `(dt, alpha)` with alpha = the leftover-accumulator fraction
  (0..1) for `prev + (curr - prev) * alpha` interpolation — the one-arg
  call stays for games that opt out, and `function _draw()` keeps working
  either way. `MAX_STEPS = 5` caps the spiral of death: overrun drops the
  remainder and warns once per episode, naming the real frame dt. Slow-mo
  scales the accumulator input; hitstop and the pause/focus gates skip
  accumulation where they already skip `_update`; F5 resets the accumulator
  with the fresh run; `usagi.elapsed`, `effect.transition`, `input.rumble`,
  and audio stay wall-clock. Pure loop logic: no platform gates (all
  platforms yes). Config read once at startup, like every key. Ships with
  the `Usagi.Config` stub field + `_draw` alpha doc in `meta/usagi.lua`, a
  README fixed-timestep section, the deep loop contract in README_DEV's
  Configuration Reference, a fraction-aware coercion note in the loveify
  shim (the shim cannot honor it — Love owns the loop), an android probe
  row asserting the default one-arg `_draw` contract, the
  `examples/systems/fixed_step/` teach demo (step clock vs wall clock,
  steps/second, alpha-interpolated vs raw-position balls), and headless
  coverage (`session/tests.rs` FixedStepper: deterministic dt sequences,
  cross-frame accumulation, the MAX_STEPS cap + overrun latch, alpha
  fraction, reset; `core/config/tests.rs`: fraction/decimal parsing,
  invalid values, frontmatter, merge precedence).

- The editor's forms moved onto the E2.7 Slab backend (docs/0108, the
  roadmap's final milestone): Slab (MIT, pure Lua) vendored at
  `runtime/slab/` behind a `love` bridge pointed at `gfx`/`input`, the
  ENT palette, the LAYER list (visibility checkboxes + ADD/DEL/UP/DN +
  W/H map resizers), and the INSP inspector (NumbersOnly text inputs
  committing exact values through `editor_lib.field_set`, name-click
  reset, bool checkboxes, enum combos, delete/reset-all) as floating
  windows over the canvas; the brush strip stays hand-rolled. The editor
  stands its own input down while a panel has it (keys under
  `IsAnyInputFocused`, clicks/wheel under per-frame window rects).
  `examples/ui/slab_tour` is the bridge's living manual; two marked
  vendored diffs keep Slab flavor-parity clean (the Lua 5.5 for-loop
  assignment, the utf8 fallback on the luajit flavor).

- The Impact shim's public surface completed (docs/0106, the 3.0.0
  audit): `ig.global` (the host global table), `ig.System` as a real
  class `ig.main` constructs, the `ig.Loader` stub (loading belongs to
  the engine's `preload`), and Impact's draw-order hint — `pos.z`
  round trips on the per-entity facade proxy (no new ECS fragment) and
  `ig.Game.sortEntities` sorts the roster by z, flagged by non-zero-z
  spawns. Every Impact API entry is now ported or carries an explicit
  remove/simplify row in 0106.

Fixes:
- The editor and the Impact shim's `bind` passed bare `1`/`2`/`3` to
  `input.mouse_pressed/held/released` against the engine's 0-based
  constants (`MOUSE_LEFT` is 0): every editor "left click" was a
  right-click (INSP selection, ENT placement and MOVE grabbing silently
  never fired on desktop) and the shim's Impact `mouse1/mouse2/mouse3`
  bindings were shifted one button down. All sites now pass
  `input.MOUSE_LEFT/MOUSE_RIGHT/MOUSE_MIDDLE`. Found by driving the
  editor under Xvfb + XTEST — keys and motion worked, clicks never did.
- The editor's ENTER-save referenced `input.KEY_RETURN`, a constant that
  does not exist in the engine's key table (`KEY_ENTER` is the name), so
  the line errored every frame from the first boot of the editor
  example. Now `KEY_ENTER`. The editor's `usagi.conf` also sets
  `pause_menu = false`: the pause overlay owns ENTER on desktop and was
  eating both the save and the inspector's commit.
- The vendored Slab required `utf8` unconditionally — absent on the
  luajit flavor (Lua 5.1, and safe mode refuses C loads), so every Slab
  boot failed there while lua55 passed. The marked vendored diff reads
  `package.loaded['utf8']` (nil on luajit) and the single call site (a
  one-character cursor backstep) falls back to byte-wise movement,
  exact for the engine's ASCII bitmap font.
- The luajit flavor rejected every 2-arg `gfx.shader_uniform(name, value)` /
  `gfx.sprite_shader_uniform(name, value)` call at the validator ("bad
  argument #3 ... any expected, got nil"): the luajit wrap helper checked
  the argument count BEFORE skipping `any` tags, so the legal short form
  against the 3-arity `[any any any]` wrap died before the binding ran.
  lua55's generated chunk never validates an `any` position and passed —
  the flavors disagreed on exactly the shape every uniform call makes (the
  android probe's shader rows failed on device while cargo test stayed
  green, because the headless suite only covered the pure value parser).
  An `any` tag now skips everything for its position, including the
  short-arg check; typed positions keep the missing-index rejection from
  the other order. Locked three ways: the wrap-shape contract on both
  flavors (guards), the real wrapped post-chain registration (queue
  read-back), and the sprite-shader error identity.
- The android probe's `gfx.clip_begin/clip_end` row ran in the update
  phase and failed on both flavors ("gfx.* called outside _draw") once the
  draw-context guard landed: the state row (nesting refusal, no-op end)
  moved into the draw section — same contract, legal phase (probe v1.6).
- The dev session reload-stormed: notify-debouncer-mini collapses every
  raw inotify event — reads, opens and closes included — into one
  kind-less `Any` per path, so the engine's own access re-fired the lua
  reload forever: each reload reads main.lua, the read hits the watcher,
  the watcher reloads (~10/s on Linux; 324 reloads in one 25 s probe run,
  drowning any project that writes `data/` from `_init`). The lua/data
  reloads now gate on a manifest diff — the libraries' "notify is the
  gate, the manifest decides" discipline applied to the entry chunk: a
  ReloadSnapshot of every `.lua` under the project root plus the whole
  `data/` tree, captured after `_init` and refreshed per applied reload;
  a reload applies only when a watched mtime actually moved. Real edits
  diff on every platform; the probe run now completes with 0 reloads.

## v2.4.1 - December 19, 2026

Fixes:
- Live reload split every re-run module in two. The identity merge copied
  the fresh chunk's fields onto the old module table, but the fresh chunk's
  closures still closed over the fresh table it had built — so a module
  that fills its own fields at runtime (`M.refresh()`-style snapshots,
  chunk-local helpers assigning `World.TICK`) wrote an orphaned copy while
  every pre-save reference kept reading the old table. Fields populated
  after boot went nil permanently and every frame that touched them raised
  `attempt to perform arithmetic on a nil value` (seen live as the
  `[resolve] ... nil` spam in be-the-bullet after any save). The reload
  wrapper now rewires the re-run chunk's module-table closures onto the old
  identity before the merge: it walks the fresh return value, its
  metatable, and the upvalue graph of every reachable closure (that is
  where chunk-local helpers hide), and rebinds each upvalue pointing at the
  fresh table to the old one. One table per module name again — edits
  still merge, removed keys still vanish, and runtime fields re-derive
  through the module's own refresh/lazy-init path instead of sticking nil.
  `examples/live_reload_demo` grows a `live.lua` module that exercises
  this exact mechanic, and the demo tests drive it headlessly.

## v2.4.0 - December 19, 2026

Features:
- A live reload clears package.loaded and re-runs the entry chunk, so every
  module came back as a NEW table: objects created before the save
  (setmetatable(e, Enemy)) kept pointing at the old table and silently
  ignored edited methods until F5 threw the session away.

  Now clear_user_modules stashes each dropped module table in a Lua
  registry table, and the vfs searcher wraps the loader of any stashed
  module: the fresh chunk runs, its fields merge onto the OLD table
  (rawset/rawget only, both metatables stripped during the merge so
  __pairs/__newindex guards cannot interfere), keys missing from the new
  chunk are removed, nested tables are replaced wholesale, the old table
  adopts the new metatable, and require caches the old identity. The
  re-run graph, the surviving game state, and every pre-save object share
  one module table per name.

  Non-table modules (function/string returns) and table->non-table shape
  changes replace wholesale exactly as before. Preload-backed names are
  neither dropped nor stashed. Stash entries a reload never re-required
  stay put, so a lazy require much later still merges into the old
  identity. F5 rebuilds the VM, so nothing crosses a hard reset.

- The dev reload re-ran the entry chunk before it knew whether the saved
  files even parsed, so a half-typed save cleared package.loaded, re-ran
  half the graph, and left the game on a mix of old and new code until
  the next good save.

- Top-level usagi.menu_item calls re-run on every live-reload save, so
  the pause menu grew a duplicate row per save until the 3-item cap
  turned the reload itself into an error. Registering a label that
  already exists now replaces that entry's callback in place and keeps
  its position (the old registry key is dropped); replacement never
  grows the store, so the cap only gates NEW labels. New labels still
  append and still respect the cap.

Fixes:

- F5 hard reset no longer crashes the run. `reset_game` drops the old Lua
  VM and builds a new one, but the heap overshoot guard kept its compiled
  `collectgarbage('isrunning')` probe bound to the dropped VM; mlua
  function values hold weak references to their VM, so the next frame's
  guard tick panicked with `Lua instance is destroyed` (mlua
  `function.rs:119`) on every example, under both `usagi run` and
  `usagi dev`, on both flavors. `reset_game` now clears the probe via
  `HeapGuard::on_vm_reset` right after the VM swap; the next tick
  recompiles it against the new VM. The floor logic is untouched — the
  fresh VM's heap snaps it down on the first tick, as before. Regression
  from the v2.3.5 heap overshoot guard; covered by new tests in
  `core::lua::vm::guard_tests`.

## v2.3.5 - December 18, 2026

Performance:

- Heap overshoot guard in the session frame loop (`core/lua/vm.rs`
  `HeapGuard`). Every frame the engine now tracks the Lua heap's low-water
  mark and force-collects — at most once per 30 s at 60 Hz — when the heap
  sustains 6x above it (8 MB absolute floor; a deliberate
  `collectgarbage("stop")` opts the game out entirely). This is a safety
  net on top of pacing: pacing shapes the collector while it runs, but
  cannot stop the "heap doubled and never came back" shapes (a collector
  stalled between cycles while a burst allocates far past its threshold,
  float that climbed with the workload). The guard clamps every such shape
  within one interval and logs what it saw
  (`[usagi] gc-guard: lua heap ... forced full collect -> ...`), so the
  pathological runs report themselves. Measured on be-the-bullet
  (bullet-hell churn, 3-minute scripted play under both flavors): healthy
  peak/low-water stayed <= ~2x, so the guard never fires in normal play;
  the per-frame cost is one `used_memory()` read plus a branch. The
  decision math is unit-tested in `core::lua::vm::guard_tests`; see
  DEVELOPING.md "Heap overshoot guard".

Features:

- The stock GPU batch draw family (`gfx.gpu_pxs_draw` / `gpu_lines_draw` /
  `gpu_rects_fill_draw` / `gpu_circs_fill_draw` / `gpu_tris_fill_draw` /
  `gpu_sspr_draw`) accepts a `gfx.buffer` userdata in place of the SSBO.
  The engine copies the buffer's floats into an internally managed rotating
  staging SSBO and draws from it, so a game fills one buffer per prim kind
  through the existing `buffer_addr` FFI pointer (or `buf:put`/`buf:pack`)
  and never allocates or retains a per-draw-slot SSBO + float array pair.
  Same row layout, same palette-slot contract as the SSBO form; the SSBO
  form is unchanged and remains the right tool when a game manages GL
  storage itself. This is the engine-side enabler for draw batchers to hold
  O(kinds) memory instead of O(draw slots) — a batcher keeping one array +
  SSBO per draw slot retained ~37 MB of session-long LuaJIT heap on a
  bullet-hell wave-start frame; the staging form holds one fill buffer per
  kind instead.

## v2.3.2 - v2.3.4 - December 16, 2026

Performance:

- Garbage-collector pacing tuned per backend in `core/lua/vm.rs`, applied at
  boot for both flavors: lua55 pause 120 / stepmul 400 (was Lua 5.5's stock
  250/200), luajit pause 110 / stepmul 500 (was LuaJIT's stock 200/200).
  The stock pacing let the Lua heap float roughly 2x the live set and drift
  +10.6 MB over 2400 frames on a promotion-heavy workload (220 particle tables
  per frame with ~150-frame lifetimes); the tuned values measure flat
  (drift <= 0.5 MB, sawtooth <= 1.7 MB peak-to-trough) at CPU parity, and sit
  ahead of LOVE 2D 11.5's stock pacing on the same benchmark (+11.3 MB drift).
  Games keep full control at runtime: `collectgarbage("param", "pause", n)`
  and `collectgarbage("param", "stepmul", n)` on Lua 5.5,
  `collectgarbage("setpause", n)` / `collectgarbage("setstepmul", n)` on
  LuaJIT. See DEVELOPING.md "Garbage collector pacing".

## v2.3.1 - December 14, 2026

Fixes:

- gfx.gpu_lines_draw rasterized nothing. The fix draws the Lines family through the glad glDrawArraysInstanced
export with an explicit GL_LINES mode — same symbol-loading pattern the
compute probe already uses.

Performance:

- perf: lua55 single-crossing validator for the high-arity - Bindings with 8+ validated args now validate through ONE crossing.

Docs:

- GPU_IMPROVEMENTS.md: the maximal-compatibility plan.
- GPU_ADDITIONS.md: the 'what to add to push the GPU' verdicts
- WGPU_USAGI_ENGINE.md: WebGPU feasibility — verdict plan-only, raygpu and
wgpu evaluations, the hybrid-vs-port analysis, the phased plan (Phase 0
GL43 + P1, watch, spike, productize) and the triggers that start Phase 2.

Examples:

- examples/gpu_particles/petri: a Gray-Scott chemistry grid (320x180, 2 f32
per cell) simulated entirely on the GPU — STEPS reaction dispatches per
frame ping-pong two SSBOs (a Lua handle swap, never a copy, never a
readback), then a present dispatch imageStores the colour-mapped state
straight into the named image sprites/board.png through an image unit, and
gfx.img draws it.

Features:

Shader particle pool (`gfx.gpu_part_*`)

- A spawn-and-forget particle pool whose simulation runs in the VERTEX SHADER:
  desktop GL 3.3+ everywhere (Windows, Linux, and macOS — no compute needed),
  ONE instanced draw call for the whole pool, zero per-frame CPU or Lua work
  after spawn. Closed-form kinematics (velocity + acceleration + analytically
  solved linear drag), size / rotation / two-slot palette color mix / alpha
  lerped over life, four shapes (`square`, `disc`, `ring`, `spark` — the spark
  stretches along the current velocity). Painter's order is the game's: draw
  where the layering wants it.
- The GL 4.3 compute layer adds attractor force fields:
  `gfx.gpu_part_attractor(x, y, strength, radius)` (signed strength, radius 0
  = infinite, linear falloff) integrates per frame into a per-particle
  displacement SSBO the draw's vertex shader adds on top of the closed-form
  base. Up to 8 fields; the dispatch runs inside `gpu_part_draw` only when
  fields are active, barriers included.
- The surface: `gpu_part_init(cap)` (1..=100000; ring overwrite = evict
  oldest, over-cap batches error), `gpu_part_spawn(specs)` (one spec or an
  array; one crossing per BATCH), `gpu_part_count()`, `gpu_part_clear()`,
  `gpu_part_draw()`, `gpu_part_attractor(...)`, `gpu_part_attractor_clear()`,
  plus `gfx.gpu_caps().particles`. Android / web / `gles` degrade via
  catchable errors naming the backend — the same contract as the compute
  surface.
- The engine clock (`usagi.elapsed`) moved behind a shared `Rc<Cell<f64>>` so
  the pool stamps births and drive times from the ONE source of truth; no
  behavior change anywhere else.
- Example `examples/dandelion_gpu` (declarative defs + emitters over the new
  API, CPU fallback on stub targets) with a two-run headless smoke
  (`USAGI_GPUPART_SMOKE=1`, plus `USAGI_GPUPART_150=1` for the base GLSL 330
  draw shader). 6 parser unit tests. See README "GPU Particles",
  DEVELOPING.md "Verifying compute headlessly", `meta/gfx.lua`.

## v2.3.0 - December 10, 2026

Features:

| Lua draw | CPU twin | SSBO row (f32, in field order) |
| --- | --- | --- |
| `gfx.gpu_pxs_draw(ssbo, count)` | `gfx.pxs` | `x, y, slot, alpha` |
| `gfx.gpu_lines_draw(ssbo, count)` | `gfx.lines` | `x1, y1, x2, y2, slot, alpha` |
| `gfx.gpu_rects_fill_draw(ssbo, count)` | `gfx.rects_fill` | `x, y, w, h, slot, alpha` |
| `gfx.gpu_circs_fill_draw(ssbo, count)` | `gfx.circs_fill` | `x, y, r, slot, alpha` |
| `gfx.gpu_tris_fill_draw(ssbo, count)` | `gfx.tris_fill` | `x1, y1, x2, y2, x3, y3, slot, alpha` |
| `gfx.gpu_sspr_draw(ssbo, count, sx, sy, sw, sh, dw, dh, flip_x, flip_y, tint, alpha)` | `gfx.sspr_batch_buf` (rotation 0) | `x, y` per sprite |

Image binding:

`gfx.sheet_bind(unit, access?, format?)` / `gfx.image_bind(name, unit, ...)`
/ `gfx.image_unbind(unit)` wrap `rlBindImageTexture(id, index, format,
readonly)` — the rlgl GL43-only export, declared in gpu.rs's extern block and
cfg-gated like every other GL body (stub targets never reference it). Details:

- `access`: "read" (GL_READ_ONLY, default) or "read_write" (the write path).
- `format`: "auto" (the texture's recorded PixelFormat) or an uncompressed
  raylib format name (`r8g8b8a8`, `r32`, ...); compressed formats are
  rejected — they have no image-unit mapping. The shader's
  `layout(rgba8, binding = N) uniform image2D ...` qualifier must match.
- Units 0..=7 (the GL 4.3 minimum). Bindings persist until unbound (bind
  once, dispatch many), and a missing image NAME errors instead of leaving
  the unit stale — `gfx.img`'s silent no-op is draw semantics, not bind
  semantics.
- The GPU barrier widened to `SHADER_STORAGE | SHADER_IMAGE_ACCESS |
  TEXTURE_FETCH` bits and every dispatch now barriers AFTER the dispatch too,
  so compute image writes are visible to raylib's own draws (`gfx.spr` /
  `gfx.img`) without any Lua-side barrier.
See: `examples/gpu_particles`, `examples/dandelion.lua`

Fixes:

Touch slot renumbering dragged balls onto other active fingers
feat: 1-based input.MAX_TOUCHES = 8, release frame keeps last position
docs: README, LuaLS stubs, and touch example for the new API

## v2.2.6 - December 08, 2026

Fixes:

- The whole pre-js is now gated on `typeof importScripts !==
"function"` — the worker probe (the pre-js evaluates before the runtime
declares its environment vars, and `importScripts` exists only inside
classic worker scopes). Audio focus is main-thread DOM work; workers skip
it and boot cleanly. Main-thread behavior is unchanged.

**Fix**: `web/shell.html` now probes the actual capability — shared-memory
construction, then a throwaway blob worker that must **receive the memory as
a message value** (SABs cannot ride the transfer list:
`SharedArrayBuffer can not be in transfer list` — that detail matters; a
construction-only probe false-negatives on Chromium). On refusal the shell
holds the game on a "Needs SharedArrayBuffer" overlay naming the missing
headers instead of a dead page. Probe-unavailable environments (CSP blocks
blob workers) fail open exactly as before. The stale claims in
`.cargo/config.toml`, `core/assets/threading.rs`, `DEVELOPING.md` and
`README_DEV.md` are corrected.

## v2.2.4 - v2.2.5 - December 07, 2026

Features:

- **The draw-buffer family works on both backends.** `gfx.buffer`,
  `gfx.buffer_addr`, `gfx.sspr_batch_buf`, and `gfx.img_sspr_batch_buf` were
  registered only under the `luajit` feature because filling the engine's
  pinned `f32` buffer needed the FFI. One API shape, resolved in-engine: the
  fill mechanism is the per-backend internal and now lives entirely in
  `buffer.rs` v1.2 — LuaJIT keeps the FFI path verbatim, Lua 5.5 fills through
  two new buffer methods registered under both features: `buf:put(slot, x, y)`
  (one crossing per sprite, no table traffic) and `buf:pack(bytes)` (bulk fill
  from a `string.pack` blob, one crossing per frame). Validation matches the
  draw path everywhere; engine unit tests cover both fill paths byte for byte.
  The LuaLS stubs (`meta/gfx.lua`), the android probe (v1.4, buffer rows now
  run on every flavor plus a new `buf:put/buf:pack` row), and the LOVE2D shim
  (v2.9: put/pack on the FFI path plus a plain-Lua fallback branch) all track
  the new surface.

Performance:

- **The web build links no ASYNCIFY.** Nothing on the web path blocks: the
  frame loop is browser-driven, `window_should_close` is cfg'd out on
  emscripten (raylib's web backend implements it as `emscripten_sleep(12)`),
  and miniaudio's web backend runs the ScriptProcessorNode path, which never
  sleeps — the `emscripten_sleep(1)` busy-wait an older comment cited lives in
  miniaudio's AudioWorklet branch, which this build does not compile
  (`MA_ENABLE_AUDIO_WORKLETS` is undefined). Dropping the flag removes ~100 KB
  of instrumentation and a small per-call overhead. If an assumption ever
  changes, the wasm aborts loudly (`unreachable: blocking wait`).
- **Boot PNG decode runs on pthread workers on web.** The web build links
  `-sUSE_PTHREADS=1` + `PTHREAD_POOL_SIZE=navigator.hardwareConcurrency` +
  a 2GB `MAXIMUM_MEMORY` cap, and compiles every C object with `-pthread` (env
  `CFLAGS_*` for cc-rs deps; a `SOLA_WEB_PTHREADS=1` opt-in makes sola-raylib's
  build.rs append it to raylib's CMake flags). The named-image batch
  (`sprites/*.png`, the N-asset part of boot) decodes across the pre-spawned
  worker pool via `core/assets/threading.rs` and uploads on the main thread;
  the sheet, palette, and font are single assets and keep the sequential path.
  Decoded images cross the pool boundary inside `sprite/mod.rs`'s `DecodedImage`
  (a narrow `Send` carrier, re-owned on the main thread); sola-raylib also
  gains `unsafe impl Send for Image` with the full safety argument.
  Capability is detected at runtime (`emscripten_has_threading_support()`):
  without SharedArrayBuffer — old browsers, itch embeds without the frame
  opt-in, the itch desktop app — every spawn is skipped and decode runs inline
  in input order, the exact pre-pthreads path. `web/shell.html` prints one
  console.info line naming the missing header when the capability is absent.
  Hosting for workers: `Cross-Origin-Opener-Policy: same-origin` +
  `Cross-Origin-Embedder-Policy: require-corp` (itch: Embed options → Frame
  options → SharedArrayBuffer support). Lua, raylib's GL context and frame
  loop, OGG/Vorbis decode, and `usagi.save` / `usagi.load` stay on the main
  thread — documented in `README_DEV.md`.

Documentation:

- **`README.md`, `README_DEV.md`, `DEVELOPING.md`, `ANDROID.md` overhauled.**
  `README.md` is the user-facing surface: a table of contents, the fork-vs-
  official comparison, the opt-in API philosophy, and the full Lua API with
  sparse notes — the deep per-key config behavior and the deprecated
  `_config()` hook moved to a new Configuration Reference in `README_DEV.md`.
  `README_DEV.md` carries the technical specification (structure, layers,
  invariants, subsystem notes including the new Draw Buffers and Web sections)
  plus Plans for the Future (iOS export, wgpu renderer, the remaining web
  decode targets). `DEVELOPING.md` gains a table of contents, a Decode Workers
  section, and the corrected no-ASYNCIFY web story. `ANDROID.md` gains a table
  of contents. Maintenance rules applied throughout: state what is true, do
  not narrate changes; deletion is a move (every removed fact landed in its
  new home); one home per fact; no emoji.

## v2.2.3 - December 07, 2026

Fixes:

- **Android 14 LuaJIT SIGSEGV when a game touches the FFI draw-buffer family**
  (`examples/android` was the only repro: `usagi crash: signal 11 SIGSEGV`
  in `error.txt`, lua55 clean, Android 13 Go clean, Windows clean, every
  game that does not use `gfx.buffer*` clean). Three independent layers,
  because the crash reproduces only on-device and each layer closes one
  fault class outright:

  1. **The vendored LuaJIT fork moves from snapshot `707c12b` (2026-01-09)
     to upstream v2.1 head `b82d612f` (2026-11-28)** — ~58 upstream commits
     the engine was pinned behind, including the fix for the exact commit we
     were pinned at (`DUALNUM: Improve/fix edge cases of unary minus` was
     followed five weeks later by `DUALNUM: Fix recording of loops broken by
     previous change`), plus `ARM64: Fix BC_JFORI on empty FP range`,
     `x64/ARM64/MIPS64: Fix constant bit shift code generation`, `Fix
     G->jit_base relocation on stack resize`, and the FFI JIT fixes
     (`constructor index resolution`, `unsinking of constant-sized VLA/VLS
     allocation`, `sign-extend negative integers cast to 64 bit pointers`,
     `widening semantics for 64 bit arithmetic`). The device split matches
     DUALNUM exactly: x64 Windows ships with DUALNUM off, ARM64 Android
     with DUALNUM on — the one architecture where the pinned snapshot's
     known-broken loop recording is live. The fork's `__clear_cache` patch
     (v2.2.0) is re-applied on the new `lj_mcode.c`; its build script is
     unchanged. Performance work does not shift: the LuaJIT FFI buffer path
     still runs the same `lj_ffi` store recording.

  2. **`gfx.buffer_addr` (and `buf:addr()`) return a lightuserdata, not a
     number** (breaking change — the API is two releases old with no
     external users). A Lua number is a double: any pointer bit above 2^53
     silently truncates, MTE/TBI-tagged heap pointers lose their tag byte,
     and the value rides through LuaJIT's number-handling paths — exactly
     the code upstream spent 2026 patching. A lightuserdata lives in
     GC64's full 64-bit slot and `ffi.cast("float*", addr)` moves it
     verbatim, interpreter and JIT alike. The documented game pattern is
     unchanged: `local p = ffi.cast("float*", gfx.buffer_addr(buf))`.
  3. **Buffers are pinned for the session** — `gfx.buffer` anchors the
     userdata in the Lua registry, so a cached `float*` cannot dangle even
     if the game drops its last Lua reference mid-frame. Previously the
     contract ("address valid for the buffer's lifetime") relied on the
     game keeping the buffer referenced; now the engine enforces it.

  The probe (`examples/android` v1.3), the LuaLS stubs (`meta/gfx.lua`) and
  the LOVE2D shim (`usagi_shim.lua` v2.8, which returns the `float*` cdata
  itself instead of `tonumber(ffi.cast("intptr_t", ...))` — same fault
  class) all track the new return type.

Diagnostics:

- **`error.txt` native-fault lines now carry `pc=` and `fault=`** — the
  signal logger moved from `signal()` to `sigaction(SA_SIGINFO)` and reads
  the kernel's ucontext (aarch64 `pc`/`fault_address`, arm `arm_pc`/
  `fault_address`, x86_64 `gregs[REG_RIP]`/`gregs[REG_CR2]`), hand-formatted
  into the same async-signal-safe write. "usagi crash: signal 11 SIGSEGV"
  becomes, for example, `usagi crash: signal 11 SIGSEGV (segmentation
  fault) pc=0x7b2a1c3d40 fault=0x14` — fault=0x14 is an off-by-20 from nil,
  fault=0x7b... a wild pointer, and either way the next on-device report
  self-locates without a tombstone.

## v2.2.2 - December 07, 2026

Fixes:

- **The Windows `usagi.pdb` output-filename collision is now documented as
  accepted, not "fixed"** — the bin target and the lib target's cdylib both
  emit `usagi.pdb` on Windows and cargo notes it "may become a hard error in
  the future" (cargo#6313). Renaming the lib is not a warning fix:
  `libusagi.so` is a published contract — the android template ships
  `lib/<abi>/libusagi.so` under SHA-verified sidecars, the NativeActivity
  manifest points at `android.app.lib_name = "usagi"` (`src/cli/export.rs`),
  and the release-android workflow copies `libusagi-<triple>.so` by name.
  The decision, plus the exact rename checklist should cargo#6313 ever land,
  now lives in `Cargo.toml` above `[lib]`.

Examples:

- **`examples/android` probe v1.2** — covers the LuaJIT FFI draw-buffer
  family: `gfx.buffer` / `gfx.buffer_addr` (capacity in f32 slots, address
  stability asserted), `gfx.sspr_batch_buf` and `gfx.img_sspr_batch_buf`
  (a real `ffi.cast("float*", ...)` fill plus a draw, mirroring
  `examples/bunnymark`). On the lua55 flavor the four rows SKIP (the
  buffered API is registered only under the `luajit` feature), keeping the
  row list identical across flavors for side-by-side device screenshots.
- **`examples/loveify/usagi_shim.lua` v2.7** — implements the same FFI
  draw-buffer family for games running under LOVE2D: buffers are LuaJIT FFI
  float arrays with the engine's contract (2 slots per sprite, capacity
  fixed for the buffer's lifetime, over-capacity errors before any draw,
  `buf:addr()` / `buf:cap()` methods), and the `*_batch_buf` draws route
  through one reused `love.graphics.SpriteBatch` per texture — Love's
  closest equivalent of the engine's single-`glDrawArrays` batch. Games
  written against the buffer API now run under both runtimes unchanged, and
  LOVE-side throughput gets the batched path instead of per-sprite
  `love.graphics.draw` calls.

## v2.2.0 - December 05, 2026

Fixes:

- **LuaJIT-flavor builds no longer crash on launch on Android** — every
  luajit APK shipped so far (both flavors, both devices, desktop exports
  unaffected) died inside `dlopen` before a single line of engine code:
  LuaJIT's `lj_mcode.c` calls `__clear_cache()` to sync the instruction
  cache after the JIT writes machine code, bionic (Android's libc) does
  not export that symbol — the platform's implementation lives in
  compiler-rt, which every C-built engine auto-links through the clang
  driver but Rust cdylibs never see (rustc links with `-nodefaultlibs`
  and carries its own `compiler_builtins`) — so the symbol stayed
  unresolved past the static link and bionic's linker refused the `.so`
  with `cannot locate symbol '__clear_cache'`. That is also why the crash
  left no `error.txt` and no logcat breadcrumbs: the library never
  finished loading. The engine now ships a vendored `luajit-src` fork
  (`vendor/luajit-src/`, wired through `[patch.crates-io]`; same
  210.6.6+707c12b snapshot) whose `lj_mcode.c` implements the AArch64
  cache sync inline — the exact compiler-rt protocol (DC CVAU pass, DSB
  ISH, IC IVAU pass, DSB ISH, ISB, line strides from `CTR_EL0`) — and
  routes ARM32 through bionic's exported `cacheflush()`. Every non-
  Android target keeps the upstream call; lua55 builds never touch
  luajit-src's C and are unchanged.
- **The bionic symbol audit actually audits now** — both Android
  workflows' UND-symbol audit was green while broken: it ran at the
  workspace root while the build step works in `usagi/` (so the artifact
  it meant to audit did not exist where it looked), built stub-library
  names as `liblibc.so` (no such file in any NDK) for the
  `bionic-exports-this` list, and GitHub's default `bash -e` (no
  pipefail) masked every failing `readelf` inside the pipeline. Net
  effect: `und.txt` came out empty, `comm` against the equally empty
  provided list passed, and the crash class the audit exists for shipped
  through four rounds of green runs. The audit steps now run with
  `working-directory: usagi`, `set -euo pipefail`, an explicit
  `test -f` on the artifact and on every stub library, a non-empty
  provided-set check, and the audio/GL surfaces (`libOpenSLES`,
  `libaaudio`, `libjnigraphics`) added to the stub set.

Examples:

- **`examples/android` probe v1.1** — fixes the three failures the
  devices reported: `gfx.sspr_batch` / `gfx.img_sspr_batch` were called
  without the required trailing transform args (`flip_x, flip_y,
  rotation, tint, alpha` — the Rust side has no defaults, hence
  "bad argument #8/#9"; the working `examples/batching` calls them with
  the full shape), and `sfx.is_playing` is now a DEFERRED probe: a cold
  audio HAL answers false right after `sfx.play` (Android 13 Go did,
  while audible playback worked), so the check polls across frames in
  `_update`, passes on the first frame the voice is observed playing,
  and lands as a yellow WARN (not a FAIL) if a slow HAL never reports
  true within ~5s. The stop probes run first against voices they start
  themselves and the last play leaves a live voice for the poll; the
  probe framework gains the `warn` status (yellow) alongside
  pass/fail/skip.

## v2.1.2 - December 05, 2026

Fixes:

- **`usagi.load` / `usagi.save` no longer error on Android** — the Android
  runtime captured the app's private data path at boot but the persistence
  layer never read it: `save_dir` went straight to the `directories` crate,
  which has no Android backend and returns nothing there (no `$HOME`, no
  XDG vars in app processes). Every game that called `usagi.load` in
  `_init` died with `usagi.load: read: could not resolve data dir for this
  OS` (and examples like notetris then cascaded into a nil-global error in
  `_draw`). `save_dir` now keys off the captured NativeActivity data path
  (`<files>/<game_id>/`), which settings, keymap, and pad-map files share.
- **LuaJIT flavor builds use the longjmp error path on Android** — with the
  NDK's clang, LuaJIT's Makefile unwind probe always concludes the toolchain
  emits unwind tables and compiles LuaJIT with
  `-DLUAJIT_UNWIND_EXTERNAL`: every Lua error becomes a
  `_Unwind_RaiseException` walk with a `__thread` slot behind emulated TLS.
  The release-android workflow now builds the luajit flavor with
  `-DLUAJIT_NO_UNWIND` so errors take the classic setjmp/longjmp path (the
  configuration iOS ships and virtually every shipped Android LuaJIT game
  uses); the E3 audit step fails the build if the emutls machinery ever
  reappears in a shipped cdylib. The glibc CI tests and desktop builds are
  unaffected.
- **Boot breadcrumbs on Android** — `main`, `run_android`, and Lua VM
  creation now emit logcat lines (`boot: usagi <version> android, lua
  backend = …`, `boot: data path = …`, `boot: lua VM ready (…)`), so an
  `adb logcat -s usagi` brackets any launch failure to a stage: no first
  line means the cdylib never finished loading; a gap between lines locates
  the fault inside session/VM creation, where the signal logger's
  `<data>/error.txt` carries the fault class.

Examples:

- **`examples/android` is now a full API probe** — it touches every public
  API declared in `meta/*.lua` (usagi info/save/load/data files/menu items,
  every gfx primitive, batch, palette-swap, image, and shader call, the
  complete input surface including touch, audio playback, effects, and the
  whole util math kit) and reports PASS/FAIL per call on screen and through
  `print` (`adb logcat -s usagi`), pcall-wrapped so one broken API can't
  abort the suite. Results are rendered from top-level state, so an `_init`
  failure can no longer leave `_draw` with a nil `State` (the notetris
  failure mode).

## v2.0.3 - v2.1.1 - December 04, 2026

Features:

- **Android joins the default export** — plain `usagi export` now also makes
  the Android app. One command produces the desktop builds, the web build,
  the portable game file, and the installable `.apk` (it lands as
  `export/<game>-android.apk`). Nothing new to install: the prebuilt Android
  runtime is fetched like every other runtime package, and `--luajit`
  selects the LuaJIT flavor of it the same way. If the runtime package for
  your engine version hasn't been published yet, the export still succeeds —
  the Android app is skipped with a note and everything else is written.
  `usagi export --target android` still works when you want just the app,
  and `--android-keystore` now signs the app in both flavors of the command.
- **A player-facing Android guide** — `ANDROID.md` explains, in plain
  language, how to export a game to Android, install it on a phone, set the
  on-screen buttons and version number in `usagi.conf`, publish to Google
  Play, and what to do when something goes wrong.

Fixes:

- Fixed the Android release packages failing to build for the LuaJIT flavor
  (a missing 32-bit host compiler on the build machine), which is why
  `usagi export --target android --luajit` could previously report that the
  runtime package doesn't exist yet for a version that was already released.

## v2.0.0 - v2.0.2 - December 04, 2026

Features:

- **Android export** — `usagi export --target android` turns a game folder
  into a single installable `.apk` file, with no developer tools to install.
  The APK bundles the game and all of its assets, generates an app icon from
  the project's sprites (with a built-in fallback icon), and runs on Android
  9 and newer, including low-memory (Go edition) phones. `--template-path`
  and `--template-url` can point at a specific runtime package, and
  `--luajit` picks the LuaJIT runtime the same way the web and host exports
  do.
- **App identity and screen orientation** — `usagi.conf` can now set the
  store version number and label (`android_version_code`,
  `android_version_name`) and lock the screen orientation
  (`screen_orientation = portrait` / `landscape` / `sensor`) so phones don't
  flip mid-game.
- **Bring your own signing** — exported APKs install out of the box; for a
  Play Store release, hand the exporter your own signing key with
  `usagi export --target android --android-keystore <pem>`.
- **Touch controls are now picky about where they appear** — the old
  all-or-nothing `show_touch_controls = true/false` became a selection. A
  game can now ship the built-in on-screen buttons in exactly the places
  that need them: `never`, `always`, platform names (`android`, `web`,
  `desktop`), `mobile` (= android + web), or a comma-separated mix like
  `"web,android"`. The new `detect` mode starts with no buttons and shows
  them the first time a real touch lands — a phone shows controls once
  touched, a keyboard-and-mouse machine never does. The old `true`/`false`
  values keep working.
- **Frame cap on native targets** — `max_fps` in `usagi.conf` now also caps
  the frame rate on desktop and Android builds (web keeps browser pacing).

Fixes:

- Fixed the Android app dying at launch ("has stopped", with nothing in any
  log) when the engine was built against a runtime older than the window
  chrome feature: the immersive full-screen call now falls back to a logged
  warning instead of breaking the whole app.
- Fixed exports failing mid-pack with `failed to fill whole buffer` when the
  build machine only has a very new Android SDK: the exporter now checks
  whether it can read each SDK platform's compatibility table and skips the
  unreadable ones (API 35/36 today) instead of picking the newest blindly.

## v1.6.1-zeafy - December 03, 2026

Fixes:

- Fixed `touch_START` overlay control button not working.

## v1.6.0-zeafy - December 03, 2026

Architecture:

- **Performance improvements**: file hot-reload now uses OS file watchers instead of mtime polling; gamepad family probes run every 30 frames; palette-swap recoloring resolves slot lookups faster; `gfx.get_px`'s GPU readback stops after 10s of inactivity; the paused frame no longer clones the menu-item label snapshot twice.
- **Dependency-direction guardrails**: `just ok` now fails on a layer violation (`core/` importing from `features/`, `session/`, or `cli/`; or `features/` importing from `session/`). The rule from the three-layer refactor is now enforced, not just documented.
- **Split LSP stubs**: `meta/usagi.lua` split into per-domain files (`meta/gfx.lua`, `meta/input.lua`, `meta/sfx.lua`, `meta/music.lua`, `meta/effect.lua`, `meta/util.lua`, `meta/usagi.lua`). LuaLS resolves the whole `meta/` directory as one library root, so autocomplete is unchanged. Adding a new API to a single domain is now a single-file edit.
- **Section markers in the Love shim**: `examples/loveify/usagi_shim.lua` gained a table of contents and section markers for navigation.

Features:

Sprite and primitive batching — every geometric and text draw gained a batch variant, so N draws is one engine call instead of N:

- `gfx.sspr_batch` / `gfx.img_sspr_batch` — many positions with a shared source rect and transform.
- `gfx.rects_fill` / `gfx.rects` / `gfx.rects_ex`
- `gfx.circs_fill` / `gfx.circs` / `gfx.circs_ex`
- `gfx.tris_fill` / `gfx.tris`
- `gfx.lines` / `gfx.lines_ex`
- `gfx.pxs`
- `gfx.texts`

Each entry is a flat tuple (`{x, y, w, h, color, alpha?}` for rects, `{x1, y1, x2, y2, x3, y3, color, alpha?}` for tris). Missing sheet or image is a silent no-op, matching the singular variants. 
Examples: `examples/batching`

Touch input:

- **Raw touch API** — `input.touch(i)` returns game-space coords, `input.touch_count()` returns the active count, `input.touch_held/pressed/released(i)` give per-frame edges. `input.MAX_TOUCHES = 10`. Always live, independent of the overlay.
- **Virtual touch overlay** — draws on-screen buttons over the frame and hit-tests them into the abstract action pipeline. Config:
  - `show_touch_controls = false` (default; set to `true` to enable).
  - `touch_buttons = BTN1, BTN2, LEFT, RIGHT, UP, DOWN, START` (comma-separated action names; each button draws from `sprites/touch_<ACTION>.png`). Missing sprites warn and skip.
  Works on web and native touchscreens; the overlay sits above the pause chrome, so tap-to-navigate works inside the pause menu too. Games wanting a custom touch UI set `show_touch_controls = false` and use the raw API only.
- **`input.START` as a first-class action** — action 11, binds Escape on keyboard and the gamepad Start button by default. Pause toggle now runs through this action, so Configure Keys can rebind it. P is no longer a pause default (was previously hardcoded). Backspace keeps its hardcoded back-out gesture. 
Examples: `examples/touch`


## v1.5.1-zeafy - v1.5.6 - December 01, 2026

Rookie mistake fixes:

- Fixed some refactor drifts for ci to build properly.
- Fixed ci checks.
- Fixed clippy checks.

## v1.5.0-zeafy - December 01, 2026

Architecture:

- **Major Structural Refactor**: the engine is reorganized into a three-layer
  split (`core/`, `features/`, `cli/`) with `session/` as the sole orchestrator.
  Improves maintainability, scalability, and comprehension without changing
  runtime behavior.
- Baseline version for the zeafy fork.

Features:

Palette-swapped draws — a `*_swapped` variant for every sprite/image draw, taking a trailing `swaps` table `{[from_slot]=to_slot}`. Backed by a bounded recolor texture cache (LRU + TTL), so repeated swapped draws of the same source + swaps reuse one GPU texture:
- `gfx.spr_swapped(index, x, y, swaps, alpha?)`
- `gfx.spr_swapped_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha, swaps)`
- `gfx.sspr_swapped(sx, sy, sw, sh, dx, dy, swaps, alpha?)`
- `gfx.sspr_swapped_ex(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha, swaps)`
- `gfx.img_swapped(name, x, y, swaps, alpha?)`
- `gfx.img_swapped_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha, swaps)`
- `gfx.img_sspr_swapped(name, sx, sy, sw, sh, dx, dy, swaps, alpha?)`
- `gfx.img_sspr_swapped_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha, swaps)`. 
Examples: `examples/swapped_and_buttons`

Expansion and rebind of BTN inputs (PS1-based):
- BTN1:  Z, J; gamepad south face (Xbox A, PS Cross, Switch B)
- BTN2:  X, K; gamepad east face  (Xbox B, PS Circle, Switch A)
- BTN3:  C, L; gamepad north face (Xbox Y, PS Triangle, Switch X)
- BTN4:  V, U; gamepad west face  (Xbox X, PS Square, Switch Y)
- BTN5:  Q, I; left shoulder  (Xbox LB, PS L1, Switch L)
- BTN6:  E, O; right shoulder (Xbox RB, PS R1, Switch R)
Examples: `examples/swapped_and_buttons`

LuaJIT backend selection (`--luajit`):

- The Lua backend (Lua 5.5 vs LuaJIT) is chosen at engine **build** time via the `luajit` Cargo feature; `--luajit` selects or asserts it at the CLI.
- `usagi run --luajit` / `usagi dev --luajit` — asserts the binary was built with LuaJIT; errors with an actionable message if it was built with Lua 5.5.
- `usagi export --luajit` — exports against the LuaJIT runtime template (a distinct
  `-luajit` release artifact and cache key) instead of Lua 5.5. Ignored for
  `--target web` (the wasm runtime ships one backend) and when an explicit
  `--template-path` / `--template-url` is supplied.
- `usagi update` — preserves the running backend, so updating a LuaJIT install fetches the LuaJIT archive rather than silently swapping interpreters.
- Host-fuse exports (`--target host`, or the host slice of `--target all`) only fuse the running binary when its backend matches the request; a mismatch is refused rather than mislabeled.

Versioning:

- Cargo manifest carries bare semver (`1.5.0`); the fork suffix is applied only to the display version (`usagi v1.5.0-zeafy`, `--version`, init/refresh stamps). Keeps `usagi update` and release artifact filenames working.

CI:

- Added a dedicated LuaJIT job (clippy, tests, release build, and a luajit+gles build) so the alternate backend is exercised on every push.

## v1.4.3-zeafy - November 28, 2026

Fixes:

- Web builds no longer stall for 12ms every frame inside raylib's
  `WindowShouldClose` (which the emscripten backend implements as
  `emscripten_sleep(12)`), restoring frame-time headroom and cutting input
  latency on the web target.

## v1.4.0-zeafy - November 6, 2026

Features:

Multiple Sprite Sheet support (follows the gfx.spr_* signature closely):
- `gfx.img(name, x, y, alpha)`
- `gfx.img_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha)`
- `gfx.img_sspr(name, sx, sy, sw, sh, dx, dy, alpha)`
- `gfx.img_sspr_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)`
- `gfx.img_size(name)`
- `gfx.has_img(name)`
Examples: `examples/multiple_sprites`

Features:

- Exported web `index.html`'s `<title>` is now set to the game's name; see
  [#123](https://codeberg.org/brettchalupa/usagi/issues/123)
- `--fullscreen` flag for `usagi dev`, `usagi run`, and exported binary to force
  fullscreen, regardless of player setting; useful for launchers; see
  [#116](https://codeberg.org/brettchalupa/usagi/issues/116)

Fixes:

- `sfx` function calls no longer crash in `_init`, see
  [#137](https://codeberg.org/brettchalupa/usagi/issues/137)

## v1.3.3 - September 22, 2026

Features:

- `gfx.text_ex` now supports an optional `spacing` parameter as the final
  argument for text spacing; see
  [#124](https://codeberg.org/brettchalupa/usagi/pulls/124)

Fixes:

- Gamepads no longer cause web builds to crash; see upstream
  [sola-raylib #74](https://github.com/brettchalupa/sola-raylib/pull/74)
- Lua meta for LSP now has `text` param for `gfx.text` as `any` since it now
  supports that; see [#125](https://codeberg.org/brettchalupa/usagi/pulls/125)

## v1.3.2 - September 14, 2026

Fixes:

- GIF recording now works in DEV mode; it accidentally got disabled for all in
  the v1.3.1 release; see
  [#117](https://codeberg.org/brettchalupa/usagi/issues/117)

## v1.3.1 - August 27, 2026

Features:

- New `util.ease.*` functions by curbs; see
  [PR #104](https://codeberg.org/brettchalupa/usagi/pulls/104);
  [view the docs](https://usagiengine.com/#util)
- Setting `gif_length` config value to `0` disables the GIF recorder, removing
  the small bit overhead associated; useful if you are developing or testing on
  older hardware; see [#69](https://codeberg.org/brettchalupa/usagi/issues/69)
- GIF recorder only runs in dev mode with `usagi dev`; exported games and
  `usagi run` do not not run the recorder so that the overhead of running it is
  not passed onto players, especially those on less powerful hardware; players
  who want to record their gameplay have their own means and the GIF recorder in
  Usagi is meant as an easy way for devs to share their game progress. It's also
  imperfect since effects like screenshake don't come through. So it's now dev
  mode-only. See [#69](https://codeberg.org/brettchalupa/usagi/issues/69)

Fixes:

- Exported games properly include `usagi.conf`, applying configuration values as
  expected; thanks to curbs for the fix; see
  [#115](https://codeberg.org/brettchalupa/usagi/pulls/115)
- Save Inspector tool properly reads game_id from `usagi.conf`; see
  [#108](https://codeberg.org/brettchalupa/usagi/issues/108)

## v1.3.0 - August 14, 2026

Features:

- Configure games with a `usagi.conf` file or `-- key = value` frontmatter
  comments at the top of `main.lua`, instead of a `_config()` function.
  Frontmatter wins over `usagi.conf`, which wins over the now-deprecated
  `_config()`. `usagi init` creates a `usagi.conf`. See
  [#55](https://codeberg.org/brettchalupa/usagi/issues/55)
- Config option for `gif_length` (seconds) to support recording longer (or
  shorter) gifs. Thanks to AchieGameDev. See
  [#98](https://codeberg.org/brettchalupa/usagi/pulls/98)
- Game rotation setting in 90deg increments via the Pause menu's Settings; see
  [#79](https://codeberg.org/brettchalupa/usagi/issues/79)
- Warn when requiring files with different casing on the disk, as it can lead to
  issues on different file-systems; see
  [#81](https://codeberg.org/brettchalupa/usagi/issues/81)
- The first arg for `gfx.text` and `gfx.text_ex` no longer need to be strings,
  so `gfx.text(10, 4, 4, gfx.COLOR_BLACK)` renders 10 rather than erroring,
  making for a more convenient API; if it fails to convert, it defaults to empty
  string; see [#99](https://codeberg.org/brettchalupa/usagi/issues/99)

Fixes:

- Nudge window size a little when launching so it's not too tiny when close to
  an integer scale; see [#82](https://codeberg.org/brettchalupa/usagi/issues/82)
- Upstream fixes from sola-raylib relating to gamepad mappings and incorrect
  gamepad device identification; see
  [#3](https://codeberg.org/brettchalupa/usagi/issues/3) &
  [#4](https://codeberg.org/brettchalupa/usagi/issues/4)
- Optimize sound effect memory usage (~4x less RAM usage); see
  [#95](https://codeberg.org/brettchalupa/usagi/issues/95)

## v1.2.0 - July 2, 2026

Features:

- macOS builds are now a universal binary (Apple Silicon + Intel), so the engine
  and exported games run on both without a separate download. Published as
  `usagi-<ver>-macos.tar.gz` (with a `macos-aarch64` alias so `usagi update`
  from older arm-Mac builds keeps working). See
  [#9](https://codeberg.org/brettchalupa/usagi/issues/9)
- `sfx.stop(name)` stops every playing voice of a sound effect, `sfx.stop_all()`
  stops all of them, and `sfx.is_playing(name)` reports whether any voice of a
  sound is playing. See the `sound` example. See
  [#31](https://codeberg.org/brettchalupa/usagi/issues/31)
- The pause menu's top view now shows a confirm/back input hint labeled for
  whatever the player last used (keyboard keys or gamepad buttons). Hidden on
  games shorter than the default 320x180 resolution, where space is tight; see
  [#49](https://codeberg.org/brettchalupa/usagi/issues/49)
- Running the `usagi` binary with no arguments (double-clicking it or launching
  a `.desktop` file) now opens a launcher window; drop a `main.lua` or project
  folder onto it to start `usagi dev` on that path; see
  [#24](https://codeberg.org/brettchalupa/usagi/issues/24)
- `input.mouse_over()` returns true when the cursor is over the drawn game area,
  false when it's outside the window or over the letterbox bars; see
  [#41](https://codeberg.org/brettchalupa/usagi/issues/41)
- Every `gfx` drawing call now takes an optional trailing `alpha` (opacity in
  `0..1`); omit it for opaque. Covers the shape primitives (`rect`, `rect_fill`,
  `rect_ex`, `circ`, `circ_fill`, `circ_ex`, `line`, `line_ex`, `tri`,
  `tri_fill`, `px`) plus `text`, `spr`, and `sspr`. See the `shapes` example.
  See [#53](https://codeberg.org/brettchalupa/usagi/issues/53)
- `usagi init` now creates empty `sfx/`, `music/`, and `data/` dirs so new
  projects show where sound and save files go; see
  [#32](https://codeberg.org/brettchalupa/usagi/issues/32)
- `usagi.IS_RELEASE`, the inverse of `usagi.IS_DEV`, for gating release-only
  code more readably; see
  [#37](https://codeberg.org/brettchalupa/usagi/issues/37)
- Backspace acts as a cancel button in the Pause menu; see
  [#48](https://codeberg.org/brettchalupa/usagi/issues/48)
- `_config` now has `initial_fullscreen` to launch the game fullscreen by
  default, until a player toggles fullscreen and their choice is saved; see
  [#34](https://codeberg.org/brettchalupa/usagi/issues/34)
- Reworked window scaling so pixel art stays crisp on high-DPI and
  fractional-scaling displays instead of tearing or squashing pixels. Usagi now
  turns off the OS high-DPI mode and scales the game in real pixels, which is
  what makes integer scaling land on whole pixels; before, the OS scaled our
  already integer-scaled frame again by a fractional factor, so the pixels came
  out uneven. The starting window size is now picked relative to the display
  (the largest integer scale that fills about two-thirds of it) rather than a
  fixed 2x, so low-res games no longer open in a tiny window, and a game bigger
  than the display opens maximized rather than hanging. Usagi also logs a
  one-line display summary on boot to make future scaling reports easier to
  debug. See [#62](https://codeberg.org/brettchalupa/usagi/issues/62),
  [#47](https://codeberg.org/brettchalupa/usagi/issues/47),
  [#34](https://codeberg.org/brettchalupa/usagi/issues/34), and
  [#36](https://codeberg.org/brettchalupa/usagi/issues/36)

Fixes:

- Warn at load when `sprites.png` exceeds a safe texture dimension (8192px per
  axis). Oversized sheets get clamped by the GPU and render sprites past the
  limit as black squares; the warning explains the cause and the grid-layout
  fix; see [#22](https://codeberg.org/brettchalupa/usagi/issues/22)
- `usagi loveify` now refuses when the destination is inside the source project
  instead of recursing until it errors; see
  [#14](https://codeberg.org/brettchalupa/usagi/issues/14)
- Reseting/clearing save data on web now works; see
  [#61](https://codeberg.org/brettchalupa/usagi/issues/61)
- Pause menu rectangle outlines properly render top-right corner on some GPUs
  with fractional scaling; see
  [#60](https://codeberg.org/brettchalupa/usagi/issues/60)
- Alpha values now properly render; see
  [#51](https://codeberg.org/brettchalupa/usagi/issues/51)
- Don't register gamepad input when window is not focused; see
  [#28](https://codeberg.org/brettchalupa/usagi/issues/28)
- Tear down the entire Lua VM on game reset (a.k.a. hard reload) so there aren't
  lingering variables/changes; this better matches dev expectations; see
  [#44](https://codeberg.org/brettchalupa/usagi/issues/44)
- Close pause menu when resetting with hotkey (e.g., Ctrl+R); see
  [#65](https://codeberg.org/brettchalupa/usagi/issues/65)
- Set 0.1s max on `dt` so that there aren't weird gaps when resuming a game
  after OS pause (browser tab not focused, computer wakes from sleep, etc.); see
  [#63](https://codeberg.org/brettchalupa/usagi/issues/63)
- Pause audio in web builds when tab isn't visible, fixing choppy playback in
  that scenario; see [#63](https://codeberg.org/brettchalupa/usagi/issues/63)
- Don't crash when attempting to reading a file that doesn't exist; see
  [#30](https://codeberg.org/brettchalupa/usagi/issues/30)
- The GIF recorder does not run for games higher res than 720 as it degrades
  performance majorly; an info message is logged
- Linux ARM (Raspberry Pi) builds now use OpenGL ES 2.0 so they boot on Pi
  driver stacks that only expose GLES; desktop GL 3.3 could fail there with
  `GLXBadFBConfig`. Linux ARM builds now use `_es.fs` (GLSL 100) shader
  variants, same as web; see
  [#38](https://codeberg.org/brettchalupa/usagi/issues/38)

## v1.1.1 - June 10, 2026

Features:

- `usagi font bake` gained five new script blocks, all included in
  `--scripts all`: `box-drawing` (alias: `box`) for Box Drawing (U+2500–U+257F)
  and Block Elements (U+2580–U+259F); `arrows` for U+2190–U+21FF; `math` (alias:
  `math-ops`) for U+2200–U+22FF; `geometric` (alias: `shapes`) for
  U+25A0–U+25FF; and `symbols` (alias: `misc-symbols`) for U+2600–U+26FF. Box
  drawing was the motivating gap. Fonts that lack these glyphs are unaffected;
  the cmap filter drops the codepoints they don't cover. To keep an atlas small,
  subtract the blocks you don't need, e.g. `--scripts all,-symbols,-math`. See
  https://codeberg.org/brettchalupa/usagi/issues/16
- Added support for the `?verbose=1` query param to web builds to get diagnostic
  logging to the console for debugging web build performance.

Fixes:

- Added `gfx.COLOR_TRUE_WHITE` to meta Lua stubs/comments as the wrong white was
  being used.
- Improved web performance by only copying screen pixels from GPU to CPU for
  games that call `gfx.get_px`, that way all games don't have to pay that cost.
  This operation is seemingly slow on web. Showing about a 10% improvement in
  performance from testing. See
  https://codeberg.org/brettchalupa/usagi/issues/19

## v1.1.0 - June 4, 2026

Features:

- New `usagi loveify <src> <dst>` subcommand: one-time port of an Usagi project
  to a Love2D 11.5 project. Walks the source tree, rewrites compound-assignment
  operators (`x += 1` → `x = x + (1)`) for LuaJIT compat, copies all assets
  verbatim, and drops in the Love shim runtime (`usagi_shim.lua` + `conf.lua`)
  plus the bundled monogram font when the source has no custom `font.png`.
  Refuses to overwrite an existing destination. Intended as a graduation path
  when a project needs iOS / Android, more action buttons, more robust APIs, or
  other Love-only features. See the new "Graduating to Love2D" section in
  README.md for the workflow and what's intentionally not carried over (pause
  menu, input remapping, shader hooks, hot reload, FPS overlay).
- Linux aarch64 is now a published export target. Released as
  `usagi-<ver>-linux-aarch64.tar.gz` and produced by
  `usagi export --target
  linux-aarch64` (also included in `--target all`).
  Covers Raspberry Pi, ARM Linux handhelds, ARM SBCs, and ARM Linux VMs.
  [#270](https://github.com/brettchalupa/usagi/issues/270)
- `usagi export --target host` fuses against the running binary regardless of OS
  or architecture. This lets devs on platforms outside the published-template
  set (e.g., macOS Intel, FreeBSD) build the engine from source and export for
  themselves. Output filename is `<slug>-<os>-<arch>.zip`. On unsupported hosts,
  the default `--target all` also produces this zip alongside the published
  builds, so the dev doesn't have to know about the flag. See
  [Building for unsupported platforms](README.md#building-for-unsupported-platforms)
  in the README. [#273](https://github.com/brettchalupa/usagi/issues/273)
- Lua's standard `debug` library is now available in user code. Use
  `debug.getinfo` / `debug.traceback` for logger line numbers, and embed
  step-debuggers like debugger.lua. Note that this exposes the full library,
  including `debug.setlocal` / `debug.setupvalue` / `debug.sethook`. Those can
  corrupt the VM if misused, so treat them with care.
  [#267](https://github.com/brettchalupa/usagi/issues/267)
- `usagi font bake` gained a `--scripts` flag for picking which Unicode blocks
  to include. Pass a comma-separated list of names, with `all` (default) and
  `none` as special values and a `-` prefix for subtraction. Known scripts:
  `latin`, `latin-ext`, `greek`, `cyrillic`, `punct`, `cjk-punct`, `hiragana`,
  `katakana`, `hangul` (alias: `korean`), `cjk` (alias: `han`), `halfwidth`.
  Examples: `--scripts all,-cjk` to drop Han ideographs, or
  `--scripts latin,korean` for a Korean-only atlas. The `--no-cjk` flag is now
  deprecated and prints a warning; it stays as an alias for `--scripts all,-cjk`
  and will be removed in a future major release.
  [#287](https://github.com/brettchalupa/usagi/issues/287)

Fixes:

- `meta/usagi.lua` (the LSP type stubs) now declares `gfx.COLOR_TRUE_WHITE`. The
  constant has always existed at runtime (slot `0`, pure white), but the stub
  omitted it, so editors flagged `gfx.COLOR_TRUE_WHITE` as undefined. The stub's
  palette docstring also wrongly claimed slot `0` renders as a magenta sentinel;
  it resolves to true white, and only indices above the active palette's length
  render as magenta.
- Added missing `util.remap` function to bundled type definitions in
  `meta/usagi.lua`.
- `usagi` CLI output now renders colorized in Windows `cmd.exe`. The colorized
  `[usagi]` log prefix relies on ANSI escape sequences; modern Windows 10+
  conhost understands them but only after a process opts in via
  `SetConsoleMode`. Windows Terminal and PowerShell inherit the opt-in from the
  parent process, but bare `cmd.exe` does not, so previously the sequences
  printed as raw bytes (`[32m[usagi][0m ...`). Usagi now opts in once at
  startup; on truly pre-Win10 hosts where the opt-in fails, color is suppressed
  and the plain `[usagi]` prefix path takes over.
  [#286](https://github.com/brettchalupa/usagi/issues/286)
- `usagi font bake` now includes Hangul (Korean) and Latin Extended Additional
  (Vietnamese precomposed forms) by default. Previously these blocks were
  excluded, so even a font with full Korean or Vietnamese coverage produced an
  atlas where every Hangul or Vietnamese codepoint rendered as `?`. The
  `examples/custom_font` demo now includes a Korean line to verify coverage end
  to end. [#287](https://github.com/brettchalupa/usagi/issues/287)
- Calling `usagi.read_json` or `usagi.read_text` at the top of `main.lua` no
  longer breaks `usagi tools` and `usagi export`; see
  [#264](https://github.com/brettchalupa/usagi/issues/264)
- `gfx.text_ex` called with 6 args (missing the required `alpha` introduced in
  v1.0.0) no longer aborts the process on Windows; the error surfaces on the
  in-game overlay like other malformed calls. As part of the fix, short-arg
  calls to any wrapped engine API now report the missing argument by index ("bad
  argument #N to '...' (T expected, got nil)") rather than a confusing "bad
  argument #1 to 'type'" message.
  [#259](https://github.com/brettchalupa/usagi/issues/259)
- Type annotation for `_config()` table to help with autocomplete; see
  [#255](https://github.com/brettchalupa/usagi/issues/255)
- `sfx.play(name)` called repeatedly no longer cuts off the playing copy. Each
  sfx now has a pool of 8 voices that overlap; the 9th simultaneous play steals
  the oldest. [#258](https://github.com/brettchalupa/usagi/issues/258)
- `usagi tools` UI now scales when the window is resized. Renders to a 1280x720
  canvas and blits scaled (with letterbox bars) to fit any window size. Launches
  at the largest integer canvas multiple that fits the current monitor.
  [#269](https://github.com/brettchalupa/usagi/issues/269)
- Right clicking in web exports now works properly and does not show the
  browser's right click menu. See
  https://codeberg.org/brettchalupa/usagi/issues/13

## v1.0.0 - May 19, 2026

Breaking:

- Pixel API renamed for consistency with the other shorthand primitives (`rect`,
  `circ`, `tri`, `spr`, ...). The writer is now `gfx.px(x, y, color)`, the
  screen-pixel reader is `gfx.get_px(x, y)`, and the sprite-pixel reader is
  `gfx.get_spr_px(index, x, y)`. The old names, `gfx.pixel`, `gfx.px(x, y)`
  (two-arg reader), and `gfx.spr_px`, are gone. Find and replace in your code:
  `gfx.pixel` → `gfx.px`, `gfx.px(x, y)` → `gfx.get_px(x, y)`, `gfx.spr_px` →
  `gfx.get_spr_px`. [See #215](https://github.com/brettchalupa/usagi/issues/215)
- Palette slot `0` now resolves to true white (`COLOR_TRUE_WHITE`) instead of
  the magenta out-of-range sentinel. Negative indices and indices past the
  active palette's length still render as magenta, so the "obvious unknown
  color" indicator survives for the common typo cases.
- `gfx.text_ex` gained a required trailing `alpha` (`0..1`) param for parity
  with `gfx.spr_ex` / `gfx.sspr_ex`. Pass `1.0` to keep the old behavior. The
  simple `gfx.text` signature is unchanged.

Features:

- New `usagi.read_json(path)` and `usagi.read_text(path)` for loading arbitrary
  game data (level layouts, dialog scripts, tuning configs) from a project-level
  `data/` directory. Paths are forward-slash relative to `data/`, nested subdirs
  supported (`usagi.read_json("levels/01.json")`). The whole `data/` tree is
  bundled by `usagi export`, so the same call resolves identically in dev and
  shipped builds. Hot reload: any save to a data file pokes the same
  script-reload path as a `.lua` save, so top-level
  `local levels = usagi.read_json("levels.json")` picks up new bytes without F5.
  New `examples/level_from_json` and `examples/level_from_csv` (the latter shows
  the `read_text` + `string.gmatch` pattern for simple CSV grids, since the
  engine doesn't ship a CSV parser).
  [See #218](https://github.com/brettchalupa/usagi/issues/218)
- New `usagi.to_json(t)` returns a Lua table as a pretty-printed JSON string.
  Shares the shape validator with `usagi.save`, so keys must be all strings or a
  dense `1..n` integer array (functions, userdata, NaN, and cycles still error).
  Useful for devtools, structured stdout logs, and any other place you want JSON
  without writing to the save file. See `examples/to_json.lua`.
- New `gfx.tri(x1, y1, x2, y2, x3, y3, color)` and
  `gfx.tri_fill(x1, y1, x2, y2, x3, y3, color)` for drawing triangle outlines
  and filled triangles from three points. Filled-triangle vertex order is
  auto-corrected so arrows, spaceship nosecones, and pointer shapes draw
  regardless of how you specified the points.
  [See #211](https://github.com/brettchalupa/usagi/issues/211)
- New `gfx.COLOR_TRUE_WHITE` constant: an off-palette pure `(255, 255, 255)`
  white. Use it as the identity tint for `gfx.spr_ex` and `gfx.sspr_ex` when you
  want sprite pixels to pass through unchanged. The Pico-8 `gfx.COLOR_WHITE` is
  slightly warm (`255, 241, 232`) and tints sprites a touch peachy if used as
  the identity, which is fine if you want a warm look but undesirable if you're
  after pure pass-through. Available in every API that takes a palette index
  (`gfx.text`, `gfx.clear`, `gfx.rect`, etc.) and stays pure white even with a
  custom `palette.png` loaded.
- New examples:
  - scene_switching: how to define multiple scenes like gameplay, main menu,
    etc. and switch between them
- The credit for the open source code that Usagi depends on is now included in
  the engine's archive, detailing the various licenses. These are also viewable
  at https://usagiengine.com/third-parties.
- `USAGI_VERBOSE=1` now emits a one-shot startup snapshot at boot (build
  profile, platform, GC params, resolution, sprite size, pause-menu / palette /
  font source, script path, Lua heap after `_init`) plus a per-second frame
  summary line (avg / p50 / p99 / max frame time in ms, count of frames over the
  16.7 ms budget, current Lua heap KB). The frame summary catches silent perf
  regressions of the "still runs but slower" shape; the snapshot pins the env
  for bug reports. Zero overhead when the env var is not set.
- New `examples/diagnostics` to exercise both: short-lived table allocs in
  `_update` with controls to scale the rate, plus a one-shot burst button to
  provoke a GC cycle. Run as `USAGI_VERBOSE=1 just example diagnostics` and
  watch the terminal.
- Raylib's own boot chatter and per-frame TEXTURE log are now gated on a
  separate `USAGI_RAYLIB_VERBOSE=1`, so the diagnostics stream stays readable.
  Previously both shared `USAGI_VERBOSE=1` and raylib's per-frame log buried the
  frame summary. Set both env vars when you need everything.

Fixes:

- GIF recordings now use 255 colors instead of the default Pico-8 color palette,
  fixing an issue where exported GIF colors were wrong.
  [See #222](https://github.com/brettchalupa/usagi/issues/222)
- macOS no longer prints the GLFW "regular windows do not have icons on macOS"
  warning at startup. Cocoa never honored the per-window icon anyway, so the
  call was a known no-op; the `.app` bundle's `AppIcon.icns` is the path that
  matters there, and it's still generated at `usagi export --target macos` time.
- Passing a non-UTF-8 byte sequence (e.g. `string.char(200)`) to engine APIs
  that take a string (`gfx.text`, `gfx.text_ex`, `usagi.measure_text`,
  `usagi.menu_item`, `sfx.play`, `music.play`, `gfx.shader_set`, etc.) no longer
  crashes on Windows. Bytes outside ASCII render as the U+FFFD replacement
  character instead of erroring at the FFI boundary.
- Error overlay text renders cleanly on Windows setups where the bundled font
  was previously upscaled at a fractional ratio and came out blurred / curly.
  The overlay now draws at an integer multiple of the bundled monogram's native
  size. [See #212](https://github.com/brettchalupa/usagi/issues/212)
- `usagi.save` now rejects unsupported table shapes with a clear message instead
  of either a cryptic serde error or silent data loss. Tables with sparse
  integer keys (`{[6]=1, [7]=2}`), gaps in a 1..n array (`{[1]="x", [3]="z"}`),
  or mixed string/integer keys now error up front and point at the workaround.
  JSON only supports maps with string keys or dense `1..n` arrays.
  [See #220](https://github.com/brettchalupa/usagi/issues/220)
- Fixed slow shutdown after long sessions: switched Lua from generational to
  incremental garbage collection, which keeps the heap bounded during play so
  closing doesn't stall sweeping accumulated dead objects on exit.
  [See #232](https://github.com/brettchalupa/usagi/issues/232)
- Pause menu now always uses the engine's color palette (Pico-8) so that custom
  color palettes don't inadvertently lead to illegible pause menu colors.

## v0.8.0 - May 14, 2026

Breaking:

- Color slot indices are now **1-based** instead of 0-based, matching `gfx.spr`
  and Lua's array convention. The `gfx.COLOR_*` constants shift up by one.
  `gfx.COLOR_BLACK` is now `1` (was `0`), `gfx.COLOR_PEACH` is `16` (was `15`).
  Code that uses the named constants is unaffected; code that passes literal
  integers (`gfx.clear(0)`, `gfx.rect_fill(..., 7)`) needs to bump each literal
  by 1 or switch to the named constants. Slot `0` and any index above the active
  palette's length now render as the magenta out-of-range sentinel.
- `gfx.spr_ex` and `gfx.sspr_ex` gained three required trailing params:
  `rotation` (radians), `tint` (palette color), and `alpha` (`0..1`). Use
  `0, gfx.COLOR_WHITE, 1.0` for the identity values to preserve the old
  behavior. The simple `gfx.spr` / `gfx.sspr` signatures are unchanged. See the
  README's "Scaling sprites" subsection for wrapper recipes if you find the
  verbose call sites painful.

Features:

- Custom color palettes via `palette.png`. Drop a PNG at your project root and
  Usagi swaps the default Pico-8 palette for yours. Pixels read in row-major
  order (left-to-right, top-to-bottom) so any rectangular shape works. 16x1
  strips, 16x2 grids, 4x4 grids, etc. Color count = `width × height`.
  lospec.com's "1px cells" exports are the canonical source. Hot-reloads like
  `sprites.png`, ships in `usagi export` bundles. The `gfx.COLOR_*` constants
  stay as slot indices, so they keep resolving through the same slots, but the
  RGB at each slot is whatever you painted. Slots beyond your palette's range
  render as magenta. The ColorPalette tool reflects the active palette. New
  `examples/palette_swap` ships a sweetie16 palette; delete its `palette.png` to
  see the same Lua in Pico-8 colors.
- New `sfx.play_ex(name, volume, pitch, pan)`,
  `music.play_ex(name, volume, pitch, pan, loop)`, and
  `music.mutate(volume, pitch, pan)` for programmatic audio control. `play_ex`
  is fire-and-forget per-call params (use it for random-pitch footsteps, panned
  UI cues, attenuated dialogue beeps). `music.mutate` modulates the
  currently-playing track in place with replace semantics. This is useful for
  ducking music under dialog, pitch-warping during hitstun, and fade-outs. Pan
  is `-1..1` (left to right), volume `0..1`, pitch a raw multiplier (`1.0` =
  identity). The `examples/sound` demo gets a random-pitch jump on BTN3;
  `examples/music` ducks the track while LEFT is held.
- New `gfx.text_ex(text, x, y, scale, rotation, color)` for scaled and rotated
  text. Scale is a font-size multiplier (use integers for crisp pixel-art text;
  fractional values blur). Rotation is in radians (use `math.rad(deg)` for
  literal degrees) and pivots around the text's center. New `examples/text`
  shows a big scaled title, a sin-wave wiggling subtitle, and a static tilted
  label.
- New `gfx.rect_ex(x, y, w, h, thickness, color)`,
  `gfx.circ_ex(x, y, r, thickness, color)`, and
  `gfx.line_ex(x1, y1, x2, y2, thickness, color)` for thick-stroke shape
  outlines. `circ_ex` strokes are centered on the nominal radius so concentric
  rings at adjacent radii sit flush instead of leaving rounding gaps. The
  `examples/shapes` demo now includes a small concentric-rings showcase.
- `gfx.spr_ex` / `gfx.sspr_ex` now support rotation, tint, and alpha. Rotation
  is in radians (use `math.rad(deg)` for literal-degree values) and pivots
  around the sprite's center. Tint is a palette color multiplied over the sprite
  (`gfx.COLOR_WHITE` is the identity; other colors recolor for hit flashes
  etc.). Alpha is `0..1` for fade-in/out. The `examples/spr` demo now exercises
  all three (spinning bunny, tint-flashing ship via BTN1, pulsing-alpha bullet).
- New `input.mouse_scroll()` returns the per-frame vertical scroll delta
  (positive up, negative down, `0` when no scroll). Works the same on a mouse
  wheel or a trackpad two-finger swipe. The mouse example now uses it to cycle
  the spark color.
- Upgraded the embedded Lua runtime from 5.4 to 5.5. No game-code changes are
  expected for typical Usagi scripts; the bundled `.luarc.json` (shipped via
  `usagi init` / `usagi refresh`) now pins `runtime.version` to `Lua 5.5` so the
  LSP matches.
- TilePicker: LMB on a tile copies its `spr` index (existing behavior). RMB
  click-and-drag now selects a tile-aligned rectangle on the sheet and copies
  `sx,sy,sw,sh` ready for `sspr`. The current selection stays visible: a
  highlight box on the sheet plus a readout in the header showing both the `spr`
  index (for single tiles) and the `sspr` source rect. A live preview rect
  tracks the drag.
- `sprites.png` is now explicitly loaded with POINT (nearest-neighbor) texture
  filtering, matching the bundled font, so the pixel-art intent is pinned in the
  engine rather than relying on a default.
- TilePicker: hold middle mouse and drag, or hold space and drag with the left
  mouse, to pan the sheet. Use the scroll wheel to zoom (anchored on the cursor
  so the pixel under the mouse stays put). The header also shows the sheet pixel
  coords under the cursor.
- New `usagi.dump(v)` helper: pretty-prints any Lua value to a string, recursing
  into tables with sorted keys and cycle detection. Pair with `print` for
  terminal debugging, or feed into `gfx.text` to draw on screen.
- New `gfx.px(x, y)` reads a pixel from the most recently rendered frame and
  returns `(r, g, b, palette_index)` as multiple values. The palette index is
  the 1-based slot for an exact RGB match, or `nil` for off-palette colors. All
  four returns are `nil` for off-screen coordinates or on the very first frame
  before any drawing has happened. Reads reflect the previous frame's finished
  image, so they don't see in-progress draws inside the current `_draw`. Useful
  for collision-by-color, fog-of-war reveals, palette-swap effects, and water
  reflections.
- New `gfx.spr_px(index, x, y)` reads a pixel from `sprites.png`. `index` is a
  1-based sprite slot (same shape as `gfx.spr`); `(x, y)` is the offset inside
  that cell. Returns the same `(r, g, b, palette_index)` shape as `gfx.px`. All
  four returns are `nil` for an out-of-range index, out-of-cell coordinates, a
  project with no `sprites.png`, or a fully transparent source pixel (so the
  ergonomic `if r then ...` check covers both "no sheet" and "alpha hole"
  cases). Useful for pixel-perfect sprite collision and for data-baked levels
  where you paint the layout into the sheet and scan it at startup.
- New `examples/px` cart demonstrates both reads side-by-side: a small maze
  where movement consults `gfx.px` for collision-by-color, plus a `gfx.spr_px`
  scan that re-renders sprite 1 pixel-by-pixel next to its `gfx.spr` original.
- Bundled font upgraded from monogram (95 ASCII glyphs) to monogram-extended
  (504 glyphs covering full Basic Latin, Latin-1 Supplement, Latin Extended-A,
  partial Greek and Cyrillic). Text like `café naïve jalapeño`,
  `Здравствуй, мир!`, and `Καλημέρα κόσμε` now render. Same look, same line
  height, just more codepoints. Updated `examples/text` shows the new chars.
- Custom font support: drop `font.png` at your project root and Usagi uses it
  for `gfx.text` / `gfx.text_ex` / `usagi.measure_text`. Engine UI (FPS overlay,
  pause menu, error text) keeps the bundled font so layout stays predictable
  regardless of what you ship. The font's natural line height drives
  `font.base_size()` at runtime, so larger or smaller fonts render at their
  design size with no scaling.
- New `usagi font bake <font.ttf> <size>` subcommand bakes a TTF/OTF into the
  custom-font format (a single PNG with glyph metadata embedded as a zTXt
  chunk). Defaults to writing `font.png` in the current directory, so the output
  is immediately a project drop-in. Includes the CJK Unified Ideographs block by
  default for fonts that cover it (kanji/hanzi/hanja); pass `--no-cjk` to skip.
  Pass the font's natural design size for crispest output (e.g., `15` for
  monogram-style 5×7 fonts, `18` for Silver, `8` for Misaki Gothic). New
  `examples/custom_font` ships a Silver-baked demo with multi-script text.
- Per-game gamepad remapping for BTN1/BTN2/BTN3 alongside the existing keyboard
  remapping. New "Configure Gamepad" entry under the pause menu's Input
  sub-menu, mirroring the Pico-8-style sequential capture flow used by
  "Configure Keys": face buttons and shoulder/trigger positions are bindable;
  dpad, Select/Start/Home, and stick clicks are reserved. Bksp or Select undoes
  the previous capture; Del or Start resets every override. Overrides persist
  per game as `pad_map.json` next to `keymap.json`. Pause titles renamed to
  `KEYBOARD CONFIG` and `GAMEPAD CONFIG`.
- Pause menu reorganized: a new Settings sub-menu now holds Music, SFX,
  Fullscreen, and Input, so the Top stays focused on Continue plus the
  destructive actions (Clear Save Data, Reset Game, Quit). The Input sub-menu is
  reached via Top > Settings > Input.
- Pause menu lays out more reasonably at low resolutions. Item left-margin and
  the Input Tester's binding columns scale with the game's resolution instead of
  fixed pixel offsets, so games running at non-default sizes (vertical
  orientations, 128x128 prototypes) no longer push columns past the right edge.
  The volume meter's `xx%` readout is omitted when it wouldn't fit.
- New `usagi.menu_item(label, callback)` registers up to 3 custom rows on the
  pause menu's Top view, between Continue and Settings. Use cases: jumping back
  to a title screen, bumping a level counter, granting resources for testing.
  The callback fires on selection; the menu closes by default but stays open if
  the callback returns Lua `true` (handy for repeatable in-game tweaks). Items
  auto-clear before each `_init` re-run so fresh registrations always land on a
  clean slate. `usagi.clear_menu_items()` wipes them manually, which is what
  `examples/menu_item.lua` uses to swap the registered set when transitioning
  between its title and gameplay scenes.
- New `usagi.toggle_fullscreen()` flips fullscreen state from Lua and returns
  the new state as a bool. Paired with `usagi.is_fullscreen()` for reading
  current state without flipping. Both persist to `settings.json` the same way
  the pause-menu Fullscreen row and the Alt+Enter shortcut do, so the three
  toggle paths stay in sync. Intended for games that ship a custom pause menu or
  settings screen and need to drive fullscreen from script.
- New `usagi.PLATFORM` string reports the build target the binary was compiled
  for: `"web"`, `"macos"`, `"linux"`, `"windows"`, or `"unknown"` (for builds on
  uncovered targets like BSDs). Lets games gate code paths by platform without
  parsing user-agent strings or shelling out, e.g.
  `if usagi.PLATFORM ~= "web" then ... end` for desktop-only features.
- New `usagi.quit()` terminates the main loop the same way the pause-menu Quit
  row and Shift+Esc do, intended for custom in-game pause / title menus. On web
  the call still flips the internal flag but the emscripten main loop owns
  lifetime, so the canvas freezes on the last frame rather than tearing down the
  page. Gate with `usagi.PLATFORM` if your custom menu shouldn't expose a quit
  option on web.
- GIF recordings and PNG screenshots now land in the user's Downloads directory
  (e.g. `~/Downloads/<game>-YYYYMMDD-HHMMSS.gif`) instead of a project-local
  `captures/` folder. Shipped binaries write somewhere players can actually find
  regardless of where the exe was launched from. Falls back to `<cwd>/captures`
  if the OS doesn't expose a Downloads dir.
- GIF recorder reworked into a rolling buffer. The engine now keeps the last ~5
  seconds of gameplay in memory at all times; pressing F9 / Ctrl+G / Cmd+G
  writes that buffer out as a `.gif`. No more start / stop toggle: trigger the
  save after the cool moment, not before. Per-frame timing reflects real frame
  dt with a 30fps floor, so a game that stutters no longer produces a sped-up
  GIF. The expensive work (LZW encode + disk write) happens only on save, not
  every frame, which fixes the chug that recording caused in heavier games. The
  always-on REC indicator is gone (recording is permanent now).
- New `_config().pause_menu = false` disables the built-in pause overlay so
  games can roll their own menu system. Esc / P / Enter / gamepad Start flow
  through to user code instead of opening the engine's menu. What you keep: raw
  keyboard reads (`input.key_*`), the abstract direction and BTN actions, and
  the standalone APIs `usagi.toggle_fullscreen`, `usagi.is_fullscreen`, and
  `usagi.quit`. What you lose: the built-in pause overlay (which means
  `usagi.menu_item` registrations no longer render anywhere), the Configure Keys
  / Configure Gamepad screens, the Input Tester, keyboard remap UI, and
  gamepad-driven menu nav. Suitable for keyboard-driven prototypes;
  gamepad-heavy games that want full control should keep the default or fork.
  New `examples/custom_menu.lua` ships a minimal hand-rolled menu (Resume,
  Toggle Fullscreen, Quit) wired up to the new APIs.
- The `usagi tools` window uses a dark theme, independent of the engine's Pico-8
  palette. Less competing color for the eye when you're picking sprites,
  inspecting saves, or playing back music. The ColorPalette tool still displays
  the project's actual palette (the whole point of that tool); only the
  surrounding chrome changed.
- First-boot music and sfx volumes default to `1.0` (full) instead of `0.8`.
  Players with an existing `settings.json` keep whatever they previously set;
  this only affects fresh installs and new game ids. The same `1.0` is also the
  Shift+M unmute target now.

Fixes:

- `gfx.rect` no longer drops the top-right corner pixel on some desktop
  environment + GPU configurations. Visual output matches the old path on every
  platform that already rendered correctly.

## v0.7.2 - May 10, 2026

Fixes:

- `input.mapping_for` now properly returns the key string instead of `"?"` for
  custom mappings.
- VSync enabled for the engine to fix screen tearing. See
  [#132](https://github.com/brettchalupa/usagi/issues/132)

## v0.7.1 - May 10, 2026

Features:

- Usagi version is logged on game start.
- Raylib log level is set to warning to reduce noise. Set env var
  `USAGI_VERBOSE=1` to get full Raylib logs.

Fixes:

- Web games don't crash when loading due to fullscreen error. See
  [#154](https://github.com/brettchalupa/usagi/issues/154)
- Web games now load with default shell. They no longer display a black screen.
  Fixes CSS error introduced in v0.7.0.

## v0.7.0 - May 9, 2026

Features:

- `MOUSE_MIDDLE` (a.k.a. scroll wheel click) support for mouse input checks.
- `effect.stop()` to end all currently running effects.

Fixes:

- `input.pressed` and `input.released` now edge-detect the analog stick the same
  way they do the d-pad, so menus (including the engine pause menu) can be
  navigated with the left stick.
- Closing and opening the menu swallows input so that it doesn't accidentally
  trigger presses. See [#130](https://github.com/brettchalupa/usagi/issues/130)
- Live reload with `usagi dev main.lua` or `usagi dev game.lua` now works again.
  Nested paths or `usagi dev` worked as expected in v0.6.1 but passing a
  filename within the current directory would break live reload. See
  [#136](https://github.com/brettchalupa/usagi/issues/136)
- <kbd>Enter</kbd> no longer closes the Pause menu when it's open but instead is
  used to confirm the selection. It was awkward as a toggle.
- Toggle fullscreen now works on web.
- "Quit" Pause menu option is now hidden on web since it didn't do anything.
- Up and down page navigation keyboard keys no longer scroll the page for web
  builds. Before this up and down, etc. were scroll page, not registering as
  game input. See [#112](https://github.com/brettchalupa/usagi/issues/112)
- Effects reset when the game resets. Before they'd keep running, shaking the
  screen or hitstopping when they shouldn't.

## v0.6.1 - May 6, 2026

Fixes:

- No longer crash on Windows when `require`d Lua files have a syntax error. See
  [#105](https://github.com/brettchalupa/usagi/issues/105).
- No longer crash on Windows when invalid args are passed. See
  [#103](https://github.com/brettchalupa/usagi/issues/103).

## v0.6.0 - May 5, 2026

Features:

- Experimental `usagi update` command to update the binary in place when new
  versions are released. Won't be useful and fully testable until the next
  release comes out.
- `usagi refresh` command to update the ancillary engine files when a new
  version is released. Currently updates `meta/usagi.lua`, `.luarc.json`, and
  `USAGI.md`. Does **not** update `main.lua`. Use this after `usagi update` to
  get the docs and LSP integration for the `usagi -V` you're using.
- New `effect.*` Lua module for engine-level juice. Four primitives, all decay
  automatically once per frame:
  - `effect.hitstop(time)` freezes `_update` for `time` seconds.
  - `effect.screen_shake(time, intensity)` shakes the blit, magnitude in game
    pixels, decays linearly.
  - `effect.flash(time, color)` full-screen palette-color overlay that fades
    from opaque to transparent.
  - `effect.slow_mo(time, scale)` scales the `dt` passed to `_update`;
    `scale=0.5` is half-speed, `scale=0` freezes (use `hitstop` for that).
    Stacking rule across all four: longer duration wins, latest magnitude wins;
    spam-calling is safe. See `examples/effect.lua` for a runnable demo. The
    `notetris` example now uses `effect.screen_shake` in place of its bespoke
    shake.
- New `usagi.SPRITE_SIZE` constant (default `16`) for tile-grid math without
  hardcoding the cell size. Same value the engine uses internally for `gfx.spr`
  indexing, the tilepicker tool, and the window-icon slicer. Override the
  default by setting `_config().sprite_size`; the new value flows through every
  consumer (Lua draws, icon slice on session and `usagi export --target macos`,
  tilepicker grid in `usagi tools`).
- `_config()` can override the game's render resolution via `game_width` and
  `game_height` (defaults 320 and 180). The internal RT is sized to those dims;
  `usagi.GAME_W` / `GAME_H` reflect the active values. Tested band is roughly
  320x180 to 640x360; pause-menu and tools UI are pixel-fixed and may overflow
  at very small sizes or look sparse at very large ones. The web export
  templates the canvas backing-store and aspect ratio from the configured
  resolution, so non-16:9 / non-default games ship correctly with the default
  shell (no `--web-shell` needed) and embed cleanly in itch at any iframe size.
  Sprite size and bundled font are still fixed at 16 and 5x7.

  ```lua
  function _config()
    return { game_width = 480, game_height = 270 }
  end
  ```

Fixes:

- A persistent error in `_update` or `_draw` no longer spams stderr 60x/sec.
  `record_err` now logs only when the message changes; the on-screen overlay
  still updates every frame, so users see live changes when they edit and save.

## v0.5.0 - May 4, 2026

Breaking:

- `settings.json` replaces the single `volume` key with `music_volume` and
  `sfx_volume`. Existing settings are auto-migrated on load: the old `volume`
  value is copied into both new fields the first time the engine reads them. No
  action required.
- `input.down(action)` is renamed to `input.held(action)` and
  `input.mouse_down(button)` to `input.mouse_held(button)`. The old names
  collided with directional input names (`input.down(input.DOWN)` was ambiguous)
  and "held" reads more naturally as the level-state pair to the edge-state
  `pressed` / `released`. Update calls; behavior is unchanged.

Features:

- Pause Menu is now navigable. Up/Down moves between items, Left/Right adjusts
  values, BTN1 (<kbd>Z</kbd>/gamepad-A) confirms, BTN2 (<kbd>X</kbd>/gamepad-B)
  goes back. Items: Continue, Music volume, SFX volume, Fullscreen, Input, Clear
  Save Data (with a confirm dialog), Reset Game, Quit.
- Music and SFX have separate persisted volume levels, each rendered as a 5-bar
  meter (steps of 20%). Default is 80% for both.
- <kbd>Shift</kbd>+<kbd>M</kbd> now mutes both channels at once and a second
  press restores both to their defaults.
- Pause Menu's Input view shows a live tester (D-pad + button rects light up
  while pressed) and a "Configure Keys >" entry that opens a Pico-8-style
  keyconfig flow: highlights one action at a time, captures one key, advances.
  <kbd>Esc</kbd> cancels, <kbd>Delete</kbd> resets all overrides. Keyboard-only
  for now; gamepad bindings stay fixed. The new mappings persist per-game in
  `keymap.json` next to `settings.json` (web: localStorage
  `usagi.keymap.<game_id>`). Override semantics are "replace": once you map LEFT
  to W, the default arrow Left no longer fires LEFT.
- Switch face buttons follow Nintendo convention: BTN1 fires from A (east) and
  BTN2 from B (south), so "A confirms, B cancels" feels native on Switch. Xbox
  and PlayStation are unchanged (BTN1=south, BTN2=east). Triggers (LB/RB) and
  BTN3 stay put across all families.
- New Lua API for source-aware control glyphs: `input.mapping_for(action)`
  returns the label of the active source's primary binding (e.g. `"Z"` while the
  player is on keyboard; `"A"` on Xbox, `"Cross"` on PlayStation, `"B"` on
  Switch when the active source is gamepad). Gamepad family is auto-detected via
  `GetGamepadName` and falls back to Xbox for unknown / generic / Steam Deck
  pads. The engine tracks the most recent source automatically, switching only
  when a _bound_ input fires so stray keys don't flip it. `input.last_source()`
  returns `"keyboard"` or `"gamepad"`; matching constants are
  `input.SOURCE_KEYBOARD` and `input.SOURCE_GAMEPAD`. Examples that previously
  hardcoded `BTN1`/`BTN2`/`BTN3` in their on-screen prompts (sound, music, save,
  shader, rng, snake, dialog, operators, mouse) now use `input.mapping_for` so
  the prompts adapt to the active device.
- New input functions: `input.released(action)` and
  `input.mouse_released(button)` fire the frame the input transitions from held
  to up. Mirrors `pressed` for the release edge; useful for charge-and-release
  mechanics (jump-on-release, slingshot pull-back).
- New `util` global with drop-in math/geometry helpers: `util.clamp`,
  `util.sign`, `util.round`, `util.approach`, `util.lerp`, `util.wrap`,
  `util.flash`, `util.vec_normalize`, `util.vec_dist`, `util.vec_dist_sq`,
  `util.vec_from_angle`, `util.point_in_rect`, `util.point_in_circ`,
  `util.rect_overlap`, `util.circ_overlap`, `util.circ_rect_overlap`. Pure Lua,
  available without `require`. Source is at `runtime/util.lua` for forkability.
  Open it to read the implementations or override individual functions in your
  own `_init`. Functions that take shaped tables check the shape and raise an
  error pointing at your call site (e.g.
  `util.rect_overlap: arg 1 table
missing or non-numeric field 'h'`) instead of
  failing deep inside the helper. `util.min` / `util.max` aren't included since
  Lua's `math.min` / `math.max` already do the job.
- Direct keyboard reads via `input.key_pressed(key)`, `input.key_held(key)`, and
  `input.key_released(key)`, paired with `input.KEY_*` constants for letters,
  digits, F1–F12, arrows, modifiers, common punctuation, and a few specials
  (Space, Enter, Escape, Tab, Backspace, Delete). Documented as an escape hatch
  — these bypass the keymap override and gamepad bindings, so they're intended
  for dev hotkeys (e.g. <kbd>F1</kbd> to toggle a debug overlay) and
  keyboard-and-mouse-only games. Anything a player should be able to remap or
  reach with a controller still belongs on the abstract `input.held` /
  `input.pressed` / `input.released` actions. Raw gamepad reads remain
  intentionally unexposed.
- CLI output is now color-coded: success and reload messages render in green,
  warnings (graceful fallbacks like a missing keymap or skipped export target)
  in yellow, and errors in red. The `[usagi]` prefix is dimmed so the message
  itself reads as the foreground content. Reload messages no longer look like
  errors at a glance. Color is auto-disabled when stdout isn't a terminal
  (piping to a file, CI logs) or when `NO_COLOR` is set, per
  <https://no-color.org>.

Fixes:

- <kbd>Alt</kbd>+<kbd>Enter</kbd> no longer opens the Pause Menu while toggling
  fullscreen. Pause Menu only opens on <kbd>Enter</kbd> when Alt isn't held.
- `usagi` commands now correctly log the output on Windows and the exported game
  window does not show them, see #79.

## v0.4.0 - May 3, 2026

Features:

- <kbd>Enter</kbd> opens Pause Menu, like Pico-8.
- New tool: ColorPalette to quickly reference and copy a given color to
  clipboard.
- Left bumper maps to BTN1, right bumper maps to BTN2 to utilize those buttons
  and give input options.

Breaking:

- `_config().title` is renamed to `_config().name`. `name` is the canonical
  display name across the engine (window title, macOS `.app` directory,
  Info.plist, slugged for archive/binary filenames on `usagi export`). The old
  `title` key is no longer read; rename to `name` in your `_config()` table. All
  shipped examples and the `usagi init` template were updated.

Fixes:

- Dev mode's file walker now checks all Lua files instead of trying to be smart
  about it. Fixes a bug where if there was a syntax error in a required Lua
  file, it'd freeze the chunks and not reliably reload all files.
- Wrap Lua error message in dev overlay to increase legibility.
- Export icon at various sizes for higher res and crisp icons.

Tweaks:

- The web shell's colors are slightly revised to use the engine's color palette.
- The `.luarc.json` from `usagi init` no longer disables the `lowercase-global`
  rule to help prevent the accidental creation of globals. In the examples and
  my own games, this has happened multiple times and is a serious footgun. So
  the default is revised. Example styles updated accordingly. Feel free to
  change your `.luarc.json`, it's your project!
- `usagi export` now uses `_config().name` to drive archive filenames, the
  Linux/Windows binary names (slugged to ASCII kebab-case, e.g. `Sprite Example`
  → `sprite-example-linux.zip`), and the macOS bundle directory
  (`Sprite Example.app`). Falls back to the project directory name when `name`
  isn't set.
- Docs improvements to suggest external tools to use.

## v0.3.0 - May 1, 2026

Features:

- Mouse input. `input.mouse()` returns the cursor position as `x, y` in
  game-space pixels (so it lines up with `gfx.*` coords regardless of window
  size or pixel-perfect scaling). When the cursor sits over the letterbox bars
  the values fall outside `0..GAME_W` / `0..GAME_H`, so games can detect
  off-viewport cursors with a simple bounds check rather than getting clamped
  values. New `input.MOUSE_LEFT` / `input.MOUSE_RIGHT` constants pair with
  `input.mouse_down(button)` / `input.mouse_pressed(button)` (mirroring
  `input.down` / `input.pressed`). `input.set_mouse_visible(visible)` toggles
  the OS cursor (callable from `_init` to hide it before the first frame),
  paired with `input.mouse_visible()`. New examples: `examples/mouse` (custom
  cursor with a particle trail), `examples/mouse_ui` (a click-to-toggle button
  and a draggable box), `examples/mouse_physics` (drag a box to push others
  around with cascading AABB collision), and `examples/waypoint` (click to drop
  waypoints; a unit walks the path).
- Window icon. The Usagi bunny ships embedded as the default; games can override
  via `_config().icon = N` (1-based index into the project's `sprites.png`, same
  indexing as `gfx.spr`). Applied to the game window on Linux/Windows (Cocoa
  doesn't support per-window icons on macOS, so the title bar there always shows
  the system default). The `usagi tools` window also picks up the bunny default.
- macOS `.app` exports which include an `AppIcon.icns` in `Resources/`
  (multi-resolution: 256/512/1024 nearest-neighbor scales of the 16×16 source)
  and reference it via `CFBundleIconFile` in `Info.plist`. Source is the same
  `_config().icon` tile or the embedded default. macOS Dock and Finder show the
  game's icon starting with `usagi export --target macos` builds.
- Per-game settings stored in `settings.json` next to save data
  (`~/Library/Application Support/<game_id>/settings.json` on macOS, matching
  paths via `directories::ProjectDirs` on Linux/Windows; on web, routed through
  `localStorage` under `usagi.settings.<game_id>` like saves). First field is
  `volume` (output, `0.0..=1.0`, defaults to `0.5`). Loaded once at session boot
  and applied to the audio device before the first frame; missing or malformed
  files fall back to defaults so a fresh install Just Works.
- **Shift+M** toggles audio mute, flipping volume between `0.0` and `0.5` (the
  default). The new value is written back to `settings.json` on every toggle, so
  a muted game stays muted across quit/relaunch. Available in both dev and
  shipped builds. Shift required so a stray `M` keypress can't clobber a game
  that binds `M` to gameplay.
- Fullscreen state now persists. **Alt+Enter** still toggles borderless
  fullscreen, and the new value is written to `settings.json` so a player who
  fullscreens stays in fullscreen across relaunches. Applied before the first
  frame so a fullscreen launch doesn't flash a windowed frame. No Lua API or
  `_config` field on purpose: the player's preference owns this setting. Pause
  menu now shows `Volume: NN%` and `Fullscreen: on/off`.
- In-game GIF recording. Press **F9** or **Cmd/Ctrl + G** to start recording;
  press the same key again to save. Files land in `<cwd>/captures/` named
  `<game>-YYYYMMDD-HHMMSS.gif`, where `<game>` comes from your
  `_config().game_id` (e.g. `snake-20260101-120000.gif`). Native-only (web has
  no real filesystem). A small pulsing red "● REC" indicator shows in the
  top-right of the window while recording. Encoder streams frames to disk as
  they're captured, so memory stays bounded on long recordings, and Usagi's
  16-color palette maps directly to GIF's palette format with no quantization,
  so output is pixel-exact. Output is upscaled 2x (640×360, nearest-neighbor) so
  the gif reads cleanly.
- In-game PNG screenshots. Press **F8** or **Cmd/Ctrl + F** to save a single
  frame as `<game>-YYYYMMDD-HHMMSS.png` in the same `<cwd>/captures/` bucket as
  recordings. Same 2x upscale as the gif recorder, lossless, palette-exact.
  `usagi init` now adds `captures/` to `.gitignore`.
- Post-process shaders (advanced, **experimental**). New
  `gfx.shader_set("name")` / `gfx.shader_set(nil)` /
  `gfx.shader_uniform(name,
value)` Lua API. Drops `shaders/<name>.fs` (and an
  optional `<name>.vs`) from the project root through raylib's GLSL pipeline as
  a final pass when the game render target blits to the window. Web targets
  prefer `<name>_es.fs` (GLSL ES 100, WebGL 1) and desktop prefers `<name>.fs`
  (GLSL 330) so one project can ship both, with a same-name fallback if only one
  variant is present. `gfx.shader_uniform` accepts a number (float) or a
  2/3/4-length numeric table (vec2/vec3/vec4). Live-reloads on save in
  `usagi dev`, with cached uniforms replayed onto the rebuilt shader; compile
  errors print to the terminal and keep the previous shader live. `usagi export`
  walks `shaders/` and bundles every `.fs`/`.vs` so shaders work the same in
  `usagi run`, `.usagi` files, and fused exes on every platform. New
  `examples/shader/` ships a CRT effect and a Game Boy palette swap, cycled with
  BTN1. **Caveats:** the API surface and dual-file convention may still change.
  F8/F9 captures (PNG screenshot, GIF recorder) read the unshaded game RT, so
  post-process effects are visible on screen but **not** in the saved file; use
  your OS's screen recorder or screenshot tool against the game window if you
  need the shader baked into a capture. See the Shaders section in
  `README_DEV.md` for the full writeup.
- More examples! notetris, shaders, mouse, etc. for all new features
- Pause menu pauses the playing music.

Fixes:

- `music.play(name)` / `music.loop(name)` / `music.stop()` are now callable from
  `_init`, not only `_update` / `_draw`. Lets games start a title track the
  moment the window opens without a one-frame gap.
- Log window is hidden on Windows exports when they're launched.

## v0.2.0 - Apr 29, 2026

Features:

- Save data: `usagi.save(t)` persists a Lua table as JSON, `usagi.load()` reads
  it back (`nil` on first run). One file per game, namespaced by a new `game_id`
  field in `_config()` (reverse-DNS, e.g. `com.you.mygame`). Native writes are
  atomic; web routes through `localStorage` so saves persist even when games are
  hosted in custom shells. New `examples/save/`.
- Sprite drawing splits into a basic and an extended form:
  - `gfx.spr(index, x, y)` — basic, already existed in v0.1.
  - `gfx.spr_ex(index, x, y, flip_x, flip_y)` — extended, all flip flags
    required.
  - `gfx.sspr(sx, sy, sw, sh, dx, dy)` — arbitrary source rect at 1:1 size.
  - `gfx.sspr_ex(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y)` — extended,
    all power args required (stretch + both flips). Each function has a single
    fixed signature; no optional trailing args.
- New `gfx.pixel(x, y, color)` for single-pixel drawing.
- Music playback: `music.play(name)` plays once, `music.loop(name)` loops,
  `music.stop()` stops the current track. Files live in `<project>/music/`;
  recognized extensions are `.ogg`, `.mp3`, `.wav`, `.flac` (OGG as smaller than
  WAV and is cross-platform ). Only one track plays at a time; calling `play` or
  `loop` while another track is playing stops the old one first. Streams are
  bundled into `.usagi` exports alongside `sfx/` and `sprites.png`. New
  `examples/music`.
- Multiple Lua source files are now supported; use `require("file")` to load
  `file.lua`.
- Compound assignment operators: `+=`, `-=`, `*=`, `/=`, `%=` are rewritten to
  plain Lua before parsing, with `runtime.nonstandardSymbol` set in the shipped
  `.luarc.json` so the language server accepts them.
- Input now polls every connected gamepad slot rather than only slot 0. Any
  connected pad (Steam Deck built-in, external pad over USB/Bluetooth) triggers
  actions, and hot-swapping no longer drops input when a pad lands on a
  different slot.
- Three action buttons: `input.BTN1`, `input.BTN2`, `input.BTN3` replace the
  previous `CONFIRM` / `CANCEL` pair. Keyboard: Z/J, X/K, C/L. Gamepad: south,
  east, and (north or west) face buttons. BTN3 fires for both Xbox Y and X (PS
  Triangle and Square) so it's reachable from either side of the diamond.
- New `examples/rng.lua` demonstrates `math.random` (PRNG is auto-seeded on
  startup) and how to call `math.randomseed(n)` for deterministic sequences.
- New `usagi tools` tab: SaveInspector. Renders the current project's
  `save.json` with buttons to refresh, clear, and open the containing folder in
  the OS file manager. Press **3** to switch to it.
- New `usagi.elapsed` field — wall-clock seconds since the session started,
  updated once per frame before `_update`. Frame-stable; doesn't reset on F5.
- The bundled font is now [monogram](https://datagoblin.itch.io/monogram) by
  datagoblin (CC0), replacing raylib's built-in 8 px font. Used for `gfx.text`,
  the FPS overlay, the error overlay, and the tools window. The TTF
  (`assets/monogram.ttf`, ~10 KB) is embedded in the binary at compile time, so
  no runtime filesystem dependency.
- New text-measurement helper: `usagi.measure_text(text)` returns rendered
  `(width, height)` in pixels for the bundled font. Lives on `usagi` rather than
  `gfx` because measurement has no rendering side-effect, and is callable from
  any callback (including `_init`) so layouts can be pre-computed once.
- Engine-level pause menu. **Esc**, **P**, or gamepad **Start** opens it; the
  same buttons (plus **BTN2**) close it. While open, `_update` and `_draw` are
  skipped and the screen shows a black "PAUSED" overlay (music keeps streaming).
  Foundation for a menu with volume, input remap, and game-registered hooks.
  **Shift+Esc** in dev now quits the game, replacing raylib's default
  Esc-quits-immediately default.
- Revised and improved documentation.
- More [examples](https://github.com/brettchalupa/usagi/tree/main/examples),
  including a Pico-8 shim, dialog box, save demo, music, multifile, and more.

Breaking:

- `input.CONFIRM` / `input.CANCEL` are removed; rename to `input.BTN1` /
  `input.BTN2`. The gamepad mapping also shifts: BTN1 is the south face only
  (was south + west) and BTN2 is the east face only (was east + north). The
  north and west faces are now BTN3.
- monogram has a 16 px line height vs raylib's previous 8 px default. Layouts
  that hugged `usagi.GAME_H - 8` or stacked text on 8-pixel rows will need to
  bump offsets to 16 (or read `usagi.measure_text(...)` for an exact value).
- `_config().pixel_perfect` now defaults to `false` (was `true`). At common
  fullscreen resolutions (720p, 1080p, 4K) 320×180 hits an integer multiple
  regardless, and windowed it looks good. Set `pixel_perfect = true` explicitly
  to keep the strict integer-scale-with-bars behavior. (Also fixes a related bug
  where omitting the field from a partially-populated `_config()` table silently
  set it to `false`. Now the default is preserved unless explicitly overridden.)

## v0.1.0 - Apr 27, 2026

Initial release of Usagi, introducing the CLI with `usagi dev`, `usagi run`,
`usagi export`, and `usagi run`.

Includes input, rectangle drawing, sound effect playback, and rendering tiles
from a single `sprites.png.`

Features:

- `gfx.rect` now draws a rectangle outline; use `gfx.rect_fill` for the filled
  variant
- `gfx.circ(x, y, r, color)` — circle outline
- `gfx.circ_fill(x, y, r, color)` — filled circle
- `gfx.line(x1, y1, x2, y2, color)` — line
- Ctrl + R and Cmd + R hard refresh in `usagi dev`
- `usagi export` produces every platform from any host. Default output is
  `export/` containing zips for linux, macos, windows, web, plus the portable
  `.usagi` bundle.
- `--target` accepts `linux`, `macos`, `windows`, `web`, `bundle`, or `all`.
- Runtime templates auto-fetch by version from GitHub Releases on first use,
  cache to a per-OS directory, and verify against published `sha256` sidecars
  before extracting.
- Host platform exports offline (fuses against the running binary, no cache
  lookup or network).
- New flags: `--template-path` (local archive), `--template-url` (custom URL,
  useful for forks and mirrors), `--no-cache` (force re-download), `--web-shell`
  (custom HTML shell for the web export).
- Custom web shell auto-pickup: `<project>/shell.html` is used if present.
- New subcommand `usagi templates {list,clear}` to inspect or wipe the cache.
- Set `USAGI_TEMPLATE_BASE` to point at a fork or mirror for offline /
  air-gapped setups.
- `usagi init [path]` bootstraps a new project. Writes `main.lua` with stubbed
  callbacks, `.luarc.json` for Lua LSP, `.gitignore`, `meta/usagi.lua` (API type
  stubs for editor autocomplete), and `USAGI.md` (engine docs). Defaults to the
  current directory; existing files are skipped, never overwritten.
