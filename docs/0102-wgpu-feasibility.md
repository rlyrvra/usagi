# WebGPU For Usagi — Feasibility, Evaluation, Phased Plan

Status: Finished (record only) - Maintainers. Last reviewed: v2.3.0

The question: is a WebGPU path for usagi realistically possible, stable,
and maintainable? Base: v2.3.0 (`09dd428`), sola-raylib `f503547`. Verdict
up front, evaluation and the phased plan after, and the triggers that
would actually start it.

## Contents

- [Verdict](#verdict)
- [Why WebGPU matters to this engine](#why-webgpu-matters-to-this-engine)
- [Evaluation 1: raygpu](#evaluation-1-raygpu)
- [Evaluation 2: wgpu / wgpu-native](#evaluation-2-wgpu--wgpu-native)
- [What a second backend would actually take](#what-a-second-backend-would-actually-take)
- [Phased plan](#phased-plan)
- [Triggers](#triggers)
- [Maintenance budget](#maintenance-budget)

## Verdict

**Plan only; do not build it now.** WebGPU compute is the one road that
extends the GPU surface to macOS (GL capped at 4.1) and the web (WebGL2
has no compute) — strategically the right long-term target, and the
engine's GPU surface maps onto it almost one-to-one (SSBOs, image
load/store, workgroup dispatch all exist in WebGPU with better minimums).
But it is a second-renderer project behind a fork that today is entirely
GL-shaped, and the candidate foundations are not yet stable enough to
bet the engine's build matrix on. The plan below is written so that WHEN
the triggers fire, the work starts from this document instead of from
zero. See `0100-gpu-improvements.md` P1 first: Android GLES 3.1 compute
delivers compute-on-phones for a fraction of this cost.

## Why WebGPU matters to this engine

| Platform | Today | With WebGPU |
| --- | --- | --- |
| macOS | post shader + CPU batches (GL 4.1 cap) | compute + SSBO draws + image binding |
| Web | post shader + CPU batches (WebGL2) | compute — the petri dish, the galaxy, the lightmaps, all in the browser |
| Windows / Linux | GL 4.3 | unchanged (GL 4.3 stays the shipping default; WebGPU would be opt-in) |

WebGPU minimums are comfortably above the GPU surface's constants: at
least 8 storage bindings per stage, at least 8 storage textures, 64 KiB
workgroup shared memory, compute dispatch counts in the thousands — every
GL 4.3-minimum assumption holds or improves. The GPU batch family's
vertex-pull construction translates directly (read storage buffer in the
vertex stage — WebGPU supports vertex-stage storage reads).

## Evaluation 1: raygpu

`manuel5975p/raygpu` — C99, raylib-like API, evaluated 2026-12.

- Backends: Vulkan via WGVK, Metal, DirectX, desktop OpenGL through Dawn,
  WebGPU through Emscripten. Compute yes (WGSL, with GLSL translation as
  an optional input).
- Maturity: ~187 stars, 910 commits, effectively a fast-moving
  single-maintainer project. No Rust binding (Python only).
- Caveats that matter here: Vulkan and WebGPU are mutually exclusive build
  options; a pipeline-object model rather than raylib's shader-object
  model; "not as lightweight and ubiquitous as OpenGL"; platforms at
  GLES 3+.

Assessment: the most promising raylib-shaped road to WebGPU, and its
API surface (InitWindow/BeginDrawing/DrawText...) would make the sola
fork's port mechanical in places. But: one maintainer's speed is not a
foundation for a build matrix that must ship Windows, macOS, Linux,
Android, and web — usagi would inherit every upstream churn of a 0.x
project inside its own release cadence. The GLSL-translation input is
attractive (the engine's `.cs` shaders could ride it) but it is optional
and unproven at the fidelity usagi's compute examples need.

**Verdict: watch, do not build on.** Re-evaluate at a 1.0 with compute +
texture interop stable (the trigger list below).

## Evaluation 2: wgpu / wgpu-native

`wgpu` (gfx-rs) is the mature Rust implementation (Vulkan/Metal/DX12/GL
native, WebGPU on the web, Naga shader translation). Strengths: Rust
(usagi's language), real maintainership, used in production across the
ecosystem; Naga can ingest GLSL — the `.cs` shaders might translate.

Costs: `wgpu-native`/`wgpu-core` as a C-ABI dependency inside a
raylib-shaped build, or `sola-wgpu` as a NEW fork module instead of a
raylib change — either way a second renderer beside raylib, not a patch
to it. Surface/window handling differs per platform; the web story needs
the `web-sys` path, not emscripten, which cuts against the engine's
current web toolchain (emscripten + pthreads + COOP/COEP, all built in
v2.2.x-v2.3.0). Naga's GLSL frontend covers the subset the compute
shaders need, but each example shader needs its own CI leg.

**Verdict: the technically stronger foundation, the bigger integration
bill.** Only worth starting if a game-class need for web/macOS compute
exists — the trigger list.

## What a second backend would actually take

The engine's GL surface (the part that would need a wgpu twin):

1. `gpu_caps` -> `Adapter`/`Limits`/`Features` probe. Direct mapping.
2. `compute_load/uniform/dispatch/unload` -> pipeline + bindgroup +
   pass. Direct mapping; uniforms become a uniform buffer write per
   dispatch (an internal buffer the fork manages; the Lua surface can
   stay `compute_uniform(name, value)` with a per-program buffer layout
   built from the shader reflection).
3. `ssbo_create/write/read/copy` -> storage buffers. Direct; `ssbo_read`
   maps to a staging-buffer map (async — the API's sync contract needs an
   internal fence wait).
4. Image binding -> storage textures. Direct; formats map (rgba8/r32...).
5. `gpu_points_draw` and the stock batch family -> render pipelines with
   vertex-pull from storage buffers. Direct; the palette becomes a uniform
   buffer (224 slots fits WebGPU's uniform limits).
6. The rlgl draw stack (quad batches, vb.rs, textures, the post shader)
   — the REAL cost. Two options:
   a. **Hybrid (recommended):** raylib keeps drawing; wgpu handles ONLY
      the compute + GPU-family surface, sharing textures via interop.
      Texture sharing across GL/WGPU is possible (external memory /
      texture reinterpretation) but is the classic platform-specific
      minefield (wgpu's GL interop is experimental).
   b. **Full port:** everything under wgpu — a second engine's worth of
      work and a permanent dual-maintenance burden.

The honest read: option (a) lives or dies on GL-WGPU texture interop, and
option (b) is a rewrite. Neither is a patch round.

## Phased plan

- **Phase 0 (now):** GL 4.3 remains the compute story; Android ES 3.1
  compute (`0100-gpu-improvements.md` P1) extends it to phones for ~a fork
  patch's cost. Nothing WebGPU.
- **Phase 1 (watch):** track raygpu releases (compute + texture interop +
  1.0), wgpu GL-interop stabilization, and WebGPU availability in iOS
  Safari (the last real gap for web compute). Re-evaluate quarterly.
- **Phase 2 (experiment, only on a trigger):** a `sola-wgpu` spike branch
  that implements ONLY the compute surface (caps, compute, ssbo, image
  binding) against wgpu-native on desktop, using Naga's GLSL frontend so
  the existing `.cs` files run unmodified. Success metric: the petri smoke
  trio passes on a wgpu backend without shader edits.
- **Phase 3 (productize, only if Phase 2 holds):** the GPU batch family,
  then the `_wgsl` shader-variant convention mirroring `_es`, then the web
  target through `web-sys` (a new shell, since the emscripten shell
  assumes GL). The GL 4.3 path stays the default everywhere; `backend`
  gains `"webgpu"`.
- **Never (unless a game demands it):** a full raylib replacement. The
  draw stack stays raylib on every platform that has GL.

## Triggers

Any ONE of these starts Phase 2:

1. raygpu ships a stable compute + texture-interop API and keeps it for
   two consecutive releases.
2. wgpu's GL interop leaves experimental status (or a usagi game needs
   macOS compute badly enough to accept a wgpu-only compute surface
   without texture interop — writing results through readback or a
   blit pipeline).
3. WebGPU lands on iOS Safari AND a real game wants browser compute.
4. Apple lifts the macOS GL cap (never filed, always hoped for — listed
   for completeness; do not plan around it).

## Maintenance budget

Estimates for Phase 2+3, in engineer-days: spike 3-5, GPU-family parity
10-15, web shell 5-8, CI matrix growth (mac + wgpu + web legs) ongoing
~10-15% of engine CI time. The fork's perf discipline (bench harness,
smoke trio) transfers directly — the smokes are backend-agnostic by
design, which is exactly why they must stay green before any of this
starts.
