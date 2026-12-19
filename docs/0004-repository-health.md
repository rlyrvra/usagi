# Repository Health — Maintenance and Scaling

Status: Active - Devs, Maintainers. Last reviewed: v2.4.1

Base: `rlyrvra/usagi@feature` = v2.4.1 (`8b13816`). Opinionated, verified
against the current tree, ordered by leverage: each section states what to
change, why it pays off as the feature count grows, and the first concrete
step. Companion to `0005-documentation-map.md` (docs layout) and
`0001-workflow-standards.md` (the pipeline this whole list supports).

## Contents

- [1. Make the API contract machine-checkable](#1-make-the-api-contract-machine-checkable)
- [2. Put the example smoke into CI](#2-put-the-example-smoke-into-ci)
- [3. Restructure examples/](#3-restructure-examples)
- [4. Standardize the CHANGELOG](#4-standardize-the-changelog)
- [5. Lock in terminology with a glossary](#5-lock-in-terminology-with-a-glossary)
- [6. Start decision records](#6-start-decision-records)
- [7. Declare API stability tiers and a deprecation policy](#7-declare-api-stability-tiers-and-a-deprecation-policy)
- [8. Publish a module ownership map](#8-publish-a-module-ownership-map)
- [9. Automation-friendly house style](#9-automation-friendly-house-style)
- [10. Small wins worth doing this quarter](#10-small-wins-worth-doing-this-quarter)

## 1. Make the API contract machine-checkable

The engine already has *three* partial sources of truth for its Lua API:
`meta/*.lua` stubs (typed, LSP-facing), the README cheatsheet (human-facing),
and `examples/android/main.lua` (a pcall PASS/FAIL probe of every public API).
They drift independently — `meta/README.md` still says the API lives in
`src/main.rs` while registration actually moved to `src/core/api/mod.rs`, and
DEVELOPING.md's checklist says `meta/usagi.lua` where the per-domain file rule
applies.

Suggestion: make `meta/` the single source of truth and add two cheap checks:

1. **`just api-check`** — a small script (Lua or Rust test) that:
   - instantiates the API in a headless VM (the existing test harness),
   - walks every `meta/<domain>.lua` stub,
   - asserts every declared `function tbl.name` exists at runtime and every
     runtime function is declared,
   - diffs the README cheatsheet block against the stub set.
   Output: three-column table (declared / registered / cheatsheet) and a
   nonzero exit on mismatch. This single check kills the whole class of
   "shipped the function, forgot the stub, forgot the cheatsheet" drift —
   which is currently caught only by the 6-file checklist being followed
   perfectly, every time, by every contributor.
2. **Extend the android probe on every feature** (already the rule in
   `0001-workflow-standards.md`): `examples/android/main.lua` becomes the on-device
   conformance suite; new subsystems add one pcall row each.

Payoff: as the API grows by ~20 functions across `0002-future-features.md`, the
contract stays provably in sync instead of carefully maintained. Effort: a
day for the script, one CI line.

## 2. Put the example smoke into CI

Verified gap: CI (`ci.yml`) runs fmt/clippy/test/build on 4 OSes, the luajit
leg, the web leg, macOS universal — but **zero example smokes**. The
headless GPU smoke trio (`USAGI_GPU_SMOKE`, `USAGI_DANDELION_SMOKE`,
`USAGI_PETRI_SMOKE`, `USAGI_GPUPART_SMOKE`) and the 40-example `just examples`
sweep are documented as *manual* steps in DEVELOPING.md. Manual gates get
skipped exactly once, and that once is the regression.

Suggestion: one new CI job, `examples` (ubuntu-22.04 + llvmpipe):

```yaml
examples:
  runs-on: ubuntu-22.04
  steps:
    - uses: dtolnay/rust-toolchain@stable
    - run: sudo apt-get install -y libx11-dev libasound2-dev ... # the ci.yml Linux set
    - run: cargo build --debug
    - run: |
        export DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe
        Xvfb :99 &
        just examples
    - run: USAGI_GPU_SMOKE=1 ./target/debug/usagi run examples/gpu/gpu_particles
```

`just examples` boots all 40 examples (fail-fast catches broken examples at
PR time); the smoke set proves pixel output on software GL. Cost: one runner
leg, minutes of wall time (dev profile build already exists in the check job
via rust-cache). This converts the discipline that the GPU docs built ("the
smoke trio stays green before shipping") from a memory into a machine gate.

## 3. Restructure examples/

Current verified state: 65 entries at the top level (45 directories + 20
loose files), teaching order purely alphabetical (`2d_gpu_particles` before
`hello_usagi`), categories only implied by name. Two structural bugs: loose
`.lua` examples all depend on the root `examples/sprites.png` (invisible
coupling), and 12 of the READMEs are buried inside example dirs where nobody
browsing learns anything until they open each folder.

Suggestion: **teach-first categories, flat inside, one index.**

```
examples/
  README.md            # THE index: name | what it teaches | key APIs | difficulty
  android/             # API testing probe for features (and for android)(stays at the root)
  basics/              # first hour: hello_usagi, shapes, text, spinning_tri, demoscene,
                       # easing, operators, multifile, pixel_perfect, resolution/,
                       # custom_font, custom_sprite_size, palette_swap, sprites.png
  input/               # input, keyboard, mouse, mouse_ui, touch, input_test
  ui/                  # dialog, menu_item, custom_menu, localization, i18n (future)
  sprites/             # multiple_sprites, swapped_and_buttons, px, anim (future)
  audio/               # sound, music, sfx+bus demos (future)
  systems/             # save, save_slots (future), rng, to_json, level_from_csv,
                       # level_from_json, scene_switching, live_reload_demo, timer,
                       # tween, draw_sort, spatial, preload
  gpu/                 # 2d_gpu_particles, 3d_gpu_particles, gpu_particles/,
                       # dandelion.lua, dandelion_gpu, dandelion_2/3/4, shader,
                       # playdate, hd2d_attempt
  perf/                # batching, bunnymark, bunnymark.lua, usagi_stress_test,
                       # diagnostics
  games/               # snake, notetris, waypoint, mouse_physics, tile_collision,
                       # nav, physics, camera, transition (future features land here)
  shims/               # pico8, loveify, transpile/
  parsers/             # tiled, ldtk
```

Migration rules (the part that keeps it safe):

1. `git mv` in one commit; **no content edits in the same commit**.
2. Update the `justfile` `examples` recipe paths in the same commit (it is a
   40-line list — mechanical).
3. `grep -rn "examples/[a-z_0-9]*" README.md DEVELOPING.md README_DEV.md
   book/ *.rs` and fix inbound references (README references
   `swapped_and_buttons`, `gpu_particles`, `dandelion.lua`, `shader/`,
   `pico8`, `live_reload_demo/`, `diagnostics`, `level_from_csv/`,
   `loveify/usagi_shim.lua`, `snake`; `src/core/assets/tests.rs` drives
   `live_reload_demo` — that path change must land in the same commit as its
   test, or the test breaks CI).
4. Duplicate the 268-byte `sprites.png` into each category folder that hosts
   loose examples (basics, perf) — total cost under a kilobyte, removes the
   invisible root coupling.
5. Promote each buried README to the index row instead (the folder READMEs
   stay for detail); the index gets one row per example with
   `what it teaches` — the missing table of contents.
6. Future examples land in the category, never at the root; the root stays
   index-only (same rule as the root docs).

Payoff: a newcomer's first hour reads `basics/` in order; a contributor
adding a subsystem knows the shelf immediately; `just examples` gains a
category filter (`just examples-perf`) for free by path prefix.

## 4. Standardize the CHANGELOG

Verified state: entries are freeform labels (`Fixes:`, `Features:`,
`Performance:`, `Additions:`, `Documentations:`, `Examples:`), and one stray
conversational heading exists (`## Image binding (your followup 2, answered)`,
line 212) that belongs to no version.

Suggestion (small, enforceable by review):

- Keep the freeform labels but canonize the set: `Features:`, `Fixes:`,
  `Performance:`, `Docs:`, `Examples:` (drop `Additions:` vs `Features:`
  ambiguity; `Documentations:` → `Docs:`).
- Every API-visible change gets a bullet naming the Lua surface verbatim
  (`gfx.buffer` staging overload) — the changelog is the release-notes source
  and the API history.
- Fold the stray heading into v2.4.x's entries at next release prep; add a
  release-prep step to the existing 10-step list: "grep CHANGELOG for
  headings that do not start with `## v`".
- Consider a `[workflows]` label for CI-only changes so they stop mixing
  into user-facing sections (the changelog states it is dev-facing-only —
  keep that promise).

## 5. Lock in terminology with a glossary

The fork already did a "terminology sweep" for live reload (the commit is in
history) — but the agreed terms live nowhere as a list. Terms that deserve
locking (each with its one-line definition, as used in README_DEV and the
reload docs): **live reload** vs **hard reset (F5)**, **module identity**,
**rewire**, **reload seam**, **compile gate**, **DrawScope**, **game
render target**, **pixel-perfect scale**, **flavor** (lua55/luajit), **stub
target** (GL-free build), **smoke**, **dev/release build**, **game_id**,
**bus** (once audio lands).

Suggestion: `docs/0010-glossary.md` (or a README_DEV appendix) + one rule in
`0001-workflow-standards.md` step 5: new terms are added there on the same commit
that introduces them. Payoff: docs, patches, and reviews stop re-litigating
words ("rewire" vs "merge" vs "re-run" describe three different steps today).

## 6. Start decision records

The engine has made several costly, correct decisions that exist only as
scattered comments: GL 4.3 desktop default (the sola fork change), the
immediate-mode renderer (no draw list), the 11-action input bitmask, module
identity across reloads, panic=unwind on Windows, the vendored LuaJIT. Each
is one `docs/90NN-*.md` page: context, choice, why, what would change our
mind. The first four are already half-written inside
`0100-gpu-improvements.md`/`README_DEV.md` — recording them costs an hour each
and prevents the next contributor from re-proposing a draw list (a recurring
temptation, see `0002-future-features.md` rejected alternatives).

## 7. Declare API stability tiers and a deprecation policy

The fork's Lua API is the product. As it grows past ~150 functions, games
need to know what they can rely on:

| Tier | Meaning | Where used |
| --- | --- | --- |
| **Stable** | Breaking only at a major version, with a migration note | Everything in the README cheatsheet today |
| **Beta** | Additive; signatures may gain optional args; a version of soak before Stable | New subsystems from `0002-future-features.md` in their first release |
| **Internal** | Not for games; may change any release | `__usagi_tick`, registry internals |

Mechanics: tier marked in the meta stub header (`---@stability stable`) and
in the README section; **deprecation = doc + stub comment + one release of
console warning** (the `_config()` deprecation is the precedent — it is
annotated, warned at resolve time, and still works). Rule of thumb recorded
in one place: optional trailing args are the only allowed signature change
(the save-slots design in `0003-implementation-plan.md` follows it deliberately).

## 8. Publish a module ownership map

One table (in README_DEV or `docs/0011-module-map.md`) that a contributor can
scan in ten seconds:

| Domain | Lua surface | Rust files | Meta stub | Examples | Tests |
| --- | --- | --- | --- | --- | --- |
| gfx | `gfx` | `core/api/gfx/*` | `meta/gfx.lua` | `spr`, `shapes`, `batching`, ... | `api/tests/batch.rs`, ... |
| input | `input` | `core/input/*`, `core/api/input.rs` | `meta/input.lua` | `input_test`, `touch` | `input/tests/*` |
| reload | — | `core/assets/script.rs`, `session/reload.rs` | — | `live_reload_demo` | `core/assets/tests.rs` |
| ... | | | | | |

Payoff: every feature's "which files does this touch" question stops
requiring an archaeology session; it doubles as the onboarding tour. Keep it
generated or hand-checked with `just api-check` (section 1) so it cannot rot.

## 9. Automation-friendly house style

Not a tooling push — a set of small conventions that make every future
automation (linters, codegen, CI checks, assistant-assisted work) reliable,
with humans still first-class:

1. **Stable paths.** Root docs, `meta/`, `runtime/`, `examples/<category>/`,
   `docs/NNNN-` — paths that scripts can hardcode because they are promised
   not to shuffle (enforced by the policies in sections 3 and
   0005-documentation-map.md).
2. **One grep away.** Every API function is findable by grepping its stub
   (`function gfx.sspr_batch`) — keep the stub signature line the canonical
   spelling so codegen/`api-check` can parse them mechanically.
3. **Machine-readable metadata where it wants to live.** The meta stubs
   already carry versions and doc comments — that is the right home for
   stability tiers too (section 7). Avoid a parallel config until a tool
   demands it.
4. **Checklist-shaped rules.** `0001-workflow-standards.md`'s pre-ship checklist is
   deliberately tickable; new rules join it as checklist items, not prose —
   the same style a contributor or an assistant can both execute verbatim.
5. **Prove-by-command.** Review culture already expects pasted command output;
   keep it — it is what makes "all green" auditable after the fact.
6. **The `USAGI.md` copy.** `usagi init` snapshots the docs into projects;
   when README grows the planning-doc pointers, a `usagi refresh` note
   belongs in the release checklist so shipped copies do not silently rot.

## 10. Small wins worth doing this quarter

Ranked by effort-to-payoff:

1. `just api-check` (section 1) — one day, kills the API-drift class forever.
2. CI `examples` job with llvmpipe (section 2) — one afternoon, makes the
   smoke discipline a machine gate.
3. `docs/` migration + examples restructure (sections 3 and
   0005-documentation-map.md) — one commit each, mostly `git mv`.
4. CHANGELOG canonization + stray-heading fix (section 4) — thirty minutes.
5. Glossary + first four decision records (sections 5–6) — two hours total,
   using content that already exists in README_DEV and the GPU docs.
6. Stability tiers in meta headers (section 7) — an hour now, priceless once
   third-party games exist (the fork already ships external games:
   Bomberfrog, SokoWorld are referenced in README).
7. Module ownership map (section 8) — half a day, update on feature landings
   (a WORKFLOW_STANDARDS checklist line, not a hope).

The thread through all ten: the repo's bottleneck is no longer code — checks
are green and the engine ships — it is **memory**. Everything above converts
a thing one maintainer remembers into a thing the repository states.
