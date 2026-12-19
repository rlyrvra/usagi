---@meta
-- meta/i18n.lua (v1.0)
-- usagi i18n API stubs for lua-language-server.
-- Declarations only; never executed.

---Locale string tables with a fallback chain (load order) and {{var}}
---interpolation. Files are data/ JSON read through usagi.read_json; the
---chunk that calls `load` re-runs on live reload, so edited strings
---refresh without F5. Missing keys render as `[key]` - visible and
---greppable, never blank.
i18n = {}

---Loads locale files: `{ code = "data/strings/<code>.json", ... }`. The
---fallback chain is load order; the first-loaded locale becomes active.
---@param locales table
function i18n.load(locales) end

---Sets (or queries with nil) the active locale. Unknown codes error
---naming the loaded set.
---@param code string|nil
---@return string|nil current
function i18n.locale(code) end

---Translates `key` (dot path like "menu.start") through the fallback
---chain, interpolating `{{name}}` from `vars`. Missing keys render as
---`[key]`.
---@param key string
---@param vars table|nil
---@return string text
function i18n.t(key, vars) end

---The loaded locale codes in fallback order (debug/testing aid).
---@return table codes
function i18n.locales() end
