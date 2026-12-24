-- name = Dandelion GPU particles
-- game_id = com.usagiengine.dandelion_gpu
--
-- The shader particle pool (`gfx.gpu_part_*`) driven the way dandelion.lua
-- drives its particle system: named declarative particle defs, spawn-time
-- evaluation of motion/color/size expressions, emitters that spawn on a
-- cadence, and painter's-order groups. The difference is where the work
-- happens: every def's per-frame motion is closed-form kinematics baked at
-- spawn (velocity, acceleration, drag, life), so after `gpu_part_spawn`
-- the CPU and Lua never touch a particle again — the vertex shader
-- integrates and draws the whole pool in ONE instanced draw call, on GL 3.3
-- and up. On GL 4.3 builds the compute layer adds attractor force fields
-- (`gfx.gpu_part_attractor`), integrated per frame on the GPU.
--
-- The four defs here mirror dandelion shapes:
--   ember      -> "disc",  palette color fade over life, drag
--   debris     -> "square", gravity (ay), spin (rot -> rot_end), shrink
--   spark      -> "spark", velocity-stretched, hot->cool color fade
--   pulse      -> "ring",  size growth, alpha fade out
-- Emitters are plain Lua: a spawn-per-frame cadence with spawn-time random
-- ranges, exactly like dandelion's circle_emitter handing mx/my chunks.
--
-- Platform behavior:
--   desktop GL 3.3+ (Windows/Linux/macOS) — the full demo.
--   GL 4.3 builds — BTN2 toggles an attractor field the embers swirl into.
--   Android / web / gles — gfx.gpu_caps().particles is false; the demo says
--   so on screen and runs a tiny CPU fallback (the ember def integrated in
--   Lua, drawn with gfx.circ_fill) so the degrade path stays visible.
--
-- Controls:
--   BTN1 (Z / pad-A) burst: 200 sparks from the center
--   BTN2 (X / pad-B) toggle the attractor field (GL 4.3 builds)
--   BTN3 (C / pad-X) pause/resume the emitters
--
-- USAGI_GPUPART_SMOKE=1 turns the demo into a headless self-test: it spawns
-- known kinematics, asserts the raster (gfx.get_px), the life-decay
-- bookkeeping, the ring-overwrite guard, and — on compute builds — that an
-- attractor actually displaces a cluster (annulus lit-pixel counts, control
-- vs. repeller). Prints GPUPART-SMOKE lines and quits. DEVELOPING.md's
-- xvfb + llvmpipe recipe runs it twice: plain (GL 4.3 draw shader +
-- compute) and USAGI_GPUPART_150=1 (the exact GLSL 150 vertex shader macOS
-- GL 3.3 compiles).

local caps = nil
local pool_ok = false
local has_compute = false

-- Emitters paused between bursts (BTN3).
local emitting = true

-- The attractor toggle (BTN2): one repeller the embers swirl into.
local attractor_on = false

-- The CPU fallback's state (nil until the degrade path runs).
local fallback = nil
local fallback_t = 0

-- ---------------------------------------------------------------------------
-- Declarative particle defs, dandelion-style: each def is a function from a
-- few spawn-time rolls to one spawn spec. This is the authoring layer —
-- everything it returns is numbers, because the GPU integration is
-- closed-form: motion must be expressible as (v0, a, drag) at spawn time.
-- ---------------------------------------------------------------------------

