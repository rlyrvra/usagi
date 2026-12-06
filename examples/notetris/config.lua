-- Tuning knobs for the playfield, layout, and timings.
-- Brick-game three-column layout: stats | board | hold+next.

local M = {
  CELL = 6,
  COLS = 10,
  ROWS = 20,
  BOARD_X = 42,     -- (144 - 60) / 2
  BOARD_Y = 37,     -- 12px title + 23px gap above board
  UI_X_LEFT = 4,    -- left column stats
  UI_X_RIGHT = 104, -- right column previews
  -- Horizontal auto-repeat: delay before auto-repeat starts, then interval.
  DAS = 0.16,
  ARR = 0.04,
  SOFT_DROP_INTERVAL = 0.04,
  CLEAR_FLASH_DURATION = 0.14,
}
M.BOARD_W = M.COLS * M.CELL  -- 60
M.BOARD_H = M.ROWS * M.CELL  -- 120

return M