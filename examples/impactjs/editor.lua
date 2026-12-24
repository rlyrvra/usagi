-- name = Level Editor (Weltmeister-native)
--
-- The native in-engine editor (docs/0108-native-editor.md): the Weltmeister
-- feature set folded INTO Usagi - tile paint/erase with sheet navigation,
-- entity placement/move/delete, a layer picker (add/reorder/visibility),
-- camera pan + integer zoom, undo/redo, and level save/export, all running
-- on the engine's own surface (gfx, input, save slots) with the
-- Weltmeister JSON shape as the on-disk format. Level loading feeds the
-- ig_shim demo unchanged - editor and game share the same vocabulary (the
-- 0107 ECS entities are what the entity palette places, sizes read from
-- editor_lib.ENTITY_SIZES).
--
--   Mouse 1        paint / place / grab / select (mode-dependent)
--   Mouse 2        erase tile (or delete an entity under MOVE/ENT)
--   SHIFT+drag     rectangle fill with the brush (or erase, mouse 2)
--   Arrows / WASD  pan the view
--   1..6           PAINT / ERASE / ENT / MOVE / LAYER / INSP
--   ENT/LAYER/INSP the forms live in floating Slab windows (0108 E2.7):
--                  the entity palette; the layer list with visibility
--                  checkboxes, ADD/DEL/UP/DN and the W/H map-resize
--                  steppers; and the inspector - exact number entry via
--                  text inputs (ENTER commits), name-click reset, delete.
--                  Typing into a field swallows the editor hotkeys until
--                  the commit or a click elsewhere releases the input
--   PAINT/ERASE    keep the hand-rolled brush strip (sprite thumbnails -
--                  the one form rects+lines still does better than Slab)
--   ENTER          save: usagi.write_json straight into
--                  data/level_test.json (dev targets); a refused write
--                  falls back to the editor_level save slot + the stdout
--                  JSON export
--   CTRL+Z / Y    undo / redo - one ring step per committed action
--                  (stroke, place, delete, drag, layer op, new level),
--                  40 deep
--   +/- / wheel    integer zoom 1..4 (the view re-clamps, cell math scales)
--   [ ]            active layer prev/next
--   V              toggle the active layer's visibility
--   , .            brush strip page prev/next (multi-row tilesets)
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
local slab = require("slab")

local LEVEL_W, LEVEL_H, TILESIZE = 40, 22, 8
-- The sprite registry keys images by FILE STEM (tileset.png loads as
-- "tileset") - a ".png" suffix made has_img always false, so the canvas
-- never rendered the level (the classic "paint works, nothing appears"
-- report). Level JSON may still carry Weltmeister-style paths; img_stem
-- below resolves them.
local TILESET = "tileset"

---gfx image names are file stems; resolve a loaded layer's tilesetName
---("tileset.png" -> "tileset") so legacy JSON keeps rendering.
local function img_stem(name)
  if not name then return nil end
  return tostring(name):match("^(.+)%.png$") or tostring(name)
end
local STRIP_PAGE = 8 -- brush tiles visible per strip page
local ZOOM_MAX = 4

local TOOLBAR_H = 16
local STRIP_Y = 160

local MODES = { "paint", "erase", "ent", "move", "layer", "insp" }
local MODE_LABELS = {
  paint = "PAINT",
  erase = "ERASE",
  ent = "ENT",
  move = "MOVE",
  layer = "LAYER",
  insp = "INSP",
}

