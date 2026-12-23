-- examples/sprites/palette_themes/main.lua
-- name = Palette Themes
-- icon = 1
--
-- Whole-palette theme swaps (docs/0003 P2.13). One sprite sheet, one draw
-- script, four palettes: LEFT / RIGHT cycle them and every palette-resolved
-- color flips 1:1 by slot - shapes, text, tints, AND the sprite sheet art
-- itself (the engine re-bakes the textures on the switch). UP / DOWN swap
-- the bunny through a classic slot remap on top of the active theme, so you
-- can see swaps compose with themes instead of fighting them.
--
-- The themes here are 16-color replacements of the boot palette (same
-- slots, new RGBs) - that is the 1:1 contract. Nothing renames: slot 9 is
-- "slot 9" in every theme.

local THEMES = { "day", "sunset", "night", "matrix" }

-- pico-8 slot values are already the "day" theme; define it explicitly so
-- the cycle has a name to come back to.
local P16 = {
  day    = { 0x000000, 0x1d2b53, 0x7e2553, 0x008751, 0xab5236, 0x5f574f, 0xc2c3c7, 0xfff1e8,
             0xff004d, 0xffa300, 0xffec27, 0x00e436, 0x29adff, 0x83769c, 0xff77a8, 0xffcca5 },
  -- Sunset: cool slots warm up, bright slots dim toward amber.
  sunset = { 0x140c1c, 0x25244e, 0x5b3443, 0x27543a, 0x8b4a2e, 0x6e6259, 0xd8b8a0, 0xffe0c0,
             0xe04a2f, 0xff9430, 0xffd23e, 0x7fa32f, 0x3e6fa8, 0x6f5f8a, 0xd46a8a, 0xe8a27a },
  -- Night: the world cools and darkens; slot 9 goes toxic green instead of red.
  night  = { 0x0d0d1a, 0x1a1a3e, 0x2d2b55, 0x00604e, 0x4a3b2a, 0x3a3a4a, 0x8a8a99, 0xd8d8e8,
             0x00e436, 0xb8641e, 0xc9b800, 0x00a05a, 0x1e7ab8, 0x6f5f8a, 0xc95c9e, 0xd8a08a },
  -- Matrix: two greens and a terminal amber, everything else shades of dark.
  matrix = { 0x000000, 0x04140a, 0x0a2412, 0x123a1e, 0x1d5a2e, 0x2e6e3e, 0x58a058, 0x8fd08f,
             0xffb000, 0xa8e06a, 0x62d162, 0x3ea34a, 0x1f7a34, 0x14522a, 0x0c361c, 0x081f10 },
}

local theme_idx = 1
local swap_up = false
local blink = 0

-- Smoke self-run (USAGI_PALETTE_SMOKE=1): probes the full switch contract
-- through the screen and sprite pixel readers, exits nonzero on failure.
-- Frames: draw day -> verify slot-9 pixel + bunny art -> use(night) ->
-- verify both flipped -> reset -> verify back. The re-bake is GL work, so
-- this is the window-run companion to the headless registry tests.
local smoke
local function log(text)
  print(text)
end
local function spr_checksum()
  local sum = 0
  for y = 0, 15 do
    for x = 0, 15 do
      local r, g, b = gfx.get_spr_px(1, x, y)
      sum = sum + (r or 0) + (g or 0) + (b or 0)
    end
  end
  return sum
end

