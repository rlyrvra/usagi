#version 430 core
// Present pass for examples/gpu/gpu_particles/petri: reads the reaction state
// SSBO and colour-maps it into the engine's named image "board" (320x180,
// r8g8b8a8) through an image unit (imageStore). gfx.img("board") then draws
// it like any image; the engine's post-dispatch barrier makes the writes
// visible to that texture fetch.
//
//   0 = Src   2 floats / cell: u, v — the same layout reaction.cs writes
//
// Mapping: u ~ 1 means untouched substrate (dark background); where the
// pattern grows it consumes u (the teal mid tone) and v lights the amber
// pattern with a white-hot core at high density.

layout(local_size_x = 256) in;

layout(std430, binding = 0) readonly restrict buffer Src { float src[]; };
layout(rgba8, binding = 0) writeonly restrict uniform image2D u_img;

uniform float u_w;
uniform float u_h;
uniform vec3 u_a;   // background (untouched substrate)
uniform vec3 u_b;   // mid tone (u consumed by the pattern)
uniform vec3 u_c;   // pattern colour (v present)
uniform float u_hot; // 0/1: the white-hot core highlight

void main() {
    uint i = gl_GlobalInvocationID.x;
    if (i >= uint(u_w) * uint(u_h)) {
        return;
    }
    uint x = i % uint(u_w);
    uint y = i / uint(u_w);

    float u = src[i * 2 + 0];
    float v = src[i * 2 + 1];

    vec3 col = u_a;
    col += u_b * clamp(1.0 - u, 0.0, 1.0) * 1.6;
    col = mix(col, u_c, clamp(v * 1.8, 0.0, 1.0));
    if (u_hot > 0.5) {
        col += vec3(0.55) * smoothstep(0.32, 0.85, v);
    }

    // Grid row 0 IS the image's first row — raylib textures are top-left
    // origin, same as the game's pixel coordinates, so no flip in either
    // direction (the smoke probe paints a known corner and checks it lands
    // there, which pins this mapping in CI).
    imageStore(u_img, ivec2(int(x), int(y)), vec4(col, 1.0));
}
