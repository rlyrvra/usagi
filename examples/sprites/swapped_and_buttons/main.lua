-- examples/swapped_and_buttons/main.lua (v0.4 — layout fixed, img family added)
-- Vertical bands (GAME_H = 180):
--   Title ..........  4..16
--   Grid (2 rows) .. 22..98
--   Readout ....... 102..131
--   Focused ....... 20..103
--   API tour ...... 22..148     ← new
--   Controls ...... 152..176
--
-- Views (BTN4 cycles):
--   1 = grid      — 6 themes at a glance
--   2 = focused   — original vs swapped, both sprite indices
--   3 = api tour  — 4 rows × 2 columns: spr_* vs img_*

local themes = {
  { name = "Default", swaps = {} },
  { name = "Fire",    swaps = { [16] = 10, [9] = 11 } },
  { name = "Ice",     swaps = { [16] = 8,  [9] = 13 } },
  { name = "Poison",  swaps = { [16] = 12, [9] = 11 } },
  { name = "Gold",    swaps = { [16] = 11, [9] = 10 } },
  { name = "Shadow",  swaps = { [16] = 6,  [9] = 9  } },
}

local theme_idx    = 1
local view_idx     = 1  -- 1=grid, 2=focused, 3=api tour
local animating    = false
local anim_timer   = 0
local ANIM_PERIOD  = 0.9
local toggle_red   = true
local toggle_peach = true

local function filtered_swaps(base)
  local out = {}
  for k, v in pairs(base) do
    if (k == 9 and toggle_red) or (k == 16 and toggle_peach)
       or (k ~= 9 and k ~= 16) then
      out[k] = v
    end
  end
  return out
end

