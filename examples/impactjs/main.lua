-- name = ImpactJS shim demo
--
-- A playable Impact-shaped game on the usagi surface (docs/0105-impactjs-shim.md):
-- ig.main boots an ig.Game, the level loads from Weltmeister-shaped JSON
-- (level_test.json), the player walks/jumps with gravity + tile collision
-- through ig.Entity's integrator, coins collect via check(), and the
-- camera rides usagi's own follow (P2.1) through a proxy.
--
--   Arrow keys / d-pad -> run
--   Z / BTN1 / SPACE   -> jump (while standing)
--   X / BTN2           -> reset the run (respawn coins)
--
-- The HUD text renders through ig.Font's REAL bitmap-font metrics
-- (sprites/font_default.png - marker row + per-glyph widths, Impact's
-- format), so ported text layout holds exactly. The bake comes from the
-- same Silver.ttf the custom_font demo ships (Silver by Poppy Works,
-- CC-BY-4.0); regenerate with scripts/gen_ig_font.py.
--
-- The point of the demo: game code reads like an Impact game (classes,
-- entities, loadLevel, bindings) while every line under it is usagi.

local ig = require("ig_shim")

-- The player: Impact's Entity contract verbatim (accel/friction/gravity,
-- anims from a sheet, check() against the coin type).
Player = ig.Entity.extend({
  size = { x = 12, y = 14 },
  offset = { x = 2, y = 2 },
  maxVel = { x = 110, y = 220 },
  friction = { x = 600, y = 0 },
  accelGround = 480,
  accelAir = 200,
  jump = 240,
  type = ig.Entity.TYPE.A,
  checkAgainst = ig.Entity.TYPE.B,
  collides = ig.Entity.COLLIDES.LITE,
  animSheet = nil,

  init = function(self, x, y, settings)
    self.parent(x, y, settings)
    self.animSheet = ig.AnimationSheet("media/walker.png", 16, 16)
    self:addAnim("idle", 1, { 0 })
    self:addAnim("walk", 0.1, { 0, 1, 2, 3, 4, 5, 6, 7 })
    self:addAnim("jump", 1, { 1 })
    self.currentAnim = self.anims.idle
    self.score = 0
    self.facing = 1
  end,

  update = function(self)
    local accel = self.standing and self.accelGround or self.accelAir
    if ig.input.state("left") then
      self.accel.x = -accel
      self.flip.x = true
    elseif ig.input.state("right") then
      self.accel.x = accel
      self.flip.x = false
    else
      self.accel.x = 0
    end
    if self.standing and ig.input.pressed("jump") then
      self.vel.y = -self.jump
    end
    -- Pick the clip by state, like an Impact platformer would.
    if not self.standing then
      self.currentAnim = self.anims.jump
    elseif self.vel.x ~= 0 then
      self.currentAnim = self.anims.walk
    else
      self.currentAnim = self.anims.idle
    end
    self.parent()
    -- Fell off the world (not reachable here - walls - but the ported
    -- shape keeps the guard).
    if self.pos.y > 400 then
      self.pos.x, self.pos.y = 60, 140
      self.vel.x, self.vel.y = 0, 0
    end
  end,

  check = function(self, other)
    if other and other.coin then
      -- The coin's value fragment (the editor inspector writes it in
      -- settings; an un-inspected coin stays at the class default of 1).
      self.score = self.score + (other.value or 1)
      other:kill()
      ig.game.on_coin()
    end
  end,

  draw = function(self)
    self.parent()
    if ig.font then
      ig.font:draw("score: " .. self.score, 4, 4)
    end
  end,
})

