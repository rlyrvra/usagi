# Future Features — Evolved: The ECS Turn (supersedes 0002)

Status: Active — Devs, Maintainers. Written: v2.5.0
Supersedes: `0002-future-features.md` (kept for history; its phase tables and
the "ECS / entity framework — games bring their own" boundary line are
overridden here). Companion docs: `0003-implementation-plan.md` (records),
`0105-impactjs-shim.md` + `0106-impactjs-parity.md` (the ImpactJS study this
doc builds on), `0001-workflow-standards.md` (the pipeline).

## Contents

- [Why the turn](#why-the-turn)
- [The decision](#the-decision)
- [Why evolved.lua](#why-evolvedlua)
- [The boundary, restated](#the-boundary-restated)
- [ImpactJS to ECS: the OOP-to-ECS translation](#impactjs-to-ecs-the-oop-to-ecs-translation)
- [The staged plan](#the-staged-plan)
- [What stays out](#what-stays-out)

## Why the turn

0002's stance was: the engine ships utilities, games bring their own object
model ("ECS / entity framework — games bring their own"). That was the right
call for a utility-first engine chasing zero prescription. Three things
changed:

1. **The ImpactJS study landed** (0105/0106): Impact's game model — classes,
   entities, levels, update loops — is exactly the layer every porting game
   rebuilds by hand. The shim proves the model ports cleanly; what it does
   NOT prove is that every game should hand-roll it.
2. **The mission statement sharpened**: "remove the friction in creating
   games." An engine that ships rendering, input, audio, camera, timers,
   tweens, tile grids, nav, physics — but no object model — still makes the
   game wire its own spine on day one. The spine IS the friction.
3. **The Weltmeister-native editor decision** (0108) needs shared entity
   vocabulary: an editor that places "entities" and edits their fragments
   needs an ECS to place them INTO. Editor + ECS land together or not at all.

So: the engine ships an ECS. The OOP parts of the ImpactJS model translate to
it; the engine's own subsystems stay exactly as decoupled as they were.

## The decision

- **`evolved.lua` v1.13.0 becomes the engine-shipped ECS**, loaded by
  `setup_api` as the `evolved` global on every flavor (Lua 5.5 default,
  LuaJIT opt-in). Upstream file, unmodified, vendored at
  `runtime/evolved.lua` with the MIT license text embedded (`__LICENSE`) —
  credit to Matvey Cherevko lives in README "Credits", the docs, and the
  file itself.
- **Pull-based, game-owned**: the engine does NOT tick the ECS world. Games
  spawn entities, attach fragments, build systems, and call
  `evolved.process(...)` from their own `_update`. No `__usagi_tick`
  registration, no hidden lifecycles — the engine adds the vocabulary, the
  game keeps the loop.
- **The ImpactJS shim runs on it** (`examples/impactjs/ig_shim.lua`): the
  `ig.*` class surface stays (ports keep their Impact shape), the entity
  storage and stepping run on evolved entities + fragments + systems. The
  shim is the OOP-to-ECS translation worked example.
- **The native editor builds on it** (0108): level entities are evolved
  entities; the editor edits fragments; saved levels are JSON, loaded back
  through the same vocabulary.

## Why evolved.lua

The constraint set from the mission: pure Lua (no `.dll` — the engine takes
no native-only features yet), both flavors (Lua 5.5 AND LuaJIT), small
enough to vendor, MIT, alive, fast enough for 2D game scale, and rich enough
to carry an editor. The candidates that mattered:

| Candidate | Verdict |
| --- | --- |
| **evolved.lua** (BlackMATov, MIT) | **Chosen.** Single file (~9.4k lines with docs), zero deps, Lua 5.1–5.5 + LuaJIT (upstream CI badges cover 5.5.0 — our default flavor — and luajit 2.1), archetype storage with SoA chunk arrays (fast iteration, low GC pressure), queries with include/exclude/variant filters, deferred + batch ops, systems/process, fragment hooks (on_set/insert/remove), indexed and unique fragments, entity builders, debug mode. The editor's fragment-editing story maps 1:1 onto it. |
| conduit.lua / other Lua ECSes | Either abandoned, LuaJIT-only, or feature-thin for the editor story. |
| concord / hump.gamestate-style OOP stacks | OOP-first — the direction here is ECS, and OOP layers on top are what the shim already provides. |
| A hand-rolled engine ECS | The one thing we swore not to do twice (the 0002 boundary existed for a reason): ECS design is a project, and a good one exists under a compatible license. |

The performance profile fits: archetype chunks with SoA arrays mean the
 integrator system the shim runs reads flat component arrays per chunk —
 the same shape the engine's own draw queue pools use.

## The boundary, restated

0002's boundary was "the engine does not prescribe object lifecycles." The
precise restatement:

- **The engine ships the ECS vocabulary** (the `evolved` global, like `timer`
  or `tween`). Shipping a data-structure library is not prescribing a
  lifecycle: nothing in the engine calls into a game's entities, and nothing
  in the engine's own subsystems requires the game to use the ECS.
- **Every engine subsystem stays lifecycle-agnostic** — `timer`, `tween`,
  `anim`, `physics`, `draw` keep their contracts untouched. A game that
  ignores `evolved` entirely runs the same engine as before.
- **Engine core still contains no entity framework code** — `evolved.lua` is
  vendored pure Lua in `runtime/`, the same layer as `util.lua`. The Rust
  core never learns about entities.
- **The shim's `ig.*` surface keeps Impact's class API** — ports translate
  per-method-body (0105's friction analysis). Under it, entities live in the
  evolved world. Games that want raw ECS skip the shim; games that want
  Impact ergonomics take it.

## ImpactJS to ECS: the OOP-to-ECS translation

The user contract: "if it's OOP, make it ECS." The mapping the shim
implements (this is the worked example for any OOP-era codebase porting in):

| ImpactJS OOP shape | Evolved ECS shape | Notes |
| --- | --- | --- |
| `ig.Class.extend({ ... })` | fragment ids + builder presets (prefab entities cloned via `evolved.clone`) | classes that only carry DATA become fragments; classes that carry behavior become systems or prefab+system pairs |
| `ig.Entity` (pos/vel/size/health fields) | fragments (`pos_x`, `pos_y`, `vel_x`, `vel_y`, `size_x`, `size_y`, ...) | the integrator reads them as SoA arrays per chunk |
| `ig.Entity.update()` per-instance methods | one system per behavior, include-filtered | `:include(vel_x, vel_y)` = "entities that move" |
| `this.parent()` | system ORDER in `evolved.process(...)` | base-class behavior becomes an earlier system; no virtual dispatch needed |
| `ig.Game.entities[]` + spawnEntity/removeEntity | `evolved.spawn` / `evolved.destroy` (+ a `ttl` fragment for lifetime removal) | the game keeps a query, not an array |
| `ig.Game.loadLevel` (Weltmeister JSON) | spawn loop over the level's entity list, fragments from entity fields | the editor (0108) writes this JSON |
| `ig.Entity.type` / `check(other)` | query filters + fragment tags (`TAG` fragments as type bits; hooks for contact events) | collision pairs come from the engine's `spatial` broad phase, reactions from hooks |
| `ig.Timer` per instance | the engine's `timer` global (it exists, it is better) | no ECS-side replacement needed |
| `ig.Animation(Sheet)` per entity | the engine's `anim` machines + a fragment holding the machine handle | anim stays an engine subsystem |
| `ig.Input` action maps | the engine's input mask (unchanged boundary) | systems read `input.pressed(...)` |
| `ig.Font` | the engine's text surface (+ the shim's bitmap-font loader, Phase E3) | |

What the translation BUYS: type-filtered iteration instead of manual
per-entity checks, chunked SoA stepping instead of per-instance method
calls, and an editor that can see every entity's fragments without knowing
the game's classes.

## The staged plan

- **E0 — the adoption (DONE, this series).** `runtime/evolved.lua` vendored,
  loaded by `setup_api` on both flavors, headless round-trip + systems +
  hooks coverage, meta stub, 0107. The 0002 supersession banner rides the
  docs commit.
- **E1 — the shim on the ECS (next).** `examples/impactjs/ig_shim.lua` re-homed
  on evolved entities (the translation table above), the demo unchanged in
  behavior, 0105/0106 refreshed to point at the ECS underlay.
- **E2 — the native editor attempt (with E1).** `examples/impactjs/editor.lua`:
  tile layers + entity placement in the Weltmeister JSON shape, fragments
  edited in-place, level save/load. Plan + library research in 0108.
- **E3 — font parity (shim-side).** Real bitmap-font metrics
  (per-glyph widths from the marker row) so ported games keep their text
  layout; ships as `ig.Font`'s real implementation.
- **E4 — promotions (on evidence).** If two independent games port the same
  evolved helpers (the loveify rule, inverted), the shared parts move from
  `examples/` into `runtime/` as documented helpers. No engine-core changes.

## What stays out

- **The Rust core never learns about entities.** No entity registry in
  `src/`, no native hooks, no serialization of the ECS world by the engine
  (the editor's save/load is Lua over `usagi.to_json` / save slots).
- **No engine-side tick of the ECS world.** Games call `evolved.process`
  themselves; the engine's fixed-step mode (`config.fixed_update`) steps the
  game loop, not the world (the game decides what its systems do per step).
- **No `.dll`/native extensions** — per the standing constraint, until the
  engine grows a native-module story.
- **No forced migration.** The 0002-era examples (and their patterns) stay
  valid; nothing in the engine started requiring the ECS.

## License and credit

evolved.lua v1.13.0, © 2024-2026 Matvey Cherevko (blackmatov@gmail.com), MIT
— the full text embeds in the vendored file (`evolved.__LICENSE`) and ships
in `runtime/evolved.lua`. Unmodified upstream file; version pins are upgrades
only (bump + re-run the headless contract tests + note in 0003).
