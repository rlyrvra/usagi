#version 330

// =============================================================================
//  dandelion_gpu.fs  -  GPU particle layer for Usagi (GLSL 330, post-process)
//
//  Every particle is a closed-form function of (emitter record, preset record,
//  index, age).  Nothing is simulated or stored on the GPU: the Lua side only
//  uploads a handful of "emitter slots" per frame, and each pixel re-derives
//  the particles that could touch it.
//
//  Uniform budget (must stay in sync with LIMITS in dandelion_gpu.lua):
//      u_pre : MAX_PRESETS  * 9 vec4   (distinct presets alive this frame)
//      u_e   : MAX_EMITTERS * 3 vec4   (live emitter slots)
//  = 234 vec4 ~ 936 components + ~7 misc  ->  inside the 1024 GL minimum.
//
//  Emitter slot layout
//      u_e[3k+0] = ( origin.x, origin.y, age, preset + 16*flags + 64*count )
//      u_e[3k+1] = ( stagger, seed, scale, life_scale )
//      u_e[3k+2] = ( angle_offset, intensity, tint_rgb|-1, bound_px )
//  Preset record (9 vec4) is documented in dandelion_gpu.lua (pack_preset).
//
//  To combine with your own post shader (CRT, etc.), copy everything between
//  the BEGIN/END markers into it and finish with
//      finalColor = dandelion_layer(yourColor, fragTexCoord);
//  then call dandelion.SetSettings{ manage_shader = false }.
// =============================================================================

in vec2 fragTexCoord;
in vec4 fragColor;
uniform sampler2D texture0;
uniform vec4 colDiffuse;
out vec4 finalColor;

// ===================== BEGIN dandelion layer =====================
#define MAX_PRESETS  10
#define MAX_EMITTERS 40
#define MAX_COUNT    512
#define TAU          6.28318530718

uniform vec2  u_game;    // game resolution in px (usagi.GAME_W/H)
uniform vec2  u_cam;     // camera offset (screen = world - cam)
uniform float u_flip;    // 0 = auto-detect, >0 = texcoord v=1 is the top, <0 = v=0 is the top
uniform float u_snap;    // 1 = snap to game pixels (chunky), 0 = smooth at window resolution
uniform float u_debug;   // 1 = draw orientation markers (red = top-left, green = top-right)
uniform float u_n;       // number of emitter slots uploaded this frame
uniform vec4  u_pre[MAX_PRESETS * 9];
uniform vec4  u_e[MAX_EMITTERS * 3];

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

// signed distance (px) to a shape of "radius" r in local space; th = half thickness or <0 for default
float sd_shape(int s, vec2 q, float r, float th) {
    if (s == 0) { vec2 d = abs(q) - vec2(r); return max(d.x, d.y); }            // square
    if (s == 1) return length(q) - r;                                              // circle
    if (s == 2) { float t = (th > 0.0) ? th : r * 0.3; return abs(length(q) - r) - t; } // ring
    if (s == 3) {                                                                  // triangle (point up)
        const float k = 1.7320508;
        q.y = -q.y;
        q.x = abs(q.x) - r;
        q.y = q.y + r / k;
        if (q.x + k * q.y > 0.0) q = vec2(q.x - k * q.y, -k * q.x - q.y) * 0.5;
        q.x -= clamp(q.x, -2.0 * r, 0.0);
        return -length(q) * sign(q.y);
    }
    if (s == 4) return (abs(q.x) + abs(q.y) - r) * 0.70710678;                     // diamond
    if (s == 5) {                                                                  // plus
        float t = (th > 0.0) ? th : r * 0.3;
        vec2 a = abs(q);
        return min(max(a.x - r, a.y - t), max(a.x - t, a.y - r));
    }
    float sr = sqrt(max(r, 0.0));                                                  // 4-point twinkle
    vec2 b = sqrt(abs(q));
    return (b.x + b.y - sr) * sr * 0.7;
}

