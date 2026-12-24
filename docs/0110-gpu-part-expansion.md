# 0110 — GPU particle expansion: the design record, the two unbuilt pieces, and the Android compute plan

Status: Active — Maintainers + Contributors. Written for v3.0.0 (patch 0110,
the `gpu_part_expansion` commit).

Scope: the shader particle pool (`gfx.gpu_part_*`, `src/core/api/gfx/particles.rs`
v2.0). The expansion itself (multiple pools, per-pool blend and time scale,
spawn helpers, movable attractors, turbulence, easing) landed in patch 0110 —
this page is the record the code points at: the v2 record layout, the two
DESIGNED-NOT-BUILT pieces (sprite particles, 4-stop color gradients), and the
plan that carries the pool onto Android compute (rides docs/0100 P1) and the
base path onto web.

## Contents

- [What landed in v2 (patch 0110)](#what-landed-in-v2-patch-0110)
- [The v2 kin record](#the-v2-kin-record)
- [Designed, not built: sprite particles](#designed-not-built-sprite-particles)
- [Designed, not built: 4-stop color gradients](#designed-not-built-4-stop-color-gradients)
- [Android compute plan (GLES 3.1)](#android-compute-plan-gles-31)
- [Web plan (WebGL2, base path only)](#web-plan-webgl2-base-path-only)
- [Out of scope, on purpose](#out-of-scope-on-purpose)
- [Verification gates](#verification-gates)

## What landed in v2 (patch 0110)

The proposal's v2 surface, with the closed-form vertex-shader core untouched:

| Piece | Surface | Mechanism |
| --- | --- | --- |
| Multiple pools | `gpu_part_init` returns a 1-based handle; up to 8 live; every other call takes a trailing optional handle defaulting to the pool init'd last | a pool registry (`Vec<Option<Pool>>`, freed slots reused so handles stay compact); `gpu_part_free` holes the handle and unloads the GL objects — the old replace-on-init behavior is gone |
| Per-pool blend | `{ blend = "add" }` init opt | `rlSetBlendMode` in, `RL_BLEND_ALPHA` back out after the draw — raylib's own draws rest untouched |
| Per-pool time scale | `{ time_scale = n }`, `gpu_part_time_scale(scale, pool?)` | the closed-form integration reads a per-pool `u_tscale` (age = (u_time − birth) · scale); 0 freezes (hitstop), 0.5 slow-mo; the attractor dispatch steps scaled dt too — a frozen pool's count provably stops decaying |
| Spawn helpers | `count`, `angle`/`spread` cones, `speed` (number or `{min,max}`), `life` range jitter, `delay` | count clones a spec and sweeps the cone evenly; speed derives the velocity; delay rides the record's slot 24 and is consumed at spawn (birth = now + delay, then zeroed) — the shader's `age < 0` dead-check holds the particle invisible until its clock. A 500-particle burst is one call |
| Movable attractors | `gpu_part_attractor` returns a stable id; `gpu_part_attractor_set(id, ...)` re-aims; `gpu_part_attractor_remove(id)` holes | follow the cursor without rebuilding; at most 8 fields at once, unchanged; the dispatch uploads only the alive entries |
| Turbulence | per-particle `turb` / `turb_freq` (slot 22 randomized at spawn when turb is on) | a stateless sine swirl keyed on age + seed, ramped in over the first quarter of life — still no per-frame CPU |
| Easing | `ease` = 0 linear / 1 smoothstep / 2 ease-out / 3 ease-in | applies to the size/rot/color/alpha lerps |

Example: `examples/gpu/gpu_part_expansion` (dust behind, additive sparks in
front, a frozen pool, a mouse-following attractor via `set`).
`USAGI_GPUPART2_SMOKE=1` verifies counts, the freeze, the id contract and
`free`; 6 new pure-parser tests lock the v2 kin tail, the burst cone sweep,
the life ranges, the guards, the init opts and the range parser.

## The v2 kin record

One particle = 28 f32s (7 vec4s) in the kin attribute buffer (the same layout
is the canonical Lua→Rust record):

```
slot  0-1   x0, y0            spawn position (game px)
slot  2-3   birth, life       clock stamps (engine clock, seconds)
slot  4-5   vx0, vy0          initial velocity (px/s)
slot  6-7   ax, ay            acceleration (px/s²)
slot  8     drag              linear drag k (1/s); 0 = none
slot  9-10  size0, size1      size lerp endpoints (px)
slot 11-12  rot0, rot1        rotation lerp endpoints (rad)
slot 13-14  color_from, to    palette slots mixed over life
slot 15     shape             0 square / 1 disc / 2 ring / 3 spark
slot 16-17  alpha_from, to    alpha lerp endpoints
slot 18     ring_w            ring stroke width (px)
slot 19     flicker           flicker strength
slot 20-21  turb, turb_freq   turbulence strength + frequency
slot 22     seed              per-particle random (spawn-time)
slot 23     ease              0 linear / 1 smoothstep / 2 out / 3 in
slot 24     delay             CONSUMED at spawn (birth += delay, slot zeroed)
slot 25-27  pad               reserved for the designs below
```

The VS declares locations 0..6 kin (divisor 1) + 7 corner (divisor 0). The
compute params SSBO prefix (the attractor dispatch's input) is unchanged by
v2 — the displacement SSBO stays `(dx, dy, dvx, dvy)` per particle.

## Designed, not built: sprite particles

The proposal's #1: shapes stop at square/disc/ring/spark, so a spec should
take a source rect from the sheet — smoke, leaves and debris all need it.
Design (fits the existing pool with one record extension and one draw-path
branch):

- **Record**: the `shape` slot grows id 4 = `sprite`; slots 25-28 carry
  `sx, sy, sw, sh` (the sheet source rect, px). KIN_FLOATS 28 → 32
  (8 vec4s) — the VS gains location 7 for the rect (corner stays location 8),
  or the rect rides a second attribute slot if the implementation prefers
  keeping 7 vec4s + corner. The compute params SSBO prefix is unchanged
  (sprite fields are draw-side only).
- **Texture**: one pool = ONE texture. `gpu_part_init(cap, { sheet = "name" })`
  registers the pool against a named image (default: the sprite sheet, the
  same texture `gfx.spr` samples). `gpu_part_draw(pool)` binds that pool's
  texture for its draw and restores the default — the same bind/restore
  contract the SSBO batch family (`gpu_sspr_draw`) uses. Multi-texture
  particle art = separate pools (which v2's multiple-pools surface makes
  cheap).
- **Corner mapping**: the static corner attribute (0..3) currently feeds the
  procedural quad expansion; in sprite mode it feeds UV selection instead:
  `uv = uv0 + corner_uv * (sw, sh) / tex_size`. Rotation pivots at the
  particle position (the same pivot the square uses). Size scales the dest
  rect (`sw·size, sh·size`); `spark` stretching does not apply (shape 4
  ignores it).
- **Palette**: the color mix (slots 13-14) TINTS the sampled region — the
  same multiply the batch family bakes into its programs, so palette themes
  and `palette_swap` compose with sprite particles for free. A spec that
  wants the art's own colors passes the white slot (0) for both endpoints.
- **Parser**: `parse_spec` accepts `sx/sy/sw/sh` (numbers, required for
  shape 4 — a sprite spec without a rect errors at spawn time, catchable,
  naming the pool and the slot); the batch plural (`gpu_part_spawns`) gains
  nothing — the fields ride the same entry table.
- **Cost**: no new draw calls (one instanced call per pool, unchanged); the
  VS grows one attribute read + one uv compute. The 100k cap survives
  (96 → 128 B/particle attribute storage; the GL 4.3 16 MB minimum SSBO
  budget still clears 100k with the compute buffers included).

## Designed, not built: 4-stop color gradients

The proposal's "3 or 4 color stops + an easing option" — easing landed in
v2; the stops are the leftover. Design:

- **Record**: `color_from` / `color_to` stay for back-compat (two slots
  lerped linearly). The two pad slots 25-26 become `color_mid1`,
  `color_mid2` (palette slots) and slot 27 splits into two 2-bit stop
  encodings... — too clever. The honest layout: KIN_FLOATS 28 → 32 together
  with the sprite design above (slots 25-27 = `color_mid1`, `color_mid2`,
  `mid_t`; the second stop is the implicit endpoint). A pool whose specs
  never set the mid slots pays exactly what it paid before (the VS branch on
  a `grad` flag reusing the shape slot's high bit is NOT worth the opaque
  encoding — a dedicated `grad` float slot 28 in the 32-float record keeps
  the shader branch simple).
- **Evaluation** (VS): with `grad` set, the normalized age picks the
  segment: `c = mix(c0, c1, smoothstep over [0, mid_t])` then
  `mix(c1-or-c2 chain...)` — piecewise-linear over the three segments
  [0, mid_t], [mid_t, 1] with two mids, or the two-stop path when unset.
  The palette slot → resolved-color lookup is the existing two-slot table
  access pattern, extended to four slots.
- **Parser**: spec fields `color_mid1`, `color_mid2`, `mid_t` (defaults:
  unset → two-stop behavior identical to today; `mid_t` default 0.5).
- **Fire argument**: a 4-stop lerp (orange → yellow → red → dark smoke) is
  what makes fire read as fire; the two-stop straight mix is the current
  flat look.

Both designs ride ONE kin-record revision (28 → 32 f32s) — they should land
together in one patch to avoid two layout bumps.

## Android compute plan (GLES 3.1)

Today the pool is desktop-only: Android/web/`gles` stub every `gpu_part_*`
call into a catchable error and `gfx.gpu_caps().particles` is false. The
plan carries the FULL pool (draw + attractor compute) onto Android by riding
docs/0100 P1 (compute on GLES 3.1) — the pool needs no GL work of its own
beyond a shader variant, because everything it touches is what P1 already
unblocks.

Prerequisite: P1 steps 1-4 land (the fork requests an ES 3.1 context with
the ES 2.0 fallback, the glad loader gains the compute/SSBO entry points,
rlgl's `GRAPHICS_API_OPENGL_43` gates widen to the ES3.1 define, the build
script emits `has_compute` for the Android target and `backend_name()`
reports `"gles31"`). None of those touch particles.rs.

Then particles.rs, in order:

1. **The `_es` draw-shader variant** (P1 step 5's convention, applied to the
   pool): `particle_vs` gains an ES variant — `#version 310 es` +
   `precision highp float;` — preferred when `backend_name()` starts with
   `"gles"`, falling back to... nothing: on an ES 3.1 context the pool
   requires the 310 header (ES 2.0 stays stubbed, see step 4). The GLSL body
   itself needs no edits: instanced attributes (`vertexAttribDivisor`) and
   `gl_InstanceID` are core at ES 3.0+, dynamic uniform-array indexing is
   core at ES 3.0, and the palette texture + sheet bind are plain texture
   units. The compute displacement variant mirrors it
   (`#version 310 es` + the same SSBO block — SSBOs are ES 3.1 core).
2. **The cfg gates widen**: the stub bodies key off
   `target_os = "android"` / `feature = "gles"`. They become
   `#[cfg(not(has_compute))]` on Android — i.e., the real bodies compile
   wherever `has_compute` is true, desktop or Android alike. The existing
   `compute_available_raw()` NULL-pointer probe is the runtime gate: an ES
   2.0 fallback context loads no `glDispatchCompute` → the pool stubs exactly
   like today, zero extra code (P1 step 4's contract).
3. **The caps check**: ES 3.1's minimum SSBO binding count is 4 (desktop 4.3
   guarantees 8) — the pool uses exactly one SSBO binding (the displacement
   buffer, `binding = 1`), so no cap change. `MAX_CAP` (100k) re-validated
   on-device: 128 B/particle attribute storage + 64 B/particle compute
   buffer against the queried `GL_MAX_SHADER_STORAGE_BLOCK_SIZE` (ES 3.1
   minimum 16 MiB — 100k clears it with the same margin as desktop).
   `MAX_DT` (0.1 s) already clamps the integration step.
4. **The fallback ladder stays**: ES 2.0 context (Android Go, old GPUs) →
   `gpu_caps().particles` false, catchable errors naming the backend — the
   v1 contract, unchanged. No Lua surface change anywhere.
5. **Probe rows**: the android probe gains `gpu_part` rows (init/spawn/draw
   count/time-scale freeze/attractor id contract) gated on
   `gfx.gpu_caps().particles`, skipped with the existing skip semantics on
   ES 2.0 devices — the same gate pattern the compute rows use.
6. **Verification**: llvmpipe implements GLES 3.1 — a desktop `gles31` build
   with an EGL surfaceless context validates the loader + both shader
   variants headlessly (the smoke trio: `USAGI_GPUPART_SMOKE=1`,
   `USAGI_GPUPART2_SMOKE=1`, the expansion example), then the Android 14 +
   13 Go devices validate the context request and the probe rows (0100 P1
   step 7's rig).

## Web plan (WebGL2, base path only)

WebGL2 (= ES 3.0) has instancing, VAOs, and `gl_InstanceID` — the BASE pool
(no attractors; compute does not exist on WebGL2) runs with the same `_es`
vertex-shader variant. Steps: the `gles`/emscripten stub gates split so the
base draw path compiles for web while the attractor layer stays stubbed
(catchable error naming the backend, like today); `gpu_caps().particles`
becomes true on WebGL2 with `attractors` false. The palette/sheet textures
and the blend-mode restore are all WebGL2-safe. Not planned: SSBO anything
on web.

## Out of scope, on purpose

- **Particle collision** (the proposal's skip): breaks the closed-form
  motion (position-dependent forces cannot bake into the closed form) and
  belongs in the compute path — a per-particle tile-lookup in the attractor
  dispatch is the eventual shape, after P1 lands and the displacement SSBO
  proves itself on device. Not designed here.
- **CPU fallback parity** for the GPU-only features (turbulence, attractors):
  dandelion keeps its CPU twin for the base motion; the GPU-only layers stay
  GPU-only, degraded gracefully by the existing contract.
- **Per-pool post shaders / soft particles**: belongs with the per-sprite
  materials plan (docs/0100 P5), not the pool.

## Verification gates

- Headless (desktop, both flavors): the 864-line suite's particle block —
  the v2 parser tests (kin tail, cone sweep, ranges, guards, opts) plus
  `USAGI_GPUPART2_SMOKE` — stays green through any of the above.
- Render-verified: the expansion example's frame (dust behind the player,
  additive sparks in front, frozen pool, cursor attractor).
- On-device: the probe's new `gpu_part` rows green on Android 14 + 13 Go
  (ES 3.1), skipped-clean on an ES 2.0 device.
