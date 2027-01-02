-- lib/gfx_batch.lua (v1.3.1)
-- Draw batcher. GPU twins when gfx.gpu_caps().compute, CPU batch API otherwise.
--  * Primitives (B.px, B.line, B.circ_fill, ...) take the same args as gfx.*. Consecutive
--    same-kind calls go out as ONE draw, so painter's order is exactly preserved.
--  * B.sprite groups sprites that share image/source rect/size/flip/tint/alpha/rotation into one draw.
-- Call B.flush() before any direct gfx draw and at the end of a draw pass.
--
-- v1.3 — the ordered merge queue. v1.1 kept ONE prim run and ONE sprite set
-- alive between flushes, so the moment a stream interleaved prims and sprites
-- (exactly what baked particles + procedural shapes do), the caller had to
-- B.flush() to keep painter's order — and every flush became its own draw
-- call. Android field report: the bake's sprite/prims interleave turned
-- ~5 draws/frame into one flush per particle. v1.3 keeps an ORDERED queue of
-- prim runs + sprite groups and emits in arrival order, so interleaved
-- streams batch without any flush dance: a flush is now only needed before a
-- DIRECT (non-batched) gfx draw, not for ordering. GPU-twin prim runs stay
-- eager (their pinned per-kind fill buffer cannot hold two concurrent runs),
-- which only changes the desktop compute path — Android has no compute and
-- runs the queue everywhere.
--
-- Draw-route tracing (DevMode): B.flush() writes Logger.state("gfx_batch", ...) with
-- per-frame counts of GPU vs CPU draws (prim_gpu/prim_cpu, spr_gpu/spr_cpu) plus the
-- last route taken (prim_route/prim_kind, spr_route). Inspect with the LOGGER dev tab
-- or Logger.get("gfx_batch"). Zero cost in release builds.
--
-- v1.3.1 — the exact-list + total-drain fix (the 3_3_7 bind-corruption
--   field report: "frame corruptions when there is a bind; it's just
--   supposed to be a line not cover the screen"). v1.3's pooled run shells
--   kept the PREVIOUS life's entries in o.e - a circ_fill life's 5-field
--   rows under a line_ex life's 7-field rows - and the engine batch fns
--   read the whole list via raw_len: the stale entries drew as ghosts at
--   their old coordinates (the giant bars) and any stale entry missing a
--   required field errored (nil-to-i32), which aborted flush mid-drain and
--   tore the order queue permanently (order[i] nil while n_order stood -
--   every later flush died and batched drawing went dead for the session).
--   v1.3.1 retires the previous life's entries into a per-shell pool at
--   every new run (#o.e == o.n for every run, every frame) and emits each
--   queued entry through a pcall'd module-level fn, so a failed engine
--   draw logs once and the drain CONTINUES.
--
-- GC contract (v1.3, holds in v1.3.1): after warmup (first frame) no B.* call allocates Lua tables or strings.
--   Order entries, prim run entry tables, and sprite group buffers are pooled
--   and retained for the session; steady state allocates nothing (v1.3.1's
--   per-shell entry pool reuses the retired tables too).

local B = {}
local ok_ffi, ffi = pcall(require, "ffi")
local sqrt = math.sqrt
local gfx = gfx        -- engine gfx table (stable object; mutating it is visible here)
local usagi_t = usagi  -- engine host

-- ── frame tick ──────────────────────────────────────────────
-- Sprite buffer rings recycle once per frame (keyed on usagi.elapsed changes). A reused
-- buffer is never overwritten while a deferred draw could still read it.
local free = { [true] = {}, [false] = {} }  -- sprite buffers, keyed by buffer.gpu
local used = { [true] = {}, [false] = {} }
local last_t
local function tick()
    local t = (usagi_t or {}).elapsed
    if t == last_t then return end
    last_t = t
    for gpu, u in pairs(used) do
        local f = free[gpu]
        for i = #u, 1, -1 do f[#f + 1] = u[i]; u[i] = nil end
    end
end

-- ── primitives ──────────────────────────────────────────────
-- px / line / rect_fill / circ_fill / tri_fill go to the GPU twins when available:
-- entries are flattened into an FFI float array, uploaded once, drawn with one call.
-- line_ex up to MAX_STACK px thick is stacked 1px GPU lines. The rest stays on the CPU batches
-- (circ, circ_ex, rect, rect_ex, tri, text, very thick lines).
local CAPE = 8192                     -- entries per GPU run; a full run draws early and keeps filling
local GSPEC = {
    px = { "gpu_pxs_draw", 4 }, line = { "gpu_lines_draw", 6 }, rect_fill = { "gpu_rects_fill_draw", 6 },
    circ_fill = { "gpu_circs_fill_draw", 5 }, tri_fill = { "gpu_tris_fill_draw", 8 },
}
local G                               -- nil = not probed, false = CPU only, {kind -> {draw_fn, stride}}
local function probe()
    G = false
    if not ok_ffi or not gfx.gpu_pxs_draw then return end
    local ok, caps = pcall(gfx.gpu_caps)
    if not (ok and caps and caps.compute) then return end
    -- the GPU path stages through gfx.buffer + buffer_addr (no SSBOs
    -- of its own), so the capability probe checks exactly what it uses.
    if not (gfx.buffer and gfx.buffer_addr) then return end
    G = {}
    for k, spec in pairs(GSPEC) do
        G[k] = { gfx[spec[1]], spec[2] }
    end
end

local FN = {
    px = "pxs", line = "lines", line_ex = "lines_ex",
    circ = "circs", circ_fill = "circs_fill", circ_ex = "circs_ex",
    rect = "rects", rect_fill = "rects_fill", rect_ex = "rects_ex",
    tri = "tris", tri_fill = "tris_fill", text = "texts",
    tri_ex = "tris_ex", elli = "ellis", elli_fill = "ellis_fill", elli_ex = "ellis_ex",
    polyline = "polylines", polyline_ex = "polylines_ex",
    poly = "polys", poly_fill = "polys_fill", poly_ex = "polys_ex",
    ngon = "ngons", ngon_fill = "ngons_fill", ngon_ex = "ngons_ex",
    arc = "arcs", arc_ex = "arcs_ex", pie = "pies", pie_fill = "pies_fill", pie_ex = "pies_ex",
    rrect = "rrects", rrect_fill = "rrects_fill", rrect_ex = "rrects_ex",
    capsule = "capsules", capsule_fill = "capsules_fill", capsule_ex = "capsules_ex",
    bez2 = "bez2s", bez2_ex = "bez2s_ex", bez3 = "bez3s", bez3_ex = "bez3s_ex",
}

-- ── the ordered merge queue ─────────────────────────────────
-- Entries in arrival order; each is either a CPU prim run
--   { t = "p", kind = "px", e = {entry tables}, n = count }
-- or a sprite group reference
--   { t = "s", g = group }.
-- Adjacent same-kind CPU runs merge at append (one draw); a GPU twin run of
-- a different kind between them splits them (exactly painter's order).
local order = {}                      -- active entries 1..n_order
local n_order = 0
local order_free = {}                 -- pooled entry shells

local function order_append()
    local o = order_free[n_order + 1]
    if o then
        order_free[n_order + 1] = nil
    else
        o = { e = {} }
    end
    n_order = n_order + 1
    order[n_order] = o
    return o
end

-- ── GPU twin runs (eager) ───────────────────────────────────
local scratch, g_kind, g_n, g_cur = {}, nil, 0, nil   -- per kind: { buf, p }

local function scratch_for(k)
    local s = scratch[k]
    if not s then
        local stride = GSPEC[k][2]
        local buf = gfx.buffer(CAPE * stride)
        s = { buf = buf }
        if ok_ffi and gfx.buffer_addr then
            local ok_cast, casted = pcall(ffi.cast, "float*", gfx.buffer_addr(buf))
            if ok_cast then s.p = casted end
        end
        scratch[k] = s
    end
    return s
end

-- ── per-frame draw-route tracing (DevMode only) ─────────────
local _trace = {
    prim_gpu  = 0,   -- prim flushes drawn via gfx.gpu_*_draw (buffer) this frame
    prim_cpu  = 0,   -- prim flushes drawn via gfx.<kind>(list) this frame
    prim_route = "", -- route of the last prim flush ("gpu" | "cpu" | "")
    prim_kind = "",  -- kind of the last prim flush
    spr_gpu   = 0,   -- sprite groups drawn via gfx.gpu_sspr_draw this frame
    spr_cpu   = 0,   -- sprite groups drawn via img_sspr_batch_buf / sspr_batch_buf
    spr_route = "",  -- route of the last sprite group ("gpu" | "cpu" | "")
}
local _trace_frame = nil

-- ── CPU prim runs ───────────────────────────────────────────
-- Returns a pooled entry table for kind k. Adjacent same-kind calls share one
-- run entry (and its draw); a different kind or a sprite between them starts
-- a new run. An open GPU twin run closes first: its entries are older, so
-- they draw before anything queued now.
local function slot(k)
    if g_n > 0 then B.flush() end
    local last = order[n_order]
    if last and last.t == "p" and last.kind == k then
        last.n = last.n + 1
        -- v1.3.1: entries come from the shell's pool (retired at the last
        -- new-run), never from a stale longer life of a different kind.
        local e
        if last.pool then e = table.remove(last.pool) end
        if not e then e = {} end
        last.e[last.n] = e
        return e
    end
    local o = order_append()
    o.t, o.kind, o.n = "p", k, 1
    -- v1.3.1 FIX (the 3_3_7 bind-corruption field report): a pooled shell's
    -- o.e can still hold the PREVIOUS life's entries - a different kind with
    -- a different field count. The engine batch fns read the WHOLE list via
    -- raw_len, so those stale entries drew as ghosts (old coords, the giant
    -- bars) or errored on nil fields (nil-to-i32), and the failed flush
    -- aborted mid-drain - the order queue tore (order[i] nil while n_order
    -- stood) and every later flush died: batched drawing went permanently
    -- dead. Retire the old entries into a per-shell pool (zero allocation,
    -- the tables are reused) so the list is EXACT for this life.
    local pool = o.pool
    if not pool then pool = {}; o.pool = pool end
    for j = #o.e, 1, -1 do
        pool[#pool + 1] = o.e[j]
        o.e[j] = nil
    end
    o.e[1] = table.remove(pool) or {}
    return o.e[1]
end

-- GPU twin entry: returns fill pointer + base offset. The run emits on a
-- kind switch, at cap, or at flush — eager, never queued (one pinned buffer
-- per kind cannot hold two concurrent runs).
local function gslot(k)
    if g_kind ~= k or g_n == CAPE then
        B.flush()
        g_kind, g_cur = k, scratch_for(k)
    end
    g_n = g_n + 1
    return g_cur.p, (g_n - 1) * GSPEC[k][2]
end

function B.px(x, y, c, a)
    if G == nil then probe() end
    if G then
        local r, o = gslot("px")
        r[o], r[o + 1], r[o + 2], r[o + 3] = x, y, c, a or 1
        return
    end
    local e = slot("px"); e[1], e[2], e[3], e[4] = x, y, c, a
end
function B.line(x1, y1, x2, y2, c, a)
    if G == nil then probe() end
    if G then
        local r, o = gslot("line")
        r[o], r[o + 1], r[o + 2], r[o + 3], r[o + 4], r[o + 5] = x1, y1, x2, y2, c, a or 1
        return
    end
    local e = slot("line"); e[1], e[2], e[3], e[4], e[5], e[6] = x1, y1, x2, y2, c, a
end
function B.rect_fill(x, y, w, h, c, a)
    if G == nil then probe() end
    if G then
        local r, o = gslot("rect_fill")
        r[o], r[o + 1], r[o + 2], r[o + 3], r[o + 4], r[o + 5] = x, y, w, h, c, a or 1
        return
    end
    local e = slot("rect_fill"); e[1], e[2], e[3], e[4], e[5], e[6] = x, y, w, h, c, a
end
function B.circ_fill(x, y, rad, c, a)
    if G == nil then probe() end
    if G then
        local r, o = gslot("circ_fill")
        r[o], r[o + 1], r[o + 2], r[o + 3], r[o + 4] = x, y, rad, c, a or 1
        return
    end
    local e = slot("circ_fill"); e[1], e[2], e[3], e[4], e[5] = x, y, rad, c, a
end
function B.tri_fill(x1, y1, x2, y2, x3, y3, c, a)
    if G == nil then probe() end
    if G then
        local r, o = gslot("tri_fill")
        r[o], r[o + 1], r[o + 2], r[o + 3], r[o + 4], r[o + 5], r[o + 6], r[o + 7] = x1, y1, x2, y2, x3, y3, c, a or 1
        return
    end
    local e = slot("tri_fill"); e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8] = x1, y1, x2, y2, x3, y3, c, a
end

-- shortcut: thick lines are N stacked 1px GPU lines (diagonals can double or gap a pixel); above MAX_STACK they use CPU lines_ex, lift with a gpu_lines_ex_draw
local MAX_STACK = 6
function B.line_ex(x1, y1, x2, y2, t, c, a)
    if G == nil then probe() end
    if G and t <= MAX_STACK then
        if t <= 1.5 then return B.line(x1, y1, x2, y2, c, a) end
        local nx, ny = y1 - y2, x2 - x1       -- perpendicular to the line
        local len = sqrt(nx * nx + ny * ny)
        if len < 1e-6 then return end
        nx, ny = nx / len, ny / len
        local steps = math.floor(t + 0.5)
        for q = 1, steps do
            local off = q - (steps + 1) * 0.5
            B.line(x1 + nx * off, y1 + ny * off, x2 + nx * off, y2 + ny * off, c, a)
        end
        return
    end
    local e = slot("line_ex"); e[1], e[2], e[3], e[4], e[5], e[6], e[7] = x1, y1, x2, y2, t, c, a
end

-- CPU-only kinds
function B.circ(x, y, r, c, a)
    local e = slot("circ"); e[1], e[2], e[3], e[4], e[5] = x, y, r, c, a
end
function B.circ_ex(x, y, r, t, c, a)
    local e = slot("circ_ex"); e[1], e[2], e[3], e[4], e[5], e[6] = x, y, r, t, c, a
end
function B.rect(x, y, w, h, c, a)
    local e = slot("rect"); e[1], e[2], e[3], e[4], e[5], e[6] = x, y, w, h, c, a
end
function B.rect_ex(x, y, w, h, t, c, a)
    local e = slot("rect_ex"); e[1], e[2], e[3], e[4], e[5], e[6], e[7] = x, y, w, h, t, c, a
end
function B.tri(x1, y1, x2, y2, x3, y3, c, a)
    local e = slot("tri"); e[1], e[2], e[3], e[4], e[5], e[6], e[7], e[8] = x1, y1, x2, y2, x3, y3, c, a
end

-- gfx.texts is base size only, so scale 1 / rotation 0 batches; anything else draws directly.
function B.text_ex(text, x, y, scale, rot, c, a)
    if scale == 1 and rot == 0 then
        local e = slot("text"); e[1], e[2], e[3], e[4], e[5] = text, x, y, c, a
    else
        B.flush()
        gfx.text_ex(text, x, y, scale, rot, c, a)
    end
end

---True when the GPU twins are active (probes on first call).
function B.has_gpu()
    if G == nil then probe() end
    return G ~= false
end

-- ── sprites ─────────────────────────────────────────────────
-- A group is: same image, source rect, size, flip, tint, alpha AND rotation
-- (the batch API applies one rotation to every sprite in a call).
-- GPU path (gfx.gpu_sspr_draw): root sheet, rotation 0 only. Everything else uses the pinned
-- gfx.buffer + *_batch_buf CPU path (named images and rotated sprites).
-- Buffers live in small reused pools, never one per group; a group holds one only while it has sprites queued.
-- Groups are retained for the session: flush zeroes g.n/g.b per group but keeps the table,
-- so a recurring signature (same sheet/frame/size/tint across frames) costs zero allocations.
-- shortcut: only identical angles share a group, so unique angles are one call each; bucket angles in B.sprite if that shows up in profiling
local CAP, CAPG = 256, 2048                 -- sprites per CPU / GPU buffer; a full group draws early and keeps filling
local groups = {}          -- img -> ssx -> ssy -> rot -> {groups}; retained, never wholesale-reset
local group_count = 0

-- Last group returned by find_group: consecutive B.sprite calls almost always hit the same
-- group (one archetype chunk = one frame = one signature), so this skips the nested table
-- lookups and the per-bucket linear scan entirely.
local last_group = nil

local GPU_SPR                               -- nil = not probed
local function gpu_spr()
    if GPU_SPR == nil then
        GPU_SPR = false
        if ok_ffi and gfx.gpu_sspr_draw then
            local ok, caps = pcall(gfx.gpu_caps)
            GPU_SPR = (ok and caps and caps.compute) and true or false
        end
    end
    return GPU_SPR
end

local function take(want)
    tick()
    local b = table.remove(free[want])
    if b then return b end
    if want then
        -- engine-pinned gfx.buffer (CAPG * 2 floats) filled through the
        -- buffer_addr FFI pointer; gpu_sspr_draw(buf, cnt, ...) stages the copy
        -- engine-side. gfx.buffer cannot fail at fixed capacity, so the old
        -- ssbo_create failure fallback is gone.
        local buf = gfx.buffer(CAPG * 2)
        local p
        if ok_ffi and gfx.buffer_addr then
            local ok_cast, casted = pcall(ffi.cast, "float*", gfx.buffer_addr(buf))
            if ok_cast then p = casted end
        end
        return { gpu = true, cap = CAPG, buf = buf, p = p }
    end
    local buf = gfx.buffer(CAP * 2)
    local p
    if ok_ffi and gfx.buffer_addr then
        local ok_cast, casted = pcall(ffi.cast, "float*", gfx.buffer_addr(buf))
        if ok_cast then p = casted end
    end
    return { gpu = false, cap = CAP, buf = buf, p = p }
end

local function find_group(img, ssx, ssy, sw, sh, dw, dh, fx, fy, tint, alpha, rot)
    local lg = last_group
    if lg and lg.img == img and lg.ssx == ssx and lg.ssy == ssy and lg.sw == sw
        and lg.sh == sh and lg.dw == dw and lg.dh == dh and lg.fx == fx
        and lg.fy == fy and lg.tint == tint and lg.alpha == alpha and lg.rot == rot then
        return lg
    end
    local k = img or true             -- true = the root sprites.png
    local a = groups[k]
    if not a then a = {}; groups[k] = a end
    local b = a[ssx]
    if not b then b = {}; a[ssx] = b end
    local c = b[ssy]
    if not c then c = {}; b[ssy] = c end
    local lst = c[rot]
    if not lst then lst = {}; c[rot] = lst end
    for i = 1, #lst do
        local g = lst[i]
        if g.sw == sw and g.sh == sh and g.dw == dw and g.dh == dh and g.fx == fx
            and g.fy == fy and g.tint == tint and g.alpha == alpha then
            last_group = g
            return g
        end
    end
    local g = { img = img, ssx = ssx, ssy = ssy, sw = sw, sh = sh, dw = dw, dh = dh,
                fx = fx, fy = fy, tint = tint, alpha = alpha, rot = rot, n = 0 }
    group_count = group_count + 1
    lst[#lst + 1] = g
    last_group = g
    return g
end

local function draw_group(g)
    local b, cnt = g.b, g.n
    if b.gpu then
        gfx.gpu_sspr_draw(b.buf, cnt, g.ssx, g.ssy, g.sw, g.sh, g.dw, g.dh, g.fx, g.fy, g.tint, g.alpha)
        _trace.spr_gpu = _trace.spr_gpu + 1
        _trace.spr_route = "gpu"
    elseif g.img then
        gfx.img_sspr_batch_buf(g.img, b.buf, cnt, g.ssx, g.ssy, g.sw, g.sh,
            g.dw, g.dh, g.fx, g.fy, g.rot, g.tint, g.alpha)
        _trace.spr_cpu = _trace.spr_cpu + 1
        _trace.spr_route = "cpu"
    else
        gfx.sspr_batch_buf(b.buf, cnt, g.ssx, g.ssy, g.sw, g.sh,
            g.dw, g.dh, g.fx, g.fy, g.rot, g.tint, g.alpha)
        _trace.spr_cpu = _trace.spr_cpu + 1
        _trace.spr_route = "cpu"
    end
    local pl = used[b.gpu]            -- recycled on the next frame, not this one
    pl[#pl + 1] = b
    g.n, g.b = 0, nil
end

---(x, y) is the destination top-left. `rot` is radians (default 0). `img` is nil for the root sheet.
function B.sprite(img, ssx, ssy, sw, sh, x, y, dw, dh, fx, fy, tint, alpha, rot)
    if g_n > 0 then B.flush() end     -- an open GPU twin run is older: draw it first
    rot = rot or 0
    if rot ~= rot then rot = 0 end    -- NaN can't be a table key
    local g = find_group(img, ssx, ssy, sw, sh, dw, dh, fx and true or false, fy and true or false, tint, alpha, rot)
    if not g.b then                   -- first sprite of this group this flush
        g.b = take(not img and rot == 0 and gpu_spr())
        -- the group enters the ordered queue at its first sprite; further
        -- sprites of the same group just append positions
        local o = order_append()
        o.t, o.g = "s", g
    end
    local b = g.b
    if g.n == b.cap then
        -- a full segment draws itself (same behavior as v1.1's early draw);
        -- the queue entry stays valid — it holds the GROUP, and the group
        -- picks up a fresh buffer right here for the next segment.
        draw_group(g)
        b = take(not img and rot == 0 and gpu_spr())
        g.b = b
    end
    local c = g.n
    if b.p then
        b.p[2 * c], b.p[2 * c + 1] = x, y
    else
        b.buf:put(c, x, y)
    end
    g.n = c + 1
    return b.gpu                      -- true = this sprite goes out through the GPU draw
end

-- NOTE (v1.3): a sprite group that FILLS its buffer mid-queue draws itself
-- immediately (draw_group above) and keeps queueing into a fresh buffer —
-- the queue entry stays valid because draw_group re-used the same group
-- object; the second segment draws via the SAME order entry only if it is
-- still the one queued. It is: the entry holds the group, and the group's
-- buffer was replaced by take() — re-read at emit time. Correct and cheap.

-- v1.3.1: one queued entry's emit (prim run or sprite group), hoisted so
-- the flush loop's pcall passes a plain function + args (no closures).
local function emit_one(o)
    if o.t == "p" then
        gfx[FN[o.kind]](o.e)
        _trace.prim_cpu = _trace.prim_cpu + 1
        _trace.prim_route = "cpu"
        _trace.prim_kind = o.kind
    else
        local g = o.g
        if g.n > 0 then draw_group(g) end
    end
end
local _drain_warned = false

function B.flush()
    local t = (usagi_t or {}).elapsed
    if t ~= _trace_frame then
        _trace_frame = t
        _trace.prim_gpu = 0; _trace.prim_cpu = 0; _trace.prim_route = ""; _trace.prim_kind = ""
        _trace.spr_gpu = 0; _trace.spr_cpu = 0; _trace.spr_route = ""
    end
    -- 1. queued entries in arrival order (CPU prim runs + sprite groups).
    -- v1.3.1: emit_one is a module-level fn so the per-entry pcall allocates
    -- nothing (the GC contract). A failed engine draw logs once and the drain
    -- CONTINUES - an aborted drain tore the queue permanently (order[i] nil
    -- while n_order stood) and killed batched drawing for the session.
    for i = 1, n_order do
        local o = order[i]
        local ok, err = pcall(emit_one, o)
        if not ok and not _drain_warned then
            _drain_warned = true
            print("[gfx_batch] draw skipped: " .. tostring(err))
        end
        order_free[i] = o
        order[i] = nil
    end
    n_order = 0
    _drain_warned = false
    last_group = nil
    -- 2. the open GPU twin run: its entries are the newest, they draw last.
    if g_n > 0 then
        local g = G and G[g_kind]
        if g then
            g[1](g_cur.buf, g_n)               -- engine stages + draws in one call
            _trace.prim_gpu = _trace.prim_gpu + 1
            _trace.prim_route = "gpu"
            _trace.prim_kind = g_kind
        end
        g_n, g_kind = 0, nil
    end
    if group_count > 1024 then
        groups, last_group, group_count = {}, nil, 0
    end
end

-- ── v1.2.0: native shapes (CPU batches). Arguments match gfx.<name>. ──
local function fixed(k)
    return function(a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11)
        local e = slot(k)
        e[1], e[2], e[3], e[4], e[5], e[6] = a1, a2, a3, a4, a5, a6
        e[7], e[8], e[9], e[10], e[11] = a7, a8, a9, a10, a11
    end
end
for _, k in ipairs({ "tri_ex", "elli", "elli_fill", "elli_ex", "ngon", "ngon_fill", "ngon_ex",
    "arc", "arc_ex", "pie", "pie_fill", "pie_ex", "rrect", "rrect_fill", "rrect_ex",
    "capsule", "capsule_fill", "capsule_ex", "bez2", "bez2_ex", "bez3", "bez3_ex" }) do
    B[k] = fixed(k)
end

-- point lists are copied into a pooled table, so callers may reuse theirs
local function points_entry(k, points)
    local e = slot(k)
    local p = e.points
    if not p then p = {}; e.points = p end
    local n = #points
    for i = 1, n do p[i] = points[i] end
    for i = #p, n + 1, -1 do p[i] = nil end
    e[1] = p
    return e
end
for _, k in ipairs({ "polyline", "poly", "poly_fill" }) do
    B[k] = function(points, c, a)
        local e = points_entry(k, points); e[2], e[3] = c, a
    end
end
for _, k in ipairs({ "polyline_ex", "poly_ex" }) do
    B[k] = function(points, t, c, a)
        local e = points_entry(k, points); e[2], e[3], e[4] = t, c, a
    end
end

function B.init(runs)
    if G == nil then probe() end
    if not G then return end
    -- the prim path holds one fill buffer per kind, allocated lazily
    -- by scratch_for on first use; `runs` no longer sizes anything (kept for
    -- API compatibility). Warm the buffers eagerly if a game calls this.
    for k in pairs(GSPEC) do
        scratch_for(k)
    end
end

return B