vec4 dandelion_layer(vec4 scene, vec2 tc) {
    // ---- screen position in game pixels (top-left origin), orientation-safe ----
    float dv = dFdy(tc.y);
    float up = (u_flip != 0.0) ? u_flip : ((dv > 0.0) ? 1.0 : -1.0);
    vec2 uv  = vec2(tc.x, (up > 0.0) ? 1.0 - tc.y : tc.y);
    vec2 gpf = uv * u_game;
    vec2 gdx = dFdx(gpf);
    vec2 gdy = dFdy(gpf);
    bool snap = u_snap > 0.5;
    vec2 gp   = snap ? floor(gpf) + 0.5 : gpf;
    float aa  = snap ? 0.0 : max(length(gdx), length(gdy));

    vec3  over_rgb = vec3(0.0);   // premultiplied "over" accumulation (emission order)
    float over_a   = 0.0;
    vec3  add_rgb  = vec3(0.0);   // additive accumulation
    int   n        = int(u_n + 0.5);

    for (int e = 0; e < n; ++e) {
        vec4 E0 = u_e[e * 3];
        vec4 E2 = u_e[e * 3 + 2];
        int pk = int(E0.w + 0.5);
        int fl = (pk >> 4) & 3;
        vec2 origin = E0.xy - (((fl & 1) != 0) ? vec2(0.0) : u_cam);
        vec2 rel = gp - origin;
        float bound = E2.w;
        if (dot(rel, rel) > bound * bound) continue;          // whole emitter is far away

        vec4 E1 = u_e[e * 3 + 1];
        int pidx  = pk & 15;
        int count = min(pk >> 6, MAX_COUNT);
        int b = pidx * 9;
        vec4 P0 = u_pre[b];     vec4 P1 = u_pre[b + 1]; vec4 P2 = u_pre[b + 2];
        vec4 P3 = u_pre[b + 3]; vec4 P4 = u_pre[b + 4]; vec4 P5 = u_pre[b + 5];
        vec4 P6 = u_pre[b + 6]; vec4 P7 = u_pre[b + 7]; vec4 P8 = u_pre[b + 8];

        float age0    = E0.z;
        float stagger = E1.x;
        uint  seed    = uint(E1.y + 0.5);
        float sc      = E1.z;
        float lscale  = E1.w;
        float eoff    = E2.x;
        float inten   = E2.y;
        vec3  tint    = (E2.z >= 0.0) ? unpack_rgb(E2.z) : vec3(1.0);

        int sh = int(P4.x + 0.5);
        int shape = sh & 15;
        int blend = sh >> 4;
        vec3 c0 = unpack_rgb(P6.x);
        vec3 c1 = unpack_rgb(P6.y);
        vec3 c2 = unpack_rgb(P6.z);
        int  em = int(P8.z + 0.5);
        int  eshape = em & 3;
        bool edge   = (em & 4) != 0;
        bool radial = (em & 8) != 0;
        float th = (P4.w > 0.0) ? P4.w * 0.5 * sc : -1.0;

        for (int i = 0; i < count; ++i) {
            float tb  = (count > 1) ? stagger * float(i) / float(count) : 0.0;
            float age = age0 - tb;
            if (age < 0.0) break;                              // later indices are born even later
            uint ui = uint(i);
            float life = mix(P0.x, P0.y, rnd(seed, ui, 0u)) * lscale;
            if (age >= life) continue;
            float p = age / life;

            // ---- spawn offset (emit shape), rotated by the emitter's angle offset ----
            vec2 eo = vec2(0.0);
            float r4 = rnd(seed, ui, 4u);
            float r5 = rnd(seed, ui, 5u);
            if (eshape == 1) {
                float a = r4 * TAU;
                float rad = edge ? P8.x : P8.x * sqrt(r5);
                eo = vec2(cos(a), sin(a)) * rad;
            } else if (eshape == 2) {
                vec2 hs = vec2(P8.x, P8.y) * 0.5;
                if (edge) {
                    float t = r4 * 2.0 * (P8.x + P8.y);
                    if (t < P8.x)                    eo = vec2(t - hs.x, -hs.y);
                    else if (t < P8.x + P8.y)        eo = vec2(hs.x, t - P8.x - hs.y);
                    else if (t < 2.0 * P8.x + P8.y)  eo = vec2(hs.x - (t - P8.x - P8.y), hs.y);
                    else                             eo = vec2(-hs.x, hs.y - (t - 2.0 * P8.x - P8.y));
                } else {
                    eo = (vec2(r4, r5) - 0.5) * vec2(P8.x, P8.y);
                }
            }
            eo *= sc;
            float ce = cos(eoff), se = sin(eoff);
            eo = vec2(eo.x * ce - eo.y * se, eo.x * se + eo.y * ce);

            // ---- launch velocity ----
            float base = (radial && dot(eo, eo) > 1e-6) ? atan(eo.y, eo.x) + P1.x : P1.x + eoff;
            float ang  = base + (rnd(seed, ui, 1u) - 0.5) * P1.y;
            float spd  = mix(P0.z, P0.w, rnd(seed, ui, 2u)) * sc;
            vec2  dir  = vec2(cos(ang), sin(ang));

            // ---- closed-form motion with linear drag k and constant acceleration g ----
            //   x(t) = v0*D + g*G,  v(t) = v0*E + g*D,  E=e^-kt, D=(1-E)/k, G=(t-D)/k
            float k = P1.z;
            float ex, D, G;
            if (k < 1e-3) {
                ex = 1.0 - k * age;
                D  = age - 0.5 * k * age * age;
                G  = 0.5 * age * age - k * age * age * age * (1.0 / 6.0);
            } else {
                ex = exp(-k * age);
                D  = (1.0 - ex) / k;
                G  = (age - D) / k;
            }
            vec2 grav = P2.xy * sc;
            vec2 off  = dir * spd * D + grav * G;
            vec2 vel  = dir * spd * ex + grav * D;

            float sw = P1.w * age;                              // swirl: rotate displacement around the spawn point
            float cs = cos(sw), sn = sin(sw);
            off = vec2(off.x * cs - off.y * sn, off.x * sn + off.y * cs);
            vel = vec2(vel.x * cs - vel.y * sn, vel.x * sn + vel.y * cs);

            if (P2.z > 0.0) {                                   // wobble (zero at birth)
                float ph1 = rnd(seed, ui, 6u) * TAU;
                float ph2 = rnd(seed, ui, 7u) * TAU;
                off += vec2(sin(age * P2.w + ph1) - sin(ph1),
                            sin(age * P2.w * 1.31 + ph2) - sin(ph2)) * P2.z * sc;
            }

            vec2 pos = origin + eo + off;
            if (snap) pos = floor(pos) + 0.5;

            // ---- size, stretch, culling ----
            float rsz = mix(P3.x, P3.y, pow(max(p, 1e-4), max(P3.w, 0.01)))
                      * (1.0 + (rnd(seed, ui, 3u) - 0.5) * 2.0 * P3.z) * sc;
            if (rsz <= 0.0) continue;

            float spd_now = length(vel);
            float f = 1.0;
            if (P4.y > 0.0) f = clamp(1.0 + P4.y * spd_now / max(2.0 * rsz, 0.5), 1.0, 32.0);
            float halo_r = (P6.w > 0.0) ? rsz * 1.5 + 2.0 : 0.0;
            vec2  d = gp - pos;
            float reach = rsz * f + halo_r + max(P4.z * sc, aa) + 1.0;
            if (dot(d, d) > reach * reach) continue;

            // ---- local frame: velocity-aligned when stretched, spinning otherwise ----
            vec2 axis;
            if (P4.y > 0.0 && spd_now > 1e-3) {
                axis = vel / spd_now;
            } else {
                float rot = P5.x * age;
                if (shape >= 3) rot += rnd(seed, ui, 8u) * TAU;
                axis = vec2(cos(rot), sin(rot));
            }
            vec2 q = vec2(dot(d, axis), dot(d, vec2(-axis.y, axis.x)));
            q.x /= f;

            float dist = sd_shape(shape, q, rsz, th);
            float w = max(P4.z * sc, aa);
            float cover = (w > 0.0) ? 1.0 - smoothstep(-w, w, dist) : step(dist, 0.0);
            float halo  = (P6.w > 0.0) ? P6.w * 0.6 * exp(-max(dist, 0.0) / (rsz * 0.75 + 1.0)) : 0.0;
            float m = max(cover, halo);
            if (m <= 0.003) continue;

            // ---- colour / alpha over life ----
            vec3 col;
            if (P7.z > 0.5) {                                   // random pick between the three stops
                float cr = rnd(seed, ui, 9u);
                col = (cr < 0.3333) ? c0 : ((cr < 0.6667) ? c1 : c2);
            } else {
                col = (p < 0.5) ? mix(c0, c1, p * 2.0) : mix(c1, c2, p * 2.0 - 1.0);
            }
            col *= tint;

            float a = mix(P7.x, P7.y, pow(max(p, 1e-4), max(P5.z, 0.01)));
            if (P5.y > 0.0) a *= smoothstep(0.0, P5.y, p);
            if (P5.w > 0.0) a *= 1.0 - P5.w * rnd(seed, ui, 100u + uint(age * 24.0));
            a *= inten * m;
            if (a <= 0.003) continue;

            if (blend == 1) add_rgb += col * a;
            else { over_rgb = col * a + over_rgb * (1.0 - a); over_a = a + over_a * (1.0 - a); }
        }
    }

    vec3 rgb = scene.rgb * (1.0 - over_a) + over_rgb + add_rgb;

    if (u_debug > 0.5) {
        if (gp.x < 6.0 && gp.y < 6.0)                    rgb = vec3(1.0, 0.1, 0.1);   // top-left = red
        if (gp.x > u_game.x - 6.0 && gp.y < 6.0)         rgb = vec3(0.1, 1.0, 0.1);   // top-right = green
    }
    return vec4(min(rgb, vec3(1.0)), scene.a);
}
// ===================== END dandelion layer =====================

void main() {
    finalColor = dandelion_layer(texture(texture0, fragTexCoord), fragTexCoord);
}