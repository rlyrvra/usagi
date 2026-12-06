-- name = visual_selftest
-- game_id = com.usagi.visual_selftest

-- PERFORMANCE-PATCH SELF-TEST (not shipped): pixel-exact semantic check of
-- the batched sprite paths against the CPU pixel mirror. Frame 1 (and 2)
-- draw a fixed scene; frame 2 probes the previous frame's snapshot with
-- gfx.get_px and compares it to gfx.get_spr_px, then reports and exits.
--
-- get_px/get_spr_px return (r, g, b, 1-based palette index), all nil for
-- transparent/missing pixels.
--
-- Checks: unflipped batch, flip_x batch (u-edge swap), alpha 0.5 blend
-- bounds, single gfx.spr (control), the LuaJIT FFI buffer path when the
-- buffer API exists, and the rotated (DrawTexturePro fallback) path for
-- non-crash + coverage.

local S = 16

local checks = 0
local fails = 0

local function probe(tag, gx, gy, idx, ux, uy)
  checks = checks + 1
  local gr, gg, gb = gfx.get_px(gx, gy)
  local cr, cg, cb = gfx.get_spr_px(idx, ux, uy)
  if cr == nil then
    -- Transparent source pixel: the black background must show through.
    if gr == nil or (gr == 0 and gg == 0 and gb == 0) then
      return
    end
    fails = fails + 1
    print(string.format("FAIL %s (%d,%d): expected transparent->black, got %s %s %s",
      tag, gx, gy, tostring(gr), tostring(gg), tostring(gb)))
    return
  end
  if gr ~= cr or gg ~= cg or gb ~= cb then
    fails = fails + 1
    print(string.format("FAIL %s (%d,%d): expected %s %s %s, got %s %s %s",
      tag, gx, gy, tostring(cr), tostring(cg), tostring(cb),
      tostring(gr), tostring(gg), tostring(gb)))
  end
end

function _init()
  State = { frame = 0 }
end

local function draw_scene()
  gfx.clear(gfx.COLOR_BLACK)
  -- 1. Plain batch: 3 sprites in a row starting at (10,10).
  gfx.sspr_batch(0, 0, S, S, { 10, 10, 30, 10, 50, 10 }, S, S,
                 false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0)
  -- 2. flip_x batch at (40,10).
  gfx.sspr_batch(0, 0, S, S, { 40, 10 }, S, S,
                 true, false, 0, gfx.COLOR_TRUE_WHITE, 1.0)
  -- 3. alpha 0.5 batch at (100,10).
  gfx.sspr_batch(0, 0, S, S, { 100, 10 }, S, S,
                 false, false, 0, gfx.COLOR_TRUE_WHITE, 0.5)
  -- 4. FFI buffer path (LuaJIT builds only) at (130,10).
  if gfx.buffer then
    local buf = gfx.buffer(4)
    local p = ffi.cast("float*", gfx.buffer_addr(buf))
    p[0] = 130; p[1] = 10
    gfx.sspr_batch_buf(buf, 1, 0, 0, S, S, S, S,
                       false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0)
  end
  -- 5. Control: the unchanged single-sprite path at (160,10).
  gfx.spr(1, 160, 10)
  -- 6. Rotated batch (DrawTexturePro fallback) at (200,30): coverage only.
  gfx.sspr_batch(0, 0, S, S, { 200, 30 }, S, S,
                 false, false, 0.314, gfx.COLOR_TRUE_WHITE, 1.0)
end

function _update(_)
  State.frame = State.frame + 1
  -- get_px latches the readback TTL when called; the snapshot is built at
  -- the END of the first frame that called get_px. Timeline: frame 3
  -- _update calls get_px (latch), frame 3 end builds the snapshot, frame 4
  -- _update reads valid pixels.
  if State.frame >= 4 then
    -- Sprite 1 corners + center for the plain batch.
    for _, pt in ipairs({ {0, 0}, {5, 5}, {15, 15}, {8, 2}, {3, 12} }) do
      probe("plain", 10 + pt[1], 10 + pt[2], 1, pt[1], pt[2])
    end
    -- flip_x mirrors the u axis.
    for _, pt in ipairs({ {0, 0}, {7, 5}, {15, 15} }) do
      probe("flip_x", 40 + pt[1], 10 + pt[2], 1, 15 - pt[1], pt[2])
    end
    -- Alpha 0.5 over black: each channel must land within [0, opaque]
    -- (with rounding slack), and a nonzero source channel must not be zero.
    for _, pt in ipairs({ {5, 5}, {10, 8} }) do
      checks = checks + 1
      local cr, cg, cb = gfx.get_spr_px(1, pt[1], pt[2])
      local gr, gg, gb = gfx.get_px(100 + pt[1], 10 + pt[2])
      if cr == nil then
        if not (gr == nil or (gr == 0 and gg == 0 and gb == 0)) then
          fails = fails + 1
          print("FAIL alpha-transparent")
        end
      else
        if gr == nil or gr < 0 or gr > cr + 2
           or gg < 0 or gg > cg + 2 or gb < 0 or gb > cb + 2
           or ((cr > 0 and gr == 0) or (cg > 0 and gg == 0) or (cb > 0 and gb == 0)) then
          fails = fails + 1
          print(string.format("FAIL alpha: cpu %s %s %s gpu %s %s %s",
            tostring(cr), tostring(cg), tostring(cb),
            tostring(gr), tostring(gg), tostring(gb)))
        end
      end
    end
    -- FFI buffer path (when present).
    if gfx.buffer then
      for _, pt in ipairs({ {0, 0}, {5, 5}, {15, 15} }) do
        probe("buffer", 130 + pt[1], 10 + pt[2], 1, pt[1], pt[2])
      end
    end
    -- Control: unchanged gfx.spr path.
    for _, pt in ipairs({ {5, 5}, {12, 9} }) do
      probe("spr", 160 + pt[1], 10 + pt[2], 1, pt[1], pt[2])
    end
    -- Rotated fallback: sanity only; verify something non-black rendered
    -- inside the bounding box.
    local saw_something = false
    for dy = 0, S - 1 do
      for dx = 0, S - 1 do
        local r = gfx.get_px(200 + dx, 30 + dy)
        if r ~= nil and r ~= 0 then
          saw_something = true
        end
      end
    end
    checks = checks + 1
    if not saw_something then
      fails = fails + 1
      print("FAIL rotated: nothing rendered in bounding box")
    end
    if fails == 0 then
      print(string.format("VISUAL_OK checks=%d", checks))
    else
      print(string.format("VISUAL_FAIL fails=%d checks=%d", fails, checks))
    end
    os.exit(fails == 0 and 0 or 1)
  end
end

function _draw(_)
  draw_scene()
end
