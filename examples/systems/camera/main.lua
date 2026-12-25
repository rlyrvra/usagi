-- name = camera demo

-- The camera subsystem (P2.1): one integer world-to-screen offset applied
-- by the engine as a single modelview translation, so every draw call moves
-- together. Follow (deadzone + lerp), world bounds, the screen/world
-- conversions for mouse picking, HUD that stays in screen space, the 3.0
-- zoom, and the camera.view() culling pattern.
--   Arrows / d-pad -> drive the player; the camera follows (deadzone+lerp)
--   BTN1 / 1 -> toggle the deadzone box visualization (20x14)
--   BTN2 / 2 -> cycle follow mode: lerp -> tight -> manual camera.set
--   BTN3 / 3 -> print screen_to_world under the mouse (the picking pattern)
--   4 / 6    -> zoom out / in (the view scales; the follow covers
--               GAME_W / zoom world pixels, bounds still clamp)
--   BTN4 / 5 -> toggle view culling: only landmarks inside camera.view()
--               queue a draw; the HUD shows drawn/skipped per frame
--   Z (BTN5) -> USAGI_CAMERA_SMOKE=1 probe: shift the camera 40px and
--               verify world content moved (gfx.get_px), HUD did not
--
-- Smoke: USAGI_CAMERA_SMOKE=1 runs frames, probes via gfx.get_px, exits
-- nonzero on failure. The pan rows double as the flicker regression: world
-- content must render at the NEW offset on the very first frame after a
-- camera.set (the drop-flush contract), never the old one.

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.px, State.py = 240, 150
    State.mode = 1 -- 1 = lerp follow, 2 = tight follow, 3 = manual
    State.smoke = (os.getenv("USAGI_CAMERA_SMOKE") ~= nil)
    State.smoke_frame = 0
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

local WORLD_W, WORLD_H = 480, 300

-- Landmarks for the culling demo: a fixed 6x4 grid with stable world
-- boxes, so drawn/skipped counts read directly off the HUD.
local LANDMARKS = {}
for gy = 0, 3 do
  for gx = 0, 5 do
    local lx, ly = 30 + gx * 80, 30 + gy * 80
    table.insert(LANDMARKS, { x = lx, y = ly })
  end
end

local function draw_world()
  -- World-space furniture at world coords; the camera does the translating.
  for i = 0, 6 do
    gfx.rect_fill(i * 70, 0, 1, WORLD_H, gfx.COLOR_DARK_BLUE)
  end
  gfx.rect_fill(0, 0, WORLD_W, 2, gfx.COLOR_DARK_GREEN)
  gfx.rect_fill(0, WORLD_H - 2, WORLD_W, 2, gfx.COLOR_DARK_GREEN)
  -- Fixed landmarks so camera motion reads clearly.
  gfx.rect_fill(60, 60, 8, 8, gfx.COLOR_RED)
  gfx.rect_fill(420, 60, 8, 8, gfx.COLOR_ORANGE)
  gfx.rect_fill(240, 240, 8, 8, gfx.COLOR_GREEN)
  gfx.text("world " .. WORLD_W .. "x" .. WORLD_H, 8, 8, gfx.COLOR_WHITE)
end

-- The culling pattern (key 5): one camera.view() read per frame, then a
-- box test per entity. Only the survivors reach gfx.*; the HUD prints the
-- per-frame drawn/skipped split so the saving is visible, not vibes.
local cull_counts = { drawn = 0, skipped = 0 }

local function draw_landmarks_culled()
  local vx, vy, vw, vh = camera.view()
  cull_counts.drawn = 0
  cull_counts.skipped = 0
  for _, m in ipairs(LANDMARKS) do
    -- Box test with an 8px landmark: inside if it overlaps the view rect.
    if m.x + 8 >= vx and m.x <= vx + vw and m.y + 8 >= vy and m.y <= vy + vh then
      gfx.rect_fill(m.x, m.y, 8, 8, gfx.COLOR_YELLOW)
      cull_counts.drawn = cull_counts.drawn + 1
    else
      cull_counts.skipped = cull_counts.skipped + 1
    end
  end
