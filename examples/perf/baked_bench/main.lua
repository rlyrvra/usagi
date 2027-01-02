-- main.lua — baked-particles bench (isolated dandelion system)
--
-- Mirrors how be-the-bullet / kwak-survivors drive the dandelion system:
--   SetCamera/SetZoom each update, keep a steady particle population,
--   Update(dt) each update, DrawGroups("fx_world") each draw.
--
-- Scenario comes from data/bench.json:
--   { "target": 700, "mode": "baked", "seed": 20260102 }
--   mode: "baked" (use_baked=true) | "proc" (use_baked=false) | "off" (no fx)
-- The engine's USAGI_VERBOSE=1 per-second frame summary (fps, draw calls,
-- batches, texture binds, Lua heap) is the measurement output.

local D = require("lib.dandelion")

local bench = usagi.read_json("bench_active.json")
    or usagi.read_json("bench.json") or {}
local TARGET = bench.target or 700
local MODE = bench.mode or "baked"
local rng_seed = bench.seed or 20260102
-- Deterministic pixel-hash sampling (v1-vs-v2 painter-order check): every
-- 4 px of the PREVIOUS frame's RT snapshot folds into one integer hash,
-- printed every 60 ticks. Same seed + fixed dt = identical particle state
-- per frame index, so identical hash sequences = identical rendering.
-- Declared BEFORE the spawn helpers (they gate on it).
local HASH = bench.hash == true
local spawn_h = 0

-- steady-state spawner weights: mostly small trail/mote types like real
-- gameplay, periodic boss-class bursts (the two 1980x1980 page types).
local MIX = {
    { name = "bx_trail",         w = 26 },
    { name = "bx_arena_mote",    w = 18 },
    { name = "bx_spark",         w = 14 },
    { name = "bx_impact_burst",  w = 12 },
    { name = "bx_bubble_wake",   w = 10 },
    { name = "bx_death_flash",   w = 8 },
    { name = "bx_charge_tele",   w = 7 },
    { name = "bx_boss_scorch",   w = 5 },
    { name = "bx_shockwave",     w = 5 },
    { name = "bx_launch_ring",   w = 4 },
    { name = "bx_overdrive",     w = 3 },
    { name = "bx_boss_aura",     w = 2 },
    { name = "bx_boss_death",    w = 1 },
    { name = "bx_boss_death2",   w = 1 },
}
local W_TOTAL = 0
for _, m in ipairs(MIX) do W_TOTAL = W_TOTAL + m.w end



local function pick()
    local r = math.random(W_TOTAL)
    for _, m in ipairs(MIX) do
        r = r - m.w
        if r <= 0 then return m.name end
    end
    return MIX[1].name
end

local function top_up()
    local want = TARGET - D.Count()
    for _ = 1, want do
        local name = pick()
        local x, y = math.random(8, 312), math.random(8, 172)
        if HASH then
            spawn_h = (spawn_h * 31 + #name + x * 7 + y * 13) % 2147483647
        end
        D.Spawn(name, x, y)
    end
end

function _init()
    math.randomseed(rng_seed)
    D.SetSettings({ use_baked = (MODE == "baked") })
    D.SetCamera(0, 0)
    D.SetZoom(1)
    top_up()
    print(("bench init: mode=%s target=%d alive=%d")
        :format(MODE, TARGET, D.Count()))
end

local tick = 0
local hash_grid_step = 4

local function sample_hash()
    local h = 0
    local y = 0
    while y < 180 do
        local x = 0
        while x < 320 do
            local r, g, b, a = gfx.get_px(x, y)
            h = (h * 31 + ((r or 0) + 7 * (g or 0) + 13 * (b or 0)
                + 29 * (a or 0))) % 2147483647
            x = x + hash_grid_step
        end
        y = y + hash_grid_step
    end
    return h
end

-- One-shot dump: a compact 80x45 brightness map at the given tick (the
-- proc-mode nondeterminism hunt).
local DUMP_TICK = bench.dump_tick
if DUMP_TICK then
    local _orig_hash = sample_hash
    sample_hash = function()
        local h = _orig_hash()
        if tick == DUMP_TICK then
            local rows = {}
            for y = 0, 176, hash_grid_step do
                local row = {}
                for x = 0, 316, hash_grid_step do
                    local r, g, b = gfx.get_px(x, y)
                    local v = ((r or 0) + (g or 0) + (b or 0)) / 3
                    v = v - v % 1   -- floor, Lua 5.1-compatible (no // op)
                    row[#row + 1] = v >= 192 and "#" or v >= 96 and "+"
                        or v >= 32 and "." or " "
                end
                rows[#rows + 1] = table.concat(row)
            end
            print("DUMP-BEGIN")
            for _, row in ipairs(rows) do print(row) end
            print("DUMP-END")
        end
        return h
    end
end

function _update(dt)
    D.SetCamera(0, 0)
    D.SetZoom(1)
    tick = tick + 1
    if tick % 120 == 0 then
        print(("bench tick=%d alive=%d"):format(tick, D.Count()))
    end
    if tick % 60 == 0 and HASH then
        print(("bench hash tick=%d alive=%d h=%d sh=%d")
            :format(tick, D.Count(), sample_hash(), spawn_h))
    end
    top_up()
    -- Fixed dt: hash runs must be frame-index deterministic (real dt
    -- jitters; ages must not).
    D.Update(HASH and (1 / 60) or dt)
end

function _draw()
    gfx.clear(0)
    if MODE ~= "off" then
        D.DrawGroups("fx_world")
    end
    if not HASH then
        gfx.text(("m:%s t:%d a:%d"):format(MODE, TARGET, D.Count()),
            4, 4, gfx.COLOR_TRUE_WHITE)
    end
end
