--[[ ##########################################################################
      POLLEN 2.5D SHOWCASE - a tiny Ragnarok-style scene
      Run:  usagi dev pollen_2_5d_showcase

      LMB          walk there (click-to-move, like RO)
      1..8         cast at the cursor (4 and 6 cast on yourself, 8 = chaos)
                   1 Fire Wall  2 Meteor Storm  3 Storm Gust  4 Heal
                   5 Thunderstorm  6 Level Up  7 Sanctuary  8 everything
      Q / E        rotate camera        R / F   pitch camera up / down
      T            rain                 G       fireflies + falling leaves
      , / .        wind                 C       clear all
      F1 live counts   F2 show depth bands   F3 depth sorting on/off   F4 shadows on/off

      What to look for:
        * everything is simulated in 3D (ground x,y + height z), projected on the GPU
        * debris bounces, slides and casts ground shadows; meteors / bolts / rain die ON the
          ground and spawn their own impact effects (kill-on-ground -> child effect)
        * discs and rings lie flat on the ground and follow yaw / pitch
        * characters and trees are depth-sorted against the particles (F3 to see the difference)
     ########################################################################## ]]

local pollen = require("pollen")

local W, H = usagi.GAME_W, usagi.GAME_H
local BIG = 1e9
local unpack = table.unpack or unpack

-- pools that stand up in the world (depth-sorted); the flat ground pools are drawn before sprites
local VERTICAL = { "motes", "flares", "debris", "sparks" }
local FLAT = { "ground_discs", "ground_rings" }

local SPELLS = {
    { name = "FireWall", fx = "fire_wall",    at = "cursor" },
    { name = "Meteor",   fx = "meteor_storm", at = "cursor", shake = 0.6 },
    { name = "Gust",     fx = "storm_gust",   at = "cursor" },
    { name = "Heal",     fx = "heal",         at = "self" },
    { name = "Thunder",  fx = "thunderstorm", at = "cursor", flash = true },
    { name = "LevelUp",  fx = "level_up",     at = "self" },
    { name = "Sanct.",   fx = "sanctuary",    at = "cursor" },
    { name = "Chaos",    chaos = true },
}

local function clamp(v, lo, hi) if v < lo then return lo elseif v > hi then return hi end return v end

--[[ ########
      WORLD
     ######## ]]

local function new_world()
    local ents = {}
    local function add(e) ents[#ents + 1] = e return e end
    local player = add({ kind = "player", x = 0, y = 0, tx = 0, ty = 0 })
    for i = 1, 4 do
        add({ kind = "poring", x = math.random(-120, 120), y = math.random(-100, 100),
              hx = 0, hy = 0, tx = 0, ty = 0, wait = math.random() * 2, phase = math.random() * 6, hop = 0 })
    end
    for _, tpos in ipairs({ { -90, -60 }, { 100, -80 }, { -70, 80 }, { 70, 70 }, { 20, -120 }, { -140, 10 } }) do
        add({ kind = "tree", x = tpos[1], y = tpos[2] })
    end
    for _, e in ipairs(ents) do e.hx, e.hy = e.x, e.y end
    return player, ents
end

local PORTAL = { x = 150, y = 10 }

local function start_ambient()
    State.fly = pollen.Spawn("firefly", 0, 0, { duration = -1 })
    State.leaf = pollen.Spawn("leaf", 0, 0, { duration = -1 })
    State.fx_ambient = true
end

local function start_portal()
    State.portal = {
        pollen.Spawn("warp_swirl", PORTAL.x, PORTAL.y, { duration = -1 }),
        pollen.Spawn("warp_ring", PORTAL.x, PORTAL.y, { duration = -1 }),
        pollen.Spawn("warp_disc", PORTAL.x, PORTAL.y, { duration = -1 }),
    }
end

function _init()
    local player, ents = new_world()
    State = {
        t = 0, player = player, ents = ents, yaw = math.rad(30), pitch = math.rad(52),
        cam_x = 0, cam_y = 0, wind = 0, gx = 0, gy = 0,
        rain = nil, fly = nil, leaf = nil, portal = nil,
        counts = false, alive = {}, alive_t = 0,
        bands = false, sorted = true, shadows = true, fps = 60, last_cast = "",
    }
    input.set_mouse_visible(false)
    pollen.SetWind(0, 0)
    start_portal()
    start_ambient()
end

local function apply_view()
    -- a camera pitched by `pitch` squashes the ground by sin(pitch) and shows height by cos(pitch)
    pollen.SetView({ cx = W / 2, cy = H / 2 + 14, yaw = State.yaw,
                     tilt = math.sin(State.pitch), zscale = math.cos(State.pitch) })
    pollen.SetCamera(State.cam_x, State.cam_y)
end

--[[ ########
      INPUT
     ######## ]]

local function cast(i)
    local s = SPELLS[i]
    local p = State.player
    local x, y = State.gx, State.gy
    if s.at == "self" then x, y = p.x, p.y end
    if s.chaos then
        local list = { "meteor_storm", "thunderstorm", "storm_gust", "fire_wall", "heal", "level_up" }
        for _, fx in ipairs(list) do
            pollen.Spawn(fx, p.x + math.random(-90, 90), p.y + math.random(-70, 70))
        end
        effect.screen_shake(0.6, 3)
    else
        pollen.Spawn(s.fx, x, y)
        if s.shake then effect.screen_shake(s.shake, 2.5) end
        if s.flash then effect.flash(0.08, gfx.COLOR_WHITE) end
    end
    State.last_cast = s.name
end

local function toggle_emitter(key, name)
    if State[key] then
        pollen.Kill(State[key])
        State[key] = nil
    else
        State[key] = pollen.Spawn(name, State.cam_x, State.cam_y, { duration = -1 })
    end
end

local KEYS_CAST = nil

local function update_entities(dt)
    for _, e in ipairs(State.ents) do
        if e.kind == "player" then
            local dx, dy = e.tx - e.x, e.ty - e.y
            local d = math.sqrt(dx * dx + dy * dy)
            if d > 1 then
                local step = math.min(d, 95 * dt)
                e.x, e.y = e.x + dx / d * step, e.y + dy / d * step
            end
        elseif e.kind == "poring" then
            e.wait = e.wait - dt
            local dx, dy = e.tx - e.x, e.ty - e.y
            local d = math.sqrt(dx * dx + dy * dy)
            if d > 1 then
                local step = math.min(d, 30 * dt)
                e.x, e.y = e.x + dx / d * step, e.y + dy / d * step
                e.hop = math.abs(math.sin(State.t * 7 + e.phase)) * 7
            else
                e.hop = 0
                if e.wait <= 0 then
                    e.tx, e.ty = e.hx + math.random(-50, 50), e.hy + math.random(-50, 50)
                    e.wait = 1 + math.random() * 2.5
                end
            end
        end
    end
end

function _update(dt)
    State.t = State.t + dt
    State.fps = State.fps * 0.95 + (1 / math.max(dt, 0.0001)) * 0.05
    pollen.Update(dt)

    if not KEYS_CAST then
        KEYS_CAST = { input.KEY_1, input.KEY_2, input.KEY_3, input.KEY_4,
                      input.KEY_5, input.KEY_6, input.KEY_7, input.KEY_8 }
    end

    -- camera controls
    if input.key_held(input.KEY_Q) then State.yaw = State.yaw - 1.3 * dt end
    if input.key_held(input.KEY_E) then State.yaw = State.yaw + 1.3 * dt end
    if input.key_held(input.KEY_R) then State.pitch = State.pitch + 0.8 * dt end
    if input.key_held(input.KEY_F) then State.pitch = State.pitch - 0.8 * dt end
    State.pitch = clamp(State.pitch, math.rad(22), math.rad(86))
    if input.key_held(input.KEY_COMMA) then State.wind = State.wind - 90 * dt end
    if input.key_held(input.KEY_PERIOD) then State.wind = State.wind + 90 * dt end
    State.wind = clamp(State.wind, -300, 300)
    pollen.SetWind(State.wind, 0)

    -- camera follows the player; set the view BEFORE unprojecting the mouse
    local p = State.player
    State.cam_x = State.cam_x + (p.x - State.cam_x) * math.min(1, dt * 4)
    State.cam_y = State.cam_y + (p.y - State.cam_y) * math.min(1, dt * 4)
    apply_view()

    local mx, my = input.mouse()
    State.gx, State.gy = pollen.Unproject(mx, my, 0)

    if input.mouse_over() and input.mouse_held(input.MOUSE_LEFT) then
        p.tx, p.ty = State.gx, State.gy
    end
    for i, k in ipairs(KEYS_CAST) do
        if input.key_pressed(k) then cast(i) end
    end

    if input.key_pressed(input.KEY_T) then toggle_emitter("rain", "rain") end
    if input.key_pressed(input.KEY_G) then
        if State.fly then
            pollen.Kill(State.fly) pollen.Kill(State.leaf)
            State.fly, State.leaf = nil, nil
        else
            State.fly = pollen.Spawn("firefly", 0, 0, { duration = -1 })
            State.leaf = pollen.Spawn("leaf", 0, 0, { duration = -1 })
        end
    end
    if input.key_pressed(input.KEY_C) then
        pollen.ClearAll()
        State.rain, State.fly, State.leaf = nil, nil, nil
        start_portal()
    end
    if input.key_pressed(input.KEY_F1) then State.counts = not State.counts end
    if input.key_pressed(input.KEY_F2) then State.bands = not State.bands end
    if input.key_pressed(input.KEY_F3) then State.sorted = not State.sorted end
    if input.key_pressed(input.KEY_F4) then State.shadows = not State.shadows end

    -- weather / ambient emitters ride along with the camera
    for _, h in ipairs({ State.rain or false, State.fly or false, State.leaf or false }) do
        if h then pollen.Move(h, State.cam_x, State.cam_y) end
    end

    update_entities(dt)

    if State.counts then
        State.alive_t = State.alive_t - dt
        if State.alive_t <= 0 then
            State.alive_t = 0.5
            for _, g in ipairs(pollen.Groups()) do State.alive[g] = pollen.CountAlive(g) end
        end
    end
end

--[[ ######
      DRAW
     ###### ]]

local function draw_ground()
    local TS = 24
    local ci, cj = math.floor(State.cam_x / TS), math.floor(State.cam_y / TS)
    local base, alt = {}, {}
    for i = -10, 10 do
        for j = -10, 10 do
            local x0, y0 = (ci + i) * TS, (cj + j) * TS
            local ax, ay = pollen.Project(x0, y0, 0)
            local bx, by = pollen.Project(x0 + TS, y0, 0)
            local cx, cy = pollen.Project(x0 + TS, y0 + TS, 0)
            local dx, dy = pollen.Project(x0, y0 + TS, 0)
            base[#base + 1] = { ax, ay, bx, by, cx, cy, gfx.COLOR_DARK_GREEN, 1 }
            base[#base + 1] = { ax, ay, cx, cy, dx, dy, gfx.COLOR_DARK_GREEN, 1 }
            if (ci + i + cj + j) % 2 == 0 then
                alt[#alt + 1] = { ax, ay, bx, by, cx, cy, gfx.COLOR_GREEN, 0.10 }
                alt[#alt + 1] = { ax, ay, cx, cy, dx, dy, gfx.COLOR_GREEN, 0.10 }
            end
        end
    end
    gfx.tris_fill(base)
    gfx.tris_fill(alt)
end

local function ground_ellipse(x, y, r, color, alpha)
    local tris = {}
    local cx, cy = pollen.Project(x, y, 0)
    local px, py = pollen.Project(x + r, y, 0)
    for k = 1, 12 do
        local a = k / 12 * math.pi * 2
        local qx, qy = pollen.Project(x + r * math.cos(a), y + r * math.sin(a), 0)
        tris[#tris + 1] = { cx, cy, px, py, qx, qy, color, alpha }
        px, py = qx, qy
    end
    gfx.tris_fill(tris)
end

local function draw_entity(e)
    if e.kind == "tree" then
        ground_ellipse(e.x, e.y, 11, gfx.COLOR_BLACK, 0.3)
        local sx, sy = pollen.Project(e.x, e.y, 0)
        gfx.rect_fill(sx - 2, sy - 14, 4, 14, gfx.COLOR_BROWN)
        gfx.circ_fill(sx, sy - 24, 11, gfx.COLOR_DARK_GREEN)
        gfx.circ_fill(sx - 6, sy - 19, 7, gfx.COLOR_DARK_GREEN)
        gfx.circ_fill(sx + 6, sy - 19, 7, gfx.COLOR_GREEN, 0.9)
        gfx.circ_fill(sx + 2, sy - 28, 5, gfx.COLOR_GREEN, 0.6)
    elseif e.kind == "poring" then
        ground_ellipse(e.x, e.y, 8 - e.hop * 0.3, gfx.COLOR_BLACK, 0.35)
        local sx, sy = pollen.Project(e.x, e.y, e.hop)
        gfx.circ_fill(sx, sy - 6, 7, gfx.COLOR_PINK)
        gfx.circ_fill(sx - 2, sy - 9, 2, gfx.COLOR_WHITE, 0.8)
        gfx.px(sx - 2, sy - 6, gfx.COLOR_BLACK)
        gfx.px(sx + 2, sy - 6, gfx.COLOR_BLACK)
    elseif e.kind == "player" then
        ground_ellipse(e.x, e.y, 7, gfx.COLOR_BLACK, 0.4)
        local sx, sy = pollen.Project(e.x, e.y, 0)
        gfx.rect_fill(sx - 3, sy - 5, 2, 5, gfx.COLOR_DARK_BLUE)
        gfx.rect_fill(sx + 1, sy - 5, 2, 5, gfx.COLOR_DARK_BLUE)
        gfx.rect_fill(sx - 4, sy - 13, 8, 9, gfx.COLOR_BLUE)
        gfx.circ_fill(sx, sy - 17, 4, gfx.COLOR_PEACH)
        gfx.rect_fill(sx - 4, sy - 22, 8, 3, gfx.COLOR_BROWN)
    end
end

local function draw_world()
    -- depth key of every sprite = screen y of its feet
    local list = {}
    for _, e in ipairs(State.ents) do
        e.gy = pollen.GroundY(e.x, e.y)
        list[#list + 1] = e
    end
    table.sort(list, function(a, b) return a.gy < b.gy end)

    if State.shadows then pollen.DrawShadows() end
    pollen.DrawGroups(unpack(FLAT))

    if State.sorted then
        local prev = -BIG
        for _, e in ipairs(list) do
            pollen.DrawDepth(prev, e.gy, unpack(VERTICAL))
            draw_entity(e)
            prev = e.gy
        end
        pollen.DrawDepth(prev, BIG, unpack(VERTICAL))
    else
        for _, e in ipairs(list) do draw_entity(e) end
        pollen.DrawDepth(-BIG, BIG, unpack(VERTICAL))
    end

    if State.bands then
        for _, e in ipairs(list) do
            gfx.line(0, e.gy, W, e.gy, gfx.COLOR_RED, 0.5)
        end
    end
end

local function right_text(s, y, color)
    local w = usagi.measure_text(s)
    gfx.text(s, W - w - 4, y, color or gfx.COLOR_LIGHT_GRAY)
end

function _draw(dt)
    gfx.clear(gfx.COLOR_BLACK)
    apply_view()
    draw_ground()
    draw_world()

    -- ground cursor
    local mx, my = input.mouse()
    if input.mouse_over() then
        local pts = {}
        local px, py = pollen.Project(State.gx + 9, State.gy, 0)
        for k = 1, 16 do
            local a = k / 16 * math.pi * 2
            local qx, qy = pollen.Project(State.gx + 9 * math.cos(a), State.gy + 9 * math.sin(a), 0)
            pts[#pts + 1] = { px, py, qx, qy, gfx.COLOR_YELLOW, 0.9 }
            px, py = qx, qy
        end
        gfx.lines(pts)
    end

    -- HUD
    local backend = pollen.Backend()
    right_text("pollen 1.1 [" .. backend .. "]", 4, backend == "gpu" and gfx.COLOR_GREEN or gfx.COLOR_ORANGE)
    right_text(string.format("fps %.0f", State.fps), 13)
    right_text(string.format("pitch %.0f  yaw %.0f", math.deg(State.pitch), math.deg(State.yaw) % 360), 22)
    right_text(string.format("wind %+.0f", State.wind), 31)
    local flags = {}
    if not State.sorted then flags[#flags + 1] = "NO-SORT" end
    if not State.shadows then flags[#flags + 1] = "NO-SHADOW" end
    if State.rain then flags[#flags + 1] = "RAIN" end
    if #flags > 0 then right_text(table.concat(flags, " "), 40, gfx.COLOR_PEACH) end
    if State.counts then
        local y = 51
        for _, g in ipairs(pollen.Groups()) do
            right_text(g .. " " .. (State.alive[g] or 0), y, gfx.COLOR_WHITE)
            y = y + 9
        end
    end
    gfx.text("LMB walk   Q/E yaw   R/F pitch   T rain   G life", 4, 4, gfx.COLOR_WHITE, 0.85)
    gfx.text(", . wind  C clear  F1 counts F2 bands F3 sort F4 shadow", 4, 13, gfx.COLOR_LIGHT_GRAY, 0.85)

    -- hotbar
    local slot_w = W / #SPELLS
    for i, s in ipairs(SPELLS) do
        local x = (i - 1) * slot_w
        gfx.rect_fill(x + 1, H - 14, slot_w - 2, 13, gfx.COLOR_BLACK, 0.7)
        gfx.text(i .. " " .. s.name, x + 4, H - 11, s.name == State.last_cast and gfx.COLOR_YELLOW or gfx.COLOR_WHITE)
    end

    if input.mouse_over() then
        gfx.line(mx - 4, my, mx - 2, my, gfx.COLOR_WHITE)
        gfx.line(mx + 2, my, mx + 4, my, gfx.COLOR_WHITE)
        gfx.line(mx, my - 4, mx, my - 2, gfx.COLOR_WHITE)
        gfx.line(mx, my + 2, mx, my + 4, gfx.COLOR_WHITE)
    end
end