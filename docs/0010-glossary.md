# Glossary — Fork Terminology

Status: Active - Devs, Maintainers. Last reviewed: v2.4.1

Base: `rlyrvra/usagi@feature` = v2.4.1 (`8b13816`). The fork did a
terminology sweep for live reload; this doc locks the agreed words in one
place so docs, patches, and reviews stop re-litigating them. Per
`0001-workflow-standards.md` step 5: a new term is added here on the same
commit that introduces it.

## Contents

- [Runtime and loop](#runtime-and-loop)
- [Live reload and reset](#live-reload-and-reset)
- [Rendering](#rendering)
- [Builds and flavors](#builds-and-flavors)
- [Process](#process)

## Runtime and loop

| Term | Meaning |
| --- | --- |
| game loop | The single `Session::frame()` call per iteration; identical shape on desktop, Android, and web (emscripten main-loop arg). |
| frame dt | `get_frame_time` clamped to `MAX_FRAME_DT` (0.1 s). Real time; effects and `_draw` see it. |
| scaled dt | frame dt × the active `effect.slow_mo` scale. Only `_update` (and the subsystem tick seam) see it. |
| hitstop | `effect.hitstop` freeze: gates `_update` (and the tick seam) without pausing `_draw` or effect decay. |
| subsystem tick seam | `__usagi_tick` (runtime/tick.lua): the engine-owned dispatcher that runs engine-shipped Lua subsystems' tickers before `_update`. Internal, not game-facing. |
| fixed step | The `fixed_update` config value: opt-in accumulator that calls `_update` N times per rendered frame with a constant dt. Default unset = today's variable-dt loop, unchanged. |
| alpha | Leftover-accumulator fraction (`acc / step`, 0..1) passed to `_draw` as a second argument when `fixed_update` is set, for interpolation. |

## Live reload and reset

| Term | Meaning |
| --- | --- |
| live reload | Save-triggered re-exec of the entry chunk on desktop dev builds. Keeps the VM, the session, and all module identities. |
| hard reset (F5) | Full Lua VM rebuild (F5 / Ctrl+R / pause-menu Reset). Nothing survives; persistent APIs re-install via `install_game_apis`. |
| reload seam | The three-stage pipeline in `maybe_reload_assets`: accumulate + compile gate, clear with a stash, re-run + rewire + merge. |
| compile gate | Stage 1: every changed `.lua` compiles (never runs) before anything is cleared. A failure skips the whole reload; nothing half-applies. |
| module identity | The one `package.loaded` table a module's pre-save references point at. Edits merge onto it; objects created before the save pick up edited methods. |
| rewire | The step that rebinds the fresh chunk's closures (fields, metatable, upvalue graph) onto the old identity before the merge. Without it the re-run chunk writes to an orphan table. |
| merge | Field-level reconcile onto the old table (rawset/rawget, metatables stripped, missing keys removed, nested tables replaced). Runs after rewire; returns the old table. |
| stash | `usagi.old_modules` registry table holding dropped modules until `require` re-runs them. Never crosses an F5. |

## Rendering

| Term | Meaning |
| --- | --- |
| immediate-mode renderer | Every `gfx.*` call draws right now inside `_draw`'s texture mode. No retained draw list; ordering is painter's order (see `9002`). |
| game render target (game RT) | The fixed-resolution `RenderTexture2D` everything draws into; blitted to the window by the view transform. |
| blit | The RT-to-window draw, with shake applied to the destination rect (never the RT contents) and the post shader wrapping the pass. |
| DrawScope | The thread-local handoff that lets persistent gfx closures borrow the per-frame `RaylibTextureMode`. Never nested. |
| pixel-perfect scale | Integer-upscale policy for the blit (`pixel_perfect = true/false/auto`). |
| view transform | The game-RT-to-window mapping: scale, letterbox/stretch/cover, rotation. |

## Builds and flavors

| Term | Meaning |
| --- | --- |
| flavor | The Lua VM build: `lua55` (default) or `luajit` (`--no-default-features --features luajit`). Every gate runs both. |
| stub target | A GL-free build (no default features on the sys crate): compiles without OpenGL headers, used where the driver story is missing. |
| smoke | An example self-run under a `USAGI_*_SMOKE=1` env var: N frames, pixel probes, nonzero exit on failure. |
| dev/release build | `usagi dev` (watcher, recorder, captures, reload) vs `usagi run` / exports (dev machinery compiled out). |
| game_id | The reverse-DNS persistence namespace resolved from config or the project path; keys saves, settings, keymaps. |

## Shims

| Term | Meaning |
| --- | --- |
| shim | A Lua package that hosts one API surface on top of another runtime. Registry + workflow: `0113-shim-maintenance.md`. |
| outbound shim | Usagi's API re-hosted on a foreign runtime so a Usagi project runs outside the engine (the love2d shim). |
| inbound shim | A foreign engine's API hosted on the usagi surface so that engine's muscle memory carries over (pico8, impactjs). |
| shim package | The packed tree a user project receives: core + used domain modules + manifest (+ compat and guide for outbound targets). |
| core (orchestrator) | The always-packed shim module that owns config, frame state, the domain hook contract, and the target's callback wiring. |
| domain module | One shim file = one API table (`domains/gfx.lua` provides `gfx`); the unit the packer includes or leaves out. |
| packing scan | The comment/string-aware, deliberately-imprecise pass that finds which shim functions a project calls; drives tree-shaken packing. |
| shim manifest | `usagi_shim/manifest.json`: versions, domain list, per-file hashes; the re-run update contract reads it. |
| SHIM-SEMVER | The per-shim version protocol (MAJOR = surface/layout break, MINOR = new surface or stub→real, PATCH = fixes); independent of the engine version. |
| graduation | Moving a game from Usagi onto a mature host runtime with its codebase intact; today's pathway is Love2D via the loveify shim. |

## Process

| Term | Meaning |
| --- | --- |
| format-patch series | One feature delivered as `git format-patch` from a real upstream base; one feature per series; cover letter names the invariants touched. |
| probe row | One pcall PASS/FAIL line in `examples/android/main.lua` covering a new API surface on device. |
| api-check | (planned, `0004` section 1) machine diff of meta stubs vs registered API vs README cheatsheet. |
