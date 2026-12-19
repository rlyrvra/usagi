-- enemy.lua (v1)
-- The class module for the live reload demo.
--
-- This is the file to edit while the demo runs. It uses the standard Lua
-- class style: `Enemy.__index = Enemy`, objects created with
-- `setmetatable(e, Enemy)`. With module identity kept across live reloads,
-- enemies already spawned into `State` call the edited methods on the next
-- frame -- no reset, no lost progress.
--
-- Things to try (save after each edit, watch the screen):
--   1. Change VERSION to "v2" -> the header line updates.
--   2. Change TUNING.speed -> the enemies crawl faster or slower.
--   3. Add `Enemy.EXTRA = "just added"` -> a new line appears.
--   4. Delete the LEGACY line -> its line prints nil (the field is really
--      gone, not stale).
--   5. Edit :describe() to return anything else -> old enemies use it.

local Enemy = {}
Enemy.__index = Enemy

-- Editable module constants. These are re-merged onto the same table every
-- save; nothing here is mutable state (that belongs in State).
Enemy.VERSION = "v1"
Enemy.LEGACY = "delete me and save"
Enemy.TUNING = { speed = 14, legacy = 7 }

function Enemy.new(x, y)
  local e = setmetatable({}, Enemy)
  e.x, e.y = x, y
  e.hp = 3
  return e
end

function Enemy:step(dt)
  self.x = self.x + Enemy.TUNING.speed * dt
  if self.x > usagi.GAME_W then
    self.x = 0
  end
end

function Enemy:describe()
  return "hp=" .. self.hp .. " @" .. Enemy.VERSION
end

return Enemy
