# ImpactJS Shim — Plan and Attempt

Status: Active — Maintainers. Written: v2.5.0 (v2.0 shim: the ECS re-home)
Attempt: `examples/impactjs/` (the shim + a playable demo). Related: the
feature-parity plan lives in `0106-impactjs-parity.md`; the ECS decision
that re-homed entity storage lives in `0107-ecs-evolved.md`.

## Contents

- [Why a shim](#why-a-shim)
- [The mapping](#the-mapping)
- [Scope of the attempt](#scope-of-the-attempt)
- [Known gaps (honest list)](#known-gaps-honest-list)
- [How a port actually goes](#how-a-port-actually-goes)
- [What would change our mind](#what-would-change-our-mind)

## Why a shim

ImpactJS is frozen: JS-only, no active support, no multi-platform story —
but its GAME MODEL is the good part, and it is simple enough that a lot of
2D features were built on it. The usagi surface is modern (Rust core, Lua
5.5/LuaJIT, cross-platform), so the play is: keep the ImpactJS game model
(classes, entities, levels, input bindings) and swap the runtime under it.

The shim is the cheap experiment that answers "how far does that go" before
any engine-side commitment — the same reason the loveify shim exists. It
lives in `examples/impactjs/`, NOT in `src/`: an entity framework is the
one thing `0002-future-features.md` deliberately keeps out of the engine
core ("games bring their own"), and a shim can prove or disprove the need
without touching that boundary.

## The mapping

| ImpactJS | Shim implementation | Usagi piece underneath |
| --- | --- | --- |
| `ig.Class` (extend/inject, `this.parent`) | Real port (per-method parent binding, the Impact mechanism) | pure Lua |
| `ig.main` + `ig.System` | Boot glue: the demo's `_init/_update/_draw` drive the shim's loop | the engine frame loop |
| `ig.Game` (entities, spawn/remove, loadLevel) | Real port over a level JSON | pure Lua |
| `ig.Entity` (pos/vel/accel/friction/gravity, collides, types) | Real port of the integrator + tile trace; since the v2.0 re-home, entity STATE + MEMBERSHIP live in the evolved ECS (facade over a real entity, fragment-backed pos/vel/scalars, one include query drives the update pass) | `ig.CollisionMap` (own trace) + the `evolved` global (0107) |
| `ig.CollisionMap.trace` | Axis-separated AABB vs solid tiles | pure Lua over the level tiles |
| `ig.BackgroundMap` | Tile blits per frame | `gfx.sspr` over a tileset image |
| `ig.Image` | Named-image wrapper | `gfx.img` (`sprites/<name>.png`) |
| `ig.AnimationSheet` + `ig.Animation` | Real port (frame sequence, time base, loop, rewind, flip) | `gfx.img_sspr` |
| `ig.Input` (bind/state/pressed/released) | Action strings over the same names | `usagi input` (11-action mask + direct keys) |
| `ig.Font` | Real port (marker-row metrics, exact widthOf, per-glyph `img_sspr` blits) | `gfx.get_img_px` + `gfx.img_sspr` |
| `ig.Sound` / `ig.Music` | Play/stop wrappers | `sfx` / `music` |
| `ig.Timer` | Real port (Impact's time base) | pure Lua |
| Weltmeister level JSON | Loader (entities + tile layers, 1-based tile ids) | `usagi.json` |
| `ig.EntityPool`, plugins | Not shimmed — see gaps | — |
| (v2.0) entity storage | evolved entities + fragments; the facade is the OOP surface, the world is the data | the engine-shipped ECS (0107) |

## Scope of the attempt

`examples/impactjs/ig_shim.lua` implements the table above in one file so a
ported game reads like an Impact game:

```lua
ig.main('#canvas', MyGame, 60, 320, 180, 1)

MyGame = ig.Game.extend({
  init: function() { this.loadLevel(LevelTest); ... },
  update: function() { this.parent(); },
  draw: function() { this.parent(); },
})

Player = ig.Entity.extend({
  size = {x = 12, y = 14}, collides = ig.Entity.COLLIDES.ACTIVE,
  animSheet = ..., update = function() { self.parent() ... },
})
```

(Lua spelling: `:` methods, `=` fields — the shim keeps Impact NAMES and
semantics, not JS syntax.) The demo (`main.lua`) is a small playable scene:
a walker with gravity + tile collision, coins to collect, the camera
following, a BackgroundMap drawn from the level, a HUD — enough to exercise
every row of the mapping table and to feel the porting friction for real.

`level_test.json` uses the Weltmeister layer/entity JSON shape so a level
exported from Weltmeister (or hand-authored) loads without a converter.

## Known gaps (honest list)

- **No Weltmeister editor YET — now building.** The editor is a web app
  writing level JSON; the shim reads the JSON. The native in-engine editor
  (the 0107/0108 decision) replaces this gap: level authoring moves INTO
  Usagi (tile paint, entity placement as evolved entities, save/load of
  the same JSON shape). See `0108-native-editor.md`.
- **`ig.Font` — CLOSED (was approximate).** The shim loads Impact's real
  font format (marker row, per-glyph widths from marker distances, exact
  `widthOf` + align); the demo ships a bake. See docs/0106 P3 and the
  shim's `ig.font_metrics` (headless-tested).
- **No module/preloader.** Impact's `ig.module().requires(...)` dependency
  system and `ig.Loader` have no role on usagi (the engine preloads its
  own way); ported code strips those lines. The shim accepts them as
  no-ops so copy-pasted module headers do not hard-crash.
- **`ig.system` is a stub.** Resolution/fps live in the usagi config; the
  shim mirrors the values it was given but cannot change the window.
- **Physics fidelity.** The trace is axis-separated AABB vs solid tiles —
  the common Impact case. Slopes, CollisionMap.def units, and
  entity-vs-entity physics beyond the NEVER/LITE/ACTIVE/FIXED overlap
  checks are out of the attempt's scope.

## How a port actually goes

1. Strip `ig.module(...).defines(...)` wrappers (or keep them — the shim
   no-ops them).
2. Translate the JS bodies to Lua (syntax; the shim keeps the API names).
3. Assets move to the usagi conventions: images to `sprites/`, sounds to
   `sfx/`, levels to `data/` (or anywhere the loader is pointed).
4. Input bindings map 1:1 — the shim exposes Impact's KEY names over
   usagi's input.
5. Weltmeister JSON loads as-is; entities spawn from the level's entity
   list through `ig.Game.spawnEntity`.

## What would change our mind

- The demo's friction map shows heavy per-game boilerplate that keeps
  repeating -> promote the shared parts (entity base, level loader) into
  `runtime/` as an optional subsystem, WITH a 0002 amendment note (the
  boundary is "no engine-prescribed lifecycles"; an opt-in subsystem that
  games ignore does not violate it).
- A port needs real bitmap fonts -> the font parity row in 0106 gains a
  trigger.
- Someone wants the editor -> a minimal web tile painter that writes the
  same JSON is a much smaller project than porting Weltmeister wholesale.
