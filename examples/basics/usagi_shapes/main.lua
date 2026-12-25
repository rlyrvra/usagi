-- name = usagi_shapes demo

-- The usagi_shapes demo (docs/0112-usagi-shapes.md): one call, one
-- complete result. TAB (or BTN5) cycles the pages:
--   1 "wave 1"  - the fills sheet + the three effect kinds (the smoke
--                 target: USAGI_SHAPES_SMOKE=1)
--   2 "wave 2"  - the remaining 2D effects: the clock ambients (beam, aura,
--                 fire, smoke, water), the screen weather (rain, snow,
--                 starfield), poly_grad, and the image fx (img_outline,
--                 img_quad, dissolve, shatter, explosion)
--   3 "faux 3d" - iso_box / iso_pyramid / cylinder / cone, each shaded
--                 from one palette color
--   4 "g3d"     - the true 3D surface against the default camera (the
--                 smoke target: USAGI_SHAPES3D_SMOKE=1)
--
-- Page 1 controls:
--   Arrows    -> move the follower dot (its trail follows the calls)
--   BTN1 / 1  -> burst at the follower
--   BTN2 / 2  -> shockwave + slash at the follower
--   BTN3 / 3  -> popup at the follower
--   BTN4 / 4  -> arm a bolt across the sheet area (Draw kind: the draw
--                pass renders it for half a second while armed)
--   Z         -> USAGI_SHAPES_SMOKE=1 probe (get_px rows, exits nonzero
--                on failure)

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.fx, State.fy = 240, 90 -- follower (the trail/burst anchor)
    State.smoke = (os.getenv("USAGI_SHAPES_SMOKE") ~= nil)
    State.smoke3d = (os.getenv("USAGI_SHAPES3D_SMOKE") ~= nil)
    State.smoke_frame = 0
    State.bolt_until = 0 -- armed bolt: the Draw pass renders it while T < bolt_until
    -- The 3D smoke jumps straight to the g3d page and frames a wider view.
    State.page = State.smoke3d and 4 or 1
    if State.smoke3d then
      g3d.camera(0, 8, 13, 0, 0.5, 0, 50)
    end
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

local T = usagi.elapsed or 0

-- The static sheet (page 1): every wave-1 fill called once per frame,
-- positioned so the smoke probes can hit stable pixels.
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

-- Page 1 effects: one of each kind.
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
  -- The smoke skips the live bolt (the smoke drives its own two-point
  -- trail above): the branch jitter is clock-seeded and can dip into the
  -- fire band, which would make the pre-fire clean check flaky.
  if not State.smoke then
    gfx.bolt(200, 96, 312, 96, gfx.COLOR_WHITE)
  end

  -- Follow: the trail behind the follower dot (called every frame). The
  -- smoke drives its own two-point trail, so the live one parks.
  if not State.smoke then
    gfx.trail("dot", State.fx, State.fy, 8, gfx.COLOR_RED)
  end
  gfx.circ_fill(State.fx, State.fy, 3, gfx.COLOR_WHITE)
end

