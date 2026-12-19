-- main.lua: testing ground for dandelion_gpu (+ nv3.thunder_cathedral port)
-- Needs: dandelion_gpu.lua, effects_nv3.lua, data/dandelion/gpu_particles.json + gpu_emitters.json
-- Optional A/B: if the ORIGINAL dandelion is requirable as "dandelion" (with nv3.thunder_cathedral
-- in its own data), key V spawns the original beside the GPU version.
local dand = require("dandelion_gpu")
require("effects_nv3")

local ok_orig, orig = pcall(require, "dandelion")
if not ok_orig then orig = nil end

local EFFECTS = { "nv3.thunder_cathedral", "explosion", "firework", "campfire", "smoke",
                  "shockwave", "ember", "spark" }
local KEYS = { input.KEY_1, input.KEY_2, input.KEY_3, input.KEY_4, input.KEY_5,
               input.KEY_6, input.KEY_7, input.KEY_8 }

local sel = 1
local fps = 60
local budget_on, trail_on, ab_on, storm_on = false, false, false, false
local stress_n = 40
local attractors_available = true
local H = 120
local quality = 1
local QUALITIES = { 0.5, 1, 2, 4 }
local qi = 2
local storm_t = 0
local msg, msg_t = "", -10

local function say(s) msg, msg_t = s, usagi.elapsed end

local function fire(name, x, y)
  local vars = nil
  if name == "nv3.thunder_cathedral" then vars = { H = H, quality = quality } end
  if ab_on and orig and name == "nv3.thunder_cathedral" then
    -- same seed on both sides so the bolt shapes match frame for frame
    local seed = math.random() * 10000
    dand.Spawn(name, x - 60, y, { H = H, quality = quality, seed = seed })
    orig.Spawn(name, x + 60, y, { H = H, seed = seed })
  else
    dand.Spawn(name, x, y, vars)
  end
end

function _init()
  dand.SetSettings({ max_particles = 20000 })
  dand.Spawn("campfire", 40, usagi.GAME_H - 20)
end

function _update(dt)
  dand.Update(dt)
  if orig then orig.Update(dt) end

  local _, em = dand.Count()
  if em == 0 then dand.Spawn("campfire", 40, usagi.GAME_H - 20) end

  local mx, my = input.mouse()
  local over = input.mouse_over()

  for i, k in ipairs(KEYS) do
    if input.key_pressed(k) then sel = i end
  end

  if over and input.mouse_pressed(input.MOUSE_LEFT) then fire(EFFECTS[sel], mx, my) end

  -- scroll = bolt height
  if over then
    local s = input.mouse_scroll()
    if s ~= 0 then H = math.max(30, math.min(170, H + s * 10)) end
  end

  -- hold Z: stress ember; [ ] batch size
  if over and input.held(input.BTN1) then dand.Spawn("ember", mx, my, { count = stress_n }) end
  if input.key_pressed(input.KEY_LBRACKET) then stress_n = math.max(5, stress_n - 20) end
  if input.key_pressed(input.KEY_RBRACKET) then stress_n = math.min(2000, stress_n + 20) end

  -- attractors (GL 4.3 compute)
  dand.AttractorClear()
  if over then
    local ok
    if input.mouse_held(input.MOUSE_RIGHT) then ok = dand.Attractor(mx, my, 600, 90)
    elseif input.mouse_held(input.MOUSE_MIDDLE) then ok = dand.Attractor(mx, my, -900, 70) end
    if ok == false then attractors_available = false end
  end

  if input.key_pressed(input.KEY_T) then trail_on = not trail_on end
  if trail_on and over then dand.SpawnTrail("mouse", "spark_trail", mx, my, 6) end

  if input.key_pressed(input.KEY_G) then
    budget_on = not budget_on
    if budget_on then dand.SetGroupBudget("vfx", 300) else dand.ClearGroupBudget("vfx") end
  end

  -- Q: cycle thunder dot density (spacing multiplier)
  if input.key_pressed(input.KEY_Q) then
    qi = qi % #QUALITIES + 1
    quality = QUALITIES[qi]
    say("quality (dot spacing x) = " .. quality)
  end

  -- V: A/B vs original
  if input.key_pressed(input.KEY_V) then
    if orig then ab_on = not ab_on; say("A/B " .. (ab_on and "on: GPU left, original right" or "off"))
    else say("original dandelion not requirable") end
  end

  -- R: thunder storm (random strikes) for load testing
  if input.key_pressed(input.KEY_R) then storm_on = not storm_on end
  if storm_on then
    storm_t = storm_t - dt
    if storm_t <= 0 then
      storm_t = 0.15
      dand.Spawn("nv3.thunder_cathedral", 20 + math.random() * (usagi.GAME_W - 40),
        usagi.GAME_H - 14, { H = H, quality = quality })
    end
  end

  if input.key_pressed(input.KEY_F) then
    dand.SpawnSequence("firework", usagi.GAME_W * 0.5, usagi.GAME_H - 10, 6, 0.25)
  end

  if input.key_pressed(input.KEY_C) then
    dand.ClearAll()
    if orig then orig.ClearAll() end
    say("cleared")
  end

  fps = fps * 0.95 + (1 / math.max(dt, 1e-4)) * 0.05
end

function _draw(dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.rect_fill(0, usagi.GAME_H - 12, usagi.GAME_W, 12, gfx.COLOR_BLACK)

  dand.Draw()
  if orig then orig.DrawGroups("play") end

  if input.mouse_over() then
    local mx, my = input.mouse()
    gfx.circ(mx, my, 4, gfx.COLOR_TRUE_WHITE, 0.6)
  end

  local count, emitters = dand.Count()
  local caps = gfx.gpu_caps and gfx.gpu_caps() or {}
  local lines = {
    string.format("%s | fps %.0f | alive %d | emit %d | queued %d",
      dand.IsGPU() and "GPU pool" or "CPU fallback", fps, count, emitters, dand.Pending()),
    "[" .. sel .. "] " .. EFFECTS[sel] .. "  (1-8 select, LMB strike)  H=" .. H .. " (scroll)",
    string.format("Q quality x%s  R storm:%s  V A/B:%s%s", tostring(quality),
      storm_on and "on" or "off", ab_on and "on" or "off", orig and "" or " (no original)"),
    string.format("Z stress x%d ([ ])  T trail:%s  G budget:%s  F fireworks  C clear",
      stress_n, trail_on and "on" or "off", budget_on and "on" or "off"),
    "RMB attract  MMB repel" .. (attractors_available and "" or " (no compute)")
      .. string.format("   compute:%s particles:%s", tostring(caps.compute), tostring(caps.particles)),
  }
  for i, l in ipairs(lines) do
    gfx.text(l, 5, 3 + (i - 1) * 9, gfx.COLOR_BLACK)
    gfx.text(l, 4, 2 + (i - 1) * 9, gfx.COLOR_WHITE)
  end
  if usagi.elapsed - msg_t < 1.2 then
    gfx.text(msg, usagi.GAME_W / 2 - usagi.measure_text(msg) / 2, usagi.GAME_H / 2, gfx.COLOR_YELLOW)
  end
end