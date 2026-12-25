-- usagi_shim/init.lua (v3.0.0) — the bootstrap (docs/0114).
--
-- `require "usagi_shim"` runs this file. It:
--   1. requires lib/compat.lua as a safety net (the guide's instruction is
--      to require it from main.lua BEFORE anything else; this covers the
--      case where the shim loads first anyway),
--   2. creates the shared registry environment — the single table the
--      core and every packed domain run inside, falling back to _G for
--      stdlib and love,
--   3. loads core.lua (the orchestrator body) into that environment and
--      runs it. Core then loads each packed domain into the same
--      environment, installs globals for exactly the packed set, and
--      wires the Love callbacks.
--
-- This file is fixed across targets and repacks (it never carries per-pack
-- state); core.lua carries the PACKED_ORDER line the packer rewrites.

---@diagnostic disable: undefined-global

local compat_ok, compat = pcall(require, "lib.compat")

local REGISTRY = setmetatable({}, { __index = _G })
REGISTRY.__domains = {}

local load_env
if compat_ok and type(compat) == "table" and type(compat.load) == "function" then
  load_env = compat.load
else
  -- compat absent: the direct pair, mirroring compat.load's contract.
  load_env = function(chunk, chunkname, _mode, env)
    if setfenv then
      local f, e = loadstring(chunk, chunkname)
      if f and env then setfenv(f, env) end
      return f, e
    end
    return load(chunk, chunkname, "t", env)
  end
end

local src = love.filesystem.read("usagi_shim/core.lua")
if not src then
  error("usagi_shim: core.lua is missing from the package "
    .. "(expected usagi_shim/core.lua next to this init.lua)", 0)
end

local core, err = load_env(src, "=usagi_shim.core", "t", REGISTRY)
if not core then
  error("usagi_shim: core.lua failed to compile: " .. tostring(err), 0)
end
core()
