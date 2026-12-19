# GPU Improvements — Maximal Platform Compatibility Plan

Status: Semi-Active - Maintainers. Last reviewed: v2.4.1

Scope: the GPU surface (`gfx.gpu_caps`, the compute API, the SSBO batch
draw family, image binding) and what it takes to push it onto every
platform the fork ships. Base: `rlyrvra/usagi@feature` = v2.3.0 (`09dd428`),
`rlyrvra/sola-raylib@main` = `f503547`. Risk classes: **[low]** easy win,
**[mid]** easy win but some restructure, **[high]** can break stuff but
worth it long-run.

## Contents

- [Verification of the two planning claims](#verification-of-the-two-planning-claims)
  - [Claim 1: shader_set vs compute family](#claim-1-shader_set-vs-compute-family)
  - [Claim 2: per-sprite shaders](#claim-2-per-sprite-shaders)
  - [The capability-gating design ("backend string gates the functions")](#the-capability-gating-design-backend-string-gates-the-functions)
- [Current platform matrix](#current-platform-matrix)
- [Plans](#plans)
  - [P1. Compute on Android (GLES 3.1)](#p1-compute-on-android-gles-31-mid)
  - [P2. Screen-bound compute post-processing](#p2-screen-bound-compute-post-processing-high)
  - [P3. Queried capability limits in gpu_caps](#p3-queried-capability-limits-in-gpu_caps-low)
  - [P4. Per-instance sprite data on the SSBO sprite draw](#p4-per-instance-sprite-data-on-the-ssbo-sprite-draw-mid)
  - [P5. True per-sprite materials (normal maps, emissive)](#p5-true-per-sprite-materials-normal-maps-emissive-high)
  - [P6. WebGPU (wgpu / raygpu)](#p6-webgpu-wgpu--raygpu-high)
- [Platform caveats at a glance](#platform-caveats-at-a-glance)
- [Guardrails](#guardrails)

## Verification of the two planning claims

Both claims were verified line by line against the v2.3.0 code. Verdicts
first, evidence after.

### Claim 1: shader_set vs compute family

**Verdict: every checkable row of the table is TRUE. No correction needed.**

| Claim | Verdict | Evidence |
| --- | --- | --- |
| Post shader = one fragment shader run once per output pixel, at the very end when the frame is blitted | TRUE | `src/core/shader.rs` v4.1 header; `src/session/frame.rs` `blit_and_overlay` wraps the RT draw in `begin_shader_mode` after `_draw` |
| Post uniforms are queued and flushed once per frame | TRUE | `ShaderManager::queue_uniform` / `apply_pending` drains once per frame after `_draw` (`src/core/shader.rs`) |
| `shader_set(nil)` clears it; only one can be active | TRUE | `ShaderManager.active: Option<Active>`, `pending_shader: Option<Option<String>>` |
| Compute runs the moment `compute_dispatch` is called inside `_draw` | TRUE | `dispatch_groups` -> `rlComputeShaderDispatch` immediately, barriers around it (`src/core/api/gfx/gpu.rs`) |
| Compute reads big SSBOs and bound images; uniforms are per-program state set before each dispatch | TRUE | same file; `compute_uniform` binds, sets, restores per call |
| `compute_unload` frees a program like `ssbo_unload` frees a buffer; many programs allowed | TRUE | `GpuProgram` / `Ssbo` userdata, zero-on-unload + GC Drop |
| Post shader runs everywhere with an `_es` variant for web (and Android) | TRUE | `primary_key`/`alt_key` ES fallback; core/shader.rs v4.1 note on Android GLES2 |
| Compute is desktop GL 4.3 only (not macOS or web) | TRUE | `has_compute` cfg + `backend_name()`: macOS stays 3.3 (GL 4.1 cap), Android/web are GLES2/WebGL2, `opengl_43` gate on desktop |
| A dispatch accepts at most 8 SSBOs | TRUE | `parse_ssbo_list` errors past index 7 (GL 4.3 guarantee) |
| There are 8 image units | TRUE | `bind_image` validates units `0..=7` |
| Compute can bind the sprite sheet or named images, but the API doesn't expose the screen | TRUE | `sheet_bind` -> the sheet texture, `image_bind` -> named images only; no RT binding exists |
| Only one post shader, single pass, so no multi-pass mip bloom | TRUE | one `active` shader; one `begin_shader_mode` at the blit |
| "Uniforms can't hold arrays" (the six-light cap's cause) | TRUE on the Lua surface | `ShaderValue` is Float/Vec2/3/4 and `parse_compute_uniform` is number or 2-4 table; GL itself could set arrays but the surface does not expose them |
| Never `ssbo_read` in the per-frame loop (pipeline stall) | TRUE | `rlReadShaderBuffer` -> `glGetBufferSubData`, a synchronous readback |
| `ssbo_copy` for ping-pong buffers | TRUE and now beat by a cheaper pattern | `rlCopyShaderBuffer` exists; `examples/gpu_particles/petri` ping-pongs by swapping the two SSBO handles — zero crossings, zero copies |
| Size workgroups from `gpu_caps().compute_group` / `compute_invocations` | TRUE | both fields are populated from the GL queries on compute-capable targets |
| `gpu_tris_fill_draw`, `gpu_sspr_draw`, `image_bind(..., "read_write")`, `gfx.img` alpha-blends | all exist | `batch_draw!` Tris/Sprs, `bind_image`, and the `img` tint path |

Performance-habit rows ("merge dispatches", "LuaJIT fills via FFI", "bloom
gets expensive on a 4K window because the post shader runs at window
resolution") all match the engine as built. Nothing to fix.

### Claim 2: per-sprite shaders

**Verdict: TRUE, and the design sketch is the right shape for this engine.**

- "The current API has no per-sprite shader; `shader_set` is a single
  post-process pass on the final frame" — TRUE (claim 1's evidence).
- "Per-sprite shaders break batching; one shader per batch call, plus
  per-batch uniforms and textures, is the sensible design" — TRUE, and the
  engine already hoists per-batch state exactly that way (`rlgl.rs`
  `QuadBatch` opens one quad run per batch; `vb.rs` one draw call per
  batch; `gpu_sspr_draw` one instanced call).
- "SSBO of per-instance data indexed in the shader fits this engine's
  style" — TRUE: the whole GPU batch family IS vertex pulling from an SSBO
  with a per-vertex index attribute; per-instance material data is the same
  construction one column over.
- "What you can do today" — all five items verified:
  `spr_swapped`/`img_swapped` exist (`src/core/api/gfx/swap.rs`), the `_ex`
  variants take tint + alpha, `sheet_bind`/`image_bind` + a dispatch edits a
  sprite texture on the GPU (proved end to end by
  `examples/gpu_particles/petri`'s present pass), `gpu_sspr_draw` renders
  instanced fields, and the post shader cannot sample a second texture (no
  API — `ShaderManager` exposes uniforms only).
- "If you add this, build the normal-map + emissive pass first" — agreed,
  slotted as P5 below.

### The capability-gating design ("backend string gates the functions")

The bold claim — "`---@field backend string "gl43" | "gl33" | "gles2" |
"webgl2"` and checks that gate the functions themselves (in-engine) and
their capabilities, so we don't have to support everything, just what a
platform can do" — is **verified doable, and is already half in place**:

- `backend_name()` returns exactly those four strings (`gpu.rs`), and
  `gfx.gpu_caps().gl` reports the context version ("4.5", "3.3", ...).
- Every GPU call gates through `require_compute()`: a runtime probe (glad
  pointer check, belt-and-braces over the compile-time target) that raises
  one catchable Lua error naming the backend and pointing at the CPU
  fallback. A GL33 desktop build cannot dispatch into nothing; a web build
  gets the same message.
- The games' side branches on `gfx.gpu_caps().compute` exactly as designed
  (every GPU example ships a CPU fallback).

What is still missing is granularity beyond the boolean, which P3 (queried
limits) and P1 (Android compute) supply. The design generalizes cleanly:
when Android compute lands, `backend` reports `"gles31"` (name change is
P1's only API-visible move) and the SAME probe pattern gates it — no new
mechanism required.

## Current platform matrix

| Platform | Backend string | Post shader | GPU batch draws | Compute + SSBO | Image binding |
| --- | --- | --- | --- | --- | --- |
| Windows / Linux (GL 4.3+, the fork default) | `gl43` | yes | yes | yes | yes |
| macOS (GL 4.1 cap) | `gl33` | yes | no | no | no |
| Android (raylib pins GLES2) | `gles2` | yes (`_es`) | no | no (P1) | no (P1) |
| Web (WebGL2) | `webgl2` | yes (`_es`) | no | no (P6) | no (P6) |
| Linux `gles` build | `gles2` | yes (`_es`) | no | no | no |

The stub discipline keeps this table cheap: on non-compute targets the same
Lua surface compiles against GL-free stubs, `gpu_caps().compute` is false,
and each GPU call raises the probe error instead of crashing — a game
degrades instead of dying, on every platform, by construction.

## Plans

### P1. Compute on Android (GLES 3.1) [MID]

The single biggest "support as much as possible" win: GLES 3.1 is compute's
ES story (SSBOs, image load/store, workgroups) and ships on every Android
device from ~2015 forward; the fork's Android 14/13 Go test devices both
support it. Nothing in the engine's GL bodies is desktop-specific — the
blockers are the context version, the loader, and the shader version.

Steps, in order:

1. **sola-raylib: request an ES 3.1 context with an ES 2.0 fallback.**
   raylib's Android backend creates the EGL context pinned to client
   version 2 (`rcore_android.c`). Request
   `EGL_CONTEXT_MAJOR_VERSION_KHR = 3, MINOR = 1` first; on
   `EGL_BAD_MATCH`/`EGL_BAD_CONFIG`, fall back to 2.0 exactly as today. The
   fallback MUST stay — Android Go and old GPUs keep booting unchanged.
2. **sola-raylib: glad loader for GLES 3.1.** raylib's glad_gles2 spec only
   loads GLES 2.0 core + extensions. Regenerate (glad2, `--api
   gles2=3.1`) or extend it so `glDispatchCompute`, `glMemoryBarrier`,
   `glBindImageTexture`, `glGetIntegeri_v` and the SSBO entry points are
   loaded. The loader populates them only on a 3.1+ context, which keeps
   the fallback safe.
3. **sola-raylib: rlgl compute gates.** The compute/SSBO functions are `#if
   defined(GRAPHICS_API_OPENGL_43)`; widen to also compile under an ES3.1
   define the fork adds (a new CMake option + define, mirroring how the
   fork already carries GL 4.3 defaults).
4. **usagi: `has_compute` + probe.** The build script emits `has_compute`
   for the Android target once the fork exports the symbols;
   `compute_available_raw()` already treats a NULL `glad_glDispatchCompute`
   as "no compute", so an ES 2.0 fallback context stays compute-less with
   zero extra code. `backend_name()` gains `"gles31"` (reported when the
   probe sees 3.1).
5. **usagi: shader variant convention.** Compute shaders need
   `#version 310 es` on Android. Mirror the post shader's `_es` fallback:
   `gfx.compute_load` prefers `compute/name_es.cs` when the backend is ES,
   falling back to `name.cs`. Two new lines in the VFS read path.
6. **usagi: validate_batch_count / parse_ssbo_list caps.** GL ES 3.1
   guarantees at most 4 SSBO bindings (GL_MAX_SHADER_STORAGE_BUFFER_BINDINGS
   minimum) and 8 image units. Cap the API constants at the queried values
   (P3 supplies the queries); the desktop minimum stays 8.
7. **Tests:** llvmpipe implements GLES 3.1 — a desktop `gles31` build with
   an EGL surfaceless context validates the loader + shaders headlessly
   (same smoke trio: GPU / dandelion / petri), then the Android 14 + 13 Go
   devices validate the context request. The Android probe (v1.4) gains a
   compute row gated the same way.

Risks: the context fallback must keep every existing ES2 game booting
(gated by the same probe, error text unchanged); the ES3.1 loader grows the
binary; some drivers advertise 3.1 without SSBO support (probe
`GL_MAX_SHADER_STORAGE_BUFFER_BINDINGS > 0` before claiming compute).

### P2. Screen-bound compute post-processing [HIGH]

The one capability gap claim 1 found ("the API doesn't expose the screen —
you can't run a full-screen compute post-process"). The honest design is a
ping-pong of two engine render targets, because reading and writing the RT
you are rendering into is undefined feedback:

1. The session owns two RTs (`RT_A`, `RT_B`) at game resolution.
2. `_draw` renders into the current RT as today.
3. After `_draw` (same drain point as the post shader), a new deferred
   queue runs: `gfx.rt_dispatch(prog, groups, 1, 1, {ssbos})` entries
   dispatched with the finished RT bound as an image unit (read) and the
   other RT bound (write), then the RTs swap.
4. The blit samples the latest RT. `gfx.shader_set` post shaders keep
   running after, unchanged, for games that use both.

Cost: `frame.rs` restructure + an RT pool + a new Lua surface; GL 4.3 only;
stub targets compile the no-op. What it unlocks: full-screen compute post
(distortion fields, GPU lightmap composition, the petri dish as a post
effect) with zero fragment-shader plumbing. Ship only after P1 — Android
compute first makes the same demo run everywhere but the desktop.

### P3. Queried capability limits in gpu_caps [LOW]

Small, additive, unblocks P1 and honest gating:

- Query at probe time: `GL_MAX_SHADER_STORAGE_BUFFER_BINDINGS`,
  `GL_MAX_IMAGE_UNITS`, `GL_MAX_COMPUTE_SHARED_MEMORY_SIZE`, and the
  computed-dispatch limits (`GL_MAX_COMPUTE_WORK_GROUP_COUNT` per axis).
- Expose as `gpu_caps` fields (`ssbo_bindings`, `image_units`,
  `compute_shared`, `compute_count`); the stub targets keep zeros.
- `parse_ssbo_list` / `bind_image` cap at the queried values (min 8 stays
  the API contract on GL 4.3; ES 3.1 may report 4).
- meta/gfx.lua stubs gain the fields; README's GPU section documents them.

### P4. Per-instance sprite data on the SSBO sprite draw [MID]

`gpu_sspr_draw` today takes one source rect + tint + alpha per CALL and an
SSBO of `(x, y)` pairs. Additive extension: an optional per-instance
layout — `(x, y, rotation, scale, slot, alpha)` — selected by a stride
argument, with the shader rotating/scaling/tinting per instance (the
2-float layout stays the default, so v2.3.0 callers are untouched).
Unlocks wind-swayed grass, crowds, foliage — the claim's "huge sprite
fields" tier with real per-sprite control. Rotation on the CPU path stays
as is; the SSBO path finally catches up.

### P5. True per-sprite materials (normal maps, emissive) [HIGH]

The claim's "build the normal-map + emissive pass first" design, made
concrete: ONE engine-owned sprite shader with two extra sampler slots
(normal map, emissive map) and a per-instance material index from the P4
SSBO layout; bound per batch call (one shader switch per batch, never per
sprite). Lights as an SSBO (the post shader's six-uniform cap disappears).
Ship behind a `gfx.gpu_material_draw(...)` name after a profile shows a
game needing it — the batching story must never regress (each shader
switch splits the batch; the API is per-BATCH by design).

### P6. WebGPU (wgpu / raygpu) [HIGH]

Covered in its own doc: `0102-wgpu-feasibility.md` (feasibility, the raygpu
evaluation, phased plan, and the triggers for actually doing it). Summary:
strategically attractive (compute on macOS and web), realistically a
second-backend project gated on raygpu/wgpu maturity — not this round.

## Platform caveats at a glance

- **GL 4.3 (desktop Windows/Linux):** everything ships today. macOS cannot
  follow (4.1 cap, no compute) — P6 is the only road there.
- **GLES 3.1 (Android after P1):** minimum 4 SSBO bindings (vs 8), 8 image
  units, `#version 310 es` shaders, and driver variance — probe before
  claiming compute; keep the ES2 fallback context.
- **WebGL2 (web):** no compute, no SSBOs, no image units — the GPU surface
  is post-shader + CPU batches. WebGPU is the only escape (P6).
- **llvmpipe (CI):** full GL 4.5 including compute — the smoke trio runs
  headless on every engine change; the petri smoke pins the imageStore row
  mapping so a driver flipping image rows cannot pass silently.
- **Uniform types:** the Lua surface sends floats — shaders must declare
  float/vecN uniforms. `compute_uniform` now surfaces the GL error naming
  the uniform (the silent 0x502 trap the petri demo hit while being built).

## Guardrails

- Every item lands as upstream-based `git format-patch` patches with the
  smoke trio green on both flavors before shipping; docs keep the
  TOC / no-emoji / one-home-per-fact rules.
- The v2.3.0 API surface does not break: P3 is additive; P4's new SSBO
  layouts are opt-in per call; P1 changes `backend`'s value set additively
  (`"gles31"` joins the list) and keeps `compute` false wherever the probe
  fails; P2 and P5 are new functions, not reshaped ones.
- Each risk-class-[high] item (P2, P5, P6) ships behind its own example +
  smoke first, exactly like the petri demo did for image binding.
