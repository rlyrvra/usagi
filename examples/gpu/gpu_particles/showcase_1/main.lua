-- lib/gpu_particles.lua (v2.0)
-- Vertex-shader particle pool facade — desktop GL 3.3+ only, no fallback.
-- One alpha-blended pool; glow is faked with soft low-alpha halos.

local Camera = require("core.camera")
local GP = {}

local PAL = {
    white  = gfx.COLOR_WHITE,
    white2 = gfx.COLOR_TRUE_WHITE,
    gray   = gfx.COLOR_LIGHT_GRAY,
    lgray  = gfx.COLOR_LIGHT_GRAY,
    dgray  = gfx.COLOR_DARK_GRAY,
    brown  = gfx.COLOR_BROWN,
    red    = gfx.COLOR_RED,
    orange = gfx.COLOR_ORANGE,
    yellow = gfx.COLOR_YELLOW,
    green  = gfx.COLOR_GREEN,
    blue   = gfx.COLOR_BLUE,
    indigo = gfx.COLOR_INDIGO,
    pink   = gfx.COLOR_PINK,
    peach  = gfx.COLOR_PEACH,
    dblue  = gfx.COLOR_DARK_BLUE,
    dpurple= gfx.COLOR_DARK_PURPLE,
    dgreen = gfx.COLOR_DARK_GREEN,
    black  = gfx.COLOR_BLACK,
}
GP.PAL = PAL

-- What each color cools into over a particle's life.
local COOL = {
    [PAL.white2] = PAL.yellow,  [PAL.white]  = PAL.yellow,
    [PAL.peach]  = PAL.orange,  [PAL.yellow] = PAL.orange,
    [PAL.orange] = PAL.red,     [PAL.red]    = PAL.dpurple,
    [PAL.blue]   = PAL.indigo,  [PAL.indigo] = PAL.dblue,
    [PAL.green]  = PAL.dgreen,  [PAL.pink]   = PAL.dpurple,
    [PAL.lgray]  = PAL.dgray,   [PAL.brown]  = PAL.dgray,
}

GP.available = false
GP.pool = nil
GP.cap = 0
GP.intensity = 1.5
GP.juice = true   -- screen shake / flash on medium and heavy impacts
GP.debug = true   -- TEMPORARY: on-screen status + test dot; set false once fixed
GP.status = "GP.init() was never called"
GP.spawned = 0
GP.last_error = nil

GP._cam_vx, GP._cam_vy = 0, 0
GP._last_cam_x, GP._last_cam_y = nil, nil
GP._last_cam_t = nil
GP._debug_t = 0

function GP.init(opts)
    opts = opts or {}
    if GP.pool then pcall(gfx.gpu_part_free, GP.pool) end
    GP.pool = nil
    GP.available = false
    GP.cap = 0
    GP.status = "no gfx.gpu_caps in this engine build"
    if not gfx.gpu_caps then return end
    local caps = gfx.gpu_caps()
    if not caps or not caps.particles then
        GP.status = "no particle support, backend=" .. tostring(caps and caps.backend)
        if usagi.IS_DEV then
            print("[gpu_particles] unavailable (backend="
                  .. tostring(caps and caps.backend or "nil") .. ")")
        end
        return
    end
    local cap = opts.cap or 8192
    local ok, handle = pcall(gfx.gpu_part_init, cap, { blend = "alpha" })
    -- newer builds return a pool handle, older ones return true
    if not ok or not handle then
        GP.status = "init failed: " .. tostring(handle)
        if usagi.IS_DEV then print("[gpu_particles] init failed: " .. tostring(handle)) end
        return
    end
    GP.pool = type(handle) == "number" and handle or nil
    GP.status = "ready, init returned " .. tostring(handle)
    GP.available = true
    GP.cap = cap
    GP._cam_vx, GP._cam_vy = 0, 0
    GP._last_cam_x, GP._last_cam_y = nil, nil
    GP._last_cam_t = nil
    if usagi.IS_DEV then print("[gpu_particles] ready (pool=" .. cap .. ")") end
end

local function resolve_color(c)
    if type(c) == "number" then return c end
    return PAL[c] or PAL.white
end

local function resolve_list(colors, default)
    local out = {}
    for i, c in ipairs(colors or default) do out[i] = resolve_color(c) end
    if #out == 0 then out[1] = PAL.white end
    return out
