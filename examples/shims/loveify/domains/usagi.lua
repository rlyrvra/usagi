-- === usagi ===

-- usagi module --------------------------------------------------------------

-- --- usagi info + quit + fullscreen ---
usagi = {}

usagi.GAME_W = 320
usagi.GAME_H = 180
usagi.SPRITE_SIZE = 16
usagi.elapsed = 0.0
-- Map Love's love.system.getOS() return values to Usagi's PLATFORM names.
-- Web is "Web" in Love.js; Usagi uses lowercased short forms.
_os = love.system.getOS()
usagi.PLATFORM =
    (_os == "OS X" and "macos")
    or (_os == "Windows" and "windows")
    or (_os == "Linux" and "linux")
    or (_os == "Web" and "web")
    or "unknown"
-- Usagi uses IS_DEV to gate debug overlays etc.; Love has no equivalent
-- dev vs. shipped distinction (you run `love .` either way), so default
-- false and let users override it themselves if their dev/release
-- builds need different code paths.
usagi.IS_RELEASE = true
usagi.IS_DEV = false

function usagi.quit()
  love.event.quit()
end

function usagi.toggle_fullscreen()
  local fs = not love.window.getFullscreen()
  love.window.setFullscreen(fs)
  return fs
end

function usagi.is_fullscreen()
  return love.window.getFullscreen()
end

-- Pause menu is dropped in the shim (engine-managed feature). These
-- two stubs are no-ops so a Usagi project that registers menu items
-- doesn't fail to load; the registered items simply never render.
function usagi.menu_item(_label, _callback)
end

function usagi.clear_menu_items()
end

-- Returns (width, height) of the rendered string. Uses the custom
-- font's per-glyph advances + line_height when font.png is loaded,
-- otherwise falls back to Love's active font metrics.
function usagi.measure_text(text)
  if custom_font_meta then
    local s = tostring(text)
    local w = 0
    local i = 1
    while i <= #s do
      local cp, next_i = utf8_iter(s, i)
      if not cp then break end
      local g = custom_font_meta.glyphs[tostring(cp)]
      if g then w = w + g.advance end
      i = next_i
    end
    return w, custom_font_meta.line_height or 0
  end
  local font = love.graphics.getFont()
  return font:getWidth(text), font:getHeight()
end

-- --- usagi JSON codec ---

-- JSON encoder + decoder ---------------------------------------------------
-- Encoder matches Usagi's strict shape rules so round-trips via save /
-- load behave identically: tables are either dense 1..n int arrays or
-- string-keyed maps, never mixed. Numbers must be finite. Other Lua
-- types (function, userdata, thread) error rather than silently
-- producing "null". Pretty-prints with 2-space indent so save files
-- diff cleanly.

function json_classify_table(t)
  local int_keys, str_count, int_max = 0, 0, 0
  for k in pairs(t) do
    local kt = type(k)
    if kt == "string" then
      str_count = str_count + 1
    elseif kt == "number" and k % 1 == 0 and k >= 1 then
      int_keys = int_keys + 1
      if k > int_max then int_max = k end
    else
      error("JSON: table key must be a string or 1..n integer; got " .. kt, 0)
    end
  end
  if int_keys > 0 and str_count > 0 then
    error("JSON: table mixes string and integer keys", 0)
  end
  if int_keys > 0 then
    if int_keys ~= int_max then
      error(string.format(
        "JSON: integer-keyed table must be dense 1..n (no gaps); got %d keys, max %d",
        int_keys, int_max), 0)
    end
    return "array", int_max
  end
  if str_count > 0 then return "map", str_count end
  return "empty", 0
end

JSON_ESCAPE = {
  ["\""] = "\\\"", ["\\"] = "\\\\",
  ["\b"] = "\\b",  ["\f"] = "\\f",
  ["\n"] = "\\n",  ["\r"] = "\\r", ["\t"] = "\\t",
}

