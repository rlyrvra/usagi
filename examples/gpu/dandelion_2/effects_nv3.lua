-- effects_nv3.lua: GPU port of nv3.thunder_cathedral
--
-- Mapping from the original dandelion particle:
--   circle flash / core / ring / outline  -> native GPU particles (size + alpha lerp)
--   12 spark "line" shapes                -> native "spark" particles (closed-form gravity)
--   bolts (jagged, reseeded at 16 Hz)     -> dotted lines, baked into 1/16 s time slices
--                                            (slice k uses seed + k, exactly like floor(age*16))
-- vars: H (bolt height, 120), seed, quality (dot spacing multiplier, 1 = default; 2 = half the dots)
local dand = require("dandelion_gpu")

local C = gfx
local WHITE, BLUE, DARK_BLUE = C.COLOR_TRUE_WHITE, C.COLOR_BLUE, C.COLOR_DARK_BLUE
local LIGHT_GRAY, DARK_GRAY, YELLOW = C.COLOR_LIGHT_GRAY, C.COLOR_DARK_GRAY, C.COLOR_YELLOW

local D = 0.6          -- duration
local STEP = 1 / 16    -- bolt re-roll interval
local hash = dand.hash

local function clamp(v, lo, hi) return v < lo and lo or (v > hi and hi or v) end

-- one flicker slice of every bolt, evaluated for age [k*STEP, (k+1)*STEP)
local function bolt_slice(x, y, seed, H, k, q)
    local t0 = k * STEP
    local t1 = math.min((k + 1) * STEP, D)
    local life = t1 - t0
    local p0, p1 = t0 / D, t1 / D
    local f0, f1 = 1 - p0, 1 - p1
    local sd = seed + k
    local fade0 = clamp((1 - p0) / 0.4, 0, 1)
    local fade1 = clamp((1 - p1) / 0.4, 0, 1)
    local out = {}

    -- static dim bolt (seed = self.seed), only once p > 0.25
    if p0 > 0.25 then
        dand.Bolt(out, x, y - H, 0, H, { segments = 10, jitter = 14, seed = seed,
            color = BLUE, glow = DARK_BLUE, alpha = 0.4 * f0, alpha_end = 0.4 * f1,
            life = life, quality = q })
    end
    -- flickering main bolt
    dand.Bolt(out, x, y - H, 0, H, { segments = 10, jitter = 14, seed = sd,
        color = WHITE, glow = BLUE, alpha = fade0, alpha_end = fade1, life = life, quality = q })

    -- 6 branches
    for i = 1, 6 do
        local s = 2 + math.floor(hash(sd, i + 500) * 7)
        local off = (hash(sd, s) - 0.5) * 28
        local ox = -off
        local oy = -H + H * s / 10
        local sg = (i % 2 == 0) and 1 or -1
        local ang = 1.5708 + sg * (0.35 + hash(sd, i + 520) * 0.8)
        local bl = 35 + hash(sd, i + 540) * 45
        local btx, bty = math.cos(ang) * bl, math.sin(ang) * bl
        local bsd = sd + i * 13

        dand.Bolt(out, x + ox, y + oy, btx, bty, { segments = 6, jitter = 8, seed = bsd,
            color = LIGHT_GRAY, glow = DARK_BLUE, alpha = 0.9 * fade0, alpha_end = 0.9 * fade1,
            life = life, quality = q })

        for j = 1, 2 do
            local s2 = 2 + (j - 1) * 2
            local boff = (hash(bsd, s2) - 0.5) * 16
            local wx = ox + btx * s2 / 6 + (-bty / bl) * boff
            local wy = oy + bty * s2 / 6 + (btx / bl) * boff
            local ta = ang + (j == 1 and -1 or 1) * 0.9
            local tl = 14 + hash(bsd, j + 9) * 14
            dand.Bolt(out, x + wx, y + wy, math.cos(ta) * tl, math.sin(ta) * tl,
                { segments = 4, jitter = 4, seed = bsd + j * 5, color = BLUE,
                  alpha = 0.7 * fade0, alpha_end = 0.7 * fade1, life = life, quality = q })
        end
    end
    return out
end

dand.Procedural("nv3.thunder_cathedral", function(x, y, vars, lib)
    local H = vars.H or 120
    local seed = vars.seed
    local q = vars.quality or 1

    -- smooth, non-flickering parts: one batch of native GPU particles
    local flat = {
        -- big white flash (radius 160, alpha 0.25*clamp(1-p*10)) -> dies at p = 0.1
        { x = x, y = y, shape = "disc", size = 320, life = 0.06, color = WHITE,
          alpha = 0.25, alpha_end = 0 },
        -- white core (radius 6*f while f > 0.4 -> 0.36 s)
        { x = x, y = y, shape = "disc", size = 12, size_end = 5, life = 0.36, color = WHITE },
        -- expanding blue ring (radius 6 + p*40)
        { x = x, y = y, shape = "ring", size = 12, size_end = 92, ring_w = 2, life = D,
          color = BLUE, alpha = 1, alpha_end = 0 },
        -- static outline (radius 8)
        { x = x, y = y, shape = "ring", size = 16, ring_w = 1, life = D,
          color = DARK_GRAY, alpha = 0.5 },
    }
    -- 12 sparks: pos = cos/sin(a)*spd*p + (0, 70*p^2)
    for i = 1, 12 do
        local a = -1.5708 + (hash(seed, i) - 0.5) * 2.8
        local spd = 30 + hash(seed, i + 9) * 60
        flat[#flat + 1] = { x = x, y = y, shape = "spark",
            vx = math.cos(a) * spd / D, vy = math.sin(a) * spd / D,
            ay = 140 / (D * D),
            size = 3, size_end = 0.5, life = D,
            color = WHITE, color_end = YELLOW, alpha = 1, alpha_end = 0 }
    end
    lib.SpawnRaw(flat)

    -- flickering bolts: one baked slice per 1/16 s
    local slices = math.ceil(D / STEP - 1e-6)
    lib.SpawnRaw(bolt_slice(x, y, seed, H, 0, q))
    for k = 1, slices - 1 do
        lib.At(k * STEP, function() lib.SpawnRaw(bolt_slice(x, y, seed, H, k, q)) end)
    end
end)