-- lib/dandelion_shapes.lua
-- Dandelion shape types backed by the engine's native primitives (through lib.gfx_batch).
-- Offsets are already applied: (x, y) is the shape origin on screen, `rot` is radians.
-- Shape fields: `rotation` is in multiples of PI, `start_angle`/`end_angle` are radians.
local B = require("lib.gfx_batch")
local cos, sin, floor, max = math.cos, math.sin, math.floor, math.max
local PI, TAU = math.pi, math.pi * 2

local M = {}
local flat = {}   -- scratch point list; B copies it

-- accepts { {x, y}, ... } or { x1, y1, x2, y2, ... }
local function place(raw, x, y, zoom, rot)
    local c, s, n = cos(rot), sin(rot), 0
    local nested = type(raw[1]) == "table"
    for i = 1, nested and #raw or floor(#raw / 2) do
        local px, py
        if nested then
            local p = raw[i]
            px, py = p[1] or p.x or 0, p[2] or p.y or 0
        else
            px, py = raw[2 * i - 1], raw[2 * i]
        end
        px, py = px * zoom, py * zoom
        flat[n + 1], flat[n + 2] = x + px * c - py * s, y + px * s + py * c
        n = n + 2
    end
    for i = #flat, n + 1, -1 do flat[i] = nil end
    return n / 2
end

-- `outline` or mode "ring" (with `thickness`) -> thickness; mode "line" -> 1px; else nil (filled)
local function stroke_of(ev, p, sh, zoom)
    if sh.outline then return ev(p, sh.outline) * zoom, false end
    if sh.mode == "ring" then return ev(p, sh.thickness or 1) * zoom, false end
    return nil, sh.mode == "line"
end

local D = {}

function D.polygon(ev, p, sh, x, y, color, alpha, zoom, rot)
    local raw = ev(p, sh.points)
    if type(raw) ~= "table" or place(raw, x, y, zoom, rot) < 3 then return end
    local t, thin = stroke_of(ev, p, sh, zoom)
    if t then B.poly_ex(flat, t, color, alpha)
    elseif thin then B.poly(flat, color, alpha)
    else B.poly_fill(flat, color, alpha) end
end

function D.polyline(ev, p, sh, x, y, color, alpha, zoom, rot)
    local raw = ev(p, sh.points)
    if type(raw) ~= "table" or place(raw, x, y, zoom, rot) < 2 then return end
    local t = ev(p, sh.thickness or 1) * zoom
    local taper = ev(p, sh.taper or "none")
    local closed = sh.closed and ev(p, sh.closed)
    if taper and taper ~= "none" then            -- native polylines have one width
        local n = #flat / 2
        local segs = closed and n or n - 1
        for i = 1, segs do
            local a, b = 2 * i - 1, 2 * (i % n) + 1
            local q = (i - 0.5) / segs
            local k = taper == "in" and 1 - q or taper == "out" and q or sin(q * PI)
            local w = t * k
            if w > 1.5 then B.line_ex(flat[a], flat[a + 1], flat[b], flat[b + 1], w, color, alpha)
            elseif w > 0.5 then B.line(flat[a], flat[a + 1], flat[b], flat[b + 1], color, alpha) end
        end
    elseif t > 1.5 then
        if closed then B.poly_ex(flat, t, color, alpha) else B.polyline_ex(flat, t, color, alpha) end
    elseif t > 0.5 then
        if closed then B.poly(flat, color, alpha) else B.polyline(flat, color, alpha) end
    end
end

local star = {}
function D.star(ev, p, sh, x, y, color, alpha, zoom, rot)
    local tips = max(3, floor(ev(p, sh.points or 5)))
    local outer = ev(p, sh.outer_radius or 10)
    local inner = outer * ev(p, sh.inner_ratio or 0.4)
    local base = -PI / 2 + ev(p, sh.rotation or 0) * PI
    for i = 0, tips * 2 - 1 do
        local a, r = base + i * PI / tips, i % 2 == 0 and outer or inner
        star[2 * i + 1], star[2 * i + 2] = cos(a) * r, sin(a) * r
    end
    for i = #star, tips * 4 + 1, -1 do star[i] = nil end
    place(star, x, y, zoom, rot)
    local t, thin = stroke_of(ev, p, sh, zoom)
    if t then B.poly_ex(flat, t, color, alpha)
    elseif thin then B.poly(flat, color, alpha)
    else B.poly_fill(flat, color, alpha) end
end

function D.arc(ev, p, sh, x, y, color, alpha, zoom, rot)
    local a0, a1 = ev(p, sh.start_angle or 0) + rot, ev(p, sh.end_angle or TAU) + rot
    local r, t = ev(p, sh.radius or 16) * zoom, ev(p, sh.thickness or 1) * zoom
    if r <= 0 or t <= 0 then return end
    if t > 1.5 then B.arc_ex(x, y, r, a0, a1, t, color, alpha)
    else B.arc(x, y, r, a0, a1, color, alpha) end
