# 0122 · The Ordered-Queue Corruption: Stale Cross-Kind Run Entries

Status: Active · Ships in v3.3.7 · Series `3_3_7`

## The field report

kwak-survivors `feature` on the v3.3.6 release build: **frame corruptions
whenever a frame had a texture bind** (the per-second frame summary's
`binds` counter non-zero) — "It's just supposed to be a line not cover
the screen." The visual: thick colored bars at stale angles smeared
across the whole scene, sometimes the full content of a baked strip
(`dfx_reality_cut_1.png`, a 2044×108 frame strip) stretched across the
screen. The same build on the same machine was clean whenever a frame
touched a single texture archetype.

## The decode (sandbox-reproduced, not inferred)

Reproduced under Xvfb + llvmpipe with a harness that interleaves baked
reality cuts (atlas strips) and procedural ones (thick stacked lines)
every 0.1 s. Frame capture + a per-entry dump of the batch queue at the
failure moment showed the whole chain:

**1. The trigger — a pooled run shell's `o.e` outlives its kind.**
`gfx_batch` v1.3's ordered merge queue pools the per-run entry shells
for the session ("steady state allocates nothing"). A shell's `o.e`
list retained the PREVIOUS life's entries: a `circ_fill` life writes
5-field entries, a later `line_ex` life on the SAME shell writes
7-field entries over the first few — the dump showed
`kind=line_ex o.n=3 #o.e=16` with entries 4..16 still holding
circ-shaped rows (`{x, y, r, c, a}` — nil at fields 6/7).

**2. The engine reads the WHOLE list.** The `*_batch` fns walk
`entries.raw_len()` — the game queued 3 lines, the engine drew 16
entries: the stale ones rasterized at their old coordinates every
frame (the giant bars), and any stale entry missing a required field
raised `error converting Lua nil to i32` inside `gfx.lines_ex`.

**3. The amplifier — a mid-drain abort tears the queue permanently.**
That error aborted `B.flush()` mid-loop: entries before the failure
were freed (`order[i] = nil`), `n_order` kept standing, and the freed
shells landed in `order_free[1..k]` — but `order_append` only pops
`order_free[n_order + 1]`, so positions `1..k` stayed nil forever.
Every later flush died at `order[1]`, `n_order` climbed unbounded
(28 → 56 → 83 → … → 375 in a 30 s run), and batched drawing went
permanently dead while stale sprite groups held buffers the recycling
pools re-handed out — wrong-signature sprites at wrong positions.

**Why "when there is a bind":** binds happen exactly when a frame
interleaves texture archetypes (root sheet + atlas pages), which is
exactly when prim runs and sprite groups interleave and shells cycle
kinds every frame. Single-archetype frames never split runs.

## The fixes (both layers)

### Game — `gfx_batch` v1.3.1 (kwak-survivors)

- **Exact per-run lists**: at each new run, the shell's previous-life
  entries retire into a per-shell pool (`o.pool`); continuations pop
  from the pool before allocating. `#o.e == o.n` for every run, every
  frame — the engine's `raw_len` read sees exactly what the game
  queued. Zero steady-state allocation (the entry tables are reused,
  satisfying the v1.3 GC contract).
- **A total drain**: the flush loop emits each entry through a
  module-level `emit_one` under `pcall` — an engine-side draw error
  logs once per flush and the drain CONTINUES. A failed draw can never
  tear the queue again.

### Engine — diagnosable batch-entry errors (v3.3.7)

The field report surfaced only mlua's bare conversion message — no gfx
fn, no entry index, no field. Every batch entry read in `shape.rs` and
`paths.rs` now goes through `fe`/`fe_entry`/`fe_err`
(`core/api/gfx/mod.rs`), so the same dirty list errors as
`gfx.lines_ex: entry 2 field 6: converting Lua nil to i32 (...)` — the
log alone pins the offending game-side list. Behavior is unchanged
(still a catchable Lua error); locked by four unit tests on the
helpers.

## Why the named-image atlas is not implicated

The same harness with `sprite_atlas = false` corrupted identically
(the exact pre-atlas GPU shape), and the baked-only harness (no
procedural interleaves) drew clean atlas sub-rects. The atlas packs,
offsets and binds correctly; v1.3's queue is what handed it dirty
lists. No atlas change in this series.

## Verification

- Xvfb + llvmpipe, kwak-survivors full mix (baked + procedural reality
  cuts + explosions + shocks + threat breaks): before = corrupt frames
  + `order[i] nil` errors + climbing n_order; after = zero errors,
  coherent frames, both flavors.
- `cargo fmt --check`, `clippy --all-targets -- -D warnings`, 945 tests
  (lua55) + 946 (luajit) green. DANDELION/GPU/PETRI smokes PASS;
  GPUPART-SMOKE FAIL is pre-existing on pristine v3.3.6 (identical
  output before and after — llvmpipe capability branch in that
  example, not this series).

## Deliberately unchanged

- `be-the-bullet`'s `gfx_batch` (v1.2 shape): per-kind entry pools and
  a fully-trimmed module-level list — structurally immune.
- The engine's batch fns still error on dirty lists (the contract is
  "the caller passes an exact list"); they just name the evidence now.
- `draw.rs`'s two table-backed sprite batches (`sspr_batch`,
  `img_sspr_batch`) read flat position lists, not entry tables — out
  of this series' scope.
