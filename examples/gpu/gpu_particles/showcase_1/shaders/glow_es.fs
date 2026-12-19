precision mediump float;
// Post-process for the particle showcase: bloom on the bright particles,
// a shockwave ripple that refracts the whole frame, chromatic aberration that
// kicks on explosions, and a vignette. The particles themselves are drawn by
// the engine's GPU particle pool; this just makes them glow.

varying vec2 fragTexCoord;
varying vec4 fragColor;
uniform sampler2D texture0;
uniform vec4 colDiffuse;

uniform vec2  u_res;    // game size in pixels
uniform float u_flip;   // 1 = fragTexCoord.y is 1 at the top of the screen
uniform float u_bloom;  // bloom strength
uniform float u_aberr;  // chromatic aberration amount (0.0 - ~0.03)
uniform vec4  u_shock;  // x, y (game px), radius (px), strength (px of refraction)

vec3 tex(vec2 uv) { return texture2D(texture0, uv).rgb; }

void main() {
    vec2 uv = fragTexCoord;
    float yv = mix(uv.y, 1.0 - uv.y, u_flip);
    vec2 p = vec2(uv.x, yv) * u_res;

    // Shockwave: pixels near the expanding ring are pushed outward.
    vec2 dv = p - u_shock.xy;
    float d = length(dv);
    float x = (d - u_shock.z) / 14.0;
    float band = exp(-x * x);
    vec2 off = dv / max(d, 0.001) * (band * u_shock.w);
    vec2 uoff = vec2(off.x, mix(off.y, -off.y, u_flip)) / u_res;
    vec2 suv = uv - uoff;

    // Chromatic aberration, growing toward the screen edges.
    vec2 ca = (suv - 0.5) * u_aberr;
    vec3 col = vec3(tex(suv + ca).r, tex(suv).g, tex(suv - ca).b);

    // Two-ring spiral bloom from the bright pixels.
    vec3 bl = vec3(0.0);
    const int N = 16;
    for (int i = 0; i < N; i++) {
        float fi = float(i) + 0.5;
        float a = fi * 2.39996;
        vec2 dir = vec2(cos(a), sin(a)) * sqrt(fi / float(N));
        bl += max(tex(suv + dir * 5.0 / u_res) - 0.55, 0.0);
        bl += max(tex(suv + dir * 14.0 / u_res) - 0.55, 0.0) * 0.8;
    }
    col += bl / float(N) * (u_bloom * 1.6);

    float vig = 1.0 - 0.45 * smoothstep(0.35, 0.9, length((uv - 0.5) * vec2(1.0, 1.1)));
    col *= vig;
    vec3 over = max(col - 0.85, 0.0);
    col = min(col, vec3(0.85)) + over / (1.0 + over * 2.5);
    gl_FragColor = vec4(col, 1.0);
}