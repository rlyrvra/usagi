#version 430 core
// GPU atmosphere in WORLD space for examples/hd2d_lighting (Ragnarok-style
// orbit camera). Particles live in 3D (y up, ground at y = 0, the diorama
// spans x 0..320, z 0..192); this shader simulates them AND projects them
// through the same camera Lua uses, so they parallax correctly as you spin.
// The scene is drawn unlit and the post shader lights it, so dust and rain
// only show inside light pools and white-hot particles bloom.
//
//   kind 0  embers    fountain off the campfire, white-hot -> orange -> dark
//   kind 1  motes     wind-blown dust in a volume; the player shoves it aside
//   kind 2  fireflies wander, then orbit the player's lantern when near
//   kind 3  sparks    stateless spiral rising off the crystal
//   kind 4  bokeh     SCREEN-space faint discs (lens dust), drawn 3x by Lua
//
// Bindings (gfx.compute_dispatch(prog, gx, 1, 1, { state, body })):
//   0 = State  6 floats / particle: sx, sy, r, g, b, a   (gpu_points_draw layout)
//   1 = Body  10 floats / particle: x, y, z, vx, vy, vz, age, maxlife, seed, aux
// Lua only seeds `seed` (0..1); aux == 0 means "never initialized".

layout(local_size_x = 256) in;

layout(std430, binding = 0) buffer State { float s[]; };
layout(std430, binding = 1) buffer Body  { float b[]; };

uniform float u_kind;
uniform float u_dt;
uniform float u_time;
uniform float u_focal;
uniform float u_zref;      // camera distance to the target (for depth fade)
uniform vec2  u_screen;
uniform vec3  u_cam;
uniform vec3  u_right;
uniform vec3  u_up;
uniform vec3  u_fwd;
uniform vec3  u_player;
uniform vec3  u_lantern;
uniform vec3  u_fire;
uniform vec3  u_crystal;
uniform vec4  u_mouse;     // world xyz, strength: +1 whirlwind, -1 blast, 0 off

uint pcg(uint v) {
    uint st = v * 747796405u + 2891336453u;
    uint w = ((st >> ((st >> 28u) + 4u)) ^ st) * 277803737u;
    return (w >> 22u) ^ w;
}
float rnd(inout uint st) {
    st = pcg(st);
    return float(st) * (1.0 / 4294967295.0);
}

vec3 wind_at(float t) {
    float w = 10.0 + 8.0 * sin(t * 0.45) + 4.0 * sin(t * 1.3);
    return vec3(w, 0.0, w * 0.3);
}

vec3 project(vec3 p) {
    vec3 d = p - u_cam;
    float zc = dot(d, u_fwd);
    float zs = max(zc, 1.0);
    return vec3(u_screen.x * 0.5 + dot(d, u_right) / zs * u_focal,
                u_screen.y * 0.5 - dot(d, u_up) / zs * u_focal, zc);
}

// Acceleration from the mouse whirlwind / blast (a vertical vortex).
vec3 whirl(vec3 pos) {
    if (u_mouse.w == 0.0) return vec3(0.0);
    vec3 d = u_mouse.xyz - pos;
    float dist = length(d) + 1.0;
    float fall = clamp(1.0 - dist / 70.0, 0.0, 1.0);
    vec3 dir = d / dist;
    vec3 tang = normalize(vec3(-dir.z + 1e-4, 0.0, dir.x));
    return (tang + dir * 0.6 + vec3(0.0, 0.4, 0.0)) * (u_mouse.w * fall * 700.0);
}

// Acceleration that pushes things away from the player's body.
vec3 shove(vec3 pos) {
    vec3 d = pos - (u_player + vec3(0.0, 8.0, 0.0));
    float dist = length(d) + 0.001;
    return d / dist * (clamp(1.0 - dist / 26.0, 0.0, 1.0) * 320.0);
}