-- Page 2: the wave-2 2D effects, one of each family.
local function draw_wave2()
  -- Full-screen weather behind the sheet: layered stars, then a drizzle.
  gfx.starfield(14)
  gfx.rain(50)

  -- Clock ambients (world space).
  gfx.beam(150, 34, 306, 34, 5, gfx.COLOR_RED)
  gfx.aura(226, 78, 22, gfx.COLOR_YELLOW)
  gfx.fire(8, 56, 30, 34)
  gfx.smoke(46, 92, 26)
  gfx.water(84, 96, 64, 26, gfx.COLOR_BLUE)

  -- poly_grad: a diagonal gradient inside a diamond.
  gfx.poly_grad({ 40, 108, 76, 126, 40, 144, 4, 126 }, gfx.COLOR_RED,
    gfx.COLOR_BLUE, math.rad(30))

  -- The image fx (guarded on the asset, the demo ships sprites/demo.png).
  if gfx.has_img("demo") then
    gfx.img_outline("demo", 92, 112, gfx.COLOR_YELLOW)
    gfx.img_quad("demo", 130, 112, 152, 108, 152, 134, 130, 138) -- bent card
    gfx.img("demo", 166, 112)
    gfx.dissolve("demo", 198, 112, (T * 0.4) % 1)
  end

  -- Fire-driven rows (the spawns ride _update's timers below).
  gfx.text("wave 2", 4, 170, gfx.COLOR_WHITE)
end

-- Page 3: the faux 3D wave, each solid shaded from ONE palette color.
local function draw_faux3d()
  gfx.iso_box(64, 104, 44, 44, 34, gfx.COLOR_RED)
  gfx.text("iso_box", 44, 116, gfx.COLOR_WHITE)

  gfx.iso_pyramid(160, 104, 44, 44, 40, gfx.COLOR_YELLOW)
  gfx.text("iso_pyramid", 130, 116, gfx.COLOR_WHITE)

  gfx.cylinder(240, 108, 22, 9, 40, gfx.COLOR_BLUE)
  gfx.text("cylinder", 216, 116, gfx.COLOR_WHITE)

  gfx.cone(296, 108, 20, 8, 42, gfx.COLOR_GREEN)
  gfx.text("cone", 282, 116, gfx.COLOR_WHITE)

  gfx.text("faux 3d: one color, the engine picks the face shades", 4, 170,
    gfx.COLOR_WHITE)
end

-- Page 4: the g3d surface, drawn INTO the game RT through the default
-- camera (depth-tested on desktop, web and Android alike).
local function draw_g3d()
  -- The ground: a dark-green base slab below, the checker grid over it,
  -- then the scrolled textured floor tiles on top (each layer a step
  -- apart so depth, not draw order, settles the surface).
  g3d.plane(0, -0.06, 0, 24, 24, gfx.COLOR_DARK_GREEN)
  g3d.grid(24, 1)
  if gfx.has_img("tiles") then
    g3d.floor("tiles", T * 0.08, 0)
  end

  -- The base solids, spread across the ground.
  g3d.cube(0, 0.6, 0, 1.2, gfx.COLOR_RED)
  g3d.sphere(2.4, 0.7, 0, 0.7, gfx.COLOR_BLUE)
  g3d.cylinder(0, 0.5, -2.6, 0.5, 0.5, 1.0, gfx.COLOR_GREEN)
  g3d.torus(0, 1.0, 2.6, 0.8, 0.22, gfx.COLOR_YELLOW)
  g3d.pyramid(-3.6, 0.7, 3.0, 1.4, 1.3, gfx.COLOR_INDIGO)
  g3d.cone(3.6, 0.5, 3.0, 0.55, 1.0, gfx.COLOR_PINK)
  g3d.capsule(0, 1.0, 4.6, 0.35, 0.9, gfx.COLOR_ORANGE)

  -- The builders: a pentagon extruded into a prism, a vase lathe, a
  -- snake tube, a small heightfield.
  g3d.extrude({ 0, 0.6, 0.57, 0.19, 0.35, -0.5, -0.35, -0.5, -0.57, 0.19 },
    -2.6, 0.0, -3.4, 0.55, gfx.COLOR_WHITE)
  g3d.lathe({ 0.5, 0, 0.55, 0.15, 0.3, 0.5, 0.34, 0.85, 0.62, 1.0, 0.58, 1.15 },
    2.6, 0.0, -3.4, gfx.COLOR_PEACH)
  g3d.tube({ -1.2, 0.35, 5.6, 0, 0.6, 6.2, 1.2, 0.5, 6.8, 1.8, 1.0, 7.4 },
    0.16, gfx.COLOR_DARK_PURPLE)
  g3d.terrain({ 0, 0.2, 0.6, 0.2, 0, 0.3, 1, 0.4, 0.2, 0.6, 0.3, 0.1 },
    4, 0.9, gfx.COLOR_BROWN)

  -- Image-backed: the textured planet and the camera-facing billboard.
  if gfx.has_img("globe") then
    g3d.planet("globe", 5.6, 2.4, -1.6, 0.9)
  end
  if gfx.has_img("demo") then
    g3d.billboard("demo", -5.6, 1.3, -1.2, 1.5)
  end

  -- The depth probe pair: a blue wall BEHIND the red cube (drawn first,
  -- the depth test keeps the cube on top).
  g3d.box(0, 0.6, -8, 3, 3, 0.2, gfx.COLOR_BLUE)

  gfx.text("g3d: depth-tested into the game RT, no platform gates", 4, 170,
    gfx.COLOR_WHITE)
end

local PAGE_DRAWERS = { draw_sheet, draw_wave2, draw_faux3d, draw_g3d }
local PAGE_NAMES = { "wave 1", "wave 2", "faux 3d", "g3d" }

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

-- The 3D smoke: two exact probes (the red cube's center, the black sky
-- corner) plus a render-activity count across the scene band.
local function scene_activity()
  local n = 0
  for yy = 60, 140 do
    for xx = 40, 280 do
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

  -- Page cycling (skipped in smoke so the probes hit a fixed page).
  if not (State.smoke or State.smoke3d) then
    if input.key_pressed(input.KEY_TAB) or input.pressed(input.BTN5) then
      State.page = (State.page or 1) % 4 + 1
      State.log = {}
    end
  end

  if (State.page or 1) == 1 then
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
      gfx.shockwave(State.fx, State.fy, 34, gfx.COLOR_BLUE)
      gfx.slash(State.fx, State.fy, 16, math.pi, 2 * math.pi, gfx.COLOR_WHITE)
      log("shockwave + slash fired")
    end
    if input.pressed(input.BTN3) or input.key_pressed(input.KEY_3) then
      gfx.popup("+5", State.fx, State.fy, gfx.COLOR_GREEN)
      log("popup fired")
    end
    if input.pressed(input.BTN4) or input.key_pressed(input.KEY_4) then
      -- bolt is a Draw kind, so it cannot be called here: arm it and let
      -- _draw render it every frame until the half-second window ends.
      State.bolt_until = T + 0.5
      log("bolt armed (Draw: lives one frame, flickers at 15Hz)")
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
  elseif State.page == 2 then
    -- The wave-2 page's Fire timers: explosion on a clock, shatter after.
    State.explode_at = State.explode_at or 0.8
    if T >= State.explode_at then
      gfx.explosion(160, 132, 26)
      State.explode_at = T + 1.3
    end
    if gfx.has_img("demo") then
      State.shatter_at = State.shatter_at or 2.0
      if T >= State.shatter_at then
        gfx.shatter("demo", 292, 112)
        State.shatter_at = T + 2.6
      end
    end
  elseif State.smoke3d then
    -- The 3D smoke probes (page 4): the mirror is frame-lagged, so the
    -- prime lands two frames before the reads.
    State.smoke_frame = State.smoke_frame + 1
    if State.smoke_frame == 8 then
      gfx.get_px(0, 0) -- prime
    elseif State.smoke_frame == 10 then
      gfx.get_px(0, 0)
      local _, _, _, center = gfx.get_px(160, 90) -- the red cube
      if center ~= gfx.COLOR_RED then
        error("USAGI_SHAPES3D_SMOKE: cube center probe got " .. tostring(center))
      end
      local _, _, _, sky = gfx.get_px(20, 20) -- empty sky corner
      if sky ~= gfx.COLOR_BLACK then
        error("USAGI_SHAPES3D_SMOKE: sky probe got " .. tostring(sky))
      end
      State.scene_before = scene_activity()
      if State.scene_before < 400 then
        error("USAGI_SHAPES3D_SMOKE: the scene never rendered ("
          .. State.scene_before .. ")")
      end
      log("PASS: cube center + sky + scene " .. State.scene_before)
      log("smoke3d done")
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  local page = State.page or 1
  PAGE_DRAWERS[page]()
  if page == 1 then
    -- The armed bolt: Draw kind, so the call lives here, every frame it
    -- is on (flicker re-rolls at 15Hz from the engine clock).
    if T < (State.bolt_until or 0) then
      gfx.bolt(8, 130, 312, 130, gfx.COLOR_WHITE)
    end
  end
  -- HUD (screen space). Page 1 keeps its original probe-clean layout: the
  -- page indicator would sit over the rect_rot_fill probe row, so it only
  -- shows on the other pages.
  if page > 1 then
    gfx.text("[tab] page " .. page .. "/4: " .. (PAGE_NAMES[page] or "?"), 4, 4,
      gfx.COLOR_WHITE)
  end
  if page == 1 then
    gfx.text("arrows: move  1: burst  2: wave+slash  3: popup  4: bolt", 4, 156, gfx.COLOR_WHITE)
  end
  for i, line in ipairs(State.log or {}) do
    gfx.text(line, 4, 174 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