end

local function world_to_screen(wx, wy)
    if Camera and Camera.world_to_screen then
        return Camera.world_to_screen(wx, wy)
    end
    return wx, wy
end

local function is_on_screen(sx, sy, margin)
    margin = margin or 200
    local W, H = usagi.GAME_W, usagi.GAME_H
    return sx >= -margin and sx <= W + margin
       and sy >= -margin and sy <= H + margin
end

local function cam_comp()
    local zoom = 1
    if Camera and Camera.get_zoom then
        local ok, z = pcall(Camera.get_zoom)
        if ok and type(z) == "number" then zoom = z end
    end
    return -(GP._cam_vx or 0) * zoom, -(GP._cam_vy or 0) * zoom
end

local function submit(specs)
    if #specs == 0 then return 0 end
    for i = #specs, GP.cap + 1, -1 do specs[i] = nil end
    local ok, count = pcall(gfx.gpu_part_spawn, specs, GP.pool)
    if not ok then
        GP.last_error = "spawn: " .. tostring(count)
        if usagi.IS_DEV then print("[gpu_particles] spawn failed: " .. tostring(count)) end
        return 0
    end
    GP.spawned = GP.spawned + (count or 0)
    return count or 0
end

local function shake(time, power, flash)
    if not GP.juice or not effect then return end
    effect.screen_shake(time, power)
    if flash then effect.flash(flash, PAL.white) end
end

-- ── Spec builders (append to a batch) ──────────────────────────────

local function _flash(b, sx, sy, size0, sizeE, life, color)
    -- soft halo, then a hot white core
    b[#b + 1] = { x = sx, y = sy, life = life * 3, size = size0 * 1.5, size_end = sizeE * 1.6,
                  shape = "disc", color = color, alpha = 0.3, alpha_end = 0, ease = 2 }
    b[#b + 1] = { x = sx, y = sy, life = life * 1.6, size = size0, size_end = sizeE,
                  shape = "disc", color = PAL.white2, color_end = color,
                  alpha = 1, alpha_end = 0, ease = 2 }
end

local function _ring(b, sx, sy, size_end, life, color, ring_w, delay)
    b[#b + 1] = { x = sx, y = sy, life = life, size = 6, size_end = size_end,
                  shape = "ring", ring_w = ring_w or 2, delay = delay or 0,
                  color = color, color_end = COOL[color] or color,
                  alpha = 0.95, alpha_end = 0, ease = 2 }
end

