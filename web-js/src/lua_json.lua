-- web-js/src/lua_json.lua (v1.1)
-- A compact, correct JSON decoder for the web-js target. The natives hand
-- usagi.read_json a JSON TEXT; this parses it into REAL Lua tables so the
-- game can pairs() over configs (the wasmoon object bridge exposes JS
-- objects as js_proxy userdata, which pairs cannot walk).
-- Internal failures raise; decode returns (value, nil) or (nil, err).
local M = {}

local parse_value -- forward

local function skip_ws(s, i)
  while i <= #s do
    local c = s:byte(i)
    if c == 32 or c == 9 or c == 10 or c == 13 then
      i = i + 1
    else
      break
    end
  end
  return i
end

local function parse_string(s, i)
  -- s:byte(i) == '"'
  i = i + 1
  local buf = {}
  while i <= #s do
    local c = s:sub(i, i)
    if c == '"' then
      return table.concat(buf), i + 1
    elseif c == "\\" then
      local e = s:sub(i + 1, i + 1)
      if e == '"' then
        buf[#buf + 1] = '"'
        i = i + 2
      elseif e == "\\" then
        buf[#buf + 1] = "\\"
        i = i + 2
      elseif e == "/" then
        buf[#buf + 1] = "/"
        i = i + 2
      elseif e == "b" then
        buf[#buf + 1] = "\b"
        i = i + 2
      elseif e == "f" then
        buf[#buf + 1] = "\f"
        i = i + 2
      elseif e == "n" then
        buf[#buf + 1] = "\n"
        i = i + 2
      elseif e == "r" then
        buf[#buf + 1] = "\r"
        i = i + 2
      elseif e == "t" then
        buf[#buf + 1] = "\t"
        i = i + 2
      elseif e == "u" then
        local hex = s:sub(i + 2, i + 5)
        local cp = tonumber(hex, 16)
        if not cp then
          error("bad \\u escape at " .. i, 0)
        end
        i = i + 6
        -- surrogate pair
        if cp >= 0xD800 and cp <= 0xDBFF and s:sub(i, i + 1) == "\\u" then
          local lo = tonumber(s:sub(i + 2, i + 5), 16)
          if lo and lo >= 0xDC00 and lo <= 0xDFFF then
            cp = 0x10000 + (cp - 0xD800) * 0x400 + (lo - 0xDC00)
            i = i + 6
          end
        end
        buf[#buf + 1] = utf8 and utf8.char(cp) or string.char(cp % 256)
      else
        error("bad escape '\\" .. e .. "' at " .. i, 0)
      end
    else
      buf[#buf + 1] = c
      i = i + 1
    end
  end
  error("unterminated string", 0)
end

local function parse_number(s, i)
  local j = i
  while j <= #s do
    local c = s:sub(j, j)
    if c == "-" or c == "+" or c == "." or (c >= "0" and c <= "9")
      or c == "e" or c == "E" then
      j = j + 1
    else
      break
    end
  end
  local text = s:sub(i, j - 1)
  local n = tonumber(text)
  if n == nil then
    error("bad number '" .. text .. "' at " .. i, 0)
  end
  return n, j
end

-- returns (value, next_index); raises on malformed input
parse_value = function(s, i)
  i = skip_ws(s, i)
  if i > #s then
    error("unexpected end", 0)
  end
  local c = s:sub(i, i)
  if c == "{" then
    local obj = {}
    i = skip_ws(s, i + 1)
    if s:sub(i, i) == "}" then
      return obj, i + 1
    end
    while true do
      i = skip_ws(s, i)
      if s:sub(i, i) ~= '"' then
        error("expected key string at " .. i, 0)
      end
      local key
      key, i = parse_string(s, i)
      i = skip_ws(s, i)
      if s:sub(i, i) ~= ":" then
        error("expected ':' at " .. i, 0)
      end
      local v
      v, i = parse_value(s, i + 1)
      obj[key] = v
      i = skip_ws(s, i)
      local d = s:sub(i, i)
      if d == "," then
        i = i + 1
      elseif d == "}" then
        return obj, i + 1
      else
        error("expected ',' or '}' at " .. i, 0)
      end
    end
  elseif c == "[" then
    local arr = {}
    i = skip_ws(s, i + 1)
    if s:sub(i, i) == "]" then
      return arr, i + 1
    end
    local n = 0
    while true do
      local v
      v, i = parse_value(s, i)
      n = n + 1
      arr[n] = v
      i = skip_ws(s, i)
      local d = s:sub(i, i)
      if d == "," then
        i = i + 1
      elseif d == "]" then
        return arr, i + 1
      else
        error("expected ',' or ']' at " .. i, 0)
      end
    end
  elseif c == '"' then
    return parse_string(s, i)
  elseif s:sub(i, i + 3) == "true" then
    return true, i + 4
  elseif s:sub(i, i + 4) == "false" then
    return false, i + 5
  elseif s:sub(i, i + 3) == "null" then
    return nil, i + 4
  elseif c == "-" or (c >= "0" and c <= "9") then
    return parse_number(s, i)
  else
    error("unexpected char '" .. c .. "' at " .. i, 0)
  end
end

function M.decode(text)
  if type(text) ~= "string" then
    return nil, "json: text expected"
  end
  local ok, v, i = pcall(parse_value, text, 1)
  if not ok then
    return nil, "json: " .. tostring(v)
  end
  i = skip_ws(text, i)
  if i <= #text then
    return nil, "json: trailing content at " .. i
  end
  return v, nil
end

-- encoder (usagi.to_json / write_json): numbers, strings, booleans, nil,
-- arrays, tables. Functions/userdata render as null.
function M.encode(v)
  local t = type(v)
  if v == nil or t == "function" or t == "userdata" or t == "thread" then
    return "null"
  end
  if t == "boolean" then
    return v and "true" or "false"
  end
  if t == "number" then
    if v ~= v or v == math.huge or v == -math.huge then
      return "null"
    end
    if v == math.floor(v) and math.abs(v) < 2 ^ 53 then
      return string.format("%d", v)
    end
    return string.format("%.14g", v)
  end
  if t == "string" then
    local out = v:gsub('[%c"\\]', function(ch)
      if ch == '"' then
        return '\\"'
      elseif ch == "\\" then
        return "\\\\"
      elseif ch == "\n" then
        return "\\n"
      elseif ch == "\r" then
        return "\\r"
      elseif ch == "\t" then
        return "\\t"
      else
        return string.format("\\u%04x", ch:byte())
      end
    end)
    return '"' .. out .. '"'
  end
  if t == "table" then
    -- array when the keys are exactly 1..n
    local n = 0
    for k, _ in pairs(v) do
      n = n + 1
      if type(k) ~= "number" or k ~= n then
        n = -1
        break
      end
    end
    if n > 0 then
      local parts = {}
      for i = 1, n do
        parts[i] = M.encode(v[i])
      end
      return "[" .. table.concat(parts, ",") .. "]"
    end
    local parts = {}
    for k, val in pairs(v) do
      parts[#parts + 1] = M.encode(tostring(k)) .. ":" .. M.encode(val)
    end
    return "{" .. table.concat(parts, ",") .. "}"
  end
  return "null"
end

return M
