-- name = per sprite shader demo
-- pixel_perfect = false

-- gfx.sprite_shader_* (P3.3): scope a loaded shader to emit-time draws -
-- the engine's BeginShaderMode equivalent, across the vb fast path,
-- immediate draws, shapes, and text. The scope persists across frames
-- (the frame-end drop keeps the engine overlays clean) and F5 clears it.
--   BTN1 / 1 -> toggle the wave scope (right column wobbles, left stands
--               still - the A/B proves the scope is exactly the draws
--               between set and clear)
--   BTN2 / 2 -> cycle the u_strength uniform (0.0 .. 0.9)
--   Z (BTN5) -> USAGI_SPRITE_SHADER_SMOKE=1 probe: load, set, uniform,
--               readback, draw through a constant-color shader, verify
--               the pixel via gfx.get_px, clear; exits nonzero on failure
--
-- Smoke: USAGI_SPRITE_SHADER_SMOKE=1 runs frames, probes via gfx.get_px,
-- exits nonzero on failure.

local STRENGTHS = { 0.0, 0.3, 0.6, 0.9 }

function _init()
  State = State or {}
  State.log = State.log or {}
  if not State.armed then
    State.armed = true
    -- Loads defer one frame (the target_new discipline): set happens in
    -- _update only once gfx.sprite_shader_active()/set stop erroring.
    gfx.sprite_shader_load("wave")
    gfx.sprite_shader_load("probe")
    State.scope_on = false
    State.strength_idx = 2
    State.smoke = (os.getenv("USAGI_SPRITE_SHADER_SMOKE") ~= nil)
    State.smoke_frame = 0
    State.smoke_phase = "wait_loaded"
  end
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

function _update(dt)
  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    State.scope_on = not State.scope_on
    if State.scope_on then
      gfx.sprite_shader_set("wave")
      gfx.sprite_shader_uniform("u_strength", STRENGTHS[State.strength_idx])
      gfx.sprite_shader_uniform("u_time", usagi.elapsed)
    else
      gfx.sprite_shader_set(nil)
    end
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    State.strength_idx = (State.strength_idx % #STRENGTHS) + 1
    if State.scope_on then
      -- The uniform needs an ACTIVE scope: State survives a reload but the
      -- shader scope does not, so BTN2 before the scope is re-established
      -- errored ("no sprite shader is active"). Mirror the _draw guard.
      if gfx.sprite_shader_active() == nil then
        gfx.sprite_shader_set("wave")
      end
      gfx.sprite_shader_uniform("u_strength", STRENGTHS[State.strength_idx])
    end
  end

  -- Smoke self-run: exercise the full API contract, then verify the pixel
  -- path through a constant-color program.
  if State.smoke then
    State.smoke_frame = State.smoke_frame + 1
    if State.smoke_phase == "wait_loaded" and State.smoke_frame >= 3 then
      gfx.sprite_shader_set("probe")
      if gfx.sprite_shader_active() ~= "probe" then
        error("USAGI_SPRITE_SHADER_SMOKE: active readback mismatch")
      end
      gfx.sprite_shader_uniform("u_time", 0.5)
      State.smoke_phase = "draw_red"
      log("PASS: load -> set -> uniform -> readback")
    elseif State.smoke_phase == "draw_red" and State.smoke_frame >= 5 then
      -- The red column is drawn THIS frame through the probe scope; the
      -- sprite sits at (40, 96) 24x16, so the pixel reads next frame.
      State.smoke_phase = "verify"
    elseif State.smoke_phase == "verify" and State.smoke_frame >= 6 then
      local r, g, b, slot = gfx.get_px(44, 100)
      gfx.sprite_shader_set(nil)
      if gfx.sprite_shader_active() ~= nil then
        error("USAGI_SPRITE_SHADER_SMOKE: clear did not end the scope")
      end
      -- get_px returns (r8, g8, b8, palette_slot): the constant-red
      -- program must have painted the quad.
      if slot == gfx.COLOR_RED or (r == 255 and g == 0 and b == 0) then
        log("PASS: pixel drawn through the sprite shader scope")
        log("SMOKE PASS")
      else
        log("FAIL: pixel is not red through the scope")
        error("USAGI_SPRITE_SHADER_SMOKE: the quad did not render through the custom program")
      end
      State.smoke_phase = "done"
    end
  end
end

function _draw()
  gfx.clear(gfx.COLOR_DARK_BLUE)

  -- The reference column: plain sprites (the default program).
  for i = 0, 3 do
    gfx.rect_fill(40, 40 + i * 32, 24, 16, gfx.COLOR_PEACH)
  end
  gfx.text("default", 40, 174, gfx.COLOR_WHITE)

  -- The scope column: same sprites through the wave shader.
  local scope_on = State.scope_on or State.smoke_phase == "draw_red"
  if scope_on and gfx.sprite_shader_active() == nil and State.scope_on then
    gfx.sprite_shader_set("wave")
    gfx.sprite_shader_uniform("u_strength", STRENGTHS[State.strength_idx])
  end
  if scope_on and gfx.sprite_shader_active() ~= nil then
    -- The wobble is time-driven: feed the live clock every frame (the smoke
    -- pins u_time=0.5, so respect that phase while it runs).
    if State.smoke_phase ~= "draw_red" then
      gfx.sprite_shader_uniform("u_time", usagi.elapsed)
    end
  end
  if scope_on then
    for i = 0, 3 do
      gfx.rect_fill(120, 40 + i * 32, 24, 16, gfx.COLOR_PEACH)
    end
    gfx.text("wave", 120, 174, gfx.COLOR_WHITE)
    if State.scope_on then
      gfx.sprite_shader_set(nil)
    end
  else
    for i = 0, 3 do
      gfx.rect_fill(120, 40 + i * 32, 24, 16, gfx.COLOR_PEACH)
    end
    gfx.text("wave (scope off)", 120, 174, gfx.COLOR_WHITE)
  end

  -- The smoke's red probe: drawn under the probe scope so the readback
  -- proves the custom program painted it.
  if State.smoke_phase == "draw_red" then
    gfx.sprite_shader_set("probe")
    gfx.rect_fill(40, 96, 24, 16, gfx.COLOR_PEACH)
    gfx.sprite_shader_set(nil)
  end

  gfx.text("SPRITE SHADER DEMO", 4, 4, gfx.COLOR_YELLOW)
  gfx.text("1: scope  2: strength  Z: smoke", 4, 14, gfx.COLOR_LIGHT_GRAY)
  gfx.text("scope: " .. tostring(scope_on) .. "  strength: " .. STRENGTHS[State.strength_idx],
    4, usagi.GAME_H - 10, gfx.COLOR_GREEN)
  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 30 + 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
