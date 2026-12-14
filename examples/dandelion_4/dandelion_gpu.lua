--[[
  dandelion_gpu 1.0.0 - GPU-driven particles for Usagi

  TIER 1 (GL 3.30, everywhere): analytic particles evaluated in shaders/dandelion_gpu.fs.
      Each Spawn() becomes one "slot" (a burst or a timed stream of up to 512 particles).
      Up to 40 slots / 10 distinct presets per frame; thousands of particles total.
      Composited as a post-process pass over the finished frame.

  TIER 2 (GL 4.3 compute, desktop, optional): stateful particles (flow field, attractor,
      floor bounce) simulated in compute and drawn with gfx.gpu_points_draw. Presets opt in
      with "gpu": "compute" (or "auto"). Without compute they fall back to Tier 1.

  Usage
      local fx = require("dandelion_gpu")          -- however LIBRARIES are resolved in your project
      function _update(dt) fx.Update(dt) ... fx.Spawn("hit_impact", x, y, { angle = 45 }) end
      function _draw()
          ... draw the game ...
          fx.DrawPoints()      -- compute particles (layerable: call it anywhere in _draw)
          ... draw UI that should sit ABOVE compute points but BELOW tier-1 ...
          fx.DrawLayer()       -- tier-1 pass: call LAST (it is a post-process over everything)
      end
      -- or just fx.Draw() which does both.

  Spawn vars (all optional): count, density (count multiplier), scale, angle (degrees offset),
      intensity, life (multiplier), tint (colour), stagger (s), delay (s), seed, dx, dy, screen_space.
]]

