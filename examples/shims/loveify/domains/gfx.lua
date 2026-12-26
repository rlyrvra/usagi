-- === gfx ===

-- gfx module ----------------------------------------------------------------

gfx = {}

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
last_clear_color = { 0, 0, 0 }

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
shader_registry = {}
active_shader = nil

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
  -- Just pass the value directly! LÖVE handles tables for vec2/vec3 automatically.
  pcall(active_shader.send, active_shader, name, value)
end

-- --- gfx sprites ---

-- Sprites -------------------------------------------------------------------
-- sprites.png lives next to main.lua in a Usagi project. The shim loads it
-- lazily on the first sprite call so projects without sprites don't error
-- at boot. `gfx.spr(index, x, y)` uses 1-based grid indexing left-to-right,
-- top-to-bottom over cells of `usagi.SPRITE_SIZE`.

-- sprite_image  -- registry slot (assigned later)
-- sprite_image_data  -- CPU mirror for gfx.get_spr_px readback  -- registry slot (assigned later)
sprite_image_loaded = false
sprite_quad_cache = {}
-- sprite_cols  -- registry slot (assigned later)

function load_sprites()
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

function quad_for_index(index)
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

function swapped_sheet(swaps)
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
img_cache = {}

function resolve_img_path(name)
  local rel = name
  if not rel:lower():match("%.png$") then
    rel = rel .. ".png"
  end
  if rel:sub(1, 8) ~= "sprites/" then
    rel = "sprites/" .. rel
  end
  return rel
end

function load_img(name)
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

img_data_cache = {}

function load_img_data(name)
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

function swapped_img(name, swaps)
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

local ok_ffi_shim, ffi = pcall(require, "ffi")
if not ok_ffi_shim then ffi = nil end
local ffi_available = ffi ~= nil

if ffi_available then
  local buf_meta = {}
  buf_meta.__index = buf_meta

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
  buf_meta.__index = buf_meta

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
chain_note_shown = false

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
target_registry = {}
target_stack = {}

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
  -- LOVE 11.x newCanvas accepts only width/height/layers/mipmaps/format/
  -- type/dpiscale/msaa/readable — a 'filter' key raises "Invalid canvas
  -- setting name" (the same class of bug core.lua carried for
  -- 'depthstencil'). Create plain, then setFilter on the Canvas.
  local ok, canvas = pcall(love.graphics.newCanvas, w, h, { msaa = 0 })
  if not ok then
    error("gfx.target_new: canvas creation failed: " .. tostring(canvas), 2)
  end
  pcall(canvas.setFilter, canvas, linear and "linear" or "nearest")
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

-- gfx.target_exists(name): true when the target is in the registry. The
-- engine defers creation to the next frame (so the first begin must gate
-- on this); the shim creates eagerly, so exists answers true right away.
function gfx.target_exists(name)
  return target_registry[name] ~= nil
end

function gfx.target_px(name, x, y)
  local canvas = target_registry[name]
  if not canvas then return nil, nil, nil, nil end
  local w, h = canvas:getWidth(), canvas:getHeight()
  local xi, yi = snap(x), snap(y)
  if xi < 0 or yi < 0 or xi >= w or yi >= h then return nil, nil, nil, nil end
  -- LOVE 11.x Canvas:newImageData is (slice, mipmap, x, y, w, h) with the
  -- slice and mipmap 1-BASED (the 3_3_1 fix: 0-1 became slice -1 and the
  -- rect check read "Invalid rectangle dimensions"; the plain rect form is
  -- the 4th-arg onward variant of the same call).
  local data = canvas:newImageData(1, 1, xi, yi, 1, 1)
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
sprite_shader_registry = {}
sprite_shader_scope = nil

