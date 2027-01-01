-- name = Last Source
-- Teaches: input.last_source() and the input.SOURCE_* constants (keyboard /
-- gamepad / touch), input.mapping_for() for control hints, and the
-- usagi.conf `bind_<action>` default-binding override — this project's
-- usagi.conf binds BTN3 to KEY_LSHIFT + KEY_U, so the BTN3 hint renders
-- "LShift" without touching the pause menu. On touch devices, holding a
-- finger flips the source to input.SOURCE_TOUCH (the overlay draws its own
-- glyphs; this example just reports the string).
-- APIs: input.last_source, input.SOURCE_*, input.mapping_for, input.held,
-- input.BTN*, gfx.text, gfx.COLOR_*.

State = State or { source = nil, btn1_hint = nil, btn3_hint = nil, smoke_n = 0 }

function _init()
  State.source = input.last_source()
  State.btn1_hint = input.mapping_for(input.BTN1) or "?"
  State.btn3_hint = input.mapping_for(input.BTN3) or "?"
  print("[last_source] btn1 = " .. State.btn1_hint .. ", btn3 = " .. State.btn3_hint)
end

function _update(_dt)
  State.source = input.last_source()
  State.btn1_hint = input.mapping_for(input.BTN1) or State.btn1_hint
  State.btn3_hint = input.mapping_for(input.BTN3) or State.btn3_hint

  if os.getenv("USAGI_LAST_SOURCE_SMOKE") then
    State.smoke_n += 1
    if State.smoke_n >= 30 then
      print("[last_source] smoke ok: source=" .. tostring(State.source) ..
        " btn3=" .. tostring(State.btn3_hint))
      usagi.quit()
    end
  end
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_DARK_BLUE)
  gfx.text("last_source: " .. tostring(State.source), 8, 8, gfx.COLOR_WHITE)
  gfx.text("btn1 (Z/J): " .. State.btn1_hint, 8, 24, gfx.COLOR_YELLOW)
  -- BTN3 comes from this project's usagi.conf bind row, not the engine defaults.
  gfx.text("btn3 (conf bind): " .. State.btn3_hint, 8, 40, gfx.COLOR_ORANGE)
  if State.source == input.SOURCE_TOUCH then
    gfx.text("touching", 8, 56, gfx.COLOR_GREEN)
  end
end
