# GPU Petri

A reaction-diffusion garden that lives entirely inside the GPU. Two SSBOs
hold a 320x180 Gray-Scott chemistry grid (u, v per cell); every frame the
game runs `STEPS` reaction dispatches ping-ponging the two buffers — the
state never touches the CPU — then one present dispatch that colour-maps
the state straight into the named image `sprites/board.png` through an
image unit (`gfx.image_bind` / `imageStore`). `gfx.img("board")` draws it.

Built only from the v2.3.0 GPU surface:

- `gfx.ssbo_create` / `ssbo_write` / `ssbo_read` — the grid and the smoke's
  readback probe
- `gfx.compute_load` / `compute_uniform` / `compute_dispatch` — the reaction
  (x steps per frame) and the present pass
- `gfx.image_bind` / `image_unbind` — the image-unit write path
  (`imageStore` into a live engine texture)
- the engine's automatic inter-dispatch barriers — the ping-pong is a Lua
  handle swap, never a copy, never a readback

Controls: mouse LEFT paints, RIGHT erases; BTN1 (Z) cycles the Gray-Scott
preset (coral / mitosis / fingerprint / worms / waves), BTN2 (X) palettes,
BTN3 (C) the white-hot core, BTN4 (V) re-seeds, BTN5 (Q) clears the dish.

`USAGI_PETRI_SMOKE=1` runs the headless self-test used by DEVELOPING.md's
xvfb + llvmpipe recipe: fixed seeds, a scripted brush stroke at cell
(40,40), then assertions — the state readback shows the reaction ran, the
painted corner landed where the grid mapping says it must (pins the
imageStore row order), and the dish rasterized. Prints `PETRI-SMOKE` lines
and quits.

## Why this demo exists

Gray-Scott is emergent chemistry: every cell is a tiny ODE whose neighbours
feed back through diffusion. At 320x180 x 8 steps per frame that is
~920,000 cell-updates per frame — work the CPU could only do in Lua at a
few fps, the GPU does inside the frame budget while Lua spends its time on
~30 engine crossings. It is the "crazy" tier the compute surface was built
for, and it composes with the rest of the family: the reaction state can
drive `gpu_points_draw` particles, and the post shader runs on top of the
result.

## What becomes POSSIBLE once the GPU_IMPROVEMENTS.md plans land

The demo is deliberately only built from what v2.3.0 ships. The plans in
`docs/GPU_IMPROVEMENTS.md` (this repo's roadmap for the GPU surface) unlock
the next tiers:

- **Screen-bound compute post-processing** (`bind the render target` plan):
  the present pass today writes a named image and `gfx.img` overlays it.
  With the RT exposed to image units, the same reaction grid could distort
  and re-grade the finished frame — full-screen compute post without a
  fragment shader.
- **Android compute (GLES 3.1 plan)**: the same reaction/present pair runs
  unchanged on a phone; only the context request and the glad loader in the
  sola-raylib fork move. The demo's `gpu_caps().compute` branch already
  carries the platform split.
- **More image units / SSBO bindings queried from the driver** (capability
  plan): today the API guarantees the GL 4.3 minimum (8 / 8); a queried
  `gpu_caps()` lets dishes chain multiple overlays (lightmap + distortion +
  palette) in one dispatch.
- **`ssbo_copy` ping-pong**: today's handle swap is already copy-free; the
  explicit copy path enables triple-buffered sims where one history step
  matters (second-order PDEs, wave equations).
- **Per-instance sprite data** (`gpu_sspr_draw` SSBO extension plan): the
  chemical field could displace/colour sprites — grass reacting to the
  reaction front, crowds painted by the brush.

Performance habits this demo follows (they generalize):

- never `ssbo_read` in the per-frame loop — the smoke only reads back in
  its self-test, once
- keep state in the ping-pong pair; the CPU only ever produces seeds and
  presets
- size workgroups from `gfx.gpu_caps().compute_group` (256 here matches
  `layout(local_size_x = 256)`)
- the uniform surface sends floats — declare `float`/`vecN` uniforms; an
  `int` uniform now fails loudly at `compute_uniform` (GL error surfaced by
  the engine) instead of silently dispatching nothing
