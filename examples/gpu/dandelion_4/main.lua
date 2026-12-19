--[[ dandelion_gpu playground
  LEFT / RIGHT   previous / next effect          UP / DOWN   spawn scale
  Mouse LEFT     cast at cursor (hold + drag to paint a trail)
  Mouse RIGHT    directional hit_impact, aimed away from the dummy (+ hitstop)
  BTN1 (Z)       cast at screen centre           BTN2 (X)    toggle pixel snap
  BTN3 (C)       orientation test squares        BTN4 (V)    camera sway
  BTN5 (Q)       clear all particles             BTN6 (E)    attractor follows mouse
  H              toggle HUD
  Ambient scenes (campfire, floating seeds, firefly swarm) respawn on timers.
]]

-- Adjust this require to however LIBRARIES are resolved in your project.
local fx = require("dandelion_gpu")

local W, H = usagi.GAME_W, usagi.GAME_H
local GROUND_Y = 150
local DUMMY = { x = 160, y = GROUND_Y - 12 }
local CAMPFIRE = { x = 60, y = GROUND_Y - 4 }

local function atan2(y, x) return (math.atan2 or math.atan)(y, x) end

local function build_list()
    local list = {}
    for _, n in ipairs(fx.Emitters()) do list[#list + 1] = { name = n, kind = "emitter" } end
    local ps = fx.Particles()
    table.sort(ps)
    for _, n in ipairs(ps) do list[#list + 1] = { name = n, kind = "particle" } end
    return list
end

local function cast(name, x, y, extra)
    local vars = { scale = State.scale }
    if extra then for k, v in pairs(extra) do vars[k] = v end end
    State.casts = State.casts + 1
    return fx.Spawn(name, x, y, vars)
end

function _init()
    if State then fx.ClearAll() end
    State = {
        list = build_list(), sel = 1, scale = 1, snap = true, orient = false, sway = false,
        attract = false, hud = true, t = 0, camx = 0, camy = 0, casts = 0,
        camp_t = 0, swarm_t = 0, seed_t = 0, compute = false,
    }
    fx.SetSettings({ pixel_snap = true })
    fx.SetFloor(GROUND_Y)                              -- compute debris bounces here
    fx.SetGroupBudget("hit", 800, "evict_oldest")      -- per-group budgets work like dandelion.lua
    State.compute = fx.Backend().compute               -- also loads the compute kernels if supported
end

function _update(dt)
    local S = State
    S.t = S.t + dt

    -- camera (world -> screen = world - cam); particles follow it automatically
    if S.sway then
        S.camx, S.camy = math.sin(S.t * 0.7) * 24, math.cos(S.t * 0.5) * 6
    else
        S.camx = S.camx * (1 - math.min(1, dt * 6))
        S.camy = S.camy * (1 - math.min(1, dt * 6))
    end
    fx.SetCamera(S.camx, S.camy)
    fx.Update(dt)                                      -- drives the clock: respects hitstop / slow-mo

    -- selection / parameters
    if input.pressed(input.RIGHT) then S.sel = S.sel % #S.list + 1 end
    if input.pressed(input.LEFT) then S.sel = (S.sel - 2) % #S.list + 1 end
    if input.pressed(input.UP) then S.scale = math.min(3, S.scale + 0.25) end
    if input.pressed(input.DOWN) then S.scale = math.max(0.25, S.scale - 0.25) end

    -- toggles
    if input.pressed(input.BTN2) then
        S.snap = not S.snap
        fx.SetSettings({ pixel_snap = S.snap })
    end
    if input.pressed(input.BTN3) then
        S.orient = not S.orient
        fx.DebugOrientation(S.orient)
    end
    if input.pressed(input.BTN4) then S.sway = not S.sway end
    if input.pressed(input.BTN5) then fx.ClearAll() end
    if input.pressed(input.BTN6) then S.attract = not S.attract end
    if input.key_pressed(input.KEY_H) then S.hud = not S.hud end

    -- mouse
    local mx, my = input.mouse()
    local wx, wy = mx + S.camx, my + S.camy
    local name = S.list[S.sel].name
    if input.mouse_over() then
        if input.mouse_pressed(input.MOUSE_LEFT) then fx.ClearTrail("brush") end
        if input.mouse_held(input.MOUSE_LEFT) then
            fx.SpawnTrail("brush", name, wx, wy, 10, { scale = S.scale })
        end
        if input.mouse_pressed(input.MOUSE_RIGHT) then
            local ang = atan2(wy - DUMMY.y, wx - DUMMY.x) * 180 / math.pi
            cast("hit_impact", wx, wy, { angle = ang })
            effect.hitstop(0.05)
        end
    end
    if input.pressed(input.BTN1) then cast(name, W / 2 + S.camx, 70 + S.camy) end

    -- compute-tier attractor (only affects presets with "attract")
    if S.attract then fx.SetAttractor(wx, wy, 120) else fx.SetAttractor(nil) end

    -- ambient scenes
    S.camp_t = S.camp_t - dt
    if S.camp_t <= 0 then S.camp_t = 3.8; fx.Spawn("campfire", CAMPFIRE.x, CAMPFIRE.y) end
    S.seed_t = S.seed_t - dt
    if S.seed_t <= 0 then S.seed_t = 3.0; fx.Spawn("seed_float", 210, GROUND_Y - 4) end
    S.swarm_t = S.swarm_t - dt
    if S.swarm_t <= 0 then S.swarm_t = 6.0; fx.Spawn("firefly_swarm", 250, 95) end
end

local function draw_scene(S)
    local cx, cy = S.camx, S.camy
    gfx.clear(gfx.COLOR_DARK_BLUE)
    gfx.rect_fill(0, 50, W, 50, gfx.COLOR_DARK_PURPLE, 0.45)
    gfx.rect_fill(0, 100, W, 50, gfx.COLOR_INDIGO, 0.25)

    for i = 1, 45 do                                   -- parallax stars
        local sx = (i * 73 - cx * 0.2) % W
        local sy = (i * 37) % 90 - cy * 0.1
        gfx.px(sx, sy, gfx.COLOR_WHITE, 0.3 + 0.7 * ((i % 3) / 2))
    end

    gfx.rect_fill(-40 - cx, GROUND_Y - cy, W + 80, H, gfx.COLOR_BROWN)
    gfx.rect_fill(-40 - cx, GROUND_Y - cy, W + 80, 2, gfx.COLOR_DARK_GREEN)

    -- campfire logs
    gfx.rect_fill(CAMPFIRE.x - 8 - cx, CAMPFIRE.y - cy, 16, 3, gfx.COLOR_DARK_GRAY)
    gfx.rect_fill(CAMPFIRE.x - 5 - cx, CAMPFIRE.y - 3 - cy, 10, 3, gfx.COLOR_BROWN)

    -- hit dummy
    gfx.rect_fill(DUMMY.x - 5 - cx, DUMMY.y - cy, 10, 12, gfx.COLOR_LIGHT_GRAY)
    gfx.circ_fill(DUMMY.x - cx, DUMMY.y - 4 - cy, 5, gfx.COLOR_PEACH)
end

local function draw_hud(S, dt)
    fx.Debug(dt)
    local sel = S.list[S.sel]
    gfx.text("< " .. sel.name .. " (" .. sel.kind .. ") >", 6, 38, gfx.COLOR_YELLOW)
    gfx.text(string.format("scale %.2f  snap %s  sway %s  attract %s  compute %s  casts %d",
        S.scale, S.snap and "on" or "off", S.sway and "on" or "off", S.attract and "on" or "off",
        S.compute and "on" or "off", S.casts), 6, 48, gfx.COLOR_WHITE)
    if S.orient then
        gfx.text("red square must sit top-left, green top-right", 6, 58, gfx.COLOR_PINK)
    end
    gfx.text("</>:effect  ^/v:scale  LMB:cast (hold: paint)  RMB:hit", 6, H - 26, gfx.COLOR_LIGHT_GRAY)
    gfx.text("Z:centre X:snap C:orient V:sway Q:clear E:attract H:hud", 6, H - 16, gfx.COLOR_LIGHT_GRAY)
end

function _draw(dt)
    local S = State
    draw_scene(S)
    fx.DrawPoints()                                    -- tier 2 (compute) points, layerable

    if S.hud then draw_hud(S, dt) end
    if input.mouse_over() then
        local mx, my = input.mouse()
        gfx.circ(mx, my, 4, gfx.COLOR_WHITE, 0.6)
    end

    fx.DrawLayer()                                     -- tier 1 (GL 3.30 shader) pass: LAST
end