# Implementation Plan — Engine Implementation Plans for `0002-future-features.md`

Status: Active - Devs, Maintainers. Last reviewed: v2.4.1

Base: `rlyrvra/usagi@feature` = v2.4.1 (`8b13816`), `rlyrvra/sola-raylib@main` = `f503547`.
Read with `0002-future-features.md` (what and why) and `0001-workflow-standards.md` (the
gates every step below must pass). File paths are real paths in the current
tree; line references were verified against the base commit.

## Contents

- [Cross-cutting groundwork](#cross-cutting-groundwork)
- [Phase 1 implementations](#phase-1-implementations)
- [Phase 2 implementations](#phase-2-implementations)
- [Phase 3 implementations](#phase-3-implementations)
- [Test strategy](#test-strategy)
- [Rollout discipline](#rollout-discipline)

## Cross-cutting groundwork

### G1. Runtime subsystem pattern (how Pure-Lua subsystems land)

Today two runtime files exist and are wired in `core/api/mod.rs`:

```rust
// core/api/mod.rs (setup_api, line ~139-150)
let dump_fn = lua.load(include_str!("../../../runtime/usagi.lua")).eval()?;
let util_tbl = lua.load(include_str!("../../../runtime/util.lua")).eval()?;
lua.globals().set("util", util_tbl)?;
```

Every new Pure-Lua subsystem follows the same mechanical recipe:

1. New file `runtime/<name>.lua` — module table at the bottom, header comment
   stating what it is, reload behavior, and platform notes (house style from
   `runtime/util.lua`: shape-check args, `error(..., 3)` so the user's line is
   reported).
2. Wire it in `setup_api` right after `util`:

```rust
let timer_tbl = lua.load(include_str!("../../../runtime/timer.lua")).eval()?;
lua.globals().set("timer", timer_tbl)?;
```

3. Tick registration (seam G2) — the module appends itself:

```lua
-- bottom of runtime/timer.lua
local __tick = rawget(_G, "__usagi_tick")
if __tick then table.insert(__tick.order, { name = "timer", fn = timer.tick }) end
return timer
```

4. Meta stub `meta/<name>.lua` (new file, `---@meta` header, one class +
   function blocks — same format as `meta/effect.lua`), no `.luarc.json`
   change needed: `workspace.library: ["./meta"]` loads every file in the dir.
5. Loveify stub in `examples/loveify/usagi_shim.lua` (documented no-op policy:
   a subsystem implemented in Lua *can* be ported for real later, but the
   required shim entry is a stub table so games parse and load).
6. Cheatsheet row in `README.md` (`### Cheatsheet` block) + one-screen user
   section + CHANGELOG entry — the standing checklist from
   `DEVELOPING.md "Adding New Functions and Constants"`, extended by
   `0001-workflow-standards.md`.

### G2. The auto-tick seam (the only shared engine change in Phase 1)

**Goal:** subsystems tick without the game remembering to pump them.

`runtime/tick.lua` (new, ~30 lines):

```lua
-- Frame dispatcher for engine-shipped Lua subsystems. Runs before the
-- game's _update with the same scaled dt, and never during hitstop
-- (the engine skips it together with run_update). Order is fixed:
-- timer fires callbacks first, then tweens advance, then animations.
local M = { order = {} }
function M.run(dt)
  for i = 1, #M.order do
    M.order[i].fn(dt)   -- subsystems swallow their own errors? No:
  end                   -- an error here is a game-visible error, raised
end                     -- exactly like a _update error (record_err path)
return M
```

`core/api/mod.rs` — after the runtime tables are installed:

```rust
let tick = lua.load(include_str!("../../../runtime/tick.lua")).eval()?;
lua.globals().set("__usagi_tick", tick)?;   // underscore: not game-facing
```

`session/frame.rs` — inside the existing hitstop gate, immediately before
`run_update` (~line 210-214, where `scaled_dt` is computed):

```rust
if !effects.frozen() {
    if let Ok(tick) = lua.globals().get::<_, LuaFunction>("__usagi_tick") {
        tick.call::<_>(scaled_dt)?;   // routed through wrap()/record_err like _update
    }
    run_update(lua, scaled_dt)?;
}
```

Invariant notes:

- Cached like `_update` (fetch once per VM into `Option<LuaFunction>`; refresh
  on reload alongside the `_update`/`_draw` refetch at `reload.rs:74-75`).
- **Cadence when `config.fixed_update` is set (P2.11).** The seam call shown
  above is the variable-dt path. When the game sets `config.fixed_update = 1/60`,
  the same `__usagi_tick` is invoked once per fixed step — see P2.11 for the
  accumulator. The seam contract itself is unchanged: same `__usagi_tick`, same
  ordering (`timer → tween → anim`), same skip gate on hitstop/pause; only the
  number of invocations per rendered frame changes (1 → N).
- Not game-facing API: documented in README_DEV (architecture), absent from
  the README cheatsheet and from meta stubs.
- F5 rebuilds the VM and re-runs `setup_api`, so the seam self-heals; the
  subsystem tickers re-register (their tables are fresh) — no special reset
  code.
- Live reload re-runs game chunks only, never runtime files; subsystem module
  tables keep their identity like any other VM state. Games that want to reset
  subsystems call `timer.clear()` / equivalents from `_init` (documented rule).

Patch: one series `feat: runtime subsystem tick seam + timer` (seam + first
consumer together, so the seam ships with a user, per the no-caller rule the
GPU doc enforces).

### G3. Platform gating and caps (reuse, do not reinvent)

- Capability probes: follow the `require_compute()` pattern in
  `core/api/gfx/gpu.rs` — one probe, one catchable Lua error naming the
  backend and the fallback.
- Enhancement-only features (rumble) deviate deliberately: return `false`
  instead of raising (rationale recorded in FUTURE_FEATURES).
- Every engine feature documents its platform row in README next to its
  section (the GPU section's platform table is the model):
  Windows / Linux / macOS / Android / web / `gles` build.

### G4. Invariants every engine diff must respect (from README_DEV)

1. Rust callbacks never return `Err` across Lua frames — all new Lua-facing
   Rust functions validate through `core/lua/wrap.rs` (`wrap`/`fallible`).
2. New session-held GPU/RT resources must drop before `RaylibHandle`
   (field order in `session/mod.rs`) — applies to Phase-3 target registry.
3. Layers: `core` must not import `session`/`features`/`cli` (`just layers`
   enforces). Console/profiler land in `features/`, not `core/`.
4. `buffer_addr` stays lightuserdata; any new address-like API follows it.
5. Reload must never half-apply: any new reload-adjacent state (none planned
   in Phase 1) compiles before it mutates.
6. Two `ACTION_COUNT` constants stay in sync; the 11-action bitmask is not
   extended by gameplay features.

## Phase 1 implementations

All landed v3.0.0 (see the per-item "landed" marks)..

### P1.1 `timer` — runtime/timer.lua (Pure Lua) — landed

Files: `runtime/timer.lua` (new ~150 lines), `meta/timer.lua` (new),
`examples/timer/` (new), `examples/loveify/usagi_shim.lua` (+stub), README,
CHANGELOG.

Core data:

```lua
local timer = {}
local T = { next_id = 1, live = {}, sweep = {} }
-- live[id] = { at = seconds_remaining, every = seconds|nil,
--              frames = frames|nil, count = remaining|nil,
--              fn = callback, paused = bool }
function timer.after(sec, fn) ... end
function timer.after_frames(n, fn) ... end
function timer.every(sec, fn, opts)  -- opts.count, opts.immediate
function timer.cancel(id) / timer.clear() / timer.pause_all() / timer.resume_all()
function timer.count()               -- live count (debug/testing)
function timer.tick(dt)              -- registered into __usagi_tick.order
```

Semantics locked in code + docs:

- Sweep collects due callbacks into `sweep` first, then fires — a callback
  adding a 0 s timer cannot re-enter the sweep (defers one frame).
- `count`-limited `every` removes itself after the last fire; `cancel` inside
  a callback of the same id is legal (checked via pending-removal set).
- dt comes scaled (slow-mo slows timers) — matches effect semantics.
- State survives live reload (`T` is the module table's field; module identity
  is kept by the reload wrapper). Callbacks may go stale across reload —
  header comment + README say: re-register in `_init`, or route through
  `State` keys.
- - **Cadence when `config.fixed_update` is set (P2.11)**: `timer.tick` is
  called once per fixed step, so `timer.after(2)` is 120 fixed steps regardless
  of frame rate. The seam invokes `timer.tick(step)` per step (never with the
  rendered-frame's real `dt`). No API change.

Tests (headless, both flavors — see [Test strategy](#test-strategy)):

- `after` fires once at the right frame; `every(count=3)` fires exactly 3.
- Cancel-during-callback; clear-from-callback; pause/resume gating.
- Slow-mo integration: `effect.slow_mo` halves observed timer rate.

### P1.2 `tween` — runtime/tween.lua (Pure Lua) — landed

Files: `runtime/tween.lua`, `meta/tween.lua`, `examples/tween/`, shim stub,
README, CHANGELOG.

```lua
local tween = {}
local T = { next_id = 1, live = {} }
-- live[id] = { target = table, fields = {names}, to = {values},
--              from = {values}, t = 0, dur, ease = "sine_out",
--              on_done = fn|nil }
function tween.to(target, fields, opts)  -- fields: string | {strings}
function tween.stop(id) / tween.stop_all(target) / tween.count(target)
function tween.tick(dt)                  -- last-wins on duplicate field writes
```

Locked semantics:

- `from` captured at call time; ease looked up **by name** from `util.ease`
  each tick (reload-safe: an edited ease applies live; an unknown name errors
  once at call time, not per frame).
- Last-wins rule: two tweens driving one field — the later `to()` cancels the
  earlier tween on that field only (`tween.count(target)` still reports both).
  Documented in README.
- `on_done` fires after the value lands; same stale-callback caveat as timer.
- **Cadence when `config.fixed_update` is set (P2.11)**: same as timer —
  `tween.tick(step)` per fixed step; `time = 0.8` becomes 48 steps at 1/60.
  No API change.

Tests: linear precision over N frames; last-wins cancellation; ease-name
error; reload-survival of an active tween (headless reload seam drives it).

### P1.3 `anim` — runtime/anim.lua (Pure Lua) — landed

Files: `runtime/anim.lua`, `meta/anim.lua`, `examples/anim/`, shim stub,
README, CHANGELOG.

```lua
function anim.new_machine(defs)          -- { name = { frames, fps, loop, on_complete } }
function anim.play(machine, name)        -- restarts at frame 1
function anim.update(machine)            -- advances; auto-ticked machines list
function anim.frame(machine)             -- current sprite index (gfx.spr 1-based)
function anim.done(machine)              -- true after a non-looping clip ends
```

Locked semantics:

- Machines are plain data (dumpable, function-free except resolved-at-fire
  `on_complete` keys); auto-registration: `anim.update` is called by the seam
  for machines the game registered via `anim.auto(machine)`; plain
  `anim.update` remains available for manual control (both patterns shown in
  the example).
- `on_complete` = string key resolved against `machine.owner` (set via
  `anim.play(m, "boom", State)`); resolution errors name the missing key.
- **Cadence when `config.fixed_update` is set (P2.11)**: `anim.update` is
  called per fixed step; `fps = 6` advances per step. No API change.

Tests: fps→frame mapping across a fixed frame count; loop vs one-shot;
on_complete key resolution; reload survival of position.

### P1.4 `spatial` — runtime/spatial.lua (Pure Lua) — landed

Files: `runtime/spatial.lua`, `meta/spatial.lua`, `examples/spatial/`, shim
stub, README, CHANGELOG.

```lua
function spatial.new(cell_w, cell_h)
function spatial.insert(g, id, x, y, w, h)   -- rect bodies
function spatial.insert_circle(g, id, x, y, r)
function spatial.move(g, id, x, y)           -- keeps id→cell bookkeeping
function spatial.remove(g, id)
function spatial.query_rect(g, rect) / spatial.query_circle(g, circ)
function spatial.count(g)                    -- debug
```

Locked semantics:

- Uniform grid; `query_*` returns a **dense array of candidate ids** with no
  duplicates (a body spanning cells is stored once per overlapped cell;
  candidates deduped by id in the query path).
- Circle bodies store as their AABB for bucketing; candidates are refined by
  the caller (documented: broad phase only).
- No tick registration — queries are pull-based; `move` is O(cells touched).

Tests: insert/move/remove bookkeeping; dedup across cell borders; 10k-body
insert + 1k-query budget assertion (loose time cap, both flavors).

### P1.5 `draw` — runtime/draw.lua (Pure Lua) — landed

Files: `runtime/draw.lua`, `meta/draw.lua`, `examples/draw_sort/`, shim stub,
README, CHANGELOG.

```lua
function draw.layers(...)               -- declare layer order once (e.g. in _init)
function draw.queue(entry)              -- descriptor; see FUTURE_FEATURES §5
function draw.clear(layer?)             -- drop queued entries
function draw.flush()                   -- sort (layer order, z, y) and draw
```

Locked semantics:

- Descriptor kinds v1: `img` (name,x,y,alpha), `spr` (index,x,y,alpha),
  `rect_fill`, `circ_fill`, `text`, `custom` (key resolved at flush against
  an owner table). Unknown kind = error naming the kind.
- Flush executes in `_draw` only (draw calls outside `_draw` already error —
  unchanged); entries consumed on flush (queue is per-frame by design).
- Sort is stable: `(layer_index, z, y, insertion)` — insertion order breaks
  ties, so equal keys keep call order.
- Custom handlers: `draw.queue({ kind = "custom", key = "draw_boss", owner = State })`
  resolves `State.draw_boss(item)` at flush — keys not closures, dump-safe.
- **Queue-point rule when `config.fixed_update` is set (P2.11)**: `_update`
  runs N times per rendered frame, so queueing from `_update` would queue the
  same sprite N times per frame. Queue from `_draw` (once per frame) or rely
  on `draw.flush()` clearing the queue. **Recommended: queue from `_draw`** —
  matches the FUTURE_FEATURES §5 example's "right before flush" alternative
  and adds no dedupe rule.

Tests: sort order matrix (layer > z > y > insertion); descriptor draw parity
vs direct calls (raster probe via `gfx.get_px` on a tiny RT-driven case);
flush-outside-_draw error.

### P1.6 `preload` — runtime/preload.lua (Pure Lua) — landed

Files: `runtime/preload.lua`, `meta/preload.lua`, `examples/preload/`, shim
stub, README, CHANGELOG.

```lua
function preload.new(paths)             -- { "data/levels/01.json", ... }
function preload.step(loader, budget?)  -- loads up to budget (default 1) paths
function preload.progress(loader)       -- 0..1
function preload.state(loader)          -- "loading" | "done"
```

Locked semantics: results table keyed by path (JSON → table, text → string,
exactly `usagi.read_json`/`read_text` semantics — VFS rules inherited); a read
error is stored as `loader.errors[path]` instead of throwing mid-loading
screen; `step` after `done` is a no-op.

Tests: 30-path spread (one per asserted frame); error capture; progress math.

### P1.7 `i18n` — runtime/i18n.lua (Pure Lua) — landed

Files: `runtime/i18n.lua`, `meta/i18n.lua`, `examples/i18n/` (evolves
`localization/`'s technique), shim stub, README, CHANGELOG.

```lua
function i18n.load(locales)             -- { en = "data/strings/en.json", ... }
function i18n.locale(code)              -- set; nil returns current
function i18n.t(key, vars?)             -- dot-path; "{{var}}" interpolation
```

Locked semantics: fallback chain = load order; missing key renders as
`[key]` (visible + greppable; never blank); vars interpolate `{{name}}` and
error-free-toString non-strings; locale files ride live reload via
`usagi.read_json` (documented: reload re-runs the game chunk that called
`load`, so strings refresh — same behavior the localization example has).

Tests: fallback chain, interpolation, missing-key rendering, reload
refresh.

### P1.8 Save slots — engine diff (Engine, S) — landed

Files: `src/core/persistence/save.rs`, `src/core/api/usagi.rs`,
`src/core/persistence/save/tests.rs`, `meta/usagi.lua`, README (§`usagi`),
CHANGELOG, loveify shim (slot arg threading), example `examples/save_slots/`.

Rust shape (signatures only — implementation follows the existing one-file
atomic pattern):

```rust
// save.rs
pub fn save_table(lua: &Lua, table: LuaValue, slot: Option<&str>) -> LuaResult<()> {
    let name = slot_name(slot)?;                    // sanitize: [a-z0-9_-]{1,32}
    let path = save_path(&game_id, &name)?;         // "save.json" | "save-<slot>.json"
    write_atomic(&path, &lua_to_json(lua, table)?)  // unchanged shape validation
}
pub fn load_table(lua: &Lua, slot: Option<&str>) -> LuaResult<Option<LuaValue>>;
pub fn list_slots(game_id: &str) -> Vec<String>;    // dense array, sorted
pub fn delete_slot(game_id: &str, slot: Option<&str>) -> LuaResult<()>;
```

Lua surface (all optional-arg backward compatible):

```lua
usagi.save(t) / usagi.save(t, "autosave")
usagi.load() / usagi.load("autosave")
usagi.save_slots()          -- { "autosave", ... }
usagi.save_delete("autosave")
```

Locked decisions: slot sanitized + validated (bad slot = catchable error
naming the rule); web keys become `usagi.save.<game_id>` (slotless, unchanged)
and `usagi.save.<game_id>.<slot>`; `save_migrate` helper ships as
`runtime/save.lua` (pure Lua; see FUTURE_FEATURES §9) with its own meta stub
and test. `SaveInspector` tools note: slots listed in the tool's save picker.

Tests: round-trip per slot; sanitize rejects; `save_slots` sorting; web
key scheme (cfg-gated); migration helper v1→v2 on a fixture table.

### P1.9 `effect.transition` — engine diff (Engine, M) — landed

Files: `src/core/effect.rs` (state machine next to the existing timers),
`src/session/frame.rs` (overlay draw slot beside flash at ~314-318),
`src/core/api/effect.rs` (API), `meta/effect.lua`, README §Effects, CHANGELOG,
example `examples/transition/`, shim stub (no-op transition).

Rust state:

```rust
pub struct Transition {
    pub kind: TransitionKind,       // Fade | WipeLeft | WipeRight | WipeUp | WipeDown | Iris
    pub color: u8,                  // palette slot (flash's convention)
    pub t: f32,                     // 0..1 across in+hold+out
    pub phase_dur: f32, hold: f32,  // seconds; in = out = phase_dur
    pub iris: (f32, f32),           // iris center (game pixels)
}
impl Transition { pub fn covered(&self) -> bool { self.t >= self.phase_dur
                     && self.t < self.phase_dur + self.hold + f32::EPSILON } }
```

Draw: in `blit_and_overlay`'s RT overlay section (after flash), full-RT
coverage per kind — fade = rect alpha ramp; wipes = rect with animated edge;
iris = `draw_circle_lines`-style ring expansion filled via two rects + circle
(no shader dependency — works on every platform). `effect.stop()` and F5
clear it (reset.rs already calls `Effects::reset`).

Lua API (poll-based, no callbacks — reload-trivial):

```lua
effect.transition(seconds, kind, color?, opts?)  -- opts = { hold = 0, iris = {x,y} }
effect.transition_covered()                      -- true during the hold window
effect.transition_cancel()
```

Tests: phase math (in/hold/out boundaries); `covered()` window exactness;
overlay drawn in game pixels (raster probe); cleared by `effect.stop()`; both
flavors.

## Phase 2 implementations

All landed v3.0.0 (see the per-item "landed" marks)..

### P2.1 `camera` — engine diff (Hybrid, M–L, the flagship) — landed

Files: `src/core/draw_context.rs` (camera state + stack),
`src/core/api/gfx/{mod,draw,rlgl,shape,text}.rs` (emit-time offset),
`src/core/api/input.rs` (mouse unchanged; no touch change),
`src/core/api/camera.rs` (new — the Lua surface), `src/session/frame.rs`
(no change to blit; shake untouched), `meta/camera.lua` (new global —
documented as a new domain in meta/README's table), README §camera, CHANGELOG,
loveify shim (real implementation possible: Love's graphics stack makes the
shim trivial — still ships stubbed v1 per policy), examples `examples/camera/`,
tests.

Engine state:

```rust
// draw_context.rs
#[derive(Clone, Copy, Default)]
pub struct Camera { pub x: f32, pub y: f32 }        // world→screen offset (game px)
pub struct CameraStack { stack: Vec<Camera>, current: Camera }
impl CameraStack {
    pub fn push(&mut self, c: Camera) { self.stack.push(self.current); self.current = c; }
    pub fn pop(&mut self) -> Result<(), &'static str> { /* underflow = error text */ }
    pub fn offset(&self) -> Camera { self.current }
}
```

Application points (the review-heavy part; each gets its own test):

- `emit_sprites` (`rlgl.rs:193-252`) — subtract offset from dest rects before
  rounding; rotation path (`DrawTexturePro`) subtracts before its matrix math.
- `vb.rs` vertex building — offset applied to quad vertices (one site, the
  fast path).
- `shape.rs`/`text.rs`/`draw.rs` px/rect/circ/line/tri families — one shared
  `fn apply_cam(ctx: &GfxCtx, x: f32, y: f32) -> (i32, i32)` helper (rounding
  at one choke point, so pixel-grid integrity is testable).
- Rounding rule: `offset` rounds per emit (`iround(x - cam.x)`), never
  accumulated — verified by a raster test drawing at fractional follow
  positions.
- **Cadence when `config.fixed_update` is set (P2.11)**: `camera.follow`'s
  lerp runs per fixed step (frame-rate-independent follow feel) — the Lua-side
  follow state advances per step, the resolved integer offset is pushed via
  `camera.set` per step. Engine state unchanged; the camera offset is the same
  either way.

Lua surface (`core/api/camera.rs`, wrapped through `wrap.rs`):

```lua
camera.push() / camera.pop()        -- stack; underflow errors
camera.set{x=, y=}                  -- direct
camera.follow(target, opts?)        -- { deadzone = {w,h}, lerp = 0..1 } — Lua-side state table
camera.bounds(x, y, w, h) / camera.bounds(nil)
camera.x / camera.y                 -- read-back (game pixels)
camera.screen_to_world(p) / camera.world_to_screen(p)
```

`camera.follow` keeps its state in a Lua-side table (deadzone/lerp live in
game land — dumpable, reload-editable) and only the *resolved* integer offset
is pushed into the engine each frame via `camera.set` — the engine stays
state-light and the follow math stays hot-editable during live reload.

Shake composition (recorded decision): `effect.screen_shake` keeps applying
at the blit (`frame.rs:335-339`); camera does not shake. Composition order =
camera translate (in RT) → shake (at blit) — documented with a diagram in
README.

Tests: null-camera parity (every existing gfx raster test passes unchanged —
this is the release gate for the whole feature); push/pop balance; follow +
deadzone behavior (headless: feed positions, assert offset sequence);
batch tests with camera active (`api/tests/batch.rs` variant); screen↔world
round-trip.

### P2.2 `audio` buses — engine diff (Engine, M) — landed

Files: `src/core/assets/audio/{sfx,music}.rs` (bus multiply),
`src/core/api/audio.rs` (new), `src/core/api/mod.rs` (global install),
`meta/audio.lua` (new), README §audio, CHANGELOG, loveify shim,
`examples/audio_bus/`.

```rust
// core/assets/audio/buses.rs (new, ~60 lines)
pub struct Buses { sfx: f32, music: f32, duck: Option<Duck> }
impl Buses {
    pub fn set(&mut self, bus: &str, v: f32) -> LuaResult<()>; // "sfx"|"music" only in v1
    pub fn tick(&mut self, dt: f32);                            // duck ramp
    pub fn apply_sfx(&self, call_vol: f32, lib_vol: f32) -> f32; // call*lib*bus*master
}
```

Lua surface: `audio.bus_volume(bus, v)`, `audio.bus(bus)` (read),
`audio.duck(bus, to, seconds)`, `audio.mute(bus)`, `audio.unmute(bus)`,
`audio.buses()`. Formula documented: `final = call × library × bus × master`.
`music.mutate` semantics unchanged (per-track), bus composes on top.

Tests: multiply chain; duck ramp reaches target exactly; mute persists until
unmute; both flavors.

### P2.3 `input.rumble` — engine diff (Engine, S) — landed

Files: `src/core/api/input.rs` (+2 fns), `src/core/input/mod.rs`
(pad-slot resolution helper reusing `last_pad`), `meta/input.lua`, README
§input (platform table row), CHANGELOG.

```lua
input.rumble(strength, duration)  -- strength 0..1 clamped; seconds; returns boolean
input.rumble_stop()
```

Implementation: resolves the pad from `InputState.last_pad`; calls
`raylib::input::SetGamepadVibration(pad, s, s, dur)` (present in the sola
fork's `raylib/src/core/input.rs`); returns `false` on: no gamepad ever seen,
unsupported platform (web/Android/macOS), or zero-duration. Concurrent calls
take max remaining (same stacking rule as effect timers). **Deliberate
deviation from the error-on-unsupported stub discipline** — documented in
meta stub + README (rumble is enrichment, not a capability contract).

Tests: clamps; boolean contract per platform (cfg-gated); no-op when no pad.

### P2.4 `console` — features module (Engine, M) — landed

Files: `src/features/console.rs` (new — layering-safe), `src/session/frame.rs`
(key toggle + input swallow + overlay draw), `src/features/mod.rs` (registry),
README §Debugging, README_DEV (new subsystem note), CHANGELOG,
`examples/console/`.

Design points locked:

- Toggle key default `` ` ``, config `console_key` in `usagi.conf`/frontmatter;
  excluded from game input via the existing `InputSwallow` path (the pause
  menu's machinery — no new swallow logic).
- Open ⇒ `_update` paused (reuses the pause gate — hitstop semantics unchanged),
  `_draw` continues (game freezes visually alive behind the buffer).
- Buffer: last N lines, `print` shim routes stdout lines into it while open;
  input line rendered with `gfx.text` (game pixels, after `_draw`, before
  touch overlay).
- Evaluation: `load`-compiled chunk in game env (`_ENV` = globals), wrapped
  through the pcall path so a bad line prints the error instead of ending the
  frame (console must never kill the session).
- Commands: `usagi.console_cmd(name, state_key)` stores **keys** (reload-safe
  re-binding); `/heal 99` resolves `State[name]` at invocation.
- Dev-only: compiled out of release exports via `cfg` + `IS_DEV` gate (same
  discipline as captures); Shift+Esc quit and pause still work while open.

Tests (headless): eval seam executes `State.player.hp = 99`; command
resolution; print routing; error line does not kill the VM.

### P2.5 `physics` — runtime/physics.lua (Pure Lua, M) — landed

Files: `runtime/physics.lua`, `meta/physics.lua`, `examples/physics/`, shim
stub, README, CHANGELOG. Depends on `spatial` (P1.4).

Locked design:

- World: `{ bodies = {}, spatial = spatial.new(...), gravity = {x,y},
  accumulator = 0, fixed = 1/60, paused = false }`.
- Body: `{ kind = "rect"|"circle", x, y, w,h|r, vx, vy, static, bounciness,
  friction, layer, mask }` — plain tables, dumpable.
- `physics.step(world)` (auto-ticked): accumulate scaled dt → while acc ≥
  fixed: integrate velocities → `spatial.move` all → broad phase queries per
  dynamic body → narrow phase (`util.circ_rect_overlap` etc.) → positional
  push-out (min-axis, the `mouse_physics/` algorithm generalized) + optional
  velocity reflect × bounciness − friction.
- Collisions report: `physics.collisions(world, body)` returns this-step hits
  (dense array of `{ other = body, nx = .., ny = .. }`) — consumed by games
  after the tick, gone next step.
- Layers: strings; contact allowed iff `other.layer` ∈ `body.mask`
  (default mask = all).
- Non-goals enforced by scope: no joints, no sleeping, no CCD; max 8
  push-out iterations then best-effort rest (documented).
- **Interaction with `config.fixed_update` (P2.11)**: when the game sets
  `config.fixed_update`, physics rides the game's fixed step (its internal
  accumulator becomes a pass-through; `physics.step` receives the step `dt`,
  not the real `dt`). When `nil` (default), physics keeps its own internal
  accumulator. **One accumulator, not two.**

Tests: gravity landing; bounce restitution exactness on one axis; layer
masking; static bodies never move; fixed-step determinism (same frame count +
same inputs = same positions, both flavors).

### P2.6 `tile` — runtime/tile.lua (Pure Lua, M) — landed

Files: `runtime/tile.lua`, `meta/tile.lua`, `examples/tile_collision/`, shim
stub, README, CHANGELOG.

```lua
function tile.new(tile_w, tile_h, cols, rows)
function tile.set_solid(m, tx, ty, solid?)   -- default true; also tile.set_row / tile.from_grid
function tile.is_solid(m, tx, ty)            -- out of bounds = solid (documented; walls at edges)
function tile.solid_at(m, x, y)              -- world px → tile
function tile.query_rect(m, rect)            -- list of solid tiles overlapped
function tile.raycast(m, x0, y0, x1, y1)     -- DDA; first solid tile {tx,ty} or nil
```

Locked decisions: boolean solidity v1 (cost/one-way recorded as follow-ups);
out-of-bounds solid (prevents falling out of every map by default — a
deliberate default worth its own README line); no coupling to `SPRITE_SIZE`
(Tiled maps are arbitrary-size); renders nothing — the example bridges
`level_from_json`'s grid into `tile.from_grid` and walks it.

Tests: bounds solidity; query_rect across tile borders; raycast corner
cases; reload survival.

### P2.7 `nav` — runtime/nav.lua (Pure Lua, M) — landed

Files: `runtime/nav.lua`, `meta/nav.lua`, `examples/nav/`, shim stub, README,
CHANGELOG, `examples/android/main.lua` (+probe row).

```lua
function nav.grid(cols, rows)
function nav.set_cost(g, tx, ty, cost)      -- 1 default; math.huge = blocked
function nav.path(g, from, to, opts?)       -- { diagonal = true, reject_diagonal_corners = true }
```

Locked decisions: A* + binary heap (no allocation in the hot loop — reuse a
scratch open-set); 8-dir default with the corner-cut guard; returns tile
coords dense array or `nil` (unreachable); per-call budget guard
(`opts.limit = 2000` expansions, error names the limit) so a bad call cannot
stall a frame; static costs v1 (recorded decision: pixel-art grids are small;
re-pathing per decision tick is affordable).

Tests: optimality on a known grid; corner-cut guard; unreachable → nil;
budget guard; both flavors.

### P2.8 `rng` — runtime/rng.lua (Pure Lua, S) — landed

Files: `runtime/rng.lua`, `meta/rng.lua`, `examples/rng/` (extends the loose
`rng.lua` idea), shim stub, README, CHANGELOG.

```lua
local r = rng.new(seed?)          -- default seed = os.time() at call
r:next()                          -- [0,1)
r:int(a, b)                       -- inclusive
r:pick(t) / r:shuffle(t)          -- dense arrays
r:state() / r:set_state(s)        -- save/restore for replays & tests
```

Locked decisions: xoshiro128** class PRNG (matches the effect module's
xorshift heritage, well-distributed, tiny); `math.random` untouched; the
loose `examples/rng.lua` is superseded by `examples/rng/` in the reorganized
tree (see PERSONAL_SUGGESTIONS).

Tests: reproducibility from a fixed seed (golden sequence); state
save/restore round-trip; distribution smoke (mean/variance bounds).

### P2.9 Profiler overlay — features module (Engine, M) — landed

Files: `src/core/diag.rs` (expose per-frame breakdown slots — already records
per-frame dt; add section timers), `src/session/frame.rs` (3 timed sections:
update, draw, blit+overlay), `src/core/api/gfx/{rlgl,vb}.rs` (3 counters:
draw calls, sprite batches, GPU dispatches), `src/features/profiler.rs`
(overlay draw), README §Debugging, README_DEV note, CHANGELOG.

Locked decisions: `~` cycles FPS → profiler → off (dev builds; capture-safe);
reads `diag::Sampler` state directly (no second sampling path); overlay shows
update/draw/blit ms + p50/p99, draw calls, batches, GPU dispatches, heap KB,
GC runs; sampling active whenever the overlay is on even without
`USAGI_VERBOSE=1` (one flag). GPU timing explicitly out (GL timer queries
listed as the recorded rejection).
- **`steps/frame` + `acc` readouts when `config.fixed_update` is set (P2.11)**:
  the overlay shows how many fixed steps ran this frame and the leftover
  accumulator fraction — the diagnostic for spiral-of-death and for tuning
  step size against frame budget.

Tests: counters increment in headless draw tests; overlay draw does not
appear in captures (dev capture policy unchanged).

### P2.10 `gfx.clip_begin` / `gfx.clip_end` — engine diff (Engine, S) — landed

Files: `src/core/api/gfx/mod.rs` (+2 fns on the gfx surface),
`src/core/draw_context.rs` (clip state cleared per frame), `meta/gfx.lua`
(+stubs), README §gfx (one short subsection), CHANGELOG, raster probes in
`examples/shapes.lua`, minimap panel in `examples/camera/`, shim stub.

```lua
gfx.clip_begin(4, 4, 100, 60)   -- scissor within the current RT, game pixels
gfx.clip_end()                  -- stack depth 1 in v1: nesting = catchable error
```

Locked design: wraps `BeginScissorMode` inside texture mode (available on
every platform including GLES2/WebGL2 — no caps interaction); rect clamped to
the RT; auto-clear at frame end like the rest of the RT state; the nesting
error names the rule instead of silently mis-clipping. Deliberately ships
early in Phase 2 (before camera/audio per the rollout order in
`0002-future-features.md`) because it is the cheapest unblock for minimaps and
dialog panels, and the camera example's minimap panel uses it.

Tests: clipped vs unclipped raster probe; clamp at RT edge; nesting error;
cleared across frames.

### P2.11 `config.fixed_update` — engine diff (Engine, M) — landed

**Ships early in Phase 2** — 3rd in the rollout order from
`0002-future-features.md` (after P2.3 `input.rumble` and P2.10 `gfx.clip`, before
P2.1 `camera`), so `physics` (P2.5) rides it when set and the flagship camera
lands on a stable loop contract. Placed here rather than near P2.1 so the
existing Phase-2 numbering stays stable.

Files: `src/session/frame.rs` (accumulator in `run_update`), the existing
config surface (wherever `config` is defined — `src/core/config.rs` or a
`runtime/config.lua` — verify before writing the commit; the `config` table
already exists since `gif_length` lives on it), `meta/usagi.lua` (+ field
comment on the `config` stub), README §Configuration, CHANGELOG,
`examples/fixed_step/` (new), `examples/loveify/usagi_shim.lua`
(`config.fixed_update = nil` line if the shim declares config fields
explicitly; otherwise nothing), `examples/android/main.lua` (+ probe row per
Process F), tests.

Rust shape (accumulator in `session/frame.rs`, inside the existing hitstop
gate — the same place G2's seam call lives):

```rust
// pseudo-shape; follow the existing run_update structure
const MAX_STEPS: u32 = 5;
let fixed_step: Option<f32> = /* read config.fixed_update once per VM, cached
                                 alongside the _update/_draw refetch */;
if let Some(step) = fixed_step {
    acc += scaled_dt * time_scale;
    let mut steps = 0;
    while acc >= step && steps < MAX_STEPS {
        tick_seam(step)?;              // G2 seam, per step
        run_update(lua, step)?;
        acc -= step;
        steps += 1;
    }
    if acc >= step {
        // overrun: drop remainder, log once via diag (per-spiral, not per-frame)
        acc = 0.0;
    }
    // alpha = acc / step; passed to _draw as first arg (nil when fixed is off)
} else {
    // existing path: tick_seam(scaled_dt); run_update(scaled_dt) — unchanged
}
```

Lua surface (config-only — no new global, no new module):

```conf
fixed_update = 1/60    -- seconds per step; nil = variable dt (default)

```main.lua
-- _init
-- _update(dt)    -- dt is exactly 1/60; called N times per rendered frame
-- _draw(alpha)   -- optional 1st arg; nil when fixed_update is unset
```

Locked decisions:

- **Default `nil` = current behavior, bit-for-bit** — no accumulator path when
  the field is unset; games that never touch it see zero change (regression
  gate: every existing `_update`-timing test must pass with the field unset).
- **MAX_STEPS cap (5)** prevents the spiral of death; overrun drops the
  remainder and logs once via `diag` per spiral (not per frame — the log names
  the frame's real `dt` so a slow frame is diagnosable).
- **Auto-tick seam runs once per fixed step**, not per rendered frame — the
  seam from G2 is unchanged; only its invocation cadence changes. A 2 s
  `timer.after` becomes 120 fixed steps regardless of frame rate.
- **`_draw(alpha)` is additive** — games that declare `function _draw()`
  receive `nil` and behave exactly as today; games that declare
  `function _draw(alpha)` receive the leftover-accumulator fraction for
  interpolation.
- **Slow-mo scales the accumulator input** — frame-rate-independent slow-mo;
  hitstop and pause skip accumulation, matching the existing skip gate in
  `run_update`.
- **Real-time timers stay real-time** — `effect.transition`, `audio.duck`,
  `input.rumble` durations are wall-clock (`core/effect.rs` already uses scaled
  real `dt`). Stepped delays use `timer`. Doc-level rule, not a code change.
- **`config.fixed_update` is a loop-contract knob, not a subsystem gate** — no
  `enable_subsystems` table, no subsystem availability changes; Principle 2 in
  `0002-future-features.md` survives (it was amended to say so).
- **Field is read per VM** (cached like `_update`; refreshed on reload
  alongside the `_update`/`_draw` refetch at `reload.rs:74-75`). Changing it
  at runtime takes effect next frame — documented as "set once in `_init`"
  even though the runtime path works.
- **`usagi.elapsed`** stays wall-clock; stepped time is available via `timer`
  (or `usagi.elapsed / step` for games that care).
- **Interaction with physics (P2.5)**: when set, physics rides the game's
  fixed step (its internal accumulator becomes a pass-through, `physics.step`
  receives the step `dt`); when `nil`, physics keeps its own internal
  accumulator. One accumulator, not two.
- **Interaction with draw (P1.5)**: `_update` runs N times per rendered frame,
  so queue from `_draw` (once per frame) or rely on `draw.flush()` clearing
  the queue. Recommended: queue from `_draw` (see the P1.5 edit).
- **Interaction with preload (P1.6)**: `preload.step` budget is per step; call
  from `_draw` for a per-frame budget.
- **Profiler (P2.9)**: overlay gains `steps/frame` and `acc` readouts.
- **Camera (P2.1)**: `camera.follow`'s lerp runs per step when `fixed_update`
  is set (frame-rate-independent follow feel); engine state unchanged.

Tests (headless, both flavors — see [Test strategy](#test-strategy)):

- **Deterministic dt sequence**: feed 1/30, 1/144, 1/20 through the headless
  driver — assert exact `_update` call counts (2, 8, 1 respectively at 1/60)
  and every `dt == 1/60`.
- **`_draw(alpha)` matches leftover accumulator**: assert `alpha == acc / step`
  at known inputs.
- **Default-`nil` regression gate**: with the field unset, existing `_update`
  timing tests pass bit-for-bit.
- **Hitstop interaction**: hitstop skips accumulation; `_update` not called.
- **Pause interaction**: pause skips accumulation; pause works while fixed.
- **Slow-mo interaction**: `effect.slow_mo(0.5)` halves observed steps/frame.
- **MAX_STEPS cap**: a pathological 1-second `dt` produces exactly 5 `_update`
  calls and one `diag` log.
- **Physics integration**: `physics.step` uses the game's fixed step — assert
  physics positions match a hand-computed fixed-step walk.

### P2.12 Boot splash (`splash`) — engine diff (Engine, S) — landed

**Ships after P3.2 in commit order (the Next Moves ask), numbered inside
Phase 2 because it is a config-class addition.** Files: `src/core/splash.rs`
(state machine), `src/session/frame.rs` (the gate + draw glue), `src/session/
{mod,lifecycle}.rs` (fields), `src/core/config/{mod,parse,merge}.rs`
(`splash` bool, default true), `src/core/input/state.rs`
(`InputState::any_pressed`), README "Splash screen", CHANGELOG,
`examples/basics/splash.lua`.

Rust shape (state machine, unit-tested):

```rust
pub struct Splash { t: f32, active: bool }
// choreography: hop 0..0.45 (parabola, 12 game-px) + landing squash
// 0.45..0.60 (y-scale 0.85 dip); text 0.55..0.95; shared fade 1.30..1.80
pub fn tick(&mut self, dt: f32);  // wall-clock; deactivates at TOTAL
pub fn skip(&mut self);           // jump to FADE_START, no-op once fading
```

Locked decisions:

- **Default on, one boolean** — `splash = false` opts out; no duration knob,
  no text customization in v1 (recorded follow-up).
- **The gate sits after the focus gate's elapsed mirror, before the pause
  menu** — while active: no pause, no `_update`/`_draw`, no tick seam, no
  recorder, no readback; reload machinery keeps running so a save during the
  splash applies. `usagi.elapsed` keeps ticking (wall-clock as documented).
- **Skip = any edge-based input** — `InputState::any_pressed()` (keys,
  actions, mouse, touch; virtual overlay presses ride `actions_pressed`);
  the skip jumps to the fade, never hard-cuts.
- **Wall-clock timing** (raw clamped dt, never scaled) — the splash plays at
  real speed under slow-mo, matching the transition rule.
- **Draw on the RT in game pixels** through the normal blit — captures and
  the post shader see it; fixed engine colors (not palette slots) so a
  custom `palette.png` cannot warp the branding.
- **Logo = the embedded default icon**, decoded lazily on the first splash
  frame (zero cost when disabled; decode failure = text-only splash, never a
  boot error); POINT filter; integer text sizes keep the pixel font crisp.
- **`_init` runs at boot as today** — the splash gates the loop, not the VM;
  the music-after-the-gate pattern is documented in the example.
- **F5 does not replay it** (session lifetime, not VM lifetime).

### P2.13 `gfx.palette_*` — whole-palette theme swaps (Engine, M) — landed

**The palette becomes runtime-swappable.** Files: `src/core/palette/mod.rs`
(the registry: `THEMES`, `ACTIVE_NAME`, `BASE` pin, `THEME_HOOK`), `src/core/
recolor.rs` (`apply_theme` re-bake + `install_theme_hook`), `src/core/pixels/
mod.rs` (`map_in_place`, `as_rgba_bytes`), `src/core/draw_context.rs`
(`is_drawing` probe), `src/core/api/gfx/palette/` (the closures, GfxCtx-free
like `register_clip` so headless tests bind them), `src/core/assets/sprite/
library.rs` (`assets_mut`), `src/session/helpers.rs` + `reload.rs` (the base
pin follows `palette.png` load/removal), `src/session/reset.rs` (registry
wipe on F5), `meta/gfx.lua`, `examples/sprites/palette_themes/`.

Surface and contract:

```lua
gfx.palette_define(name, colors)  -- dense 1..n: slot i <- colors[i]
                                  -- 0xRRGGBB ints or "#rgb"/"#rrggbb" strings
gfx.palette_use(name)             -- the whole palette swaps 1:1 by slot
gfx.palette_reset()               -- boot palette (pico8 / palette.png)
gfx.palette_active()              -- name or nil
gfx.palette_names()               -- sorted
gfx.palette_colors(name?)         -- {"#rrggbb", ...} for the editor pickers
```

- **1:1 by slot, no rename** — the user contract: "once the function is
  called the palette is swapped (but not renamed) 1:1 in its index." Slots
  keep their meaning; a shorter theme degrades (past-end slots keep their
  old RGBs) instead of magenta-flooding the art.
- **The re-bake is the feature's substance.** Art pixels are RGB, not slots,
  so a switch resolves every sheet/image pixel against the palette the art
  currently shows and re-emits the new palette's color at the same slot —
  chained switches A->B->C stay exact, off-palette and alpha-0 pixels pass
  through, and the CPU mirrors re-bake with the GPU textures (UpdateTexture;
  a format it rejects is skipped with a warn, never fails the switch). This
  is what makes plain `spr`/`img` draws follow the theme with no per-theme
  draw branches.
- **Refused inside `_draw`** (catchable) — the switch rewrites textures the
  frame is reading; `is_drawing` probes `draw_context`'s frame state.
- **Cache discipline** — the recolor cache clears per switch (the
  palette.png reload rule); F5 wipes the registry and re-bakes back to base
  so a fresh `_init` starts from boot state.
- **Engine UI untouched by design** — overlays render through
  `engine_color` (the built-in Pico-8 table), so themes cannot break menu
  legibility.
- **Smoke**: the example's `USAGI_PALETTE_SMOKE` pixel probe covers the GL
  half (screen pixel flips day -> night -> reset; the sheet re-bake changes
  the bunny's checksum); headless tests cover the registry/parser/errors.

### P2.14 `usagi.write_json` / `usagi.write_text` — dev-only data writes (Engine, S) — landed

The 0108 E2.2 engine diff, and the write-side counterpart of the data
readers. Files: `src/core/vfs/mod.rs` (`VirtualFs::write_file`, default
refused), `src/core/vfs/fs_backed.rs` (the one override: `safe_rel_path`
guard, missing parent dirs created, plain fs write), `src/core/api/data.rs`
(the closures — readers' `(value, err)` + `fallible` shape, so a refused
write raises naming the path and success returns `true`), `meta/usagi.lua`,
`examples/shims/loveify/usagi_shim.lua` (parity stubs that refuse loudly —
a LOVE host cannot write into a game's source dir), `examples/android/
main.lua` (+3 probe rows: text round trip, JSON round trip, escape
refusal), README §Writing Game Data (dev-only), CHANGELOG.

```lua
usagi.write_json("level_test.json", level)  -- editor SAVE -> the game's file
usagi.write_text("notes/ideas.txt", s)      -- missing parent dirs created
```

Locked design: **dev-only by construction, not by flag** — writes ride the
disk backend, every other backend keeps the refusing default, so bundled/web
builds error here no matter what the game does; no `IS_DEV` gate to forget.
The `data/` prefix is shared with the readers (`write_json(path)` and
`read_json(path)` agree on one location), the shape validator is the save
validator, and a write under `data/` triggers the session's data reload
(chunk re-exec without `_init`) — which the editor's save-then-continue
story leans on. Player data stays on `usagi.save`; this is the tool-level
write path. Not for save games.

Tests: JSON/text round trips through the readers, parent-dir creation,
overwrite-wins, shape refusal (function value), escape refusal (`..`, `/`,
`\`, empty, interior `..`), bundle backend refuses (default impl). Both
flavors.

## Phase 3 implementations

All landed v3.0.0 (see the per-item "landed" marks)..

### P3.1 `gfx.target_*` — render targets (Engine, L) — landed

Files: `src/core/api/gfx/target.rs` (new), `src/core/draw_context.rs`
(DrawScope target stack), `src/session/mod.rs` (target registry — drop order
before `RaylibHandle`, invariant §G4.2), `src/core/api/gfx/mod.rs`
(registration), `meta/gfx.lua` (+stubs), README §gfx (new subsection, all-
platform table), CHANGELOG, `examples/render_target/`, shim stub
(love.graphics canvas mapping — real, not no-op).

Locked design:

- `gfx.target_new(name, w, h, opts?)` — named registry, max 8 concurrent
  (error names the cap), POINT default, `linear` opt-in.
- `gfx.target_begin(name)` / `gfx.target_end()` — DrawScope switches the
  `RaylibTextureMode` the existing `with_draw` yields (`draw_context.rs:56-67`);
  nesting = catchable error; frame-end auto-close guard (unclosed target =
  error naming the begin site, like the outside-`_draw` guard).
- `gfx.target_draw(name, x, y, opts?)` — draws the target into the current
  scope (alpha, tint); `gfx.target_size(name)`, `gfx.target_px(name, x, y)`
  rides the query/TTL readback path.
- Blit unchanged; post shader wraps the *main* RT only in v1 (chaining post
  onto custom targets = the shader-chains work's follow-up, recorded).
- All platforms: raylib render textures exist on GL/GLES/WebGL2 — the
  platform table documents `gl43/gl33/gles2/webgl2: yes` (compute ping-pong
  P2 remains gl43-only and separate).

Tests: begin/draw/end round trip with raster probe; nesting error; unclosed
guard; registry cap; drop-order under session teardown (leak test pattern
already used for buffers).

### P3.2 Shader chains — engine diff (Engine, M, depends P3.1) — landed

Files: `src/core/shader.rs` (chain = ordered `Active` list + shared uniform
drain), `src/session/frame.rs` (blit loop: for each pass, bind RT →
`begin_shader_mode` → draw → advance; ping-pong intermediates from the P3.1
pool), `src/core/api/shader.rs` (+chain API + per-pass uniform), README
§Shaders, CHANGELOG, `examples/shader/` (+chain scene), shim stub.

```lua
gfx.shader_chain({ "crt", "bloom", "grade" })   -- ordered; max 4 (error names cap)
gfx.shader_chain(nil)                            -- back to gfx.shader_set semantics
gfx.shader_uniform("crt", "u_time", t)           -- per-pass uniform (additive form)
```

Locked design: single `shader_set` keeps working unchanged (chain and set are
mutually exclusive — last call wins, documented); each pass resolves `_es`
variants independently; uniforms drain per frame as today, now keyed by pass.

Tests: 2-pass ordering (raster probe distinguishes pass order); uniform
routing per pass; `_es` fallback per pass; both flavors.

### P3.3 `gfx.sprite_shader_*` — per-sprite shader scopes (Engine, M) — landed

Files: `src/core/sprite_shaders.rs` (session pool + scope state),
`src/core/draw_context.rs` (the raw `(id, locs)` binding thread-local; the
DrawScope entry re-bind and drop reset), `src/core/api/gfx/vb.rs` (the fast
path binds the scope's program per flush, MVP guarded, and restores the
TRACKED state instead of blanket-default), `src/core/api/gfx/sprite_shader.rs`
(Lua surface), `src/session/{mod,lifecycle,frame,reset}.rs` (pool field,
API wiring, load drain, F5 clear), `meta/gfx.lua`, shim port (real:
setShader-scoped with the DrawScope mirrors), `examples/gpu/sprite_shader/`
(wave A/B + constant-color smoke probe), probe rows, README, CHANGELOG.

```lua
gfx.sprite_shader_load("wave")                    -- queued; ready next frame
gfx.sprite_shader_set("wave")                     -- scope begins (persists)
gfx.spr(1, 40, 40)                                -- drawn through "wave"
gfx.sprite_shader_uniform("u_time", t)            -- against the ACTIVE
gfx.sprite_shader_uniform("wave", "u_time", t)    -- by name (additive form)
gfx.sprite_shader_set(nil)                        -- scope ends
gfx.sprite_shader_active()                        -- "wave" or nil
```

Locked semantics: the scope persists across frames (the DrawScope drop
resets the GL binding so the engine overlays draw under the default
program, and the next scope entry re-binds — the camera pattern); it
survives target switches (GL program state is context-global; the
switch's flush round-trip draws batched prims under the program active
when they batched); F5 clears the scope while the pool keeps the loaded
shaders (assets, like the sprite sheet). Shader files follow the
post-shader conventions: `shaders/<name>.fs` with the `_es` platform
fallback, optional `.vs`; custom shaders name their sampler `texture0`
and may declare `uniform mat4 mvp` (the vb flush sets it when present;
raylib's own flush always does for immediate draws).

Tests: registry validation + error routing headless (empty name,
re-queue replace, load-first error, uniform routing errors, clear/reset
safety, the value parser, closure registration) on both flavors; loads,
binding, and uniforms are window-only and covered by the example's
`USAGI_SPRITE_SHADER_SMOKE` (load → set → uniform → readback → a
constant-red program paints a quad → `get_px` verifies → clear, exit
nonzero on failure) — the targets-test precedent.

## Phase 4 — the ECS turn (0107)

### P4.0 `evolved.lua` adoption — the engine-shipped ECS — landed

**The boundary turn, recorded per docs/0107 (which supersedes 0002's
"games bring their own" line).** Files: `runtime/evolved.lua` (upstream
v1.13.0, unmodified — the MIT text embeds as `__LICENSE`), `src/core/api/
mod.rs` (the `setup_api` load: eval as the `evolved` global, pull-based — no
`__usagi_tick` registration), `meta/evolved.lua` (LSP stub: the load-bearing
surface + builder methods + predefs), `src/core/api/tests/evolved.rs`.

Contract:

- **Both flavors**: the 9.4k-line module compiles at `setup_api` time on
  lua55 (default) and luajit; upstream CI covers Lua 5.1-5.5 + LuaJIT, and
  the headless contract tests run in both gate sets.
- **Game-owned world**: the engine never ticks the ECS. `evolved.process`
  is the game's call, in the game's order, from the game's `_update`. The
  tick seam (G2) stays untouched — no engine subsystem gained an entity
  dependency, and the Rust core never learns about entities.
- **Coverage**: loads + version pin; the entity round trip (spawn with a
  component table, get/set/has/remove/destroy, alive checks, table-component
  aliasing); systems through `evolved.process` (the integrator steps
  include-filtered movers; include/exclude queries separate decoys);
  fragment hooks (`on_set` fires for insert + override); the builder +
  named fragments + `evolved.each`.

### P4.1 `ig_shim` v2.0 — the ImpactJS surface on the ECS — landed

**The 0107 translation, implemented.** Files: `examples/impactjs/ig_shim.lua`
(v2.0), `src/core/api/tests/ig_shim.rs`. The demo's `main.lua` is unchanged
line for line — the proof the re-home kept the porting surface.

Shape:

- **Facade over a real evolved entity.** `make_entity_facade` spawns an
  empty evolved entity, binds the facade (`_proto`/`_ev`/`_proxies` rawset
  fields), writes the full scalar/axis default set from the prototype chain,
  and the entity `__call` routes entity classes through this path (flagged
  `_ig_is_entity` on the prototype). Non-entity classes (ig.Game) keep the
  plain construction path.
- **Fragment-backed state.** pos/vel/accel/maxVel/friction/size/offset/
  last/flip read/write through per-facade CACHED proxy tables (one
  get/set per access into the SoA world); scalars (health, gravityFactor,
  bounciness, type, checkAgainst, collides, standing) are fragments with
  chain defaults; booleans store as real components (standing/flip).
- **Membership + iteration on the ECS.** `ig._query_living` is one builder
  include over (`living`, `facade`); `ig.Game.update` executes it, calls
  each facade's `update()` (Impact's per-instance contract), collects the
  roster from the chunk components, runs the pairwise check/collideWith
  over it, then the killed sweep destroys the evolved row + mirror entry.
- **Deferred structural changes.** spawn/remove called mid-iteration
  (the demo's respawn-from-update flow) queue on the game and flush at the
  step end — never inside an `evolved.execute` loop (the 0107 contract).
- **Coverage**: the headless sim proves facade/fragment round trips, the
  integrator + trace (standing on the floor), the check/kill/sweep
  contract, the deferred spawn join, and removeEntity's row destroy — on
  both flavors. Window bits ride the demo run.

### P4.2 `ig.Font` real bitmap metrics — the font parity row — landed

**0106 P3 closes shim-side.** Files: `examples/impactjs/ig_shim.lua` (the
real loader + `ig.font_metrics`), `examples/impactjs/main.lua` (the HUD
renders through it), `examples/impactjs/sprites/font_default.png` (the
bake: 493x13, 95 ASCII glyphs, marker row + glyph rows in Impact's
format, generated by `scripts/gen_ig_font.py` from the Silver.ttf the
custom_font demo ships), `src/core/api/tests/ig_shim.rs`.

Contract: `init` scans row 0 through `gfx.get_img_px` (markers at glyph
starts, charset order from ASCII 32), widths come from marker distances
(last glyph runs to the image edge), `height` = image height - 1,
`widthForLine` sums exact widths + `letterspacing` (Impact's default 1),
`draw` crops per-glyph regions through `gfx.img_sspr` with
LEFT/RIGHT/CENTER align. Headless: the metrics scan (synthetic marker
row, both flavors); windowed: the demo's HUD run.

### P4.3 The native editor attempt — Weltmeister, folded in — landed

**The 0107/0108 authoring story, attempt one.** Files:
`examples/impactjs/editor.lua` (the tool), `examples/impactjs/editor_lib.lua`
(the pure level-model helpers), `src/core/api/tests/editor_lib.rs`, and the
plan/research doc `docs/0108-native-editor.md`.

Surface: `usagi.read_json` loads the demo's level (or `editor_lib.new_level`
builds a blank one); PAINT/ERASE/ENT/MOVE tools (hotkeys 1-4 + toolbar)
over the Weltmeister JSON shape; the entity palette places center-coord
entities with sizes from `editor_lib.ENTITY_SIZES`; the collision layer
paints like tiles and draws as an overlay (TAB); camera pan with clamping;
ENTER/SAVE persists through `usagi.save("editor_level", ...)` + prints the
`usagi.to_json` export for `data/level_test.json`. The demo's main.lua
loads the same JSON — edit, save, run, no conversion.

Coverage: the editor compiles as one chunk; the model contract
(new_level's dense zeroed tiles, tile bounds, entity add/move/remove with
center coords, `entity_at` point tests, unknown-type box nil, layer
lookup) runs headlessly on both flavors. Window bits (mouse tooling, pans,
draws) ride `just example impactjs/editor` per the targets-test precedent.

## Test strategy

The engine already has the right seams; the plan formalizes them so every
feature above lands with the same test kit:

1. **Headless VM tests (the workhorse).** Pattern proven by
   `src/core/assets/tests.rs` driving `examples/live_reload_demo`: build the
   session without a window, feed frames, assert Lua-visible state. Every
   Pure-Lua subsystem gets tests here — frame-counted callback sequences,
   reload-survival (edit → reload → assert), both flavors via
   `cargo test` + `cargo test --no-default-features --features luajit`.
    - **Deterministic dt for fixed-step features.** Fixed-step tests feed a
  scripted dt sequence (e.g. 1/30, 1/144, 1/20) through the headless driver
  and assert exact `_update` call counts and `_draw(alpha)` values — the
  measurement that proves frame-rate independence.
2. **Raster probes.** Draw-path features (camera, clip, targets, transitions,
   draw.flush) assert pixel outcomes via `gfx.get_px`/`get_img_px` on tiny
   canvases — the same discipline the GPU smokes use.
3. **Example smoke env-vars.** Follow the `USAGI_*_SMOKE` convention: each
   example self-runs N frames under its env var and exits nonzero on probe
   failure (`examples/android/` probe harness extended per feature — F).
4. **`just examples` parity.** New example dirs are appended to the justfile's
   `examples` recipe in the same patch (WORKFLOW_STANDARDS step 4).
5. **Flavor + platform gates.** `just ok` (fmt, clippy `-D warnings`, test,
   layers) locally; CI's `luajit` job and release matrix stay authoritative;
   Android-adjacent diffs add `cargo check --target aarch64-linux-android`
   (the existing gpu.rs gate rule).
6. **Proposed CI addition** (goes with PERSONAL_SUGGESTIONS): one
   llvmpipe job (`LIBGL_ALWAYS_SOFTWARE=1`) running the `USAGI_*_SMOKE` set —
   converts the manual GPU smoke trio into a CI gate. Cheap (software GL),
   high-value (the smoke discipline stops being forgotten).

## Rollout discipline

One feature = one patch series (`git format-patch` from a real upstream base,
the established fork rule). Series anatomy:

1. `feat: <subsystem> (runtime)` — module + meta stub + shim stub + tick
   registration (if any).
2. `test: <subsystem> headless coverage` — the test file + example dir +
   justfile examples entry.
3. `docs: <subsystem> cheatsheet and guide` — README section, CHANGELOG.

Engine-diff features (slots, transition, camera, audio, rumble, console,
profiler, targets, chains) add the engine commit first, with the invariant
checklist §G4 reviewed in the series cover letter. No series mixes two
features. Every series ends with: `just ok` green both flavors, `just
examples` green, the feature's smoke env green, and the meta/cheatsheet
diff present — 0001-workflow-standards.md is the checklist, not this section.
