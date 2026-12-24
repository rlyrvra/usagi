-- Usagi benchmark harness.
-- Method: fixed iteration count per run (calibrated to ~200ms), 3 warmup trials
-- discarded, GC before every measured trial, 15 trials, report min + median.
-- Prints one line per benchmark + full JSON to stdout; also saves via usagi.save.

local os_clock = (type(os) == "table") and os.clock or nil
local clock = os_clock and function() return os.clock() end
                     or function() return usagi.elapsed end
local CLOCK_NAME = os_clock and "os.clock" or "usagi.elapsed"
-- shortcut: without os.clock, usagi.elapsed is frame-granular; upgrade by
-- running the benchmark over many frames per trial if os.clock is missing.

Bench = Bench or {}

local CFG = {
  warmup_trials   = 3,
  measured_trials = 15,
  target_seconds  = 0.2,   -- per trial; ~0.5% resolution if os.clock=1ms, ~7% if 15ms
  pilot_iters     = 1000,
}

-- Each WORK[name](n) is a pure function of n. Return a value so a hypothetical
-- optimizing runtime cannot drop the loop (Usagi is Lua 5.5 — this is style,
-- not correctness; but harmless).
local WORK = {}

WORK.empty = function(n)
  for _ = 1, n do end
  return n
end

WORK.arith = function(n)
  local x = 0
  for i = 1, n do x = (x + i * 3) % 10007 end
  return x
end

WORK.trig = function(n)
  local s = 0
  for i = 1, n do s = s + math.sqrt(i) + math.sin(i) + math.cos(i) end
  return s
end

