-- name = Level Editor (Weltmeister-native)
--
-- The native in-engine editor (docs/0108-native-editor.md): the Weltmeister
-- feature set folded INTO Usagi - tile paint/erase, entity
-- placement/move/delete, layer switching, camera pan, undo/redo, and level
-- save/export, all running on the engine's own surface (gfx, input, save
-- slots) with the Weltmeister JSON shape as the on-disk format. Level
-- loading feeds the ig_shim demo unchanged - editor and game share the
-- same vocabulary (the 0107 ECS entities are what the entity palette
-- places, sizes read from editor_lib.ENTITY_SIZES).
--
--   Mouse 1        paint / place / grab (mode-dependent)
--   Mouse 2        erase tile (or delete an entity under MOVE/ENT)
--   Arrows / WASD  pan the view
--   1..4           PAINT / ERASE / ENT / MOVE
--   ENTER          save: usagi.write_json straight into
--                  data/level_test.json (dev targets); a refused write
--                  falls back to the editor_level save slot + the stdout
--                  JSON export
--   CTRL+Z / Y    undo / redo - one ring step per committed action
--                  (stroke, place, delete, drag, new level), 40 deep
--   N              new blank level
--   TAB            toggle the collision layer overlay
--
-- The level persists through usagi.write_json (0108 E2.2): the exact file
-- the game demo reads via usagi.read_json, so edit -> save -> run has no
-- conversion step. Writes are dev-only by construction - on targets that
-- refuse them (bundle/web/shim) the save falls back to usagi.save plus
-- the console export, the attempt's original path.
--
-- Reload safety is part of the save story: a write under data/ triggers
-- the engine's data reload, which re-execs this chunk WITHOUT _init while
-- globals survive. State is therefore a global with an existence guard
-- (State = State or {}), never a chunk local - the session (level, ring,
-- camera, tool) survives its own save.

local lib = require("editor_lib")

local LEVEL_W, LEVEL_H, TILESIZE = 40, 22, 8
local TILESET = "tileset.png"
local BRUSH_COUNT = 8 -- the tileset strip shows ids 1..8

local TOOLBAR_H = 16
local STRIP_H = 22

local MODES = { "paint", "erase", "ent", "move" }
local MODE_LABELS = { paint = "PAINT", erase = "ERASE", ent = "ENT", move = "MOVE" }

