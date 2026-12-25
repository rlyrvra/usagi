-- lib/compat.lua (v1.0.0)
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
-- Lua 5.5 note: an EXPLICIT nil env no longer falls back to the global
-- table there (the loaded chunk gets a nil _ENV and every global access
-- inside it fails). Forward env only when the caller supplied one.
local function compat_load(chunk, chunkname, mode, env)
    if is_lua51 and type(chunk) == "string" then
        local f, err = loadstring(chunk, chunkname)
        if f and env and setfenv then
            setfenv(f, env)
        end
        return f, err
    end
    if env then
        return load(chunk, chunkname, mode, env)
    end
    return load(chunk, chunkname, mode)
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
        local probe_src = "return function(__goto)\n"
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

    unpack = unpack,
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
