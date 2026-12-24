-- name = draw sort demo

-- The `draw` subsystem: per-frame descriptors with layers, z, and the
-- top-down y-sort. Queue from `_update` (or `_draw`), flush once per
-- frame in `_draw`.
--   Arrows      -> move the hero; the y-sort decides who draws on top
--   1 / BTN1    -> toggle the layer debug view (each layer's entries glow)
--   2 / BTN2    -> toggle the aura (a `custom` descriptor drawn via a
--                  State key -- keys, not closures)
--   3 / BTN3    -> show how z breaks y-ties inside one layer
--
-- Reload mid-run: the queue is per-frame scratch; `draw.layers` re-runs
-- at chunk top level (or _init) on every save, exactly like the game's
-- other setup. F5 resets.

-- Layer order re-declares on every (re)load: bottom -> top.
draw.layers("floor", "world", "fx", "ui")

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    State.x, State.y = 160, 90
    State.aura = true
    State.z_demo = false
    State.props = {
      { x = 80, y = 60, kind = "rock" },
      { x = 200, y = 110, kind = "tree" },
      { x = 120, y = 140, kind = "rock" },
      { x = 240, y = 50, kind = "tree" },
    }
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

-- Custom handlers are State KEYS resolved at flush (dump-safe, reload-safe).
-- They MUST live on State: the queue entries below pass `owner = State`,
-- and the flush resolves `owner[key]` - a bare global is not a State field,
-- so the old global definitions errored at flush ("custom key 'draw_tree'
-- is nil on the owner table"). State is initialized at file top so the
-- definitions below can attach before _init ever runs.
State = State or {}

function State.draw_tree(entry)
  local p = entry.prop
  -- Trunk + canopy; the y the entry was queued with governs the sort.
  gfx.rect_fill(p.x - 2, p.y - 10, 4, 12, gfx.COLOR_BROWN)
  gfx.circ_fill(p.x, p.y - 12, 8, gfx.COLOR_DARK_GREEN)
end

function State.draw_rock(entry)
  local p = entry.prop
  gfx.rect_fill(p.x - 5, p.y - 5, 10, 7, gfx.COLOR_DARK_GRAY)
end

function State.draw_hero(entry)
  -- Shadow on the floor layer is queued separately; the body is a circle.
  gfx.circ_fill(entry.x, entry.y - 6, 6, gfx.COLOR_RED)
  gfx.rect_fill(entry.x - 2, entry.y - 2, 4, 6, gfx.COLOR_DARK_BLUE)
end

function State.draw_hero_aura(entry)
  gfx.circ(entry.hero.x, entry.hero.y - 6, 10, gfx.COLOR_YELLOW, 0.6)
end

local function queue_scene()
  -- Floor: shadows.
  draw.queue({
    circ_fill = { x = State.x, y = State.y - 1, r = 5 },
    color = gfx.COLOR_DARK_BLUE, layer = "floor",
  })
  for _, p in ipairs(State.props) do
    draw.queue({
      circ_fill = { x = p.x, y = p.y - 1, r = 6 },
      color = gfx.COLOR_DARK_BLUE, layer = "floor",
    })
  end

  -- World: props and the hero, y-sorted (walk behind/in front).
  for _, p in ipairs(State.props) do
    draw.queue({
      kind = "custom",
      key = p.kind == "tree" and "draw_tree" or "draw_rock",
      owner = State,
      prop = p,
      layer = "world",
      y = p.y,
    })
  end
  draw.queue({
    kind = "custom", key = "draw_hero", owner = State,
    x = State.x, y = State.y, layer = "world", y = State.y,
  })

  -- The aura rides a custom key resolved against State like the rest.
  if State.aura then
    draw.queue({
      kind = "custom", key = "draw_hero_aura", owner = State,
      hero = { x = State.x, y = State.y },
      layer = "fx", z = 5,
    })
  end

  -- z breaking y-ties: three markers stacked on one spot.
  if State.z_demo then
    for i, color in ipairs({ gfx.COLOR_RED, gfx.COLOR_GREEN, gfx.COLOR_BLUE }) do
      draw.queue({
        circ_fill = { x = 290, y = 40, r = 4 + i * 3 },
        color = color, layer = "fx", z = i,
      })
    end
  end
end

function _update(dt)
  local dx, dy = 0, 0
  if input.held(input.LEFT) then dx = -1 elseif input.held(input.RIGHT) then dx = 1 end
  if input.held(input.UP) then dy = -1 elseif input.held(input.DOWN) then dy = 1 end
  State.x = util.clamp(State.x + dx * 60 * dt, 8, 312)
  State.y = util.clamp(State.y + dy * 60 * dt, 30, 170)

  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    State.debug = not State.debug
    log("layer debug " .. (State.debug and "on" or "off"))
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.aura = not State.aura
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    State.z_demo = not State.z_demo
    log("z demo " .. (State.z_demo and "on" or "off"))
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)

  -- Queue right before flush (the recommended pattern: once per frame,
  -- correct with or without fixed_update).
  queue_scene()
  draw.flush()

  -- UI draws after flush (or through the "ui" layer).
  gfx.text("draw subsystem: layers + z + y-sort", 4, 4, gfx.COLOR_WHITE)
  gfx.text("arrows: walk  1: layer debug  2: aura  3: z demo", 4, 14,
    gfx.COLOR_DARK_GRAY)
  if State.debug then
    gfx.text("floor shadow - world body - fx aura (z=5) - ui text", 4, 168,
      gfx.COLOR_GREEN)
  end
  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 160 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
