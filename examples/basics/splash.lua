-- name = splash demo
-- splash = true

-- The boot splash (P2.12): an animated "MADE WITH USAGI ENGINE" gate plays
-- before the game's first frame. While it plays the game does not run - no
-- _update, no _draw, no tick seam, no pause menu - so everything this script
-- counts below starts AFTER the fade. Any input skips the splash gracefully.
-- `splash = false` in usagi.conf or frontmatter opts out entirely.

function _init()
  State = State or {}
  if not State.armed then
    State.armed = true
    -- NOTE: music started here would already be playing UNDER the splash
    -- (this runs at boot, before the fade). For an opening that lands after
    -- the branding, start the jingle from the first _update instead - see
    -- the guard there.
    State.frames = 0
    State.first_update_at = nil
    State.jingle = false
  end
end

function _update(dt)
  State.frames = State.frames + 1
  if State.first_update_at == nil then
    State.first_update_at = usagi.elapsed
    -- The clean audio pattern: the opening jingle starts when the game does.
    -- if sfx then sfx.play("boot") end
  end
  if State.frames == 3 then
    print("first _update at elapsed=" .. math.floor(State.first_update_at * 100) / 100
      .. "s (splash included); dt=" .. math.floor(dt * 1000) .. "ms")
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  -- A frame counter that visibly starts after the splash: the whole point.
  gfx.text("frames since gate: " .. State.frames, 4, 4, gfx.COLOR_WHITE)
  gfx.text("usagi.elapsed: " .. math.floor(usagi.elapsed * 10) / 10 .. "s", 4, 14,
    gfx.COLOR_WHITE)
  if State.frames > 0 and State.frames < 120 then
    local a = 1 - State.frames / 120
    gfx.rect_fill(0, 170, 320 * a, 10, gfx.COLOR_GREEN)
  end
end
