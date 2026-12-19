-- live.lua (v1)
-- The third demo module: runtime-populated module fields, the pattern an
-- ECS game's state snapshot uses (`M.refresh()` filling `M.damage` after
-- the chunk ran). These fields are NOT top-level declarations, so a live
-- reload wipes them from the module table -- and with module identity kept,
-- the re-run chunk's functions used to write an orphaned fresh table while
-- every pre-save reference kept reading the old one. The reload wrapper now
-- rewires those closures onto the old identity, so one `refresh()` call
-- re-derives everything in place.
--
-- Things to try:
--   6. Change DAMAGE to 9 and save -> the `live:` line shows damage=9 next
--      frame (not nil), and ticks restarts at 1 (the runtime counter was
--      really removed, then re-derived by refresh).

local M = {}

-- Top-level declaration: re-merged onto the live table every save.
M.DAMAGE = 5

-- Runtime fields: written by the module itself after the chunk ran.
function M.refresh()
    M.damage = M.DAMAGE
    M.ticks = (M.ticks or 0) + 1
end

return M
