--[[ dandelion_gpu.lua
  Spawn-and-forget particles simulated in the vertex shader (gfx.gpu_part_*, GL 3.3+).
  Falls back to a CPU simulation of the SAME closed-form math (gfx.circs_fill / pxs / lines)
  where gfx.gpu_caps().particles is false (web / Android / gles).
  Optional GL 4.3 compute layer: attractor force fields (gfx.gpu_part_attractor).

  Data (all optional files):  data/dandelion/gpu_particles.json   [ {name, ...}, ... ]
                              data/dandelion/gpu_emitters.json    [ {name, ...}, ... ]

  PARTICLE  {name, group?, extends?, count?, ...fields}
    Any numeric field may be: number | {min,max} (random per particle) | "$var" (from Spawn vars)
    kinematics: speed, angle(rad), spread(rad, +-), vx, vy, ax, ay, drag, life
    look:       size,size_end, rot,rot_end, spin(rad/s -> rot_end), color,color_end (name or slot),
                alpha,alpha_end, shape("square"|"disc"|"ring"|"spark"), ring_w, flicker
    area:       area = "point"|"circle"|"rect"|"line", radius, w, h, length, rotation, outline
    chain:      on_death = {name=, vars=}   (position solved analytically, scheduled on CPU)
                trail    = {name=, interval=, vars=}  (CPU-scheduled children along the path)

  EMITTER   {name, duration, burst=true?, parts = { {name=, count=, frequency=, rate=, delay=,
              area/radius/w/h/..., overrides = {...}} } }
]]

local TAU = math.pi * 2
local VALID = "^[a-z0-9_.-]+$"

local function load_json(path)
    local ok, t = pcall(usagi.read_json, path)
    return (ok and type(t) == "table") and t or {}
end
local P_RAW = load_json("dandelion/gpu_particles.json")
local E_RAW = load_json("dandelion/gpu_emitters.json")

local COLORS = {}
for _, n in ipairs({ "BLACK", "DARK_BLUE", "DARK_PURPLE", "DARK_GREEN", "BROWN", "DARK_GRAY",
    "LIGHT_GRAY", "WHITE", "RED", "ORANGE", "YELLOW", "GREEN", "BLUE", "INDIGO", "PINK", "PEACH",
    "TRUE_WHITE" }) do COLORS[n] = gfx["COLOR_" .. n] end

--[[ ---------- state ---------- ]]
local settings = { max_particles = 20000, group_budgets = {} }
local clock, use_clock = 0, false
local cam_x, cam_y = 0, 0
local gpu = false            -- GPU pool active
local pool_ready = false
local cpu = {}               -- CPU fallback particles
local scheduled = {}         -- delayed child spawns / trail ticks
local emitters = {}
local group_live = {}        -- group -> list of die times (only for budgeted groups)
local alive_estimate = 0

local particles, emitter_defs = {}, {}
local M                      -- module table (assigned below, needed by procedural effects)
local procedural = {}        -- name -> fn(x, y, vars, lib): CPU-baked effects (see M.Procedural)
local resolved = {}

local function now() return use_clock and clock or usagi.elapsed end

--[[ ---------- definitions ---------- ]]
local raw = {}
for _, p in ipairs(P_RAW) do
    assert(p.name and p.name:match(VALID), "gpu particle needs a valid name")
    assert(not raw[p.name], "duplicate gpu particle " .. p.name)
    raw[p.name] = p
end
local function resolve(def, stack)
    if resolved[def.name] then return resolved[def.name] end
    if not def.extends then resolved[def.name] = def; return def end
    stack = stack or {}
    assert(not stack[def.name], "circular extends: " .. def.name)
    stack[def.name] = true
    local base = assert(raw[def.extends], def.name .. " extends unknown " .. def.extends)
    base = resolve(base, stack)
    local out = {}
    for k, v in pairs(base) do out[k] = v end
    for k, v in pairs(def) do if k ~= "extends" then out[k] = v end end
    stack[def.name] = nil
    resolved[def.name] = out
    return out
end
for name, def in pairs(raw) do particles[name] = resolve(def) end
for _, e in ipairs(E_RAW) do
    assert(e.name and e.name:match(VALID), "gpu emitter needs a valid name")
    assert(not particles[e.name] and not emitter_defs[e.name], "duplicate name " .. e.name)
    emitter_defs[e.name] = e
