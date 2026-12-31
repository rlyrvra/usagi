// web-js/src/boot.js (v1.1)
// The VM boot sequence — mirrors src/core/api/mod.rs setup_api in order:
// tables + constants first, then the runtime pure-Lua modules in tick order
// (each module's returned table is assigned to its global, exactly like the
// engine's eval-and-set), then the camera native half, the evolved lazy
// proxy, the VFS require searcher, then main.lua. Runtime modules are
// fetched verbatim from the engine repo (server.mjs serves /runtime-lua/).
import { preprocess } from "./preprocess.js";

const RUNTIME_MODULES = [
  "usagi", // returns the dump fn -> usagi.dump
  "util",
  "tick", // __usagi_tick seam
  "timer",
  "tween",
  "anim",
  "physics",
  "camera", // public half; native_* installed after
  "spatial",
  "rng",
  "tile",
  "nav",
  "draw",
  "preload",
  "i18n",
];
const RUNTIME_GLOBAL_NAMES = {
  usagi: "__rt_usagi_dump",
  util: "util",
  tick: "__usagi_tick",
  timer: "timer",
  tween: "tween",
  anim: "anim",
  physics: "physics",
  camera: "camera",
  spatial: "spatial",
  rng: "rng",
  tile: "tile",
  nav: "nav",
  draw: "draw",
  preload: "preload",
  i18n: "i18n",
};

export async function fetchRuntimeModules(fetchText) {
  const out = new Map();
  for (const name of RUNTIME_MODULES) {
    const src = await fetchText("/runtime-lua/" + name + ".lua");
    if (src == null) throw new Error("runtime module missing: " + name + ".lua");
    out.set(name, src);
  }
  const evolved = await fetchText("/runtime-lua/evolved.lua");
  out.set("evolved", evolved);
  return out;
}