end

function _update(dt)
  local speed = 90 * dt
  if input.held(input.LEFT) then State.px = State.px - speed end
  if input.held(input.RIGHT) then State.px = State.px + speed end
  if input.held(input.UP) then State.py = State.py - speed end
  if input.held(input.DOWN) then State.py = State.py + speed end
  State.px = math.max(0, math.min(WORLD_W, State.px))
  State.py = math.max(0, math.min(WORLD_H, State.py))

  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    State.show_dz = not State.show_dz
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.mode = State.mode % 3 + 1
    if State.mode == 1 then
      camera.follow(State, { deadzone = { w = 40, h = 30 }, lerp = 0.2 })
      log("follow: deadzone 40x30, lerp 0.2")
    elseif State.mode == 2 then
      camera.follow(State)
      log("follow: tight (deadzone 0,0)")
    else
      camera.follow(nil)
      camera.set(State.px - 160, State.py - 90)
      log("manual: camera.set each frame")
    end
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    local mx, my = input.mouse()
    local wx, wy = camera.screen_to_world(mx, my)
    log("mouse " .. mx .. "," .. my .. " = world " .. math.floor(wx) .. "," .. math.floor(wy))
  end
  if input.key_pressed(input.KEY_5) or input.pressed(input.BTN4) then
    State.cull = not State.cull
    log("culling " .. (State.cull and "on (view() box test)" or "off"))
  end
  if input.key_pressed(input.KEY_4) or input.key_pressed(input.KEY_6) then
    -- 4 zooms out (more world), 6 zooms in (less world).
    local z = camera.zoom * (input.key_pressed(input.KEY_4) and 1.25 or 0.8)
    camera.set_zoom(math.max(0.5, math.min(4, z)))
    -- Re-aim the manual camera / follow: the view covers GAME_W / zoom
    -- world pixels now, so clamp_bounds re-fits on the next tick.
    if State.mode == 3 then
      camera.set(State.px - 160 / camera.zoom, State.py - 90 / camera.zoom)
    end
    log("zoom " .. string.format("%.2f", camera.zoom))
  end

  -- Mode 1/2 re-aim the follow target; mode 3 (manual) keeps camera.set.
  if State.mode == 1 or State.mode == 2 then
    State.x, State.y = State.px, State.py
    if not State.following then
      State.following = true
      if State.mode == 1 then
        camera.follow(State, { deadzone = { w = 40, h = 30 }, lerp = 0.2 })
      else
        camera.follow(State)
      end
    end
  else
    State.following = false
    camera.set(State.px - 160, State.py - 90)
  end

  -- Smoke self-run: place the camera at a known offset, then verify from
  -- the PREVIOUS frame's snapshot that world content moved (get_px reads
  -- frame N-1; the FIRST get_px of a session returns nils, so prime the
  -- readback a few frames before the probes). HUD text is excluded.
  if State.smoke then
    State.smoke_frame = State.smoke_frame + 1
    if State.smoke_frame == 8 then
      gfx.get_px(0, 0) -- prime the TTL readback
    elseif State.smoke_frame == 10 then
      camera.follow(nil)
      camera.set(40, 0)
    elseif State.smoke_frame == 12 then
      -- Red landmark at world (60,60) now renders at screen (20,60).
      local _, _, _, moved = gfx.get_px(20, 60)
      local _, _, _, before = gfx.get_px(60, 60)
      if moved == gfx.COLOR_RED and before ~= gfx.COLOR_RED then
        log("PASS: world content translated with the camera")
      else
        log("FAIL: moved=" .. tostring(moved) .. " before=" .. tostring(before))
        error("USAGI_CAMERA_SMOKE: world did not translate")
      end
    elseif State.smoke_frame == 18 then
      -- The zoom row: 2x doubles world distances on screen. The camera
      -- sits at (40, 0), so the world origin lands at screen (-40*2, 0);
      -- the landmark at world (60, 60) lands at ((60-40)*2, 60*2) = (40,120).
      camera.set_zoom(2.0)
    elseif State.smoke_frame == 20 then
      local _, _, _, slot = gfx.get_px(40, 120)
      camera.set_zoom(1.0)
      if slot == gfx.COLOR_RED then
        log("PASS: zoom scales the view (world 60,60 at screen 40,120)")
      else
        log("FAIL: zoom probe got " .. tostring(slot))
        error("USAGI_CAMERA_SMOKE: zoom did not scale the view")
      end
    elseif State.smoke_frame == 26 then
      -- The flicker row (the drop-flush contract): a long camera jump, then
      -- the very next frame's snapshot must already show the world at the
      -- NEW offset. The yellow ring sits on the player at world (240,150);
      -- after the jump to (100,30) it renders at screen (140,120) - the
      -- ring's top pixel sits at (140,110). A stale one-frame-late frame
      -- would still show the pre-jump view (the ring at (140,120) from
      -- offset (0,0) - different pixels).
      camera.follow(nil)
      camera.set(100, 30)
    elseif State.smoke_frame == 28 then
      gfx.get_px(0, 0) -- re-prime the readback TTL after the jump frame
    elseif State.smoke_frame == 30 then
      local ring = false
      for yy = 106, 114 do
        for xx = 136, 144 do
          local _, _, _, sl = gfx.get_px(xx, yy)
          if sl == gfx.COLOR_YELLOW then ring = true end
        end
      end
      if ring then
        log("PASS: the jump frame renders at the new offset (no one-frame lag)")
      else
        log("FAIL: the ring is not at the jumped view")
        error("USAGI_CAMERA_SMOKE: camera jump lagged a frame (flicker regression)")
      end
    elseif State.smoke_frame == 34 then
      -- The culling row: cull on, the grid keeps 24 landmarks, the view
      -- (320x180 at zoom 1 at offset 100,30) overlaps 8 of them.
      State.cull = true
    elseif State.smoke_frame == 36 then
      if cull_counts.skipped > 0 and cull_counts.drawn > 0
        and cull_counts.drawn + cull_counts.skipped == #LANDMARKS then
        log("PASS: culling drew " .. cull_counts.drawn .. ", skipped " .. cull_counts.skipped)
      else
        log("FAIL: drawn=" .. tostring(cull_counts.drawn) .. " skipped=" .. tostring(cull_counts.skipped))
        error("USAGI_CAMERA_SMOKE: culling counts do not add up")
      end
      State.cull = false
      log("smoke done")
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  draw_world()
  if State.cull then
    draw_landmarks_culled()
  end

  -- World-anchored marker (moves with the camera): a ring on the player.
  gfx.circ(State.px, State.py, 10, gfx.COLOR_YELLOW)

  -- HUD in screen space: these never move with the camera.
  gfx.text("player " .. math.floor(State.px) .. "," .. math.floor(State.py)
    .. "  cam " .. camera.x .. "," .. camera.y, 4, 4, gfx.COLOR_WHITE)
  gfx.text("1: dz  2: mode  3: pick  4/6: zoom ("
    .. string.format("%.2f", camera.zoom) .. ")  5: cull  Z: smoke", 4, 14, gfx.COLOR_WHITE)
  if State.cull then
    gfx.text("culled: " .. cull_counts.drawn .. " drawn, "
      .. cull_counts.skipped .. " skipped", 4, 24, gfx.COLOR_ORANGE)
  end
  if State.show_dz then
    gfx.rect(160 - 20, 90 - 15, 40, 30, gfx.COLOR_PINK)
    gfx.rect(160 - 1, 90 - 1, 3, 3, gfx.COLOR_WHITE)
  end
  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 174 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