local DEFS = {
  -- Rising ember: disc, warm color fading to dark red, dies small.
  ember = function(x, y)
    return {
      x = x, y = y,
      vx = (math.random() - 0.5) * 14, vy = -20 - math.random() * 26,
      drag = 0.6, life = 1.4 + math.random() * 0.8,
      size = 3 + math.random() * 2, size_end = 0.5,
      color = 12, color_end = 4,           -- ORANGE -> BROWN
      alpha = 1, alpha_end = 0,
      shape = "disc",
    }
  end,
  -- Falling debris: square, gravity, spin, fades out mid-air.
  debris = function(x, y)
    return {
      x = x, y = y,
      vx = (math.random() - 0.5) * 60, vy = -30 - math.random() * 40,
      ax = 0, ay = 90,                     -- gravity pulls the debris down
      drag = 0.15, life = 2.2,
      size = 4, size_end = 2,
      rot = math.random() * 3.14, rot_end = math.random() * 6.28,
      color = 13, color_end = 6,           -- YELLOW -> DARK_GRAY
      alpha = 1, alpha_end = 0.4,
      shape = "square",
    }
  end,
  -- Spark: stretched along its velocity, hot core cooling out.
  spark = function(x, y, angle, speed)
    return {
      x = x, y = y,
      vx = math.cos(angle) * speed, vy = math.sin(angle) * speed,
      drag = 2.2, life = 0.5 + math.random() * 0.3,
      size = 2, size_end = 1,
      color = 15, color_end = 12,          -- WHITE -> ORANGE
      alpha = 1, alpha_end = 0,
      shape = "spark",
    }
  end,
  -- Pulse ring: grows and fades — the "shockwave" in dandelion VFX.
  pulse = function(x, y)
    return {
      x = x, y = y,
      life = 0.6,
      size = 6, size_end = 34,
      ring_w = 2,
      color = 6, color_end = 1,            -- GREEN -> BLACK edge fade
      alpha = 1, alpha_end = 0,
      shape = "ring",
    }
  end,
}