// The boot chunk: build the game-facing tables from the __impl tables the
// JS side installed, then eval the runtime modules in engine order.
const BOOT_CHUNK = `
-- web-js boot chunk (mirrors setup_api)
-- The web VM is a THIRD flavor: no JIT. Provide the no-op surface so
-- LuaJIT-tuned game code degrades gracefully instead of crashing on the
-- first jit.off() (the engine's lua55 flavor has the same gap; games are
-- expected to guard with 'if jit then' (the flagship misses one spot).
if not jit then
  jit = {
    off = function() end,
    on = function() end,
    status = function() return false end,
    opt = { start = function() end },
    attach = function() end,
    detach = function() end,
    flush = function() end,
  }
  -- LuaJIT-tuned games require("jit.opt"): resolve it from the shim
  package = package or { loaded = {}, preload = {} }
  package.preload["jit.opt"] = function() return jit.opt end
end
-- 5.1 globals LuaJIT-tuned code still references bare (Lua 5.4 removed the
-- global unpack; the game's lib/compat handles the rest once it loads)
if not unpack then
  unpack = table.unpack
end
-- The JS impl tables arrive as js_proxy userdata; their member lists ride
-- alongside as JS arrays. Building the real Lua tables by KEY (never pairs
-- over a proxy) keeps every game-facing table pairs()-safe.
gfx = {}
for i = 1, #__gfx_keys do
  local k = __gfx_keys[i]
  gfx[k] = __gfx_impl[k]
end
for i = 1, #__gfx_const_keys do
  local k = __gfx_const_keys[i]
  gfx[k] = __gfx_constants[k]
end

-- the buffer natives ride flat globals the shim + unwrap wrappers share
gfx_buffer_put = gfx.buffer_put
gfx_buffer_pack = gfx.buffer_pack
local buffer_mt = {
  __index = function(buf, k)
    if k == "put" then
      return function(b, slot, x, y) return gfx_buffer_put(b, slot, x, y) end
    elseif k == "pack" then
      return function(b, blob) return gfx_buffer_pack(b, blob) end
    elseif k == "addr" then
      return function(b) return gfx.buffer_addr(b) end
    elseif k == "free" then
      return function(b) return gfx_buffer_free(b) end
    end
    return nil
  end,
}
local raw_buffer = gfx.buffer
gfx.buffer = function(cap)
  local b = raw_buffer(cap)
  return setmetatable({ handle = b }, buffer_mt)
end
local function unwrap(fn)
  return function(first, ...)
    if type(first) == "table" and rawget(first, "handle") ~= nil then
      first = first.handle
    end
    return fn(first, ...)
  end
end
gfx.buffer_addr = unwrap(gfx.buffer_addr)
gfx.buffer_put = unwrap(gfx_buffer_put)
gfx.buffer_pack = unwrap(gfx_buffer_pack)
gfx.buffer_free = unwrap(gfx.buffer_free)
gfx_buffer_free = gfx.buffer_free
gfx.sspr_batch_buf = unwrap(gfx.sspr_batch_buf)
gfx.img_sspr_batch_buf = unwrap(gfx.img_sspr_batch_buf)
gfx.gpu_pxs_draw = unwrap(gfx.gpu_pxs_draw)
gfx.gpu_sspr_draw = unwrap(gfx.gpu_sspr_draw)

input = {}
for i = 1, #__input_keys do
  local k = __input_keys[i]
  input[k] = __input_impl[k]
end
for i = 1, #__input_const_keys do
  local k = __input_const_keys[i]
  input[k] = __input_constants[k]
end
for i = 1, #__key_keys do
  local k = __key_keys[i]
  input[k] = __key_table[k]
end

usagi = {
  GAME_W = __game_w,
  GAME_H = __game_h,
  SPRITE_SIZE = __sprite_size,
  PLATFORM = "web",
  IS_DEV = __is_dev,
  IS_RELEASE = not __is_dev,
  elapsed = 0.0,
}
for i = 1, #__usagi_keys do
  local k = __usagi_keys[i]
  usagi[k] = __usagi_impl[k]
end

effect = {}
for i = 1, #__effect_keys do
  local k = __effect_keys[i]
  effect[k] = __effect_impl[k]
end

sfx = {}
for i = 1, #__sfx_keys do
  local k = __sfx_keys[i]
  sfx[k] = __sfx_impl[k]
end
music = {}
for i = 1, #__music_keys do
  local k = __music_keys[i]
  music[k] = __music_impl[k]
end

-- the pure-Lua JSON module: real tables for configs + saves (proxy-safe)
local __json = assert(load(__lua_json_source, "=web-js/lua_json.lua"))()
local raw_read_json = usagi.read_json
usagi.read_json = function(path)
  local text, err = raw_read_json(path)
  if text == nil then return nil, err end
  local t, perr = __json.decode(text)
  if t == nil and perr then return nil, "usagi.read_json: " .. tostring(perr) end
  return t, err
end
local raw_load = usagi.load
usagi.load = function(slot)
  local text, err = raw_load(slot)
  if text == nil then return nil, err end
  local t, perr = __json.decode(text)
  if t == nil and perr then return nil, "usagi.load: " .. tostring(perr) end
  return t, err
end
usagi.to_json = function(t) return __json.encode(t) end
local raw_write_json = usagi.write_json
usagi.write_json = function(path, t)
  return raw_write_json(path, __json.encode(t))
end

-- runtime modules: load + capture each module's returned table into its
-- global, exactly like setup_api's eval-and-set.
local __rt = __runtime_sources
local __names = __runtime_names
local __order = __runtime_order
for i = 1, #__order do
  local name = __order[i]
  local src = __rt[name]
  local chunk, err = load(src, "=usagi/" .. name .. ".lua")
  if not chunk then error("runtime module " .. name .. " failed to compile: " .. tostring(err), 0) end
  local mod = chunk()
  if name == "usagi" then
    usagi.dump = mod
  else
    local gname = __names[name]
    if gname then _G[gname] = mod end
  end
end
`;

