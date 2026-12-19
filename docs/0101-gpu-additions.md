# GPU Additions — What To Add To Push The GPU (Verdicts)

Status: Finished (record only) - Maintainers. Last reviewed: v2.3.0

Answers the "what to add to push the GPU" list and the follow-up question
"should we add the other CPU equivalent APIs?". Base: v2.3.0 (`09dd428`).
Companion docs: `0100-gpu-improvements.md` (platform plans, the two claim
verifications), `0102-wgpu-feasibility.md` (WebGPU feasibility).

## Contents

- [The verdict table](#the-verdict-table)
- [Why no engine code was needed](#why-no-engine-code-was-needed)
- [Engine-level additions that WERE justified](#engine-level-additions-that-were-justified)
- [CPU-equivalent APIs: the question answered](#cpu-equivalent-apis-the-question-answered)
- [Recipes (no new API required)](#recipes-no-new-api-required)

## The verdict table

| Suggested addition | Verdict | Why |
| --- | --- | --- |
| 1. Real shadows from compute (occluder edges -> shadow quads via `gpu_tris_fill_draw`) | **EXAMPLE, not engine code** | Every piece exists: the compute surface, SSBOs, and `gfx.gpu_tris_fill_draw`. The work is a shader + an example. Fold it into a follow-up demo (candidate: the HD-2D scene) once P1/P2 land, so the same example runs on Android. |
| 2. Compute lightmap (hundreds of lights through a wall grid, written to an image) | **EXAMPLE, not engine code** | `image_bind` + `compute_dispatch` + `gfx.img` is exactly the petri demo's present path, already proven end to end on llvmpipe. The six-light cap is a limit of the POST-SHADER example, not of the engine — the lightmap recipe sidesteps it without touching the API. |
| 3. Particles that react to the scene (solid-tile grid in an SSBO) | **EXAMPLE, not engine code** | `ssbo_write` once + the sim reading the grid — pure content work. |
| 4. Huge sprite fields (`gpu_sspr_draw`) | **ALREADY SHIPPED** | The API exists and is smoke-covered by the bunnymark. The real upgrade is per-instance data (rotation/scale/tint/alpha columns) — that is `0100-gpu-improvements.md` P4. |
| 5. Heavier simulations (fluid, sand, boids, n-body with workgroup shared memory) | **EXAMPLE, not engine code** | The petri dish is the first entry in this tier (emergent chemistry at ~920k cell-updates/frame). Shared-memory tiling and bitonic sorts are shader-level techniques; the API already admits them. |

## Why no engine code was needed

The v2.3.0 surface was designed as a complete compute story — state
(SSBOs), programs, dispatch, barriers, and now image output — and every
suggestion above is content that rides it. Building engine APIs for them
would have been scope without a caller. The petri demo was written as the
proof: it uses ONLY shipped APIs and pushed through a real engine bug on
the way (the silent uniform-type trap, fixed in the same patch).

## Engine-level additions that WERE justified

One addition shipped this round, found by building the crazy demo:

- **`compute_uniform` GL error surfacing** — a float driven onto an `int`
  uniform made every dispatch fail with GL_INVALID_OPERATION while the game
  saw nothing (the petri dish stayed pristine through 60 frames). The
  engine now drains the sticky GL error flag before the set and checks
  after: a failed uniform surfaces as a catchable Lua error naming the
  uniform and the likely fix. Two `glGetError` calls per uniform set, no
  hot-path cost elsewhere.

The rest of the engine-level queue lives in `0100-gpu-improvements.md` (P1-P6),
risk-classified, with P3 (queried capability limits) the next low-risk
step.

## CPU-equivalent APIs: the question answered

**No.** The CPU twins that matter exist (`gfx.pxs` / `gfx.lines` /
`gfx.rects_fill` / `gfx.circs_fill` / `gfx.tris_fill` / `sspr_batch_buf`
mirror the GPU family row-for-row — that IS the sync contract, documented
and smoke-covered). The two GPU-only entries are GPU-only on purpose:

- `gpu_points_draw` reads raw 0..1 float colors bypassing the palette. A
  CPU twin would need a raw-color pixel draw that ignores the palette — a
  new concept with no caller: games whose colors are computed live are GPU
  sims (they never iterate per-particle in Lua), and CPU games use palette
  slots. The measured reason reinforces it: on LuaJIT the plain per-call
  loop is so cheap that a table batch already loses to it
  (`USAGI_OPTIMIZATION_PLAN.md` section 1) — a per-particle raw-color CPU
  path would be slower still.
- The compute/SSBO/image calls themselves have no CPU twin because their
  contract IS "this runs where the CPU cannot".

The honest CPU story is what every example already does: `gpu_caps().compute`
branch, CPU fallback with the batch calls, GPU path when available. Keep
that pattern; do not grow it.

## Recipes (no new API required)

Short versions to build on (each is one compute shader + a few Lua calls):

- **Lightmap with occlusion:** pack lights into an SSBO (`x, y, radius,
  intensity, r, g, b` per light, hundreds fit), pack the solid-tile grid
  once with `ssbo_write`, dispatch one thread per tile: march toward each
  light through the grid, accumulate into an image via
  `gfx.image_bind(..., "read_write")`, draw with `gfx.img` as a darkness
  overlay (alpha-blended), optionally let the post shader bloom the lit
  pixels. Removes the six-uniform light cap permanently.
- **Real shadows:** for each occluder edge, emit a shadow quad's two
  tangent directions in compute, write the quads as `gpu_tris_fill_draw`
  rows (the winding fix makes order free), one draw call per frame.
- **Scene-reactive rain/embers:** solid-tile grid SSBO (recipe 2 of the
  list) + a couple of `ssbo_write` updates when doors open/close; the
  simulation shaders read the grid like any buffer.
- **Grid sims** (falling sand, fluid, the reaction dish): the petri
  structure is the template — SSBO ping-pong by handle swap, a present
  dispatch through image binding, the brush as a uniform.
- **Boids/n-body with shared memory:** `shared` arrays +
  `barrier()` in the shader, workgroups sized from
  `gfx.gpu_caps().compute_group`; transparent sorts via a GPU bitonic pass
  whose output feeds the SSBO draw order (draws follow buffer order).
