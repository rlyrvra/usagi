# syntax_conversion.md (v1.0.0)

Usagi's lua55 flavor speaks Lua 5.5. Love2D speaks LuaJIT 2.1. This guide
converts the first into the second **by hand** — the packer that dropped
this file into your project never rewrites your code. Everything below is
a per-feature lookup: find the syntax your project uses, apply the exact
conversion shown.

Two things to do FIRST, before any conversion below:

1. Open your `main.lua` and add these two lines at the very top, in this
   order:

   ```lua
   require "lib.compat"
   require "usagi_shim"
   ```

   The order matters: `lib.compat` installs the runtime back-fills
   (`math.atan2`, `math.log10`, `table.unpack`, `math.idiv`, the `compat.*`
   bit helpers) before any downstream module loads. Both requires are
   idempotent.

2. Everything in the "compat.lua already fixes this" column of the tables
   below needs NO conversion — it only needs the require above. The
   conversions are for the syntax LuaJIT rejects outright.

---

## 1. Compound assignments (`+=`, `-=`, `*=`, `/=`, `%=`)

Usagi's engine preprocesses these; LuaJIT does not. Expand them by hand,
exactly as the engine's preprocessor does — one line at a time:

| You wrote | LuaJIT gets |
| --- | --- |
| `hp += 10` | `hp = hp + (10)` |
| `hp -= dmg` | `hp = hp - (dmg)` |
| `x *= 2` | `x = x * (2)` |
| `x /= 2` | `x = x / (2)` |
| `x %= 16` | `x = x % (16)` |

The engine wraps the right side in parentheses (`x += n + 1` becomes
`x = x + (n + 1)`), so precedence is preserved. Two honest caveats the
engine documents about its own expansion and therefore about yours:

- A side-effecting index repeats: `t[f()] += 1` becomes
  `t[f()] = t[f()] + (1)` and `f()` runs twice. If that matters, hoist it:
  `local k = f() ; t[k] = t[k] + 1`.
- Do not hand-expand across two lines (`x\n += 1`); the engine only
  matches the operator at the START of a line, and you should not either.

## 2. Floor division (`//`)

LuaJIT has no `//` operator. Replace `a // b` with a call:

| You wrote | LuaJIT gets |
| --- | --- |
| `a // b` | `math.floor(a / b)` |

Both floor toward negative infinity for positive and negative operands, so
this is an exact rewrite. If you add `require "lib.compat"` (you did, step
1), `math.idiv(a, b)` is also available and means the same thing.

## 3. Bitwise operators (`&`, `|`, `~`, `<<`, `>>`)

LuaJIT rejects all five operators. Two routes:

**Route A (no code changes at the call sites)** — route the algorithm
through `compat.*`, which picks the fastest bit source per runtime:

| You wrote | LuaJIT gets |
| --- | --- |
| `a & b` | `compat.band(a, b)` |
| `a \| b` | `compat.bor(a, b)` |
| `a ~ b` (binary) | `compat.bxor(a, b)` |
| `~a` (unary) | `compat.bnot(a)` |
| `a << n` | `compat.lshift(a, n)` |
| `a >> n` | `compat.rshift(a, n)` |

This route is REQUIRED (not optional) when the same algorithm must run
under the engine's lua55 flavor too — `compat.*` is the one surface whose
semantics are identical on both sides.

**Route B (LuaJIT-only code)** — the native LuaJIT library:

| You wrote | LuaJIT gets |
| --- | --- |
| `a & b` | `bit.band(a, b)` |
| `a \| b` | `bit.bor(a, b)` |
| `a ~ b` | `bit.bxor(a, b)` |
| `~a` | `bit.bnot(a)` |
| `a << n` | `bit.lshift(a, n)` |
| `a >> n` | `bit.rshift(a, n)` |

Route B locks the file to LuaJIT; the engine cannot run it.

**Bit-semantics honesty** (this is the one place flavors genuinely differ):
LuaJIT's `bit` is 32-bit SIGNED; Lua 5.2's `bit32` is 32-bit UNSIGNED;
Lua 5.3+/5.5 native operators are 64-bit SIGNED. Results with the high bit
set print differently across flavors (-1 vs 4294967295 vs 2^32-1). For
visual jitter (menu wobble, doodle placement) the range is identical and
the difference is invisible. For algorithms that must be bit-identical
across flavors (seeded hashes, world generation), mask to 32 bits
explicitly:

