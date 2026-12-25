---@diagnostic disable: undefined-global, lowercase-global, unused-local

-- Lua 5.5 vs LuaJIT stdlib gaps. Patch them up front so user code that
-- assumes 5.3+ semantics keeps working under Love2D / LuaJIT.
--
-- math.atan: in Lua 5.3+, `math.atan(y, x)` is the two-argument atan2.
-- In LuaJIT (Lua 5.1), `math.atan` only takes one argument and `atan2`
-- is a separate function. Without this back-fill, code that does
-- `math.atan(dy, dx)` to derive a firing angle silently drops the
-- second arg under LuaJIT, producing the wrong angle (often 0 → bullets
-- always fire to the right).
if math.atan2 and math.atan then
  local _atan = math.atan
  math.atan = function(y, x)
    if x == nil then return _atan(y) end
    return math.atan2(y, x)
  end
end

-- usagi_shim.lua (v2.18)
--
-- Drop next to a Usagi project's main.lua, add `require "usagi_shim"`
-- at the top, run `love .`. Targets Love2D 11.5 / LuaJIT.
--
-- Routes Usagi's runtime API (gfx, input, sfx, music, usagi, util,
-- effect, timer, tween, anim) through Love's APIs. timer, tween, and
-- anim ship as documented stubs (the engine pumps them through an
-- internal seam Love does not have); spatial, draw, preload, and i18n
-- ship for real (pure Lua, no engine dependency - ported verbatim from
-- their runtime/ sources). Autoloads font.png, palette.png, and
-- sprites.png from the project root. `usagi loveify` is the canonical
-- way to set up the destination project; see
-- examples/loveify/README.md in the Usagi repo for details.

-- === TABLE OF CONTENTS ===
-- Palette ................ (see "palette + recolor" section)
-- Canvas / scale state ... (see "canvas + scale" section)
-- Font loader ............ (see "custom font" section)
-- gfx .................... (see "gfx" section)
--   gfx constants + draw primitives
--   gfx text
--   gfx sprites
--   gfx named images
--   gfx LuaJIT FFI draw buffers
--   gfx pixel readback
--   gfx shaders
--   gfx shader chain (last-pass approximation)
--   gfx render targets (Love canvases)
--   gpu / compute (no-op on Love, noted)
-- input .................. (see "input" section)
--   input actions
--   input direct keys
--   input mouse
--   input source / mapping
--   input rumble (Love joystick vibration)
-- usagi .................. (see "usagi" section)
--   usagi info + quit + fullscreen
--   usagi JSON codec
--   usagi save / load / read
--   usagi dump
--   usagi console (registry only on Love)
-- util ................... (see "util" section)
-- sfx .................... (see "sfx" section)
-- music .................. (see "music" section)
-- effect ................. (see "effect" section)
-- timer .................. (see "timer (stub)" section)
-- tween .................. (see "tween (stub)" section)
-- anim ................... (see "anim (stub)" section)
-- camera ................. (see "camera (stub)" section)
-- audio .................. (see "audio (stub)" section)
-- rng .................... (see "rng (stub)" section)
-- tile ................... (see "tile (ported)" section)
-- nav .................... (see "nav (stub)" section)
-- physics ................ (see "physics (stub)" section)
-- spatial ................ (see "spatial" section)
-- draw ................... (see "draw (ported)" section)
-- preload ................ (see "preload (ported)" section)
-- i18n ................... (see "i18n (ported)" section)
-- globals install ........ (see "globals" section)
-- love.* callback wiring . (see "callback wiring" section)
-- === END OF TABLE OF CONTENTS ===

-- === palette + recolor ===

local PALETTE = {
  [0]  = { 1.000, 1.000, 1.000 }, -- COLOR_TRUE_WHITE
  [1]  = { 0.000, 0.000, 0.000 }, -- COLOR_BLACK
  [2]  = { 29/255,  43/255,  83/255 }, -- COLOR_DARK_BLUE
  [3]  = { 126/255, 37/255,  83/255 }, -- COLOR_DARK_PURPLE
  [4]  = { 0.000, 135/255, 81/255 },   -- COLOR_DARK_GREEN
  [5]  = { 171/255, 82/255, 54/255 },  -- COLOR_BROWN
  [6]  = { 95/255,  87/255, 79/255 },  -- COLOR_DARK_GRAY
  [7]  = { 194/255, 195/255, 199/255 },-- COLOR_LIGHT_GRAY
  [8]  = { 1.000, 241/255, 232/255 },  -- COLOR_WHITE
  [9]  = { 1.000, 0.000, 77/255 },     -- COLOR_RED
  [10] = { 1.000, 163/255, 0.000 },    -- COLOR_ORANGE
  [11] = { 1.000, 236/255, 39/255 },   -- COLOR_YELLOW
  [12] = { 0.000, 228/255, 54/255 },   -- COLOR_GREEN
  [13] = { 41/255, 173/255, 1.000 },   -- COLOR_BLUE
  [14] = { 131/255, 118/255, 156/255 },-- COLOR_INDIGO
  [15] = { 1.000, 119/255, 168/255 },  -- COLOR_PINK
  [16] = { 1.000, 204/255, 170/255 },  -- COLOR_PEACH
}

-- Out-of-range indices render as bright magenta in Usagi as an
-- "obvious typo" sentinel. Mirror that here.
local MAGENTA = { 1.0, 0.0, 1.0 }

-- Slot count and reverse (RGB -> slot) index. The engine's `index_of`
-- scans the whole active palette, not just the first 16 slots, and
-- returns the first exact match. Rebuilt whenever the palette changes.
local palette_len = 16
local palette_reverse = {}

local function rebuild_palette_reverse()
  palette_reverse = {}
  for slot = 1, palette_len do
    local p = PALETTE[slot]
    if p then
      local key = math.floor(p[1] * 255 + 0.5) .. "," ..
                  math.floor(p[2] * 255 + 0.5) .. "," ..
                  math.floor(p[3] * 255 + 0.5)
      if not palette_reverse[key] then palette_reverse[key] = slot end
    end
  end
end
rebuild_palette_reverse()

-- Walk a palette.png at the project root and replace slots 1..N. Pixels
-- are read row-major (left-to-right, top-to-bottom), one pixel per
-- slot. Any rectangular shape works. Slot 0 (COLOR_TRUE_WHITE) is
-- preserved off-palette so it stays a pure (1,1,1) identity tint.
local function load_palette()
  if not love.filesystem.getInfo("palette.png") then return end
  local data = love.image.newImageData("palette.png")
  local w, h = data:getDimensions()
  -- Clear slots 1..16 so a shorter palette doesn't leak Pico-8 defaults
  -- into the high indices (they'll render magenta, matching Usagi).
  for i = 1, 16 do PALETTE[i] = nil end
  local slot = 1
  for y = 0, h - 1 do
    for x = 0, w - 1 do
      local r, g, b = data:getPixel(x, y)
      PALETTE[slot] = { r, g, b }
      slot = slot + 1
    end
  end
  palette_len = slot - 1
  rebuild_palette_reverse()
end

-- === canvas + scale ===

-- Canvas + upscale state. Declared up front so the input module (which
-- needs scale + letterbox to translate window mouse to canvas space)
-- can reference them; the actual values get set in love.load and
-- recomputed on love.resize.
local canvas
local scale = 1
local letterbox_x = 0
local letterbox_y = 0
local pixel_perfect = false

-- === custom font ===

-- Custom font state. Loaded from `font.png` (Usagi's baked atlas with
-- glyph metadata embedded as a zTXt chunk) in love.load. When set,
-- gfx.text / gfx.text_ex / usagi.measure_text route through it instead
-- of Love's default Vera Sans (which can't render pixel-art crisply).
-- Forward-declared so gfx.text closures resolve the slot at call time.
local custom_font_image
local custom_font_meta
local custom_font_quads = {}
local draw_text_custom  -- assigned later, see "Custom font" section
local utf8_iter         -- used by usagi.measure_text; defined alongside the font loader

local function rgb(c)
  return PALETTE[c] or MAGENTA
end

local function set_color(c, alpha)
  local p = rgb(c)
  love.graphics.setColor(p[1], p[2], p[3], alpha or 1.0)
end

-- Palette-swap recolor, mirroring core/recolor.rs. Per pixel: alpha-0 and
-- off-palette pixels pass through; otherwise resolve RGB -> slot, remap
-- once (single-hop), emit the target slot's RGB with alpha preserved.
-- Out-of-range targets land on the magenta sentinel via rgb().
local SWAP_CACHE_CAP = 256
local swap_cache = {}
local swap_order = {}