-- Reload-safe session state: a save under data/ re-execs this chunk
-- WITHOUT _init (the engine's reload contract) and globals survive the
-- re-exec, so State is a GLOBAL with an existence guard - never a chunk
-- local, which the re-exec would reset to an empty table mid-session.
-- (The android probe's pattern; the compile test holds _init back, so the
-- guard is what _update sees before the first init.)
State = State or {}

-- The E2.7 Slab panels (ENT/LAYER/INSP): their windows are drawn in _draw
-- and their on-screen rects recorded there; _update consults the set below
-- so the canvas never paints through a panel. Also the keyboard guards:
-- while a Slab text input has focus the editor's shortcuts stand down
-- (typing "wasd" into a field must not pan the camera).
local panel_rects = {}

---True when the point sits inside any recorded Slab window rect.
local function panel_hit(px, py)
  for _, r in ipairs(panel_rects) do
    if px >= r.x and px < r.x + r.w and py >= r.y and py < r.y + r.h then
      return true
    end
  end
  return false
end

---input.key_pressed, standing down while a Slab text input has focus.
local function key_pressed(key)
  return not slab.IsAnyInputFocused() and input.key_pressed(key)
end

---input.key_held, standing down while a Slab text input has focus.
local function key_held(key)
  return not slab.IsAnyInputFocused() and input.key_held(key)
end

---The tileset's grid: columns x rows of TILESIZE cells, from gfx.img_size.
---8x1 (the demo sheet) is the fallback when the image is missing.
local function sheet_dims()
  if gfx.has_img(TILESET) then
    local w, h = gfx.img_size(TILESET)
    if w and h and w > 0 and h > 0 then
      return math.max(1, math.floor(w / TILESIZE)), math.max(1, math.floor(h / TILESIZE))
    end
  end
  return 8, 1
end

local function sheet_total()
  local cols, rows = sheet_dims()
  return cols * rows
end

---Source pixel rect for tile id t (1-based) on the sheet: multi-row aware.
local function tile_src(t)
  local cols = sheet_dims()
  return ((t - 1) % cols) * TILESIZE, math.floor((t - 1) / cols) * TILESIZE
end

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
  return { x = 4 + (i - 1) * 14, y = STRIP_Y + 2, w = 12, h = 12 }
end

local function point_in(r, px, py)
  return px >= r.x and px < r.x + r.w and py >= r.y and py < r.y + r.h
end

local function screen_to_world(sx, sy)
  return sx / State.zoom + State.cam.x, sy / State.zoom + State.cam.y
end

local function world_to_screen(wx, wy)
  return (wx - State.cam.x) * State.zoom, (wy - State.cam.y) * State.zoom
end

local function cell_size()
  return TILESIZE * State.zoom
end

---Clamps camera to the level at the current zoom (the viewport covers
---GAME_W / zoom world pixels).
local function clamp_cam()
  State.cam.x = math.max(0, math.min(State.cam.x, LEVEL_W * TILESIZE - usagi.GAME_W / State.zoom))
  State.cam.y = math.max(0, math.min(State.cam.y, LEVEL_H * TILESIZE - usagi.GAME_H / State.zoom))
end

local function set_status(text)
  State.status = text
  State.status_t = 2
end

local function set_zoom(z)
  State.zoom = math.max(1, math.min(ZOOM_MAX, z))
  clamp_cam()
  if State.zoom ~= z then
    set_status("zoom " .. State.zoom .. "x")
  end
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
    zoom = 1,
    mode = "paint",
    layer_idx = 1, -- 1 = tiles, 2 = collision
    brush = 1,
    brush_page = 0,
    ent_type = lib.ENTITY_PALETTE[1],
    dragging_ent = nil,
    inspect_ent = nil, -- the entity the INSP form is editing (0108 E2.5)
    show_collision = true,
    status = "level loaded",
    status_t = 2,
    last_paint = nil, -- suppress re-paint on the same cell in one drag
    stroke_dirty = nil, -- set when a paint/erase stroke changed the level
    drag_dirty = nil, -- set when an entity drag actually moved things
    rect_drag = nil, -- the SHIFT+drag rectangle fill in progress (E2.6)
  }
  -- The boot/load state is the ring's floor: undo can always return here.
  lib.ring_push(State.ring, State.level)

  -- The Slab runtime (0108 E2.7): idempotent (an internal Initialized
  -- guard), so an F5 full reload re-initializing here is a no-op. The
  -- second arg skips Slab's love.handlers interception - the bridge drives
  -- Slab through love.pump instead.
  slab.Initialize({}, true)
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