-- The fountain emitter: every frame it spawns a small wave of embers plus
-- debris from the nozzle — one array spec per wave, ONE engine crossing.
local wave = 0
local function emit_fountain()
  wave = wave + 1
  local cx, cy = usagi.GAME_W / 2, usagi.GAME_H - 26
  local specs = {}
  for i = 1, 6 do
    specs[#specs + 1] = DEFS.ember(cx + (math.random() - 0.5) * 18, cy)
  end
  if wave % 5 == 0 then
    specs[#specs + 1] = DEFS.debris(cx, cy)
  end
  gfx.gpu_part_spawn(specs)
end

local function burst_sparks()
  local cx, cy = usagi.GAME_W / 2, usagi.GAME_H / 2
  local specs = {}
  for i = 1, 200 do
    local a = math.random() * math.pi * 2
    specs[#specs + 1] = DEFS.spark(cx, cy, a, 60 + math.random() * 160)
  end
  specs[#specs + 1] = DEFS.pulse(cx, cy)
  gfx.gpu_part_spawn(specs)
end

-- ---------------------------------------------------------------------------
-- Smoke test (USAGI_GPUPART_SMOKE=1 only). Time-gated on usagi.elapsed so a
-- slow software renderer cannot skew the phases.
-- ---------------------------------------------------------------------------

local smoke = { active = os.getenv("USAGI_GPUPART_SMOKE") == "1",
                phase = 0, t0 = 0, lit = 0, outer_a = 0, ok_spawn = false,
                ok_shapes = false, ok_decay = false, ok_ring = false,
                ok_attractor = false, skipped_attractor = false }

-- Counts sampled pixels in the annulus r0..r1 around the screen center.
local function annulus_lit(r0, r1)
  local cx, cy = usagi.GAME_W / 2, usagi.GAME_H / 2
  local lit = 0
  for y = 0, usagi.GAME_H - 1, 2 do
    for x = 0, usagi.GAME_W - 1, 2 do
      local dx, dy = x - cx, y - cy
      local d2 = dx * dx + dy * dy
      if d2 >= r0 * r0 and d2 <= r1 * r1 then
        local r, g, b = gfx.get_px(x, y)
        if r and not (r == 0 and g == 0 and b == 0) then
          lit = lit + 1
        end
      end
    end
  end
  return lit
end

function _init()
  caps = gfx.gpu_caps()
  pool_ok = caps.particles
  -- USAGI_GPUPART_150 forces the GLSL 330 base draw shader (the macOS GL 3.3
  -- variant) even on a 4.3 build: the smoke then validates the base shader
  -- and skips the displacement phases (the 430 draw shader is what reads
  -- the attractor displacement).
  has_compute = caps.compute and os.getenv("USAGI_GPUPART_150") == nil
  if not pool_ok then
    return
  end
  gfx.gpu_part_init(4096)
  if smoke.active then
    -- Phase 0: spawn contract. One burst of 24 (8 per shape), then the
    -- over-batch guard must error, then the ring-overwrite probe.
    local specs = {}
    for i = 1, 8 do
      specs[#specs + 1] = DEFS.spark(usagi.GAME_W / 2, usagi.GAME_H / 2,
        i * math.pi / 4, 24)
      specs[#specs + 1] = DEFS.ember(usagi.GAME_W / 2 - 30, usagi.GAME_H / 2)
      specs[#specs + 1] = DEFS.debris(usagi.GAME_W / 2 + 30, usagi.GAME_H / 2)
    end
    smoke.ok_spawn = gfx.gpu_part_spawn(specs) == #specs
      and gfx.gpu_part_count() == #specs
    -- A spawn larger than the pool is refused (it would ring-overwrite the
    -- batch with itself mid-call). The burst above stays alive — phase 1
    -- rasterizes it, phase 2 waits out its life (<= 2.2 s).
    local big = {}
    for i = 1, 5000 do
      big[i] = DEFS.spark(0, 0, 0, 1)
    end
    smoke.ok_ring = not pcall(gfx.gpu_part_spawn, big)
    smoke.phase = 1
    smoke.t0 = usagi.elapsed
  end
end

function _update(dt)
  if smoke.active then
    -- get_px builds its CPU snapshot at the end of the first frame that
    -- calls it, so latch every frame like the 2d_gpu_particles smoke does.
    gfx.get_px(0, 0)
    local t = usagi.elapsed - smoke.t0
    if smoke.phase == 1 and t > 0.4 then
      -- Phase 1: rasterization. The three shapes burn at the center; the
      -- HUD alone cannot reach 40 sampled pixels.
      local lit = 0
      for y = 0, usagi.GAME_H - 1, 2 do
        for x = 0, usagi.GAME_W - 1, 2 do
          local r, g, b = gfx.get_px(x, y)
          if r and not (r == 0 and g == 0 and b == 0) then
            lit = lit + 1
          end
        end
      end
      smoke.ok_shapes = lit > 40
      smoke.lit = lit
      smoke.phase = 2
    elseif smoke.phase == 2 and t > 3.4 then
      -- Phase 2: the same particles expired (life <= 2.2): the count decays
      -- to zero with NO Lua-side bookkeeping.
      smoke.ok_decay = gfx.gpu_part_count() == 0
      -- Phase 3: attractor displacement, control vs. repeller. A stationary
      -- cluster at the center; the outer annulus stays dark in the control
      -- and lights up when the repeller pushes the cluster outward.
      if has_compute then
        local cx, cy = usagi.GAME_W / 2, usagi.GAME_H / 2
        gfx.gpu_part_clear()
        local cluster = {}
        for i = 1, 220 do
          local a = math.random() * math.pi * 2
          local r = 3 + math.random() * 8
          cluster[#cluster + 1] = {
            x = cx + math.cos(a) * r, y = cy + math.sin(a) * r,
            life = 6, size = 2, color = 12, shape = "square",
          }
        end
        gfx.gpu_part_spawn(cluster)
        smoke.phase = 4
        smoke.t0 = usagi.elapsed
      else
        smoke.skipped_attractor = true
        smoke.phase = 6
      end
    elseif smoke.phase == 4 and usagi.elapsed - smoke.t0 > 1.0 then
      gfx.get_px(0, 0)
      smoke.outer_a = annulus_lit(24, 90)
      gfx.gpu_part_attractor(usagi.GAME_W / 2, usagi.GAME_H / 2, -160, 0)
      smoke.phase = 5
      smoke.t0 = usagi.elapsed
    elseif smoke.phase == 5 and usagi.elapsed - smoke.t0 > 1.0 then
      gfx.get_px(0, 0)
      local outer_b = annulus_lit(24, 90)
      smoke.ok_attractor = outer_b >= smoke.outer_a + 20
      gfx.gpu_part_attractor_clear()
      smoke.phase = 6
    elseif smoke.phase == 6 then
      local ok = smoke.ok_spawn and smoke.ok_shapes and smoke.ok_decay
        and smoke.ok_ring
        and (smoke.skipped_attractor or smoke.ok_attractor)
      print(string.format(
        "GPUPART-SMOKE backend=%s gl=%s particles=%s compute=%s spawn=%s shapes=%s decay=%s ring_guard=%s attractor=%s lit=%d",
        caps.backend, caps.gl or "nil", tostring(caps.particles),
        tostring(caps.compute), tostring(smoke.ok_spawn),
        tostring(smoke.ok_shapes), tostring(smoke.ok_decay),
        tostring(smoke.ok_ring),
        smoke.skipped_attractor and "skip" or tostring(smoke.ok_attractor),
        smoke.lit))
      print(ok and "GPUPART-SMOKE PASS" or "GPUPART-SMOKE FAIL")
      usagi.quit()
    end
    return
  end

  -- Interactive demo input.
  if input.pressed(input.BTN1) then
    burst_sparks()
  end
  if input.pressed(input.BTN2) then
    attractor_on = not attractor_on
    if not has_compute then
      print("attractors need gfx.gpu_caps().compute — this build draws the base pool only")
    end
  end
  if input.pressed(input.BTN3) then
    emitting = not emitting
  end
  if pool_ok and emitting then
    emit_fountain()
  end
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)

  if not pool_ok then
    -- Degrade path: the same ember def integrated in Lua, drawn
    -- per-particle — what gfx.gpu_part_draw replaces.
    gfx.text("gfx.gpu_caps().particles = false on this backend", 8, 8, 11)
    gfx.text("desktop GL 3.3+ required for the shader pool", 8, 18, 11)
    fallback_t = fallback_t + dt
    if fallback_t > 0.1 then
      fallback_t = 0
      fallback = fallback or {}
      fallback[#fallback + 1] = {
        x = usagi.GAME_W / 2, y = usagi.GAME_H - 26,
        vx = (math.random() - 0.5) * 14, vy = -20 - math.random() * 26,
        life = 2.0, age = 0,
      }
    end
    if fallback then
      for i = #fallback, 1, -1 do
        local p = fallback[i]
        p.age = p.age + dt
        if p.age > p.life then
          table.remove(fallback, i)
        else
          p.vy = p.vy + 30 * dt
          p.x = p.x + p.vx * dt
          p.y = p.y + p.vy * dt
          gfx.circ_fill(p.x, p.y, 2, 12)
        end
      end
    end
    return
  end

  -- The attractor field, if on (GL 4.3 builds): one repeller at the nozzle
  -- pulls the embers back into a fountain crown. Additive displacement on
  -- top of the closed-form base — see particles.rs for the exact model.
  -- Smoke mode manages its own attractor phases from _update; the
  -- interactive toggle must not touch the field there.
  if not smoke.active then
    if attractor_on and has_compute then
      -- Declarative per-frame field: CLEAR then ADD. The add call appends
      -- to the active set, so re-adding every frame without the clear hit
      -- the 8-attractor cap eight frames after the toggle ("at most 8
      -- attractors are active at once").
      gfx.gpu_part_attractor_clear()
      gfx.gpu_part_attractor(usagi.GAME_W / 2, usagi.GAME_H - 60, -90, 70)
    elseif not attractor_on then
      gfx.gpu_part_attractor_clear()
    end
  end

  gfx.gpu_part_draw()

  gfx.text("dandelion gpu particles", 8, 6, 15)
  gfx.text("BTN1 burst  BTN2 attractor  BTN3 emitters", 8, 16, 12)
  gfx.text("alive: " .. gfx.gpu_part_count(), 8, 26, 12)
  if attractor_on and has_compute then
    gfx.text("attractor ON (compute)", 8, 36, 6)
  end
end
