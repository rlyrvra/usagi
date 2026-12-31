-- main.lua
-- The M1 vertical-slice example: boot parity smoke for the web-js target.
-- Shapes, text, sprites, camera, input, one sfx, a timer, and a tween —
-- the engine surfaces the runtime must honor before the flagship boots.
-- Every frame prints its test state; the smoke checks the screenshot
-- differs from blank and the console stays error-free.

State = State or {}
State.t = State.t or 0
State.sprite = State.sprite or 1
State.hits = State.hits or 0
State.last_key = State.last_key or "-"
State.mouse_moved = State.mouse_moved or false

function _init()
  print("hello: init, GAME_W=" .. usagi.GAME_W .. " GAME_H=" .. usagi.GAME_H)
  camera.set(0, 0)
  timer.after(0.5, function()
    State.timed = true
    print("hello: timer fired")
  end)
  tween.to(State, "sprite", { to = 24, time = 1.0, ease = "sine_in_out" })
  sfx.play("blip")
  music.loop("loop")
end

function _update(dt)
  State.t += dt
  if input.pressed(input.LEFT) then State.x = (State.x or 40) - 60 * dt end
  if input.pressed(input.RIGHT) then State.x = (State.x or 40) + 60 * dt end
  if input.pressed(input.UP) then State.y = (State.y or 40) - 60 * dt end
  if input.pressed(input.DOWN) then State.y = (State.y or 40) + 60 * dt end
  if input.key_pressed(input.KEY_R) then State.last_key = "R" end
  if input.key_pressed(input.KEY_A) then State.last_key = "A" end
  local mx, my = input.mouse()
  State.mx, State.my = mx, my
  if input.mouse_pressed(input.MOUSE_LEFT) then
    State.hits += 1
    effect.screen_shake(0.2, 3)
    sfx.play_ex("blip", 0.5, 1.2, 0)
    State.tx = mx
    State.ty = my
    print("hello: click " .. State.hits .. " at " .. mx .. "," .. my)
  end
  local wx, wy = camera.screen_to_world(mx, my)
  State.w = { x = wx, y = wy }
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)
  -- world space: camera-transformed
  camera.set(State.x or 40, State.y or 40)
  gfx.rect_fill(20, 20, 60, 40, gfx.COLOR_BLUE)
  gfx.rect_fill(State.x or 40, State.y or 40, 8, 8, gfx.COLOR_YELLOW)
  gfx.circ_fill(140, 60, 22, gfx.COLOR_RED)
  gfx.circ_ex(140, 60, 30, 2, gfx.COLOR_PEACH)
  gfx.line_ex(10, 110, 150, 90, 3, gfx.COLOR_GREEN)
  gfx.tri_fill(30, 130, 70, 130, 50, 100, gfx.COLOR_ORANGE)
  gfx.elli_ex(200, 40, 30, 14, 2, gfx.COLOR_PINK)
  gfx.rect_rot_fill(180, 90, 40, 20, 0.6, gfx.COLOR_INDIGO)
  gfx.spr(17, 100, 100, 1)
  gfx.img("player", 210, 100, 1)
  -- screen space: camera reset
  camera.set(0, 0)
  gfx.text("web-js target online", 8, 6, gfx.COLOR_WHITE)
  gfx.text_ex("t=" .. string.format("%.1f", State.t) .. " sprite=" .. State.sprite,
    8, 20, 1, 0, gfx.COLOR_LIGHT_GRAY)
  gfx.text("mouse " .. (State.mx or -1) .. "," .. (State.my or -1) ..
    " hits=" .. State.hits .. " key=" .. State.last_key, 8, 34, gfx.COLOR_WHITE)
  if State.tx then
    gfx.circ_fill(State.tx, State.ty, 3, gfx.COLOR_YELLOW)
  end
  -- batching: one call, many entries
  gfx.rects_fill({
    { 8, 46, 12, 12, gfx.COLOR_GREEN },
    { 24, 46, 12, 12, gfx.COLOR_RED },
    { 40, 46, 12, 12, gfx.COLOR_BLUE },
  })
end
