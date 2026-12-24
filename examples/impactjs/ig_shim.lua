-- ig_shim.lua (v2.0 - the ECS re-home, docs/0105 + docs/0107)
--
-- The ImpactJS compatibility layer on Usagi Engine. Keeps Impact's API
-- NAMES and SEMANTICS, not JS syntax: games port by translating method
-- bodies to Lua while the ig.* surface stays put.
--
-- v2.0: entity STATE and MEMBERSHIP live in the engine-shipped ECS
-- (the `evolved` global, docs/0107). Every ig.Entity instance is a FACADE
-- over a real evolved entity: pos/vel/accel/maxVel/friction/size/offset/
-- last/flip are fragment-backed (self.pos.x reads and writes the
-- pos_x/pos_y fragments), scalars (health, gravityFactor, bounciness,
-- type, checkAgainst, collides, standing) are fragments too, and the
-- facade links to the world through a table component. ig.Game iterates
-- the world through evolved.execute on an include query; spawn/remove
-- defer to the end of the step (structural changes never happen mid-
-- iteration). Ported classes stay OOP-shaped (extend, per-method parent,
-- per-instance update methods) - the 0107 translation keeps the Impact
-- ergonomics and swaps the storage under them.
--
-- Still real ports: ig.Class (per-method parent binding + the deep-copy
-- of object defaults), ig.Game (spawn/remove, level load), ig.Entity
-- (the integrator + tile trace), ig.CollisionMap, ig.BackgroundMap,
-- ig.AnimationSheet + ig.Animation, ig.Input (Impact action strings over
-- usagi input), ig.Timer, ig.Image, ig.Sound/ig.Music, ig.Font
-- (approximate; the bitmap-metrics loader ships separately). Accepted
-- no-ops: ig.module/ig.requires/ig.defines module headers.
--
-- Layering: this file touches ONLY the usagi Lua surface (gfx, input, sfx,
-- music, camera, usagi) plus the engine-shipped `evolved` global - no
-- engine internals - so it stays a pure-Lua shim.

local ig = {}

-- === ig.global ===
-- Impact games reach the host environment through ig.global (the window
-- object on the web). The engine's global table is the honest equivalent.
ig.global = _G

-- === ig.Class ===
--
-- Impact's inheritance: extend to subclass, inject to mutate, and
-- self.parent(...) inside an overridden method calls the super's same
-- method. The mechanism IS Impact's: every method is wrapped so `parent`
-- points at the superclass's method for the duration of the call (which
-- chains through nested levels). Object-valued prototype defaults are
-- DEEP-COPIED per instance at construction - sharing a def's `size` table
-- across entities would be the classic porting trap.

ig.initializing = false

-- The base class. extend/inject are PER-CLASS CLOSURES (each created class
-- carries its own, bound to itself) because Lua's dot-call passes no self:
-- `MyGame = ig.Game.extend({...})` must inherit from ig.Game's prototype,
-- which only works if extend knows WHICH class it was called on. JS gets
-- this for free (`this` binds per constructor); Lua needs the capture.
local Class = {}
ig.Class = Class

local function fn_wrap(name, fn, super_fn)
  return function(self, ...)
    local tmp = self.parent
    if super_fn then
      -- `self.parent(x)` must pass self implicitly, like JS's this.parent:
      -- a callable that binds the receiver. (Colon-call spellings work too.)
      self.parent = setmetatable({ obj = self },
        { __call = function(t, ...) return super_fn(t.obj, ...) end })
    else
      self.parent = nil
    end
    local a, b, c, d, e = fn(self, ...)
    self.parent = tmp
    return a, b, c, d, e
  end
end

local function deep_copy(v)
  if type(v) ~= "table" then return v end
  local out = {}
  for k, val in pairs(v) do out[k] = deep_copy(val) end
  return out
end

local function build_prototype(def, super_proto)
  local proto = {}
  if super_proto then
    setmetatable(proto, { __index = super_proto })
  end
  if def then
    for k, v in pairs(def) do
      if type(v) == "function" then
        proto[k] = fn_wrap(k, v, super_proto and super_proto[k])
      else
        proto[k] = v
      end
    end
  end
  return proto
end

