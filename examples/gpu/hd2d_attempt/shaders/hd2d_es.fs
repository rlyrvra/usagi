precision mediump float;
// HD-2D post-process: runs at WINDOW resolution on the upscaled pixel-art
// frame, so sprites stay crisp while lighting, blur and glow come out smooth.
//   1. tilt-shift depth of field with bokeh-weighted taps (bright pixels spread
//      into discs; blur grows away from a horizontal focus band)
//   2. per-pixel point lights with colored falloff + ambient color
//   3. glow: analytic haze around each light + cheap sampled bloom from
//      "emissive" pixels (near-white: min(r,g,b) > ~0.88)
//   4. saturation boost, vignette, soft highlight shoulder
// The scene is drawn UNLIT (albedo only); this shader does all the lighting.

varying vec2 fragTexCoord;
varying vec4 fragColor;
uniform sampler2D texture0;
uniform vec4 colDiffuse;

uniform vec2  u_res;      // game size in pixels
uniform float u_flip;     // 1 = fragTexCoord.y is 1 at the top of the screen
uniform float u_blur;     // tilt-shift on/off
uniform float u_bloom;    // bloom on/off
uniform vec3  u_ambient;  // ambient light color
uniform vec4  u_l0, u_l1, u_l2, u_l3, u_l4, u_l5; // x, y (game px), radius, intensity
uniform vec3  u_c0, u_c1, u_c2, u_c3, u_c4, u_c5; // light colors

float emis(vec3 c) {
    return smoothstep(0.85, 0.92, min(c.r, min(c.g, c.b)));
}

void light(vec2 p, vec4 L, vec3 C, inout vec3 lit, inout vec3 haze) {
    float f = clamp(1.0 - length(p - L.xy) / max(L.z, 1.0), 0.0, 1.0);
    float f2 = f * f;
    lit  += C * (L.w * f2);
    haze += C * (L.w * f2 * f * 0.22); // soft halo that also shows over dark ground
}

void main() {
    vec2 uv = fragTexCoord;
    float yv = mix(uv.y, 1.0 - uv.y, u_flip); // 0 = top of the game view
    vec2 p = vec2(uv.x, yv) * u_res;          // this fragment in game pixels

    // Tilt-shift: sharp band slightly below center, blurred toward top/bottom.
    float band = smoothstep(0.10, 0.55, abs(yv - 0.58));
    float blur_px = u_blur * band * 3.4;

    const int N = 20;
    vec3 base = vec3(0.0);
    float wsum = 0.0;
    vec3 glow = vec3(0.0);
    for (int i = 0; i < N; i++) {
        float fi = float(i) + 0.5;
        float a = fi * 2.39996; // golden-angle spiral
        vec2 dir = vec2(cos(a), sin(a)) * sqrt(fi / float(N));
        vec3 sb = texture2D(texture0, uv + dir * blur_px / u_res).rgb;
        float w = 1.0 + 3.0 * emis(sb); // bright pixels dominate the blur: bokeh discs
        base += sb * w;
        wsum += w;
        vec3 s = texture2D(texture0, uv + dir * 7.0 / u_res).rgb;
        glow += s * emis(s);
    }
    base /= wsum;
    glow /= float(N);

    vec3 lit = u_ambient;
    vec3 haze = vec3(0.0);
    light(p, u_l0, u_c0, lit, haze);
    light(p, u_l1, u_c1, lit, haze);
    light(p, u_l2, u_c2, lit, haze);
    light(p, u_l3, u_c3, lit, haze);
    light(p, u_l4, u_c4, lit, haze);
    light(p, u_l5, u_c5, lit, haze);
    lit += vec3(emis(base)) * 1.6; // white-hot cores ignore the darkness

    vec3 col = base * lit + haze * u_bloom + glow * (u_bloom * 2.2);

    // Atmospheric haze toward the far (top) edge, tinted by the ambient light.
    float far_amt = 1.0 - smoothstep(0.0, 0.6, yv);
    col = mix(col, u_ambient * 0.7 + vec3(0.03), far_amt * 0.22);

    float g = dot(col, vec3(0.299, 0.587, 0.114));
    col = mix(vec3(g), col, 1.15);
    float vig = 1.0 - 0.5 * smoothstep(0.30, 0.85, length((uv - 0.5) * vec2(1.0, 1.15)));
    col *= vig;
    vec3 over = max(col - 0.85, 0.0);
    col = min(col, vec3(0.85)) + over / (1.0 + over * 2.5);

    gl_FragColor = vec4(col, 1.0);
}