end

--[[ ---------- value helpers ---------- ]]
local rnd = math.random
local function val(v, vars, default)
    if v == nil then return default end
    local t = type(v)
    if t == "number" then return v end
    if t == "string" then
        if v:sub(1, 1) == "$" then
            local r = vars and vars[v:sub(2)]
            if type(r) == "number" then return r end
            return default
        end
        return default
    end
    if t == "table" and type(v[1]) == "number" and type(v[2]) == "number" then
        return v[1] + (v[2] - v[1]) * rnd()
    end
    return default
end
local function col(c, vars, default)
    if c == nil then return default end
    if type(c) == "string" then
        if c:sub(1, 1) == "$" then c = vars and vars[c:sub(2)] else return COLORS[c] or default end
    end
    if type(c) == "string" then return COLORS[c] or default end
    return c or default
end

-- area offset in local space
local function area_offset(cfg, vars, i, n)
    local a = cfg.area
    if not a or a == "point" then return 0, 0 end
    if a == "circle" then
        local r = val(cfg.radius, vars, 8)
        local ang = TAU * (cfg.even and (i / n) or rnd())
        local rr = cfg.outline and r or r * math.sqrt(rnd())
        return math.cos(ang) * rr, math.sin(ang) * rr
    elseif a == "rect" then
        local w, h = val(cfg.w, vars, 16), val(cfg.h, vars, 16)
        if cfg.outline then
            if rnd() < 0.5 then return (rnd() - 0.5) * w, (rnd() < 0.5 and -0.5 or 0.5) * h end
            return (rnd() < 0.5 and -0.5 or 0.5) * w, (rnd() - 0.5) * h
        end
        return (rnd() - 0.5) * w, (rnd() - 0.5) * h
    elseif a == "line" then
        local len = val(cfg.length, vars, 16)
        local rot = val(cfg.rotation, vars, 0)
        local t = (cfg.even and (i / n) or rnd()) - (cfg.centered and 0.5 or 0)
        return math.cos(rot) * len * t, math.sin(rot) * len * t
    end
    return 0, 0
end

-- closed-form position at age t (shared by CPU fallback + chained spawns)
local function kin(s, t)
    local k = s.drag
    if k <= 1e-6 then
        return s.x + s.vx * t + 0.5 * s.ax * t * t, s.y + s.vy * t + 0.5 * s.ay * t * t
    end
    local e = (1 - math.exp(-k * t)) / k
    return s.x + (s.ax / k) * t + (s.vx - s.ax / k) * e,
           s.y + (s.ay / k) * t + (s.vy - s.ay / k) * e
end

--[[ ---------- group budgets ---------- ]]
local function group_alive(g, t)
    local l = group_live[g]
    if not l then return 0 end
    local n, j = #l, 1
    for i = 1, n do if l[i] > t then l[j] = l[i]; j = j + 1 end end
    for i = j, n do l[i] = nil end
    return #l
end

--[[ ---------- spawning ---------- ]]
local function ensure_pool()
    if pool_ready then return end
    pool_ready = true
    local caps = gfx.gpu_caps and gfx.gpu_caps() or {}
    if caps.particles ~= false and gfx.gpu_part_init then
        local ok, res = pcall(gfx.gpu_part_init, settings.max_particles)
        gpu = ok and res ~= false
    end
end

local spawn

local function hash_n(seed, idx)           -- same hash as dandelion's chunk env, so seeds match
    local h = math.sin(seed * 127.1 + idx * 311.7) * 43758.5453
    return h - math.floor(h)
end

