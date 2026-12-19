-- name = preload demo

-- The `preload` subsystem: spread data/ reads across frames so a loading
-- screen never hitches. Files load synchronously through the VFS; the
-- spread is what keeps each frame cheap while a bar draws.
--   BTN1 / 1 -> restart the load (8 paths, 1 per frame; watch the bar)
--   BTN2 / 2 -> budget of 4 paths per frame (fast, chunkier)
--   BTN3 / 3 -> show what a captured read error looks like (a missing
--               file is stored in loader.errors, never thrown)
--
-- Reload mid-run: a save re-runs this chunk, which restarts the load
-- (documented). Guard creation in _init for per-session loaders. F5
-- resets.

draw.layers("world", "ui")

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.paths = {
      "levels.json",
      "intro.txt",
      "levels.json",      -- duplicates load twice, keyed by path
      "levels.json",
      "levels.json",
      "levels.json",
      "levels.json",
      "levels.json",
    }
    State.budget = 1
    start_load()
  end
end

function start_load()
  State.loader = preload.new(State.paths)
  State.budget_note = "1 path/frame"
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

function _update(dt)
  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    State.budget = 1
    State.budget_note = "1 path/frame"
    start_load()
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.budget = 4
    State.budget_note = "4 paths/frame"
    start_load()
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    State.paths = { "levels.json", "does_not_exist.json", "intro.txt" }
    State.budget_note = "with a missing file"
    start_load()
    log("loading with one bad path")
  end

  -- The whole point: a fixed slice of work per frame.
  local state = preload.step(State.loader, State.budget)
  if state == "done" and not State.done_logged then
    State.done_logged = true
    local n = 0
    for _ in pairs(State.loader.errors) do
      n = n + 1
    end
    log("done; errors: " .. n)
    if n > 0 then
      for path, msg in pairs(State.loader.errors) do
        print("error[" .. path .. "]: " .. msg)
      end
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  local p = preload.progress(State.loader)

  -- Loading bar.
  gfx.rect_fill(10, 80, 300, 10, gfx.COLOR_DARK_BLUE)
  gfx.rect_fill(10, 80, 300 * p, 10, gfx.COLOR_GREEN)
  gfx.rect(10, 80, 300, 10, gfx.COLOR_WHITE)
  gfx.text("loading " .. math.floor(p * 100) .. "% (" .. State.budget_note .. ")",
    10, 68, gfx.COLOR_WHITE)

  -- Show the first loaded level's name while it lasts.
  if State.loader.results["levels.json"] then
    local levels = State.loader.results["levels.json"].levels
    if #levels > 0 then
      gfx.text("first level: " .. levels[1].name .. " (" .. levels[1].width .. "x"
        .. levels[1].height .. ")", 10, 96, gfx.COLOR_LIGHT_GRAY)
    end
  end
  local intro = State.loader.results["intro.txt"]
  if intro then
    gfx.text("intro.txt: " .. string.sub(intro, 1, 40) .. "...", 10, 106,
      gfx.COLOR_DARK_GRAY)
  end

  gfx.text("1: restart  2: budget 4  3: error capture", 4, 4, gfx.COLOR_WHITE)
  gfx.text("state: " .. preload.state(State.loader), 4, 14, gfx.COLOR_LIGHT_GRAY)
  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 174 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
