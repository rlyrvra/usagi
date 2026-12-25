-- name = usagi_shapes demo

-- The usagi_shapes first wave (docs/usagi_shapes.md): one call, one
-- complete result. The left sheet shows the new fills; the right side
-- shows the three effect kinds (Draw / Fire / Follow) with the engine
-- owning time, randomness and memory.
--   Arrows    -> move the follower dot (its trail follows the calls)
--   BTN1 / 1  -> burst at the follower
--   BTN2 / 2  -> shockwave + slash at the follower
--   BTN3 / 3  -> popup at the follower
--   BTN4 / 4  -> fire a bolt across the sheet area
--   Z         -> USAGI_SHAPES_SMOKE=1 probe (get_px rows, exits nonzero
--                on failure)

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.fx, State.fy = 240, 90 -- follower (the trail/burst anchor)
    State.smoke = (os.getenv("USAGI_SHAPES_SMOKE") ~= nil)
    State.smoke_frame = 0
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

local T = usagi.elapsed or 0

-- The static sheet: every new fill called once per frame, positioned so
-- the smoke probes can hit stable pixels.
local function draw_sheet()
  local y = 10
  -- rect_rot_fill: rotation 0 in the smoke (probe-exact), spin otherwise.
  local rot = State.smoke and 0 or T
  gfx.rect_rot_fill(14, y, 30, 14, rot, gfx.COLOR_RED)
  gfx.text("rect_rot", 8, y + 16, gfx.COLOR_WHITE)

  -- elli_rot_fill
  gfx.elli_rot_fill(60, y + 7, 18, 7, rot, gfx.COLOR_ORANGE)
  gfx.text("elli_rot", 48, y + 16, gfx.COLOR_WHITE)

  -- taper_fill: a comet (fat head, thin tail)
  gfx.taper_fill(96, y + 7, 132, y + 7, 7, 1, gfx.COLOR_YELLOW)
  gfx.text("taper", 96, y + 16, gfx.COLOR_WHITE)

  -- star_fill: a 5-tip pickup
  gfx.star_fill(160, y + 7, 9, 4, 5, (State.smoke and 0 or -T), gfx.COLOR_GREEN)
  gfx.text("star", 150, y + 16, gfx.COLOR_WHITE)

  -- chord_fill: a liquid-level dome (half disc)
  gfx.chord_fill(200, y + 14, 9, math.pi, 2 * math.pi, gfx.COLOR_BLUE)
  gfx.text("chord", 192, y + 16, gfx.COLOR_WHITE)

  -- arrow
  gfx.arrow(228, y + 7, 262, y + 7, 9, gfx.COLOR_INDIGO)
  gfx.text("arrow", 230, y + 16, gfx.COLOR_WHITE)

  -- spline_ex: a rope through 4 control points
  gfx.spline_ex({ 8, 40, 40, 28, 72, 48, 104, 36 }, 2, gfx.COLOR_PINK)
  gfx.text("spline_ex", 8, 52, gfx.COLOR_WHITE)

  -- spline_fill: a closed blob
  gfx.spline_fill({ 150, 40, 168, 32, 186, 40, 178, 52, 158, 52 }, gfx.COLOR_DARK_GREEN)
  gfx.text("spline_fill", 148, 52, gfx.COLOR_WHITE)
end