-- Object-valued defaults along the whole chain get per-instance copies
-- (Impact's constructor does this walk too) - otherwise a def's `size`
-- table would be SHARED across every entity, the classic porting trap.
local function clone_object_defaults(proto, obj)
  if proto then
    clone_object_defaults(getmetatable(proto) and getmetatable(proto).__index, obj)
    for k, v in pairs(proto) do
      if type(v) == "table" then
        obj[k] = deep_copy(v)
      end
    end
  end
end

-- The shared subclass factory: `super` is the class being extended.
-- Entity classes (extending ig.Entity, flagged on their prototype) get the
-- FACADE construction path: the instance binds to a fresh evolved entity
-- before init runs, so fragment-backed state is writable from the first
-- line of init. Everything else keeps the plain construction path.
local function extend_from(super, def)
  local proto = build_prototype(def, super.prototype)
  local is_entity = (super == ig.Entity)
    or (super.prototype and super.prototype._ig_is_entity == true)
    or (def and def._ig_is_entity == true)
  if is_entity then
    proto._ig_is_entity = true
  end
  local cls
  cls = setmetatable({}, {
    __call = function(_, ...)
      if ig.initializing then
        return setmetatable({}, { __index = proto })
      end
      local obj
      if is_entity then
        obj = ig.make_entity_facade(proto)
      else
        obj = setmetatable({}, { __index = proto })
        rawset(obj, "_proto", proto)
      end
      if obj.staticInstantiate then
        local s = obj:staticInstantiate(...)
        if s then return s end
      end
      clone_object_defaults(proto, obj)
      if obj.init then
        obj:init(...)
      end
      return obj
    end,
  })
  cls.prototype = proto
  -- Per-class closures so the NEXT extend/inject binds to THIS class.
  cls.extend = function(subdef) return extend_from(cls, subdef) end
  cls.inject = function(subdef)
    for k, v in pairs(subdef) do
      if type(v) == "function" then
        proto[k] = fn_wrap(k, v, proto[k])
      else
        proto[k] = v
      end
    end
  end
  cls.classType = function() return (def and def._igName) or "Class" end
  return cls
end

Class.prototype = {}
Class.prototype.classType = function(self) return "Class" end
Class.extend = function(def) return extend_from(Class, def) end
Class.inject = function(def)
  for k, v in pairs(def) do
    if type(v) == "function" then
      Class.prototype[k] = fn_wrap(k, v, Class.prototype[k])
    else
      Class.prototype[k] = v
    end
  end
end
Class.prototype.classType = function(self) return "Class" end

-- Module headers: accepted as no-ops so copy-pasted `ig.module(...)` heads
-- from ported files never crash (docs/0105 gap list).
function ig.module(_name)
  return {
    requires = function() return {} end,
    defines = function(fn)
      if fn then fn() end
    end,
  }
end

-- === ig.Timer ===
--
-- Impact's timer: `add(dt)` accumulates while unpaused; a positive target
-- clamps and auto-pauses at it. All timers step from ig.step.

ig.Timer = Class.extend({
  targetDelta = 0,
  init = function(self, seconds)
    self.target = seconds or 0
    self.last = 0
    self.paused = false
    ig.Timer.timers[#ig.Timer.timers + 1] = self
  end,
  reset = function(self)
    self.last = 0
    self.paused = false
    return self
  end,
  set = function(self, seconds)
    self.target = seconds or self.target
    return self
  end,
  add = function(self, delta)
    if not self.paused then
      self.last = self.last + delta
      if self.target > 0 and self.last > self.target then
        self.last = self.target
        self.paused = true
      end
    end
    return self.last
  end,
})

ig.Timer.timers = {}

function ig.Timer.step_all(dt)
  for _, t in ipairs(ig.Timer.timers) do
    t:add(dt)
  end
end

-- === ig.Image ===
--
-- Named images on usagi live at `sprites/<name>.png` and load through
-- gfx.img; ig.Image("media/foo.png") strips Impact's media/ root and the
-- extension, resolving the same file by its flat name.

ig.Image = Class.extend({
  init = function(self, path)
    self.path = path
    self.name = tostring(path):match("([^/]+)%.[^.]+$") or tostring(path)
    self.loaded = gfx.has_img(self.name)
    if self.loaded then
      self.width, self.height = gfx.img_size(self.name)
    else
      self.width, self.height = 0, 0
    end
  end,
  draw = function(self, x, y, alpha)
    gfx.img(self.name, math.floor(x or 0), math.floor(y or 0), alpha or 1)
  end,
})

-- === ig.Font ===
--
-- REAL bitmap-font metrics (Phase E3 / docs/0106 P3): Impact's font format
-- - row 0 holds marker pixels at each glyph's first column (charset order
-- from ASCII 32), a glyph's width is the distance to the next marker, and
-- the font height is the image height minus the marker row. init scans the
-- marker row through gfx.get_img_px; draw crops glyphs through
-- gfx.img_sspr. widthOf is exact, so ported text layout holds.
-- The scan factors into ig.font_metrics (pure, headless-tested); the demo
-- ships sprites/font_default.png (baked from the same Silver.ttf the
-- custom_font demo uses - see scripts/gen_ig_font.py).

function ig.font_metrics(image_w, image_h, row0_alpha)
  local markers = {}
  for x = 1, image_w do
    if (row0_alpha[x] or 0) > 127 then
      markers[#markers + 1] = x - 1
    end
  end
  local widthMap = {}
  local markerX = {}
  local pen = 0
  for i = 1, #markers do
    markerX[i] = markers[i]
    pen = markers[i]
    local stop = (markers[i + 1] and (markers[i + 1] - 1)) or (image_w - 1)
    widthMap[i] = stop - pen
  end
  return { widthMap = widthMap, markerX = markerX, height = image_h - 1 }
end

ig.Font = Class.extend({
  ALIGN = { LEFT = 0, RIGHT = 1, CENTER = 2 },
  letterspacing = 1,
  firstChar = 32,
  init = function(self, path)
    self.path = path
    self.name = tostring(path):match("([^/]+)%.[^.]+$") or tostring(path)
    if not gfx.has_img(self.name) then
      error("ig.Font: no image '" .. self.name
        .. "' (drop the bake under sprites/)")
    end
    self.width, self.img_height = gfx.img_size(self.name)
    local row0 = {}
    for x = 0, self.width - 1 do
      -- get_img_px returns (r, g, b, PALETTE_SLOT) and all nils for a fully
      -- transparent pixel - there is NO alpha in the contract. The old code
      -- read the slot as alpha: every slot is small (< 128), so the marker
      -- test `> 127` failed everywhere and the width map came out empty -
      -- every ig.Font:draw silently cropped to zero glyphs (the demo's
      -- missing score text). A marker is any OPAQUE pixel (the bake stamps
      -- row 0 with solid ink), so presence is the alpha signal here.
      local r = gfx.get_img_px(self.name, x, 0)
      row0[x + 1] = (r ~= nil) and 255 or 0
    end
    local m = ig.font_metrics(self.width, self.img_height, row0)
    self.widthMap = m.widthMap
    self.markerX = m.markerX
    self.height = m.height
  end,
  -- Exact advance: per-glyph widths from the bake + Impact's spacing.
  widthForLine = function(self, text)
    text = tostring(text or "")
    local total = 0
    for i = 1, #text do
      local idx = string.byte(text, i) - self.firstChar + 1
      total = total + (self.widthMap[idx] or 0)
      if i > 1 then
        total = total + self.letterspacing
      end
    end
    return total
  end,
  widthOf = function(self, text)
    return self:widthForLine(text)
  end,
  draw = function(self, text, x, y, align, alpha)
    text = tostring(text or "")
    x = math.floor(x or 0)
    y = math.floor(y or 0)
    if align == self.ALIGN.RIGHT then
      x = x - self:widthForLine(text)
    elseif align == self.ALIGN.CENTER then
      x = x - math.floor(self:widthForLine(text) / 2)
    end
    local pen = x
    for i = 1, #text do
      local code = string.byte(text, i)
      local idx = code - self.firstChar + 1
      local w = self.widthMap[idx]
      local mx = self.markerX[idx]
      if code ~= 32 and w and w > 0 and mx then
        gfx.img_sspr(self.name, mx, 1, w, self.height, pen, y, alpha or 1)
      end
      pen = pen + (w or 0) + self.letterspacing
    end
  end,
})

-- === ig.Sound / ig.Music ===

ig.Sound = Class.extend({
  init = function(self, path)
    -- sfx names are extensionless under sfx/: "media/sound.wav" -> "sound".
    self.name = tostring(path):match("([^/]+)%.[^.]+$") or tostring(path)
  end,
  play = function(self, volume)
    if volume and volume ~= 1 then
      sfx.play_ex(self.name, volume, 1, 0)
    else
      sfx.play(self.name)
    end
    return self
  end,
  stop = function(self)
    sfx.stop(self.name)
    return self
  end,
})

ig.Music = Class.extend({
  init = function(self, path)
    self.name = tostring(path):match("([^/]+)%.[^.]+$") or tostring(path)
  end,
  play = function(self, loop)
    if loop then
      music.loop(self.name)
    else
      music.play(self.name)
    end
  end,
  stop = function(self)
    music.stop()
  end,
})

-- === ig.AnimationSheet + ig.Animation ===
--
-- Real port of Impact's per-entity animation objects: a frame sequence
-- with a per-frame time, loop or one-shot, flip on draw. Entities own
-- their animations and call anim:update() from their update() - exactly
-- Impact's contract (NOT usagi.anim's auto registry; ported entities keep
-- their ownership).

ig.AnimationSheet = Class.extend({
  init = function(self, path, frameW, frameH)
    self.image = ig.Image(path)
    self.frameW = frameW or 16
    self.frameH = frameH or 16
  end,
  -- Impact's frame ids are 0-based, row-major (row = id / cols).
  get_frame_rect = function(self, frame)
    local cols = math.max(1, math.floor(self.image.width / self.frameW))
    local col = frame % cols
    local row = math.floor(frame / cols)
    return col * self.frameW, row * self.frameH
  end,
  draw = function(self, frame, x, y, flip_x, flip_y)
    local sx, sy = self:get_frame_rect(frame)
    -- gfx.img_sspr has EIGHT slots and the 8th is the trailing ALPHA
    -- (Option<f32>) - not flips. The old `flip_x and 1 or 0` here fed the
    -- alpha: facing right (flip_x false) drew the whole sprite at alpha 0,
    -- the "player vanishes the moment it moves" report. img_sspr_ex is the
    -- real flip path: flips as booleans (negative source rect), dest
    -- size, rotation, palette tint, alpha - all explicit. Tint 0 (white)
    -- with alpha 1 matches the plain img_sspr default exactly.
    gfx.img_sspr_ex(self.image.name, sx, sy, self.frameW, self.frameH,
      math.floor(x), math.floor(y), self.frameW, self.frameH,
      flip_x == true, flip_y == true, 0, 0, 1)
  end,
})

ig.Animation = Class.extend({
  init = function(self, sheet, frameTime, sequence, stop)
    self.sheet = sheet
    self.frameTime = frameTime or 0.06
    self.sequence = sequence or { 0 }
    self.stop = stop == true -- one-shot when true
    self.time = 0
    self:rewind()
  end,
  rewind = function(self)
    self.time = 0
    self.frameIndex = 1
    self.loopCount = 0
    self.currentFrame = self.sequence[1]
  end,
  update = function(self)
    local frameCount = #self.sequence
    if frameCount > 1 then
      self.time = self.time + (ig.system.tick or 0)
      local idx = math.floor(self.time / self.frameTime) + 1
      if idx > frameCount then
        if self.stop then
          idx = frameCount
        else
          idx = ((idx - 1) % frameCount) + 1
          self.loopCount = self.loopCount + 1
          self.time = 0
        end
      end
      self.frameIndex = idx
      self.currentFrame = self.sequence[idx]
    end
  end,
  draw = function(self, x, y, flip_x, flip_y)
    self.sheet:draw(self.currentFrame, x, y, flip_x, flip_y)
  end,
  gotoFrame = function(self, f)
    self.frameIndex = math.max(1, math.min(f, #self.sequence))
    self.currentFrame = self.sequence[self.frameIndex]
    self.time = 0
  end,
})

-- === ig.Input ===
--
-- Impact's action strings bind over usagi's input. One instance (ig.input,
-- created in ig.boot); KEY_* constants keep Impact's names. Mouse actions
-- ('mouse1'/'mouse2'/'mouse3') bind through the same bind() call.

ig.Input = Class.extend({
  init = function(self)
    self.bindings = {}      -- [usagi_key_code] = { action, ... }
    self.actions = {}
    self.pad_bindings = {}  -- [input.BTNx] = { action, ... } (the shim-side
                            -- bridge for the engine's FIXED 11-action mask:
                            -- pad_action maps a fixed pad action to Impact's
                            -- action strings; the engine surface stays as is)
  end,
  bind = function(self, key, action)
    if type(key) == "table" then
      for _, k in ipairs(key) do self:bind(k, action) end
      return
    end
    self.bindings[key] = self.bindings[key] or {}
    table.insert(self.bindings[key], action)
    self.actions[action] = true
  end,
  pad_action = function(self, btn, action)
    self.pad_bindings[btn] = self.pad_bindings[btn] or {}
    table.insert(self.pad_bindings[btn], action)
    self.actions[action] = true
  end,
  unbind = function(self, key, action)
    local list = self.bindings[key]
    if not list then return end
    for i = #list, 1, -1 do
      if not action or list[i] == action then table.remove(list, i) end
    end
  end,
  unbindAll = function(self)
    self.bindings = {}
    self.actions = {}
  end,
  state = function(self, action)
    if action == "mouse1" then return input.mouse_held(input.MOUSE_LEFT) end
    if action == "mouse2" then return input.mouse_held(input.MOUSE_RIGHT) end
    if action == "mouse3" then return input.mouse_held(input.MOUSE_MIDDLE) end
    for key, list in pairs(self.bindings) do
      if type(key) == "number" and input.key_held(key) then
        for _, a in ipairs(list) do
          if a == action then return true end
        end
      end
    end
    for btn, list in pairs(self.pad_bindings) do
      if input.held(btn) then
        for _, a in ipairs(list) do
          if a == action then return true end
        end
      end
    end
    return false
  end,
  pressed = function(self, action)
    if action == "mouse1" then return input.mouse_pressed(input.MOUSE_LEFT) end
    for key, list in pairs(self.bindings) do
      if type(key) == "number" and input.key_pressed(key) then
        for _, a in ipairs(list) do
          if a == action then return true end
        end
      end
    end
    for btn, list in pairs(self.pad_bindings) do
      if input.pressed(btn) then
        for _, a in ipairs(list) do
          if a == action then return true end
        end
      end
    end
    return false
  end,
  released = function(self, action)
    for key, list in pairs(self.bindings) do
      if type(key) == "number" and input.key_released(key) then
        for _, a in ipairs(list) do
          if a == action then return true end
        end
      end
    end
    for btn, list in pairs(self.pad_bindings) do
      if input.released(btn) then
        for _, a in ipairs(list) do
          if a == action then return true end
        end
      end
    end
    return false
  end,
  mouse = function(self)
    return input.mouse()
  end,
})

ig.Input.KEY = {
  MOUSE1 = "mouse1", MOUSE2 = "mouse2", MOUSE3 = "mouse3",
  UP_ARROW = input.KEY_UP, DOWN_ARROW = input.KEY_DOWN,
  LEFT_ARROW = input.KEY_LEFT, RIGHT_ARROW = input.KEY_RIGHT,
  SPACE = input.KEY_SPACE, ENTER = input.KEY_ENTER,
  SHIFT = input.KEY_LSHIFT, CTRL = input.KEY_LCTRL, ALT = input.KEY_LALT,
  TAB = input.KEY_TAB, ESC = input.KEY_ESCAPE,
  BACKSPACE = input.KEY_BACKSPACE, DELETE = input.KEY_DELETE,
  _0 = input.KEY_0, _1 = input.KEY_1, _2 = input.KEY_2, _3 = input.KEY_3,
  _4 = input.KEY_4, _5 = input.KEY_5, _6 = input.KEY_6, _7 = input.KEY_7,
  _8 = input.KEY_8, _9 = input.KEY_9,
  A = input.KEY_A, B = input.KEY_B, C = input.KEY_C, D = input.KEY_D,
  E = input.KEY_E, F = input.KEY_F, G = input.KEY_G, H = input.KEY_H,
  I = input.KEY_I, J = input.KEY_J, K = input.KEY_K, L = input.KEY_L,
  M = input.KEY_M, N = input.KEY_N, O = input.KEY_O, P = input.KEY_P,
  Q = input.KEY_Q, R = input.KEY_R, S = input.KEY_S, T = input.KEY_T,
  U = input.KEY_U, V = input.KEY_V, W = input.KEY_W, X = input.KEY_X,
  Y = input.KEY_Y, Z = input.KEY_Z,
  Z_KEY = input.KEY_Z, X_KEY = input.KEY_X, C_KEY = input.KEY_C,
  MINUS = input.KEY_MINUS, EQUAL = input.KEY_EQUAL,
  F1 = input.KEY_F1, F2 = input.KEY_F2, F3 = input.KEY_F3, F4 = input.KEY_F4,
}

-- === ig.Map / ig.CollisionMap / ig.BackgroundMap ===

ig.Map = Class.extend({
  init = function(self, tilesize)
    self.tilesize = tilesize or 8
    self.width = 0
    self.height = 0
    self.data = {}
  end,
})

ig.CollisionMap = ig.Map.extend({
  -- Impact's trace: move (px, py) by (vx, vy) with the half-extents
  -- (sx, sy); returns the resolved pos and which axes were blocked.
  -- Axis-separated AABB vs solid tiles; solid = any non-zero tile.
  trace = function(self, px, py, vx, vy, sx, sy)
    px, py, sx, sy = px or 0, py or 0, sx or 0, sy or 0
    local result = { pos = { x = px, y = py }, collision = { x = false, y = false } }
    -- X axis, sub-tile steps.
    local steps = math.ceil(math.abs(vx) / self.tilesize) + 1
    local dx = vx / steps
    for _ = 1, steps do
      local nx = px + dx
      local tx0 = math.floor((nx - sx) / self.tilesize)
      local tx1 = math.floor((nx + sx - 1) / self.tilesize)
      local ty0 = math.floor((py - sy) / self.tilesize)
      local ty1 = math.floor((py + sy - 1) / self.tilesize)
      local hit = false
      for ty = ty0, ty1 do
        if self:is_solid(tx0, ty) or self:is_solid(tx1, ty) then
          hit = true
          break
        end
      end
      if hit then
        result.collision.x = true
        break
      end
      px = nx
    end
    -- Y axis.
    steps = math.ceil(math.abs(vy) / self.tilesize) + 1
    local dy = vy / steps
    for _ = 1, steps do
      local ny = py + dy
      local tx0 = math.floor((px - sx) / self.tilesize)
      local tx1 = math.floor((px + sx - 1) / self.tilesize)
      local ty0 = math.floor((ny - sy) / self.tilesize)
      local ty1 = math.floor((ny + sy - 1) / self.tilesize)
      local hit = false
      for tx = tx0, tx1 do
        if self:is_solid(tx, ty0) or self:is_solid(tx, ty1) then
          hit = true
          break
        end
      end
      if hit then
        result.collision.y = true
        break
      end
      py = ny
    end
    result.pos.x, result.pos.y = px, py
    return result
  end,
  is_solid = function(self, tx, ty)
    if tx < 0 or ty < 0 or tx >= self.width or ty >= self.height then
      return true -- outside the map is solid
    end
    local row = self.data[ty + 1]
    return (row and row[tx + 1] or 0) ~= 0
  end,
})

ig.BackgroundMap = ig.Map.extend({
  init = function(self, tilesize)
    self.parent(tilesize or 8)
    self.tilesetName = nil
    self.tileset = nil
    self.foreground = false
    self.distance = 1
    self.scroll = { x = 0, y = 0 }
  end,
  setTileset = function(self, tilesetImage)
    self.tileset = tilesetImage
  end,
  draw = function(self)
    if not self.tileset then return end
    local ts = self.tilesize
    local cols = math.max(1, math.floor(self.tileset.width / ts))
    local cam_x = (ig.game and ig.game.screen_offset_x or 0)
    local cam_y = (ig.game and ig.game.screen_offset_y or 0)
    local x0 = math.max(0, math.floor(cam_x / ts))
    local y0 = math.max(0, math.floor(cam_y / ts))
    local x1 = math.min(self.width - 1, math.floor((cam_x + usagi.GAME_W) / ts))
    local y1 = math.min(self.height - 1, math.floor((cam_y + usagi.GAME_H) / ts))
    for ty = y0, y1 do
      local row = self.data[ty + 1]
      if row then
        for tx = x0, x1 do
          local t = row[tx + 1]
          if t and t > 0 then
            local frame = t - 1 -- Weltmeister ids are 1-based, 0 = empty
            local col = frame % cols
            local row_i = math.floor(frame / cols)
            gfx.img_sspr(self.tileset.name, col * ts, row_i * ts, ts, ts,
              tx * ts, ty * ts)
          end
        end
      end
    end
  end,
})

-- === ig.Entity (the ECS facade) ===
--
-- The Impact entity contract, re-homed on the engine-shipped ECS
-- (docs/0107): every instance is a FACADE over a real evolved entity.
-- State fragments (pos/vel/size/... as scalars, the 0107 translation) live
-- in the world; `self.pos.x` and friends read/write them through bound
-- proxy tables, so ported method bodies are unchanged line for line.
-- Behavior stays per-instance (Impact semantics); membership, queries, and
-- the data behind them are the ECS's.

local E = evolved

-- The shim's fragment registry, one set per VM load (ig_shim is required
-- once per VM; F5 rebuilds both the world and these ids together).
local F = {}
do
  local names = {
    "pos_x", "pos_y", "vel_x", "vel_y",
    "accel_x", "accel_y", "max_vel_x", "max_vel_y",
    "friction_x", "friction_y", "size_x", "size_y",
    "offset_x", "offset_y", "last_x", "last_y",
    "flip_x", "flip_y",
    "health", "gravity_factor", "bounciness", "standing",
    "type", "check_against", "collides",
    "living", "facade",
  }
  local ids = { E.id(#names) }
  for i, name in ipairs(names) do
    F[name] = ids[i]
  end
end
ig.fragments = F

-- Facade-facing state maps: Lua keys -> fragment pairs / scalar fragments.
local AXIS_FRAGS = {
  pos = { x = F.pos_x, y = F.pos_y },
  vel = { x = F.vel_x, y = F.vel_y },
  accel = { x = F.accel_x, y = F.accel_y },
  maxVel = { x = F.max_vel_x, y = F.max_vel_y },
  friction = { x = F.friction_x, y = F.friction_y },
  size = { x = F.size_x, y = F.size_y },
  offset = { x = F.offset_x, y = F.offset_y },
  last = { x = F.last_x, y = F.last_y },
  flip = { x = F.flip_x, y = F.flip_y },
}
local SCALAR_FRAGS = {
  health = F.health,
  gravityFactor = F.gravity_factor,
  bounciness = F.bounciness,
  standing = F.standing,
  type = F.type,
  checkAgainst = F.check_against,
  collides = F.collides,
}
-- Prototype-chain defaults for the scalars, so every read hits the ECS.
local SCALAR_DEFAULTS = {
  health = 10, gravityFactor = 1, bounciness = 0,
  standing = false, type = 0, checkAgainst = 0, collides = 0,
}

-- One axis proxy per (facade, key): `self.pos.x` becomes an evolved
-- get/set on the pair's fragments. Cached on the facade, so a hot loop
-- holds one proxy table and crosses into the world per access.
local proxy_mt = {
  __index = function(t, k)
    if k == "x" then return E.get(t._ev, t._fx) end
    if k == "y" then return E.get(t._ev, t._fy) end
    if k == "z" then return rawget(t, "_z") or 0 end
    return nil
  end,
  __newindex = function(t, k, v)
    if k == "x" then E.set(t._ev, t._fx, v) return end
    if k == "y" then E.set(t._ev, t._fy, v) return end
    if k == "z" then
      -- Impact's z is a draw-order hint, not a physics fragment: it lives
      -- on the proxy (per entity, survives via the facade), never the ECS.
      -- rawset/rawget: the proxy's own metatable must not intercept the
      -- hint slot's storage (a plain indexed write would re-enter here).
      rawset(t, "_z", v)
      return
    end
  end,
}

local entity_facade_mt

function ig.make_entity_facade(proto)
  local ev = E.spawn()
  local obj = setmetatable({}, entity_facade_mt)
  rawset(obj, "_proto", proto)
  rawset(obj, "_ev", ev)
  rawset(obj, "_proxies", {})
  -- Write the full default set once: reads never see a missing fragment.
  for k, frag in pairs(SCALAR_FRAGS) do
    local d = proto[k]
    if d == nil then d = SCALAR_DEFAULTS[k] end
    E.set(ev, frag, d)
  end
  for k, pair in pairs(AXIS_FRAGS) do
    local d = proto[k]
    E.set(ev, pair.x, (d and d.x) or 0)
    E.set(ev, pair.y, (d and d.y) or 0)
  end
  return obj
end

entity_facade_mt = {
  __index = function(self, k)
    local v = rawget(self, k)
    if v ~= nil then return v end
    local pair = AXIS_FRAGS[k]
    if pair then
      local proxies = rawget(self, "_proxies")
      local px = proxies[k]
      if not px then
        px = setmetatable({ _ev = rawget(self, "_ev"), _fx = pair.x, _fy = pair.y }, proxy_mt)
        proxies[k] = px
      end
      return px
    end
    local frag = SCALAR_FRAGS[k]
    if frag then
      return E.get(rawget(self, "_ev"), frag)
    end
    return rawget(self, "_proto")[k]
  end,
  __newindex = function(self, k, v)
    local pair = AXIS_FRAGS[k]
    if pair then
      local ev = rawget(self, "_ev")
      if type(v) == "table" then
        E.set(ev, pair.x, v.x or 0)
        E.set(ev, pair.y, v.y or 0)
      end
      return
    end
    local frag = SCALAR_FRAGS[k]
    if frag then
      local ev = rawget(self, "_ev")
      if v == nil then E.remove(ev, frag) else E.set(ev, frag, v) end
      return
    end
    rawset(self, k, v)
  end,
}

-- The evolved entity id behind a facade (the editor and debugging tools
-- read this; games should not need it).
function ig.entity_id(facade)
  return rawget(facade, "_ev")
end

ig.Entity = Class.extend({
  COLLIDES = { NEVER = 0, LITE = 1, ACTIVE = 2, FIXED = 3 },
  TYPE = { NONE = 0, A = 1, B = 2 },
  size = { x = 16, y = 16 },
  offset = { x = 0, y = 0 },
  pos = { x = 0, y = 0 },
  last = { x = 0, y = 0 },
  vel = { x = 0, y = 0 },
  accel = { x = 0, y = 0 },
  maxVel = { x = 100, y = 100 },
  friction = { x = 0, y = 0 },
  gravityFactor = 1,
  health = 10,
  standing = false,
  bounciness = 0,
  type = 0,
  checkAgainst = 0,
  collides = 0,
  _killed = false,
  flip = { x = false, y = false },

  init = function(self, x, y, settings)
    self.id = ig.Entity._next_id
    ig.Entity._next_id = ig.Entity._next_id + 1
    self.pos.x = x or 0
    self.pos.y = y or 0
    self.last.x = self.pos.x
    self.last.y = self.pos.y
    if settings then
      for k, v in pairs(settings) do self[k] = v end
    end
  end,

  update = function(self)
    self.last.x, self.last.y = self.pos.x, self.pos.y
    -- Impact's integrator: accelerate, clamp, friction (when standing),
    -- gravity, move + trace. Every read/write crosses into the ECS
    -- fragments; the method body is Impact's verbatim.
    local game = ig.game
    local gravity = (game and game.gravity) or 400
    local dt = (ig.system and ig.system.tick) or (1 / 60)
    self.vel.x = self.vel.x + (self.accel.x * dt)
    self.vel.y = self.vel.y + (self.accel.y * dt) + gravity * self.gravityFactor * dt
    if self.maxVel then
      self.vel.x = math.max(-self.maxVel.x, math.min(self.maxVel.x, self.vel.x))
      self.vel.y = math.max(-self.maxVel.y, math.min(self.maxVel.y, self.vel.y))
    end
    if self.standing then
      if self.vel.x > 0 then
        self.vel.x = math.max(0, self.vel.x - (self.friction.x or 0) * dt)
      elseif self.vel.x < 0 then
        self.vel.x = math.min(0, self.vel.x + (self.friction.x or 0) * dt)
      end
      if self.vel.y > 0 then
        self.vel.y = math.max(0, self.vel.y - (self.friction.y or 0) * dt)
      elseif self.vel.y < 0 then
        self.vel.y = math.min(0, self.vel.y + (self.friction.y or 0) * dt)
      end
    end
    self:move_by(self.vel.x * dt, self.vel.y * dt)
    if self.currentAnim then
      self.currentAnim:update()
    end
  end,

  move_by = function(self, dx, dy)
    local game = ig.game
    local map = game and game.collisionMap
    self.standing = false
    if map then
      local sx = math.floor(self.size.x / 2)
      local sy = math.floor(self.size.y / 2)
      local result = map:trace(self.pos.x + sx, self.pos.y + sy, dx, dy, sx, sy)
      self.pos.x = result.pos.x - sx
      self.pos.y = result.pos.y - sy
      if result.collision.x then
        self.vel.x = -self.vel.x * (self.bounciness or 0)
      end
      if result.collision.y then
        if dy > 0 then self.standing = true end
        self.vel.y = -self.vel.y * (self.bounciness or 0)
      end
    else
      self.pos.x = self.pos.x + dx
      self.pos.y = self.pos.y + dy
    end
  end,

  touches = function(self, other)
    local ax0 = self.pos.x + self.offset.x
    local ay0 = self.pos.y + self.offset.y
    local ax1 = ax0 + self.size.x
    local ay1 = ay0 + self.size.y
    local bx0 = other.pos.x + other.offset.x
    local by0 = other.pos.y + other.offset.y
    local bx1 = bx0 + other.size.x
    local by1 = by0 + other.size.y
    return ax0 < bx1 and bx0 < ax1 and ay0 < by1 and by0 < ay1
  end,

  distanceTo = function(self, other)
    local dx = (other.pos.x + other.size.x / 2) - (self.pos.x + self.size.x / 2)
    local dy = (other.pos.y + other.size.y / 2) - (self.pos.y + self.size.y / 2)
    return math.sqrt(dx * dx + dy * dy)
  end,

  addAnim = function(self, name, frameTime, sequence, stop)
    if not self.animSheet then
      error("ig.Entity.addAnim: entity '" .. tostring(self._igName)
        .. "' has no animSheet")
    end
    self.anims = self.anims or {}
    self.anims[name] = ig.Animation(self.animSheet, frameTime, sequence, stop)
    if not self.currentAnim then
      self.currentAnim = self.anims[name]
    end
    return self.anims[name]
  end,

  draw = function(self)
    if self.currentAnim then
      self.currentAnim:draw(self.pos.x, self.pos.y, self.flip.x)
    end
  end,

  receiveDamage = function(self, amount, _from)
    self.health = self.health - amount
    if self.health <= 0 then
      self:kill()
    end
  end,

  kill = function(self)
    self._killed = true
  end,

  check = function(self, _other) end,
  collideWith = function(self, _other, _direction) end,
})

ig.Entity._next_id = 1

-- Class-level access to the enum tables (extend() put them on the
-- prototype; ported code reads them off ig.Entity directly).
ig.Entity.COLLIDES = ig.Entity.prototype.COLLIDES
ig.Entity.TYPE = ig.Entity.prototype.TYPE

-- === ig.Game ===
--
-- The world: entity membership and iteration live in the ECS (one include
-- query over the `living` fragment; facade components come back per
-- chunk). spawn/remove defer to the end of the update step - structural
-- changes never happen inside an evolved iteration (the 0107 contract).

ig.Game = Class.extend({
  gravity = 400,
  cellSize = 8,

  init = function(self)
    self.entities = {}
    self.namedEntities = {}
    self.backgroundMaps = {}
    self.collisionMap = nil
    self.screen_offset_x = 0
    self.screen_offset_y = 0
    self._spawn_queue = {}
    self._remove_queue = {}
  end,

  loadLevel = function(self, level)
    self.entities = {}
    self.namedEntities = {}
    self.backgroundMaps = {}
    self.collisionMap = nil
    self._spawn_queue = {}
    self._remove_queue = {}
    -- Tile layers (Weltmeister shape: layers = [{name, width, height,
    -- tilesize, tiles, tilesetName}], tiles are 1-based ids, 0 = empty).
    for _, layer in ipairs(level.layers or {}) do
      if layer.name == "collision" then
        self.collisionMap = ig.CollisionMap(layer.tilesize or 8)
        self.collisionMap.width = layer.width or 0
        self.collisionMap.height = layer.height or 0
        self.collisionMap.data = self:_rows(layer)
      else
        local map = ig.BackgroundMap(layer.tilesize or 8)
        map.width = layer.width or 0
        map.height = layer.height or 0
        map.data = self:_rows(layer)
        map.tilesetName = layer.tilesetName
        if map.tilesetName then
          map:setTileset(ig.Image(map.tilesetName))
        end
        self.backgroundMaps[#self.backgroundMaps + 1] = map
      end
    end
    -- Entities (Weltmeister: type = class name, x/y are CENTER coords).
    for _, e in ipairs(level.entities or {}) do
      local cls = _G[e.type]
      if cls and type(cls) == "table" and cls.prototype then
        local settings = e.settings or {}
        -- The editor's inspector writes settings w/h (0108 E2.5): a
        -- per-entity size override wins over the class prototype. Impact
        -- merges settings verbatim onto the instance, so the editor's
        -- keys translate into a real `size` write - the facade's size
        -- proxy lands them in the size fragments. w/h stay in the table
        -- (the editor's own round trip reads them back).
        if settings.w or settings.h then
          local proto_size = cls.prototype.size or {}
          settings.size = {
            x = settings.w or proto_size.x or 0,
            y = settings.h or proto_size.y or 0,
          }
        end
        local size = settings.size or cls.prototype.size or {}
        local w = size.x or 0
        local h = size.y or 0
        self:spawnEntity(e.type,
          (e.x or 0) - w / 2, (e.y or 0) - h / 2, settings)
      else
        print("[ig_shim] level entity '" .. tostring(e.type) .. "' has no class")
      end
    end
  end,

  _rows = function(_, layer)
    -- Flat tiles array -> rows of arrays; ids stay 1-based so 0 stays
    -- "empty" (the BackgroundMap/trace convention).
    local rows = {}
    for y = 0, (layer.height or 0) - 1 do
      local row = {}
      for x = 0, (layer.width or 0) - 1 do
        row[x + 1] = (layer.tiles and layer.tiles[y * (layer.width or 0) + x + 1]) or 0
      end
      rows[y + 1] = row
    end
    return rows
  end,

  spawnEntity = function(self, class_name, x, y, settings)
    local cls = _G[class_name]
    if not cls or not cls.prototype then
      error("ig.Game.spawnEntity: no entity class '" .. tostring(class_name) .. "'")
    end
    -- Mid-iteration spawns defer to the end of the step (structural
    -- changes are forbidden inside an evolved.execute loop).
    if ig._in_iteration then
      self._spawn_queue[#self._spawn_queue + 1] =
        { class_name = class_name, x = x, y = y, settings = settings }
      return nil
    end
    local ent = cls(x, y, settings)
    ent._igName = class_name
    -- Bind the facade to the world: the facade component (systems and
    -- queries read it back) + the living membership tag.
    local ev = rawget(ent, "_ev")
    E.set(ev, F.facade, ent)
    E.set(ev, F.living, true)
    self.entities[#self.entities + 1] = ent
    if ent.name then
      self.namedEntities[ent.name] = ent
    end
    -- Impact's draw-order hint: any entity with a non-zero z flips the
    -- sort flag for the next update (ig.Game.sortEntities' contract).
    if ent.pos and ent.pos.z ~= 0 then
      self._doSortEntities = true
    end
    return ent
  end,

  removeEntity = function(self, ent)
    if ig._in_iteration then
      self._remove_queue[#self._remove_queue + 1] = ent
      return
    end
    E.destroy(rawget(ent, "_ev"))
    for i, e in ipairs(self.entities) do
      if e == ent then
        table.remove(self.entities, i)
        break
      end
    end
    if ent.name then
      self.namedEntities[ent.name] = nil
    end
  end,

  _flush_spawns = function(self)
    local queue = self._spawn_queue
    self._spawn_queue = {}
    for _, req in ipairs(queue) do
      self:spawnEntity(req.class_name, req.x, req.y, req.settings)
    end
  end,

  _flush_removes = function(self)
    local queue = self._remove_queue
    self._remove_queue = {}
    for _, ent in ipairs(queue) do
      self:removeEntity(ent)
    end
  end,

  getEntitiesByType = function(self, class_name)
    local out = {}
    for _, e in ipairs(self.entities) do
      if e._igName == class_name then out[#out + 1] = e end
    end
    return out
  end,

  getEntityByName = function(self, name)
    return self.namedEntities[name]
  end,

  sortEntities = function(self, force)
    -- Impact's Game.sortEntities: draw order follows pos.z. Sorting runs
    -- only when a non-zero z appeared since the last sort (or force) so
    -- plain ports pay nothing.
    if force or self._doSortEntities then
      table.sort(self.entities, function(a, b)
        return (a.pos and a.pos.z or 0) < (b.pos and b.pos.z or 0)
      end)
      self._doSortEntities = false
    end
  end,

  update = function(self)
    self:sortEntities()
    -- 1. The per-entity update pass: ONE evolved query over living
    --    entities, facades from the chunk components, Impact's update()
    --    contract per instance. The roster (this step's ECS view) doubles
    --    as the pairwise-check set.
    ig._in_iteration = true
    local roster = {}
    for chunk, _entities, count in E.execute(ig._query_living) do
      local facades = chunk:components(F.facade)
      for i = 1, count do
        local f = facades[i]
        roster[#roster + 1] = f
        f:update()
      end
    end
    ig._in_iteration = false

    -- 2. Deferred spawns join now (same-frame membership; their first
    --    update runs next step, matching the old append-during-iteration
    --    behavior closely enough for the swept checks below).
    self:_flush_spawns()

    -- 3. check()/collideWith: pairwise over the roster, respect type +
    --    checkAgainst (the same contract as Impact, on ECS-derived data).
    for i = 1, #roster do
      local a = roster[i]
      for j = i + 1, #roster do
        local b = roster[j]
        if a.checkAgainst ~= 0 and a.checkAgainst == b.type and a:touches(b) then
          a:check(b)
        end
        if b.checkAgainst ~= 0 and b.checkAgainst == a.type and b:touches(a) then
          b:check(a)
        end
        if a.collides ~= 0 and b.collides ~= 0 and a:touches(b) then
          a:collideWith(b)
          b:collideWith(a)
        end
      end
    end

    -- 4. The killed sweep: destroy the evolved entity (the world drops the
    --    row) and the mirror list entry together.
    for i = #self.entities, 1, -1 do
      local e = self.entities[i]
      if e._killed then
        E.destroy(rawget(e, "_ev"))
        if e.name then
          self.namedEntities[e.name] = nil
        end
        table.remove(self.entities, i)
      end
    end
    self:_flush_removes()

    -- Camera follow: the proxy reads the entity's center each frame and
    -- the engine's camera.tick (P2.1) does the actual view math.
    if self.follow_entity then
      local ent = self.follow_entity
      self.follow_proxy.x = ent.pos.x + ent.size.x / 2
      self.follow_proxy.y = ent.pos.y + ent.size.y / 2
    end
  end,

  draw = function(self)
    for _, map in ipairs(self.backgroundMaps) do
      if not map.foreground then
        map:draw()
      end
    end
    for _, ent in ipairs(self.entities) do
      ent:draw()
    end
    for _, map in ipairs(self.backgroundMaps) do
      if map.foreground then
        map:draw()
      end
    end
  end,

  -- The usagi camera (P2.1) owns the view: the shim hands it a proxy with
  -- the followed entity's CENTER as x/y, and the engine's follow tick
  -- (deadzone/lerp/bounds) does the rest. World draws stay world-space;
  -- the camera translates every emit path.
  follow = function(self, ent, opts)
    if not ent then
      camera.follow(nil)
      self.follow_entity = nil
      return
    end
    self.follow_entity = ent
    self.follow_proxy = { x = ent.pos.x + ent.size.x / 2, y = ent.pos.y + ent.size.y / 2 }
    camera.follow(self.follow_proxy, opts)
  end,
})

-- The living-membership query, built once per VM (F5 rebuilds it with the
-- world - ig_shim is required fresh on every script load).
ig._query_living = E.builder():include(F.living, F.facade):build()
ig._in_iteration = false

-- === ig.main + ig.system + boot ===
--
-- Impact boots through ig.main('#canvas', GameClass, fps, width, height,
-- scale, loadCallback). On usagi the window/config already exist; ig.main
-- records the class and ig.boot() (from the demo's _init) instantiates it.

ig.System = Class.extend({
  init = function(self, _canvas, GameClass, fps, width, height, scale)
    self.width = width or usagi.GAME_W
    self.height = height or usagi.GAME_H
    self.fps = fps or 60
    self.tick = 1 / self.fps
    self.scale = scale or 1
    self.gameClass = GameClass
  end,
})

ig.game = nil
ig.input = nil

function ig.main(_canvas, GameClass, fps, width, height, scale, _loadCallback)
  ig.system = ig.System(_canvas, GameClass, fps, width, height, scale)
end

-- === ig.Loader (simplified) ===
-- Impact preloads its resources before boot; usagi's engine owns loading
-- (the `preload` API resolves assets lazily). The shim's Loader records
-- the constructor arguments and lets ig.boot() start the game right away,
-- so ported boot code keeps its shape without a second loading pipeline.
ig.Loader = Class.extend({
  init = function(self, gameClass, _resources)
    self.gameClass = gameClass
    self.done = false
  end,
  load = function(self)
    -- No second loading pass: the engine's preload path handles it.
    self.done = true
    if self.onLoaded then
      self:onLoaded()
    end
  end,
  ["end"] = function(self)
    self.done = true
  end,
})

-- Called from the demo's _init (the engine owns the real boot sequence).
function ig.boot()
  if not ig.system.gameClass then
    error("ig_shim: call ig.main('#canvas', YourGame, fps, w, h, scale) first")
  end
  ig.input = ig.Input()
  -- Ported code uses Impact's DOT-call syntax (`ig.input.bind(k, a)`):
  -- bind the singleton's methods to itself so both spellings work.
  for _, name in ipairs({ "bind", "pad_action", "unbind", "unbindAll",
                          "state", "pressed", "released", "mouse" }) do
    local fn = ig.input[name]
    if fn then
      local inst = ig.input
      ig.input[name] = function(a1, a2)
        return fn(inst, a1, a2)
      end
    end
  end
  ig.game = ig.system.gameClass()
  -- Ported code uses Impact's JS method-call syntax on the game singleton
  -- too: `ig.game.on_coin()` is legal JS (method-call syntax binds `this`)
  -- but Lua's dot call passes no self, and the fn_wrap wrapper indexed the
  -- nil (the "attempt to index a nil value (local 'self') in field
  -- 'on_coin'" report). Bind every prototype method to the instance - the
  -- same parity ig.input got above - walking the chain ROOT-FIRST so the
  -- deepest override lands last (the instance's __index resolution order).
  -- Both spellings keep working: the closure re-binds when the first arg
  -- is already the instance (a colon call) and passes it as self
  -- otherwise (a dot call).
  local chain = {}
  local p = rawget(ig.game, "_proto")
    or (getmetatable(ig.game) and getmetatable(ig.game).__index)
  while p do
    table.insert(chain, 1, p)
    local m = getmetatable(p)
    p = m and m.__index
  end
  for _, proto in ipairs(chain) do
    for name, fn in pairs(proto) do
      if type(fn) == "function" then
        local inst = ig.game
        ig.game[name] = function(a1, ...)
          if a1 == inst then
            return fn(inst, ...)
          end
          return fn(inst, a1, ...)
        end
      end
    end
  end
  return ig.game
end

-- The engine callbacks (the demo re-exports these as its _update/_draw).
function ig.step(dt)
  ig.system.tick = dt
  ig.Timer.step_all(dt)
  if ig.game then
    ig.game:update()
  end
end

function ig.render()
  if ig.game then
    gfx.clear(gfx.COLOR_BLACK)
    ig.game:draw()
  end
end


-- === Level loading from Weltmeister JSON ===
--
-- usagi.read_json(path) decodes a level file under the project data/
-- root (the engine convention); the result feeds loadLevel unchanged.

function ig.load_level_json(path)
  local level = usagi.read_json(path)
  if not level then
    error("ig.load_level_json: no level file at '" .. tostring(path) .. "'")
  end
  return level
end

return ig
