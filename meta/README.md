# Usagi Lua API Meta Stubs

The `.lua` files in this directory are **type-declaration stubs** for
[lua-language-server][lls]. Together they describe every global, table,
constant, and callback that the Usagi runtime exposes to game scripts so the
LSP can give editors completion, hover docs, and type-checking — **none of the
files are ever executed**, the `---@meta` pragma at the top of each marks it as
declarations-only.

The API is split one file per domain:

| File          | Version | Declares                                             |
| ------------- | ------- | ---------------------------------------------------- |
| `usagi.lua`   | v1.7    | `usagi` info table, save/load, JSON, menu, fullscreen, the `Usagi.Config` fields, and the `_config` / `_init` / `_update` / `_draw` callbacks |
| `gfx.lua`     | v1.0    | `gfx` drawing (shapes, text, sprites, images, pixels) |
| `input.lua`   | v1.0    | `input` actions, keyboard, mouse, gamepad source      |
| `sfx.lua`     | v1.0    | `sfx` sound-effect playback                           |
| `music.lua`   | v1.0    | `music` track playback and modulation                 |
| `effect.lua`  | v1.0    | `effect` juice (hitstop, shake, flash, slow-mo)        |
| `audio.lua`   | v1.0    | `audio` bus levels and duck ramps (P2.2)               |
| `camera.lua`  | v1.0    | `camera` world-to-screen view state (P2.1 flagship)    |
| `timer.lua`   | v1.0    | `timer` scheduled callbacks on the engine frame loop   |
| `tween.lua`   | v1.0    | `tween` value animation on the engine frame loop       |
| `anim.lua`    | v1.0    | `anim` sprite-clip machines on the engine frame loop   |
| `spatial.lua` | v1.0    | `spatial` uniform-grid broad phase (pull-based)        |
| `rng.lua`     | v1.0    | `rng` seeded PRNG streams with save/restore (pull)     |
| `tile.lua`    | v1.0    | `tile` boolean-solidity grids + DDA raycast (pull)     |
| `nav.lua`     | v1.0    | `nav` A* pathfinding over a cost grid (pull)           |
| `physics.lua` | v1.0    | `physics` arcade bodies auto-ticked on the seam        |
| `draw.lua`    | v1.0    | `draw` per-frame queue: layers, z, y-sort              |
| `evolved.lua` | v1.13.0 | the engine-shipped ECS global (vendored evolved.lua, docs/0107) |
| `preload.lua` | v1.0    | `preload` frame-spread data loading                    |
| `i18n.lua`    | v1.0    | `i18n` locale tables with fallback + interpolation     |
| `util.lua`    | v1.0    | `util` math/geometry helpers and `util.ease` easings   |

The repo's `.luarc.json` points the LSP at this folder via
`workspace.library: ["./meta"]`, so **every** `.lua` file here is loaded and any
`.lua` file in the workspace gets the whole Usagi API in scope automatically.

## When to edit these files

Any time you change the Lua-facing API in `src/main.rs`, mirror the change into
the file that owns that domain. Common cases:

| Rust change                                        | Meta change                                                       |
| -------------------------------------------------- | ----------------------------------------------------------------- |
| New global table (e.g. `lua.globals().set("x",…)`) | Add a `---@class`, annotate, then declare `x = {}` in the matching file (new file if it's a new domain) |
| New field on an existing table                     | Add a `---@field name type  description` line                     |
| New function on a table                            | Add doc block + `function tbl.name(args) end`                     |
| Changed function signature                         | Update the `---@param` / `---@return` lines                       |
| New constant                                       | Add as `---@field NAME type` on the owning class                  |

If you forget to update a stub, everything still _runs_ — the LSP just warns on
the new symbol ("undefined global", "unknown field") or shows stale types on
hover.

## EmmyLua cheatsheet

Only the annotations actually used across the stubs. Full reference:
[LuaLS annotations docs][ann].

```lua
---@meta                       -- required; marks a file as declarations-only

---@class Name                 -- declare a type (for tables/userdata)
---@field key type  description
---@field other type

---@param name type  description
---@return type  description
function tbl.fn(name) end      -- body is empty; only the signature matters
```

Types: `nil`, `boolean`, `number`, `integer`, `string`, `table`, `function`, a
class name (`Usagi.Gfx`), or a union (`integer|string`). Lua 5.5 distinguishes
`integer` from `number` — use `integer` for constants and key codes, `number`
for coordinates/times.

## Example: adding a new gfx function

Say you add `gfx.circle(x, y, r, color)` in `src/core/api/mod.rs`. The meta entry:

```lua
---Draws a filled circle centered at (x, y) with radius r.
---@param x     number
---@param y     number
---@param r     number
---@param color integer  a gfx.COLOR_* constant
function gfx.circle(x, y, r, color) end
```

Drop it inside `gfx.lua`.

[lls]: https://luals.github.io/
[ann]: https://luals.github.io/wiki/annotations/