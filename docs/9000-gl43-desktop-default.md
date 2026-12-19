# Decision 9000 — Desktop GL 4.3 as the Default Context

Status: Accepted - Maintainers. Last reviewed: v2.4.1

## Context

Usagi's GPU compute API (`gfx.gpu_*`: compute shaders, SSBOs, image binding)
exists only in rlgl's `GRAPHICS_API_OPENGL_43` configuration —
`rlLoadShader` with `RL_COMPUTE_SHADER`, `rlLoadShaderProgramCompute`,
`rlComputeShaderDispatch`, `rlLoadShaderBuffer` / `rlReadShaderBuffer` /
`rlBindShaderBuffer`, and `rlBindImageTexture` are all `#if defined(GRAPHICS_API_OPENGL_43)`
in rlgl.h. Upstream raylib's CMake default on desktop was OpenGL 3.3, which
compiles the compute pipeline out entirely; getting compute required every
downstream build to opt into a non-default GL version, or the engine's
compute examples to fail at `gfx.gpu_caps()`.

## Choice

`sola-raylib` (the fork's upstream) defaults desktop **Windows and Linux**
builds to OpenGL 4.3 when no explicit GL feature is selected
(`f503547`, `raylib-sys/build.rs`), and adds an explicit `opengl_43` cargo
feature for callers that want to force it elsewhere.

Everything else keeps the per-platform default:

| Target | Context | Why |
| --- | --- | --- |
| Windows / Linux (default) | GL 4.3 core | compute pipeline; glad loads 4.3 entry points |
| macOS | GL 3.3 | macOS GL tops out at 4.1; compute stays unavailable there |
| Android / Web | GLES2 | unchanged; no compute |
| explicit features (`opengl_33`, `opengl_21`, `opengl_es_*`) | override | untouched |

Usagi builds the fork with the default, so desktop Windows/Linux get compute
without any per-project setup; `gfx.gpu_caps().backend` reports the truth at
runtime and everything GPU-optional branches on it (the `gpu_caps` pattern).

## Why

- The engine's flagship GPU surface should not require a build-system
  incantation to exist. Compute is the fork's differentiator; 4.3 is the
  only configuration that ships it.
- The risk window is small and bounded: machines without a 4.3-capable
  driver are the same machines where compute would not have worked anyway;
  they now request a context version raylib would reject and fall back per
  the existing failure path rather than silently missing features.

## What would change our mind

- A mainstream platform where requesting 4.3 core fails on drivers that do
  have it (driver-compat reports on old Linux Mesa stacks would be the
  first place to look).
- A second GPU backend (Vulkan/WebGPU, see `0102`) replacing the GL compute
  path, at which point the 4.3 default loses its reason to exist.
