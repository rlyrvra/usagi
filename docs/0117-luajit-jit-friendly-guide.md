# Writing JIT-friendly Lua — the usagi guide

Status: Active — Devs, Maintainers, Game authors. Written: v3.3.3, updated
3_3_4. Companion docs: `0001-workflow-standards.md` (the pipeline this landed
through), `README_DEV.md` ("FFI-Boundary Guards" for the wrap contract), and
`0118-luajit-jit-abort-field-guide.md` — the second field report decoded (the
post-wrap-fix abort classes: side-trace register inheritance, sweep traces,
the pcall boundary, the fixed-arity idiom, closure hoisting) with the general
rules each one produces. The game-side companion (heap growth methodology)
lives in the game repo:
`kwak-survivors@rewrite` → `usagi-rewrite/doc/0001-writing-heap-friendly-lua.md`;
the game-side JIT companion (per-file fixes for the second report) is
`usagi-rewrite/doc/0002-writing-jit-friendly-lua.md`.

## Contents

- [Why this doc exists](#why-this-doc-exists)
- [Reading a jit_report: the error numbers are enum values](#reading-a-jit-report-the-error-numbers-are-enum-values)
- [Case study: the x13135 "blacklisted @ usagi/wrap.lua:7" cascade](#case-study-the-x13135-blacklisted--usagiwraplua7-cascade)
- [The abort taxonomy and what to do about each](#the-abort-taxonomy-and-what-to-do-about-each)
- [The NYI list that matters for game code](#the-nyi-list-that-matters-for-game-code)
- [Trace-shape guidance](#trace-shape-guidance)
- [Tuning jit params: rarely, and only after measuring](#tuning-jit-params-rarely-and-only-after-measuring)
- [The measurement workflow](#the-measurement-workflow)
- [Checklist](#checklist)

## Why this doc exists

A field report from Usagi Survivors (10 minutes of gameplay, luajit flavor)
showed 39,144 trace aborts and 1,702 give-ups, with the single largest row
being `x13135 error #5 @ usagi/wrap.lua:7`. Nothing in the report names the
reason (the engine runtime does not package `jit.vmdef`, so the monitor can
only print `error #N`), and nothing in the report explains that ONE blacklisted
bytecode was silently disabling the JIT for effectively every engine call the
game makes. This doc is the decode key: what the numbers mean, how the cascade
worked, the patterns that produce each abort class, and the workflow to find
and fix them. Everything here was verified against the vendored LuaJIT in
`vendor/luajit-src` and reproduced in a host-LuaJIT harness before the fix.

The follow-up report (taken on the FIXED engine, after this doc's fix) is
decoded in `0118` — with the game-side fixes in the game repo — and its rules
extend the taxonomy below rather than replace it.

## Reading a jit_report: the error numbers are enum values

`jit.attach(callback, "trace")` delivers abort events as
`(what, tr, func, pc, code, errinfo)`. The `code` is the raw `TraceError` enum
value from the LuaJIT source (`lj_traceerr.h`), 0-indexed, and buildvm emits
the same order into `vmdef.traceerr` — which starts at `[0]`. The engine
runtime does not ship `jit.vmdef`, so a monitor without a fallback table
prints `error #5` instead of `blacklisted`. The full table (also shipped as
`_G.JIT_TRACEERR` in the game's `jit_params.lua` since this series):

| # | Reason | Typical cause in game code |
| --- | --- | --- |
| 0 | error thrown or hook called during recording | an error escaped into a hot path (or debug hooks attached) |
| 2 | trace too long | `maxrecord` too small for a genuinely long loop |
| 3 | trace too deep | very deep nesting/calls recorded in one trace |
| 4 | too many snapshots | branchy loop body, `maxsnap` small |
| 5 | blacklisted | the bytecode got penalized into blacklist; see the case study |
| 6 | retry recording | transient; usually follows a flush |
| 7 | NYI: bytecode %s | an uncompiled bytecode (dynamic VARG, concat knots) |
| 8 | leaving loop in root trace | a loop that does not loop back (early `break`/`return`) |
| 9 | inner loop in root trace | a nested loop inside the loop being recorded |
| 10 | loop unroll limit reached | big unrolled bodies; `loopunroll` |
| 12 | JIT compilation disabled for function | `jit.off()` left on a function |
| 13 | call unroll limit reached | non-tail recursion or many distinct call sites in one trace |
| 15 | NYI: unsupported variant of FastFunc %s | an NYI shape of a builtin (`select` with a variable index) |
| 16 | NYI: return to lower frame | returning across a vararg/pcall/concat boundary mid-trace |
| 18 | missing metamethod | a `__index`/arith metamethod missing on a hot path |
| 23 | NYI: unsupported C function type | FFI calls the compiler cannot emit |
| 24 | guard would always fail | type flips inside a trace (nil-on-first-iteration patterns) |
| 26 | persistent type instability | the same slot keeps changing type |
| 28 | machine code too long | `sizemcode` too small for one trace |
| 29 | hit mcode limit (retrying) | `maxmcode` reached; the area is flushed and retried |
| 34 | NYI: register coalescing too complex | long traces with too many live values (the assembler gives up after full recording) |

The game-side `jit_params.lua` monitor resolves aborts through
`vmdef.traceerr` when available, then `_G.JIT_TRACEERR`, then the bare
number. If a report still says `error #N`, the table above is the decode.

## Case study: the x13135 "blacklisted @ usagi/wrap.lua:7" cascade

This is the most valuable single lesson from the field report, so it gets the
long version. It is the anatomy of **how one NYI shape disables the JIT for
the whole program**, and it happened inside the engine, not the game.

### The setup

Every Lua-facing engine binding is wrapped by `core/lua/wrap.rs`. On the
luajit flavor (engine ≤ v3.3.3, wrap v2.1) the wrapper was ONE shared runtime
chunk, `=usagi/wrap.lua`, whose validator loop looked like:

```lua
return function(raw, name, ...)
  local n = select("#", ...)
  local types = {...}
  return function(...)
    local got_n = select("#", ...)
    for i = 1, n do                        -- line 7
      local expected = types[i]
      if expected ~= "any" then
        ...
        local got = type(select(i, ...))   -- line 16: the poison
        ...
      end
    end
    return raw(...)
  end
end
```

`select(k, ...)` compiles ONLY with a constant first argument. With the loop
variable `k = i`, the recorder falls back to the raw vararg bytecode — a
dynamic VARG — which is NYI (`recff_select` → `recff_nyiu` in
`lj_ffrecord.c`). Every single trace that inlined a wrapped engine call died
at line 7/16.

### The cascade, step by step

1. **Hot loop aborts.** The wrapper's `for` loop runs N times per engine
   call. With millions of calls per second it is instantly hot, so LuaJIT
   starts a root trace AT the loop bytecode (`usagi/wrap.lua:7`). The trace
   records the loop body once (the index is a phi — not constant), hits
   `select(i, ...)`, and aborts: `NYI: bytecode VARG`.
2. **Penalties accumulate.** Each abort penalizes the trace's start pc
   (`penalty_pc`, `lj_trace.c`). Penalties double the hot threshold each
   time. The loop keeps running interpreted, gets hot again, re-triggers a
   trace, aborts again, penalty again — until the penalty caps and the
   bytecode is **blacklisted**.
3. **Blacklisting poisons every caller.** A blacklisted loop bytecode becomes
   interpreter-only (`BC_IFORL`). Now every OTHER trace in the program —
   game systems, draw loops, the ECS execute machinery — that inlines ANY
   wrapped engine call walks into that interpreter-only loop mid-recording
   and aborts with `LJ_TRERR_BLACKL`. The field report showed this as
   `x13135 error #5 @ usagi/wrap.lua:7`: thirteen thousand unrelated traces,
   all dying at the same poisoned bytecode.
4. **The cascade blacklists the game.** Those caller-side aborts penalize the
   CALLERS' start pcs too (each abort penalizes its own trace start). Enough
   callers → their loops get penalized/blacklisted as well — the report's
   `x736 error #5 @ lib/evolved.lua:6245` (the ECS execute loop) is exactly
   that: a healthy game loop blacklisted by association.
5. **Side-trace explosion.** With root traces dying everywhere, exits spawn
   side traces attempting to stitch around the poisoned bytecode; the report's
   `sides=954/500` (over the raised `maxside` limit) is that pattern.

Net effect: the luajit flavor effectively ran interpreted for every
engine-touching path — the "JIT seems to be getting (aborted or not
compiling)" observation.

### The fix and the measurement

The fix (wrap.rs v2.3, this series): the luajit flavor builds the same
**generated fixed-arity validator chunks** as lua55 — no loop, no `select`,
one `type(aN) ~= 'tag'` compare per validated argument, which the JIT folds
into guards (the value's type is already known from the call). Measured on a
host LuaJIT against a real C-function crossing (the shape of a mlua Rust
closure):

| Shape | ns/call | aborts over 9M calls |
| --- | --- | --- |
| unwrapped raw C function | 2.3 | 0 |
| generated validator (the fix) | 2.3 | 0 |
| shared runtime loop (the old shape) | either ~2.5 (after the unroll escape hatch won the race, with 15 aborts first) or ~630 (blacklist cascade, fully interpreted) | 13-32 |

The old v2.1 note ("generated chunk measured ~1.7% SLOWER on luajit") was
measured while the shared loop was aborting every trace — the comparison was
between two interpreted shapes. A regression test
(`wrapped_bindings_stay_jit_compilable_no_wrap_abort`) now runs 1.5M wrapped
calls under `jit.attach` and fails if ANY abort lands inside a `usagi/wrap`
chunk, so this specific poisoning can never ship silently again.

### The general lesson

**A shared hot helper with one NYI shape inside it is a program-wide JIT
kill switch.** The abort is cheap (one interpreted call), the blacklist is
silent, and the symptom appears far from the cause. If your game has a shared
utility called from hot paths, run it under a JIT monitor at least once.

This played out exactly as predicted on the next report: the wrap.lua row
disappeared entirely, and the abort profile that remained was pure game-code
(see `0118` for that decode — the short version: the same cascade shape
re-created itself game-side through the ECS dispatch's vararg payload frames,
and the fat draw loops died with #34 side-trace inheritance failures).

## The abort taxonomy and what to do about each

Grouped by what actually helps. "Benign" does not mean free — an abort still
costs the recording work and a penalty — but it does mean the fix is usually
restructuring, not limits.

**Structural (fix by reshaping the loop):**

- **#9 inner loop in root trace / #8 leaving loop in root trace.** The
  recorder meets a nested loop (or a loop that exits) while recording an
  outer loop. Expected LuaJIT behavior: the inner loop gets its own trace,
  the outer re-records. It becomes a problem when it repeats forever, which
  usually means the inner loop rarely loops back (search loops that usually
  break immediately) — hoist it, or invert the nesting. Field example:
  dandelion's `run_shapes` (`shapes` ipairs × per-shape `repeat` loop) and
  `ultimate_system.equipped_entries`.
- **#16 return to lower frame.** Returning to a vararg frame, through a
  pcall boundary, or through a concat continuation while the trace is
  recording past it. Field example: dandelion's compiled `"expression"`
  chunks (x3022). Mitigation: keep chunk bodies plain expressions (no
  pcall/tailcall knots); call them from non-vararg frames.
- **#24 guard would always fail / #26 type instability.** A slot flips type
  (nil on first iteration, number then string). Initialize before the loop;
  keep one type per slot.

**Cost-of-recording (fix by making traces shorter/simpler):**

- **#34 register coalescing too complex** (and #30 too many spill slots).
  The trace recorded fully, then the assembler's register allocator gave up —
  the most expensive abort class (all recording work wasted). Field example:
  the big draw loops in `gfx_batch.lua`/`sprites.lua` that inline the batcher
  (FFI pointer writes + dozens of live values). Mitigations, in order of
  preference: split the mega-loop into stages (compute-then-draw), reduce
  live values across the loop body, keep the FFI pointer writes in their own
  small loop.
- **#2 trace too long / #4 too many snapshots / #13 call unroll limit.**
  The loop is genuinely too big or too branchy. Split it, or flatten the
  branches (the usagi house pattern: key lookup tables instead of if-chains).

**NYI bytecodes/functions (fix by not using the shape in hot code):**

- **#7 NYI: bytecode (VARG and friends)** and **#15 NYI: unsupported variant
  of FastFunc**. See the next section.

**Silent killers (the case study class — fix immediately):**

- **#5 blacklisted.** Never a root cause by itself; always ask "what kept
  aborting at/into this bytecode before it got blacklisted". The penalty
  escalation erases the history, so reproduce with a fresh run and watch the
  FIRST aborts, not the blacklists.

**Environmental (fix by config, not code):**

- **#28 machine code too long / #29 mcode limit.** `sizemcode`/`maxmcode`
  sizing; see the params section.

## The NYI list that matters for game code

The shapes below abort recording on every LuaJIT this repo ships. None are
forbidden — they are fine in cold paths — but inside a hot loop they abort
the enclosing trace every time.

- `select(k, ...)` with a **non-constant k** (dynamic VARG). Constant k
  (`select(2, ...)`) and `select("#", ...)` compile fine.
- `pcall`/`xpcall` in the middle of a trace when the return crosses frames
  (see #16) — pcall itself compiles, the crossing sometimes does not.
- Coroutines (yield/resume), `string.format` with unhandled specifiers,
  `load`/`dofile` at runtime, `getfenv`-style env games.
- Metamethod-dependent operations on tables WITHOUT the metamethod compiled
  in (#18) — pre-resolve metamethods outside the loop (`local mt = getmetatable(x)`).
- FFI: variadic C calls, callbacks (they force trace exits), aggregate
  by-value returns.

Engine-side note: since wrap v2.3 the engine's own argument validators are
generated fixed-arity chunks — the validated call itself is JIT-transparent.
The `_usagi_fallible` wrapper (`local v, err = raw(...); if err ~= nil ...`)
compiles fine.

## Trace-shape guidance

1. **Hot loops want to be the WHOLE trace.** A loop whose body calls engine
   functions, allocates, branches, and writes FFI pointers is four traces
   worth of code in one. Split: one loop computes (numbers only), one loop
   draws, one loop writes FFI. Each compiles; the mega-loop aborts.
2. **Do not nest different loops in one recorded body.** The inner loop gets
   its own trace only after the outer aborts; repeated LINNER aborts mean
   restructure, not more `maxside`.
3. **Loops that usually exit immediately** (search loops, `for ... if cond
   then break end`) should become conditionals or hoisted lookups when they
   sit inside recorded loops (LLEAVE).
4. **Keep one type per slot across iterations.** nil-then-number, number-then-
   string, and mixed table/array shapes are abort generators (#24/#26).
5. **Warm paths, don't force them.** `jit.off()` is a scalpel for known-bad
   functions (e.g. functions that must never record because they interact
   with the engine mid-frame), not a blanket.

## Tuning jit params: rarely, and only after measuring

The field monitor ran with `maxtrace=65535, maxrecord=32768, maxirconst=1000,
maxside=500, maxsnap=1000, sizemcode=64, maxmcode=98304`. LuaJIT's defaults
(maxtrace=1000, maxrecord=100, maxside=100, maxsnap=100, sizemcode=32,
maxmcode=512) look tiny but are sized for the abort classes above: short
records mean a bad trace wastes little work; a smaller maxside means a
side-trace explosion (the case study's symptom) caps itself.

- Raise `maxmcode` only if the report shows repeated `#29 hit mcode limit
  (retrying)` with a healthy abort profile. Note mcode is NOT Lua heap: it
  shows in RSS, not in `collectgarbage("count")` — a growing RSS with a flat
  heap is usually mcode, textures, or audio, not a leak.
- Raise `maxrecord`/`maxirconst` only for a specific, measured long loop that
  aborts with #2 and would compile if longer. Each such trace also raises
  the #34 coalescing risk.
- `maxside` raising is almost always wrong: it trades the safety cap for a
  side-trace explosion. If sides are exploding, fix the aborts that spawn
  them.
- After ANY param change: re-run the monitor and compare aborts-per-minute,
  not vibes. The numbers in the case study section came from exactly that
  loop.

## The measurement workflow

1. Attach the monitor (the game's `jit_params.lua` carries a complete one;
   keep `usagi.to_json`-based raw windows so deltas are comparable).
2. Reproduce the workload (play, or a headless harness driving the same
   modules).
3. Read the report: map the `error #N` through `JIT_TRACEERR`; sort by count;
   for the top row, ask which class it is (taxonomy above).
4. Fix the PATTERN (code or params), re-run, compare. A fix is proven by the
   abort rows disappearing, not by feeling smoother.
5. For anything engine-side, add a `jit.attach` regression test next to the
   code (the wrap.rs test is the template: run the hot shape, assert no aborts
   inside the suspect chunk).

## Checklist

- [ ] Report rows decoded through `JIT_TRACEERR` / the table above (no bare `error #N` in the writeup)
- [ ] Top abort classed: structural / cost-of-recording / NYI / silent killer / environmental
- [ ] If #5: the pre-blacklist aborts identified on a fresh run
- [ ] Fix is a pattern change (or a measured param change), not a blind limit raise
- [ ] Re-measured: abort rows gone, traces stable, no new rows
- [ ] Engine-side shapes locked by a `jit.attach` regression test
