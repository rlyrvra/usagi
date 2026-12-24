-- name = gpu part expansion

-- The v2 shader-particle expansion, end to end: MULTIPLE POOLS (one
-- handle per layer — dust behind the text, additive sparks in front),
-- the SPAWN HELPERS (one burst call: count, angle/spread cone, speed and
-- life ranges, delay), per-pool ADDITIVE BLEND, per-pool TIME CONTROL
-- (pause / slow-mo / live), TURBULENCE, and the movable attractors
-- (set/remove follow the mouse — no rebuild per frame).
--   Arrows      -> move the emitter anchor (the dust follows it)
--   BTN1 / 1    -> additive spark burst at the anchor (one spawn call)
--   BTN2 / 2    -> hitstop: freeze the dust pool (time_scale 0), again
--                  restores 1.0 (BTN3 cycles 1.0 -> 0.25 -> 1.0 slow-mo)
--   Mouse       -> attractor #1 follows the cursor (set, not rebuild)
--   Z (BTN5)    -> USAGI_GPUPART2_SMOKE=1 probe: bursts, counts, the
--                  attractor id contract, time scale; exits nonzero on
--                  failure
--
-- Smoke: USAGI_GPUPART2_SMOKE=1 runs frames and verifies the surface,
-- exits nonzero on failure. Needs gfx.gpu_caps().particles (desktop GL
-- 3.3+); attractor rows need .compute.

State = State or {}

function _init()
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.ax, State.ay = 160, 110 -- the emitter anchor
    State.smoke = (os.getenv("USAGI_GPUPART2_SMOKE") ~= nil)
    State.smoke_frame = 0
    State.dust_frozen = false
    State.slow = false

    local caps = gfx.gpu_caps()
    if not caps.particles then
      State.no_gpu = caps.backend
      return
    end
    -- Pool 1: the slow dust layer (alpha blend, behind everything).
    State.dust = gfx.gpu_part_init(4096, { blend = "alpha" })
    -- Pool 2: additive sparks in front.
    State.spark = gfx.gpu_part_init(2048, { blend = "add" })
    -- Pool 3: a demonstration pool frozen at birth (time_scale 0).
    State.held = gfx.gpu_part_init(256, { blend = "add", time_scale = 0 })
    State.attractor_id = nil
    if caps.compute then
      -- One repeller above the anchor; the mouse re-aims it via set().
      State.attractor_id =
        gfx.gpu_part_attractor(160, 60, -40, 120, State.dust)
    end
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

---One burst through the spawn helpers: 26 sparks fanned over a wide cone
---with jittered speed and life — the proposal's sample, adapted.
local function spark_burst(x, y)
  gfx.gpu_part_spawn({
    x = x, y = y,
    count = 26,
    angle = -math.pi / 2, spread = math.pi * 1.4,
    speed = { 40, 160 },
    life = { 0.4, 1.1 },
    drag = 1.2,
    size = 4, size_end = 1,
    color = 12, color_end = 10,
    flicker = 0.4,
    shape = "spark",
  }, State.spark)
end

local function dust_wisp(x, y)
  gfx.gpu_part_spawn({
    x = x, y = y,
    count = 3,
    angle = -math.pi / 2, spread = 0.9,
    speed = { 4, 14 },
    life = 2.6,
    size = 2, size_end = 3,
    color = 8, color_end = 2,
    alpha = 0.5, alpha_end = 0.0,
    turb = 5, turb_freq = 1.7,
    ease = 2,
  }, State.dust)
end