-- The coin: type B so the player's checkAgainst picks it up; a bobbing
-- diamond drawn through gfx (entities may draw anything, not just sheets).
Coin = ig.Entity.extend({
  size = { x = 10, y = 10 },
  collides = ig.Entity.COLLIDES.NEVER,
  type = ig.Entity.TYPE.B,
  gravityFactor = 0, -- decorations do not fall

  init = function(self, x, y, settings)
    self.parent(x, y, settings)
    self.coin = true
    self.base_y = self.pos.y
    self.phase = (x or 0) * 0.13
  end,

  update = function(self)
    -- Bob on a sine; the parent's integrator still runs (gravity 0).
    self.pos.y = self.base_y + math.sin((usagi.elapsed or 0) * 3 + self.phase) * 2
  end,

  draw = function(self)
    local cx = math.floor(self.pos.x + self.size.x / 2)
    local cy = math.floor(self.pos.y + self.size.y / 2)
    -- A two-frame "spin": wide diamond / narrow diamond.
    if math.floor((usagi.elapsed or 0) * 4 + self.phase) % 2 == 0 then
      gfx.rect_fill(cx - 3, cy - 3, 6, 6, gfx.COLOR_YELLOW)
      gfx.rect_fill(cx - 1, cy - 5, 2, 2, gfx.COLOR_PEACH)
    else
      gfx.rect_fill(cx - 1, cy - 3, 3, 6, gfx.COLOR_YELLOW)
      gfx.rect_fill(cx, cy - 5, 1, 2, gfx.COLOR_PEACH)
    end
  end,
})

-- The game: loadLevel from Weltmeister JSON, camera follow, coin count.
MyGame = ig.Game.extend({
  init = function(self)
    self.gravity = 480
    self.total_coins = 0
    self:loadLevel(ig.load_level_json("level_test.json"))
    self.total_coins = #self:getEntitiesByType("Coin")
    local player = self:getEntitiesByType("Player")[1]
    if player then
      self:follow(player, { deadzone = { w = 24, h = 24 }, lerp = 0.25 })
      self.player = player
    end
    -- The world is one view wide here, but bounds show the pattern.
    camera.bounds(0, 0, 320, 176)
  end,

  on_coin = function(self)
    sfx.play("coin")
  end,

  update = function(self)
    self.parent()
    if ig.input.pressed("reset") then
      -- Respawn the coin set: the shim's spawn/remove round-trip.
      for _, c in ipairs(self:getEntitiesByType("Coin")) do
        c._killed = true
      end
      local spots = { { 80, 120 }, { 110, 96 }, { 190, 112 }, { 264, 80 }, { 140, 48 } }
      for _, s in ipairs(spots) do
        self:spawnEntity("Coin", s[1], s[2], {})
      end
      self.total_coins = #self:getEntitiesByType("Coin")
    end
  end,

  draw = function(self)
    self.parent()
    local left = self.total_coins - #self:getEntitiesByType("Coin")
    if ig.font then
      ig.font:draw("coins left: " .. left, 4, 20)
    end
    gfx.text("[ig_shim] an Impact-shaped game on usagi", 4, 166, gfx.COLOR_LIGHT_GRAY)
  end,
})

-- Impact boot: canvas id, game class, fps, width, height, scale.
ig.main("#canvas", MyGame, 60, 320, 180, 1)

function _init()
  ig.boot()
  -- A real Impact bitmap font: exact widthOf, per-glyph blits. The bake
  -- ships next to the demo (marker row + glyph rows, Impact's format).
  ig.font = ig.Font("media/font_default.png")
  ig.font.letterspacing = 1
  -- Impact's bindings, verbatim shape: key -> action string.
  ig.input.bind(ig.Input.KEY.LEFT_ARROW, "left")
  ig.input.bind(ig.Input.KEY.RIGHT_ARROW, "right")
  ig.input.bind({ ig.Input.KEY.Z_KEY, ig.Input.KEY.SPACE }, "jump")
  ig.input.bind(ig.Input.KEY.X_KEY, "reset")
  -- The pad rides the same action names through the shim's fixed-action
  -- bridge (the engine's 11-action mask stays fixed; the shim maps).
  ig.input.pad_action(input.LEFT, "left")
  ig.input.pad_action(input.RIGHT, "right")
  ig.input.pad_action(input.BTN1, "jump")
  ig.input.pad_action(input.BTN2, "reset")
end

function _update(dt)
  ig.step(dt)
end

function _draw()
  ig.render()
end
