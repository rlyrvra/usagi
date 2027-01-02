# 0123 · The Baked-Particle Android Lag: Cross-Call Quad Accumulation

Status: Active · Ships in v3.3.10 · Series `3_3_10`

Companion docs: `0121-named-image-perf.md` (the atlas + the ordered queue —
the previous two layers of this same investigation), `0122-batch-queue-corruption.md`.

## The field report

v3.3.9 on Android 14, both kwak-survivors and be-the-bullet with the
dandelion `use_baked` route enabled: "lags pretty hard whenever the particle
system uses the baked route", on a light game like be-the-bullet. Windows
was fine — there `use_baked = false` is the slower path and baking genuinely
helps, but even that "is still not up to the standards". The report asked
for the "so many images" performance problem to be fixed, engine side and
game side.

## The bottleneck, decoded

The atlas (`0121`) collapsed the texture-count problem, and the ordered
queue (`0122`) removed the flush-per-particle problem. What remained was the
**per-GROUP round trip** in the sprite vertex-buffer layer
(`core/api/gfx/vb.rs` v1.x):

- `gfx_batch` merges sprites that share `(image, source rect, size, flip,
  tint, alpha, rotation)` into one group and issues **one
  `img_sspr_batch_buf` call per group per flush**. A live bake frame holds
  hundreds of distinct (image, frame) archetypes alive at once — each group
  is one engine call.
- v1.x `vb::draw_batch` **flushed on every call**: one
  `rlDrawRenderBatchActive()` (to keep painter's order against raylib's own
  batch), one `rlUpdateVertexBuffer` (`glBufferData`), one
  attrib-setup + draw. Measured on the isolated bake bench
  (`examples/perf/baked_bench`, 700 steady particles from the real
  be-the-bullet page distribution): **~400 batches/frame**.
- The ES2-vs-VAO comment in vb.rs was stale: `rlLoadVertexArray` succeeds on
  ES2 whenever the VAO extension loads, and every Android 14 device in the
  field (ES3 drivers, ES2 API surface) reports it — so Android runs the vb
  fast path and pays **~400 small uploads + draws per frame**. Mobile
  drivers cost each of those at 10–50× a desktop driver's price; desktop GL
  4.3 hid the whole thing behind vsync (the frame summary read the locked
  16.67 ms floor, which is why Windows "was fine").

## The fix — vb.rs v2.0: one upload + draw per texture window

`queue_batch` now **appends across consecutive batch calls** that share the
accumulation window's signature — resolved texture id, current modelview
(the camera rides it), active sprite shader — and `flush_pending` renders
the whole window as one upload + draw. Painter order is arrival order:
quads only merge same-texture runs, and every state change lands between
flushes.

The flush-point network (each is a painter-order barrier):

- `with_draw` entry — every non-append Lua draw (shapes, text, immediate
  sprites, GPU twins, palette reads) flushes the window first.
- `with_draw_deferred` — the append twin used by `sspr_batch_buf` /
  `img_sspr_batch_buf` so their quads JOIN the window instead of consuming
  it.
- Sprite-shader bind/unbind, clip begin/end (via `with_draw`), the
  target-switch round trip, and the `DrawScope` drop (scissor and camera
  still live).
- At the next append, any signature change flushes; capacity growth mid-window
  keeps pending data (it lives in the CPU mirror until the flush).

Modelview/scissor/blend correctness: the window captures the modelview at
first append and flushes when it changes (mid-frame camera moves are caught
without hooking the camera code); scissor only changes through the engine's
clip API (which crosses `with_draw`); the engine's RT blend is set at scope
boundaries where the window is empty.

Diagnostics: `USAGI_VSYNC=0` disables the swap interval AND the 60 fps
pacing so the per-second summary reports true frame cost — without it the
limiter re-caps everything under 16.67 ms and the improvement is invisible.

## The measurements (isolated bake bench, USAGI_VSYNC=0)

700 steady particles, 14 real-distribution pages, identical Lua:

| metric | v3.3.9 | v3.3.10 |
| --- | --- | --- |
| batches/frame | ~400 | **14–31** |
| frame avg (uncapped) | 8.1–8.6 ms | **6.2–6.7 ms** (−26%) |
| binds | unchanged (interleaving residue, painter's order) | unchanged |

be-the-bullet itself (real bake data, stress-spawned to ~800 live):
144–165 batches → **55–69**. Independent agent verification (interleaved
A/B/A/B runs, warmup-discarded averages): batches ÷14.8 at 700 particles,
÷12.1 at 1500; true frame cost −19.2% / −12.0%; proc path unchanged; and
the deterministic pixel-hash grid (same seed, fixed dt, `gfx.get_px` every
4 px) is **identical across binaries for 3000+ frames** — painter-order
preservation proven, not asserted.

On Android the win is the round-trip count, not the desktop milliseconds:
~400 uploads + draws per frame at mobile driver prices was the lag; ~20 is
the fix.

## What the game side needs to do

Nothing. The atlas already re-packs every named image into 2048² pages at
load, so bake-page layout cannot help or hurt the window count further;
`bake_particles.py` output needs no change. Keep pages ≤ 2048 px on a side
(the packer refuses larger), and prefer one duration/variant per archetype
over splitting one archetype across pages (fewer live archetypes = fewer
Lua→FFI group calls, which are now the remaining per-frame cost).

## Intentionally not changed

- The `sprite groups share (image, rect, …)` Lua-side grouping — merging
  across groups in Lua would need a per-slot source-rect engine API; the
  remaining ~400 FFI crossings cost ~2 ms uncapped on desktop and nothing
  like the mobile driver price of the round trips that were removed.
- The rotation ≠ 0 `DrawTexturePro` path and the VAO-less immediate path
  (GL 2.1 without ARB_vao, ES2 without OES_vao): unchanged behavior, raylib's
  own batch absorbs them.
- `count_draw_call` semantics (Lua primitives — the summary's `draws` row
  stays comparable across releases).
