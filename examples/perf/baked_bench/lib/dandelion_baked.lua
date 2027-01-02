-- lib/dandelion_baked.lua
-- Runtime half of the particle baker (tools/bake_particles.py).
-- A particle is drawn from its atlas ONLY when its live values match what was baked;
-- anything else (other radius, endpoint, color, duration, rotation) stays procedural.
local B = require("lib.gfx_batch")

local M = { enabled = true, scale_when_zoomed = false, dirty = false, pending = false,
            keep_order = false, data = {},
            exact_seed = false, record = false, seen = {}, wanted = {} }
local floor, abs, random = math.floor, math.abs, math.random

local manifest_loaded = false

-- Lazy-load manifest and validate images against gfx.has_img (which isn't
-- available until install_game_apis runs, AFTER load_script).
local function ensure_manifest()
    if manifest_loaded then return end
    manifest_loaded = true
    local ok, manifest = pcall(usagi.read_json, "dandelion/baked.json")
    if not ok or not manifest then return end
    M.wanted = manifest.wanted or {}
    for name, e in pairs(manifest.particles) do
        local complete = true
        for _, img in ipairs(e.images) do
            if not gfx.has_img(img) then complete = false end
        end
        if complete then
            e.fps = manifest.fps
            M.data[name] = e
        elseif usagi.IS_DEV then
            print("[dandelion] missing baked image for '" .. name .. "', drawing procedurally")
        end
    end
end

local matches = {}

---Called by dandelion before a particle is drawn procedurally.
-- v1.3 of gfx_batch queues prim runs and sprite groups in painter order,
-- so the old "flush pending sprites underneath" dance is gone: interleaved
-- baked sprites and procedural shapes batch without any flush, at exactly
-- the arrival order. Kept as a no-op for API compatibility.
function M.procedural()
end

-- numbers get a tolerance: a JSON round trip may differ in the last bit
local function same_value(a, b)
    if type(a) == "number" and type(b) == "number" then return abs(a - b) < 1e-9 end
    return a == b
end

-- values that change per cast: never worth recording
local GEOMETRY = { tx = true, ty = true, sa = true, arc = true, ha = true, ca = true,
                   fa = true, ang = true, length = true, vx = true, vy = true }
local noted = {}

-- remembers the values the game really spawns with, for bake_config.json "extra"
local function note(pt, name, e)
    if not e or e.cheap then return end
    local def = getmetatable(pt).__index
    local values, key = {}, { name }
    for _, k in ipairs(e.deps) do
        local x = pt[k]
        if x ~= def[k] then
            if GEOMETRY[k] or type(x) == "table" then return end
            values[k] = x
            key[#key + 1] = k .. "=" .. tostring(x)
        end
    end
    if pt.duration ~= def.duration then
        values.duration = pt.duration
        key[#key + 1] = "d=" .. tostring(pt.duration)
    end
    key = table.concat(key, ";")
    if noted[key] or next(values) == nil then return end
    noted[key] = true
    local list = M.seen[name] or {}
    M.seen[name] = list
    if #list < 12 then list[#list + 1] = values end
end

---Prints what was recorded, ready to paste into data/dandelion/bake_config.json.
function M.dump()
    if next(M.seen) == nil then print("[dandelion] nothing recorded") return end
    print(usagi.to_json({ extra = M.seen }))
end

---Called once per spawn, after params / vars / duration are final.
function M.attach(pt, name, vars)
    ensure_manifest()
    local e = M.data[name]
    if not e then
        if M.record then note(pt, name, M.wanted[name]) end
        return
    end
    if M.exact_seed and vars and vars.seed ~= nil then return end
    local n = 0
    for _, v in ipairs(e.variants) do
        local same = abs(pt.duration - v.duration) < 1e-4
        for _, key in ipairs(e.deps) do
            if not same then break end
            same = same_value(pt[key], v.values[key])
        end
        if same then n = n + 1; matches[n] = v end
    end
    if n == 0 then
        if M.record then note(pt, name, e) end
        return
    end
    local seed = vars and vars.seed                       -- a caller's seed picks the variant
    local v = matches[type(seed) == "number" and floor(abs(seed)) % n + 1 or random(n)]
    if e.rng then                                         -- keep dx/dy chunks consistent with the pixels
        pt.seed = v.seed
        pt.random_1, pt.random_2 = v.random[1], v.random[2]
        pt.random_3, pt.random_4 = v.random[3], v.random[4]
    end
    pt._bake, pt._bake_fps, pt._bake_images = v, e.fps, e.images
end

---Returns true when the particle was handled by its atlas.
function M.draw(pt, sx, sy, zoom, rotation)
    local v = pt._bake
    if not v or not M.enabled or rotation ~= 0 then return false end
    if zoom ~= 1 and not M.scale_when_zoomed then return false end
    local i = floor(pt.age * pt._bake_fps + 0.5) + 1
    if i > #v.map then i = #v.map end
    local cell = v.map[i]
    if cell == 0 then return true end                     -- intentionally empty frame
    local f = v.frames[cell]                              -- { page, x, y, w, h, ox, oy }
    -- v1.3 of gfx_batch: no flush here. The ordered merge queue emits the
    -- queued procedural prims and this sprite in arrival order, so the old
    -- "prims go underneath" flush (one draw call per interleaved particle —
    -- the baked-particles android regression) is unnecessary.
    local img = v and pt._bake_images[f[1]]
    local x, y = floor(sx + 0.5) + f[6] * zoom, floor(sy + 0.5) + f[7] * zoom
    local w, h = f[4] * zoom, f[5] * zoom
    if M.keep_order then
        gfx.img_sspr_ex(img, f[2], f[3], f[4], f[5], x, y, w, h,
            false, false, 0, gfx.COLOR_TRUE_WHITE, 1)
    else                                                  -- grouped by image + frame until the next flush
        B.sprite(img, f[2], f[3], f[4], f[5], x, y, w, h,
            false, false, gfx.COLOR_TRUE_WHITE, 1, 0)
        M.pending = true
    end
    return true
end

return M