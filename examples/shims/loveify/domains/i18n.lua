-- === i18n (ported) ===

-- Ported verbatim from runtime/i18n.lua (pure Lua, no engine
-- dependency): the same contract Love2D games get as engine games.

do
-- i18n — locale string tables with fallback chain and {{var}} interpolation.
--
-- Global `i18n`, no `require` needed. String tables live in JSON files
-- under data/ (usagi.read_json rules); the fallback chain is the load
-- order — later loads fall back to earlier locales for missing keys.
--
--   -- _init (or chunk top level: reload re-runs it, so strings refresh)
--   i18n.load({ en = "strings/en.json", es = "strings/es.json" })
--   i18n.locale("es")
--   -- anywhere
--   gfx.text(i18n.t("menu.start"), 10, 10, gfx.COLOR_WHITE)
--   gfx.text(i18n.t("score.points", { points = 120 }), 10, 20, gfx.COLOR_WHITE)
--
-- Contract (locked):
-- - `i18n.t(key)` walks the CURRENT locale first, then the fallback chain
--   (load order). Missing keys render as `[key]` — visible and greppable,
--   never blank.
-- - `{{name}}` interpolates from the `vars` table; non-string values
--   render error-free via tostring.
-- - Locale files ride live reload: the chunk that called `load` re-runs
--   on save, so edited strings refresh without F5 (same behavior the
--   localization example demonstrates by hand).
-- - Dot paths: `i18n.t("menu.options")` walks nested tables
--   (`{ menu = { options = "..." } }`).
--
-- Reload behavior: the loaded tables live in the module (identity
-- preserved); re-calling `load` with the same locales REPLACES the tables
-- (the top-level reload re-run does exactly that). F5 resets.

local i18n = {}

local T = {
  locales = {},  -- code -> table (dot-path tree)
  order = {},    -- load order: fallback chain
  current = nil, -- active locale code
}

local function err(fn_name, msg)
  error("i18n." .. fn_name .. ": " .. msg, 3)
end

---Loads locale files. `locales` maps a locale code to a data/ JSON path:
---`{ en = "strings/en.json", es = "strings/es.json" }`. Load order (the
---array's traversal order is by code name, so declare explicit chains by
---calling load once per locale, or rely on sorted-code order for the
---fallback). Later loads fall back to earlier locales.
---@param locales table  `{ code = "data/strings/<code>.json", ... }`
function i18n.load(locales)
  if type(locales) ~= "table" then
    err("load", "arg 1 must be a table of code = data/ path, got " .. type(locales))
  end
  local codes = {}
  for code, path in pairs(locales) do
    codes[#codes + 1] = code
  end
  table.sort(codes)
  for _, code in ipairs(codes) do
    local path = locales[code]
    if type(path) ~= "string" then
      err("load", "locales[" .. tostring(code) .. "] must be a data/ path string")
    end
    local ok, result = pcall(function()
      return usagi.read_json(path)
    end)
    if not ok then
      err("load", "reading locale '" .. code .. "' from '" .. path .. "': " .. tostring(result))
    end
    if type(result) ~= "table" then
      err("load", "locale '" .. code .. "' must be a JSON object")
    end
    T.locales[code] = result
    local seen = false
    for _, existing in ipairs(T.order) do
      if existing == code then
        seen = true
        break
      end
    end
    if not seen then
      T.order[#T.order + 1] = code
    end
  end
  -- Default: first-loaded locale becomes active (explicit chain: call
  -- load in fallback order, then locale()).
  if not T.current then
    T.current = T.order[1]
  end
end

---Sets (or queries) the active locale. `nil` returns the current code;
---a code that was never loaded errors naming the loaded set.
---@param code string|nil
---@return string|nil current
function i18n.locale(code)
  if code == nil then
    return T.current
  end
  if type(code) ~= "string" then
    err("locale", "arg 1 must be a string or nil, got " .. type(code))
  end
  if not T.locales[code] then
    local loaded = table.concat(T.order, ", ")
    err("locale", "unknown locale '" .. code .. "' (loaded: " .. (loaded == "" and "nothing" or loaded) .. ")")
  end
  T.current = code
  return T.current
end

-- Resolves a dot path in one locale table; nil when any step is missing.
local function walk(tbl, key)
  local node = tbl
  for part in key:gmatch("[^.]+") do
    if type(node) ~= "table" then
      return nil
    end
    node = node[part]
    if node == nil then
      return nil
    end
  end
  return node
end

---Translates `key` (dot path) through the fallback chain, interpolating
---`{{name}}` from `vars`. Missing keys render as `[key]` (visible and
---greppable, never blank).
---@param key string  dot path, e.g. "menu.start"
---@param vars table|nil  `{ name = value, ... }` for {{name}}
---@return string text
function i18n.t(key, vars)
  if type(key) ~= "string" then
    err("t", "arg 1 must be a string key, got " .. type(key))
  end
  local value
  -- Current locale first, then the fallback chain in load order.
  local chain = {}
  if T.current then
    chain[#chain + 1] = T.current
  end
  for _, code in ipairs(T.order) do
    if code ~= T.current then
      chain[#chain + 1] = code
    end
  end
  for _, code in ipairs(chain) do
    local v = walk(T.locales[code], key)
    if type(v) == "string" then
      value = v
      break
    end
  end
  if not value then
    return "[" .. key .. "]"
  end
  if vars ~= nil and type(vars) ~= "table" then
    err("t", "arg 2 must be a table or nil, got " .. type(vars))
  end
  if vars then
    value = value:gsub("{{(%w+)}}", function(name)
      local v = vars[name]
      if v == nil then
        return "{{" .. name .. "}}"
      end
      return tostring(v)
    end)
  end
  return value
end

---The list of loaded locale codes in fallback order (debug/testing aid).
---@return table codes
function i18n.locales()
  local out = {}
  for i, code in ipairs(T.order) do
    out[i] = code
  end
  return out
end

_G.i18n = i18n
end

-- Domain registration (docs/0114). This section ships inside a
-- do...end block, so its locals are block-scoped; the block's
-- trailing _G.i18n publish is bridged into the registry here.
return {
  name = "i18n",
  install = function(S)
    S.i18n = _G.i18n
    S.__domains.i18n = _G.i18n
  end,
}
