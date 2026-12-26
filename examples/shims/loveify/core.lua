-- usagi shim core (v3.1.1) — the orchestrator body (docs/0114).
--
-- Drop-in successor of the v2.18 monolith's fixed half: palette, canvas /
-- scale state, the custom-font state, the config resolution, the Love
-- callback wiring, and the globals install. Domain modules load under the
-- SAME chunk environment as this file (the registry), so the monolith's
-- cross-section file-locals keep their semantics: a top-level assignment
-- lands in the registry, and a bare reference resolves through it with a
-- _G fallback. usagi_shim/init.lua creates the registry and runs this
-- body inside it.
--
-- The one packer-written line is PACKED_ORDER below: `usagi shim` bakes
-- the packed domain list into it. Everything else in this file is copied
-- verbatim from the canonical source (the include-bake contract).
--
-- Requires: lib/compat.lua (the bootstrap requires it as a safety net,
-- but load it before `usagi_shim` in main.lua per syntax_conversion.md —
-- compat must be in place before any game module loads).
--
-- Layout (line-verified against usagi_shim.lua v2.18):
--   palette + canvas/scale + font state .. core-owned, verbatim extract
--   PACKED_ORDER + pre-seeded frame state .. the registry contract
--   domain loading + globals install ...... registry-driven
--   config helpers + love.* wiring ........ verbatim extract
--
-- Domains ship from domains/*.lua; the full v2.18 monolith is preserved
-- at legacy/usagi_shim_v2.18.lua as the behavior oracle (docs/0114 P1).

---@diagnostic disable: undefined-global, lowercase-global, unused-local

-- === TABLE OF CONTENTS ===
-- Core (this file):
--   Registry pre-seeds .... neutral frame state the wiring reads
--   PACKED_ORDER .......... the baked packed-domain list
--   Domain loading ........ one chunk per packed domain, registry env
--   Globals install ....... mirrors the packed domain set
--   Palette / recolor ..... (see "palette + recolor" section)
--   Canvas / scale state .. (see "canvas + scale" section)
--   Font state ............ (see "custom font" section)
--   love.* callback wiring  (see "callback wiring" section)
-- Domains (domains/<name>.lua, packed on use):
--   gfx ................... draw primitives, text, sprites, shaders, targets
--   input ................. actions, direct keys, mouse, touch, rumble
--   usagi ................. info, JSON codec, save/load, dump, console
--   util .................. pure helpers
--   sfx / music ........... audio pools and sources
--   effect ................ hitstop / shake / flash / slow-mo
--   timer, tween, anim .... documented stubs (engine-seam families)
--   camera, audio, rng .... documented stubs
--   tile .................. real verbatim port
--   nav, physics .......... documented stubs
--   spatial ............... real verbatim port
--   draw, preload, i18n ... real verbatim ports (do-block scoped)
-- === END OF TABLE OF CONTENTS ===



-- === palette + recolor ===

-- === palette + recolor ===

PALETTE = {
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
MAGENTA = { 1.0, 0.0, 1.0 }

-- Slot count and reverse (RGB -> slot) index. The engine's `index_of`
-- scans the whole active palette, not just the first 16 slots, and
-- returns the first exact match. Rebuilt whenever the palette changes.
palette_len = 16
palette_reverse = {}

function rebuild_palette_reverse()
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
function load_palette()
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

-- === canvas + scale ===

-- Canvas + upscale state. Declared up front so the input module (which
-- needs scale + letterbox to translate window mouse to canvas space)
-- can reference them; the actual values get set in love.load and
-- recomputed on love.resize.
-- canvas  -- registry slot (assigned later)
scale = 1
letterbox_x = 0
letterbox_y = 0
pixel_perfect = false


-- === custom font ===

-- === custom font ===

-- Custom font state. Loaded from `font.png` (Usagi's baked atlas with
-- glyph metadata embedded as a zTXt chunk) in love.load. When set,
-- gfx.text / gfx.text_ex / usagi.measure_text route through it instead
-- of Love's default Vera Sans (which can't render pixel-art crisply).
-- Forward-declared so gfx.text closures resolve the slot at call time.
-- custom_font_image  -- registry slot (assigned later)
-- custom_font_meta  -- registry slot (assigned later)
custom_font_quads = {}
-- draw_text_custom  -- assigned later, see "Custom font" section  -- registry slot (assigned later)
-- utf8_iter         -- used by usagi.measure_text; defined alongside the font loader  -- registry slot (assigned later)

function rgb(c)
  return PALETTE[c] or MAGENTA
end

function set_color(c, alpha)
  local p = rgb(c)
  love.graphics.setColor(p[1], p[2], p[3], alpha or 1.0)
end

-- Palette-swap recolor, mirroring core/recolor.rs. Per pixel: alpha-0 and
-- off-palette pixels pass through; otherwise resolve RGB -> slot, remap
-- once (single-hop), emit the target slot's RGB with alpha preserved.
-- Out-of-range targets land on the magenta sentinel via rgb().
SWAP_CACHE_CAP = 256
swap_cache = {}
swap_order = {}

function swaps_signature(swaps)
  local keys = {}
  for k in pairs(swaps) do
    if type(k) == "number" then keys[#keys + 1] = k end
  end
  table.sort(keys)
  local parts = {}
  for _, k in ipairs(keys) do parts[#parts + 1] = k .. "=" .. tostring(swaps[k]) end
  return table.concat(parts, ",")
end

function recolor_data(src, swaps)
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
function swapped_image(id, src, swaps)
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
function draw_points(pts, c, alpha)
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
function snap(v)
  return math.floor(v + 0.5)
end

-- Bresenham rasterizer. Appends pixel-center coordinates (x+0.5, y+0.5)
-- to pts. Used by gfx.line / gfx.tri / gfx.circ to bypass Love's
-- GL_LINES/GL_LINE_LOOP/GL_LINE_STRIP paths, which can produce
-- half-texel-sampled or anti-aliased edges even with
-- setLineStyle("rough"). Drive GL_POINTS directly for byte-identical
-- output to raylib's DrawLine / DrawCircleLines.
function rasterize_line_into(pts, x1, y1, x2, y2)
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


-- === PACKED_ORDER (the packer writes this line; canonical default: all) ===

-- The ordered domain list baked into the packed core at pack time. The
-- packer rewrites exactly this declaration (0114: the ONE generated line);
-- the canonical default lists every domain so the repo tree itself runs.
local PACKED_ORDER = { "gfx", "shapes", "fx", "ambient", "faux3", "palette", "gpupart", "gpudraw", "g3d", "evolved", "input", "usagi", "util", "sfx", "music", "effect", "timer", "tween", "anim", "camera", "audio", "rng", "tile", "nav", "physics", "spatial", "draw", "preload", "i18n" }

-- === registry environment handle + domain loading ===

-- The registry is this chunk's own environment (init.lua loaded this body
-- with it): getfenv(1) under LuaJIT / Lua 5.1, the _ENV upvalue on 5.2+.
local REGISTRY = (getfenv and getfenv(1)) or _ENV

-- Compile a domain file so its globals resolve through the registry
-- (falling back to _G via the registry's metatable). compat.load when
-- the compat layer is present, else the direct pair.
local function load_with_env(src, chunkname)
  local ok, compat = pcall(require, "lib.compat")
  if ok and type(compat) == "table" and compat.load then
    return compat.load(src, chunkname, "t", REGISTRY)
  end
  if setfenv then
    local f, e = loadstring(src, chunkname)
    if f then setfenv(f, REGISTRY) end
    return f, e
  end
  return load(src, chunkname, "t", REGISTRY)
end

-- === pre-seeded frame state (the registry contract) ===

-- The callback wiring below reads domain state unconditionally, exactly
-- as the v2.18 monolith did. A packed domain overwrites these slots with
-- its own top-level initializers (they load after this block); an
-- unpacked domain leaves the neutral defaults, so the wiring still runs.
efx = {
  hitstop_left = 0,
  shake_left = 0, shake_total = 0, shake_intensity = 0,
  flash_left = 0, flash_total = 0, flash_color = 0,
  slow_mo_left = 0, slow_mo_scale = 1,
}
last_clear_color = { 0, 0, 0 }
input = { LEFT = 0, START = -1 }   -- loop bounds: no actions without the domain
usagi = { GAME_W = 320, GAME_H = 180, SPRITE_SIZE = 16, elapsed = 0.0 }
ACTION_KEYS = {}
KEY_TO_LOVE = {}
tracked_keys = {}
last_action_state = {}
last_key_state = {}
last_mouse_state = {}
frame_key_pressed = {}
frame_key_released = {}
frame_action_pressed = {}
frame_action_released = {}
mouse_pressed_this_frame = {}
mouse_released_this_frame = {}
scroll_delta = 0.0
touch_fingers = {}
touch_index_pos = {}
touch_index_held = {}
touch_prev_held = {}
effect_tick = function(_dt) end
update_current_source = function() end
action_held = function(_action) return nil end
refresh_gamepads = function() end
on_touch_pressed = function(_id, _x, _y) end
on_touch_moved = function(_id, _x, _y) end
on_touch_released = function(_id) end
transition_alpha = function() return nil end
effect_shake_offset = function() return 0, 0 end
pad_buttons_for = function(_action) return nil end
-- Subsystem + effect-clock pumps (docs/0114 registry style): the packed
-- domains overwrite these no-ops at load; core's wiring calls them
-- unconditionally, so a packed set without the domain pays one call.
timer_tick = function(_dt) end
tween_tick = function(_dt) end
anim_tick = function(_dt) end
physics_tick = function(_dt) end
fx_tick = function(_dt) end
ambient_tick = function(_dt) end
fx_render_seam = function() end
-- The draw-scope flag: true while the game's _draw runs (the palette_use /
-- palette_reset refusal reads it; the engine's draw-context guard).
draw_scope_active = false

-- Domain loading: one chunk per packed domain, compiled into the shared
-- registry environment. install(S) attaches the export and marks it.
for _, __name in ipairs(PACKED_ORDER) do
  local __src = love.filesystem.read("usagi_shim/domains/" .. __name .. ".lua")
  if not __src then
    error("usagi_shim: PACKED_ORDER lists '" .. __name .. "' but "
      .. "usagi_shim/domains/" .. __name .. ".lua is missing from the package", 0)
  end
  local __chunk, __err = load_with_env(__src, "=usagi_shim.domains." .. __name)
  if not __chunk then
    error("usagi_shim: domain '" .. __name .. "' failed to compile: "
      .. tostring(__err), 0)
  end
  local __mod = __chunk()
  if type(__mod) == "table" and type(__mod.install) == "function" then
    __mod.install(REGISTRY)
  end
end

-- === globals ===

-- Globals install (docs/0114): mirrors the packed domain set. A domain's
-- global exists only when its domain packed, so the packed game's global
-- surface mirrors its usage. (v2.18 installed all twenty unconditionally.)
-- Extension domains (shapes / fx / ambient / faux3 / palette / gpupart /
-- gpudraw extend gfx)
-- publish the SAME table, so an export already published under its
-- owner's name is skipped -- no spurious alias global.
local __published = {}
for _, __name in ipairs(PACKED_ORDER) do
  local __export = __domains[__name]
  if __export ~= nil and not __published[__export] then
    __published[__export] = true
    _G[__name] = __export
  end
end

-- === callback wiring ===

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
  -- pixel-perfect content during the upscale blit. LOVE 11.x newCanvas has
  -- NO depth settings (11.5's accepted keys are width/height/layers/mipmaps/
  -- format/type/dpiscale/msaa/readable — 'depthstencil' there raises
  -- "Invalid canvas setting name"); the per-frame depth buffer attaches in
  -- the setCanvas call below via its depthstencil=true boolean, which LOVE
  -- serves as a temporary depth+stencil target — the same "depth rides the
  -- stock pipeline" rule the engine's LoadRenderTexture follows.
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
  -- The fx store + clock ambients animate on the engine clock (raw dt,
  -- same lane as the effect decays above).
  fx_tick(dt)
  ambient_tick(dt)
  update_current_source()

  -- Hitstop freezes _update entirely; slow_mo scales dt. Both decay
  -- on real wall-clock dt above so the effect still expires while
  -- frozen.
  if efx.hitstop_left == 0 and type(_G._update) == "function" then
    local scaled_dt = efx.slow_mo_left > 0 and (dt * efx.slow_mo_scale) or dt
    -- The subsystem seam (runtime/tick.lua contract): timer -> tween ->
    -- anim -> physics, immediately before _update, with the SAME scaled
    -- dt, skipped under hitstop together with _update.
    timer_tick(scaled_dt)
    tween_tick(scaled_dt)
    anim_tick(scaled_dt)
    physics_tick(scaled_dt)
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
  -- depthstencil=true: LOVE attaches a temporary depth+stencil buffer for
  -- this pass, so g3d's setDepthMode works inside the game draw (the
  -- temporary target is reset on the next setCanvas; clear below resets
  -- its depth to 1.0 like the engine's per-frame RT does).
  love.graphics.setCanvas({ canvas, depthstencil = true })
  love.graphics.clear(0, 0, 0, 1)

  -- DrawScope entry mirror: an active sprite-shader scope (P3.3) re-binds
  -- for this frame's game draws (set from _init or a previous frame).
  if sprite_shader_scope then
    love.graphics.setShader(sprite_shader_scope)
  end

  if type(_G._draw) == "function" then
    draw_scope_active = true
    _G._draw(math.min(love.timer.getDelta(), 0.1))
    draw_scope_active = false
  end

  -- The fx render seam: the Fire/Follow store plays out ON TOP of the
  -- game's own drawing, with the camera still live (the engine's seam sits
  -- inside the frame's draw scope, after the game's _draw returns).
  fx_render_seam()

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

  love.graphics.setCanvas()

  -- Snapshot the just-rendered frame for next frame's gfx.get_px. Only
  -- pay the GPU->CPU download cost if the game has actually called
  -- gfx.get_px at least once. LOVE refuses Canvas:newImageData while the
  -- canvas is the active target, so the readback happens AFTER the
  -- detach above (3_3_1).
  if snapshot_requested then
    screen_snapshot = canvas:newImageData()
  end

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
