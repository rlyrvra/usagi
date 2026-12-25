-- usagi shim pico8 domain: math (shim v1.0.0)

-- Ported verbatim from the pico8.lua monolith (the single-file form that
-- ships with the probe example). The inbound shim installs bare globals;
-- the chunk runs under _G, so the assignments below ARE the install --
-- install() is the contract hook the core (and tests) can verify.

flr = math.floor
ceil = math.ceil
abs = math.abs
min = math.min
max = math.max
sqrt = math.sqrt

-- Pico-8 `sgn(0)` returns 1 (zero is considered positive); usagi's
-- `util.sign(0)` returns 0. Keep Pico-8 semantics so cart code that
-- multiplies by `sgn(vx)` for facing direction never collapses to 0.
sgn = function(x)
  if x < 0 then
    return -1
  end
  return 1
end

mid = function(a, b, c)
  if a > b then
    a, b = b, a
  end
  if b > c then
    b = c
  end
  if a > b then
    b = a
  end
  return b
end

local TAU = math.pi * 2

cos = function(x)
  return math.cos(x * TAU)
end

sin = function(x)
  return -math.sin(x * TAU)
end

-- Pico-8 `atan2(dx, dy)` returns the angle of (dx, dy) in turns
-- (0..1), screen-Y-down. Match that by negating dy and dividing radians
-- by TAU. The `% 1` folds the negative-radian range into 0..1.
atan2 = function(dx, dy)
  return (math.atan(-dy, dx) / TAU) % 1
end

rnd = function(x)
  if x == nil then
    return math.random()
  end
  if type(x) == "table" then
    return x[math.random(1, #x)]
  end
  return math.random() * x
end

srand = function(s)
  math.randomseed(s)
end

-- Pico-8 exposes both `time()` and the shorthand `t()`; both return
-- seconds since the cart started running. Maps to `usagi.elapsed`.
time = function()
  return usagi.elapsed
end
t = time


-- Domain registration (docs/0114). Bare-globals domain: the assignments
-- above already live in _G; install() is the verifiable contract hook.
return {
  name = "math",
  install = function() end,
}
