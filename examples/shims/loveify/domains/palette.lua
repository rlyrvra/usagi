-- === palette ===

-- palette module (P2.13) ----------------------------------------------------
-- Whole-palette theme swaps: gfx.palette_define / palette_use /
-- palette_reset / palette_active / palette_names / palette_colors. Port of
-- src/core/api/gfx/palette/mod.rs (the registry + swap semantics) on top of
-- the core's live PALETTE state.
--
-- Engine contract carried over:
-- - Colors are a dense 1..n array of 0xRRGGBB integers or "#rgb"/"#rrggbb"
--   strings; gaps and nils are rejected so a typo can't shift every slot
--   after it. Re-defining a name replaces its palette 1:1.
-- - palette_use swaps 1:1 BY SLOT: every palette-resolved color shows the
--   new RGBs immediately, and the sprite sheet + named images re-bake so
--   art follows the theme. A shorter palette leaves its past-end slots at
--   their old RGBs. Refused inside _draw (catchable).
-- - The recolor cache clears, so *_swapped draws rebuild against the new
--   palette.
--
-- shim approx: re-bake runs through ImageData:mapPixel + Image:replacePixels
-- (one CPU pass per cached texture); the engine re-bakes on the GPU-side
-- bake path. Slot resolution is the exact same reverse-map contract.

