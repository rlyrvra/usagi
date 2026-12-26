# The Shim Package — Architecture of the Shimming Feature

Status: Active - Maintainers. Last reviewed: v3.2.0
(the migration plan below has landed: P0 through P6 shipped across the
3.2.0 patch series; this doc is the architecture of record for the
shimming feature)

Base: `rlyrvra/usagi@feature` = v3.1.0 (`67830bc`). The maintenance workflow
around this feature is `0113-shim-maintenance.md`; the reference shim this
doc is written against is the Love2D shim (`0115-shim-love2d.md`). The
v2.18 monolith it decomposes lives at
`examples/shims/loveify/legacy/usagi_shim_v2.18.lua` (4,932 lines, the
behavior oracle; compile-checked by tests and never shipped).

Implementation status (what landed, where to look):

- P0: `examples/shims/lib/compat.lua` (v1.0.0) + the flavor-asserting
  test file (`src/cli/shim/tests.rs`). Two review findings beyond the
  doc's five landed with it (Lua 5.5's explicit-nil `load` env, and the
  goto block-probe chunk shape) - see the P0 commit message.
- P1: the decomposition under `examples/shims/loveify/` (`init.lua`
  bootstrap + `core.lua` orchestrator + `domains/*.lua`, 20 modules),
  monolith moved to `legacy/`. The shared-registry-environment design
  (this doc's "core orchestrator" section) is realized as: the packed
  core and every packed domain run inside ONE registry environment
  (metatable falling back to _G), so top-level assignments land in the
  registry and bare cross-section references resolve through it - which
  is what kept the extraction verbatim (the only departures are the
  documented top-level `local` drops; the surface oracle test
  deep-compares all twenty domain tables against the monolith).
- P2: `syntax_conversion.md` in the target dir, shipped verbatim into
  every pack.
- P3: the builder (`src/cli/shim.rs`): `usagi shim <target> <src> [dst]`
  with `--dry-run/--force/--list`, the scanner (comment/string-aware,
  qualified + bare-globals modes, dynamic-access fallback, pending
  rows), the packing algorithm, the manifest, the update contract, the
  target-never-mix check, and 13 builder tests including the pico8 pack
  driven through the engine's real require path.
- P4/P5: the docs flip (this line), the alias flip (`usagi loveify` =
  the love2d target pack; the invasive v2.1 path retired), the README
  porting section rewritten, the justfile recipe updated.
- P6: pico8 packs as the second registered target (its data-only
  target.json + the packed layout below); 0116 documents the packing.

## Contents

- [Goals and non-goals](#goals-and-non-goals)
- [Current state (what ships today)](#current-state-what-ships-today)
- [The overhaul, in one picture](#the-overhaul-in-one-picture)
- [Package layout](#package-layout)
- [The core orchestrator](#the-core-orchestrator)
- [Domain modules (the decomposition contract)](#domain-modules-the-decomposition-contract)
- [lib/compat.lua (the runtime compatibility layer)](#libcompatlua-the-runtime-compatibility-layer)
- [syntax_conversion.md (the guide that replaces rewriting)](#syntax_conversionmd-the-guide-that-replaces-rewriting)
- [The API surface scanner](#the-api-surface-scanner)
- [The packing algorithm](#the-packing-algorithm)
- [The manifest and the update contract](#the-manifest-and-the-update-contract)
- [CLI surface](#cli-surface)
- [Per-shim adaptation (target manifests)](#per-shim-adaptation-target-manifests)
- [Migration plan](#migration-plan)
- [Risks and open questions](#risks-and-open-questions)
- [What would change our mind](#what-would-change-our-mind)

## Goals and non-goals

`usagi loveify` v2.1 (`src/cli/loveify.rs`) is a one-shot, invasive port:
it copies a project to a destination, rewrites every `.lua` file through
the compound-assignment preprocessor, drops a monolithic 4,931-line
`usagi_shim.lua`, prepends `require "usagi_shim"` to `main.lua`, and warns
about LuaJIT-incompatible syntax. It works, but it has four structural
problems:

1. **Invasive.** The user's codebase is transformed in the copy. There is
   no "run it again to refresh the shim" — re-running is a full re-port,
   and the user's edits to the copy (which the README explicitly invites:
   "you own the shim") are what a re-run clobbers.
2. **Monolithic.** One file carries every domain (gfx 92 functions, input
   23, stubs for nine subsystems) whether or not the game calls any of it.
3. **One target.** The command is welded to Love2D; the same logistics
   (scan, pack, version-check) would serve any shim.
4. **Doc-free syntax guidance.** Warnings fire per line but nothing teaches
   the conversion; the shim silently back-fills what it can
   (`math.atan` two-arg rescue at the top of `usagi_shim.lua`).

The overhaul replaces this with a **shimming feature**: non-invasive,
tree-shaken, multi-target, idempotent.

| Goal | Meaning |
| --- | --- |
| Non-invasive | The feature runs ON TOP of the user's codebase. Game files are read-only to the packer. The only writes are the shim package tree, `lib/compat.lua`, `syntax_conversion.md`, and the manifest (0113 §packed-shim update path guard rules). |
| Tree-shaken | Only the shim functions the project actually calls get packed, plus the always-required core. A game that draws rects and reads buttons gets a shim measured in hundreds of lines, not five thousand. |
| Scalable | The same feature logic and logistics apply to EVERY shim registered under `examples/shims/` — today love2d and pico8, tomorrow anything. Adding a target adds data (a target manifest), not code paths. |
| Idempotent | Re-running the packer on an already-packed project checks the existing shim's version first and is a safe create/overwrite-inside-the-package operation. Nothing is ever deleted. |
| Self-teaching | The invasive rewrite of Lua syntax is replaced by a shipped `syntax_conversion.md` guide (Lua 5.5 → LuaJIT for the love2d target) and by `lib/compat.lua`, which fixes at runtime what a guide cannot. |

| Non-goal | Why |
| --- | --- |
| Transpiling or rewriting the user's Lua | The invasive path is what we are removing. Detection and guidance, never mutation. |
| A perfect parser | The scanner is a deliberately imprecise, comment/string-aware text matcher (the same honesty contract as today's warning scan, `src/cli/loveify.rs:234-282`). Conservative over-packing beats under-packing. |
| Runtime shim hot-swapping inside the engine | This feature produces packages for foreign runtimes (and for usagi's inbound shims). It does not change how the engine loads its own code. |
| Supporting non-Lua shim targets | Anything without a Lua story (Godot, Unity) is not a shim, it is a port project. Out of scope until one exists with a real API mapping. |

## Current state (what ships today)

Verified facts this doc builds on (all checked at `67830bc`):

- `usagi loveify <src> <dst>`: `src/cli/loveify.rs` (v2.1, 333 lines +
  tests). Copies the tree (skipping root-level `export/`, `meta/`, `.git/`
  — lines 153-157), preprocesses `.lua` through `crate::preprocess`
  (line 204), prepends the require (lines 209-218), writes the embedded
  shim + conf (lines 68-71), drops the bundled monogram font if the source
  had none (lines 73-78), and scans for LuaJIT warnings: `//`, bitwise
  operators, `string.pack/unpack`, `<const>/<close>` (lines 237-281).
  Safety rails: refuses an existing destination and a dst-inside-src
  (lines 48-63).
- The shim monolith: `examples/shims/loveify/usagi_shim.lua` v2.18, 4,931
  lines, TOC at lines 35-81. Domains and their real/stub split are
  registered in `0115-shim-love2d.md` §registry. Structure highlights the
  decomposition needs: domain tables built as locals (`local gfx = {}`
  line 299), shared state as file-locals (`scale`, `letterbox_x`,
  `pixel_perfect`, the palette, the font atlas), globals installed in one
  block (lines 4536-4559), and Love callback wiring in one block
  (lines 4561-4932) that wraps the game's `_init/_update/_draw` and drives
  the shim's own per-frame state (input edge detection, effect decay,
  scale recompute).
- The include-bake contract: `SHIM_LUA` / `CONF_LUA` are `include_str!`
  (lines 25-26), so example-dir edits bake in on build. The 0114 layout
  keeps this contract — canonical sources in `examples/shims/`, embedded
  at build time.
- `just loveify` regenerates the notetris port from
  `examples/games/notetris` (justfile lines 43-46) — the only
  target-runtime verification that exists today, and the seed of the
  verify recipe in the migration plan.
- `serde_json = "1"` is already a dependency (Cargo.toml line 56) — the
  manifest below is JSON; no new dependency is added by this feature.
- The pico8 shim (`examples/shims/pico8/pico8.lua`, 271 lines) is an
  inbound shim installed by `require "pico8"` — it demonstrates the
  "install globals on top of a runtime" pattern in miniature and is the
  second packing target after love2d.

## The overhaul, in one picture

```
                        CANONICAL SOURCES (repo)
  examples/shims/
    lib/compat.lua                 <- runtime compat layer (shared, version-gated)
    loveify/                       <- love2d target (outbound)
      target.json                  <- target manifest: name, runtime, module map, assets
      core.lua                     <- orchestrator (always packed)
      conf.lua
      domains/gfx.lua  input.lua  usagi.lua  sfx.lua  music.lua  ...
      syntax_conversion.md         <- guide shipped to the user (per target)
    pico8/
      target.json
      core.lua  domains/*.lua      <- inbound target (packed into usagi projects)

                        BUILDER (`usagi shim <target> <src> [dst]`)
  1. validate src (main.lua at root), resolve dst (default: in place)
  2. read the target's target.json + domain modules (include_baked)
  3. SCAN the project's .lua (comments/strings stripped):
       every `gfx.rect_fill(...)` etc. -> set of used (domain, function)
  4. PACK: core + used domains (+ their intra-shim deps) + compat.lua
       + manifest.json (versions) + syntax_conversion.md + assets
  5. VERSION CHECK: existing usagi_shim/manifest.json -> guard, then write
  6. REPORT: domains packed, functions per domain, versions, guide pointer

                        USER PROJECT AFTER PACK
  <dst>/
    main.lua                       <- UNTOUCHED (user adds require per the guide)
    usagi_shim/                    <- the packed shim package (a Lua package)
      init.lua                     <- the packed core (orchestrator)
      manifest.json
      domains/gfx.lua ...          <- only the used domains
    lib/compat.lua                 <- the compat layer
    syntax_conversion.md           <- the conversion guide
    (game files unchanged)
```

## Package layout

Canonical (repo-side) and packed (user-side) layouts are parallel; the
packer copies, it does not generate code:

```
examples/shims/<target>/            (canonical, include_baked)
  target.json                       identity + module map + assets + compat ref
  core.lua                          orchestrator
  domains/<domain>.lua              one file per API domain
  conf.lua, assets/...              target-specific extras (love2d only)
  syntax_conversion.md              shipped to the user as-is (love2d only)

<user project>/                     (packed; only these paths are writable)
  usagi_shim/
    init.lua                        packed core (canonical core.lua, verbatim)
    domains/<domain>.lua            packed used domains (verbatim copies)
    manifest.json                   the update contract (below)
  lib/compat.lua                    packed compat layer (shared across targets)
  syntax_conversion.md              packed guide (overwritten on repack)
```

Rules:

- **Verbatim copies.** Packed files are byte-identical to canonical files.
  No generation, no templating, no dead-code stripping inside a module
  (a domain module ships whole). This keeps the include-bake contract and
  makes a packed shim diffable against the repo — which is what makes the
  version check trustworthy.
- **One domain = one file = one API table name.** `domains/gfx.lua` provides
  exactly the `gfx` table. The globals-install block (today lines
  4536-4559) moves into core and installs only the domains that were
  packed — the packed game's global surface mirrors its usage.
- **`lib/compat.lua` is shared** across targets (it is runtime-generic:
  LuaJIT vs Lua 5.2 vs Lua 5.3+), lives at `examples/shims/lib/compat.lua`,
  and is version-stamped in its header. Every target's `target.json`
  references it by relative path.
- **`main.lua` is never written by the packer.** The guide's first
  instruction is the two lines the user adds on top of `main.lua`:
  `require "lib.compat"` then `require "usagi_shim"` (order matters —
  compat installs stdlib shims before any downstream module loads; both
  are idempotent).

## The core orchestrator

The core (`core.lua`) is the always-packed heart. It owns everything a
domain module must not:

| Responsibility | Today (monolith) | Packed core |
| --- | --- | --- |
| Runtime compat install | the `math.atan` rescue (lines 3-18) | moved to `lib/compat.lua`, required first |
| Config resolution (`_config()`, `usagi.conf`, frontmatter) | `read_usagi_conf` / `read_frontmatter` / `coerce_config` (lines 4588-4662) | core keeps this verbatim |
| Window/canvas/scale state | `canvas + scale` section (lines 152-163) + `recompute_scale` (lines 4565-4584) | core |
| Autoloads (font.png, palette.png, sprites.png) | `custom font` + `palette + recolor` sections (lines 83-294) | core (they feed any gfx domain; small enough to always ship) |
| Love callback wiring | `love.load/update/draw/resize/...` (lines 4663-4932) | core, but each stage calls registered domain hooks (below) |
| Globals install | lines 4536-4559 | core, driven by the packed domain list |
| Frame state registry | input edge tables, effect decay timers, spread through file-locals | core's **frame state registry** (the single most important refactor) |

**The frame state registry** is the orchestrator pattern's reason to exist.
Today the monolith's domains communicate through file-locals: input's
`frame_action_pressed` tables are filled by `love.keypressed` callbacks and
read by `input.pressed`; effect's `efx` decay state is mutated by
`love.update` and read by `love.draw`'s shake/flash application; the
palette and font atlas are shared by gfx and the autoloads. Split into
files, those file-locals become either globals-with-registry or
cross-requires. The core owns ONE registry:

```lua
-- core.lua (packed: usagi_shim/init.lua)
local S = {}           -- the state registry: S.input, S.effect, S.gfx, ...
S.config   = {}        -- resolved config (core-owned)
S.domains  = {}        -- packed domain tables, by name

-- the hook contract every domain module implements (each optional):
--   install(S)   -> nothing;  receives the registry, attaches S.<domain>
--   frame_start(dt)  -> runs at the top of love.update (edge resets)
--   frame_end(dt)    -> runs at the bottom of love.update (decay, ticks)
--   pre_draw()       -> runs before love.draw calls the game's _draw
--   post_draw()      -> runs at draw tail (pixel readback, shake/flash apply)
local function run_hook(hook, ...)
  for _, name in ipairs(PACKED_ORDER) do
    local d = S.domains[name]
    if d and d[hook] then d[hook](...) end
  end
end
```

`PACKED_ORDER` is the ordered domain list baked into the packed core at
pack time (a small generated constant — the ONE thing the packer writes
into a copied file, keeping everything else verbatim). Callback wiring
stays in core verbatim, with `run_hook` calls replacing direct calls into
monolith-local functions. Because hook order is deterministic (config →
input → effect → gfx), the frame semantics of the monolith are preserved
by construction: the migration is mechanical, testable by diffing the
packed notetris run against the v2.18 one.

Domain modules then look like:

```lua
-- domains/gfx.lua (canonical; packed verbatim)
local gfx = {}
gfx.COLOR_RED = 9
-- ... every gfx function, referencing core-provided state via S
return { name = "gfx", install = function(S) S.gfx = gfx; S.gfx_api = API end, ... }
```

The `API` table (name -> {kind, status}) doubles as the module's registry
fragment: the packing scanner cross-checks against it (0113 §registry
hygiene) and the manifest records it.

## Domain modules (the decomposition contract)

The monolith's 4,931 lines split into these modules (the split is
line-verified; counts are the shim-presented functions, registered in
full in 0115):

| Module | Source sections (monolith lines) | Fns | Notes |
| --- | --- | --- | --- |
| `core.lua` | palette+recolor (83-151), canvas+scale (152-163), font (164-294), globals (4536-4559), callback wiring (4561-4932) | — | always packed; state registry; config; autoloads |
| `domains/gfx.lua` | gfx section (295-1738) + clip (4510-4535) | 92 | includes the 25-function compute/GPU family as documented no-ops (they ship because `gfx.gpu_caps()` probe-then-call is the documented pattern) |
| `domains/input.lua` | input section (1739-2325) | 23 | owns joystick/keyboard/mouse/touch callbacks → core forwards Love events |
| `domains/usagi.lua` | usagi section (2326-2970) | 17 | JSON codec, save/load, dump, console registry |
| `domains/util.lua` | util section (2971-3107) | 17 | pure Lua; zero core deps — the trivial case |
| `domains/sfx.lua` | sfx section (3108-3207) | 5 | pools state → registry |
| `domains/music.lua` | music section (3208-3291) | 5 | |
| `domains/effect.lua` | effect section (3292-3403) | 8 | real (hitstop/shake/flash/slow-mo); decay rides `frame_end` |
| `domains/timer.lua` … `domains/physics.lua` | stub sections (3404-3967) | 39 | timer 8, tween 4, anim 7, camera 8, audio 6, rng 7, tile 8*, nav 4, physics 5 — documented stubs per policy; tile is a real verbatim port |
| `domains/spatial.lua` | spatial (3828-3967) | 8 | real verbatim port |
| `domains/draw.lua` | draw (3968-4228) | 5 | real verbatim port |
| `domains/preload.lua` | preload (4229-4321) | 4 | real verbatim port |
| `domains/i18n.lua` | i18n (4322-4509) | 4 | real verbatim port |

\* tile: real port (the stub comment for nav explicitly contrasts it with
spatial/tile as "the locked file list" deviations).

Intra-shim dependencies the packer must honor (declared per domain in
`target.json`, so packing is a reachability closure over declared deps —
no code analysis of shim internals):

- `draw` → `gfx` (queued calls flush onto the gfx path)
- `effect` → `core` shake/flash hooks (draw-tail application lives in core)
- `gfx` → core (palette, font, scale/letterbox state)
- `input` → core (config default bindings)
- `spatial`, `preload`, `i18n`, `util`, `tile` → none (pure)
- `nav`, `physics` → none (stubs are inert tables)
- `usagi` → core (config), `sfx`/`music` → core (audio init)

## lib/compat.lua (the runtime compatibility layer)

Role: fix, at require-time, the stdlib gaps between the runtimes Usagi
targets and the runtimes shims host on. It is required ONCE at the top of
the user's `main.lua`, BEFORE the shim and before any game module — the
header of the file states the contract. It replaces the monolith's inline
`math.atan` rescue and the warning-only approach to bit operators: a game
that uses `a ~ b` under LuaJIT does not get a warning, it gets `compat.bxor`.

Semantics it unifies (from the file's header, verbatim contract):

| Feature | LuaJIT | Lua 5.2 | Lua 5.3+ | compat surface |
| --- | --- | --- | --- | --- |
| bit ops | `require("bit")`, signed 32 | `require("bit32")`, unsigned 32 | native `& \| ~ << >>`, signed 64 | `compat.band/bor/bxor/bnot/lshift/rshift` (fastest source picked; pure-Lua unsigned-32 fallback so plain Lua 5.1 / love.js still run) |
| `math.atan2` | present | present | removed (two-arg `math.atan`) | back-filled from `math.atan(y, x)` |
| `math.log10` | present | present | removed | back-filled from `math.log(x, 10)` |
| `table.unpack` / `unpack` | global `unpack` | `table.unpack` | `table.unpack` | `compat.unpack` |
| `load` with env | `loadstring` + `setfenv` | `load(f, name, mode, env)` | same | `compat.load` |
| `//` floor division | absent | absent | native | `math.idiv` back-fill |
| `goto` / `::label::` | absent | native | native | `compat.has_goto` probe; `compat.goto_load` (top-level block state machine) / `compat.goto_run` / `compat.goto_jump` / `compat.goto_pcall` / `compat.is_goto_error` |
| loop `continue` idiom | — | — | — | `compat.continue()` + `compat.pcontinue(fn)` (signal-error out of an IIFE; preserves loop state; works on every runtime) |

The two emulation contracts, spelled out because they are the subtle part:

- **goto emulation is top-level only.** `compat.goto_load` parses a source
  into labeled blocks (`@label name` or `::name::` lines) and compiles a
  block state machine. A jump unwinds the current block function — caller
  scope is NOT preserved. Sources whose labels sit inside for/while/if/
  function bodies fail the per-block compile probe with a named,
  instructive error pointing at `compat.pcontinue`. Retry / early-exit /
  cleanup patterns are the supported use.
- **`continue` is the IIFE idiom, not a language patch.** Lua treats
  `goto` as a statement, not a function, so the loop-continue case cannot
  be shimmed by value substitution; `pcontinue` wraps the iteration body
  in a pcall'd closure where `compat.continue()` is a plain return. It
  preserves loop state on every runtime, which the goto state machine
  cannot.

Bit-semantics honesty (the header states it; the doc locks it): results
differ across sources for large values (LuaJIT signed-32 vs 5.2 unsigned-32
vs 5.3 signed-64). For visual jitter the difference is invisible; for
bit-identical algorithms (seeded hashes, worldgen) the contract is explicit
masking: `compat.bxor(compat.band(a, 0xFFFFFFFF), compat.band(b, 0xFFFFFFFF))`.
The compat module's own acceptance tests assert this table across all
available sources.

The v1 reference implementation follows, VERBATIM as specified in the
feature proposal (this block is the contract P2 lands; the file's review
notes follow it):

```lua
-- lib/compat.lua
-- Runtime shims for LuaJIT ↔ Lua 5.2 ↔ Lua 5.3+ compatibility.
-- Require ONCE at the top of main.lua, before any other require, so the
-- shims are installed before downstream modules try to use them. Idempotent.
--
-- Bitwise semantics note:
--   LuaJIT    → require("bit")    32-bit signed
--   Lua 5.2   → require("bit32")  32-bit unsigned
--   Lua 5.3+  → native & | ~ << >> 64-bit signed
--
-- Results differ across flavors for large values. For visual jitter
-- (menu wobble, doodle placement) the range is identical so the difference
-- is invisible. For algorithms that must be bit-identical across flavors
-- (seeded hashes, world generation), mask to 32 bits explicitly:
--   local h = compat.bxor(compat.band(a, 0xFFFFFFFF), compat.band(b, 0xFFFFFFFF))
--
-- goto emulation note:
--   Lua treats `goto`/`::label::` as statements, not functions, so they cannot
--   be shimmed the way math.atan2 or bit ops are. Instead:
--
--   1. compat.goto_load(src) — block state machine for TOP-LEVEL @label/@goto.
--      Jumps to a block unwind the current block function; this preserves
--      NOTHING from the caller's scope. Works for retry / early-exit / cleanup.
--      Does NOT work for labels inside for/while/if bodies. Such sources
--      raise a clear compile-time error.
--
--   2. compat.continue() + compat.pcontinue(fn) — the loop "skip iteration"
--      idiom, which is by far the most common use of goto-in-a-loop:
--
--        for i, x in ipairs(list) do
--            compat.pcontinue(function()
--                if skip(x) then compat.continue() end
--                do_work(x)
--            end)
--        end
--
--      This preserves loop state correctly (it's a plain return from an IIFE
--      that pcall catches), and works on every runtime.

local unpack   = table.unpack or unpack
local is_lua51 = _VERSION == "Lua 5.1"   -- true for LuaJIT as well

-- ─── math.atan2 (present in LuaJIT/5.1, removed in 5.3+) ───
if not math.atan2 then
    local _atan = math.atan
    math.atan2 = function(y, x) return _atan(y, x) end
end

-- ─── math.log10 (removed in 5.3+) ───
if not math.log10 then
    math.log10 = function(x) return math.log(x, 10) end
end

-- ─── table.unpack (5.2+; LuaJIT has global unpack) ───
if not table.unpack then
    table.unpack = unpack
end

-- ─── load(): 5.2+ signature on 5.1 ───
local function compat_load(chunk, chunkname, mode, env)
    if is_lua51 and type(chunk) == "string" then
        local f, err = loadstring(chunk, chunkname)
        if f and env and setfenv then
            setfenv(f, env)
        end
        return f, err
    end
    return load(chunk, chunkname, mode, env)
end

-- ─── bit ops ───
-- Picks fastest available source for the current runtime. Falls back to a
-- pure-Lua 32-bit implementation when no library is present (plain Lua 5.1 /
-- love.js). Fallback uses UNSIGNED bit32-style semantics so that
-- `band(x, 0xFFFFFFFF)` is a no-op and masked inputs match the LuaJIT path.
local function resolve_bit_ops()
    -- LuaJIT: native "bit" library (signed 32-bit).
    do
        local ok, m = pcall(require, "bit")
        if ok and type(m) == "table" and m.bxor then
            return {
                bxor = m.bxor, band = m.band, bor = m.bor, bnot = m.bnot,
                lshift = m.lshift, rshift = m.rshift, source = "bit",
            }
        end
    end
    -- Lua 5.2: native "bit32" library (unsigned 32-bit).
    do
        local ok, m = pcall(require, "bit32")
        if ok and type(m) == "table" and m.bxor then
            return {
                bxor = m.bxor, band = m.band, bor = m.bor, bnot = m.bnot,
                lshift = m.lshift, rshift = m.rshift, source = "bit32",
            }
        end
    end
    -- Lua 5.3+: native operators (64-bit signed).
    local chunk = compat_load([[
        return {
            bxor   = function(a,b) return a ~ b end,
            band   = function(a,b) return a & b end,
            bor    = function(a,b) return a | b end,
            bnot   = function(a)   return ~a end,
            lshift = function(a,b) return a << b end,
            rshift = function(a,b) return a >> b end,
        }
    ]], "=compat_bitops")
    if chunk then
        local ok, ops = pcall(chunk)
        if ok and type(ops) == "table" and ops.bxor then
            ops.source = "native_5.3"
            return ops
        end
    end

    -- Pure-Lua fallback. Unsigned bit32-style 32-bit semantics.
    local M32 = 4294967296                                  -- 2^32

    local function u32(x)
        x = x % M32
        if x < 0 then x = x + M32 end
        return math.floor(x)
    end

    local function band(a, b)
        a, b = u32(a), u32(b)
        local r, bit = 0, 1
        for _ = 1, 32 do
            if a % 2 == 1 and b % 2 == 1 then r = r + bit end
            a = math.floor(a / 2); b = math.floor(b / 2); bit = bit * 2
        end
        return r
    end

    local function bor(a, b)
        a, b = u32(a), u32(b)
        local r, bit = 0, 1
        for _ = 1, 32 do
            if a % 2 == 1 or b % 2 == 1 then r = r + bit end
            a = math.floor(a / 2); b = math.floor(b / 2); bit = bit * 2
        end
        return r
    end

    local function bxor(a, b)
        a, b = u32(a), u32(b)
        local r, bit = 0, 1
        for _ = 1, 32 do
            if (a % 2) ~= (b % 2) then r = r + bit end
            a = math.floor(a / 2); b = math.floor(b / 2); bit = bit * 2
        end
        return r
    end

    local function bnot(a)
        return M32 - 1 - u32(a)
    end

    -- (a * 2^n) mod 2^32, chunked so intermediates stay < 2^48 (exact in
    -- double). The identity used is:
    --     (a * 2^s) mod 2^32 == ((a mod 2^(32-s)) * 2^s) mod 2^32
    local function lshift(a, n)
        n = n % 32
        a = u32(a)
        while n > 0 do
            local step = n < 16 and n or 16
            a = (a % 2 ^ (32 - step)) * 2 ^ step
            n = n - step
        end
        return a
    end

    local function rshift(a, n)
        n = n % 32
        if n == 0 then return u32(a) end
        return math.floor(u32(a) / 2 ^ n)
    end

    return {
        bxor = bxor, band = band, bor = bor, bnot = bnot,
        lshift = lshift, rshift = rshift, source = "pure_lua",
    }
end

-- ─── Floor division (Lua 5.3+; missing in LuaJIT/5.2) ───
if not math.idiv then
    math.idiv = function(a, b)
        return math.floor(a / b)
    end
end

local bit_ops = resolve_bit_ops()

-- ─── Native-goto feature detection ───
local has_goto = false
do
    local probe = compat_load(
        "do goto done ::done:: end return true",
        "=compat_goto_probe")
    if probe then
        local ok, result = pcall(probe)
        has_goto = ok and result == true
    end
end

-- ─── continue / pcontinue ───
-- Plain return from an IIFE; works on every runtime and preserves loop state.
local CONTINUE_SIGNAL = setmetatable({}, {
    __tostring = function() return "<compat.continue>" end,
})

local function continue()
    error(CONTINUE_SIGNAL, 0)
end

local function pcontinue(fn, ...)
    local ok, err = pcall(fn, ...)
    if ok then return end
    if err == CONTINUE_SIGNAL then return end
    error(err, 0)
end

-- ─── goto emulation (top-level only) ───
local GOTO_MT = {}
GOTO_MT.__tostring = function() return "<compat.goto signal>" end

local function is_goto_error(x)
    return type(x) == "table" and getmetatable(x) == GOTO_MT
end

local function jump(name)
    error(setmetatable({ name = name }, GOTO_MT), 0)
end

local function goto_pcall(fn, ...)
    local results = { pcall(fn, ...) }
    if not results[1] and is_goto_error(results[2]) then
        error(results[2], 0)
    end
    return unpack(results)
end

local function run_blocks(blocks, start)
    local current = start or "__start"
    while current do
        local fn = blocks[current]
        if type(fn) ~= "function" then
            error("[compat.goto] no block named " .. tostring(current), 0)
        end
        local ok, err = pcall(fn, jump)
        if ok then return end
        if is_goto_error(err) then
            current = err.name
        else
            error(err, 0)
        end
    end
end

local function goto_load(src, chunkname, env)
    if type(src) ~= "string" then
        error("[compat.goto_load] source must be a string", 2)
    end

    local order, blocks = {}, {}
    local current_name = "__start"
    order[1] = current_name
    blocks[current_name] = {}

    for line in (src .. "\n"):gmatch("([^\n]*)\n") do
        local label = line:match("^%s*@label%s+([%w_]+)%s*$")
                   or line:match("^%s*::([%w_]+)::%s*$")
        if label then
            if not blocks[label] then
                blocks[label] = {}
                order[#order + 1] = label
            end
            current_name = label
        else
            local goto_line = line:match("^%s*goto%s+([%w_]+)%s*;?%s*$")
            if goto_line then
                table.insert(blocks[current_name],
                    string.format('do return __goto(%q) end', goto_line))
            else
                -- do...end wrapper so a @goto mid-block doesn't orphan
                -- following statements as illegal code after `return`.
                local rewritten = line:gsub(
                    "@goto%s+([%w_]+)",
                    'do return __goto("%1") end')
                table.insert(blocks[current_name], rewritten)
            end
        end
    end

    if #blocks["__start"] == 0 and #order > 1 then
        blocks["__start"] = { string.format('do return __goto(%q) end', order[2]) }
    end

    -- Validate each block in isolation. A block whose content doesn't parse
    -- as `function(__goto) <body> end` almost always means an @label landed
    -- inside a for/while/if/function body — which this emulation cannot
    -- represent (loop and local-variable state would be lost across the jump).
    for _, name in ipairs(order) do
        local probe_src = "function(__goto)\n"
            .. table.concat(blocks[name], "\n")
            .. "\nend"
        local probe_fn, probe_err = compat_load(
            probe_src, "=compat.goto_block_probe_" .. name)
        if not probe_fn then
            error(string.format(
                "[compat.goto_load] @label %q is malformed: it appears to be inside "
                .. "a for/while/if/function body. This emulation only supports @label "
                .. "at the top level of the source — the block state machine cannot "
                .. "preserve loop or local-variable state across a jump. For the "
                .. "loop-continue idiom, use compat.pcontinue instead. (%s)",
                name, tostring(probe_err)), 2)
        end
    end

    local out = { "local __blocks = {}\n" }
    for _, name in ipairs(order) do
        out[#out + 1] = string.format("__blocks[%q] = function(__goto)\n", name)
        out[#out + 1] = table.concat(blocks[name], "\n")
        out[#out + 1] = "\nend\n"
    end
    out[#out + 1] = "return __blocks"

    local loader, err = compat_load(table.concat(out),
        chunkname or "=compat.goto_load", nil, env)
    if not loader then
        error("[compat.goto_load] compile failed: " .. tostring(err), 2)
    end

    -- loader() now yields __blocks directly — no double-call needed.
    local block_funcs = loader()
    return function(start)
        run_blocks(block_funcs, start)
    end
end

local function goto_run(blocks, start)
    if type(blocks) ~= "table" then
        error("[compat.goto_run] expected table of blocks", 2)
    end
    run_blocks(blocks, start)
end

return {
    bxor    = bit_ops.bxor,
    band    = bit_ops.band,
    bor     = bit_ops.bor,
    bnot    = bit_ops.bnot,
    lshift  = bit_ops.lshift,
    rshift  = bit_ops.rshift,
    bit_ops = bit_ops,

    unpack = table.unpack,
    load   = compat_load,

    has_goto = has_goto,

    -- goto emulation (top-level only — see header)
    goto_load     = goto_load,
    goto_run      = goto_run,
    goto_jump     = jump,
    goto_pcall    = goto_pcall,
    is_goto_error = is_goto_error,

    -- loop-continue idiom (works everywhere, preserves loop state)
    continue  = continue,
    pcontinue = pcontinue,
}
```

Review notes on the v1 reference (fix before landing; recorded here so the
same review is not re-held):

1. **`unpack = table.unpack` is nil on LuaJIT.** The module resolves the
   correct value into the local `unpack` (line 2: `local unpack =
   table.unpack or unpack`) but then returns `unpack = table.unpack`,
   which is nil under LuaJIT/Lua 5.1. The return must be
   `unpack = unpack` (the local). Found while reviewing the verbatim
   reference; P2's acceptance test asserts `compat.unpack` non-nil on both
   flavors' runtimes.
2. **`goto_pcall` results table is fine, but the `jump` sent across a
   `goto_pcall` boundary re-raises with level 0** — position info is
   already gone by design (signal errors carry `__tostring`, not
   positions). Deliberate; keep.
3. **`lshift` chunking is exact.** Intermediates stay below 2^48 (doubles
   exact); the documented identity holds. No change.
4. **The pure-Lua `band/bor/bxor` are O(32) per call** — fine for the
   fallback's role (love.js, plain 5.1), never the hot path on runtimes
   with native bits. No change.
5. **Idempotency claim is true for the stdlib back-fills** (each guards on
   absence) but `require` of compat twice re-runs `resolve_bit_ops` —
   harmless (fresh locals), worth one header sentence, already present.

## syntax_conversion.md (the guide that replaces rewriting)

Per target, shipped as-is into the user's project on every pack (it is
cheap and version-checked). For the love2d target it owns the content the
current per-line warnings hint at:

1. **The flavor story in one table**: what Usagi's lua55 flavor allows that
   LuaJIT does not (`//`, `& | ~ << >>`, `string.pack/unpack`,
   `<const>/<close>`, integer-division semantics, goto), with the exact
   hand-conversion for each — the same rows as today's warning hints
   (`src/cli/loveify.rs:237-281`), promoted from hints into worked
   examples.
2. **What compat.lua already fixes**: the table from the compat section
   above, so the reader knows they do NOT need to hand-convert
   `math.atan(y, x)` or bitwise calls routed through `compat.*` — only
   literal operator syntax in their own code needs the guide's
   conversions (or the compat import).
3. **The compound-assignment story**: `x += 1` and friends were rewritten
   by the old loveify in the copy; the non-invasive flow ships the note
   that Usagi's preprocessor sugar must be expanded by hand (or by
   pointing at any 5.1-compatible formatter) for the love2d target — the
   exact expansions are listed.
4. **The two require lines** and why the order matters (compat first).
5. **A worked example**: one screen of Lua 5.5 code and its LuaJIT-ready
   conversion.

The guide is written per target and lives in the target's canonical dir;
the packer copies it verbatim. It is a doc, so it follows the docs writing
rules (no emoji, tables over prose) — but it is NOT a `docs/` file; it is
a shim asset whose home is the target dir (0113 §per-shim docs owns the
shim facts; the guide owns the user-facing conversion steps).

## The API surface scanner

The scanner decides which shim functions the project uses. Design
constraints: no new dependencies, no full Lua parser, deliberately
imprecise, and conservative — the cost of a false positive is a few extra
shim lines; the cost of a false negative is a nil-index crash in a ported
game.

Algorithm (per `.lua` file in the project, skipping the same root dirs as
today's walk — `export/`, `meta/`, `.git/`):

1. **Preprocess lightly**: strip long comments (`--[[ ... ]]`, `--[==[`
   … `]==]`), short comments (`--` to EOL), and string literals
   (`"..."`, `'...'`, `[[...]]`) with a single-pass scanner that knows
   about escapes. This is the same line-stripping idea as today's warning
   scan, promoted to be string-aware because the scan feeds packing, not
   just hints.
2. **Match call sites** against the target's API name map (built from the
   domain modules' `API` fragments + `target.json`):
   - qualified: `gfx.rect_fill(`, `gfx\.rect_fill%s*[({"]` — the name map
     is a single alternation regex per domain; matches record
     (domain, function).
   - **call-adjacency (3_3_1)**: a qualified `dom.name` counts as a use
     only when it sits in a call or argument position — after the name
     (and horizontal whitespace) comes `(`, `"`, `'`, `{` (call forms),
     `,`, `)`, `]` (argument and index forms), or a single `=` (assignment
     target; `==` reads as a comparison and does not count). A mention
     followed by anything else — an operator, a comparison, end of line —
     is a **reference**: reported in the pack report (`references (not
     counted)`) but not counted, so prose mentions and bare reads stop
     packing whole domains on phantom hits. A mention at end of line looks
     one line ahead (the first non-blank char of the next line) so a call
     split across lines still counts. The left boundary applies the same
     way: a `fx.` needle never matches inside `gfx.`/`sfx.`.
   - suffix families: a match on `gfx.rect` also records nothing extra —
     but the map includes every registry name explicitly (`rect`,
     `rect_fill`, `rect_ex`, `rects`, `rects_fill`, …), so no inference
     from stems is needed. Registry completeness is what makes this work.
   - method/colon forms: `input:held` is not a Usagi pattern, but the
     scanner matches `[.:]` after the table name anyway — costs nothing.
3. **Dynamic access fallback**: any occurrence of the bare table name in a
   non-call position that smells like dynamic dispatch — `gfx[`,
   `gfx.` followed by a non-identifier (computed key), `_G.gfx`, or the
   table passed as a value (`pack(gfx)`) — marks the WHOLE domain as used.
   False positives here are acceptable and the report names them
   ("input: whole domain packed — dynamic access detected at
   src/menu.lua:41").
4. **Usagi's own seam names are ignored**: `usagi.conf`, the meta stubs'
   annotation lines, and the game's own local named `gfx` (a local
   shadowing pattern) cannot be distinguished without a parser — the
   policy is pack-the-domain and let the report say so. This matches the
   recorded honest-imprecision contract of the v2.1 scanner.
5. **Cross-check**: every detected (domain, function) must exist in the
   registry (0113 §API registry format). A detected name the registry
   does not know means the shim is older than the project's engine — the
   packer reports it as a `pending` row (T1 trigger visible to the user,
   not a crash). The pending scan carries the same left boundary and the
   same call-adjacency rule — a pending row is an uncovered CALL, not a
   mention (the 3_3_1 fix: the probe project reported 320 phantom `fx.*`
   rows, all of them `gfx.`/`sfx.` substrings).

**The registry's `tables` field (3_3_1)**: a domain module publishes into
one or more ENGINE global tables, declared per domain in target.json
(`"tables": ["gfx"]`). Detection keys on the engine table — the needle a
game's call uses — while attribution maps `(table, name)` back to the
FIRST domain module that declares it, in canonical order. This is what
lets the wave modules (`shapes`/`fx`/`ambient`/`faux3`/`palette`/
`gpupart`/`gpudraw`) attach to the shared `gfx` table and still pack
individually on their own members' call sites; a bare-table dynamic
access (`pack(gfx)`) packs every module publishing into that table.
Domains that omit `tables` publish under their own key, as before.

Output: the used-set, plus a per-file/per-line report (the same shape as
today's warnings so the CLI output stays familiar), the references list,
and the pending rows.

## The packing algorithm

```
pack(target, src, dst, opts):
  validate: src has main.lua at root; dst is outside src (the old
            dst_inside_src guard stays, loveify.rs:107-135)
  used   = scan(src)                     # {(domain, fn), file, line}
  domains = closure(used.domains, target.deps)   # + draw->gfx etc.
  files  = core + domains + compat + guide + assets(from target.json,
           only those the used domains reference: font/palette/sprites
           autoloads ride core)
  if dst/usagi_shim/manifest.json exists:
      guard = update_contract(manifest, available)   # below
  write files (create dirs; overwrite only inside the writable set)
  write manifest.json
  print report: domains + fn counts, dynamic-access fallbacks, pending
                rows, versions (shim vN -> vM on repack), next-step lines
```

- **Always packed**: core, `lib/compat.lua`, manifest, the target's guide.
  Everything else is used-driven. The compute/GPU family ships with `gfx`
  as documented no-ops — a game that never calls `gfx.gpu_caps()` doesn't
  pay for it, a game that probes does (the probe-then-call pattern is why
  the family stays inside the gfx module).
- **Assets**: the love2d target's conf.lua and the default font.png
  behavior (drop only when the project has no font.png — the read-only
  rule applies: the packer may CREATE `font.png` when absent, never
  overwrite an existing one).
- **Determinism**: same project + same canonical shim version = byte-
  identical packed tree (module order is `PACKED_ORDER`-stable, manifest
  fields are ordered). This makes repacks diffable.

## The manifest and the update contract

`usagi_shim/manifest.json` (written by the packer, read on re-pack):

```json
{
  "shim_target": "love2d",
  "shim_version": "3.0.0",
  "compat_version": "1.0.0",
  "engine_verified": "3.1.0",
  "packed_at": "2026-12-26",
  "packed_command": "usagi shim loveify .",
  "domains": ["core", "gfx", "input", "usagi", "sfx", "effect"],
  "functions": { "gfx": 34, "input": 9, "usagi": 6, "sfx": 3, "effect": 2 },
  "user_edited": false
}
```

The update contract (binding; mirrors 0113 §packed-shim update path):

| Situation | Packer behavior |
| --- | --- |
| No existing shim package | create everything; report "packed vN". |
| Existing, `shim_version` < available | overwrite inside the writable set (package tree, compat, guide, manifest); re-scan first (the game may have grown new calls); report the version move and the domain/function deltas. |
| Existing, equal version | no-op writes; re-scan + report only ("shim is current; N domains, M functions"). Idempotent. |
| Existing, greater version | refuse with an explanation (packed newer than this binary ships). |
| `user_edited: true` (or a hash mismatch vs manifest) | refuse to overwrite; print the ownership route: the user owns their copy — diff, merge, or delete the package themselves and re-run. `--force` overrides, loudly. |
| Existing files from a DIFFERENT target | refuse ("project packed for pico8; this is loveify"). Targets never mix in one project. |

`user_edited` is set the honest way: the manifest stores a sha256 of each
packed file at pack time; a re-run recomputes and flips the flag on any
mismatch. (A tiny sha256 impl or the `sha2` crate — implementation detail
for P3; the contract is versioned behavior, not the crate choice.)

## CLI surface

```
usagi shim <target> <src> [dst]        # the general feature
    [--dry-run]   scan + report only; no writes
    [--list]      (no src) list registered targets + versions
    [--force]     overwrite despite user-edited marker

usagi loveify <src> [dst]              # preserved alias == `usagi shim love2d <src> <dst>`
```

- `loveify` keeps its name and positionals (backward compatible with the
  justfile recipe and the README workflow) but its INVASIVE parts are
  removed per this doc: no project copy/rewrite. Migration phase P5 wires
  the alias; between P0 and P5 the old loveify behavior is unchanged (the
  phases never leave the CLI half-wired).
- Default `dst` is the source project itself (in place) — the non-invasive
  feature has no reason to copy. Explicit dst still supported (the
  dst-inside-src guard remains).
- Output keeps the v2.1 report shape (file(s) copied / transformed counts
  become domains/functions packed), so diffs of CI logs stay readable.

## Per-shim adaptation (target manifests)

Every shim registers with a `target.json`; the builder reads only data
from it:

```json
{
  "name": "love2d",
  "direction": "outbound",
  "runtime": "Love2D 11.5 / LuaJIT",
  "shim_version": "3.0.0",
  "compat": "../lib/compat.lua",
  "core": "core.lua",
  "domains": {
    "gfx":     { "file": "domains/gfx.lua", "deps": [] },
    "input":   { "file": "domains/input.lua", "deps": [] },
    "draw":    { "file": "domains/draw.lua", "deps": ["gfx"] },
    "effect":  { "file": "domains/effect.lua", "deps": [] },
    "usagi":   { "file": "domains/usagi.lua", "deps": [] },
    "sfx":     { "file": "domains/sfx.lua", "deps": [] },
    "music":   { "file": "domains/music.lua", "deps": [] },
    "util":    { "file": "domains/util.lua", "deps": [] },
    "tile":    { "file": "domains/tile.lua", "deps": [] },
    "spatial": { "file": "domains/spatial.lua", "deps": [] },
    "preload": { "file": "domains/preload.lua", "deps": [] },
    "i18n":    { "file": "domains/i18n.lua", "deps": [] },
    "timer":   { "file": "domains/timer.lua", "deps": [] },
    "tween":   { "file": "domains/tween.lua", "deps": [] },
    "anim":    { "file": "domains/anim.lua", "deps": [] },
    "camera":  { "file": "domains/camera.lua", "deps": [] },
    "audio":   { "file": "domains/audio.lua", "deps": [] },
    "rng":     { "file": "domains/rng.lua", "deps": [] },
    "nav":     { "file": "domains/nav.lua", "deps": [] },
    "physics": { "file": "domains/physics.lua", "deps": [] }
  },
  "extras": ["conf.lua"],
  "assets": { "default_font": "../../../assets/monogram.png" },
  "guide": "syntax_conversion.md",
  "require_prefix": "",
  "install_doc": ["require \"lib.compat\"", "require \"usagi_shim\""]
}
```

Inbound targets (pico8) reuse everything with different values: no
conf/assets/guide, `require_prefix` for their module names, and their
packed destination is inside the user's usagi project (`pico8.lua` +
`lib/compat.lua` where the compat layer serves the SAME purpose — pico8
carts using `//` or bitwise ops under the luajit flavor). The 0113
registry's "same feature logic, same logistics" claim is realized here:
adding a target = adding a dir + target.json, zero builder code paths.

## Migration plan

Phases; each lands complete (code + gates + docs) per 0001's small-complete-
changes rule, and none leaves the CLI half-wired:

| Phase | Lands | Content | Gate |
| --- | --- | --- | --- |
| P0 | the compat layer + its home | `examples/shims/lib/compat.lua` (v1 reference with review-note 1 fixed), version header, its spec tests run under both the engine's flavors (the compat module is require-able from engine Lua — a small headless test asserts the bit/atan2/unpack/goto surface on lua55 AND luajit builds) | `cargo test` both flavors green; compat table assertions pass |
| P1 | the decomposition, canonical-side only | split the monolith into `core.lua` + `domains/*.lua` under `examples/shims/loveify/`; the monolith file becomes the concatenation contract (a test or just-recipe asserts the concatenation of core+domains ≡ old monolith byte-order where feasible, keeping v2.18 behavior as the oracle); `target.json` written; `just loveify` still produces a working notetris port | notetris port runs under `love .` identically (smoke: same screenshot pixels on frame N via a Love-side probe) |
| P2 | the guide | `examples/shims/loveify/syntax_conversion.md` written from the warning rows + compat table | the doc review; no code behavior change |
| P3 | the builder | `usagi shim <target> <src> [dst]` + scanner + packing + manifest + update contract + `--dry-run/--list/--force`; old `loveify` command UNCHANGED until P5; builder covered by a Rust test driving `examples/games/notetris` (scan finds its domains; dry-run writes nothing; pack + repack idempotency; user-edited refusal) | `cargo test`; scan/pack unit tests green; manual pack of notetris runs under `love .` |
| P4 | the docs flip | 0114 → Active (this doc), 0115 registry re-baselined at shim v3.0.0 with the packed layout, 0113 registry row updated (loveify v2.18 monolith → v3.0.0 package) | docs review |
| P5 | the alias flip | `usagi loveify` becomes the thin alias (non-invasive); the old copy/rewrite path is deleted; README's "Porting to Love2D" section rewritten for the new flow (the invasive paragraphs replaced by pack + guide instructions); `just loveify` recipe updated | `just loveify` + `love .` green; README/usagi-init copy regenerated (`usagi refresh` discipline) |
| P6 | second target | pico8 registers via target.json and packs (its own doc 0116 gains the packing section) | pico8 pack runs under the engine (require path), probe example green |

P1 is the risky one (the monolith split). Its byte-order oracle (P1's
concatenation contract) is what keeps it mechanical: the split is
extract-verbatim, not rewrite. If the concatenation contract proves
impractical for the callback-wiring block (hooks interleaved), the P1
fallback is: keep the monolith as `legacy.lua` alongside the split files
and have P3's packer choose split-vs-legacy per `target.json` until the
parity probe passes — the old behavior never regresses mid-migration.

## Risks and open questions

| Risk | Mitigation |
| --- | --- |
| Scanner misses a call (false negative → nil crash in the port) | conservative fallbacks (§scanner step 3-4); the report names every fallback; the notetris port + the showcase game are the standing parity probes; P0-P5 keep the OLD loveify available so a user always has the monolith path while the scanner seasons. |
| Domain state split breaks frame semantics (input edges, effect decay) | core's hook contract + deterministic `PACKED_ORDER`; P1's pixel-parity probe on the notetris port. |
| Users repack over an edited shim and lose work | the sha256 `user_edited` guard + refuse-by-default; `--force` is loud. |
| `usagi.init` project template drifts (USAGI.md refresh) | P5 explicitly regenerates via `usagi refresh`; 0001's easily-missed item points here until then. |
| compat.lua's goto emulation over-promises | the emulation's contract is spelled out (top-level only) and error messages route users to `pcontinue`; the guide shows the supported patterns. |
| Manifest JSON vs a human-editable format | JSON chosen because serde_json is already a dependency (Cargo.toml:56) and the packer, not the user, owns the file. |

Open questions (deliberate, answered on the trigger):

- Should the packed core be ONE file (`init.lua`) or core + tiny helpers?
  P1 decides by what the concatenation contract allows.
- Does `--dry-run` belong in CI (a "shim coverage" job that packs every
  example and diffs domain sets)? Attractive; waits for the api-check
  tooling (0004 §1) it would ride on.
- Version the scanner's report format? Deferred until something consumes
  it mechanically.

## What would change our mind

- If the pixel-parity probe cannot be made stable under Love (windowing
  nondeterminism), P1's oracle degrades to a callback-trace probe (log of
  hook calls + sampled state per frame) — weaker but still mechanical.
- If tree-shaken shims turn out to be a support burden (users asking "why
  is X missing" more than they thank the smaller footprint), a
  `--full` flag restores monolith packing and the default flips — the
  scanner stays (it drives the report either way).
- If a target arrives with no meaningful "domain" structure (one flat
  API), the target manifest allows a single-domain layout; nothing in the
  builder special-cases domain counts.
