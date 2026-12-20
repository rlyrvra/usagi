-- name = physics playground

-- The `physics` subsystem: auto-ticked arcade stepping on the engine's
-- seam (order timer -> tween -> anim -> physics). This project sets
-- fixed_update = 1/60 in usagi.conf, so the seam hands physics the fixed
-- step and every frame runs the same sim -- frame-rate independent.
--
--   Arrows / A-D or dpad -> run
--   UP / BTN1 -> jump (only while standing on something)
--   X / BTN2 -> fire a bouncy bullet
--
-- Push the crates around; bullets bounce off the world and crates but
-- pass through YOU (their mask skips the "player" layer). Bullets use a
-- fixed pool recycled oldest-first: physics v1 has no per-body removal,
-- and pooling is the honest pattern anyway (a used-up bullet parks in
-- the void offscreen as a static body until it is fired again).

local SPEED = 90
local JUMP = 220

function _init()
  State = State or {}
  if not State.world then
    local w = physics.new({ gravity_y = 400 })
    State.world = w
    -- Static scenery (layer "world").
    physics.body(w, "rect", { x = 0, y = 216, w = 320, h = 24 },
      { static = true, layer = "world" })                            -- floor
    physics.body(w, "rect", { x = 0, y = 0, w = 320, h = 8 },
      { static = true, layer = "world" })                            -- ceiling
    physics.body(w, "rect", { x = -8, y = 0, w = 8, h = 240 },
      { static = true, layer = "world" })                            -- left wall
    physics.body(w, "rect", { x = 320, y = 0, w = 8, h = 240 },
      { static = true, layer = "world" })                            -- right wall
    physics.body(w, "rect", { x = 96, y = 160, w = 64, h = 8 },
      { static = true, layer = "world" })                            -- ledge 1
    physics.body(w, "rect", { x = 208, y = 112, w = 64, h = 8 },
      { static = true, layer = "world" })                            -- ledge 2

    -- Pushable crates.
    State.crates = {}
    for i = 1, 3 do
      State.crates[i] = physics.body(w, "rect",
        { x = 140 + i * 24, y = 60, w = 14, h = 14 },
        { friction = 0.15, layer = "crate" })
    end

    -- The player: friction 0 (velocity is set directly each frame).
    State.player = physics.body(w, "rect", { x = 40, y = 180, w = 12, h = 16 },
      { layer = "player" })
    State.facing = 1

    -- Bouncy bullet pool, parked offscreen as static bodies.
    State.bullets = {}
    for i = 1, 6 do
      local b = physics.body(w, "circle", { x = -20, y = -20, r = 3 },
        { bounciness = 0.85, friction = 0.1, layer = "bullet",
          mask = { "world", "crate" } })
      b.static = true
      State.bullets[i] = b
    end
    State.next_bullet = 1
  end
end

local function resting_in_pool(b)
  return b.static and b.x < 0
end

function _update(dt)
  local p = State.player
  -- Contact with something push-up-shaped (ny = -1) = standing on it.
  local on_ground = false
  for _, hit in ipairs(physics.collisions(State.world, p)) do
    if hit.ny < 0 then
      on_ground = true
    end
  end

  -- Run.
  local move = 0
  if input.held(input.LEFT) then
    move = move - 1
  end
  if input.held(input.RIGHT) then
    move = move + 1
  end
  p.vx = move * SPEED
  if move ~= 0 then
    State.facing = move
  end

  -- Jump from ground contact only.
  if on_ground and (input.pressed(input.UP) or input.pressed(input.BTN1)) then
    p.vy = -JUMP
  end

  -- Fire: recycle the oldest bullet slot.
  if input.pressed(input.KEY_X) or input.pressed(input.BTN2) then
    local b = State.bullets[State.next_bullet]
    State.next_bullet = State.next_bullet % #State.bullets + 1
    b.static = false
    b.x = p.x + p.w / 2 + State.facing * 8
    b.y = p.y + 6
    b.vx = State.facing * 220
    b.vy = -40
  end

  -- A bullet that touches something with both speeds drained parks
  -- itself back in the pool (apexes have no contact, so mid-air freezes
  -- cannot happen).
  for _, b in ipairs(State.bullets) do
    if not b.static and #physics.collisions(State.world, b) > 0
      and math.abs(b.vx) < 8 and math.abs(b.vy) < 8 then
      b.static = true
      b.x, b.y, b.vx, b.vy = -20, -20, 0, 0
    end
  end
end

function _draw(_dt)
  gfx.clear(gfx.COLOR_BLACK)
  -- Scenery, crates, bullets, player -- straight from the body list.
  for _, b in ipairs(State.world.bodies) do
    if b.layer == "world" then
      gfx.rect_fill(b.x, b.y, b.w, b.h, gfx.COLOR_DARK_BLUE)
    elseif b.layer == "crate" then
      gfx.rect_fill(b.x, b.y, b.w, b.h, gfx.COLOR_YELLOW)
    elseif b.layer == "bullet" then
      if not resting_in_pool(b) then
        gfx.circ_fill(b.x, b.y, b.r, gfx.COLOR_ORANGE)
      end
    elseif b.layer == "player" then
      gfx.rect_fill(b.x, b.y, b.w, b.h, gfx.COLOR_GREEN)
    end
  end

  -- This-step contact count on the player (what games read after the tick).
  local hits = #physics.collisions(State.world, State.player)
  gfx.text("arrows run  up jump  X/BTN2 shoot", 4, 4, gfx.COLOR_WHITE)
  gfx.text("player contacts this step: " .. hits, 4, 14, gfx.COLOR_LIGHT_GRAY)
  gfx.text("fixed_update = 1/60 (usagi.conf) - physics rides the seam", 4, 226,
    gfx.COLOR_DARK_GRAY)
end