-- The named-palette registry: name -> array of {r, g, b} 0..1 triples,
-- 1-based slots (slot N of the engine's dense array).
named_palettes = {}

-- The theme currently showing, or nil for the boot palette.
active_theme = nil

-- The boot palette snapshot (taken at the first swap; love.load's
-- load_palette has run by then, so it is the palette the art authored
-- against). boot_palette = nil until the first swap.
boot_palette = nil

-- Parse one color: 0xRRGGBB integer or "#rgb"/"#rrggbb" string, opaque.
-- Mirrors palette/mod.rs parse_color.
local function parse_color(value)
  local t = type(value)
  if t == "number" then
    -- Non-integers and out-of-range values are rejected like the engine's
    -- 0..=0xFFFFFF integer gate.
    if value ~= value or value == math.huge or value == -math.huge
        or value ~= math.floor(value) or value < 0 or value > 0xFFFFFF then
      return nil, ("palette color %s out of range: use 0xRRGGBB (0..=0xFFFFFF)")
        :format(tostring(value))
    end
    local n = math.floor(value)
    local b = n % 256
    local g = math.floor(n / 256) % 256
    local r = math.floor(n / 65536)
    return { r / 255, g / 255, b / 255 }
  elseif t == "string" then
    local hex = value:lower():match("^%s*#?(%x+)%s*$")
    if not hex then
      return nil, ("palette color \"%s\" is not valid hex"):format(value)
    end
    -- single hex digit -> 0..1 (duplicated nibble: 0xf -> 0xff)
    local function expand(c)
      local v = tonumber(c, 16)
      if not v then
        return nil, ("palette color \"%s\" is not valid hex"):format(value)
      end
      return (v * 16 + v) / 255
    end
    if #hex == 3 then
      local r, err = expand(hex:sub(1, 1))
      if not r then return nil, err end
      local g, err2 = expand(hex:sub(2, 2))
      if not g then return nil, err2 end
      local b, err3 = expand(hex:sub(3, 3))
      if not b then return nil, err3 end
      return { r, g, b }
    elseif #hex == 6 then
      local r = tonumber(hex:sub(1, 2), 16)
      local g = tonumber(hex:sub(3, 4), 16)
      local b = tonumber(hex:sub(5, 6), 16)
      if not (r and g and b) then
        return nil, ("palette color \"%s\" is not valid hex"):format(value)
      end
      return { r / 255, g / 255, b / 255 }
    end
    return nil, ("palette color \"%s\" must be #rgb or #rrggbb, not %d hex digits")
      :format(value, #hex)
  end
  return nil, "palette colors must be 0xRRGGBB integers or \"#rrggbb\" strings"
end

-- Dense 1..n color array -> slot colors. Slot 1 is colors[1] (the 1:1
-- index contract); nils and gaps are rejected so a typo can't silently
-- shift every slot after it. Mirrors palette/mod.rs parse_colors.
local function parse_colors(colors)
  local out = {}
  for key, value in pairs(colors) do
    if type(key) ~= "number" or key ~= math.floor(key) or key <= 0 then
      error(("palette colors must be a dense 1..n array (bad key %s)")
        :format(tostring(key)), 2)
    end
    if key ~= #out + 1 then
      error(("palette colors must be a dense 1..n array (expected index %d, got %d)")
        :format(#out + 1, key), 2)
    end
    local c, err = parse_color(value)
    if not c then error(err, 2) end
    out[#out + 1] = c
  end
  if #out == 0 then
    error("palette needs at least one color", 2)
  end
  return out
end

-- gfx.palette_define(name, colors): register (or replace) a named palette.
function gfx.palette_define(name, colors)
  if type(name) ~= "string" or name == "" then
    error("palette_define: name must be a non-empty string", 2)
  end
  if type(colors) ~= "table" then
    error("palette_define: colors must be a table (a dense 1..n array)", 2)
  end
  named_palettes[name] = parse_colors(colors)
end

-- The reverse map for the CURRENT palette (RGB string -> slot), used to
-- resolve art pixels before re-baking. Core owns palette_reverse but it is
-- rebuilt AFTER a swap; the re-bake needs the OLD palette's map, so build
-- a local snapshot here.
local function snapshot_reverse()
  local rev = {}
  for slot = 1, palette_len do
    local p = PALETTE[slot]
    if p then
      local key = math.floor(p[1] * 255 + 0.5) .. "," ..
                  math.floor(p[2] * 255 + 0.5) .. "," ..
                  math.floor(p[3] * 255 + 0.5)
      if not rev[key] then rev[key] = slot end
    end
  end
  return rev
end

-- Re-bake one cached texture through the old-palette reverse map into the
-- new slot colors. Alpha-0 and off-palette pixels pass through; otherwise
-- resolve RGB -> slot, emit the new slot's RGB with alpha preserved (the
-- swap.rs single-hop rule). Mutates `data` in place.
local function rebake_data(data, rev, new_slots)
  data:mapPixel(function(x, y, r, g, b, a)
    if a == 0 then return r, g, b, a end
    local key = math.floor(r * 255 + 0.5) .. "," ..
                math.floor(g * 255 + 0.5) .. "," ..
                math.floor(b * 255 + 0.5)
    local slot = rev[key]
    if slot then
      local p = new_slots[slot]
      if p then
        return p[1], p[2], p[3], a
      end
    end
    return r, g, b, a
  end)
end

-- Re-bake the sprite sheet + every cached named image against the new
-- slots. Best-effort per texture: a texture whose GPU re-upload fails
-- (readable=false canvases cannot happen here) still lands on the CPU
-- mirror, which get_px readback reads.
local function rebake_all(rev, new_slots)
  -- The sprite sheet (registry state from domains/gfx.lua).
  if sprite_image_data then
    pcall(rebake_data, sprite_image_data, rev, new_slots)
    if sprite_image then
      pcall(function() sprite_image:replacePixels(sprite_image_data) end)
    end
  end
  -- Named images.
  if img_cache and img_data_cache then
    for name, img in pairs(img_cache) do
      local data = img_data_cache[name]
      if img and data then
        pcall(rebake_data, data, rev, new_slots)
        pcall(function() img:replacePixels(data) end)
      end
    end
  end
end

-- gfx.palette_use(name): swap the whole active palette to a named one.
function gfx.palette_use(name)
  if type(name) ~= "string" then
    error("palette_use: name must be a string", 2)
  end
  local new_slots = named_palettes[name]
  if not new_slots then
    error(("palette_use: no palette named \"%s\" (define it first)")
      :format(name), 2)
  end
  if draw_scope_active then
    error("palette_use is refused inside _draw (call it from _init or _update)", 2)
  end
  -- Snapshot the boot palette once, at the first swap.
  if not boot_palette then
    boot_palette = {}
    for slot = 1, palette_len do
      local p = PALETTE[slot]
      if p then boot_palette[slot] = { p[1], p[2], p[3] } end
    end
  end
  -- The re-bake resolves art pixels through the OLD palette's reverse map.
  local rev = snapshot_reverse()
  -- 1:1 swap by slot: slot numbers keep their meaning; a shorter palette
  -- leaves its past-end slots at their old RGBs.
  for slot = 1, #new_slots do
    local p = new_slots[slot]
    PALETTE[slot] = { p[1], p[2], p[3] }
  end
  if #new_slots > palette_len then palette_len = #new_slots end
  -- Re-bake art + rebuild the reverse index + clear the recolor cache so
  -- *_swapped draws rebuild against the new palette.
  rebake_all(rev, new_slots)
  rebuild_palette_reverse()
  if swap_cache then
    for k in pairs(swap_cache) do swap_cache[k] = nil end
  end
  if swap_order then
    for i = #swap_order, 1, -1 do swap_order[i] = nil end
  end
  active_theme = name
end

-- gfx.palette_reset(): back to the boot palette (Pico-8 or palette.png).
function gfx.palette_reset()
  if draw_scope_active then
    error("palette_reset is refused inside _draw (call it from _init or _update)", 2)
  end
  if not active_theme then return end
  if boot_palette then
    local rev = snapshot_reverse()
    local boot_slots = boot_palette
    for slot = 1, palette_len do
      local p = boot_slots[slot]
      if p then PALETTE[slot] = { p[1], p[2], p[3] } end
    end
    rebake_all(rev, boot_slots)
  end
  rebuild_palette_reverse()
  if swap_cache then
    for k in pairs(swap_cache) do swap_cache[k] = nil end
  end
  if swap_order then
    for i = #swap_order, 1, -1 do swap_order[i] = nil end
  end
  active_theme = nil
end

-- gfx.palette_active(): the active palette's name, or nil at boot.
function gfx.palette_active()
  return active_theme
end

-- gfx.palette_names(): every registered name, sorted.
function gfx.palette_names()
  local names = {}
  for name in pairs(named_palettes) do
    names[#names + 1] = name
  end
  table.sort(names)
  return names
end

-- gfx.palette_colors(name?): read a palette back as #rrggbb strings, one
-- per slot (slot 1 first). nil reads the ACTIVE palette (or the boot
-- palette when no theme is showing).
function gfx.palette_colors(name)
  local slots
  if name ~= nil then
    slots = named_palettes[name]
    if not slots then
      return nil
    end
  elseif active_theme then
    slots = {}
    for slot = 1, palette_len do
      local p = PALETTE[slot]
      if p then slots[slot] = { p[1], p[2], p[3] } end
    end
  else
    slots = {}
    for slot = 1, palette_len do
      local p = PALETTE[slot]
      if p then slots[slot] = { p[1], p[2], p[3] } end
    end
  end
  local out = {}
  for slot = 1, #slots do
    local p = slots[slot]
    if p then
      local r = math.floor(p[1] * 255 + 0.5)
      local g = math.floor(p[2] * 255 + 0.5)
      local b = math.floor(p[3] * 255 + 0.5)
      out[slot] = ("#%02x%02x%02x"):format(r, g, b)
    end
  end
  return out
end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "palette",
  install = function(S)
    S.gfx = gfx
    S.__domains.palette = S.gfx
  end,
}
