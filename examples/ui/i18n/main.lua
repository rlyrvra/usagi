-- name = i18n demo

-- The `i18n` subsystem: locale string tables with a fallback chain and
-- {{var}} interpolation. Files live in data/strings/<code>.json (JSON);
-- the fallback chain is load order, so es falls back to en for missing
-- keys.
--   1 / BTN1 -> switch to en
--   2 / BTN2 -> switch to es (scene.thanks only exists in en: watch the
--               fallback fetch the English line)
--   3 / BTN3 -> cycle the interpolated vars (score/lives/combo lines)
--   4 / BTN4 -> show the missing-key rendering: [scene.does_not_exist]
--
-- Reload mid-run: the load call sits at chunk top level, so a save
-- re-reads the JSON and edited strings apply immediately (edit en.json
-- and save to see it).

-- Top-level load: re-runs on every save, so strings refresh live.
i18n.load({
  en = "strings/en.json",
  es = "strings/es.json",
})
i18n.locale("en")

function _init()
  State = State or {}
  State.log = State.log or {}
  State.points = 120
  State.lives = 3
  State.combo = 4
end

local function log(text)
  table.insert(State.log, 1, text)
  if #State.log > 4 then table.remove(State.log) end
  print(text)
end

function _update(dt)
  if input.key_pressed(input.KEY_1) or input.pressed(input.BTN1) then
    log("locale: " .. i18n.locale("en"))
  end
  if input.key_pressed(input.KEY_2) or input.pressed(input.BTN2) then
    log("locale: " .. i18n.locale("es"))
  end
  if input.key_pressed(input.KEY_3) or input.pressed(input.BTN3) then
    State.points = State.points + 55
    State.combo = State.combo + 1
    State.lives = math.max(0, State.lives - 1)
  end
  if input.key_pressed(input.KEY_4) or input.pressed(input.BTN4) then
    log("missing key renders as: " .. i18n.t("scene.does_not_exist"))
  end
end

function _draw()
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("i18n subsystem  (loaded: " .. table.concat(i18n.locales(), ", ") .. ")",
    4, 4, gfx.COLOR_WHITE)
  gfx.text("active locale: " .. tostring(i18n.locale()), 4, 14, gfx.COLOR_LIGHT_GRAY)
  gfx.text("1: en  2: es  3: bump vars  4: missing key", 4, 24,
    gfx.COLOR_DARK_GRAY)

  -- Dot paths + interpolation.
  gfx.text(i18n.t("scene.title"), 10, 44, gfx.COLOR_YELLOW)
  gfx.text(i18n.t("menu.start"), 10, 60, gfx.COLOR_WHITE)
  gfx.text(i18n.t("menu.options"), 10, 72, gfx.COLOR_WHITE)
  gfx.text(i18n.t("menu.quit"), 10, 84, gfx.COLOR_WHITE)
  gfx.text(i18n.t("hud.score", { points = State.points }), 10, 104,
    gfx.COLOR_GREEN)
  gfx.text(i18n.t("hud.lives", { lives = State.lives }), 10, 116, gfx.COLOR_PINK)
  gfx.text(i18n.t("hud.combo", { n = State.combo }), 10, 128, gfx.COLOR_ORANGE)

  -- es has no scene.thanks: the chain falls back to en.
  gfx.text(i18n.t("scene.thanks", { name = "player" }), 10, 148,
    gfx.COLOR_LIGHT_GRAY)

  for i, line in ipairs(State.log) do
    gfx.text(line, 4, 174 - 10 * i, i == 1 and gfx.COLOR_GREEN or gfx.COLOR_WHITE)
  end
end
