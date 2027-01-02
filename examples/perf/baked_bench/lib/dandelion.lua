-- lib/dandelion.lua (v0.1)
-- v0.1: cull rect from Camera.cull_rect (centralized culling).
--[[ ###########
      CONSTANTS
     ########### ]]

local VALID_NAME_PATTERN = "^[a-z0-9_.-]+$"
local IMMUTABLE_PROPERTIES = { name = true, x = true, y = true, born = true }
local LOAD_PARTICLES = usagi.read_json("dandelion/particles.json")
local LOAD_EMITTERS = usagi.read_json("dandelion/emitters.json")

local PI = math.pi
local THIRD_OF_PI = PI / 3
local HALF_OF_PI = PI * 0.5
local FIVE_THIRDS_OF_PI = PI * 5 / 3
local TAU = PI * 2

-- v0.10: cache hot globals as locals. Was: gfx.COLOR_TRUE_WHITE / usagi.GAME_W / math.pi
-- global table lookups per particle (hundreds per frame).
local COLOR_TRUE_WHITE = gfx.COLOR_TRUE_WHITE
local GAME_W_HALF = usagi.GAME_W * 0.5
local GAME_H_HALF = usagi.GAME_H * 0.5

local total_spawned = 0

local DEFAULT = {
    PARTICLE_GROUP = "none",
    COLOR = COLOR_TRUE_WHITE,
    ALPHA = 1,
    TEXT = "'.'",
    TEXT_SCALE = 1,
    CIRCLE_RADIUS = 16,
    CIRCLE_OUTLINE = 1,
    TRIANGLE_SIZE = 16,
    LINE_LENGTH = 16,
    LINE_THICKNESS = 1,
    RECTANGLE_SIZE = 16,
    RECT_EMIT_SIZE = 16,
    CIRC_EMIT_RADIUS = 16,
    LINE_EMIT_LENGTH = 16,
    EMITTER_DISTRIBUTION = "random"
}

--[[ ################
      RUNTIME CACHES
     ################ ]]

local particle_metatables = {}
local particle_inst_mts  = {}   -- name -> shared { __index = def } (one per definition, not per spawn)
local emitter_metatables = {}
local particle_caches = {}
local emitter_cache = {}
local alive_particles = 0
local group_alive_counts = {}
local chunk_cache = {}
local last_emit = 0
local pending_spawns = {}

-- [ext] runtime settings, camera, clock, config provider
-- overflow: "drop" | "evict_oldest"; group_budgets: group -> { max = N, overflow = "drop"|"evict_oldest" }
-- `ordered` is accepted for backwards compatibility; dead particles are now purged every
-- frame for every group, so draw order is always oldest -> newest.
local settings = { max_particles = 3000, overflow = "drop", ordered = false,
                   group_budgets = {}, zoom_multiplier = 1.0, use_baked = false }
local cam_x, cam_y = 0, 0
local clock, use_clock = 0, false
local config_provider = nil
local scratch_v = {}  -- per-draw "let" variables, shared by every chunk of the particle being drawn
local scratch_dirty = false  -- true when scratch_v holds values that must be cleared before the next particle
-- v3.3.4 JIT: the wipe key list — lets the scratch wipe run as a numeric loop
-- instead of a pairs() hash walk (an inner loop the recorder cannot fold).
local scratch_keys = {}
local scratch_key_n = 0
local draw_zoom = 1.0        -- camera zoom for the particle currently being drawn (set by draw_particle)
local EMPTY_V = {}
local CULL_MARGIN      = 400
local cull_left, cull_right, cull_top, cull_bottom

local B = require("lib.gfx_batch")
local Camera = require("core.camera")
local Shapes = require("lib.dandelion_shapes").types
local Baked = require("lib.dandelion_baked")

-- [ext] time source: dandelion.Update(dt) drives an internal clock (respects hitstop/slow-mo/pause);
-- if Update is never called we fall back to usagi.elapsed like the original library.
local function now()
    if use_clock then return clock end
    return usagi.elapsed
end

--[[ ###############
      CHUNK ENV [ext]
     ############### ]]

local function hash_n(seed, idx)
    local h = math.sin(seed * 127.1 + idx * 311.7) * 43758.5453
    return h - math.floor(h)
end

local function hash2d(x, y, s)
    local h = math.sin(x * 127.1 + y * 311.7 + s * 74.7) * 43758.5453
    return h - math.floor(h)
end

local function smoothstep(t)
    if t < 0 then return 0 end
    if t > 1 then return 1 end
    return t * t * (3 - 2 * t)
end

local function noise2d(x, y, s)
    s = s or 0
    local xi, yi = math.floor(x), math.floor(y)
    local xf, yf = x - xi, y - yi
    local u, v = smoothstep(xf), smoothstep(yf)
    local a = hash2d(xi,     yi,     s)
    local b = hash2d(xi + 1, yi,     s)
    local c = hash2d(xi,     yi + 1, s)
    local d = hash2d(xi + 1, yi + 1, s)
    return (a * (1-u) + b * u) * (1-v) + (c * (1-u) + d * u) * v
end

local function fbm(x, y, s, octaves)
    octaves = octaves or 3
    local total, amp, freq, max_amp = 0, 1, 1, 0
    for _ = 1, octaves do
        total = total + noise2d(x * freq, y * freq, s) * amp
        max_amp = max_amp + amp
        amp = amp * 0.5
        freq = freq * 2
    end
    return total / max_amp
end

-- chunks see these helpers + color names (WHITE, RED, ...) + every global
local CHUNK_ENV = setmetatable({
    hash = hash_n, sin = math.sin, cos = math.cos, floor = math.floor, ceil = math.ceil,
    min = math.min, max = math.max, abs = math.abs, sqrt = math.sqrt, atan = math.atan,
    rad = math.rad, deg = math.deg, pi = math.pi, TAU = TAU, rand = math.random,
    clamp = util.clamp, lerp = util.lerp, flash = util.flash,
}, { __index = _G })
for _, name in ipairs({ "BLACK", "DARK_BLUE", "DARK_PURPLE", "DARK_GREEN", "BROWN", "DARK_GRAY",
    "LIGHT_GRAY", "WHITE", "RED", "ORANGE", "YELLOW", "GREEN", "BLUE", "INDIGO", "PINK", "PEACH",
    "TRUE_WHITE" }) do
    CHUNK_ENV[name] = gfx["COLOR_" .. name]
    CHUNK_ENV.noise = noise2d
    CHUNK_ENV.fbm   = fbm
end
-- Generate point arrays for polygon / polyline / etc.
-- All return {{x, y}, {x, y}, ...} in local coordinates.
CHUNK_ENV.points_line = function(n, x1, y1, x2, y2)
    local pts = {}
    for i = 0, n do
        local t = i / n
        pts[#pts + 1] = { x1 + (x2 - x1) * t, y1 + (y2 - y1) * t }
    end
    return pts
end

CHUNK_ENV.points_circle = function(n, r, cx, cy, start_a)
    local pts = {}
    start_a = start_a or 0
    for i = 0, n - 1 do
        local a = start_a + i / n * math.pi * 2
        pts[#pts + 1] = { (cx or 0) + math.cos(a) * r, (cy or 0) + math.sin(a) * r }
    end
    return pts
end

CHUNK_ENV.points_arc = function(n, r, a1, a2)
    local pts = {}
    for i = 0, n do
        local a = a1 + (a2 - a1) * i / n
        pts[#pts + 1] = { math.cos(a) * r, math.sin(a) * r }
    end
    return pts
end

CHUNK_ENV.points_wave = function(n, w, amp, waves)
    local pts = {}
    waves = waves or 1
    for i = 0, n do
        local t = i / n
        pts[#pts + 1] = {
            (t - 0.5) * w,
            math.sin(t * waves * math.pi * 2) * amp,
        }
    end
    return pts
end

CHUNK_ENV.points_spiral = function(n, r_in, r_out, turns)
    local pts = {}
    turns = turns or 3
    for i = 0, n do
        local t = i / n
        local a = t * turns * math.pi * 2
        local r = r_in + (r_out - r_in) * t
        pts[#pts + 1] = { math.cos(a) * r, math.sin(a) * r }
    end
    return pts
end

-- chunk signature: (self, emit, i, n, v) with locals p (progress 0..1) and f (fade = 1 - p)
--   i, n = repeat index / count of the current shape, v = table of `let` variables
-- `self._p` is computed once per object per frame (draw_particle / emit_particles) so chunks don't
-- repeat the age/duration division on every evaluation.
local CHUNK_HEAD = "return function (self, emit, i, n, v) local p = self._p or 0 local d = self.duration local f = 1 - p return "

-- Progress 0..1 with the original CHUNK_HEAD semantics (non-numeric duration -> 0, zero -> 1).
local function progress_of(self)
    local d = self.duration
    if type(d) == "number" then
        if d > 0 then return self.age / d end
        return 1
    end
    return 0
end

local IS_DEV = usagi.IS_DEV

local function eval_chunk(object, chunk)
    if type(chunk) ~= "string" then
        return chunk
    end

    local fn = chunk_cache[chunk]
    if type(fn) ~= "function" then
        local c, err = load(CHUNK_HEAD .. chunk .. " end", "expression", "t", CHUNK_ENV)
        if not c then
            if IS_DEV then
                print("[dandelion] bad chunk in '" .. (object.name or "?") ..
                    "': " .. tostring(chunk) .. " → compile failed: " .. tostring(err))
            end
            return nil
        end
        local ok, func = pcall(c)
        if not ok or type(func) ~= "function" then
            if IS_DEV then
                print("[dandelion] bad chunk in '" .. (object.name or "?") ..
                    "': " .. tostring(chunk) .. " → wrapper failed: " .. tostring(func))
            end
            return nil
        end
        chunk_cache[chunk] = func
        fn = func
    end

    if IS_DEV then
        local ok, result = pcall(fn, object, object.emitter,
            object._i or 1, object._n or 1, object._v or EMPTY_V)
        if not ok then
            print("[dandelion] chunk error in '" .. (object.name or "?") ..
                "': " .. tostring(chunk) .. " → " .. tostring(result))
            return nil
        end
        return result
    end

    return fn(object, object.emitter,
        object._i or 1, object._n or 1, object._v or EMPTY_V)
end

-- color fields may be numbers, color names ("WHITE") or chunks returning either
local function color_of(c)
    if c == nil then return COLOR_TRUE_WHITE end
    if type(c) == "string" then return CHUNK_ENV[c] or COLOR_TRUE_WHITE end
    return c
end

-- Fast path for the common `"color": "RED"` literal: resolve the name without
-- compiling/running a chunk (hundreds of shapes use static color names).
local function eval_color(particle, c)
    if type(c) == "number" then return c end
    if type(c) == "string" then
        local named = CHUNK_ENV[c]
        if named then return named end
    end
    return color_of(eval_chunk(particle, c))
end

-- [ext] params: { name = value | {"key", default} | {"section:key", default} }
-- The array form is split once at load into a spec record, and its resolved value is
-- memoised (config is static at runtime); invalidated by SetConfigProvider.
local function prep_params(params)
    if not params then return nil end
    local out = {}
    for k, spec in pairs(params) do
        if type(spec) == "table" and spec[1] ~= nil then
            local section, key = string.match(spec[1], "^([^:]+):(.+)$")
            if not section then key = spec[1] end
            out[#out + 1] = { k = k, cfg = true, section = section, key = key, default = spec[2] }
        else
            out[#out + 1] = { k = k, value = spec }
        end
    end
    return out
end

local function resolve_params(specs, target)
    if not specs then return end
    for i = 1, #specs do
        local s = specs[i]
        if s.cfg then
            local value = s.cached
            if value == nil and config_provider then
                value = config_provider(s.section, s.key)
                if value ~= nil then s.cached = value end
            end
            if value == nil then value = s.default end
            target[s.k] = value
        else
            target[s.k] = s.value
        end
    end
end

-- hoisted from the "line" branch so it isn't a closure allocated per shape per frame
local function finite(n)
    return type(n) == "number" and n == n and n ~= math.huge and n ~= -math.huge
end

--[[ #######
      SETUP
     ####### ]]

local raw_particles = {}
for _, particle in pairs(LOAD_PARTICLES) do
    if not particle.name then
        error("Particle is missing name!")
    end
    if not string.match(particle.name, VALID_NAME_PATTERN) then
        error("Particle name '" ..
            particle.name ..
            "' contains invalid characters. Valid characters are alphanumerics, or _ - .")
    end
    if raw_particles[particle.name] then
        error("Particle '" .. particle.name .. "' is a duplicate and should be renamed")
    end
    raw_particles[particle.name] = particle
end

-- [ext] `extends`: copy the base particle, override fields, merge params,
-- and compose shapes with pre_shapes / add_shapes
local resolved = {}
local function resolve_particle(def, stack)
    if resolved[def.name] then return resolved[def.name] end
    if not def.extends then
        resolved[def.name] = def
        return def
    end
    stack = stack or {}
    if stack[def.name] then
        error("Particle '" .. def.name .. "' has a circular extends chain")
    end
    stack[def.name] = true
    local base_raw = raw_particles[def.extends]
    if not base_raw then
        error("Particle '" .. def.name .. "' extends unknown particle '" .. def.extends .. "'")
    end
    local base = resolve_particle(base_raw, stack)

    local out = {}
    for k, v in pairs(base) do out[k] = v end
    for k, v in pairs(def) do
        if k ~= "params" and k ~= "extends" and k ~= "pre_shapes" and k ~= "add_shapes" then
            out[k] = v
        end
    end
    out.params = {}
    for k, v in pairs(base.params or {}) do out.params[k] = v end
    for k, v in pairs(def.params or {}) do out.params[k] = v end
    if def.pre_shapes or def.add_shapes then
        local shapes = {}
        for _, s in ipairs(def.pre_shapes or {}) do shapes[#shapes + 1] = s end
        for _, s in ipairs(out.shapes or {}) do shapes[#shapes + 1] = s end
        for _, s in ipairs(def.add_shapes or {}) do shapes[#shapes + 1] = s end
        out.shapes = shapes
    end
    stack[def.name] = nil
    resolved[def.name] = out
    return out
end

for name, raw in pairs(raw_particles) do
    local particle = resolve_particle(raw)
    local group = particle.group or "none"
    if not particle_caches[group] then particle_caches[group] = {} end
    particle_metatables[name] = particle
end

-- v0.11: precompile chunk functions directly onto each shape.
-- At load time, every string-valued shape field that IS a chunk expression
-- gets compiled into a function and stored as shape._fn_<field>. At draw
-- time, draw_shape checks shape._fn_<field> FIRST — if present, it calls the
-- function directly. This lets LuaJIT inline the call (fixed field name →
-- traceable). The old path went through eval_chunk → chunk_cache[string] →
-- fn(...) which is a DYNAMIC table lookup the JIT can't specialize on,
-- forcing de-interpretation for every chunk evaluation.
--
-- Also precompiles `let` chunks (stored at pair[3]) and `when`/`repeat` chunks.
local NON_CHUNK_STRING_FIELDS = {
    type = true, mode = true, anchor = true, axis = true,
    distribution = true, align = true, img = true,
}

local function precompile_chunk_string(str)
    local fn = chunk_cache[str]
    if type(fn) == "function" then return fn end
    local c, err = load(CHUNK_HEAD .. str .. " end", "expression", "t", CHUNK_ENV)
    if not c then
        if IS_DEV then
            print("[dandelion] precompile failed: " .. tostring(str)
                .. " → " .. tostring(err))
        end
        return nil
    end
    local ok, func = pcall(c)
    if not ok or type(func) ~= "function" then return nil end
    chunk_cache[str] = func
    return func
end

local function precompile_shape(shape)
    for field, value in pairs(shape) do
        if type(value) == "string" and not NON_CHUNK_STRING_FIELDS[field] then
            local fn = precompile_chunk_string(value)
            if fn then
                shape["_fn_" .. field] = fn
            end
        end
    end
    -- Precompile let chunks: pair = { name, chunk_string } → pair[3] = compiled fn
    if shape.let then
        for _, pair in ipairs(shape.let) do
            if type(pair[2]) == "string" then
                pair[3] = precompile_chunk_string(pair[2])
            elseif type(pair[2]) == "number" then
                -- Static value: wrap in a function that returns it.
                -- Actually, just leave pair[2] as a number; the eval path handles it.
            end
        end
    end
end

-- One metatable + one params spec list per definition (allocated once at load).
for name, particle in pairs(particle_metatables) do
    particle._params = prep_params(particle.params)
    particle_inst_mts[name] = { __index = particle }
    -- v0.11: precompile all shape chunk functions onto the shape definitions.
    if particle.shapes then
        for _, shape in ipairs(particle.shapes) do
            precompile_shape(shape)
            -- Recurse into group shapes
            if shape.type == "group" and shape.shapes then
                for _, sub in ipairs(shape.shapes) do
                    precompile_shape(sub)
                end
            end
        end
    end
end

for _, emitter in pairs(LOAD_EMITTERS) do
    if not emitter.name then
        error("Emitter is missing name!")
    end
    if not string.match(emitter.name, VALID_NAME_PATTERN) then
        error("Emitter name '" ..
            emitter.name ..
            "' contains invalid characters. Valid characters are alphanumerics, or _ - .")
    end
    if particle_metatables[emitter.name] or emitter_metatables[emitter.name] then
        error("Error creating emitter: '" .. emitter.name .. "' is a duplicate and should be renamed")
    end
    emitter._params = prep_params(emitter.params)
    emitter_metatables[emitter.name] = emitter
end

--[[ ####################
      INTERNAL FUNCTIONS
     #################### ]]

-- Caches are kept in spawn order (stable compaction), so the first non-dead, non-killed
-- entry in a group is its oldest live particle. Eviction uses a per-group cursor so a
-- burst that evicts many times in one frame stays O(1) amortized instead of rescanning
-- the killed prefix each call.
local evict_cursor = {}

local function next_live(group, cache)
    local i = evict_cursor[group] or 1
    local n = #cache
    while i <= n do
        local pt = cache[i]
        if not pt.dead and not pt.killed then return pt, i end
        i = i + 1
    end
    -- everything from the cursor to the end is dead/killed. Leave the cursor at n+1:
    -- the cache only grows at the tail until the next compaction, so newer spawns are
    -- picked up there without rescanning the killed prefix.
    evict_cursor[group] = i
    return nil
end

local function evict_oldest()
    local oldest, oldest_group, oldest_i
    for group, cache in pairs(particle_caches) do
        if #cache > 0 then
            local pt, i = next_live(group, cache)
            if pt and (not oldest or pt.born < oldest.born) then
                oldest, oldest_group, oldest_i = pt, group, i
            end
        end
    end
    if oldest then
        oldest.killed = true
        evict_cursor[oldest_group] = oldest_i + 1
    end
end

-- [ext] per-group eviction: only scans the target group's cache, so a burst
-- of comicvfx can evict its own oldest without touching skillvfx/sketchvfx.
local function evict_oldest_in_group(group)
    local cache = particle_caches[group]
    if not cache or #cache == 0 then return end
    local oldest, i = next_live(group, cache)
    if oldest then
        oldest.killed = true
        evict_cursor[group] = i + 1
    end
end

local function spawn_particle(name, x, y, vars)
    local particle = particle_metatables[name]
    local group    = particle.group or "none"

    if not particle.no_cull then
        -- [ext] 1) per-group budget
        local budget = settings.group_budgets[group]
        if budget then
            local g_alive = group_alive_counts[group] or 0
            if g_alive >= budget.max then
                if budget.overflow == "evict_oldest" then
                    evict_oldest_in_group(group)
                else
                    return
                end
            end
        end
        -- 2) global budget
        if settings.overflow == "evict_oldest" then
            if alive_particles >= settings.max_particles then evict_oldest() end
        elseif alive_particles > settings.max_particles then
            return
        end
    end

    local new_particle = setmetatable({ x = x, y = y, born = now(), age = 0, _p = 0 },
                                      particle_inst_mts[name])

    -- NEW: initialize tick counter so the first draw pass doesn't burst
    if new_particle.create_on_tick then
        new_particle._last_tick = 0
    end

    resolve_params(particle._params, new_particle)
    if vars then
        for k, v in pairs(vars) do
            if not IMMUTABLE_PROPERTIES[k] then
                new_particle[k] = v
            end
        end
    end

    new_particle.random_1 = math.random()
    new_particle.random_2 = math.random()
    new_particle.random_3 = math.random()
    new_particle.random_4 = math.random()
    if new_particle.seed == nil then new_particle.seed = math.random() * 10000 end

    -- Duration may be a plain number, a chunk, or the self-referential
    -- `self.duration or <default>` pattern. Vars are applied first, so a caller override is
    -- already a number here; clear the raw chunk string so `self.duration` inside the chunk
    -- resolves to nil and its `or <default>` branch fires instead of returning the chunk text.
    local duration = new_particle.duration
    if type(duration) == "string" then
        new_particle.duration = nil
        duration = eval_chunk(new_particle, duration)
    end
    if type(duration) ~= "number" then duration = 1 end
    new_particle.duration = duration
    Baked.attach(new_particle, name, vars)

    local group_cache = particle_caches[group]
    group_cache[#group_cache + 1] = new_particle
    alive_particles = alive_particles + 1
    group_alive_counts[group] = (group_alive_counts[group] or 0) + 1   -- [ext]
    total_spawned = total_spawned + 1
    return new_particle
end

local spawn

local function spawn_emitter(name, x, y, vars)
    local emitter = emitter_metatables[name]
    local new_emitter = { x = x, y = y, born = now() }
    for k, v in pairs(emitter) do new_emitter[k] = v end
    new_emitter.last_emit = {}
    new_emitter.random_1 = math.random()
    new_emitter.random_2 = math.random()
    new_emitter.random_3 = math.random()
    new_emitter.random_4 = math.random()

    -- [ext] burst emitters: spawn every listed particle right now and never enter the emitter cache.
    -- All params/vars given to the emitter are handed to each child (read them as self.<name>).
    if emitter.burst then
        local shared = {}
        resolve_params(emitter._params, shared)
        if vars then
            for k, v in pairs(vars) do
                if not IMMUTABLE_PROPERTIES[k] then shared[k] = v end
            end
        end
        if shared.seed == nil then shared.seed = math.random() * 10000 end
        shared.emitter = new_emitter
        local list = type(emitter.burst) == "table" and emitter.burst or emitter.particles or {}
        for _, entry in ipairs(list) do
            if type(entry) == "string" then
                -- spawn copies every field it needs, so the shared table can be reused safely
                spawn(entry, x, y, shared, "Emitter '" .. name .. "'")
            else
                local ov = entry.overrides
                if ov then
                    local child = {}
                    for k, v in pairs(shared) do child[k] = v end
                    for k, v in pairs(ov) do child[k] = v end
                    spawn(entry.name, x, y, child, "Emitter '" .. name .. "'")
                else
                    spawn(entry.name, x, y, shared, "Emitter '" .. name .. "'")
                end
            end
        end
        return new_emitter
    end

    new_emitter.age = 0
    new_emitter._p = 0
    if vars then
        for k, v in pairs(vars) do
            if not IMMUTABLE_PROPERTIES[k] then new_emitter[k] = v end
        end
    end
    local duration = new_emitter.duration
    if type(duration) == "string" then
        new_emitter.duration = nil
        duration = eval_chunk(new_emitter, duration)
    end
    if type(duration) ~= "number" then duration = 1 end
    new_emitter.duration = duration
    table.insert(emitter_cache, new_emitter)
    return new_emitter
end

spawn = function(name, x, y, vars, context)
    if particle_metatables[name] then
        return spawn_particle(name, x, y, vars)
    elseif emitter_metatables[name] then
        return spawn_emitter(name, x, y, vars)
    end
    error(context .. " tried to spawn particle/emitter '" .. name .. "' which does not exist")
end

local function outlined_text(text, x, y, color, outline)
    for i = -1, 1, 1 do
        for j = -1, 1, 1 do
            gfx.text(text, x + i, y + j, outline)
        end
    end
    gfx.text(text, x, y, color)
end

-- [ext] rotate a local point and translate to final position
local function xform_pt(px, py, cx, cy, cos_r, sin_r)
    return cx + px * cos_r - py * sin_r,
           cy + px * sin_r + py * cos_r
end

-- [ext] fill a world-space polygon via fan triangulation from vertex 1
local function fill_poly_local(pts, color, alpha)
    if #pts < 3 then return end
    for i = 2, #pts - 1 do
        B.tri_fill(
            pts[1][1], pts[1][2],
            pts[i][1], pts[i][2],
            pts[i + 1][1], pts[i + 1][2],
            color, alpha)
    end
end

-- [ext] stroke a polyline with optional taper
-- taper: "none" (default) | "in" (thick→thin) | "out" (thin→thick) | "both" (thin→thick→thin)
local function stroke_poly_local(pts, thickness, taper, color, alpha, close)
    if #pts < 2 then return end
    local base_t = thickness or 1
    local n_segs = close and #pts or (#pts - 1)
    for i = 1, n_segs do
        local a = pts[i]
        local b = pts[(i % #pts) + 1]
        local t = base_t
        if taper and taper ~= "none" then
            local prog = (i - 0.5) / n_segs
            local factor = 1
            if taper == "in" then factor = 1 - prog
            elseif taper == "out" then factor = prog
            elseif taper == "both" then factor = math.sin(prog * PI) end
            t = base_t * factor
        end
        if t > 0.5 then
            if t > 1.5 then
                B.line_ex(a[1], a[2], b[1], b[2], t, color, alpha)
            else
                B.line(a[1], a[2], b[1], b[2], color, alpha)
            end
        end
    end
end

-- [ext] tapered blade polygon (fan of filled triangles), same construction as SkillVFX's blade
local function blade_fill(x1, y1, x2, y2, max_width, segments, color, alpha)
    local dx, dy = x2 - x1, y2 - y1
    local len = math.sqrt(dx * dx + dy * dy)
    local nx, ny = 0, 0
    if len > 0.01 then nx, ny = -dy / len, dx / len end
    local tx, ty, bx, by = {}, {}, {}, {}
    for i = 0, segments do
        local t = i / segments
        local w = max_width * math.sin(t * PI)
        local px, py = x1 + dx * t, y1 + dy * t
        tx[i + 1], ty[i + 1] = px + nx * w, py + ny * w
        bx[i + 1], by[i + 1] = px - nx * w, py - ny * w
    end
    local qx, qy = {}, {}
    local m = segments + 1
    for i = 1, m do qx[i], qy[i] = tx[i], ty[i] end
    for i = m, 1, -1 do qx[#qx + 1], qy[#qy + 1] = bx[i], by[i] end
    for i = 2, #qx - 1 do
        B.tri_fill(qx[1], qy[1], qx[i], qy[i], qx[i + 1], qy[i + 1], color, alpha)
    end
end

local function draw_shape(particle, shape, cx, cy, cos_r, sin_r, propagated_rotation)
    local zoom = draw_zoom
    local emit = particle.emitter
    local pi, pn, pv = particle._i or 1, particle._n or 1, particle._v or EMPTY_V

    -- v0.11: use precompiled functions (shape._fn_<field>) instead of eval_chunk.
    -- The JIT can inline these because the field name is fixed (shape._fn_dx etc.),
    -- unlike eval_chunk which does a dynamic chunk_cache[string] lookup.
    local fn, v

    fn = shape._fn_dx
    v = fn and fn(particle, emit, pi, pn, pv) or shape.dx or 0
    local offset_x = (type(v) == "number" and v or 0) * zoom

    fn = shape._fn_dy
    v = fn and fn(particle, emit, pi, pn, pv) or shape.dy or 0
    local offset_y = (type(v) == "number" and v or 0) * zoom

    local final_x = cx + offset_x * cos_r - offset_y * sin_r
    local final_y = cy + offset_x * sin_r + offset_y * cos_r

    -- Color: precompiled fn returns a number (from CHUNK_ENV) or a string (color name).
    fn = shape._fn_color
    local color
    if fn then
        local c = fn(particle, emit, pi, pn, pv)
        if type(c) == "number" then color = c
        elseif type(c) == "string" then color = CHUNK_ENV[c] or COLOR_TRUE_WHITE
        else color = COLOR_TRUE_WHITE end
    elseif type(shape.color) == "number" then
        color = shape.color
    elseif type(shape.color) == "string" then
        color = CHUNK_ENV[shape.color] or COLOR_TRUE_WHITE
    else
        color = COLOR_TRUE_WHITE
    end

    fn = shape._fn_alpha
    v = fn and fn(particle, emit, pi, pn, pv) or shape.alpha or 1
    local alpha = (type(v) == "number" and v or 1)

    local kind = shape.type

    if type(final_x) ~= "number" then final_x = cx end
    if type(final_y) ~= "number" then final_y = cy end
    if alpha <= 0 then return end

    -- v0.11: precompiled rotate
    fn = shape._fn_rotate
    v = fn and fn(particle, emit, pi, pn, pv) or shape.rotate or 0
    local local_rot = (type(v) == "number" and v or 0)
    local total_rot = propagated_rotation + local_rot

    if kind == "pixel" then
        B.px(final_x, final_y, color, alpha)
    elseif kind == "text" then
        -- TODO: add to other modules
        local outline = shape.outline ~= nil and eval_color(particle, shape.outline) or nil
        local shadow  = shape.shadow  ~= nil and eval_color(particle, shape.shadow)  or nil
        local text = tostring(eval_chunk(particle, shape.text or DEFAULT.TEXT))
        local scale = eval_chunk(particle, shape.scale or DEFAULT.TEXT_SCALE) * zoom
        local rotation = eval_chunk(particle, shape.rotation or 0) * math.pi + total_rot

        local alignment = 0
        if shape.align == "center" then
            alignment = scale * usagi.measure_text(text) / 2
        elseif shape.align == "right" then
            alignment = scale * usagi.measure_text(text)
        end

        if outline then
            for i = -1, 1, 1 do
                for j = -1, 1, 1 do
                    B.text_ex("" .. text, final_x - alignment + i * scale, final_y + j * scale, scale, rotation,
                        outline, alpha)
                end
            end
        elseif shadow then
            B.text_ex("" .. text, final_x + scale - alignment, final_y + scale, scale, rotation, shadow, alpha)
        end
        B.text_ex("" .. text, final_x - alignment, final_y, scale, rotation, color, alpha)
    elseif kind == "circle" then
        fn = shape._fn_radius
        v = fn and fn(particle, emit, pi, pn, pv) or shape.radius or DEFAULT.CIRCLE_RADIUS
        local radius = (type(v) == "number" and v or DEFAULT.CIRCLE_RADIUS) * zoom
        if shape.mode == "line" then
            B.circ(final_x, final_y, radius, color, alpha)
        elseif shape.mode == "ring" then
            fn = shape._fn_thickness
            v = fn and fn(particle, emit, pi, pn, pv) or shape.thickness or 1
            B.circ_ex(final_x, final_y, radius, (type(v) == "number" and v or 1) * zoom, color, alpha)
        elseif shape.outline then
            fn = shape._fn_outline
            v = fn and fn(particle, emit, pi, pn, pv) or shape.outline or DEFAULT.CIRCLE_OUTLINE
            local outline = (type(v) == "number" and v or DEFAULT.CIRCLE_OUTLINE) * zoom
            B.circ_ex(final_x, final_y, radius + outline / 2, outline, color, alpha)
        else
            B.circ_fill(final_x, final_y, radius, color, alpha)
        end
    elseif kind == "triangle" then
        local size = eval_chunk(particle, shape.size or DEFAULT.TRIANGLE_SIZE) * zoom
        local rotation = -(eval_chunk(particle, shape.rotation or 0) * PI + total_rot)
        local x, y = final_x, final_y
        local x1, y1 = x + math.sin(rotation + THIRD_OF_PI) * size, y + math.cos(rotation + THIRD_OF_PI) * size
        local x2, y2 = x + math.sin(rotation + PI) * size, y + math.cos(rotation + PI) * size
        local x3, y3 = x + math.sin(rotation + FIVE_THIRDS_OF_PI) * size,
            y + math.cos(rotation + FIVE_THIRDS_OF_PI) * size
        if shape.hollow then
            if shape.thickness then
                B.tri_ex(x1, y1, x2, y2, x3, y3, eval_chunk(particle, shape.thickness) * zoom, color, alpha)
            else
                B.tri(x1, y1, x2, y2, x3, y3, color, alpha)
            end
        else
            B.tri_fill(x1, y1, x2, y2, x3, y3, color, alpha)
        end
    elseif kind == "line" then
        local x1, y1 = final_x, final_y
        local x2, y2
        if shape.tx ~= nil or shape.ty ~= nil then -- [ext] explicit end offset
            fn = shape._fn_tx
            v = fn and fn(particle, emit, pi, pn, pv) or shape.tx or 0
            x2 = x1 + (type(v) == "number" and v or 0) * zoom
            fn = shape._fn_ty
            v = fn and fn(particle, emit, pi, pn, pv) or shape.ty or 0
            y2 = y1 + (type(v) == "number" and v or 0) * zoom
        else
            fn = shape._fn_length
            v = fn and fn(particle, emit, pi, pn, pv) or shape.length or DEFAULT.LINE_LENGTH
            local length = type(v) == "number" and v or DEFAULT.LINE_LENGTH
            local rotation
            if shape.angle ~= nil then
                fn = shape._fn_angle
                v = fn and fn(particle, emit, pi, pn, pv) or shape.angle or 0
                rotation = (type(v) == "number" and v or 0) + total_rot
            else
                fn = shape._fn_rotation
                v = fn and fn(particle, emit, pi, pn, pv) or shape.rotation or 0
                rotation = (type(v) == "number" and v or 0) * PI + total_rot
            end
            local vec = util.vec_from_angle(rotation, length)
            if shape.centered then
                x1 = x1 - (vec.x / 2)
                y1 = y1 - (vec.y / 2)
            end
            x2, y2 = x1 + vec.x, y1 + vec.y
        end
        if not (finite(x1) and finite(y1) and finite(x2) and finite(y2)) then return end
        if not (type(alpha) == "number" and alpha > 0.01) then return end
        local ldx, ldy = x2 - x1, y2 - y1
        if ldx*ldx + ldy*ldy < 0.01 then return end

        if shape.thickness ~= nil then
            fn = shape._fn_thickness
            v = fn and fn(particle, emit, pi, pn, pv) or shape.thickness
            local t = type(v) == "number" and v or 0
            if not (finite(t) and t > 0) then return end
            B.line_ex(x1, y1, x2, y2, t * zoom, color, alpha)
        else
            B.line(x1, y1, x2, y2, color, alpha)
        end
    elseif kind == "rectangle" then
        fn = shape._fn_width
        v = fn and fn(particle, emit, pi, pn, pv) or shape.width or DEFAULT.RECTANGLE_SIZE
        local width = (type(v) == "number" and v or DEFAULT.RECTANGLE_SIZE) * zoom
        fn = shape._fn_height
        v = fn and fn(particle, emit, pi, pn, pv) or shape.height or DEFAULT.RECTANGLE_SIZE
        local height = (type(v) == "number" and v or DEFAULT.RECTANGLE_SIZE) * zoom
        local half_width, half_height = width / 2, height / 2
        fn = shape._fn_outline
        v = fn and fn(particle, emit, pi, pn, pv) or shape.outline or 1
        local outline = (type(v) == "number" and v or 1) * zoom
        if shape.rotation and shape.rotation ~= 0 then
            fn = shape._fn_rotation
            v = fn and fn(particle, emit, pi, pn, pv) or shape.rotation or 0
            local rotation = (type(v) == "number" and v or 0) * PI + total_rot
            local cr, sr = math.cos(rotation), math.sin(rotation)
            local x1 = final_x - half_width * cr + half_height * sr
            local y1 = final_y - half_width * sr - half_height * cr
            local x2 = final_x + half_width * cr + half_height * sr
            local y2 = final_y + half_width * sr - half_height * cr
            local x3 = final_x + half_width * cr - half_height * sr
            local y3 = final_y + half_width * sr + half_height * cr
            local x4 = final_x - half_width * cr - half_height * sr
            local y4 = final_y - half_width * sr - half_height * cr
            if shape.outline then
                B.line_ex(x1, y1, x2, y2, outline, color, alpha)
                B.line_ex(x2, y2, x3, y3, outline, color, alpha)
                B.line_ex(x3, y3, x4, y4, outline, color, alpha)
                B.line_ex(x4, y4, x1, y1, outline, color, alpha)
            else
                B.tri_fill(x1, y1, x2, y2, x4, y4, color, alpha)
                B.tri_fill(x3, y3, x2, y2, x4, y4, color, alpha)
            end
        else
            local left, top = final_x - half_width, final_y - half_height
            if shape.anchor == "topleft" then left, top = final_x, final_y end -- [ext]
            if shape.outline then
                B.rect_ex(left, top, width, height, outline, color, alpha)
            else
                B.rect_fill(left, top, width, height, color, alpha)
            end
        end
    elseif kind == "blade" then -- [ext] tapered cut from here to (tx, ty)
        blade_fill(final_x, final_y,
                    final_x + eval_chunk(particle, shape.tx or 0) * zoom,
                    final_y + eval_chunk(particle, shape.ty or 0) * zoom,
                    eval_chunk(particle, shape.width or 4) * zoom,
                    math.floor(eval_chunk(particle, shape.segments or 8)),
                    color, alpha)
    elseif kind == "bolt" then -- [ext] jagged lightning polyline from here to (tx, ty)
        local tx = eval_chunk(particle, shape.tx or 0)
        local ty = eval_chunk(particle, shape.ty or 0)
        local segments = math.floor(eval_chunk(particle, shape.segments or 8))
        local jitter = eval_chunk(particle, shape.jitter or 0)
        local seed = eval_chunk(particle, shape.seed or particle.seed)
        local index_offset = eval_chunk(particle, shape.index_offset or 0)
        local glow = shape.glow and eval_color(particle, shape.glow) or nil
        local axis = shape.axis and eval_chunk(particle, shape.axis) or nil
        local thickness = eval_chunk(particle, shape.thickness or 1)     -- NEW
        local glow_off = thickness > 1 and (thickness * 0.6) or 1        -- NEW
        local len = math.sqrt(tx * tx + ty * ty)
        local nx, ny = -ty, tx
        if len > 0.01 then nx, ny = nx / len, ny / len end
        local prev_x, prev_y = final_x, final_y
        for s = 1, segments do
            local t = s / segments
            local bx, by = final_x + tx * t, final_y + ty * t
            if s < segments or shape.jitter_ends then
                local off = (hash_n(seed, s + index_offset) - 0.5) * 2 * jitter
                if axis == "x" then
                    bx = bx + off
                else
                    bx, by = bx + nx * off, by + ny * off
                end
            end
            if glow then
                if thickness > 1 then
                    B.line_ex(prev_x - glow_off, prev_y, bx - glow_off, by, thickness, glow, alpha)
                    B.line_ex(prev_x + glow_off, prev_y, bx + glow_off, by, thickness, glow, alpha)
                else
                    B.line(prev_x - 1, prev_y, bx - 1, by, glow, alpha)
                    B.line(prev_x + 1, prev_y, bx + 1, by, glow, alpha)
                end
            end
            if thickness > 1 then
                B.line_ex(prev_x, prev_y, bx, by, thickness, color, alpha)
            else
                B.line(prev_x, prev_y, bx, by, color, alpha)
            end
            prev_x, prev_y = bx, by
        end
    elseif Shapes[kind] then
        Shapes[kind](eval_chunk, particle, shape, final_x, final_y, color, alpha, zoom, total_rot)
    elseif kind == "img" then -- named image from sprites/<name>.png
        local img = shape.img
        if not img or not gfx.has_img(img) then return end
        -- v1.3 of gfx_batch: queue through the batcher instead of
        -- flush + immediate draw — identical painter's order (the queue
        -- emits in arrival order), and same-signature sprites batch into
        -- one draw. With the engine atlas the group shares one page
        -- texture, so the draw adds no texture bind either.
        local flip_x = eval_chunk(particle, shape.flip_x or false) and true or false
        local flip_y = eval_chunk(particle, shape.flip_y or false) and true or false
        local rotation = eval_chunk(particle, shape.rotation or 0) * PI + total_rot
        local tint = shape.tint and eval_color(particle, shape.tint) or color
        local iw, ih = gfx.img_size(img)
        local sx = eval_chunk(particle, shape.sx or 0)
        local sy = eval_chunk(particle, shape.sy or 0)
        local sw = eval_chunk(particle, shape.sw or iw)
        local sh = eval_chunk(particle, shape.sh or ih)
        if shape.frames then -- horizontal strip; `frame` (0-based) overrides `fps`
            sw = eval_chunk(particle, shape.sw or (iw / shape.frames))
            local idx = shape.frame and eval_chunk(particle, shape.frame)
                or particle.age * eval_chunk(particle, shape.fps or 12)
            sx = sx + (math.floor(idx) % shape.frames) * sw
        end
        local dw = eval_chunk(particle, shape.dw or sw) * zoom
        local dh = eval_chunk(particle, shape.dh or sh) * zoom
        local x, y = final_x, final_y
        if shape.anchor ~= "topleft" then x, y = x - dw * 0.5, y - dh * 0.5 end
        B.sprite(img, sx, sy, sw, sh, x, y, dw, dh,
            flip_x, flip_y, tint, alpha, rotation)
    elseif kind == "sprite" then
        local index  = eval_chunk(particle, shape.index or 1)
        local flip_x = eval_chunk(particle, shape.flip_x or false)
        local flip_y = eval_chunk(particle, shape.flip_y or false)
        local rotation = eval_chunk(particle, shape.rotation or 0) * PI + total_rot
        local tint = eval_color(particle, shape.tint or COLOR_TRUE_WHITE)
        if shape.sx then
            -- explicit source rect: queue through the batcher (v1.3 keeps
            -- painter's order across prim/sprite interleaves without a flush)
            local sx = eval_chunk(particle, shape.sx)
            local sy = eval_chunk(particle, shape.sy)
            local sw = eval_chunk(particle, shape.sw)
            local sh = eval_chunk(particle, shape.sh)
            local dw = eval_chunk(particle, shape.dw or sw) * zoom
            local dh = eval_chunk(particle, shape.dh or sh) * zoom
            B.sprite(nil, sx, sy, sw, sh, final_x, final_y, dw, dh,
                flip_x, flip_y, tint, alpha, rotation)
        else
            B.flush()
            gfx.spr_ex(index, final_x, final_y, flip_x, flip_y, rotation, tint, alpha)
        end
    end
end

-- [ext] shape loop with `repeat`, `let`, `when`, and nested `group` shapes.
-- Children of a group inherit the group's i / n / let variables.
local function run_shapes(particle, shapes, cx, cy, cos_r, sin_r, propagated_rotation)
    local emit = particle.emitter
    for _, shape in ipairs(shapes) do
        local saved_i, saved_n = particle._i, particle._n
        local repeating = shape["repeat"] ~= nil
        local count = 1
        if repeating then
            -- v0.11: use precompiled repeat fn if available
            local fn = shape._fn_repeat
            if fn then
                local v = fn(particle, emit, particle._i or 1, particle._n or 1, particle._v or EMPTY_V)
                count = math.floor(type(v) == "number" and v or 0)
            else
                count = math.floor(eval_chunk(particle, shape["repeat"]) or 0)
            end
        end
        for i = 1, count do
            if repeating then particle._i, particle._n = i, count end
            if shape.let then
                scratch_dirty = true
                for _, pair in ipairs(shape.let) do
                    -- v0.11: use precompiled let fn (pair[3]) if available
                    local fn = pair[3]
                    if fn then
                        scratch_v[pair[1]] = fn(particle, emit, i, count, particle._v or EMPTY_V)
                    else
                        scratch_v[pair[1]] = eval_chunk(particle, pair[2])
                    end
                end
            end
            -- v0.11: use precompiled when fn if available
            local when_ok = true
            if shape.when ~= nil then
                local fn = shape._fn_when
                if fn then
                    when_ok = fn(particle, emit, i, count, particle._v or EMPTY_V)
                else
                    when_ok = eval_chunk(particle, shape.when)
                end
            end
            if when_ok then
                if shape.type == "group" then
                    run_shapes(particle, shape.shapes or {}, cx, cy, cos_r, sin_r, propagated_rotation)
                else
                    draw_shape(particle, shape, cx, cy, cos_r, sin_r, propagated_rotation)
                end
            end
        end
        particle._i, particle._n = saved_i, saved_n
    end
end

local function draw_particle(particle)
    if not particle.shapes then return end

    -- age / progress are refreshed for every particle once per frame by update_particles(),
    -- which always runs before the first draw of the frame (see emit()).
    -- v3.3.4 JIT: the wipe is a NUMERIC loop over a recorded key list now —
    -- the old `for k in pairs(scratch_v)` was an inner hash-loop inside the
    -- per-particle draw trace ("inner loop in root trace" @ 420/1176).
    if scratch_dirty then
        for k = 1, scratch_key_n do
            scratch_v[scratch_keys[k]] = nil
        end
        scratch_key_n = 0
        scratch_dirty = false
    end
    particle._v, particle._i, particle._n = scratch_v, 1, 1
    if particle.let then
        scratch_dirty = true
        local lets = particle.let
        for li = 1, #lets do
            local pair = lets[li]
            local name = pair[1]
            scratch_v[name] = eval_chunk(particle, pair[2])
            scratch_key_n = scratch_key_n + 1
            scratch_keys[scratch_key_n] = name
        end
    end

    -- v0.10: skip eval_chunk for nil dx/dy/mx/my. Most particles don't have these
    -- fields, so the v0.1 pattern called eval_chunk(particle, 0) 4x per particle for
    -- nothing. Each call is a function call + type check; skipping when nil is a
    -- pure branch.
    local wx = particle.x
    local pdx = particle.dx
    if pdx then wx = wx + eval_chunk(particle, pdx) end
    local pmx = particle.mx
    if pmx then wx = wx + eval_chunk(particle, pmx) end
    local wy = particle.y
    local pdy = particle.dy
    if pdy then wy = wy + eval_chunk(particle, pdy) end
    local pmy = particle.my
    if pmy then wy = wy + eval_chunk(particle, pmy) end

    -- NEW: bezier path (see extension 8)
    if particle.path and particle.path.points then
        local pts = particle.path.points
        local d = particle.duration
        local raw_p = (d and d > 0) and (particle.age / d) or 0
        if raw_p > 1 then raw_p = 1 end
        local ep = raw_p
        local ease = particle.path.ease
        if ease == "smooth" or ease == "in_out" then
            ep = smoothstep(raw_p)
        elseif ease == "in" then
            ep = raw_p * raw_p
        elseif ease == "out" then
            ep = 1 - (1 - raw_p) * (1 - raw_p)
        end
        if #pts == 3 then
            local t, u = ep, 1 - ep
            wx = wx + u*u*pts[1][1] + 2*u*t*pts[2][1] + t*t*pts[3][1]
            wy = wy + u*u*pts[1][2] + 2*u*t*pts[2][2] + t*t*pts[3][2]
        elseif #pts == 4 then
            local t, u = ep, 1 - ep
            wx = wx + u*u*u*pts[1][1] + 3*u*u*t*pts[2][1] + 3*u*t*t*pts[3][1] + t*t*t*pts[4][1]
            wy = wy + u*u*u*pts[1][2] + 3*u*u*t*pts[2][2] + 3*u*t*t*pts[3][2] + t*t*t*pts[4][2]
        end
    end

    particle.prev_x, particle.prev_y = wx, wy

    -- v0.10: same nil-skip for particle.rotation.
    local rotation = 0
    local prot = particle.rotation
    if prot then rotation = eval_chunk(particle, prot) * PI end
    local propagated = particle.rotate_shapes and rotation or 0
    local cos_r, sin_r
    if rotation ~= 0 then
        cos_r, sin_r = math.cos(rotation), math.sin(rotation)
    else
        cos_r, sin_r = 1, 0
    end

    -- v0.10: GAME_W_HALF / GAME_H_HALF are module constants (was: usagi.GAME_W * 0.5
    -- computed per particle — a global table lookup + multiply on the hottest path).
    local zoom = settings.zoom_multiplier or 1.0
    local sx, sy
    if particle.screen_space then
        sx, sy = wx, wy
        zoom = 1.0
    else
        local ux = wx - cam_x
        local uy = wy - cam_y
        sx = GAME_W_HALF + (ux - GAME_W_HALF) * zoom
        sy = GAME_H_HALF + (uy - GAME_H_HALF) * zoom
    end

    if not particle.screen_space and not particle.no_cull then
        if wx < cull_left or wx > cull_right
           or wy < cull_top  or wy > cull_bottom then
            return
        end
    end

    draw_zoom = zoom

    if settings.use_baked and Baked.draw(particle, sx, sy, zoom, rotation) then return end
    Baked.dirty = true
    run_shapes(particle, particle.shapes, sx, sy, cos_r, sin_r, propagated)
end

--[[ ##################
      EMITTER SHAPES
     ################## ]]

-- produces a random position within or on the edge of a rectangle of some width and height
local function rectangle_emitter(emitter, config, i, max)
    local percent = i / max
    local width = eval_chunk(emitter, config.width or DEFAULT.RECT_EMIT_SIZE)
    local height = eval_chunk(emitter, config.height or DEFAULT.RECT_EMIT_SIZE)
    local distribution = config.distribution or DEFAULT.EMITTER_DISTRIBUTION

    local x, y = 0, 0
    if config.outline then
        if distribution == "even" then
            local side = i % 4
            if side == 0 then
                x = percent * width - width * 0.5
                y = height * -0.5
            elseif side == 1 then
                x = width * -0.5
                y = percent * height - height * 0.5
            elseif side == 2 then
                x = percent * width - width * 0.5
                y = height * 0.5
            else
                x = width * 0.5
                y = percent * height - height * 0.5
            end
        else
            if math.random() > 0.5 then
                x = math.random(0, 1) * width - width * 0.5
                y = math.random() * height - height * 0.5
            else
                x = math.random() * width - width * 0.5
                y = math.random(0, 1) * height - height * 0.5
            end
        end
    else
        x = math.random() * width - width * 0.5
        y = math.random() * height - height * 0.5
    end
    return x, y
end

-- produces a random position within or on the edge of a circle of some radius
local function circle_emitter(emitter, config, i, max)
    local percent = i / max
    local radius = eval_chunk(emitter, config.radius or DEFAULT.CIRC_EMIT_RADIUS)
    local distribution = config.distribution or "random"
    local rotation = eval_chunk(emitter, config.rotation or 0)
    local motion = eval_chunk(emitter, config.motion or 0)
    local direction = eval_chunk(emitter, config.direction or 0) + 0.5

    local a = math.random
    if distribution == "even" then
        a = function() return percent end
    end

    local x, y
    local angle = math.pi * (2 * a() + rotation)
    local ax, ay = math.cos(angle), math.sin(angle)
    if not config.outline then
        x = ax * a() * radius
        y = ay * a() * radius
    else
        x = ax * radius
        y = ay * radius
    end

    local mx = "self.age * " .. math.cos(angle + (direction + 0.5) * math.pi) * -motion
    local my = "self.age * " .. math.sin(angle + (direction + 0.5) * math.pi) * -motion
    return x, y, mx, my
end

-- produces a random position on one of two lines of some length separated by some thickness
local function line_emitter(emitter, config, i, max)
    local percent = i / max
    local length = eval_chunk(emitter, config.length or DEFAULT.LINE_EMIT_LENGTH)
    local thickness = eval_chunk(emitter, config.thickness or 0)
    local rotation = eval_chunk(emitter, config.rotation or 0)
    local motion = eval_chunk(emitter, config.motion or 0)
    local direction = eval_chunk(emitter, config.direction or 0) + 0.5
    local distribution = config.distribution or DEFAULT.EMITTER_DISTRIBUTION

    local a = math.random
    local side = 1
    if distribution == "even" then
        a = function() return percent end
        side = i % 2 == 0 and 1 or -1
    else
        side = math.random() > 0.5 and 1 or -1
    end

    local x = math.cos(math.pi * rotation) * length
    local y = math.sin(math.pi * rotation) * length
    local y_offset = math.sin(HALF_OF_PI + rotation * math.pi) * thickness * side * 0.5
    local x_offset = math.cos(HALF_OF_PI + rotation * math.pi) * thickness * side * 0.5

    local x_velocity, y_velocity = nil, nil
    local rand = a()
    if motion ~= 0 then
        if side == -1 then direction = 1 - direction end
        x_velocity = "self.age * " .. math.cos((rotation + direction) * math.pi) * motion * side
        y_velocity = "self.age * " .. math.sin((rotation + direction) * math.pi) * motion * side
    end

    local center = config.centered and 0.5 or 0
    x = x * (rand - center)
    y = y * (rand - center)
    return x + x_offset, y + y_offset, x_velocity, y_velocity
end

local emitter_shape_function = {
    ["rectangle"] = rectangle_emitter,
    ["circle"] = circle_emitter,
    ["line"] = line_emitter
}

local NO_SHAPE = function(_, _, _, _) return 0, 0 end

local function emit_particles(emitter)
    local particles = emitter.particles
    if not particles then return end

    local age = now() - emitter.born
    emitter.age = age
    emitter._p = progress_of(emitter)
    local dx = eval_chunk(emitter, emitter.dx or 0)
    local dy = eval_chunk(emitter, emitter.dy or 0)

    for i, particle in ipairs(particles) do
        if not particle.name then
            error("A shape from emitter '" .. emitter.name .. "' is missing a particle name")
        end
        if particle.name == emitter.name then
            error("A shape from emitter '" .. emitter.name .. "' is looping")
        end

        if particle.delay then
            if particle.delay > 0 and particle.delay > age then goto continue end
            if particle.delay < 0 and (emitter.duration + particle.delay < age) then goto continue end
        end

        local shape_function = emitter_shape_function[particle.shape] or NO_SHAPE

        local frequency = particle.frequency or 1
        local emit_count = math.floor(age / frequency)

        if emitter.last_emit[i] ~= emit_count then
            emitter.last_emit[i] = emit_count
            local count = particle.count or 1
            -- Reuse one vars table per particle definition; spawn() copies every
            -- field into the instance immediately, so sharing is safe.
            local vars = particle._vars
            if not vars then vars = {}; particle._vars = vars end
            local ov = particle.overrides
            if ov then for k, v in pairs(ov) do vars[k] = v end end
            vars.emitter = emitter
            for j = 1, count do
                local sx, sy, mx, my = shape_function(emitter, particle, j, count)
                vars.mx, vars.my = mx, my
                spawn(particle.name, emitter.x + dx + sx, emitter.y + dy + sy, vars, "Emitter '" .. emitter.name .. "'")
            end
        end
        ::continue::
    end
end

local function drain_pending()
    if #pending_spawns == 0 then return end
    local t = now()
    for i = #pending_spawns, 1, -1 do
        if pending_spawns[i].at <= t then
            local p = pending_spawns[i]
            spawn(p.name, p.x, p.y, p.vars, "SpawnSequence")
            table.remove(pending_spawns, i)
        end
    end
end

-- One expiry/age pass per frame for every group. Called from emit() (the first
-- DrawGroups/DrawExcept of a frame). Previously every VFX draw system ran this
-- scan over every group, ~12x per frame.
local function update_particles()
    local t = now()
    for group, cache in pairs(particle_caches) do
        local n = #cache
        if n > 0 then
            local g_alive = group_alive_counts[group] or 0

            -- pass A (backwards): age, expire, fire create_on_death / create_on_tick.
            -- Child spawns append past index n and are carried over by pass B.
            for i = n, 1, -1 do
                local particle = cache[i]
                local age = t - particle.born
                particle.age = age
                particle._p = progress_of(particle)
                if not particle.dead then
                    if particle.killed or age > particle.duration then
                        particle.dead = true
                        g_alive = g_alive - 1
                        alive_particles = alive_particles - 1
                        if particle.create_on_death then
                            spawn(particle.create_on_death,
                                particle.prev_x or particle.x,
                                particle.prev_y or particle.y,
                                particle.death_vars,
                                "Particle '" .. (particle.name or "?") .. "' create_on_death")
                        end
                    else
                        local tick = particle.create_on_tick
                        if tick then
                            local interval = math.max(0.01, tick.interval or 0.1)
                            local target_count = math.floor(age / interval)
                            local current_count = particle._last_tick or 0
                            local spawned_this_frame = 0
                            while current_count < target_count and spawned_this_frame < 20 do
                                current_count = current_count + 1
                                particle._last_tick = current_count
                                local ok_to_spawn = true
                                if tick.when then
                                    ok_to_spawn = eval_chunk(particle, tick.when) and true or false
                                end
                                if ok_to_spawn then
                                    local tv = tick.vars
                                    local cv
                                    if tv then
                                        cv = {}
                                        for k, v in pairs(tv) do cv[k] = v end
                                    end
                                    spawn(tick.name,
                                          particle.prev_x or particle.x,
                                          particle.prev_y or particle.y,
                                          cv,
                                          "Particle '" .. (particle.name or "?") .. "' create_on_tick")
                                    spawned_this_frame = spawned_this_frame + 1
                                end
                            end
                        end
                    end
                end
            end

            -- pass B: stable in-place compaction of [1, n] (keeps spawn order,
            -- drops every dead slot in one O(n) sweep instead of table.remove per death)
            local w = 1
            for i = 1, n do
                local p = cache[i]
                if not p.dead then
                    if w ~= i then cache[w] = p end
                    w = w + 1
                end
            end
            local extra = #cache - n
            local new_len = w - 1
            if extra > 0 then
                for k = 1, extra do
                    cache[w + k - 1] = cache[n + k]
                end
                new_len = new_len + extra
            end
            for k = new_len + 1, #cache do cache[k] = nil end

            if g_alive < 0 then g_alive = 0 end
            group_alive_counts[group] = g_alive
            evict_cursor[group] = 1
        end
    end
end

local function emit()
    local t = now()
    last_emit = t
    drain_pending()
    for i = #emitter_cache, 1, -1 do
        local emitter = emitter_cache[i]
        if emitter.killed or t - emitter.born > emitter.duration then
            table.remove(emitter_cache, i)
        else
            emit_particles(emitter)
        end
    end
    update_particles()
end

local function draw_particle_group(group)
    local group_cache = particle_caches[group]
    if not group_cache then return end

    for i = 1, #group_cache do
        local particle = group_cache[i]
        if not particle.dead and not particle.killed then
            draw_particle(particle)
        end
    end
end

local function refresh_cull()
    -- v0.1: cull rect from Camera.cull_rect (zoom-unscaled, matches the
    -- previous cam_x/cam_y based rect; margin 400 around the view).
    cull_left, cull_right, cull_top, cull_bottom = Camera.cull_rect(CULL_MARGIN, false)
end

local function contains(tbl, item)
    for _, v in pairs(tbl) do
        if v == item then return true end
    end
    return false
end

--[[ ###########################
      USER FACING API FUNCTIONS
     ########################### ]]

local dandelion = {}
local trail_positions = {}
local _draw_accum = 0

function dandelion.TrackDraw(sec)
    _draw_accum = _draw_accum + sec
end

function dandelion.FlushDraw()
    local t = _draw_accum
    _draw_accum = 0
    return t
end

---Spawns `name` at (x, y) only if the last spawn for `id` was >= `min_dist` pixels away.
---Call every frame from a moving entity. Returns the spawned particle or nil.
function dandelion.SpawnTrail(id, name, x, y, min_dist, vars)
    min_dist = min_dist or 8
    local prev = trail_positions[id]
    if prev then
        local dx, dy = x - prev[1], y - prev[2]
        if dx * dx + dy * dy < min_dist * min_dist then
            return nil
        end
    end
    trail_positions[id] = { x, y }
    return spawn(name, x, y, vars, "SpawnTrail")
end

---Clears the trail anchor for `id`, forcing the next SpawnTrail call to spawn unconditionally.
function dandelion.ClearTrail(id)
    trail_positions[id] = nil
end

---Spawns `count` copies of `name` at `interval` seconds apart starting now.
---Drains via Update() or the first DrawGroups/DrawExcept of each frame.
function dandelion.SpawnSequence(name, x, y, count, interval, vars)
    local base = now()
    for i = 1, count do
        pending_spawns[#pending_spawns + 1] = {
            at = base + (i - 1) * interval,
            name = name, x = x, y = y, vars = vars,
        }
    end
end

---Creates a particle or emitter at the provided WORLD coordinates (the camera set with SetCamera is subtracted when drawing).
---@param name string
---@param x number
---@param y number
---@param vars? table  overrides for the object's fields / params (readable in chunks as self.<name>)
---@return table|nil
function dandelion.Spawn(name, x, y, vars)
    if not name or not x or not y then
        error("dandelion.Spawn is missing name, x, or y")
    end
    return spawn(name, x, y, vars, "dandelion.Spawn")
end

---Immediately removes the passed particle or emitter.
function dandelion.Kill(reference)
    if not reference then return end
    reference.killed = true
end

---Draws EVERY particle group, except the ones which match the passed names.
function dandelion.DrawExcept(...)
    if now() > last_emit then emit() end
    refresh_cull()
    -- v3.3.4 JIT: the old form packed the names with `{ ... }` (a dynamic
    -- VARG the recorder cannot compile) and scanned them with a pairs loop.
    -- The common arities below use fixed-arity slots instead; >=5 keeps the
    -- generic path (cold — see _smoke.lua).
    local n = select("#", ...)
    if n == 1 then
        local g1 = ...
        for group in pairs(particle_caches) do
            if group ~= g1 then draw_particle_group(group) end
        end
    elseif n == 2 then
        local g1, g2 = ...
        for group in pairs(particle_caches) do
            if group ~= g1 and group ~= g2 then draw_particle_group(group) end
        end
    elseif n == 3 then
        local g1, g2, g3 = ...
        for group in pairs(particle_caches) do
            if group ~= g1 and group ~= g2 and group ~= g3 then draw_particle_group(group) end
        end
    else
        local ignored_groups = { ... }
        for group in pairs(particle_caches) do
            if not contains(ignored_groups, group) then
                draw_particle_group(group)
            end
        end
    end
    B.flush()
end

---Draws ONLY particle groups which match the passed names.
function dandelion.DrawGroups(...)
    if now() > last_emit then emit() end
    refresh_cull()
    -- v3.3.4 JIT: the old loop read its group names with select(i, ...) — a
    -- dynamic index is the dynamic-VARG shape the recorder cannot compile, so
    -- every trace through DrawGroups aborted ("leaving loop in root trace"
    -- at the flush line in the 3_3_4 field report). Fixed-arity slots for the
    -- common arities compile; note the fast paths MUST expand `...` here —
    -- forwarding `...` into a helper would be the same NYI shape one frame
    -- later. The select loop stays only for exotic arities.
    local n = select("#", ...)
    if n == 1 then
        local g1 = ...
        if g1 ~= nil then draw_particle_group(g1) end
    elseif n == 2 then
        local g1, g2 = ...
        if g1 ~= nil then draw_particle_group(g1) end
        if g2 ~= nil then draw_particle_group(g2) end
    elseif n == 3 then
        local g1, g2, g3 = ...
        if g1 ~= nil then draw_particle_group(g1) end
        if g2 ~= nil then draw_particle_group(g2) end
        if g3 ~= nil then draw_particle_group(g3) end
    elseif n == 4 then
        local g1, g2, g3, g4 = ...
        if g1 ~= nil then draw_particle_group(g1) end
        if g2 ~= nil then draw_particle_group(g2) end
        if g3 ~= nil then draw_particle_group(g3) end
        if g4 ~= nil then draw_particle_group(g4) end
    else
        for i = 1, n do
            local group = select(i, ...)
            if group ~= nil then draw_particle_group(group) end
        end
    end
    B.flush()
end

---v0.11: Same as DrawGroups but WITHOUT B.flush(). Caller must flush.
---Used for profiling: separates particle logic time from GPU flush time.
function dandelion.DrawGroupsNoFlush(...)
    if now() > last_emit then emit() end
    refresh_cull()
    local n = select("#", ...)
    if n == 1 then
        local g1 = ...
        if g1 ~= nil then draw_particle_group(g1) end
    elseif n == 2 then
        local g1, g2 = ...
        if g1 ~= nil then draw_particle_group(g1) end
        if g2 ~= nil then draw_particle_group(g2) end
    elseif n == 3 then
        local g1, g2, g3 = ...
        if g1 ~= nil then draw_particle_group(g1) end
        if g2 ~= nil then draw_particle_group(g2) end
        if g3 ~= nil then draw_particle_group(g3) end
    else
        for i = 1, n do
            local group = select(i, ...)
            if group ~= nil then draw_particle_group(group) end
        end
    end
end

---Returns a table containing the names of all available particles.
function dandelion.Particles()
    local to_return = {}
    for k, _ in pairs(particle_metatables) do table.insert(to_return, k) end
    return to_return
end

---Returns a table containing the names of all available emitters.
function dandelion.Emitters()
    local to_return = {}
    for k, _ in pairs(emitter_metatables) do table.insert(to_return, k) end
    return to_return
end

---Removes all emitters and particles
function dandelion.ClearAll()
    dandelion.ClearEmitters()
    dandelion.ClearParticles()
end

function dandelion.ClearEmitters()
    emitter_cache = {}
end

function dandelion.ClearParticles()
    for group, _ in pairs(particle_caches) do
        particle_caches[group] = {}
        evict_cursor[group] = 1
    end
    alive_particles = 0
    group_alive_counts = {}
end

---Removes all particles contained within the provided groups.
function dandelion.ClearGroups(...)
    for _, group in pairs({ ... }) do
        if particle_caches[group] then
            for _, pt in ipairs(particle_caches[group]) do
                if not pt.dead then alive_particles = alive_particles - 1 end
            end
            alive_particles = math.max(0, alive_particles)
            group_alive_counts[group] = 0                      -- [ext]
            particle_caches[group] = {}
            evict_cursor[group] = 1
        end
    end
end

--[[ ##########
      EXTENSIONS
     ########## ]]

---Advances dandelion's internal clock. Call once per frame from _update(dt) (pass the already
---hitstop/slow-mo scaled dt you want effects to obey). Until this is called, usagi.elapsed is used.
function dandelion.Update(dt)
    use_clock = true
    clock = clock + dt
    drain_pending()
end

function dandelion.SetZoom(zoom)
    settings.zoom_multiplier = zoom or 1.0
end

---Sets the world->screen camera offset used when drawing (screen = world - cam).
function dandelion.SetCamera(x, y)
    cam_x, cam_y = x or 0, y or 0
end

function dandelion.View()
    return cam_x, cam_y, settings.zoom_multiplier or 1.0, now()
end

---Provides values for `params` entries written as ["section:key", default] (or ["key", default]).
---fn(section_or_nil, key) -> value | nil
function dandelion.SetConfigProvider(fn)
    config_provider = fn
    -- config may have changed (live reload): drop memoised param values
    for _, defs in ipairs({ particle_metatables, emitter_metatables }) do
        for _, def in pairs(defs) do
            local specs = def._params
            if specs then
                for i = 1, #specs do specs[i].cached = nil end
            end
        end
    end
end

---max_particles: cap on living particles (particles flagged no_cull ignore it)
---overflow: "drop" (default, ignore new spawns) or "evict_oldest"
---ordered: deprecated no-op (cache is always kept in spawn order now)
---group_budgets: { [group] = { max = N, overflow = "drop"|"evict_oldest" } } (merged, not replaced)
function dandelion.SetSettings(t)
    for k, v in pairs(t) do
        if k == "group_budgets" and type(v) == "table" then
            for g, b in pairs(v) do settings.group_budgets[g] = b end
        else
            settings[k] = v
        end
    end
end

---Sets (or replaces) a per-group particle budget.
---@param group string         particle "group" field (e.g. "comicvfx")
---@param max number           cap on live particles in that group
---@param overflow? string     "drop" (default) | "evict_oldest"
function dandelion.SetGroupBudget(group, max, overflow)
    if max == nil then
        settings.group_budgets[group] = nil
        return
    end
    settings.group_budgets[group] = {
        max = max,
        overflow = overflow or "drop",
    }
end

---Removes a per-group budget (unbounded within the global cap).
function dandelion.ClearGroupBudget(group)
    settings.group_budgets[group] = nil
end

---Returns the current budget table for a group, or nil.
function dandelion.GetGroupBudget(group)
    return settings.group_budgets[group]
end

---Returns the current live particle count for a group.
function dandelion.GroupCount(group)
    return group_alive_counts[group] or 0
end

---Returns (alive particles, active emitters)
function dandelion.Count()
    return alive_particles, #emitter_cache
end

local fps_history = {}
for i = 1, 60 do fps_history[i] = 0 end

---Displays emitter / particle counts and an FPS history graph.
function dandelion.Debug(dt)
    outlined_text("emitters: " .. #emitter_cache, 6, 4, gfx.COLOR_TRUE_WHITE, gfx.COLOR_BLACK)
    outlined_text("particles: " .. alive_particles, 6, 14, gfx.COLOR_TRUE_WHITE, gfx.COLOR_BLACK)

    gfx.rect_fill(4, 110, 68, 76, gfx.COLOR_BLACK)
    table.remove(fps_history, 1)
    table.insert(fps_history, 60, 1 / dt)
    local avg = 0
    for i = 1, 60 do
        avg = avg + (fps_history[i] / 60)
        local diff = 60 - fps_history[i]
        local color = gfx.COLOR_GREEN
        if diff > 2 then color = gfx.COLOR_YELLOW end
        if diff > 5 then color = gfx.COLOR_ORANGE end
        if diff > 10 then color = gfx.COLOR_RED end
        gfx.line(i + 8, 172, i + 8, 172 - diff + 1, color)
    end
    outlined_text("FPS: " .. string.format("%.1f", avg), 9, 112, gfx.COLOR_TRUE_WHITE, gfx.COLOR_BLACK)
end

---Returns metadata about a particle or emitter without spawning it.
---@return table|nil  { name, kind = "particle"|"emitter"|"burst_emitter", group, duration }
function dandelion.Info(name)
    local p = particle_metatables[name]
    if p then
        return {
            name = name,
            kind = "particle",
            group = p.group or "none",
            duration = type(p.duration) == "number" and p.duration or 1,
        }
    end
    local e = emitter_metatables[name]
    if e then
        return {
            name = name,
            kind = e.burst and "burst_emitter" or "emitter",
            group = "none",
            duration = type(e.duration) == "number" and e.duration or 1,
        }
    end
    return nil
end

---Used by tools/bake_particles.py: draws only the shapes, at (x, y), for a given age.
function dandelion.BakeDraw(particle, age, x, y)
    particle.age = age
    particle._p = progress_of(particle)
    for k in pairs(scratch_v) do scratch_v[k] = nil end
    particle._v, particle._i, particle._n = scratch_v, 1, 1
    for _, pair in ipairs(particle.let or {}) do
        scratch_v[pair[1]] = eval_chunk(particle, pair[2])
    end
    draw_zoom = 1.0
    run_shapes(particle, particle.shapes or {}, x, y, 1, 0, 0)
end

dandelion.Baked = Baked

return dandelion