function json_encode_string(s)
  local parts = { '"' }
  for i = 1, #s do
    local c = s:sub(i, i)
    local byte = string.byte(c)
    if JSON_ESCAPE[c] then
      parts[#parts + 1] = JSON_ESCAPE[c]
    elseif byte < 32 then
      parts[#parts + 1] = string.format("\\u%04x", byte)
    else
      parts[#parts + 1] = c
    end
  end
  parts[#parts + 1] = '"'
  return table.concat(parts)
end

-- json_encode_value  -- registry slot (assigned later)
json_encode_value = function(v, indent)
  local t = type(v)
  if v == nil then return "null" end
  if t == "boolean" then return v and "true" or "false" end
  if t == "number" then
    if v ~= v or v == math.huge or v == -math.huge then
      error("JSON: cannot encode non-finite number", 0)
    end
    if v % 1 == 0 and math.abs(v) < 1e15 then
      return string.format("%d", v)
    end
    return tostring(v)
  end
  if t == "string" then return json_encode_string(v) end
  if t == "table" then
    local shape, count = json_classify_table(v)
    if shape == "empty" then return "{}" end
    local inner = indent .. "  "
    local nl = "\n" .. inner
    local close_nl = "\n" .. indent
    if shape == "array" then
      local parts = {}
      for i = 1, count do
        parts[i] = json_encode_value(v[i], inner)
      end
      return "[" .. nl .. table.concat(parts, "," .. nl) .. close_nl .. "]"
    end
    local keys = {}
    for k in pairs(v) do keys[#keys + 1] = k end
    table.sort(keys)
    local parts = {}
    for i, k in ipairs(keys) do
      parts[i] = json_encode_string(k) .. ": " .. json_encode_value(v[k], inner)
    end
    return "{" .. nl .. table.concat(parts, "," .. nl) .. close_nl .. "}"
  end
  error("JSON: cannot encode " .. t, 0)
end

function json_encode(v)
  return json_encode_value(v, "")
end

function json_skip_ws(s, i)
  while i <= #s do
    local b = s:byte(i)
    if b == 32 or b == 9 or b == 10 or b == 13 then
      i = i + 1
    else
      return i
    end
  end
  return i
end

function json_decode_string(s, i)
  local out = {}
  i = i + 1
  while i <= #s do
    local c = s:sub(i, i)
    if c == '"' then
      return table.concat(out), i + 1
    elseif c == "\\" then
      local esc = s:sub(i + 1, i + 1)
      if esc == "n" then out[#out + 1] = "\n"
      elseif esc == "t" then out[#out + 1] = "\t"
      elseif esc == "r" then out[#out + 1] = "\r"
      elseif esc == "b" then out[#out + 1] = "\b"
      elseif esc == "f" then out[#out + 1] = "\f"
      elseif esc == "\"" then out[#out + 1] = "\""
      elseif esc == "\\" then out[#out + 1] = "\\"
      elseif esc == "/" then out[#out + 1] = "/"
      elseif esc == "u" then
        local code = tonumber(s:sub(i + 2, i + 5), 16)
        if not code then error("JSON: bad unicode escape at " .. i, 0) end
        if code < 0x80 then
          out[#out + 1] = string.char(code)
        elseif code < 0x800 then
          out[#out + 1] = string.char(
            0xC0 + math.floor(code / 64),
            0x80 + (code % 64))
        else
          out[#out + 1] = string.char(
            0xE0 + math.floor(code / 4096),
            0x80 + math.floor(code / 64) % 64,
            0x80 + (code % 64))
        end
        i = i + 4
      else
        error("JSON: bad escape \\" .. esc .. " at " .. i, 0)
      end
      i = i + 2
    else
      out[#out + 1] = c
      i = i + 1
    end
  end
  error("JSON: unterminated string", 0)
end

function json_decode_number(s, i)
  local start = i
  if s:sub(i, i) == "-" then i = i + 1 end
  while i <= #s do
    local c = s:sub(i, i)
    if c:match("[0-9.eE+%-]") then
      i = i + 1
    else
      break
    end
  end
  local n = tonumber(s:sub(start, i - 1))
  if not n then error("JSON: bad number at " .. start, 0) end
  return n, i
end

-- json_decode_value  -- registry slot (assigned later)
json_decode_value = function(s, i)
  i = json_skip_ws(s, i)
  if i > #s then error("JSON: unexpected end of input", 0) end
  local c = s:sub(i, i)
  if c == '"' then return json_decode_string(s, i) end
  if c == "{" then
    local t = {}
    i = json_skip_ws(s, i + 1)
    if s:sub(i, i) == "}" then return t, i + 1 end
    while true do
      i = json_skip_ws(s, i)
      if s:sub(i, i) ~= '"' then error("JSON: expected string key at " .. i, 0) end
      local key
      key, i = json_decode_string(s, i)
      i = json_skip_ws(s, i)
      if s:sub(i, i) ~= ":" then error("JSON: expected ':' at " .. i, 0) end
      i = i + 1
      local val
      val, i = json_decode_value(s, i)
      t[key] = val
      i = json_skip_ws(s, i)
      local nc = s:sub(i, i)
      if nc == "," then i = i + 1
      elseif nc == "}" then return t, i + 1
      else error("JSON: expected ',' or '}' at " .. i, 0) end
    end
  end
  if c == "[" then
    local t = {}
    i = json_skip_ws(s, i + 1)
    if s:sub(i, i) == "]" then return t, i + 1 end
    local idx = 1
    while true do
      local val
      val, i = json_decode_value(s, i)
      t[idx] = val
      idx = idx + 1
      i = json_skip_ws(s, i)
      local nc = s:sub(i, i)
      if nc == "," then i = i + 1
      elseif nc == "]" then return t, i + 1
      else error("JSON: expected ',' or ']' at " .. i, 0) end
    end
  end
  if c == "t" and s:sub(i, i + 3) == "true" then return true, i + 4 end
  if c == "f" and s:sub(i, i + 4) == "false" then return false, i + 5 end
  if c == "n" and s:sub(i, i + 3) == "null" then return nil, i + 4 end
  if c == "-" or c:match("[0-9]") then return json_decode_number(s, i) end
  error("JSON: unexpected character '" .. c .. "' at " .. i, 0)
end

function json_decode(s)
  local v, i = json_decode_value(s, 1)
  i = json_skip_ws(s, i)
  if i <= #s then error("JSON: trailing content after value", 0) end
  return v
end

-- Custom font loader + renderer --------------------------------------------
-- Reads Usagi's baked `font.png` (PNG atlas + zTXt JSON metadata) and
-- routes gfx.text / gfx.text_ex / usagi.measure_text through a manual
-- per-glyph blit so pixel-art fonts stay crisp. When no `font.png` is
-- present, the shim falls back to Love's default Vera Sans.

-- Iterate UTF-8 codepoints in a Lua string. Returns (codepoint,
-- next_index) or (nil) at the end. Invalid bytes yield U+FFFD and
-- advance one byte. Handles 1–4 byte sequences. Forward-declared at
-- the top of the file because usagi.measure_text uses it.
utf8_iter = function(s, i)
  if i > #s then return nil end
  local b1 = s:byte(i)
  if b1 < 0x80 then
    return b1, i + 1
  elseif b1 < 0xC0 then
    return 0xFFFD, i + 1
  elseif b1 < 0xE0 then
    local b2 = s:byte(i + 1) or 0
    return (b1 - 0xC0) * 64 + (b2 - 0x80), i + 2
  elseif b1 < 0xF0 then
    local b2 = s:byte(i + 1) or 0
    local b3 = s:byte(i + 2) or 0
    return (b1 - 0xE0) * 4096 + (b2 - 0x80) * 64 + (b3 - 0x80), i + 3
  else
    local b2 = s:byte(i + 1) or 0
    local b3 = s:byte(i + 2) or 0
    local b4 = s:byte(i + 3) or 0
    return (b1 - 0xF0) * 262144 + (b2 - 0x80) * 4096
        + (b3 - 0x80) * 64 + (b4 - 0x80), i + 4
  end
end

-- Read a 4-byte big-endian unsigned int from a string at position i.
function read_u32_be(s, i)
  local b1, b2, b3, b4 = s:byte(i, i + 3)
  return b1 * 16777216 + b2 * 65536 + b3 * 256 + b4
end

-- Walk a PNG byte stream looking for a zTXt chunk whose keyword
-- matches. Returns the decompressed payload as a string, or nil if not
-- found / malformed. PNG layout: 8-byte signature, then repeated
-- chunks of (4-byte length, 4-byte type, length bytes data, 4-byte CRC).
function extract_ztxt(bytes, keyword)
  if #bytes < 8 or bytes:sub(1, 8) ~= "\137PNG\r\n\26\n" then
    return nil
  end
  local pos = 9
  while pos + 7 <= #bytes do
    local length = read_u32_be(bytes, pos)
    local chunk_type = bytes:sub(pos + 4, pos + 7)
    local data_start = pos + 8
    local data_end = data_start + length - 1
    if chunk_type == "zTXt" and data_end <= #bytes then
      local chunk_data = bytes:sub(data_start, data_end)
      local nul = chunk_data:find("\0", 1, true)
      if nul then
        local kw = chunk_data:sub(1, nul - 1)
        if kw == keyword then
          -- After \0 is a single compression method byte (usually 0 =
          -- deflate), then the zlib stream.
          local compressed = chunk_data:sub(nul + 2)
          local ok, result = pcall(love.data.decompress, "string", "zlib", compressed)
          if ok and type(result) == "string" then
            return result
          end
        end
      end
    end
    pos = data_end + 5
  end
  return nil
end

function load_custom_font()
  if not love.filesystem.getInfo("font.png") then return end
  local bytes = love.filesystem.read("font.png")
  if not bytes then return end
  local json_str = extract_ztxt(bytes, "usagi-font")
  if not json_str then return end
  local ok, meta = pcall(json_decode, json_str)
  if not ok or type(meta) ~= "table" or type(meta.glyphs) ~= "table" then
    return
  end
  custom_font_meta = meta
  custom_font_image = love.graphics.newImage("font.png")
  custom_font_image:setFilter("nearest", "nearest")
end

function quad_for_cp(cp)
  local cached = custom_font_quads[cp]
  if cached then return cached end
  local g = custom_font_meta and custom_font_meta.glyphs[tostring(cp)]
  if not g or g.w == 0 then return nil end
  local q = love.graphics.newQuad(g.x, g.y, g.w, g.h,
    custom_font_image:getWidth(), custom_font_image:getHeight())
  custom_font_quads[cp] = q
  return q
end

-- Forward-declared at the top of the file; assigning the body here.
function measure_custom(text, spacing)
  local w, n = 0, 0
  local i = 1
  while i <= #text do
    local cp, next_i = utf8_iter(text, i)
    if not cp then break end
    local g = custom_font_meta.glyphs[tostring(cp)]
    if g then w = w + g.advance; n = n + 1 end
    i = next_i
  end
  if n > 1 then w = w + spacing * (n - 1) end
  return w, custom_font_meta.line_height or 0
end

-- Rotation pivots on the measured box center, matching gfx.text_ex:
-- (x, y) stays the visual top-left at rotation 0.
draw_text_custom = function(text, x, y, scale_, rotation, c, alpha, spacing)
  spacing = spacing or 0
  scale_ = scale_ or 1
  local w, h = measure_custom(text, spacing)
  set_color(c, alpha)
  love.graphics.push()
  love.graphics.translate(snap(x + w * scale_ / 2), snap(y + h * scale_ / 2))
  if rotation and rotation ~= 0 then love.graphics.rotate(rotation) end
  love.graphics.scale(scale_, scale_)
  local pen_x, pen_y = -w / 2, -h / 2
  local i = 1
  while i <= #text do
    local cp, next_i = utf8_iter(text, i)
    if not cp then break end
    local g = custom_font_meta.glyphs[tostring(cp)]
    if g then
      if g.w > 0 then
        local q = quad_for_cp(cp)
        if q then
          love.graphics.draw(custom_font_image, q, snap(pen_x + g.ox), snap(pen_y + g.oy))
        end
      end
      pen_x = pen_x + g.advance + spacing
    end
    i = next_i
  end
  love.graphics.pop()
end

-- Reject paths that would escape the data/ prefix: absolute, backslashes,
-- or `..` segments. Mirrors Usagi's vfs::safe_rel_path.
function safe_rel_path(path, fn_name)
  if path:sub(1, 1) == "/" then
    error(fn_name .. ": absolute paths not allowed", 2)
  end
  if path:find("\\") then
    error(fn_name .. ": use forward slashes (no \\)", 2)
  end
  if path:find("%.%.") then
    error(fn_name .. ": '..' segments not allowed", 2)
  end
  return path
end

function usagi.to_json(t)
  return json_encode(t)
end

function usagi.read_json(path)
  safe_rel_path(path, "usagi.read_json")
  local full = "data/" .. path
  local data, err = love.filesystem.read(full)
  if not data then
    error("usagi.read_json: " .. full .. " not found", 2)
  end
  return json_decode(data)
end

function usagi.read_text(path)
  safe_rel_path(path, "usagi.read_text")
  local full = "data/" .. path
  local data, err = love.filesystem.read(full)
  if not data then
    error("usagi.read_text: " .. full .. " not found", 2)
  end
  return data
end

-- The writers (docs/0108 E2.2) refuse here on purpose: the engine only
-- honors them on the disk-backed vfs (dev runs), and a LOVE host cannot
-- write into a game's source dir either — love.filesystem.write lands in
-- the save identity, not the project `data/`, so a "working" write would
-- silently diverge from what the engine (and read_json above) read back.
-- Refusing loudly keeps shim parity honest: the API exists, the contract
-- (dev-only) is enforced, and a game that needs player data uses
-- usagi.save, which the shim implements below.
function usagi.write_json(path, t)
  safe_rel_path(path, "usagi.write_json")
  error("usagi.write_json: data writes are dev-only and unsupported under the loveify shim (LOVE source dirs are read-only; use usagi.save for player data)", 2)
end

function usagi.write_text(path, s)
  safe_rel_path(path, "usagi.write_text")
  error("usagi.write_text: data writes are dev-only and unsupported under the loveify shim (LOVE source dirs are read-only; use usagi.save for player data)", 2)
end

-- --- usagi save / load / read ---

-- save.json lives in the per-game identity dir. love.filesystem.write
-- handles the directory creation. setIdentity (called from love.load
-- when the game_id config is set) is what makes the path game-specific.
SAVE_FILE = "save.json"

-- Slot names match the engine's [a-z0-9_-]{1,32} rule; slots write
-- save-<slot>.json next to the base save so one scan lists them.
function check_slot(slot)
  if slot == nil or slot == "" then return nil end
  if type(slot) ~= "string" or #slot > 32 then
    error("usagi.save: slot must match [a-z0-9_-]{1,32}", 3)
  end
  if not slot:match("^[a-z0-9_%-]+$") then
    error("usagi.save: slot must match [a-z0-9_-]{1,32}", 3)
  end
  return slot
end

function usagi.save(t, slot)
  local s = json_encode(t)
  local suffix = check_slot(slot) and ("-" .. slot) or ""
  local ok, err = love.filesystem.write("save" .. suffix .. ".json", s)
  if not ok then error("usagi.save: " .. tostring(err), 2) end
end

function usagi.load(slot)
  local suffix = check_slot(slot) and ("-" .. slot) or ""
  local name = "save" .. suffix .. ".json"
  if not love.filesystem.getInfo(name) then return nil end
  local data = love.filesystem.read(name)
  if not data then return nil end
  return json_decode(data)
end

function usagi.save_slots()
  local out = {}
  for _, name in ipairs(love.filesystem.getDirectoryItems("")) do
    -- save-<slot>.json where slot is [a-z0-9_-]{1,32} (the engine rule).
    local slot = name:match("^save%-([a-z0-9_%-]+)%.json$")
    if slot then
      out[#out + 1] = slot
    end
  end
  table.sort(out)
  return out
end

function usagi.save_delete(slot)
  local suffix = check_slot(slot) and ("-" .. slot) or ""
  love.filesystem.remove("save" .. suffix .. ".json")
end

-- --- usagi dump ---

-- usagi.dump — pretty-print any Lua value to a string. Ported from
-- runtime/usagi.lua; pure Lua, identical output to Usagi.
function format_key(k)
  if type(k) == "string" and k:match("^[%a_][%w_]*$") then
    return k
  end
  return "[" .. tostring(k) .. "]"
end

function is_array_like(t)
  local n = 0
  for _ in pairs(t) do n = n + 1 end
  for i = 1, n do
    if t[i] == nil then return false, n end
  end
  return true, n
end

function dump_value(v, indent, seen)
  local t = type(v)
  if t == "nil" then return "nil" end
  if t == "boolean" or t == "number" then return tostring(v) end
  if t == "string" then return string.format("%q", v) end
  if t == "function" then return "<function>" end
  if t == "userdata" then return "<userdata>" end
  if t == "thread" then return "<thread>" end
  if t == "table" then
    if seen[v] then return "<cycle>" end
    seen[v] = true
    local is_arr, n = is_array_like(v)
    if n == 0 then
      seen[v] = nil
      return "{}"
    end
    local indent2 = indent .. "  "
    local parts = {}
    if is_arr then
      for i = 1, n do
        parts[#parts + 1] = indent2 .. dump_value(v[i], indent2, seen)
      end
    else
      local keys = {}
      for k in pairs(v) do keys[#keys + 1] = k end
      table.sort(keys, function(a, b) return tostring(a) < tostring(b) end)
      for _, k in ipairs(keys) do
        parts[#parts + 1] = indent2 .. format_key(k) .. " = " .. dump_value(v[k], indent2, seen)
      end
    end
    seen[v] = nil
    return "{\n" .. table.concat(parts, ",\n") .. ",\n" .. indent .. "}"
  end
  return "<" .. t .. ">"
end

function usagi.dump(v)
  return dump_value(v, "", {})
end

-- --- usagi console (registry only on Love) ---

-- usagi.console_cmd(name, state_key) registers a console command in the
-- engine's REPL (docs/0003 P2.4). Love has no console UI, so the shim
-- keeps the registry (same validation: non-empty, space-free, letter-led
-- name; string state keys) so ported code runs, and the commands simply
-- never fire. usagi.dump stays the debug path on Love.
console_commands = {}

function usagi.console_cmd(name, state_key)
  if type(name) ~= "string" or name == ""
    or not name:match("^%a[%w]*$") or name:find(" ") then
    error("usagi.console_cmd: name must be non-empty, space-free, letter-led", 2)
  end
  if type(state_key) ~= "string" then
    error("usagi.console_cmd: state_key must be a string", 2)
  end
  console_commands[name] = state_key
  return true
end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "usagi",
  install = function(S)
    S.usagi = usagi
    S.__domains.usagi = usagi
  end,
}