void main() {
    uint i = gl_GlobalInvocationID.x;
    uint n = uint(b.length()) / 10u;
    if (i >= n) {
        return;
    }
    uint o = i * 10u;
    uint so = i * 6u;

    vec3 pos = vec3(b[o + 0u], b[o + 1u], b[o + 2u]);
    vec3 vel = vec3(b[o + 3u], b[o + 4u], b[o + 5u]);
    float age = b[o + 6u];
    float maxl = b[o + 7u];
    float seed = b[o + 8u];
    bool first = (b[o + 9u] == 0.0);

    uint st = pcg(floatBitsToUint(seed) ^ (i * 2654435761u) ^ floatBitsToUint(u_time));
    int k = int(u_kind + 0.5);
    float dt = u_dt;
    vec3 wind = wind_at(u_time);
    vec3 col = vec3(1.0);
    float a = 0.0;

    const vec3 VOL_LO = vec3(-20.0, 0.0, -20.0);
    const vec3 VOL_SZ = vec3(360.0, 45.0, 232.0);

    if (k == 0) { // ---- embers
        if (first || age >= maxl) {
            pos = u_fire + vec3((rnd(st) - 0.5) * 8.0, rnd(st) * 2.0, (rnd(st) - 0.5) * 8.0);
            vel = vec3((rnd(st) - 0.5) * 20.0, 20.0 + rnd(st) * 40.0, (rnd(st) - 0.5) * 20.0);
            maxl = 1.0 + rnd(st) * 2.2;
            age = 0.0;
            if (first) { // pre-warm so the fountain is already full at frame 1
                age = rnd(st) * maxl;
                pos += vel * age;
            }
        }
        vel.x += (sin(pos.y * 0.12 + u_time * 4.0 + seed * 40.0) * 30.0 + wind.x * 2.0) * dt;
        vel.z += (cos(pos.y * 0.10 + u_time * 3.3 + seed * 30.0) * 30.0 + wind.z * 2.0) * dt;
        vel.y += 8.0 * dt;
        vel *= exp(-0.4 * dt);
        vel += whirl(pos) * dt;
        pos += vel * dt;
        age += dt;
        float t = age / maxl;
        vec3 hot = vec3(1.0, 0.97, 0.88);  // near-white: the post shader blooms it
        vec3 mid = vec3(1.0, 0.55, 0.12);
        vec3 cool = vec3(0.45, 0.12, 0.06);
        col = (t < 0.2) ? mix(hot, mid, t / 0.2) : mix(mid, cool, (t - 0.2) / 0.8);
        a = 0.95 * (1.0 - smoothstep(0.55, 1.0, t));

    } else if (k == 1) { // ---- dust motes
        if (first) {
            pos = VOL_LO + vec3(rnd(st), rnd(st), rnd(st)) * VOL_SZ;
            vel = vec3(0.0);
        }
        vec3 field = vec3(sin(pos.z * 0.045 + u_time * 0.5 + seed * 6.0),
                          sin(pos.x * 0.030 + u_time * 0.7 + seed * 2.0) * 0.5,
                          cos(pos.x * 0.040 + u_time * 0.4 + seed * 3.0)) * 6.0
                   + vec3(wind.x * 0.8, 0.0, wind.z * 0.8);
        vel = mix(vel, field, 1.0 - exp(-1.5 * dt)) + (shove(pos) + whirl(pos)) * dt;
        pos += vel * dt;
        pos = mod(pos - VOL_LO, VOL_SZ) + VOL_LO;
        col = vec3(0.95, 0.88, 0.65) * (0.8 + 0.2 * sin(u_time * 1.3 + seed * 50.0));
        a = 0.25 + 0.35 * (0.5 + 0.5 * sin(u_time * 2.0 + seed * 70.0));

    } else if (k == 2) { // ---- fireflies
        if (first) {
            pos = vec3(rnd(st) * 320.0, 4.0 + rnd(st) * 26.0, rnd(st) * 192.0);
            vel = (vec3(rnd(st), rnd(st), rnd(st)) - 0.5) * 12.0;
        }
        vec3 wander = vec3(sin(u_time * 0.7 + seed * 20.0), sin(u_time * 1.1 + seed * 5.0) * 0.4,
                           cos(u_time * 0.9 + seed * 13.0)) * 14.0
                    + vec3(sin(u_time * 1.9 + seed * 7.0), 0.0, cos(u_time * 1.6 + seed * 9.0)) * 6.0;
        vec3 d = u_lantern - pos;
        float dist = length(d) + 0.01;
        float near = 1.0 - smoothstep(30.0, 120.0, dist);
        vec3 dir = d / dist;
        float radial = (dist > 16.0) ? 22.0 : -33.0; // hover at ~16 units, don't collapse
        vec3 want = wander + dir * (radial * near) + vec3(-dir.z, 0.0, dir.x) * (20.0 * near);
        vel = mix(vel, want, 1.0 - exp(-1.2 * dt)) + whirl(pos) * dt;
        pos += vel * dt;
        pos.y = clamp(pos.y, 3.0, 40.0);
        pos.xz = mod(pos.xz + 8.0, vec2(336.0, 208.0)) - 8.0;
        float blink = pow(max(0.0, sin(u_time * 1.7 + seed * 60.0)), 3.0);
        col = mix(vec3(0.75, 1.0, 0.35), vec3(1.0, 1.0, 0.95), blink);
        a = 0.2 + 0.8 * blink;

    } else if (k == 3) { // ---- crystal sparks (stateless spiral)
        float life = 1.4 + seed;
        float t = fract(u_time / life + seed * 7.0);
        float ang = u_time * (1.5 + seed * 2.0) + seed * 40.0;
        float rad = (3.0 + t * 10.0) * (0.6 + seed * 0.8);
        pos = u_crystal + vec3(cos(ang) * rad, t * 26.0, sin(ang) * rad);
        col = mix(vec3(0.88, 0.98, 1.0), vec3(0.15, 0.50, 1.0), t);
        a = 1.0 - t * t;

    } else { // ---- bokeh (k == 4): screen space, ignores the camera
        if (first) {
            pos = vec3(rnd(st) * u_screen.x, rnd(st) * u_screen.y, 0.0);
            vel = vec3(3.0 + rnd(st) * 10.0, (rnd(st) - 0.5) * 5.0, 0.0);
        }
        pos += vel * dt;
        pos.xy = mod(pos.xy + 20.0, u_screen + 40.0) - 20.0;
        col = mix(vec3(1.0, 0.78, 0.45), vec3(0.55, 0.75, 1.0), fract(seed * 7.0));
        a = 0.05; // drawn three times at different sizes -> soft-edged disc
    }

    b[o + 0u] = pos.x;
    b[o + 1u] = pos.y;
    b[o + 2u] = pos.z;
    b[o + 3u] = vel.x;
    b[o + 4u] = vel.y;
    b[o + 5u] = vel.z;
    b[o + 6u] = age;
    b[o + 7u] = maxl;
    b[o + 9u] = 1.0;

    vec2 sp = pos.xy;
    if (k != 4) {
        vec3 pr = project(pos);
        sp = pr.xy;
        if (pr.z < 10.0) {
            a = 0.0;
            sp = vec2(-1000.0);
        }
        float dn = clamp((pr.z - (u_zref - 120.0)) / 240.0, 0.0, 1.0);
        a *= mix(1.0, 0.45, dn); // far particles fade (point size is fixed per draw)
    }

    s[so + 0u] = sp.x;
    s[so + 1u] = sp.y;
    s[so + 2u] = col.r;
    s[so + 3u] = col.g;
    s[so + 4u] = col.b;
    s[so + 5u] = a;
}
