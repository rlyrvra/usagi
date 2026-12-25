-- usagi shim pico8 domain: draw (shim v1.0.0)

-- Ported verbatim from the pico8.lua monolith (the single-file form that
-- ships with the probe example). The inbound shim installs bare globals;
-- the chunk runs under _G, so the assignments below ARE the install --
-- install() is the contract hook the core (and tests) can verify.

local function rect_args(x0, y0, x1, y1)
  return x0, y0, x1 - x0 + 1, y1 - y0 + 1
end

-- Pico-8 color index (0-15) → usagi slot (1-16). Pico-8 carts pass
-- raw integers everywhere; usagi's named constants would deviate from
-- the source. The +1 keeps the cart's literals working unchanged.
local function pc(c)
  return c + 1
end

cls = function(c)
  gfx.clear(c and pc(c) or gfx.COLOR_BLACK)
end

rect = function(x0, y0, x1, y1, c)
  local x, y, w, h = rect_args(x0, y0, x1, y1)
  gfx.rect(x, y, w, h, pc(c))
end

rectfill = function(x0, y0, x1, y1, c)
  local x, y, w, h = rect_args(x0, y0, x1, y1)
  gfx.rect_fill(x, y, w, h, pc(c))
end

circ = function(x, y, r, c)
  gfx.circ(x, y, r, pc(c))
end

circfill = function(x, y, r, c)
  gfx.circ_fill(x, y, r, pc(c))
end

line = function(x0, y0, x1, y1, c)
  -- Pico-8 treats `line(x,y,x,y)` as a single-pixel draw because its
  -- endpoints are inclusive; raylib's DrawLine on a zero-length line
  -- draws nothing. Bridge that with gfx.px to keep `for star in
  -- ... line(sx, sy, sx, sy, c) end` working as Pico-8 users expect.
  if x0 == x1 and y0 == y1 then
    gfx.px(x0, y0, pc(c))
  else
    gfx.line(x0, y0, x1, y1, pc(c))
  end
end

print = function(s, x, y, c)
  gfx.text(tostring(s), x or 0, y or 0, c and pc(c) or gfx.COLOR_WHITE)
end

-- Pico-8 `spr(n, x, y, [w, h, [flip_x, [flip_y]]])`. Usagi's spr is a
-- fixed (idx, x, y); the extended `spr_ex` adds required flip args. We
-- forward to whichever fits the call. The Pico-8 `w, h` (multi-tile)
-- args are ignored — usagi doesn't have multi-tile sprite draws yet;
-- pass single-tile indices.
spr = function(n, x, y, _w, _h, flip_x, flip_y)
  if flip_x or flip_y then
    -- usagi's spr_ex has more knobs than Pico-8 ever exposed; pass the
    -- identity values for rotation / tint / alpha so this wrapper
    -- behaves like Pico-8.
    gfx.spr_ex(n + 1, x, y, flip_x or false, flip_y or false, 0, gfx.COLOR_TRUE_WHITE, 1.0)
  else
    gfx.spr(n + 1, x, y)
  end
end

-- Pico-8 `sspr(sx, sy, sw, sh, dx, dy, [dw, [dh, [flip_x, [flip_y]]]])`.
-- Forwards to `gfx.sspr` for plain 1:1 draws and `gfx.sspr_ex` when any
-- power arg (dest size or flip) is given.
sspr = function(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y)
  local plain = dw == nil and dh == nil and not flip_x and not flip_y
  if plain then
    gfx.sspr(sx, sy, sw, sh, dx, dy)
  else
    gfx.sspr_ex(
      sx, sy, sw, sh, dx, dy,
      dw or sw, dh or sh,
      flip_x or false, flip_y or false,
      0, gfx.COLOR_TRUE_WHITE, 1.0
    )
  end
end

pset = function(x, y, c)
  gfx.px(x, y, pc(c))
end


-- Domain registration (docs/0114). Bare-globals domain: the assignments
-- above already live in _G; install() is the verifiable contract hook.
return {
  name = "draw",
  install = function() end,
}
