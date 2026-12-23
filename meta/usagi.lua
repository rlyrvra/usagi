---@meta
-- meta/usagi.lua (v1.7)
-- usagi (info) API stubs for lua-language-server.
-- Declarations only; this file is never executed by the runtime.

---Engine-level info. The per-domain APIs (`gfx`, `input`) are top-level
---globals, not fields on this table.
---@class Usagi
---@field GAME_W      number   game render width in pixels
---@field GAME_H      number   game render height in pixels
---@field SPRITE_SIZE integer  side length, in pixels, of one cell in `sprites.png` (drives `gfx.spr` indexing)
---@field PLATFORM    string   build target: "web" | "macos" | "linux" | "windows" | "unknown"
---@field IS_DEV      boolean  true under `usagi dev`; false for `usagi run` and compiled binaries
---@field IS_RELEASE  boolean  inverse of IS_DEV; true for `usagi run` and compiled binaries
---@field elapsed     number   wall-clock seconds since session start; updated once per frame before _update
usagi = {}

---Measures `text` in the bundled font and returns its rendered size
---in pixels. Returns two values: `width, height`. Available from any
---callback (`_init`, `_update`, `_draw`) — useful for pre-computing
---layout once in `_init` and reusing the result every frame.
---@param text string  string to measure
---@return integer width   pixel width
---@return integer height  pixel height (equals the font's line height)
function usagi.measure_text(text) end

---Registers a console command (dev builds): `/name args` in the console
---resolves `State[state_key]` AT INVOCATION TIME and calls it with the
---argument string. Keys are stored, not closures, so a live reload re-binds
---for free. Same name replaces in place.
---@param name string       command name (non-empty, space-free, starts with a letter)
---@param state_key string  the `State` key holding the function to call
function usagi.console_cmd(name, state_key) end

---Pretty-prints any Lua value to a string. Tables are recursed with
---sorted keys; arrays render in order; cycles render as `<cycle>`;
---non-serializable values (functions, userdata, threads) render as
---placeholders. Pair with `print(usagi.dump(state))` for terminal
---debugging or feed the result into `gfx.text` to draw it on screen.
---@param v any  the value to inspect
---@return string pretty  human-readable Lua-ish source for `v`
function usagi.dump(v) end

---Persist a Lua table as JSON. Saves are per-game, namespaced by game_id from usagi.conf / frontmatter (or the deprecated _config()).
---One file per game; nest your own structure inside (settings, run state, unlocks).
---`slot` (optional) writes a named slot instead of the base save: slot
---names match [a-z0-9_-]{1,32} (lowercase, digits, '_', '-'); a bad slot
---errors naming the rule. Slotless calls keep today's behavior.
---@param t table   table to serialize. functions, userdata, NaN, and cycles error
---@param slot string?  optional slot name ([a-z0-9_-]{1,32})
function usagi.save(t, slot) end

---Read the persisted save table back. Returns `nil` on first run
---(no save file). Idiomatic call: `state = usagi.load() or { ... defaults ... }`.
---`slot` (optional) reads that slot instead of the base save.
---@param slot string?  optional slot name ([a-z0-9_-]{1,32})
---@return table?
function usagi.load(slot) end

---Lists the saved slot names (dense array, sorted). The slotless base
---save is not a slot and never appears here.
---@return string[] slots
function usagi.save_slots() end

---Deletes the base save (`slot` nil) or one named slot. Nil-safe: a
---missing file is a no-op, not an error.
---@param slot string?  optional slot name
function usagi.save_delete(slot) end

---Reads a JSON file from the project's `data/` dir and returns it
---as a Lua table. `path` is forward-slash-separated and relative to
---`data/` (e.g. `"levels/01.json"`). Bundled by `usagi export`, so
---the same call works in dev and shipped builds. Live-reload-aware:
---editing any file under `data/` triggers a script reload, so
---top-level `local levels = usagi.read_json("levels.json")` picks
---up new bytes without F5.
---@param path string  forward-slash path under `data/`, e.g. `"levels/01.json"`
---@return table
function usagi.read_json(path) end

---Reads a text file from the project's `data/` dir as a UTF-8
---string. Same path rules as `usagi.read_json` (forward slashes,
---under `data/`, bundled by `usagi export`). Use this for plain
---text (dialog scripts, CSV grids, hand-rolled formats) and split /
---parse in Lua.
---@param path string  forward-slash path under `data/`, e.g. `"dialog/intro.txt"`
---@return string
function usagi.read_text(path) end

---Dev-only write of a UTF-8 string into the project's `data/` dir
---(docs/0108 E2.2). Same path rules as `usagi.read_text`: forward
---slashes, under `data/`, no `..` escapes; missing parent dirs are
---created. Returns `true` on success, raises on refusal — bundled /
---web builds have no project dir to write into, so shipped builds
---always error here (the API is for dev tools like the level editor,
---not for save games; use `usagi.save` for player data).
---@param path string   forward-slash path under `data/`, e.g. `"notes/ideas.txt"`
---@param text string   UTF-8 bytes written as-is
---@return boolean ok
function usagi.write_text(path, text) end

---Serializes a Lua table to a pretty-printed JSON string. Shares its
---shape validator with `usagi.save`, so the same rules apply: keys
---must be all strings or a dense `1..n` integer array; functions,
---userdata, NaN, and cycles raise an error. Useful for devtools
---overlays, structured logs, and any place you want JSON without
---going through the save file. Pair with `usagi.read_json` for a
---read/encode story; `usagi.dump` is the cycle-tolerant
---pretty-printer for ad-hoc debugging.
---@param t table   table to serialize
---@return string json  pretty-printed JSON
function usagi.to_json(t) end

---Dev-only write of a Lua table as a JSON file into the project's
---`data/` dir (docs/0108 E2.2). Serialization shares the shape
---validator with `usagi.to_json` / `usagi.save` (all-string keys or
---dense `1..n` arrays; no functions, userdata, NaN, or cycles), so
---`usagi.read_json(path)` reads back exactly what this wrote — the
---level editor's SAVE is this call, and the game loads the same file
---unchanged. Same path rules as `usagi.write_text`; returns `true` on
---success, raises on refusal (bundled/web) or a shape error.
---@param path string  forward-slash path under `data/`, e.g. `"levels/01.json"`
---@param t table      table to serialize
---@return boolean ok
function usagi.write_json(path, t) end

---Register a custom row on the pause menu's Top view, between
---Continue and Settings. Up to 3 items can be registered; calls past
---the cap raise a Lua error. Items auto-clear before each `_init`
---re-run so registrations in `_init` start fresh every reset.
---
---The callback fires when the player picks the row. The menu closes
---after the callback returns; return Lua `true` to keep it open
---(useful for toggles like "Mute").
---@param label string    label drawn on the row
---@param callback fun(): boolean?  called on selection; return true to keep the menu open
function usagi.menu_item(label, callback) end

---Wipes every Lua-registered menu item. Rarely needed in practice:
---items auto-clear on `_init` re-run. Call manually if you want to
---swap the registered items mid-game.
function usagi.clear_menu_items() end

---Flips fullscreen state and persists to `settings.json`. Same effect
---as the pause-menu Fullscreen row and the Alt+Enter shortcut, so all
---three paths stay in sync. The actual window flip happens at the
---next frame start; this call's return value reflects the new state
---immediately so `if usagi.toggle_fullscreen() then ... end` reads
---naturally.
---@return boolean fullscreen  true if fullscreen is now on
function usagi.toggle_fullscreen() end

---Returns whether the window is currently fullscreen. Useful for
---rendering a "Fullscreen: On/Off" row in a custom settings menu.
---@return boolean
function usagi.is_fullscreen() end

---Terminate the main loop the same way the pause-menu Quit row and
---Shift+Esc do. Intended for custom in-game menus. On web the
---internal flag still flips but the emscripten main loop owns
---lifetime, so the canvas freezes on the last frame rather than
---tearing down the page; gate with `usagi.PLATFORM == "web"` if your
---menu shouldn't offer a quit option there.
function usagi.quit() end

---Config table returned by `_config()`. All fields optional except
---`game_id`, which is only required if you call `usagi.save` /
---`usagi.load`. Missing fields fall back to engine defaults.
---@class Usagi.Config
---@field name? string  display name. Window title, macOS .app bundle directory, and (slugged) archive/binary names on `usagi export` (default: project directory name)
---@field pixel_perfect? boolean false (default) = any scale that fits the window while preserving aspect ratio; true = integer scale only with letterbox bars
---@field game_id? string  reverse-DNS identifier (e.g. "com.you.mygame"), required for save/load
---@field icon? integer  1-based tile index into sprites.png to use as the window icon (same indexing as gfx.spr); omit for the default Usagi bunny
---@field game_width? number  game render width in pixels (default 320). Tested range 160..640
---@field game_height? number  game render height in pixels (default 180). Tested range 90..360
---@field sprite_size? integer  side length, in pixels, of one cell in sprites.png (default 16). Drives gfx.spr indexing, the tilepicker tool's grid, and the window-icon slicer. sprites.png must be a multiple of this value on both axes.
---@field pause_menu? boolean  true (default) = engine handles Esc/P/Enter/Start to open the built-in pause overlay; false = those keys flow through to user code so games can roll their own menu. With it off you also give up keyboard remap UI, the Input Tester, and gamepad-driven menu nav. `usagi.menu_item` registrations no longer render. Suitable for keyboard-driven prototypes.
---@field pause_on_focus_lost? boolean  true (default) = auto-pause update and music while the window/tab is unfocused; auto-resume on focus regain unless the pause menu is open
---@field initial_fullscreen? boolean  false (default) = launch windowed. First-run default only; a returning player's saved setting wins, and CLI `--fullscreen` overrides both
---@field gif_length? number  seconds of gameplay held in the dev-mode rolling GIF buffer (default 5). `0` disables recording. Native + dev only; recording also self-disables above 1280x720
---@field fixed_update? number  seconds per `_update` step (v4.5). `nil` (default) = the variable-dt loop, unchanged. Decimal seconds (`0.0166`) or a fraction (`1/60`); must be > 0. When set, `_update` runs N times per rendered frame with this exact dt, the engine subsystems step with it, and `_draw` receives `(dt, alpha)` with alpha = the leftover-accumulator fraction (0..1) for interpolation. Opt-in quality-of-life knob: games with their own fixed timestep keep it by leaving this unset

---Optional. Returns engine config read once before the window opens.
---Omit if the defaults are fine.
---@return Usagi.Config?
---@deprecated Move settings to `usagi.conf` or main.lua frontmatter. `_config()` runs after the script's top level, so it cannot seed `usagi.GAME_W` / `GAME_H` in time for top-level reads.
function _config() end

---Called once when the game starts. Use for loading assets and initializing state.
function _init() end

---Called every frame to update game state. Runs before _draw. With
---`fixed_update` set in config, called N times per rendered frame and dt
---is exactly the configured step.
---@param dt number  delta-time: seconds since last frame
function _update(dt) end

---Called every frame to render. Runs after _update.
---@param dt number  delta-time: seconds since last frame
---@param alpha? number  only when `fixed_update` is set: the leftover-accumulator fraction (0..1) for `prev + (curr - prev) * alpha` interpolation. Unset = today's one-argument call
function _draw(dt, alpha) end