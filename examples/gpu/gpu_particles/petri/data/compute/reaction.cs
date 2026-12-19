#version 430 core
// Gray-Scott reaction-diffusion step for examples/gpu/gpu_particles/petri.
// One thread per grid cell per dispatch; the game runs a handful of
// dispatches per frame, ping-ponging between two SSBOs (the engine orders
// every dispatch with its own barriers, so no memoryBarrier calls from Lua).
//
//   0 = Src   2 floats / cell: u (substrate, starts 1.0), v (pattern, 0)
//   1 = Dst   same layout, written; the Lua side swaps the handles next
//             frame, so the ping-pong never round-trips through the CPU.
//
// The classic 5-point-weighted Laplacian (sides 0.2, diagonals 0.05, centre
// -1), Karl Sims' diffusion constants, and a paint brush seeded from Lua:
// u_brush_r <= 0 means "not painting". The brush is what makes this a
// garden and not a screensaver — the mouse paints fresh v straight into
// the state the diffusion then grows.

layout(local_size_x = 256) in;

layout(std430, binding = 0) readonly restrict buffer Src { float src[]; };
layout(std430, binding = 1) writeonly restrict buffer Dst { float dst[]; };

uniform float u_w;
uniform float u_h;
uniform float u_feed;
uniform float u_kill;
uniform float u_dt;      // seconds-ish per step (1.0 = the classic speed)
uniform vec4  u_brush;   // x, y cell coords, radius, mode (0 off, 1 paint, 2 erase)

uint cell(uint x, uint y) {
    // wrap-around lattice: toroidal, so patterns never hit a wall
    return (y % uint(u_h)) * uint(u_w) + (x % uint(u_w));
}

void main() {
    uint i = gl_GlobalInvocationID.x;
    if (i >= uint(u_w) * uint(u_h)) {
        return;
    }
    uint x = i % uint(u_w);
    uint y = i / uint(u_w);

    float u = src[i * 2 + 0];
    float v = src[i * 2 + 1];

    uint p;
    float lu = -u;
    float lv = -v;
    p = cell(x - 1u, y);        lu += 0.20 * src[p * 2 + 0]; lv += 0.20 * src[p * 2 + 1];
    p = cell(x + 1u, y);        lu += 0.20 * src[p * 2 + 0]; lv += 0.20 * src[p * 2 + 1];
    p = cell(x, y - 1u);        lu += 0.20 * src[p * 2 + 0]; lv += 0.20 * src[p * 2 + 1];
    p = cell(x, y + 1u);        lu += 0.20 * src[p * 2 + 0]; lv += 0.20 * src[p * 2 + 1];
    p = cell(x - 1u, y - 1u);   lu += 0.05 * src[p * 2 + 0]; lv += 0.05 * src[p * 2 + 1];
    p = cell(x + 1u, y - 1u);   lu += 0.05 * src[p * 2 + 0]; lv += 0.05 * src[p * 2 + 1];
    p = cell(x - 1u, y + 1u);   lu += 0.05 * src[p * 2 + 0]; lv += 0.05 * src[p * 2 + 1];
    p = cell(x + 1u, y + 1u);   lu += 0.05 * src[p * 2 + 0]; lv += 0.05 * src[p * 2 + 1];

    float uvv = u * v * v;
    // Karl Sims' constants: Du 0.2097, Dv 0.105
    float du = 0.2097 * lu - uvv + u_feed * (1.0 - u);
    float dv = 0.1050 * lv + uvv - (u_feed + u_kill) * v;
    u += du * u_dt;
    v += dv * u_dt;

    // The mouse brush: mode 1 seeds fresh pattern cells straight into the
    // state, mode 2 resets the cells to pure substrate (the eraser).
    if (u_brush.w > 0.5 && u_brush.z > 0.0) {
        vec2 d = vec2(float(x), float(y)) - u_brush.xy;
        if (dot(d, d) < u_brush.z * u_brush.z) {
            if (u_brush.w > 1.5) { // erase
                u = 1.0;
                v = 0.0;
            } else {               // paint
                u = 0.35;
                v = 0.90;
            }
        }
    }

    dst[i * 2 + 0] = clamp(u, 0.0, 1.0);
    dst[i * 2 + 1] = clamp(v, 0.0, 1.0);
}
