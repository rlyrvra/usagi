-- name = path shapes

-- The 3.0 path-shape primitives, one per family, plus the batched plurals:
-- tri_ex (the missing triangle stroke), elli (ellipse outline/fill/thick
-- stroke), polyline + poly (open/closed, thin and stroked, fills), ngon
-- (regular polygons), arc + pie (sweeps; a1 <= a0 draws nothing), rrect
-- (rounded rects; the stroke stays INSIDE the bounds), capsule, and the
-- quadratic / cubic beziers. Every draw is one mesh, so alpha < 1 never
-- blends a shape over itself - the translucent row proves it.
--   Arrows    -> orbit the "attractor" capsule + arrow marker
--   BTN1 / 1  -> toggle the translucent overlay row (the seam check)
--   BTN2 / 2  -> cycle the ngon side count (3, 5, 8, 16)
--   Z (BTN5)  -> USAGI_PATHS_SMOKE=1 probe: draw every family once and
--               verify landed pixels via gfx.get_px
--
-- Smoke: USAGI_PATHS_SMOKE=1 runs frames, probes via gfx.get_px, exits
-- nonzero on failure.

State = State or {}

function _init()
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.side_idx = 1
    State.ghost = false
    State.smoke = (os.getenv("USAGI_PATHS_SMOKE") ~= nil)
    State.smoke_frame = 0
    State.sides = { 3, 5, 8, 16 }
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 3 then table.remove(State.log) end
  print(text)
end