const CAMERA_NATIVES = `
camera.native_set = function(x, y) __camera_impl.native_set(x, y) end
camera.native_push = function() __camera_impl.native_push() end
camera.native_pop = function() __camera_impl.native_pop() end
camera.native_offset = function() return __camera_impl.native_offset() end
camera.native_set_zoom = function(z) __camera_impl.native_set_zoom(z) end
camera.native_zoom = function() return __camera_impl.native_zoom() end
`;

const EVOLVED_CHUNK = `
local proxy = setmetatable({}, {
  __index = function(t, key)
    local real = load_real_evolved()
    local v = real[key]
    t[key] = v
    return v
  end,
})
function load_real_evolved()
  if __evolved_real then return __evolved_real end
  local chunk = assert(load(__evolved_source, "=usagi/evolved.lua"))
  __evolved_real = chunk()
  evolved = __evolved_real
  return __evolved_real
end
evolved = proxy
`;

const SEARCHER_CHUNK = `
package = package or { loaded = {}, preload = {} }
package.loaded = package.loaded or {}
local function searcher(name)
  -- module_candidates (safe_path.rs): {name}.lua then {name}/init.lua
  local src = __read_project_module(name)
  local chunk_name = tostring(name) .. ".lua"
  if not src then
    src = __read_project_module(name .. ".init")
    chunk_name = tostring(name) .. "/init.lua"
  end
  if not src then
    return "\\n\\tno module '" .. name .. "' in usagi vfs"
  end
  local chunk, err = load(src, "@" .. chunk_name)
  if not chunk then
    local msg = "error loading module '" .. tostring(name) .. "':\\n  " .. tostring(err)
    return function() error(msg, 0) end, chunk_name
  end
  return chunk, chunk_name
end
local preload_searcher = (package.searchers and package.searchers[1])
  or (package.loaders and package.loaders[1])
local new_searchers = { preload_searcher, searcher }
if package.searchers then
  package.searchers = new_searchers
elseif package.loaders then
  package.loaders = new_searchers
else
  package.searchers = new_searchers
end
`;

const INIT_CHUNK = `
local ok, err = xpcall(_init, function(e) return debug.traceback(tostring(e), 2) end)
if not ok then __on_lua_error("_init", err) end
`;

export async function boot(ctx) {
  const { lua, runtimeModules, projectModules, mainSource, moduleSources } = ctx;

  // 1. source tables for the runtime modules + the boot chunk
  const rtSources = {};
  for (const name of RUNTIME_MODULES) rtSources[name] = runtimeModules.get(name);
  lua.global.set("__runtime_sources", rtSources);
  lua.global.set("__runtime_names", RUNTIME_GLOBAL_NAMES);
  lua.global.set("__runtime_order", RUNTIME_MODULES);
  lua.global.set("__evolved_source", runtimeModules.get("evolved"));
  lua.global.set("__lua_json_source", ctx.luaJsonSource);
  await lua.doString(BOOT_CHUNK, "=usagi/boot.lua");

  // 2. camera native half
  await lua.doString(CAMERA_NATIVES, "=usagi/camera_natives.lua");

  // 3. evolved lazy proxy
  await lua.doString(EVOLVED_CHUNK, "=usagi/evolved_proxy.lua");

  // 4. require searcher + the JS module reader
  lua.global.set("__read_project_module", (name) => {
    const src = moduleSources.get(String(name));
    return src == null ? undefined : src; // never null across the bridge
  });
  await lua.doString(SEARCHER_CHUNK, "=usagi/require_searcher.lua");

  // 5. main.lua (preprocessed)
  await lua.doString(mainSource, "@main.lua");

  // 6. _init through pcall
  await lua.doString(INIT_CHUNK, "=usagi/init.lua");

  void projectModules;
  void preprocess;
}
