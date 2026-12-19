# Decision 9001 — Live Reload Keeps Module Identity

Status: Accepted - Maintainers. Last reviewed: v2.4.1

## Context

A save-triggered live reload re-runs the entry chunk and every module it
requires. The naive semantics — drop `package.loaded`, re-run, cache what
the re-run returns — silently breaks running games: every object created
before the save (an enemy spawned last frame, a closure captured in a
callback) still points at the OLD module table, while the re-run chunk's
own closures close over the NEW table it built. Editing a method then does
nothing for pre-save objects; editing a runtime field (`M.TICK = 3`) writes
to an orphan nobody reads. Both were observed live (permanent `nil` fields
and per-frame arithmetic errors in an ECS game after its first save).

Two implementation shapes were on the table:

1. **Merge only** — copy the fresh chunk's fields onto the old table and
   return the old table.
2. **Rewire + merge** — additionally rebind the fresh chunk's closures
   onto the old identity before merging.

Merge-only was tried first. It splits a module in two: the merge copies
*fields*, but the re-run chunk's upvalues still close over the fresh table
it built, so a chunk-local helper (`build_groups()` assigning `World.TICK`)
kept writing into the orphan. The regression class is invisible in tests
that only compare field values — it only shows in objects created before
the save.

## Choice

Module identity survives reload, and reload is a **rewire then merge**:

- `clear_user_modules` stashes every dropped file-backed module table in a
  Lua registry table (`usagi.old_modules`) instead of just deleting them.
- When `require` hits a stashed name, the searcher hands require a wrapper
  (compiled once into `usagi.reload_wrapper`) that runs the fresh chunk,
  **rewires** it onto the old identity — walks the fresh return value's
  fields, metatable, and the upvalue graph of every reachable closure
  (`debug.getupvalue`/`setupvalue`), rebinding every upvalue still pointing
  at the fresh table to the old one — then **merges** (rawset/rawget only,
  both metatables stripped during the merge, missing keys removed, nested
  tables replaced wholesale) and returns the old table.
- Non-table modules and shape changes replace wholesale, exactly as before.
  `package.preload`-backed names are neither dropped nor stashed.

The full mechanics live in `README_DEV.md "Live Reload"`; the observable
contract is CI-tested headlessly (`core/assets/tests.rs` drives
`examples/systems/live_reload_demo`).

## Why

- Identity is what makes "edit the method an existing object calls" work,
  which is the entire value of live reload for stateful games.
- Rewiring upvalues is the only way to make the re-run chunk's own helpers
  write into the table everyone shares; merge-only shipped a real
  regression before the rewire existed.
- The contract stays observable from Lua, so it is testable without a
  window and holds across flavors.

## What would change our mind

- A Lua flavor where the upvalue walk cannot reach a closure shape games
  actually use (the walk is `debug`-based; a VM that hides upvalues would
  cap the guarantee — the merge would still apply).
- Evidence that the rewire cost (one graph walk per module per save) is
  material on a real project; today it is sub-millisecond on the demo.
