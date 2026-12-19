#version 430 core
// The galaxy integrator for examples/gpu/gpu_particles/main.lua. One thread per
// particle: gravity toward the screen center, mild damping, integrate, write
// back. The color channels ride along untouched — they are set once at init
// and the draw reads them straight from the same buffer.
//
// Bindings (from gfx.compute_dispatch(prog, gx, gy, gz, { state, vel })):
//   0 = State  6 floats per particle: x, y, r, g, b, a
//   1 = Vel    2 floats per particle: vx, vy

layout(local_size_x = 256) in;

layout(std430, binding = 0) buffer State {
    float s[]; // x, y, r, g, b, a
};
layout(std430, binding = 1) buffer Vel {
    float v[]; // vx, vy
};

uniform vec2 u_center;
uniform float u_pull;  // gravitational constant, px^3/s^2
uniform float u_dt;    // seconds

void main() {
    uint i = gl_GlobalInvocationID.x;
    // Tail threads of the last workgroup are past the particle list.
    if (i * 6u + 5u >= s.length()) {
        return;
    }

    vec2 pos = vec2(s[i * 6u + 0u], s[i * 6u + 1u]);
    vec2 vel = vec2(v[i * 2u + 0u], v[i * 2u + 1u]);

    // a = pull / dist^2 toward the center, clamped so the core never
    // slingshots a particle through the singularity.
    vec2 to_center = u_center - pos;
    float dist2 = max(dot(to_center, to_center), 100.0);
    float inv_dist = inversesqrt(dist2);
    vel += to_center * inv_dist * u_pull * inv_dist * u_dt;

    // Gentle damping: over ~20s the disc settles instead of boiling.
    vel *= exp(-0.05 * u_dt);

    pos += vel * u_dt;

    s[i * 6u + 0u] = pos.x;
    s[i * 6u + 1u] = pos.y;
    v[i * 2u + 0u] = vel.x;
    v[i * 2u + 1u] = vel.y;
}
