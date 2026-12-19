-- name = tween demo

-- The `tween` subsystem: value animation on the engine's frame loop.
-- Tickers run after `timer` and before `_update` with the same scaled dt,
-- so tweens follow slow-mo and freeze under hitstop like everything else.
--   1 / BTN1 -> move the box to a random x (single field, sine_out)
--   2 / BTN2 -> slide the panel in/out (two fields, one call)
--   3 / BTN3 -> ease-name gallery: three tweens, three eases
--   4 / BTN4 -> last-wins: start a slow tween, immediately overwrite x
--   Z (BTN5) -> effect.slow_mo(1.5, 0.3): watch in-flight tweens slow down
--
-- The on-screen log shows live counts (tween.count) and on_done fires.
-- Reload mid-run: in-flight tweens survive the save, and an ease edited
-- in runtime/util.lua applies on the next save (eases resolve by name).

function _init()
  State = State or {}
  State.log = State.log or {}
  State.box = State.box or { x = 40, y = 100 }
  State.panel = State.panel or { y = -30, alpha = 1, open = false }
  State.racers = State.racers or {
    { name = "sine_out", p = 0 },
    { name = "circ_in_out", p = 0 },
    { name = "expo_out", p = 0 },
  }
  State.overwrite = State.overwrite or nil
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 5 then table.remove(State.log) end
  print(text)
end

function _update(dt)
  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    local dest = 20 + math.random() * 280
    tween.stop_all(State.box)
    tween.to(State.box, "x", {
      to = dest,
      time = 0.8,
      ease = "sine_out",
      on_done = function() log("box landed at " .. math.floor(dest)) end,
    })
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.panel.open = not State.panel.open
    tween.stop_all(State.panel)
    if State.panel.open then
      tween.to(State.panel, { "y", "alpha" }, {
        to = { 40, 1 }, time = 0.3,
        on_done = function() log("panel in (2 fields, one call)") end,
      })
    else
      tween.to(State.panel, { "y", "alpha" }, {
        to = { -30, 0.2 }, time = 0.25,
        on_done = function() log("panel out") end,
      })
    end
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    -- Ease gallery: reset racers, one tween each.
    for _, r in ipairs(State.racers) do
      r.p = 0
      tween.to(r, "p", { to = 1, time = 1.2, ease = r.name })
    end
    log("gallery: " .. tween.count(State.racers[1]) .. " racer tween(s)")
  end
  if input.key_pressed(input.KEY_4) or input.pressed(input.BTN4) then
    -- Last-wins: the slow tween's x is stolen by the fast one; y keeps
    -- running on the slow tween. Both count while both are live.
    local slow = { x = 20, y = 20 }
    State.overwrite = slow
    tween.to(slow, { "x", "y" }, { to = { 300, 160 }, time = 3.0 })
    tween.to(slow, "x", { to = 300, time = 0.4, on_done = function()
      log("fast x landed; slow tween still owns y")
    end })
  end
  if input.pressed(input.BTN5) then
    effect.slow_mo(1.5, 0.3)
    log("slow_mo(1.5, 0.3)")
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("tween subsystem", 4, 4, gfx.COLOR_WHITE)
  gfx.text("live tweens: box=" .. tween.count(State.box)
    .. " panel=" .. tween.count(State.panel)
    .. " overwrite=" .. (State.overwrite and tween.count(State.overwrite) or 0),
    4, 14, gfx.COLOR_LIGHT_GRAY)
  gfx.text("1: move  2: panel  3: eases  4: last-wins  Z: slow-mo", 4, 24,
    gfx.COLOR_DARK_GRAY)

  -- The box.
  gfx.rect_fill(State.box.x, State.box.y, 12, 12, gfx.COLOR_GREEN)

  -- The panel.
  if State.panel.alpha > 0.01 then
    gfx.rect(0, State.panel.y, 320, 26, gfx.COLOR_DARK_BLUE, State.panel.alpha)
    gfx.text("sliding panel", 6, State.panel.y + 8, gfx.COLOR_WHITE, State.panel.alpha)
  end

  -- Ease gallery: three lanes, one ease each.
  for i, r in ipairs(State.racers) do
    local y = 140 + (i - 1) * 10
    gfx.text(r.name, 4, y - 2, gfx.COLOR_DARK_GRAY)
    gfx.rect_fill(70, y, 240 * r.p, 5, gfx.COLOR_ORANGE)
    gfx.rect(70, y, 240, 5, gfx.COLOR_DARK_GRAY)
  end

  -- Last-wins demo target.
  if State.overwrite then
    gfx.circ_fill(State.overwrite.x, State.overwrite.y, 5, gfx.COLOR_PINK)
  end

  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 180 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