local function load_theme(idx)
  theme_idx = ((idx - 1) % #THEMES) + 1
  local name = THEMES[theme_idx]
  gfx.palette_define(name, P16[name])
  gfx.palette_use(name)
end

function _init()
  -- Registration order is the cycle order; re-defining is a no-op on theme 1.
  for _, name in ipairs(THEMES) do
    gfx.palette_define(name, P16[name])
  end
  gfx.palette_use(THEMES[theme_idx])
  smoke = {
    on = (os.getenv("USAGI_PALETTE_SMOKE") ~= nil),
    frame = 0,
    phase = "verify_base",
    base_sum = nil,
  }
end

function _update(dt)
  blink = blink + dt
  if input.pressed(input.LEFT) then
    load_theme(theme_idx - 1)
  elseif input.pressed(input.RIGHT) then
    load_theme(theme_idx + 1)
  end
  -- BTN1 swaps the bunny's slots on top of whatever theme is active.
  if input.pressed(input.BTN1) then
    swap_up = not swap_up
  end

  if smoke.on then
    smoke.frame = smoke.frame + 1
    if smoke.phase == "verify_base" and smoke.frame >= 2 then
      local r, g, b, slot = gfx.get_px(220, 50)
      if not (r == 255 and g == 0 and b == 77 and slot == gfx.COLOR_RED) then
        error("USAGI_PALETTE_SMOKE: day slot-9 pixel expected #ff004d, got " .. r .. "," .. g .. "," .. b)
      end
      smoke.base_sum = spr_checksum()
      gfx.palette_use("night")
      smoke.phase = "verify_night"
      log("PASS: day pixel is slot-9 red, art checksum captured")
    elseif smoke.phase == "verify_night" and smoke.frame >= 4 then
      local r, g, b, slot = gfx.get_px(220, 50)
      if not (r == 0 and g == 228 and b == 54 and slot == gfx.COLOR_RED) then
        error("USAGI_PALETTE_SMOKE: night slot-9 pixel expected #00e436, got " .. r .. "," .. g .. "," .. b)
      end
      if spr_checksum() == smoke.base_sum then
        error("USAGI_PALETTE_SMOKE: the sheet re-bake left the art untouched")
      end
      gfx.palette_reset()
      smoke.phase = "verify_reset"
      log("PASS: night pixel + re-baked art checksum differ")
    elseif smoke.phase == "verify_reset" and smoke.frame >= 6 then
      local r, g, b = gfx.get_px(220, 50)
      if not (r == 255 and g == 0 and b == 77) then
        error("USAGI_PALETTE_SMOKE: reset did not restore #ff004d, got " .. r .. "," .. g .. "," .. b)
      end
      log("PASS: reset restored the boot palette")
      log("SMOKE PASS")
      smoke.phase = "done"
    end
  end
end

function _draw()
  -- Every color here is a palette SLOT - the whole scene re-themes with the
  -- palette, no per-theme draw branches anywhere.
  gfx.clear(1)

  -- Sky band + ground: pure slot draws.
  gfx.rect_fill(0, 0, 240, 96, 13)
  gfx.rect_fill(0, 96, 240, 84, 4)
  gfx.rect_fill(0, 96, 240, 6, 12)

  -- Hills: off-palette-art shapes that ride the palette directly.
  local cx, cy = 60, 96
  for i = 0, 2 do
    gfx.tri_fill(cx - 34 + i * 78, cy, cx + i * 78, cy - 40 - (i % 2) * 10, cx + 34 + i * 78, cy, 3)
  end

  -- The sheet art follows the theme via the re-bake (plain spr draws).
  gfx.spr(1, 40, 120)   -- bunny: the re-bake recolors its palette pixels
  gfx.spr(2, 70, 118)   -- ship
  gfx.spr(3, 100, 122)  -- bullet
  gfx.spr(4, 130, 122)

  -- Swaps compose WITH the theme: the swap maps slots, the theme colors them.
  local swaps = swap_up and { [16] = 11, [9] = 11 } or { [16] = 12, [9] = 12 }
  gfx.spr_swapped(1, 40, 146, swaps)
  gfx.text("swaps compose with themes", 62, 150, 7)

  -- Smoke probe surface: a slot-9 rect + the bunny at fixed spots, read back
  -- by the USAGI_PALETTE_SMOKE run above.
  gfx.rect_fill(210, 40, 20, 20, 9)
  gfx.spr(1, 20, 20)

  -- HUD: the theme name + the active palette's first eight slots as swatches,
  -- read back through palette_colors() (the editor picker's row).
  gfx.rect_fill(0, 0, 240, 14, 1)
  gfx.text("theme: " .. tostring(gfx.palette_active()), 6, 5, 7)
  local colors = gfx.palette_colors()
  for i = 1, 8 do
    gfx.rect_fill(170 + (i - 1) * 8, 4, 6, 6, i)
  end
  assert(#colors >= 8, "palette_colors readback")

  -- The in-draw rule, on screen where a porting dev will see it:
  if blink % 1.2 < 0.6 then
    gfx.text("palette_use is _update-only", 6, 170, 6)
  end
end