end

function D.pie(ev, p, sh, x, y, color, alpha, zoom, rot)
    local a0, a1 = ev(p, sh.start_angle or 0) + rot, ev(p, sh.end_angle or TAU) + rot
    local r = ev(p, sh.radius or 16) * zoom
    if r <= 0 then return end
    local t, thin = stroke_of(ev, p, sh, zoom)
    if t then B.pie_ex(x, y, r, a0, a1, t, color, alpha)
    elseif thin then B.pie(x, y, r, a0, a1, color, alpha)
    else B.pie_fill(x, y, r, a0, a1, color, alpha) end
end

function D.ring_segment(ev, p, sh, x, y, color, alpha, zoom, rot)
    local a0, a1 = ev(p, sh.start_angle or 0) + rot, ev(p, sh.end_angle or TAU) + rot
    local ri, ro = ev(p, sh.inner_radius or 0) * zoom, ev(p, sh.outer_radius or 20) * zoom
    if ri < 0.5 then
        if ro > 0 then B.pie_fill(x, y, ro, a0, a1, color, alpha) end
    elseif ro > ri then
        B.arc_ex(x, y, (ri + ro) * 0.5, a0, a1, ro - ri, color, alpha)
    end
end

function D.ellipse(ev, p, sh, x, y, color, alpha, zoom)
    local rx, ry = ev(p, sh.rx or 16) * zoom, ev(p, sh.ry or 8) * zoom
    if rx <= 0 or ry <= 0 then return end
    local t, thin = stroke_of(ev, p, sh, zoom)
    if t then B.elli_ex(x, y, rx, ry, t, color, alpha)
    elseif thin then B.elli(x, y, rx, ry, color, alpha)
    else B.elli_fill(x, y, rx, ry, color, alpha) end
end

function D.ngon(ev, p, sh, x, y, color, alpha, zoom, rot)
    local r, sides = ev(p, sh.radius or 16) * zoom, max(3, floor(ev(p, sh.sides or 6)))
    if r <= 0 then return end
    local a = ev(p, sh.rotation or 0) * PI + rot
    local t, thin = stroke_of(ev, p, sh, zoom)
    if t then B.ngon_ex(x, y, r, sides, a, t, color, alpha)
    elseif thin then B.ngon(x, y, r, sides, a, color, alpha)
    else B.ngon_fill(x, y, r, sides, a, color, alpha) end
end

function D.rrect(ev, p, sh, x, y, color, alpha, zoom)
    local w, h = ev(p, sh.width or 16) * zoom, ev(p, sh.height or 16) * zoom
    if w <= 0 or h <= 0 then return end
    local r = ev(p, sh.radius or 4) * zoom
    if sh.anchor ~= "topleft" then x, y = x - w * 0.5, y - h * 0.5 end
    local t, thin = stroke_of(ev, p, sh, zoom)
    if t then B.rrect_ex(x, y, w, h, r, t, color, alpha)
    elseif thin then B.rrect(x, y, w, h, r, color, alpha)
    else B.rrect_fill(x, y, w, h, r, color, alpha) end
end

function D.capsule(ev, p, sh, x, y, color, alpha, zoom)
    local x2, y2 = x + ev(p, sh.tx or 0) * zoom, y + ev(p, sh.ty or 0) * zoom
    local r = ev(p, sh.radius or 4) * zoom
    if r <= 0 then return end
    local t, thin = stroke_of(ev, p, sh, zoom)
    if t then B.capsule_ex(x, y, x2, y2, r, t, color, alpha)
    elseif thin then B.capsule(x, y, x2, y2, r, color, alpha)
    else B.capsule_fill(x, y, x2, y2, r, color, alpha) end
end

-- quadratic with (cx, cy); cubic when c2x / c2y are also given. All relative to the origin.
function D.bezier(ev, p, sh, x, y, color, alpha, zoom)
    local cx, cy = x + ev(p, sh.cx or 0) * zoom, y + ev(p, sh.cy or 0) * zoom
    local x2, y2 = x + ev(p, sh.tx or 0) * zoom, y + ev(p, sh.ty or 0) * zoom
    local t = ev(p, sh.thickness or 1) * zoom
    if t <= 0 then return end
    if sh.c2x or sh.c2y then
        local dx, dy = x + ev(p, sh.c2x or 0) * zoom, y + ev(p, sh.c2y or 0) * zoom
        if t > 1.5 then B.bez3_ex(x, y, cx, cy, dx, dy, x2, y2, t, color, alpha)
        else B.bez3(x, y, cx, cy, dx, dy, x2, y2, color, alpha) end
    elseif t > 1.5 then B.bez2_ex(x, y, cx, cy, x2, y2, t, color, alpha)
    else B.bez2(x, y, cx, cy, x2, y2, color, alpha) end
end

M.types = D
return M