local function clamp_layer_idx()
  State.layer_idx = math.max(1, math.min(State.layer_idx, #State.level.layers))
end

local function cycle_layer(dir)
  State.layer_idx = State.layer_idx + dir
  if State.layer_idx < 1 then
    State.layer_idx = #State.level.layers
  elseif State.layer_idx > #State.level.layers then
    State.layer_idx = 1
  end
  local layer = State.level.layers[State.layer_idx]
  set_status("layer " .. State.layer_idx .. ": " .. tostring(layer.name))
end

local function toggle_layer_visible()
  local layer = State.level.layers[State.layer_idx]
  lib.set_layer_visible(layer, not lib.layer_visible(layer))
  commit()
  set_status("layer " .. tostring(layer.name) .. (lib.layer_visible(layer) and " shown" or " hidden"))
end

local function add_layer()
  local base = lib.layer_by_name(State.level, "tiles")
  local n = #State.level.layers + 1
  local name = "layer" .. n
  while lib.layer_by_name(State.level, name) do
    n = n + 1
    name = "layer" .. n
  end
  lib.add_layer(State.level, name, base and base.tilesetName or nil)
  -- add_layer inserts before the collision layer; select where it landed.
  for i, l in ipairs(State.level.layers) do
    if l.name == name then
      State.layer_idx = i
      break
    end
  end
  commit()
  set_status("added " .. name)
end

local function remove_layer()
  local layer = State.level.layers[State.layer_idx]
  local ok, err = lib.remove_layer(State.level, State.layer_idx)
  if ok then
    clamp_layer_idx()
    commit()
    set_status("removed " .. tostring(layer.name))
  else
    set_status("refused: " .. tostring(err))
  end
end

local function reorder_layer(dir)
  local to = State.layer_idx + dir
  if lib.reorder_layer(State.level, State.layer_idx, to) then
    State.layer_idx = to
    commit()
    set_status("layer moved to " .. State.layer_idx)
  end
end

local function cycle_brush_page(dir)
  local pages = math.ceil(sheet_total() / STRIP_PAGE)
  State.brush_page = (State.brush_page + dir) % pages
  set_status("brush page " .. (State.brush_page + 1) .. "/" .. pages)
end

local function resize_map(dw, dh)
  local base = State.level.layers[1]
  local ok, err = lib.resize_level(State.level, base.width + dw, base.height + dh)
  if ok then
    commit()
    set_status("resized to " .. base.width .. "x" .. base.height)
  else
    set_status("refused: " .. tostring(err))
  end
end

local function handle_strip(mx, my, clicked)
  -- The brush strip is the last hand-rolled form (0108 E2.7): sprite
  -- thumbnails for PAINT/ERASE. The ENT/LAYER/INSP forms moved into the
  -- Slab windows; their strip rows are inert click sinks now (the canvas
  -- never paints through the strip band).
  if State.mode ~= "paint" and State.mode ~= "erase" then
    return true
  end
  if clicked then
    for i = 1, STRIP_PAGE do
      local id = State.brush_page * STRIP_PAGE + i
      if id <= sheet_total() and point_in(strip_rect(i), mx, my) then
        State.brush = id
        set_status("brush tile: " .. id)
        return true
      end
    end
    if point_in({ x = 122, y = STRIP_Y + 2, w = 12, h = 12 }, mx, my) then
      cycle_brush_page(-1)
    elseif point_in({ x = 136, y = STRIP_Y + 2, w = 12, h = 12 }, mx, my) then
      cycle_brush_page(1)
    end
  end
  return true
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
        State.layer_idx = 1
        commit()
        set_status("new blank level")
      end
      return true
    end
  end
  -- The brush/entity/layer strip occupies the bottom band.
  if my >= STRIP_Y then
    return handle_strip(mx, my, clicked)
  end
  return false
end

function _update(dt)
  -- The E2.7 Slab panels settle FIRST: pump the frame's input into Slab,
  -- run its update, then read Slab's fresh focus state - the guards below
  -- stand the editor's own input down while a panel has it.
  love.pump(dt, slab)
  slab.Update(dt)

  State.status_t = math.max(0, State.status_t - dt)
  local mx, my = input.mouse()
  clamp_layer_idx()

  -- The pointer inside a Slab window belongs to the panel: clicks, held
  -- paints, and the wheel never reach the canvas through it (the rect set
  -- is one frame stale - a non-event in immediate mode).
  local over_panel = panel_hit(mx, my)

  -- Camera pan: WASD/arrows, one tile per press or held scroll.
  local pan = 4 * (key_held(input.KEY_LSHIFT) and 4 or 1)
  if key_held(input.KEY_W) or key_held(input.KEY_UP) then
    State.cam.y = State.cam.y - pan * dt * 60
  end
  if key_held(input.KEY_DOWN) then
    State.cam.y = State.cam.y + pan * dt * 60
  end
  if key_held(input.KEY_A) or key_held(input.KEY_LEFT) then
    State.cam.x = State.cam.x - pan * dt * 60
  end
  if key_held(input.KEY_D) or key_held(input.KEY_RIGHT) then
    State.cam.x = State.cam.x + pan * dt * 60
  end
  clamp_cam()

  -- Mode hotkeys.
  if key_pressed(input.KEY_1) then State.mode = "paint" end
  if key_pressed(input.KEY_2) then State.mode = "erase" end
  if key_pressed(input.KEY_3) then State.mode = "ent" end
  if key_pressed(input.KEY_4) then State.mode = "move" end
  if key_pressed(input.KEY_5) then State.mode = "layer" end
  if key_pressed(input.KEY_6) then State.mode = "insp" end
  if key_pressed(input.KEY_TAB) then
    State.show_collision = not State.show_collision
  end

  -- Zoom (0108 E2.4): +/- keys and the wheel; the view re-clamps.
  if key_pressed(input.KEY_EQUAL) then
    set_zoom(State.zoom + 1)
  end
  if key_pressed(input.KEY_MINUS) then
    set_zoom(State.zoom - 1)
  end
  local scroll = input.mouse_scroll()
  -- The wheel scrolls a hovered Slab window; only zoom when the pointer
  -- is over the canvas (0108 E2.7).
  if not over_panel then
    if scroll > 0 then
      set_zoom(State.zoom + 1)
    elseif scroll < 0 then
      set_zoom(State.zoom - 1)
    end
  end

  -- Layers (0108 E2.4): [ ] switch, V visibility.
  if key_pressed(input.KEY_LBRACKET) then
    cycle_layer(-1)
  end
  if key_pressed(input.KEY_RBRACKET) then
    cycle_layer(1)
  end
  if key_pressed(input.KEY_V) then
    toggle_layer_visible()
  end

  -- Brush pages: , .
  if key_pressed(input.KEY_COMMA) then
    cycle_brush_page(-1)
  end
  if key_pressed(input.KEY_PERIOD) then
    cycle_brush_page(1)
  end

  -- Undo/redo (0108 E2.3): one ring step per committed action. The restore
  -- is a fresh copy, so any stale entity reference must go.
  if key_held(input.KEY_LCTRL) and key_pressed(input.KEY_Z) then
    local snap = lib.ring_undo(State.ring)
    if snap then
      State.level = snap
      State.dragging_ent = nil
      State.inspect_ent = nil -- the restored level's entities are fresh copies
      clamp_layer_idx()
      set_status("undo")
    end
  end
  if key_held(input.KEY_LCTRL) and key_pressed(input.KEY_Y) then
    local snap = lib.ring_redo(State.ring)
    if snap then
      State.level = snap
      State.dragging_ent = nil
      State.inspect_ent = nil
      clamp_layer_idx()
      set_status("redo")
    end
  end
  if key_pressed(input.KEY_N) then
    State.level = lib.new_level(LEVEL_W, LEVEL_H, TILESIZE, TILESET)
    State.layer_idx = 1
    commit()
    set_status("new blank level")
  end
  if key_pressed(input.KEY_ENTER) then
    save_level()
  end

  -- Toolbar + strip consume clicks first; clicks over a Slab window never
  -- leave the panel (0108 E2.7).
  local clicked = not over_panel and input.mouse_pressed(input.MOUSE_LEFT)
  local right_pressed = not over_panel and input.mouse_pressed(input.MOUSE_RIGHT)
  if handle_toolbar(mx, my, clicked) or my < TOOLBAR_H then
    return
  end

  -- Canvas work happens in world coords.
  local wx, wy = screen_to_world(mx, my)
  local tx = math.floor(wx / TILESIZE)
  local ty = math.floor(wy / TILESIZE)
  local layer = State.level.layers[State.layer_idx]
  local visible = lib.layer_visible(layer)

  if State.mode == "paint" and visible then
    -- SHIFT+drag = rectangle fill (0108 E2.6): press anchors the corner,
    -- the release fills with the brush (left) or erases (right).
    if key_held(input.KEY_LSHIFT) and input.mouse_pressed(input.MOUSE_LEFT) then
      State.rect_drag = { ax = tx, ay = ty, id = State.brush, btn = input.MOUSE_LEFT }
    elseif key_held(input.KEY_LSHIFT) and input.mouse_pressed(input.MOUSE_RIGHT) then
      State.rect_drag = { ax = tx, ay = ty, id = 0, btn = input.MOUSE_RIGHT }
    elseif State.rect_drag then
      if not input.mouse_held(State.rect_drag.btn) then
        local n = lib.fill_rect(layer, State.rect_drag.ax, State.rect_drag.ay, tx, ty,
          State.rect_drag.id)
        State.rect_drag = nil
        if n > 0 then
          commit()
          set_status("rect fill: " .. n .. " cells")
        end
      end
    else
      if input.mouse_pressed(input.MOUSE_LEFT) or input.mouse_pressed(input.MOUSE_RIGHT) then
        State.stroke_dirty = nil
      end
      if not over_panel and input.mouse_held(input.MOUSE_LEFT) then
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
      if not over_panel and input.mouse_held(input.MOUSE_RIGHT) and lib.tile_set(layer, tx, ty, 0) then
        State.stroke_dirty = true
      end
      -- One commit per stroke (on release): undo rewinds a whole drag, not
      -- one cell of it.
      if State.stroke_dirty and (input.mouse_released(input.MOUSE_LEFT) or input.mouse_released(input.MOUSE_RIGHT)) then
        State.stroke_dirty = nil
        commit()
      end
    end
  elseif State.mode == "erase" and visible then
    if input.mouse_pressed(input.MOUSE_LEFT) or input.mouse_pressed(input.MOUSE_RIGHT) then
      State.stroke_dirty = nil
    end
    if
      ((not over_panel and input.mouse_held(input.MOUSE_LEFT)) or (not over_panel and input.mouse_held(input.MOUSE_RIGHT)))
      and lib.tile_set(layer, tx, ty, 0)
    then
      State.stroke_dirty = true
    end
    if State.stroke_dirty and (input.mouse_released(input.MOUSE_LEFT) or input.mouse_released(input.MOUSE_RIGHT)) then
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
        if State.inspect_ent == hit then
          State.inspect_ent = nil
        end
        commit()
        set_status("deleted " .. hit.type)
      end
    end
  end

  -- INSP selects; the strip form does the editing.
  if State.mode == "insp" then
    if clicked then
      State.inspect_ent = lib.entity_at(State.level, wx, wy)
      if State.inspect_ent then
        set_status("inspecting " .. State.inspect_ent.type)
      else
        set_status("nothing under the cursor")
      end
    end
  end

  -- MOVE (and the ENT grab): the grabbed entity follows the mouse. The
  -- shared drag block below owns the release (and the drag commit), so this
  -- mode block only grabs and deletes.
  if State.mode == "move" then
    if clicked then
      State.dragging_ent = lib.entity_at(State.level, wx, wy)
    end
    if right_pressed then
      local hit = lib.entity_at(State.level, wx, wy)
      if hit then
        lib.remove_entity(State.level, hit)
        if State.inspect_ent == hit then
          State.inspect_ent = nil
        end
        commit()
        set_status("deleted " .. hit.type)
      end
    end
  end
  if State.dragging_ent and input.mouse_held(input.MOUSE_LEFT) then
    local before_x, before_y = State.dragging_ent.x, State.dragging_ent.y
    lib.move_entity(State.dragging_ent, wx, wy)
    if State.dragging_ent.x ~= before_x or State.dragging_ent.y ~= before_y then
      State.drag_dirty = true
    end
  elseif State.dragging_ent and not input.mouse_held(input.MOUSE_LEFT) then
    if State.drag_dirty then
      State.drag_dirty = nil
      commit()
    end
    State.dragging_ent = nil
  end
end

---Draws every non-empty cell of a tile layer through the sheet (zoom
---aware: world cell -> screen rect, sample rect stays 8px source space).
local function draw_layer_tiles(layer)
  -- Legacy JSON carries Weltmeister-style "tileset.png"; the registry
  -- keys the stem. Resolve once, then hit the image set through the stem
  -- or nothing on this layer draws.
  local iname = img_stem(layer.tilesetName)
  if not iname or not gfx.has_img(iname) then
    return
  end
  if not lib.layer_visible(layer) then
    return
  end
  local ts = cell_size()
  local x0 = math.floor(State.cam.x / TILESIZE)
  local y0 = math.floor(State.cam.y / TILESIZE)
  local x1 = math.min(layer.width - 1, x0 + math.ceil(usagi.GAME_W / State.zoom / TILESIZE))
  local y1 = math.min(layer.height - 1, y0 + math.ceil(usagi.GAME_H / State.zoom / TILESIZE))
  for ty = y0, y1 do
    for tx = x0, x1 do
      local t = lib.tile_get(layer, tx, ty)
      if t and t > 0 then
        local sx, sy = tile_src(t)
        -- img_sspr_ex for the scaled destination; tint 0 is the engine's
        -- palette-independent pure white (no tint), alpha 1 is opaque.
        gfx.img_sspr_ex(iname, sx, sy, TILESIZE, TILESIZE,
          math.floor(tx * TILESIZE - State.cam.x) * State.zoom,
          math.floor(ty * TILESIZE - State.cam.y) * State.zoom,
          ts, ts, false, false, 0, 0, 1)
      end
    end
  end
end

local function draw_collision_overlay()
  if not State.show_collision then return end
  local col = lib.layer_by_name(State.level, "collision")
  if not col then return end
  local ts = cell_size()
  local x0 = math.floor(State.cam.x / TILESIZE)
  local y0 = math.floor(State.cam.y / TILESIZE)
  local x1 = math.min(col.width - 1, x0 + math.ceil(usagi.GAME_W / State.zoom / TILESIZE))
  local y1 = math.min(col.height - 1, y0 + math.ceil(usagi.GAME_H / State.zoom / TILESIZE))
  for ty = y0, y1 do
    for tx = x0, x1 do
      -- The autotile-style outline (0108 E2.6): a dim fill plus bright
      -- lines on the OPEN edges, so a wall block reads as one shape.
      local edges = lib.collision_edges(col, tx, ty)
      if edges then
        local sx = (tx * TILESIZE - State.cam.x) * State.zoom
        local sy = (ty * TILESIZE - State.cam.y) * State.zoom
        gfx.rect_fill(sx, sy, ts, ts, gfx.COLOR_PINK, 0.25)
        if math.floor(edges / 1) % 2 >= 1 then
          gfx.line(sx, sy, sx + ts, sy, gfx.COLOR_PINK)
        end
        if math.floor(edges / 2) % 2 >= 1 then
          gfx.line(sx + ts, sy, sx + ts, sy + ts, gfx.COLOR_PINK)
        end
        if math.floor(edges / 4) % 2 >= 1 then
          gfx.line(sx, sy + ts, sx + ts, sy + ts, gfx.COLOR_PINK)
        end
        if math.floor(edges / 8) % 2 >= 1 then
          gfx.line(sx, sy, sx, sy + ts, gfx.COLOR_PINK)
        end
      end
    end
  end
end

local function draw_entities()
  for _, ent in ipairs(State.level.entities) do
    local x0, y0, x1, y1 = lib.entity_box(ent)
    if x0 then
      local sx, sy = world_to_screen(x0, y0)
      sx = math.floor(sx)
      sy = math.floor(sy)
      local w = math.max(1, math.floor((x1 - x0) * State.zoom))
      local h = math.max(1, math.floor((y1 - y0) * State.zoom))
      local col = (ent == State.dragging_ent) and gfx.COLOR_YELLOW or gfx.COLOR_GREEN
      gfx.rect(sx, sy, w, h, col)
      -- A center cross marks the CENTER coord the JSON stores.
      gfx.rect_fill(sx + math.floor(w / 2) - 1, sy + math.floor(h / 2) - 1, 2, 2, col)
      if State.mode == "ent" or State.mode == "move" then
        gfx.text(ent.type, sx, sy - 8, gfx.COLOR_WHITE)
      end
    else
      -- Unknown type: draw a marker box at the center coord.
      local mx0, my0 = world_to_screen(ent.x - 3, ent.y - 3)
      gfx.rect_fill(math.floor(mx0), math.floor(my0),
        6 * State.zoom, 6 * State.zoom, gfx.COLOR_ORANGE)
    end
  end
end

local function draw_grid()
  -- Grid lines at world tile boundaries; the screen step is the cell size.
  local ts = cell_size()
  local first_x = math.ceil(State.cam.x / TILESIZE) * TILESIZE
  local first_y = math.ceil(State.cam.y / TILESIZE) * TILESIZE
  for wx = first_x, State.cam.x + usagi.GAME_W / State.zoom, TILESIZE do
    local sx = math.floor((wx - State.cam.x) * State.zoom)
    gfx.rect_fill(sx, TOOLBAR_H, 1, STRIP_Y - TOOLBAR_H, gfx.COLOR_DARK_BLUE, 0.35)
  end
  for wy = first_y, State.cam.y + usagi.GAME_H / State.zoom, TILESIZE do
    local sy = math.floor((wy - State.cam.y) * State.zoom)
    if sy >= TOOLBAR_H and sy < STRIP_Y then
      gfx.rect_fill(0, sy, usagi.GAME_W, 1, gfx.COLOR_DARK_BLUE, 0.35)
    end
  end
end

local function draw_brush_strip()
  local total = sheet_total()
  for i = 1, STRIP_PAGE do
    local id = State.brush_page * STRIP_PAGE + i
    if id > total then
      break
    end
    local r = strip_rect(i)
    gfx.rect_fill(r.x - 1, r.y - 1, r.w + 2, r.h + 2,
      State.brush == id and gfx.COLOR_WHITE or gfx.COLOR_DARK_PURPLE)
    if gfx.has_img(TILESET) then
      local sx, sy = tile_src(id)
      gfx.img_sspr(TILESET, sx, sy, TILESIZE, TILESIZE, r.x, r.y)
    else
      gfx.text(tostring(id), r.x + 3, r.y + 3, gfx.COLOR_WHITE)
    end
  end
  local pages = math.ceil(total / STRIP_PAGE)
  -- Page arrows.
  for _, pg in ipairs({ { x = 122, label = "<" }, { x = 136, label = ">" } }) do
    gfx.rect_fill(pg.x, STRIP_Y + 2, 12, 12, gfx.COLOR_DARK_PURPLE)
    gfx.text(pg.label, pg.x + 4, STRIP_Y + 5, gfx.COLOR_WHITE)
  end
  gfx.text("brush " .. State.brush .. "  page " .. (State.brush_page + 1) .. "/" .. pages,
    152, STRIP_Y + 5, gfx.COLOR_LIGHT_GRAY)
end

-- === the Slab panels (0108 E2.7) ===

---The panels' buttons: Slab's upstream 75px MINWIDTH assumes desktop
---windows - at the game's 320px width they would fill half a panel - so
---every editor button passes an explicit W through this wrapper.
local function ed_button(label, w)
  return slab.Button(label, { W = w or 30 })
end

---Records the window being built (call inside its BeginWindow block) into
---the guard set. GetWindowPosition is the frame origin - the title bar sits
---INSIDE it - so the pad is border slop only; a bigger pad would eat the
---toolbar row the windows float over.
local function record_panel_rect()
  local x, y = slab.GetWindowPosition()
  local w, h = slab.GetWindowSize()
  panel_rects[#panel_rects + 1] = { x = x - 4, y = y - 4, w = w + 8, h = h + 8 }
end

---One inspector row: the field name (click = un-override back to the class
---value), then the kind's control - a text input for numbers (ENTER
---commits the exact value through field_set), a combo for enums, a
---checkbox for bools. The name draws selected while an explicit override
---exists; every commit lands in the undo ring at the call site.
local function draw_field_row(ent, field)
  local v, override = lib.field_value(ent, field)
  if slab.TextSelectable(field.key, { IsSelected = override }) then
    lib.field_reset(ent, field)
    commit()
    set_status(field.key .. " reset (class value)")
  end
  slab.SameLine()
  if field.kind == "enum" then
    if slab.BeginComboBox("f_" .. field.key, { Selected = tostring(v), W = 60 }) then
      for _, name in ipairs(field.values or {}) do
        if slab.MenuItem(name) then
          local stored = lib.field_set(ent, field, name)
          if stored ~= nil then
            commit()
            set_status(field.key .. " = " .. tostring(stored))
          end
        end
      end
      slab.EndComboBox()
    end
  elseif field.kind == "bool" then
    if slab.CheckBox(v == true, "", { Id = "f_" .. field.key }) then
      local stored = lib.field_step(ent, field, 1)
      commit()
      set_status(field.key .. " = " .. tostring(stored))
    end
  else
    -- The exact-entry path the hand-rolled strip never had: type the
    -- value, ENTER commits (clamped to min/max by field_set). While the
    -- input has focus Slab keeps the buffer and the editor's hotkeys stand
    -- down; unfocused, the buffer re-syncs to the effective value.
    if slab.Input("f_" .. field.key, {
        Text = tostring(v),
        NumbersOnly = true,
        ReturnOnText = false,
        MinNumber = field.min,
        MaxNumber = field.max,
        NoDrag = true, -- the stepper is the - / + buttons; a plain click
        -- must not nudge the value (Slab's drag-to-step fires on jitter)
        W = 44,
      }) then
      local stored = lib.field_set(ent, field, slab.GetInputText())
      if stored ~= nil then
        commit()
        set_status(field.key .. " = " .. tostring(stored))
      else
        set_status(field.key .. ": not a number")
      end
    end
  end
end

---The INSP tool's form: the selected entity's fragment fields, one row
---each (the window scrolls when a type publishes many), with delete and
---reset-all on the header. Without a selection, the window teaches the
---interaction.
local function draw_insp_window()
  local ent = State.inspect_ent
  local fields = ent and lib.fields_for(ent.type) or {}
  if slab.BeginWindow("ed_insp", {
      Title = ent and ("Inspect " .. ent.type) or "Inspector",
      X = 168, Y = 20, AutoSizeWindow = false, W = 146, H = 158,
    }) then
    record_panel_rect()
    if not ent then
      slab.Text("click an entity to")
      slab.Text("edit its fields")
      slab.EndWindow()
      return
    end
    if ed_button("delete", 52) then
      lib.remove_entity(State.level, ent)
      commit()
      State.inspect_ent = nil
      set_status("deleted " .. ent.type)
      slab.EndWindow()
      return
    end
    slab.SameLine()
    if ed_button("reset all", 64) then
      for _, field in ipairs(fields) do
        lib.field_reset(ent, field)
      end
      commit()
      set_status("all fields reset (class values)")
    end
    slab.Separator()
    if #fields == 0 then
      slab.Text("no fields - extend")
      slab.Text("editor_lib.ENTITY_FIELDS")
    else
      for _, field in ipairs(fields) do
        draw_field_row(ent, field)
      end
    end
    slab.EndWindow()
  end
end

---The LAYER tool's form: one row per layer (topmost last, matching the
---draw order) with a visibility checkbox and the name (click = make
---active), then ADD/DEL/UP/DN and the W/H map-resize steppers. Collision
---and the last layer stay protected - lib refuses and the status shows it.
local function draw_layers_window()
  if slab.BeginWindow("ed_layers", {
      Title = "Layers", X = 170, Y = 20, AutoSizeWindow = false, W = 146, H = 158,
    }) then
    record_panel_rect()
    for i, l in ipairs(State.level.layers) do
      local vis = lib.layer_visible(l)
      -- Name first, checkbox after: the selected-name highlight fill draws
      -- over a leading checkbox (painter's order - TextSelectable's bg is
      -- later in the frame's command queue).
      if slab.TextSelectable(tostring(l.name), { IsSelected = i == State.layer_idx }) then
        State.layer_idx = i
        set_status("layer " .. i .. ": " .. tostring(l.name))
      end
      slab.SameLine()
      if slab.CheckBox(vis, "", { Id = "vis_" .. tostring(i) }) then
        lib.set_layer_visible(l, not vis)
        commit()
        set_status("layer " .. tostring(l.name) .. (vis and " hidden" or " shown"))
      end
    end
    slab.Separator()
    if ed_button("ADD") then add_layer() end
    slab.SameLine()
    if ed_button("DEL") then remove_layer() end
    if ed_button("UP") then reorder_layer(-1) end
    slab.SameLine()
    if ed_button("DN") then reorder_layer(1) end
    slab.Separator()
    slab.Text("map resize")
    if ed_button("W-") then resize_map(-4, 0) end
    slab.SameLine()
    if ed_button("W+") then resize_map(4, 0) end
    if ed_button("H-") then resize_map(0, -4) end
    slab.SameLine()
    if ed_button("H+") then resize_map(0, 4) end
    slab.EndWindow()
  end
end

---The ENT tool's palette: one selectable row per registered class.
local function draw_palette_window()
  if slab.BeginWindow("ed_ent", {
      Title = "Entities", X = 6, Y = 20, AutoSizeWindow = false, W = 92, H = 64,
    }) then
    record_panel_rect()
    for _, name in ipairs(lib.ENTITY_PALETTE) do
      if slab.TextSelectable(name, { IsSelected = State.ent_type == name }) then
        State.ent_type = name
        set_status("entity: " .. name)
      end
    end
    slab.EndWindow()
  end
end

---Draws the mode's Slab panel (if any). Runs at the end of _draw, before
---slab.Draw's flush; the window rects land in the guard set _update reads.
local function draw_slab_panels()
  panel_rects = {}
  if State.mode == "ent" then
    draw_palette_window()
  elseif State.mode == "layer" then
    draw_layers_window()
  elseif State.mode == "insp" then
    draw_insp_window()
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  for _, layer in ipairs(State.level.layers) do
    draw_layer_tiles(layer)
  end
  draw_collision_overlay()
  draw_grid()
  draw_entities()

  -- Mouse cell highlight (world coords under the cursor).
  local mx, my = input.mouse()
  if my >= TOOLBAR_H and my < STRIP_Y then
    local wx, wy = screen_to_world(mx, my)
    local tx = math.floor(wx / TILESIZE)
    local ty = math.floor(wy / TILESIZE)
    local ts = cell_size()
    if State.rect_drag then
      -- The rectangle fill's live preview: outline the pending rect.
      local ax = math.min(State.rect_drag.ax, tx)
      local ay = math.min(State.rect_drag.ay, ty)
      local bx = math.max(State.rect_drag.ax, tx)
      local by = math.max(State.rect_drag.ay, ty)
      gfx.rect((ax * TILESIZE - State.cam.x) * State.zoom,
        (ay * TILESIZE - State.cam.y) * State.zoom,
        (bx - ax + 1) * ts, (by - ay + 1) * ts, gfx.COLOR_YELLOW)
    else
      gfx.rect((tx * TILESIZE - State.cam.x) * State.zoom,
        (ty * TILESIZE - State.cam.y) * State.zoom, ts, ts, gfx.COLOR_WHITE)
    end
  end

  -- Toolbar.
  gfx.rect_fill(0, 0, usagi.GAME_W, TOOLBAR_H, gfx.COLOR_DARK_BLUE)
  for _, r in ipairs(tool_rects()) do
    local active = (r.kind == "mode" and State.mode == r.mode)
    gfx.rect_fill(r.x, r.y, r.w, r.h, active and gfx.COLOR_GREEN or gfx.COLOR_DARK_PURPLE)
    gfx.text(r.label, r.x + 2, r.y + 3, active and gfx.COLOR_BLACK or gfx.COLOR_WHITE)
  end

  -- Bottom strip: brush tiles for PAINT/ERASE, tool hints elsewhere (the
  -- ENT/LAYER/INSP forms live in the Slab windows above - 0108 E2.7).
  gfx.rect_fill(0, STRIP_Y, usagi.GAME_W, usagi.GAME_H - STRIP_Y, gfx.COLOR_DARK_BLUE)
  if State.mode == "ent" then
    gfx.text("palette panel - click: place, mouse 2: delete",
      4, STRIP_Y - 9, gfx.COLOR_LIGHT_GRAY)
  elseif State.mode == "layer" then
    gfx.text("layers in the panel - [ ] cycle, V visibility",
      4, STRIP_Y - 9, gfx.COLOR_LIGHT_GRAY)
  elseif State.mode == "insp" then
    gfx.text("inspector panel - click an entity, ENTER commits",
      4, STRIP_Y - 9, gfx.COLOR_LIGHT_GRAY)
  else
    draw_brush_strip()
  end

  -- Status line + coords readout.
  if State.status_t > 0 then
    gfx.text(State.status, 4, TOOLBAR_H + 2, gfx.COLOR_YELLOW)
  end
  local wx, wy = screen_to_world(mx, my)
  gfx.text(math.floor(wx) .. "," .. math.floor(wy)
    .. (State.zoom > 1 and ("  " .. State.zoom .. "x") or ""),
    usagi.GAME_W - 48, TOOLBAR_H + 2, gfx.COLOR_LIGHT_GRAY)
  gfx.text("[editor] 1..6 tools - ENTER save - CTRL+Z undo",
    4, usagi.GAME_H - 10, gfx.COLOR_LIGHT_GRAY)

  -- The E2.7 Slab panels draw LAST: the overlay above the editor's own
  -- picture. The widget calls record their window rects for _update's
  -- guards, then Slab flushes, then the bridge clears its frame state.
  draw_slab_panels()
  slab.Draw()
  love.reset_frame()
end
