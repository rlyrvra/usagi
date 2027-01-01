# 0121 · Named-Image Performance: the Atlas and the Ordered Batch Queue

Status: Active · Ships in v3.3.6 · Series `3_3_6`

## The field report

Baking particles into named images (the `dandelion_baked.lua` system: 134
`dfx_*.png` sprites drawn from atlases instead of recomputing procedural
shapes) **dropped fps on Android 14** in both kwak-survivors and
be-the-bullet — the pre-bake builds ran smoothly on the same device. The
same binaries on desktop and web were fine. "It removed the math
calculation but it seems to make the game heavier."

## The bottleneck, decoded

Two compounding costs, both invisible on desktop:

**1. One GL texture per named image.** `SpriteLibrary` uploaded every
`sprites/<name>.png` as its own texture. A frame that touches N baked
archetypes pays N texture binds + N draw calls through the sprite groups
(the pre-bake path drew the same pixels as ~5 untextured batch calls).
Desktop GL 4.3 hides rebind cost; Android's GLES driver does not.

Measured with the new `binds` counter (see below): identical Lua
structure (135 draws/frame, 134 batches), texture binds **134/frame
without the atlas → 37/frame with it** (the residue is draw-order
interleaving across pages, which painter's order requires).

**2. A flush per interleaved particle.** `gfx_batch` v1.1 kept one prim
run and one sprite set alive between flushes, so the moment a stream
interleaved baked sprites and procedural shapes, the caller had to
`B.flush()` to keep painter's order — the baked module's `M.draw`
flushed on every dirty-flag flip and the `img`/`sprite` shape kinds
flushed before every immediate draw. A fight mixing both particle kinds
turned ~5 draws/frame into one flush per particle.

## The fixes (both layers)

### The atlas — `SpriteLibrary` v1.4 (engine)

Every named image packs into 2048x2048 RGBA pages at load (shelf packer,
tallest first, deterministic by `(h desc, w desc, name)`):

- **1px transparent pad** right+bottom per packed image — the engine
  texture filter is POINT, and the pad keeps the nearest-sample at a
  source-rect edge away from the neighbor's texels.
- `SpriteAsset::atlas` carries the page-local rect; every draw site
  offsets its source into the page (`img`, `img_ex`, `img_sspr`,
  `img_sspr_ex`, `img_sspr_batch`, `img_sspr_batch_buf`, `img_outline`,
  `img_quad` UV remap, the `img_swapped` family, `shatter`, the touch
  overlay). `img_size` still returns native dimensions.
- **Oversize images** (wider/taller than a page) stay standalone
  textures — nothing rejects them.
- **The 3D paths** (`g3d.floor/terrain/planet/billboard`) tile UVs 0..1
  with REPEAT wrap across the WHOLE image, which only a full-size
  texture delivers — they lazily upload a standalone texture from the
  CPU mirror on first 3D use, held for the session.
- **The CPU mirrors stay per-image**, so `get_img_px`, recolor, and the
  pixel APIs are untouched. The palette re-bake maps the mirrors in
  place, then recomposes each dirty page from the mirrors and pushes
  once per page (`UpdateTexture` — no new GL objects mid-frame).
- **Reload** decodes changed files, repacks (rects can shift), recomposes
  the pages, and unloads exactly one wrapper per replaced texture.
- Boot drops from N texture uploads to page-count + standalones (134 →
  4 pages for the field report's set).

The kill switch: `sprite_atlas = false` in `usagi.conf` uploads every
image standalone — the exact pre-atlas GPU shape — for a driver that
hates sub-rect sampling.

### The ordered merge queue — `gfx_batch` v1.3 (game module)

The batcher keeps an **ordered queue** of CPU prim runs + sprite groups
and emits in arrival order:

- Adjacent same-kind runs merge at append; a different kind or sprite
  between them splits them (exactly painter's order).
- Interleaved baked sprites and procedural shapes batch **without any
  flush dance** — `M.draw`'s dirty-flush, `M.procedural`'s pending-flush,
  and the img/sprite shape kinds' pre-draw flush are all gone (the queue
  preserves arrival order natively).
- A flush is only needed before a DIRECT (non-batched) draw
  (`B.text_ex` at non-base sizes, the `spr_ex` index form).
- GPU-twin prim runs stay eager: one pinned fill buffer per kind cannot
  hold two concurrent runs. That only affects the desktop compute path;
  Android (no compute) runs the queue everywhere.

### The diagnostics

The per-second frame summary now reports per-frame **draw calls, engine
batches, and texture binds**:

```
frame avg 16.67ms (...); over-budget 0/60; draws 135/frame (batches 134, binds 37); lua heap 2149 KB
```

A draw-call/bind explosion is diagnosable from the log alone — the same
channel as the android screen-fit diagnosis (0120).

## Fit contract

| Path | Before | After |
| --- | --- | --- |
| Named-image texture binds/frame | N (one per archetype touched) | ~page-count + draw-order interleaving (134 → 37 measured) |
| Boot texture uploads | N | pages + standalones |
| Mixed prim/sprite streams | one flush per interleave | one draw per kind/group alternation |
| `img_size` / pixel APIs | native | native (unchanged) |
| 3D repeat-wrap textures | per-image upload | lazy per-image upload (unchanged semantics) |
| Kill switch | — | `sprite_atlas = false` |

## Locks

- Pure packer/compositor tests (fit, determinism, padding,
  oversize-standalone, rect placement) — 8 unit tests.
- 5 config tests + 1 input test for the bind override (0152).
- Mapping tests for the touch source (0153).
- The bench harness (`bench-img/`, 1200 sprites across 134 images):
  `many` at the 60fps cap with binds 134 → 37; both games boot and
  render 30s clean through the new queue.

## Deliberately unchanged

- The baked-particles game system itself: `M.attach`/`M.draw` semantics,
  manifest format, bake tooling. The engine layers stopped lying to it.
- Desktop compute paths (GPU twins) behavior.
- `InputSource::Keyboard`/`Gamepad` detection order (gamepad wins ties).
