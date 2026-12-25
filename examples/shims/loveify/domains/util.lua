-- === util ===

-- util module (ported from runtime/util.lua) -------------------------------

util = {}

function assert_shape(value, fields, fn_name, arg_idx)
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

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "util",
  install = function(S)
    S.util = util
    S.__domains.util = util
  end,
}
