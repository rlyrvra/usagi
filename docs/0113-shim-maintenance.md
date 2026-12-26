# Shim Maintenance — the Registry, the Triggers, the Workflow

Status: Active - Maintainers. Last reviewed: v3.2.0

Base: `rlyrvra/usagi@feature` = v3.1.0 (`67830bc`). Verified against the
cloned tree at that commit; every file/line claim below was checked against
it. Companion docs: the shimming-feature design lives in
`0114-shim-package-architecture.md`; each shim has its own doc
(`0115-shim-love2d.md`, `0116-shim-pico8.md`, `0105-impactjs-shim.md`).

## Contents

- [Why this doc exists (the decoupling)](#why-this-doc-exists-the-decoupling)
- [What counts as a shim](#what-counts-as-a-shim)
- [The registry](#the-registry)
- [Per-shim docs (centralization rule)](#per-shim-docs-centralization-rule)
- [Maintenance triggers](#maintenance-triggers)
- [The maintenance workflow](#the-maintenance-workflow)
- [SHIM-SEMVER (per-shim version protocol)](#shim-semver-per-shim-version-protocol)
- [The API registry format](#the-api-registry-format)
- [The packed-shim update path](#the-packed-shim-update-path)
- [What this doc does not own](#what-this-doc-does-not-own)
- [What would change our mind](#what-would-change-our-mind)

## Why this doc exists (the decoupling)

Shim maintenance is its own workflow. It is NOT part of the main engine
pipeline in `0001-workflow-standards.md`, and it is not a required artifact
of an engine feature. The old coupling — 0001 step 5 row "Loveify shim stub
(no-op acceptable; note it)" and the easily-missed item "loveify shim
touched" — required every engine change to carry a shim diff in the same
series. That coupling is removed (recorded in the 0001 edit that lands with
this doc): an engine commit no longer owes a shim change, and a shim update
no longer has to ride an engine commit.

The reasoning:

1. **Different cadence.** The engine ships API on every feature cycle; the
   shims lag deliberately (a shim that chased every engine commit would
   never stabilize). The registry below is the mechanism that keeps the lag
   visible instead of silent.
2. **Different audience.** Engine work is `src/` + `meta/` + README work by
   the engine dev. Shim work is Lua-only, runs on a foreign runtime
   (Love2D, Pico-8 habits, ImpactJS), and is verified with that runtime's
   tools (`love .`, a cart, a browser) — not with `cargo test`.
3. **Different failure mode.** A shim regression does not break the engine
   or the examples sweep; it breaks a *ported game* the engine cannot see.
   So shim verification is defined per shim (see the workflow section), and
   the decoupled workflow states it explicitly instead of inheriting the
   engine's gates.

What the decoupling does NOT mean: shims may silently rot. The registry is
Active, the triggers below fire on the same commit that causes them, and
0001 step 1 (grep the API first) still points at the registry so an engine
author *sees* the shim surface before adding to it. Decoupled ≠ unwatched.

## What counts as a shim

A **shim** is a Lua package that hosts one API surface on top of another
runtime, in either direction:

| Direction | Meaning | Example |
| --- | --- | --- |
| **outbound** | Usagi's API re-hosted on a foreign runtime, so a Usagi project runs outside the engine. | the Love2D shim (`examples/shims/loveify/`): `gfx.*`, `input.*`, `sfx.*` … implemented over `love.*` |
| **inbound** | A foreign engine's API hosted on the usagi surface, so muscle memory / source from that engine carries over inside Usagi. | `examples/shims/pico8/pico8.lua` (`require "pico8"` installs `spr`, `rectfill`, `btn`, …), `examples/impactjs/ig_shim.lua` (`ig.*`) |

Not shims, and deliberately out of this doc's scope:

- `examples/shims/transpile/` — language-to-Lua transpilers (Fennel,
  MoonScript, Teal, TypeScript, Yuescript). They translate *source text*,
  not API surfaces; they have no runtime state to maintain and no API
  registry to keep. If one grows an API-facing part, it graduates into a
  shim doc at that point.
- `runtime/*.lua` engine subsystems (timer, tween, anim, …) — those are
  engine-owned, shipped inside the engine, and maintained by the main
  workflow. A shim *copies* them (the "ported verbatim" pattern) but the
  copy's lifecycle is the shim's, not theirs.
- The wasm/JS shim in `src/core/persistence/save.rs` (the localStorage
  bridge) — Rust-side platform glue, not a Lua API surface.

## The registry

The registry is the single list of every shim the fork tracks. Status uses
the docs lifecycle (`0005-documentation-map.md`): **Active** = maintained on
every relevant change; **Semi-Active** = maintained only when a trigger hits
or a maintainer pushes it back into relevance.

| Shim | Direction | Target runtime | Source dir | Shim version | Status | Own doc |
| --- | --- | --- | --- | --- | --- | --- |
| loveify (Usagi → Love2D) | outbound | Love2D 11.5 / LuaJIT | `examples/shims/loveify/` | v3.1.1 (package: core + 29 domains + compat, `target.json` tables) | **Active** — the graduation pathway; highest priority | `0115-shim-love2d.md` |
| pico8 (Pico-8 → usagi) | inbound | usagi engine itself | `examples/shims/pico8/` | v1.0.0 (package: core + 5 domains, `target.json`) | Semi-Active | `0116-shim-pico8.md` |
| impactjs (Impact → usagi) | inbound | usagi engine itself | `examples/impactjs/` | unversioned (see 0105) | Semi-Active | `0105-impactjs-shim.md` + `0106-impactjs-parity.md` |
| *(future targets)* | outbound | any runtime with a Lua story | `examples/shims/<target>/` | — | Semi-Active on creation | created with the shim |

Notes:

- **Love2D is Active** because it is the mature, genuine pathway for Usagi
  Engine "graduation": a game that outgrows the engine's fixed-resolution,
  engine-managed model can move onto Love2D and keep its codebase. That
  pathway is a product feature, not an experiment, so its doc and its shim
  are maintained on the Active cadence.
- **Everything else is minor priority (Semi-Active)** — maintained only when
  referenced. Semi-Active does not mean abandoned; it means no maintenance
  obligation outside its triggers.
- The shim version column is the version of the *shim package itself*
  (SHIM-SEMVER below), independent of the engine version it was last
  verified against (recorded in each shim doc's header `Base:` line).

## Per-shim docs (centralization rule)

Every shim has exactly one doc that centralizes everything known about it:

1. **Identity** — direction, target runtime (+ version), source dir,
   package name, priority/status and why.
2. **The supported API registry** — the full API surface the shim provides,
   per domain, with a status per entry (real port / documented stub / no-op
   / not shimmed) and the shim semver that introduced it (see [The API
   registry format](#the-api-registry-format)).
3. **Semantic notes** — behaviors preserved, behaviors dropped, the
   engine-managed features deliberately not shimmed.
4. **Known gaps and caveats** — the honest list.
5. **Maintenance history** — the SHIM-SEMVER log, newest first.
6. **Verification recipe** — how a maintainer proves the shim still works
   for its target (the shim-equivalent of `cargo test`).

The house rules apply with one sharpening: **one home per fact** means the
per-shim doc is the home of every shim fact. Example-directory READMEs
(`examples/shims/loveify/README.md`) keep the *usage* quick-start (how to
run it) and link down to the shim doc for facts — no table is duplicated in
both places. When a fact changes, it changes in the shim doc on the same
commit as the shim code (same discipline as meta stubs), and the example
README's link still holds.

Doc lifecycle per shim:

- The loveify doc (0115) is **Active**: touched on the same commit as any
  `usagi_shim` change, reviewed on every engine release for drift.
- Every other shim doc is **Semi-Active**: touched when a trigger below
  fires for that shim, or when a maintainer explicitly revives the shim.
  Nothing else owes them an update.

## Maintenance triggers

A shim-maintenance round is fired by exactly these events. Anything else
does not require touching a shim.

| # | Trigger | Fires on | What must happen | Which shims |
| --- | --- | --- | --- | --- |
| T1 | An engine API lands or changes semantics (new function, changed signature, changed behavior, removed function) | the engine commit itself (detection: 0001 step 1 greps the registry; the commit message names the touched surface) | the affected shim doc's registry rows update (status + notes + since-version); code update is per-shim priority: loveify ships it, others record it as pending | loveify (Active: code + doc now); others (doc-only row, code deferred) |
| T2 | A bug report against a shim (ported game misbehaves on the target runtime) | the report | fix on the shim's own cadence; registry row + SHIM-SEMVER log entry in the same commit | the reported shim |
| T3 | The target runtime moves (new Love2D major, LuaJIT 2.1 → 2.1 rolling, usagi's Lua version bump) | the target's release note reaches a maintainer | re-verify the shim against the new target; update the doc's identity section; SHIM-SEMVER MINOR (verified-against bump) or MAJOR (breaking) | that shim |
| T4 | The compat layer changes (`lib/compat.lua`, shared by outbound shim packages) | the compat commit | every outbound shim doc notes the compat version bump; the packing feature ships the new compat on the next build | all outbound |
| T5 | The shimming feature itself changes (scanner, packing, manifest, CLI contract) | the feature commit | 0114 updates + each affected shim doc's "packing" section | all |
| T6 | A maintainer deliberately revives a Semi-Active shim | the maintainer says so | flip the doc to Active (or keep Semi-Active with a note), run the full workflow below | that shim |

T1 is the one the old coupling tried to solve by force. The decoupled
version: the engine commit *records* the surface change (a one-line registry
row update is the only shim-adjacent artifact an engine commit owes), and
the shim *code* follows per-shim priority. For loveify that is the same
commit in practice (Active cadence); for Semi-Active shims it is a pending
row, not a debt silently accumulating in someone's memory — it accumulates
in the doc, which is the point of centralization.

## The maintenance workflow

A shim round runs this pipeline. It mirrors 0001's shape (analyze, change,
verify, record) but every artifact is shim-local:

```
Trigger  ->  Registry check  ->  Shim change (Lua)  ->  Target-runtime verify  ->  Doc + semver  ->  Pack (outbound only)
(recorded)   (0113/0115)        (examples/shims/...)    (love . / cart / ...)        (own doc)         (usagi shim ...)
```

1. **Registry check.** Open the shim's doc; confirm the trigger's rows are
   the ones you're about to change; confirm no other pending row already
   covers the work (T1 rows may have accumulated).
2. **Shim change.** Lua only, inside the shim's source dir. No `src/`
   changes in a shim round — if the fix needs engine code, that is an
   engine round (0001 pipeline) plus a shim round.
3. **Target-runtime verify.** The shim's own doc names the recipe. For
   loveify today: regenerate the notetris port (`just loveify`) and run it
   with `love examples/shims/loveify/notetris` (the recipe exists in the
   `justfile`, `loveify:` recipe). A shim round that cannot show a
   target-runtime verification says so in its closing note (the same
   honesty rule as 0001 step 4).
4. **Doc + semver.** Registry rows, gap list, and the SHIM-SEMVER log entry
   land in the same commit as the code. The shim's doc header
   `Last reviewed:` bumps.
5. **Pack** (outbound shims only): re-run the packing feature so the next
   user build picks the change up (the packed-shim update path below).
   For Semi-Active outbound shims this step is deferred with the doc note.

Flavor note (outbound, Love2D): the shim targets LuaJIT, so the engine's
two-flavor rule applies inversely — shim Lua must *parse* under LuaJIT and
may not use Lua 5.3+ operator syntax except inside `lib/compat.lua`'s
version-gated chunks. That is the shim-local version of 0001's "no
accidental lua55-only syntax".

## SHIM-SEMVER (per-shim version protocol)

Each shim version is its own semver, bumped per the change class — so a
user's packed shim can be diffed and updated safely by the manifest check
(0114):

| Bump | Class | Examples |
| --- | --- | --- |
| **MAJOR** | The API surface the shim presents breaks: a function the registry lists as supported changes signature or semantics beyond the engine's own change, a supported function is dropped to stub/no-op, the packed package layout changes shape, the minimum target runtime version moves. | "usagi_shim drops the `gfx.shader_chain` last-pass approximation"; "packed layout gains the `domains/` folder" (one-time, at the 0114 migration) |
| **MINOR** | New supported surface, or a stub graduates to a real port, or a verified-against target bump, or compat-layer adoption. | "timer stubs become a real port pumped from `love.update`"; "verified against Love2D 11.5"; "compat.lua v1 adopted" |
| **PATCH** | Bug fixes to already-supported behavior, doc-only corrections, the scanner's false-positive fixes. | "Nintendo pad detector gains a name"; "`usagi.save` slot-key edge case" |

Rules:

- The shim version lives in the shim's manifest (0114) and in the shim
  doc's identity section — those two must agree at all times.
- The **engine version is not the shim version.** The doc's `Base:` line
  records the engine the shim was last verified against; the registry's
  shim-version column records the shim package version. A shim can be
  v2.19 while the engine is v3.2.0.
- The per-shim doc's maintenance history is the changelog for these bumps —
  newest first, one row per bump, naming the trigger (T1–T6).

## The API registry format

Every per-shim doc holds its API registry as one table per domain, with
exactly these columns (see 0115 for the filled love2d example):

| Column | Meaning |
| --- | --- |
| Function | the shim-presented name (`gfx.rect_fill`) |
| Status | `real` (implemented on the target runtime) / `stub` (exists, validates args, does not act — the documented no-op policy) / `no-op` (accepted and ignored; compute/GPU family) / `not shimmed` (absent; ported code must strip it) |
| Since | the shim semver that introduced the current status |
| Notes | semantic deltas vs the engine, one line |

Baseline rule: the fork did not historically record per-function shim
versions, so everything present at the registry's adoption is recorded
`≤ v2.18` (the loveify monolith's version at adoption) — meaning "present
at baseline, exact introduction unknown". The 0114 migration re-homed that
same function set as shim v3.0.0 (the packed package) without changing it;
the `≤ v2.18` rows stay as history. From the adoption commit forward,
`Since` is exact: a new row always names the SHIM-SEMVER that shipped it,
and a status change bumps the row's `Since` too. The registry is the
contract the packing scanner checks against (0114): a function in the
registry is packable; a function absent from the registry must not pack.

Registry hygiene:

- New engine API (T1) adds a row with status `not shimmed` + pending note
  for Semi-Active shims, or the real row for loveify.
- A status change rewrites the row in place; the history lives in the doc's
  maintenance log, not in superseded rows.
- The registry lists the shim-presented surface, never the engine's
  internal names for it.

## The packed-shim update path

Outbound shims reach end users as a **packed shim package** inside their
project (the 0114 design). Maintenance flows to users through re-running
the packer, never through editing a user's game:

```
maintainer edits examples/shims/loveify/...   ->  cargo build (include!)
  ->  user re-runs: usagi shim loveify <project>
        ->  packer reads the project's usagi_shim/manifest.json
        ->  version check: packed shim version < available shim version
              -> repack ONLY the shim package tree (create + overwrite inside usagi_shim/),
                 never touch game files, never delete anything
        ->  report: old vX -> new vY, domains re-scanned, guide re-emitted
```

The guard rules (binding on any implementation, see 0114 §10):

1. The packer may **create** files and **overwrite** files *inside the
   shim package tree* (`usagi_shim/`, `lib/compat.lua`,
   `syntax_conversion.md`, manifest).
2. It may never delete, move, or rewrite anything outside that tree. The
   user's game code, `main.lua`, and assets are read-only to the packer.
3. If a packed shim is present and its version is >= the available version,
   the run is a no-op that reports "shim is current" (plus the scan
   summary) — idempotent.
4. If the user has *edited* their packed shim (a version marker mismatch or
   a user-edit marker in the manifest), the packer refuses to overwrite and
   prints the diff route instead ("you own the shim" contract from the
   example README) — unless an explicit opt-in flag says otherwise.

This path is why SHIM-SEMVER exists: the version check is the update
mechanism, and honest semver is what makes the check trustworthy.

## What this doc does not own

- The packing/scanner/manifest design — `0114-shim-package-architecture.md`.
- Any per-shim fact — the per-shim docs (0115, 0116, 0105).
- The engine workflow that T1 fires from — `0001-workflow-standards.md`
  (this doc is referenced there; it does not reference 0001's pipeline as
  an obligation).
- Transpilers under `examples/shims/transpile/` — explicitly out of scope
  (see "What counts as a shim").

## What would change our mind

- If decoupled registry rows pile up pending for a Semi-Active shim across
  two or more engine releases without anyone recording them (the doc is the
  detection mechanism — check it when the doc is next touched), the trigger
  model is too soft for that shim: flip it to a seasonal mandatory review
  instead of trigger-only.
- If the packing feature's manifest check proves able to carry per-function
  coverage (not just version), the per-shim registry could move into the
  shim's own manifest and the docs would summarize instead of duplicating
  it — the one-home-per-fact rule would move the home, not delete the fact.
- If a second outbound target lands and the per-target logistics diverge
  badly (assets, callbacks, config), split the 0114 workflow per target and
  keep only the shared contract here.
