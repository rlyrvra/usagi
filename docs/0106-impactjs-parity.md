# ImpactJS Feature Parity — Porting Plan

Status: Active — Maintainers. Written: v2.5.0
Builds on: `0105-impactjs-shim.md` (the shim attempt, which works: a
Weltmeister-JSON level loads, the integrator + tile trace resolve, the
entity contract runs — the demo's smoke proves the model). Direction
update (0107): the porting model is ECS-first — the shim's entity storage
now runs on the engine-shipped evolved world, and the staged plan's
editor row follows the native-editor decision (`0108-native-editor.md`).

## Contents

- [The boundary rule](#the-boundary-rule)
- [The feature map](#the-feature-map)
- [Friction analysis: where ports actually hurt](#friction-analysis-where-ports-actually-hurt)
- [The staged plan](#the-staged-plan)
- [What would change our mind](#what-would-change-our-mind)

## The boundary rule

`0002-future-features.md` records a deliberate design boundary: the engine
does not prescribe object lifecycles ("ECS / entity framework — games bring
their own"). Nothing in this plan moves an entity framework into the
engine core. What the plan DOES do:

1. Keep the Impact game model shim-side (`examples/impactjs/ig_shim.lua`),
   where a game can adopt it wholesale or copy the parts it likes.
2. Promote ONLY the pieces that proved themselves reusable and
   lifecycle-agnostic into `runtime/` as optional Pure-Lua subsystems —
   with a 0002 amendment note on the same commit, per the docs discipline.
3. Reduce porting friction on the ENGINE side (asset paths, level loading,
   fonts) where the landed surface already covers it.

The test for "promote" is the loveify rule inverted: did two independent
games want the same shim code? Then it is a subsystem, not a shim detail.

## The feature map

| Impact feature | Usagi landed piece | Gap | Verdict |
| --- | --- | --- | --- |
| `ig.Class` (extend/inject/parent) | — (pure Lua in the shim) | none — the shim's per-class closure port is complete | Shim-only; no engine interest |
| `ig.Entity` physics (accel/friction/gravity + trace) | `physics` (P2.5) + `tile` (P2.6) | Impact's collide-with-map semantics (swept trace, bounciness, collides types) vs usagi's body-based stepping | Shim keeps its faithful port; a `runtime/` merge is a P2 candidate only if a second port asks |
| `ig.BackgroundMap` | `tile` collision (P2.6) + `gfx.sspr` batching | rendering path (the shim blits per tile; a sheet-batched path exists in `gfx.sspr_batch`) | Fine as-is; batch upgrade lands shim-side first |
| Weltmeister level JSON | `usagi.read_json` + the shim's loader | no editor (see the staged plan P2) | Loader stays shim-side; format documented in 0105 |
| `ig.Animation(Sheet)` | `anim` (P1.3) | Ownership model: Impact animations are per-entity objects; usagi.anim machines are named + auto-ticked | Shim port is the right shape; no change |
| `ig.Input` bindings | the fixed 11-action mask + direct keys (a 0002 design boundary) | none — the shim's `bind`/`state`/`pad_action` bridge keeps the fixed mask fixed | Shim-only, permanently (the boundary holds) |
| `ig.Font` | the shim's real bitmap-font loader (marker-row metrics, exact `widthOf`, per-glyph blits) — landed, see the staged plan | kerning tables (Impact has none; spacing is uniform) | Done — shim-side (P3) |
| `ig.Sound`/`ig.Music` | `sfx`/`music` + buses (P2.2) | none | Done — wrappers only |
| `ig.Timer` | `timer` (P1.1) | the shim's version mirrors Impact's time base | Shim-only |
| Camera | `camera` (P2.1 flagship, 3.0 adds `camera.set_zoom`) | none — the shim rides `camera.follow` through a proxy | Done — the engine's is better than Impact's plugins (zoom rides the RT modelview; the follow math speaks the scaled view) |
| Transitions / cutscene gates | `effect.transition` (P1.9), splash (P2.12) | none | Engine wins |
| Save/state | save slots (P1.8) | none | Engine wins |
| `ig.EntityPool` | the draw queue's pools (P1.5) | entity-level pooling is game-specific | Shim-only |
| Weltmeister (the editor) | — | the whole authoring story | Staged plan P2 |
| Multi-platform / web / Android | the engine's targets (the fork's Android + web story) | none — this is WHY the port exists | The core motivation, delivered by the engine |

## Friction analysis: where ports actually hurt

The demo's port (its main.lua is written in the Impact idiom) surfaced
five friction points, ranked:

1. **JS-to-Lua syntax translation** (the bulk of the work, unavoidable,
   mechanical). Mitigation: the shim keeps every NAME, so translation is
   per-method-body and mechanical; the demo is the worked example.
2. **Dot-call method dispatch** (`ig.input.bind(...)`, `this.parent(...)`)
   — the shim solves it with per-class closures + self-binding parent
   callables + singleton method binding. Solved; the shim is the
   mitigation.
3. **Asset path conventions** (Impact's `media/` vs usagi's `sprites/`,
   `sfx/`, `data/`). Mitigation shipped: the shim's `ig.Image`/`ig.Sound`
   strip `media/` and extensions. Levels live under `data/`.
4. **The fixed action mask** (Impact binds arbitrary key sets to arbitrary
   action strings; usagi's 11-action mask is a locked boundary). Solved
   shim-side: `bind` covers direct keys; `pad_action` bridges the fixed
   pad actions. A ported game keeps its action names.
5. **Authoring** (Weltmeister). Unsolved by design — see the staged plan.

## The staged plan

- **P0 — the shim (DONE, this series).** `examples/impactjs/` + 0105. The
  demo's smoke (level load, gravity + trace, entity contract) is the
  acceptance bar.
- **P1 — port hardening (on demand).** One real Impact game ported
  end-to-end (candidate: the Impact "Jump'n'Run" tutorial game — it
  exercises levels, an enemy entity, a shootable target, and the camera).
  The port's diffs list what the shim still misses; that list IS the
  P1 deliverable. No engine changes promised.
- **P2 — the authoring story (IN PROGRESS, redirected by the 0107/0108
  decision).** Not a web tile painter: the authoring story is a NATIVE
  in-engine editor (the Weltmeister feature set folded into Usagi — tile
  paint/erase, tileset picker, entity placement as evolved entities,
  level save/load in the same JSON shape). Plan + library research:
  `0108-native-editor.md`. Attempt: `examples/impactjs/editor.lua`.
- **P3 — the font parity row (SHIPPED, shim-side).** Real bitmap-font
  metrics (per-glyph widths from the marker row) live in the shim's
  `ig.Font`: ported games keep their text layout without engine changes.
  The demo ships `font_default.png` (baked from Silver via
  `scripts/gen_ig_font.py`); the metrics scan is headless-tested
  (`ig.font_metrics`), the windowed path rides the demo run.
- **NOT PLANNED:** an entity framework in engine core (the 0002 boundary
  stands), a JS interpreter, Impact's module system.

## What would change our mind

- Two independent ports both patch the shim's entity physics the same way
  -> the merge into `runtime/` becomes a real candidate (with the 0002
  amendment note riding the same commit).
- A port needs per-glyph text NOW -> P3 pulls ahead of P2.
- The web tile painter proves trivial -> it ships as a `tools/` CLI
  companion rather than a web app.
- The shim's faithful physics port measurably loses to `physics` (P2.5)
  on the same level -> the shim re-implements on usagi's body model
  instead of its own trace.

## The completeness audit (3.0.0, patch 103)

The full ImpactJS public API surface (impactjs.com/documentation) checked
against the shim, row by row - every entry is ported, or removed/simplified
with the reason recorded:

| Impact surface | The shim / engine | Status |
| --- | --- | --- |
| `ig.Class` (extend/inject) | the shim's closure Class | **Ported** |
| `ig.module` / `.requires` / `.defines` | accepted as no-op headers (the engine's own require chain replaces the loader) | **Simplified** (byte-compat: module heads paste in) |
| `ig.main(canvasId, game, fps, w, h, scale, cb)` | records and constructs `ig.System`; `ig.boot()` (from the demo's `_init`) starts | **Ported** (boot ownership differs - the engine owns the run loop) |
| `ig.System` | a real class now: `ig.main` builds the instance (`width/height/fps/tick/scale/gameClass`) | **Ported (3.0.0)** - was an anonymous table |
| `ig.Loader` | a stub: records `(gameClass, resources)`, `load()`/`end()` flip `done` - loading belongs to the engine's `preload` API | **Simplified** (no second loading pipeline; `onLoaded` hook fires on load) |
| `ig.global` | aliases the Lua global table (`_G`), Impact's `window` | **Ported (3.0.0)** |
| `ig.Game` (spawnEntity/removeEntity/getEntityByName/getEntitiesByType/loadLevel/update/draw) | full port over the ECS; loadLevel takes the Weltmeister JSON shape | **Ported** |
| `ig.Game.sortEntities` + `pos.z` | the draw-order hint: z lives on the per-entity facade proxy (rawset/rawget, not an ECS fragment); a non-zero z at spawn flips `_doSortEntities`, `update` sorts by z, `sortEntities(true)` forces | **Ported (3.0.0)** |
| `ig.Entity` (physics/trace, type/checkAgainst/collides, health/receiveDamage/kill, anims, flip, touches, standing) | the faithful port, fragment-backed through the facade (docs/0107) | **Ported** |
| `ig.EntityPool` | the draw queue's pools (P1.5); entity pooling is game-specific | **Simplified** |
| `ig.Input` (bind/unbind/state/pressed/released/mouse) | full port incl. Impact action names; DOT-call bound singletons | **Ported** |
| `ig.Map` / `ig.CollisionMap` (trace) / `ig.BackgroundMap` (repeat, preRender) | ported; trace semantics documented in 0105 | **Ported** |
| `ig.Animation` / `ig.AnimationSheet` | ported (per-entity objects, the Impact ownership model) | **Ported** |
| `ig.Image` | ported over `gfx` images | **Ported** |
| `ig.Font` | real bitmap-font metrics (the marker-row scan, `ig.font_metrics`) | **Ported** |
| `ig.Sound` / `ig.Music` | ported over the engine's audio buses | **Ported** |
| `ig.SoundManager` | internal to Impact's stack - no port surface | **Removed** (internal) |
| `ig.Timer` (+ `ig.Timer.timers`) | ported (step_all under the shim's step) | **Ported** |
| `ig.system` instance fields | the `ig.System` instance carries them | **Ported (3.0.0)** |
| Impact's debug panel | the engine's console + profiler overlays replace it (the engine's own dev tools) | **Replaced** |
| Weltmeister (the editor) | the native editor, docs/0108, complete through E2.7 (the Slab panels); the device round fixed the canvas tile blit (the brush now paints visibly) and the zoom status-line crash | **Ported** (native) |
| Box2D integration | out of scope by design - the engine's `physics` (P2.5) is the story; ported games keep Impact's own trace via the shim | **Removed** (documented) |
| Impact's module system (`ig.module` graph) | the engine's require chain | **Removed** (headers stay byte-compat) |

The audit's additions are headless-tested
(`ig_shim_completion_global_system_loader_and_z_sort`) on both flavors.