-- Reload-safe session state: a save under data/ re-execs this chunk
-- WITHOUT _init (the engine's reload contract) and globals survive the
-- re-exec, so State is a GLOBAL with an existence guard - never a chunk
-- local, which the re-exec would reset to an empty table mid-session.
-- (The android probe's pattern; the compile test holds _init back, so the
-- guard is what _update sees before the first init.)
State = State or {}

local function tool_rects()
  -- Toolbar: mode buttons, then SAVE / NEW. Rebuilt per frame; hit-tested
  -- in screen coords.
  local rects = {}
  local x = 4
  for i, mode in ipairs(MODES) do
    rects[#rects + 1] = { x = x, y = 3, w = 34, h = 11, kind = "mode", mode = mode, label = MODE_LABELS[mode] }
    x = x + 38
  end
  rects[#rects + 1] = { x = 236, y = 3, w = 34, h = 11, kind = "save", label = "SAVE" }
  rects[#rects + 1] = { x = 274, y = 3, w = 34, h = 11, kind = "new", label = "NEW" }
  return rects
end

local function strip_rect(i)
  return { x = 4 + (i - 1) * 14, y = 160, w = 12, h = 12 }
end

local function point_in(r, px, py)
  return px >= r.x and px < r.x + r.w and py >= r.y and py < r.y + r.h
end

local function screen_to_world(sx, sy)
  return sx + State.cam.x, sy + State.cam.y
end

local function load_or_new()
  local level = usagi.read_json("level_test.json")
  if not level or not level.layers then
    level = lib.new_level(LEVEL_W, LEVEL_H, TILESIZE, TILESET)
  end
  return level
end

function _init()
  State = {
    level = load_or_new(),
    ring = lib.ring_new(40), -- undo history (0108 E2.3), 40 committed states
    cam = { x = 0, y = 0 },
    mode = "paint",
    layer_idx = 1, -- 1 = tiles, 2 = collision
    brush = 1,
    ent_type = lib.ENTITY_PALETTE[1],
    dragging_ent = nil,
    show_collision = true,
    status = "level loaded",
    status_t = 2,
    last_paint = nil, -- suppress re-paint on the same cell in one drag
    stroke_dirty = nil, -- set when a paint/erase stroke changed the level
    drag_dirty = nil, -- set when an entity drag actually moved things
  }
  -- The boot/load state is the ring's floor: undo can always return here.
  lib.ring_push(State.ring, State.level)
end

local function set_status(text)
  State.status = text
  State.status_t = 2
end

local function commit()
  -- One call per committed action: the ring records the level as it is
  -- now, undo walks back through these states (0108 E2.3).
  lib.ring_push(State.ring, State.level)
end

local function save_level()
  -- The direct save (0108 E2.2): usagi.write_json writes the exact file
  -- the game demo loads. Writes are dev-only by construction - a refused
  -- write (bundle/web/shim) raises, and we fall back to the attempt's
  -- original path: the save slot plus the stdout JSON export.
  local ok, err = pcall(usagi.write_json, "level_test.json", State.level)
  if ok then
    set_status("saved -> data/level_test.json")
    return
  end
  usagi.save("editor_level", State.level)
  print("[editor] write refused (" .. tostring(err) .. "); saved to slot editor_level")
  print("[editor] JSON export: " .. usagi.to_json(State.level))
  set_status("saved to slot editor_level")
end

local function handle_toolbar(mx, my, clicked)
  for _, r in ipairs(tool_rects()) do
    if point_in(r, mx, my) and clicked then
      if r.kind == "mode" then
        State.mode = r.mode
        set_status("tool: " .. MODE_LABELS[r.mode])
      elseif r.kind == "save" then
        save_level()
      elseif r.kind == "new" then
        State.level = lib.new_level(LEVEL_W, LEVEL_H, TILESIZE, TILESET)
        commit()
        set_status("new blank level")
      end
      return true
    end
  end
  -- The brush/entity strip occupies the bottom band.
  if my >= 160 then
    if State.mode == "ent" then
      for i, name in ipairs(lib.ENTITY_PALETTE) do
        local r = { x = 4 + (i - 1) * 60, y = 162, w = 56, h = 12 }
        if point_in(r, mx, my) and clicked then
          State.ent_type = name
          set_status("entity: " .. name)
          return true
        end
      end
    else
      for i = 1, BRUSH_COUNT do
        if point_in(strip_rect(i), mx, my) and clicked then
          State.brush = i
          set_status("brush tile: " .. i)
          return true
        end
      end
    end
    return true
  end
  return false
end

function _update(dt)
  State.status_t = math.max(0, State.status_t - dt)
  local mx, my = input.mouse()

  -- Camera pan: WASD/arrows, one tile per press or held scroll.
  local pan = 4 * (input.key_held(input.KEY_LSHIFT) and 4 or 1)
  if input.key_held(input.KEY_W) or input.key_held(input.KEY_UP) then
    State.cam.y = math.max(0, State.cam.y - pan * dt * 60)
  end
  if input.key_held(input.KEY_DOWN) then
    State.cam.y = State.cam.y + pan * dt * 60
  end
  if input.key_held(input.KEY_A) or input.key_held(input.KEY_LEFT) then
    State.cam.x = math.max(0, State.cam.x - pan * dt * 60)
  end
  if input.key_held(input.KEY_D) or input.key_held(input.KEY_RIGHT) then
    State.cam.x = State.cam.x + pan * dt * 60
  end
  State.cam.x = math.min(math.max(0, State.cam.x), LEVEL_W * TILESIZE - usagi.GAME_W)
  State.cam.y = math.min(math.max(0, State.cam.y), LEVEL_H * TILESIZE - usagi.GAME_H)

  -- Mode hotkeys.
  if input.key_pressed(input.KEY_1) then State.mode = "paint" end
  if input.key_pressed(input.KEY_2) then State.mode = "erase" end
  if input.key_pressed(input.KEY_3) then State.mode = "ent" end
  if input.key_pressed(input.KEY_4) then State.mode = "move" end
  if input.key_pressed(input.KEY_TAB) then
    State.show_collision = not State.show_collision
  end
  -- Undo/redo (0108 E2.3): one ring step per committed action. The restore
  -- is a fresh copy, so any stale entity reference must go.
  if input.key_held(input.KEY_LCTRL) and input.key_pressed(input.KEY_Z) then
    local snap = lib.ring_undo(State.ring)
    if snap then
      State.level = snap
      State.dragging_ent = nil
      set_status("undo")
    end
  end
  if input.key_held(input.KEY_LCTRL) and input.key_pressed(input.KEY_Y) then
    local snap = lib.ring_redo(State.ring)
    if snap then
      State.level = snap
      State.dragging_ent = nil
      set_status("redo")
    end
  end
  if input.key_pressed(input.KEY_N) then
    State.level = lib.new_level(LEVEL_W, LEVEL_H, TILESIZE, TILESET)
    commit()
    set_status("new blank level")
  end
  if input.key_pressed(input.KEY_RETURN) then
    save_level()
  end

  -- Toolbar + strip consume clicks first.
  local clicked = input.mouse_pressed(1)
  local right_pressed = input.mouse_pressed(2)
  if handle_toolbar(mx, my, clicked) or my < TOOLBAR_H then
    return
  end

  -- Canvas work happens in world coords.
  local wx, wy = screen_to_world(mx, my)
  local tx = math.floor(wx / TILESIZE)
  local ty = math.floor(wy / TILESIZE)
  local layer = State.level.layers[State.layer_idx]

  if State.mode == "paint" then
    if input.mouse_pressed(1) or input.mouse_pressed(2) then
      State.stroke_dirty = nil
    end
    if input.mouse_held(1) then
      local key = tx .. "," .. ty
      if State.last_paint ~= key then
        if lib.tile_set(layer, tx, ty, State.brush) then
          State.last_paint = key
          State.stroke_dirty = true
        end
      end
    else
      State.last_paint = nil
    end
    if input.mouse_held(2) and lib.tile_set(layer, tx, ty, 0) then
      State.stroke_dirty = true
    end
    -- One commit per stroke (on release): undo rewinds a whole drag, not
    -- one cell of it.
    if State.stroke_dirty and (input.mouse_released(1) or input.mouse_released(2)) then
      State.stroke_dirty = nil
      commit()
    end
  elseif State.mode == "erase" then
    if input.mouse_pressed(1) or input.mouse_pressed(2) then
      State.stroke_dirty = nil
    end
    if
      (input.mouse_held(1) or input.mouse_held(2))
      and lib.tile_set(layer, tx, ty, 0)
    then
      State.stroke_dirty = true
    end
    if State.stroke_dirty and (input.mouse_released(1) or input.mouse_released(2)) then
      State.stroke_dirty = nil
      commit()
    end
  elseif State.mode == "ent" then
    if clicked then
      local hit = lib.entity_at(State.level, wx, wy)
      if hit then
        State.dragging_ent = hit
      else
        lib.add_entity(State.level, State.ent_type, wx, wy)
        commit()
        set_status("placed " .. State.ent_type)
      end
    end
    if right_pressed then
      local hit = lib.entity_at(State.level, wx, wy)
      if hit then
        lib.remove_entity(State.level, hit)
        commit()
        set_status("deleted " .. hit.type)
      end
    end
  end

  -- MOVE (and the ENT grab): the grabbed entity follows the mouse.
  if State.mode == "move" then
    if clicked then
      State.dragging_ent = lib.entity_at(State.level, wx, wy)
    end
    if input.mouse_released(1) then
      State.dragging_ent = nil
    end
    if right_pressed then
      local hit = lib.entity_at(State.level, wx, wy)
      if hit then
        lib.remove_entity(State.level, hit)
        commit()
        set_status("deleted " .. hit.type)
      end
    end
  end
  if State.dragging_ent and input.mouse_held(1) then
    local before_x, before_y = State.dragging_ent.x, State.dragging_ent.y
    lib.move_entity(State.dragging_ent, wx, wy)
    if State.dragging_ent.x ~= before_x or State.dragging_ent.y ~= before_y then
      State.drag_dirty = true
    end
  elseif State.dragging_ent and not input.mouse_held(1) then
    if State.drag_dirty then
      State.drag_dirty = nil
      commit()
    end
    State.dragging_ent = nil
  end
end

local function draw_tiles()
  local tiles = State.level.layers[1]
  if not tiles.tilesetName or not gfx.has_img(tiles.tilesetName) then
    return
  end
  local x0 = math.floor(State.cam.x / TILESIZE)
  local y0 = math.floor(State.cam.y / TILESIZE)
  local x1 = math.min(tiles.width - 1, x0 + math.ceil(usagi.GAME_W / TILESIZE))
  local y1 = math.min(tiles.height - 1, y0 + math.ceil(usagi.GAME_H / TILESIZE))
  for ty = y0, y1 do
    for tx = x0, x1 do
      local t = lib.tile_get(tiles, tx, ty)
      if t and t > 0 then
        gfx.img_sspr(tiles.tilesetName, (t - 1) * TILESIZE, 0, TILESIZE, TILESIZE,
          tx * TILESIZE - State.cam.x, ty * TILESIZE - State.cam.y)
      end
    end
  end
end

local function draw_collision_overlay()
  if not State.show_collision then return end
  local col = lib.layer_by_name(State.level, "collision")
  if not col then return end
  local x0 = math.floor(State.cam.x / TILESIZE)
  local y0 = math.floor(State.cam.y / TILESIZE)
  local x1 = math.min(col.width - 1, x0 + math.ceil(usagi.GAME_W / TILESIZE))
  local y1 = math.min(col.height - 1, y0 + math.ceil(usagi.GAME_H / TILESIZE))
  for ty = y0, y1 do
    for tx = x0, x1 do
      if (lib.tile_get(col, tx, ty) or 0) ~= 0 then
        gfx.rect_fill(tx * TILESIZE - State.cam.x, ty * TILESIZE - State.cam.y,
          TILESIZE, TILESIZE, gfx.COLOR_PINK, 0.4)
      end
    end
  end
end

local function draw_entities()
  for _, ent in ipairs(State.level.entities) do
    local x0, y0, x1, y1 = lib.entity_box(ent)
    if x0 then
      local sx = math.floor(x0 - State.cam.x)
      local sy = math.floor(y0 - State.cam.y)
      local w = math.floor(x1 - x0)
      local h = math.floor(y1 - y0)
      local col = (ent == State.dragging_ent) and gfx.COLOR_YELLOW or gfx.COLOR_GREEN
      gfx.rect(sx, sy, w, h, col)
      -- A center cross marks the CENTER coord the JSON stores.
      local cx = math.floor(sx + w / 2)
      local cy = math.floor(sy + h / 2)
      gfx.rect_fill(cx - 1, cy - 1, 2, 2, col)
      if State.mode == "ent" or State.mode == "move" then
        gfx.text(ent.type, sx, sy - 8, gfx.COLOR_WHITE)
      end
    else
      -- Unknown type: draw a marker box at the center coord.
      gfx.rect_fill(ent.x - 3 - State.cam.x, ent.y - 3 - State.cam.y, 6, 6, gfx.COLOR_ORANGE)
    end
  end
end

local function draw_grid()
  local start_x = (TILESIZE - State.cam.x % TILESIZE) % TILESIZE
  local start_y = (TILESIZE - State.cam.y % TILESIZE) % TILESIZE
  for x = start_x, usagi.GAME_W - 1, TILESIZE do
    gfx.rect_fill(math.floor(x), TOOLBAR_H, 1, 144, gfx.COLOR_DARK_BLUE, 0.35)
  end
  for y = start_y + TOOLBAR_H, 160, TILESIZE do
    gfx.rect_fill(0, math.floor(y), usagi.GAME_W, 1, gfx.COLOR_DARK_BLUE, 0.35)
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  draw_tiles()
  draw_collision_overlay()
  draw_grid()
  draw_entities()

  -- Mouse cell highlight (world coords under the cursor).
  local mx, my = input.mouse()
  if my >= TOOLBAR_H and my < 160 then
    local wx, wy = screen_to_world(mx, my)
    local tx = math.floor(wx / TILESIZE)
    local ty = math.floor(wy / TILESIZE)
    gfx.rect(tx * TILESIZE - State.cam.x, ty * TILESIZE - State.cam.y,
      TILESIZE, TILESIZE, gfx.COLOR_WHITE)
  end

  -- Toolbar.
  gfx.rect_fill(0, 0, usagi.GAME_W, TOOLBAR_H, gfx.COLOR_DARK_BLUE)
  for _, r in ipairs(tool_rects()) do
    local active = (r.kind == "mode" and State.mode == r.mode)
    gfx.rect_fill(r.x, r.y, r.w, r.h, active and gfx.COLOR_GREEN or gfx.COLOR_DARK_PURPLE)
    gfx.text(r.label, r.x + 2, r.y + 3, active and gfx.COLOR_BLACK or gfx.COLOR_WHITE)
  end

  -- Bottom strip: brush tiles (or the entity palette in ENT mode).
  gfx.rect_fill(0, 160, usagi.GAME_W, usagi.GAME_H - 160, gfx.COLOR_DARK_BLUE)
  if State.mode == "ent" then
    for i, name in ipairs(lib.ENTITY_PALETTE) do
      local r = { x = 4 + (i - 1) * 60, y = 162, w = 56, h = 12 }
      local active = State.ent_type == name
      gfx.rect_fill(r.x, r.y, r.w, r.h, active and gfx.COLOR_GREEN or gfx.COLOR_DARK_PURPLE)
      gfx.text(name, r.x + 2, r.y + 3, active and gfx.COLOR_BLACK or gfx.COLOR_WHITE)
    end
    gfx.text("click canvas: place / grab - mouse 2: delete", 130, 165, gfx.COLOR_LIGHT_GRAY)
  else
    for i = 1, BRUSH_COUNT do
      local r = strip_rect(i)
      gfx.rect_fill(r.x - 1, r.y - 1, r.w + 2, r.h + 2,
        State.brush == i and gfx.COLOR_WHITE or gfx.COLOR_DARK_PURPLE)
      if gfx.has_img(TILESET) then
        gfx.img_sspr(TILESET, (i - 1) * TILESIZE, 0, TILESIZE, TILESIZE, r.x, r.y)
      else
        gfx.text(tostring(i), r.x + 3, r.y + 3, gfx.COLOR_WHITE)
      end
    end
    gfx.text("brush: " .. State.brush, 4 + BRUSH_COUNT * 14 + 6, 165, gfx.COLOR_LIGHT_GRAY)
  end

  -- Status line + coords readout.
  if State.status_t > 0 then
    gfx.text(State.status, 4, TOOLBAR_H + 2, gfx.COLOR_YELLOW)
  end
  local wx, wy = screen_to_world(mx, my)
  gfx.text(math.floor(wx) .. "," .. math.floor(wy),
    usagi.GAME_W - 40, TOOLBAR_H + 2, gfx.COLOR_LIGHT_GRAY)
  gfx.text("[editor] pan arrows/WASD - 1..4 tools - ENTER save - CTRL+Z undo",
    4, usagi.GAME_H - 10, gfx.COLOR_LIGHT_GRAY)
end
