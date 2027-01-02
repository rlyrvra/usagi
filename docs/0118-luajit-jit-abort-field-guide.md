# Reading JIT aborts in the field — the second report and the general rules

Status: Active — Devs, Maintainers, Game authors. Written: 3_3_4 series.
Companion docs: `0117-luajit-jit-friendly-guide.md` (the abort taxonomy, the
TraceError decode table, the wrap.lua:7 cascade case study), and the game-side
companion with the per-file fixes: `rlyrvra/kwak-survivors@rewrite` →
`usagi-rewrite/doc/0002-writing-jit-friendly-lua.md`.

## Contents

- [Why this doc exists](#why-this-doc-exists)
- [The second field report, decoded](#the-second-field-report-decoded)
- [Rule 1 — side traces inherit the parent's registers](#rule-1--side-traces-inherit-the-parents-registers)
- [Rule 2 — one trace can swallow a whole frame](#rule-2--one-trace-can-swallop-a-whole-frame)
- [Rule 3 — jit.off is a boundary tool, not a white flag](#rule-3--jitoff-is-a-boundary-tool-not-a-white-flag)
- [Rule 4 — the pcall/xpcall boundary cannot be recorded across](#rule-4--the-pcallxpcall-boundary-cannot-be-recorded-across)
- [Rule 5 — the fixed-arity idiom, done right](#rule-5--the-fixed-arity-idiom-done-right)
- [Rule 6 — closures on hot paths are FNEW+UCLO abort generators](#rule-6--closures-on-hot-paths-are-fnewuclo-abort-generators)
- [Rule 7 — hash walks inside traced loops](#rule-7--hash-walks-inside-traced-loops)
- [The bytecode-number table for this engine's LuaJIT](#the-bytecode-number-table-for-this-engines-luajit)
- [What a healthy report looks like](#what-a-healthy-report-looks-like)
- [Checklist](#checklist)

## Why this doc exists

`0117` was written after the first field report, where the entire abort
profile was ONE poisoned bytecode in the engine (`x13135 blacklisted @
usagi/wrap.lua:7`). The prediction that guide made came true: on engine
v3.3.3 the wrap.lua row is gone. The second field report (120 s of Usagi
Survivors on the fixed engine) then showed what the game poisons ITSELF with
once the engine stops poisoning it — and every one of those rows decoded to a
pattern that `0117`'s taxonomy named but had not yet priced. This doc records
the new patterns with their actual mechanisms (verified against the vendored
LuaJIT source and a headless harness driving the real game), the general
rules they produce, and what a healthy `jit_report` looks like after the
fixes. The game-side per-file diffs live in the game doc; this doc keeps the
transferable rules.

## The second field report, decoded

120 s window, aborts=5031, gaveup=497, sides peak 786/500, no wrap.lua row.
Top rows (numbers via `JIT_TRACEERR`; bytecode numbers via `_G.JIT_BCNAME` —
this engine's vendored LuaJIT numbers its opcodes differently from stock
2.1: 51 = FNEW, 71 = VARG):

| Row | Decode | Pattern |
| --- | --- | --- |
| x444+... #34 `sprites.lua:423/530/532/545/570/386/369` | register coalescing too complex | fat loop + sweep trace (Rule 1+2) |
| x222 #34 `evolved.lua:8749` | same | dispatch sweep (Rule 2) |
| x205 #5 `evolved.lua:6245` | blacklisted | penalty escalation on a hot loop (Rule 4) |
| x57 #7 bc 71 `evolved.lua:6246` | NYI: bytecode VARG | payload spread into the execute call (Rule 5) |
| x65/#57 #16 `comic_vfx.lua:623`, `xp_collect.lua:158` | return to lower frame | return through the xpcall boundary (Rule 4) |
| x56 #8 `dandelion.lua:1669` | leaving loop in root trace | `select(i, ...)` poison (Rule 5) |
| x55 #7 bc 51 `director/state.lua:67` | NYI: bytecode FNEW | closures created per call (Rule 6) |
| harness-only: UCLO `mascot/init.lua:646` | NYI: bytecode UCLO | same, plus the upvalue-close opcode they force |

`sides=786/500` was not a param problem: it is the side-trace explosion that
Rule 1's failures leave behind, and it collapsed without touching `maxside`.

All of these were reproduced headless (the real game under the vendored host
LuaJIT, `jit.attach` attached, 300–600 live entities through update+draw),
fixed, and re-measured to zero — except where noted as bounded (Rule 3's
warmup burst). The fixes are in the game repo (doc above) and the engine's
`runtime/evolved.lua` got the same dispatch fix (engine commit in this
series) so games using the engine's copy inherit it.

## Rule 1 — side traces inherit the parent's registers

Mechanism (from `asm_head_side`, `lj_asm.c` in `vendor/luajit-src`): when a
side trace is spliced from a parent's exit, the head must place every value
the parent holds live at that point back into a register — the algorithm
explicitly does not shuffle stack slots, and raises `LJ_TRERR_NYICOAL`
("register coalescing too complex") when the free set runs out. Practical
consequences:

- The abort is reported at the PARENT's exit pc, not the culprit — one fat
  loop shows up as many rows at many lines.
- What matters is not the loop's own length but its **carried set**: the
  values live across the back-edge (loop phis) plus whatever is live at each
  exit. Harness calibration: ~10 live refs or ~12 live floats start spilling;
  past that, side traces die in batches.
- `0117`'s "split the mega-loop" advice was directionally right but
  incomplete: splitting helps only if each resulting loop's carried set is
  small. Otherwise the same registers ride along in the first pass.

The fix shapes that work (all proven in the series):

1. **Bundle refs into one table ref.** Ten component-array locals become one
   `SRC` bundle: `SRC[1], SRC[2], ... = px_s, py_s, ...`, read as
   `SRC[1][i]` inside the loop. One live ref replaces ten; the per-access
   cost is one extra table index.
2. **Stage per-entity data in a flat table between passes.** `STAGE[stride*i+k]`
   with a fixed stride; the next pass reads only the staging table. Tables
   are the register file.
3. **Pass optional arrays as arguments, not bundle members.** `nil` refs
   prune out of the trace for the chunks that lack them (most chunks), so
   the rare-component arrays never join the carried set.

## Rule 2 — one trace can swallow a whole frame

The recorder inlines any not-yet-compiled Lua call into the current trace.
Sequential hot loops in ONE function (or chained through calls) therefore
compile as one giant trace: the field's parent trace started in a drain
loop, swept through the flush, the side-queue drains, and the next chunk's
gather loop. Every register it touches becomes a side-trace inheritance
obligation (Rule 1).

The boundary recipe:

- Put each hot loop in its OWN function.
- `jit.off` the shell that chains them (see Rule 3), so traces can only
  start inside the work loops.
- Keep the loops' carried sets small (Rule 1) — a trace that starts in a
  thin loop stays thin.

This is the draw-path shape that fixed the #34 class: `draw_chunk` (shell,
`jit.off`ed) calling `gather_pass` / `resolve_pass` / `drain_pass`, each a
loop over pooled flat tables with a 2–4-ref carried set.

## Rule 3 — jit.off is a boundary tool, not a white flag

`jit.off(fn)` sets `PROTO_NOJIT`: the recorder refuses to start traces in
`fn` (and aborts with "JIT compilation disabled for function" if a trace
returns into it). Used on ORCHESTRATION SHELLS — functions whose job is
calling the real workers — this is the cheapest way to stop sweep traces and
penalty accumulation on shared dispatch pcs:

- `runtime/evolved.lua` (this series): `jit.off` on
  `__system_process{,0,1}` and `__query_execute{,0,1}`. These run once per
  system per frame; the real work (the chunk iterator, the execute
  callbacks) compiles on its own traces.
- The report signature is a bounded warmup burst: a row of CJITOFF entries
  at the shell lines, escalating into a one-time "blacklisted" (#5) at the
  shell entry pc once the penalties cap, and then silence — the blacklist
  IS the silence mechanism. Counts in the low tens per shell, never growing
  after that. That is healthy. A CJITOFF/#5 row that keeps GROWING means a
  real worker got wrapped by mistake.
- Callers pay a price too: a trace that walks INTO a `jit.off`ed function
  aborts with CJITOFF and the caller's start pc eventually blacklists. Keep
  `jit.off` off the call paths that hot loops inline — only orchestration
  shells whose own bytecode is a handful of calls per frame.

What `jit.off` is NOT for: silencing a hot loop you did not want to fix —
that trades compiled throughput for interpreted silence. `0117`'s warning
stands; the shell-vs-worker distinction is the new part.

**3_3_8 — the boundary completed.** The v3.3.7 Windows field report caught
the class this rule leaves behind when the boundary is drawn too narrowly:
`9 @ "usagi/evolved.lua":3440` — `LJ_TRERR_LINNER`, "inner loop in root
trace" — collected INSIDE the evolved dispatch by the engine's own lock,
on a build where the same suite ran green in the sandbox. Mechanism: a
root trace swept the query-build chain (`cache_query_flat` →
`cache_query_chunks` → `query_major_matches`/`query_minor_matches` →
`__chunk_has_all_fragment_list`) and hit its fragment-scan `for`; the
abort is a bounded recorder restart, not poison, but WHERE the chain's
hot-counter threshold crosses (interpreted setup vs the monitored window)
is a razor-thin call-count boundary any environment can flip — the Linux
sandbox crossed one call earlier than the Windows build and never
collected it. The fix (engine commit in this series) NOJITs the whole
chain, the chunk iterator (`__execute_iterator`) and the structural
walker (`__chunk_with_fragment`) — a trace can no longer start in or
inline through any of them, so the class is removed by construction on
every platform. The trade: game `for ... in evolved.execute(query)` loops
now record a bounded CJITOFF at the NOJIT iterator and blacklist to
interpreted loop control; hot per-frame iteration belongs in
`evolved.process_with`, which was already the guidance. The dispatch lock
now also drives two structural epochs mid-window (spawn + destroy while
recording) so the flat-rebuild sweep runs under the monitor exactly as it
did in the field.

## Rule 4 — the pcall/xpcall boundary cannot be recorded across

A trace that records into a pcall/xpcall-protected callee and follows the
return aborts (`LJ_TRERR_NYIRETL` — the recorder cannot insert the
snapshot the pcall catch needs on the way back), and if the callee frame is
a vararg frame the same abort fires even earlier. Either way the abort
penalizes the trace's start pc, so a hot dispatch loop blacklists — the same
cascade shape as the wrap.lua case study, one level deeper.

- Work called under pcall compiles (pcall itself records fine).
- Traces may not CROSS the boundary in the return direction. Keep the
  wrapper in a shell (`jit.off`ed per Rule 3) and the hot loops in callees.
- Fixed-arity payload delivery (`xpcall(prologue, handler, p1)` instead of
  `...`) removes the vararg-frame variant and lets the callee's own traces
  compile.

## Rule 5 — the fixed-arity idiom, done right

`local a, b = ...` (fixed slot count) compiles. These do NOT (all lower to a
dynamic VARG the recorder cannot compile):

- passing `...` into any call: `f(chunk, list, n, ...)`
- `select(i, ...)` with a non-constant `i`
- `{ ... }` packing
- forwarding `...` to a fixed-arity helper — this is the same NYI one frame
  later; the expansion must happen in the function that received the
  varargs

The working idiom (used by `evolved.process_with`, `evolved.get`,
`dandelion.DrawGroups` in this series):

```lua
function process_with(system, ...)
    local n = select("#", ...)          -- compiles
    if n == 0 then return process0(system) end
    if n == 1 then
        local p1 = ...                  -- compiles
        return process1(system, p1)
    end
    return system_process(system, ...)  -- generic vararg path, cold
end
```

Dispatch on the count, expand the common arities inline, keep the vararg
form as the >2 fallback. Bytecode names for the report: a dynamic VARG shows
as `NYI: bytecode VARG (71)` with `_G.JIT_BCNAME` installed, or
`NYI: bytecode 71` without.

## Rule 6 — closures on hot paths are FNEW+UCLO abort generators

`function() ... end` at runtime is BC_FNEW — NYI under the recorder. Each
closure created inside a hot call aborts the enclosing trace, and the
block-exit UCLO the compiler emits to close their upvalues aborts too. The
field rows: `pcall(function() return X end)` per call (director), four
closures built per frame inside an options table (mascot).

The fix is always the same and always safe: hoist the closures to module
level. A closure captures the VARIABLE, not the value — later rebindings of
the module local (`data = ...` on reload/init) stay visible through the
upvalue, so hoisting does not pin stale state. For per-call locals a hoisted
closure genuinely needs, pass them as arguments through a module-level
wrapper function.

## Rule 7 — hash walks inside traced loops

`for k in pairs(t) do t[k] = nil end` inside a per-entity loop is an inner
hash-walk the recorder cannot fold: "inner loop in root trace" every time it
runs. The working conversion (dandelion's scratch wipe): record the keys you
set into a numeric list during the pass, and wipe by walking the list
backwards-forwards as a `for i = 1, n` loop. Zero allocation, compilable,
same semantics.

Same family: search loops that usually exit on the first item
(0117's LLEAVE advice) and `contains`-style scans — hoist them out of the
traced loop or memoize the result.

## The bytecode-number table for this engine's LuaJIT

The engine runtime ships no `jit.vmdef`, so `NYI: bytecode N` stays a number
unless the monitor carries a name table. This engine's vendored LuaJIT
(`vendor/luajit-src`, a 2.1 rolling fork with bitops/ISTYPE/ISNUM) numbers
its opcodes differently from stock 2.1 — the table below is generated from
its `vmdef.bcnames` and ships as `_G.JIT_BCNAME` in the game's
`debug/jit_monitor.lua`. The ones that actually appear in field reports:

| BC | Name | Meaning in an abort |
| --- | --- | --- |
| 50 | UCLO | block exit closing upvalues (closures created in the block) |
| 51 | FNEW | closure creation at runtime |
| 71 | VARG | dynamic vararg expansion (`f(...)`, `select(i,...)`, `{...}`) |
| 80 | IFORL | interpreter for-loop (a blacklisted loop being re-entered) |

Note the stock-2.1 numbers you may find in forum posts (51 = TBAR,
71 = IFORL) do NOT apply to this engine's fork — decode with the vendored
table or you will chase the wrong opcode.

## What a healthy report looks like

After this series' fixes, the headless harness (5,400 frames, 600 live
entities, real modules) settles at roughly 790–1,230 total aborts across
three runs — versus 5,031 in a 120 s field window before — with:

- NO `#34` rows (the fat-loop/sweep class is gone),
- NO `#7` VARG rows anywhere in the dispatch (fixed-arity payload delivery),
- NO `#16` rows inside the system prologues/execute callbacks (the vararg
  frames are gone; the handful of #16 left sits at the workload's own
  loop-exit, not in any system),
- a bounded boundary burst at the `jit.off`ed shells — a CJITOFF (#12)
  ladder that escalates to a one-time blacklist (#5) at the shell entry pc,
  then silence (locked by the engine regression test
  `evolved_dispatch_stays_jit_compilable_no_dispatch_abort`, which fails on
  VARG (#7)/coalescing (#34) anywhere and on unbounded bursts),
- single-digit rows elsewhere.

Run-to-run variance comes from the warmup burst and the wall-clock particle
emitter, not from the fixes. The remaining known follow-ups (a memoized
`Config.get_skill_effect`, the separation system's early-exit loops) are
single-digit rows and are documented in the game doc as low-priority.

**3_3_8: two more rows joined the "healthy" list, one left it.** The
`evolved.execute` for-in trade above means a single bounded CJITOFF row at
a game's direct-execute loop pc is expected (and silences itself by
blacklisting). And NO `#9` LINNER row can appear inside the machinery
anymore — the query-build chain, the iterator and the structural walker
are NOJIT (Rule 3's completed boundary); if you ever see one in an evolved
chunk after this series, the boundary leaked and that is a bug, not
warmup. The lock's workload now includes two mid-window structural
epochs, so the flat-rebuild sweep is exercised every run.

## Checklist

- [ ] Every top row decoded through JIT_TRACEERR + JIT_BCNAME (no bare `error #N`)
- [ ] #34 rows: the parent trace identified (which loop swept what) before restructuring
- [ ] Carried sets: hot loops hold < ~10 refs / ~12 floats; bundles + staging tables for the rest
- [ ] Chained hot loops split into their own functions; shells `jit.off`ed
- [ ] No `...` spread into hot calls; fixed-arity fast paths expand inline
- [ ] No per-frame closures; pcall wrappers stay in shells
- [ ] Report re-taken after the fix: target rows gone, CJITOFF burst bounded, no new rows
- [ ] Engine-side shapes locked by a regression test or the harness before claiming the fix
