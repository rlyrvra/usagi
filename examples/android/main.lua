-- testgame: minimal boot animation for device verification.
--
-- Uses the engine's namespaced Lua API (gfx.*) — there are no PICO-8-style
-- globals like cls()/rectfill() in Usagi; everything lives under gfx/input/
-- sfx/music/usagi. Colors are palette indexes exposed as gfx.COLOR_*.
-- The game's fixed virtual resolution comes from usagi.conf (320x180).
local t = 0

function _init()
  t = 0
  print("testgame booted")
end

function _update(dt)
  t = t + dt
end

function _draw(dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)

  -- Bouncing square: proves the game loop, RNG-free math, and the batched
  -- filled-rect blit. Entries are {x, y, w, h, color_index[, alpha]}.
  local x = (math.sin(t * 2) * 0.5 + 0.5) * (320 - 16)
  local y = (math.cos(t * 3) * 0.5 + 0.5) * (180 - 16)
  gfx.rects_fill({ { x, y, 16, 16, gfx.COLOR_YELLOW } })

  -- Outline ring: proves the stroked-rect path (draw_rectangle_lines_ex).
  gfx.rects({ { x - 4, y - 4, 24, 24, gfx.COLOR_WHITE } })

  -- Text: proves the bundled font path. gfx.text(str, x, y, color_index).
  gfx.text("android boot ok", 8, 8, gfx.COLOR_WHITE)
  gfx.text("letterbox fit is by design", 8, 164, gfx.COLOR_LIGHT_GRAY)
end