local function swaps_signature(swaps)
  local keys = {}
  for k in pairs(swaps) do
    if type(k) == "number" then keys[#keys + 1] = k end
  end
  table.sort(keys)
  local parts = {}
  for _, k in ipairs(keys) do parts[#parts + 1] = k .. "=" .. tostring(swaps[k]) end
  return table.concat(parts, ",")
end

local function recolor_data(src, swaps)
  local w, h = src:getDimensions()
  local out = love.image.newImageData(w, h)
  for y = 0, h - 1 do
    for x = 0, w - 1 do
      local r, g, b, a = src:getPixel(x, y)
      if a ~= 0 then
        local key = math.floor(r * 255 + 0.5) .. "," ..
                    math.floor(g * 255 + 0.5) .. "," ..
                    math.floor(b * 255 + 0.5)
        local slot = palette_reverse[key]
        if slot then
          local target = swaps[slot] or slot
          if target ~= slot then
            local p = rgb(target)
            r, g, b = p[1], p[2], p[3]
          end
        end
      end
      out:setPixel(x, y, r, g, b, a)
    end
  end
  return out
end

-- Empty swap table returns nil so callers fall back to the plain source,
-- exactly as the engine's cache declines and the draw falls through.
local function swapped_image(id, src, swaps)
  if not src or not swaps or not next(swaps) then return nil end
  local key = id .. "|" .. swaps_signature(swaps)
  local hit = swap_cache[key]
  if hit then return hit end
  if #swap_order >= SWAP_CACHE_CAP then
    swap_cache[table.remove(swap_order, 1)] = nil
  end
  local img = love.graphics.newImage(recolor_data(src, swaps))
  img:setFilter("nearest", "nearest")
  swap_cache[key] = img
  swap_order[#swap_order + 1] = key
  return img
end

-- love.graphics.points() in Love2D 11.x no longer accepts a flat table
-- {x1, y1, x2, y2, ...}. Only the varargs form and the table-of-tables
-- form are valid. Draw in chunks so a very long Bresenham line doesn't
-- overflow LuaJIT's C-stack argument limit.
local function draw_points(pts, c, alpha)
  local n = #pts
  if n < 2 then return end
  set_color(c, alpha)
  pcall(love.graphics.setPointSize, 1)
  for i = 1, n, 2000 do
    local stop = math.min(i + 1999, n)
    local chunk = {}
    for j = i, stop do chunk[#chunk + 1] = pts[j] end
    love.graphics.points(unpack(chunk))
  end
end

-- Pixel snapping helper. Rounds a coordinate to the nearest integer so
-- rasterization lands on the pixel grid instead of half a pixel off.
-- Applied to every draw path below to prevent Love's line/circle
-- rasterizer from producing faint anti-aliased fringes at fractional
-- coordinates (common when game logic carries float positions).
local function snap(v)
  return math.floor(v + 0.5)
end

-- Bresenham rasterizer. Appends pixel-center coordinates (x+0.5, y+0.5)
-- to pts. Used by gfx.line / gfx.tri / gfx.circ to bypass Love's
-- GL_LINES/GL_LINE_LOOP/GL_LINE_STRIP paths, which can produce
-- half-texel-sampled or anti-aliased edges even with
-- setLineStyle("rough"). Drive GL_POINTS directly for byte-identical
-- output to raylib's DrawLine / DrawCircleLines.
local function rasterize_line_into(pts, x1, y1, x2, y2)
  local dx = math.abs(x2 - x1)
  local dy = math.abs(y2 - y1)
  local sx = x1 < x2 and 1 or -1
  local sy = y1 < y2 and 1 or -1
  local err = dx - dy
  while true do
    pts[#pts + 1] = x1 + 0.5
    pts[#pts + 1] = y1 + 0.5
    if x1 == x2 and y1 == y2 then break end
    local e2 = 2 * err
    if e2 > -dy then err = err - dy; x1 = x1 + sx end
    if e2 <  dx then err = err + dx; y1 = y1 + sy end
  end
end

-- === gfx ===

-- gfx module ----------------------------------------------------------------

local gfx = {}

-- --- gfx constants + draw primitives ---
gfx.COLOR_TRUE_WHITE  = 0
gfx.COLOR_BLACK       = 1
gfx.COLOR_DARK_BLUE   = 2
gfx.COLOR_DARK_PURPLE = 3
gfx.COLOR_DARK_GREEN  = 4
gfx.COLOR_BROWN       = 5
gfx.COLOR_DARK_GRAY   = 6
gfx.COLOR_LIGHT_GRAY  = 7
gfx.COLOR_WHITE       = 8
gfx.COLOR_RED         = 9
gfx.COLOR_ORANGE      = 10
gfx.COLOR_YELLOW      = 11
gfx.COLOR_GREEN       = 12
gfx.COLOR_BLUE        = 13
gfx.COLOR_INDIGO      = 14
gfx.COLOR_PINK        = 15
gfx.COLOR_PEACH       = 16

-- Tracks the most recent gfx.clear color so love.draw can paint the
-- window backbuffer to match. Screen shake offsets the canvas blit
-- and any letterbox bars would otherwise show through as black; using
-- the same color the game cleared the canvas with keeps the bg
-- continuous through a shake.
local last_clear_color = { 0, 0, 0 }

function gfx.clear(c)
  local p = rgb(c)
  last_clear_color[1] = p[1]
  last_clear_color[2] = p[2]
  last_clear_color[3] = p[3]
  love.graphics.clear(p[1], p[2], p[3], 1.0)
end

-- Outlines are drawn as filled strips rather than "line" mode. Line
-- mode uses GL_LINE_LOOP, which is sampled at half-texel offsets on
-- some drivers and comes out slightly soft even at integer coordinates.
-- Filled rectangles are guaranteed pixel-aligned.
function gfx.rect(x, y, w, h, c, alpha)
  set_color(c, alpha)
  x, y, w, h = snap(x), snap(y), snap(w), snap(h)
  if w <= 0 or h <= 0 then return end
  if w == 1 and h == 1 then
    love.graphics.rectangle("fill", x, y, 1, 1)
    return
  end
  love.graphics.rectangle("fill", x, y, w, 1)              -- top
  if h > 1 then
    love.graphics.rectangle("fill", x, y + h - 1, w, 1)    -- bottom
  end
  if h > 2 then
    love.graphics.rectangle("fill", x, y + 1, 1, h - 2)    -- left
    if w > 1 then
      love.graphics.rectangle("fill", x + w - 1, y + 1, 1, h - 2)  -- right
    end
  end
end

function gfx.rects(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.rect(e[1], e[2], e[3], e[4], e[5], e[6])
  end
end

function gfx.rects_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.rect_ex(e[1], e[2], e[3], e[4], e[5], e[6], e[7])
  end
end

function gfx.rect_fill(x, y, w, h, c, alpha)
  set_color(c, alpha)
  x, y, w, h = snap(x), snap(y), snap(w), snap(h)
  if w <= 0 or h <= 0 then return end
  love.graphics.rectangle("fill", x, y, w, h)
end

-- Batch rects: per-entry color handled by gfx.rect_fill's own set_color.
function gfx.rects_fill(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.rect_fill(e[1], e[2], e[3], e[4], e[5], e[6])
  end
end

-- Thick rectangle outline. Same filled-strip technique as gfx.rect,
-- widened to `thickness` pixels inward from each edge, matching
-- raylib's DrawRectangleLinesEx which strokes at the outer boundary
-- and grows inward.
function gfx.rect_ex(x, y, w, h, thickness, c, alpha)
  set_color(c, alpha)
  x, y, w, h = snap(x), snap(y), snap(w), snap(h)
  local t = math.max(1, snap(thickness))
  if w <= 0 or h <= 0 then return end
  if t * 2 >= h or t * 2 >= w then
    love.graphics.rectangle("fill", x, y, w, h)
    return
  end
  love.graphics.rectangle("fill", x,         y,         w, t)       -- top
  love.graphics.rectangle("fill", x,         y + h - t, w, t)       -- bottom
  love.graphics.rectangle("fill", x,         y + t,     t, h - 2*t) -- left
  love.graphics.rectangle("fill", x + w - t, y + t,     t, h - 2*t) -- right
end

function gfx.rects_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.rect_ex(e[1], e[2], e[3], e[4], e[5], e[6], e[7])
  end
end

function gfx.line(x1, y1, x2, y2, c, alpha)
  x1, y1, x2, y2 = snap(x1), snap(y1), snap(x2), snap(y2)
  local pts = {}
  rasterize_line_into(pts, x1, y1, x2, y2)
  draw_points(pts, c, alpha)
end

-- Thick line. Draws a filled quad whose four corners sit at ±t/2 from
-- the line's endpoints, perpendicular to the segment. Matches raylib's
-- DrawLineEx, which also builds a quad from the segment normal.
function gfx.line_ex(x1, y1, x2, y2, thickness, c, alpha)
  local t = math.max(1, snap(thickness))
  if t == 1 then return gfx.line(x1, y1, x2, y2, c, alpha) end
  set_color(c, alpha)
  x1, y1, x2, y2 = snap(x1), snap(y1), snap(x2), snap(y2)
  local dx, dy = x2 - x1, y2 - y1
  local len = math.sqrt(dx*dx + dy*dy)
  if len == 0 then return end
  local nx, ny = -dy / len * t / 2, dx / len * t / 2
  love.graphics.polygon("fill",
    x1 + nx, y1 + ny,
    x2 + nx, y2 + ny,
    x2 - nx, y2 - ny,
    x1 - nx, y1 - ny)
end

-- Batch lines: iterate gfx.line so the shared rasterizer applies per
-- entry. The per-call cost in the shim is Lua->Lua, not FFI, so an
-- inline loop is the honest mirror — no cached state to hoist.
function gfx.lines(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.line(e[1], e[2], e[3], e[4], e[5], e[6])
  end
end

function gfx.lines_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.line_ex(e[1], e[2], e[3], e[4], e[5], e[6], e[7])
  end
end

function gfx.tri(x1, y1, x2, y2, x3, y3, c, alpha)
  x1, y1, x2, y2, x3, y3 =
    snap(x1), snap(y1), snap(x2), snap(y2), snap(x3), snap(y3)
  local pts = {}
  rasterize_line_into(pts, x1, y1, x2, y2)
  rasterize_line_into(pts, x2, y2, x3, y3)
  rasterize_line_into(pts, x3, y3, x1, y1)
  draw_points(pts, c, alpha)
end

function gfx.tris(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.tri(e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8])
  end
end

function gfx.tris(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.tri(e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8])
  end
end

function gfx.tri_fill(x1, y1, x2, y2, x3, y3, c, alpha)
  set_color(c, alpha)
  love.graphics.polygon("fill",
    snap(x1), snap(y1), snap(x2), snap(y2), snap(x3), snap(y3))
end

function gfx.tris_fill(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.tri_fill(e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8])
  end
end

-- Midpoint circle, 8-way symmetric. Single-pixel points, no AA.
function gfx.circ(x, y, r, c, alpha)
  x, y, r = snap(x), snap(y), snap(r)
  if r < 1 then return end
  local pts = {}
  local px, py = r, 0
  local err = 1 - r
  while px >= py do
    pts[#pts+1] = x + px + 0.5; pts[#pts+1] = y + py + 0.5
    pts[#pts+1] = x - px + 0.5; pts[#pts+1] = y + py + 0.5
    pts[#pts+1] = x + px + 0.5; pts[#pts+1] = y - py + 0.5
    pts[#pts+1] = x - px + 0.5; pts[#pts+1] = y - py + 0.5
    pts[#pts+1] = x + py + 0.5; pts[#pts+1] = y + px + 0.5
    pts[#pts+1] = x - py + 0.5; pts[#pts+1] = y + px + 0.5
    pts[#pts+1] = x + py + 0.5; pts[#pts+1] = y - px + 0.5
    pts[#pts+1] = x - py + 0.5; pts[#pts+1] = y - px + 0.5
    py = py + 1
    if err < 0 then err = err + 2*py + 1
    else px = px - 1; err = err + 2*(py - px) + 1 end
  end
  draw_points(pts, c, alpha)
end

function gfx.circs(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.circ(e[1], e[2], e[3], e[4], e[5])
  end
end

-- Span-filled circle. Filled rectangles are exact, so no AA either way.
function gfx.circ_fill(x, y, r, c, alpha)
  set_color(c, alpha)
  x, y, r = snap(x), snap(y), snap(r)
  if r < 0 then return end
  for dy = -r, r do
    local dx = math.floor(math.sqrt(r*r - dy*dy) + 0.5)
    if dx >= 0 then
      love.graphics.rectangle("fill", x - dx, y + dy, 2*dx + 1, 1)
    end
  end
end

function gfx.circs_fill(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.circ_fill(e[1], e[2], e[3], e[4], e[5])
  end
end

-- Thick circle outline: span-fill the annulus between r_inner and r.
function gfx.circ_ex(x, y, r, thickness, c, alpha)
  set_color(c, alpha)
  x, y, r = snap(x), snap(y), snap(r)
  local t = math.max(1, snap(thickness))
  if r < 1 then return end
  if t == 1 then return gfx.circ(x, y, r, c, alpha) end
  local r_inner = math.max(0, r - t + 1)
  for dy = -r, r do
    local x_out = math.floor(math.sqrt(r*r - dy*dy) + 0.5)
    if math.abs(dy) <= r_inner and r_inner > 0 then
      local x_in = math.floor(math.sqrt(r_inner*r_inner - dy*dy) + 0.5)
      if x_out > x_in then
        local width = x_out - x_in + 1
        love.graphics.rectangle("fill", x - x_out, y + dy, width, 1)
        love.graphics.rectangle("fill", x + x_in,  y + dy, width, 1)
      end
    else
      love.graphics.rectangle("fill", x - x_out, y + dy, 2*x_out + 1, 1)
    end
  end
end

function gfx.circs_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.circ_ex(e[1], e[2], e[3], e[4], e[5], e[6])
  end
end

function gfx.circs_ex(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.circ_ex(e[1], e[2], e[3], e[4], e[5], e[6])
  end
end

function gfx.px(x, y, c, alpha)
  set_color(c, alpha)
  love.graphics.points(snap(x) + 0.5, snap(y) + 0.5)
end

function gfx.pxs(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.px(e[1], e[2], e[3], e[4])
  end
end

-- --- gfx text ---

function gfx.text(text, x, y, c, alpha)
  local s = tostring(text)
  if custom_font_meta then
    draw_text_custom(s, x, y, 1, 0, c, alpha or 1.0, 0)
    return
  end
  set_color(c, alpha)
  love.graphics.print(s, snap(x), snap(y))
end

function gfx.text_ex(text, x, y, scale, rotation, c, alpha, spacing)
  local s = tostring(text)
  if custom_font_meta then
    draw_text_custom(s, x, y, scale, rotation, c, alpha, spacing or 0)
    return
  end
  set_color(c, alpha)
  love.graphics.print(s, snap(x), snap(y), rotation or 0, scale or 1, scale or 1)
end

-- Batch text: iterate gfx.text so the same custom-font and set_color
-- paths apply per entry. Simplicity over micro-FFI savings here, since
-- the shim's per-call cost is already dominated by Lua->Love crossings.
function gfx.texts(entries)
  for i = 1, #entries do
    local e = entries[i]
    gfx.text(e[1], e[2], e[3], e[4], e[5])
  end
end

-- --- gfx shaders ---

-- Shader registry and active shader state. gfx.shader_set(name) lazily
-- compiles `shaders/<name>.fs` (Love's GLSL-flavored fragment shader
-- source). The active shader is applied to the full-screen canvas blit
-- at the end of love.draw, so every gfx.* call inside _draw is captured
-- first and the post-process runs on the whole frame. gfx.shader_uniform
-- sends scalar or table values to the active shader; pcall is used so a
-- missing uniform fails silently, matching Usagi's permissive API.
-- For anything more involved, reach for love.graphics.newShader /
-- setShader / Shader:send directly.
local shader_registry = {}
local active_shader = nil

function gfx.shader_set(name)
  if not name or name == "none" then
    active_shader = nil
    return
  end
  -- Load and compile the shader if we haven't already
  if not shader_registry[name] then
    local path = "shaders/" .. name .. ".fs"
    local ok, code = pcall(love.filesystem.read, path)
    if ok and code then
      local ok2, shader = pcall(love.graphics.newShader, code)
      if ok2 then
        shader_registry[name] = shader
      else
        print("[SHADER] Failed to compile shader '" .. name .. "': " .. tostring(shader))
        shader_registry[name] = false -- Mark as failed so we don't try again
      end
    else
      print("[SHADER] Shader file not found: " .. path)
      shader_registry[name] = false
    end
  end
  -- Set the active shader (or nil if it failed to compile)
  active_shader = shader_registry[name] or nil
end

function gfx.shader_uniform(name, value)
  if not active_shader then return end
  -- Wrapped in pcall so it fails silently if the uniform isn't
  -- declared in the active shader's GLSL code.
  if type(value) == "table" then
    pcall(active_shader.send, active_shader, name, unpack(value))
  else
    pcall(active_shader.send, active_shader, name, value)
  end
end

-- --- gfx sprites ---

-- Sprites -------------------------------------------------------------------
-- sprites.png lives next to main.lua in a Usagi project. The shim loads it
-- lazily on the first sprite call so projects without sprites don't error
-- at boot. `gfx.spr(index, x, y)` uses 1-based grid indexing left-to-right,
-- top-to-bottom over cells of `usagi.SPRITE_SIZE`.

local sprite_image
local sprite_image_data  -- CPU mirror for gfx.get_spr_px readback
local sprite_image_loaded = false
local sprite_quad_cache = {}
local sprite_cols

local function load_sprites()
  if sprite_image_loaded then return sprite_image end
  sprite_image_loaded = true
  if love.filesystem.getInfo("sprites.png") then
    sprite_image_data = love.image.newImageData("sprites.png")
    sprite_image = love.graphics.newImage(sprite_image_data)
    sprite_image:setFilter("nearest", "nearest")
    sprite_cols = math.floor(sprite_image:getWidth() / usagi.SPRITE_SIZE)
  end
  return sprite_image
end

local function quad_for_index(index)
  if index < 1 or not sprite_image then return nil end
  if not sprite_cols or sprite_cols <= 0 then return nil end
  local cached = sprite_quad_cache[index]
  if cached then return cached end
  local sz = usagi.SPRITE_SIZE
  if sz <= 0 then return nil end
  local col = (index - 1) % sprite_cols
  local row = math.floor((index - 1) / sprite_cols)
  if row * sz >= sprite_image:getHeight() then return nil end
  local q = love.graphics.newQuad(col * sz, row * sz, sz, sz,
    sprite_image:getWidth(), sprite_image:getHeight())
  sprite_quad_cache[index] = q
  return q
end

function gfx.spr(index, x, y, alpha)
  local img = load_sprites()
  if not img then return end
  local q = quad_for_index(index)
  if not q then return end
  love.graphics.setColor(1, 1, 1, alpha or 1.0)
  love.graphics.draw(img, q, snap(x), snap(y))
end

function gfx.spr_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha)
  local img = load_sprites()
  if not img then return end
  local q = quad_for_index(index)
  if not q then return end
  local sz = usagi.SPRITE_SIZE
  local sx = flip_x and -1 or 1
  local sy = flip_y and -1 or 1
  set_color(tint, alpha)
  -- Rotate around sprite center: position the draw at (x + sz/2, y + sz/2)
  -- and use (sz/2, sz/2) as the origin so the sprite stays at (x, y) and
  -- rotates in place.
  love.graphics.draw(img, q, snap(x + sz / 2), snap(y + sz / 2),
    rotation or 0, sx, sy, sz / 2, sz / 2)
end

function gfx.sspr(sx, sy, sw, sh, dx, dy, alpha)
  local img = load_sprites()
  if not img then return end
  local q = love.graphics.newQuad(sx, sy, sw, sh,
    img:getWidth(), img:getHeight())
  love.graphics.setColor(1, 1, 1, alpha or 1.0)
  love.graphics.draw(img, q, snap(dx), snap(dy))
end

function gfx.sspr_ex(sx, sy, sw, sh, dx, dy, dw, dh,
                     flip_x, flip_y, rotation, tint, alpha)
  local img = load_sprites()
  if not img then return end
  local q = love.graphics.newQuad(sx, sy, sw, sh,
    img:getWidth(), img:getHeight())
  local scale_x = (dw / sw) * (flip_x and -1 or 1)
  local scale_y = (dh / sh) * (flip_y and -1 or 1)
  set_color(tint, alpha)
  love.graphics.draw(img, q, snap(dx + dw / 2), snap(dy + dh / 2),
    rotation or 0, scale_x, scale_y, sw / 2, sh / 2)
end

-- Batch sspr: hoist Quad + tint + flip out of the loop (the singular
-- sspr_ex rebuilds a Quad per call, which the whole point of batching
-- is to avoid). Origin is in source-pixel space, so the destination
-- center offset plus (sw/2, sh/2) origin keeps (x, y) at the visual
-- top-left at rotation 0, matching the singular variant.
function gfx.sspr_batch(sx, sy, sw, sh, positions, dw, dh,
                        flip_x, flip_y, rotation, tint, alpha)
  local img = load_sprites()
  if not img then return end
  local q = love.graphics.newQuad(sx, sy, sw, sh,
    img:getWidth(), img:getHeight())
  set_color(tint, alpha)
  local scale_x = (dw / sw) * (flip_x and -1 or 1)
  local scale_y = (dh / sh) * (flip_y and -1 or 1)
  local ox, oy = sw / 2, sh / 2
  local half_w, half_h = dw / 2, dh / 2
  local rot = rotation or 0
  for i = 1, #positions - 1, 2 do
    local x, y = positions[i], positions[i + 1]
    love.graphics.draw(img, q, snap(x + half_w), snap(y + half_h),
      rot, scale_x, scale_y, ox, oy)
  end
end

local function swapped_sheet(swaps)
  load_sprites()
  return swapped_image("sheet", sprite_image_data, swaps)
end

function gfx.spr_swapped(index, x, y, swaps, alpha)
  local img = swapped_sheet(swaps) or load_sprites()
  if not img then return end
  local q = quad_for_index(index)
  if not q then return end
  love.graphics.setColor(1, 1, 1, alpha or 1.0)
  love.graphics.draw(img, q, snap(x), snap(y))
end

function gfx.spr_swapped_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha, swaps)
  local img = swapped_sheet(swaps) or load_sprites()
  if not img then return end
  local q = quad_for_index(index)
  if not q then return end
  local sz = usagi.SPRITE_SIZE
  set_color(tint, alpha)
  love.graphics.draw(img, q, snap(x + sz / 2), snap(y + sz / 2),
    rotation or 0, flip_x and -1 or 1, flip_y and -1 or 1, sz / 2, sz / 2)
end

function gfx.sspr_swapped(sx, sy, sw, sh, dx, dy, swaps, alpha)
  local img = swapped_sheet(swaps) or load_sprites()
  if not img then return end
  local q = love.graphics.newQuad(sx, sy, sw, sh, img:getWidth(), img:getHeight())
  love.graphics.setColor(1, 1, 1, alpha or 1.0)
  love.graphics.draw(img, q, snap(dx), snap(dy))
end

function gfx.sspr_swapped_ex(sx, sy, sw, sh, dx, dy, dw, dh,
                            flip_x, flip_y, rotation, tint, alpha, swaps)
  local img = swapped_sheet(swaps) or load_sprites()
  if not img then return end
  local q = love.graphics.newQuad(sx, sy, sw, sh, img:getWidth(), img:getHeight())
  set_color(tint, alpha)
  love.graphics.draw(img, q, snap(dx + dw / 2), snap(dy + dh / 2),
    rotation or 0, (dw / sw) * (flip_x and -1 or 1), (dh / sh) * (flip_y and -1 or 1),
    sw / 2, sh / 2)
end

-- --- gfx named images ---

-- Custom named images -------------------------------------------------------
-- gfx.img family loads `sprites/<name>.png` lazily on first use. Names
-- without a `.png` suffix get one appended, and paths that don't already
-- start with `sprites/` are prefixed. Mirrors the spr / sspr family but
-- operates on a standalone image file rather than a sprites.png cell.
local img_cache = {}

local function resolve_img_path(name)
  local rel = name
  if not rel:lower():match("%.png$") then
    rel = rel .. ".png"
  end
  if rel:sub(1, 8) ~= "sprites/" then
    rel = "sprites/" .. rel
  end
  return rel
end

local function load_img(name)
  local cached = img_cache[name]
  if cached ~= nil then return cached or nil end
  local path = resolve_img_path(name)
  if not love.filesystem.getInfo(path) then
    img_cache[name] = false
    return nil
  end
  local img = love.graphics.newImage(path)
  img:setFilter("nearest", "nearest")
  img_cache[name] = img
  return img
end

function gfx.has_img(name)
  return load_img(name) ~= nil
end

function gfx.img_size(name)
  local img = load_img(name)
  if not img then return nil, nil end
  return img:getDimensions()
end

local img_data_cache = {}

local function load_img_data(name)
  local cached = img_data_cache[name]
  if cached ~= nil then return cached or nil end
  local path = resolve_img_path(name)
  if not love.filesystem.getInfo(path) then
    img_data_cache[name] = false
    return nil
  end
  local data = love.image.newImageData(path)
  img_data_cache[name] = data
  return data
end

local function swapped_img(name, swaps)
  return swapped_image("img:" .. name, load_img_data(name), swaps)
end

function gfx.img(name, x, y, alpha)
  local img = load_img(name)
  if not img then return end
  love.graphics.setColor(1, 1, 1, alpha or 1.0)
  love.graphics.draw(img, snap(x), snap(y))
end

function gfx.img_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha)
  local img = load_img(name)
  if not img then return end
  local w, h = img:getDimensions()
  local sx = flip_x and -1 or 1
  local sy = flip_y and -1 or 1
  set_color(tint, alpha)
  love.graphics.draw(img, snap(x + w / 2), snap(y + h / 2),
    rotation or 0, sx, sy, w / 2, h / 2)
end

function gfx.img_sspr(name, sx, sy, sw, sh, dx, dy, alpha)
  local img = load_img(name)
  if not img then return end
  local q = love.graphics.newQuad(sx, sy, sw, sh,
    img:getWidth(), img:getHeight())
  love.graphics.setColor(1, 1, 1, alpha or 1.0)
  love.graphics.draw(img, q, snap(dx), snap(dy))
end

function gfx.img_sspr_ex(name, sx, sy, sw, sh, dx, dy, dw, dh,
                         flip_x, flip_y, rotation, tint, alpha)
  local img = load_img(name)
  if not img then return end
  local q = love.graphics.newQuad(sx, sy, sw, sh,
    img:getWidth(), img:getHeight())
  local scale_x = (dw / sw) * (flip_x and -1 or 1)
  local scale_y = (dh / sh) * (flip_y and -1 or 1)
  set_color(tint, alpha)
  love.graphics.draw(img, q, snap(dx + dw / 2), snap(dy + dh / 2),
    rotation or 0, scale_x, scale_y, sw / 2, sh / 2)
end

function gfx.img_sspr_batch(name, sx, sy, sw, sh, positions, dw, dh,
                            flip_x, flip_y, rotation, tint, alpha)
  local img = load_img(name)
  if not img then return end
  local q = love.graphics.newQuad(sx, sy, sw, sh,
    img:getWidth(), img:getHeight())
  set_color(tint, alpha)
  local scale_x = (dw / sw) * (flip_x and -1 or 1)
  local scale_y = (dh / sh) * (flip_y and -1 or 1)
  local ox, oy = sw / 2, sh / 2
  local half_w, half_h = dw / 2, dh / 2
  local rot = rotation or 0
  for i = 1, #positions - 1, 2 do
    local x, y = positions[i], positions[i + 1]
    love.graphics.draw(img, q, snap(x + half_w), snap(y + half_h),
      rot, scale_x, scale_y, ox, oy)
  end
end

function gfx.img_swapped(name, x, y, swaps, alpha)
  local img = swapped_img(name, swaps) or load_img(name)
  if not img then return end
  love.graphics.setColor(1, 1, 1, alpha or 1.0)
  love.graphics.draw(img, snap(x), snap(y))
end

-- --- Engine draw buffers (v2.9) ---

-- The engine registers gfx.buffer / gfx.buffer_addr /
-- gfx.sspr_batch_buf / gfx.img_sspr_batch_buf (core/api/gfx/buffer.rs): the
-- engine owns a pinned f32 buffer, hands its address to Lua once, and game
-- code fills it via ffi.cast("float*", gfx.buffer_addr(buf)) with plain
-- JIT-compiled stores — zero engine crossings per sprite. This section
-- mirrors that family so the same game code runs under Love unchanged:
-- buffers are LuaJIT FFI float arrays and the *_batch_buf calls draw
-- through one reused love.graphics.SpriteBatch per texture (Love's
-- closest equivalent of the engine's single-glDrawArrays batch).
--
-- Contract parity with the engine (v2.2.3): buffer_addr returns a pointer
-- handle — lightuserdata on the engine, the float* cdata here — never a
-- number. ffi.cast("float*", ...) accepts both, and the pointer never
-- round-trips through a Lua number (double), which truncates above 2^53.
-- - gfx.buffer(n) reserves n f32 slots (2 per sprite); capacity is fixed
--   for the buffer's lifetime (engine-side buffers are pinned for the
--   session), so a cached float* never dangles.
-- - count sprites consume 2*count slots starting at slot 0; a count that
--   exceeds capacity errors before any draw, like buffer.rs does.
-- - flip/rotation/tint/alpha semantics match gfx.sspr_batch above.

local ffi_available = ffi ~= nil

if ffi_available then
  local buf_meta = {}

  function buf_meta.addr(buf)
    -- v2.2.3 parity: the float* cdata itself (never tonumber() — a Lua
    -- number is a double and silently truncates the pointer above 2^53).
    return buf._data
  end

  function buf_meta.cap(buf)
    return buf._cap
  end

  function gfx.buffer(capacity)
    capacity = math.floor(capacity or 0)
    if capacity < 0 then
      error("gfx.buffer: capacity must be >= 0", 2)
    end
    return setmetatable({ _data = ffi.new("float[?]", capacity), _cap = capacity }, buf_meta)
  end

  function gfx.buffer_addr(buf)
    if type(buf) ~= "table" or buf._data == nil then
      error("gfx.buffer_addr: expected a buffer from gfx.buffer", 2)
    end
    -- v2.2.3 parity: return the float* cdata (the engine returns a
    -- lightuserdata) — ffi.cast("float*", ...) consumes both verbatim.
    return buf._data
  end

  -- One SpriteBatch per texture, sized to the largest fill seen so far and
  -- reused across frames (batch:clear() per frame; a bigger fill than the
  -- cached capacity recreates it once). This keeps the steady state
  -- allocation-free, matching the engine's persistent vertex buffer.
  local buffer_batch_cache = {}

  local function batch_for(img, max_sprites)
    local entry = buffer_batch_cache[img]
    if entry == nil or entry.cap < max_sprites then
      entry = {
        batch = love.graphics.newSpriteBatch(img, max_sprites, "dynamic"),
        cap = max_sprites,
      }
      buffer_batch_cache[img] = entry
    end
    return entry.batch
  end

  local function validate_buf(fn_name, buf, count)
    if type(buf) ~= "table" or buf._data == nil then
      error(fn_name .. ": expected a buffer from gfx.buffer", 3)
    end
    count = math.floor(count or 0)
    if count < 0 then
      error(fn_name .. ": count must be a finite number >= 0", 3)
    end
    if count * 2 > buf._cap then
      error(("%s: %d sprites exceed the buffer capacity of %d sprites")
        :format(fn_name, count, buf._cap / 2), 3)
    end
    return count
  end

  function gfx.sspr_batch_buf(buf, count, sx, sy, sw, sh, dw, dh,
                              flip_x, flip_y, rotation, tint, alpha)
    local img = load_sprites()
    if not img then return end
    count = validate_buf("gfx.sspr_batch_buf", buf, count)
    if count == 0 then return end
    local q = love.graphics.newQuad(sx, sy, sw, sh,
      img:getWidth(), img:getHeight())
    set_color(tint, alpha)
    local scale_x = (dw / sw) * (flip_x and -1 or 1)
    local scale_y = (dh / sh) * (flip_y and -1 or 1)
    local ox, oy = sw / 2, sh / 2
    local half_w, half_h = dw / 2, dh / 2
    local rot = rotation or 0
    local p = ffi.cast("const float*", buf._data)
    local batch = batch_for(img, count)
    batch:clear()
    for i = 0, count - 1 do
      local x, y = p[2 * i], p[2 * i + 1]
      batch:add(q, snap(x + half_w), snap(y + half_h),
        rot, scale_x, scale_y, ox, oy)
    end
    batch:flush()
    love.graphics.draw(batch)
  end

  function gfx.img_sspr_batch_buf(name, buf, count, sx, sy, sw, sh, dw, dh,
                                  flip_x, flip_y, rotation, tint, alpha)
    local img = load_img(name)
    if not img then return end
    count = validate_buf("gfx.img_sspr_batch_buf", buf, count)
    if count == 0 then return end
    local q = love.graphics.newQuad(sx, sy, sw, sh,
      img:getWidth(), img:getHeight())
    set_color(tint, alpha)
    local scale_x = (dw / sw) * (flip_x and -1 or 1)
    local scale_y = (dh / sh) * (flip_y and -1 or 1)
    local ox, oy = sw / 2, sh / 2
    local half_w, half_h = dw / 2, dh / 2
    local rot = rotation or 0
    local p = ffi.cast("const float*", buf._data)
    local batch = batch_for(img, count)
    batch:clear()
    for i = 0, count - 1 do
      local x, y = p[2 * i], p[2 * i + 1]
      batch:add(q, snap(x + half_w), snap(y + half_h),
        rot, scale_x, scale_y, ox, oy)
    end
    batch:flush()
    love.graphics.draw(batch)
  end

  -- v2.2.4 parity: buf:put / buf:pack exist on the engine under both
  -- backends, so the shim carries them here too. pack needs
  -- string.pack-shaped input; LuaJIT has no string.pack, so the method
  -- errors clearly if a luajit game calls it (the FFI path is the luajit
  -- fill mechanism anyway).
  function buf_meta.put(buf, slot, x, y)
    if slot < 0 or slot * 2 + 1 >= buf._cap then
      error(("buf:put: slot %d out of capacity of %d sprites")
        :format(slot, buf._cap / 2), 3)
    end
    buf._data[slot * 2] = x
    buf._data[slot * 2 + 1] = y
  end

  function buf_meta.pack(buf, bytes)
    if string.pack == nil then
      error("buf:pack: string.pack is missing on this Lua (use the FFI fill under LuaJIT)", 3)
    end
    if #bytes % 4 ~= 0 then
      error(("buf:pack: byte length %d is not a multiple of 4 (pack with 'f' fields)")
        :format(#bytes), 3)
    end
    local n = #bytes / 4
    if n > buf._cap then
      error(("buf:pack: %d floats exceed the buffer capacity of %d floats")
        :format(n, buf._cap), 3)
    end
    local pos = 1
    for i = 0, n - 1 do
      local v
      v, pos = string.unpack("<f", bytes, pos)
      buf._data[i] = v
    end
  end
else
  -- v2.2.4: plain-Lua fallback so a lua55 game's buffer code runs under
  -- Love unchanged (Love normally ships LuaJIT and takes the FFI branch
  -- above). Same contract: fixed capacity, x/y pairs from slot 0,
  -- over-capacity fills error before any draw. buffer_addr has no real
  -- pointer to hand out without the FFI, so it returns an opaque handle
  -- (games that ffi.cast it need the FFI branch).
  local buf_meta = {}

  function buf_meta.addr(buf)
    return buf
  end

  function buf_meta.cap(buf)
    return buf._cap
  end

  function buf_meta.put(buf, slot, x, y)
    if slot < 0 or slot * 2 + 1 >= buf._cap then
      error(("buf:put: slot %d out of capacity of %d sprites")
        :format(slot, buf._cap / 2), 3)
    end
    buf._data[slot * 2 + 1] = x
    buf._data[slot * 2 + 2] = y
  end

  function buf_meta.pack(buf, bytes)
    if #bytes % 4 ~= 0 then
      error(("buf:pack: byte length %d is not a multiple of 4 (pack with 'f' fields)")
        :format(#bytes), 3)
    end
    local n = #bytes / 4
    if n > buf._cap then
      error(("buf:pack: %d floats exceed the buffer capacity of %d floats")
        :format(n, buf._cap), 3)
    end
    local pos = 1
    for i = 1, n do
      local v
      v, pos = string.unpack("<f", bytes, pos)
      buf._data[i] = v
    end
  end

  function gfx.buffer(capacity)
    capacity = math.floor(capacity or 0)
    if capacity < 0 then
      error("gfx.buffer: capacity must be >= 0", 2)
    end
    return setmetatable({ _data = {}, _cap = capacity }, buf_meta)
  end

  function gfx.buffer_addr(buf)
    if type(buf) ~= "table" or buf._data == nil then
      error("gfx.buffer_addr: expected a buffer from gfx.buffer", 2)
    end
    return buf
  end

  -- One SpriteBatch per texture, sized to the largest fill seen so far
  -- and reused across frames — the same allocation-free steady state as
  -- the FFI branch above.
  local buffer_batch_cache = {}

  local function batch_for(img, max_sprites)
    local entry = buffer_batch_cache[img]
    if entry == nil or entry.cap < max_sprites then
      entry = {
        batch = love.graphics.newSpriteBatch(img, max_sprites, "dynamic"),
        cap = max_sprites,
      }
      buffer_batch_cache[img] = entry
    end
    return entry.batch
  end

  local function validate_buf(fn_name, buf, count)
    if type(buf) ~= "table" or buf._data == nil then
      error(fn_name .. ": expected a buffer from gfx.buffer", 3)
    end
    count = math.floor(count or 0)
    if count < 0 then
      error(fn_name .. ": count must be a finite number >= 0", 3)
    end
    if count * 2 > buf._cap then
      error(("%s: %d sprites exceed the buffer capacity of %d sprites")
        :format(fn_name, count, buf._cap / 2), 3)
    end
    return count
  end

  function gfx.sspr_batch_buf(buf, count, sx, sy, sw, sh, dw, dh,
                              flip_x, flip_y, rotation, tint, alpha)
    local img = load_sprites()
    if not img then return end
    count = validate_buf("gfx.sspr_batch_buf", buf, count)
    if count == 0 then return end
    local q = love.graphics.newQuad(sx, sy, sw, sh,
      img:getWidth(), img:getHeight())
    set_color(tint, alpha)
    local scale_x = (dw / sw) * (flip_x and -1 or 1)
    local scale_y = (dh / sh) * (flip_y and -1 or 1)
    local ox, oy = sw / 2, sh / 2
    local half_w, half_h = dw / 2, dh / 2
    local rot = rotation or 0
    local p = buf._data
    local batch = batch_for(img, count)
    batch:clear()
    for i = 0, count - 1 do
      local x, y = p[2 * i + 1], p[2 * i + 2]
      batch:add(q, snap(x + half_w), snap(y + half_h),
        rot, scale_x, scale_y, ox, oy)
    end
    batch:flush()
    love.graphics.draw(batch)
  end

  function gfx.img_sspr_batch_buf(name, buf, count, sx, sy, sw, sh, dw, dh,
                                  flip_x, flip_y, rotation, tint, alpha)
    local img = load_img(name)
    if not img then return end
    count = validate_buf("gfx.img_sspr_batch_buf", buf, count)
    if count == 0 then return end
    local q = love.graphics.newQuad(sx, sy, sw, sh,
      img:getWidth(), img:getHeight())
    set_color(tint, alpha)
    local scale_x = (dw / sw) * (flip_x and -1 or 1)
    local scale_y = (dh / sh) * (flip_y and -1 or 1)
    local ox, oy = sw / 2, sh / 2
    local half_w, half_h = dw / 2, dh / 2
    local rot = rotation or 0
    local p = buf._data
    local batch = batch_for(img, count)
    batch:clear()
    for i = 0, count - 1 do
      local x, y = p[2 * i + 1], p[2 * i + 2]
      batch:add(q, snap(x + half_w), snap(y + half_h),
        rot, scale_x, scale_y, ox, oy)
    end
    batch:flush()
    love.graphics.draw(batch)
  end
end

function gfx.img_swapped_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha, swaps)
  local img = swapped_img(name, swaps) or load_img(name)
  if not img then return end
  local w, h = img:getDimensions()
  set_color(tint, alpha)
  love.graphics.draw(img, snap(x + w / 2), snap(y + h / 2),
    rotation or 0, flip_x and -1 or 1, flip_y and -1 or 1, w / 2, h / 2)
end

function gfx.img_sspr_swapped(name, sx, sy, sw, sh, dx, dy, swaps, alpha)
  local img = swapped_img(name, swaps) or load_img(name)
  if not img then return end
  local q = love.graphics.newQuad(sx, sy, sw, sh, img:getWidth(), img:getHeight())
  love.graphics.setColor(1, 1, 1, alpha or 1.0)
  love.graphics.draw(img, q, snap(dx), snap(dy))
end

function gfx.img_sspr_swapped_ex(name, sx, sy, sw, sh, dx, dy, dw, dh,
                                flip_x, flip_y, rotation, tint, alpha, swaps)
  local img = swapped_img(name, swaps) or load_img(name)
  if not img then return end
  local q = love.graphics.newQuad(sx, sy, sw, sh, img:getWidth(), img:getHeight())
  set_color(tint, alpha)
  love.graphics.draw(img, q, snap(dx + dw / 2), snap(dy + dh / 2),
    rotation or 0, (dw / sw) * (flip_x and -1 or 1), (dh / sh) * (flip_y and -1 or 1),
    sw / 2, sh / 2)
end

function gfx.get_img_px(name, x, y)
  local data = load_img_data(name)
  if not data then return nil, nil, nil, nil end
  local xi, yi = snap(x), snap(y)
  local w, h = data:getDimensions()
  if xi < 0 or yi < 0 or xi >= w or yi >= h then return nil, nil, nil, nil end
  local r, g, b, a = data:getPixel(xi, yi)
  if a == 0 then return nil, nil, nil, nil end
  local r8 = math.floor(r * 255 + 0.5)
  local g8 = math.floor(g * 255 + 0.5)
  local b8 = math.floor(b * 255 + 0.5)
  return r8, g8, b8, palette_slot_for(r8, g8, b8)
end

-- --- gfx shader chain ---

-- gfx.shader_chain(names | nil) queues the engine's ordered multi-pass
-- post chain (docs/0003 P3.2, cap 4). Love's setShader is single-pass per
-- blit, so the shim runs the chain as its LAST pass - the closest honest
-- approximation without a hand-rolled ping-pong over canvases (v1 note).
-- nil returns to the shader_set semantics, mirroring the engine.
local chain_note_shown = false

function gfx.shader_chain(names)
  if not names then
    active_shader = nil
    return
  end
  if type(names) ~= "table" or #names == 0 then
    error("gfx.shader_chain: the list is empty - pass shader names or nil", 2)
  end
  if not chain_note_shown then
    chain_note_shown = true
    print("[SHIM] gfx.shader_chain: Love's setShader is single-pass; the chain "
      .. "runs as its last pass ('" .. tostring(names[#names]) .. "')")
  end
  -- Compile every pass through the shader_set machinery (same registry,
  -- same lazy load), then post the last pass.
  for i = 1, #names do
    gfx.shader_set(names[i])
  end
end

-- --- gfx render targets ---

-- gfx.target_* (docs/0003 P3.1) on Love canvases. target_new creates the
-- Canvas eagerly (Love allows it from any callback; the engine defers to
-- the frame loop - here nothing defers). target_begin/end keep the shim's
-- own canvas stack: Love's setCanvas() restores the screen, so the pop
-- re-binds the pushed parent explicitly (getCanvas + setCanvas, the same
-- round-trip the engine does through EndTextureMode). The clip force-end
-- rule matches the engine: an open scissor cannot survive the switch.
-- target_px is a per-call GPU->CPU copy, exactly like the engine, via
-- Canvas:newImageData (expensive - do not use per-pixel in hot loops).
local target_registry = {}
local target_stack = {}

function gfx.target_new(name, w, h, opts)
  if type(name) ~= "string" or name == "" then
    error("gfx.target_new: name must be non-empty", 2)
  end
  w = math.floor(w or 0)
  h = math.floor(h or 0)
  if w <= 0 or h <= 0 then
    error("gfx.target_new: width and height must be > 0, got " .. w .. "x" .. h, 2)
  end
  local linear = false
  if type(opts) == "table" then
    for k, v in pairs(opts) do
      if k == "filter" then
        if v == "point" then linear = false
        elseif v == "linear" then linear = true
        else error("gfx.target_new: opts.filter must be \"point\" or \"linear\"", 2) end
      else
        error("gfx.target_new: unknown opt '" .. tostring(k) .. "' (v1 accepts filter only)", 2)
      end
    end
  end
  local ok, canvas = pcall(love.graphics.newCanvas, w, h, { filter = linear and "linear" or "nearest" })
  if not ok then
    error("gfx.target_new: canvas creation failed: " .. tostring(canvas), 2)
  end
  target_registry[name] = canvas
  return true
end

function gfx.target_begin(name)
  local canvas = target_registry[name]
  if not canvas then
    error("gfx.target_begin: no target '" .. tostring(name) .. "'", 2)
  end
  if #target_stack > 0 then
    error("gfx.target_begin: a target is already open (stack depth 1) - call gfx.target_end first", 2)
  end
  -- Engine rule: an open clip cannot survive the switch (scissor rects are
  -- in the switched-away target's pixels).
  if gfx._clip_active then
    love.graphics.setScissor()
    gfx._clip_active = false
  end
  local ok, current = pcall(love.graphics.getCanvas)
  target_stack[#target_stack + 1] = ok and current or nil
  love.graphics.setCanvas(canvas)
  return true
end

function gfx.target_end()
  local parent = table.remove(target_stack)
  if not parent then
    error("gfx.target_end: no target is open", 2)
  end
  if parent then
    love.graphics.setCanvas(parent)
  else
    love.graphics.setCanvas()
  end
  return true
end

function gfx.target_draw(name, x, y, alpha)
  local canvas = target_registry[name]
  if not canvas then
    error("gfx.target_draw: no target '" .. tostring(name) .. "'", 2)
  end
  love.graphics.setColor(1, 1, 1, alpha or 1)
  love.graphics.draw(canvas, snap(x), snap(y))
  love.graphics.setColor(1, 1, 1, 1)
end

function gfx.target_size(name)
  local canvas = target_registry[name]
  if not canvas then return nil, nil end
  return canvas:getWidth(), canvas:getHeight()
end

function gfx.target_px(name, x, y)
  local canvas = target_registry[name]
  if not canvas then return nil, nil, nil, nil end
  local w, h = canvas:getWidth(), canvas:getHeight()
  local xi, yi = snap(x), snap(y)
  if xi < 0 or yi < 0 or xi >= w or yi >= h then return nil, nil, nil, nil end
  local data = canvas:newImageData(xi, yi, 1, 1)
  local r, g, b, a = data:getPixel(0, 0)
  return math.floor(r * 255 + 0.5), math.floor(g * 255 + 0.5),
    math.floor(b * 255 + 0.5), math.floor(a * 255 + 0.5)
end

-- --- gfx per-sprite shaders ---

-- gfx.sprite_shader_* (docs/0003 P3.3) is a REAL port on Love: the engine
-- scopes a shader to emit-time draws (its BeginShaderMode equivalent), and
-- love.graphics.setShader does exactly that during _draw. The scope binds
-- at the sprite_shader_set call (or at the next _draw entry when set from
-- _init) and releases on sprite_shader_set(nil); the shim's love.draw
-- resets it around the engine-side overlay draws (flash/transition) the
-- same way the engine's DrawScope drop does. Uniforms go through
-- Shader:send (pcall-guarded, matching the permissive post-shader API).
-- Same file conventions as the post shaders: shaders/<name>.fs (+ .vs).
local sprite_shader_registry = {}
local sprite_shader_scope = nil

local function load_sprite_shader(name)
  local cached = sprite_shader_registry[name]
  if cached ~= nil then return cached or nil end
  local path = "shaders/" .. name .. ".fs"
  local ok, code = pcall(love.filesystem.read, path)
  if ok and code then
    local ok2, shader = pcall(love.graphics.newShader, code)
    if ok2 then
      sprite_shader_registry[name] = shader
      return shader
    end
    print("[SHIM] sprite shader '" .. name .. "' failed to compile: " .. tostring(shader))
    sprite_shader_registry[name] = false
    return nil
  end
  print("[SHIM] sprite shader file not found: " .. path)
  sprite_shader_registry[name] = false
  return nil
end

function gfx.sprite_shader_load(name)
  if type(name) ~= "string" or name == "" then
    error("gfx.sprite_shader_load: name must be non-empty", 2)
  end
  -- Love allows eager creation; load now so set_active works same-frame.
  load_sprite_shader(name)
  return true
end

function gfx.sprite_shader_set(name)
  if not name then
    sprite_shader_scope = nil
    love.graphics.setShader()
    return
  end
  local shader = load_sprite_shader(name)
  if not shader then
    error("gfx.sprite_shader_set: sprite shader '" .. tostring(name)
      .. "' failed to load (see the [SHIM] log)", 2)
  end
  sprite_shader_scope = shader
  love.graphics.setShader(shader)
end

function gfx.sprite_shader_uniform(a, b, c)
  local shader, uname, value
  if c ~= nil then
    shader = sprite_shader_registry[a]
    uname, value = b, c
  else
    shader = sprite_shader_scope
    uname, value = a, b
  end
  if not shader then
    error("gfx.sprite_shader_uniform: no sprite shader is active (set one "
      .. "with sprite_shader_set first, or pass the shader name)", 2)
  end
  if type(value) == "table" then
    pcall(shader.send, shader, uname, unpack(value))
  else
    pcall(shader.send, shader, uname, value)
  end
end

function gfx.sprite_shader_active()
  for name, shader in pairs(sprite_shader_registry) do
    if shader == sprite_shader_scope then return name end
  end
  return nil
end

-- --- gpu / compute (no-op on Love) ---

-- The desktop-GL family (compute, SSBOs, the GPU batch draws and the
-- particle pool) has no Love equivalent: Love never exposes compute
-- shaders or SSBOs. Ported code keeps RUNNING through placeholder
-- tokens - compute_load / ssbo_create return lightweight tables the
-- other calls accept and ignore - and gfx.gpu_caps().compute stays
-- false, which is the documented probe-and-fallback signal (the same
-- contract engine code uses on the GL-3.3 stub targets).
local gpu_note_shown = false
local function gpu_note(fn_name)
  if not gpu_note_shown then
    gpu_note_shown = true
    print("[SHIM] " .. fn_name .. ": compute/SSBO has no Love equivalent; "
      .. "calls are accepted no-ops (probe gfx.gpu_caps().compute first)")
  end
end

function gfx.gpu_caps()
  local gl_version
  local ok, _, _, version = pcall(love.graphics.getRendererInfo)
  if ok then gl_version = version end
  return {
    backend = "love",
    gl = gl_version,
    compute = false,
    particles = false,
  }
end

function gfx.compute_load(source)
  gpu_note("gfx.compute_load")
  return {}
end

function gfx.compute_unload(program) end

function gfx.compute_uniform(program, name, value) end

function gfx.compute_dispatch(program, gx, gy, gz, buffers)
  gpu_note("gfx.compute_dispatch")
end

function gfx.ssbo_create(size_bytes, init, usage)
  gpu_note("gfx.ssbo_create")
  return { size = math.floor(size_bytes or 0) }
end

function gfx.ssbo_write(ssbo, offset_bytes, data)
  gpu_note("gfx.ssbo_write")
end

function gfx.ssbo_read(ssbo, count_bytes, offset_bytes)
  gpu_note("gfx.ssbo_read")
  return nil
end

function gfx.ssbo_copy(src, dst, count_bytes, src_offset, dst_offset)
  gpu_note("gfx.ssbo_copy")
end

function gfx.ssbo_size(ssbo)
  return (type(ssbo) == "table" and ssbo.size) or 0
end

function gfx.ssbo_unload(ssbo)
  gpu_note("gfx.ssbo_unload")
end

function gfx.gpu_points_draw(ssbo, count, size, mode)
  gpu_note("gfx.gpu_points_draw")
end

function gfx.gpu_pxs_draw(src, count)
  gpu_note("gfx.gpu_pxs_draw")
end

function gfx.gpu_lines_draw(src, count)
  gpu_note("gfx.gpu_lines_draw")
end

function gfx.gpu_rects_fill_draw(src, count)
  gpu_note("gfx.gpu_rects_fill_draw")
end

function gfx.gpu_circs_fill_draw(src, count)
  gpu_note("gfx.gpu_circs_fill_draw")
end

function gfx.gpu_tris_fill_draw(src, count)
  gpu_note("gfx.gpu_tris_fill_draw")
end

function gfx.gpu_sspr_draw(ssbo, count, sx, sy, sw, sh, dw, dh, flip_x, flip_y, tint, alpha)
  gpu_note("gfx.gpu_sspr_draw")
end

function gfx.sheet_bind(unit, access, format)
  gpu_note("gfx.sheet_bind")
end

function gfx.image_bind(name, unit, access, format)
  gpu_note("gfx.image_bind")
end

function gfx.image_unbind(unit)
  gpu_note("gfx.image_unbind")
end

function gfx.gpu_part_init(cap)
  gpu_note("gfx.gpu_part_init")
end

function gfx.gpu_part_spawn(specs)
  gpu_note("gfx.gpu_part_spawn")
end

function gfx.gpu_part_count()
  return 0
end

function gfx.gpu_part_clear() end

function gfx.gpu_part_draw() end

function gfx.gpu_part_attractor(x, y, strength, radius) end

function gfx.gpu_part_attractor_clear() end

-- --- gfx pixel readback ---

-- Pixel readback -----------------------------------------------------------
-- gfx.get_px returns r, g, b, palette_index for the screen pixel at
-- (x, y). The screen is snapshotted from the canvas at the end of each
-- love.draw, so the first call returns nil (no snapshot yet); subsequent
-- frames see the previous frame's pixels. RGB is reported as 0..255
-- ints to match Usagi. palette_index is the 1-based slot if the color
-- matches the active palette exactly, or nil otherwise.

local screen_snapshot
local snapshot_requested = false

local function palette_slot_for(r8, g8, b8)
  for i = 1, 16 do
    local p = PALETTE[i]
    if p
        and math.floor(p[1] * 255 + 0.5) == r8
        and math.floor(p[2] * 255 + 0.5) == g8
        and math.floor(p[3] * 255 + 0.5) == b8 then
      return i
    end
  end
  return nil
end

function gfx.get_px(x, y)
  snapshot_requested = true
  if not screen_snapshot then return nil, nil, nil, nil end
  local xi, yi = snap(x), snap(y)
  if xi < 0 or yi < 0 or xi >= usagi.GAME_W or yi >= usagi.GAME_H then
    return nil, nil, nil, nil
  end
  local r, g, b = screen_snapshot:getPixel(xi, yi)
  local r8 = math.floor(r * 255 + 0.5)
  local g8 = math.floor(g * 255 + 0.5)
  local b8 = math.floor(b * 255 + 0.5)
  return r8, g8, b8, palette_slot_for(r8, g8, b8)
end

function gfx.get_spr_px(index, x, y)
  load_sprites()
  if not sprite_image_data or index < 1 then
    return nil, nil, nil, nil
  end
  local sz = usagi.SPRITE_SIZE
  local xi, yi = snap(x), snap(y)
  if xi < 0 or yi < 0 or xi >= sz or yi >= sz then
    return nil, nil, nil, nil
  end
  local col = (index - 1) % sprite_cols
  local row = math.floor((index - 1) / sprite_cols)
  if row * sz >= sprite_image_data:getHeight() then
    return nil, nil, nil, nil
  end
  local r, g, b, a = sprite_image_data:getPixel(col * sz + xi, row * sz + yi)
  if a == 0 then return nil, nil, nil, nil end
  local r8 = math.floor(r * 255 + 0.5)
  local g8 = math.floor(g * 255 + 0.5)
  local b8 = math.floor(b * 255 + 0.5)
  return r8, g8, b8, palette_slot_for(r8, g8, b8)
end

-- === input ===

-- input module --------------------------------------------------------------
-- Phase 2A: action-mapped keyboard + gamepad. Mouse and direct-keyboard
-- come in Phase 2B.

-- --- input actions ---
local input = {}

input.LEFT  = 1
input.RIGHT = 2
input.UP    = 3
input.DOWN  = 4
input.BTN1  = 5
input.BTN2  = 6
input.BTN3  = 7
input.BTN4  = 8
input.BTN5  = 9
input.BTN6  = 10
input.START = 11

-- Default action -> keyboard bindings, matching Usagi's defaults: each
-- action accepts arrow / WASD equivalents, with ZXC and JKL bound to
-- BTN1/BTN2/BTN3 on the home row.
local ACTION_KEYS = {
  [input.LEFT]  = { "left", "a" },
  [input.RIGHT] = { "right", "d" },
  [input.UP]    = { "up", "w" },
  [input.DOWN]  = { "down", "s" },
  [input.BTN1]  = { "z", "j" },
  [input.BTN2]  = { "x", "k" },
  [input.BTN3]  = { "c", "l" },
  [input.BTN4]  = { "v", "u" },
  [input.BTN5]  = { "q", "i" },
  [input.BTN6]  = { "e", "o" },
  [input.START] = { "escape" },
}

-- SDL gamepad-mapped button bindings, mirroring Usagi's BINDINGS gamepad
-- portion (raylib's GAMEPAD_BUTTON_* names translated to SDL's names that
-- Love exposes via Joystick:isGamepadDown). BTN3 covers both Y and X face
-- buttons because either is easier to hit than the opposite corner.
local ACTION_PAD_BUTTONS = {
  [input.LEFT]  = { "dpleft" },
  [input.RIGHT] = { "dpright" },
  [input.UP]    = { "dpup" },
  [input.DOWN]  = { "dpdown" },
  [input.BTN1]  = { "a" },
  [input.BTN2]  = { "b" },
  [input.BTN3]  = { "y" },
  [input.BTN4]  = { "x" },
  [input.BTN5]  = { "leftshoulder" },
  [input.BTN6]  = { "rightshoulder" },
  [input.START] = { "start" },
}

-- Analog stick → digital action thresholds. Only the four directionals
-- get stick bindings; BTN1/2/3 are button-only.
local ACTION_PAD_AXES = {
  [input.LEFT]  = { axis = "leftx", sign = -1 },
  [input.RIGHT] = { axis = "leftx", sign = 1 },
  [input.UP]    = { axis = "lefty", sign = -1 },
  [input.DOWN]  = { axis = "lefty", sign = 1 },
}

-- Stick deflection past this magnitude counts as a digital action press
-- in either direction. Matches Usagi's default deadzone.
local PAD_AXIS_DEADZONE = 0.3

-- All connected gamepad-capable joysticks. Inputs are OR'd across every
-- slot, so a Steam Deck plus an extra controller, or two controllers
-- sharing a couch, all feed the same action set.
local connected_gamepads = {}

-- Detected family of the first connected pad; recomputed on connect /
-- disconnect so action_held and mapping_for can adapt without scanning
-- the gamepad name each call.
local current_family = "xbox"

local function detect_family(pad)
  local name = pad:getName():lower()
  if name:find("playstation") or name:find("dualshock")
      or name:find("dualsense") or name:find("sony") then
    return "playstation"
  end
  if name:find("switch") or name:find("nintendo")
      or name:find("joy-con") or name:find("pro controller") then
    return "nintendo"
  end
  return "xbox"
end

local function refresh_gamepads()
  connected_gamepads = {}
  for _, j in ipairs(love.joystick.getJoysticks()) do
    if j:isGamepad() then
      connected_gamepads[#connected_gamepads + 1] = j
    end
  end
  current_family = connected_gamepads[1]
      and detect_family(connected_gamepads[1])
      or "xbox"
end

function love.joystickadded(_) refresh_gamepads() end
function love.joystickremoved(_) refresh_gamepads() end

-- Returns the SDL button names that fire `action` on the active family.
-- Nintendo controllers physically swap south/east vs Xbox/PlayStation:
-- the button printed "A" sits at the east position (SDL "b"), and "B"
-- sits at the south position (SDL "a"). We swap our BTN1/BTN2 button
-- lists so the player's "press A to confirm" expectation holds
-- regardless of which controller they brought to the couch.
local function pad_buttons_for(action)
  if current_family == "nintendo" then
    if action == input.BTN1 then return { "b" } end
    if action == input.BTN2 then return { "a" } end
  end
  return ACTION_PAD_BUTTONS[action]
end

local function action_held(action)
  local keys = ACTION_KEYS[action]
  if keys then
    for _, k in ipairs(keys) do
      if love.keyboard.isDown(k) then return true end
    end
  end
  local buttons = pad_buttons_for(action)
  local axis = ACTION_PAD_AXES[action]
  for _, pad in ipairs(connected_gamepads) do
    if buttons then
      for _, b in ipairs(buttons) do
        if pad:isGamepadDown(b) then return true end
      end
    end
    if axis then
      local v = pad:getGamepadAxis(axis.axis)
      if axis.sign < 0 and v <= -PAD_AXIS_DEADZONE then return true end
      if axis.sign > 0 and v >= PAD_AXIS_DEADZONE then return true end
    end
  end
  return false
end

-- Tracks "was this action held at the start of this frame?" so that
-- pressed/released can return single-frame transitions. Updated at the
-- tail of love.update.
local last_action_state = {}
-- Buffered action transitions. Populated by:
--   1. love.keypressed / love.keyreleased       (keyboard-bound actions)
--   2. love.gamepadpressed / love.gamepadreleased (pad button actions)
--   3. Polling diff at tail of love.update      (analog stick transitions,
--                                                and a safety net for
--                                                any events the game may
--                                                have clobbered)
-- Cleared at the tail of love.draw so BOTH _update and _draw see the
-- press before it's discarded. Without this, input.pressed only works
-- inside _update — the state-diff gets snapshotted away before _draw.
local frame_action_pressed = {}
local frame_action_released = {}

function input.held(action)
  return action_held(action)
end

function input.pressed(action)
  if frame_action_pressed[action] then return true end
  -- Fallback for the tiny window inside _update before polling runs:
  -- catches the transition even if no event was buffered yet.
  return action_held(action) and not last_action_state[action]
end

function input.released(action)
  if frame_action_released[action] then return true end
  return (not action_held(action)) and last_action_state[action] == true
end

-- --- input direct keys ---

-- Direct keyboard -----------------------------------------------------------
-- Usagi uses numeric constants for KEY_*. We assign unique integers here so
-- the game's type checks (e.g. `type(key) == "number"`) pass, and map them
-- to Love's string key names for the actual `love.keyboard.isDown` checks.

local KEY_TO_LOVE = {}

local next_key_id = 100
local function reg(love_name)
    next_key_id = next_key_id + 1
    KEY_TO_LOVE[next_key_id] = love_name
    return next_key_id
end

input.KEY_A = reg("a"); input.KEY_B = reg("b"); input.KEY_C = reg("c"); input.KEY_D = reg("d")
input.KEY_E = reg("e"); input.KEY_F = reg("f"); input.KEY_G = reg("g"); input.KEY_H = reg("h")
input.KEY_I = reg("i"); input.KEY_J = reg("j"); input.KEY_K = reg("k"); input.KEY_L = reg("l")
input.KEY_M = reg("m"); input.KEY_N = reg("n"); input.KEY_O = reg("o"); input.KEY_P = reg("p")
input.KEY_Q = reg("q"); input.KEY_R = reg("r"); input.KEY_S = reg("s"); input.KEY_T = reg("t")
input.KEY_U = reg("u"); input.KEY_V = reg("v"); input.KEY_W = reg("w"); input.KEY_X = reg("x")
input.KEY_Y = reg("y"); input.KEY_Z = reg("z")

input.KEY_0 = reg("0"); input.KEY_1 = reg("1"); input.KEY_2 = reg("2"); input.KEY_3 = reg("3")
input.KEY_4 = reg("4"); input.KEY_5 = reg("5"); input.KEY_6 = reg("6"); input.KEY_7 = reg("7")
input.KEY_8 = reg("8"); input.KEY_9 = reg("9")

input.KEY_F1 = reg("f1"); input.KEY_F2 = reg("f2"); input.KEY_F3 = reg("f3")
input.KEY_F4 = reg("f4"); input.KEY_F5 = reg("f5"); input.KEY_F6 = reg("f6")
input.KEY_F7 = reg("f7"); input.KEY_F8 = reg("f8"); input.KEY_F9 = reg("f9")
input.KEY_F10 = reg("f10"); input.KEY_F11 = reg("f11"); input.KEY_F12 = reg("f12")

input.KEY_SPACE = reg("space")
input.KEY_ENTER = reg("return")
input.KEY_ESCAPE = reg("escape")
input.KEY_TAB = reg("tab")
input.KEY_BACKSPACE = reg("backspace")
input.KEY_DELETE = reg("delete")

input.KEY_LEFT = reg("left")
input.KEY_RIGHT = reg("right")
input.KEY_UP = reg("up")
input.KEY_DOWN = reg("down")

input.KEY_LSHIFT = reg("lshift"); input.KEY_RSHIFT = reg("rshift")
input.KEY_LCTRL  = reg("lctrl");  input.KEY_RCTRL  = reg("rctrl")
input.KEY_LALT   = reg("lalt");   input.KEY_RALT   = reg("ralt")

input.KEY_BACKTICK = reg("`")
input.KEY_MINUS = reg("-")
input.KEY_EQUAL = reg("=")
input.KEY_LBRACKET = reg("[")
input.KEY_RBRACKET = reg("]")
input.KEY_BACKSLASH = reg("\\")
input.KEY_SEMICOLON = reg(";")
input.KEY_APOSTROPHE = reg("'")
input.KEY_COMMA = reg(",")
input.KEY_PERIOD = reg(".")
input.KEY_SLASH = reg("/")

-- Lazy tracking: only keys queried since boot are snapshot each frame.
-- Cheaper than scanning all 75 every update.
local tracked_keys = {}
local last_key_state = {}
-- Event-buffered key input. Polling love.keyboard.isDown() once per frame
-- misses fast taps and reads stale as soon as last_key_state is snapshotted
-- at the end of love.update. If the game checks input from _draw (the usual
-- place for UI/search boxes) the press is already in last_key_state and
-- key_pressed returns false. Buffering keypressed events catches every
-- physical press regardless of where the game reads it.
local frame_key_pressed  = {}
local frame_key_released = {}

function input.key_held(key)
  tracked_keys[key] = true
  local love_key = KEY_TO_LOVE[key]
  return love_key and love.keyboard.isDown(love_key) or false
end

function input.key_pressed(key)
  tracked_keys[key] = true
  local love_key = KEY_TO_LOVE[key]
  if not love_key then return false end
  -- Event path: a keypressed event fired this frame is a definitive press.
  if frame_key_pressed[love_key] then return true end
  -- Fallback: polling diff against last frame's snapshot. Catches presses
  -- that were already down when our event handler installed (e.g. on the
  -- very first frame).
  return love.keyboard.isDown(love_key) and not last_key_state[key]
end

function input.key_released(key)
  tracked_keys[key] = true
  local love_key = KEY_TO_LOVE[key]
  if not love_key then return false end
  if frame_key_released[love_key] then return true end
  return (not love.keyboard.isDown(love_key)) and last_key_state[key] == true
end

-- --- input mouse ---

-- Mouse ---------------------------------------------------------------------
-- Usagi numbers MOUSE_LEFT=0, RIGHT=1, MIDDLE=2; Love uses 1, 2, 3. Use
-- Love's numbering directly so the user passes constants and we don't
-- have to translate.

local mouse_pressed_this_frame = {}
local mouse_released_this_frame = {}

function love.mousepressed(x, y, button, istouch)
    mouse_pressed_this_frame[button] = true
end

function love.mousereleased(x, y, button, istouch)
    mouse_released_this_frame[button] = true
end

input.MOUSE_LEFT   = 1
input.MOUSE_RIGHT  = 2
input.MOUSE_MIDDLE = 3

-- Mouse position in canvas (game) coordinates. Translates from window
-- pixels through the upscale/letterbox transform applied in love.draw.
function input.mouse()
  local mx, my = love.mouse.getPosition()
  local cx = math.floor((mx - letterbox_x) / scale)
  local cy = math.floor((my - letterbox_y) / scale)
  return cx, cy
end

-- True when the cursor is over the drawn game area: inside the window
-- (hasMouseFocus mirrors Usagi's is_cursor_on_screen check) and within
-- the canvas bounds rather than the letterbox bars.
function input.mouse_over()
  if not love.window.hasMouseFocus() then return false end
  local cx, cy = input.mouse()
  return cx >= 0 and cy >= 0 and cx < usagi.GAME_W and cy < usagi.GAME_H
end

local last_mouse_state = {}
-- Usagi numbers MOUSE_LEFT=0, RIGHT=1, MIDDLE=2; Love uses 1, 2, 3.
-- Expose Usagi's numbering and translate at the boundary so games that
-- hardcode 0 or compare against the constant behave identically.
input.MOUSE_LEFT   = 0
input.MOUSE_RIGHT  = 1
input.MOUSE_MIDDLE = 2

local MOUSE_TO_LOVE = { [0] = 1, [1] = 2, [2] = 3 }

function input.mouse_held(button)
  local lb = MOUSE_TO_LOVE[button]
  if not lb then return false end
  return love.mouse.isDown(lb)
end

function input.mouse_pressed(button)
  local lb = MOUSE_TO_LOVE[button]
  return lb ~= nil and mouse_pressed_this_frame[lb] == true
end

function input.mouse_released(button)
  local lb = MOUSE_TO_LOVE[button]
  return lb ~= nil and mouse_released_this_frame[lb] == true
end

-- Per-frame vertical scroll delta. love.wheelmoved fires per OS scroll
-- event; we accumulate over the frame and reset at the tail of
-- love.draw so _update / _draw within the same frame see the same
-- value.
local scroll_delta = 0.0

function input.mouse_scroll()
  return scroll_delta
end

function love.wheelmoved(_dx, dy)
  scroll_delta = scroll_delta + dy
end

function input.set_mouse_visible(visible)
  love.mouse.setVisible(visible)
end

function input.mouse_visible()
  return love.mouse.isVisible()
end

-- Touch ---------------------------------------------------------------------
-- Love delivers touch through events with arbitrary finger IDs; the engine's
-- API is a compact 0-based index. We keep a map from Love ID to position,
-- then compact to indices on every change, matching raylib's
-- GetTouchPosition array semantics. Positions are translated to game-space
-- via the same letterbox inversion as input.mouse().
--
-- Edge detection is the same per-frame diff the engine uses: touch_prev_held
-- is snapshotted at the end of love.draw, and touch_pressed / touch_released
-- read that against the current held set. Matches raylib's contract that
-- "a finger lifting can reorder the remaining fingers".

input.MAX_TOUCHES = 10

local touch_fingers = {}     -- love finger id -> { x, y }
local touch_index_pos = {}   -- compact 0-based index -> { x, y }
local touch_index_held = {}  -- compact 0-based index -> true
local touch_prev_held = {}   -- previous frame's held set

local function rebuild_touch_indices()
  touch_index_pos = {}
  touch_index_held = {}
  local i = 0
  for _, info in pairs(touch_fingers) do
    if i >= input.MAX_TOUCHES then break end
    touch_index_pos[i] = { x = info.x, y = info.y }
    touch_index_held[i] = true
    i = i + 1
  end
end

local function screen_to_game_touch(sx, sy)
  return math.floor((sx - letterbox_x) / scale),
         math.floor((sy - letterbox_y) / scale)
end

local function on_touch_pressed(id, sx, sy)
  if touch_fingers[id] then return end
  local cx, cy = screen_to_game_touch(sx, sy)
  touch_fingers[id] = { x = cx, y = cy }
  rebuild_touch_indices()
end

local function on_touch_moved(id, sx, sy)
  if not touch_fingers[id] then return end
  local cx, cy = screen_to_game_touch(sx, sy)
  touch_fingers[id] = { x = cx, y = cy }
  rebuild_touch_indices()
end

local function on_touch_released(id)
  if not touch_fingers[id] then return end
  touch_fingers[id] = nil
  rebuild_touch_indices()
end

function input.touch_count()
  local n = 0
  for _ in pairs(touch_index_held) do n = n + 1 end
  return n
end

function input.touch(i)
  local p = touch_index_pos[i]
  if p then return p.x, p.y end
  return nil, nil
end

function input.touch_held(i)
  return touch_index_held[i] == true
end

function input.touch_pressed(i)
  return touch_index_held[i] == true and touch_prev_held[i] ~= true
end

function input.touch_released(i)
  return touch_index_held[i] ~= true and touch_prev_held[i] == true
end

-- --- input source / mapping ---

-- last_source / mapping_for -------------------------------------------------

input.SOURCE_KEYBOARD = "keyboard"
input.SOURCE_GAMEPAD = "gamepad"

local current_source = "keyboard"

local function any_action_keyboard_active()
  for action = input.LEFT, input.START do
    for _, k in ipairs(ACTION_KEYS[action]) do
      if love.keyboard.isDown(k) then return true end
    end
  end
  return false
end

local function any_action_gamepad_active()
  for _, pad in ipairs(connected_gamepads) do
    for action = input.LEFT, input.START do
      local buttons = pad_buttons_for(action)
      if buttons then
        for _, b in ipairs(buttons) do
          if pad:isGamepadDown(b) then return true end
        end
      end
      local axis = ACTION_PAD_AXES[action]
      if axis then
        local v = pad:getGamepadAxis(axis.axis)
        if axis.sign < 0 and v <= -PAD_AXIS_DEADZONE then return true end
        if axis.sign > 0 and v >= PAD_AXIS_DEADZONE then return true end
      end
    end
  end
  return false
end

local function update_current_source()
  -- Gamepad wins ties: a player actively pressing the pad is more
  -- deliberate than ambient keyboard hold. If neither fires this
  -- frame, the previous source sticks so stray Esc / F-key presses
  -- can't flip the indicator.
  if any_action_gamepad_active() then
    current_source = "gamepad"
  elseif any_action_keyboard_active() then
    current_source = "keyboard"
  end
end

function input.last_source()
  return current_source
end

local KEY_LABELS = {
  ["left"] = "Left", ["right"] = "Right", ["up"] = "Up", ["down"] = "Down",
  ["space"] = "Space", ["return"] = "Enter", ["escape"] = "Escape",
  ["tab"] = "Tab", ["backspace"] = "Backspace", ["delete"] = "Delete",
  ["lshift"] = "LShift", ["rshift"] = "RShift",
  ["lctrl"] = "LCtrl",   ["rctrl"] = "RCtrl",
  ["lalt"] = "LAlt",     ["ralt"] = "RAlt",
  ["`"] = "Backtick", ["-"] = "Minus", ["="] = "Equal",
  ["["] = "LBracket", ["]"] = "RBracket", ["\\"] = "Backslash",
  [";"] = "Semicolon", ["'"] = "Apostrophe",
  [","] = "Comma", ["."] = "Period", ["/"] = "Slash",
}

local PAD_BUTTON_LABELS = {
  xbox = {
    a = "A", b = "B", x = "X", y = "Y",
    dpleft = "DPad Left", dpright = "DPad Right",
    dpup = "DPad Up", dpdown = "DPad Down",
    leftshoulder = "LB", rightshoulder = "RB",
    start = "Start",
  },
  playstation = {
    a = "Cross", b = "Circle", x = "Square", y = "Triangle",
    dpleft = "DPad Left", dpright = "DPad Right",
    dpup = "DPad Up", dpdown = "DPad Down",
    leftshoulder = "L1", rightshoulder = "R1", start = "Start"
  },
  nintendo = {
    -- Physical-layout labels matching what's printed on the controller.
    -- SDL's A/B/X/Y in Nintendo gamepads are the abstract south/east/
    -- west/north positions, which differ from Nintendo's printed names.
    a = "B", b = "A", x = "Y", y = "X",
    dpleft = "DPad Left", dpright = "DPad Right",
    dpup = "DPad Up", dpdown = "DPad Down",
    leftshoulder = "L", rightshoulder = "R", start = "Start"
  },
}

function input.mapping_for(action)
  if current_source == "keyboard" then
    local keys = ACTION_KEYS[action]
    if keys and keys[1] then
      local k = keys[1]
      return KEY_LABELS[k] or k:upper()
    end
    return nil
  end
  local labels = PAD_BUTTON_LABELS[current_family]
  local buttons = pad_buttons_for(action)
  if buttons and buttons[1] then
    return labels[buttons[1]] or buttons[1]
  end
  local axis = ACTION_PAD_AXES[action]
  if axis then
    if axis.axis == "leftx" then return axis.sign < 0 and "Left" or "Right" end
    return axis.sign < 0 and "Up" or "Down"
  end
  return nil
end

-- --- input rumble ---

-- input.rumble(strength, duration) (docs/0003 P2.3) on Love's joystick
-- vibration (Joystick:setVibration, LOVE 11+). The engine clamps to
-- 0..1 and takes no-op paths on platforms without motors; the shim
-- mirrors that: clamped, first connected joystick, silent no-op (false)
-- when there is no pad or Love does not expose the API.
function input.rumble(strength, duration)
  strength = math.max(0, math.min(1, strength or 0))
  if not duration or duration <= 0 then return false end
  local ok, pads = pcall(love.joystick.getJoysticks)
  if not ok or not pads or #pads == 0 then return false end
  local pad = pads[1]
  if not pad or not pad.setVibration then return false end
  -- Love splits left/right motors; the engine's single strength maps to
  -- both motors equally.
  local ok2 = pcall(pad.setVibration, pad, strength, strength, duration)
  return ok2 or false
end

function input.rumble_stop()
  local ok, pads = pcall(love.joystick.getJoysticks)
  if not ok or not pads then return false end
  for _, pad in ipairs(pads) do
    if pad.setVibration then pcall(pad.setVibration, pad, 0, 0) end
  end
  return true
end

-- === usagi ===

-- usagi module --------------------------------------------------------------

-- --- usagi info + quit + fullscreen ---
local usagi = {}

usagi.GAME_W = 320
usagi.GAME_H = 180
usagi.SPRITE_SIZE = 16
usagi.elapsed = 0.0
-- Map Love's love.system.getOS() return values to Usagi's PLATFORM names.
-- Web is "Web" in Love.js; Usagi uses lowercased short forms.
local _os = love.system.getOS()
usagi.PLATFORM =
    (_os == "OS X" and "macos")
    or (_os == "Windows" and "windows")
    or (_os == "Linux" and "linux")
    or (_os == "Web" and "web")
    or "unknown"
-- Usagi uses IS_DEV to gate debug overlays etc.; Love has no equivalent
-- dev vs. shipped distinction (you run `love .` either way), so default
-- false and let users override it themselves if their dev/release
-- builds need different code paths.
usagi.IS_RELEASE = true
usagi.IS_DEV = false

function usagi.quit()
  love.event.quit()
end

function usagi.toggle_fullscreen()
  local fs = not love.window.getFullscreen()
  love.window.setFullscreen(fs)
  return fs
end

function usagi.is_fullscreen()
  return love.window.getFullscreen()
end

-- Pause menu is dropped in the shim (engine-managed feature). These
-- two stubs are no-ops so a Usagi project that registers menu items
-- doesn't fail to load; the registered items simply never render.
function usagi.menu_item(_label, _callback)
end

function usagi.clear_menu_items()
end

-- Returns (width, height) of the rendered string. Uses the custom
-- font's per-glyph advances + line_height when font.png is loaded,
-- otherwise falls back to Love's active font metrics.
function usagi.measure_text(text)
  if custom_font_meta then
    local s = tostring(text)
    local w = 0
    local i = 1
    while i <= #s do
      local cp, next_i = utf8_iter(s, i)
      if not cp then break end
      local g = custom_font_meta.glyphs[tostring(cp)]
      if g then w = w + g.advance end
      i = next_i
    end
    return w, custom_font_meta.line_height or 0
  end
  local font = love.graphics.getFont()
  return font:getWidth(text), font:getHeight()
end

-- --- usagi JSON codec ---

-- JSON encoder + decoder ---------------------------------------------------
-- Encoder matches Usagi's strict shape rules so round-trips via save /
-- load behave identically: tables are either dense 1..n int arrays or
-- string-keyed maps, never mixed. Numbers must be finite. Other Lua
-- types (function, userdata, thread) error rather than silently
-- producing "null". Pretty-prints with 2-space indent so save files
-- diff cleanly.

local function json_classify_table(t)
  local int_keys, str_count, int_max = 0, 0, 0
  for k in pairs(t) do
    local kt = type(k)
    if kt == "string" then
      str_count = str_count + 1
    elseif kt == "number" and k % 1 == 0 and k >= 1 then
      int_keys = int_keys + 1
      if k > int_max then int_max = k end
    else
      error("JSON: table key must be a string or 1..n integer; got " .. kt, 0)
    end
  end
  if int_keys > 0 and str_count > 0 then
    error("JSON: table mixes string and integer keys", 0)
  end
  if int_keys > 0 then
    if int_keys ~= int_max then
      error(string.format(
        "JSON: integer-keyed table must be dense 1..n (no gaps); got %d keys, max %d",
        int_keys, int_max), 0)
    end
    return "array", int_max
  end
  if str_count > 0 then return "map", str_count end
  return "empty", 0
end

local JSON_ESCAPE = {
  ["\""] = "\\\"", ["\\"] = "\\\\",
  ["\b"] = "\\b",  ["\f"] = "\\f",
  ["\n"] = "\\n",  ["\r"] = "\\r", ["\t"] = "\\t",
}

local function json_encode_string(s)
  local parts = { '"' }
  for i = 1, #s do
    local c = s:sub(i, i)
    local byte = string.byte(c)
    if JSON_ESCAPE[c] then
      parts[#parts + 1] = JSON_ESCAPE[c]
    elseif byte < 32 then
      parts[#parts + 1] = string.format("\\u%04x", byte)
    else
      parts[#parts + 1] = c
    end
  end
  parts[#parts + 1] = '"'
  return table.concat(parts)
end

local json_encode_value
json_encode_value = function(v, indent)
  local t = type(v)
  if v == nil then return "null" end
  if t == "boolean" then return v and "true" or "false" end
  if t == "number" then
    if v ~= v or v == math.huge or v == -math.huge then
      error("JSON: cannot encode non-finite number", 0)
    end
    if v % 1 == 0 and math.abs(v) < 1e15 then
      return string.format("%d", v)
    end
    return tostring(v)
  end
  if t == "string" then return json_encode_string(v) end
  if t == "table" then
    local shape, count = json_classify_table(v)
    if shape == "empty" then return "{}" end
    local inner = indent .. "  "
    local nl = "\n" .. inner
    local close_nl = "\n" .. indent
    if shape == "array" then
      local parts = {}
      for i = 1, count do
        parts[i] = json_encode_value(v[i], inner)
      end
      return "[" .. nl .. table.concat(parts, "," .. nl) .. close_nl .. "]"
    end
    local keys = {}
    for k in pairs(v) do keys[#keys + 1] = k end
    table.sort(keys)
    local parts = {}
    for i, k in ipairs(keys) do
      parts[i] = json_encode_string(k) .. ": " .. json_encode_value(v[k], inner)
    end
    return "{" .. nl .. table.concat(parts, "," .. nl) .. close_nl .. "}"
  end
  error("JSON: cannot encode " .. t, 0)
end

local function json_encode(v)
  return json_encode_value(v, "")
end

local function json_skip_ws(s, i)
  while i <= #s do
    local b = s:byte(i)
    if b == 32 or b == 9 or b == 10 or b == 13 then
      i = i + 1
    else
      return i
    end
  end
  return i
end

local function json_decode_string(s, i)
  local out = {}
  i = i + 1
  while i <= #s do
    local c = s:sub(i, i)
    if c == '"' then
      return table.concat(out), i + 1
    elseif c == "\\" then
      local esc = s:sub(i + 1, i + 1)
      if esc == "n" then out[#out + 1] = "\n"
      elseif esc == "t" then out[#out + 1] = "\t"
      elseif esc == "r" then out[#out + 1] = "\r"
      elseif esc == "b" then out[#out + 1] = "\b"
      elseif esc == "f" then out[#out + 1] = "\f"
      elseif esc == "\"" then out[#out + 1] = "\""
      elseif esc == "\\" then out[#out + 1] = "\\"
      elseif esc == "/" then out[#out + 1] = "/"
      elseif esc == "u" then
        local code = tonumber(s:sub(i + 2, i + 5), 16)
        if not code then error("JSON: bad unicode escape at " .. i, 0) end
        if code < 0x80 then
          out[#out + 1] = string.char(code)
        elseif code < 0x800 then
          out[#out + 1] = string.char(
            0xC0 + math.floor(code / 64),
            0x80 + (code % 64))
        else
          out[#out + 1] = string.char(
            0xE0 + math.floor(code / 4096),
            0x80 + math.floor(code / 64) % 64,
            0x80 + (code % 64))
        end
        i = i + 4
      else
        error("JSON: bad escape \\" .. esc .. " at " .. i, 0)
      end
      i = i + 2
    else
      out[#out + 1] = c
      i = i + 1
    end
  end
  error("JSON: unterminated string", 0)
end

local function json_decode_number(s, i)
  local start = i
  if s:sub(i, i) == "-" then i = i + 1 end
  while i <= #s do
    local c = s:sub(i, i)
    if c:match("[0-9.eE+%-]") then
      i = i + 1
    else
      break
    end
  end
  local n = tonumber(s:sub(start, i - 1))
  if not n then error("JSON: bad number at " .. start, 0) end
  return n, i
end

local json_decode_value
json_decode_value = function(s, i)
  i = json_skip_ws(s, i)
  if i > #s then error("JSON: unexpected end of input", 0) end
  local c = s:sub(i, i)
  if c == '"' then return json_decode_string(s, i) end
  if c == "{" then
    local t = {}
    i = json_skip_ws(s, i + 1)
    if s:sub(i, i) == "}" then return t, i + 1 end
    while true do
      i = json_skip_ws(s, i)
      if s:sub(i, i) ~= '"' then error("JSON: expected string key at " .. i, 0) end
      local key
      key, i = json_decode_string(s, i)
      i = json_skip_ws(s, i)
      if s:sub(i, i) ~= ":" then error("JSON: expected ':' at " .. i, 0) end
      i = i + 1
      local val
      val, i = json_decode_value(s, i)
      t[key] = val
      i = json_skip_ws(s, i)
      local nc = s:sub(i, i)
      if nc == "," then i = i + 1
      elseif nc == "}" then return t, i + 1
      else error("JSON: expected ',' or '}' at " .. i, 0) end
    end
  end
  if c == "[" then
    local t = {}
    i = json_skip_ws(s, i + 1)
    if s:sub(i, i) == "]" then return t, i + 1 end
    local idx = 1
    while true do
      local val
      val, i = json_decode_value(s, i)
      t[idx] = val
      idx = idx + 1
      i = json_skip_ws(s, i)
      local nc = s:sub(i, i)
      if nc == "," then i = i + 1
      elseif nc == "]" then return t, i + 1
      else error("JSON: expected ',' or ']' at " .. i, 0) end
    end
  end
  if c == "t" and s:sub(i, i + 3) == "true" then return true, i + 4 end
  if c == "f" and s:sub(i, i + 4) == "false" then return false, i + 5 end
  if c == "n" and s:sub(i, i + 3) == "null" then return nil, i + 4 end
  if c == "-" or c:match("[0-9]") then return json_decode_number(s, i) end
  error("JSON: unexpected character '" .. c .. "' at " .. i, 0)
end

local function json_decode(s)
  local v, i = json_decode_value(s, 1)
  i = json_skip_ws(s, i)
  if i <= #s then error("JSON: trailing content after value", 0) end
  return v
end

-- Custom font loader + renderer --------------------------------------------
-- Reads Usagi's baked `font.png` (PNG atlas + zTXt JSON metadata) and
-- routes gfx.text / gfx.text_ex / usagi.measure_text through a manual
-- per-glyph blit so pixel-art fonts stay crisp. When no `font.png` is
-- present, the shim falls back to Love's default Vera Sans.

-- Iterate UTF-8 codepoints in a Lua string. Returns (codepoint,
-- next_index) or (nil) at the end. Invalid bytes yield U+FFFD and
-- advance one byte. Handles 1–4 byte sequences. Forward-declared at
-- the top of the file because usagi.measure_text uses it.
utf8_iter = function(s, i)
  if i > #s then return nil end
  local b1 = s:byte(i)
  if b1 < 0x80 then
    return b1, i + 1
  elseif b1 < 0xC0 then
    return 0xFFFD, i + 1
  elseif b1 < 0xE0 then
    local b2 = s:byte(i + 1) or 0
    return (b1 - 0xC0) * 64 + (b2 - 0x80), i + 2
  elseif b1 < 0xF0 then
    local b2 = s:byte(i + 1) or 0
    local b3 = s:byte(i + 2) or 0
    return (b1 - 0xE0) * 4096 + (b2 - 0x80) * 64 + (b3 - 0x80), i + 3
  else
    local b2 = s:byte(i + 1) or 0
    local b3 = s:byte(i + 2) or 0
    local b4 = s:byte(i + 3) or 0
    return (b1 - 0xF0) * 262144 + (b2 - 0x80) * 4096
        + (b3 - 0x80) * 64 + (b4 - 0x80), i + 4
  end
end

-- Read a 4-byte big-endian unsigned int from a string at position i.
local function read_u32_be(s, i)
  local b1, b2, b3, b4 = s:byte(i, i + 3)
  return b1 * 16777216 + b2 * 65536 + b3 * 256 + b4
end

-- Walk a PNG byte stream looking for a zTXt chunk whose keyword
-- matches. Returns the decompressed payload as a string, or nil if not
-- found / malformed. PNG layout: 8-byte signature, then repeated
-- chunks of (4-byte length, 4-byte type, length bytes data, 4-byte CRC).
local function extract_ztxt(bytes, keyword)
  if #bytes < 8 or bytes:sub(1, 8) ~= "\137PNG\r\n\26\n" then
    return nil
  end
  local pos = 9
  while pos + 7 <= #bytes do
    local length = read_u32_be(bytes, pos)
    local chunk_type = bytes:sub(pos + 4, pos + 7)
    local data_start = pos + 8
    local data_end = data_start + length - 1
    if chunk_type == "zTXt" and data_end <= #bytes then
      local chunk_data = bytes:sub(data_start, data_end)
      local nul = chunk_data:find("\0", 1, true)
      if nul then
        local kw = chunk_data:sub(1, nul - 1)
        if kw == keyword then
          -- After \0 is a single compression method byte (usually 0 =
          -- deflate), then the zlib stream.
          local compressed = chunk_data:sub(nul + 2)
          local ok, result = pcall(love.data.decompress, "string", "zlib", compressed)
          if ok and type(result) == "string" then
            return result
          end
        end
      end
    end
    pos = data_end + 5
  end
  return nil
end

local function load_custom_font()
  if not love.filesystem.getInfo("font.png") then return end
  local bytes = love.filesystem.read("font.png")
  if not bytes then return end
  local json_str = extract_ztxt(bytes, "usagi-font")
  if not json_str then return end
  local ok, meta = pcall(json_decode, json_str)
  if not ok or type(meta) ~= "table" or type(meta.glyphs) ~= "table" then
    return
  end
  custom_font_meta = meta
  custom_font_image = love.graphics.newImage("font.png")
  custom_font_image:setFilter("nearest", "nearest")
end

local function quad_for_cp(cp)
  local cached = custom_font_quads[cp]
  if cached then return cached end
  local g = custom_font_meta and custom_font_meta.glyphs[tostring(cp)]
  if not g or g.w == 0 then return nil end
  local q = love.graphics.newQuad(g.x, g.y, g.w, g.h,
    custom_font_image:getWidth(), custom_font_image:getHeight())
  custom_font_quads[cp] = q
  return q
end

-- Forward-declared at the top of the file; assigning the body here.
local function measure_custom(text, spacing)
  local w, n = 0, 0
  local i = 1
  while i <= #text do
    local cp, next_i = utf8_iter(text, i)
    if not cp then break end
    local g = custom_font_meta.glyphs[tostring(cp)]
    if g then w = w + g.advance; n = n + 1 end
    i = next_i
  end
  if n > 1 then w = w + spacing * (n - 1) end
  return w, custom_font_meta.line_height or 0
end

-- Rotation pivots on the measured box center, matching gfx.text_ex:
-- (x, y) stays the visual top-left at rotation 0.
draw_text_custom = function(text, x, y, scale_, rotation, c, alpha, spacing)
  spacing = spacing or 0
  scale_ = scale_ or 1
  local w, h = measure_custom(text, spacing)
  set_color(c, alpha)
  love.graphics.push()
  love.graphics.translate(snap(x + w * scale_ / 2), snap(y + h * scale_ / 2))
  if rotation and rotation ~= 0 then love.graphics.rotate(rotation) end
  love.graphics.scale(scale_, scale_)
  local pen_x, pen_y = -w / 2, -h / 2
  local i = 1
  while i <= #text do
    local cp, next_i = utf8_iter(text, i)
    if not cp then break end
    local g = custom_font_meta.glyphs[tostring(cp)]
    if g then
      if g.w > 0 then
        local q = quad_for_cp(cp)
        if q then
          love.graphics.draw(custom_font_image, q, snap(pen_x + g.ox), snap(pen_y + g.oy))
        end
      end
      pen_x = pen_x + g.advance + spacing
    end
    i = next_i
  end
  love.graphics.pop()
end

-- Reject paths that would escape the data/ prefix: absolute, backslashes,
-- or `..` segments. Mirrors Usagi's vfs::safe_rel_path.
local function safe_rel_path(path, fn_name)
  if path:sub(1, 1) == "/" then
    error(fn_name .. ": absolute paths not allowed", 2)
  end
  if path:find("\\") then
    error(fn_name .. ": use forward slashes (no \\)", 2)
  end
  if path:find("%.%.") then
    error(fn_name .. ": '..' segments not allowed", 2)
  end
  return path
end

function usagi.to_json(t)
  return json_encode(t)
end

function usagi.read_json(path)
  safe_rel_path(path, "usagi.read_json")
  local full = "data/" .. path
  local data, err = love.filesystem.read(full)
  if not data then
    error("usagi.read_json: " .. full .. " not found", 2)
  end
  return json_decode(data)
end

function usagi.read_text(path)
  safe_rel_path(path, "usagi.read_text")
  local full = "data/" .. path
  local data, err = love.filesystem.read(full)
  if not data then
    error("usagi.read_text: " .. full .. " not found", 2)
  end
  return data
end

-- The writers (docs/0108 E2.2) refuse here on purpose: the engine only
-- honors them on the disk-backed vfs (dev runs), and a LOVE host cannot
-- write into a game's source dir either — love.filesystem.write lands in
-- the save identity, not the project `data/`, so a "working" write would
-- silently diverge from what the engine (and read_json above) read back.
-- Refusing loudly keeps shim parity honest: the API exists, the contract
-- (dev-only) is enforced, and a game that needs player data uses
-- usagi.save, which the shim implements below.
function usagi.write_json(path, t)
  safe_rel_path(path, "usagi.write_json")
  error("usagi.write_json: data writes are dev-only and unsupported under the loveify shim (LOVE source dirs are read-only; use usagi.save for player data)", 2)
end

function usagi.write_text(path, s)
  safe_rel_path(path, "usagi.write_text")
  error("usagi.write_text: data writes are dev-only and unsupported under the loveify shim (LOVE source dirs are read-only; use usagi.save for player data)", 2)
end

-- --- usagi save / load / read ---

-- save.json lives in the per-game identity dir. love.filesystem.write
-- handles the directory creation. setIdentity (called from love.load
-- when the game_id config is set) is what makes the path game-specific.
local SAVE_FILE = "save.json"

-- Slot names match the engine's [a-z0-9_-]{1,32} rule; slots write
-- save-<slot>.json next to the base save so one scan lists them.
local function check_slot(slot)
  if slot == nil or slot == "" then return nil end
  if type(slot) ~= "string" or #slot > 32 then
    error("usagi.save: slot must match [a-z0-9_-]{1,32}", 3)
  end
  if not slot:match("^[a-z0-9_%-]+$") then
    error("usagi.save: slot must match [a-z0-9_-]{1,32}", 3)
  end
  return slot
end

function usagi.save(t, slot)
  local s = json_encode(t)
  local suffix = check_slot(slot) and ("-" .. slot) or ""
  local ok, err = love.filesystem.write("save" .. suffix .. ".json", s)
  if not ok then error("usagi.save: " .. tostring(err), 2) end
end

function usagi.load(slot)
  local suffix = check_slot(slot) and ("-" .. slot) or ""
  local name = "save" .. suffix .. ".json"
  if not love.filesystem.getInfo(name) then return nil end
  local data = love.filesystem.read(name)
  if not data then return nil end
  return json_decode(data)
end

function usagi.save_slots()
  local out = {}
  for _, name in ipairs(love.filesystem.getDirectoryItems("")) do
    -- save-<slot>.json where slot is [a-z0-9_-]{1,32} (the engine rule).
    local slot = name:match("^save%-([a-z0-9_%-]+)%.json$")
    if slot then
      out[#out + 1] = slot
    end
  end
  table.sort(out)
  return out
end

function usagi.save_delete(slot)
  local suffix = check_slot(slot) and ("-" .. slot) or ""
  love.filesystem.remove("save" .. suffix .. ".json")
end

-- --- usagi dump ---

-- usagi.dump — pretty-print any Lua value to a string. Ported from
-- runtime/usagi.lua; pure Lua, identical output to Usagi.
local function format_key(k)
  if type(k) == "string" and k:match("^[%a_][%w_]*$") then
    return k
  end
  return "[" .. tostring(k) .. "]"
end

local function is_array_like(t)
  local n = 0
  for _ in pairs(t) do n = n + 1 end
  for i = 1, n do
    if t[i] == nil then return false, n end
  end
  return true, n
end

local function dump_value(v, indent, seen)
  local t = type(v)
  if t == "nil" then return "nil" end
  if t == "boolean" or t == "number" then return tostring(v) end
  if t == "string" then return string.format("%q", v) end
  if t == "function" then return "<function>" end
  if t == "userdata" then return "<userdata>" end
  if t == "thread" then return "<thread>" end
  if t == "table" then
    if seen[v] then return "<cycle>" end
    seen[v] = true
    local is_arr, n = is_array_like(v)
    if n == 0 then
      seen[v] = nil
      return "{}"
    end
    local indent2 = indent .. "  "
    local parts = {}
    if is_arr then
      for i = 1, n do
        parts[#parts + 1] = indent2 .. dump_value(v[i], indent2, seen)
      end
    else
      local keys = {}
      for k in pairs(v) do keys[#keys + 1] = k end
      table.sort(keys, function(a, b) return tostring(a) < tostring(b) end)
      for _, k in ipairs(keys) do
        parts[#parts + 1] = indent2 .. format_key(k) .. " = " .. dump_value(v[k], indent2, seen)
      end
    end
    seen[v] = nil
    return "{\n" .. table.concat(parts, ",\n") .. ",\n" .. indent .. "}"
  end
  return "<" .. t .. ">"
end

function usagi.dump(v)
  return dump_value(v, "", {})
end

-- --- usagi console (registry only on Love) ---

-- usagi.console_cmd(name, state_key) registers a console command in the
-- engine's REPL (docs/0003 P2.4). Love has no console UI, so the shim
-- keeps the registry (same validation: non-empty, space-free, letter-led
-- name; string state keys) so ported code runs, and the commands simply
-- never fire. usagi.dump stays the debug path on Love.
local console_commands = {}

function usagi.console_cmd(name, state_key)
  if type(name) ~= "string" or name == ""
    or not name:match("^%a[%w]*$") or name:find(" ") then
    error("usagi.console_cmd: name must be non-empty, space-free, letter-led", 2)
  end
  if type(state_key) ~= "string" then
    error("usagi.console_cmd: state_key must be a string", 2)
  end
  console_commands[name] = state_key
  return true
end

-- === util ===

-- util module (ported from runtime/util.lua) -------------------------------

local util = {}

local function assert_shape(value, fields, fn_name, arg_idx)
  if type(value) ~= "table" then
    error(string.format("util.%s: arg %d must be a table, got %s",
      fn_name, arg_idx, type(value)), 3)
  end
  for _, f in ipairs(fields) do
    if type(value[f]) ~= "number" then
      error(string.format(
        "util.%s: arg %d table missing or non-numeric field '%s'",
        fn_name, arg_idx, f), 3)
    end
  end
end

function util.clamp(v, lo, hi)
  if v < lo then return lo end
  if v > hi then return hi end
  return v
end

function util.sign(v)
  if v > 0 then return 1 end
  if v < 0 then return -1 end
  return 0
end

function util.round(v)
  return math.floor(v + 0.5)
end

function util.approach(current, target, max_delta)
  if current < target then
    return math.min(current + max_delta, target)
  elseif current > target then
    return math.max(current - max_delta, target)
  end
  return current
end

function util.flash(t, hz)
  return math.floor(t * hz) % 2 == 0
end

function util.lerp(a, b, t)
  return a + (b - a) * t
end

function util.wrap(v, lo, hi)
  local span = hi - lo
  return ((v - lo) % span) + lo
end

function util.remap(v, start_a, end_a, start_b, end_b)
  return (v - start_a) / (end_a - start_a) * (end_b - start_b) + start_b
end

function util.vec_normalize(v)
  assert_shape(v, { "x", "y" }, "vec_normalize", 1)
  local len = math.sqrt(v.x * v.x + v.y * v.y)
  if len == 0 then return { x = 0, y = 0 } end
  return { x = v.x / len, y = v.y / len }
end

function util.vec_dist(a, b)
  assert_shape(a, { "x", "y" }, "vec_dist", 1)
  assert_shape(b, { "x", "y" }, "vec_dist", 2)
  local dx = a.x - b.x
  local dy = a.y - b.y
  return math.sqrt(dx * dx + dy * dy)
end

function util.vec_dist_sq(a, b)
  assert_shape(a, { "x", "y" }, "vec_dist_sq", 1)
  assert_shape(b, { "x", "y" }, "vec_dist_sq", 2)
  local dx = a.x - b.x
  local dy = a.y - b.y
  return dx * dx + dy * dy
end

function util.vec_from_angle(angle, len)
  len = len or 1
  return { x = math.cos(angle) * len, y = math.sin(angle) * len }
end

function util.point_in_rect(p, r)
  assert_shape(p, { "x", "y" }, "point_in_rect", 1)
  assert_shape(r, { "x", "y", "w", "h" }, "point_in_rect", 2)
  return p.x >= r.x and p.x < r.x + r.w
    and p.y >= r.y and p.y < r.y + r.h
end

function util.point_in_circ(p, c)
  assert_shape(p, { "x", "y" }, "point_in_circ", 1)
  assert_shape(c, { "x", "y", "r" }, "point_in_circ", 2)
  local dx = p.x - c.x
  local dy = p.y - c.y
  return dx * dx + dy * dy < c.r * c.r
end

function util.rect_overlap(a, b)
  assert_shape(a, { "x", "y", "w", "h" }, "rect_overlap", 1)
  assert_shape(b, { "x", "y", "w", "h" }, "rect_overlap", 2)
  return a.x < b.x + b.w
      and b.x < a.x + a.w
      and a.y < b.y + b.h
      and b.y < a.y + a.h
end

function util.circ_overlap(a, b)
  assert_shape(a, { "x", "y", "r" }, "circ_overlap", 1)
  assert_shape(b, { "x", "y", "r" }, "circ_overlap", 2)
  local dx = a.x - b.x
  local dy = a.y - b.y
  local rsum = a.r + b.r
  return dx * dx + dy * dy < rsum * rsum
end

function util.circ_rect_overlap(c, r)
  assert_shape(c, { "x", "y", "r" }, "circ_rect_overlap", 1)
  assert_shape(r, { "x", "y", "w", "h" }, "circ_rect_overlap", 2)
  local cx = util.clamp(c.x, r.x, r.x + r.w)
  local cy = util.clamp(c.y, r.y, r.y + r.h)
  local dx = c.x - cx
  local dy = c.y - cy
  return dx * dx + dy * dy < c.r * c.r
end

-- === sfx ===

-- sfx module ---------------------------------------------------------------
-- Loads sfx/<name>.wav lazily on first play. Each effect gets a pool of
-- 8 sources cloned from one decoded buffer; the pool advances
-- round-robin so a rapidly retriggered sfx overlaps (the 9th play in a
-- row steals the oldest voice). Matches Usagi's overlap semantics.

local sfx = {}

local SFX_POOL_SIZE = 8
local sfx_pools = {}

-- Love 11.5 has no Source:setPan. Place the source on the unit circle
-- around the listener: distance stays 1 so gain is unchanged, and the
-- angle produces the stereo image. pan -1 = hard left, +1 = hard right.
local function apply_pan(src, pan)
  pan = math.max(-1, math.min(1, pan or 0))
  if pan == 0 then
    src:setRelative(false)
    src:setPosition(0, 0, 0)
  else
    src:setRelative(true)
    src:setPosition(pan, 0, -math.sqrt(1 - pan * pan))
  end
end

local function load_sfx(name)
  local path = "sfx/" .. name .. ".wav"
  if not love.filesystem.getInfo(path) then return nil end
  local src = love.audio.newSource(path, "static")
  local pool = { sources = { src }, next_idx = 1 }
  for i = 2, SFX_POOL_SIZE do
    pool.sources[i] = src:clone()
  end
  sfx_pools[name] = pool
  return pool
end

-- Pick a source for the next play. Prefer any idle voice (matches
-- Usagi's "overlap, don't cut" semantic); only when all 8 are busy do
-- we steal via round-robin (the "9th play steals oldest" rule).
-- Stopping a still-playing source mid-sample causes an audible click,
-- so finding an idle voice first avoids the crunchiness rapid plays
-- would otherwise produce.
local function pick_sfx_voice(pool)
  for _, src in ipairs(pool.sources) do
    if not src:isPlaying() then return src end
  end
  local src = pool.sources[pool.next_idx]
  src:stop()
  pool.next_idx = pool.next_idx % SFX_POOL_SIZE + 1
  return src
end

function sfx.play(name)
  local pool = sfx_pools[name] or load_sfx(name)
  if not pool then return end
  local src = pick_sfx_voice(pool)
  src:setVolume(1.0)
  src:setPitch(1.0)
  src:play()
end

-- Pan is silently ignored on Love 11.5; there's no direct setPan on
-- sources until Love 12. If a port really needs stereo pan, swap the
-- source to a stereo buffer and use setPosition(x, 0, 0).
function sfx.play_ex(name, volume, pitch, _pan)
  local pool = sfx_pools[name] or load_sfx(name)
  if not pool then return end
  local src = pick_sfx_voice(pool)
  src:setVolume(volume or 1.0)
  src:setPitch(math.max(0.01, pitch or 1.0))
  apply_pan(src, _pan)
  src:play()
end

function sfx.stop(name)
  local pool = sfx_pools[name]
  if not pool then return end
  for _, src in ipairs(pool.sources) do
    src:stop()
  end
end

function sfx.stop_all()
  for _, pool in pairs(sfx_pools) do
    for _, src in ipairs(pool.sources) do
      src:stop()
    end
  end
end

function sfx.is_playing(name)
  local pool = sfx_pools[name]
  if not pool then return false end
  for _, src in ipairs(pool.sources) do
    if src:isPlaying() then return true end
  end
  return false
end

-- === music ===

-- music module -------------------------------------------------------------
-- One streaming source at a time. Subsequent music.play* calls stop the
-- previous track.

local music = {}

local MUSIC_EXTS = { "ogg", "mp3", "wav", "flac" }
local music_sources = {}
local current_music

local function load_music(name)
  local cached = music_sources[name]
  if cached then return cached end
  for _, ext in ipairs(MUSIC_EXTS) do
    local path = "music/" .. name .. "." .. ext
    if love.filesystem.getInfo(path) then
      local src = love.audio.newSource(path, "stream")
      music_sources[name] = src
      return src
    end
  end
  return nil
end

function music.stop()
  if current_music then
    current_music:stop()
    current_music = nil
  end
end

function music.play(name)
  music.stop()
  local src = load_music(name)
  if not src then return end
  src:setVolume(1.0)
  src:setPitch(1.0)
  src:setLooping(false)
  src:play()
  current_music = src
end

function music.loop(name)
  music.stop()
  local src = load_music(name)
  if not src then return end
  src:setVolume(1.0)
  src:setPitch(1.0)
  src:setLooping(true)
  src:play()
  current_music = src
end

function music.play_ex(name, volume, pitch, _pan, looping)
  music.stop()
  local src = load_music(name)
  if not src then return end
  src:setVolume(volume or 1.0)
  src:setPitch(pitch or 1.0)
  src:setLooping(looping == true)
  apply_pan(src, _pan)
  src:play()
  current_music = src
end

function music.mutate(volume, pitch, pan)
  if not current_music then return end
  current_music:setVolume(math.max(0, math.min(1, volume or 1)))
  current_music:setPitch(math.max(0.01, pitch or 1))
  apply_pan(current_music, pan)
end

-- === effect ===

-- effect module -----------------------------------------------------------
-- Engine-level juice primitives. Stacking rule across all four:
-- longer duration wins; for the magnitude param the latest call wins.
-- That way `effect.screen_shake(0.1, 2)` followed by
-- `effect.screen_shake(0.5, 4)` gives 0.5s at intensity 4 (the union
-- of both calls), and spam-calling is safe.
--
-- Timers decay with real wall-clock dt (not affected by slow_mo).
-- Hitstop freezes `_update` for its duration; `_draw` and effect decay
-- continue. Shake offset is applied to the canvas blit position so the
-- whole rendered frame rattles. Flash is a full-screen color overlay
-- drawn after `_draw` so the player can still see the game underneath
-- the fading tint.

local effect = {}

local efx = {
  hitstop_left = 0,
  shake_left = 0, shake_total = 0, shake_intensity = 0,
  flash_left = 0, flash_total = 0, flash_color = 0,
  slow_mo_left = 0, slow_mo_scale = 1,
}

function effect.hitstop(time)
  local t = math.max(0, time or 0)
  if t > efx.hitstop_left then efx.hitstop_left = t end
end

function effect.screen_shake(time, intensity)
  local t = math.max(0, time or 0)
  if t > efx.shake_left then
    efx.shake_left = t
    efx.shake_total = t
  end
  efx.shake_intensity = math.max(0, intensity or 0)
end

function effect.flash(time, color)
  local t = math.max(0, time or 0)
  if t > efx.flash_left then
    efx.flash_left = t
    efx.flash_total = t
  end
  efx.flash_color = color or 0
end

function effect.slow_mo(time, scale)
  local t = math.max(0, time or 0)
  if t > efx.slow_mo_left then efx.slow_mo_left = t end
  efx.slow_mo_scale = math.max(0, scale or 0)
end

function effect.stop()
  efx.hitstop_left = 0
  efx.shake_left = 0; efx.shake_total = 0; efx.shake_intensity = 0
  efx.flash_left = 0; efx.flash_total = 0; efx.flash_color = 0
  efx.slow_mo_left = 0; efx.slow_mo_scale = 1
  efx.tr = nil
end

-- Scene transition. The engine draws fades, wipes, and irises on the RT;
-- the shim implements the full timing contract but renders every kind as
-- a fade (documented limitation - wipes/iris need the engine's overlay
-- shapes). Covered/cancel semantics are identical to the engine.
function effect.transition(seconds, kind, color, opts)
  local hold = 0
  if type(opts) == "table" and type(opts.hold) == "number" then
    hold = math.max(0, opts.hold)
  end
  efx.tr = { t = 0, phase = math.max(0.001, seconds or 0.5), hold = hold }
end

function effect.transition_covered()
  local tr = efx.tr
  if not tr then return false end
  return tr.t >= tr.phase and tr.t < tr.phase + tr.hold + 1e-6
end

function effect.transition_cancel()
  efx.tr = nil
end

-- Internal helpers used by love.update / love.draw.

local function effect_tick(dt)
  efx.hitstop_left = math.max(0, efx.hitstop_left - dt)
  efx.shake_left = math.max(0, efx.shake_left - dt)
  efx.flash_left = math.max(0, efx.flash_left - dt)
  efx.slow_mo_left = math.max(0, efx.slow_mo_left - dt)
  if efx.slow_mo_left == 0 then efx.slow_mo_scale = 1 end
  if efx.tr then
    efx.tr.t = efx.tr.t + dt
    if efx.tr.t >= efx.tr.phase * 2 + efx.tr.hold then efx.tr = nil end
  end
end

-- Returns the transition's fade alpha for this frame (0..1), or nil when
-- no transition is in flight. Called by love.draw's overlay section.
local function transition_alpha()
  local tr = efx.tr
  if not tr then return nil end
  local p
  if tr.t < tr.phase then
    p = tr.t / tr.phase
  elseif tr.t < tr.phase + tr.hold then
    p = 1
  else
    p = 1 - math.min(1, (tr.t - tr.phase - tr.hold) / tr.phase)
  end
  return math.max(0, math.min(1, p))
end

local function effect_shake_offset()
  if efx.shake_left <= 0 or efx.shake_total <= 0 then return 0, 0 end
  local decay = efx.shake_left / efx.shake_total
  local mag = efx.shake_intensity * decay
  local angle = math.random() * math.pi * 2
  return math.cos(angle) * mag, math.sin(angle) * mag
end

-- === timer (stub) ===

-- timer module (STUB) ------------------------------------------------------
-- Engine-side subsystem shipped in runtime/timer.lua and pumped by the
-- engine's internal tick seam; there is no seam in the Love2D shim yet,
-- so games using `timer.*` parse and load here but callbacks do not fire.
-- Per the documented no-op policy this entry exists so `usagi loveify`
-- output runs; porting the scheduler for real (it is pure Lua — pump
-- timer.tick(dt) from love.update) is the recorded follow-up.

local timer = {}
function timer.after(sec, fn) return nil end
function timer.after_frames(n, fn) return nil end
function timer.every(sec, fn, opts) return nil end
function timer.cancel(id) end
function timer.clear() end
function timer.pause_all() end
function timer.resume_all() end
function timer.count() return 0 end

-- === tween (stub) ===

-- tween module (STUB) ------------------------------------------------------
-- Engine-side subsystem shipped in runtime/tween.lua and pumped by the
-- engine's internal tick seam; there is no seam in the Love2D shim yet,
-- so games using `tween.*` parse and load here but values do not animate.
-- Per the documented no-op policy this entry exists so `usagi loveify`
-- output runs; porting the scheduler for real (it is pure Lua - pump
-- tween.tick(dt) from love.update) is the recorded follow-up.

local tween = {}
function tween.to(target, fields, opts) return nil end
function tween.stop(id) end
function tween.stop_all(target) end
function tween.count(target) return 0 end

-- === anim (stub) ===

-- anim module (STUB) -------------------------------------------------------
-- Engine-side subsystem shipped in runtime/anim.lua and pumped by the
-- engine's internal tick seam; there is no seam in the Love2D shim yet,
-- so games using `anim.*` parse and load here but machines do not advance.
-- Per the documented no-op policy this entry exists so `usagi loveify`
-- output runs; porting the machines for real (pure Lua - pump
-- anim.tick(dt) from love.update) is the recorded follow-up.

local anim = {}
function anim.new_machine(defs) return { clips = defs or {} } end
function anim.auto(machine) end
function anim.halt(machine) end
function anim.play(machine, name, owner) end
function anim.update(machine, dt) end
function anim.frame(machine) return nil end
function anim.done(machine) return false end

-- === camera (stub) ===

-- camera module (STUB) ------------------------------------------------------
-- Engine-side hybrid subsystem (runtime/camera.lua + a modelview apply in
-- the engine's draw path). The Love2D shim can emulate it with
-- love.graphics.translate/applyTransform, but v1 ships the documented stub
-- per policy: games using `camera.*` parse and load here; the view does not
-- move. Porting (wrap love.graphics.translate around the offset) is the
-- recorded follow-up.

local camera = {}
camera.x = 0
camera.y = 0
function camera.set(pos_or_x, y)
  if type(pos_or_x) == "table" then pos_or_x, y = pos_or_x.x, pos_or_x.y end
  if type(pos_or_x) ~= "number" or type(y) ~= "number" then
    error("camera.set(x, y): both arguments must be numbers", 2)
  end
  camera.x, camera.y = math.floor(pos_or_x), math.floor(y)
end
function camera.push() end
function camera.pop() end
function camera.follow(target, opts) end
function camera.bounds(bx, by, bw, bh) end
function camera.screen_to_world(sx, sy)
  if type(sx) ~= "number" or type(sy) ~= "number" then
    error("camera.screen_to_world(sx, sy): both arguments must be numbers", 2)
  end
  return sx + camera.x, sy + camera.y
end
function camera.world_to_screen(wx, wy)
  if type(wx) ~= "number" or type(wy) ~= "number" then
    error("camera.world_to_screen(wx, wy): both arguments must be numbers", 2)
  end
  return wx - camera.x, wy - camera.y
end
function camera.tick(dt) end

-- === audio (stub) ===

-- audio module (STUB) -------------------------------------------------------
-- Bus levels ride the engine's voice-apply path (per-call multiply for sfx,
-- live re-apply for music streams); Love has no equivalent hook without
-- wrapping every play call, so v1 ships the documented stub per policy:
-- games using `audio.*` parse and load here; bus levels do not sound.
-- Porting (wrap love.audio.setVolume per source group) is the recorded
-- follow-up.

local audio = {}
function audio.bus_volume(bus, v) end
function audio.bus(bus) return 1.0 end
function audio.duck(bus, to, seconds) end
function audio.mute(bus) end
function audio.unmute(bus) end
function audio.buses() return { sfx = 1.0, music = 1.0 } end

-- === rng (stub) ===

-- rng module (STUB) -------------------------------------------------------
-- Engine-side subsystem shipped in runtime/rng.lua. Pure Lua, but it uses
-- the 5.2+ bitwise operator syntax (`<<`, `>>`, `&`, `~`), which the shim's
-- LuaJIT target only exposes as the bit.* library (no operator syntax
-- without the 52compat build), so a verbatim port is not free. Per the
-- documented no-op policy this entry exists so `usagi loveify` output
-- runs; porting the stream through bit.* (same xoshiro128** semantics)
-- is the recorded follow-up.

local rng = {}
function rng.new(seed) return { s1 = seed or 0, s2 = 0, s3 = 0, s4 = 0 } end
function rng.next(r) return 0 end
function rng.int(r, a, b) return a end
function rng.pick(r, t) return t and t[1] end
function rng.shuffle(r, t) return t end
function rng.state(r) return "" end
function rng.set_state(r, s) end

-- === tile (ported) ===

-- tile module (PORTED) -----------------------------------------------------
-- Boolean-solidity tile grid with DDA raycasts, ported verbatim from
-- runtime/tile.lua: it is pure Lua with no engine dependency, so Love2D
-- games get the real thing, not a stub. Contract highlights: out of
-- bounds reads as SOLID (walls at the edges by default); tiles are
-- half-open and every query agrees on the rule; renders nothing.

local tile = {}
local function tile_err(fn_name, arg, expected, got)
  error(string.format("tile.%s: arg %s must be %s, got %s", fn_name,
    tostring(arg), expected, got), 3)
end
local function tile_num(fn_name, arg, v)
  if type(v) ~= "number" then tile_err(fn_name, arg, "a number", type(v)) end
  if v ~= v or v == math.huge or v == -math.huge then
    tile_err(fn_name, arg, "a finite number", tostring(v))
  end
end
local function tile_int(fn_name, arg, v)
  tile_num(fn_name, arg, v)
  if v % 1 ~= 0 then tile_err(fn_name, arg, "an integer", tostring(v)) end
end
local function tile_rect(fn_name, arg_idx, rect)
  if type(rect) ~= "table" then
    tile_err(fn_name, arg_idx, "a rect table {x, y, w, h}", type(rect))
  end
  for _, f in ipairs({ "x", "y", "w", "h" }) do
    if type(rect[f]) ~= "number" then
      tile_err(fn_name, arg_idx, "a rect table with numeric '" .. f .. "'",
        type(rect[f]))
    end
  end
  for _, f in ipairs({ "x", "y", "w", "h" }) do tile_num(fn_name, arg_idx, rect[f]) end
end
local function tile_map(fn_name, arg_idx, m)
  if
    type(m) ~= "table"
    or type(m.solid) ~= "table"
    or type(m.tile_w) ~= "number"
    or type(m.tile_h) ~= "number"
    or type(m.cols) ~= "number"
    or type(m.rows) ~= "number"
  then
    tile_err(fn_name, arg_idx, "a map (tile.new)", type(m))
  end
end
local function tile_tx(fn_name, arg_idx, m, tx)
  tile_int(fn_name, arg_idx, tx)
  if tx < 0 or tx >= m.cols then
    error(string.format("tile.%s: tx %s outside 0..%d (cols - 1)",
      fn_name, tostring(tx), m.cols - 1), 3)
  end
end
local function tile_ty(fn_name, arg_idx, m, ty)
  tile_int(fn_name, arg_idx, ty)
  if ty < 0 or ty >= m.rows then
    error(string.format("tile.%s: ty %s outside 0..%d (rows - 1)",
      fn_name, tostring(ty), m.rows - 1), 3)
  end
end

function tile.new(tile_w, tile_h, cols, rows)
  tile_num("new", 1, tile_w)
  tile_num("new", 2, tile_h)
  tile_int("new", 3, cols)
  tile_int("new", 4, rows)
  if tile_w <= 0 or tile_h <= 0 or cols <= 0 or rows <= 0 then
    error("tile.new: tile size, cols and rows must be > 0", 3)
  end
  local m = { tile_w = tile_w, tile_h = tile_h, cols = cols, rows = rows,
              solid = {} }
  for i = 1, cols * rows do m.solid[i] = false end
  return m
end

function tile.set_solid(m, tx, ty, solid)
  tile_map("set_solid", 1, m)
  tile_tx("set_solid", 2, m, tx)
  tile_ty("set_solid", 3, m, ty)
  if solid == nil then solid = true end
  if type(solid) ~= "boolean" then
    tile_err("set_solid", 4, "a boolean or nil", type(solid))
  end
  m.solid[ty * m.cols + tx + 1] = solid
end

function tile.set_row(m, ty, solids)
  tile_map("set_row", 1, m)
  tile_ty("set_row", 2, m, ty)
  if type(solids) ~= "table" then tile_err("set_row", 3, "a table", type(solids)) end
  if #solids ~= m.cols then
    error("tile.set_row: row must have cols (" .. m.cols .. ") entries, got " ..
      #solids, 3)
  end
  for tx = 1, m.cols do
    local v = solids[tx]
    if type(v) ~= "boolean" then
      tile_err("set_row", 3, "a dense array of booleans",
        "non-boolean at index " .. tx)
    end
    m.solid[ty * m.cols + tx] = v
  end
end

function tile.from_grid(m, grid)
  tile_map("from_grid", 1, m)
  if type(grid) ~= "table" then tile_err("from_grid", 2, "a table", type(grid)) end
  local want = m.cols * m.rows
  if #grid ~= want then
    error("tile.from_grid: grid must be cols*rows (" .. want ..
      ") entries, got " .. #grid, 3)
  end
  for i = 1, want do
    local v = grid[i]
    if type(v) ~= "boolean" then
      tile_err("from_grid", 2, "a flat array of booleans",
        "non-boolean at index " .. i)
    end
    m.solid[i] = v
  end
end

function tile.is_solid(m, tx, ty)
  tile_map("is_solid", 1, m)
  tile_int("is_solid", 2, tx)
  tile_int("is_solid", 3, ty)
  if tx < 0 or tx >= m.cols or ty < 0 or ty >= m.rows then return true end
  return m.solid[ty * m.cols + tx + 1] == true
end

function tile.solid_at(m, x, y)
  tile_map("solid_at", 1, m)
  tile_num("solid_at", 2, x)
  tile_num("solid_at", 3, y)
  return tile.is_solid(m, math.floor(x / m.tile_w), math.floor(y / m.tile_h))
end

function tile.query_rect(m, rect)
  tile_map("query_rect", 1, m)
  tile_rect("query_rect", 2, rect)
  if rect.w <= 0 or rect.h <= 0 then
    error("tile.query_rect: w and h must be > 0", 3)
  end
  local tx0 = math.floor(rect.x / m.tile_w)
  local ty0 = math.floor(rect.y / m.tile_h)
  local tx1 = math.ceil((rect.x + rect.w) / m.tile_w) - 1
  local ty1 = math.ceil((rect.y + rect.h) / m.tile_h) - 1
  local out, n = {}, 0
  for ty = ty0, ty1 do
    for tx = tx0, tx1 do
      if tile.is_solid(m, tx, ty) then
        n = n + 1
        out[n] = { tx = tx, ty = ty }
      end
    end
  end
  return out
end

function tile.raycast(m, x0, y0, x1, y1)
  tile_map("raycast", 1, m)
  tile_num("raycast", 2, x0)
  tile_num("raycast", 3, y0)
  tile_num("raycast", 4, x1)
  tile_num("raycast", 5, y1)
  local tw, th = m.tile_w, m.tile_h
  local tx, ty = math.floor(x0 / tw), math.floor(y0 / th)
  if tile.is_solid(m, tx, ty) then return { tx = tx, ty = ty } end
  local tx1, ty1 = math.floor(x1 / tw), math.floor(y1 / th)
  if tx == tx1 and ty == ty1 then return nil end
  local dx, dy = x1 - x0, y1 - y0
  local stepx, stepy, tdx, tdy, tmx, tmy = 0, 0, math.huge, math.huge,
                                          math.huge, math.huge
  if dx > 0 then
    stepx, tdx = 1, tw / dx
    tmx = ((tx + 1) * tw - x0) / dx
  elseif dx < 0 then
    stepx, tdx = -1, -tw / dx
    tmx = (tx * tw - x0) / dx
  end
  if dy > 0 then
    stepy, tdy = 1, th / dy
    tmy = ((ty + 1) * th - y0) / dy
  elseif dy < 0 then
    stepy, tdy = -1, -th / dy
    tmy = (ty * th - y0) / dy
  end
  local steps = math.abs(tx1 - tx) + math.abs(ty1 - ty) + 2
  for _ = 1, steps do
    if tmx <= tmy then
      tx = tx + stepx
      tmx = tmx + tdx
    else
      ty = ty + stepy
      tmy = tmy + tdy
    end
    if tile.is_solid(m, tx, ty) then return { tx = tx, ty = ty } end
    if tx == tx1 and ty == ty1 then return nil end
  end
  return nil
end

-- === nav (stub) ===

-- nav module (STUB) -------------------------------------------------------
-- Engine-side subsystem shipped in runtime/nav.lua. It is pure Lua like
-- spatial, but per the locked file list it lands as a documented stub:
-- games using `nav.*` parse and load here, grids are inert tables, and
-- nav.path returns nil (unreachable) so chase logic no-ops instead of
-- crashing. Porting it for real (spatial-style PORT - no engine
-- dependency, verbatim from runtime/nav.lua) is the recorded follow-up.

local nav = {}
function nav.grid(cols, rows) return { cols = cols, rows = rows } end
function nav.set_cost(g, tx, ty, cost) end
function nav.cost(g, tx, ty) return 1 end
function nav.path(g, from, to, opts) return nil end

-- === physics (stub) ===

-- physics module (STUB) ----------------------------------------------------
-- Engine-side subsystem shipped in runtime/physics.lua and pumped by the
-- engine's internal tick seam; there is no seam in the Love2D shim yet,
-- so games using `physics.*` parse and load here but bodies never move.
-- Per the documented no-op policy this entry exists so `usagi loveify`
-- output runs: worlds and bodies are inert tables that hold their shapes
-- (so rendering code works) while the solver itself no-ops. Porting the
-- solver for real (it is pure Lua - pump physics.tick(dt) from
-- love.update) is the recorded follow-up.

local physics = {}
function physics.new(opts)
  return { bodies = {}, gravity = { x = 0, y = 300 }, accumulator = 0,
           fixed = 1 / 60, paused = false }
end
function physics.body(world, kind, shape, opts)
  local body = {}
  for k, v in pairs(shape or {}) do body[k] = v end
  body.kind = kind
  body.vx, body.vy = 0, 0
  body.bounciness = (opts and opts.bounciness) or 0
  body.friction = (opts and opts.friction) or 0
  body.layer = (opts and opts.layer) or "default"
  body.static = (opts and opts.static == true) or false
  body.mask = opts and opts.mask or nil
  world.bodies[#world.bodies + 1] = body
  return body
end
function physics.step(world, dt) end
function physics.collisions(world, body) return {} end
function physics.destroy(world) end

-- === spatial ===

-- spatial module (PORTED) --------------------------------------------------
-- Uniform-grid broad phase, ported verbatim from runtime/spatial.lua: it
-- is pure Lua with no engine dependency, so Love2D games get the real
-- thing, not a stub.

local spatial = {}
local function spatial_err(fn_name, arg, expected, got)
  error(string.format("spatial.%s: arg %s must be %s, got %s",
    fn_name, tostring(arg), expected, got), 3)
end
local function spatial_check_num(fn_name, arg, v)
  if type(v) ~= "number" then spatial_err(fn_name, arg, "a number", type(v)) end
  if v ~= v or v == math.huge or v == -math.huge then
    spatial_err(fn_name, arg, "a finite number", tostring(v))
  end
end
local function spatial_key_of(cx, cy) return cx .. "," .. cy end
local function spatial_range(g, x, y, hw, hh)
  return math.floor((x - hw) / g.cell_w), math.floor((y - hh) / g.cell_h),
         math.floor((x + hw) / g.cell_w), math.floor((y + hh) / g.cell_h)
end
local function spatial_place(g, id, x, y, hw, hh)
  local body = g.bodies[id]
  if body then
    for k in pairs(body.cells) do
      local cell = g.cells[k]
      if cell then
        cell[id] = nil
        if next(cell) == nil then g.cells[k] = nil end
      end
    end
  end
  local cells = {}
  local cx0, cy0, cx1, cy1 = spatial_range(g, x, y, hw, hh)
  for cx = cx0, cx1 do
    for cy = cy0, cy1 do
      local k = spatial_key_of(cx, cy)
      local cell = g.cells[k]
      if not cell then cell = {}; g.cells[k] = cell end
      cell[id] = true
      cells[k] = true
    end
  end
  g.bodies[id] = { x = x, y = y, hw = hw, hh = hh, cells = cells }
end
function spatial.new(cell_w, cell_h)
  spatial_check_num("new", 1, cell_w)
  spatial_check_num("new", 2, cell_h)
  if cell_w <= 0 or cell_h <= 0 then
    error("spatial.new: cell sizes must be > 0", 3)
  end
  return { cell_w = cell_w, cell_h = cell_h, bodies = {}, cells = {} }
end
function spatial.insert(g, id, x, y, w, h)
  if id == nil then spatial_err("insert", 2, "a non-nil id", "nil") end
  spatial_check_num("insert", 5, w)
  spatial_check_num("insert", 6, h)
  if w <= 0 or h <= 0 then error("spatial.insert: w and h must be > 0", 3) end
  spatial_place(g, id, x + w / 2, y + h / 2, w / 2, h / 2)
end
function spatial.insert_circle(g, id, x, y, r)
  if id == nil then spatial_err("insert_circle", 2, "a non-nil id", "nil") end
  spatial_check_num("insert_circle", 5, r)
  if r <= 0 then error("spatial.insert_circle: r must be > 0", 3) end
  spatial_place(g, id, x, y, r, r)
end
function spatial.move(g, id, x, y)
  local body = g.bodies[id]
  if not body then error("spatial.move: unknown id " .. tostring(id), 3) end
  spatial_place(g, id, x, y, body.hw, body.hh)
end
function spatial.remove(g, id)
  local body = g.bodies[id]
  if not body then return end
  for k in pairs(body.cells) do
    local cell = g.cells[k]
    if cell then
      cell[id] = nil
      if next(cell) == nil then g.cells[k] = nil end
    end
  end
  g.bodies[id] = nil
end
local function spatial_query(g, cx, cy, hw, hh)
  local cx0, cy0, cx1, cy1 = spatial_range(g, cx, cy, hw, hh)
  local out, n, seen = {}, 0, nil
  for cx_i = cx0, cx1 do
    for cy_i = cy0, cy1 do
      local cell = g.cells[spatial_key_of(cx_i, cy_i)]
      if cell then
        for id in pairs(cell) do
          if seen == nil then seen = {} end
          if not seen[id] then
            seen[id] = true
            n = n + 1
            out[n] = id
          end
        end
      end
    end
  end
  return out
end
function spatial.query_rect(g, rect)
  return spatial_query(g, rect.x + rect.w / 2, rect.y + rect.h / 2,
                       rect.w / 2, rect.h / 2)
end
function spatial.query_circle(g, circ)
  return spatial_query(g, circ.x, circ.y, circ.r, circ.r)
end
function spatial.count(g)
  local n = 0
  for _ in pairs(g.bodies) do n = n + 1 end
  return n
end

-- === draw (ported) ===

-- Ported verbatim from runtime/draw.lua (pure Lua, no engine
-- dependency): the same contract Love2D games get as engine games.

do
-- draw — per-frame draw queue with layers, z, and y-sort.
--
-- Global `draw`, no `require` needed. Queue DESCRIPTORS (plain tables, no
-- closures) from `_update` or `_draw`, then call `draw.flush()` once per
-- frame in `_draw`: entries sort by declared layer order, then z, then y
-- (the top-down y-sort), then insertion order, and draw through the
-- engine's normal immediate calls — same-call batches still batch.
--
--   -- once, in _init:
--   draw.layers("floor", "world", "fx", "ui")
--   -- in _update or _draw:
--   draw.queue({ img = "player", x = p.x, y = p.y, layer = "world" })
--   draw.queue({ img = "tree", x = t.x, y = t.y, layer = "world" })
--   draw.queue({ img = "shadow", x = p.x, y = p.y, layer = "floor" })
--   draw.queue({ kind = "custom", key = "draw_boss_aura",
--                owner = State, layer = "fx", z = 5 })
--   -- in _draw, after all queues:
--   draw.flush()
--
-- Descriptor kinds v1 (the FIRST matching key names the kind):
--   { img = "name", x, y, alpha?, layer?, z?, y? }
--   { spr = index, x, y, alpha?, layer?, z?, y? }
--   { rect_fill = { x, y, w, h }, color, alpha?, layer?, z? }
--   { circ_fill = { x, y, r }, color, alpha?, layer?, z? }
--   { text = "str", x, y, color?, alpha?, layer?, z? }
--   { kind = "custom", key = "draw_x", owner?, layer?, z?, ... }
--     - resolved at flush as `owner[key](entry)`; `owner` defaults to the
--       globals (so a bare `key = "draw_boss_aura"` resolves
--       `State.draw_boss_aura` when State is a global). Keys, not
--       closures: dump-safe and reload-safe.
--
-- Sort rule (locked, stable): (layer_index, z, y, insertion) ascending —
-- `y` defaults to the entry's draw y when it has one. Entries are
-- consumed by flush (the queue is per-frame by design). `draw.clear()`
-- drops everything queued; `draw.clear(layer)` drops one layer's entries.
--
-- Reload behavior: the queue is per-frame scratch, so there is nothing to
-- preserve; the layer declaration re-runs in `_init` (or the entry chunk)
-- on reload, exactly like any other top-level setup. F5 resets.
--
-- Queue-point rule when `fixed_update` is set: `_update` runs N times per
-- rendered frame, so queueing from `_update` queues N copies. Queue from
-- `_draw` (once per frame) or rely on flush() consuming the queue.

local draw = {}

local T = {
  layer_names = nil,  -- dense array: declared order
  layer_index = nil,  -- name -> 1-based index
  queue = {},         -- dense array of entries
  insertion = 0,      -- monotonic tiebreaker
}

local function err(fn_name, msg)
  error("draw." .. fn_name .. ": " .. msg, 3)
end

---Declares the layer order (bottom first). Call once in `_init` (or at
---the top of the entry chunk) before any queue call. Re-calling replaces
---the order and validates already-queued entries against it.
---@param ... string  layer names in draw order
function draw.layers(...)
  local names = { ... }
  if #names == 0 then
    err("layers", "declare at least one layer name")
  end
  local index = {}
  for i, name in ipairs(names) do
    if type(name) ~= "string" then
      err("layers", "layer names must be strings, got " .. type(name))
    end
    if index[name] then
      err("layers", "duplicate layer name '" .. name .. "'")
    end
    index[name] = i
  end
  T.layer_names = names
  T.layer_index = index
end

-- Resolves an entry's kind from its descriptor keys. Returns
-- (kind_name, error_message).
local function kind_of(entry)
  if entry.kind == "custom" then
    return "custom", nil
  end
  local found = nil
  for _, k in ipairs({ "img", "spr", "rect_fill", "circ_fill", "text" }) do
    if entry[k] ~= nil then
      if found then
        return nil, "multiple kind keys (" .. found .. " + " .. k .. ")"
      end
      found = k
    end
  end
  if found then
    return found, nil
  end
  if entry.kind ~= nil then
    return nil, "unknown kind '" .. tostring(entry.kind) .. "'"
  end
  return nil, "no kind key (img, spr, rect_fill, circ_fill, text, kind = 'custom')"
end

local function layer_of(entry)
  if entry.layer == nil then
    if T.layer_index and #T.layer_names == 1 then
      return T.layer_names[1], T.layer_index[T.layer_names[1]]
    end
    return nil, nil
  end
  local idx = T.layer_index and T.layer_index[entry.layer]
  if not idx then
    local declared = T.layer_names and table.concat(T.layer_names, ", ") or "nothing"
    return nil, "unknown layer '" .. tostring(entry.layer) .. "' (declared: " .. declared
      .. ")"
  end
  return entry.layer, idx
end

---Queues one descriptor for this frame's flush. Validated now (kind,
---layer, basic field shapes) so a typo fails at the queue site, not
---mid-draw.
---@param entry table  a descriptor; see the module header for the shapes
function draw.queue(entry)
  if type(entry) ~= "table" then
    err("queue", "arg 1 must be a descriptor table, got " .. type(entry))
  end
  if not T.layer_names then
    err("queue", "call draw.layers(...) first (once, in _init)")
  end
  local kind, kerr = kind_of(entry)
  if not kind then
    err("queue", kerr)
  end
  local _, lidx = layer_of(entry)
  if not lidx then
    err("queue", "entry needs a 'layer' from the declared set (declared: "
      .. table.concat(T.layer_names, ", ") .. ")")
  end
  if kind == "custom" then
    if type(entry.key) ~= "string" then
      err("queue", "custom entries need a string 'key'")
    end
    if entry.owner ~= nil and type(entry.owner) ~= "table" then
      err("queue", "custom 'owner' must be a table or nil")
    end
  elseif kind == "img" then
    if type(entry.x) ~= "number" or type(entry.y) ~= "number" then
      err("queue", "img entries need numeric x and y")
    end
  elseif kind == "spr" then
    if type(entry.spr) ~= "number" or type(entry.x) ~= "number" or type(entry.y) ~= "number" then
      err("queue", "spr entries need numeric spr, x, y")
    end
  elseif kind == "rect_fill" then
    local r = entry.rect_fill
    if type(r) ~= "table" or type(r.x) ~= "number" or type(r.y) ~= "number"
      or type(r.w) ~= "number" or type(r.h) ~= "number" then
      err("queue", "rect_fill entries need rect_fill = { x, y, w, h }")
    end
    if type(entry.color) ~= "number" then
      err("queue", "rect_fill entries need a numeric color")
    end
  elseif kind == "circ_fill" then
    local c = entry.circ_fill
    if type(c) ~= "table" or type(c.x) ~= "number" or type(c.y) ~= "number"
      or type(c.r) ~= "number" then
      err("queue", "circ_fill entries need circ_fill = { x, y, r }")
    end
    if type(entry.color) ~= "number" then
      err("queue", "circ_fill entries need a numeric color")
    end
  elseif kind == "text" then
    if type(entry.text) ~= "string" or type(entry.x) ~= "number" or type(entry.y) ~= "number" then
      err("queue", "text entries need text, numeric x, y")
    end
  end
  T.insertion = T.insertion + 1
  entry.__insertion = T.insertion
  T.queue[#T.queue + 1] = entry
end

---Drops queued entries: everything (no arg) or one layer's entries.
---@param layer string|nil  layer name, or nil for all
function draw.clear(layer)
  if layer == nil then
    T.queue = {}
    return
  end
  local idx = T.layer_index and T.layer_index[layer]
  if not idx then
    err("clear", "unknown layer '" .. tostring(layer) .. "'")
  end
  local kept = {}
  for _, entry in ipairs(T.queue) do
    local _, lidx = layer_of(entry)
    if lidx ~= idx then
      kept[#kept + 1] = entry
    end
  end
  T.queue = kept
end

---Number of queued entries (debug/testing aid).
---@return integer count
function draw.count()
  return #T.queue
end

---Sorts (layer order, z, y, insertion) and draws every queued entry, then
---consumes the queue. Call ONCE per frame, from `_draw` (draw calls
---outside `_draw` already error — flush inherits that guard through the
---gfx calls it makes).
function draw.flush()
  if not T.layer_names then
    err("flush", "call draw.layers(...) first (once, in _init)")
  end
  local entries = T.queue
  T.queue = {}
  -- Fully-determined sort key = stable order without a stable sort.
  table.sort(entries, function(a, b)
    local _, lai = layer_of(a)
    local _, lbi = layer_of(b)
    lai = lai or 0
    lbi = lbi or 0
    if lai ~= lbi then
      return lai < lbi
    end
    local za = a.z or 0
    local zb = b.z or 0
    if za ~= zb then
      return za < zb
    end
    local ya = a.y or 0
    local yb = b.y or 0
    if ya ~= yb then
      return ya < yb
    end
    return a.__insertion < b.__insertion
  end)
  for _, entry in ipairs(entries) do
    local kind = kind_of(entry)
    if kind == "img" then
      gfx.img(entry.img, entry.x, entry.y, entry.alpha)
    elseif kind == "spr" then
      gfx.spr(entry.spr, entry.x, entry.y, entry.alpha)
    elseif kind == "rect_fill" then
      gfx.rect_fill(entry.rect_fill.x, entry.rect_fill.y, entry.rect_fill.w,
        entry.rect_fill.h, entry.color, entry.alpha)
    elseif kind == "circ_fill" then
      gfx.circ_fill(entry.circ_fill.x, entry.circ_fill.y, entry.circ_fill.r,
        entry.color, entry.alpha)
    elseif kind == "text" then
      gfx.text(entry.text, entry.x, entry.y, entry.color or gfx.COLOR_WHITE,
        entry.alpha)
    elseif kind == "custom" then
      local owner = entry.owner or _G
      local f = owner[entry.key]
      if type(f) ~= "function" then
        err("flush", "custom key '" .. entry.key .. "' is "
          .. type(f) .. " on the owner table, expected a function")
      end
      f(entry)
    end
  end
end

_G.draw = draw
end

-- === preload (ported) ===

-- Ported verbatim from runtime/preload.lua (pure Lua, no engine
-- dependency): the same contract Love2D games get as engine games.

do
-- preload — spread file loads across frames for hitch-free loading screens.
--
-- Global `preload`, no `require` needed. Files load synchronously anyway
-- (usagi.read_json / read_text through the VFS); the SPREAD is what
-- removes the hitch: one path per step keeps each frame cheap while a
-- progress bar draws.
--
--   -- _init
--   State.loader = preload.new({ "levels/01.json", "levels/02.json",
--                                "dialog/intro.txt" })
--   -- _update
--   if preload.step(State.loader) == "done" then
--     State.scene = "title"
--   end
--   -- _draw
--   local p = preload.progress(State.loader)
--   gfx.rect_fill(0, 100, usagi.GAME_W * p, 4, gfx.COLOR_GREEN)
--
-- Contract (locked):
-- - Results land in `loader.results` keyed by path, exactly the
--   usagi.read_json / read_text semantics (JSON -> table, text -> string).
-- - A read error does not throw mid-loading-screen: it is stored in
--   `loader.errors[path]` and `step` keeps going. Check `preload.errors`
--   count (or the table) after done.
-- - `step` after `done` is a no-op (returns "done" forever).
-- - Paths ride the same VFS rules as the data readers: forward-slash,
--   relative to the project's `data/` dir for read_json/read_text.
--
-- Reload behavior: loaders live in game state; a live reload re-runs the
-- chunk that created the loader, so the load restarts from scratch
-- (documented: guard the creation in _init or with a State flag). F5
-- resets. No tick registration — the game calls step() where it wants.
--
-- Queue-point note when `fixed_update` is set: the step budget is per
-- fixed step; call step from `_draw` for a per-frame budget.

local preload = {}

local function err(fn_name, msg)
  error("preload." .. fn_name .. ": " .. msg, 3)
end

---Creates a loader for `paths` (dense array of data/ paths). The order is
---the load order; results/errors fill in as steps run.
---@param paths table  `{ "levels/01.json", "dialog/intro.txt", ... }`
---@return table loader  `{ results = {}, errors = {}, state = "loading" }`
function preload.new(paths)
  if type(paths) ~= "table" then
    err("new", "arg 1 must be an array of data/ paths, got " .. type(paths))
  end
  for i, p in ipairs(paths) do
    if type(p) ~= "string" then
      err("new", "paths[" .. i .. "] must be a string, got " .. type(p))
    end
  end
  return {
    paths = paths,
    next = 1,
    results = {},
    errors = {},
    state = "loading",
  }
end

---Loads up to `budget` (default 1) remaining paths, synchronously. Returns
---the loader state: "loading" while paths remain, "done" once every path
---is resolved (successfully or as a captured error). Calling step after
---done is a no-op.
---@param loader table  from preload.new
---@param budget number|nil  max paths to load this call (default 1)
---@return string state
function preload.step(loader, budget)
  if type(loader) ~= "table" or type(loader.paths) ~= "table" then
    err("step", "arg 1 must be a loader (preload.new), got " .. type(loader))
  end
  if loader.state == "done" then
    return "done"
  end
  local n = budget or 1
  if type(n) ~= "number" or n ~= n or n < 1 then
    err("step", "budget must be a number >= 1, got " .. tostring(n))
  end
  local total = #loader.paths
  while loader.next <= total and n >= 1 do
    local path = loader.paths[loader.next]
    local ok, result = pcall(function()
      if path:sub(-5) == ".json" then
        return usagi.read_json(path)
      end
      return usagi.read_text(path)
    end)
    if ok then
      loader.results[path] = result
    else
      loader.errors[path] = tostring(result)
    end
    loader.next = loader.next + 1
    n = n - 1
  end
  if loader.next > total then
    loader.state = "done"
  end
  return loader.state
end

---Load fraction 0..1 (done = 1). Progress counts captured errors as
---resolved: the bar reaches the end even when files failed.
---@param loader table
---@return number progress
function preload.progress(loader)
  if type(loader) ~= "table" or type(loader.paths) ~= "table" then
    err("progress", "arg 1 must be a loader (preload.new), got " .. type(loader))
  end
  local total = #loader.paths
  if total == 0 then
    return 1
  end
  local resolved = loader.next - 1
  if resolved > total then
    resolved = total
  end
  return resolved / total
end

---"loading" | "done". Done means every path was attempted, not that all
---succeeded — check `loader.errors` for failures.
---@param loader table
---@return string state
function preload.state(loader)
  if type(loader) ~= "table" then
    err("state", "arg 1 must be a loader (preload.new), got " .. type(loader))
  end
  return loader.state or "loading"
end

_G.preload = preload
end

-- === i18n (ported) ===

-- Ported verbatim from runtime/i18n.lua (pure Lua, no engine
-- dependency): the same contract Love2D games get as engine games.

do
-- i18n — locale string tables with fallback chain and {{var}} interpolation.
--
-- Global `i18n`, no `require` needed. String tables live in JSON files
-- under data/ (usagi.read_json rules); the fallback chain is the load
-- order — later loads fall back to earlier locales for missing keys.
--
--   -- _init (or chunk top level: reload re-runs it, so strings refresh)
--   i18n.load({ en = "strings/en.json", es = "strings/es.json" })
--   i18n.locale("es")
--   -- anywhere
--   gfx.text(i18n.t("menu.start"), 10, 10, gfx.COLOR_WHITE)
--   gfx.text(i18n.t("score.points", { points = 120 }), 10, 20, gfx.COLOR_WHITE)
--
-- Contract (locked):
-- - `i18n.t(key)` walks the CURRENT locale first, then the fallback chain
--   (load order). Missing keys render as `[key]` — visible and greppable,
--   never blank.
-- - `{{name}}` interpolates from the `vars` table; non-string values
--   render error-free via tostring.
-- - Locale files ride live reload: the chunk that called `load` re-runs
--   on save, so edited strings refresh without F5 (same behavior the
--   localization example demonstrates by hand).
-- - Dot paths: `i18n.t("menu.options")` walks nested tables
--   (`{ menu = { options = "..." } }`).
--
-- Reload behavior: the loaded tables live in the module (identity
-- preserved); re-calling `load` with the same locales REPLACES the tables
-- (the top-level reload re-run does exactly that). F5 resets.

local i18n = {}

local T = {
  locales = {},  -- code -> table (dot-path tree)
  order = {},    -- load order: fallback chain
  current = nil, -- active locale code
}

local function err(fn_name, msg)
  error("i18n." .. fn_name .. ": " .. msg, 3)
end

---Loads locale files. `locales` maps a locale code to a data/ JSON path:
---`{ en = "strings/en.json", es = "strings/es.json" }`. Load order (the
---array's traversal order is by code name, so declare explicit chains by
---calling load once per locale, or rely on sorted-code order for the
---fallback). Later loads fall back to earlier locales.
---@param locales table  `{ code = "data/strings/<code>.json", ... }`
function i18n.load(locales)
  if type(locales) ~= "table" then
    err("load", "arg 1 must be a table of code = data/ path, got " .. type(locales))
  end
  local codes = {}
  for code, path in pairs(locales) do
    codes[#codes + 1] = code
  end
  table.sort(codes)
  for _, code in ipairs(codes) do
    local path = locales[code]
    if type(path) ~= "string" then
      err("load", "locales[" .. tostring(code) .. "] must be a data/ path string")
    end
    local ok, result = pcall(function()
      return usagi.read_json(path)
    end)
    if not ok then
      err("load", "reading locale '" .. code .. "' from '" .. path .. "': " .. tostring(result))
    end
    if type(result) ~= "table" then
      err("load", "locale '" .. code .. "' must be a JSON object")
    end
    T.locales[code] = result
    local seen = false
    for _, existing in ipairs(T.order) do
      if existing == code then
        seen = true
        break
      end
    end
    if not seen then
      T.order[#T.order + 1] = code
    end
  end
  -- Default: first-loaded locale becomes active (explicit chain: call
  -- load in fallback order, then locale()).
  if not T.current then
    T.current = T.order[1]
  end
end

---Sets (or queries) the active locale. `nil` returns the current code;
---a code that was never loaded errors naming the loaded set.
---@param code string|nil
---@return string|nil current
function i18n.locale(code)
  if code == nil then
    return T.current
  end
  if type(code) ~= "string" then
    err("locale", "arg 1 must be a string or nil, got " .. type(code))
  end
  if not T.locales[code] then
    local loaded = table.concat(T.order, ", ")
    err("locale", "unknown locale '" .. code .. "' (loaded: " .. (loaded == "" and "nothing" or loaded) .. ")")
  end
  T.current = code
  return T.current
end

-- Resolves a dot path in one locale table; nil when any step is missing.
local function walk(tbl, key)
  local node = tbl
  for part in key:gmatch("[^.]+") do
    if type(node) ~= "table" then
      return nil
    end
    node = node[part]
    if node == nil then
      return nil
    end
  end
  return node
end

---Translates `key` (dot path) through the fallback chain, interpolating
---`{{name}}` from `vars`. Missing keys render as `[key]` (visible and
---greppable, never blank).
---@param key string  dot path, e.g. "menu.start"
---@param vars table|nil  `{ name = value, ... }` for {{name}}
---@return string text
function i18n.t(key, vars)
  if type(key) ~= "string" then
    err("t", "arg 1 must be a string key, got " .. type(key))
  end
  local value
  -- Current locale first, then the fallback chain in load order.
  local chain = {}
  if T.current then
    chain[#chain + 1] = T.current
  end
  for _, code in ipairs(T.order) do
    if code ~= T.current then
      chain[#chain + 1] = code
    end
  end
  for _, code in ipairs(chain) do
    local v = walk(T.locales[code], key)
    if type(v) == "string" then
      value = v
      break
    end
  end
  if not value then
    return "[" .. key .. "]"
  end
  if vars ~= nil and type(vars) ~= "table" then
    err("t", "arg 2 must be a table or nil, got " .. type(vars))
  end
  if vars then
    value = value:gsub("{{(%w+)}}", function(name)
      local v = vars[name]
      if v == nil then
        return "{{" .. name .. "}}"
      end
      return tostring(v)
    end)
  end
  return value
end

---The list of loaded locale codes in fallback order (debug/testing aid).
---@return table codes
function i18n.locales()
  local out = {}
  for i, code in ipairs(T.order) do
    out[i] = code
  end
  return out
end

_G.i18n = i18n
end

-- === gfx clip ===

-- gfx.clip_begin / gfx.clip_end: scissor inside the current target, game
-- pixels, stack depth 1. love.graphics.setScissor maps directly, so this
-- is a real port (the engine's frame-end auto-close has no Love
-- equivalent: an unclosed clip persists until the game ends it -- call
-- clip_end in the same _draw you began it in).

function gfx.clip_begin(x, y, w, h)
  if gfx._clip_active then
    error("gfx.clip_begin: a clip is already active (stack depth is 1) -- call gfx.clip_end first", 2)
  end
  if w <= 0 or h <= 0 then
    error("gfx.clip_begin: width and height must be > 0", 2)
  end
  love.graphics.setScissor(math.max(0, math.floor(x)), math.max(0, math.floor(y)),
    math.floor(w), math.floor(h))
  gfx._clip_active = true
end

function gfx.clip_end()
  if not gfx._clip_active then return end
  love.graphics.setScissor()
  gfx._clip_active = false
end

-- === globals ===

-- Install globals -----------------------------------------------------------

_G.gfx = gfx
_G.usagi = usagi
_G.util = util
_G.input = input
_G.sfx = sfx
_G.music = music
_G.effect = effect
_G.timer = timer
_G.tween = tween
_G.anim = anim
_G.camera = camera
_G.audio = audio
_G.rng = rng
_G.tile = tile
_G.nav = nav
_G.physics = physics
_G.spatial = spatial
_G.draw = draw
_G.preload = preload
_G.i18n = i18n

-- === callback wiring ===

-- Callback wrapping ---------------------------------------------------------

local function recompute_scale()
  local ww, wh = love.graphics.getDimensions()
  local sx = ww / usagi.GAME_W
  local sy = wh / usagi.GAME_H
  scale = math.min(sx, sy)

  if pixel_perfect then
    scale = math.max(1, math.floor(scale + 0.02))
  end

  -- Ensure we never scale below 1x to prevent shrinking
  if scale < 1 then scale = 1 end

  letterbox_x = math.floor((ww - usagi.GAME_W * scale) / 2)
  letterbox_y = math.floor((wh - usagi.GAME_H * scale) / 2)

  -- Failsafe: if letterbox is negative due to some OS quirk, force to 0
  if letterbox_x < 0 then letterbox_x = 0 end
  if letterbox_y < 0 then letterbox_y = 0 end
end

-- Coerces one config value to the type its key expects, matching the
-- engine's text-config parser. Empty values are ignored.
local function coerce_config(cfg, k, v)
  if v == "" then return end
  if k == "game_width" or k == "game_height" or k == "sprite_size" or k == "icon" then
    cfg[k] = tonumber(v)
  elseif k == "fixed_update" then
    -- v2.18: the engine accepts decimal seconds or a num/den fraction
    -- ("1/60") with the same validation (finite, > 0). Coerced so the
    -- shim's config table mirrors the engine's, but the shim cannot
    -- HONOR it: Love owns the loop and has no per-step contract, so
    -- under Love this key stays a documented no-op (P2.11 policy).
    local n, d = v:match("^(.-)%s*/%s*(.+)$")
    if n then
      local nn, dd = tonumber(n), tonumber(d)
      if nn and dd and dd ~= 0 and nn / dd > 0 then cfg[k] = nn / dd end
    else
      local nn = tonumber(v)
      if nn and nn > 0 then cfg[k] = nn end
    end
  elseif k == "pixel_perfect" or k == "pause_menu" or k == "initial_fullscreen" then
    cfg[k] = v == "true"
  else
    cfg[k] = v
  end
end

-- Reads usagi.conf key=value lines, overriding the passed-in cfg.
local function read_usagi_conf(cfg)
  if not love.filesystem.getInfo("usagi.conf") then return end
  for line in (love.filesystem.read("usagi.conf") .. "\n"):gmatch("(.-)\n") do
    local trimmed = line:gsub("^%s+", "")
    if trimmed ~= "" and trimmed:sub(1, 1) ~= "#" then
      local k, v = line:match("^%s*([%w_]+)%s*=%s*(.-)%s*$")
      if k then coerce_config(cfg, k, v) end
    end
  end
end

-- Reads `-- key = value` frontmatter from the top of main.lua, stopping at
-- the first non-comment line. Highest precedence, so applied last.
local function read_frontmatter(cfg)
  if not love.filesystem.getInfo("main.lua") then return end
  for line in (love.filesystem.read("main.lua") .. "\n"):gmatch("(.-)\n") do
    local rest = line:gsub("^%s+", ""):match("^%-%-(.*)$")
    if not rest then break end
    local k, v = rest:match("^%s*([%w_]+)%s*=%s*(.-)%s*$")
    if k then coerce_config(cfg, k, v) end
  end
end

-- Map a raw Love key/button name to the corresponding input action (or
-- nil if not bound). Used by the event handlers below.
local function match_key_to_action(key)
  for action = input.LEFT, input.START do
    local keys = ACTION_KEYS[action]
    if keys then
      for _, k in ipairs(keys) do
        if k == key then return action end
      end
    end
  end
  return nil
end

local function match_button_to_action(button)
  for action = input.LEFT, input.START do
    local buttons = pad_buttons_for(action)
    if buttons then
      for _, b in ipairs(buttons) do
        if b == button then return action end
      end
    end
  end
  return nil
end

function love.load()
  -- Precedence matches the engine: frontmatter > usagi.conf > _config().
  local cfg = {}
  if type(_G._config) == "function" then
    cfg = _G._config() or {}
  end
  read_usagi_conf(cfg)
  read_frontmatter(cfg)

  usagi.GAME_W = cfg.game_width or usagi.GAME_W
  usagi.GAME_H = cfg.game_height or usagi.GAME_H
  usagi.SPRITE_SIZE = cfg.sprite_size or usagi.SPRITE_SIZE
  pixel_perfect = cfg.pixel_perfect == true

  -- game_id namespaces the save dir under Love's identity system.
  -- Called early so any usagi.save / load in _init resolves correctly.
  if cfg.game_id then love.filesystem.setIdentity(cfg.game_id) end
  if cfg.name then love.window.setTitle(cfg.name) end

  -- Starting window size: the game resolution at the largest integer scale
  -- that fits the primary display within 0.66 of each axis (matching the
  -- engine).
  local dw, dh = love.window.getDesktopDimensions()
  local target_scale = math.max(1, math.min(
    math.floor(dw * 0.66 / usagi.GAME_W),
    math.floor(dh * 0.66 / usagi.GAME_H)))

  love.window.setMode(usagi.GAME_W * target_scale, usagi.GAME_H * target_scale, {
    resizable = true,
    vsync = true,
    fullscreen = cfg.initial_fullscreen == true,
    fullscreentype = "desktop",
  })

  love.graphics.setDefaultFilter("nearest", "nearest")
  -- Disable line/polygon edge anti-aliasing. Affects line(), polygon("line"),
  -- rectangle("line"), circle("line"). Filled primitives don't anti-alias.
  love.graphics.setLineStyle("rough")
  -- msaa=0 keeps the canvas from getting multi-sampled, which would soften
  -- pixel-perfect content during the upscale blit.
  canvas = love.graphics.newCanvas(usagi.GAME_W, usagi.GAME_H, { msaa = 0 })
  canvas:setFilter("nearest", "nearest")
  -- Love's default font was created before this love.load ran, so it still
  -- has the default linear filter; force nearest so the cached glyph atlas
  -- isn't filtered when the canvas is upscaled.
  love.graphics.getFont():setFilter("nearest", "nearest")

  recompute_scale()
  refresh_gamepads()
  load_palette()
  load_custom_font()

  -- Window icon from a sprites.png tile, mirroring Usagi's icon config.
  -- Loads sprites.png if not yet cached, slices out the requested cell,
  -- and hands it to Love. No-op on web (love.window.setIcon is desktop).
  if cfg.icon and love.filesystem.getInfo("sprites.png") then
    local sheet = love.image.newImageData("sprites.png")
    local sz = usagi.SPRITE_SIZE
    local cols = math.floor(sheet:getWidth() / sz)
    local col = (cfg.icon - 1) % cols
    local row = math.floor((cfg.icon - 1) / cols)
    local icon = love.image.newImageData(sz, sz)
    icon:paste(sheet, 0, 0, col * sz, row * sz, sz, sz)
    love.window.setIcon(icon)
  end

  if type(_G._init) == "function" then
    _G._init()
  end

  -- Chained event handlers. Captured AFTER user code ran so a game that
  -- also defines love.keypressed / love.gamepadpressed gets its version
  -- called through ours instead of clobbered.
  local user_keypressed      = love.keypressed
  local user_keyreleased     = love.keyreleased
  local user_gamepadpressed  = love.gamepadpressed
  local user_gamepadreleased = love.gamepadreleased
  local user_touchpressed    = love.touchpressed
  local user_touchmoved      = love.touchmoved
  local user_touchreleased   = love.touchreleased

  love.keypressed = function(key, scancode, isrepeat)
    if not isrepeat then
      frame_key_pressed[key] = true
      local a = match_key_to_action(key)
      if a then frame_action_pressed[a] = true end
    end
    if user_keypressed then user_keypressed(key, scancode, isrepeat) end
  end

  love.keyreleased = function(key, scancode)
    frame_key_released[key] = true
    local a = match_key_to_action(key)
    if a then frame_action_released[a] = true end
    if user_keyreleased then user_keyreleased(key, scancode) end
  end

  love.gamepadpressed = function(joystick, button)
    local a = match_button_to_action(button)
    if a then frame_action_pressed[a] = true end
    if user_gamepadpressed then user_gamepadpressed(joystick, button) end
  end

  love.gamepadreleased = function(joystick, button)
    local a = match_button_to_action(button)
    if a then frame_action_released[a] = true end
    if user_gamepadreleased then user_gamepadreleased(joystick, button) end
  end

  love.touchpressed = function(id, x, y, dx, dy, pressure)
    on_touch_pressed(id, x, y)
    if user_touchpressed then user_touchpressed(id, x, y, dx, dy, pressure) end
  end

  love.touchmoved = function(id, x, y, dx, dy, pressure)
    on_touch_moved(id, x, y)
    if user_touchmoved then user_touchmoved(id, x, y, dx, dy, pressure) end
  end

  love.touchreleased = function(id, x, y, dx, dy, pressure)
    on_touch_released(id)
    if user_touchreleased then user_touchreleased(id, x, y, dx, dy, pressure) end
  end
end

function love.resize(_w, _h)
  recompute_scale()
end

function love.update(dt)
  -- Cap dt so a stalled loop (window unfocused, machine slept) resumes with
  -- one normal step instead of a huge jump. Matches the engine.
  dt = math.min(dt, 0.1)
  usagi.elapsed = usagi.elapsed + dt
  effect_tick(dt)
  update_current_source()

  -- Hitstop freezes _update entirely; slow_mo scales dt. Both decay
  -- on real wall-clock dt above so the effect still expires while
  -- frozen.
  if efx.hitstop_left == 0 and type(_G._update) == "function" then
    local scaled_dt = efx.slow_mo_left > 0 and (dt * efx.slow_mo_scale) or dt
    _G._update(scaled_dt)
  end

  -- Poll state transitions. Catches analog stick deflections and any
  -- press the event handler missed (e.g. game clobbered love.keypressed).
  -- Also catches _update's own reads: the fallback in input.pressed
  -- fires during _update, this loop fires for _draw.
  for action = input.LEFT, input.START do
    local now = action_held(action)
    local was = last_action_state[action]
    if now and not was then
      frame_action_pressed[action] = true
    elseif not now and was then
      frame_action_released[action] = true
    end
    last_action_state[action] = now
  end
  -- Same trick for tracked keys and the three mouse buttons.
  for key in pairs(tracked_keys) do
    local love_key = KEY_TO_LOVE[key]
    last_key_state[key] = love_key and love.keyboard.isDown(love_key) or false
  end
  last_mouse_state[1] = love.mouse.isDown(1)
  last_mouse_state[2] = love.mouse.isDown(2)
  last_mouse_state[3] = love.mouse.isDown(3)
end

function love.draw()
  love.graphics.setCanvas(canvas)
  love.graphics.clear(0, 0, 0, 1)

  -- DrawScope entry mirror: an active sprite-shader scope (P3.3) re-binds
  -- for this frame's game draws (set from _init or a previous frame).
  if sprite_shader_scope then
    love.graphics.setShader(sprite_shader_scope)
  end

  if type(_G._draw) == "function" then
    _G._draw(math.min(love.timer.getDelta(), 0.1))
  end

  -- DrawScope drop mirror: the engine resets the sprite shader binding so
  -- its overlay draws (flash, transition, fps) run under the default
  -- program; the shim does the same before its own overlays below.
  love.graphics.setShader()

  -- Flash overlay: drawn on the canvas after _draw so it scales
  -- nearest-neighbor with the rest of the frame. Alpha decays linearly
  -- from 1.0 to 0 over the flash duration.
  if efx.flash_left > 0 and efx.flash_total > 0 then
    local alpha = efx.flash_left / efx.flash_total
    set_color(efx.flash_color, alpha)
    love.graphics.rectangle("fill", 0, 0, usagi.GAME_W, usagi.GAME_H)
  end

  -- Scene transition overlay: same slot as the engine's (after flash),
  -- rendered as a fade for every kind (documented shim limitation).
  local tr_alpha = transition_alpha()
  if tr_alpha and tr_alpha > 0 then
    love.graphics.setColor(1, 1, 1, tr_alpha)
    love.graphics.rectangle("fill", 0, 0, usagi.GAME_W, usagi.GAME_H)
    love.graphics.setColor(1, 1, 1, 1)
  end

  -- Snapshot the just-rendered frame for next frame's gfx.get_px. Only
  -- pay the GPU->CPU download cost if the game has actually called
  -- gfx.get_px at least once.
  if snapshot_requested then
    screen_snapshot = canvas:newImageData()
  end

  love.graphics.setCanvas()

  if active_shader then
    love.graphics.setShader(active_shader)
  end

  -- Screen shake nudges the canvas blit position. Multiply by scale so
  -- a 4-pixel intensity reads as 4 game pixels regardless of window
  -- size, then snap to a whole screen pixel to avoid sub-pixel blur on
  -- the upscaled blit.
  local shx, shy = effect_shake_offset()
  local screen_shx = snap(shx * scale)
  local screen_shy = snap(shy * scale)

  -- Mirrors Usagi: letterbox bars stay black (the window's default
  -- backbuffer color), but when shake is active we fill the unshaken
  -- game viewport with the last gfx.clear color first. The shifted
  -- canvas blit covers most of that fill, so the only visible part is
  -- the strip exposed at the offset edge, which reads as the game's bg
  -- instead of letterbox black. When no shake is active the canvas
  -- blit covers the full viewport and the fill is unneeded.
  if screen_shx ~= 0 or screen_shy ~= 0 then
    love.graphics.setColor(
      last_clear_color[1], last_clear_color[2], last_clear_color[3], 1.0)
    love.graphics.rectangle("fill",
      letterbox_x, letterbox_y,
      usagi.GAME_W * scale, usagi.GAME_H * scale)
  end

  love.graphics.setColor(1, 1, 1, 1)
  -- Draw canvas at integer coordinates and integer scale
  canvas:setFilter("nearest", "nearest")
  love.graphics.draw(canvas,
    letterbox_x + screen_shx, letterbox_y + screen_shy,
    0, scale, scale)

  if active_shader then
      love.graphics.setShader()
  end

  -- Per-frame scroll resets at the tail of draw so _update and _draw
  -- in the same frame see the same value, then the next frame's
  -- love.wheelmoved events accumulate from zero.
  scroll_delta = 0.0
  mouse_pressed_this_frame = {}
  mouse_released_this_frame = {}
  frame_key_pressed = {}
  frame_key_released = {}
  frame_action_pressed = {}
  frame_action_released = {}
  -- Snapshot the held set for next frame's touch edge detection. Matches
  -- the engine's per-frame mask diff.
  touch_prev_held = {}
  for i, v in pairs(touch_index_held) do
    if v then touch_prev_held[i] = true end
  end
end