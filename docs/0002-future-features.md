# Future Features — Design Plan for Upcoming Subsystems

> **SUPERSEDED (the 3.0.0 cycle) by [`0107-ecs-evolved.md`](0107-ecs-evolved.md).**
> The engine ships an ECS (`evolved.lua`, the `evolved` global) and the
> "ECS / entity framework — games bring their own" boundary line below is
> overridden: shipping the ECS vocabulary is NOT prescribing lifecycles, and
> the engine's own subsystems stay lifecycle-agnostic. This doc stays up for
> history and for the phase tables 0003 records against; new feature
> decisions land in 0107.

Status: Superseded - was Active - Devs, Maintainers. Last reviewed: v2.4.1

Base: `rlyrvra/usagi@feature` = v2.4.1 (`8b13816`), `rlyrvra/sola-raylib@main` = `f503547`.
Companion docs: `0003-implementation-plan.md` (per-feature code plans, files, tests),
`0001-workflow-standards.md` (the pipeline every feature follows). GPU-platform work
keeps living in `0100-gpu-improvements.md` (P1–P6); this doc classifies and sequences
the gameplay/ergonomics surface and maps onto those plans where they meet.

## Contents

- [How this document decides](#how-this-document-decides)
- [Verification summary](#verification-summary)
- [Design principles for new subsystems](#design-principles-for-new-subsystems)
- [Phase 1 — Foundation wins](#phase-1--foundation-wins)
- [Phase 2 — Engine-backed ergonomics](#phase-2--engine-backed-ergonomics)
- [Phase 3 — GPU depth](#phase-3--gpu-depth)
- [Additions beyond the suggestion list](#additions-beyond-the-suggestion-list)
- [Out of scope, with reasons](#out-of-scope-with-reasons)
- [Sequencing and dependencies](#sequencing-and-dependencies)
- [Relationship to 0100 P1-P6](#relationship-to-0100-p1-p6)

## How this document decides

Every suggestion gets exactly one verdict:

| Verdict | Meaning |
| --- | --- |
| **Subsystem** | Becomes its own opt-in module/global with a cheatsheet section (`timer`, `physics`, ...). Chosen when a feature owns state and a lifecycle of its own. |
| **Extension** | Additive functions on an existing module (`effect.transition`, `usagi.save` slots, ...). Chosen when the concept already has a home; no new global is warranted. |
| **Config** | Additive field on the existing config surface that changes session-loop behavior; no new global, no new module. Chosen for knobs that tune the engine's timing contract where a subsystem would over-formalize and Deferred has no evidence trigger. |
| **Deferred** | Right idea, wrong time — ships only after a stated trigger (usually profiler evidence). |
| **Out of scope** | Rejected with a reason that is written down so it stays rejected until the reason changes. |

Each feature is labeled by implementation layer — **Pure Lua** (a `runtime/*.lua`
module, zero Rust surface, the cheapest to maintain), **Engine** (Rust surface in
`src/core/` or `src/features/`), or **Hybrid** — plus effort (S < 2 days, M 2–5,
L 5+) and risk (`[low]` additive, `[mid]` restructure, `[high]` can break stuff)
using the same classes as `0100-gpu-improvements.md`.

Phases are risk-staged, not wish-lists:

- **Phase 1** ships only Pure-Lua subsystems plus engine diffs small enough to
  review in one sitting. Nothing here can regress the draw path.
- **Phase 2** touches shared engine state (draw path, audio graph, input) — one
  flagship per phase, each behind the full gate set.
- **Phase 3** adds GPU rendering capability (render targets, shader chains) that
  Phase 1/2 features deliberately do not presuppose.

## Verification summary

Every claim below was verified against the v2.4.1 tree (meta stubs in `meta/`,
registration in `src/core/api/`, the session loop in `src/session/`, and the
examples tree). "Absent" means: no Lua surface, no Rust state, and no example
that could stand in for it.

| # | Suggestion | Verified state in repo | Verdict | Phase |
| --- | --- | --- | --- | --- |
| 1 | 2D camera API | Absent — no camera/transform state anywhere in the gfx path (`draw_context.rs`, `api/gfx/*`); shake is applied at blit only; `tiled/`, `ldtk/`, `hd2d_attempt/` hand-roll scroll | **Subsystem** `camera`, Hybrid | 2 (flagship) |
| 2 | Render targets (`gfx.target`) | Absent — one fixed engine-owned RT; `0100-gpu-improvements.md` P2 plans internal RT ping-pong but no Lua surface | **Subsystem** `gfx.target_*`, Engine | 3 |
| 3 | Multi-pass shader chains | Absent — exactly one post shader, one `begin_shader_mode` at blit (`frame.rs`) | **Extension** of shader system, Engine | 3 (after targets) |
| 4 | Physics / collision response | Absent — `util.*_overlap` detect only; `mouse_physics/` hand-rolls a positional AABB solver | **Subsystem** `physics`, Pure Lua | 2 |
| 5 | Spatial hash / quadtree | Absent | **Subsystem** `spatial`, Pure Lua | 1 (foundation for physics) |
| 6 | Dirty-rect rendering | Absent; contradicts the renderer (full-frame RT + blit + POINT scaling) | **Out of scope** | — |
| 7 | Tile collision queries | Tilemap engine API absent; `tiled/`/`ldtk/` are render-only (verified: no `is_solid`/`solid_at` in either) | **Subsystem** `tile` (new addition, fills the precondition) | 2 |
| 8 | Pathfinding (grid A*) | Absent — `waypoint/` is FIFO steering only | **Subsystem** `nav`, Pure Lua | 2 |
| 9 | Sprite animation helper | Absent — no `anim` surface; `multiple_sprites/` hand-rolls frame timing | **Subsystem** `anim`, Pure Lua | 1 |
| 10 | Tweening | Absent — `util.ease.*` is math only; README literally says "track values in your own game state if you want to tween" | **Subsystem** `tween`, Pure Lua | 1 |
| 11 | Screen transitions | Absent — `effect` covers hitstop/shake/flash/slow-mo only | **Extension** `effect.transition`, Engine | 1 |
| 12 | Audio bus / mixer | Absent — per-call volume/pitch/pan, library-level volume, no groups (grep: zero bus/mixer state) | **Subsystem** `audio`, Engine | 2 |
| 13 | Gamepad haptics | Absent — but `SetGamepadVibration` already exists in the sola fork (`raylib/src/core/input.rs`), so the engine work is a thin, gated wrapper | **Extension** `input.rumble`, Engine | 2 |
| 14 | Versioned save + migration | Absent — `usagi.save/load` is a shape-validated JSON blob; no version, no hook | **Extension** `usagi.save/load` + Pure-Lua migration helper | 1 |
| 15 | Multiple save slots | Absent — one `save.json` per game_id | **Extension** optional slot arg, Engine | 1 |
| 16 | Localization / string tables | Pattern exists (`localization/` example: per-locale JSON + table swap); no module | **Subsystem** `i18n`, Pure Lua | 1 (formalizes the pattern) |
| 17 | Y-sorting | Absent — strictly immediate painter's order, no retained draw list | **Subsystem** `draw` (covers 17 + 18 as one design), Pure Lua | 1 |
| 18 | Explicit layers / z-order | Same absence as 17 | merged into `draw` | 1 |
| 19 | Manual batch control | Partially exists — per-call batching (`sspr_batch` family) and `gfx.buffer` staging; no `batch_begin/end` | **Deferred** (evidence-gated) | 2, gated |
| 20 | Hot reload console | Absent — dev toolbox is `usagi.dump`, `USAGI_VERBOSE=1` logs, pause menu | **Subsystem** `console`, Engine (`features/`) | 2 |
| 21 | Timeline / timer manager | Absent — games hand-roll accumulators (`snake/` fixed-tick, DAS/ARR in `notetris/`) | **Subsystem** `timer`, Pure Lua | 1 |
| 22 | Asset preload + progress | Reads are synchronous (`usagi.read_json/read_text`); fine for small files, no loading-screen story | **Subsystem** `preload`, Pure Lua | 1 |
| 23 | Profiler overlay | Partial — `diag.rs` per-second log sampler (`USAGI_VERBOSE=1`) + `~` FPS overlay; no on-screen breakdown | **Extension** dev overlay, Engine | 2 |
| A | Auto-tick seam for runtime subsystems | Not a suggestion — the enabling engine hook Phase 1 needs | **Engine work** (prerequisite) | 1 (first) |
| B | `tile` collision subsystem | New addition — the precondition suggestion 7 presupposes | **Subsystem** `tile`, Pure Lua | 2 |
| C | Seeded RNG stream | Absent — `rng.lua` example hand-rolls a PRNG; stock `math.random` has no per-run stream/save/restore | **Subsystem** `rng`, Pure Lua | 2 |
| D | Rect clipping (`gfx.clip`) | Absent — no scissor API; pico-8 shim notes `clip` as missing; minimaps/dialog panels need it | **Extension** `gfx.clip_begin/end`, Engine | 2 |
| E | `screen_to_world` / `world_to_screen` | Absent — ships as part of the camera design (suggestion 1) | merged into `camera` | 2 |
| F | API-conformance example expansion | `examples/android/main.lua` already probes every public API with pcall PASS/FAIL — extend to cover each new subsystem headlessly | **Process** (see WORKFLOW_STANDARDS) | every phase |
| G | Fixed timestep (`config.fixed_update`) | Absent — `run_update` passes variable `dt` (`session/frame.rs:281`); `snake/` hand-rolls an accumulator | **Config**, Engine, M, [mid] | 2 |

No suggestion failed verification: 23 of 23 were confirmed absent or partial in
the tree, so none need to be re-scoped as "already exists". Two were re-scoped
for other reasons (19 → deferred pending profiler evidence; 6 → out of scope).

## Design principles for new subsystems

These are the rules every feature in this doc is designed against. They are the
mechanical form of the engine's stated philosophy — frictionless, ready-made,
simpler than Love2D because the subsystem is already wired.

1. **Call it and it works.** No init/teardown ceremony, no update pump the game
   must remember. Whatever a subsystem needs per frame, the engine ticks it
   (the Phase-1 auto-tick seam) or it is lazy by construction (`spatial.query`
   needs no ticking at all).
2. **Opt-in by import, not by config.** A subsystem costs zero frames until the
   first call. There is no `enable_subsystems = {...}` anywhere. (`config.fixed_update`
   — Phase-2 item 10a — tunes the session loop's timing contract; it gates no
   subsystem's availability.)
3. **Zero-config defaults, named overrides.** Every function works with only
   the arguments a designer would think of; tuning knobs are optional trailing
   arguments (`timer.after(2, fn)` — not `timer.after(2, fn, {scale=...})`).
4. **Pure Lua first.** If it can be a `runtime/*.lua` module with no Rust
   surface, it must be. Rust is reserved for what Lua physically cannot reach:
   the draw path, the blit, the audio graph, input events, the filesystem
   beyond VFS, time before the first frame.
5. **Reload-safe by the book.** Mutable state lives in `State`-style tables;
   subsystems store *keys and descriptors*, never closures, wherever the
   value must survive a live reload (`draw` queues descriptors, not draw
   functions; `tween` stores target tables + field names). The one legitimate
   exception — one-shot gameplay callbacks — is documented per subsystem
   ("re-register in `_init`") instead of being papered over.
6. **Gate like the GPU surface does.** Platform-limited features follow the
   `gpu_caps` discipline: a cheap probe, a value that names what is available,
   and a catchable error that points at the fallback — a game degrades instead
   of dying. Enhancement-only features (rumble) deviate deliberately: they
   return a success boolean instead of raising, because missing rumble is not
   a capability contract the game branched on.
7. **One screen of API.** If a subsystem's cheat-sheet entry does not fit in
   one README screen, it is two subsystems. This is what keeps the engine
   "more simple than Love2D": the total API grows one screen at a time, never
   ten.
8. **Every feature lands with the full kit.** Example under `examples/`,
   headless test, both-flavor gates, meta stub, loveify stub, README
   cheatsheet, CHANGELOG — the checklist is `0001-workflow-standards.md`, and no
   feature is "done" with items unticked.

## Phase 1 — Foundation wins

Status: **Semi-Active** (landed v3.0.0) — every Phase 1 item shipped: the
auto-tick seam, `timer`, `tween`, `anim`, `spatial`, the draw queue,
`preload`, `i18n`, `effect.transition`, and save slots, each with the full
kit (meta stubs, shim entries, examples, probe rows, headless coverage,
cheatsheet + guide). The per-item implementation records live in
`0003-implementation-plan.md` (P1.1-P1.9, marked there); this doc keeps the
verdicts. Read only when revisiting the plan's rationale.

Zero or near-zero engine risk. One small engine seam, then five Pure-Lua
subsystems and two small engine extensions. Everything here is shippable in
independent patch series, each with the full kit.

### 0. Auto-tick seam (prerequisite, Engine, S, [mid])

The one engine change Phase 1 needs. `runtime/*.lua` modules are `include_str!`
+ eval'd once per VM today (`core/api/mod.rs:57` `setup_api`); a single Lua-side
dispatcher — `__usagi_tick(dt)` in `runtime/tick.lua` — is invoked from
`run_update` before the game's `_update` (`session/frame.rs:281`), but only if
the global exists. Subsystems register tickers into a plain table
(`__usagi_tick.order = { timer, tween, anim, ... }`); anything absent is simply
not registered. F5 rebuilds the VM and re-seeds the seam for free; live reload
does not touch it (it re-runs game chunks only, per the reload semantics —
`core/assets/script.rs`).

Why Lua-side dispatch: the registry is inspectable (`usagi.dump`), reload-safe
by being re-created per VM, and the ordering rule ("timer before tween before
anim") stays in Lua where contributors can read it. Why Rust-side *invocation*:
the session loop must guarantee the tick happens even when the game forgets —
principle 1.

Design note: the tick runs **before** `_update` with the same scaled `dt`
(effect slow-mo/hitstop apply to subsystems exactly as they apply to the game —
freezing the world freezes its tweens, which is the correct feel), and never
runs during hitstop, matching `run_update`'s existing skip gate. When
`config.fixed_update` is set (10a), the same `__usagi_tick` fires once per
logical step rather than once per rendered frame — the seam is unchanged, only
its invocation cadence changes; the per-step `dt` is the fixed step.

### 1. `timer` (Pure Lua, S, [low]) — suggestion 21

Use cases: boss spawn after 2 s ("after 2 seconds, spawn the boss"), spawner
every 0.5 s, delayed hitstop windows, co-op notice banners, level timed events —
the manual `State.timer` accumulation every example currently writes by hand
(`snake/`, `notetris/` DAS/ARR, `waypoint/`).

```lua
-- every call returns an id; timer.cancel(id) stops it
timer.after(2.0, spawn_boss)                -- once, scaled seconds
timer.after_frames(30, spawn_boss)          -- once, frames (pixel-art rhythm)
timer.every(0.5, tick_wave, {count = 10})   -- repeats 10 times, then stops
timer.every(0.5, tick_wave)                 -- repeats forever
timer.pause_all() / timer.resume_all()      -- cutscene gates
timer.cancel(id) / timer.clear()            -- clear() is legal inside callbacks
```

Design notes: state lives in a module table seeded as `Timer = Timer or {...}` —
survives live reload (principle 5); callbacks are the one deliberate exception,
documented as "re-registered in `_init` or keyed through `State`" (the reload
docs' keys-not-closures rule). Auto-ticked (seam 0), so no pump call. Pause menu
freezes it for free because the tick sits behind the pause gate. Callbacks fire
*after* the tick sweep, never re-entrant mid-sweep; a callback registering a 0 s
timer defers to the next frame — deterministic and testable.

Example: `examples/timer/` — wave spawner + banner; headless test asserts
N frames produce exactly the expected callback sequence on both flavors.

### 2. `tween` (Pure Lua, S, [low]) — suggestion 10

Use cases: UI slide-in/out, camera pans (feeds Phase-2 camera), music
crossfades (`music/` already hand-rolls `util.approach` toward a target),
stat-bar fills, color lerp on palette slots.

```lua
tween.to(player, "x", { to = 320, time = 0.8, ease = "sine_in_out" })
tween.to(panel, {"y", "alpha"}, { to = { 40, 1 }, time = 0.3 })
local id = tween.to(sfx_vol, { to = 0, time = 1.0, on_done = audio.stop_music })
tween.stop(id) / tween.stop_all(target) / tween.count(target)
```

Design notes: stores `(target_table, field_name, from, to, t, dur, ease_name)`
— **keys not closures** (principle 5), so a live reload re-reads the ease by
name from `util.ease`; `on_done` is the documented exception, keyed the same
way as timer callbacks. Eases are `util.ease` string names — zero new easing
math to maintain. Auto-ticked. Conflicts (two tweens on one field) resolve
last-wins with a documented rule, plus `tween.stop_all(target)` for callers
that care.

Example: `examples/tween/` — menu panel + music fade + easing-name gallery.

### 3. `anim` (Pure Lua, S, [low]) — suggestion 9

Use cases: walk cycles, idle bob, one-shot explosions with an on-complete hook,
frame-timed boss patterns — every non-trivial game re-implements this over
`gfx.spr`/`sspr` indices today (`multiple_sprites/` is the hand-rolled demo).

```lua
State.player_anim = anim.new_machine({
  idle = { frames = { 1, 2, 3, 4 }, fps = 6, loop = true },
  walk = { frames = { 10, 11, 12, 11 }, fps = 10, loop = true },
  boom = { frames = { 20, 21, 22 }, fps = 14, loop = false,
           on_complete = "despawn" },   -- State key, not a closure
})
anim.auto(State.player_anim)            -- optional: engine ticks it every frame
anim.play(State.player_anim, "walk")
anim.update(State.player_anim)      -- advance manually, or let the seam
                                    -- auto-tick machines registered with anim.auto()
gfx.spr(anim.frame(State.player_anim), x, y)
```

Design notes: `on_complete` takes a **string key resolved against the owner
table** (`State.despawn`) at fire time — reload-safe and dump-friendly.
Machines are plain tables; `usagi.dump` prints them; save file cannot contain
them (functions-free by construction, matching the save shape rules).
Sprite-sheet indexing follows `gfx.spr` (1-based, `SPRITE_SIZE` cells), so no
second indexing convention is born.

Example: `examples/anim/` — 4-direction walker + one-shot effect.

### 4. `spatial` (Pure Lua, S, [low]) — suggestion 5

Use cases: bullet-hell broad phase (be-the-bullet-class games), enemy
awareness radii, worm/cluster games, the future `physics` broad phase. Games
with hundreds of entities cannot afford all-pairs `util.rect_overlap` loops.

```lua
local grid = spatial.new(32, 32)          -- cell size; recreate per scene
spatial.insert(grid, id, x, y, w, h)      -- id = any Lua value (entity ref or int)
spatial.move(grid, id, x, y)              -- update without rehashing the id
spatial.remove(grid, id)
local hits = spatial.query_rect(grid, { x = px, y = py, w = 4, h = 4 })
local near = spatial.query_circle(grid, { x = px, y = py, r = 40 })
```

Design notes: uniform grid (a quadtree is more code and slower at pixel-art
entity counts; the doc records this decision so it is not re-litigated).
Returns *candidate* ids — narrow phase stays the game's job with `util.*_overlap`
(the engine's existing detect pair is deliberately kept as the narrow phase).
No engine state, no tick; survives reload trivially. Shape conventions are the
`runtime/util.lua` shapes (`{x,y,w,h}`, `{x,y,r}`) with the same `assert_shape`
error style — one table-shape dialect across the engine.

Example: `examples/spatial/` — 5 k bullets vs 200 enemies, query cost overlay.

### 5. `draw` — Y-sort / layers / z-order (Pure Lua, S, [low]) — suggestions 17+18

Use cases: top-down and isometric draw order (the single most hand-rolled
pattern in the genre), particle-under/over-sprite layering, UI above world,
portals and depth fakes. Today the only tool is call order.

```lua
-- in _update (or right before flush): descriptors, not closures
draw.queue({ img = "player", x = p.x, y = p.y, layer = "world" })
draw.queue({ img = "tree",   x = t.x, y = t.y, layer = "world" })
draw.queue({ img = "shadow", x = p.x, y = p.y, layer = "floor" })
draw.queue({ kind = "custom", key = "draw_boss_aura", z = 5 })
-- in _draw, after all queues:
draw.flush()   -- sorts layers (declared order) -> z -> y, then draws
```

Design notes: entries are **descriptors** (image name + args, or a `kind` key
resolved to a function stored in `State` at flush time) — closures can neither
survive reload nor be dumped, and descriptors keep the queue saveable for
debugging. Layer order is declared once (`draw.layers("floor", "world", "fx",
"ui")`); within a layer, `z` then `y` ascending. Flush executes in `_draw` on
the immediate renderer — the engine's batching semantics per call are unchanged
(same-call batches still batch). This is Pure Lua precisely because the engine
is immediate-mode; an engine-side retained draw list would be a renderer
rewrite for zero new capability (recorded as a rejected alternative). When
`config.fixed_update` is set (10a), `_update` runs N times per rendered frame
— queue from `_draw` (once per frame) or rely on `flush()` clearing the queue;
recommended: queue from `_draw**.

Example: `examples/draw_sort/` — top-down character walking behind/in front of
props, with layer debug view.

### 6. `preload` (Pure Lua, S, [low]) — suggestion 22

Use cases: loading screens that do not hitch, spreading N JSON/text reads
across frames with a progress bar — the pure-Lua answer that needs no async
machinery: files load synchronously anyway, the *spread* is what removes the
hitch.

```lua
-- _init
loader = preload.new({ "levels/01.json", "levels/02.json", "dialog/intro.txt" })
-- _update: returns "loading" | "done"
if preload.step(loader) == "done" then State.scene = "title" end
-- _draw
local p = preload.progress(loader)   -- 0..1
gfx.rect_fill(0, 100, GAME_W * p, 4, gfx.COLOR_GREEN)
```

Design notes: one file per frame is the default; `preload.step(loader, n)`
tunes the budget. Values land in `loader.results` keyed by path; reads use the
existing VFS (`usagi.read_json`/`read_text`) so dev/export/bundle semantics are
inherited unchanged. Live reload re-runs the chunk — loaders are cheap to
re-create; document that pattern rather than fighting it.

Example: `examples/preload/` — 40-file level set with a bar and a per-frame
time readout.

### 7. `i18n` (Pure Lua, S, [low]) — suggestion 16

Formalizes exactly what `examples/localization/` demonstrates (per-locale JSON
string tables + lookup swap) so games stop copying the pattern by hand.

```lua
i18n.load({ en = "data/strings/en.json", es = "data/strings/es.json" })
i18n.locale("es")                          -- falls back to the load() order
gfx.text(i18n.t("menu.play"), x, y)
gfx.text(i18n.t("found_apples", { n = 3 }), x, y)  -- "{{n}} apples found"
i18n.locale()                              -- returns current
```

Design notes: `{{var}}` interpolation, dot-path keys, missing-key fallback
chain = load order, then the key itself in brackets (visible, greppable, never
a silent blank). Locale table loaded via `usagi.read_json` so live reload picks
up edited strings without F5 — the example's best property, inherited. CJK and
other scripts keep riding `usagi font bake` (no change).

Example: `examples/i18n/` — extends the existing localization example with
interpolation + fallback.

### 8. `effect.transition` (Engine, M, [low]) — suggestion 11

Use cases: scene fades, battle wipes, iris-out on death, shader-based
dissolves later. The engine already owns a post-`_draw` overlay slot (flash:
`frame.rs:314-318` draws after `_draw`, before the blit's shader scope) — a
transition is a second, stateful overlay next to it.

```lua
effect.transition(0.6, "fade", gfx.COLOR_BLACK)      -- half in, auto-hold, half out
effect.transition(0.6, "wipe_left")
effect.transition(0.6, "iris", { x = boss.x, y = boss.y })
-- the safe moment to switch scenes:
if effect.transition_covered() then SwitchScene("gameplay") end
effect.transition_cancel()
```

Design notes: **poll API, no callbacks** — a Lua callback fired from the engine
overlay path would need a registry key (menu_item precedent), drain-on-reset
rules, and reload questions; `transition_covered()` gives games a frame-exact,
reload-trivial hook at the one moment that matters. Duration halves are
in-hold-out by default; `transition(0.6, "fade", color, { hold = 1.0 })` for a
cover-then-cut. Overlays draw in game pixels inside the RT (like flash), so
shake/scale semantics stay untouched. State machine lives in `core/effect.rs`
beside the existing timers; cleared by `effect.stop()` and on F5 like its
siblings. Shader-dissolve transitions deliberately wait for Phase-3 targets —
noted in the doc so nobody forces it early.

Example: `examples/transition/` — fade/wipe/iris between two scenes.

### 9. Save slots + version (Engine S + Pure Lua S, [low]) — suggestions 14+15

One engine diff, one runtime helper.

```lua
-- engine: optional trailing slot name; nil = the classic "save.json" (v2.4.1 compatible)
usagi.save(state)                     -- unchanged
usagi.save(state, "autosave")         -- save-<slot>.json, same dir, same shape rules
local s = usagi.load("autosave")      -- nil when absent (same contract as load())
usagi.save_slots()                    -- { "autosave", ... } dense array
usagi.save_delete("autosave")         -- idempotent

-- runtime: migration helper (pure Lua)
local data = save_migrate(usagi.load(), 1, 2, {
  [1] = function(d) d.v2_position = { x = d.x, y = d.y }; d.x, d.y = nil, nil; return d end,
})
```

Design notes: the engine diff is one optional parameter threaded through
`core/persistence/save.rs` (`save.json` → `save-<sanitized-slot>.json`; web key
`usagi.save.<game_id>.<slot>`; atomic tmp+rename untouched; shape validation
untouched). Slots are **names, not indexes** — UIs label them, and save-file
inspection stays human-readable. Versioning is a *convention*: the doc directs
games to store `data.version` at write time; `save_migrate` (runtime Lua, next
to `runtime/util.lua`) applies a migration table and errors loudly on missing
steps — a broken migration should fail at the loading screen, not mid-run.
`SaveInspector` (tools) learns the slot arg so dev tooling keeps parity.

Example: `examples/save_slots/` — three slots + a version-1→2 migration walk.

## Phase 2 — Engine-backed ergonomics

Status: **Semi-Active** (landed v3.0.0) — every Phase 2 item shipped:
`camera` (P2.1 flagship), `audio` buses (P2.2), `input.rumble` (P2.3),
`console` (P2.4), `physics` (P2.5), `tile` (P2.6), `nav` (P2.7), `rng`
(P2.8), the profiler overlay (P2.9), `gfx.clip_begin/end` (P2.10),
`config.fixed_update` (P2.11), the boot splash addition (P2.12), and the
whole-palette theme swaps (P2.13). The per-item implementation records live
in `0003-implementation-plan.md`.

Each item here is its own patch series with the full gate set. One flagship
(camera); the rest bounded. The Pure-Lua members (`tile`, `nav`) ride the
Phase-1 seam and carry no engine risk — they sit in this phase because they
are most useful once `spatial`/`physics` exist. (Feature numbers run across
phases; 18–19 are the Phase-3 GPU items, so Phase 2 reads 10–17 then 20–21.)

### 10. `camera` (Hybrid, M–L, [mid]) — suggestion 1 — **the flagship**

The most requested missing feature (scrolling games, boss arenas, followers).
Verified absent everywhere; every scrolling example hand-rolls it.

```lua
camera.push()                  -- world space from here until pop()
camera.pop()                   -- back to screen space (UI, HUD)
camera.set({ x = p.x, y = p.y })            -- direct placement
camera.follow(p, { deadzone = { w = 32, h = 16 }, lerp = 0.15 })
camera.bounds(0, 0, map_w, map_h)           -- world clamp; nil clears
camera.x / camera.y                          -- read back (rounded to game pixels)
local wx = camera.screen_to_world(input.mouse()).x
```

Design decisions, each recorded because they will be re-argued:

- **Pan first; zoom and rotation deferred.** Pixel-perfect rendering
  (`render.rs` `game_view_transform`, integer-floor policy) makes fractional
  zoom a quality trap; zoom lands later, integer-only, as a separate additive
  change. Rotation has no pixel-art caller today. This keeps the flagship's
  blast radius to "translate every draw call", which is reviewable.
- **Where the offset applies:** inside the RT draw path, at emit time — the
  same place sprites/shapes/text already resolve coordinates
  (`api/gfx/draw.rs`, `rlgl.rs`, `shape.rs`, `text.rs` subtract
  `camera.offset()` from game-pixel coordinates). The blit and
  `game_view_transform` are untouched; `effect.screen_shake` keeps applying at
  the blit (`frame.rs:335-339`), so shake composes with camera for free —
  **one shake system, not two** (recorded: the camera does not grow its own
  shake).
- **Push/pop over a stack** (`GfxCtx` gains a small camera stack; default
  frame state = screen space) so `_draw` keeps its existing semantics: UI
  drawn after `camera.pop()` behaves exactly like today. Games that never
  call `camera.*` see zero change — the null camera is identity.
- **Mouse/touch convert at read time:** `input.mouse()` keeps returning
  screen-space game pixels (unchanged contract); `camera.screen_to_world`
  converts. Touch overlay rects are window-space and stay outside the camera.
- **Rounding:** camera offset rounds to whole game pixels at emit, so pixel
  art never lands on half-pixels mid-follow.
- Reload: camera state lives engine-side, keyed to the session like
  `usagi.elapsed` — F5 resets it; live reload never touches it.
- Platform matrix: all platforms (it is arithmetic, not GL). No `gpu_caps`
  interaction.

Example: `examples/camera/` — side-scroll follower with deadzone, world
bounds, screen_to_world crosshair, HUD drawn after `pop()`.
Tests: headless draw-path tests assert emit-time offset rounding; the
existing batch tests (`api/tests/batch.rs`) gain a camera-active variant to
prove batching is unaffected.

### 10a. `config.fixed_update` — fixed timestep (Engine, M, [mid]) — addition G

The analysis gap fixed: games that want frame-rate-independent logic get a
single config knob instead of the recipe they currently copy. Not a subsystem
(no state, no lifecycle) — the session loop reads the field and switches to an
accumulator; subsystems are unaffected except in cadence.

```lua
-- _init
config.fixed_update = 1/60    -- seconds per step; nil = variable dt (default)

-- _update(dt)    -- dt is exactly 1/60, called N times per rendered frame
-- _draw(alpha)   -- NEW optional arg: leftover-accumulator fraction in [0,1)
```

Design decisions: **accumulator in `run_update`** — `acc += real_dt * time_scale`,
`while acc >= step and steps < MAX_STEPS do tick_seam(step); _update(step); acc -= step; steps++ end`.
`MAX_STEPS` cap (~5) prevents the spiral of death; overrun drops the remainder
and logs once via `diag`. **Auto-tick seam runs once per fixed step**, not per
rendered frame — `timer`, `tween`, `anim` advance in lockstep with `_update`,
so `timer.after(2)` is 120 fixed steps regardless of frame rate. **Slow-mo /
hitstop / pause** keep their existing semantics: slow-mo scales the accumulator
input (frame-rate-independent slow-mo), hitstop and pause skip accumulation
matching the existing skip gate. **`_draw(alpha)` is additive** — games that
declare `function _draw()` get nil and behave exactly as today; games that
declare `_draw(alpha)` get the interpolation fraction. **Default `nil` = current
behavior, bit-for-bit** — opt-in by setting the field, no `enable_subsystems`
table. **Real-time vs. stepped:** `effect.transition`, `audio.duck`,
`input.rumble` durations stay wall-clock (`core/effect.rs` already uses scaled
real `dt`); stepped delays use `timer`. **Physics** rides `config.fixed_update`
when set (one accumulator, not two); when `nil`, physics keeps its own internal
accumulator. **`draw` queue** when fixed_update is set: queue from `_draw` (once
per frame) or rely on `flush()` clearing the queue — recommended: queue from
`_draw`. **`preload`** budget is per step; call `preload.step` from `_draw` for
a per-frame budget. **Profiler** gains `steps/frame` and `acc` readouts.
**`usagi.elapsed`** stays wall-clock; stepped time is a separate read if needed.

Example: `examples/fixed_step/` — platformer with `_draw(alpha)` interpolation
plus a debug readout of steps-per-frame and accumulator. Headless test feeds
deterministic `dt` sequences (1/30, 1/144, 1/20) and asserts exact `_update`
call counts, every `dt == 1/60`, `alpha` matches leftover accumulator, and
hitstop/pause/slow-mo interaction cases.

### 11. `audio` buses (Engine, M, [mid]) — suggestion 12

```lua
audio.bus_volume("sfx", 0.8)      -- multiplies every sfx call
audio.bus_volume("music", 0.4)
audio.duck("music", 0.2, 1.5)     -- to 0.2x over 1.5 s (uses tween math internally)
audio.mute("sfx") / audio.unmute("sfx")
audio.buses()                     -- { "sfx", "music" } — fixed set in v1
```

Design decisions: **two fixed buses** (`sfx`, `music`) in v1 — routing tables,
per-bus pitch/pan and dynamic bus creation are recorded as future work only if
a game asks; volume multiplication happens at the existing per-call points
(`VoicePool` volume, `MusicLibrary.game_volume`), so the diff is bounded to
`core/assets/audio/*` plus a new `api/audio.rs`. `music.mutate` keeps its
per-track semantics; bus volume composes multiplicatively (documented formula:
`final = call * library * bus * master`). Sliders, ducking-during-dialog, and
crossfade feel become three-line code. Persisted volumes ride the existing
`settings.json` path only if a game opts in via save — the engine does not
silently persist bus changes.

Example: `examples/audio_bus/` — slider UI, dialog duck, mute toggle.

### 12. `input.rumble` (Engine, S, [low]) — suggestion 13

```lua
if input.rumble(0.6, 0.15) then ... end   -- strength 0..1, seconds
input.rumble_stop()
```

Design decisions: wraps `SetGamepadVibration` (present in the sola fork's
`raylib/src/core/input.rs`) on the pad `input.last_source()` last saw.
**Deliberate deviation from the stub discipline:** returns `false` instead of
raising on unsupported platforms (web, Android today, macOS) — rumble is
enrichment, not a capability contract, and erroring would force every game to
pcall a juice call. strength/duration clamp; concurrent calls take the max
remaining, matching the effect-timer stacking rule. Platform matrix table goes
in README with the input docs.

Example: folded into `examples/input_test/` (a rumble row) rather than a new
directory — one screen of API does not need its own example.

### 13. `console` (Engine, M, [mid]) — suggestion 20

The live-reload companion: turn the passive feature into an active debugger.

```lua
-- game side: register commands (keys not closures — resolved from State)
usagi.console_cmd("heal", "heal_player")
-- runtime, with console open (` key, dev builds only):
> State.player.hp = 99        -- executes in game env
> usagi.dump(State.player)
> heal 99                     -- registered command
> reload                      -- forces the same seam a save does
```

Design decisions: **dev builds only** (`usagi.IS_DEV` gate; a release export
contains no console code path, like captures), toggled by a configurable key
(default backtick; excluded from game input via the existing `InputSwallow`
machinery that the pause menu already uses), pauses `_update` while open
(reusing the pause gate) and draws a scrolling buffer + input line after
`_draw` (same overlay slot discipline as touch overlay). Evaluation runs in
the game's Lua env — printed output lands in the buffer via a print shim.
Module lives in `src/features/console.rs` (layering rule: `core ← features ←
session`); history + tab-complete of globals in v2. Reload rules: the command
*registry* stores keys, resolved at invocation, so live reload re-binds
commands for free.

Example: `examples/console/` — two registered commands + prompt to inspect
`State`. Tests: headless test feeds input lines through the eval seam and
asserts effects on `State`.

### 14. `physics` (Pure Lua, M, [mid]) — suggestion 4

```lua
local world = physics.new({ gravity_y = 300 })
local ball = physics.body(world, "circle", { x = 10, y = 10, r = 4 },
                          { bounciness = 0.8, friction = 0.1, layer = "player" })
physics.body(world, "rect", { x = 0, y = 100, w = 320, h = 8 }, { layer = "floor", static = true })
physics.step(world)                        -- auto-ticked; call only to step manually
for hit in physics.collisions(world, ball) do ... end   -- (other, normal_x, normal_y)
```

Design decisions: AABB + circle bodies only; positional resolution with
optional velocity integration (the `mouse_physics/` solver generalized, not a
rigid-body engine — non-goals recorded: joints, continuous collision, stacks
of many boxes). Broad phase = `spatial` (Phase 1); collision layers are named
strings with a per-body mask (`collides_with = { "floor", "enemy" }`). Steps
on the auto-tick seam with an internal fixed-step accumulator (the `snake/`
pattern, now engine-owned for physics only), or rides `config.fixed_update`
when set (one accumulator, not two), so behavior is frame-rate
independent. Auto-tick can be suspended per world (`world.paused = true`) for
cutscenes. The "vast majority of 2D pixel-art needs" claim from the analysis
holds: platformer character controllers, bouncing bullets, push-out crates —
all three are < 100 lines on top of this surface.

Example: `examples/physics/` — platformer controller + bouncy bullets +
pushable crates.

### 15. Profiler overlay (Engine, M, [mid]) — suggestion 23

```lua
-- no Lua API; dev-build overlay on the existing `~` key: fps -> profiler -> off
-- shows: update ms / draw ms / blit+overlay ms, p50/p99 from diag.Sampler,
--        draw-call + batch counts, lua heap KB, GC runs, steps/frame + acc
--        (when config.fixed_update is set) — read from diag.rs state
```

Design decisions: reads the `USAGI_VERBOSE` sampler structures already
collected by `diag.rs` (per-frame record at `frame.rs:249`) instead of adding
a second measurement path; sampling stays active when the overlay is on even
without the env var (one flag flip). Update/draw/blit split falls out of the
existing frame-loop sections (time `run_update`, `run_draw`,
`blit_and_overlay`). Draw-call/batch counters increment at `emit_sprites` and
the vb fast path — three counters, no hot-path cost. Ships in `features/`
(dev-only like captures). GPU timing is explicitly out of v1 (GL timer queries
are driver-minefields; the GPU story stays `gfx.gpu_caps` + the smoke logs).

Example: folded into `examples/diagnostics.lua` (it already creates the
allocation pressure the overlay visualizes).

### 16. `gfx.clip_begin` / `gfx.clip_end` (Engine, S, [low]) — addition D

```lua
gfx.clip_begin(4, 4, 100, 60)   -- scissor within the RT, game pixels
-- draws here are clipped (minimap viewport, dialog panel, portal)
gfx.clip_end()
```

Design decisions: one scissor rect, stack depth 1 in v1 (nested clip = error
naming the rule — depth > 1 is where correctness bugs breed), bounds clamped
to the RT, cleared at frame end like the rest of the RT state. Wraps
`BeginScissorMode` inside texture mode — available on every platform including
GLES2/WebGL2 (no caps interaction). Unblocks minimaps *before* Phase-3 render
targets exist (clip + offset drawing today; `gfx.target` tomorrow).

Example: folded into `examples/shapes.lua` plus a minimap panel in the
`camera` example.

### 17. `gfx.batch_begin` / `gfx.batch_end` — **Deferred** (suggestion 19)

Honest verdict: the real batching wins already shipped — per-call batching
(`sspr_batch` family), the `gfx.buffer` staging path, and the GPU batch family.
An explicit begin/end only pays off if profiler evidence shows games losing
batch cohesion *across* calls that share state (e.g. interleaved `spr` +
`rect_fill` on one texture). Trigger to revisit: a profiler-overlay trace
(15) from a real game showing batch-count regression vs. draw count. Recorded
now so the suggestion is not silently lost — and so nobody builds it without
the number.

### 20. `tile` — tile collision queries (Pure Lua, M, [mid]) — suggestions 7 + addition B

The precondition the analysis itself noted ("if you add a tilemap system").
Verdict: add the **collision** half as a subsystem; keep the **rendering**
half in examples (`tiled/`, `ldtk/`, `level_from_csv/`, `level_from_json/` are
already four rendering teachers — an engine renderer would freeze a format
war the examples currently settle by demonstration).

```lua
State.map = tile.new(16, 16, 60, 34)            -- tile size, grid size
tile.set_solid(State.map, 5, 7)                 -- or bulk: tile.set_row(...)/from_grid(...)
if tile.is_solid(State.map, 5, 7) then ... end
if tile.solid_at(State.map, p.x, p.y) then ... end            -- world pixels -> tile
local hit = tile.query_rect(State.map, { x = ..., y = ..., w = ..., h = ... })
local land = tile.raycast(State.map, x0, y0, x1, y1)          -- first solid tile or nil
```

Design decisions: solidity is a boolean grid in v1 (cost-per-tile, layers, and
one-way platforms are recorded follow-ups), queries are the same rect/circle
shape dialect as `util`/`spatial`, world→tile conversion uses the map's own
tile size (no global coupling to `SPRITE_SIZE` — Tiled maps are arbitrary).
Pairs naturally with `physics` static bodies (a 20-line bridge in the example,
not in the engine).

Example: `examples/tile_collision/` — platformer walking a `level_from_json`
grid with `tile` queries.

### 21. `nav` — grid pathfinding (Pure Lua, M, [mid]) — suggestion 8

```lua
local navg = nav.grid(60, 34)
nav.set_cost(navg, 12, 5, 3.0)        -- mud; default 1; math.huge = blocked
local path = nav.path(navg, { x = 2, y = 3 }, { x = 40, y = 30 },
                      { diagonal = true, reject_diagonal_corners = true })
-- path = { { x = 2, y = 3 }, ... } tile coords; nil when unreachable
```

Design decisions: A* over a binary heap, 4/8-neighborhood with the
corner-cutting guard, per-tile cost, path smoothing left to games (steering
on top of `waypoint`-style following is a one-liner the example shows).
Static-cost maps only in v1 (re-planning per frame on small grids is fast
enough that dynamic incrementality is unneeded at pixel-art scales — recorded
decision). The Android API-probe harness (`examples/android/`) gains a nav
row, so the subsystem is proven on-device like every other API.

Example: `examples/nav/` — enemies pathing around obstacles, cost-field
debug view.

## Phase 3 — GPU depth

Status: **Semi-Active** (landed v3.0.0) — both items shipped: `gfx.target_*`
render targets (P3.1) and the multi-pass shader chains (P3.2), plus the
per-sprite shader scopes (P3.3) that consume them at emit time. Original
sequencing note kept below for the record.

Two items, both GPU: render targets and the shader chains that consume them.
They depend on each other and on the internal RT groundwork from
`0100-gpu-improvements.md` P2. All-platform note up front: render textures exist on
every backend the fork ships (GLES2/WebGL2 included) — **targets are not
compute-gated**; only the P2 compute-post ping-pong stays `gl43`.

### 18. `gfx.target` — render targets (Engine, L, [high]) — suggestion 2

```lua
local mini = gfx.target_new("minimap", 64, 64)
gfx.target_begin("minimap")   -- DrawScope redirects; clears to transparent
-- ... normal draw calls, at minimap resolution ...
gfx.target_end()
gfx.target_draw("minimap", 4, 4, { alpha = 0.9 })      -- in the main RT
gfx.target_size("minimap")                              -- 64, 64
```

Design decisions: named targets owned by the session (registry + drop order
respecting the documented field-order invariant — GPU resources drop before
`RaylibHandle`); `DrawScope` gains a target **stack** (the handoff invariant in
README_DEV "Draw Context Handoff" is the invariant to extend, carefully);
targets render at POINT filter by default (pixel-art), `linear` opt-in for
post buffers; `target_begin` while another target is open = error (no implicit
recursion); blit stays last. Unlocks: minimaps, portals, mirrors, UI layers,
the missing "draw the world twice" family. Readback (`target_px`) rides the
existing query/TTL path (`query.rs`). Test plan mirrors the petri discipline:
one example + `get_px`-style raster probe, smoke trio green on llvmpipe.

Example: `examples/render_target/` — minimap + a portal pair.

### 19. Multi-pass shader chains (Engine, M, [high]) — suggestion 3

```lua
gfx.shader_chain({ "crt", "bloom", "grade" })   -- applied in order at blit
gfx.shader_chain(nil)                            -- back to single/no post
```

Design decisions: sequential full-screen passes over ping-ponged intermediate
targets at window resolution (the existing single-pass point generalizes —
same drain point in `blit_and_overlay`, N passes instead of 1); each pass
keeps the current uniform model (`shader_uniform` targets the active pass,
indexed form `gfx.shader_uniform("crt", name, v)` added additively); `_es`
variant resolution per pass unchanged. Costs one extra RT per pass — capped at
4 passes with a clear error. The six-uniform light cap and bloom-4K costs
already documented in `0100-gpu-improvements.md` apply verbatim.

Example: extends `examples/shader/` with a 3-pass chain scene.

## Additions beyond the suggestion list

| Addition | Verdict | Phase | One-line rationale |
| --- | --- | --- | --- |
| Auto-tick seam (0) | Engine prerequisite | 1 | Principle 1 ("call it and it works") is impossible for timer/tween/anim/physics without it; one hook, one rule. |
| `tile` collision (20) | Subsystem | 2 | Suggestion 7 presupposes it; the rendering half stays in examples. |
| Seeded RNG `rng` | Subsystem (Pure Lua, S, [low]) | 2 | `rng.lua` hand-rolls a PRNG today; a per-run stream with `seed`, `int(a,b)`, `pick(t)`, `shuffle(t)`, save/restore of state makes runs reproducible for tests, replays, and daily-seed games. Stock `math.random` stays untouched. |
| `gfx.clip_begin/end` (16) | Extension | 2 | Cheapest unblock for minimaps/dialog panels/portals; rides the existing RT model on all platforms. |
| `screen_to_world` (in camera) | Extension | 2 | A camera without input conversion forces every game to redo the math; verified absent. |
| API-conformance expansion (F) | Process | all | `examples/android/main.lua` already pcall-probes every public API; each new subsystem adds a row, keeping device coverage mechanical. |
| Fixed timestep (`config.fixed_update`) (10a) | Config | 2 | Promoted from "recipe in timer" once the analysis gap was noticed; config-value shape fits the loop-contract knob, not a subsystem. |
| Boot splash (`splash`) | Config | 2 | The "MADE WITH USAGI ENGINE" gate (engine branding, the Unity-personal analog): one boolean, default on; a frame-loop gate before the pause menu so the game simply has not started yet; any input skips to the fade. No Lua API, no meta stub - config class, like 10a. |

### 22. Boot splash (`splash`) — addition, landed

Landed as docs/0003 P2.12: default-on animated "MADE WITH USAGI ENGINE" gate
(logo hop + landing squash + text fade, wall-clock, ~1.8 s) before the game's
first frame; `splash = false` opts out. Config-only surface. The full
behavior contract (what does and does not run during the gate, the skip rule,
the palette-independence, the F5 rule) lives in README "Splash screen"; the
implementation record is the changelog entry and `core/splash/tests.rs`.

### 23. Whole-palette theme swaps (`gfx.palette_*`) — extension, landed

Landed as docs/0003 P2.13: `palette_define` / `palette_use` / `palette_reset`
/ `palette_active` / `palette_names` / `palette_colors`. The palette is the
engine's color spine (every `gfx` color arg is a slot); themes swap it 1:1 by
slot index at runtime — shapes/text/tints re-point immediately and the sprite
sheet + named images re-bake so art follows the theme. Switches refuse inside
`_draw`; the recolor cache clears per switch; F5 wipes the registry. Engine
UI stays `engine_color`-pinned. The editor-facing read-back
(`palette_colors`) doubles as the future native editor's picker row.

## Out of scope, with reasons

| Feature | Reason it stays out |
| --- | --- |
| Dirty-rect rendering (6) | Fights the renderer's actual shape: every frame draws fully into a fixed RT that is blitted once (`frame.rs:334-409`), with POINT scaling and batching designed around full redraws. The low-end-Android concern it targets is better served by the GPU batch family, resolution/fit options, and (after P1) Android compute. Revisit only if a real project shows CPU draw-bound frames at tiny resolutions. |
| User-defined input actions | The action system is a fixed 11-action bitmask (two `ACTION_COUNT` constants, a documented engine invariant, `core/input/mod.rs:88-157` + `action.rs`). Dynamic actions would re-shape input state for a convenience games emulate with `key_held`. Recorded as a *design boundary*, not a TODO. |
| ECS / entity framework | Games bring their own (`evolved.lua` in be-the-bullet). The engine's utility-first philosophy deliberately stops short of prescribing object lifecycles. |
| Rigid-body physics (Box2D-class) | Joints, islands, continuous collision — a permanent maintenance tail for a niche the lightweight `physics` surface does not target. |
| Scene-manager subsystem | `examples/scene_switching/` + the book's Scenes recipe already codify the 30-line pattern; a subsystem would over-formalize a thing games customize anyway. |
| Full tilemap render API | Four example loaders already teach rendering; only the collision half becomes an engine subsystem (20). |
| Networking, video playback | No current caller; engine scope is single-machine 2D pixel-art. |
| iOS export, WebGPU | Already planned in their own homes (README_DEV "Plans for the Future"; `WGPU_USAGI_ENGINE.md` with explicit triggers). Not re-planned here. |

## Sequencing and dependencies

```
auto-tick seam (0)
   ├── timer (1)  ──► tween (2) ──► anim (3)          (pure Lua chain)
   └── physics (14) ◄── spatial (4)
draw (5), preload (6), i18n (7)                       (independent, ship anytime)
effect.transition (8)                                 (engine overlay slot)
save slots+version (9)                                (engine persistence diff)
config.fixed_update (10a) ──► physics rides it when set
camera (10) ──► screen_to_world ──► [clip 16 helps minimap demos]
audio buses (11), rumble (12), console (13), profiler (15)
render targets (18) ──► shader chains (19)
tile (20) ──► nav (21)                                (independent of 18/19)
```

Recommended ship order within phases (risk ascending): **Phase 1:** seam →
timer → tween → anim → spatial → draw → preload → i18n → save slots →
transition. **Phase 2:** rumble → clip → fixed_update → camera → audio buses → physics →
nav → tile → rng → console → profiler → (batch_begin/end only on evidence).
**Phase 3:** targets → chains. Each numbered item is one patch series landing
with the full kit; nothing ships from phase N+1 while phase N has an open
regression.

## Relationship to 0100 P1-P6

| This doc | GPU doc | Coupling |
| --- | --- | --- |
| 18 render targets | P2 screen-bound compute post | Both need an engine RT pool; **build the pool once, P2 consumes it**. Targets first (all platforms), P2's compute ping-pong second (gl43). |
| 19 shader chains | P2 | Chains ride the same pass-drain point P2 defines; sequence targets → chains → P2 so each lands on stable ground. |
| — | P1 Android compute (ES 3.1) | Independent; unaffected by gameplay-phase features. Still the highest-value GPU item. |
| — | P3 queried caps | Prerequisite plumbing for P1; additive. |
| — | P4 per-instance sprite data | Complements `draw`/`anim` (per-instance rotation/tint on the SSBO path); no API coupling. |
| — | P5 per-sprite materials | Post-camera nicety; no coupling. |
| — | P6 WebGPU | Plan-only; triggers unchanged by this doc. |
