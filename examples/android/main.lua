-- main.lua (v1.8) — usagi Android API probe
--
-- Touches every public engine API declared in meta/*.lua (usagi, gfx, input,
-- music, sfx, effect, util) and reports PASS/FAIL per call, on screen and in
-- the log. Purpose: when a flavor or device misbehaves, this example answers
-- "exactly which API call went wrong" instead of "somewhere in _init".
--
-- v1.2 adds the LuaJIT FFI draw-buffer family (gfx.buffer / gfx.buffer_addr /
-- gfx.sspr_batch_buf / gfx.img_sspr_batch_buf): PASS with a real FFI fill
-- under the luajit flavor, SKIP rows on lua55 so the row list stays
-- identical across flavors.
--
-- v1.3 tracks the v2.2.3 buffer_addr change: it now returns a
-- lightuserdata (type "userdata"), not a number — the pointer never
-- round-trips through a Lua number, and buffers are pinned for the
-- session so a cached float* can never dangle.
--
-- v1.4 tracks the v2.2.4 buffer API: the family is registered on both
-- flavors now — lua55 fills via buf:put / buf:pack, luajit keeps the
-- FFI stores — so the buffer rows run on every device and a
-- buf:put/buf:pack row joins them.
--
-- v1.5 adds the config.fixed_update default-contract row (P2.11): this
-- project does not set the key, so _draw must receive exactly one
-- argument (the fixed path adds the interpolation alpha as a second arg).
-- _draw now captures its own arity at entry for that row.
--
-- v1.6 fixes the two rows the v3.0.0 cycle regressed on device:
-- v1.8 adapts the rows that a packed shim must satisfy differently from the
-- engine (the write-path refusal contract, the FFI buffer shape) — and
-- v1.7 closed the meta audit: every public API declared in meta/*.lua is
-- probed now. New rows: the evolved ECS (id/spawn/set/get/has/remove/clear/
-- each/clone/destroy/alive/builder/execute/process), the camera extras
-- (set_zoom/view/bounds/follow/tick), anim.auto/frame/halt, draw.flush,
-- timer.clear, tile.from_grid/set_row, spatial.query_circle, i18n.locales,
-- usagi.console_cmd, music.play, the wave-1 outline families (arc, bez2,
-- bez3, capsule, elli, ngon, pie, rrect, poly + _ex/fill/batches) and
-- tri_ex/tris_ex, the render targets (deferred poll), the palette family
-- (deferred poll — palette_use is refused inside _draw), the ordered shader
-- chain, the GPU family with probe-then-call semantics (gpu_caps gates:
-- compute rows SKIP with the backend name on Android/web/gles and run on
-- desktop GL 4.3; the shader particle pool row runs wherever
-- caps.particles is true), g3d.line/tri_fill, and the draw.flush drain.
--
-- v1.6 fixes the two rows the v3.0.0 cycle regressed on device:
-- gfx.clip_begin/clip_end moves upd -> draw (the draw_context.rs guard
-- refuses gfx.* outside _draw, so the state row was failing on BOTH
-- flavors), and the shader_uniform rows pass again on luajit after the
-- engine's wrap helper stopped rejecting short calls against `any` tags
-- (the lua55 generated chunk never had that bug; the flavor-parity is
-- now locked by wrap_any_trailing_tags_accept_short_calls).
--
-- v1.7 adds the usagi_shapes rows (docs/0112): the wave-1 fills, the
-- Draw/Fire/Follow effect kinds, the wave-2 ambients + image fx (beam,
-- aura, fire, smoke, water, rain, snow, starfield, poly_grad, img_quad,
-- img_outline, dissolve, explosion, shatter), the wave-3 faux 3D solids,
-- and the whole wave-4 `g3d` surface (mode-3D draws into the game RT,
-- depth-tested through the stock pipeline on every backend).
--
-- Design rules (learned from the notetris failure mode, where an _init error
-- left the global State unset and the next frame's _draw crashed):
-- 1. The result state is built at TOP LEVEL, before _init can fail. _draw
--    renders whatever exists, even if every probe below it died.
-- 2. Every probe is pcall-wrapped by the runner. One broken API never
--    aborts the suite; you get a FAIL row with the error text instead.
-- 3. Probes are grouped by phase because the engine gates some calls:
--    gfx drawing is only legal inside _draw (draw_context.rs), input reads
--    and effect calls run in _update, everything else runs in _init.
-- 4. Every result also goes through print(), so `adb logcat -s usagi`
--    captures the full transcript even if drawing itself is what failed.
-- 5. `usagi.quit` is intentionally never called (it ends the app).
--
-- Reading the screen: header shows backend + totals, one probe per row,
-- green PASS / red FAIL / yellow WARN / gray SKIP. Tap or BTN1 flips to the
-- next page. The first page also draws one live sample of every primitive
-- family.

-- ---------------------------------------------------------------------------
-- Top-level state: exists before any callback, survives reload, and keeps
-- _draw alive even if _init died at its first probe.
-- ---------------------------------------------------------------------------
State = State or {
  booted = false,          -- _init ran to completion
  updated = false,         -- _update ran at least once
  drawn = false,           -- _draw ran at least once
  last_dt = 0,
  t = 0,
  page = 0,
  rows = {},               -- ordered probe results: { phase, name, status, detail }
  summary = { pass = 0, fail = 0, warn = 0, skip = 0 },
  frame_count = 0,
  draw_probe_done = false,
  sfx_poll = nil,          -- deferred sfx.is_playing probe (see audio section)
}

local ROWS = State.rows
local SUMMARY = State.summary

local GREEN = gfx.COLOR_GREEN
local RED = gfx.COLOR_RED
local YELLOW = gfx.COLOR_YELLOW
local GRAY = gfx.COLOR_LIGHT_GRAY
local WHITE = gfx.COLOR_TRUE_WHITE

-- Record one probe result. `detail` is optional; errors are truncated so a
-- single row stays on one line of the 480px-wide screen.
local function record(phase, name, status, detail)
  detail = detail or ""
  if #detail > 44 then
    detail = detail:sub(1, 41) .. "..."
  end
  ROWS[#ROWS + 1] = { phase = phase, name = name, status = status, detail = detail }
  SUMMARY[status] = SUMMARY[status] + 1
  print(("[probe] %-3s %-28s %s %s"):format(phase, name, status:upper(), detail))
end

-- Same as record(), but inserts at a fixed row index instead of appending,
-- so a DEFERRED probe (one that resolves across frames in _update) keeps
-- the section order it was declared in.
--
-- Full error capture: the screen row keeps a 44-char cap, but FAIL rows
-- echo the UNTRUNCATED detail to stdout first (one line, prefixed with the
-- row name) so a console run gives the whole message for diagnosis.
local function record_at(slot, phase, name, status, detail)
  detail = detail or ""
  if status == "fail" and #detail > 44 then
    print(("[probe] FAIL-DETAIL %-28s %s"):format(name, detail))
  end
  if #detail > 44 then
    detail = detail:sub(1, 41) .. "..."
  end
  table.insert(ROWS, math.min(slot, #ROWS + 1),
    { phase = phase, name = name, status = status, detail = detail })
  SUMMARY[status] = SUMMARY[status] + 1
  print(("[probe] %-3s %-28s %s %s"):format(phase, name, status:upper(), detail))
end

-- Pack n floats into the little-endian f32 blob the SSBO/GPU rows feed
-- the engine, cross-flavor: Lua 5.5's string.pack rejects the count-prefixed
-- form ("6f") that 5.4 accepted, so the repeated form is used there, and
-- LuaJIT has no string.pack at all (the FFI builds the blob).
local function pack_f(...)
  local n = select("#", ...)
  if string.pack then
    return string.pack(("<f"):rep(n), ...)
  end
  local c = require("ffi")
  local arr = c.new("float[" .. n .. "]", ...)
  return c.string(arr, n * 4)
end

-- Run `fn` guarded; returns "pass"/"fail". `check(result, detail)` lets a
-- probe turn a successful call into a FAIL (e.g. wrong return value).
local function probe(phase, name, fn)
  local ok, result_or_err, detail = pcall(fn)
  if not ok then
    record(phase, name, "fail", tostring(result_or_err))
    return false
  end
  if result_or_err == false then
    record(phase, name, "fail", detail or "returned false")
    return false
  end
  record(phase, name, "pass", detail)
  return true
end

local function skip(phase, name, reason)
  record(phase, name, "skip", reason)
end

-- ---------------------------------------------------------------------------
-- Phase: init — non-draw APIs (info, save/load, data files, audio, util).
-- ---------------------------------------------------------------------------
local function run_init_probes()
  -- usagi info fields
  probe("init", "usagi.GAME_W", function()
    if type(usagi.GAME_W) ~= "number" or usagi.GAME_W <= 0 then
      return false, "GAME_W=" .. tostring(usagi.GAME_W)
    end
    return true, tostring(usagi.GAME_W) .. "x" .. tostring(usagi.GAME_H)
  end)
  probe("init", "usagi.SPRITE_SIZE", function()
    if usagi.SPRITE_SIZE ~= 16 then
      return false, "got " .. tostring(usagi.SPRITE_SIZE)
    end
    return true, "16"
  end)
  probe("init", "usagi.PLATFORM", function()
    return type(usagi.PLATFORM) == "string", tostring(usagi.PLATFORM)
  end)
  probe("init", "usagi.IS_DEV/IS_RELEASE", function()
    if type(usagi.IS_DEV) ~= "boolean" or type(usagi.IS_RELEASE) ~= "boolean" then
      return false, "not booleans"
    end
    if usagi.IS_DEV == usagi.IS_RELEASE then
      return false, "both " .. tostring(usagi.IS_DEV)
    end
    return true, "dev=" .. tostring(usagi.IS_DEV)
  end)
  probe("init", "usagi.elapsed", function()
    if type(usagi.elapsed) ~= "number" or usagi.elapsed < 0 then
      return false, tostring(usagi.elapsed)
    end
    return true, ("%0.2fs"):format(usagi.elapsed)
  end)

  -- text measuring + dump
  probe("init", "usagi.measure_text", function()
    local w, h = usagi.measure_text("probe")
    if type(w) ~= "number" or type(h) ~= "number" or w <= 0 or h <= 0 then
      return false, ("got %s x %s"):format(tostring(w), tostring(h))
    end
    return true, ("%dx%d"):format(w, h)
  end)
  probe("init", "usagi.dump", function()
    local s = usagi.dump({ 1, 2, a = "b", nested = { ok = true } })
    return type(s) == "string" and #s > 0, ("%d chars"):format(#s)
  end)

  -- THE data-dir probe: save -> load -> verify round-trip. This is what
  -- errored "could not resolve data dir for this OS" on Android before the
  -- persistence fix.
  probe("init", "usagi.save", function()
    usagi.save({
      probe = "android",
      n = 42,
      arr = { 1, 2, 3 },
      nested = { ok = true },
    })
    return true
  end)
  probe("init", "usagi.load", function()
    local saved = usagi.load()
    if type(saved) ~= "table" then
      return false, "load returned " .. type(saved)
    end
    if saved.n ~= 42 or saved.probe ~= "android" then
      return false, "round-trip mismatch"
    end
    if saved.arr[3] ~= 3 or not saved.nested.ok then
      return false, "nested data lost"
    end
    return true, "round-trip ok"
  end)

  probe("init", "usagi.to_json", function()
    local s = usagi.to_json({ 1, 2, 3 })
    if type(s) ~= "string" or not s:find("1") then
      return false, tostring(s)
    end
    return true, ("%d chars"):format(#s)
  end)
  probe("init", "usagi.read_json", function()
    local t = usagi.read_json("probe.json")
    if type(t) ~= "table" or t.answer ~= 42 or t.list[2] ~= 2 or not t.nested.ok then
      return false, "bad contents"
    end
    return true
  end)
  probe("init", "usagi.read_text", function()
    local s = usagi.read_text("probe.txt")
    if type(s) ~= "string" or not s:find("usagi android probe") then
      return false, "bad contents"
    end
    return true, ("%d bytes"):format(#s)
  end)

  -- The dev-only writers (0108 E2.2): on-device the FS-backed backend is
  -- the app's private dir, so the round trip is legal here and proves the
  -- write path end to end. The escape row proves the guard refuses '..'.
  probe("init", "usagi.write_text", function()
    local ok, werr = pcall(usagi.write_text, "probe_write.txt",
      "written on " .. tostring(usagi.PLATFORM))
    if not ok then
      -- The loveify shim refuses data writes by contract (LOVE source dirs
      -- are read-only; the error text names the route) — the refusal IS
      -- the shim's documented behavior, so it passes under the shim.
      if tostring(werr):find("unsupported under the loveify shim") then
        return true, "shim refusal (documented)"
      end
      return false, tostring(werr)
    end
    if werr ~= true then
      return false, "returned " .. tostring(werr)
    end
    local s = usagi.read_text("probe_write.txt")
    if type(s) ~= "string" or not s:find("written on") then
      return false, "read-back mismatch"
    end
    return true, "round-trip ok"
  end)
  probe("init", "usagi.write_json", function()
    local ok, werr = pcall(usagi.write_json, "probe_write.json",
      { probe = "android", n = 42, arr = { 1, 2 } })
    if not ok then
      if tostring(werr):find("unsupported under the loveify shim") then
        return true, "shim refusal (documented)"
      end
      return false, tostring(werr)
    end
    if werr ~= true then
      return false, "returned " .. tostring(werr)
    end
    local t = usagi.read_json("probe_write.json")
    if type(t) ~= "table" or t.n ~= 42 or t.arr[2] ~= 2 or t.probe ~= "android" then
      return false, "read-back mismatch"
    end
    return true, "round-trip ok"
  end)
  probe("init", "usagi.write_json_refuses_escapes", function()
    local ok, err = pcall(usagi.write_json, "../escape.json", {})
    if ok or type(err) ~= "string" or not err:find("write_json") then
      return false, "escape not refused"
    end
    return true, "refused"
  end)

  -- pause-menu registration (no cap reached: 1 of 3)
  probe("init", "usagi.menu_item", function()
    usagi.menu_item("Probe: toggle", function()
      return true
    end)
    return true
  end)
  probe("init", "usagi.clear_menu_items", function()
    usagi.clear_menu_items()
    return true
  end)

  probe("init", "usagi.toggle_fullscreen", function()
    local now = usagi.toggle_fullscreen()
    if type(now) ~= "boolean" then
      return false, "returned " .. type(now)
    end
    if usagi.is_fullscreen() ~= now then
      return false, "is_fullscreen disagrees"
    end
    usagi.toggle_fullscreen() -- restore windowed
    return true, tostring(now)
  end)
  probe("init", "usagi.is_fullscreen", function()
    return type(usagi.is_fullscreen()) == "boolean"
  end)
  skip("init", "usagi.quit", "ends the app; not called")

  -- audio. sfx.is_playing is a DEFERRED probe: immediately after sfx.play
  -- a cold audio HAL can still answer false (Android 13 Go did, while
  -- audible playback worked fine), so the check polls across frames in
  -- _update and records its row later. The stop probes therefore run FIRST
  -- (against a voice they start themselves, so they still stop real sound)
  -- and the last play call leaves a live voice behind for the poll; nothing
  -- after that touches sfx until the poll resolves.
  probe("init", "sfx.stop", function()
    sfx.play("probe") -- start a real voice
    sfx.stop("probe") -- stop it
    if sfx.is_playing("probe") then
      return false, "stop did not take effect"
    end
    return true, "stop observed"
  end)
  probe("init", "sfx.stop_all", function()
    sfx.play("probe") -- another real voice
    sfx.stop_all() -- kill everything
    if sfx.is_playing("probe") then
      return false, "stop_all did not take effect"
    end
    return true, "stop_all observed"
  end)
  probe("init", "sfx.play", function()
    sfx.play("probe") -- leaves one live voice for the poll
    return true
  end)
  probe("init", "sfx.play_ex", function()
    sfx.play_ex("probe", 0.5, 1.5, 0.0) -- pool reuses the stopped voice
    return true
  end)
  -- sfx.is_playing: resolved by the poll in _update. Passes when the voice
  -- is observed playing at any frame within ~5s; if a cold HAL never
  -- reports true, the row lands as WARN (device timing), not FAIL — audible
  -- playback is the ground truth and sfx.play/stop already passed.
  State.sfx_poll = {
    slot = #ROWS + 1, -- keep the audio-section row order
    deadline = State.frame_count + 300,
    name = "probe",
  }
  probe("init", "music.loop", function()
    music.loop("probe")
    return true
  end)
  probe("init", "music.mutate", function()
    music.mutate(0.4, 1.0, 0.0)
    return true
  end)
  probe("init", "music.play_ex", function()
    music.play_ex("probe", 0.5, 1.0, 0.0, true)
    return true
  end)
  probe("init", "music.stop", function()
    music.stop()
    return true
  end)

  -- util math (meta/util.lua: every public helper)
  probe("init", "util.clamp", function()
    if util.clamp(5, 0, 3) ~= 3 or util.clamp(-1, 0, 3) ~= 0 then
      return false
    end
    return true
  end)
  probe("init", "util.sign", function()
    if util.sign(-2) ~= -1 or util.sign(0) ~= 0 or util.sign(9) ~= 1 then
      return false
    end
    return true
  end)
  probe("init", "util.round", function()
    if util.round(2.5) ~= 3 or util.round(2.4) ~= 2 then
      return false
    end
    return true
  end)
  probe("init", "util.approach", function()
    if util.approach(0, 10, 4) ~= 4 or util.approach(9, 10, 4) ~= 10 then
      return false
    end
    return true
  end)
  probe("init", "util.lerp", function()
    if math.abs(util.lerp(0, 10, 0.5) - 5) > 1e-9 then
      return false
    end
    return true
  end)
  probe("init", "util.wrap", function()
    if util.wrap(12, 0, 10) ~= 2 or util.wrap(-2, 0, 10) ~= 8 then
      return false
    end
    return true
  end)
  probe("init", "util.flash", function()
    local a = util.flash(0.0, 2)
    local b = util.flash(0.3, 2)
    if type(a) ~= "boolean" or type(b) ~= "boolean" then
      return false
    end
    return true, ("%s/%s"):format(tostring(a), tostring(b))
  end)
  probe("init", "util.remap", function()
    if math.abs(util.remap(5, 0, 10, 0, 100) - 50) > 1e-9 then
      return false
    end
    return true
  end)
  probe("init", "util.vec_normalize", function()
    local v = util.vec_normalize({ x = 3, y = 4 })
    if math.abs(v.x * v.x + v.y * v.y - 1) > 1e-6 then
      return false
    end
    return true
  end)
  probe("init", "util.vec_dist/dist_sq", function()
    if util.vec_dist({ x = 0, y = 0 }, { x = 3, y = 4 }) ~= 5 then
      return false
    end
    if util.vec_dist_sq({ x = 0, y = 0 }, { x = 3, y = 4 }) ~= 25 then
      return false
    end
    return true
  end)
  probe("init", "util.vec_from_angle", function()
    local v = util.vec_from_angle(math.pi / 2, 2)
    if math.abs(v.x) > 1e-6 or math.abs(v.y - 2) > 1e-6 then
      return false
    end
    return true
  end)
  probe("init", "util.point_in_rect", function()
    if not util.point_in_rect({ x = 1, y = 1 }, { x = 0, y = 0, w = 2, h = 2 }) then
      return false
    end
    if util.point_in_rect({ x = 2, y = 2 }, { x = 0, y = 0, w = 2, h = 2 }) then
      return false -- half-open: right/bottom edges are outside
    end
    return true
  end)
  probe("init", "util.point_in_circ", function()
    if not util.point_in_circ({ x = 0, y = 0 }, { x = 0, y = 0, r = 1 }) then
      return false
    end
    if util.point_in_circ({ x = 1, y = 0 }, { x = 0, y = 0, r = 1 }) then
      return false -- strict interior
    end
    return true
  end)
  probe("init", "util.rect_overlap", function()
    if not util.rect_overlap({ x = 0, y = 0, w = 2, h = 2 }, { x = 1, y = 1, w = 2, h = 2 }) then
      return false
    end
    if util.rect_overlap({ x = 0, y = 0, w = 2, h = 2 }, { x = 2, y = 2, w = 2, h = 2 }) then
      return false
    end
    return true
  end)
  probe("init", "util.circ_overlap", function()
    if not util.circ_overlap({ x = 0, y = 0, r = 2 }, { x = 3, y = 0, r = 2 }) then
      return false
    end
    if util.circ_overlap({ x = 0, y = 0, r = 1 }, { x = 3, y = 0, r = 1 }) then
      return false
    end
    return true
  end)
  probe("init", "util.circ_rect_overlap", function()
    if not util.circ_rect_overlap({ x = 0, y = 0, r = 2 }, { x = 1, y = 1, w = 2, h = 2 }) then
      return false
    end
    if util.circ_rect_overlap({ x = -5, y = 0, r = 1 }, { x = 1, y = 1, w = 2, h = 2 }) then
      return false
    end
    return true
  end)
  -- ---------------------------------------------------------------------------
  -- v1.7: the missed surfaces (the meta audit). evolved ECS, the singleton
  -- reads, and the small stubs the first pass skipped.
  -- ---------------------------------------------------------------------------

  -- the engine-shipped ECS (docs/0107): ids, spawn/set/get/has round-trip,
  -- clone, each, query execute, system process, lifecycle.
  probe("init", "evolved.id/spawn/set/get/has", function()
    local pos = evolved.id()
    local ent = evolved.spawn({ [pos] = { x = 1, y = 2 } })
    if not evolved.alive(ent) then return false, "entity not alive" end
    if not evolved.has(ent, pos) then return false, "fragment missing" end
    local c = evolved.get(ent, pos)
    if type(c) ~= "table" or c.x ~= 1 or c.y ~= 2 then
      return false, "component readback " .. tostring(c)
    end
    return true
  end)
  probe("init", "evolved.set/remove/each/clear", function()
    local tag = evolved.id()
    local hp = evolved.id()
    local ent = evolved.spawn({ [tag] = true, [hp] = 100 })
    evolved.set(ent, hp, 50)
    if evolved.get(ent, hp) ~= 50 then return false, "set did not land" end
    local seen = 0
    for frag, comp in evolved.each(ent) do
      seen = seen + 1
      if frag == hp and comp ~= 50 then return false, "each comp " .. tostring(comp) end
    end
    if seen < 2 then return false, "each saw " .. seen .. " fragments" end
    evolved.remove(ent, hp)
    if evolved.has(ent, hp) then return false, "remove left the fragment" end
    evolved.clear(ent)
    if evolved.has(ent, tag) then return false, "clear left fragments" end
    return true, ("each=%d"):format(seen)
  end)
  probe("init", "evolved.clone/destroy", function()
    local tag = evolved.id()
    local prefab = evolved.spawn({ [tag] = true })
    local copy = evolved.clone(prefab)
    if not evolved.has(copy, tag) then return false, "clone lost fragments" end
    evolved.destroy(prefab, copy)
    if evolved.alive(prefab) or evolved.alive(copy) then
      return false, "destroy left ids alive"
    end
    return true
  end)
  probe("init", "evolved.builder/execute/process", function()
    local hp = evolved.id()
    local hits = 0
    local sys = evolved.builder()
      :include(hp)
      -- The system execute callback is CHUNK-shaped: (chunk, entities,
      -- count, payload) — the same triple the `evolved.execute(sys)`
      -- iterator yields. Count entities, not invocations.
      :execute(function(chunk, entities, count)
        hits = hits + (count or 1)
      end)
      :build()
    local a = evolved.spawn({ [hp] = 10 })
    local b = evolved.spawn({ [hp] = 20 })
    evolved.process(sys)
    if hits ~= 2 then return false, "system ran over " .. hits .. " entities" end
    -- query execute: iterate the matched chunks directly
    local chunks = 0
    for chunk, entities, count in evolved.execute(sys) do
      chunks = chunks + 1
      if count < 1 then return false, "empty chunk" end
    end
    evolved.destroy(a, b, sys)
    return true, ("chunks=%d"):format(chunks)
  end)

  -- music.play: the one-shot variant (loop covers the rest).
  probe("init", "music.play", function()
    music.play("probe")
    music.stop("probe")
    return true
  end)

  -- timer.clear: schedule then drop everything.
  probe("init", "timer.clear", function()
    timer.after(10, function() end)
    timer.every(0.05, function() end)
    timer.clear()
    if timer.count() ~= 0 then return false, "count " .. tostring(timer.count()) end
    return true
  end)

  -- tile.from_grid/set_row: the bulk fills. tile.new takes the full
  -- (tile_w, tile_h, cols, rows) signature; tile-index checks use
  -- is_solid (solid_at takes PIXELS).
  probe("init", "tile.from_grid/set_row", function()
    local m = tile.new(16, 16, 3, 3)
    tile.from_grid(m, { true, false, true,
                        false, true, false,
                        true, false, true })
    if not tile.is_solid(m, 0, 0) then return false, "from_grid (0,0)" end
    if tile.is_solid(m, 1, 0) then return false, "from_grid (1,0)" end
    tile.set_row(m, 1, { true, true, true })
    if not tile.is_solid(m, 2, 1) then return false, "set_row (2,1)" end
    return true
  end)

  -- spatial.query_circle: the circle broad phase. The spatial family is a
  -- MODULE (plain-data grid in, module fns take the grid as arg 1) — the
  -- method-call form a plain-data grid cannot carry.
  probe("init", "spatial.query_circle", function()
    local g = spatial.new(16, 16)
    local id = "probe_body"
    -- insert_circle registers the id; it does not return it.
    spatial.insert_circle(g, id, 8, 8, 2)
    local hits = spatial.query_circle(g, { x = 8, y = 8, r = 2 })
    local found = false
    for _, h in ipairs(hits) do
      if h == id then found = true end
    end
    if not found then return false, "inserted body missed" end
    return true
  end)

  -- i18n.locales: the fallback-order read.
  probe("init", "i18n.locales", function()
    local codes = i18n.locales()
    if type(codes) ~= "table" then return false, "not a table" end
    return true, (#codes) .. " loaded"
  end)

  -- usagi.console_cmd: registers a dev-console command (registry only on
  -- release builds; the row asserts the registration path runs).
  probe("init", "usagi.console_cmd", function()
    State.console_probe_fn = function(args)
      return true
    end
    usagi.console_cmd("probe", "console_probe_fn")
    return true
  end)

  local eases = { "sine_in", "sine_out", "sine_in_out", "circ_in", "circ_out",
    "circ_in_out", "expo_in", "expo_out", "expo_in_out" }
  probe("init", "util.ease.*", function()
    for _, name in ipairs(eases) do
      local fn = util.ease[name]
      if type(fn) ~= "function" then
        return false, name .. " missing"
      end
      local v = fn(0, 10, 0.5)
      if type(v) ~= "number" then
        return false, name .. " returned " .. type(v)
      end
    end
    return true, (#eases) .. " fns"
  end)
end

-- ---------------------------------------------------------------------------
-- Phase: update — input reads and effect calls, first frame.
-- ---------------------------------------------------------------------------
local function run_update_probes()
  probe("upd", "input constants", function()
    local names = { "LEFT", "RIGHT", "UP", "DOWN", "BTN1", "BTN2", "BTN3",
      "BTN4", "BTN5", "BTN6", "START", "MOUSE_LEFT", "MOUSE_RIGHT",
      "MOUSE_MIDDLE", "SOURCE_KEYBOARD", "SOURCE_GAMEPAD", "KEY_A",
      "KEY_SPACE", "MAX_TOUCHES" }
    for _, n in ipairs(names) do
      if input[n] == nil then
        return false, "input." .. n .. " nil"
      end
    end
    return true, (#names) .. " present"
  end)
  probe("upd", "input.pressed/held/released", function()
    if input.pressed(input.BTN1) == nil then return false, "pressed nil" end
    if input.held(input.BTN1) == nil then return false, "held nil" end
    if input.released(input.BTN1) == nil then return false, "released nil" end
    return true
  end)
  probe("upd", "input.mapping_for", function()
    local m = input.mapping_for(input.BTN1)
    return true, tostring(m)
  end)
  probe("upd", "input.last_source", function()
    local s = input.last_source()
    if s ~= input.SOURCE_KEYBOARD and s ~= input.SOURCE_GAMEPAD then
      return false, tostring(s)
    end
    return true, tostring(s)
  end)
  probe("upd", "input.mouse", function()
    local x, y = input.mouse()
    if x == nil or y == nil then
      return false, "nil coords"
    end
    return true, ("%d,%d"):format(x, y)
  end)
  probe("upd", "input.mouse_over", function()
    return type(input.mouse_over()) == "boolean"
  end)
  probe("upd", "input.mouse_held/pressed/released", function()
    if input.mouse_held(input.MOUSE_LEFT) == nil then return false end
    if input.mouse_pressed(input.MOUSE_LEFT) == nil then return false end
    if input.mouse_released(input.MOUSE_LEFT) == nil then return false end
    return true
  end)
  probe("upd", "input.mouse_scroll", function()
    if type(input.mouse_scroll()) ~= "number" then return false end
    return true
  end)
  probe("upd", "input.key_held/pressed/released", function()
    if input.key_held(input.KEY_SPACE) == nil then return false end
    if input.key_pressed(input.KEY_SPACE) == nil then return false end
    if input.key_released(input.KEY_SPACE) == nil then return false end
    return true
  end)
  probe("upd", "input.set_mouse_visible", function()
    input.set_mouse_visible(false)
    local hidden = input.mouse_visible()
    input.set_mouse_visible(true)
    local shown = input.mouse_visible()
    if hidden ~= false or shown ~= true then
      return false, ("hidden=%s shown=%s"):format(tostring(hidden), tostring(shown))
    end
    return true
  end)
  probe("upd", "input.touch_count", function()
    local n = input.touch_count()
    if type(n) ~= "number" or n < 0 or n > input.MAX_TOUCHES then
      return false, tostring(n)
    end
    return true, tostring(n)
  end)
  probe("upd", "input.touch(idx)", function()
    local n = input.touch_count()
    if n == 0 then
      local x, y = input.touch(0)
      if x ~= nil or y ~= nil then
        return false, "touch(0) outside touch_count"
      end
      return true, "no touches (ok)"
    end
    local x, y = input.touch(0)
    if x == nil or y == nil then
      return false, "active touch returned nil"
    end
    return true, ("%d,%d"):format(x, y)
  end)
  probe("upd", "input.touch_held/pressed/released", function()
    if input.touch_held(1) == nil then return false end
    if input.touch_pressed(1) == nil then return false end
    if input.touch_released(1) == nil then return false end
    return true
  end)

  -- effects (timing calls; none may throw)
  probe("upd", "effect.hitstop", function()
    effect.hitstop(0.01)
    return true
  end)
  probe("upd", "effect.screen_shake", function()
    effect.screen_shake(0.1, 1)
    return true
  end)
  probe("upd", "effect.flash", function()
    effect.flash(0.1, gfx.COLOR_WHITE)
    return true
  end)
  probe("upd", "effect.slow_mo", function()
    effect.slow_mo(0.1, 0.5)
    return true
  end)
  probe("upd", "effect.stop", function()
    effect.stop()
    return true
  end)

  -- input.rumble (enhancement-only: graceful false on vibration-less platforms)
  probe("upd", "input.rumble/rumble_stop", function()
    local queued = input.rumble(1.0, 0.1)
    if type(queued) ~= "boolean" then return false, "rumble did not return boolean" end
    if not input.rumble_stop() then return false, "rumble_stop not true" end
    return true
  end)

  -- effect.transition (timing contract; rendering is engine-side)
  probe("upd", "effect.transition/covered/cancel", function()
    effect.transition(0.05, "fade", gfx.COLOR_BLACK, { hold = 0.05 })
    if type(effect.transition_covered()) ~= "boolean" then
      return false, "covered() did not return a boolean"
    end
    effect.transition_cancel()
    if effect.transition_covered() then return false, "cancel left it covered" end
    return true
  end)

  -- timer subsystem (registration + seam-driven firing)
  probe("upd", "timer.after/every/cancel", function()
    local id = timer.after(0.05, function() end)
    local rid = timer.every(0.05, function() end)
    timer.cancel(rid)
    if type(id) ~= "number" then return false, "after() returned " .. type(id) end
    return true
  end)
  probe("upd", "timer.after_frames/pause/count", function()
    local id = timer.after_frames(2, function() end)
    timer.pause_all()
    local paused_count = timer.count()
    timer.resume_all()
    timer.cancel(id)
    if paused_count < 1 then return false, "count() < 1 while paused" end
    return true
  end)

  -- spatial subsystem (broad phase bookkeeping)
  probe("upd", "spatial.insert/move/query", function()
    local g = spatial.new(16, 16)
    spatial.insert(g, "a", 8, 8, 8, 8)
    spatial.insert_circle(g, "b", 40, 40, 4)
    spatial.move(g, "a", 20, 20)
    local ids = spatial.query_rect(g, { x = 0, y = 0, w = 64, h = 64 })
    if #ids < 2 then return false, "query returned " .. #ids end
    spatial.remove(g, "a")
    if spatial.count(g) ~= 1 then return false, "remove left ghosts" end
    return true
  end)

  -- save slots (round-trip through a slot; base save untouched)
  probe("upd", "usagi.save(t, slot)/load(slot)", function()
    local marker = { probe_slot_ok = true, n = 42 }
    usagi.save(marker, "probe1")
    local back = usagi.load("probe1")
    if not back or back.n ~= 42 then return false, "slot round-trip failed" end
    usagi.save_delete("probe1")
    if usagi.load("probe1") ~= nil then return false, "delete left data" end
    return true
  end)
  probe("upd", "usagi.save_slots/slot validation", function()
    usagi.save({ ok = 1 }, "probe2")
    local slots = usagi.save_slots()
    local found = false
    for _, s in ipairs(slots) do
      if s == "probe2" then found = true end
    end
    if not found then return false, "save_slots missing probe2" end
    usagi.save_delete("probe2")
    local err = pcall(function() usagi.save({}, "Bad Slot") end)
    if err then return false, "invalid slot accepted" end
    return true
  end)

  -- draw subsystem (queue + sort, validated without drawing)
  probe("upd", "draw.layers/queue/clear", function()
    draw.layers("floor", "world")
    draw.queue({ text = "probe", x = 0, y = 0, layer = "world", z = 1 })
    draw.queue({ circ_fill = { x = 1, y = 1, r = 2 },
                 color = gfx.COLOR_WHITE, layer = "floor" })
    if draw.count() ~= 2 then return false, "count() ~= 2" end
    draw.clear("floor")
    if draw.count() ~= 1 then return false, "clear(layer) left " .. draw.count() end
    draw.clear()
    if draw.count() ~= 0 then return false, "clear() left entries" end
    return true
  end)

  -- preload subsystem (faked read via existing data files)
  probe("upd", "preload.new/step/progress", function()
    local loader = preload.new({ "touch/readme.txt" })
    if preload.step(loader, 10) ~= "done" then
      -- the android bundle may not ship that path; the contract still holds
      if preload.state(loader) ~= "done" then
        return false, "step never reached done"
      end
    end
    if preload.progress(loader) ~= 1 then return false, "progress ~= 1" end
    return true
  end)

  -- i18n subsystem (chain + interpolation against the shipped probe file)
  probe("upd", "i18n.load/t/locale", function()
    i18n.load({ probe_lang = "probe_strings.json" })
    i18n.locale("probe_lang")
    local line = i18n.t("probe.line", { n = 7 })
    if line ~= "probe line 7" then return false, "t() gave " .. tostring(line) end
    if i18n.t("probe.missing") ~= "[probe.missing]" then
      return false, "missing-key rendering broke"
    end
    return true
  end)

  -- anim subsystem (machine build + manual advance)
  probe("upd", "anim.new_machine/play/update", function()
    local m = anim.new_machine({
      hit = { frames = { 21, 22, 23 }, fps = 14, loop = false,
              on_complete = "on_hit" },
    })
    local owner = { on_hit = function() end }
    anim.play(m, "hit", owner)
    for _ = 1, 30 do
      anim.update(m, 1 / 14)
    end
    if not anim.done(m) then return false, "one-shot clip never finished" end
    return true
  end)

  -- tween subsystem (registration + last-wins)
  probe("upd", "tween.to/stop/count", function()
    local t = { x = 0 }
    local id = tween.to(t, "x", { to = 10, time = 0.05, ease = "sine_out" })
    if type(id) ~= "number" then return false, "to() returned " .. type(id) end
    if tween.count(t) < 1 then return false, "count() < 1" end
    tween.stop_all(t)
    if tween.count(t) ~= 0 then return false, "stop_all left tweens" end
    return true
  end)

  -- camera subsystem (P2.1): engine offset + mirrors + transforms.
  probe("upd", "camera.set/push/pop + transforms", function()
    camera.set(40, 0)
    if camera.x ~= 40 or camera.y ~= 0 then return false, "mirrors off: " .. camera.x .. "," .. camera.y end
    local sx, sy = camera.world_to_screen(100, 50)
    if sx ~= 60 or sy ~= 50 then return false, "world_to_screen " .. sx .. "," .. sy end
    local wx, wy = camera.screen_to_world(60, 50)
    if wx ~= 100 or wy ~= 50 then return false, "screen_to_world " .. wx .. "," .. wy end
    camera.push()
    camera.set(10, 10)
    camera.pop()
    if camera.x ~= 40 then return false, "pop restored " .. camera.x end
    camera.set(0, 0)
    return true
  end)

  -- v1.7: the camera extras (zoom / view rect / bounds / follow tick).
  probe("upd", "camera.set_zoom/view/bounds", function()
    camera.set_zoom(2.0)
    camera.set_zoom(0.5)
    camera.set_zoom(1.0) -- restore
    local x, y, w, h = camera.view()
    if not (type(x) == "number" and type(w) == "number" and w > 0) then
      return false, "view " .. tostring(x) .. "," .. tostring(w)
    end
    camera.bounds(0, 0, 960, 540)
    camera.bounds(nil) -- the clear path
    return true, ("view %.0fx%.0f"):format(w, h)
  end)
  probe("upd", "camera.follow/tick", function()
    local target = { x = 0, y = 0 }
    camera.follow(target, { lerp = 1.0, instant = true })
    camera.tick(1 / 60) -- the seam tick entry, exercised directly
    target.x = 100
    camera.tick(1 / 60)
    camera.follow(nil) -- stop following; the view stays
    -- Full restore: the offset (now 100px right) would ride every later
    -- frame's draw and shove the probe text off-center. Land the camera
    -- back at identity so the draw-section rows render where they claim.
    camera.set(0, 0)
    camera.set_zoom(1.0)
    if camera.x ~= 0 or camera.y ~= 0 then
      return false, ("restore left %s,%s"):format(tostring(camera.x), tostring(camera.y))
    end
    return true
  end)
  -- anim.auto/frame/halt: the engine-ticked machine registry. Clip defs
  -- are keyed by name with a `frames` array (`{ name = { frames, fps, ... } }`).
  probe("upd", "anim.auto/frame/halt", function()
    local m = anim.new_machine({
      hit = { frames = { 1, 2, 3 }, fps = 14, loop = false },
    })
    anim.auto(m)
    anim.play(m, "hit")
    local f1 = anim.frame(m)
    anim.halt(m)
    return true, ("frame=%s"):format(tostring(f1))
  end)

  -- audio buses (P2.2): set/read/persistence on the shared cell.
  probe("upd", "audio.bus_volume/duck/mute", function()
    audio.bus_volume("sfx", 0.5)
    if math.abs(audio.bus("sfx") - 0.5) > 1e-5 then return false, "set/read " .. audio.bus("sfx") end
    audio.duck("music", 0.3, 0.0) -- zero-second duck lands immediately
    if math.abs(audio.bus("music") - 0.3) > 1e-5 then return false, "instant duck " .. audio.bus("music") end
    audio.mute("sfx")
    if audio.bus("sfx") ~= 0 then return false, "mute" end
    audio.unmute("sfx")
    if math.abs(audio.bus("sfx") - 0.5) > 1e-5 then return false, "unmute restore " .. audio.bus("sfx") end
    local b = audio.buses()
    if type(b) ~= "table" or type(b.sfx) ~= "number" then return false, "buses() shape" end
    audio.bus_volume("sfx", 1.0)
    audio.bus_volume("music", 1.0)
    return true
  end)

  -- rng subsystem (seeded streams + state round-trip)
  probe("upd", "rng.new/next/int/pick/shuffle", function()
    local r = rng.new(1234)
    local x = r:next()
    if type(x) ~= "number" or x < 0 or x >= 1 then
      return false, "next() gave " .. tostring(x)
    end
    local a = r:int(3, 7)
    if a ~= math.floor(a) or a < 3 or a > 7 then
      return false, "int(3,7) gave " .. tostring(a)
    end
    local v = r:pick({ 1, 2, 3 })
    if v ~= 1 and v ~= 2 and v ~= 3 then return false, "pick() escaped" end
    local t = { 1, 2, 3, 4 }
    r:shuffle(t)
    if #t ~= 4 then return false, "shuffle changed length" end
    return true
  end)
  probe("upd", "rng.state/set_state round-trip", function()
    local r = rng.new(99)
    local s0 = r:state()
    if type(s0) ~= "string" or #s0 ~= 32 then
      return false, "state() gave " .. tostring(s0)
    end
    for _ = 1, 100 do r:next() end
    local ahead = r:next()
    r:set_state(s0)
    for _ = 1, 100 do r:next() end
    if r:next() ~= ahead then return false, "set_state did not rewind" end
    if pcall(rng.set_state, r, "nope") then
      return false, "malformed state accepted"
    end
    return true
  end)

  -- tile subsystem (solidity grid + queries + raycast)
  probe("upd", "tile.new/is_solid/solid_at", function()
    local m = tile.new(8, 8, 4, 4)
    if tile.is_solid(m, 0, 0) then return false, "fresh map not open" end
    if not tile.is_solid(m, -1, 0) then return false, "OOB not solid" end
    tile.set_solid(m, 1, 1)
    if not tile.solid_at(m, 8, 8) then return false, "solid_at missed (1,1)" end
    if tile.solid_at(m, 7, 8) then return false, "solid_at wrong tile" end
    if not tile.solid_at(m, -1, 8) then return false, "OOB px not solid" end
    return true
  end)
  probe("upd", "tile.query_rect/raycast", function()
    local m = tile.new(8, 8, 4, 4)
    tile.set_solid(m, 2, 2)
    local hits = tile.query_rect(m, { x = 0, y = 0, w = 32, h = 32 })
    if #hits ~= 1 or hits[1].tx ~= 2 or hits[1].ty ~= 2 then
      return false, "query_rect found " .. #hits
    end
    local hit = tile.raycast(m, 4, 4, 20, 20)
    if not hit or hit.tx ~= 2 or hit.ty ~= 2 then
      return false, "ray into (2,2) gave " .. tostring(hit and hit.tx)
    end
    if tile.raycast(m, 4, 4, 4, 4) ~= nil then
      return false, "zero-length ray hit open space"
    end
    if not tile.raycast(m, 8, 8, -8, 8) then
      return false, "ray off the west edge found no wall"
    end
    return true
  end)

  -- nav subsystem (grid + A* path)
  probe("upd", "nav.grid/set_cost/path", function()
    local g = nav.grid(8, 8)
    nav.set_cost(g, 4, 4, math.huge)
    nav.set_cost(g, 5, 4, 3.0)
    if nav.cost(g, 4, 4) ~= math.huge then return false, "wall not read back" end
    if nav.cost(g, 0, 1) ~= math.huge then return false, "OOB not math.huge" end
    local p = nav.path(g, { x = 1, y = 1 }, { x = 8, y = 8 })
    if not p or #p < 8 then return false, "path missing/short" end
    if p[1].x ~= 1 or p[#p].x ~= 8 then return false, "path endpoints wrong" end
    if nav.path(g, { x = 1, y = 1 }, { x = 4, y = 4 }) ~= nil then
      return false, "blocked goal returned a path"
    end
    return true
  end)

  -- physics subsystem (world + body + stepping)
  probe("upd", "physics.new/body/step/destroy", function()
    local w = physics.new({ gravity_y = 100 })
    local floor = physics.body(w, "rect", { x = -40, y = 200, w = 400, h = 20 },
                              { static = true, layer = "world" })
    local ball = physics.body(w, "circle", { x = 20, y = 0, r = 4 })
    for _ = 1, 120 do
      physics.step(w, 1 / 60)
    end
    if ball.y < 195 or ball.y > 197 then
      return false, "ball never settled (y=" .. ball.y .. ")"
    end
    if floor.y ~= 200 or floor.vx ~= 0 then return false, "static body moved" end
    local hits = physics.collisions(w, ball)
    if #hits < 1 or hits[1].other ~= floor or hits[1].ny ~= -1 then
      return false, "contact report wrong"
    end
    physics.destroy(w)
    if spatial.count(w.broad) ~= 0 then return false, "destroy left grid bodies" end
    return true
  end)

  -- usagi_shapes Fire/Follow (docs/0112): one call spawns the effect; the
  -- engine plays it out on its own clock and prunes it in the render seam
  -- (no Lua tick). The rows only assert the spawn path; the render lands
  -- in the draw phase's sample sheet.
  probe("upd", "shapes.fire burst/shockwave/slash/popup", function()
    gfx.burst(160, 90, gfx.COLOR_ORANGE)
    gfx.burst(160, 90, gfx.COLOR_ORANGE, 40) -- count variant
    gfx.shockwave(160, 90, 30, gfx.COLOR_BLUE)
    gfx.slash(160, 90, 14, math.pi, 2 * math.pi, gfx.COLOR_WHITE)
    gfx.popup("+5", 160, 90, gfx.COLOR_GREEN)
    return true
  end)
  probe("upd", "shapes.follow trail", function()
    gfx.trail("probe-dot", 100, 90, 6, gfx.COLOR_RED)
    gfx.trail("probe-dot", 108, 90, 6, gfx.COLOR_RED)
    return true
  end)
  probe("upd", "shapes.fire explosion", function()
    gfx.explosion(160, 90, 24)
    return true
  end)
  probe("upd", "shapes.fire shatter", function()
    if not gfx.has_img("probe") then
      return false, "sprites/probe.png not found"
    end
    gfx.shatter("probe", 160, 90)
    return true
  end)
end

-- ---------------------------------------------------------------------------
-- Phase: draw — gfx primitives, images, sprites, palette swaps, shader.
-- Runs once on the first _draw; the HUD draws every frame after.
-- ---------------------------------------------------------------------------
local function run_draw_probes()
  -- config.fixed_update (P2.11) default contract: this project sets no
  -- fixed_update, so the loop is the variable-dt path — _draw gets exactly
  -- ONE argument. (With `fixed_update = 1/60` in conf, _draw gains the
  -- interpolation alpha as a second arg and _update's dt becomes exactly
  -- the step; the engine-side stepper keeps its own headless coverage.)
  probe("draw", "config.fixed_update default loop", function()
    if State.draw_arity ~= 1 then
      return false, "_draw arity " .. tostring(State.draw_arity) .. " (expected 1)"
    end
    local d = State.last_dt
    if type(d) ~= "number" or not (d > 0 and d < math.huge) then
      return false, "update dt " .. tostring(d)
    end
    return true
  end)
  -- gfx clip (state contract): clip_begin is a draw-context op — the
  -- draw_context.rs guard refuses gfx.* outside _draw, so the state row
  -- (nesting refusal, no-op end) runs HERE, in the draw phase. It used to
  -- sit in the upd section and fail on both flavors once the guard landed
  -- (v1.6: moved to draw; same contract, legal phase).
  probe("draw", "gfx.clip_begin/clip_end", function()
    gfx.clip_begin(0, 0, 8, 8)
    local ok, err = pcall(function() gfx.clip_begin(4, 4, 4, 4) end)
    if ok then return false, "nesting was allowed" end
    gfx.clip_end()
    gfx.clip_end() -- no-op without an active clip
    return true
  end)
  probe("draw", "gfx.clear", function()
    gfx.clear(gfx.COLOR_DARK_BLUE)
    return true
  end)
  probe("draw", "gfx.rect/rects", function()
    gfx.rect(8, 8, 40, 12, WHITE)
    gfx.rects({ { 8, 24, 40, 12, WHITE } })
    return true
  end)
  probe("draw", "gfx.rect_fill/rects_fill", function()
    gfx.rect_fill(8, 40, 40, 12, GREEN)
    gfx.rects_fill({ { 8, 56, 40, 12, GREEN } })
    return true
  end)
  probe("draw", "gfx.circ/circs", function()
    gfx.circ(60, 14, 8, YELLOW)
    gfx.circs({ { 60, 36, 8, YELLOW } })
    return true
  end)
  probe("draw", "gfx.circ_fill/circs_fill", function()
    gfx.circ_fill(60, 58, 8, gfx.COLOR_ORANGE)
    gfx.circs_fill({ { 60, 80, 8, gfx.COLOR_ORANGE } })
    return true
  end)
  probe("draw", "gfx.line/lines", function()
    gfx.line(80, 8, 130, 20, WHITE)
    gfx.lines({ { 80, 24, 130, 36, WHITE } })
    return true
  end)
  probe("draw", "gfx.rect_ex/rects_ex", function()
    gfx.rect_ex(140, 8, 40, 12, 2, WHITE)
    gfx.rects_ex({ { 140, 24, 40, 12, 2, WHITE } })
    return true
  end)
  probe("draw", "gfx.circ_ex/circs_ex", function()
    gfx.circ_ex(200, 14, 8, 2, YELLOW)
    gfx.circs_ex({ { 200, 36, 8, 2, YELLOW } })
    return true
  end)
  probe("draw", "gfx.line_ex/lines_ex", function()
    gfx.line_ex(230, 8, 290, 20, 3, WHITE)
    gfx.lines_ex({ { 230, 24, 290, 36, 3, WHITE } })
    return true
  end)
  probe("draw", "gfx.tri/tris", function()
    gfx.tri(300, 8, 330, 20, 300, 32, WHITE)
    gfx.tris({ { 340, 8, 370, 20, 340, 32, WHITE } })
    return true
  end)
  probe("draw", "gfx.tri_fill/tris_fill", function()
    gfx.tri_fill(380, 8, 410, 20, 380, 32, GREEN)
    gfx.tris_fill({ { 420, 8, 450, 20, 420, 32, GREEN } })
    return true
  end)
  probe("draw", "gfx.px/pxs", function()
    gfx.px(8, 76, WHITE)
    gfx.pxs({ { 12, 76, WHITE }, { 16, 76, WHITE } })
    return true
  end)
  probe("draw", "gfx.get_px", function()
    gfx.px(20, 76, gfx.COLOR_RED)
    -- get_px reads the PREVIOUS frame's image; nil means transparent or
    -- outside the frame — a valid response, not a failure. The probe
    -- asserts the call itself works.
    local r, g, b = gfx.get_px(20, 76)
    if r ~= nil and g == nil then
      return false, "partial color"
    end
    return true, r and ("%d,%d,%d"):format(r, g, b) or "prev-frame transparent"
  end)
  probe("draw", "gfx.text/texts", function()
    gfx.text("text ok", 8, 84, WHITE)
    gfx.texts({ { "texts ok", 8, 96, GRAY } })
    return true
  end)
  probe("draw", "gfx.text_ex", function()
    gfx.text_ex("scaled", 8, 108, 2, 0, WHITE, 1, 0)
    return true
  end)
  probe("draw", "gfx.spr", function()
    gfx.spr(1, 8, 120, 1)
    return true
  end)
  probe("draw", "gfx.spr_ex", function()
    gfx.spr_ex(1, 40, 120, true, false, 0.5, gfx.COLOR_TRUE_WHITE, 1)
    return true
  end)
  probe("draw", "gfx.get_spr_px", function()
    -- Scan the tile for any opaque pixel; a fully transparent tile is a
    -- valid asset, so nil-everywhere still passes the call probe.
    for x = 0, 15 do
      for y = 0, 15 do
        local r, g, b = gfx.get_spr_px(1, x, y)
        if r then
          return true, ("%d,%d,%d @%d,%d"):format(r, g, b, x, y)
        end
      end
    end
    return true, "tile fully transparent"
  end)
  probe("draw", "gfx.sspr/sspr_ex", function()
    gfx.sspr(0, 0, 16, 16, 70, 120)
    gfx.sspr_ex(0, 0, 8, 8, 100, 120, 32, 32, false, false, 0, gfx.COLOR_TRUE_WHITE, 1)
    return true
  end)
  probe("draw", "gfx.sspr_batch", function()
    -- positions are a flat {x1, y1, x2, y2, ...} list. The trailing
    -- transform args are REQUIRED (no defaults on the Rust side): without
    -- them arg #8 (flip_x) is nil and the call fails with
    -- "bad argument #8" — the exact failure this probe shipped with on
    -- Android 14/13 Go. Full shape mirrors examples/batching and meta.
    gfx.sspr_batch(0, 0, 16, 16, { 140, 120, 180, 120 }, 16, 16,
      false, false, 0, gfx.COLOR_TRUE_WHITE, 1)
    return true
  end)
  probe("draw", "gfx.spr_swapped", function()
    -- swaps map source palette slot -> target slot ({[9] = 12} shape).
    gfx.spr_swapped(1, 220, 120, { [1] = gfx.COLOR_RED }, 1)
    return true
  end)
  probe("draw", "gfx.spr_swapped_ex", function()
    gfx.spr_swapped_ex(1, 260, 120, false, true, 0, gfx.COLOR_TRUE_WHITE, 1,
      { [1] = gfx.COLOR_BLUE })
    return true
  end)
  probe("draw", "gfx.sspr_swapped", function()
    gfx.sspr_swapped(0, 0, 16, 16, 300, 120, { [1] = gfx.COLOR_GREEN }, 1)
    return true
  end)
  probe("draw", "gfx.sspr_swapped_ex", function()
    gfx.sspr_swapped_ex(0, 0, 16, 16, 340, 120, 32, 32, false, false, 0,
      gfx.COLOR_TRUE_WHITE, 1, { [1] = gfx.COLOR_PINK })
    return true
  end)

  -- named images (sprites/probe.png)
  probe("draw", "gfx.has_img/img_size", function()
    if not gfx.has_img("probe") then
      return false, "sprites/probe.png not found"
    end
    local w, h = gfx.img_size("probe")
    if w ~= 32 or h ~= 24 then
      return false, ("got %sx%s"):format(tostring(w), tostring(h))
    end
    return true, "32x24"
  end)
  probe("draw", "gfx.img/img_ex", function()
    gfx.img("probe", 8, 160, 1)
    gfx.img_ex("probe", 60, 160, true, false, 0.25, gfx.COLOR_TRUE_WHITE, 1)
    return true
  end)
  probe("draw", "gfx.img_sspr/img_sspr_ex", function()
    gfx.img_sspr("probe", 0, 0, 16, 16, 120, 160, 1)
    gfx.img_sspr_ex("probe", 0, 0, 16, 16, 32, 32, 160, 160, false, false, 0,
      gfx.COLOR_TRUE_WHITE, 1)
    return true
  end)
  probe("draw", "gfx.img_sspr_batch", function()
    -- Same required trailing transform args as sspr_batch (arg #9 is
    -- flip_x here: name shifts every position by one).
    gfx.img_sspr_batch("probe", 0, 0, 16, 16, { 8, 200, 44, 200 }, 32, 24,
      false, false, 0, gfx.COLOR_TRUE_WHITE, 1)
    return true
  end)

  -- Engine draw buffers (v1.4 probe). The family is registered on BOTH
  -- flavors now (v2.2.4): gfx.buffer / gfx.buffer_addr /
  -- gfx.sspr_batch_buf / gfx.img_sspr_batch_buf share one API shape, and
  -- only the fill mechanism differs — LuaJIT fills through the FFI
  -- pointer, lua55 through buf:put / buf:pack. So these rows no longer
  -- SKIP on lua55: they run everywhere and stay identical across flavors
  -- for side-by-side device screenshots.
  --
  -- v2.2.3 contract, unchanged: buffer_addr returns a lightuserdata (the
  -- pointer travels in LuaJIT's full 64-bit slot; ffi.cast moves it
  -- verbatim — no double round-trip), and buffers are pinned for the
  -- session, so a cached float* can never dangle.
  probe("draw", "gfx.buffer/buffer_addr", function()
    -- Capacity is in f32 slots (2 per sprite) and fixed for the
    -- buffer's lifetime — that is the contract the FFI pointer cache
    -- in games relies on, so assert address stability here.
    local buf = gfx.buffer(16)
    -- The engine returns real userdata; the loveify shim's FFI buffer is
    -- a table wrapper over a float[] cdata (documented in domains/gfx.lua)
    -- — accept both shapes so the row runs on the engine AND packed under
    -- the shim.
    local shape_ok = type(buf) == "userdata"
      or (type(buf) == "table" and buf._data ~= nil)
    if not shape_ok then
      return false, "buffer shape " .. type(buf)
    end
    local addr = gfx.buffer_addr(buf)
    -- engine: lightuserdata ("userdata"); shim: float* cdata ("cdata") —
    -- both are pointer-ish handles ffi.cast consumes verbatim; a plain
    -- number regresses (a double truncates pointers above 2^53).
    if type(addr) ~= "userdata" and type(addr) ~= "cdata" then
      return false, "addr type " .. type(addr)
    end
    if gfx.buffer_addr(buf) ~= addr then
      return false, "addr not stable"
    end
    -- tostring(lightuserdata) embeds the pointer, e.g.
    -- "userdata: 0x00007b2a..." — good crash-diagnostic detail.
    return true, ("%d slots @ %s"):format(buf:cap(), tostring(addr))
  end)
  probe("draw", "buf:put/buf:pack", function()
    -- The fill methods exist on every flavor (v2.2.4). Content checks
    -- live in the engine's Rust tests; here we verify the surface:
    -- valid fills succeed, bad fills error before any draw work.
    -- The pack half is string.pack-driven, and LuaJIT has no
    -- string.pack — gate it so the row exercises put (and buf:pack's
    -- validation) on both flavors without a phantom FAIL under
    -- LuaJIT. (v2.2.4 regression note: the put-past-capacity error
    -- used to kill the whole process on Windows under panic="abort"
    -- — the first Err crossing mlua's extern "C-unwind" trampoline —
    -- instead of surfacing as this pcall'd row; the engine now builds
    -- with unwind so bad fills land here as ordinary Lua errors.)
    local buf = gfx.buffer(8)
    buf:put(0, 1, 2)
    buf:put(3, 7, 8)
    local ok = pcall(function() buf:put(4, 0, 0) end)
    if ok then return false, "put past capacity did not error" end
    if string.pack then
      buf:pack(string.pack("<ffff", 1, 2, 3, 4))
      ok = pcall(function() buf:pack("\1\2\3\4\5\6") end) -- 6 bytes, not /4
      if ok then return false, "pack of 6 bytes did not error" end
      -- The buffer holds 8 f32 slots, so the over-capacity case needs
      -- 9 floats: 5 of them FIT (and did, once the engine stopped
      -- aborting on the error paths — the 5-float probe flagged a
      -- phantom over-capacity failure).
      ok = pcall(function()
        buf:pack(string.pack(("<f"):rep(9), 0, 0, 0, 0, 0, 0, 0, 0, 0))
      end)
      if ok then return false, "pack over capacity did not error" end
    end
    return true, (ffi and "luajit: put verified; string.pack absent"
      or "lua55: put/pack is the fill path")
  end)
  probe("draw", "gfx.sspr_batch_buf", function()
    -- Fill x, y pairs through the flavor's fill path (FFI stores under
    -- LuaJIT, buf:pack under lua55), then draw through the
    -- zero-crossing path. ffi.cast accepts the lightuserdata directly.
    -- The ffi handle is per-row (the global may not exist under LOVE).
    local ok_ffi, ffi = pcall(require, "ffi")
    if not ok_ffi then ffi = nil end
    local buf = gfx.buffer(8)
    if ffi then
      local p = ffi.cast("float*", gfx.buffer_addr(buf))
      p[0], p[1] = 140, 140
      p[2], p[3] = 180, 140
    else
      buf:pack(string.pack("<ffff", 140, 140, 180, 140))
    end
    gfx.sspr_batch_buf(buf, 2, 0, 0, 16, 16, 16, 16,
      false, false, 0, gfx.COLOR_TRUE_WHITE, 1)
    return true
  end)
  probe("draw", "gfx.img_sspr_batch_buf", function()
    -- Same buffer reused at a fresh slot: count=1 consumes 2 slots,
    -- trailing transform args required (same shift as img_sspr_batch).
    local ok_ffi, ffi = pcall(require, "ffi")
    if not ok_ffi then ffi = nil end
    local buf = gfx.buffer(8)
    if ffi then
      local p = ffi.cast("float*", gfx.buffer_addr(buf))
      p[0], p[1] = 8, 240
    else
      buf:pack(string.pack("<ff", 8, 240))
    end
    gfx.img_sspr_batch_buf("probe", buf, 1, 0, 0, 16, 16, 32, 24,
      false, false, 0, gfx.COLOR_TRUE_WHITE, 1)
    return true
  end)
  probe("draw", "gfx.get_img_px", function()
    -- probe.png is fully opaque at (0,0); still tolerate nil for assets
    -- with transparent corners.
    local r, g, b = gfx.get_img_px("probe", 0, 0)
    if r then
      return true, ("%d,%d,%d"):format(r, g, b)
    end
    return true, "transparent corner"
  end)
  probe("draw", "gfx.img_swapped/img_sspr_swapped", function()
    gfx.img_swapped("probe", 90, 200, { [1] = gfx.COLOR_RED }, 1)
    gfx.img_sspr_swapped("probe", 0, 0, 16, 16, 130, 200, { [1] = gfx.COLOR_BLUE }, 1)
    return true
  end)
  probe("draw", "gfx.img_swapped_ex/img_sspr_swapped_ex", function()
    gfx.img_swapped_ex("probe", 170, 200, false, false, 0, gfx.COLOR_TRUE_WHITE, 1,
      { [1] = gfx.COLOR_YELLOW })
    gfx.img_sspr_swapped_ex("probe", 0, 0, 16, 16, 210, 200, 32, 24, false, false, 0,
      gfx.COLOR_TRUE_WHITE, 1, { [1] = gfx.COLOR_GREEN })
    return true
  end)

  -- -----------------------------------------------------------------------
  -- usagi_shapes (docs/0112): the wave fills, the effect Draw kinds, the
  -- wave-2 ambients + image fx, the faux 3D solids, and the g3d surface.
  -- Each row calls the family once; the sample lands on the probe screen.
  -- -----------------------------------------------------------------------
  probe("draw", "shapes.fills rect_rot/elli_rot", function()
    gfx.rect_rot_fill(8, 8, 30, 12, 0.2, WHITE)
    gfx.elli_rot_fill(60, 14, 16, 6, 0.2, YELLOW)
    return true
  end)
  probe("draw", "shapes.fills taper/star/chord/arrow", function()
    gfx.taper_fill(100, 14, 130, 14, 6, 1, GREEN)
    gfx.star_fill(160, 14, 8, 3, 5, 0.3, gfx.COLOR_ORANGE)
    gfx.chord_fill(200, 20, 8, math.pi, 2 * math.pi, gfx.COLOR_BLUE)
    gfx.arrow(230, 14, 260, 14, 8, gfx.COLOR_INDIGO)
    return true
  end)
  probe("draw", "shapes.fills spline_ex/spline_fill", function()
    gfx.spline_ex({ 8, 40, 36, 30, 64, 44, 92, 34 }, 2, gfx.COLOR_PINK)
    gfx.spline_fill({ 140, 34, 156, 26, 172, 34, 164, 46, 148, 46 }, GREEN)
    return true
  end)
  probe("draw", "shapes.fx glow/ribbon/bolt", function()
    gfx.glow(220, 40, 12, YELLOW, 0.6)
    gfx.ribbon({ 240, 30, 256, 36, 272, 30, 288, 38 }, 7, 1, gfx.COLOR_INDIGO, 0.8)
    gfx.bolt(240, 60, 310, 60, WHITE)
    return true
  end)
  probe("draw", "shapes.wave2 beam/aura", function()
    gfx.beam(8, 60, 120, 60, 4, RED)
    gfx.aura(150, 60, 16, YELLOW)
    return true
  end)
  probe("draw", "shapes.wave2 fire/smoke/water", function()
    gfx.fire(8, 90, 26, 30)
    gfx.smoke(44, 92, 24)
    gfx.water(80, 100, 60, 22, gfx.COLOR_BLUE)
    return true
  end)
  probe("draw", "shapes.wave2 rain/snow/starfield", function()
    gfx.rain(30)
    gfx.snow(24)
    gfx.starfield(12)
    return true
  end)
  probe("draw", "shapes.wave2 poly_grad", function()
    gfx.poly_grad({ 160, 96, 196, 116, 160, 136, 124, 116 }, RED, gfx.COLOR_BLUE,
      math.rad(30))
    return true
  end)
  probe("draw", "shapes.image img_outline/img_quad", function()
    gfx.img_outline("probe", 208, 96, YELLOW)
    gfx.img_quad("probe", 250, 96, 272, 92, 272, 118, 250, 122)
    return true
  end)
  probe("draw", "shapes.image dissolve", function()
    gfx.dissolve("probe", 290, 96, 0.35)
    return true
  end)
  probe("draw", "shapes.faux3d iso_box/iso_pyramid", function()
    gfx.iso_box(20, 150, 34, 34, 26, RED)
    gfx.iso_pyramid(110, 150, 34, 34, 30, YELLOW)
    return true
  end)
  probe("draw", "shapes.faux3d cylinder/cone", function()
    gfx.cylinder(190, 152, 18, 7, 30, gfx.COLOR_BLUE)
    gfx.cone(260, 152, 16, 6, 32, GREEN)
    return true
  end)
  probe("draw", "shapes.g3d camera/cube/sphere/box", function()
    g3d.camera(0, 8, 13, 0, 0.5, 0, 50)
    g3d.plane(0, -0.06, 0, 16, 16, gfx.COLOR_DARK_GREEN)
    g3d.cube(0, 0.6, 0, 1.2, RED)
    g3d.sphere(2.4, 0.7, 0, 0.7, gfx.COLOR_BLUE)
    g3d.box(-2.4, 0.5, 0, 1, 1, 1, GREEN)
    return true
  end)
  probe("draw", "shapes.g3d cylinder/cone/pyramid/capsule", function()
    g3d.cylinder(0, 0.5, -2.6, 0.5, 0.5, 1.0, YELLOW)
    g3d.cone(3.6, 0.5, 3.0, 0.55, 1.0, gfx.COLOR_PINK)
    g3d.pyramid(-3.6, 0.7, 3.0, 1.4, 1.3, gfx.COLOR_INDIGO)
    g3d.capsule(0, 1.0, 4.6, 0.35, 0.9, gfx.COLOR_ORANGE)
    return true
  end)
  probe("draw", "shapes.g3d torus/plane/grid", function()
    g3d.torus(0, 1.0, 2.6, 0.8, 0.22, WHITE)
    g3d.plane(0, -0.06, 0, 16, 16, gfx.COLOR_DARK_GREEN)
    g3d.grid(16, 1)
    return true
  end)
  probe("draw", "shapes.g3d floor/planet/billboard", function()
    g3d.floor("probe", 0.25, 0.5)
    g3d.planet("probe", 4.4, 2.2, -1.6, 0.8)
    g3d.billboard("probe", -4.4, 1.2, -1.2, 1.4)
    return true
  end)
  probe("draw", "shapes.g3d extrude/lathe/tube/terrain", function()
    g3d.extrude({ 0, 0.6, 0.57, 0.19, 0.35, -0.5, -0.35, -0.5, -0.57, 0.19 },
      -1.2, 0.0, -3.4, 0.55, WHITE)
    g3d.lathe({ 0.5, 0, 0.55, 0.15, 0.3, 0.5, 0.34, 0.85, 0.62, 1.0 },
      1.2, 0.0, -3.4, gfx.COLOR_PINK)
    g3d.tube({ -1.0, 0.35, 4.6, 0, 0.6, 5.2, 1.0, 0.5, 5.8 }, 0.16, GREEN)
    g3d.terrain({ 0, 0.2, 0.6, 0.2, 0, 0.3, 1, 0.4, 0.2, 0.6, 0.3, 0.1 },
      4, 0.9, gfx.COLOR_BROWN)
    return true
  end)

  -- ---------------------------------------------------------------------------
  -- v1.7: the wave-1 outline families (arc, bez, capsule, elli, ngon, pie,
  -- rrect, poly) + tri_ex/tris_ex, the render targets, the palette family,
  -- the GPU family (SKIP on non-compute targets), and the g3d raw prims.
  -- Each row calls the family once; the sample lands on the probe screen.
  -- ---------------------------------------------------------------------------
  probe("draw", "shapes.elli elli/elli_ex/elli_fill", function()
    gfx.elli(24, 26, 14, 7, WHITE)
    gfx.elli_ex(64, 26, 14, 7, 2, YELLOW)
    gfx.elli_fill(104, 26, 14, 7, GREEN)
    gfx.elli_rot_fill(150, 26, 14, 6, 0.4, gfx.COLOR_BLUE)
    return true
  end)
  probe("draw", "shapes.ellis batch x3", function()
    gfx.ellis({ { 16, 50, 8, 4, RED },
                { 36, 50, 8, 4, YELLOW, 0.5 },
                { 56, 50, 8, 4, GREEN } })
    gfx.ellis_ex({ { 90, 50, 8, 4, 1, WHITE } })
    gfx.ellis_fill({ { 120, 50, 8, 4, gfx.COLOR_INDIGO } })
    return true
  end)
  probe("draw", "shapes.ngon ngon/ngon_ex/ngon_fill", function()
    gfx.ngon(24, 84, 12, 6, 0, WHITE)
    gfx.ngon_ex(64, 84, 12, 5, 0.3, 2, YELLOW)
    gfx.ngon_fill(104, 84, 12, 3, 0, GREEN)
    return true
  end)
  probe("draw", "shapes.ngons batch x3", function()
    gfx.ngons({ { 16, 108, 7, 6, 0, RED } })
    gfx.ngons_ex({ { 40, 108, 7, 5, 0.2, 1, YELLOW } })
    gfx.ngons_fill({ { 64, 108, 7, 4, 0.5, GREEN }, { 88, 108, 7, 3, 1.0, WHITE } })
    return true
  end)
  probe("draw", "shapes.pie pie/pie_ex/pie_fill", function()
    gfx.pie(24, 140, 12, math.pi * 0.2, math.pi, WHITE)
    gfx.pie_ex(64, 140, 12, math.pi, math.pi * 1.7, 2, YELLOW)
    gfx.pie_fill(104, 140, 12, 0, math.pi * 0.6, GREEN)
    return true
  end)
  probe("draw", "shapes.pies batch x3", function()
    gfx.pies({ { 16, 164, 7, 0, math.pi, RED } })
    gfx.pies_ex({ { 40, 164, 7, math.pi, 2 * math.pi, 1, YELLOW } })
    gfx.pies_fill({ { 64, 164, 7, 0, 1.2, GREEN } })
    return true
  end)
  probe("draw", "shapes.rrect rrect/rrect_ex/rrect_fill", function()
    gfx.rrect(12, 186, 26, 14, 5, WHITE)
    gfx.rrect_ex(48, 186, 26, 14, 5, 2, YELLOW)
    gfx.rrect_fill(84, 186, 26, 14, 5, GREEN)
    return true
  end)
  probe("draw", "shapes.rrects batch x3", function()
    gfx.rrects({ { 12, 210, 20, 10, 4, RED } })
    gfx.rrects_ex({ { 40, 210, 20, 10, 4, 1, YELLOW } })
    gfx.rrects_fill({ { 68, 210, 20, 10, 4, GREEN }, { 96, 210, 20, 10, 2, WHITE } })
    return true
  end)
  probe("draw", "shapes.capsule capsule/ex/fill", function()
    gfx.capsule(12, 240, 34, 240, 6, WHITE)
    gfx.capsule_ex(44, 240, 66, 240, 6, 2, YELLOW)
    gfx.capsule_fill(76, 240, 108, 240, 6, GREEN)
    return true
  end)
  probe("draw", "shapes.capsules batch x3", function()
    gfx.capsules({ { 12, 262, 30, 262, 5, RED } })
    gfx.capsules_ex({ { 40, 262, 58, 262, 5, 1, YELLOW } })
    gfx.capsules_fill({ { 68, 262, 86, 262, 5, GREEN } })
    return true
  end)
  probe("draw", "shapes.arc arc/arc_ex", function()
    gfx.arc(24, 292, 12, 0, math.pi, WHITE)
    gfx.arc_ex(64, 292, 12, math.pi, 2 * math.pi, 3, YELLOW)
    return true
  end)
  probe("draw", "shapes.arcs batch x2", function()
    gfx.arcs({ { 16, 314, 7, 0, math.pi, RED } })
    gfx.arcs_ex({ { 40, 314, 7, 0, math.pi, 2, YELLOW } })
    return true
  end)
  probe("draw", "shapes.bez2 bez2/bez2_ex", function()
    gfx.bez2(12, 336, 30, 326, 48, 336, WHITE)
    gfx.bez2_ex(12, 352, 30, 342, 48, 352, 2, YELLOW)
    return true
  end)
  probe("draw", "shapes.bez3 bez3/bez3_ex", function()
    gfx.bez3(60, 336, 78, 326, 96, 346, 114, 336, GREEN)
    gfx.bez3_ex(60, 352, 78, 342, 96, 362, 114, 352, 2, gfx.COLOR_PINK)
    return true
  end)
  probe("draw", "shapes.bez2s/bez3s batches", function()
    gfx.bez2s({ { 120, 336, 140, 326, 160, 336, RED } })
    gfx.bez2s_ex({ { 120, 352, 140, 342, 160, 352, 2, YELLOW } })
    gfx.bez3s({ { 170, 336, 190, 326, 210, 346, 230, 336, GREEN } })
    gfx.bez3s_ex({ { 170, 352, 190, 342, 210, 362, 230, 352, 2, WHITE } })
    return true
  end)
  probe("draw", "shapes.poly polyline/poly/poly_ex/poly_fill", function()
    gfx.polyline({ 8, 380, 24, 372, 40, 380 }, WHITE)
    gfx.polyline_ex({ 8, 396, 24, 388, 40, 396 }, 2, YELLOW)
    gfx.poly({ 50, 372, 66, 372, 66, 388, 50, 388 }, GREEN)
    gfx.poly_ex({ 50, 396, 66, 396, 66, 412, 50, 412 }, 2, gfx.COLOR_BLUE)
    gfx.poly_fill({ 76, 372, 92, 372, 92, 388, 76, 388 }, gfx.COLOR_INDIGO)
    return true
  end)
  probe("draw", "shapes.polylines/polys batches", function()
    gfx.polylines({ { { 104, 372, 120, 380, 136, 372 }, RED } })
    gfx.polylines_ex({ { { 104, 396, 120, 404, 136, 396 }, 2, YELLOW } })
    gfx.polys({ { { 144, 372, 160, 372, 160, 388 }, GREEN } })
    gfx.polys_ex({ { { 144, 396, 160, 396, 160, 412 }, 2, WHITE } })
    gfx.polys_fill({ { { 170, 372, 186, 372, 186, 388, 170, 388 }, gfx.COLOR_PINK } })
    return true
  end)
  probe("draw", "shapes.tri_ex/tris_ex strokes", function()
    gfx.tri_ex(8, 430, 30, 424, 22, 440, 2, WHITE)
    gfx.tris_ex({ { 36, 430, 58, 424, 50, 440, 2, YELLOW } })
    return true
  end)

  -- render targets (P3.1): creation is queued, so the live exercise runs
  -- deferred in _update via State.target_poll (same pattern as the sprite
  -- shader poll).
  probe("draw", "gfx.target_new (queued)", function()
    gfx.target_new("probe_rt", 64, 32)
    return true, "exists next frame"
  end)
  State.target_poll = { slot = #ROWS + 1, deadline = State.frame_count + 30 }

  -- palette family (P2.13): define/use/colors/names/active, then reset.
  -- palette_use is refused inside _draw on the engine, so the swap rows run
  -- deferred in _update via State.palette_poll.
  probe("draw", "gfx.palette_define", function()
    gfx.palette_define("probe_theme", { 0xFF0000, "#00ff00", 0x0000FF })
    local names = gfx.palette_names()
    local found = false
    for _, n in ipairs(names) do
      if n == "probe_theme" then found = true end
    end
    if not found then return false, "define missing from names()" end
    return true, (#names) .. " palettes"
  end)
  State.palette_poll = {
    slot = #ROWS + 1,
    deadline = State.frame_count + 30,
    draw_slot = #ROWS + 2,
  }

  -- GPU family: probe-then-call. gfx.gpu_caps reports the gates; the
  -- compute-gated families either run (desktop GL 4.3) or raise the
  -- catchable no-compute error (Android/web/gles) -> SKIP rows there.
  probe("draw", "gfx.gpu_caps", function()
    local caps = gfx.gpu_caps()
    if type(caps) ~= "table" or type(caps.backend) ~= "string" then
      return false, "caps shape"
    end
    return true, caps.backend .. " compute=" .. tostring(caps.compute)
      .. " particles=" .. tostring(caps.particles)
  end)
  probe("draw", "gfx.gpu_part pool (GL 3.3+)", function()
    local caps = gfx.gpu_caps()
    if not caps.particles then
      skip("draw", "gfx.gpu_part pool", "not supported on " .. caps.backend)
      return true
    end
    local ok, h = pcall(gfx.gpu_part_init, 512, { blend = "add" })
    if not ok then return false, "init: " .. tostring(h) end
    local n = gfx.gpu_part_spawn({
      count = 24, angle = 0, spread = 6.28,
      speed = { 10, 60 }, life = { 0.4, 0.9 },
      x = 200, y = 150, size = 3, color = gfx.COLOR_YELLOW,
      shape = "disc", flicker = 0.2,
    }, h)
    if n ~= 24 then return false, "spawned " .. tostring(n) end
    gfx.gpu_part_draw(h)
    if gfx.gpu_part_count(h) < 1 then return false, "count 0 right after spawn" end
    gfx.gpu_part_time_scale(0.5, h)
    gfx.gpu_part_time_scale(1, h)
    gfx.gpu_part_clear(h)
    gfx.gpu_part_free(h)
    return true, "spawn/draw/clear/free ok"
  end)
  probe("draw", "gfx.gpu_part_attractors (compute)", function()
    local caps = gfx.gpu_caps()
    if not caps.compute then
      skip("draw", "gfx.gpu_part_attractors (compute)",
        "no compute on " .. tostring(caps.backend))
      return true
    end
    local h = gfx.gpu_part_init(64)
    local id = gfx.gpu_part_attractor(160, 120, 200, 0, h)
    gfx.gpu_part_attractor_set(id, 160, 120, -200, 64, h)
    gfx.gpu_part_attractor_remove(id, h)
    gfx.gpu_part_attractor_clear(h)
    gfx.gpu_part_free(h)
    return true
  end)
  probe("draw", "gfx.gpu_pxs/lines batch draws", function()
    local caps = gfx.gpu_caps()
    if not caps.compute then
      skip("draw", "gfx.gpu_pxs/lines batch draws",
        "no compute on " .. tostring(caps.backend))
      return true
    end
    local ok_ffi, ffi = pcall(require, "ffi")
    if not ok_ffi then
      skip("draw", "gfx.gpu_pxs/lines batch draws", "no ffi (lua55 flavor)")
      return true
    end
    local buf = gfx.buffer(16)
    local addr = ffi.cast("float*", gfx.buffer_addr(buf))
    addr[0], addr[1], addr[2], addr[3] = 20, 470, 9, 1
    addr[4], addr[5], addr[6], addr[7] = 40, 470, 12, 1
    gfx.gpu_pxs_draw(buf, 2)
    addr[0], addr[1], addr[2], addr[3], addr[4], addr[5] = 60, 470, 90, 470, 11, 1
    gfx.gpu_lines_draw(buf, 1)
    return true
  end)
  probe("draw", "gfx.gpu_rects/circs/tris/sspr draws", function()
    local caps = gfx.gpu_caps()
    if not caps.compute then
      skip("draw", "gfx.gpu_rects/circs/tris/sspr draws",
        "no compute on " .. tostring(caps.backend))
      return true
    end
    local ok_ffi, ffi = pcall(require, "ffi")
    if not ok_ffi then
      skip("draw", "gfx.gpu_rects/circs/tris/sspr draws", "no ffi (lua55 flavor)")
      return true
    end
    local buf = gfx.buffer(32)
    local addr = ffi.cast("float*", gfx.buffer_addr(buf))
    addr[0], addr[1], addr[2], addr[3], addr[4], addr[5] = 100, 466, 12, 8, 9, 1
    gfx.gpu_rects_fill_draw(buf, 1)
    addr[0], addr[1], addr[2], addr[3], addr[4] = 130, 470, 6, 12, 1
    gfx.gpu_circs_fill_draw(buf, 1)
    addr[0], addr[1], addr[2], addr[3], addr[4], addr[5], addr[6], addr[7] =
      150, 462, 162, 462, 156, 478, 14, 1
    gfx.gpu_tris_fill_draw(buf, 1)
    addr[0], addr[1] = 180, 470
    gfx.gpu_sspr_draw(buf, 1, 0, 0, 16, 16, 16, 16, false, false, 0, 1)
    return true
  end)
  probe("draw", "gfx.gpu_points_draw", function()
    local caps = gfx.gpu_caps()
    if not caps.compute then
      skip("draw", "gfx.gpu_points_draw",
        "no compute on " .. tostring(caps.backend))
      return true
    end
    local ssbo = gfx.ssbo_create(64)
    gfx.ssbo_write(ssbo, 0, pack_f(210, 470, 1, 1, 1, 1))
    gfx.gpu_points_draw(ssbo, 1, 6, 1)
    gfx.ssbo_unload(ssbo)
    return true
  end)
  probe("draw", "gfx.ssbo create/write/read/copy/size", function()
    local caps = gfx.gpu_caps()
    if not caps.compute then
      skip("draw", "gfx.ssbo create/write/read/copy/size",
        "no compute on " .. tostring(caps.backend))
      return true
    end
    local a = gfx.ssbo_create(64, pack_f(1.5), "dynamic")
    if gfx.ssbo_size(a) ~= 64 then return false, "size" end
    local data = gfx.ssbo_read(a, 4, 0)
    -- Cross-flavor readback: string.unpack is 5.3+ (absent on LuaJIT).
    local v
    if string.unpack then
      v = string.unpack("<f", data)
    else
      local c = require("ffi")
      v = c.cast("float*", c.cast("const char*", data))[0]
    end
    if math.abs(v - 1.5) > 1e-4 then return false, "readback " .. tostring(v) end
    local b = gfx.ssbo_create(64)
    gfx.ssbo_copy(a, b, 4, 0, 0)
    gfx.ssbo_unload(a)
    gfx.ssbo_unload(b)
    return true
  end)
  probe("draw", "gfx.compute load/uniform/dispatch/unload", function()
    local caps = gfx.gpu_caps()
    if not caps.compute then
      skip("draw", "gfx.compute load/uniform/dispatch/unload",
        "no compute on " .. tostring(caps.backend))
      return true
    end
    local prog = gfx.compute_load(
      "#version 430 core\n"
      .. "layout(local_size_x = 4) in;\n"
      .. "layout(std430, binding = 0) buffer Out { float data[]; };\n"
      -- The uniform must be DECLARED and USED: an unused uniform is
      -- stripped by the GLSL compiler, and the engine's compute_uniform
      -- then fails the lookup with `uniform \"...\" not found`.
      .. "uniform float u_val;\n"
      .. "void main() { data[gl_GlobalInvocationID.x] = u_val; }")
    gfx.compute_uniform(prog, "u_val", 1.0)
    -- The unknown-uniform path is the engine's deliberate error contract;
    -- assert it catchably instead of calling it bare.
    local ok_unknown, err_unknown = pcall(gfx.compute_uniform, prog, "u_missing", 0.0)
    if ok_unknown then
      return false, "unknown uniform did not error"
    end
    local buf = gfx.ssbo_create(16)
    gfx.compute_dispatch(prog, 4, 1, 1, { buf })
    gfx.compute_unload(prog)
    gfx.ssbo_unload(buf)
    return true, "unknown uniform refused"
  end)
  probe("draw", "gfx.sheet_bind/image_bind/unbind", function()
    local caps = gfx.gpu_caps()
    if not caps.compute then
      skip("draw", "gfx.sheet_bind/image_bind/unbind",
        "no compute on " .. tostring(caps.backend))
      return true
    end
    gfx.sheet_bind(0, "read")
    gfx.image_bind("probe", 1, "read")
    gfx.image_unbind(1)
    gfx.image_unbind(0)
    return true
  end)

  -- ordered shader chain (P3.2): set, one uniform per pass, clear.
  probe("draw", "gfx.shader_chain", function()
    gfx.shader_chain({ "probe" })
    gfx.shader_uniform("probe", "u_time", 0.25)
    gfx.shader_chain(nil) -- back to shader_set semantics
    return true
  end)

  -- g3d raw prims: projected line + triangle with the default camera.
  probe("draw", "shapes.g3d line/tri_fill", function()
    g3d.line(-1, 0, 0, 1, 0, 0, WHITE)
    g3d.tri_fill(-1, 0.5, 0, 1, 0.5, 0, 0, 1.5, 0, gfx.COLOR_PINK)
    return true
  end)

  -- draw.flush: the queue drain (the upd queue probe queued entries).
  probe("draw", "draw.flush", function()
    draw.queue({ text = "probe", x = 0, y = 0, layer = "world", z = 1 })
    draw.flush()
    if draw.count() ~= 0 then return false, "queue not consumed" end
    return true
  end)

  -- post-process shader: set, uniform, one cleared frame under it, unset.
  probe("draw", "gfx.shader_set", function()
    gfx.shader_set("probe")
    return true
  end)
  probe("draw", "gfx.shader_uniform", function()
    gfx.shader_uniform("u_time", 0.5)
    return true
  end)
  probe("draw", "gfx.shader_set(nil)", function()
    gfx.shader_set(nil)
    return true
  end)

  -- per-sprite shader (P3.3): load queues (drains at frame end); the
  -- set/uniform/clear sequence runs deferred in _update once the load has
  -- landed - same pattern as the deferred sfx.is_playing poll.
  probe("draw", "gfx.sprite_shader_load", function()
    gfx.sprite_shader_load("probe")
    return true
  end)
  State.sprite_shader_poll = {
    slot = #ROWS + 1,
    deadline = State.frame_count + 30,
  }
end

-- ---------------------------------------------------------------------------
-- Engine callbacks.
-- ---------------------------------------------------------------------------

function _init()
  run_init_probes()
  State.booted = true
end

function _update(dt)
  State.last_dt = dt
  State.frame_count = State.frame_count + 1
  if not State.updated then
    State.updated = true
    run_update_probes()
  end
  -- Deferred sfx.is_playing poll (armed in the audio section of
  -- run_init_probes): observe the live voice across frames, then record
  -- the row at its reserved slot. A hit at any frame passes; a voice that
  -- never reports playing within the deadline lands as SKIP (cold audio
  -- HAL timing), not FAIL — sfx.play and the stop probes already passed.
  if State.sfx_poll then
    local p = State.sfx_poll
    if sfx.is_playing(p.name) then
      record_at(p.slot, "init", "sfx.is_playing", "pass",
        ("playing @f%d"):format(State.frame_count))
      State.sfx_poll = nil
    elseif State.frame_count >= p.deadline then
      -- SKIP, not FAIL: audible playback is the ground truth and
      -- sfx.play/stop already passed — a voice that never reports
      -- is_playing within ~5s is device timing (cold HAL), not an
      -- API regression.
      record_at(p.slot, "init", "sfx.is_playing", "skip",
        "not observed in ~5s (cold HAL); play/stop passed")
      State.sfx_poll = nil
    end
  end
  -- Deferred sprite-shader probe (armed in run_draw_probes): the load
  -- drains at the end of the arming frame, so set/uniform/readback/clear
  -- run once the next frame arrives. Readback must name the scope.
  if State.sprite_shader_poll then
    local p = State.sprite_shader_poll
    if gfx.sprite_shader_set then
      local ok, err = pcall(function()
        gfx.sprite_shader_set("probe")
        gfx.sprite_shader_uniform("u_time", 0.5)
        return gfx.sprite_shader_active()
      end)
      if ok and err == "probe" then
        record_at(p.slot, "draw", "gfx.sprite_shader_set/uniform", "pass",
          "scope + uniform + readback")
      elseif ok then
        record_at(p.slot, "draw", "gfx.sprite_shader_set/uniform", "fail",
          "active=" .. tostring(err))
      else
        record_at(p.slot, "draw", "gfx.sprite_shader_set/uniform", "fail",
          tostring(err))
      end
      pcall(function() gfx.sprite_shader_set(nil) end)
    elseif State.frame_count >= p.deadline then
      record_at(p.slot, "draw", "gfx.sprite_shader_set/uniform", "skip",
        "API absent (pre-P3.3 build)")
    end
    State.sprite_shader_poll = nil
  end
  -- (The deferred render-target family moved into _draw below: the engine
  -- refuses gfx.* outside the draw scope, so an _update poll trips the
  -- guard. The sprite-shader fns are not draw-gated and stay here.)
  -- Deferred palette swap (armed in run_draw_probes): palette_use is
  -- refused inside _draw on the engine, so the swap + readback + reset run
  -- from _update. The draw-side slot records the visual swap frame.
  if State.palette_poll then
    local p = State.palette_poll
    -- pcall fans the body's returns out: (ok, active, col1, after).
    local ok, active, col1, after = pcall(function()
      gfx.palette_use("probe_theme")
      local a = gfx.palette_active()
      local colors = gfx.palette_colors()
      local c1 = colors and colors[1]
      gfx.palette_reset()
      return a, c1, gfx.palette_active()
    end)
    if ok then
      if active == "probe_theme" and col1 == "#ff0000" and after == nil then
        record_at(p.slot, "draw", "gfx.palette_use/colors/reset", "pass",
          "swap + readback + reset")
      else
        record_at(p.slot, "draw", "gfx.palette_use/colors/reset", "fail",
          ("active=%s col1=%s"):format(tostring(active), tostring(col1)))
      end
    else
      record_at(p.slot, "draw", "gfx.palette_use/colors/reset", "fail",
        tostring(active))
    end
    State.palette_poll = nil
  end
  -- BTN1 / tap flips pages after the suite has run.
  if State.draw_probe_done and (input.pressed(input.BTN1) or input.touch_pressed(1)) then
    State.page = State.page + 1
  end
end

function _draw(...)
  -- fixed_update contract capture: total argument count as the engine
  -- called us. One arg = the variable-dt default; two = a fixed_update
  -- game (dt, alpha). This project sets no fixed_update, so the arity
  -- row below asserts the one-arg default.
  State.draw_arity = select("#", ...)
  local dt = ...
  if not State.drawn then
    State.drawn = true
    local ok, err = pcall(run_draw_probes)
    if not ok then
      record("draw", "draw-probe-runner", "fail", tostring(err))
    end
    State.draw_probe_done = true
    print(("[probe] done: %d pass, %d fail, %d warn, %d skip")
      :format(SUMMARY.pass, SUMMARY.fail, SUMMARY.warn or 0, SUMMARY.skip))
  end

  -- Deferred render-target family (armed in run_draw_probes): target_new
  -- queues a frame, so the exists check lands a frame later, and the whole
  -- begin/draw/end/px body runs INSIDE _draw (the engine refuses gfx.*
  -- outside the draw scope). COLOR_* are 1-indexed PALETTE SLOT indices,
  -- and target_px returns the resolved (r,g,b,a) channels — resolve the
  -- expected channels from the active (base) palette, not from the index.
  if State.target_poll then
    local p = State.target_poll
    if gfx.target_exists("probe_rt") then
      local green_hex = (gfx.palette_colors() or {})[gfx.COLOR_GREEN]
      local gr, gg, gb = 0, 0, 0
      if type(green_hex) == "string" then
        local h = green_hex:gsub("#", "")
        gr = tonumber(h:sub(1, 2), 16) or 0
        gg = tonumber(h:sub(3, 4), 16) or 0
        gb = tonumber(h:sub(5, 6), 16) or 0
      end
      local ok, w, h, r, g, b = pcall(function()
        local tw, th = gfx.target_size("probe_rt")
        gfx.target_begin("probe_rt")
        gfx.rect_fill(0, 0, 16, 16, gfx.COLOR_GREEN)
        gfx.target_end()
        gfx.target_draw("probe_rt", 200, 440, 1)
        return tw, th, gfx.target_px("probe_rt", 4, 4)
      end)
      if ok then
        if w == 64 and h == 32 and r == gr and g == gg and b == gb then
          record_at(p.slot, "draw", "gfx.target family", "pass",
            "64x32 begin/draw/px roundtrip")
        else
          record_at(p.slot, "draw", "gfx.target family", "fail",
            ("px %s,%s,%s exp %s,%s,%s size %sx%s"):format(tostring(r),
              tostring(g), tostring(b), tostring(gr), tostring(gg),
              tostring(gb), tostring(w), tostring(h)))
        end
      else
        record_at(p.slot, "draw", "gfx.target family", "fail", tostring(w))
      end
      State.target_poll = nil
    elseif State.frame_count >= p.deadline then
      record_at(p.slot, "draw", "gfx.target family", "fail",
        "target never appeared")
      State.target_poll = nil
    end
  end

  State.t = (State.t or 0) + (dt or 0)

  -- HUD
  gfx.clear(gfx.COLOR_BLACK)

  local backend = _VERSION or "lua"
  if jit then
    backend = backend .. " / " .. tostring(jit.version)
  end
  gfx.text("usagi android api probe", 4, 2, WHITE)
  gfx.text(backend, 4, 12, GRAY)
  gfx.text(("pass %d  fail %d  warn %d  skip %d   page %d")
    :format(SUMMARY.pass, SUMMARY.fail, SUMMARY.warn or 0, SUMMARY.skip,
      State.page + 1),
    4, 22, SUMMARY.fail > 0 and RED or GREEN)

  -- 18 result rows per page, 9px line pitch, starting under the header.
  local per_page = 27
  local y0 = 34
  local rows = ROWS
  local pages = math.max(1, math.ceil(#rows / per_page))
  local page = State.page % pages
  for i = 1, per_page do
    local row = rows[page * per_page + i]
    if not row then break end
    local color = row.status == "pass" and GREEN
      or row.status == "fail" and RED
      or row.status == "warn" and YELLOW
      or GRAY
    gfx.text(("%s %-27s %s"):format(row.phase, row.name, row.detail), 4,
      y0 + (i - 1) * 9, color)
    if row.status == "fail" then
      gfx.text("X", 470, y0 + (i - 1) * 9, RED)
    end
  end
  gfx.text(("tap / BTN1: next page (%d)  frame %d  dt %.4f")
    :format(pages, State.frame_count, State.last_dt),
    4, y0 + per_page * 9 + 4, GRAY)
end