```lua
local h = compat.bxor(compat.band(a, 0xFFFFFFFF), compat.band(b, 0xFFFFFFFF))
```

## 4. `string.pack` / `string.unpack` (Lua 5.3+ binary packing)

No LuaJIT equivalent and no compat route — rewrite by hand with
`string.byte`, `string.char`, and arithmetic:

| You wrote | LuaJIT gets |
| --- | --- |
| `s = string.pack(">I4", n)` | `s = string.char(n >> 24 & 0xFF, ...)` via `bit.*` (see §3) |
| `n = string.unpack(">I4", s)` | accumulate `string.byte(s, 1, 4)` with `bit.lshift` per byte |

Most Usagi games do not touch binary packing (the engine's own formats —
save JSON, baked fonts, export bundles — are handled by the engine or the
shim). If yours does, port the specific format string deliberately.

## 5. Attributes (`<const>`, `<close>`)

LuaJIT rejects the attribute syntax. Strip the attribute; the variable
keeps the same value:

| You wrote | LuaJIT gets |
| --- | --- |
| `local MAX <const> = 8` | `local MAX = 8` |
| `local h <close> = ...` | `local h = ...` (close it explicitly, if it matters) |

`<const>` is a compile-time immutability promise; deleting it changes
nothing at runtime. `<close>` is a real destructor hook — if the resource
needs deterministic release, call the closer yourself in the right scope.

## 6. `goto` / `::labels::`

LuaJIT 2.1 (the runtime Love ships) actually SUPPORTS `goto` and
`::label::` (backported from Lua 5.2) — code that compiles under the
engine's lua55 flavor usually just works. Two honest notes:

- `compat.has_goto` tells you at runtime whether the host has native goto
  (it probes, it does not assume).
- If you need the pattern on a runtime WITHOUT goto, `compat.goto_load`
  (top-level block state machine) and `compat.continue()` /
  `compat.pcontinue(fn)` (the loop-skip idiom) are the port routes. See
  the compat.lua header — the emulation's limits (top-level labels only,
  no caller-scope preservation) are spelled out there, and
  `compat.pcontinue` is the answer for the common "skip this iteration"
  case.

## 7. Integer-division and numeric edge semantics

LuaJIT is a Lua 5.1 language: numbers are doubles, and there is no integer
subtype. Consequences you only need to care about in two places:

- `math.type(1)` returns nil under LuaJIT but "integer" under 5.5 —
  code branching on it should branch on `math.floor(x) == x` instead.
- Huge integer literals (past 2^53) lose precision everywhere; Usagi code
  never goes there, and seeded hashes should stay masked per §3.

## Worked example

A slice of lua55-flavored Usagi code and its LuaJIT-ready conversion:

```lua
-- Usagi (Lua 5.5 syntax)
local MAX_AMMO <const> = 12
local hash = 2166136261
for i = 1, #name do
  hash = (hash ~ name:byte(i)) * 16777619
  hash = hash & 0xFFFFFFFF
end
local half = #list // 2
for i, shot in ipairs(list) do
  if shot.spent then
    continue  -- not real Lua; see the note below
  end
  ammo += 1
end
```

```lua
-- Love2D (LuaJIT syntax)
require "lib.compat"   -- already at the top of main.lua
local MAX_AMMO = 12
local hash = 2166136261
for i = 1, #name do
  hash = compat.bxor(hash, name:byte(i)) * 16777619
  hash = compat.band(hash, 0xFFFFFFFF)
end
local half = math.floor(#list / 2)
for i, shot in ipairs(list) do
  compat.pcontinue(function()
    if shot.spent then
      compat.continue()
    end
    ammo = ammo + (1)
  end)
end
```

Note the loop: Lua has no `continue` statement (that line in the Usagi
version is pseudo-idiom), so the conversion shows the `pcontinue` wrapper
— the loop state survives because it is a plain return from an IIFE.

---

*Shipped by `usagi shim love2d` / `usagi loveify`; overwritten on repack.
The facts in this file are owned by `docs/0115-shim-love2d.md` §syntax
conversion; the user-facing steps live here.*