--[[ ###########
      CONSTANTS
     ########### ]]

-- MUST match the #defines in shaders/dandelion_gpu.fs
local LIMITS = { emitters = 40, presets = 10, count = 512 }

local SHADER_NAME = "dandelion_gpu"
local VALID_NAME_PATTERN = "^[a-z0-9_.-]+$"
local TAU = math.pi * 2
local DEG = math.pi / 180
local floor, ceil, min, max = math.floor, math.ceil, math.min, math.max
local unpack = table.unpack or unpack

local function clamp(v, lo, hi)
    if v < lo then return lo elseif v > hi then return hi end
    return v
end

--[[ ###############
      RUNTIME STATE
     ############### ]]

local settings = {
    max_particles = 4000,          -- cap on live particles (sum of slot counts + compute records)
    overflow = "evict_oldest",     -- "drop" | "evict_oldest"
    group_budgets = {},            -- group -> { max = N, overflow = "drop"|"evict_oldest" }
    pixel_snap = true,             -- true: chunky game pixels, false: smooth at window resolution
    manage_shader = true,          -- false: you combined the layer into your own post shader
    flip = 0,                      -- 0 auto, 1 = texcoord v=1 is top, -1 = v=0 is top
    compute = true,                -- allow the compute tier when the GPU supports it
    compute_capacity = 16384,      -- ring size per compute pool
    rgb_scale = 1.0,               -- set 255 if gpu_points_draw turns out to want 0..255 colours
}

local cam_x, cam_y = 0, 0
local clock, use_clock, last_auto = 0, false, nil
local config_provider = nil
local slots = {}
local pending_spawns = {}
local trail_positions = {}
local alive_particles = 0
local group_alive = {}
local shader_on = false
local debug_orientation = false
local visible = {}
local sim = { attr = nil, floor = nil }

local function now()
    if use_clock then return clock end
    return usagi.elapsed
end

--[[ ##############
      COLOUR / NUM
     ############## ]]

-- default PICO-8 palette; slot numbering matches gfx.COLOR_* (0 = true white, 1..16 = palette)
local PAL = {
    [0] = { 255, 255, 255 },
    { 0, 0, 0 }, { 29, 43, 83 }, { 126, 37, 83 }, { 0, 135, 81 },
    { 171, 82, 54 }, { 95, 87, 79 }, { 194, 195, 199 }, { 255, 241, 232 },
    { 255, 0, 77 }, { 255, 163, 0 }, { 255, 236, 39 }, { 0, 228, 54 },
    { 41, 173, 255 }, { 131, 118, 156 }, { 255, 119, 168 }, { 255, 204, 170 },
}

-- accepts slot numbers, names ("YELLOW"), "#rrggbb", or {r,g,b}; returns r, g, b (0..255)
local function color_rgb(c)
    local t = type(c)
    if t == "number" then
        local e = PAL[c] or PAL[0]
        return e[1], e[2], e[3]
    elseif t == "string" then
        local hex = c:match("^#(%x%x%x%x%x%x)$")
        if hex then
            return tonumber(hex:sub(1, 2), 16), tonumber(hex:sub(3, 4), 16), tonumber(hex:sub(5, 6), 16)
        end
        local slot = gfx["COLOR_" .. c:upper()]
        if type(slot) == "number" then return color_rgb(slot) end
    elseif t == "table" then
        return c[1] or 255, c[2] or 255, c[3] or 255
    end
    return 255, 255, 255
end

local function pack_rgb(r, g, b)
    r = clamp(floor(r + 0.5), 0, 255)
    g = clamp(floor(g + 0.5), 0, 255)
    b = clamp(floor(b + 0.5), 0, 255)
    return r * 65536 + g * 256 + b     -- < 2^24: exact in a float32 uniform
end

-- number, or {"section:key", default} resolved through the config provider
local function num(v, default)
    if v == nil then return default end
    if type(v) == "table" and type(v[1]) == "string" then
        local value
        if config_provider then
            local section, key = string.match(v[1], "^([^:]+):(.+)$")
            if not section then key = v[1] end
            value = config_provider(section, key)
        end
        if value == nil then value = v[2] end
        return tonumber(value) or default
    end
    return tonumber(v) or default
end

-- number -> (n, n); {a, b} -> (a, b)
local function range(v, d1, d2)
    if v == nil then return d1, d2 or d1 end
    if type(v) == "table" and type(v[1]) ~= "string" then
        local a = num(v[1], d1)
        return a, num(v[2], a)
    end
    local a = num(v, d1)
    return a, a
end

local function pack_floats(t)
    local out, n, i = {}, #t, 1
    while i <= n do
        local j = min(n, i + 31)
        out[#out + 1] = string.pack("<" .. string.rep("f", j - i + 1), unpack(t, i, j))
        i = j + 1
    end
    return table.concat(out)
end

--[[ ########
      PRESETS
     ######## ]]

local SHAPES = { square = 0, pixel = 0, rect = 0, rectangle = 0, circle = 1, ring = 2,
    triangle = 3, diamond = 4, plus = 5, cross = 5, star = 6, twinkle = 6 }
local EMIT_SHAPES = { point = 0, circle = 1, rect = 2, rectangle = 2, line = 2 }

--[[ Preset record (9 vec4, shared by the fragment shader; compute appends a 10th):
     0: life_min, life_max, speed_min, speed_max
     1: angle(rad), spread(rad), drag(1/s), swirl(rad/s)
     2: gravity_x, gravity_y, wobble_amp, wobble_freq
     3: size_start, size_end, size_jitter, size_curve        (sizes are radii in px)
     4: shape + 16*blend, stretch, softness(px), thickness(px)
     5: spin(rad/s), fade_in, alpha_curve, flicker
     6: colour0, colour1, colour2 (24-bit packed), glow
     7: alpha_start, alpha_end, colour_pick, 0
     8: emit_w (or radius), emit_h, emit_mode(shape + 4*edge + 8*radial), 0
     9 (compute only): flow, flow_scale, attract, bounce ]]
local function pack_preset(def)
    local lmin, lmax = range(def.life, 1, 1)
    local smin, smax = range(def.speed, 0, 0)
    local gx, gy = 0, 0
    if type(def.gravity) == "table" and type(def.gravity[1]) ~= "string" then
        gx, gy = num(def.gravity[1], 0), num(def.gravity[2], 0)
    else
        gy = num(def.gravity, 0)
    end
    local wamp, wfreq = 0, 0
    if type(def.wobble) == "table" then wamp, wfreq = num(def.wobble[1], 0), num(def.wobble[2], 3) end
    local s0, s1 = range(def.size, 3, 3)
    local a0, a1 = range(def.alpha, 1, 0)
    local shape = SHAPES[def.shape or "circle"] or 1
    local blend = (def.blend == "add" or def.blend == "additive") and 1 or 0
    local pick = def.color_pick and true or false

    local list = def.colors or { def.color or "TRUE_WHITE" }
    local stops = {}
    for i, c in ipairs(list) do stops[i] = { color_rgb(c) } end
    if #stops == 0 then stops[1] = { 255, 255, 255 } end
    local C0, C1, C2
    local n = #stops
    if pick then
        C0, C1, C2 = stops[1], stops[2] or stops[1], stops[3] or stops[1]
    elseif n == 1 then
        C0, C1, C2 = stops[1], stops[1], stops[1]
    elseif n == 2 then
        C0, C2 = stops[1], stops[2]
        C1 = { (C0[1] + C2[1]) / 2, (C0[2] + C2[2]) / 2, (C0[3] + C2[3]) / 2 }
    else
        C0, C1, C2 = stops[1], stops[ceil(n / 2)], stops[n]
    end

    local em = def.emit or {}
    local eshape = EMIT_SHAPES[em.shape or "point"] or 0
    local ew, eh = 0, 0
    if eshape == 1 then
        ew = num(em.radius, 8); eh = ew
    elseif eshape == 2 then
        ew = num(em.width, 16); eh = num(em.height, 0)
    end
    local emode = eshape + (em.edge and 4 or 0) + (em.radial and 8 or 0)
    local emit_ext = 0
    if eshape == 1 then emit_ext = ew elseif eshape == 2 then emit_ext = 0.5 * math.sqrt(ew * ew + eh * eh) end

    local glow = num(def.glow, 0)
    local P = {
        name = def.name, def = def, group = def.group or "none",
        mode = def.gpu or "analytic", no_cull = def.no_cull and true or false,
        count = max(1, floor(num(def.count, 1))), stagger = num(def.stagger, 0),
        lmax = lmax, smax = smax, glen = math.sqrt(gx * gx + gy * gy), size_max = max(s0, s1),
        size_jit = num(def.size_jitter, 0), stretch = num(def.stretch, 0),
        wob_amp = wamp, glow = glow, emit_ext = emit_ext,
        point_size = clamp(floor(num(def.point_size, max(s0, s1) * 2) + 0.5), 1, 16),
        point_mode = (shape == 1 or shape == 2) and 1 or 0,
    }
    P.vec = {
        { lmin, lmax, smin, smax },
        { num(def.angle, 0) * DEG, num(def.spread, 360) * DEG, num(def.drag, 0), num(def.swirl, 0) * DEG },
        { gx, gy, wamp, wfreq },
        { s0, s1, P.size_jit, num(def.size_curve, 1) },
        { shape + 16 * blend, P.stretch, num(def.softness, 0), num(def.thickness, 0) },
        { num(def.spin, 0) * DEG, num(def.fade_in, 0), num(def.alpha_curve, 1), num(def.flicker, 0) },
        { pack_rgb(C0[1], C0[2], C0[3]), pack_rgb(C1[1], C1[2], C1[3]), pack_rgb(C2[1], C2[2], C2[3]), glow },
        { a0, a1, pick and 1 or 0, 0 },
        { ew, eh, emode, 0 },
    }
    P.extra = { num(def.flow, 0), num(def.flow_scale, 0.02), num(def.attract, 0), num(def.bounce, 0) }
    return P
end

local preset_by_name, preset_list, emitter_by_name = {}, {}, {}

local function load_data()
    local particles = usagi.read_json("dandelion/gpu_particlesv1.json")
    local emitters = usagi.read_json("dandelion/gpu_emittersv1.json")

    local raw = {}
    for _, def in pairs(particles) do
        if not def.name then error("[dandelion_gpu] particle is missing name") end
        if not string.match(def.name, VALID_NAME_PATTERN) then
            error("[dandelion_gpu] particle name '" .. def.name .. "' contains invalid characters (use a-z 0-9 _ - .)")
        end
        if raw[def.name] then error("[dandelion_gpu] particle '" .. def.name .. "' is a duplicate") end
        raw[def.name] = def
    end

    local resolved = {}
    local function resolve(def, stack)
        if resolved[def.name] then return resolved[def.name] end
        if not def.extends then resolved[def.name] = def; return def end
        stack = stack or {}
        if stack[def.name] then error("[dandelion_gpu] '" .. def.name .. "' has a circular extends chain") end
        stack[def.name] = true
        local base_raw = raw[def.extends]
        if not base_raw then error("[dandelion_gpu] '" .. def.name .. "' extends unknown '" .. def.extends .. "'") end
        local base = resolve(base_raw, stack)
        local out = {}
        for k, v in pairs(base) do out[k] = v end
        for k, v in pairs(def) do if k ~= "extends" then out[k] = v end end
        stack[def.name] = nil
        resolved[def.name] = out
        return out
    end

    local names = {}
    for name in pairs(raw) do names[#names + 1] = name end
    table.sort(names)
    preset_by_name, preset_list, emitter_by_name = {}, {}, {}
    for id, name in ipairs(names) do
        local P = pack_preset(resolve(raw[name]))
        P.id = id - 1
        preset_by_name[name] = P
        preset_list[id] = P
    end

    for _, e in pairs(emitters) do
        if not e.name then error("[dandelion_gpu] emitter is missing name") end
        if not string.match(e.name, VALID_NAME_PATTERN) then
            error("[dandelion_gpu] emitter name '" .. e.name .. "' contains invalid characters")
        end
        if preset_by_name[e.name] or emitter_by_name[e.name] then
            error("[dandelion_gpu] emitter '" .. e.name .. "' is a duplicate")
        end
        emitter_by_name[e.name] = e
    end
end

--[[ ##############
      COMPUTE TIER
     ############## ]]

local GLSL_COMMON = [==[
uint pcg(uint v) {
    uint s = v * 747796405u + 2891336453u;
    uint w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}
float rnd(uint seed, uint i, uint k) {
    return float(pcg(seed + pcg(i * 16u + k))) * (1.0 / 4294967296.0);
}
vec3 unpack_rgb(float f) {
    int v = int(f + 0.5);
    return vec3(float((v >> 16) & 255), float((v >> 8) & 255), float(v & 255)) * (1.0 / 255.0);
}
vec2 rot2(vec2 v, float a) {
    float c = cos(a), s = sin(a);
    return vec2(v.x * c - v.y * s, v.x * s + v.y * c);
}
]==]

-- spawns the initial state of `u_n` particles into ring slots [u_base, u_base+n) % u_cap
local EMIT_SRC = "#version 430\n" .. [==[
layout(local_size_x = 64) in;
layout(std430, binding = 0) buffer State   { vec4 st[]; };
layout(std430, binding = 2) buffer Presets { vec4 pre[]; };

uniform float u_base;
uniform float u_cap;
uniform float u_n;
uniform float u_preset;
uniform float u_seed;
uniform float u_angle;
uniform float u_scale;
uniform float u_stagger;
uniform float u_delay;
uniform float u_lscale;
uniform float u_inten;
uniform float u_tint;
uniform float u_flags;
uniform vec2  u_origin;
]==] .. GLSL_COMMON .. [==[
void main() {
    uint id = gl_GlobalInvocationID.x;
    uint n = uint(u_n + 0.5);
    if (id >= n) return;
    uint idx  = (uint(u_base + 0.5) + id) % uint(u_cap + 0.5);
    uint seed = uint(u_seed + 0.5);
    uint pb   = uint(u_preset + 0.5) * 10u;
    vec4 P0 = pre[pb];
    vec4 P1 = pre[pb + 1u];
    vec4 P8 = pre[pb + 8u];
    float sc = u_scale;

    float life = mix(P0.x, P0.y, rnd(seed, id, 0u)) * u_lscale;
    float spd  = mix(P0.z, P0.w, rnd(seed, id, 2u)) * sc;

    int em = int(P8.z + 0.5);
    int es = em & 3;
    bool edge = (em & 4) != 0;
    bool radial = (em & 8) != 0;
    float r4 = rnd(seed, id, 4u);
    float r5 = rnd(seed, id, 5u);
    vec2 eo = vec2(0.0);
    if (es == 1) {
        float a = r4 * 6.28318530718;
        float rad = edge ? P8.x : P8.x * sqrt(r5);
        eo = vec2(cos(a), sin(a)) * rad;
    } else if (es == 2) {
        vec2 hs = vec2(P8.x, P8.y) * 0.5;
        if (edge) {
            float t = r4 * 2.0 * (P8.x + P8.y);
            if (t < P8.x)                   eo = vec2(t - hs.x, -hs.y);
            else if (t < P8.x + P8.y)       eo = vec2(hs.x, t - P8.x - hs.y);
            else if (t < 2.0 * P8.x + P8.y) eo = vec2(hs.x - (t - P8.x - P8.y), hs.y);
            else                            eo = vec2(-hs.x, hs.y - (t - 2.0 * P8.x - P8.y));
        } else {
            eo = (vec2(r4, r5) - 0.5) * vec2(P8.x, P8.y);
        }
    }
    eo = rot2(eo * sc, u_angle);

    float base = (radial && dot(eo, eo) > 1e-6) ? atan(eo.y, eo.x) + P1.x : P1.x + u_angle;
    float ang  = base + (rnd(seed, id, 1u) - 0.5) * P1.y;
    vec2  vel  = vec2(cos(ang), sin(ang)) * spd;
    float tb   = (n > 1u) ? u_stagger * float(id) / float(n) : 0.0;

    st[idx * 3u]      = vec4(u_origin + eo, vel);
    st[idx * 3u + 1u] = vec4(-(u_delay + tb), life, u_preset, rnd(seed, id, 9u));
    st[idx * 3u + 2u] = vec4(u_scale, u_inten, u_tint, u_flags);
}
]==]

-- integrates every live particle and writes the 6-float (x,y,r,g,b,a) render record
local UPDATE_SRC = "#version 430\n" .. [==[
layout(local_size_x = 64) in;
layout(std430, binding = 0) buffer State   { vec4 st[]; };
layout(std430, binding = 1) buffer Render  { float rd[]; };
layout(std430, binding = 2) buffer Presets { vec4 pre[]; };

uniform float u_dt;
uniform float u_count;
uniform float u_time;
uniform float u_floor;
uniform float u_use_floor;
uniform float u_attr_r;
uniform float u_rgb_scale;
uniform vec2  u_cam;
uniform vec3  u_attr;
]==] .. GLSL_COMMON .. [==[
float h21(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(h21(i), h21(i + vec2(1.0, 0.0)), u.x),
               mix(h21(i + vec2(0.0, 1.0)), h21(i + vec2(1.0, 1.0)), u.x), u.y);
}
vec2 curl(vec2 p) {
    float e = 0.5;
    float n1 = vnoise(p + vec2(0.0, e)), n2 = vnoise(p - vec2(0.0, e));
    float n3 = vnoise(p + vec2(e, 0.0)), n4 = vnoise(p - vec2(e, 0.0));
    return vec2(n1 - n2, -(n3 - n4)) / (2.0 * e);
}

void main() {
    uint i = gl_GlobalInvocationID.x;
    if (i >= uint(u_count + 0.5)) return;
    uint o = i * 6u;
    vec4 s1 = st[i * 3u + 1u];
    float life = s1.y;
    if (life <= 0.0) return;                       // dead (render alpha already zeroed)
    float age = s1.x + u_dt;
    if (age < 0.0) { st[i * 3u + 1u].x = age; rd[o + 5u] = 0.0; return; }   // not born yet
    if (age >= life) { st[i * 3u + 1u].y = 0.0; rd[o + 5u] = 0.0; return; }

    vec4 s0 = st[i * 3u];
    vec4 s2 = st[i * 3u + 2u];
    uint pb = uint(s1.z + 0.5) * 10u;
    vec4 P1 = pre[pb + 1u];
    vec4 P2 = pre[pb + 2u];
    vec4 P3 = pre[pb + 3u];
    vec4 P5 = pre[pb + 5u];
    vec4 P6 = pre[pb + 6u];
    vec4 P7 = pre[pb + 7u];
    vec4 P9 = pre[pb + 9u];

    vec2 pos = s0.xy;
    vec2 vel = s0.zw;
    float sc = s2.x;
    float p = age / life;

    vec2 acc = P2.xy * sc;
    if (P9.x != 0.0) acc += curl(pos * P9.y + vec2(u_time * 0.15, -u_time * 0.11)) * P9.x * sc;
    if (P9.z != 0.0 && u_attr_r > 0.0) {
        vec2 d = u_attr.xy - pos;
        float l = length(d);
        if (l > 1.0 && l < u_attr_r) acc += d / l * P9.z * (1.0 - l / u_attr_r);
    }
    if (P2.z > 0.0) {
        float ph1 = s1.w * 6.28318530718;
        float ph2 = fract(s1.w * 7.13) * 6.28318530718;
        acc += vec2(cos(age * P2.w + ph1), cos(age * P2.w * 1.31 + ph2)) * P2.z * P2.w * sc;
    }
    vel += acc * u_dt;
    vel = rot2(vel, P1.w * u_dt);
    vel *= exp(-P1.z * u_dt);
    pos += vel * u_dt;
    if (u_use_floor > 0.5 && P9.w > 0.0 && s2.w < 0.5 && pos.y > u_floor) {
        pos.y = u_floor;
        vel.y = -abs(vel.y) * P9.w;
        vel.x *= 0.85;
    }

    vec3 c0 = unpack_rgb(P6.x);
    vec3 c1 = unpack_rgb(P6.y);
    vec3 c2 = unpack_rgb(P6.z);
    vec3 col;
    if (P7.z > 0.5) {
        float cr = fract(s1.w * 13.37);
        col = (cr < 0.3333) ? c0 : ((cr < 0.6667) ? c1 : c2);
    } else {
        col = (p < 0.5) ? mix(c0, c1, p * 2.0) : mix(c1, c2, p * 2.0 - 1.0);
    }
    if (s2.z >= 0.0) col *= unpack_rgb(s2.z);

    float a = mix(P7.x, P7.y, pow(max(p, 1e-4), max(P5.z, 0.01)));
    if (P5.y > 0.0) a *= smoothstep(0.0, P5.y, p);
    if (P5.w > 0.0) a *= 1.0 - P5.w * fract(sin(floor(age * 24.0) + s1.w * 91.7) * 43758.5);
    a *= s2.y;

    vec2 sp = (s2.w > 0.5) ? pos : pos - u_cam;
    rd[o]      = sp.x;
    rd[o + 1u] = sp.y;
    rd[o + 2u] = col.r * u_rgb_scale;
    rd[o + 3u] = col.g * u_rgb_scale;
    rd[o + 4u] = col.b * u_rgb_scale;
    rd[o + 5u] = a;
    st[i * 3u]       = vec4(pos, vel);
    st[i * 3u + 1u].x = age;
}
]==]

local compute = { tried = false, ready = false, pools = {}, pool_list = {}, records = {} }

local function upload_compute_presets()
    if not compute.ready then return end
    local floats = {}
    for _, P in ipairs(preset_list) do
        for k = 1, 9 do
            local v = P.vec[k]
            floats[#floats + 1] = v[1]; floats[#floats + 1] = v[2]
            floats[#floats + 1] = v[3]; floats[#floats + 1] = v[4]
        end
        for k = 1, 4 do floats[#floats + 1] = P.extra[k] end
    end
    local data = pack_floats(floats)
    if compute.presets and compute.presets_size >= #data then
        gfx.ssbo_write(compute.presets, 0, data)
    else
        if compute.presets then gfx.ssbo_unload(compute.presets) end
        compute.presets = gfx.ssbo_create(#data, data, "static")
        compute.presets_size = #data
    end
end

local function compute_init()
    if compute.tried then return compute.ready end
    compute.tried = true
    if not settings.compute then return false end
    if not (gfx.gpu_caps and gfx.compute_load and gfx.gpu_points_draw) then return false end
    local ok, caps = pcall(gfx.gpu_caps)
    if not ok or type(caps) ~= "table" or not caps.compute then return false end
    local ok1, e = pcall(gfx.compute_load, EMIT_SRC)
    local ok2, u = pcall(gfx.compute_load, UPDATE_SRC)
    if not (ok1 and e and ok2 and u) then
        if usagi.IS_DEV then print("[dandelion_gpu] compute kernels failed to load, using tier 1 only") end
        return false
    end
    compute.emit, compute.update = e, u
    compute.ready = true
    local ok3 = pcall(upload_compute_presets)
    if not ok3 then compute.ready = false end
    return compute.ready
end

local function get_pool(size, mode)
    local key = size * 2 + mode
    local pool = compute.pools[key]
    if pool then return pool end
    local cap = settings.compute_capacity
    pool = {
        size = size, mode = mode, cap = cap, head = 0, hwm = 0, live_until = 0,
        state = gfx.ssbo_create(cap * 48, string.rep("\0", cap * 48), "dynamic"),
        render = gfx.ssbo_create(cap * 24, string.rep("\0", cap * 24), "dynamic"),
    }
    compute.pools[key] = pool
    compute.pool_list[#compute.pool_list + 1] = pool
    return pool
end

local function compute_spawn(P, x, y, s)
    local pool = get_pool(P.point_size, P.point_mode)
    local n = min(s.count, pool.cap)
    local base = pool.head
    pool.head = (pool.head + n) % pool.cap
    pool.hwm = min(pool.cap, pool.hwm + n)
    pool.live_until = max(pool.live_until, s.die_at)
    local prog = compute.emit
    gfx.compute_uniform(prog, "u_base", base)
    gfx.compute_uniform(prog, "u_cap", pool.cap)
    gfx.compute_uniform(prog, "u_n", n)
    gfx.compute_uniform(prog, "u_preset", P.id)
    gfx.compute_uniform(prog, "u_seed", s.seed)
    gfx.compute_uniform(prog, "u_origin", { x, y })
    gfx.compute_uniform(prog, "u_angle", s.angle)
    gfx.compute_uniform(prog, "u_scale", s.scale)
    gfx.compute_uniform(prog, "u_stagger", s.stagger)
    gfx.compute_uniform(prog, "u_delay", s.delay)
    gfx.compute_uniform(prog, "u_lscale", s.lscale)
    gfx.compute_uniform(prog, "u_inten", s.inten)
    gfx.compute_uniform(prog, "u_tint", s.tint)
    gfx.compute_uniform(prog, "u_flags", s.screen and 1 or 0)
    gfx.compute_dispatch(prog, ceil(n / 64), 1, 1, { pool.state, pool.render, compute.presets })
    compute.records[#compute.records + 1] = { die_at = s.die_at, n = n, group = P.group }
    alive_particles = alive_particles + n
    group_alive[P.group] = (group_alive[P.group] or 0) + n
end

local function compute_step_unsafe(dt, t)
    local pools = compute.pool_list
    for _, pool in ipairs(pools) do
        if pool.hwm > 0 and t > pool.live_until then pool.hwm = 0; pool.head = 0 end
    end
    if dt <= 0 then return end
    local active = false
    for _, pool in ipairs(pools) do
        if pool.hwm > 0 then active = true end
    end
    if not active then return end
    local prog = compute.update
    local a = sim.attr
    gfx.compute_uniform(prog, "u_dt", min(dt, 0.05))
    gfx.compute_uniform(prog, "u_time", t % 1000)
    gfx.compute_uniform(prog, "u_cam", { cam_x, cam_y })
    gfx.compute_uniform(prog, "u_attr", { a and a[1] or 0, a and a[2] or 0, 0 })
    gfx.compute_uniform(prog, "u_attr_r", a and a[3] or 0)
    gfx.compute_uniform(prog, "u_floor", sim.floor or 0)
    gfx.compute_uniform(prog, "u_use_floor", sim.floor and 1 or 0)
    gfx.compute_uniform(prog, "u_rgb_scale", settings.rgb_scale)
    for _, pool in ipairs(pools) do
        if pool.hwm > 0 then
            gfx.compute_uniform(prog, "u_count", pool.hwm)
            gfx.compute_dispatch(prog, ceil(pool.hwm / 64), 1, 1, { pool.state, pool.render, compute.presets })
        end
    end
end

local function compute_step(dt, t)
    if not compute.ready then return end
    local ok, err = pcall(compute_step_unsafe, dt, t)
    if not ok then
        compute.ready = false
        if usagi.IS_DEV then print("[dandelion_gpu] compute disabled: " .. tostring(err)) end
    end
end

--[[ ###########
      SPAWNING
     ########### ]]

local function slot_bound(P, sc, ls)
    local L = P.lmax * ls
    local trav = (P.smax * L + 0.5 * P.glen * L * L) * sc
    local size = P.size_max * (1 + P.size_jit) * sc
    local peak = (P.smax + P.glen * L) * sc
    local halo = (P.glow > 0) and (size * 1.5 + 2) or 0
    return trav + P.emit_ext * sc + size + 0.5 * P.stretch * peak + P.wob_amp * sc * 2 + halo + 2
end

local function remove_slot(i)
    local s = table.remove(slots, i)
    alive_particles = max(0, alive_particles - s.count)
    group_alive[s.group] = max(0, (group_alive[s.group] or 0) - s.count)
    return s
end

local function evict(need, group)
    local freed, i = 0, 1
    while i <= #slots and freed < need do
        local s = slots[i]
        if not group or s.group == group then
            freed = freed + s.count
            remove_slot(i)
        else
            i = i + 1
        end
    end
end

local function admit(P, count)
    if P.no_cull then return true end
    local budget = settings.group_budgets[P.group]
    if budget then
        local g = group_alive[P.group] or 0
        if g + count > budget.max then
            if budget.overflow == "evict_oldest" then evict(g + count - budget.max, P.group)
            else return false end
        end
    end
    if alive_particles + count > settings.max_particles then
        if settings.overflow == "evict_oldest" then evict(alive_particles + count - settings.max_particles)
        else return false end
    end
    return true
end

local function spawn_particle(P, x, y, vars)
    vars = vars or {}
    local count = floor(num(vars.count, P.count) * (tonumber(vars.density) or 1) + 0.5)
    if count < 1 then return nil end

    local want_compute = P.mode == "compute" or (P.mode == "auto" and count > floor(LIMITS.count / 2))
    local use_compute = want_compute and compute_init()
    if not use_compute then count = min(count, LIMITS.count) end
    if not admit(P, count) then return nil end

    local sc = num(vars.scale, 1)
    local ls = num(vars.life, 1)
    local delay = num(vars.delay, 0)
    local stagger = num(vars.stagger, P.stagger)
    local tint = -1
    if vars.tint ~= nil then tint = pack_rgb(color_rgb(vars.tint)) end
    local seed = floor(num(vars.seed, math.random(1, 16777215))) % 16777216
    local px, py = x + num(vars.dx, 0), y + num(vars.dy, 0)
    local born = now() + delay
    local spec = {
        count = count, scale = sc, lscale = ls, delay = delay, stagger = stagger,
        angle = num(vars.angle, 0) * DEG, inten = num(vars.intensity, 1), tint = tint,
        screen = vars.screen_space and true or false, seed = seed,
        die_at = born + stagger + P.lmax * ls,
    }

    if use_compute then
        local ok, err = pcall(compute_spawn, P, px, py, spec)
        if ok then return { name = P.name, kind = "compute" } end
        compute.ready = false
        if usagi.IS_DEV then print("[dandelion_gpu] compute spawn failed, falling back: " .. tostring(err)) end
        count = min(count, LIMITS.count)
        spec.count = count
    end

    if #slots >= LIMITS.emitters then
        if settings.overflow == "evict_oldest" then remove_slot(1) else return nil end
    end
    local slot = {
        P = P, name = P.name, group = P.group, x = px, y = py, born = born,
        count = count, stagger = stagger, seed = seed, scale = sc, lscale = ls,
        angle = spec.angle, inten = spec.inten, tint = tint, screen = spec.screen,
        bound = slot_bound(P, sc, ls), die_at = spec.die_at,
        on_end = P.def.create_on_end, on_end_vars = P.def.end_vars,
    }
    slots[#slots + 1] = slot
    alive_particles = alive_particles + count
    group_alive[P.group] = (group_alive[P.group] or 0) + count
    return slot
end

local spawn_any
local MULTIPLIED = { scale = true, intensity = true, life = true }

local function spawn_emitter(E, x, y, vars, depth)
    if depth > 4 then error("[dandelion_gpu] emitter '" .. E.name .. "' nests too deeply") end
    vars = vars or {}
    local handle = { kind = "emitter", children = {} }
    for _, entry in ipairs(E.particles or {}) do
        if type(entry) == "string" then entry = { name = entry } end
        if not entry.name then error("[dandelion_gpu] an entry of emitter '" .. E.name .. "' is missing a name") end
        if entry.name == E.name then error("[dandelion_gpu] emitter '" .. E.name .. "' is looping") end
        local repeats, gap = 1, 0
        if entry.frequency and entry.duration and entry.frequency > 0 then
            gap = entry.frequency
            repeats = clamp(floor(entry.duration / gap), 1, 24)
        end
        for r = 0, repeats - 1 do
            local v = {}
            if entry.overrides then for k, val in pairs(entry.overrides) do v[k] = val end end
            if entry.count then v.count = entry.count end
            if entry.over then v.stagger = entry.over end
            for k, val in pairs(vars) do
                if k ~= "count" and k ~= "delay" then
                    if MULTIPLIED[k] and v[k] then v[k] = tonumber(v[k]) * val else v[k] = val end
                end
            end
            v.delay = (tonumber(vars.delay) or 0) + (entry.delay or 0) + r * gap
            local child = spawn_any(entry.name, x, y, v, "Emitter '" .. E.name .. "'", depth + 1)
            if child then handle.children[#handle.children + 1] = child end
        end
    end
    return handle
end

spawn_any = function(name, x, y, vars, context, depth)
    local P = preset_by_name[name]
    if P then return spawn_particle(P, x, y, vars) end
    local E = emitter_by_name[name]
    if E then return spawn_emitter(E, x, y, vars, depth or 0) end
    error((context or "dandelion_gpu") .. " tried to spawn particle/emitter '" .. tostring(name) .. "' which does not exist")
end

--[[ #########
      FRAME
     ######### ]]

local function drain_pending(t)
    if #pending_spawns == 0 then return end
    for i = #pending_spawns, 1, -1 do
        local p = pending_spawns[i]
        if p.at <= t then
            table.remove(pending_spawns, i)
            spawn_any(p.name, p.x, p.y, p.vars, "SpawnSequence")
        end
    end
end

local function recount()
    local total, groups = 0, {}
    for _, s in ipairs(slots) do
        total = total + s.count
        groups[s.group] = (groups[s.group] or 0) + s.count
    end
    local t = now()
    local recs = compute.records
    for i = #recs, 1, -1 do
        local r = recs[i]
        if t > r.die_at then
            table.remove(recs, i)
        else
            total = total + r.n
            groups[r.group] = (groups[r.group] or 0) + r.n
        end
    end
    alive_particles, group_alive = total, groups
end

local function tick(dt)
    local t = now()
    drain_pending(t)
    local ended
    for i = #slots, 1, -1 do
        local s = slots[i]
        if s.killed then
            remove_slot(i)
        elseif t > s.die_at then
            remove_slot(i)
            if s.on_end then ended = ended or {}; ended[#ended + 1] = s end
        end
    end
    recount()
    if ended then
        for _, s in ipairs(ended) do
            spawn_any(s.on_end, s.x, s.y, s.on_end_vars, "Particle '" .. s.name .. "' create_on_end")
        end
    end
    compute_step(dt, t)
end

local function ensure_ticked()
    if use_clock then return end
    local t = now()
    if last_auto == t then return end
    local dt = last_auto and (t - last_auto) or 0
    last_auto = t
    tick(dt)
end

--[[ ######
      DRAW
     ###### ]]

local E_NAMES, P_NAMES = {}, {}
for k = 0, LIMITS.emitters * 3 - 1 do E_NAMES[k] = "u_e[" .. k .. "]" end
for k = 0, LIMITS.presets * 9 - 1 do P_NAMES[k] = "u_pre[" .. k .. "]" end
local V4 = { 0, 0, 0, 0 }

local function collect_visible(t)
    local n = 0
    local gw, gh = usagi.GAME_W, usagi.GAME_H
    for i = 1, #slots do
        local s = slots[i]
        if not s.killed and t >= s.born and t <= s.die_at then
            local sx, sy = s.x, s.y
            if not s.screen then sx, sy = sx - cam_x, sy - cam_y end
            if sx + s.bound >= 0 and sx - s.bound <= gw and sy + s.bound >= 0 and sy - s.bound <= gh then
                n = n + 1
                visible[n] = s
            end
        end
    end
    for i = n + 1, #visible do visible[i] = nil end
    return n
end

local dandelion = {}

---Draws compute-simulated particles (tier 2). Safe to call anywhere in _draw.
function dandelion.DrawPoints()
    ensure_ticked()
    if not compute.ready then return end
    for _, pool in ipairs(compute.pool_list) do
        if pool.hwm > 0 then gfx.gpu_points_draw(pool.render, pool.hwm, pool.size, pool.mode) end
    end
end

---Uploads the live emitter slots and activates the tier-1 post-process pass. Call LAST in _draw.
function dandelion.DrawLayer()
    ensure_ticked()
    local t = now()
    local n = collect_visible(t)

    if n == 0 and not debug_orientation then
        if settings.manage_shader then
            if shader_on then gfx.shader_set(nil); shader_on = false end
        else
            gfx.shader_uniform("u_n", 0)
        end
        return
    end

    if settings.manage_shader then gfx.shader_set(SHADER_NAME); shader_on = true end
    gfx.shader_uniform("u_game", { usagi.GAME_W, usagi.GAME_H })
    gfx.shader_uniform("u_cam", { cam_x, cam_y })
    gfx.shader_uniform("u_flip", settings.flip)
    gfx.shader_uniform("u_snap", settings.pixel_snap and 1 or 0)
    gfx.shader_uniform("u_debug", debug_orientation and 1 or 0)

    local used, order, used_n, up = {}, {}, 0, 0
    for i = 1, n do
        local s = visible[i]
        local li = used[s.P]
        if li == nil and used_n < LIMITS.presets then
            li = used_n
            used_n = used_n + 1
            used[s.P] = li
            order[used_n] = s.P
        end
        if li ~= nil then
            local base = up * 3
            up = up + 1
            V4[1], V4[2], V4[3] = s.x, s.y, t - s.born
            V4[4] = li + 16 * (s.screen and 1 or 0) + 64 * s.count
            gfx.shader_uniform(E_NAMES[base], V4)
            V4[1], V4[2], V4[3], V4[4] = s.stagger, s.seed, s.scale, s.lscale
            gfx.shader_uniform(E_NAMES[base + 1], V4)
            V4[1], V4[2], V4[3], V4[4] = s.angle, s.inten, s.tint, s.bound
            gfx.shader_uniform(E_NAMES[base + 2], V4)
        end
    end
    for li = 0, used_n - 1 do
        local P = order[li + 1]
        for k = 1, 9 do gfx.shader_uniform(P_NAMES[li * 9 + k - 1], P.vec[k]) end
    end
    gfx.shader_uniform("u_n", up)
end

---Convenience: DrawPoints() then DrawLayer().
function dandelion.Draw()
    dandelion.DrawPoints()
    dandelion.DrawLayer()
end

--[[ ###########################
      USER FACING API FUNCTIONS
     ########################### ]]

---Spawns a particle preset or emitter at WORLD coordinates. Returns a handle (or nil if dropped).
function dandelion.Spawn(name, x, y, vars)
    if not name or not x or not y then error("dandelion.Spawn is missing name, x, or y") end
    return spawn_any(name, x, y, vars, "dandelion.Spawn")
end

---Marks a handle returned by Spawn as finished (tier-1 slots only; compute particles run out).
function dandelion.Kill(ref)
    if not ref then return end
    ref.killed = true
    if ref.children then for _, c in ipairs(ref.children) do c.killed = true end end
end

---Spawns `name` only if the last spawn for `id` was >= min_dist px away.
function dandelion.SpawnTrail(id, name, x, y, min_dist, vars)
    min_dist = min_dist or 8
    local prev = trail_positions[id]
    if prev then
        local dx, dy = x - prev[1], y - prev[2]
        if dx * dx + dy * dy < min_dist * min_dist then return nil end
    end
    trail_positions[id] = { x, y }
    return spawn_any(name, x, y, vars, "SpawnTrail")
end

function dandelion.ClearTrail(id) trail_positions[id] = nil end

function dandelion.SpawnSequence(name, x, y, count, interval, vars)
    local base = now()
    for i = 1, count do
        pending_spawns[#pending_spawns + 1] = { at = base + (i - 1) * interval, name = name, x = x, y = y, vars = vars }
    end
end

---Advances the internal clock. Call once per frame from _update with your scaled dt.
function dandelion.Update(dt)
    use_clock = true
    clock = clock + dt
    tick(dt)
end

function dandelion.SetCamera(x, y) cam_x, cam_y = x or 0, y or 0 end
function dandelion.SetConfigProvider(fn) config_provider = fn end

function dandelion.SetSettings(t)
    for k, v in pairs(t) do
        if k == "group_budgets" and type(v) == "table" then
            for g, b in pairs(v) do settings.group_budgets[g] = b end
        else
            settings[k] = v
        end
    end
end

function dandelion.SetGroupBudget(group, maxn, overflow)
    if maxn == nil then settings.group_budgets[group] = nil; return end
    settings.group_budgets[group] = { max = maxn, overflow = overflow or "drop" }
end
function dandelion.ClearGroupBudget(group) settings.group_budgets[group] = nil end
function dandelion.GetGroupBudget(group) return settings.group_budgets[group] end
function dandelion.GroupCount(group) return group_alive[group] or 0 end

---Returns (alive particles, live tier-1 slots).
function dandelion.Count() return alive_particles, #slots end

function dandelion.Particles()
    local out = {}
    for _, P in ipairs(preset_list) do out[#out + 1] = P.name end
    return out
end

function dandelion.Emitters()
    local out = {}
    for name in pairs(emitter_by_name) do out[#out + 1] = name end
    table.sort(out)
    return out
end

function dandelion.Info(name)
    local P = preset_by_name[name]
    if P then
        return { name = name, kind = "particle", group = P.group, duration = P.lmax + P.stagger, mode = P.mode }
    end
    local E = emitter_by_name[name]
    if E then return { name = name, kind = "emitter", group = "none", duration = 1 } end
    return nil
end

function dandelion.ClearEmitters() pending_spawns = {} end

function dandelion.ClearParticles()
    slots = {}
    alive_particles, group_alive = 0, {}
    compute.records = {}
    for _, pool in ipairs(compute.pool_list) do pool.hwm = 0; pool.head = 0 end
end

function dandelion.ClearAll()
    dandelion.ClearEmitters()
    dandelion.ClearParticles()
end

---Removes tier-1 particles of the groups. Compute particles of those groups finish their lives.
function dandelion.ClearGroups(...)
    local wanted = {}
    for _, g in pairs({ ... }) do wanted[g] = true end
    for i = #slots, 1, -1 do
        if wanted[slots[i].group] then remove_slot(i) end
    end
end

---Re-resolves ["section:key", default] params and re-uploads compute presets.
function dandelion.RefreshParams()
    for _, P in ipairs(preset_list) do
        local id = P.id
        local fresh = pack_preset(P.def)
        for k, v in pairs(fresh) do P[k] = v end
        P.id = id
    end
    pcall(upload_compute_presets)
end

---Overrides palette colours: { [gfx.COLOR_RED] = {255,0,77}, ... }
function dandelion.SetPalette(tbl)
    for slot, rgb in pairs(tbl) do PAL[slot] = rgb end
    dandelion.RefreshParams()
end

---Re-reads the JSON data (live-reload friendly) and clears all particles.
function dandelion.Reload()
    load_data()
    dandelion.ClearAll()
    pcall(upload_compute_presets)
end

---Compute tier controls (world coordinates).
function dandelion.SetAttractor(x, y, radius)
    if x == nil then sim.attr = nil else sim.attr = { x, y, radius or 120 } end
end
function dandelion.SetFloor(y) sim.floor = y end

---Draws red (top-left) and green (top-right) squares from the shader. If the red one is not at the
---top-left of your screen, set SetSettings{ flip = 1 } or { flip = -1 }.
function dandelion.DebugOrientation(on) debug_orientation = on and true or false end

function dandelion.Backend()
    compute_init()
    return { tier1 = true, compute = compute.ready, slots = #slots, max_slots = LIMITS.emitters }
end

function dandelion.Debug(dt)
    local lines = {
        string.format("gpu slots %d/%d   particles %d", #slots, LIMITS.emitters, alive_particles),
        "compute: " .. (compute.ready and "on" or "off"),
        dt and dt > 0 and string.format("fps %.0f", 1 / dt) or "",
    }
    for i, l in ipairs(lines) do
        gfx.text(l, 6, 4 + (i - 1) * 10, gfx.COLOR_WHITE)
    end
end

-- GLSL sources, exposed so tooling can lint them
dandelion._glsl = { emit = EMIT_SRC, update = UPDATE_SRC }

load_data()
return dandelion