local function _radial(b, sx, sy, count, colors, speed_min, speed_max, life,
                       shape, opts)
    opts = opts or {}
    local palette = resolve_list(colors, { "white" })
    local n = math.max(1, math.floor(count * GP.intensity))
    local cx, cy = cam_comp()
    local jitter  = opts.jitter or 3
    local spin    = opts.spin or 0
    local bias    = opts.primary_bias or 0.65

    for _ = 1, n do
        local ang
        if opts.dir then
            ang = opts.dir + (math.random() - 0.5) * (opts.spread or 1.5)
        else
            ang = math.random() * math.pi * 2
        end
        local sp  = speed_min + math.random() * (speed_max - speed_min)
        local col = math.random() < bias and palette[1]
                    or palette[math.random(#palette)]
        local vary = 0.7 + 0.6 * math.random()
        local r0  = spin > 0 and math.random() * 6 or 0

        b[#b + 1] = {
            x = sx + (math.random() - 0.5) * jitter,
            y = sy + (math.random() - 0.5) * jitter,
            vx = math.cos(ang) * sp + cx,
            vy = math.sin(ang) * sp + cy - (opts.lift or 0),
            ay = opts.gravity or 180,
            drag = opts.drag or 2.0,
            life = life * (0.75 + 0.5 * math.random()) * GP.intensity,
            size = (opts.size or 10) * vary,
            size_end = opts.size_end or 1,
            rot = r0,
            rot_end = spin > 0 and (r0 + (math.random() - 0.5) * spin) or r0,
            color = col,
            color_end = opts.color_end or COOL[col] or col,
            alpha = opts.alpha or 1.0, alpha_end = opts.alpha_end or 0.0,
            shape = shape or "disc",
            flicker = opts.flicker or 0,
            turb = opts.turb or 0, turb_freq = opts.turb_freq or 1,
            ease = opts.ease or 3, -- hold bright, then drop
        }
    end
end

local function _smoke(b, sx, sy, count, size, life)
    _radial(b, sx, sy, count, { "dgray", "lgray" }, 20, 70, life, "disc",
            { drag = 1.0, gravity = -30, lift = 30, size = size, size_end = size * 3,
              alpha = 0.55, color_end = PAL.dgray, turb = 6, turb_freq = 0.6, ease = 2 })
end

local function _embers(b, sx, sy, count, colors, life)
    _radial(b, sx, sy, count, colors, 40, 160, life, "disc",
            { drag = 1.2, gravity = 30, size = 3, size_end = 1, flicker = 1,
              turb = 5, turb_freq = 1.4 })
end

-- ── Impact presets ─────────────────────────────────────────────────

function GP.impact_light(wx, wy, opts)
    if not GP.available then return end
    local sx, sy = world_to_screen(wx, wy)
    if not is_on_screen(sx, sy, 200) then return end
    opts = opts or {}
    local colors = resolve_list(opts.colors, { "white", "peach", "yellow" })
    local b = {}

    _radial(b, sx, sy, 22, colors, 150, 320, 0.45, "disc",
            { drag = 3.0, gravity = 120, size = 8 })
    _radial(b, sx, sy, 25, colors, 240, 460, 0.35, "spark",
            { drag = 3.5, size = 8, size_end = 2 })
    _embers(b, sx, sy, 10, colors, 0.7)
    _ring(b, sx, sy, 56, 0.22, colors[1], 2)
    _flash(b, sx, sy, 10, 30, 0.06, colors[1])
    submit(b)
end

function GP.impact_medium(wx, wy, opts)
    if not GP.available then return end
    local sx, sy = world_to_screen(wx, wy)
    if not is_on_screen(sx, sy, 250) then return end
    opts = opts or {}
    local colors = resolve_list(opts.colors, { "white", "yellow", "orange" })
    local b = {}

    _smoke(b, sx, sy, 8, 9, 1.2)
    _radial(b, sx, sy, 15, { "brown", "dgray", "lgray" }, 120, 240, 1.1, "square",
            { drag = 1.2, gravity = 340, size = 6, size_end = 3, spin = 14,
              alpha_end = 0.3, primary_bias = 0.4 })
    _radial(b, sx, sy, 45, colors, 140, 320, 0.6, "disc",
            { drag = 2.5, gravity = 100, size = 12 })
    _radial(b, sx, sy, 40, colors, 260, 480, 0.5, "spark",
            { drag = 3.0, size = 10, size_end = 2 })
    _embers(b, sx, sy, 22, colors, 1.1)
    _ring(b, sx, sy, 100, 0.30, PAL.white, 3)
    _ring(b, sx, sy, 140, 0.45, colors[1], 2, 0.07)
    _flash(b, sx, sy, 18, 55, 0.08, colors[1])
    submit(b)
    shake(0.15, 2.5)
end

function GP.impact_heavy(wx, wy, opts)
    if not GP.available then return end
    local sx, sy = world_to_screen(wx, wy)
    if not is_on_screen(sx, sy, 350) then return end
    opts = opts or {}
    local colors = resolve_list(opts.colors, { "white", "yellow", "orange" })
    local b = {}

    _smoke(b, sx, sy, 22, 14, 1.8)
    _radial(b, sx, sy, 35, { "brown", "dgray", "lgray" }, 140, 300, 1.5, "square",
            { drag = 1.0, gravity = 340, size = 8, size_end = 3, spin = 16,
              alpha_end = 0.3, primary_bias = 0.4 })
    _radial(b, sx, sy, 100, colors, 120, 360, 0.75, "disc",
            { drag = 2.5, gravity = 90, size = 15 })
    _radial(b, sx, sy, 100, colors, 280, 560, 0.65, "spark",
            { drag = 2.8, size = 12, size_end = 2, flicker = 0.4 })
    _embers(b, sx, sy, 55, { "orange", "yellow", "red" }, 1.6)
    _ring(b, sx, sy, 150, 0.35, PAL.white, 4)
    _ring(b, sx, sy, 230, 0.60, colors[1], 2, 0.08)
    _flash(b, sx, sy, 30, 100, 0.10, colors[1])
    submit(b)
    shake(0.35, 5, 0.05)
end

function GP.impact_beam(x1, y1, x2, y2, opts)
    if not GP.available then return end
    opts = opts or {}
    local colors = resolve_list(opts.colors, { "white", "yellow", "orange" })
    local primary = colors[1]

    local sx1, sy1 = world_to_screen(x1, y1)
    local sx2, sy2 = world_to_screen(x2, y2)
    if not (is_on_screen(sx1, sy1, 200) or is_on_screen(sx2, sy2, 350)) then
        return
    end

    local dx, dy = sx2 - sx1, sy2 - sy1
    local len = math.sqrt(dx*dx + dy*dy)
    if len < 1 then return end
    local ux, uy = dx / len, dy / len
    local px, py = -uy, ux
    local cx, cy = cam_comp()
    local b = {}

    -- solid core that thins out
    local steps = math.min(90, math.ceil(len / 6))
    for i = 0, steps do
        local t = i / steps
        b[#b + 1] = { x = sx1 + dx * t, y = sy1 + dy * t, vx = cx, vy = cy,
                      life = 0.16 + 0.10 * t, size = 9, size_end = 1, shape = "disc",
                      color = PAL.white2, color_end = primary,
                      alpha = 1, alpha_end = 0, ease = 3 }
    end
    -- streaks thrown off the beam
    local n = math.min(70, math.max(10, math.floor(len / 12 * GP.intensity)))
    for _ = 1, n do
        local t, off = math.random(), (math.random() - 0.5) * 16
        local along = 60 + math.random() * 180
        local across = (math.random() - 0.5) * 140
        local col = math.random() < 0.75 and primary or colors[math.random(#colors)]
        b[#b + 1] = {
            x = sx1 + dx * t + px * off,
            y = sy1 + dy * t + py * off,
            vx = ux * along + px * across + cx,
            vy = uy * along + py * across + cy,
            drag = 3.0,
            life = 0.30 + math.random() * 0.35,
            size = 9, size_end = 2,
            color = col, color_end = COOL[col] or col,
            alpha = 1.0, alpha_end = 0.0,
            shape = "spark", flicker = 0.4,
        }
    end

    _radial(b, sx2, sy2, 40, colors, 160, 360, 0.55, "disc",
            { drag = 2.8, gravity = 120, size = 11 })
    _radial(b, sx2, sy2, 30, colors, 260, 480, 0.50, "spark",
            { drag = 3.0, size = 11, size_end = 2 })
    _embers(b, sx2, sy2, 16, colors, 1.0)
    _ring(b, sx2, sy2, 110, 0.35, primary, 3)
    _flash(b, sx2, sy2, 22, 70, 0.08, primary)
    submit(b)
end

function GP.impact_arc(x1, y1, x2, y2, opts)
    if not GP.available then return end
    opts = opts or {}
    local colors = resolve_list(opts.colors, { "blue", "white", "indigo" })
    local primary = colors[1]

    local sx1, sy1 = world_to_screen(x1, y1)
    local sx2, sy2 = world_to_screen(x2, y2)
    if not (is_on_screen(sx1, sy1, 150) or is_on_screen(sx2, sy2, 200)) then
        return
    end

    local dx, dy = sx2 - sx1, sy2 - sy1
    local len = math.sqrt(dx*dx + dy*dy)
    if len < 1 then return end
    local px, py = -dy / len, dx / len
    local cx, cy = cam_comp()
    local b = {}

    -- jagged bolt: straight segments between randomly offset joints
    local joints = math.max(3, math.min(10, math.floor(len / 30)))
    local lx, ly = sx1, sy1
    for j = 1, joints do
        local t = j / joints
        local off = j < joints and (math.random() - 0.5) * 34 or 0
        local nx, ny = sx1 + dx * t + px * off, sy1 + dy * t + py * off
        local seg = math.sqrt((nx - lx)^2 + (ny - ly)^2)
        local dots = math.max(1, math.min(20, math.ceil(seg / 4)))
        for i = 1, dots do
            local k = i / dots
            b[#b + 1] = { x = lx + (nx - lx) * k, y = ly + (ny - ly) * k, vx = cx, vy = cy,
                          life = 0.12 + math.random() * 0.12, size = 5, size_end = 1,
                          shape = "disc", color = PAL.white2, color_end = primary,
                          alpha = 1, alpha_end = 0, flicker = 0.8 }
        end
        _radial(b, nx, ny, 3, colors, 60, 200, 0.25, "spark",
                { drag = 3.5, gravity = 80, size = 7, size_end = 2 })
        lx, ly = nx, ny
    end

    _radial(b, sx2, sy2, 22, colors, 150, 300, 0.45, "disc",
            { drag = 2.5, gravity = 100, size = 9 })
    _radial(b, sx2, sy2, 18, colors, 240, 440, 0.35, "spark",
            { drag = 3.5, size = 9, size_end = 2 })
    _ring(b, sx2, sy2, 64, 0.25, primary, 2)
    _flash(b, sx2, sy2, 14, 44, 0.06, primary)
    submit(b)
end

-- ── Cone / directional burst ───────────────────────────────────────

function GP.cone_burst(wx, wy, dir_angle, opts)
    if not GP.available then return end
    opts = opts or {}
    local sx, sy = world_to_screen(wx, wy)
    if not is_on_screen(sx, sy, 250) then return end

    local colors = resolve_list(opts.colors, { "white", "blue" })
    local spread = opts.spread or 0.9
    local speed = opts.speed or 320
    local life = opts.life or 0.6
    local b = {}

    _radial(b, sx, sy, 60, colors, speed * 0.6, speed * 1.4, life, "disc",
            { drag = 2.5, gravity = 100, size = 11, dir = dir_angle, spread = spread })
    _radial(b, sx, sy, 40, colors, speed * 1.0, speed * 1.9, life * 0.7, "spark",
            { drag = 3.0, size = 11, size_end = 2, dir = dir_angle, spread = spread * 0.6 })
    _radial(b, sx, sy, 16, colors, speed * 0.2, speed * 0.6, life * 1.8, "disc",
            { drag = 1.5, gravity = 40, size = 3, flicker = 1, turb = 5,
              dir = dir_angle, spread = spread * 1.3 })
    _flash(b, sx, sy, 20, 70, 0.08, colors[1])
    submit(b)
end

-- Spawn one orbit particle (for focus aura)
function GP.emit_orbit(wx, wy, radius, angle, opts)
    if not GP.available then return end
    opts = opts or {}
    local sx, sy = world_to_screen(wx + math.cos(angle) * radius,
                                   wy + math.sin(angle) * radius)
    if not is_on_screen(sx, sy, 100) then return end

    local colors = resolve_list(opts.colors, { "yellow", "white" })
    local col = colors[math.random(#colors)]
    local cx, cy = cam_comp()
    local speed = opts.orbit_speed or 80
    local size = opts.size or 6
    local life = (opts.life or 0.5) * GP.intensity

    local spec = {
        x = sx, y = sy,
        vx = -math.sin(angle) * speed + cx,
        vy =  math.cos(angle) * speed + cy,
        drag = 0.5, life = life,
        size = size, size_end = opts.size_end or 1,
        color = col, color_end = COOL[col] or col,
        alpha = 1, alpha_end = 0, shape = "disc",
        flicker = 0.5, turb = 3, turb_freq = 2,
    }
    local halo = {
        x = sx, y = sy, vx = spec.vx, vy = spec.vy,
        drag = 0.5, life = life * 0.7,
        size = size * 2.5, size_end = size,
        color = col, alpha = 0.2, alpha_end = 0, shape = "disc",
    }
    submit({ halo, spec })
end

-- ── Generic burst ──────────────────────────────────────────────────

function GP.burst_world(wx, wy, opts)
    if not GP.available then return 0 end
    opts = opts or {}
    local sx, sy = world_to_screen(wx, wy)
    if not is_on_screen(sx, sy, 150) then return 0 end

    local n        = opts.count or 12
    local speed    = opts.speed or 140
    local life     = opts.life or 0.7
    local colors   = resolve_list(opts.colors, { "white", "gray" })
    local shapes   = opts.shapes or { "disc" }
    if #shapes == 0 then shapes = { "disc" } end
    local cx, cy = cam_comp()

    local specs = {}
    for i = 1, n do
        local ang
        if opts.dir then
            ang = opts.dir + (math.random() - 0.5) * (opts.spread or 1.5)
        else
            ang = math.random() * math.pi * 2
        end
        local sp  = speed * (0.4 + 0.6 * math.random())
        local col = colors[math.random(#colors)]
        specs[i] = {
            x = sx + (math.random() - 0.5) * 3,
            y = sy + (math.random() - 0.5) * 3,
            vx = math.cos(ang) * sp + cx,
            vy = math.sin(ang) * sp - (opts.lift or 0) + cy,
            ay = opts.gravity or 200,
            drag = opts.drag or 2.0,
            life = life * (0.7 + 0.6 * math.random()),
            size = (opts.size or 10) * (0.7 + 0.6 * math.random()),
            size_end = opts.size_end or 2,
            color = col, color_end = COOL[col] or col,
            alpha = 1.0, alpha_end = 0.0,
            shape = shapes[math.random(#shapes)],
            flicker = opts.flicker or 0,
            ease = 3,
        }
    end
    return submit(specs)
end

-- ── Draw + camera velocity ─────────────────────────────────────────

function GP.draw(shader_after, dt)
    if Camera then
        local cam_x = Camera.x or 0
        local cam_y = Camera.y or 0
        local delta = nil

        if dt and dt > 0.001 then
            delta = dt
        elseif GP._last_cam_t then
            local now = usagi.elapsed
            if now > GP._last_cam_t then delta = now - GP._last_cam_t end
        end

        if delta and delta > 0.001 and delta < 0.5 then
            if GP._last_cam_x ~= nil then
                local nvx = (cam_x - GP._last_cam_x) / delta
                local nvy = (cam_y - GP._last_cam_y) / delta
                if math.abs(nvx) > 2000 then nvx = 0 end
                if math.abs(nvy) > 2000 then nvy = 0 end
                if nvx ~= nvx then nvx = 0 end
                if nvy ~= nvy then nvy = 0 end
                GP._cam_vx = (GP._cam_vx or 0) * 0.3 + nvx * 0.7
                GP._cam_vy = (GP._cam_vy or 0) * 0.3 + nvy * 0.7
            end
        end

        GP._last_cam_x = cam_x
        GP._last_cam_y = cam_y
        GP._last_cam_t = usagi.elapsed
    end

    if GP.debug and usagi.IS_DEV then
        local now = usagi.elapsed or 0
        if now - (GP._debug_t or 0) > 0.5 then
            GP._debug_t = now
            print(string.format(
                "[GP] cam_v=(%.0f,%.0f) cam=(%.0f,%.0f) alive=%d",
                GP._cam_vx or 0, GP._cam_vy or 0,
                (Camera and Camera.x) or 0, (Camera and Camera.y) or 0,
                GP.count()))
        end
    end

    if GP.debug then
        -- test dot at screen center: no camera, no game call sites involved
        local now = usagi.elapsed or 0
        if GP.available and now - (GP._test_t or -10) > 1 then
            GP._test_t = now
            submit({ { x = usagi.GAME_W / 2, y = usagi.GAME_H / 2, life = 1.2,
                       size = 40, size_end = 30, shape = "disc", color = PAL.pink,
                       alpha = 1, alpha_end = 1 } })
        end
        gfx.text("GP: " .. GP.status, 4, 30, PAL.yellow)
        gfx.text("alive " .. GP.count() .. "  spawned " .. GP.spawned, 4, 40, PAL.yellow)
        if GP.last_error then gfx.text(GP.last_error, 4, 50, PAL.red) end
    end

    if not GP.available then return end
    local ok, err = pcall(gfx.gpu_part_draw, GP.pool)
    if not ok then
        GP.available = false
        GP.status = "draw failed"
        GP.last_error = "draw: " .. tostring(err)
        if usagi.IS_DEV then print("[gpu_particles] draw failed, disabling") end
        return
    end
    if shader_after and gfx.shader_set then
        pcall(gfx.shader_set, shader_after)
    end
end

function GP.count()
    if not GP.available then return 0 end
    local ok, n = pcall(gfx.gpu_part_count, GP.pool)
    return ok and n or 0
end

function GP.clear()
    if not GP.available then return end
    pcall(gfx.gpu_part_clear, GP.pool)
end

return GP