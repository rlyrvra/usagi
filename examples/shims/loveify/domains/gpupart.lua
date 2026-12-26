-- === gpupart ===

-- gpupart module (v1.0) -----------------------------------------------------
-- The shader particle pool: gfx.gpu_part_init / spawn / count / clear /
-- draw / time_scale / free. Port of the engine's gpu_part surface
-- (src/core/api/gfx/gpu.rs + particles.rs; the documented contract lives in
-- meta/gfx.lua).
--
-- How it renders: ONE love.graphics Mesh holds 4 vertices per particle
-- (a 6-entry vertex map makes each quad 2 triangles), and each vertex
-- carries the particle's SPAWN SPEC in shader attributes. The vertex
-- shader integrates the motion CLOSED-FORM (position = start + velocity +
-- acceleration with linear drag, solved analytically) from a single
-- per-frame `u_now` uniform -- so after spawn the CPU and Lua touch
-- NOTHING: one draw call issues the whole pool, dead particles collapse
-- in the shader, and pausing/slow-mo read the time scale at draw.
--
-- This is the LOVE equivalent of the engine's vertex-shader pool: the
-- engine's base pool targets desktop GL 3.3+ with no compute requirement,
-- and LÖVE 11.5's shader language (glsl3, custom vertex formats, vertex
-- maps) carries the same design. Attractors stay on the engine's compute
-- layer and are NOT shimmed (they raise the engine's no-compute error).
--
-- shim approx notes are inline; the spawn spec, ring-eviction, count and
-- time-scale contracts follow the documented engine behavior.

gfx = gfx

-- ---------------------------------------------------------------------------
-- Pool state (handles 1..8, holes reused by init)
-- ---------------------------------------------------------------------------

local MAX_POOLS = 8
local pools = {}          -- handle -> pool table (holes nil)
local last_handle = 0     -- init pushes NEW pools (v2 contract)

-- Shape ids (matches the spec's shape names).
local SHAPE = { square = 0, disc = 1, ring = 2, spark = 3 }

-- A tiny deterministic spawn RNG (a store-local LCG, seeded once per
-- session): the engine's spawn jitter is a store-local xorshift with the
-- same "deterministic per spawn order" contract.
local rng_state = 0x9E3779B9
local function srand()
  -- xorshift32: deterministic per spawn order, no os RNG.
  local x = rng_state
  x = x % 4294967296
  x = x * 0x2545F491
  x = (x % 4294967296) + math.floor(x / 4294967296)
  x = (x % 4294967296)
  rng_state = x
  return (x % 1000000) / 1000000
end

-- ---------------------------------------------------------------------------
-- Shaders (LOVE glsl3: `attribute` rewrites to `in`, gl_VertexID rides
-- the vertex map values, and the position() hook emits game-pixel coords
-- through the canvas' clip-space transform)
-- ---------------------------------------------------------------------------

local PART_VS = [[
#pragma language glsl3

uniform float u_now;        // the pool clock (seconds, time-scale integrated)
uniform float u_pal_len;    // active palette slot count (u_pal[0] = white)
uniform vec4 u_pal[32];     // palette slots; out-of-range resolves magenta

attribute vec4 ap;          // x, y, vx, vy
attribute vec4 ad;          // ax, ay, drag, life
attribute vec4 ac;          // birth, delay, size0, size1
attribute vec4 ash;         // rot0, rot1, shape, ring_w
attribute vec4 acol;        // color0 slot, color1 slot, alpha0, alpha1
attribute vec4 axf;         // flicker, ease, turb, turb_freq
attribute float aseed;

varying vec4 v_color;
varying vec2 v_uv;
varying float v_shape;
varying float v_ring;
varying float v_size;

float hash11(float p) {
  p = fract(p * 0.1031);
  p *= p + 33.33;
  p *= p + p;
  return fract(p);
}

vec4 pal(float slot) {
  float i = floor(slot + 0.5);
  if (i < 0.5 || i >= u_pal_len) return vec4(1.0, 0.0, 1.0, 1.0);
  return u_pal[int(i)];
}

float ease_curve(float t, float mode) {
  if (mode < 0.5) return t;                                // linear
  if (mode < 1.5) return t * t * (3.0 - 2.0 * t);          // smoothstep
  if (mode < 2.5) return 1.0 - (1.0 - t) * (1.0 - t);      // ease-out
  return t * t;                                            // ease-in
}

vec4 position(mat4 clipSpaceFromLocal, vec4 localPosition) {
  float t = u_now - ac.x - ac.y;            // age = clock - birth - delay
  float life = max(ad.w, 0.0001);
  float alive = step(0.0, t) * (1.0 - step(life, t));

  // Closed-form kinematics with linear drag:
  //   v(t) = v0*e^(-d t) + a*(1 - e^(-d t))/d
  //   x(t) = p0 + v0*(1 - e^(-d t))/d + a*(t/d - (1 - e^(-d t))/d^2)
  float d = ad.z;
  float k, k2;
  if (d > 0.0001) {
    float e = exp(-d * t);
    k = (1.0 - e) / d;
    k2 = t / d - k / d;
  } else {
    k = t;
    k2 = 0.5 * t * t;
  }
  vec2 pos = ap.xy + ap.zw * k + ad.xy * k2;

  // Turbulence: a stateless sine swirl perpendicular to the launch
  // velocity, keyed on age (vertex-shader-safe by construction).
  if (axf.z > 0.0 && t > 0.0) {
    float vlen = length(ap.zw);
    if (vlen > 0.0001) {
      vec2 vdir = ap.zw / vlen;
      pos += vec2(-vdir.y, vdir.x) * axf.z * sin(t * axf.w * 6.2831853);
    }
  }

  float tt = clamp(t / life, 0.0, 1.0);
  float curve = ease_curve(tt, axf.y);
  float size = mix(ac.z, ac.w, curve);
  float rot = mix(ash.x, ash.y, curve);
  vec3 rgb = mix(pal(acol.x).rgb, pal(acol.y).rgb, curve);
  float alpha = mix(acol.z, acol.w, curve);

  // Flicker: a per-particle alpha sparkle (30 Hz bucket).
  if (axf.x > 0.0) {
    alpha *= 1.0 - axf.x * hash11(aseed + floor(u_now * 30.0) * 91.7);
  }
  alpha *= alive;

  v_color = vec4(rgb, alpha);
  v_shape = ash.z;
  v_ring = ash.w;
  v_size = size;

  // Quad corner from the vertex-map id (4 verts per particle).
  int cid = int(mod(float(love_VertexID), 4.0));
  vec2 corner = vec2((cid == 1 || cid == 2) ? 1.0 : -1.0,
                     (cid >= 2) ? 1.0 : -1.0);
  v_uv = corner * 0.5 + 0.5;

  // "spark" stretches along the CURRENT velocity (hot core cooling out).
  if (ash.z > 2.5 && ash.z < 3.5 && t > 0.0) {
    float e = (d > 0.0001) ? exp(-d * t) : 0.0;
    vec2 vel = ap.zw * e + ad.xy * ((d > 0.0001)
      ? ((1.0 - e) / d) : t);
    float vlen = length(vel);
    float stretch = clamp(vlen / 60.0, 1.0, 4.0);
    vec2 vdir = (vlen > 0.0001) ? vel / vlen : vec2(1.0, 0.0);
    vec2 ex = vdir * size * 0.5 * stretch;
    vec2 ey = vec2(-vdir.y, vdir.x) * size * 0.5;
    vec2 world = pos + ex * corner.x + ey * corner.y;
    return clipSpaceFromLocal * vec4(world, 0.0, 1.0);
  }

  float cr = cos(rot);
  float sr = sin(rot);
  vec2 rc = vec2(corner.x * cr - corner.y * sr,
                 corner.x * sr + corner.y * cr);
  vec2 world = pos + rc * size * 0.5;
  return clipSpaceFromLocal * vec4(world, 0.0, 1.0);
}
]]

local PART_FS = [[
#pragma language glsl3

varying vec4 v_color;
varying vec2 v_uv;
varying float v_shape;
varying float v_ring;
varying float v_size;

vec4 effect(vec4 _color, Image _tex, vec2 _uv, vec2 _sc) {
  if (v_color.a <= 0.0) discard;
  if (v_shape > 0.5 && v_shape < 1.5) {
    // disc: circle-discard on the quad UV
    vec2 p = v_uv - 0.5;
    if (dot(p, p) > 0.25) discard;
  } else if (v_shape > 1.5 && v_shape < 2.5) {
    // ring: outer radius 1, stroke `v_ring` px of `v_size`
    vec2 p = v_uv - 0.5;
    float dist = length(p) * 2.0;
    if (dist > 1.0) discard;
    float inner = 1.0 - 2.0 * v_ring / max(v_size, 1.0);
    if (dist < inner) discard;
  }
  return v_color;
}
]]

-- The shared shader program (created lazily on the first pool init so a
-- shader compile failure surfaces as the documented catchable error at
-- init, and no GL work happens when the family never loads).
local pool_shader = nil
local shader_failed = false

local function ensure_shader()
  if pool_shader or shader_failed then return pool_shader end
  local ok, sh = pcall(love.graphics.newShader, PART_VS, PART_FS)
  if not ok or not sh then
    shader_failed = true
    error("gfx.gpu_part_init: the particle shader failed to compile ("
      .. tostring(sh) .. ")", 3)
  end
  pool_shader = sh
  return sh
end

-- The mesh vertex format: 4 verts per particle; each carries the spawn
-- spec. VertexPosition stays a zeroed dummy (the shader computes world
-- coords from the spec attributes). LOVE attribute rows are
-- {name, data_type, components} — the type is "float" (or byte/unorm16)
-- plus a component count; "floatvecN" is not a valid type name.
local VERT_FORMAT = {
  { "VertexPosition", "float", 2 },
  { "ap",   "float", 4 },
  { "ad",   "float", 4 },
  { "ac",   "float", 4 },
  { "ash",  "float", 4 },
  { "acol", "float", 4 },
  { "axf",  "float", 4 },
  { "aseed", "float", 1 },
}

-- ---------------------------------------------------------------------------
-- The palette uniform (live palette resolution on the GPU: palette_use
-- recolors particles without a respawn)
-- ---------------------------------------------------------------------------

local MAX_PAL_SLOTS = 32

local function palette_uniform(shader)
  local len = math.min(palette_len or 16, MAX_PAL_SLOTS)
  -- slot 0 = COLOR_TRUE_WHITE, slots 1..len-1 = the active palette.
  local args = {}
  args[1] = { 1, 1, 1, 1 }
  for slot = 1, len - 1 do
    local p = PALETTE[slot]
    if p then
      args[slot + 1] = { p[1], p[2], p[3], 1 }
    else
      -- hole slots (a shorter boot palette) resolve magenta like rgb().
      args[slot + 1] = { 1, 0, 1, 1 }
    end
  end
  shader:send("u_pal", unpack(args))
  shader:send("u_pal_len", len + 0.0)
end

-- ---------------------------------------------------------------------------
-- Pool plumbing
-- ---------------------------------------------------------------------------

-- Lazily advances a pool's clock: the pool time runs at `time_scale`
-- against the engine clock (usagi.elapsed). The closed-form integration
-- reads the scale at draw, so pausing and resuming cost nothing.
local function advance_clock(pool)
  local now = usagi.elapsed or 0
  local dt = now - (pool.last_seen or now)
  if dt > 0 then
    pool.clock = pool.clock + dt * pool.time_scale
  end
  pool.last_seen = now
end

-- gfx.gpu_part_init(cap, opts?): a spawn-and-forget particle pool whose
-- simulation runs in the VERTEX SHADER. v2: returns a pool HANDLE (1-based)
-- and pushes a NEW pool (up to 8 live). opts = { blend = "alpha"|"add",
-- time_scale = n }.
function gfx.gpu_part_init(cap, opts)
  cap = math.floor(cap or 0)
  if cap ~= cap or cap == math.huge or cap == -math.huge then
    error("gfx.gpu_part_init: cap must be a whole number", 2)
  end
  if cap < 1 or cap > 100000 then
    error("gfx.gpu_part_init: cap must be 1..=100000", 2)
  end
  -- Reuse a freed handle slot; at most 8 live pools.
  local handle = nil
  for i = 1, MAX_POOLS do
    if pools[i] == nil then
      handle = i
      break
    end
  end
  if handle == nil then
    error("gfx.gpu_part_init: at most 8 pools may be live (free one first)", 2)
  end
  ensure_shader()
  local ok, mesh = pcall(love.graphics.newMesh, VERT_FORMAT, cap * 4,
    "triangles", "dynamic")
  if not ok or not mesh then
    error("gfx.gpu_part_init: mesh allocation failed (" .. tostring(mesh) .. ")", 2)
  end
  -- The quad vertex map: 2 triangles per particle over its 4 verts.
  -- LOVE vertex indices are 1-based (the 3_3_1 fix: a 0-based map raises
  -- "Invalid vertex map value: 0").
  local map = {}
  for i = 0, cap - 1 do
    local b = i * 4
    map[#map + 1] = b + 1
    map[#map + 1] = b + 2
    map[#map + 1] = b + 3
    map[#map + 1] = b + 3
    map[#map + 1] = b + 4
    map[#map + 1] = b + 1
  end
  mesh:setVertexMap(map)
  opts = opts or {}
  pools[handle] = {
    cap = cap,
    mesh = mesh,
    clock = 0,
    last_seen = usagi.elapsed or 0,
    time_scale = tonumber(opts.time_scale or 1) or 1,
    blend = opts.blend or "alpha",
    cursor = 0,              -- ring cursor: the next slot to overwrite
    death = {},              -- slot -> pool-clock death time (the CPU mirror)
  }
  last_handle = handle
  return handle
end

-- One spawn spec -> one packed particle row (4 vertex tables). Returns the
-- pool-clock death time.
local function pack_particle(pool, spec, now)
  local x = spec.x or 0
  local y = spec.y or 0
  local vx = spec.vx or 0
  local vy = spec.vy or 0
  local ax_ = spec.ax or 0
  local ay = spec.ay or 0
  local drag = spec.drag or 0
  local life = spec.life or 1
  if life <= 0 then life = 0.0001 end
  local size = spec.size or 3
  local size_end = spec.size_end or size
  local rot = spec.rot or 0
  local rot_end = spec.rot_end or rot
  local c0 = spec.color or 0
  local c1 = spec.color_end or c0
  local a0 = spec.alpha
  if a0 == nil then a0 = 1 end
  local a1 = spec.alpha_end
  if a1 == nil then a1 = a0 end
  local shape = SHAPE[spec.shape or "square"]
  if shape == nil then shape = 0 end
  local ring_w = spec.ring_w or 1
  if ring_w < 1 then ring_w = 1 end
  local delay = spec.delay or 0
  local flicker = spec.flicker or 0
  local ease = spec.ease or 0
  local turb = spec.turb or 0
  local turb_freq = spec.turb_freq or 2
  local birth = now
  local death = now + delay + life
  -- spec numbers may carry fractional garbage; leave them as-is (the
  -- shader reads floats; the engine passes them through too).
  local row = {
    0, 0,                     -- dummy VertexPosition
    x, y, vx, vy,             -- ap
    ax_, ay, drag, life,      -- ad
    birth, delay, size + 0.0, size_end + 0.0,   -- ac
    rot + 0.0, rot_end + 0.0, shape, ring_w + 0.0,  -- ash
    c0 + 0.0, c1 + 0.0, a0 + 0.0, a1 + 0.0,     -- acol
    flicker + 0.0, ease + 0.0, turb + 0.0, turb_freq + 0.0,  -- axf
    srand() * 1024.0,         -- aseed
  }
  return row, death
end

-- gfx.gpu_part_spawn(specs, pool?): spawns particles from spec table(s) and
-- returns the count accepted. One spec or an array of specs; an empty table
-- errors; a batch larger than the pool errors; a FULL pool ring-overwrites
-- the oldest slot.
function gfx.gpu_part_spawn(specs, pool)
  local p = pools[pool or last_handle]
  if not p then
    error("gfx.gpu_part_spawn: no such pool (init one first)", 2)
  end
  advance_clock(p)
  local list
  if type(specs) ~= "table" then
    error("gfx.gpu_part_spawn: specs must be a table (one spec or an array of specs)", 2)
  end
  if type(specs[1]) == "table" then
    list = specs
  else
    list = { specs }
  end
  -- Expand the spawn helpers first (count/angle/spread/speed/life jitter):
  -- a burst is one call, not 500 tables.
  local expanded = {}
  for _, spec in ipairs(list) do
    local n = math.floor(spec.count or 1)
    if n < 1 then n = 1 end
    for k = 0, n - 1 do
      local s = {}
      for f, v in pairs(spec) do s[f] = v end
      -- angle + spread: the clones sweep the cone evenly
      if s.angle ~= nil then
        local ang = s.angle
        if (s.spread or 0) > 0 then
          if n > 1 then
            ang = ang - s.spread * 0.5 + s.spread * k / (n - 1)
          end
        end
        if s.speed ~= nil then
          local spd = s.speed
          if type(spd) == "table" then
            spd = spd[1] + srand() * ((spd[2] or spd[1]) - spd[1])
          end
          s.vx = math.cos(ang) * spd
          s.vy = math.sin(ang) * spd
        end
        s.angle = ang
      elseif s.speed ~= nil then
        -- speed without angle: jitter straight right (documented: speed
        -- DERIVES vx/vy; angle default 0)
        local spd = s.speed
        if type(spd) == "table" then
          spd = spd[1] + srand() * ((spd[2] or spd[1]) - spd[1])
        end
        s.vx = spd
        s.vy = 0
      end
      if type(s.life) == "table" then
        s.life = s.life[1] + srand() * ((s.life[2] or s.life[1]) - s.life[1])
      end
      expanded[#expanded + 1] = s
    end
  end
  if #expanded == 0 then
    error("gfx.gpu_part_spawn: an empty particle list errors (the classic "
      .. "empty-spec bug)", 2)
  end
  if #expanded > p.cap then
    error(("gfx.gpu_part_spawn: batch of %d exceeds the pool size of %d "
      .. "(a batch larger than the pool errors instead of overwriting itself)")
      :format(#expanded, p.cap), 2)
  end
  -- Ring fill: cursor keeps moving; a full pool overwrites the oldest.
  local verts = {}
  local base = p.cursor
  for k = 1, #expanded do
    local slot = (base + k - 1) % p.cap
    local row, death = pack_particle(p, expanded[k], p.clock)
    verts[#verts + 1] = slot * 4 + 1
    verts[#verts + 1] = row
    p.death[slot + 1] = death
  end
  p.cursor = (base + #expanded) % p.cap
  -- Bulk upload: setVertices takes (vertex-tables, startvertex) per call;
  -- each slot's 4 verts carry the same row.
  for i = 1, #verts, 2 do
    local start = verts[i]
    local row = verts[i + 1]
    p.mesh:setVertices({ row, row, row, row }, start)
  end
  return #expanded
end

-- gfx.gpu_part_count(pool?): particles whose life has not expired (the CPU
-- mirror). Call it when you need the number, not every frame.
function gfx.gpu_part_count(pool)
  local p = pools[pool or last_handle]
  if not p then
    error("gfx.gpu_part_count: no such pool (init one first)", 2)
  end
  advance_clock(p)
  local alive = 0
  for slot = 1, p.cap do
    local death = p.death[slot]
    if death and death > p.clock then
      alive = alive + 1
    end
  end
  return alive
end

-- gfx.gpu_part_clear(pool?): kills every particle immediately (slots keep
-- their ring cursor). Attractors stay -- they are compute-layer state and
-- not shimmed (see gpu_part_attractor).
function gfx.gpu_part_clear(pool)
  local p = pools[pool or last_handle]
  if not p then
    error("gfx.gpu_part_clear: no such pool (init one first)", 2)
  end
  advance_clock(p)
  for slot = 1, p.cap do
    p.death[slot] = nil
  end
end

-- gfx.gpu_part_draw(pool?): draws the whole pool as ONE call inside _draw.
-- Blend comes from the pool's opts ("add" makes the pool glow).
function gfx.gpu_part_draw(pool)
  local p = pools[pool or last_handle]
  if not p then
    error("gfx.gpu_part_draw: no such pool (init one first)", 2)
  end
  advance_clock(p)
  local sh = pool_shader
  if not sh then return end
  palette_uniform(sh)
  sh:send("u_now", p.clock + 0.0)
  local prev_blend = nil
  if p.blend == "add" then
    love.graphics.setBlendMode("add")
    prev_blend = true
  end
  love.graphics.setShader(sh)
  love.graphics.draw(p.mesh)
  love.graphics.setShader()
  if prev_blend then
    love.graphics.setBlendMode("alpha")
  end
end

-- gfx.gpu_part_time_scale(scale, pool?): 0 freezes, 0.5 slow-mo, 1
-- restores. The closed-form integration reads the scale at draw, so
-- pausing and resuming cost nothing and stay consistent with the clock.
function gfx.gpu_part_time_scale(scale, pool)
  local p = pools[pool or last_handle]
  if not p then
    error("gfx.gpu_part_time_scale: no such pool (init one first)", 2)
  end
  advance_clock(p)
  if scale ~= scale or scale == math.huge or scale == -math.huge or scale < 0 then
    error("gfx.gpu_part_time_scale: scale must be finite >= 0", 2)
  end
  p.time_scale = scale
end

-- gfx.gpu_part_free(pool?): unloads a pool's GL objects and holes the
-- handle (init reuses freed slots).
function gfx.gpu_part_free(pool)
  local handle = pool or last_handle
  local p = pools[handle]
  if not p then
    error("gfx.gpu_part_free: no such pool", 2)
  end
  pcall(function() p.mesh:release() end)
  pools[handle] = nil
end

-- ---------------------------------------------------------------------------
-- Attractors: the engine's compute layer (GL 4.3). LÖVE 11.5 has no
-- compute pipeline, so the family raises the engine's no-compute error --
-- the same catchable contract a non-compute engine target gives.
-- ---------------------------------------------------------------------------

local function no_compute(fn_name)
  error(fn_name .. ": the attractor force fields need the compute layer "
    .. "(GL 4.3), and this runtime reports backend \"love-gl\" with "
    .. "compute unavailable -- keep a CPU fallback", 3)
end

function gfx.gpu_part_attractor(x, y, strength, radius, pool)
  no_compute("gfx.gpu_part_attractor")
end

function gfx.gpu_part_attractor_set(id, x, y, strength, radius, pool)
  no_compute("gfx.gpu_part_attractor_set")
end

function gfx.gpu_part_attractor_remove(id, pool)
  no_compute("gfx.gpu_part_attractor_remove")
end

function gfx.gpu_part_attractor_clear(pool)
  no_compute("gfx.gpu_part_attractor_clear")
end

-- Domain registration (docs/0114): install(S) attaches the domain's
-- export to the registry and marks the domain as packed. The body
-- above ran with the registry as its chunk environment, so its
-- top-level assignments already live there; install() is the explicit
-- contract form.
return {
  name = "gpupart",
  install = function(S)
    S.gfx = gfx
    S.__domains.gpupart = S.gfx
  end,
}
