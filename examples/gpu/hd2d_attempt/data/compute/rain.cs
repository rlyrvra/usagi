#version 430 core
// World-space GPU rain for examples/hd2d_lighting. Drops fall in 3D, are
// projected through the orbit camera, and splash as a short flat line on the
// ground plane (y = 0) - so spinning the camera foreshortens them correctly.
// Output is the row layout of gfx.gpu_lines_draw: x1, y1, x2, y2, slot, alpha.
//
//   0 = Lines  6 floats / drop (draw layout, output only)
//   1 = Body  10 floats / drop: x, y, z, vx, vy, vz, splash, -, seed, aux

layout(local_size_x = 256) in;

layout(std430, binding = 0) buffer Lines { float ln[]; };
layout(std430, binding = 1) buffer Body  { float b[]; };

uniform float u_dt;
uniform float u_time;
uniform float u_slot;     // palette slot for the streaks (a non-glowing gray)
uniform float u_focal;
uniform float u_zref;
uniform vec2  u_screen;
uniform vec3  u_cam;
uniform vec3  u_right;
uniform vec3  u_up;
uniform vec3  u_fwd;

uint pcg(uint v) {
    uint st = v * 747796405u + 2891336453u;
    uint w = ((st >> ((st >> 28u) + 4u)) ^ st) * 277803737u;
    return (w >> 22u) ^ w;
}
float rnd(inout uint st) {
    st = pcg(st);
    return float(st) * (1.0 / 4294967295.0);
}

vec3 project(vec3 p) {
    vec3 d = p - u_cam;
    float zc = dot(d, u_fwd);
    float zs = max(zc, 1.0);
    return vec3(u_screen.x * 0.5 + dot(d, u_right) / zs * u_focal,
                u_screen.y * 0.5 - dot(d, u_up) / zs * u_focal, zc);
}

void main() {
    uint i = gl_GlobalInvocationID.x;
    uint n = uint(b.length()) / 10u;
    if (i >= n) {
        return;
    }
    uint o = i * 10u;
    uint lo = i * 6u;

    vec3 pos = vec3(b[o + 0u], b[o + 1u], b[o + 2u]);
    vec3 vel = vec3(b[o + 3u], b[o + 4u], b[o + 5u]);
    float splash = b[o + 6u];
    float seed = b[o + 8u];
    bool first = (b[o + 9u] == 0.0);

    uint st = pcg(floatBitsToUint(seed) ^ (i * 2654435761u) ^ floatBitsToUint(u_time));
    float wind = 22.0 + 14.0 * sin(u_time * 0.3) + 6.0 * sin(u_time * 1.1);
    float alpha = 0.22 + 0.40 * fract(seed * 13.0);

    bool respawn = first;
    if (!first && splash > 0.0) {
        splash -= u_dt;
        if (splash <= 0.0) respawn = true;
    }
    if (respawn) {
        pos.x = -16.0 + rnd(st) * 336.0;
        pos.z = -4.0 + rnd(st) * 200.0;
        pos.y = first ? rnd(st) * 130.0 : 110.0 + rnd(st) * 30.0;
        vel = vec3(wind, -(300.0 + rnd(st) * 120.0), wind * 0.3);
        splash = 0.0;
    }

    vec3 p1, p2;
    float a;
    if (splash > 0.0) { // flat splash flash, drawn along the screen-right ground axis
        vec3 rg = normalize(vec3(u_right.x, 0.0, u_right.z));
        p1 = pos - rg * 2.5;
        p2 = pos + rg * 2.5;
        a = alpha * splash / 0.18;
        if (pos.x < 0.0 || pos.x > 320.0 || pos.z < 0.0 || pos.z > 192.0) a = 0.0;
    } else {
        vel.x = wind;
        vel.z = wind * 0.3;
        pos += vel * u_dt;
        if (pos.y <= 0.0) {
            pos.y = 0.0;
            splash = 0.18;
        }
        p2 = pos;
        p1 = pos - normalize(vel) * (8.0 + length(vel) * 0.02);
        a = alpha;
    }

    vec3 s1 = project(p1);
    vec3 s2 = project(p2);
    if (s1.z < 10.0 || s2.z < 10.0) {
        a = 0.0;
        s1 = vec3(-1000.0);
        s2 = vec3(-1000.0);
    }
    float dn = clamp((s2.z - (u_zref - 120.0)) / 240.0, 0.0, 1.0);
    a *= mix(1.0, 0.45, dn);

    b[o + 0u] = pos.x;
    b[o + 1u] = pos.y;
    b[o + 2u] = pos.z;
    b[o + 3u] = vel.x;
    b[o + 4u] = vel.y;
    b[o + 5u] = vel.z;
    b[o + 6u] = splash;
    b[o + 9u] = 1.0;

    ln[lo + 0u] = s1.x;
    ln[lo + 1u] = s1.y;
    ln[lo + 2u] = s2.x;
    ln[lo + 3u] = s2.y;
    ln[lo + 4u] = u_slot;
    ln[lo + 5u] = a;
}