-- Translate the engine's sprite-shader dialect (raylib GLSL: #version 330,
-- fragTexCoord/fragColor ins, texture(texture0, ...), finalColor out) into
-- LOVE's effect() fragment form. Heuristic line surgery on the documented
-- dialect shape; anything else passes through and reports its compile
-- error through the existing pcall path.
local function love_fragment(code)
  local out_lines = {}
  for line in code:gsub("\r\n", "\n"):gmatch("([^\n]*)\n?") do
    local t = line:match("^%s*(.-)%s*$") or ""
    if t:find("#version") == 1
      or t:find("in vec2 fragTexCoord;") == 1
      or t:find("in vec4 fragColor;") == 1
      or t:find("uniform sampler2D texture0;") == 1
      or t:find("out vec4 finalColor;") == 1 then
      -- dropped (LOVE supplies these as effect() parameters)
    elseif t:find("void main%(%)") == 1 or t:find("void main%(%) {") == 1 then
      out_lines[#out_lines + 1] =
        "vec4 effect(vec4 fragColor, Image texture, vec2 fragTexCoord, vec2 screen_coords) {"
    else
      out_lines[#out_lines + 1] = line
    end
  end
  local body = table.concat(out_lines, "\n")
  -- raylib's sampler call and output variable map onto LOVE's Texel +
  -- return (the semicolon is kept — GLSL wants it before the closing
  -- brace, and its loss reads as "unexpected RIGHT_BRACE").
  body = body:gsub("finalColor%s*=%s*(.-);%s*\n", "return %1;\n")
  body = body:gsub("finalColor%s*=%s*(.-);%s*$", "return %1;")
  body = body:gsub("texture%s*%(%s*texture0%s*,", "Texel(texture,")
  return body
end

function load_sprite_shader(name)
  local cached = sprite_shader_registry[name]
  if cached ~= nil then return cached or nil end
  local path = "shaders/" .. name .. ".fs"
  local ok, code = pcall(love.filesystem.read, path)
  if ok and code then
    local ok2, shader = pcall(love.graphics.newShader, love_fragment(code))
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

-- --- gpu / compute (compute + SSBO are no-ops on Love; the shader
-- particle pool and the buffer-form GPU batch draws are real) ---

-- The compute + SSBO family has no Love equivalent: Love 11.5 never
-- exposes compute shaders or SSBOs. Ported code keeps RUNNING through
-- placeholder tokens - compute_load / ssbo_create return lightweight
-- tables the other calls accept and ignore - and gfx.gpu_caps().compute
-- stays false, which is the documented probe-and-fallback signal (the
-- same contract engine code uses on the GL-3.3 stub targets).
-- The SHADER PARTICLE POOL is real: LÖVE 11.5's shader language carries
-- the engine's closed-form vertex-shader design (domains/gpupart.lua),
-- so gpu_caps().particles reports true. The GPU BATCH DRAWS accept the
-- gfx.buffer staging form (the FFI float array the shim owns) and draw
-- it CPU-side; the SSBO form stays engine-only (domains/gpudraw.lua).
gpu_note_shown = false
function gpu_note(fn_name)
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
    -- The shader particle pool runs on LÖVE's GL context (glsl3 vertex
    -- shaders, desktop GL 3.3+); gpu_part_init raises the catchable
    -- compile error when a context refuses it.
    particles = true,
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

-- The gpu_part family moved to domains/gpupart.lua (shim v3.1.0): the
-- shader particle pool is REAL over LÖVE's glsl3 vertex shaders, and
-- gpupart owns every gpu_part_* definition (gfx no longer shadows the
-- pool with no-ops so the packer's per-function ownership stays 1:1).
-- The attractor family still raises the engine's no-compute error there.

-- --- gfx pixel readback ---

-- Pixel readback -----------------------------------------------------------
-- gfx.get_px returns r, g, b, palette_index for the screen pixel at
-- (x, y). The screen is snapshotted from the canvas at the end of each
-- love.draw, so the first call returns nil (no snapshot yet); subsequent
-- frames see the previous frame's pixels. RGB is reported as 0..255
-- ints to match Usagi. palette_index is the 1-based slot if the color
-- matches the active palette exactly, or nil otherwise.

-- screen_snapshot  -- registry slot (assigned later)
snapshot_requested = false

function palette_slot_for(r8, g8, b8)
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

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "gfx",
  install = function(S)
    S.gfx = gfx
    S.__domains.gfx = gfx
  end,
}
