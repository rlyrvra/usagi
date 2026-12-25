-- pico8 shim core (v1.0.0) — the inbound orchestrator (docs/0114, 0116).
--
-- require "pico8" reaches this file through pico8/init.lua. Each packed
-- domain module is a plain require-able chunk that installs its bare
-- globals under _G; the inbound shim has no cross-domain file-local
-- state, so the love2d target's shared registry environment is not
-- needed here. PACKED_ORDER is the one packer-written line: `usagi shim
-- pico8` bakes the packed domain list into it (canonical default: all).

---@diagnostic disable: lowercase-global

local PACKED_ORDER = { "draw", "input", "math", "table", "string" }

for _, name in ipairs(PACKED_ORDER) do
  require("pico8.domains." .. name)
end

return {}