local function sorted_pairs(t)
  local keys = {}
  for k in pairs(t) do keys[#keys + 1] = k end
  table.sort(keys)
  local i = 0
  return function()
    i = i + 1
    if keys[i] ~= nil then return keys[i], t[keys[i]] end
  end
end

function _init() end

function _update(dt)
  if input.pressed(input.BTN1) or input.pressed(input.RIGHT) then
    theme_idx = theme_idx % #themes + 1
  end
  if input.pressed(input.BTN2) or input.pressed(input.LEFT) then
    theme_idx = (theme_idx - 2) % #themes + 1
  end
  if input.pressed(input.BTN3) then
    animating = not animating
    anim_timer = 0
  end
  if input.pressed(input.BTN4) then
    view_idx = view_idx % 3 + 1
  end
  if input.pressed(input.BTN5) then toggle_red   = not toggle_red   end
  if input.pressed(input.BTN6) then toggle_peach = not toggle_peach end

  if animating then
    anim_timer = anim_timer + dt
    if anim_timer >= ANIM_PERIOD then
      anim_timer = anim_timer - ANIM_PERIOD
      theme_idx  = theme_idx % #themes + 1
    end
  end

  if input.pressed(input.KEY_ESCAPE) then usagi.quit() end
end

local function draw_theme(x, y, theme, highlighted)
  local name_col = highlighted and gfx.COLOR_YELLOW or gfx.COLOR_LIGHT_GRAY
  gfx.text(theme.name, x, y, name_col)
  local swaps = filtered_swaps(theme.swaps)
  gfx.spr_swapped(1, x,      y + 14, swaps)
  gfx.spr_swapped(2, x + 18, y + 14, swaps)
  if highlighted then
    gfx.rect_ex(x - 2, y - 2, 36, 34, 1, gfx.COLOR_YELLOW)
  end
end

local function draw_swap_readout(x, y, swaps)
  gfx.text("Swaps:", x, y, gfx.COLOR_LIGHT_GRAY)
  y = y + 12
  local has_any = false
  for _ in pairs(swaps) do has_any = true; break end
  if not has_any then
    gfx.text("(none)", x, y, gfx.COLOR_DARK_GRAY)
    return
  end
  local cx = x
  for src, dst in sorted_pairs(swaps) do
    gfx.rect_fill(cx, y, 10, 10, src)
    gfx.rect     (cx, y, 10, 10, gfx.COLOR_WHITE)
    gfx.text("->", cx + 12, y + 1, gfx.COLOR_WHITE)
    gfx.rect_fill(cx + 28, y, 10, 10, dst)
    gfx.rect     (cx + 28, y, 10, 10, gfx.COLOR_WHITE)
    local s, d = tostring(src), tostring(dst)
    gfx.text(s, cx      + math.floor((10 - usagi.measure_text(s)) / 2),
             y + 11, gfx.COLOR_DARK_GRAY)
    gfx.text(d, cx + 28 + math.floor((10 - usagi.measure_text(d)) / 2),
             y + 11, gfx.COLOR_DARK_GRAY)
    cx = cx + 52
  end
end

-- NEW: API tour — 4 rows × 2 columns (sprite sheet | named image)
-- Each row pairs the sheet variant with the image variant so you can
-- see they produce identical pixels for the same swaps table. Ex
-- variants flip vertically (ears down) so they're visibly distinct.
local function draw_api_tour(swaps)
  local has_img   = gfx.has_img("character")
  local col_ss_x  = 24
  local col_img_x = 120
  local row_h     = 28
  local y         = 22

  -- Column headers
  gfx.text("sprite sheet", col_ss_x,  y, gfx.COLOR_LIGHT_GRAY)
  gfx.text("named image",  col_img_x, y, gfx.COLOR_LIGHT_GRAY)

  -- Theme badge, right-aligned on the header row
  local lbl = themes[theme_idx].name
  gfx.text(lbl, usagi.GAME_W - usagi.measure_text(lbl) - 4, y,
           gfx.COLOR_YELLOW)

  y = y + 14

  -- Row 1 — plain swap
  gfx.text("spr_swapped", col_ss_x, y, gfx.COLOR_WHITE)
  gfx.spr_swapped(1, col_ss_x, y + 12, swaps)

  gfx.text("img_swapped", col_img_x, y, gfx.COLOR_WHITE)
  if has_img then
    gfx.img_swapped("character", col_img_x, y + 12, swaps)
  else
    gfx.text("(no image)", col_img_x, y + 12, gfx.COLOR_DARK_GRAY)
  end
  y = y + row_h

  -- Row 2 — ex (flipped vertically, ears down)
  gfx.text("spr_swapped_ex", col_ss_x, y, gfx.COLOR_WHITE)
  gfx.spr_swapped_ex(1, col_ss_x, y + 12,
                     false, true, 0, gfx.COLOR_TRUE_WHITE, 1.0, swaps)

  gfx.text("img_swapped_ex", col_img_x, y, gfx.COLOR_WHITE)
  if has_img then
    gfx.img_swapped_ex("character", col_img_x, y + 12,
                       false, true, 0, gfx.COLOR_TRUE_WHITE, 1.0, swaps)
  else
    gfx.text("(no image)", col_img_x, y + 12, gfx.COLOR_DARK_GRAY)
  end
  y = y + row_h

  -- Row 3 — sspr plain (1:1 rect grab of sheet cell 1)
  gfx.text("sspr_swapped", col_ss_x, y, gfx.COLOR_WHITE)
  gfx.sspr_swapped(0, 0, 16, 16, col_ss_x, y + 12, swaps)

  gfx.text("img_sspr_swapped", col_img_x, y, gfx.COLOR_WHITE)
  if has_img then
    gfx.img_sspr_swapped("character", 0, 0, 16, 16,
                         col_img_x, y + 12, swaps)
  else
    gfx.text("(no image)", col_img_x, y + 12, gfx.COLOR_DARK_GRAY)
  end
  y = y + row_h

  -- Row 4 — sspr ex (flipped vertically)
  gfx.text("sspr_swapped_ex", col_ss_x, y, gfx.COLOR_WHITE)
  gfx.sspr_swapped_ex(0, 0, 16, 16, col_ss_x, y + 12, 16, 16,
                      false, true, 0, gfx.COLOR_TRUE_WHITE, 1.0, swaps)

  gfx.text("img_sspr_swapped_ex", col_img_x, y, gfx.COLOR_WHITE)
  if has_img then
    gfx.img_sspr_swapped_ex("character", 0, 0, 16, 16,
                            col_img_x, y + 12, 16, 16,
                            false, true, 0, gfx.COLOR_TRUE_WHITE, 1.0, swaps)
  else
    gfx.text("(no image)", col_img_x, y + 12, gfx.COLOR_DARK_GRAY)
  end
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_BLACK)

  local title = "PALETTE SWAP DEMO"
  gfx.text(title, math.floor((usagi.GAME_W - usagi.measure_text(title)) / 2),
           4, gfx.COLOR_WHITE)

  local swaps = filtered_swaps(themes[theme_idx].swaps)

  if view_idx == 1 then
    -- GRID VIEW
    local cols   = 3
    local cell_w = 64
    local cell_h = 44
    local gx     = math.floor((usagi.GAME_W - cols * cell_w) / 2)
    local gy     = 22

    for i, theme in ipairs(themes) do
      local col = (i - 1) % cols
      local row = math.floor((i - 1) / cols)
      draw_theme(gx + col * cell_w, gy + row * cell_h, theme, i == theme_idx)
    end
    draw_swap_readout(8, 102, swaps)

  elseif view_idx == 2 then
    -- FOCUSED VIEW — original vs swapped, both sprite indices
    gfx.text("Original", 20, 20, gfx.COLOR_LIGHT_GRAY)
    gfx.text("Swapped: " .. themes[theme_idx].name, 100, 20, gfx.COLOR_YELLOW)

    gfx.text("normal", 20,  34, gfx.COLOR_DARK_GRAY)
    gfx.text("dead",   40,  34, gfx.COLOR_DARK_GRAY)
    gfx.text("normal", 100, 34, gfx.COLOR_DARK_GRAY)
    gfx.text("dead",   120, 34, gfx.COLOR_DARK_GRAY)

    gfx.spr(1, 20,  46)
    gfx.spr(2, 40,  46)
    gfx.spr_swapped(1, 100, 46, swaps)
    gfx.spr_swapped(2, 120, 46, swaps)

    gfx.rect_ex(16, 44, 40, 22, 1, gfx.COLOR_DARK_GRAY)
    gfx.rect_ex(96, 44, 40, 22, 1, gfx.COLOR_YELLOW)

    draw_swap_readout(20, 74, swaps)

  else
    -- API TOUR — spr_* vs img_*
    draw_api_tour(swaps)
  end

  -- Controls
  local view_names = {"grid", "focus", "api"}
  local cy = usagi.GAME_H - 28
  gfx.text(("BTN1/2: theme (%s)  BTN3: %s  BTN4: view (%s)"):format(
             themes[theme_idx].name,
             animating and "stop" or "animate",
             view_names[view_idx]),
           8, cy, gfx.COLOR_DARK_GRAY); cy = cy + 12
  gfx.text(("BTN5: red (%s)  BTN6: peach (%s)  L/R: theme  ESC: quit"):format(
             toggle_red and "on" or "off",
             toggle_peach and "on" or "off"),
           8, cy, gfx.COLOR_DARK_GRAY)
end