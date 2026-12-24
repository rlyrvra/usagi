-- runtime/slab_bridge.lua (v1.0)
--
-- The `love` backend for Slab on Usagi (docs/0108 E2.7 — the E2.7 "Slab
-- adoption" trigger pulled). Slab (github.com/coding-jackalope/Slab, MIT by
-- the Love2D Community, vendored unmodified under runtime/slab/) draws and
-- reads input exclusively through LOVE's calls. This file is the thin
-- backend it expects: a `love` global whose graphics/mouse/keyboard/timer/
-- filesystem/math functions map onto Usagi's own surface (gfx, input,
-- usagi), so the same pure-Lua UI library runs in the engine's window on
-- every target the engine runs on. Slab's vendored files stay untouched —
-- every Usagi quirk lives here, the same rule the loveify shim follows in
-- the other direction (that shim ports Usagi's surface INTO Love projects;
-- this one ports LOVE's calls onto Usagi for one purpose: Slab).
--
-- Coordinate space: Slab runs in GAME-SPACE pixels (usagi.GAME_W/H), the
-- same space gfx.* draws in and input.mouse() reports — the engine's
-- letterbox/pixel-perfect mapping applies to Slab windows exactly as it
-- does to the game. Scale.GetScale() stays 1 (the engine scales the frame).
--
-- Rendering model: Usagi draws are palette-indexed with per-call colors,
-- so the bridge
--   - keeps LOVE's stateful color/font/transform/scissor calls as bridge
--     state and lowers each buffered Slab draw element onto the matching
--     gfx primitive (rectangle -> rect/rect_fill, circle -> circ*,
--     line -> line*, polygon -> a triangle fan of tris_fill, print ->
--     text_ex with the font's scale),
--   - quantizes LOVE's float RGB through the ACTIVE palette
--     (gfx.palette_colors) to the nearest slot — Slab's dark theme renders
--     through the Pico-8-ish palette the project runs, which is the
--     editor's existing look,
--   - emulates nested scissors over the engine's depth-1 clip
--     (gfx.clip_begin refuses nesting) by intersecting bridge-side and
--     re-beginning, and
--   - owns a 2D affine matrix stack for graphics.push/pop/origin/
--     applyTransform (LOVE's Transform object is implemented here too),
--     transforming every vertex and scissor rect before the gfx call.
--
-- Fonts: Usagi renders its bitmap font (font.png or the bundled monogram,
-- 12px line height); LOVE fonts scale by point size. newFont(size) returns
-- a bridge Font whose getHeight/getWidth/getWrap measure through
-- usagi.measure_text scaled by size/12, and print draws at that scale.
-- The vendored Roboto TTF is not shipped (unused by the library — LOVE's
-- default font is also fileless).
--
-- Textures: Slab's two internal textures (Icons.png, Transparency.png) are
-- served from the PROJECT's sprite pool under the names `slab_icons` /
-- `slab_transparency` when present (drop the vendored PNGs into sprites/),
-- falling back to a transparent 1x1 dummy — dialogs and tree chevrons
-- draw blank without them, nothing errors.
--
-- Input: Slab is event-driven. Hosts drive it through `love.pump(dt)`
-- (see below) from _update, which synthesizes Slab's OnMouseMoved /
-- OnMousePressed / OnMouseReleased / OnTextInput / OnKeyPressed /
-- OnKeyReleased / OnWheelMoved from Usagi's pull-based input. Slab
-- initializes with dontInterceptEventHandlers=true, so it never reaches
-- for love.handlers. Key repeat is not synthesized (Usagi exposes no
-- repeat; held-key typing repeats nothing — backspacing long text is
-- press-per-character), and the clipboard is empty by construction
-- (Usagi has no clipboard surface; paste yields "").
--
-- Host contract (the shape the editor and examples follow):
--
--   _init:    require("slab"); love.pump = love.pump  -- nothing special
--             Slab.Initialize({}, true)  -- (args, dontInterceptEvents)
--   _update:  love.pump(dt)               -- input events -> Slab callbacks
--             Slab.Update(dt)
--             ... game logic ...
--   _draw:    ... game draws ...
--             Slab.Draw()                -- LAST: the overlay
--
-- Headless-safe: nothing here draws at require time; Initialize/Update are
-- draw-free so the engine contract test boots Slab without a frame.

-- LuaJIT (5.1) has `unpack`; 5.2+ moved it to table.unpack. Slab's
-- ColorPicker uses table.unpack directly.
if table.unpack == nil and unpack ~= nil then
  table.unpack = unpack
end

local Bridge = {}
local love = Bridge -- the module table IS the love global

local GAME_W = function() return usagi.GAME_W end
local GAME_H = function() return usagi.GAME_H end
local BASE_FONT_H = 12 -- monogram's line height (usagi.measure_text rows)

-- The input global has two install stages: setup_api seeds the constants
-- (KEY_*, MOUSE_*), the session adds the read functions at install
-- (register_input_api). Headless VMs only ever have the first stage — the
-- bridge answers "no input" there instead of erroring.
local function input_ready()
  return input ~= nil and input.mouse_held ~= nil and input.key_held ~= nil
end

-- ---------------------------------------------------------------------------
-- Palette quantization (love float rgb -> the active palette's slot)
-- ---------------------------------------------------------------------------

local palette_cache = nil      -- array of {r, g, b} per 1-based slot
local quant_cache = {}         -- ("r,g,b") -> slot

local function parse_hex(s)
  local r = tonumber(s:sub(2, 3), 16)
  local g = tonumber(s:sub(4, 5), 16)
  local b = tonumber(s:sub(6, 7), 16)
  return r, g, b
end

local function refresh_palette()
  -- Lazy: the bridge loads during setup_api, before the gfx palette API
  -- registers; the first quantized draw (or pump) refreshes instead.
  local ok, hexes = pcall(gfx.palette_colors)
  if not ok or type(hexes) ~= "table" then return end
  local out = {}
  for i, hex in ipairs(hexes) do
    local r, g, b = parse_hex(hex)
    out[i] = { r / 255, g / 255, b / 255 }
  end
  palette_cache = out
  quant_cache = {}
end

---Quantizes a love-style float rgb to the nearest active palette slot.
---The cache makes the per-element cost one table lookup after first use.
local function to_slot(r, g, b)
  if palette_cache == nil then
    refresh_palette()
  end
  if palette_cache == nil then return 8 end -- white, pre-registration
  r, g, b = r or 1, g or 1, b or 1
  local key = string.format("%d,%d,%d", math.floor(r * 255 + 0.5),
    math.floor(g * 255 + 0.5), math.floor(b * 255 + 0.5))
  local hit = quant_cache[key]
  if hit then return hit end
  local best, best_d = 8, math.huge -- slot 8 = COLOR_WHITE, the neutral
  for i, c in ipairs(palette_cache) do
    local dr, dg, db = r - c[1], g - c[2], b - c[3]
    local d = dr * dr + dg * dg + db * db
    if d < best_d then
      best, best_d = i, d
    end
  end
  quant_cache[key] = best
  return best
end

local color_state = { 1.0, 1.0, 1.0, 1.0 }
local function current_slot()
  local c = color_state
  return to_slot(c[1], c[2], c[3])
end
local function current_alpha()
  return color_state[4]
end

-- ---------------------------------------------------------------------------
-- The affine 2D transform (LOVE's love.math.newTransform) + the matrix stack
-- ---------------------------------------------------------------------------

local Transform = {}
Transform.__index = Transform

local function new_matrix(x, y, rot, sx, sy)
  local m = {
    a = sx or 1, b = 0, c = 0, d = sy or 1, tx = x or 0, ty = y or 0,
  }
  if rot and rot ~= 0 then
    -- R * S applied column-major like LOVE: translate * rotate * scale.
    local cs, sn = math.cos(rot), math.sin(rot)
    m.a, m.b = (sx or 1) * cs, (sx or 1) * sn
    m.c, m.d = -(sy or 1) * sn, (sy or 1) * cs
  end
  return m
end

local function mul(m, n) -- self * other (apply m, then n? LOVE: this = this * other)
  return {
    a = m.a * n.a + m.b * n.c,
    b = m.a * n.b + m.b * n.d,
    c = m.c * n.a + m.d * n.c,
    d = m.c * n.b + m.d * n.d,
    tx = m.tx * n.a + m.ty * n.c + n.tx,
    ty = m.tx * n.b + m.ty * n.d + n.ty,
  }
end

function Transform.new(x, y, rot, sx, sy)
  return setmetatable({ m = new_matrix(x, y, rot, sx, sy) }, Transform)
end

function Transform:reset(x, y, rot, sx, sy)
  self.m = new_matrix(x, y, rot, sx, sy)
  return self
end

function Transform:setTransformation(x, y, rot, sx, sy)
  self.m = new_matrix(x, y, rot, sx, sy)
  return self
end

function Transform:translate(x, y)
  self.m = mul(self.m, new_matrix(x, y, 0, 1, 1))
  return self
end

function Transform:scale(sx, sy)
  self.m = mul(self.m, new_matrix(0, 0, 0, sx, sy or sx))
  return self
end

function Transform:rotate(r)
  self.m = mul(self.m, new_matrix(0, 0, r, 1, 1))
  return self
end

function Transform:transformPoint(x, y)
  local m = self.m
  return m.a * x + m.c * y + m.tx, m.b * x + m.d * y + m.ty
end

function Transform:inverseTransformPoint(x, y)
  local m = self.m
  local det = m.a * m.d - m.b * m.c
  if det == 0 then return x, y end
  local px, py = x - m.tx, y - m.ty
  return (m.d * px - m.c * py) / det, (-m.b * px + m.a * py) / det
end

function Transform:getMatrix()
  local m = self.m
  return m.a, m.b, m.c, m.d, m.tx, m.ty
end

-- The bridge's own matrix stack (graphics.push/pop/origin/scale/
-- applyTransform). Every vertex and scissor rect goes through it.
local matrix = new_matrix(0, 0, 0, 1, 1)
local matrix_stack = {}

local function apply_pt(x, y)
  local m = matrix
  return m.a * x + m.c * y + m.tx, m.b * x + m.d * y + m.ty
end

---Transforms an axis-aligned rect through the current matrix (its 4 corners
---as an AABB). Scissors in LOVE apply to transformed coordinates.
local function apply_rect(x, y, w, h)
  local x1, y1 = apply_pt(x, y)
  local x2, y2 = apply_pt(x + w, y)
  local x3, y3 = apply_pt(x, y + h)
  local x4, y4 = apply_pt(x + w, y + h)
  return math.min(x1, x2, x3, x4), math.min(y1, y2, y3, y4),
    math.max(x1, x2, x3, x4), math.max(y1, y2, y3, y4)
end

-- ---------------------------------------------------------------------------
-- Scissor emulation over the engine's depth-1 clip
-- ---------------------------------------------------------------------------

-- The engine's gfx.clip_begin refuses nesting; Slab (via love) nests
-- setScissor/intersectScissor freely. The bridge keeps the current clip
-- rect, intersects bridge-side, and re-begins the engine clip:
-- clip_end -> clip_begin(intersected). nil rect = clip_end.
local clip_rect = nil

local function set_clip(x, y, w, h)
  if clip_rect then
    gfx.clip_end()
    clip_rect = nil
  end
  if x == nil then return end
  local cx, cy, cx2, cy2 = apply_rect(x, y, w, h)
  local rx, ry = cx, cy
  local rw, rh = cx2 - cx, cy2 - cy
  if rw <= 0 or rh <= 0 then
    -- Degenerate: everything clipped out. The engine clip needs w/h > 0;
    -- park a 1px clip off-view instead of erroring.
    gfx.clip_begin(-2, -2, 1, 1)
    clip_rect = { x = -2, y = -2, w = 1, h = 1, empty = true }
    return
  end
  gfx.clip_begin(rx, ry, rw, rh)
  clip_rect = { x = rx, y = ry, w = rw, h = rh }
end

local function intersect_clip(x, y, w, h)
  if x == nil then
    -- love's intersectScissor() clears; Slab calls it with nil args in
    -- Region.ApplyScissor's "no scissor yet" path.
    return
  end
  if clip_rect == nil then
    set_clip(x, y, w, h)
    return
  end
  if clip_rect.empty then return end
  local cx, cy, cx2, cy2 = apply_rect(x, y, w, h)
  local rx1 = math.max(clip_rect.x, cx)
  local ry1 = math.max(clip_rect.y, cy)
  local rx2 = math.min(clip_rect.x + clip_rect.w, cx2)
  local ry2 = math.min(clip_rect.y + clip_rect.h, cy2)
  set_clip(rx1, ry1, rx2 - rx1, ry2 - ry1)
end

local function clear_clip()
  if clip_rect then
    gfx.clip_end()
    clip_rect = nil
  end
end

-- ---------------------------------------------------------------------------
-- Fonts, images, quads, text objects
-- ---------------------------------------------------------------------------

local Font = {}
Font.__index = Font

local function font_measure(text)
  -- usagi.measure_text returns (w, h) at scale 1.
  return usagi.measure_text(tostring(text))
end

local function make_font(size)
  local scale = (size or BASE_FONT_H) / BASE_FONT_H
  return setmetatable({
    _kind = "font",
    size = size or BASE_FONT_H,
    scale = scale,
    getHeight = function() return size or BASE_FONT_H end,
    getWidth = function(_, text)
      local w, _ = font_measure(text)
      return w * scale
    end,
    getWrap = function(_, text, wrap_width)
      -- Word wrap through the bitmap metrics. Returns (lines table, width
      -- of the widest line) like love's Font:getWrap.
      local lines = {}
      local widest = 0
      local s = tostring(text or "")
      local w1, _ = font_measure(s)
      if w1 <= wrap_width or s == "" then
        lines[1] = s
        widest = w1
        return lines, widest
      end
      local cur = ""
      for word in s:gmatch("%S+") do
        local probe = cur == "" and word or (cur .. " " .. word)
        local pw = select(1, font_measure(probe)) * scale
        if cur ~= "" and pw > wrap_width then
          lines[#lines + 1] = cur
          widest = math.max(widest, select(1, font_measure(cur)) * scale)
          cur = word
        else
          cur = probe
        end
      end
      if cur ~= "" or #lines == 0 then lines[#lines + 1] = cur end
      for _, line in ipairs(lines) do
        widest = math.max(widest, select(1, font_measure(line)) * scale)
      end
      return lines, widest
    end,
    setFallbacks = function(self) return self end,
    setFilter = function(self) return self end,
    setLineHeight = function(self) return self end,
  }, Font)
end
local SLAB_TEXTURES = {
  ["/Internal/Resources/Textures/Icons.png"] = "slab_icons",
  ["/Internal/Resources/Textures/Transparency.png"] = "slab_transparency",
}

local function norm_path(p)
  local s = tostring(p or ""):gsub("\\", "/"):gsub("/+", "/")
  return s
end

local function image_handle(stem, w, h)
  -- The love image contract Slab's Image widget relies on: at least
  -- :getWidth/:getHeight (+ :release etc. as no-ops). A nil stem (dummy)
  -- draws nothing but still answers the measurement calls.
  return {
    _kind = "image",
    stem = stem,
    w = w,
    h = h,
    dummy = stem == nil,
    getWidth = function() return w end,
    getHeight = function() return h end,
    getDimensions = function() return w, h end,
    setWrap = function() end,
    setFilter = function() end,
    release = function() end,
    isReleased = function() return false end,
  }
end

local function image_for_path(path)
  local p = norm_path(path)
  for suffix, stem in pairs(SLAB_TEXTURES) do
    if p:sub(-#suffix) == suffix then
      if gfx.has_img(stem) then
        local iw, ih = gfx.img_size(stem)
        return image_handle(stem, iw, ih)
      end
      return image_handle(nil, 1, 1)
    end
  end
  -- A project asset path: the stem after the last slash, extension stripped
  -- (the sprites/ convention).
  local stem = p:match("([^/]+)%.[^%.%/]+$") or p:match("([^/]+)$")
  if stem and gfx.has_img(stem) then
    local iw, ih = gfx.img_size(stem)
    return image_handle(stem, iw, ih)
  end
  return image_handle(nil, 1, 1)
end

-- ---------------------------------------------------------------------------
-- The Slab-side embedded assets (styles) — served through love.filesystem
-- ---------------------------------------------------------------------------

-- Dark.style, verbatim from the vendored tree (the bridge serves it so no
-- runtime filesystem read is needed; Slab's default theme).
local DARK_STYLE = [[
FontSize = 14
MenuColor = (0.2, 0.2, 0.2, 1.0)
ScrollBarColor = (0.4, 0.4, 0.4, 1.0)
ScrollBarHoveredColor = (0.8, 0.8, 0.8, 1.0)
SeparatorColor = (0.5, 0.5, 0.5, 0.7)
WindowBackgroundColor = (0.2, 0.2, 0.2, 1.0)
WindowTitleFocusedColor = (0.26, 0.53, 0.96, 1.0)
WindowCloseBgColor = (0.64, 0.64, 0.64, 1.0)
WindowCloseColor = (0.0, 0.0, 0.0, 1.0)
ButtonColor = (0.55, 0.55, 0.55, 1.0)
RadioButtonSelectedColor = (0.2, 0.2, 0.2, 1.0)
ButtonHoveredColor = (0.7, 0.7, 0.7, 1.0)
ButtonPressedColor = (0.8, 0.8, 0.8, 1.0)
ButtonDisabledTextColor = (0.35, 0.35, 0.35, 1.0)
CheckBoxSelectedColor = (0.0, 0.0, 0.0, 1.0)
CheckBoxDisabledColor = (0.35, 0.35, 0.35, 1.0)
TextColor = (0.875, 0.875, 0.875, 1.0)
TextDisabledColor = (0.45, 0.45, 0.45, 1.0)
TextHoverBgColor = (0.5, 0.5, 0.5, 1.0)
TextURLColor = (0.2, 0.2, 1.0, 1.0)
ComboBoxColor = (0.4, 0.4, 0.4, 1.0)
ComboBoxHoveredColor = (0.55, 0.55, 0.55, 1.0)
ComboBoxDropDownColor = (0.4, 0.4, 0.4, 1.0)
ComboBoxDropDownHoveredColor = (0.55, 0.55, 0.55, 1.0)
ComboBoxArrowColor = (1.0, 1.0, 1.0, 1.0)
InputBgColor = (0.4, 0.4, 0.4, 1.0)
InputEditBgColor = (0.6, 0.6, 0.6, 1.0)
InputSelectColor = (0.14, 0.29, 0.53, 0.4)
InputSliderColor = (0.1, 0.1, 0.1, 1.0)
MultilineTextColor = (0.0, 0.0, 0.0, 1.0)
ListBoxBgColor = (0.0, 0.0, 0.0, 0.0)

WindowRounding = 2.0
WindowBorder = 4.0
WindowTitleH = 0.0
ButtonRounding = 2.0
CheckBoxRounding = 2.0
ComboBoxRounding = 2.0
InputBgRounding = 2.0
ScrollBarRounding = 2.0
Indent = 14.0
MenuPadH = 0.0
MenuItemPadH = 0.0
]]

local EMBEDDED_FILES = {
  ["Internal/Resources/Styles/Dark.style"] = DARK_STYLE,
}

-- ---------------------------------------------------------------------------
-- love.graphics
-- ---------------------------------------------------------------------------

local current_font = nil
local line_width = 1.0

local function draw_text(text, x, y)
  local f = current_font
  local scale = f and f.scale or 1
  gfx.text_ex(tostring(text), x, y, scale, 0, current_slot(), current_alpha())
end

local function draw_wrapped(text, x, y, wrap_w, align)
  local f = current_font
  local scale = f and f.scale or 1
  local lines = f and select(1, f:getWrap(text, wrap_w)) or { tostring(text) }
  local lh = f and f:getHeight() or BASE_FONT_H
  for i, line in ipairs(lines) do
    local lw = select(1, font_measure(line)) * scale
    local ox = 0
    if align == "center" then
      ox = (wrap_w - lw) / 2
    elseif align == "right" then
      ox = wrap_w - lw
    end
    draw_text(line, x + ox, y + (i - 1) * lh)
  end
end

local graphics = {}

graphics.setColor = function(r, g, b, a)
  if type(r) == "table" then
    color_state[1], color_state[2], color_state[3], color_state[4] =
      r[1] or 1, r[2] or 1, r[3] or 1, r[4] or 1
  else
    color_state[1], color_state[2], color_state[3], color_state[4] =
      r, g or r, b or r, a or 1
  end
end

graphics.getColor = function()
  return color_state[1], color_state[2], color_state[3], color_state[4]
end

graphics.rectangle = function(mode, x, y, w, h)
  local ax, ay = apply_pt(x, y)
  local slot = current_slot()
  local alpha = current_alpha()
  if mode == "fill" then
    gfx.rect_fill(ax, ay, w * matrix.a, h * matrix.d, slot, alpha)
  else
    -- 4 line edges (LOVE's outlined rect; rounded corners ignored — the
    -- style's 2px radii are sub-pixel at usagi's resolutions).
    gfx.rect(ax, ay, w * matrix.a, h * matrix.d, slot, alpha)
  end
end

graphics.polygon = function(mode, ...)
  -- LOVE takes either a flat coord list or a table of {x, y, ...}; Slab
  -- passes flat lists. Triangle-fan the verts onto tris/tris_fill.
  local verts = ...
  if type(verts) == "number" then verts = { ... } end
  local pts = {}
  for i = 1, #verts - 1, 2 do
    pts[#pts + 1] = { apply_pt(verts[i], verts[i + 1]) }
  end
  if #pts < 3 then return end
  local slot = current_slot()
  local alpha = current_alpha()
  if mode == "fill" then
    for i = 2, #pts - 1 do
      gfx.tri_fill(pts[1][1], pts[1][2], pts[i][1], pts[i][2],
        pts[i + 1][1], pts[i + 1][2], slot, alpha)
    end
  else
    for i = 1, #pts do
      local j = i % #pts + 1
      gfx.line(pts[i][1], pts[i][2], pts[j][1], pts[j][2], slot, alpha)
    end
  end
end

graphics.line = function(...)
  local first = ...
  local pts
  if type(first) == "number" then
    pts = { ... }
  else
    pts = {}
    for _, p in ipairs(first) do
      pts[#pts + 1] = p[1]
      pts[#pts + 1] = p[2]
    end
  end
  local slot = current_slot()
  local alpha = current_alpha()
  for i = 1, #pts - 3, 2 do
    gfx.line(pts[i], pts[i + 1], pts[i + 2], pts[i + 3], slot, alpha)
  end
end

graphics.circle = function(mode, x, y, r)
  local ax, ay = apply_pt(x, y)
  local slot = current_slot()
  local alpha = current_alpha()
  if mode == "fill" then
    gfx.circ_fill(ax, ay, r, slot, alpha)
  else
    gfx.circ(ax, ay, r, slot, alpha)
  end
end

graphics.print = function(text, x, y)
  local ax, ay = apply_pt(x, y)
  draw_text(text, ax, ay)
end

graphics.printf = function(text, x, y, wrap_w, align)
  local ax, ay = apply_pt(x, y)
  draw_wrapped(text, ax, ay, wrap_w, align or "left")
end

graphics.setFont = function(f)
  current_font = f
end

graphics.getFont = function()
  return current_font
end

graphics.newQuad = function(x, y, w, h, sw, sh)
  return {
    _kind = "quad",
    x = x, y = y, w = w, h = h,
    getViewport = function() return x, y, w, h, sw, sh end,
    getDimensions = function() return w, h end,
    setViewport = function(_, nx, ny, nw, nh)
      x, y, w, h = nx, ny, nw, nh
    end,
  }
end

graphics.newFont = make_font

graphics.newImage = function(path_or_data)
  if type(path_or_data) == "string" then
    return image_for_path(path_or_data)
  end
  -- ImageData (the invisible-cursor path): a transparent dummy.
  return image_handle(nil, 1, 1)
end

graphics.newText = function(font, text)
  local t = tostring(text or "")
  local obj
  obj = {
    _kind = "text",
    text = t,
    font = font,
    setString = function(_, s)
      obj.text = tostring(s or "")
    end,
    addString = function(_, s)
      obj.text = obj.text .. tostring(s or "")
    end,
    setf = function(_, s, _wrap, _align)
      obj.text = tostring(s or "")
    end,
    addf = function(_, s, _wrap, _align)
      obj.text = obj.text .. tostring(s or "")
    end,
    getWidth = function()
      local w, _ = font_measure(obj.text)
      local scale = font and font.scale or 1
      return w * scale
    end,
    getHeight = function()
      local scale = font and font.scale or 1
      return (font and font:getHeight() or BASE_FONT_H)
    end,
    getWrap = function(_, limit)
      if font and font.getWrap then
        return font:getWrap(obj.text, limit)
      end
      return { obj.text }, 0
    end,
  }
  return obj
end

-- Meshes/shaders: Slab uses meshes for the ColorPicker's gradient, shaders
-- only when a caller supplies one. Neither is part of the editor surface —
-- the objects exist so the calls never error, and draw as nothing.
graphics.newMesh = function()
  return {
    _kind = "mesh",
    setVertexAttribute = function() end,
    setTexture = function() end,
  }
end

graphics.newShader = function()
  return { _kind = "shader", send = function() end, hasUniform = function() return false end }
end

graphics.draw = function(drawable, b, c, d, e, f, g)
  -- Dispatches the LOVE draw signatures the Slab renderer uses:
  --   draw(img, x, y, rot, sx, sy)
  --   draw(img, quad, transform)            (SubImage)
  --   draw(textObj, x, y)
  --   draw(meshOrCanvas, x, y)              (no-ops)
  if drawable == nil or drawable._kind == nil then return end
  if drawable._kind == "image" then
    if type(b) == "table" and b._kind == "quad" then
      -- (img, quad, transform): the transform carries x/y/rot/scale —
      -- the scale is the Image widget's W/H ratio, so the destination
      -- size honors it (a 50px icon at 0.2 scale draws 10px, not 50).
      local t = c and c.m or new_matrix(0, 0, 0, 1, 1)
      local x, y = t.tx, t.ty
      local q = b
      if drawable.stem then
        gfx.img_sspr_ex(drawable.stem, q.x, q.y, q.w, q.h,
          x, y, q.w * t.a, q.h * t.d, false, false, 0,
          current_slot(), current_alpha())
      end
    else
      local x = b or 0
      local y = c or 0
      local rot = d or 0
      local sx = e or 1
      local sy = f or sx
      if drawable.stem then
        gfx.img_sspr_ex(drawable.stem, 0, 0, drawable.w, drawable.h,
          x, y, drawable.w * sx, drawable.h * sy, false, false, rot,
          current_slot(), current_alpha())
      end
    end
  elseif drawable._kind == "text" then
    local x = b or 0
    local y = c or 0
    draw_text(drawable.text, x, y)
  end
  -- mesh/canvas: no-op (ColorPicker/file-dialog previews)
end

graphics.getWidth = function() return GAME_W() end
graphics.getHeight = function() return GAME_H() end
graphics.getDimensions = function() return GAME_W(), GAME_H() end

graphics.push = function()
  matrix_stack[#matrix_stack + 1] = matrix
  matrix = new_matrix(0, 0, 0, 1, 1)
end

graphics.pop = function()
  matrix = table.remove(matrix_stack) or new_matrix(0, 0, 0, 1, 1)
end

graphics.origin = function()
  matrix = new_matrix(0, 0, 0, 1, 1)
end

graphics.scale = function(sx, sy)
  matrix = mul(matrix, new_matrix(0, 0, 0, sx, sy or sx))
end

graphics.translate = function(x, y)
  matrix = mul(matrix, new_matrix(x, y, 0, 1, 1))
end

graphics.rotate = function(r)
  matrix = mul(matrix, new_matrix(0, 0, r, 1, 1))
end

graphics.applyTransform = function(t)
  if t and t.m then matrix = mul(matrix, t.m) end
end

graphics.replaceTransform = function(t)
  if t and t.m then matrix = mul(new_matrix(0, 0, 0, 1, 1), t.m) end
end

graphics.setScissor = function(x, y, w, h)
  if x == nil then
    clear_clip()
  else
    set_clip(x, y, w, h)
  end
end

graphics.intersectScissor = function(x, y, w, h)
  intersect_clip(x, y, w, h)
end

graphics.getScissor = function()
  if clip_rect and not clip_rect.empty then
    local inv = Transform.new()
    inv.m = matrix
    local x, y = inv:inverseTransformPoint(clip_rect.x, clip_rect.y)
    return x, y, clip_rect.w / (matrix.a == 0 and 1 or matrix.a),
      clip_rect.h / (matrix.d == 0 and 1 or matrix.d)
  end
end

graphics.setBlendMode = function() end
graphics.setLineWidth = function(w) line_width = w or 1 end
graphics.getLineWidth = function() return line_width end
graphics.setLineStyle = function() end
graphics.setShader = function() end
graphics.getStats = function(t)
  -- Stats.lua reads a fixed field set for its overlay; zeros are honest
  -- (the engine owns GPU stats).
  local out = t or {}
  out.drawcalls = out.drawcalls or 0
  out.drawcallsbatched = out.drawcallsbatched or 0
  out.textures = out.textures or 0
  out.texturememory = out.texturememory or 0
  out.canvases = out.canvases or 0
  out.shaderswitches = out.shaderswitches or 0
  return out
end
graphics.isCreated = function() return true end
graphics.isActive = function() return true end
graphics.setActiveCanvas = function() end
graphics.captureScreenshot = function() end
graphics.newCanvas = function()
  return { _kind = "canvas", getWidth = function() return GAME_W() end,
    getHeight = function() return GAME_H() end }
end

Bridge.graphics = graphics

-- ---------------------------------------------------------------------------
-- love.mouse / love.keyboard / love.timer / love.math
-- ---------------------------------------------------------------------------

local cursor_registry = {}

Bridge.mouse = {
  getX = function()
    if not input_ready() then return 0 end
    return select(1, input.mouse())
  end,
  getY = function()
    if not input_ready() then return 0 end
    return select(2, input.mouse())
  end,
  getPosition = function()
    if not input_ready() then return 0, 0 end
    return input.mouse()
  end,
  isDown = function(button)
    if not input_ready() then return false end
    local usagi_btn = ({ [1] = input.MOUSE_LEFT, [2] = input.MOUSE_RIGHT,
      [3] = input.MOUSE_MIDDLE })
    local b = usagi_btn[button]
    if b == nil then return false end
    return input.mouse_held(b)
  end,
  setVisible = function(v)
    if input_ready() then input.set_mouse_visible(v) end
  end,
  isVisible = function() return true end,
  getSystemCursor = function(name)
    local c = cursor_registry[name]
    if c == nil then
      c = { name = name, _kind = "cursor" }
      cursor_registry[name] = c
    end
    return c
  end,
  newCursor = function()
    return { _kind = "cursor", name = "custom" }
  end,
  setCursor = function(c)
    -- Usagi has one cursor shape; a nil cursor (the invisible-image path)
    -- hides it, anything else restores it.
    if input_ready() then input.set_mouse_visible(c ~= nil) end
  end,
  isGrabbed = function() return false end,
  setGrabbed = function() end,
}

-- Slab key names (love's) -> usagi's input.KEY_* constants. The editor's
-- fields use arrows/backspace/enter/shift and plain typing.
local KEY_MAP = {
  ["escape"] = "KEY_ESCAPE", ["return"] = "KEY_ENTER", ["enter"] = "KEY_ENTER",
  ["tab"] = "KEY_TAB", ["backspace"] = "KEY_BACKSPACE", ["delete"] = "KEY_DELETE",
  ["left"] = "KEY_LEFT", ["right"] = "KEY_RIGHT", ["up"] = "KEY_UP",
  ["down"] = "KEY_DOWN", ["home"] = "KEY_HOME", ["end"] = "KEY_END",
  ["lshift"] = "KEY_LSHIFT", ["rshift"] = "KEY_RSHIFT",
  ["lctrl"] = "KEY_LCTRL", ["rctrl"] = "KEY_RCTRL",
  ["lalt"] = "KEY_LALT", ["ralt"] = "KEY_RALT",
  ["space"] = "KEY_SPACE", ["minus"] = "KEY_MINUS", ["equal"] = "KEY_EQUAL",
  ["leftbracket"] = "KEY_LBRACKET", ["rightbracket"] = "KEY_RBRACKET",
  ["backslash"] = "KEY_BACKSLASH", ["semicolon"] = "KEY_SEMICOLON",
  ["apostrophe"] = "KEY_APOSTROPHE", ["comma"] = "KEY_COMMA",
  ["period"] = "KEY_PERIOD", ["slash"] = "KEY_SLASH",
  ["kpenter"] = "KEY_ENTER", ["kp0"] = "KEY_0", ["kp1"] = "KEY_1",
  ["kp2"] = "KEY_2", ["kp3"] = "KEY_3", ["kp4"] = "KEY_4", ["kp5"] = "KEY_5",
  ["kp6"] = "KEY_6", ["kp7"] = "KEY_7", ["kp8"] = "KEY_8", ["kp9"] = "KEY_9",
}
for i = 1, 12 do
  KEY_MAP["f" .. i] = "KEY_F" .. i
end
for c in ("abcdefghijklmnopqrstuvwxyz"):gmatch(".") do
  KEY_MAP[c] = "KEY_" .. c:upper()
end
for i = 0, 9 do
  KEY_MAP[tostring(i)] = "KEY_" .. i
end

Bridge.keyboard = {
  isScancodeDown = function(key)
    if not input_ready() then return false end
    local k = KEY_MAP[key]
    if k == nil then return false end
    local constant = input[k]
    if constant == nil then return false end
    return input.key_held(constant)
  end,
  isDown = function(key)
    return Bridge.keyboard.isScancodeDown(key)
  end,
  setKeyRepeat = function() end,
  setTextInput = function() end,
  getKeyFromScancode = function(scancode) return scancode end,
  hasTextInput = function() return true end,
  hasKeyRepeat = function() return true end,
}

local last_dt = 0

Bridge.timer = {
  getTime = function() return usagi.elapsed end,
  getDelta = function() return last_dt end,
  step = function() end,
  sleep = function() end,
  getAverageDelta = function() return last_dt end,
}

Bridge.math = {
  newTransform = function(x, y, rot, sx, sy)
    return Transform.new(x, y, rot, sx, sy)
  end,
  newBezierCurve = function(points)
    return {
      _kind = "bezier",
      getControlPointCount = function() return #points / 2 end,
      getControlPoint = function(_, i)
        return points[(i - 1) * 2 + 1], points[(i - 1) * 2 + 2]
      end,
      render = function(_, _accuracy) return {} end,
      getDerivative = function() return Bridge.math.newBezierCurve(points) end,
    }
  end,
  gammaToLinear = function(g) return g end,
  linearToGamma = function(l) return l end,
}

-- ---------------------------------------------------------------------------
-- love.filesystem / love.system / love.window / love.image / love.event
-- ---------------------------------------------------------------------------

Bridge.filesystem = {
  getDirectoryItems = function(path)
    -- Slab's style loader lists "/Internal/Resources/Styles/". The vendored
    -- styles ride inside the binary; anything else lists nothing.
    local p = norm_path(path)
    if p:find("Internal/Resources/Styles", 1, true) then
      return { "Dark.style" }
    end
    return {}
  end,
  read = function(path)
    local p = norm_path(path)
    for suffix, contents in pairs(EMBEDDED_FILES) do
      if p:sub(-#suffix) == suffix then
        return contents
      end
    end
    -- Project data reads route through the engine's reader (nil on miss,
    -- like love.filesystem.read's (nil, err) — callers only pattern-match
    -- the first value).
    local ok, contents = pcall(function() return usagi.read_text(p) end)
    if ok and contents ~= nil then return contents end
    return nil, "No such file or directory"
  end,
  write = function(path, data)
    -- Slab's INI state save. The engine's dev writes go through
    -- usagi.write_text (data/-scoped, dev-only); this path is not that, so
    -- writes fail softly and Slab keeps its session-only state.
    return false, "read-only filesystem"
  end,
  exists = function(path)
    local p = norm_path(path)
    for suffix, _ in pairs(EMBEDDED_FILES) do
      if p:sub(-#suffix) == suffix then return true end
    end
    return false
  end,
  createDirectory = function() return true end,
  getSourceBaseDirectory = function() return "" end,
  getSource = function() return "" end,
  getSaveDirectory = function() return "" end,
  getIdentity = function() return "" end,
}

Bridge.system = {
  getOS = function() return usagi.PLATFORM end,
  getClipboardText = function() return "" end,
  setClipboardText = function() end,
  openURL = function() end,
  getPowerInfo = function() return "unknown", nil, -1, nil end,
  getProcessorCount = function() return 1 end,
}

Bridge.window = {
  getMode = function()
    return GAME_W(), GAME_H(), { display = 1, resizable = false }
  end,
  getDesktopDimensions = function()
    return GAME_W(), GAME_H()
  end,
  getDPIScale = function() return 1.0 end,
  getPixelScale = function() return 1.0 end,
  getSafeArea = function()
    return 0, 0, GAME_W(), GAME_H()
  end,
  showMessageBox = function() return true end,
  setTitle = function() end,
  hasFocus = function() return true end,
  isMinimized = function() return false end,
}

Bridge.image = {
  newImageData = function(w, h)
    return {
      _kind = "imagedata",
      getWidth = function() return w or 1 end,
      getHeight = function() return h or 1 end,
      getDimensions = function() return w or 1, h or 1 end,
      mapPixel = function() end,
      setPixel = function() end,
      getPixel = function() return 0, 0, 0, 0 end,
    }
  end,
}

Bridge.event = {
  quit = function() usagi.quit() end,
  poll = function() end,
  clear = function() end,
}

Bridge.getVersion = function()
  return 11, 5, 0, "usagi slab bridge"
end

Bridge.handlers = setmetatable({}, {
  -- Slab's dontInterceptEventHandlers=true never touches this table, but
  -- keep it non-nil (love.handlers must exist for love's own defaults the
  -- bridge does not model).
  __index = function() return nil end,
  __newindex = function() end,
})

-- ---------------------------------------------------------------------------
-- The event pump: Usagi's pull-based input -> Slab's event callbacks
-- ---------------------------------------------------------------------------

local prev_mx, prev_my = 0, 0
local prev_keys = {}  -- love-key -> usagi constant, the keys seen down

-- Printable keys: (love name, shifted char, unshifted char).
local TEXT_KEYS = {
  { "space", " ", nil },
  { "minus", "_", "-" }, { "equal", "+", "=" },
  { "leftbracket", "{", "[" }, { "rightbracket", "}", "]" },
  { "backslash", "|", "\\" }, { "semicolon", ":", ";" },
  { "apostrophe", "\"", "'" }, { "comma", "<", "," },
  { "period", ">", "." }, { "slash", "?", "/" },
}
for c in ("abcdefghijklmnopqrstuvwxyz"):gmatch(".") do
  TEXT_KEYS[#TEXT_KEYS + 1] = { c, c:upper(), c }
end
for i = 0, 9 do
  TEXT_KEYS[#TEXT_KEYS + 1] = { tostring(i), tostring(i), tostring(i) }
end

local function shift_held()
  if not input_ready() then return false end
  return input.key_held(input.KEY_LSHIFT) or input.key_held(input.KEY_RSHIFT)
end

---Feeds one frame of Usagi input into Slab's event callbacks. Call from
---_update BEFORE Slab.Update(dt). Also feeds `love.timer.getDelta`.
---`slab` is the required Slab module (require("slab")); the bridge keeps no
---static reference so require order stays the host's choice.
function Bridge.pump(dt, slab)
  last_dt = dt or 0

  -- The active palette can swap between frames (P2.13 themes); one call
  -- per pump keeps the quantization honest.
  refresh_palette()

  -- Headless VMs (and the contract tests) only have the input constants
  -- stage — the read functions register at session install. No ready
  -- input, no events: correct on both sides of the boundary.
  if slab == nil or not input_ready() then return end

  -- Mouse: position every frame (dx, dy bridge-computed), buttons as
  -- pressed/released events (Slab keeps held state from isDown).
  local mx, my = input.mouse()
  local dx, dy = mx - prev_mx, my - prev_my
  prev_mx, prev_my = mx, my
  if slab.OnMouseMoved then
    slab.OnMouseMoved(mx, my, dx, dy, false)
  end
  local usagi_btns = { [1] = input.MOUSE_LEFT, [2] = input.MOUSE_RIGHT,
    [3] = input.MOUSE_MIDDLE }
  for btn = 1, 3 do
    local b = usagi_btns[btn]
    if input.mouse_pressed(b) and slab.OnMousePressed then
      slab.OnMousePressed(mx, my, btn, false, 1)
    end
    if input.mouse_released(b) and slab.OnMouseReleased then
      slab.OnMouseReleased(mx, my, btn, false, 1)
    end
  end
  local scroll = input.mouse_scroll()
  if scroll ~= 0 and slab.OnWheelMoved then
    slab.OnWheelMoved(0, scroll)
  end

  -- Keyboard: pressed/released events over the bridge's key map, then the
  -- printable subset as text input (shift-aware).
  if slab.OnKeyPressed and slab.OnKeyReleased then
    for lkey, ukey in pairs(KEY_MAP) do
      local constant = input[ukey]
      if constant then
        if input.key_pressed(constant) then
          slab.OnKeyPressed(lkey, lkey, false)
        elseif input.key_released(constant) then
          slab.OnKeyReleased(lkey, lkey)
        end
      end
    end
  end
  if slab.OnTextInput then
    for _, entry in ipairs(TEXT_KEYS) do
      local constant = input[KEY_MAP[entry[1]]]
      if constant and input.key_pressed(constant) then
        local ch = shift_held() and entry[2] or (entry[3] or entry[2])
        if ch and #ch > 0 then
          slab.OnTextInput(ch)
        end
      end
    end
  end
end

---Ends any bridge clip + transform state (host safety after Slab.Draw).
function Bridge.reset_frame()
  clear_clip()
  matrix = new_matrix(0, 0, 0, 1, 1)
  matrix_stack = {}
end

return Bridge