WORK.table_append = function(n)
  local t = {}
  for i = 1, n do t[#t + 1] = i end
  return #t
end

WORK.table_sort = function(n)
  local t = {}
  for i = 1, n do t[i] = (i * 2654435761) % 100003 end
  table.sort(t)
  return t[1]
end

WORK.string_format = function(n)
  local s = ""
  for i = 1, n do s = string.format("%d:%.2f", i, i * 0.5) end
  return s
end

WORK.vec_dist = function(n)
  local a, b = { x = 0, y = 0 }, { x = 3, y = 4 }
  local d = 0
  for _ = 1, n do
    a.x = a.x + 0.01; a.y = a.y + 0.01
    d = d + util.vec_dist(a, b)
  end
  return d
end

WORK.rect_overlap = function(n)
  local r = { x = 0, y = 0, w = 10, h = 10 }
  local q = { x = 0, y = 0, w = 10, h = 10 }
  local hits = 0
  for i = 1, n do
    q.x = i % 20
    if util.rect_overlap(r, q) then hits = hits + 1 end
  end
  return hits
end

WORK.ease = function(n)
  local acc = 0
  for i = 1, n do
    local p = (i % 100) / 100
    acc = acc + util.ease.sine_in_out(0, 1, p)
  end
  return acc
end

local ORDER = {
  "empty", "arith", "trig", "table_append", "table_sort",
  "string_format", "vec_dist", "rect_overlap", "ease",
}

local function time_once(fn, iters)
  collectgarbage("collect")
  local t0 = clock()
  fn(iters)
  return clock() - t0
end

-- Scale iters so a trial is roughly target_seconds.
local function calibrate(fn)
  local iters = CFG.pilot_iters
  for _ = 1, 32 do
    local dt = time_once(fn, iters)
    if dt >= CFG.target_seconds then return iters end
    if dt <= 0 then
      iters = iters * 4
    else
      iters = math.max(iters + 1, math.ceil(iters * CFG.target_seconds / dt))
    end
  end
  return iters
end

-- luajit
-- local bit = require("bit")
-- local rshift = bit.rshift

-- One median for BOTH flavors (math.floor instead of the luajit-only
-- rshift / the lua55-only // operator). The restructure left both
-- variants commented out, so run_one died on a nil median_inplace.
local function median_inplace(xs)
  table.sort(xs)
  local n = #xs
  if n % 2 == 1 then return xs[math.floor((n + 1) / 2)] end
  local i = math.floor(n / 2)
  return 0.5 * (xs[i] + xs[i + 1])
end

local function run_one(name)
  local fn = WORK[name]
  assert(fn, "missing benchmark: " .. tostring(name))
  local iters = calibrate(fn)
  for _ = 1, CFG.warmup_trials do time_once(fn, iters) end
  local samples = {}
  for i = 1, CFG.measured_trials do samples[i] = time_once(fn, iters) end
  local min_t, sum = math.huge, 0
  for _, t in ipairs(samples) do
    if t < min_t then min_t = t end
    sum = sum + t
  end
  return {
    name              = name,
    iters             = iters,
    trials            = CFG.measured_trials,
    min_s             = min_t,
    mean_s            = sum / CFG.measured_trials,
    median_s          = median_inplace(samples),
    ops_per_sec_min   = iters / min_t,
  }
end

-- One small self-check for the util calls the benchmarks depend on.
local function self_check()
  assert(type(clock) == "function")
  assert(util.clamp(5, 0, 3) == 3)
  assert(util.clamp(-5, 0, 3) == 0)
  assert(math.abs(util.vec_dist({x=0,y=0}, {x=3,y=4}) - 5) < 1e-9)
  assert(util.rect_overlap({x=0,y=0,w=10,h=10}, {x=5, y=5, w=10,h=10}) == true)
  assert(util.rect_overlap({x=0,y=0,w=10,h=10}, {x=20,y=0, w=10,h=10}) == false)
  assert(math.abs(util.ease.sine_in_out(0, 1, 0)) < 1e-9)
  assert(math.abs(util.ease.sine_in_out(0, 1, 1) - 1) < 1e-9)
end

function _init()
  self_check()
  Bench.results    = {}
  Bench.i          = 1
  Bench.done       = false
  Bench.started_at = usagi.elapsed
  Bench.quit_at    = nil
end

function Bench.finish()
  print(("=== BENCH start=%.3fs clock=%s warmup=%d trials=%d target=%.2fs ===")
    :format(Bench.started_at, CLOCK_NAME, CFG.warmup_trials,
            CFG.measured_trials, CFG.target_seconds))
  for _, r in ipairs(Bench.results) do
    print(("%-14s iters=%-9d min=%.4fms med=%.4fms ops/s(min)=%.0f")
      :format(r.name, r.iters, r.min_s * 1000, r.median_s * 1000, r.ops_per_sec_min))
  end
  print(usagi.to_json(Bench.results))
  usagi.save({ clock = CLOCK_NAME, config = CFG, results = Bench.results })
  -- Auto-quit one second after finishing so `usagi run > before.txt` exits.
  Bench.quit_at = usagi.elapsed + 1.0
end

function _update(dt)
  if Bench.done then
    if Bench.quit_at and usagi.elapsed >= Bench.quit_at then usagi.quit() end
    return
  end
  if Bench.i > #ORDER then
    Bench.done = true
    Bench.finish()
    return
  end
  Bench.results[#Bench.results + 1] = run_one(ORDER[Bench.i])
  Bench.i = Bench.i + 1
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("BENCH " .. CLOCK_NAME, 4, 4, gfx.COLOR_WHITE)
  local y = 14
  for _, r in ipairs(Bench.results) do
    if y > usagi.GAME_H - 12 then break end
    gfx.text(("%s %.3fms"):format(r.name, r.min_s * 1000), 4, y, gfx.COLOR_LIGHT_GRAY)
    y = y + 8
  end
  if Bench.done then
    gfx.text("DONE", 4, usagi.GAME_H - 10, gfx.COLOR_GREEN)
  else
    gfx.text(("%d/%d"):format(Bench.i - 1, #ORDER), 4, usagi.GAME_H - 10, gfx.COLOR_YELLOW)
  end
end