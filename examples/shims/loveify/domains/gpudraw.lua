-- === gpudraw ===

-- gpudraw module (v1.0) -----------------------------------------------------
-- The GPU batch-draw family: gfx.gpu_points_draw, gpu_pxs_draw,
-- gpu_lines_draw, gpu_rects_fill_draw, gpu_circs_fill_draw,
-- gpu_tris_fill_draw, gpu_sspr_draw. Port of the engine's GL 4.3
-- vertex-pulling batch draws (src/core/api/gfx/gpu.rs) onto the shim.
--
-- Engine contract (meta/gfx.lua): one data buffer of flattened batch
-- entries in, ONE draw call out. Two buffer forms:
--   1. An SSBO (gfx.ssbo_create + ssbo_write): the game fills GL storage.
--   2. A gfx.buffer (v2.1 staging form): the engine stages the buffer's
--      floats and draws from them.
--
-- shim approx: LÖVE 11.5 has no SSBOs and no compute, so the SSBO form
-- raises the engine's no-compute error (catchable, names the backend --
-- the same contract a GL-3.3 engine target gives). The gfx.buffer form is
-- REAL: the shim reads the same flattened rows through the buffer's FFI
-- float pointer and draws them through the CPU geometric batches
-- (gfx.pxs / gfx.lines / gfx.rects_fill / ...), which resolve palette
-- slots with the identical engine rules (slot 0 = true white, out of
-- range = magenta, trailing alpha multiplies, positions round the same
-- way, painter's order). The "one draw call" claim of the GL 4.3 path
-- drops -- that is the honest cost of no-SSBO runtimes.
--
-- Row layouts (field order, from meta/gfx.lua):
--   gpu_points_draw     per-particle 6 f32 at index*6: x, y, r, g, b, a (0..1)
--   gpu_pxs_draw        {x, y, c, a}                      -> 4 floats/entry
--   gpu_lines_draw      {x1, y1, x2, y2, c, a}            -> 6 floats/entry
--   gpu_rects_fill_draw {x, y, w, h, c, a}                -> 6 floats/entry
--   gpu_circs_fill_draw {x, y, r, c, a}                   -> 5 floats/entry
--   gpu_tris_fill_draw  {x1, y1, x2, y2, x3, y3, c, a}    -> 8 floats/entry
--   gpu_sspr_draw       {x, y} pairs (the sspr_batch_buf layout)
-- Entries past count are ignored; count 0 skips the draw.

local ok_ffi, ffi = pcall(require, "ffi")
local FFI_OK = ok_ffi and ffi ~= nil

-- Reads the buffer's float pointer (the gfx.buffer staging form). Anything
-- else -- an engine SSBO handle, a plain table -- is the compute path this
-- runtime does not have.
local function floats_of(fn_name, src)
  if not FFI_OK then
    error(fn_name .. ": the gfx.buffer staging form needs LuaJIT's FFI "
      .. "(the SSBO form needs the compute layer, which this runtime "
      .. "does not expose)", 2)
  end
  if type(src) == "table" and src._data ~= nil then
    return ffi.cast("const float*", src._data)
  end
  error(fn_name .. ": the SSBO form needs the compute layer (GL 4.3), and "
    .. "this runtime reports backend \"love\" with compute unavailable -- "
    .. "pass a gfx.buffer instead (the v2.1 staging form)", 2)
end

local function check_count(fn_name, count)
  count = math.floor(count or 0)
  if count ~= count or count == math.huge or count == -math.huge or count < 0 then
    error(fn_name .. ": count must be a finite whole number >= 0", 2)
  end
  return count
end

-- gfx.gpu_points_draw(ssbo, count, size, mode): draws count particles as
-- quads (or circles) from the buffer's 6-float rows: x, y, r, g, b, a.
-- Raw RGB rows (0..1 floats) -- NOT palette slots; that is the points
-- family's documented layout.
function gfx.gpu_points_draw(src, count, size, mode)
  count = check_count("gfx.gpu_points_draw", count)
  if count == 0 then return end
  local p = floats_of("gfx.gpu_points_draw", src)
  size = size or 1
  local circle = (mode or 0) == 1
  for i = 0, count - 1 do
    local x, y = p[6 * i], p[6 * i + 1]
    local r, g, b, a = p[6 * i + 2], p[6 * i + 3], p[6 * i + 4], p[6 * i + 5]
    love.graphics.setColor(r, g, b, a)
    if circle then
      love.graphics.circle("fill", x, y, size * 0.5)
    else
      love.graphics.rectangle("fill", x, y, size, size)
    end
  end
  love.graphics.setColor(1, 1, 1, 1)
end

-- gfx.gpu_pxs_draw(src, count): pixels {x, y, c, a}.
function gfx.gpu_pxs_draw(src, count)
  count = check_count("gfx.gpu_pxs_draw", count)
  if count == 0 then return end
  local p = floats_of("gfx.gpu_pxs_draw", src)
  local pts = {}
  for i = 0, count - 1 do
    local x, y, c, a = p[4 * i], p[4 * i + 1], p[4 * i + 2], p[4 * i + 3]
    pts[#pts + 1] = { snap(x), snap(y), c, a }
  end
  gfx.pxs(pts)
end

-- gfx.gpu_lines_draw(src, count): 1px lines with rounded endpoints
-- {x1, y1, x2, y2, c, a}.
function gfx.gpu_lines_draw(src, count)
  count = check_count("gfx.gpu_lines_draw", count)
  if count == 0 then return end
  local p = floats_of("gfx.gpu_lines_draw", src)
  local rows = {}
  for i = 0, count - 1 do
    rows[#rows + 1] = {
      p[6 * i], p[6 * i + 1], p[6 * i + 2], p[6 * i + 3],
      p[6 * i + 4], p[6 * i + 5],
    }
  end
  gfx.lines(rows)
end

-- gfx.gpu_rects_fill_draw(src, count): filled rects {x, y, w, h, c, a}.
function gfx.gpu_rects_fill_draw(src, count)
  count = check_count("gfx.gpu_rects_fill_draw", count)
  if count == 0 then return end
  local p = floats_of("gfx.gpu_rects_fill_draw", src)
  local rows = {}
  for i = 0, count - 1 do
    rows[#rows + 1] = {
      p[6 * i], p[6 * i + 1], p[6 * i + 2], p[6 * i + 3],
      p[6 * i + 4], p[6 * i + 5],
    }
  end
  gfx.rects_fill(rows)
end

-- gfx.gpu_circs_fill_draw(src, count): filled discs {x, y, r, c, a}.
-- shim approx: the engine's GPU disc is a true circle; the CPU fan is a
-- 36-gon -- sub-pixel edge pixels can differ, coverage intent identical.
function gfx.gpu_circs_fill_draw(src, count)
  count = check_count("gfx.gpu_circs_fill_draw", count)
  if count == 0 then return end
  local p = floats_of("gfx.gpu_circs_fill_draw", src)
  local rows = {}
  for i = 0, count - 1 do
    rows[#rows + 1] = {
      p[5 * i], p[5 * i + 1], p[5 * i + 2], p[5 * i + 3], p[5 * i + 4],
    }
  end
  gfx.circs_fill(rows)
end

-- gfx.gpu_tris_fill_draw(src, count): filled triangles
-- {x1, y1, x2, y2, x3, y3, c, a}; winding fixed CPU-side so callers pass
-- points in any order.
function gfx.gpu_tris_fill_draw(src, count)
  count = check_count("gfx.gpu_tris_fill_draw", count)
  if count == 0 then return end
  local p = floats_of("gfx.gpu_tris_fill_draw", src)
  local rows = {}
  for i = 0, count - 1 do
    rows[#rows + 1] = {
      p[8 * i], p[8 * i + 1], p[8 * i + 2], p[8 * i + 3],
      p[8 * i + 4], p[8 * i + 5], p[8 * i + 6], p[8 * i + 7],
    }
  end
  gfx.tris_fill(rows)
end

-- gfx.gpu_sspr_draw(src, count, sx, sy, sw, sh, dw, dh, flip_x, flip_y,
-- tint, alpha): one source rect + tint, count destinations from flat
-- (x, y) pairs -- the whole sprite field in one call (engine: one draw
-- call; shim: one reused SpriteBatch flush).
function gfx.gpu_sspr_draw(src, count, sx, sy, sw, sh, dw, dh,
                           flip_x, flip_y, tint, alpha)
  count = check_count("gfx.gpu_sspr_draw", count)
  if count == 0 then return end
  -- The sspr_batch_buf path owns the buffer validation, the quad, the
  -- palette tint and the flip/rotation semantics; draw through it.
  gfx.sspr_batch_buf(src, count, sx, sy, sw, sh, dw, dh,
    flip_x, flip_y, 0, tint, alpha)
end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "gpudraw",
  install = function(S)
    S.gfx = gfx
    S.__domains.gpudraw = S.gfx
  end,
}
