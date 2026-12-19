--[[ ###########################################################################
      pollen 1.1.0 - GPU particle system (now 2.5D) for Usagi (dandelion's shader-powered cousin)

      Particles live entirely on the GPU:
        spawn  (compute)  CPU only sends tiny "spawn commands"; threads create the particles
        sim    (compute)  integrates velocity / drag / wind / turbulence / attractor, kills expired
                          particles and appends death events (-> child effects)
        child  (compute)  turns death events into new particles (create_on_death)
        render (compute)  writes each pool in the layout of the matching gfx.gpu_*_draw call
        draw              ONE gfx.gpu_*_draw call per pool

      No compute (web / old GL / shader compile error)? The same data runs on a CPU
      fallback that draws through the gfx.*s batch calls.

      Data: data/pollen/effects.json   { "pools": [...], "effects": [...] }
      Particle fields are numbers / [min,max] ranges / palette color names, NOT Lua chunks
      (a GPU cannot run Lua), see effects.json for every field.

      2.5D: the ground is (x, y), height is z. pollen.SetView{ cx, cy, yaw, tilt, zscale } picks the
      projection, particles get z / vz / gravity_z / ground bounce / ground shadows, flat 'discs'
      and 'rings' lie on the ground, and pollen.DrawDepth() interleaves particles with your sprites.
      Defaults (cx=cy=0, yaw=0, tilt=1) reproduce the 1.0 top-down behaviour exactly.
     ########################################################################### ]]

-- free GPU objects from a previous load of this file (live reload safe)
local old_res = POLLEN_RES
POLLEN_RES = {}
for _, r in ipairs(old_res or {}) do
    if r.ssbo then pcall(gfx.ssbo_unload, r.ssbo) end
    if r.prog then pcall(gfx.compute_unload, r.prog) end
end

--[[ ###########
      CONSTANTS
     ########### ]]

local DATA_PATH = "pollen/effects.json"
local VALID_NAME_PATTERN = "^[a-z0-9_.-]+$"
local TAU = math.pi * 2
local FX_VEC4 = 13          -- vec4s per effect in the effects SSBO
local EVENT_CAP = 2048      -- max death events per frame
local MAX_CHILD = 16        -- max children per death event
local MAX_CMDS = 512        -- max spawn commands per pool per frame
local PARTICLE_BYTES = 64   -- 4 x vec4

local KINDS = { points = 0, circles = 1, squares = 2, streaks = 3, discs = 4, rings = 5 }
local SHAPES = { point = 0, circle = 1, ring = 2, rect = 3, line = 4 }
local CURVES = { linear = 0, smooth = 1, ["in"] = 2, out = 3, pulse = 4 }
local DISC_SEGS, RING_SEGS = 14, 24
local OUT_STRIDE = { [0] = 6, [1] = 5, [2] = 6, [3] = 6, [4] = DISC_SEGS * 8, [5] = RING_SEGS * 6 } -- floats per particle in render buffers
local GROUNDS = { none = 0, bounce = 1, kill = 2 }

-- default palette = PICO-8 (slot 1..16). Replace with pollen.SetPalette() if palette.png differs.
local palette = {
    { 0, 0, 0 }, { 29, 43, 83 }, { 126, 37, 83 }, { 0, 135, 81 }, { 171, 82, 54 }, { 95, 87, 79 },
    { 194, 195, 199 }, { 255, 241, 232 }, { 255, 0, 77 }, { 255, 163, 0 }, { 255, 236, 39 },
    { 0, 228, 54 }, { 41, 173, 255 }, { 131, 118, 156 }, { 255, 119, 168 }, { 255, 204, 170 },
}

local atan2 = math.atan2 or math.atan

local function packf(t)
    return string.pack("<" .. string.rep("f", #t), table.unpack(t))
end

--[[ ##############
      GLSL SOURCES
     ############## ]]

local GLSL_HEAD = [==[
#version 430
layout(local_size_x = 64) in;
#define TAU 6.28318530718
#define EFX(id, k) E[(id) * 13 + (k)]
struct Particle { vec4 a; vec4 b; vec4 c; vec4 d; };
// a = pos.xy, vel.xy | b = born, life, noise phase, effect id (-1 = dead)
// c = size mult, rand, z, vz | d = spawn origin xy (swirl / pull centre), -, -

uint pcg(uint v) {
    uint st = v * 747796405u + 2891336453u;
    uint w = ((st >> ((st >> 28u) + 4u)) ^ st) * 277803737u;
    return (w >> 22u) ^ w;
}
float rnd(inout uint s) { s = pcg(s); return float(s >> 8u) * (1.0 / 16777216.0); }
float rr(inout uint s, vec2 r) { return mix(r.x, r.y, rnd(s)); }
float hash21(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float vnoise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash21(i), hash21(i + vec2(1.0, 0.0)), u.x),
               mix(hash21(i + vec2(0.0, 1.0)), hash21(i + vec2(1.0, 1.0)), u.x), u.y);
}
float curve(float p, int id) {
    if (id == 1) return p * p * (3.0 - 2.0 * p);
    if (id == 2) return p * p;
    if (id == 3) return 1.0 - (1.0 - p) * (1.0 - p);
    if (id == 4) return sin(3.14159265 * p);
    return p;
}
]==]

local BUF_P = "layout(std430, binding = 0) buffer Particles { Particle P[]; };\n"
local BUF_E = "layout(std430, binding = 1) buffer Effects { vec4 E[]; };\n"

local SPAWN_FN = [==[
void spawn_one(uint slot, vec3 origin, int fx, vec3 inh, uint seed, uint k, uint n, float time) {
    vec4 e0 = EFX(fx, 0);
    vec4 e1 = EFX(fx, 1);
    vec4 e2 = EFX(fx, 2);
    vec4 e7 = EFX(fx, 7);
    vec4 e8 = EFX(fx, 8);
    vec4 e10 = EFX(fx, 10);
    uint s = seed;
    float life  = max(0.001, rr(s, e0.xy));
    float speed = rr(s, e0.zw);
    int shape = int(e1.z + 0.5);
    float t_even = (float(k) + 0.5) / float(max(n, 1u));
    float ang = (e8.y > 0.5 && shape == 2) ? t_even * TAU : rnd(s) * TAU;
    vec2 dirv = vec2(cos(ang), sin(ang));
    vec2 off = vec2(0.0);
    if (shape == 1)      off = dirv * sqrt(rnd(s)) * e1.w;
    else if (shape == 2) off = dirv * e1.w;
    else if (shape == 3) off = (vec2(rnd(s), rnd(s)) - 0.5) * vec2(e1.w, e2.x);
    else if (shape == 4) off = vec2((rnd(s) - 0.5) * e1.w, 0.0);
    float a = (e8.y > 0.5) ? mix(e1.x, e1.y, t_even) : rr(s, e1.xy);
    if (e8.x > 0.5 && dot(off, off) > 1e-6) a += atan(off.y, off.x);
    vec2 vel = vec2(cos(a), sin(a)) * speed + inh.xy * e7.z;
    float z = origin.z + rr(s, e10.xy);
    float vz = rr(s, e10.zw) + inh.z * e7.z;
    float sm = rr(s, e8.zw);
    P[slot].a = vec4(origin.xy + off, vel);
    P[slot].b = vec4(time, life, rnd(s) * 1000.0, float(fx));
    P[slot].c = vec4(sm, rnd(s), z, vz);
    P[slot].d = vec4(origin.xy, 0.0, 0.0);
}
]==]

local function build_sources()
    local pal = {}
    for i, c in ipairs(palette) do
        pal[i] = string.format("vec3(%.5f, %.5f, %.5f)", c[1] / 255, c[2] / 255, c[3] / 255)
    end
    local pal_src = "const vec3 PAL[16] = vec3[16](" .. table.concat(pal, ", ") .. ");\n"
    local consts = "#define MAX_CHILD " .. MAX_CHILD .. "u\n"
    local rconsts = "#define DISC_SEGS " .. DISC_SEGS .. "\n#define RING_SEGS " .. RING_SEGS .. "\n"

    local src = {}

    -- spawn from CPU commands (3 vec4 each): thread -> command by binary search over prefix sums
    src.spawn = GLSL_HEAD .. BUF_P .. BUF_E .. [==[
layout(std430, binding = 2) buffer Cmds { vec4 C[]; };
layout(std430, binding = 3) buffer Ring { uint ring_head; };
uniform float u_total;
uniform float u_cmds;
uniform float u_time;
]==] .. SPAWN_FN .. [==[
void main() {
    uint gid = gl_GlobalInvocationID.x;
    if (gid >= uint(u_total)) return;
    int lo = 0;
    int hi = int(u_cmds) - 1;
    while (lo < hi) {
        int mid = (lo + hi + 1) >> 1;
        if (uint(C[mid * 3].w) <= gid) lo = mid; else hi = mid - 1;
    }
    vec4 c0 = C[lo * 3];
    vec4 c1 = C[lo * 3 + 1];
    vec4 c2 = C[lo * 3 + 2];
    uint k = gid - uint(c0.w);
    uint n = uint(c1.x);
    uint seed = pcg(uint(c1.y) + k * 2654435761u);
    uint slot = atomicAdd(ring_head, 1u) % uint(P.length());
    spawn_one(slot, vec3(c0.xy, c2.x), int(c0.z), vec3(c1.zw, c2.y), seed, k, n, u_time);
}
]==]

    -- simulation + death events (expiry or ground impact)
    src.sim = GLSL_HEAD .. BUF_P .. BUF_E .. [==[
layout(std430, binding = 2) buffer Events { vec4 EV[]; };
layout(std430, binding = 3) buffer EvCount { uint ev_count; };
uniform float u_time;
uniform float u_dt;
uniform float u_event_cap;
uniform vec2 u_wind;
uniform vec4 u_attract; // x, y, strength, radius (ground plane)

void emit_death(int fx, vec4 pa, float z, float vz, float phase) {
    vec4 d6 = EFX(fx, 6);
    if (d6.z >= 0.0 && d6.w > 0.0) {
        uint idx = atomicAdd(ev_count, 1u);
        if (idx < uint(u_event_cap)) {
            EV[idx * 3u] = pa;
            EV[idx * 3u + 1u] = vec4(d6.z, d6.w, phase, float(fx));
            EV[idx * 3u + 2u] = vec4(z, vz, 0.0, 0.0);
        }
    }
}

void main() {
    uint i = gl_GlobalInvocationID.x;
    if (i >= uint(P.length())) return;
    vec4 pa = P[i].a;
    vec4 pb = P[i].b;
    vec4 pc = P[i].c;
    vec4 pd = P[i].d;
    int fx = int(pb.w);
    if (fx < 0) return;
    float age = u_time - pb.x;
    if (age >= pb.y) {
        P[i].b.w = -1.0;
        emit_death(fx, pa, pc.z, pc.w, pb.z);
        return;
    }
    vec2 pos = pa.xy;
    vec2 vel = pa.zw;
    float z = pc.z;
    float vz = pc.w;
    vec4 e2 = EFX(fx, 2);
    vec4 e3 = EFX(fx, 3);
    vec4 e7 = EFX(fx, 7);
    vec4 e9 = EFX(fx, 9);
    vec4 e11 = EFX(fx, 11);
    vec4 e12 = EFX(fx, 12);
    vec2 acc = e2.yz + u_wind * e9.x;
    if (e3.x != 0.0) {
        vec2 q = pos * e3.y + vec2(pb.z, pb.z * 1.7) + u_time * e3.z;
        acc += (vec2(vnoise(q), vnoise(q + 37.1)) - 0.5) * 2.0 * e3.x;
    }
    if (u_attract.z != 0.0 && e7.w != 0.0) {
        vec2 d = u_attract.xy - pos;
        float dist = length(d);
        if (dist > 0.001) {
            float fall = 1.0 - clamp(dist / max(u_attract.w, 1.0), 0.0, 1.0);
            acc += d / dist * u_attract.z * e7.w * fall;
        }
    }
    if (e9.y != 0.0 || e9.z != 0.0) { // swirl (tangential) + pull (towards the spawn origin)
        vec2 rel = pos - pd.xy;
        float rl = length(rel);
        if (rl > 0.001) {
            vec2 dir = rel / rl;
            acc += vec2(-dir.y, dir.x) * e9.y - dir * e9.z;
        }
    }
    vel += acc * u_dt;
    vel *= exp(-e2.w * u_dt);
    pos += vel * u_dt;
    vz -= e11.x * u_dt;   // gravity_z: positive = pulled down
    z += vz * u_dt;
    int gm = int(e9.w + 0.5);
    if (gm != 0 && z <= 0.0) {
        z = 0.0;
        if (gm == 2) { // kill on ground: die here and fire the child effect
            P[i].a = vec4(pos, vel);
            P[i].b.w = -1.0;
            emit_death(fx, vec4(pos, vel), 0.0, 0.0, pb.z);
            return;
        }
        if (vz < 0.0) vz = -vz * e11.y;
        if (abs(vz) < 8.0) vz = 0.0;
    }
    if (gm == 1 && z <= 0.001 && vz == 0.0) vel *= exp(-e12.x * u_dt); // sliding on the ground
    P[i].a = vec4(pos, vel);
    P[i].c = vec4(pc.x, pc.y, z, vz);
}
]==]

    -- death events -> child particles (one dispatch per pool; only children living in that pool)
    src.evspawn = GLSL_HEAD .. consts .. BUF_P .. BUF_E .. [==[
layout(std430, binding = 2) buffer Events { vec4 EV[]; };
layout(std430, binding = 3) buffer EvCount { uint ev_count; };
layout(std430, binding = 4) buffer Ring { uint ring_head; };
uniform float u_pool;
uniform float u_time;
uniform float u_event_cap;
]==] .. SPAWN_FN .. [==[
void main() {
    uint gid = gl_GlobalInvocationID.x;
    uint ev = gid / MAX_CHILD;
    uint k = gid % MAX_CHILD;
    uint cnt = min(ev_count, uint(u_event_cap));
    if (ev >= cnt) return;
    vec4 d0 = EV[ev * 3u];
    vec4 d1 = EV[ev * 3u + 1u];
    vec4 d2 = EV[ev * 3u + 2u];
    uint nchild = min(uint(d1.y), MAX_CHILD);
    if (k >= nchild) return;
    int child = int(d1.x);
    if (int(EFX(child, 7).x + 0.5) != int(u_pool + 0.5)) return;
    uint seed = pcg(floatBitsToUint(d1.z) ^ (k * 2654435761u) ^ (ev * 40503u));
    uint slot = atomicAdd(ring_head, 1u) % uint(P.length());
    spawn_one(slot, vec3(d0.xy, d2.x), child, vec3(d0.zw, d2.y), seed, k, nchild, u_time);
}
]==]

    -- render: projects to the screen and fills the buffer layout of the matching gfx.gpu_*_draw
    src.render = GLSL_HEAD .. rconsts .. BUF_P .. BUF_E .. [==[
layout(std430, binding = 2) buffer Out { float O[]; };
uniform float u_time;
uniform float u_kind;
uniform float u_mode;   // 0 = particles, 1 = ground shadows
uniform vec4 u_proj;    // cos(yaw), sin(yaw), tilt, zscale
uniform vec4 u_view;    // camera x, camera y, screen centre x, screen centre y
uniform vec2 u_depth;   // draw only particles whose ground-screen y is in [x, y)
]==] .. pal_src .. [==[
vec3 palrgb(float idx) {
    int k = int(idx + 0.5);
    if (k <= 0) return vec3(1.0);
    return PAL[clamp(k, 1, 16) - 1];
}
vec2 proj(vec2 w, float z) {
    vec2 d = w - u_view.xy;
    float rx = d.x * u_proj.x - d.y * u_proj.y;
    float ry = d.x * u_proj.y + d.y * u_proj.x;
    return vec2(u_view.z + rx, u_view.w + ry * u_proj.z - z * u_proj.w);
}
void put_disc(uint o, vec2 w, float z, float r, float cidx, float a) {
    vec2 c = proj(w, z);
    vec2 prev = proj(w + vec2(r, 0.0), z);
    for (int k = 1; k <= DISC_SEGS; k++) {
        float ang = float(k) / float(DISC_SEGS) * TAU;
        vec2 cur = proj(w + r * vec2(cos(ang), sin(ang)), z);
        uint q = o + uint(k - 1) * 8u;
        O[q] = c.x; O[q + 1u] = c.y; O[q + 2u] = prev.x; O[q + 3u] = prev.y;
        O[q + 4u] = cur.x; O[q + 5u] = cur.y; O[q + 6u] = cidx; O[q + 7u] = a;
        prev = cur;
    }
}
void put_ring(uint o, vec2 w, float z, float r, float cidx, float a) {
    vec2 prev = proj(w + vec2(r, 0.0), z);
    for (int k = 1; k <= RING_SEGS; k++) {
        float ang = float(k) / float(RING_SEGS) * TAU;
        vec2 cur = proj(w + r * vec2(cos(ang), sin(ang)), z);
        uint q = o + uint(k - 1) * 6u;
        O[q] = prev.x; O[q + 1u] = prev.y; O[q + 2u] = cur.x; O[q + 3u] = cur.y;
        O[q + 4u] = cidx; O[q + 5u] = a;
        prev = cur;
    }
}
void main() {
    uint i = gl_GlobalInvocationID.x;
    if (i >= uint(P.length())) return;
    int kind = int(u_kind + 0.5);
    bool shadow = u_mode > 0.5;
    bool flat_out = shadow || kind == 4;
    uint stride = 6u;
    if (flat_out) stride = uint(DISC_SEGS) * 8u;
    else if (kind == 5) stride = uint(RING_SEGS) * 6u;
    else if (kind == 1) stride = 5u;
    uint o = i * stride;
    Particle p = P[i];
    int fx = int(p.b.w);
    float prog = 0.0;
    bool live = fx >= 0;
    if (live) {
        prog = (u_time - p.b.x) / p.b.y;
        if (prog < 0.0 || prog >= 1.0) live = false;
    }
    vec4 e3 = vec4(0.0);
    vec4 e4 = vec4(0.0);
    vec4 e5 = vec4(0.0);
    vec4 e6 = vec4(0.0);
    vec4 e7 = vec4(0.0);
    vec4 e11 = vec4(0.0);
    bool scr = false;
    if (live) {
        e3 = EFX(fx, 3); e4 = EFX(fx, 4); e5 = EFX(fx, 5); e6 = EFX(fx, 6);
        e7 = EFX(fx, 7); e11 = EFX(fx, 11);
        scr = e7.y > 0.5;
        float gy = scr ? p.a.y : proj(p.a.xy, 0.0).y;
        if (gy < u_depth.x || gy >= u_depth.y) live = false;
        if (shadow && (e11.z <= 0.0 || kind >= 4)) live = false;
    }
    if (!live) {
        for (uint j = 0u; j < stride; j++) O[o + j] = 0.0;
        if (!flat_out && kind < 4) { O[o] = -9999.0; O[o + 1u] = -9999.0; }
        return;
    }
    float z = p.c.z;
    float cp = curve(prog, int(e6.y + 0.5));
    float size = mix(e4.x, e4.y, cp) * p.c.x;
    float alpha = clamp(mix(e4.z, e4.w, cp), 0.0, 1.0);
    int n = max(int(e6.x + 0.5), 1);
    float cidx = e5[min(int(prog * float(n)), n - 1)];

    if (shadow) {
        float h = clamp(z / 100.0, 0.0, 0.7);
        put_disc(o, p.a.xy, 0.0, max(size * e11.z * (1.0 - h), 0.0), 1.0, alpha * e11.w * (1.0 - h));
        return;
    }
    if (kind == 4) { put_disc(o, p.a.xy, z, size, cidx, alpha); return; }
    if (kind == 5) { put_ring(o, p.a.xy, z, size, cidx, alpha); return; }

    vec2 sp = scr ? vec2(p.a.x, p.a.y - z * u_proj.w) : proj(p.a.xy, z);
    if (kind == 0) {
        float f = prog * float(n - 1);
        int i0 = min(int(floor(f)), n - 1);
        int i1 = min(i0 + 1, n - 1);
        vec3 col = mix(palrgb(e5[i0]), palrgb(e5[i1]), f - float(i0));
        O[o] = sp.x; O[o + 1u] = sp.y;
        O[o + 2u] = col.r; O[o + 3u] = col.g; O[o + 4u] = col.b; O[o + 5u] = alpha;
    } else if (kind == 1) {
        O[o] = sp.x; O[o + 1u] = sp.y; O[o + 2u] = size; O[o + 3u] = cidx; O[o + 4u] = alpha;
    } else if (kind == 2) {
        O[o] = sp.x - size * 0.5; O[o + 1u] = sp.y - size * 0.5;
        O[o + 2u] = size; O[o + 3u] = size; O[o + 4u] = cidx; O[o + 5u] = alpha;
    } else {
        vec2 tail = scr ? sp - p.a.zw * e3.w
                        : proj(p.a.xy - p.a.zw * e3.w, z - p.c.w * e3.w);
        O[o] = sp.x; O[o + 1u] = sp.y; O[o + 2u] = tail.x; O[o + 3u] = tail.y;
        O[o + 4u] = cidx; O[o + 5u] = alpha;
    }
}
]==]
    return src
end

--[[ ################
      STATE & CLOCK
     ################ ]]

local pollen = {}

local inited = false
local G = nil                       -- GPU resources; nil = CPU fallback
local backend = "none"
local settings = { force_cpu = false, cpu_capacity = 4096 }

local pools, pool_list = {}, {}     -- by name / draw order
local fx_by_name, fx_list = {}, {}
local emitters, pending = {}, {}
local trail_positions = {}
local clock, use_clock, last_step = 0, false, nil
local cam_x, cam_y = 0, 0
-- 2.5D view: screen = centre + rotate(ground - cam, yaw) * (1, tilt) - z * zscale
local view = { cx = 0, cy = 0, yaw = 0, tilt = 1, zscale = 1, c = 1, s = 0 }
local function proj(x, y, z)
    local dx, dy = x - cam_x, y - cam_y
    return view.cx + dx * view.c - dy * view.s,
           view.cy + (dx * view.s + dy * view.c) * view.tilt - z * view.zscale
end
local wind_x, wind_y = 0, 0
local attractor = { 0, 0, 0, 1 }
local fx_dirty = true
local total_spawned = 0

local function now()
    if use_clock then return clock end
    return usagi.elapsed
end

local function new_ssbo(size, init, usage)
    local h = gfx.ssbo_create(size, init, usage)
    POLLEN_RES[#POLLEN_RES + 1] = { ssbo = h }
    return h
end

local function load_prog(src, label)
    local ok, prog, err = pcall(gfx.compute_load, src)
    if not ok or not prog then
        error("compute shader '" .. label .. "' failed: " .. tostring(err or prog))
    end
    POLLEN_RES[#POLLEN_RES + 1] = { prog = prog }
    return prog
end

local function release_resources()
    for _, r in ipairs(POLLEN_RES) do
        if r.ssbo then pcall(gfx.ssbo_unload, r.ssbo) end
        if r.prog then pcall(gfx.compute_unload, r.prog) end
    end
    POLLEN_RES = {}
end

--[[ ##########################
      DATA: pools and effects
     ########################## ]]

local function range(v, d1, d2)
    if v == nil then return d1, d2 or d1 end
    if type(v) == "number" then return v, v end
    return v[1], v[2] or v[1]
end

local function color_slot(c)
    if type(c) == "number" then return c end
    local v = gfx["COLOR_" .. tostring(c)]
    if v == nil then error("[pollen] unknown color '" .. tostring(c) .. "'") end
    return v
end

local function check_name(kind, name)
    if not name then error("[pollen] " .. kind .. " is missing name") end
    if not string.match(name, VALID_NAME_PATTERN) then
        error("[pollen] " .. kind .. " name '" .. name .. "' has invalid characters (use a-z 0-9 _ - .)")
    end
end

local function add_pool(def)
    check_name("pool", def.name)
    if pools[def.name] then return pools[def.name] end
    local kind = KINDS[def.render or "circles"]
    if kind == nil then error("[pollen] pool '" .. def.name .. "' has unknown render '" .. tostring(def.render) .. "'") end
    local pool = {
        name = def.name, id = #pool_list, kind = kind,
        capacity = math.floor(def.capacity or 8192),
        point_size = def.point_size or 1, point_mode = def.point_mode or 0,
        cmds = {}, used = false, child_target = false, shadows = def.shadows and true or false,
    }
    pools[pool.name] = pool
    pool_list[#pool_list + 1] = pool
    return pool
end

local function compile_effect(def, id)
    local e = { name = def.name, id = id, def = def }
    e.life_lo, e.life_hi = range(def.life, 1)
    e.speed_lo, e.speed_hi = range(def.speed, 0)
    if def.angle_deg ~= nil then
        local a, b = range(def.angle_deg)
        e.ang_lo, e.ang_hi = math.rad(a), math.rad(b)
    elseif def.angle ~= nil then
        e.ang_lo, e.ang_hi = range(def.angle)
    elseif def.radial then
        e.ang_lo, e.ang_hi = 0, 0
    else
        e.ang_lo, e.ang_hi = 0, TAU
    end
    e.shape = SHAPES[def.shape or "point"]
    if e.shape == nil then error("[pollen] effect '" .. def.name .. "' has unknown shape '" .. tostring(def.shape) .. "'") end
    e.shape_a = def.radius or def.width or 0
    e.shape_b = def.height or e.shape_a
    local acc = def.accel or { 0, 0 }
    e.ax, e.ay = acc[1] or 0, (acc[2] or 0) + (def.gravity or 0)
    e.drag = def.drag or 0
    e.turb = def.turbulence or 0
    e.turb_scale = def.turb_scale or 0.02
    e.turb_speed = def.turb_speed or 0.5
    e.streak = def.streak or 0.04
    e.size0, e.size1 = range(def.size, 2)
    e.alpha0, e.alpha1 = range(def.alpha, 1, 0)
    e.size_var_lo, e.size_var_hi = range(def.size_var, 1)
    local cols = def.colors or { "WHITE" }
    if type(cols) ~= "table" then cols = { cols } end
    if #cols == 0 then cols = { "WHITE" } end
    e.ncolors = math.min(#cols, 4)
    e.colors = {}
    for i = 1, 4 do e.colors[i] = color_slot(cols[math.min(i, e.ncolors)]) end
    e.curve = CURVES[def.curve or "linear"]
    if e.curve == nil then error("[pollen] effect '" .. def.name .. "' has unknown curve '" .. tostring(def.curve) .. "'") end
    e.child_name, e.child_count = def.child, math.min(def.child_count or 1, MAX_CHILD)
    e.child_id = -1
    e.screen_space = def.screen_space and 1 or 0
    e.inherit = def.inherit_vel or 0
    e.attract = def.attract or 0
    e.wind = def.wind or 0
    e.z_lo, e.z_hi = range(def.z, 0)
    e.vz_lo, e.vz_hi = range(def.vz, 0)
    e.gravity_z = def.gravity_z or 0   -- positive = pulled down
    e.bounce = def.bounce or 0
    e.ground = GROUNDS[def.ground or "bounce"]
    if e.ground == nil then error("[pollen] effect '" .. def.name .. "' has unknown ground '" .. tostring(def.ground) .. "'") end
    e.ground_drag = def.ground_drag or 0
    e.shadow = def.shadow or 0
    e.shadow_alpha = def.shadow_alpha or 0.45
    e.swirl = def.swirl or 0
    e.pull = def.pull or 0
    e.radial = def.radial and 1 or 0
    e.even = def.even and 1 or 0
    e.count = def.count or 1
    e.rate = def.rate or 0
    e.duration = def.duration or 1
    e.composite = def.composite
    if e.composite then
        e.pool = { id = 0 }
    else
        local g = def.group or "none"
        e.pool = pools[g] or add_pool({ name = g, render = "circles", capacity = 8192 })
    end
    return e
end

local function link_effect(e)
    if e.child_name then
        local c = fx_by_name[e.child_name]
        if not c then error("[pollen] effect '" .. e.name .. "' has unknown child '" .. e.child_name .. "'") end
        if c.composite then error("[pollen] effect '" .. e.name .. "' child cannot be a composite") end
        e.child_id = c.id
        c.pool.child_target = true
    end
end

local function load_definitions()
    local data = usagi.read_json(DATA_PATH)
    for _, pd in ipairs(data.pools or {}) do add_pool(pd) end

    local raw, order = {}, {}
    for _, d in ipairs(data.effects or {}) do
        check_name("effect", d.name)
        if raw[d.name] then error("[pollen] effect '" .. d.name .. "' is a duplicate") end
        raw[d.name] = d
        order[#order + 1] = d.name
    end

    local resolved = {}
    local function resolve(name, stack)
        if resolved[name] then return resolved[name] end
        local d = raw[name]
        if not d then error("[pollen] effect extends unknown effect '" .. tostring(name) .. "'") end
        if not d.extends then resolved[name] = d return d end
        stack = stack or {}
        if stack[name] then error("[pollen] effect '" .. name .. "' has a circular extends chain") end
        stack[name] = true
        local base = resolve(d.extends, stack)
        local out = {}
        for k, v in pairs(base) do out[k] = v end
        for k, v in pairs(d) do if k ~= "extends" then out[k] = v end end
        stack[name] = nil
        resolved[name] = out
        return out
    end

    for i, name in ipairs(order) do
        local e = compile_effect(resolve(name), i - 1)
        fx_list[i] = e
        fx_by_name[name] = e
    end
    for _, e in ipairs(fx_list) do link_effect(e) end
end

local function pack_effect(e)
    return packf({
        e.life_lo, e.life_hi, e.speed_lo, e.speed_hi,
        e.ang_lo, e.ang_hi, e.shape, e.shape_a,
        e.shape_b, e.ax, e.ay, e.drag,
        e.turb, e.turb_scale, e.turb_speed, e.streak,
        e.size0, e.size1, e.alpha0, e.alpha1,
        e.colors[1], e.colors[2], e.colors[3], e.colors[4],
        e.ncolors, e.curve, e.child_id, e.child_count,
        e.pool.id, e.screen_space, e.inherit, e.attract,
        e.radial, e.even, e.size_var_lo, e.size_var_hi,
        e.wind, e.swirl, e.pull, e.ground,
        e.z_lo, e.z_hi, e.vz_lo, e.vz_hi,
        e.gravity_z, e.bounce, e.shadow, e.shadow_alpha,
        e.ground_drag, 0, 0, 0,
    })
end

local function pack_all_effects()
    local parts = {}
    for i, e in ipairs(fx_list) do parts[i] = pack_effect(e) end
    return table.concat(parts)
end

--[[ ############
      GPU BACKEND
     ############ ]]

-- ASSUMPTION: `buffers` is an array bound to GLSL binding 0,1,2... in order. If your engine wants
-- something else (e.g. {[0]=ssbo}), change this one function.
local function dispatch(prog, threads, buffers)
    gfx.compute_dispatch(prog, math.ceil(threads / 64), 1, 1, buffers)
end

local function init_gpu()
    local caps = gfx.gpu_caps and gfx.gpu_caps()
    if settings.force_cpu or not (caps and caps.compute) then return false end

    local src = build_sources()
    G = {
        spawn = load_prog(src.spawn, "spawn"),
        sim = load_prog(src.sim, "sim"),
        evspawn = load_prog(src.evspawn, "evspawn"),
        render = load_prog(src.render, "render"),
        src = src,
    }
    G.fx = new_ssbo(math.max(#fx_list, 1) * FX_VEC4 * 16, pack_all_effects(), "dynamic")
    G.ev = new_ssbo(EVENT_CAP * 48, nil, "dynamic")
    G.evc = new_ssbo(16, string.pack("<I4I4I4I4", 0, 0, 0, 0), "dynamic")

    local dead = string.pack("<ffffffffffffffff", 0, 0, 0, 0, 0, 0, 0, -1, 0, 0, 0, 0, 0, 0, 0, 0)
    for _, pool in ipairs(pool_list) do
        pool.dead_blob = string.rep(dead, pool.capacity)
        pool.p = new_ssbo(pool.capacity * PARTICLE_BYTES, pool.dead_blob, "dynamic")
        pool.ring = new_ssbo(16, string.pack("<I4I4I4I4", 0, 0, 0, 0), "dynamic")
        pool.cmd = new_ssbo(MAX_CMDS * 48, nil, "dynamic")
        pool.out = new_ssbo(pool.capacity * OUT_STRIDE[pool.kind] * 4, nil, "dynamic")
        if pool.shadows and pool.kind < 4 then
            pool.shadow_out = new_ssbo(pool.capacity * DISC_SEGS * 8 * 4, nil, "dynamic")
        end
        if pool.child_target then pool.used = true end
    end
    G.any_child = false
    for _, e in ipairs(fx_list) do if e.child_id >= 0 then G.any_child = true end end
    return true
end

local function flush_commands(pool)
    local cmds = pool.cmds
    if #cmds == 0 then return end
    local parts, first, n = {}, 0, 0
    for i = 1, math.min(#cmds, MAX_CMDS) do
        local c = cmds[i]
        local count = math.min(c.count, pool.capacity)
        parts[#parts + 1] = packf({ c.x, c.y, c.fx, first, count, c.seed, c.vx, c.vy, c.z, c.vz, 0, 0 })
        first = first + count
        n = n + 1
    end
    if n < #cmds then
        local rest = {}
        for i = n + 1, #cmds do rest[#rest + 1] = cmds[i] end
        pool.cmds = rest
    else
        pool.cmds = {}
    end
    gfx.ssbo_write(pool.cmd, 0, table.concat(parts))
    gfx.compute_uniform(G.spawn, "u_total", first)
    gfx.compute_uniform(G.spawn, "u_cmds", n)
    gfx.compute_uniform(G.spawn, "u_time", now())
    dispatch(G.spawn, first, { pool.p, G.fx, pool.cmd, pool.ring })
    pool.used = true
end

local function gpu_step(dt, t)
    if fx_dirty then
        gfx.ssbo_write(G.fx, 0, pack_all_effects())
        fx_dirty = false
    end
    for _, pool in ipairs(pool_list) do flush_commands(pool) end

    gfx.ssbo_write(G.evc, 0, string.pack("<I4", 0))
    gfx.compute_uniform(G.sim, "u_time", t)
    gfx.compute_uniform(G.sim, "u_dt", dt)
    gfx.compute_uniform(G.sim, "u_event_cap", EVENT_CAP)
    gfx.compute_uniform(G.sim, "u_wind", { wind_x, wind_y })
    gfx.compute_uniform(G.sim, "u_attract", attractor)
    for _, pool in ipairs(pool_list) do
        if pool.used then dispatch(G.sim, pool.capacity, { pool.p, G.fx, G.ev, G.evc }) end
    end

    if G.any_child then
        gfx.compute_uniform(G.evspawn, "u_time", t)
        gfx.compute_uniform(G.evspawn, "u_event_cap", EVENT_CAP)
        for _, pool in ipairs(pool_list) do
            if pool.child_target then
                gfx.compute_uniform(G.evspawn, "u_pool", pool.id)
                dispatch(G.evspawn, EVENT_CAP * MAX_CHILD, { pool.p, G.fx, G.ev, G.evc, pool.ring })
            end
        end
    end
end

local function gpu_render(pool, t, dmin, dmax, shadow)
    gfx.compute_uniform(G.render, "u_time", t)
    gfx.compute_uniform(G.render, "u_kind", pool.kind)
    gfx.compute_uniform(G.render, "u_mode", shadow and 1 or 0)
    gfx.compute_uniform(G.render, "u_proj", { view.c, view.s, view.tilt, view.zscale })
    gfx.compute_uniform(G.render, "u_view", { cam_x, cam_y, view.cx, view.cy })
    gfx.compute_uniform(G.render, "u_depth", { dmin, dmax })
    local out = shadow and pool.shadow_out or pool.out
    dispatch(G.render, pool.capacity, { pool.p, G.fx, out })
    local k = pool.kind
    if shadow or k == 4 then
        gfx.gpu_tris_fill_draw(out, pool.capacity * DISC_SEGS)
    elseif k == 5 then
        gfx.gpu_lines_draw(out, pool.capacity * RING_SEGS)
    elseif k == 0 then
        gfx.gpu_points_draw(out, pool.capacity, pool.point_size, pool.point_mode)
    elseif k == 1 then
        gfx.gpu_circs_fill_draw(out, pool.capacity)
    elseif k == 2 then
        gfx.gpu_rects_fill_draw(out, pool.capacity)
    else
        gfx.gpu_lines_draw(out, pool.capacity)
    end
end

--[[ ############
      CPU BACKEND
     ############ ]]

local function hash21(x, y)
    local h = math.sin(x * 127.1 + y * 311.7) * 43758.5453
    return h - math.floor(h)
end

local function vnoise(x, y)
    local xi, yi = math.floor(x), math.floor(y)
    local xf, yf = x - xi, y - yi
    local u, v = xf * xf * (3 - 2 * xf), yf * yf * (3 - 2 * yf)
    local a, b = hash21(xi, yi), hash21(xi + 1, yi)
    local c, d = hash21(xi, yi + 1), hash21(xi + 1, yi + 1)
    return (a * (1 - u) + b * u) * (1 - v) + (c * (1 - u) + d * u) * v
end

local function curve(p, id)
    if id == 1 then return p * p * (3 - 2 * p)
    elseif id == 2 then return p * p
    elseif id == 3 then return 1 - (1 - p) * (1 - p)
    elseif id == 4 then return math.sin(math.pi * p) end
    return p
end

local function clamp01(v) if v < 0 then return 0 elseif v > 1 then return 1 end return v end

local function init_cpu()
    for _, pool in ipairs(pool_list) do
        pool.parts, pool.head = {}, 0
        pool.cpu_cap = math.min(pool.capacity, settings.cpu_capacity)
        pool.used = true
    end
end

local function cpu_spawn_one(pool, e, ox, oy, oz, ivx, ivy, ivz, k, n, t)
    local rand = math.random
    local life = math.max(0.001, e.life_lo + (e.life_hi - e.life_lo) * rand())
    local speed = e.speed_lo + (e.speed_hi - e.speed_lo) * rand()
    local t_even = (k + 0.5) / math.max(n, 1)
    local ang = (e.even == 1 and e.shape == 2) and t_even * TAU or rand() * TAU
    local dx, dy = math.cos(ang), math.sin(ang)
    local offx, offy, sh = 0, 0, e.shape
    if sh == 1 then
        local r = math.sqrt(rand()) * e.shape_a
        offx, offy = dx * r, dy * r
    elseif sh == 2 then
        offx, offy = dx * e.shape_a, dy * e.shape_a
    elseif sh == 3 then
        offx, offy = (rand() - 0.5) * e.shape_a, (rand() - 0.5) * e.shape_b
    elseif sh == 4 then
        offx = (rand() - 0.5) * e.shape_a
    end
    local a
    if e.even == 1 then a = e.ang_lo + (e.ang_hi - e.ang_lo) * t_even
    else a = e.ang_lo + (e.ang_hi - e.ang_lo) * rand() end
    if e.radial == 1 and (offx * offx + offy * offy) > 1e-6 then a = a + atan2(offy, offx) end

    pool.head = pool.head % pool.cpu_cap + 1
    local p = pool.parts[pool.head]
    if not p then p = {} pool.parts[pool.head] = p end
    p.x, p.y = ox + offx, oy + offy
    p.ox, p.oy = ox, oy
    p.vx = math.cos(a) * speed + ivx * e.inherit
    p.vy = math.sin(a) * speed + ivy * e.inherit
    p.z = oz + e.z_lo + (e.z_hi - e.z_lo) * rand()
    p.vz = e.vz_lo + (e.vz_hi - e.vz_lo) * rand() + ivz * e.inherit
    p.born, p.life, p.phase, p.fx = t, life, rand() * 1000, e
    p.sm = e.size_var_lo + (e.size_var_hi - e.size_var_lo) * rand()
    p.alive = true
end

local function cpu_death(e, p, t)
    local c = e.child_id >= 0 and fx_list[e.child_id + 1]
    if c then
        for k = 0, e.child_count - 1 do
            cpu_spawn_one(c.pool, c, p.x, p.y, p.z, p.vx, p.vy, p.vz, k, e.child_count, t)
        end
    end
end

local function cpu_step(dt, t)
    for _, pool in ipairs(pool_list) do
        local cmds = pool.cmds
        pool.cmds = {}
        for _, c in ipairs(cmds) do
            for k = 0, c.count - 1 do
                cpu_spawn_one(pool, c.e, c.x, c.y, c.z, c.vx, c.vy, c.vz, k, c.count, t)
            end
        end
    end
    for _, pool in ipairs(pool_list) do
        local parts = pool.parts
        for i = 1, #parts do
            local p = parts[i]
            if p.alive then
                local e = p.fx
                if t - p.born >= p.life then
                    p.alive = false
                    cpu_death(e, p, t)
                else
                    local ax, ay = e.ax + wind_x * e.wind, e.ay + wind_y * e.wind
                    if e.turb ~= 0 then
                        local qx = p.x * e.turb_scale + p.phase + t * e.turb_speed
                        local qy = p.y * e.turb_scale + p.phase * 1.7 + t * e.turb_speed
                        ax = ax + (vnoise(qx, qy) - 0.5) * 2 * e.turb
                        ay = ay + (vnoise(qx + 37.1, qy + 37.1) - 0.5) * 2 * e.turb
                    end
                    if attractor[3] ~= 0 and e.attract ~= 0 then
                        local dx, dy = attractor[1] - p.x, attractor[2] - p.y
                        local dist = math.sqrt(dx * dx + dy * dy)
                        if dist > 0.001 then
                            local fall = 1 - clamp01(dist / math.max(attractor[4], 1))
                            local s = attractor[3] * e.attract * fall / dist
                            ax, ay = ax + dx * s, ay + dy * s
                        end
                    end
                    if e.swirl ~= 0 or e.pull ~= 0 then
                        local rx, ry = p.x - p.ox, p.y - p.oy
                        local rl = math.sqrt(rx * rx + ry * ry)
                        if rl > 0.001 then
                            local dx, dy = rx / rl, ry / rl
                            ax = ax - dy * e.swirl - dx * e.pull
                            ay = ay + dx * e.swirl - dy * e.pull
                        end
                    end
                    p.vx, p.vy = p.vx + ax * dt, p.vy + ay * dt
                    local damp = math.exp(-e.drag * dt)
                    p.vx, p.vy = p.vx * damp, p.vy * damp
                    p.x, p.y = p.x + p.vx * dt, p.y + p.vy * dt
                    p.vz = p.vz - e.gravity_z * dt
                    p.z = p.z + p.vz * dt
                    local gm, killed = e.ground, false
                    if gm ~= 0 and p.z <= 0 then
                        p.z = 0
                        if gm == 2 then
                            killed = true
                        else
                            if p.vz < 0 then p.vz = -p.vz * e.bounce end
                            if math.abs(p.vz) < 8 then p.vz = 0 end
                        end
                    end
                    if killed then
                        p.alive = false
                        cpu_death(e, p, t)
                    elseif gm == 1 and p.z <= 0.001 and p.vz == 0 then
                        local f = math.exp(-e.ground_drag * dt)
                        p.vx, p.vy = p.vx * f, p.vy * f
                    end
                end
            end
        end
    end
end

local function add_disc(list, wx, wy, z, r, c, a)
    local cx, cy = proj(wx, wy, z)
    local px, py = proj(wx + r, wy, z)
    for k = 1, DISC_SEGS do
        local ang = k / DISC_SEGS * TAU
        local qx, qy = proj(wx + r * math.cos(ang), wy + r * math.sin(ang), z)
        list[#list + 1] = { cx, cy, px, py, qx, qy, c, a }
        px, py = qx, qy
    end
end

local function add_ring(list, wx, wy, z, r, c, a)
    local px, py = proj(wx + r, wy, z)
    for k = 1, RING_SEGS do
        local ang = k / RING_SEGS * TAU
        local qx, qy = proj(wx + r * math.cos(ang), wy + r * math.sin(ang), z)
        list[#list + 1] = { px, py, qx, qy, c, a }
        px, py = qx, qy
    end
end

local function cpu_draw_pool(pool, t, dmin, dmax, shadow)
    local kind = pool.kind
    if shadow and kind >= 4 then return end
    local list = {}
    for _, p in ipairs(pool.parts) do
        if p.alive then
            local e = p.fx
            local prog = (t - p.born) / p.life
            if prog >= 0 and prog < 1 and (not shadow or e.shadow > 0) then
                local scr = e.screen_space == 1
                local gy = p.y
                if not scr then local _, g = proj(p.x, p.y, 0) gy = g end
                if gy >= dmin and gy < dmax then
                    local cp = curve(prog, e.curve)
                    local size = (e.size0 + (e.size1 - e.size0) * cp) * p.sm
                    local alpha = clamp01(e.alpha0 + (e.alpha1 - e.alpha0) * cp)
                    local c = e.colors[math.min(math.floor(prog * e.ncolors) + 1, e.ncolors)]
                    if shadow then
                        local h = math.min(math.max(p.z / 100, 0), 0.7)
                        add_disc(list, p.x, p.y, 0, math.max(size * e.shadow * (1 - h), 0), 1,
                            alpha * e.shadow_alpha * (1 - h))
                    elseif kind == 4 then
                        add_disc(list, p.x, p.y, p.z, size, c, alpha)
                    elseif kind == 5 then
                        add_ring(list, p.x, p.y, p.z, size, c, alpha)
                    else
                        local sx, sy
                        if scr then sx, sy = p.x, p.y - p.z * view.zscale else sx, sy = proj(p.x, p.y, p.z) end
                        if kind == 0 then
                            list[#list + 1] = { sx, sy, c, alpha }
                        elseif kind == 1 then
                            list[#list + 1] = { sx, sy, size, c, alpha }
                        elseif kind == 2 then
                            list[#list + 1] = { sx - size * 0.5, sy - size * 0.5, size, size, c, alpha }
                        else
                            local tx, ty
                            if scr then
                                tx, ty = sx - p.vx * e.streak, sy - p.vy * e.streak
                            else
                                tx, ty = proj(p.x - p.vx * e.streak, p.y - p.vy * e.streak, p.z - p.vz * e.streak)
                            end
                            list[#list + 1] = { sx, sy, tx, ty, c, alpha }
                        end
                    end
                end
            end
        end
    end
    if #list == 0 then return end
    if shadow or kind == 4 then gfx.tris_fill(list)
    elseif kind == 5 then gfx.lines(list)
    elseif kind == 0 then gfx.pxs(list)
    elseif kind == 1 then gfx.circs_fill(list)
    elseif kind == 2 then gfx.rects_fill(list)
    else gfx.lines(list) end
end

--[[ ##################
      INIT / FRAME STEP
     ################## ]]

local function ensure_init()
    if inited then return end
    inited = true
    load_definitions()
    local ok, res = pcall(init_gpu)
    if ok and res == true then
        backend = "gpu"
    else
        if not ok then print("[pollen] GPU backend failed, using CPU fallback: " .. tostring(res)) end
        release_resources()
        G = nil
        backend = "cpu"
        init_cpu()
    end
end

local function queue_spawn(e, x, y, count, vx, vy, z, vz)
    count = math.floor(count or 1)
    if count < 1 then return end
    local pool = e.pool
    pool.cmds[#pool.cmds + 1] = {
        e = e, fx = e.id, x = x, y = y, z = z or 0, count = count,
        vx = vx or 0, vy = vy or 0, vz = vz or 0, seed = math.random(0, 16777215),
    }
    total_spawned = total_spawned + count
end

local spawn

spawn = function(name, x, y, vars, context, depth)
    ensure_init()
    depth = depth or 0
    local e = fx_by_name[name]
    if not e then error((context or "pollen.Spawn") .. " tried to spawn effect '" .. tostring(name) .. "' which does not exist") end
    vars = vars or {}

    if e.composite then
        if depth > 8 then error("[pollen] composite '" .. name .. "' nests too deeply (loop?)") end
        for _, entry in ipairs(e.composite) do
            local ov = {}
            for k, v in pairs(vars) do ov[k] = v end
            for _, k in ipairs({ "count", "rate", "duration", "vx", "vy", "vz" }) do
                if entry[k] ~= nil then ov[k] = entry[k] end
            end
            ov.z = (vars.z or 0) + (entry.dz or 0)
            local ex, ey = x + (entry.dx or 0), y + (entry.dy or 0)
            if entry.delay and entry.delay > 0 then
                pending[#pending + 1] = { at = now() + entry.delay, name = entry.effect, x = ex, y = ey, vars = ov, depth = depth + 1 }
            else
                spawn(entry.effect, ex, ey, ov, "composite '" .. name .. "'", depth + 1)
            end
        end
        return nil
    end

    local rate = vars.rate or e.rate
    if rate > 0 then
        local em = {
            e = e, x = x, y = y, px = x, py = y, vx = vars.vx or 0, vy = vars.vy or 0,
            z = vars.z or 0, pz = vars.z or 0, vz = vars.vz or 0,
            born = now(), duration = vars.duration or e.duration, rate = rate, acc = 0,
        }
        emitters[#emitters + 1] = em
        return em
    end
    queue_spawn(e, x, y, vars.count or e.count, vars.vx, vars.vy, vars.z, vars.vz)
    return nil
end

local function run_emitters(dt, t)
    for i = #emitters, 1, -1 do
        local em = emitters[i]
        if em.killed or (em.duration >= 0 and t - em.born > em.duration) then
            table.remove(emitters, i)
        else
            em.acc = em.acc + em.rate * dt
            local n = math.floor(em.acc)
            if n > 0 then
                em.acc = em.acc - n
                local steps = math.min(n, 8) -- spread over the path the emitter travelled this frame
                local base = math.floor(n / steps)
                local extra = n - base * steps
                for s = 1, steps do
                    local f = (s - 0.5) / steps
                    queue_spawn(em.e, em.px + (em.x - em.px) * f, em.py + (em.y - em.py) * f,
                        base + (s <= extra and 1 or 0), em.vx, em.vy, em.pz + (em.z - em.pz) * f, em.vz)
                end
            end
            em.px, em.py, em.pz = em.x, em.y, em.z
        end
    end
end

local function drain_pending(t)
    for i = #pending, 1, -1 do
        local p = pending[i]
        if p.at <= t then
            table.remove(pending, i)
            spawn(p.name, p.x, p.y, p.vars, "SpawnSequence", p.depth)
        end
    end
end

local function frame_step()
    ensure_init()
    local t = now()
    if last_step ~= nil and t <= last_step then return end
    local dt = last_step and math.min(t - last_step, 0.05) or 0
    last_step = t
    drain_pending(t)
    run_emitters(dt, t)
    if G then gpu_step(dt, t) else cpu_step(dt, t) end
end

local BIG = 1e9

local function draw_body(pool, t, dmin, dmax)
    if G then
        if pool.used then gpu_render(pool, t, dmin, dmax, false) end
    else
        cpu_draw_pool(pool, t, dmin, dmax, false)
    end
end

local function draw_shadow(pool, t, dmin, dmax)
    if not pool.shadows or pool.kind >= 4 then return end
    if G then
        if pool.used and pool.shadow_out then gpu_render(pool, t, dmin, dmax, true) end
    else
        cpu_draw_pool(pool, t, dmin, dmax, true)
    end
end

local function contains(tbl, item)
    for _, v in pairs(tbl) do if v == item then return true end end
    return false
end

--[[ ###########################
      USER FACING API FUNCTIONS
     ########################### ]]

---Spawns effect `name` at WORLD (x, y). Burst effects return nil; continuous effects (rate > 0)
---return an emitter handle { x, y, vx, vy } you can move every frame or pass to Kill.
---vars: count, rate, duration, vx, vy
function pollen.Spawn(name, x, y, vars)
    if not name or not x or not y then error("pollen.Spawn is missing name, x, or y") end
    return spawn(name, x, y, vars, "pollen.Spawn")
end

---Stops an emitter handle returned by Spawn.
function pollen.Kill(handle)
    if handle then handle.killed = true end
end

function pollen.Move(handle, x, y, z)
    if handle then
        handle.x, handle.y = x, y
        if z then handle.z = z end
    end
end

---Spawns `name` only if the last spawn for `id` was >= min_dist pixels away.
function pollen.SpawnTrail(id, name, x, y, min_dist, vars)
    min_dist = min_dist or 8
    local prev = trail_positions[id]
    if prev then
        local dx, dy = x - prev[1], y - prev[2]
        if dx * dx + dy * dy < min_dist * min_dist then return nil end
    end
    trail_positions[id] = { x, y }
    return pollen.Spawn(name, x, y, vars)
end

function pollen.ClearTrail(id) trail_positions[id] = nil end

---Spawns `count` copies of `name`, `interval` seconds apart.
function pollen.SpawnSequence(name, x, y, count, interval, vars)
    local base = now()
    for i = 1, count do
        pending[#pending + 1] = { at = base + (i - 1) * interval, name = name, x = x, y = y, vars = vars, depth = 0 }
    end
end

---Advances the internal clock (pass your hitstop / slow-mo scaled dt). Without it usagi.elapsed is used.
function pollen.Update(dt)
    use_clock = true
    clock = clock + dt
end

function pollen.SetCamera(x, y) cam_x, cam_y = x or 0, y or 0 end
function pollen.SetWind(x, y) wind_x, wind_y = x or 0, y or 0 end

---World-space attractor; effects opt in with "attract": <multiplier>. strength = 0 disables.
function pollen.SetAttractor(x, y, strength, radius)
    attractor = { x or 0, y or 0, strength or 0, radius or 64 }
end

---Draws ONLY the listed groups (pools), ground shadows first. Runs the simulation step once per frame.
function pollen.DrawGroups(...)
    frame_step()
    local want, t = { ... }, now()
    for _, pool in ipairs(pool_list) do
        if contains(want, pool.name) then draw_shadow(pool, t, -BIG, BIG) end
    end
    for _, pool in ipairs(pool_list) do
        if contains(want, pool.name) then draw_body(pool, t, -BIG, BIG) end
    end
end

---Draws every group except the listed ones, ground shadows first.
function pollen.DrawExcept(...)
    frame_step()
    local skip, t = { ... }, now()
    for _, pool in ipairs(pool_list) do
        if not contains(skip, pool.name) then draw_shadow(pool, t, -BIG, BIG) end
    end
    for _, pool in ipairs(pool_list) do
        if not contains(skip, pool.name) then draw_body(pool, t, -BIG, BIG) end
    end
end

function pollen.Draw() pollen.DrawExcept() end

---Draws only the ground shadows (pools with "shadows": true) whose ground-screen y is in [dmin, dmax).
---Call once before your sprites so shadows sit under everything.
function pollen.DrawShadows(dmin, dmax)
    frame_step()
    local t = now()
    for _, pool in ipairs(pool_list) do draw_shadow(pool, t, dmin or -BIG, dmax or BIG) end
end

---Draws particles (no shadows) whose ground-screen y is in [dmin, dmax). Optional group names
---limit which pools are drawn. Use it between your sprites, sorted by foot y, so particles
---pass in front of / behind characters correctly. Each call costs one compute pass per pool.
function pollen.DrawDepth(dmin, dmax, ...)
    frame_step()
    local want, t = { ... }, now()
    for _, pool in ipairs(pool_list) do
        if #want == 0 or contains(want, pool.name) then draw_body(pool, t, dmin or -BIG, dmax or BIG) end
    end
end

---Sets the 2.5D view. The ground is (x, y), height is z.
---  cx, cy  screen position of the camera target (e.g. GAME_W/2, GAME_H/2)
---  yaw     ground rotation in radians
---  tilt    vertical squash of the ground: 1 = top-down, sin(pitch) for a camera pitched by `pitch`
---  zscale  pixels per unit of height: cos(pitch)
function pollen.SetView(t)
    for k, v in pairs(t) do view[k] = v end
    view.c, view.s = math.cos(view.yaw), math.sin(view.yaw)
end

function pollen.GetView() return view end

---World (x, y, z) -> screen x, y
function pollen.Project(x, y, z) return proj(x, y, z or 0) end

---Screen (sx, sy) -> ground (x, y) at height z (default 0). Use it to pick the tile under the mouse.
function pollen.Unproject(sx, sy, z)
    local rx = sx - view.cx
    local ry = (sy + (z or 0) * view.zscale - view.cy) / view.tilt
    return cam_x + rx * view.c + ry * view.s, cam_y - rx * view.s + ry * view.c
end

---Ground-screen y of a ground point: the depth key to sort sprites with DrawDepth.
function pollen.GroundY(x, y)
    local _, sy = proj(x, y, 0)
    return sy
end

local function clear_pool(pool)
    pool.cmds = {}
    if G then
        gfx.ssbo_write(pool.p, 0, pool.dead_blob)
        gfx.ssbo_write(pool.ring, 0, string.pack("<I4", 0))
    elseif pool.parts then
        for _, p in ipairs(pool.parts) do p.alive = false end
    end
end

function pollen.ClearEmitters() emitters, pending = {}, {} end

function pollen.ClearParticles()
    ensure_init()
    for _, pool in ipairs(pool_list) do clear_pool(pool) end
end

function pollen.ClearGroups(...)
    ensure_init()
    local names = { ... }
    for _, pool in ipairs(pool_list) do
        if contains(names, pool.name) then clear_pool(pool) end
    end
end

function pollen.ClearAll()
    pollen.ClearEmitters()
    pollen.ClearParticles()
end

function pollen.Particles()
    ensure_init()
    local out = {}
    for _, e in ipairs(fx_list) do out[#out + 1] = e.name end
    return out
end

function pollen.Groups()
    ensure_init()
    local out = {}
    for _, pool in ipairs(pool_list) do out[#out + 1] = pool.name end
    return out
end

---@return table|nil { name, kind = "burst"|"emitter"|"composite", group, duration }
function pollen.Info(name)
    ensure_init()
    local e = fx_by_name[name]
    if not e then return nil end
    return {
        name = name,
        kind = e.composite and "composite" or (e.rate > 0 and "emitter" or "burst"),
        group = e.composite and "none" or e.pool.name,
        duration = e.duration,
    }
end

---Changes a field of an effect at runtime (same names and values as in the JSON).
function pollen.SetEffectParam(name, field, value)
    ensure_init()
    local e = fx_by_name[name]
    if not e then error("pollen.SetEffectParam: unknown effect '" .. tostring(name) .. "'") end
    local def = {}
    for k, v in pairs(e.def) do def[k] = v end
    def[field] = value
    local ne = compile_effect(def, e.id)
    for k, v in pairs(ne) do e[k] = v end -- in place so emitters / queued spawns see it
    link_effect(e)
    fx_dirty = true
end

---Call BEFORE the first spawn/draw. rgb = { {r,g,b} x16 } matching your palette slots.
function pollen.SetPalette(rgb) palette = rgb end

---Call BEFORE the first spawn/draw. { force_cpu = bool, cpu_capacity = n }
function pollen.SetSettings(t)
    for k, v in pairs(t) do settings[k] = v end
end

---Re-reads effects.json and rebuilds all GPU objects (clears every particle).
function pollen.Reload()
    release_resources()
    G, inited = nil, false
    pools, pool_list, fx_by_name, fx_list = {}, {}, {}, {}
    emitters, pending, last_step, fx_dirty = {}, {}, nil, true
    ensure_init()
end

---"gpu" or "cpu"
function pollen.Backend()
    ensure_init()
    return backend
end

---Live particle count of a group. GPU: reads the whole pool back (stalls) - debug only.
function pollen.CountAlive(group)
    ensure_init()
    local pool = pools[group]
    if not pool then return 0 end
    local n = 0
    if G then
        local blob = gfx.ssbo_read(pool.p, pool.capacity * PARTICLE_BYTES)
        for i = 0, pool.capacity - 1 do
            local fx = string.unpack("<f", blob, i * PARTICLE_BYTES + 29)
            if fx >= 0 then n = n + 1 end
        end
    else
        for _, p in ipairs(pool.parts) do if p.alive then n = n + 1 end end
    end
    return n
end

---Returns (particles spawned since start, active emitters)
function pollen.Count() return total_spawned, #emitters end

function pollen.Debug(dt, with_counts)
    ensure_init()
    local y = 4
    local function line(s)
        gfx.text(s, 7, y + 1, gfx.COLOR_BLACK)
        gfx.text(s, 6, y, gfx.COLOR_TRUE_WHITE)
        y = y + 10
    end
    line("pollen [" .. backend .. "]  emitters: " .. #emitters .. "  spawned: " .. total_spawned)
    if with_counts then
        for _, pool in ipairs(pool_list) do
            line(pool.name .. ": " .. pollen.CountAlive(pool.name) .. "/" .. pool.capacity)
        end
    end
    if dt and dt > 0 then line(string.format("fps %.0f", 1 / dt)) end
end

return pollen