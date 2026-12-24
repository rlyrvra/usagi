-- name = render targets demo

-- gfx.target_* (P3.1): named offscreen render targets. Draw into them at
-- their own resolution, then blit them into the frame at any size. The
-- camera does NOT follow into a target (targets speak their own pixels);
-- POINT filter keeps pixel art crisp; `filter = "linear"` opts into
-- smooth sampling for post-style buffers.
--   BTN1 / 1 -> toggle the minimap (a 64x64 target, the world redrawn small)
--   BTN2 / 2 -> toggle the portal pair (two targets: the world shifted,
--               each drawn inside a clipped panel - clip + target compose)
--   BTN3 / 3 -> toggle the linear-filter stretch (a soft vs crisp A/B)
--   Z (BTN5) -> USAGI_TARGET_SMOKE=1 probe: draw a known pixel into the
--               target, blit, and verify via gfx.get_px
--
-- Smoke: USAGI_TARGET_SMOKE=1 runs frames, probes via gfx.get_px, exits
-- nonzero on failure.

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    gfx.target_new("minimap", 64, 64)
    gfx.target_new("portal", 96, 96)
    gfx.target_new("soft", 64, 64, { filter = "linear" })
    State.minimap = true
    State.portal = true
    State.soft = false
    State.smoke = (os.getenv("USAGI_TARGET_SMOKE") ~= nil)
    State.smoke_frame = 0
    State.player = { x = 200, y = 120 }
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

local function draw_world(world_x, world_y, scale_note)
  -- World furniture at world coords (the caller offsets for targets).
  for i = 0, 5 do
    gfx.rect_fill(world_x + i * 60, world_y, 1, 120, gfx.COLOR_DARK_BLUE)
  end
  gfx.rect_fill(world_x + 10, world_y + 10, 8, 8, gfx.COLOR_RED)
  gfx.rect_fill(world_x + 40, world_y + 60, 8, 8, gfx.COLOR_GREEN)
  if scale_note then
    gfx.text(scale_note, world_x + 4, world_y + 4, gfx.COLOR_WHITE)
  end
end

function _update(dt)
  State.player.x = 200 + math.sin(usagi.elapsed) * 80
  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    State.minimap = not State.minimap
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.portal = not State.portal
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    State.soft = not State.soft
  end

  -- Smoke self-run: paint a known pixel into the target, blit it, verify.
  if State.smoke then
    State.smoke_frame = State.smoke_frame + 1
    if State.smoke_frame == 12 then
      -- The minimap target's (30, 30) was drawn RED this frame; the blit
      -- places the 64x64 target at screen (250, 20), so the pixel shows
      -- at (250 + 30, 20 + 30) = (280, 50). get_px reads frame N-1.
      gfx.target_draw("minimap", 250, 20)
    elseif State.smoke_frame == 14 then
      local _, _, _, on_screen = gfx.get_px(280, 50)
      if on_screen == gfx.COLOR_RED then
        log("PASS: target content blitted at the offset")
      else
        log("FAIL: got palette " .. tostring(on_screen))
        error("USAGI_TARGET_SMOKE: target draw did not land")
      end
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)

  -- target_new is DEFERRED (applied next frame), so the first _draw must
  -- gate on readiness or target_begin errors ("no target 'minimap'").
  if not gfx.target_exists("minimap") then
    gfx.text("targets warming up (next frame)...", 4, 4, gfx.COLOR_WHITE)
    return
  end

  -- The minimap target: the world redrawn at 64x64, with the player dot.
  gfx.target_begin("minimap")
  gfx.clear(gfx.COLOR_BLACK)
  draw_world(0, 0)
  gfx.circ_fill(16 + (State.player.x / 320) * 32, 16 + (State.player.y / 180) * 32, 2, gfx.COLOR_YELLOW)
  gfx.target_end()

  -- The portal target: the world shifted, drawn at 96x96.
  gfx.target_begin("portal")
  gfx.clear(gfx.COLOR_DARK_PURPLE)
  draw_world(-20, -10, "portal view")
  gfx.target_end()

  -- The main RT: the world full-size.
  draw_world(0, 30)
  gfx.circ(State.player.x, State.player.y + 30, 8, gfx.COLOR_YELLOW)
  gfx.text("main world - targets are separate buffers", 4, 4, gfx.COLOR_WHITE)

  if State.minimap then
    gfx.rect(248, 18, 68, 68, gfx.COLOR_WHITE)
    gfx.target_draw("minimap", 250, 20)
    gfx.text("mini", 250, 88, gfx.COLOR_WHITE)
  end
  if State.portal then
    -- Clip + target compose: the panel scissors the blit.
    gfx.clip_begin(10, 110, 100, 60)
    gfx.target_draw("portal", 12, 112)
    gfx.clip_end()
    gfx.rect(9, 109, 102, 62, gfx.COLOR_WHITE)
    gfx.text("portal", 12, 172, gfx.COLOR_WHITE)
  end
  if State.soft then
    -- The linear-filtered twin, stretched 3x: soft edges vs the crisp one.
    gfx.target_draw("soft", 120, 110)
  end

  gfx.text("1: minimap  2: portals  3: linear A/B  Z: smoke", 4, 160, gfx.COLOR_WHITE)
  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 150 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
