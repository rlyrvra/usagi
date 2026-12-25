-- usagi shim pico8 domain: input (shim v1.0.0)

-- Ported verbatim from the pico8.lua monolith (the single-file form that
-- ships with the probe example). The inbound shim installs bare globals;
-- the chunk runs under _G, so the assignments below ARE the install --
-- install() is the contract hook the core (and tests) can verify.

local BTN_TO_ACTION = {
  [0] = input.LEFT,
  [1] = input.RIGHT,
  [2] = input.UP,
  [3] = input.DOWN,
  [4] = input.BTN1,
  [5] = input.BTN2,
}

btn = function(b)
  local a = BTN_TO_ACTION[b]
  if a == nil then
    return false
  end
  return input.held(a)
end

btnp = function(b)
  local a = BTN_TO_ACTION[b]
  if a == nil then
    return false
  end
  return input.pressed(a)
end


-- Domain registration (docs/0114). Bare-globals domain: the assignments
-- above already live in _G; install() is the verifiable contract hook.
return {
  name = "input",
  install = function() end,
}
