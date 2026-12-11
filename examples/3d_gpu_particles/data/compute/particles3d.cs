#version 430 core
// 3D particle integrator + camera projection for examples/particles_3d.
// One thread per particle:
//   1. gravity toward the world origin (+ optional mouse attractor/repeller)
//   2. integrate in 3D
//   3. rotate by the orbit camera, perspective-project to game pixels
//   4. write the SCREEN-space result into the buffer layout that
//      gfx.gpu_points_draw reads (x, y, r, g, b, a), shading by speed and depth.
//
// Bindings (gfx.compute_dispatch(prog, gx, 1, 1, { state, body })):
//   0 = State  6 floats / particle: sx, sy, r, g, b, a   (draw layout, output only)
//   1 = Body   6 floats / particle: x, y, z, vx, vy, vz  (simulation state)

layout(local_size_x = 256) in;

layout(std430, binding = 0) buffer State { float s[]; };
layout(std430, binding = 1) buffer Body  { float b[]; };

uniform vec2  u_screen;   // projection center, game pixels
uniform float u_focal;    // focal length, pixels
uniform float u_dist;     // camera distance from the origin
uniform vec4  u_rot;      // sin(yaw), cos(yaw), sin(pitch), cos(pitch)
uniform float u_pull;     // gravity constant (v_circ = sqrt(pull / r))
uniform float u_dt;       // seconds
uniform vec3  u_attr;     // attractor world position
uniform float u_attr_k;   // >0 attract, <0 repel, 0 off
uniform float u_vmax;     // speed that maps to the "hot" color

void main() {
    uint i = gl_GlobalInvocationID.x;
    if (i * 6u + 5u >= b.length()) {
        return;
    }

    vec3 pos = vec3(b[i * 6u + 0u], b[i * 6u + 1u], b[i * 6u + 2u]);
    vec3 vel = vec3(b[i * 6u + 3u], b[i * 6u + 4u], b[i * 6u + 5u]);

    // Inverse-square pull toward the origin, softened so the core never
    // slingshots particles: a = pull * d / |d|^3.
    vec3 to_c = -pos;
    float d2 = max(dot(to_c, to_c), 150.0);
    float inv = inversesqrt(d2);
    vel += to_c * (u_pull * inv * inv * inv) * u_dt;

    // Mouse attractor / repeller, same law with a wider softening radius.
    if (u_attr_k != 0.0) {
        vec3 to_a = u_attr - pos;
        float a2 = dot(to_a, to_a) + 400.0;
        float ia = inversesqrt(a2);
        vel += to_a * (u_attr_k * ia * ia * ia) * u_dt;
    }

    vel *= exp(-0.03 * u_dt);
    pos += vel * u_dt;

    b[i * 6u + 0u] = pos.x;
    b[i * 6u + 1u] = pos.y;
    b[i * 6u + 2u] = pos.z;
    b[i * 6u + 3u] = vel.x;
    b[i * 6u + 4u] = vel.y;
    b[i * 6u + 5u] = vel.z;

    // Orbit camera: yaw about Y, then pitch about X, then push out by u_dist.
    float x1 = pos.x * u_rot.y + pos.z * u_rot.x;
    float z1 = -pos.x * u_rot.x + pos.z * u_rot.y;
    float y2 = pos.y * u_rot.w - z1 * u_rot.z;
    float z2 = pos.y * u_rot.z + z1 * u_rot.w;
    float zv = z2 + u_dist;

    if (zv < 20.0) { // behind / too close to the camera: hide
        s[i * 6u + 0u] = -1000.0;
        s[i * 6u + 1u] = -1000.0;
        s[i * 6u + 5u] = 0.0;
        return;
    }

    float sx = u_screen.x + x1 / zv * u_focal;
    float sy = u_screen.y - y2 / zv * u_focal; // world +Y is up

    // Color: slow = cool blue, fast = hot white-orange.
    float t = clamp(length(vel) / u_vmax, 0.0, 1.0);
    vec3 col = mix(vec3(0.30, 0.45, 1.00), vec3(1.00, 0.80, 0.45), t);
    col += vec3(0.35) * t * t;

    // Depth cue: far particles dim and fade (a fixed point size means
    // brightness is the only depth signal on the GPU path).
    float dn = clamp((zv - (u_dist - 100.0)) / 200.0, 0.0, 1.0);
    col *= mix(1.0, 0.45, dn);
    float a = mix(0.95, 0.30, dn);

    s[i * 6u + 0u] = sx;
    s[i * 6u + 1u] = sy;
    s[i * 6u + 2u] = col.r;
    s[i * 6u + 3u] = col.g;
    s[i * 6u + 4u] = col.b;
    s[i * 6u + 5u] = a;
}