-- Spawn fully-formed spec tables (world coords; camera applied here). Chunked to the pool cap.
local function spawn_raw(specs)
    ensure_pool()
    local n = #specs
    if n == 0 then return 0 end
    local t = now()
    for i = 1, n do
        local s = specs[i]
        s.x, s.y = (s.x or 0) - cam_x, (s.y or 0) - cam_y
        s.vx, s.vy, s.ax, s.ay = s.vx or 0, s.vy or 0, s.ax or 0, s.ay or 0
        s.drag = s.drag or 0
        s.life = math.max(0.001, s.life or 1)
        s.size = s.size or 3
        s.size_end = s.size_end or s.size
        s.color = col(s.color, nil, 0)
        s.color_end = col(s.color_end, nil, s.color)
        s.alpha = s.alpha or 1
        s.alpha_end = s.alpha_end or s.alpha
        s.shape = s.shape or "square"
        s.ring_w = s.ring_w or 1
        s.flicker = s.flicker or 0
    end
    if gpu then
        local cap = settings.max_particles
        local ok = true
        for a = 1, n, cap do
            local chunk = {}
            for i = a, math.min(n, a + cap - 1) do chunk[#chunk + 1] = specs[i] end
            ok = pcall(gfx.gpu_part_spawn, chunk)
            if not ok then break end
        end
        if not ok then gpu = false end
    end
    if not gpu then
        for i = 1, n do specs[i].born = t; cpu[#cpu + 1] = specs[i] end
    end
    alive_estimate = alive_estimate + n
    return n
end

-- append dotted-line specs for a polyline (pixel-art friendly stand-in for gfx.lines)
local function dotted(out, pts, size, spacing, color, a0, a1, life)
    for s = 1, #pts - 1 do
        local ax, ay, bx, by = pts[s][1], pts[s][2], pts[s + 1][1], pts[s + 1][2]
        local len = math.sqrt((bx - ax) ^ 2 + (by - ay) ^ 2)
        local n = math.max(1, math.ceil(len / spacing))
        for j = 0, n - 1 do
            local t = j / n
            out[#out + 1] = { x = ax + (bx - ax) * t, y = ay + (by - ay) * t, life = life,
                size = size, color = color, alpha = a0, alpha_end = a1, shape = "square" }
        end
    end
    local e = pts[#pts]
    out[#out + 1] = { x = e[1], y = e[2], life = life, size = size, color = color,
        alpha = a0, alpha_end = a1, shape = "square" }
end

local function build_spec(def, x, y, vars, i, n, ox, oy)
    local sp = val(def.speed, vars, 0)
    local ang = val(def.angle, vars, 0) + (rnd() * 2 - 1) * val(def.spread, vars, 0)
    local s = {
        x = x + ox, y = y + oy,
        vx = math.cos(ang) * sp + val(def.vx, vars, 0),
        vy = math.sin(ang) * sp + val(def.vy, vars, 0),
        ax = val(def.ax, vars, 0), ay = val(def.ay, vars, 0),
        drag = val(def.drag, vars, 0),
        life = math.max(0.001, val(def.life, vars, 1)),
        size = val(def.size, vars, 3),
        color = col(def.color, vars, 0),
        alpha = val(def.alpha, vars, 1),
        shape = def.shape or "square",
        ring_w = val(def.ring_w, vars, 1),
        flicker = val(def.flicker, vars, 0),
    }
    s.size_end = val(def.size_end, vars, s.size)
    s.rot = val(def.rot, vars, 0)
    local spin = val(def.spin, vars, nil)
    s.rot_end = spin and (s.rot + spin * s.life) or val(def.rot_end, vars, s.rot)
    s.color_end = col(def.color_end, vars, s.color)
    s.alpha_end = val(def.alpha_end, vars, s.alpha)
    return s
end

local function spawn_particle(name, x, y, vars)
    ensure_pool()
    local def = particles[name]
    local g = def.group or "none"
    local count = math.floor(val(def.count, vars, 1))
    local t = now()

    local budget = settings.group_budgets[g]
    if budget then
        local room = budget.max - group_alive(g, t)
        if room <= 0 then return 0 end
        count = math.min(count, room)
    end
    count = math.min(count, settings.max_particles)
    if count <= 0 then return 0 end

    x, y = x - cam_x, y - cam_y
    local specs = {}
    for i = 1, count do
        local ox, oy = area_offset(def, vars, i, count)
        local sp = build_spec(def, x, y, vars, i, count, ox, oy)
        specs[i] = sp
        if budget then
            local l = group_live[g]; if not l then l = {}; group_live[g] = l end
            l[#l + 1] = t + sp.life
        end
        -- CPU-scheduled chains
        if def.on_death then
            local ex, ey = kin(sp, sp.life)
            scheduled[#scheduled + 1] = { at = t + sp.life, name = def.on_death.name,
                x = ex + cam_x, y = ey + cam_y, vars = def.on_death.vars }
        end
        if def.trail then
            local iv = math.max(0.02, def.trail.interval or 0.1)
            for tt = iv, sp.life, iv do
                local px, py = kin(sp, tt)
                scheduled[#scheduled + 1] = { at = t + tt, name = def.trail.name,
                    x = px + cam_x, y = py + cam_y, vars = def.trail.vars }
            end
        end
    end

    if gpu then
        local ok = pcall(gfx.gpu_part_spawn, specs)
        if not ok then gpu = false end   -- degrade for the rest of the session
    end
    if not gpu then
        for _, sp in ipairs(specs) do sp.born = t; cpu[#cpu + 1] = sp end
    end
    alive_estimate = alive_estimate + count
    return count
end

local function merged(base, extra)
    if not extra then return base end
    local m = {}
    if base then for k, v in pairs(base) do m[k] = v end end
    for k, v in pairs(extra) do m[k] = v end
    return m
end

-- apply Spawn vars as field overrides on a particle def (vars still readable as $name)
local function with_vars(def, vars)
    if not vars then return def end
    local d = setmetatable({}, { __index = def })
    for k, v in pairs(vars) do
        if k ~= "x" and k ~= "y" then d[k] = v end
    end
    return d
end

local function emit_part(em, part, count)
    local vars = merged(em.vars, part.overrides)
    local cfg = part
    for i = 1, count do
        local ox, oy = area_offset(cfg, vars, i, count)
        spawn(part.name, em.x + ox, em.y + oy, vars)
    end
end

spawn = function(name, x, y, vars)
    local proc = procedural[name]
    if proc then
        vars = vars or {}
        if vars.seed == nil then vars.seed = rnd() * 10000 end
        proc(x, y, vars, M)
        return true
    end
    local def = particles[name]
    if def then
        local saved = particles[name]
        particles[name] = with_vars(def, vars)
        local n = spawn_particle(name, x, y, vars)
        particles[name] = saved
        return n
    end
    local e = emitter_defs[name]
    if e then
        local em = { def = e, x = x, y = y, vars = vars, born = now(), last = {}, acc = {} }
        if e.burst then
            for _, part in ipairs(e.parts or {}) do
                emit_part(em, part, part.count or 1)
            end
        else
            emitters[#emitters + 1] = em
        end
        return em
    end
    error("dandelion_gpu: unknown particle/emitter '" .. tostring(name) .. "'")
end

--[[ ---------- per-frame ---------- ]]
local function step_emitters(t, dt)
    for i = #emitters, 1, -1 do
        local em = emitters[i]
        local age = t - em.born
        if em.killed or age > (em.def.duration or 1) then
            table.remove(emitters, i)
        else
            for pi, part in ipairs(em.def.parts or {}) do
                local d = part.delay or 0
                local active = (d >= 0 and age >= d) or (d < 0 and age <= (em.def.duration or 1) + d)
                if active then
                    if part.rate then
                        em.acc[pi] = (em.acc[pi] or 0) + part.rate * dt
                        local n = math.floor(em.acc[pi])
                        if n > 0 then em.acc[pi] = em.acc[pi] - n; emit_part(em, part, n) end
                    else
                        local freq = part.frequency or 1
                        local c = math.floor(age / freq)
                        if em.last[pi] ~= c then
                            em.last[pi] = c
                            emit_part(em, part, part.count or 1)
                        end
                    end
                end
            end
        end
    end
end

local function step_scheduled(t)
    for i = #scheduled, 1, -1 do
        local s = scheduled[i]
        if s.at <= t then
            table.remove(scheduled, i)
            if s.fn then s.fn() else spawn(s.name, s.x, s.y, s.vars) end
        end
    end
end

local function draw_cpu()
    local t = now()
    local circs, pxs, rects, lines = {}, {}, {}, {}
    local j = 1
    for i = 1, #cpu do
        local s = cpu[i]
        local age = t - s.born
        if age < s.life then
            cpu[j] = s; j = j + 1
            local u = age / s.life
            local x, y = kin(s, age)
            local size = s.size + (s.size_end - s.size) * u
            local a = s.alpha + (s.alpha_end - s.alpha) * u
            if s.flicker > 0 then a = a * (1 - s.flicker * rnd()) end
            local c = u < 0.5 and s.color or s.color_end
            local shp = s.shape
            if size <= 1.5 and shp ~= "spark" then
                pxs[#pxs + 1] = { x, y, c, a }
            elseif shp == "disc" then
                circs[#circs + 1] = { x, y, size * 0.5, c, a }
            elseif shp == "ring" then
                circs[#circs + 1] = { x, y, size * 0.5, s.ring_w, c, a }
            elseif shp == "spark" then
                local vx = (s.vx - s.ax / math.max(s.drag, 1e-6) * (s.drag > 0 and 1 or 0)) * (s.drag > 0 and math.exp(-s.drag * age) or 1)
                    + (s.drag > 0 and s.ax / s.drag or s.ax * age)
                local vy = (s.vy - s.ay / math.max(s.drag, 1e-6) * (s.drag > 0 and 1 or 0)) * (s.drag > 0 and math.exp(-s.drag * age) or 1)
                    + (s.drag > 0 and s.ay / s.drag or s.ay * age)
                local l = math.sqrt(vx * vx + vy * vy)
                local k = l > 0.01 and (size / l) or 0
                lines[#lines + 1] = { x, y, x - vx * k, y - vy * k, c, a }
            else
                rects[#rects + 1] = { x - size * 0.5, y - size * 0.5, size, size, c, a }
            end
        end
    end
    for i = #cpu, j, -1 do cpu[i] = nil end
    -- ring entries have a different layout (thickness) so they go through circs_ex
    local fill, ring = {}, {}
    for _, e in ipairs(circs) do
        if #e == 6 then ring[#ring + 1] = e else fill[#fill + 1] = e end
    end
    if #rects > 0 then gfx.rects_fill(rects) end
    if #fill > 0 then gfx.circs_fill(fill) end
    if #ring > 0 then gfx.circs_ex(ring) end
    if #lines > 0 then gfx.lines(lines) end
    if #pxs > 0 then gfx.pxs(pxs) end
end

--[[ ---------- public API ---------- ]]
M = {}

---Advance clock, drive emitters + chained spawns. Call once per frame in _update(dt).
function M.Update(dt)
    use_clock = true
    clock = clock + dt
    local t = clock
    step_scheduled(t)
    step_emitters(t, dt)
    alive_estimate = gpu and alive_estimate or #cpu
end

---Draw the whole pool (ONE instanced call on GPU). Call from _draw at the layer you want.
---Groups share a single pool, so they are logical (budgets/clear), not separate draw layers.
function M.Draw()
    ensure_pool()
    if gpu then
        local ok = pcall(gfx.gpu_part_draw)
        if not ok then gpu = false end
    else
        draw_cpu()
    end
end
M.DrawGroups = M.Draw   -- API parity shims; see note above
M.DrawExcept = M.Draw

function M.Spawn(name, x, y, vars)
    if not name or not x or not y then error("dandelion_gpu.Spawn needs name, x, y") end
    return spawn(name, x, y, vars)
end

---Spawn `name` only if >= min_dist px from the last spawn for `id`.
local trails = {}
function M.SpawnTrail(id, name, x, y, min_dist, vars)
    min_dist = min_dist or 8
    local p = trails[id]
    if p and (x - p[1]) ^ 2 + (y - p[2]) ^ 2 < min_dist * min_dist then return nil end
    trails[id] = { x, y }
    return spawn(name, x, y, vars)
end
function M.ClearTrail(id) trails[id] = nil end

function M.SpawnSequence(name, x, y, count, interval, vars)
    local base = now()
    for i = 1, count do
        scheduled[#scheduled + 1] = { at = base + (i - 1) * interval, name = name, x = x, y = y, vars = vars }
    end
end

function M.Kill(ref) if ref then ref.killed = true end end

function M.ClearEmitters() emitters = {} end
function M.ClearParticles()
    scheduled, cpu, group_live = {}, {}, {}
    alive_estimate = 0
    ensure_pool()
    if gpu then pcall(gfx.gpu_part_clear) end
end
function M.ClearAll() M.ClearEmitters(); M.ClearParticles() end
function M.ClearGroups(...)               -- GPU pool can't cull per group: clears everything
    local _ = { ... }; M.ClearParticles()
end

function M.SetCamera(x, y) cam_x, cam_y = x or 0, y or 0 end   -- applied at SPAWN time only

---max_particles = pool size (set BEFORE the first spawn/draw), group_budgets = {g={max=N}}
function M.SetSettings(t)
    for k, v in pairs(t) do
        if k == "group_budgets" then for g, b in pairs(v) do settings.group_budgets[g] = b end
        else settings[k] = v end
    end
end
function M.SetGroupBudget(g, max) settings.group_budgets[g] = max and { max = max } or nil end
function M.ClearGroupBudget(g) settings.group_budgets[g] = nil end
function M.GroupCount(g) return group_alive(g, now()) end

---Attractor fields (GL 4.3 compute builds only). Returns false when unavailable.
function M.Attractor(x, y, strength, radius)
    ensure_pool()
    if not gpu or not gfx.gpu_part_attractor then return false end
    return pcall(gfx.gpu_part_attractor, x - cam_x, y - cam_y, strength, radius or 0)
end
function M.AttractorClear()
    if gpu and gfx.gpu_part_attractor_clear then pcall(gfx.gpu_part_attractor_clear) end
end

---Register a CPU-baked effect: fn(x, y, vars, lib) runs once at Spawn and emits raw specs
---(possibly time-sliced with lib.At). vars.seed is always filled in.
function M.Procedural(name, fn)
    assert(name and name:match(VALID), "procedural effect needs a valid name")
    assert(not particles[name] and not emitter_defs[name], "duplicate name " .. name)
    procedural[name] = fn
end

M.hash = hash_n
M.SpawnRaw = spawn_raw

---Run fn() after `delay` seconds of dandelion time (drained in Update).
function M.At(delay, fn)
    scheduled[#scheduled + 1] = { at = now() + delay, fn = fn }
end

---Append a jagged, dotted bolt (start x,y -> offset tx,ty) to `out`. Mirrors dandelion's "bolt".
---o: segments, jitter, seed, index_offset, jitter_ends, color, glow, alpha, alpha_end, life,
---   size (2), spacing (3), quality (spacing multiplier, >1 = fewer particles)
function M.Bolt(out, x, y, tx, ty, o)
    local segs = math.floor(o.segments or 8)
    local jitter, seed = o.jitter or 0, o.seed or 0
    local len = math.sqrt(tx * tx + ty * ty)
    local nx, ny = -ty, tx
    if len > 0.01 then nx, ny = nx / len, ny / len end
    local pts = { { x, y } }
    for s = 1, segs do
        local t = s / segs
        local bx, by = x + tx * t, y + ty * t
        if s < segs or o.jitter_ends then
            local off = (hash_n(seed, s + (o.index_offset or 0)) - 0.5) * 2 * jitter
            bx, by = bx + nx * off, by + ny * off
        end
        pts[#pts + 1] = { bx, by }
    end
    local q = o.quality or 1
    local size, spacing = o.size or 2, (o.spacing or 3) * q
    local a0 = o.alpha or 1
    local a1 = o.alpha_end or a0
    local life = o.life or 0.0625
    if o.glow then
        dotted(out, pts, size * 2, spacing * 2, col(o.glow, nil, 0), a0 * 0.5, a1 * 0.5, life)
    end
    dotted(out, pts, size, spacing, col(o.color, nil, 0), a0, a1, life)
    return out
end

function M.Pending() return #scheduled end

function M.IsGPU() ensure_pool(); return gpu end
function M.Count() ensure_pool(); return gpu and gfx.gpu_part_count() or #cpu, #emitters end
function M.Particles()
    local r = {}
    for k in pairs(particles) do r[#r + 1] = k end
    for k in pairs(procedural) do r[#r + 1] = k end
    return r
end
function M.Emitters() local r = {} for k in pairs(emitter_defs) do r[#r + 1] = k end return r end

return M