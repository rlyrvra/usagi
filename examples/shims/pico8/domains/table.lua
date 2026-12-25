-- usagi shim pico8 domain: table (shim v1.0.0)

-- Ported verbatim from the pico8.lua monolith (the single-file form that
-- ships with the probe example). The inbound shim installs bare globals;
-- the chunk runs under _G, so the assignments below ARE the install --
-- install() is the contract hook the core (and tests) can verify.

-- Pico-8 table helpers. Pure Lua, no engine state — same semantics as
-- the Pico-8 manual: `add` appends (or inserts at i) and returns v;
-- `del` removes the first matching value; `foreach` iterates 1..#t;
-- `count` returns length, or the count of a specific value; `all`
-- returns a stateful iterator usable as `for v in all(t) do ... end`.
add = function(t, v, i)
  if i then
    table.insert(t, i, v)
  else
    t[#t + 1] = v
  end
  return v
end

del = function(t, v)
  for i = 1, #t do
    if t[i] == v then
      table.remove(t, i)
      return v
    end
  end
  return nil
end

foreach = function(t, f)
  for i = 1, #t do
    f(t[i])
  end
end

count = function(t, v)
  if v == nil then
    return #t
  end
  local n = 0
  for i = 1, #t do
    if t[i] == v then
      n = n + 1
    end
  end
  return n
end

all = function(t)
  local i = 0
  return function()
    i = i + 1
    return t[i]
  end
end


-- Domain registration (docs/0114). Bare-globals domain: the assignments
-- above already live in _G; install() is the verifiable contract hook.
return {
  name = "table",
  install = function() end,
}