-- The effect side: one of each kind.
local function draw_effects()
  -- Draw: glow pulses on the clock; ribbon rides a sine; bolt flickers.
  local pulse = 10 + (math.sin(T * 3) + 1) * 4
  gfx.glow(240, 40, pulse, gfx.COLOR_YELLOW, 0.6)
  local pts = {}
  for i = 0, 8 do
    pts[#pts + 1] = 200 + i * 14
    pts[#pts + 1] = 70 + math.sin(T * 4 + i * 0.7) * 6
  end
  gfx.ribbon(pts, 8, 1, gfx.COLOR_INDIGO, 0.8)
  gfx.bolt(200, 96, 312, 96, gfx.COLOR_WHITE)

  -- Follow: the trail behind the follower dot (called every frame). The
  -- smoke drives its own two-point trail, so the live one parks.
  if not State.smoke then
    gfx.trail("dot", State.fx, State.fy, 8, gfx.COLOR_RED)
  end
  gfx.circ_fill(State.fx, State.fy, 3, gfx.COLOR_WHITE)
end

-- The fire band (y 118..140) activity: count pixels that are neither the
-- black background nor nil in the mirror. The Fire effects (popup glyphs,
-- burst sparks, the trail band) mark this band; alpha-blended pixels may
-- read back as nils or re-quantized slots, so the count is the signal.
local function band_activity()
  local n = 0
  for yy = 118, 140 do
    for xx = 0, 319 do
      local _, _, _, sl = gfx.get_px(xx, yy)
      if sl == nil or sl ~= gfx.COLOR_BLACK then
        n = n + 1
      end
    end
  end
  return n
end

function _update(dt)
  T = usagi.elapsed or 0
  local speed = 70 * dt
  if input.held(input.LEFT) then State.fx = State.fx - speed end
  if input.held(input.RIGHT) then State.fx = State.fx + speed end
  if input.held(input.UP) then State.fy = State.fy - speed end
  if input.held(input.DOWN) then State.fy = State.fy + speed end
  State.fx = math.max(6, math.min(314, State.fx))
  State.fy = math.max(108, math.min(140, State.fy))

  if input.pressed(input.BTN1) or input.key_pressed(input.KEY_1) then
    gfx.burst(State.fx, State.fy, gfx.COLOR_ORANGE)
    log("burst fired (Fire: engine plays it out)")
  end
  if input.pressed(input.BTN2) or input.key_pressed(input.KEY_2) then
    gfx.shockwave(State.fx, State.fy, 34, gfx.COLOR_CYAN)
    gfx.slash(State.fx, State.fy, 16, math.pi, 2 * math.pi, gfx.COLOR_WHITE)
    log("shockwave + slash fired")
  end
  if input.pressed(input.BTN3) or input.key_pressed(input.KEY_3) then
    gfx.popup("+5", State.fx, State.fy, gfx.COLOR_GREEN)
    log("popup fired")
  end
  if input.pressed(input.BTN4) or input.key_pressed(input.KEY_4) then
    gfx.bolt(8, 130, 312, 130, gfx.COLOR_WHITE)
    log("bolt (Draw: lives one frame, flickers at 15Hz)")
  end

  -- Smoke: static-sheet rows probe alpha-1 pixels (exact slots); the
  -- Fire rows count the band's non-background activity before/after the
  -- spawn (blended fire pixels read back as nils or re-quantized slots,
  -- so the honest assertion is "the band came alive", not exact colors).
  if State.smoke then
    State.smoke_frame = State.smoke_frame + 1
    if State.smoke_frame == 8 then
      gfx.get_px(0, 0) -- prime the readback (first call returns nils)
    elseif State.smoke_frame == 9 then
      gfx.get_px(0, 0)
      State.band_before = band_activity()
      if State.band_before > 4 then
        error("USAGI_SHAPES_SMOKE: the fire band is not clean pre-fire ("
          .. State.band_before .. ")")
      end
    elseif State.smoke_frame == 10 then
      local _, _, _, slot = gfx.get_px(16, 12) -- rect_rot_fill @ rot 0
      if slot ~= gfx.COLOR_RED then
        error("USAGI_SHAPES_SMOKE: rect_rot_fill probe got " .. tostring(slot))
      end
      local _, _, _, star = gfx.get_px(160, 17) -- star_fill center
      if star ~= gfx.COLOR_GREEN then
        error("USAGI_SHAPES_SMOKE: star_fill probe got " .. tostring(star))
      end
      gfx.popup("+5", 40, 130, gfx.COLOR_GREEN)
      gfx.burst(280, 130, gfx.COLOR_ORANGE, 40)
      gfx.trail("dot", 160, 130, 8, gfx.COLOR_RED)
    elseif State.smoke_frame == 11 then
      gfx.trail("dot", 180, 130, 8, gfx.COLOR_RED)
    elseif State.smoke_frame == 12 then
      gfx.get_px(0, 0)
      State.band_after = band_activity()
      if State.band_after < State.band_before + 50 then
        error("USAGI_SHAPES_SMOKE: the fire band never came alive ("
          .. State.band_before .. " -> " .. State.band_after .. ")")
      end
      log("PASS: sheet slots + fire band " .. State.band_before .. " -> "
        .. State.band_after)
      log("smoke done")
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  draw_sheet()
  draw_effects()
  -- HUD (screen space)
  gfx.text("arrows: move  1: burst  2: wave+slash  3: popup  4: bolt", 4, 156, gfx.COLOR_WHITE)
  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 174 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
