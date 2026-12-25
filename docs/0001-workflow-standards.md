# Workflow Standards

Status: Active - Devs, Maintainers. Last reviewed: v2.4.1

*(Codified workflow standards; companion to `DEVELOPING.md`, which owns the build/test/release mechanics. 
This file owns the order of operations and the easily-missed items. Written to be
followed verbatim, by any contributor working alone or with tooling
assistance — every step is human-checkable.)*

When this file and `DEVELOPING.md` disagree, `DEVELOPING.md` wins; update and fix this one.

## Contents

- [The pipeline](#the-pipeline)
- [Step 1 — Feature analysis](#step-1--feature-analysis)
- [Step 2 — Platform gates](#step-2--platform-gates)
- [Step 3 — Lua code and examples](#step-3--lua-code-and-examples)
- [Step 4 — Tests](#step-4--tests)
- [Step 5 — Docs maintenance](#step-5--docs-maintenance)
- [The easily-missed list](#the-easily-missed-list)
- [Back-and-forth discipline](#back-and-forth-discipline)
- [The pre-ship checklist](#the-pre-ship-checklist)

## The pipeline

```
Feature Analysis  ->  Platform Gates  ->  Lua Code (examples/)  ->  Tests  ->  Docs
     (design)           (compat)            (prove it runs)      (prove it holds)  (record it)
```

No step starts before the previous one produced its artifact. A feature that
cannot show all five artifacts is not done.

## Step 1 — Feature analysis

Before writing any code:

1. **Grep the API first.** The engine has shipped more than people remember.
   Check, in this order: `meta/*.lua` (the API contract), the README
   cheatsheet, `runtime/*.lua` (pure-Lua helpers already embedded globally),
   `examples/` (a pattern may already be demonstrated — `ui/localization/`,
   `systems/scene_switching/`, `input/mouse_physics/`, `games/waypoint/` teach
   patterns that are deliberately *not* engine APIs), and `src/core/api/` (registration site).
2. **Classify before building.** Subsystem (new global) vs Extension
   (additive on an existing module) vs Pure Lua (`runtime/`) vs Engine
   (`src/core/`|`features/`) vs Deferred (needs evidence) vs Out of scope
   (write down the reason). See `0002-future-features.md` for the working
   vocabulary — reuse it so verdicts stay comparable.
3. **Design the Lua surface first, in Lua.** Sketch the calls a game writes
   *before* any Rust. If the sketch is more than one cheatsheet screen, split
   the feature.
4. **Name the no-caller kills.** A feature without a concrete game call-site
   gets deferred, not built. (House rule proven by the GPU docs: engine APIs
   ship with their user.)
5. **State the invariants touched.** If the plan touches the draw path, the
   reload seam, input bitmasks, or session drop order, name them explicitly
   in the plan (see `README_DEV.md "Critical Invariants"`).

## Step 2 — Platform gates

Before the first commit of a feature, write down its matrix — then make the
code honor it:

| Gate | Requirement |
| --- | --- |
| Lua flavors | `lua55` (default) **and** `luajit` (`--no-default-features --features luajit`). No `if _VERSION` without a test for both. |
| Platforms | Windows (MSVC), Linux, macOS, Android, web. Anything platform-limited uses the `gpu_caps` pattern: probe, report, catchable error naming the fallback. Enhancement-only features may return `false` instead of raising — say so in the stub doc. |
| GPU tiers | `gl43` / `gl33` / `gles2` / `webgl2` — check `gfx.gpu_caps().backend` behavior; stub targets must compile GL-free. |
| Layers | `core` never imports `session`/`features`/`cli`; `features` never imports `session` (`just layers` enforces). |
| Error path | Every Lua-facing Rust callback validates through `core/lua/wrap.rs` — never return `Err` across a Lua frame (Windows MSVC abort). |
| Reload | Mutable engine/Lua state survives live reload or documents that it resets. Never half-apply a reload. |
| Export | No dev-only path may ship in release exports (captures, console, profiler follow the dev-gate discipline). |

## Step 3 — Lua code and examples

1. **Every feature ships a runnable example** under `examples/<category>/<name>/`, added
   to the `examples` recipe in the `justfile` in the same patch (`just
   examples` must stay green).
2. **Example house rules** (what reviewers check first):
   - Mutable state in a capitalized global (`State = State or {}`), grown
     with `State.x = State.x or default`; top-level side effects minimal and
     reload-safe; store **keys, not closures**, whenever a value must survive
     live reload.
   - Loads (`usagi.read_json`/`read_text`) at chunk top level so live reload
     re-reads them.
   - Reads `input.mapping_for()` for control hints; uses `gfx.COLOR_*`
     constants; 1-based indexing everywhere.
   - A header comment naming what the example teaches and the APIs it uses.
   - GPU-dependent examples branch on `gfx.gpu_caps()` with a CPU fallback,
     and take a smoke env var (`USAGI_<NAME>_SMOKE=1` runs N frames, probes
     pixels via `gfx.get_px`, exits nonzero on failure).
3. **Lua style** per `DEVELOPING.md "### Lua style"`: `snake_case` locals,
   `SCREAMING_SNAKE_CASE` constants, `Capitalized` cross-frame globals;
   no `loadfile`/`dofile`/`io` in game code (breaks exports); compound
   assignment (`+=`) is preprocessor sugar — remember its limits.
4. **API surface hygiene**: new global = new `meta/<domain>.lua` stub file
   (`---@meta`, one class, doc comments on every function); new field/function
   = extend the owning stub; bump the stub's version header when semantics
   change.

## Step 4 — Tests

1. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo    test`. This is the floor, not the ceiling. `just ok` (optional but not required) — layers check
2. Both flavors: `cargo test` **and**
   `cargo test --no-default-features --features luajit`.
3. Headless coverage for anything with frame behavior (the
   `src/core/assets/tests.rs` pattern drives a real example folder without a
   window — drive the new example the same way).
4. Raster probes for draw-path changes (`gfx.get_px` on a tiny canvas);
   smoke env var green for GPU-adjacent work (the llvmpipe recipe in
   `DEVELOPING.md "GPU Compute Internals"`).
5. Android-adjacent diffs: `cargo check --target aarch64-linux-android`
   before push.
6. `just examples` — the full example sweep, including the new example.
7. **Regression honesty:** (this only applies whenever some reports an issue that
   a feature has got worse in the patch)
   run the *existing* examples and at least one real
   game project against the change before calling it an improvement. An
   improvement that breaks a previously-working game is a regression —
   fix it or scope it, never ship it as-is. (This rule exists because the
   live-reload improvements shipped nil-arithmetic regressions into
   be-the-bullet once; the fix and the re-check protocol live in the
   reload-seam tests now.)

## Step 5 — Docs maintenance

The standing checklist from `DEVELOPING.md "Adding New Functions and
Constants"`, made explicit — **all six or the feature is not done**:

| # | Artifact | Where |
| --- | --- | --- |
| 1 | Cheatsheet row + user-facing section | `README.md` |
| 2 | Architecture note (if engine-side) | `README_DEV.md` |
| 3 | Meta stubs | `meta/<domain>.lua` |
| 4 | CHANGELOG entry | `CHANGELOG.md` |
| 5 | Shim registry row (T1 record only — shim CODE is its own workflow, not required here) | the shim's doc (`docs/0115-shim-love2d.md` / `docs/0116-shim-pico8.md`; rules in `docs/0113-shim-maintenance.md`) |
| 6 | Example exercising the feature | `examples/<category>/<name>/` + `justfile` |

Plus: docs are `deno fmt`-formatted (not CI-enforced — run `just fmt`);
TOC in any doc longer than a screen; no emoji; **one home per fact** (the
user-facing answer lives in README; the deep dive lives in its own doc that
README links once — never duplicate whole sections); when docs are
reorganized, follow `0005-documentation-map.md`.

## The easily-missed list

The items below are the ones that actually get missed. Check them even when
the change feels small:

- [ ] meta stub updated in the **domain file that owns the table** (not always `meta/usagi.lua`)
- [ ] shim surface changed? one registry row recorded in the shim's doc (0113 T1) — the shim code itself is decoupled and follows its own workflow
- [ ] `justfile` `examples` recipe includes the new example
- [ ] `examples/android/main.lua` probe extended for the new API surface
- [ ] Both flavor builds compile the new code (no accidental `lua55`-only syntax)
- [ ] `wrap.rs` validation on every new Lua-facing Rust callback
- [ ] Platform matrix row written down next to the feature's README section
- [ ] `gpu_caps()` fallback path exists for anything touching the GPU
- [ ] Reload seam considered: does the feature hold state? does it reset cleanly on F5?
- [ ] CHANGELOG entry written in the current release's section
- [ ] `USAGI.md` (the copy shipped into new projects by `usagi init`) regenerated if README changed (`usagi refresh` / release prep)

## Back-and-forth discipline

How multi-round changes stay coherent:

1. **Base every patch on real upstream** (`rlyrvra/usagi` @ the live branch),
   delivered as `git format-patch` series — never a tarball of diffs against
   memory.
2. **One feature per series**, ordered: engine commit → tests+example → docs.
   The cover letter names the invariants touched (Step 1 item 5).
3. **Verify, then claim.** Every "works" statement is backed by the command
   that proves it (paste the run). "All green" means the checklist above ran
   in this session, not that it ran at some point.
4. **Small complete changes.** A minimal change that fully ships (code +
   gates + docs) beats a broad change that lands half-wired. If it grew,
   split the series, don't shrink the checklist.
5. **Say what you didn't do.** Series end with a 1–2 line note: known limits,
   skipped platforms, follow-ups. Unstated gaps are treated as bugs; stated
   ones are treated as scope.
6. **Disagreements get written down.** When a review round reverses a
   decision, the loser of the argument still gets a doc paragraph (the
   recorded-rejection pattern from `0002-future-features.md "Out of scope"`) so
   the same debate is not re-held every quarter.

## The pre-ship checklist

```
[ ] Step 1 artifact: verdict + Lua surface sketch + invariants named
[ ] Step 2 artifact: platform/flavor matrix written, gates honored in code
[ ] Step 3 artifact: example in examples/, justfile updated, reload-safe
[ ] Step 4 artifact: just ok (both flavors), headless tests, probes, examples sweep
[ ] Step 5 artifact: README / README_DEV / meta / CHANGELOG / shim-registry-row / example
[ ] Series: format-patch, one feature, cover letter with invariants
[ ] Closing note: limits + follow-ups stated
[ ] Regression notes: (if applicable)
```
