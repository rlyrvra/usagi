-- usagi shim pico8 domain: string (shim v1.0.0)

-- Ported verbatim from the pico8.lua monolith (the single-file form that
-- ships with the probe example). The inbound shim installs bare globals;
-- the chunk runs under _G, so the assignments below ARE the install --
-- install() is the contract hook the core (and tests) can verify.

-- Pico-8 string helpers. `sub`/`chr`/`ord` are 1:1 with Lua's
-- string library; `tostr`/`tonum` are name-only aliases (Pico-8's
-- optional hex flag on `tostr` is not emulated).
sub = string.sub
chr = string.char
ord = string.byte
tostr = tostring
tonum = tonumber


-- Domain registration (docs/0114). Bare-globals domain: the assignments
-- above already live in _G; install() is the verifiable contract hook.
return {
  name = "string",
  install = function() end,
}
