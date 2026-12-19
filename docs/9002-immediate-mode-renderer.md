# Decision 9002 — Immediate-Mode Renderer (No Draw List)

Status: Accepted - Maintainers. Last reviewed: v2.4.1

## Context

Most 2D engines sit behind a retained scene graph or a draw list: game code
mutates display objects, a renderer walks the list each frame, and ordering
is a data structure (children, z-sorted trees). Usagi's GPU surface was
built (and repeatedly extended — buffers, SSBO batching, compute) without
one, and two recurring pressures keep pulling toward adding one:

- **Y-sorting and layering** requests: a retained list makes "draw this
  set sorted by y" trivial to express as a sort.
- **Batching intuition**: people expect a list so the engine can reorder
  and merge draws behind their backs.

## Choice

The renderer stays **immediate-mode**: every `gfx.*` call draws right now
inside `_draw`'s texture mode, in painter's order, with the per-call
batching semantics unchanged. There is no retained draw list and there will
not be one; ordering problems are solved in game land (see the `draw`
subsystem in `0002-future-features.md`, which queues descriptors per frame
in pure Lua and sorts before flush — a per-frame, game-owned list, not an
engine renderer).

## Why

- **Zero new capability.** A draw list would be a renderer rewrite whose
  only observable addition is reordering — which games can already get by
  changing call order or (when they need sort keys) by the planned `draw`
  subsystem. Everything else (sprite batches, buffers, compute dispatch,
  shader uniforms) already works per-call.
- **Predictability beats cleverness.** Immediate calls mean what they say:
  no invisible reordering between the game's intent and the pixels, no
  retained state to invalidate on reload, nothing to serialize into
  captures. The engine's live-reload and reset story stays trivially
  correct because the renderer holds no per-frame game state.
- **The fork's batching is already fast.** The measured hot path (stock
  sprite batch family, SSBO batch draws) does not need a list to hit
  throughput; bunnymark and the stress test are the standing evidence.
- The one real pain point (depth ordering) is a per-frame concern, and
  per-frame game-owned queues solve it without engine state — that is the
  `0002` `draw` design, deliberately Pure Lua.

## What would change our mind

- A feature that fundamentally needs cross-frame retained scene knowledge
  (frustum culling of a huge static world, scene-graph transforms) with
  evidence that per-frame Lua-side queues cannot express it.
- Measured evidence that reordering across the whole frame's draws (not
  within a game-owned queue) buys a real batch-merge win on the stock
  pipeline.