function _update(dt)
  if State.no_gpu then
    return
  end
  local spd = 60 * dt
  if input.held(input.LEFT) then State.ax = State.ax - spd end
  if input.held(input.RIGHT) then State.ax = State.ax + spd end
  if input.held(input.UP) then State.ay = State.ay - spd end
  if input.held(input.DOWN) then State.ay = State.ay + spd end
  State.ax = math.max(8, math.min(312, State.ax))
  State.ay = math.max(40, math.min(160, State.ay))

  -- The dust emitter follows the anchor.
  dust_wisp(State.ax, State.ay)

  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    spark_burst(State.ax, State.ay)
    log("burst: 26 sparks, one spawn call")
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.dust_frozen = not State.dust_frozen
    gfx.gpu_part_time_scale(State.dust_frozen and 0 or 1, State.dust)
    log(State.dust_frozen and "dust pool FROZEN (scale 0)" or "dust pool live (scale 1)")
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    State.slow = not State.slow
    gfx.gpu_part_time_scale(State.slow and 0.25 or 1, State.spark)
    log(State.slow and "sparks at 0.25x" or "sparks at 1.0x")
  end
  -- The attractor follows the mouse via set() — no rebuild.
  if State.attractor_id then
    local mx, my = input.mouse()
    gfx.gpu_part_attractor_set(State.attractor_id, mx, my, -40, 120, State.dust)
  end

  -- Smoke: burst -> count -> freeze -> count -> attractor id contract.
  if State.smoke then
    State.smoke_frame = State.smoke_frame + 1
    if State.smoke_frame == 6 then
      spark_burst(160, 110)
      gfx.gpu_part_spawn({ x = 160, y = 110, count = 10, delay = 0.4, life = 1.5 }, State.held)
      State.burst_count = gfx.gpu_part_count(State.spark)
    elseif State.smoke_frame == 10 then
      -- The burst is alive; the frozen pool holds its delayed particles.
      local held = gfx.gpu_part_count(State.held)
      if State.burst_count < 20 or held ~= 10 then
        error("USAGI_GPUPART2_SMOKE: counts wrong (spark " .. State.burst_count
          .. ", held " .. held .. ")")
      end
      gfx.gpu_part_time_scale(0, State.spark)
      State.frozen_count = gfx.gpu_part_count(State.spark)
    elseif State.smoke_frame == 14 then
      -- A frozen pool's count must not decay.
      if gfx.gpu_part_count(State.spark) ~= State.frozen_count then
        error("USAGI_GPUPART2_SMOKE: time_scale 0 did not freeze the pool")
      end
      gfx.gpu_part_time_scale(1, State.spark)
      if not State.attractor_id then
        error("USAGI_GPUPART2_SMOKE: attractor id missing (compute off?)")
      end
      gfx.gpu_part_attractor_set(State.attractor_id, 200, 80, -40, 120, State.dust)
      gfx.gpu_part_attractor_remove(State.attractor_id, State.dust)
      -- A second remove errors; the id contract holds.
      local ok, err = pcall(gfx.gpu_part_attractor_remove, State.attractor_id, State.dust)
      -- ok == true would mean the double remove SILENTLY passed; the error
      -- text must name the already-removed slot.
      if ok or not tostring(err):find("already removed", 1, true) then
        error("USAGI_GPUPART2_SMOKE: double remove did not error: " .. tostring(err))
      end
      local new_id = gfx.gpu_part_attractor(160, 60, 30, 100, State.dust)
      gfx.gpu_part_attractor_clear(State.dust)
      log("PASS: pools, bursts, freeze, attractor ids all hold")
    elseif State.smoke_frame == 16 then
      gfx.gpu_part_free(State.held)
      gfx.gpu_part_spawn({ x = 160, y = 110, life = 0.1 }, State.spark)
    end
  end
end

function _draw()
  if State.no_gpu then
    gfx.clear(gfx.COLOR_BLACK)
    gfx.text("no shader particles on this backend", 8, 60, gfx.COLOR_WHITE)
    gfx.text(State.no_gpu, 8, 76, gfx.COLOR_LIGHT_GRAY)
    gfx.text("see dandelion.lua for the CPU fallback", 8, 92, gfx.COLOR_DARK_GRAY)
    return
  end

  gfx.clear(gfx.COLOR_BLACK)

  -- Pool order = layer order: dust BEHIND, sparks IN FRONT.
  gfx.gpu_part_draw(State.dust)

  gfx.text("emitter", State.ax - 18, State.ay + 6, gfx.COLOR_LIGHT_GRAY)
  gfx.circ(State.ax, State.ay, 3, gfx.COLOR_YELLOW)

  gfx.gpu_part_draw(State.spark)

  gfx.text("gpu part expansion v2", 4, 4, gfx.COLOR_WHITE)
  gfx.text("1: burst  2: freeze dust  3: slow sparks  mouse: attractor", 4, 14,
    gfx.COLOR_DARK_GRAY)
  gfx.text("pools " .. tostring(State.dust) .. "," .. tostring(State.spark)
    .. "," .. tostring(State.held) .. "  alive "
    .. gfx.gpu_part_count(State.dust) .. "/" .. gfx.gpu_part_count(State.spark),
    4, 24, gfx.COLOR_DARK_GRAY)
  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 174 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