function _update(dt)
  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    State.ghost = not State.ghost
    log("overlay row " .. (State.ghost and "on" or "off"))
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.side_idx = State.side_idx % #State.sides + 1
  end

  if State.smoke then
    State.smoke_frame = State.smoke_frame + 1
    if State.smoke_frame == 10 then
      -- Prime the TTL readback: the FIRST get_px of a session returns
      -- nils (the snapshot only exists from the next frame on).
      gfx.get_px(0, 0)
    elseif State.smoke_frame == 12 then
      -- The probe shapes draw THIS frame (draw calls belong in _draw;
      -- gfx.* outside it is the phase-guard error), pixels read next.
      State.smoke_draw = true
    elseif State.smoke_frame == 14 then
      State.smoke_draw = nil
      local ok = true
      local function probe(x, y, want)
        local _, _, _, slot = gfx.get_px(x, y)
        if slot ~= want then
          log("FAIL: (" .. x .. "," .. y .. ") got "
            .. tostring(slot) .. " want " .. tostring(want))
          ok = false
        end
      end
      probe(25, 12, gfx.COLOR_GREEN)   -- poly_fill interior
      probe(70, 24, gfx.COLOR_RED)     -- pie_fill wedge
      probe(101, 28, gfx.COLOR_INDIGO)   -- arc_ex ring segment (mid-sweep)
      probe(160, 20, gfx.COLOR_DARK_PURPLE) -- rrect_fill
      probe(210, 20, gfx.COLOR_ORANGE) -- capsule_fill
      probe(262, 20, gfx.COLOR_BLUE)   -- elli_fill
      probe(300, 12, gfx.COLOR_PINK)   -- ngon_fill vertex region
      probe(64, 45, gfx.COLOR_YELLOW)  -- polyline_ex stroke (on segment)
      probe(160, 40, gfx.COLOR_DARK_GREEN) -- bez2_ex stroke
      probe(26, 84, gfx.COLOR_WHITE)   -- tri_ex stroke edge
      if ok then
        log("PASS: every path family landed")
      else
        error("USAGI_PATHS_SMOKE: probe mismatch")
      end
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)

  -- Polygon: concave fill (ear-clipped, one mesh) + thin outline.
  gfx.poly_fill({ 20, 130, 60, 130, 52, 150, 80, 150, 60, 168, 20, 168, 40, 150 },
    gfx.COLOR_DARK_BLUE)
  gfx.poly({ 20, 130, 60, 130, 52, 150, 80, 150, 60, 168, 20, 168, 40, 150 },
    gfx.COLOR_WHITE)

  -- Stroked concave poly: miter joins, beveled where sharp.
  gfx.poly_ex({ 100, 130, 130, 148, 112, 148, 140, 168 }, 3, gfx.COLOR_GREEN)

  -- ngon at the current side count, thin outline + fill twin.
  local sides = State.sides[State.side_idx]
  gfx.ngon(170, 150, 18, sides, 0, gfx.COLOR_YELLOW)
  gfx.ngon_fill(214, 150, 18, sides, 0, gfx.COLOR_DARK_PURPLE)

  -- Arc vs pie: the same sweep, outline-only vs sector.
  gfx.arc(258, 150, 18, 0, math.pi * 1.5, gfx.COLOR_INDIGO)
  gfx.pie(296, 150, 18, math.pi * 0.25, math.pi * 1.25, gfx.COLOR_RED)

  -- Rounded rects: fill + the inward stroke (band inside the bounds).
  gfx.rrect_fill(8, 8, 46, 26, 9, gfx.COLOR_DARK_PURPLE)
  gfx.rrect(8, 8, 46, 26, 9, gfx.COLOR_WHITE)
  gfx.rrect_ex(62, 8, 46, 26, 9, 4, gfx.COLOR_GREEN)
  gfx.rrect(62, 8, 46, 26, 9, gfx.COLOR_WHITE)

  -- Capsules: fill + outline + the degenerate segment (a circle).
  gfx.capsule_fill(120, 12, 156, 22, 8, gfx.COLOR_ORANGE)
  gfx.capsule(120, 12, 156, 22, 8, gfx.COLOR_WHITE)
  gfx.capsule_fill(182, 16, 182, 16, 11, gfx.COLOR_BLUE)

  -- Ellipses: outline, fill, thick stroke.
  gfx.elli(226, 16, 20, 11, gfx.COLOR_LIGHT_GRAY)
  gfx.elli_fill(268, 16, 20, 11, gfx.COLOR_BLUE)
  gfx.elli_ex(300, 16, 14, 11, 3, gfx.COLOR_PINK)

  -- Beziers: thin cubic + stroked quadratic.
  gfx.bez3(12, 62, 40, 30, 70, 88, 96, 58, gfx.COLOR_BROWN)
  gfx.bez2_ex(104, 58, 132, 30, 160, 58, 3, gfx.COLOR_DARK_GREEN)

  -- Polyline: thin open path + the stroked twin.
  gfx.polyline({ 8, 96, 60, 78, 120, 96, 176, 78 }, gfx.COLOR_YELLOW)
  gfx.polylines_ex({
    { { 8, 106, 60, 88, 120, 106 }, 2, gfx.COLOR_ORANGE },
    { { 130, 106, 176, 88 }, 2, gfx.COLOR_PEACH },
  })

  -- tri_ex: the missing triangle stroke + batched.
  gfx.tri_ex(190, 96, 226, 96, 208, 118, 2, gfx.COLOR_WHITE)
  gfx.tris_ex({
    { 240, 96, 262, 96, 251, 114, 2, gfx.COLOR_RED },
    { 270, 96, 292, 96, 281, 114, 2, gfx.COLOR_INDIGO },
  })

  -- Batched ellipses + polys.
  gfx.ellis({
    { 8, 140, 8, 5, gfx.COLOR_BLUE },
    { 30, 140, 8, 5, gfx.COLOR_PEACH },
  })
  gfx.polys_fill({
    { { 240, 130, 270, 130, 255, 148 }, gfx.COLOR_PINK },
  })

  -- The translucent overlay row: same shapes at alpha 0.5. One mesh per
  -- shape means a 50% shape reads as 50% - no darker joints.
  if State.ghost then
    gfx.poly_ex({ 20, 130, 60, 130, 52, 150, 80, 150, 60, 168, 20, 168, 40, 150 },
      6, gfx.COLOR_YELLOW, 0.5)
    gfx.rrect_ex(62, 8, 46, 26, 9, 4, gfx.COLOR_RED, 0.5)
    gfx.capsule_fill(120, 12, 156, 22, 8, gfx.COLOR_GREEN, 0.5)
    gfx.elli_fill(268, 16, 20, 11, gfx.COLOR_WHITE, 0.5)
    gfx.ngon_fill(214, 150, 18, sides, 0, gfx.COLOR_INDIGO, 0.5)
  end

  local ghost_hint = State.ghost and "  ghost:on" or ""
  gfx.text("paths: poly ngon arc pie rrect capsule elli bez tri"
    .. "  sides:" .. sides .. ghost_hint, 4, 174, gfx.COLOR_WHITE)
  for i, line in ipairs(State.log) do
    gfx.text(line, 90, 174 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end

  -- The smoke probe row LAST (one shape per family at known coords), so
  -- the decorative canvas never paints over a probe pixel.
  if State.smoke and State.smoke_draw then
    gfx.poly_fill({ 10, 10, 40, 10, 25, 30 }, gfx.COLOR_GREEN)
    gfx.pie_fill(70, 20, 14, 0, math.pi / 2, gfx.COLOR_RED)
    gfx.arc_ex(110, 20, 12, math.pi / 2, math.pi, 4, gfx.COLOR_INDIGO)
    gfx.rrect_fill(140, 8, 40, 24, 8, gfx.COLOR_DARK_PURPLE)
    gfx.capsule_fill(196, 20, 224, 20, 7, gfx.COLOR_ORANGE)
    gfx.elli_fill(262, 20, 18, 10, gfx.COLOR_BLUE)
    gfx.ngon_fill(300, 20, 12, 5, 0, gfx.COLOR_PINK)
    gfx.polyline_ex({ 8, 60, 60, 44, 120, 60 }, 3, gfx.COLOR_YELLOW)
    gfx.bez2_ex(130, 52, 160, 30, 190, 52, 3, gfx.COLOR_DARK_GREEN)
    gfx.bez3(200, 52, 230, 26, 260, 72, 290, 50, gfx.COLOR_BROWN)
    gfx.tri_ex(8, 84, 44, 84, 26, 108, 2, gfx.COLOR_WHITE)
  end
end
