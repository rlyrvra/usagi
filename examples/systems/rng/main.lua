-- name = rng demo

-- The `rng` subsystem: seeded PRNG streams, separate from math.random.
-- Fixed seeds make runs reproducible; r:state() freezes a moment of the
-- stream you can rewind to (replays, tests, "what if I had dodged").
--   1 / BTN1 -> reroll the field from the CURRENT stream
--   2 / BTN2 -> pin seed 42: the same field every run
--   3 / BTN3 -> fresh os.time()-seeded stream (the default pattern)
--   4 / BTN4 -> bookmark the stream now (r:state())
--   5 / BTN5 -> rewind to the bookmark: the same draws happen again
--
-- The deck row shows r:shuffle + r:pick; the samples row shows r:int.
-- The log names the seed behind the current stream. Reload mid-run: the
-- stream (plain data in State) keeps going where it left off.

-- Helpers BEFORE _init: _init calls reroll(), and a file-scope local is
-- only an upvalue for functions defined AFTER it - defining these below
-- _init made the call a GLOBAL lookup and _init died on a nil 'reroll'.
local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

local function reroll()
  local r = State.rng
  State.dots = {}
  for i = 1, 60 do
    State.dots[i] = {
      x = r:int(0, usagi.GAME_W - 1),
      y = r:int(24, usagi.GAME_H - 1),
      r = r:int(1, 3),
    }
  end
  State.samples = {}
  for i = 1, 6 do
    State.samples[i] = r:int(0, 999)
  end
  State.deck = { "A", "2", "3", "4", "5", "6", "7", "8" }
  r:shuffle(State.deck)
  State.draw3 = {}
  for i = 1, 3 do
    State.draw3[i] = r:pick(State.deck)
  end
end

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.rng then
    State.rng = rng.new(42)
    State.seed_label = "seed 42 (pinned)"
    State.bookmark = nil
    reroll()
  end
end

function _update(_dt)
  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    reroll()
    log("drew 70 values from the current stream")
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.rng = rng.new(42)
    State.seed_label = "seed 42 (pinned)"
    reroll()
    log("pinned seed 42 -- this field repeats every run")
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    State.rng = rng.new()
    State.seed_label = "os.time() (fresh)"
    reroll()
    log("fresh os.time()-seeded stream")
  end
  if input.key_pressed(input.KEY_4) or input.pressed(input.BTN4) then
    State.bookmark = State.rng:state()
    log("bookmarked the stream (32 hex digits)")
  end
  if input.key_pressed(input.KEY_5) or input.pressed(input.BTN5) then
    if State.bookmark then
      State.rng:set_state(State.bookmark)
      reroll()
      log("rewound -- the same draws happen again")
    else
      log("no bookmark yet (press 4 first)")
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("rng subsystem", 4, 4, gfx.COLOR_WHITE)
  gfx.text("stream: " .. State.seed_label, 4, 14, gfx.COLOR_LIGHT_GRAY)

  for _, d in ipairs(State.dots) do
    gfx.circ_fill(d.x, d.y, d.r, gfx.COLOR_DARK_GREEN)
  end

  local label = "r:int(0, 999):"
  for _, n in ipairs(State.samples) do
    label = label .. " " .. n
  end
  gfx.text(label, 4, usagi.GAME_H - 34, gfx.COLOR_LIGHT_GRAY)

  local picks = "r:pick after r:shuffle:"
  for _, card in ipairs(State.draw3) do
    picks = picks .. " " .. card
  end
  gfx.text(picks, 4, usagi.GAME_H - 24, gfx.COLOR_ORANGE)

  local hint = "1: reroll  2: seed(42)  3: fresh  4: bookmark  5: rewind"
  gfx.text(hint, 4, usagi.GAME_H - 12, gfx.COLOR_PEACH)

  for i, line in ipairs(State.log) do
    gfx.text(line, 4, usagi.GAME_H - 52 - 10 * (i - 1),
      i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
