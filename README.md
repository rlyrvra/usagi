<img alt="Usagi Logo: pixel art bunny, Usagi Engine - Rapid 2D Prototyping" src="https://usagiengine.com/website/card-logo.png" />

# Usagi - Simple 2D Game Engine for Rapid Prototyping (zeafy-fork)

Usagi is a 2D game engine for making pixel art games in **Lua** 5.5 (and LuaJIT). It features live reload, single-command cross-platform export (Linux, macOS, Windows, Android, and web), and a pause menu with input remapping built in.

[▶ Watch the 55 second engine trailer.](https://assets.brettchalupa.com/usagi.mp4)

Usagi is free software originally created by [Brett Chalupa](https://brettchalupa.com) and dedicated to the public domain. This fork is maintained by **zeafy**.

**Links:** [usagiengine.com](https://usagiengine.com) •
[Book](https://book.usagiengine.com) •
[Discord](https://usagiengine.com/discord) •
[Quickstart Video](https://www.youtube.com/watch?v=0i1wIm6c6Rw)

Latest release: **v3.3.10**. [View the changelog.](CHANGELOG.md)

## Contents

- [Fork vs Official](#fork-vs-official)
- [Features](#features)
- [Installation](#installation)
- [Quick Start](#quick-start)
- [Updating Usagi](#updating-usagi)
- [Feedback and Issues](#feedback-and-issues)
- [Goals and Non-goals](#goals-and-non-goals)
- [Project Layout](#project-layout)
  - [Multiple Lua Files](#multiple-lua-files)
- [The Lua API](#the-lua-api)
  - [Philosophy and Style](#philosophy-and-style)
  - [Compound Assignment Operators (Lua 5.5)](#compound-assignment-operators-lua-55)
  - [Cheatsheet](#cheatsheet)
  - [Callbacks](#callbacks)
  - [Configuration](#configuration)
    - [Window Sizing and Scaling](#window-sizing-and-scaling)
  - [`gfx`](#gfx)
    - [Custom Palettes (`palette.png`)](#custom-palettes-palettepng)
    - [Custom Fonts (`font.png`)](#custom-fonts-fontpng)
    - [Scaling Sprites](#scaling-sprites)
    - [Fill-Buffer Batching](#fill-buffer-batching)
    - [GPU Compute](#gpu-compute)
    - [GPU Batch Draws](#gpu-batch-draws)
    - [GPU Image Binding](#gpu-image-binding)
    - [GPU Particles](#gpu-particles)
  - [`input`](#input)
    - [Control Glyphs (Source-Aware)](#control-glyphs-source-aware)
    - [Mouse](#mouse)
    - [Touch](#touch)
    - [Direct Keyboard (If You Really Need It)](#direct-keyboard-if-you-really-need-it)
  - [`sfx`](#sfx)
  - [`music`](#music)
  - [`util`](#util)
  - [`usagi`](#usagi)
  - [Loading Game Data: JSON and Text](#loading-game-data-json-and-text)
  - [Encoding a Lua Table as JSON](#encoding-a-lua-table-as-json)
  - [Writing Game Data (dev-only)](#writing-game-data-dev-only)
  - [Effects: Hitstop, Screen Shake, Flash, Slow-mo](#effects-hitstop-screen-shake-flash-slow-mo)
  - [Shaders (Advanced)](#shaders-advanced)
  - [Indexing](#indexing)
  - [Randomness](#randomness)
  - [Coming from Pico-8?](#coming-from-pico-8)
- [Shortcuts](#shortcuts)
- [Writing Reload-Friendly Scripts](#writing-reload-friendly-scripts)
- [Reset](#reset)
- [Examples](#examples)
- [Tools](#tools)
  - [Jukebox](#jukebox)
  - [TilePicker](#tilepicker)
  - [SaveInspector](#saveinspector)
  - [ColorPalette](#colorpalette)
  - [Bring Your Own Tools](#bring-your-own-tools)
- [Export](#export)
  - [macOS Notes](#macos-notes)
  - [Android](#android)
  - [Cross-Platform Templates](#cross-platform-templates)
  - [Building for Unsupported Platforms](#building-for-unsupported-platforms)
  - [Web Shell](#web-shell)
  - [Notes](#notes)
- [Porting to Love2D](#porting-to-love2d)
- [Debugging](#debugging)
  - [Verbose Mode (`USAGI_VERBOSE=1`)](#verbose-mode-usagi_verbose1)
- [Developing](#developing)
- [Reference and Inspiration](#reference-and-inspiration)
- [Engine Assets](#engine-assets)
- [Credits](#credits)
- [(Un)license](#unlicense)

## Fork vs Official

This fork ([rlyrvra/usagi](https://github.com/rlyrvra/usagi)) tracks the official Usagi Engine ([brettchalupa/usagi](https://github.com/brettchalupa/usagi)) and diverges where the platforms and features below demand it:

- **Features vs official:** multiple sprite sheets (stateless named images), batching for primitives and sprite sheets, Android export, and active support for "graduating" to other engines like Love2D through shims — with the shims actively maintained here.
- **Core philosophy vs official:** human and AI contributors are welcome, so long as features they contribute are rigorously tested against the platforms this fork supports: Windows, macOS, Linux, and Android.
- **Usagi Engine's scope:** Usagi Engine is a viable game engine to ship products with, not merely a prototyping tool. It is still smaller than most engines and a rapid prototyping tool, but it should not constrain the user on what its ideas of "constraints" are; instead it provides opt-in constraints they can live with, and makes that as easy as possible.

This section describes where the fork stands relative to the official engine; it is a comparison, not a changelog. For what changed in each release, read [CHANGELOG.md](CHANGELOG.md).

## Features

- **Live reload.** `usagi dev` watches your code and assets; saves apply without
  losing game state. Tweak a sprite in your editor and see it update instantly.
- **One-command export.** `usagi export` packages your game for Linux, macOS,
  Windows, Android and the web.
- **Pause menu, free.** Built-in pause menu with sfx and music volume,
  fullscreen toggle, and per-game keyboard + gamepad remapping.
- **Easy save data.** One function to save and load your game state as a Lua
  table.
- **Small, easy to choose API.** The API is opt-in as your games require it:
  you are not paying for a subsystem you never touch.
- **Scoped-focused, not constraint-focused.** 320x180 default resolution, 16x16
  default sprite grid, a single `sprites.png` for textures — and named images,
  custom palettes, and custom fonts when a game needs them.
- **GPU compute on desktop.** Compile a compute shader, run the heavy sim on
  the GPU, draw a million particles in one call (`gfx.compute_dispatch` +
  `gfx.gpu_points_draw`, desktop Windows/Linux; every other target gets the
  same API surface with a documented CPU fallback — see "GPU Compute").
- **GPU batch draws on desktop.** The engine-syntax twins of the CPU
  geometric/sprite batches (`gfx.gpu_pxs_draw` & friends, palette slots +
  alpha + rounding synced): a particle system offloads to the GPU by packing
  its batch entries into an SSBO (or `gfx.buffer`) — one draw call per primitive kind per
  frame, with compute-side image binding (`gfx.image_bind`) for GPU-written
  textures — see "GPU Batch Draws" and "GPU Image Binding".

Bring your own sound effects, sprite editor, and music tools.

## Installation

Download the Usagi executable for your operating system from the
[fork's releases](https://github.com/rlyrvra/usagi/releases).

Or you can install it via the **Homebrew (package manager)** using the community
tap:

```
brew tap brettchalupa/usagi https://codeberg.org/brettchalupa/usagi
brew install usagi
```

## Quick Start

Bootstrap a project and start it in dev mode:

```sh
usagi init my_game
cd my_game
usagi dev
```

`init` writes `main.lua` (with `_init` / `_update` / `_draw` stubs),
`.luarc.json` for Lua LSP support, `.gitignore`, `meta/usagi.lua` (API type
stubs), and `USAGI.md` (a copy of these docs).

Edit `main.lua`, save, and the running game picks up the change without
restarting or losing state. Drawing "Hello, Usagi!" looks like:

```lua
function _draw(_dt)
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text("Hello, Usagi!", 10, 10, gfx.COLOR_WHITE)
end
```

## Updating Usagi

Replace the `usagi` binary with a newer release, or run `usagi update` to fetch
the latest. Then run `usagi refresh` inside a project to refresh the LSP type
stubs and embedded docs (`meta/usagi.lua`, `.luarc.json`, `USAGI.md`). It won't
touch `main.lua`.

## Feedback and Issues

Open an [issue](https://github.com/rlyrvra/usagi/issues) for feedback,
requests, and bugs. Search first to avoid duplicates.

## Goals and Non-goals

Usagi is for rapid 2D pixel-art prototyping in Lua. It's a great fit if you want to quickly try out an idea, if you're new to game programming, if you've hit Pico-8's token limit, or if you want something simpler than Love2D.

It is **not** a fantasy console or a Love2D replacement. It's a rapid prototyping tool that's small enough to ship games as fast and as simple as possible but capable of scaling enough for your needs. It isn't built and does not have the capability of shipping large polished games.

**Why Lua:** small, widely used in game tooling, and powerful enough to stay out of your way.

## Project Layout

An Usagi game is either a single `.lua` file or a directory with a `main.lua` in
it. Additional `.lua` files anywhere under the project root can be loaded with
stock Lua's `require`. Optional assets live alongside the source code. Here's
what a folder structure could look like for a multi-file project:

```
my_game/
  main.lua           -- required: your game's entry point
  usagi.conf         -- optional: game config (see Configuration)
  sprites.png        -- optional: 16×16 sprite sheet (PNG with alpha)
  sprites/           -- optional: named images, file stems become names
    player.png
    bg.png
  palette.png        -- optional: custom palette (see Custom Palettes)
  font.png           -- optional: custom font (bake with `usagi font bake`)
  enemies.lua        -- optional: require "enemies"
  data/
    level.json       -- optional: JSON data, loadable with `usagi.read_json("level.json")`
    dialog.txt       -- optional: text data, loadable with `usagi.read_text("dialog.txt")`
  scenes/
    main_menu.lua    -- optional: require "scenes.main_menu" - source code can be in folders
  sfx/               -- optional: .wav files, file stems become sfx names
    jump.wav
    coin.wav
  music/             -- optional: .ogg/.mp3/.wav/.flac, file stems become track names
    overworld.ogg
    boss.ogg
  shaders/           -- optional: post-process GLSL shaders (advanced; see Shaders)
    crt.fs           -- desktop GLSL 330
    crt_es.fs        -- web + Raspberry Pi GLSL ES 100
```

Run with:

- `usagi init path/to/new_game` bootstraps a project (main.lua stub,
  `.luarc.json`, `.gitignore`, LSP stubs, `USAGI.md` docs).
- `usagi dev path/to/my_game` for live-reload development (script, sprites, and
  sfx reload on save; [Reset](#reset) re-runs `_init`).
- `usagi run path/to/my_game` to run without live-reload.
- `usagi tools [path]` opens the Usagi tools window (jukebox, tile picker). See
  the **Tools** section below.
- `usagi export path/to/my_game` packages a game for distribution: zips for
  Linux, macOS, Windows, and the web, plus a portable `.usagi` bundle. See the
  **Export** section below.
- `usagi export --target android --output my-game.apk` builds the Android app;
  see [ANDROID.md](ANDROID.md).

You can also run Usagi commands without a path to have them run in the current
directory, like `usagi dev` or `usagi export`.

Running the binary with no arguments at all (double-clicking it, or launching a
`.desktop` file) opens a small launcher window. Drop a `main.lua` or a project
folder onto it and Usagi starts `usagi dev` on that path.

### Multiple Lua Files

`require "name"` resolves to `name.lua` in the project root, falling back to
`name/init.lua` if that misses. Dotted names (`require "world.tiles"`) become
slash-separated paths. The same lookup works inside a fused / exported build, so
multi-file projects ship as a single binary or `.usagi` with no extra config.

Split code into files with `require`. A module returns its API and is cached, so
`require` it wherever you need it:

```lua
-- player.lua
local Player = {}
function Player.new() return { x = 0, y = 0 } end
return Player

-- main.lua
local Player = require "player"
```

Use `require` only, never `loadfile` / `dofile` / `io` to load `.lua` files:
those read from the OS filesystem, which works in `usagi dev` but breaks in web
and exported builds. `require` goes through Usagi's virtual filesystem, so it
works everywhere.

## The Lua API

### Philosophy and Style

**Philosophy:** keep it simple, name things clearly, and prefer fixed function
signatures.

**Style**: for Lua, 2 spaces indent with `snake_case` for locals, function
names, and table fields. `SCREAMING_SNAKE_CASE` for file-scope constants
(`local TICK = 0.12`, `gfx.COLOR_*`). Cross-frame globals are **`Capitalized`**.
The canonical game-state container is `State`, set inside `_init`. Module
imports kept as globals are `Player = require("player")`. The shipped
`.luarc.json` enables `lowercase-global`, so any unguarded lowercase assignment
at file scope is flagged as an accidental missing `local`. Engine API (`gfx`,
`input`, `sfx`, `music`, `usagi`) stays lowercase and is exempt from the lint
via `meta/usagi.lua`.

Both Lua backends — **Lua 5.5** (the default) and **LuaJIT** (opt-in) — expose
the exact same API surface. Where a backend differs (see
[Fill-Buffer Batching](#fill-buffer-batching)), the engine resolves it in-engine
so game code stays portable.

[View the Lua 5.5 docs for full language reference.](https://www.lua.org/manual/5.5/)

### Compound Assignment Operators (Lua 5.5)

Usagi runs each `.lua` source through a tiny preprocessor before handing it to
the Lua VM, adding compound assignment sugar:

| operator | rewrite     |
| -------- | ----------- |
| `+=`     | `x = x + y` |
| `-=`     | `x = x - y` |
| `*=`     | `x = x * y` |
| `/=`     | `x = x / y` |
| `%=`     | `x = x % y` |

```lua
State.score += 1
State.timer += dt
```

Limitations: the rewrite is line-anchored, so `if cond then x += 1 end` is left
as-is (use longhand). The LHS is duplicated verbatim, so `t[f()] += 1` calls
`f()` twice.

The included `.luarc.json` from `usagi init` declares these as nonstandard
symbols so the lua-language-server does not underline them as syntax errors.

### Cheatsheet

```lua
-- Engine info / config

usagi.GAME_W
usagi.GAME_H
usagi.SPRITE_SIZE
usagi.PLATFORM -- "web" | "macos" | "linux" | "windows" | "android" | "unknown"
usagi.IS_DEV
usagi.IS_RELEASE
usagi.elapsed
usagi.measure_text(text)
usagi.save(t)
usagi.load()
usagi.read_json(path) -- read data/<path> as a Lua table
usagi.read_text(path) -- read data/<path> as a string
usagi.to_json(t) -- serialize a Lua table to a JSON string (same shape rules as usagi.save)
usagi.save(t, slot?) -- optional slot ([a-z0-9_-]{1,32}); slotless = base save
usagi.load(slot?)
usagi.save_slots() -- sorted slot names; the base save is not a slot
usagi.save_delete(slot?) -- nil-safe; nil deletes the base save
usagi.menu_item(label, callback) -- up to 3; same label replaces in place;
                                  -- callback `return true` keeps menu open
usagi.clear_menu_items()
usagi.toggle_fullscreen() -- flips fullscreen, returns the new state as bool
usagi.is_fullscreen()
usagi.quit() -- terminate the main loop (no-op visually on web)

-- Lifecycle callbacks

_init()
_update(dt)
_draw(dt)

-- Config: usagi.conf at project root, or `-- key = value` frontmatter
-- comments atop main.lua. Keys: name, game_id, icon, game_width,
-- game_height, sprite_size, pixel_perfect, pause_menu, initial_fullscreen.

-- Graphics

--- 1 draw per call

gfx.clear(color)
gfx.text(text, x, y, color, alpha?);
gfx.text_ex(text, x, y, scale, rotation, color, alpha, spacing?)
gfx.rect(x, y, w, h, color, alpha?)
gfx.rect_fill(x, y, w, h, color, alpha?)
gfx.rect_ex(x, y, w, h, thickness, color, alpha?)
gfx.circ(x, y, r, color, alpha?)
gfx.circ_fill(x, y, r, color, alpha?)
gfx.circ_ex(x, y, r, thickness, color, alpha?)
gfx.line(x1, y1, x2, y2, color, alpha?)
gfx.line_ex(x1, y1, x2, y2, thickness, color, alpha?)
gfx.tri(x1, y1, x2, y2, x3, y3, color, alpha?)
gfx.tri_fill(x1, y1, x2, y2, x3, y3, color, alpha?)
gfx.px(x, y, color, alpha?)
gfx.clip_begin(x, y, w, h) -- scissor in the game RT (game pixels), stack depth 1
gfx.clip_end() -- no-op without an active clip; frame end auto-closes
gfx.get_px(x, y) -- read screen pixel: r, g, b, palette_index; expensive on web
gfx.spr(index, x, y, alpha?)
gfx.spr_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha)
gfx.get_spr_px(index, x, y) -- read sprite-sheet pixel: r, g, b, palette_index
gfx.sspr(sx, sy, sw, sh, dx, dy, alpha?)
gfx.sspr_ex(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)
gfx.img(name, x, y, alpha)
gfx.img_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha)
gfx.img_sspr(name, sx, sy, sw, sh, dx, dy, alpha)
gfx.img_sspr_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)
gfx.img_size(name)
gfx.has_img(name)
gfx.spr_swapped(index, x, y, swaps, alpha?)
gfx.spr_swapped_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha, swaps)
gfx.sspr_swapped(sx, sy, sw, sh, dx, dy, swaps, alpha?)
gfx.sspr_swapped_ex(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha, swaps)
gfx.img_swapped(name, x, y, swaps, alpha?)
gfx.img_swapped_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha, swaps)
gfx.img_sspr_swapped(name, sx, sy, sw, sh, dx, dy, swaps, alpha?)
gfx.img_sspr_swapped_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha, swaps)
gfx.palette_define(name, colors) -- register a theme: dense 1..n 0xRRGGBB / "#rrggbb" colors
gfx.palette_use(name) -- swap the WHOLE palette 1:1 by slot (art re-bakes; _update-only)
gfx.palette_reset() -- back to the boot palette (pico8 / palette.png)
gfx.palette_active() -- active theme name, or nil
gfx.palette_names() -- every registered theme, sorted
gfx.palette_colors(name?) -- read a palette back as #rrggbb strings (nil = active)
gfx.shader_set(name)
gfx.shader_uniform(name, value)

--- batching draws (one call per family, table entries - both backends)

gfx.texts(entries)
gfx.rects(entries)
gfx.rects_fill(entries)
gfx.rects_ex(entries)
gfx.circs(entries)
gfx.circs_fill(entries)
gfx.circs_ex(entries)
gfx.lines(entries)
gfx.lines_ex(entries)
gfx.tris(entries)
gfx.tris_fill(entries)
gfx.pxs(entries)
gfx.sspr_batch(sx, sy, sw, sh, positions, dw, dh, flip_x, flip_y, rotation, tint, alpha)
gfx.img_sspr_batch(name, sx, sy, sw, sh, positions, dw, dh, flip_x, flip_y, rotation, tint, alpha)

--- fill-buffer batching (one draw, no per-sprite table traffic - both backends)

gfx.buffer(capacity)
gfx.buffer_addr(buf)
buf:put(slot, x, y)
buf:pack(bytes)
gfx.sspr_batch_buf(buf, count, sx, sy, sw, sh, dw, dh, flip_x, flip_y, rotation, tint, alpha)
gfx.img_sspr_batch_buf(name, buf, count, sx, sy, sw, sh, dw, dh, flip_x, flip_y, rotation, tint, alpha)

--- GPU compute (desktop Windows/Linux only; probe with gfx.gpu_caps().compute)

gfx.gpu_caps()
gfx.compute_load(glsl430_source)
gfx.compute_uniform(prog, name, value)
gfx.compute_dispatch(prog, gx, gy, gz, buffers)
gfx.ssbo_create(size_bytes, init, usage)
gfx.ssbo_write(ssbo, offset_bytes, data)
gfx.ssbo_read(ssbo, count_bytes, offset_bytes)
gfx.ssbo_copy(src, dst, count_bytes, src_off, dst_off)
gfx.ssbo_size(ssbo)
gfx.ssbo_unload(ssbo)
gfx.gpu_points_draw(ssbo, count, size, mode)

--- GPU batch draws (GL 4.3 desktop; the SSBO row is the gfx batch entry flattened)

gfx.gpu_pxs_draw(ssbo, count)
gfx.gpu_lines_draw(ssbo, count)
gfx.gpu_rects_fill_draw(ssbo, count)
gfx.gpu_circs_fill_draw(ssbo, count)
gfx.gpu_tris_fill_draw(ssbo, count)
gfx.gpu_sspr_draw(ssbo, count, sx, sy, sw, sh, dw, dh, flip_x, flip_y, tint, alpha)

--- GPU image binding (GL 4.3 desktop; compute-side image load/store)

gfx.sheet_bind(unit, access, format)
gfx.image_bind(name, unit, access, format)
gfx.image_unbind(unit)

-- Shapes & effects (usagi_shapes) -- docs/0112

--- wave 1 fills (Draw kinds; one mesh per shape, alpha-safe)

gfx.rect_rot_fill(x, y, w, h, rotation, color, alpha?)
gfx.elli_rot_fill(x, y, rx, ry, rotation, color, alpha?)
gfx.taper_fill(x1, y1, x2, y2, r1, r2, color, alpha?)
gfx.star_fill(x, y, r_outer, r_inner, tips, rotation, color, alpha?)
gfx.chord_fill(x, y, r, a0, a1, color, alpha?)
gfx.arrow(x1, y1, x2, y2, head_size, color, alpha?)
gfx.spline_ex(points, thickness, color, alpha?)
gfx.spline_fill(points, color, alpha?)

--- effect kinds (Draw = call every frame; Fire = spawn once;
--- Follow = call every frame with an id; angles are radians)

gfx.glow(x, y, radius, color, alpha?)          -- Draw
gfx.ribbon(points, width_start, width_end, color, alpha?) -- Draw
gfx.bolt(x1, y1, x2, y2, color, alpha?)        -- Draw
gfx.burst(x, y, color, count?)                 -- Fire (count clamp 1..48)
gfx.shockwave(x, y, radius, color)             -- Fire (0.4s)
gfx.slash(x, y, radius, a0, a1, color)         -- Fire (0.2s)
gfx.popup(text, x, y, color)                   -- Fire (1.1s)
gfx.trail(id, x, y, width, color)              -- Follow

--- wave 2: the remaining 2D effects

gfx.explosion(x, y, size)                      -- Fire composite
gfx.shatter(name, x, y)                        -- Fire, image shards
gfx.img_quad(name, x1, y1 .. x4, y4, alpha?)   -- Draw, image bent to 4 corners
gfx.img_outline(name, x, y, color, alpha?)     -- Draw, 1px silhouette
gfx.dissolve(name, x, y, progress)             -- Draw, 0 = image, 1 = gone
gfx.poly_grad(points, color_a, color_b, angle, alpha?) -- Draw, gradient fill
gfx.beam(x1, y1, x2, y2, width, color, alpha?) -- Draw, pulsing laser
gfx.aura(x, y, radius, color, alpha?)          -- Draw, orbiting energy
gfx.fire(x, y, w, h, alpha?)                   -- Draw, living flames
gfx.smoke(x, y, size, alpha?)                  -- Draw, rising plume
gfx.water(x, y, w, h, color, alpha?)           -- Draw, rippling surface
gfx.rain(amount)                               -- Draw, full-screen (1..220)
gfx.snow(amount)                               -- Draw, full-screen (1..160)
gfx.starfield(speed)                           -- Draw, 3 parallax layers

--- wave 3: faux 3D (screen space, one color -> the face shades)

gfx.iso_box(x, y, w, d, h, color, alpha?)
gfx.iso_pyramid(x, y, w, d, h, color, alpha?)
gfx.cylinder(x, y, rx, ry, h, color, alpha?)
gfx.cone(x, y, rx, ry, h, color, alpha?)

-- 3D (g3d) -- true 3D into the game RT, depth-tested on every backend;
-- a default camera (0, 6, 9) -> origin means the first call just works

g3d.camera(px, py, pz, tx, ty, tz, fov?) -- set the view (persists)
g3d.line(x1, y1, z1, x2, y2, z2, color)
g3d.tri_fill(x1, y1, z1 .. x3, y3, z3, color)
g3d.cube(x, y, z, size, color, alpha?)
g3d.box(x, y, z, w, h, d, color, alpha?)
g3d.sphere(x, y, z, r, color, alpha?)
g3d.cylinder(x, y, z, r_top, r_bottom, h, color, alpha?)
g3d.cone(x, y, z, r, h, color, alpha?)
g3d.pyramid(x, y, z, w, h, color, alpha?)
g3d.capsule(x, y, z, r, h, color, alpha?)
g3d.torus(x, y, z, r, tube, color, alpha?)
g3d.plane(x, y, z, w, len, color, alpha?)
g3d.grid(slices, spacing)                      -- centered on the origin
g3d.floor(name, scroll_x, scroll_y)            -- scrolling textured ground
g3d.extrude(points, x, y, z, depth, color)     -- flat {x, z, ...} outline
g3d.lathe(profile, x, y, z, color)             -- flat {radius, height, ...}
g3d.tube(points3d, r, color)                   -- flat {x, y, z, ...} polyline
g3d.terrain(heights, columns, spacing, color)  -- row-major heightfield
g3d.planet(name, x, y, z, r)                   -- textured UV sphere
g3d.billboard(name, x, y, z, scale?)           -- camera-facing sprite

-- Palette (PICO-8, 16 colors)

gfx.COLOR_BLACK, gfx.COLOR_DARK_BLUE, gfx.COLOR_DARK_PURPLE, gfx.COLOR_DARK_GREEN
gfx.COLOR_BROWN, gfx.COLOR_DARK_GRAY, gfx.COLOR_LIGHT_GRAY, gfx.COLOR_WHITE
gfx.COLOR_RED,   gfx.COLOR_ORANGE,    gfx.COLOR_YELLOW,     gfx.COLOR_GREEN
gfx.COLOR_BLUE,  gfx.COLOR_INDIGO,    gfx.COLOR_PINK,       gfx.COLOR_PEACH

-- Off-palette pure (255,255,255). Identity tint for spr_ex / sspr_ex.
gfx.COLOR_TRUE_WHITE

-- Sound

sfx.play(name)
sfx.play_ex(name, volume, pitch, pan)
sfx.stop(name)
sfx.stop_all()
sfx.is_playing(name)
music.play(name)
music.loop(name)
music.stop()
music.play_ex(name, volume, pitch, pan, loop)
music.mutate(volume, pitch, pan)

-- Input -- actions

input.pressed(action)
input.held(action)
input.released(action)
input.mapping_for(action)
input.last_source()
input.LEFT, input.RIGHT, input.UP, input.DOWN
input.BTN1, input.BTN2, input.BTN3, input.BTN4, input.BTN5, input.BTN6, input.START
input.SOURCE_KEYBOARD, input.SOURCE_GAMEPAD, input.SOURCE_TOUCH

-- Input -- touch

input.MAX_TOUCHES
input.touch_count()
input.touch(idx)
input.touch_held(idx)
input.touch_pressed(idx)
input.touch_released(idx)

-- Input -- mouse

input.mouse()
input.mouse_over()
input.mouse_held(button)
input.mouse_pressed(button)
input.mouse_released(button)
input.mouse_scroll()
input.set_mouse_visible(visible)
input.mouse_visible()

input.MOUSE_LEFT, input.MOUSE_RIGHT, input.MOUSE_MIDDLE

-- Input -- keyboard (bypasses the action keymap; prefer actions for game input)

input.key_held(key)
input.key_pressed(key)
input.key_released(key)

input.KEY_A   .. input.KEY_Z
input.KEY_0   .. input.KEY_9
input.KEY_F1  .. input.KEY_F12
input.KEY_SPACE, KEY_ENTER, KEY_ESCAPE, KEY_TAB, KEY_BACKSPACE, KEY_DELETE
input.KEY_LEFT, KEY_RIGHT, KEY_UP, KEY_DOWN
input.KEY_LSHIFT, KEY_RSHIFT, KEY_LCTRL, KEY_RCTRL, KEY_LALT, KEY_RALT
input.KEY_BACKTICK, KEY_MINUS, KEY_EQUAL
input.KEY_LBRACKET, KEY_RBRACKET, KEY_BACKSLASH
input.KEY_SEMICOLON, KEY_APOSTROPHE, KEY_COMMA, KEY_PERIOD, KEY_SLASH

-- Effects (juice)

effect.hitstop(time)
effect.screen_shake(time, intensity)
effect.flash(time, color)
effect.slow_mo(time, scale)
effect.stop() -- stop all running effects
effect.transition(seconds, kind, color?, opts?) -- scene switch cover
effect.transition_covered() -- true during the hold window (swap scenes here)
effect.transition_cancel()

-- Timer -- callbacks on the engine's frame loop (game time)

timer.after(sec, fn) -- once, sec game-seconds from now; returns id
timer.after_frames(n, fn) -- once, after n frames (or fixed steps); returns id
timer.every(sec, fn, opts?) -- repeats; opts = { count = n, immediate = true }
timer.cancel(id) -- nil-safe, idempotent, legal inside callbacks
timer.clear() -- drop every pending timer
timer.pause_all() / timer.resume_all() -- game-level gating
timer.count() -- pending count (debug)

-- Tween -- value animation on the engine's frame loop (game time)

tween.to(target, field, opts) -- opts = { to = number, time = seconds,
                               --   ease = "util.ease name" (default sine_out),
                               --   on_done = fn }
tween.to(target, { "y", "alpha" }, { to = { 40, 1 }, time = 0.3 })
tween.stop(id) / tween.stop_all(target) / tween.count(target)

-- Anim -- sprite-clip machines on the engine's frame loop (game time)

State.player_anim = anim.new_machine({
  idle = { frames = { 1, 2, 3, 4 }, fps = 6, loop = true },
  boom = { frames = { 20, 21, 22 }, fps = 14, loop = false,
           on_complete = "despawn" },   -- State key, not a closure
})
anim.auto(State.player_anim) -- optional: the seam advances it every frame
anim.play(State.player_anim, "walk") -- (re)start a clip at frame 1
anim.update(State.player_anim, dt)   -- advance manually instead
gfx.spr(anim.frame(State.player_anim), x, y)
anim.done(State.player_anim) -- true after a non-looping clip ends
anim.halt(State.player_anim) -- stop seam ticking; manual still works

-- Camera -- world-to-screen view state (integer offset, one modelview)

camera.set(40, 0) / camera.set{ x = 40, y = 0 } -- offset in world px (floored)
camera.push() / camera.pop() -- nested views (portal/minimap insets)
camera.follow(State.player, { deadzone = { w = 40, h = 30 }, lerp = 0.2 })
camera.follow(nil) -- stop; the view stays where it is
camera.bounds(0, 0, 480, 300) / camera.bounds(nil) -- clamp the view rect
camera.x / camera.y -- current offset (read-only mirrors)
camera.screen_to_world(mx, my) -- mouse picking (two returns)
camera.world_to_screen(wx, wy) -- inverse (two returns)
local r = rng.new(1234)            -- fixed seed: identical run every time
local roll = r:int(1, 6)           -- inclusive integer
local loot = r:pick(State.drops)   -- random element of a dense array (nil if empty)
r:shuffle(State.deck)              -- in-place Fisher-Yates, returns the table
local x, y = r:next(), r:next()    -- floats in [0, 1)
State.bookmark = r:state()         -- freeze the stream (opaque string)
r:set_state(State.bookmark)        -- rewind: the same draws happen again

local m = tile.new(16, 16, 20, 11)   -- tile px, grid cols x rows
tile.from_grid(m, grid)              -- flat row-major array, cols*rows long
tile.set_solid(m, 3, 2, false)       -- carve a door (default true)
if tile.solid_at(m, player.x, player.y) then ... end
for _, hit in ipairs(tile.query_rect(m, { x, y, w, h })) do ... end
local wall = tile.raycast(m, x0, y0, x1, y1)  -- first solid { tx, ty } or nil

-- Spatial -- uniform-grid broad phase (pull-based, no per-frame cost)

local grid = spatial.new(32, 32) -- cell size; recreate per scene
spatial.insert(grid, id, x, y, w, h) -- rect body (top-left + size)
spatial.insert_circle(grid, id, x, y, r) -- circles bucket by bounding square
spatial.move(grid, id, x, y) -- O(cells touched); errors on unknown ids
spatial.remove(grid, id) -- nil-safe
spatial.query_rect(grid, { x = 0, y = 0, w = 64, h = 64 }) -- dense id array
spatial.query_circle(grid, { x = 10, y = 10, r = 8 })
spatial.count(grid)
-- Nav -- A* pathfinding over a cost grid (pull-based, no per-frame cost)

local g = nav.grid(20, 15) -- cols x rows; every tile starts at cost 1
nav.set_cost(g, 5, 3, math.huge) -- wall (math.huge = blocked)
nav.set_cost(g, 6, 3, 3.0) -- mud: walkable but expensive
nav.cost(g, 5, 3) -- read-back; out of bounds = math.huge
local path = nav.path(g, { x = 1, y = 1 }, { x = 10, y = 8 })
-- dense array of { x, y } tiles, start to goal inclusive; nil = unreachable
nav.path(g, a, b, { diagonal = false }) -- 4-dir instead of 8-dir
nav.path(g, a, b, { reject_diagonal_corners = false }) -- allow corner cuts
nav.path(g, a, b, { limit = 500 }) -- expansion budget (default 2000)

-- Draw -- per-frame queue with layers, z, and the top-down y-sort

draw.layers("floor", "world", "fx", "ui") -- once, in _init
draw.queue({ img = "player", x = p.x, y = p.y, layer = "world" })
draw.queue({ spr = 12, x = e.x, y = e.y, layer = "world", z = 2 })
draw.queue({ rect_fill = { x, y, w, h }, color = gfx.COLOR_BLUE, layer = "floor" })
draw.queue({ circ_fill = { x, y, r }, color = gfx.COLOR_RED, layer = "fx" })
draw.queue({ text = "score", x = 4, y = 4, color = gfx.COLOR_WHITE, layer = "ui" })
draw.queue({ kind = "custom", key = "draw_aura", owner = State, layer = "fx", z = 5 })
draw.flush() -- once per frame, in _draw: sorts and draws, consumes the queue
draw.clear(layer?) / draw.count()

-- Preload -- spread data/ reads across frames (hitch-free loading)

loader = preload.new({ "levels/01.json", "dialog/intro.txt" })
preload.step(loader, budget?) -- default 1 path per call; "loading" | "done"
preload.progress(loader) -- 0..1
preload.state(loader) -- "loading" | "done" (errors land in loader.errors)

-- I18n -- locale string tables with fallback chain and {{var}} interpolation

i18n.load({ en = "strings/en.json", es = "strings/es.json" })
i18n.locale("es") -- nil returns the current code
i18n.t("menu.start") -- dot path; missing keys render as [menu.start]
i18n.t("hud.score", { points = 120 }) -- interpolates {{points}}
i18n.locales() -- loaded codes in fallback order
-- Physics -- arcade stepping on the engine's frame loop (auto-ticked)

local world = physics.new({ gravity_y = 300, cell = 64 })
local floor = physics.body(world, "rect", { x = 0, y = 200, w = 320, h = 20 },
                           { static = true, layer = "world" })
local ball = physics.body(world, "circle", { x = 40, y = 20, r = 6 },
                          { bounciness = 0.8, layer = "ball" })
ball.vx = 120 -- mutate x/y/vx/vy freely between steps
physics.collisions(world, ball) -- this step's { other = body, nx, ny } hits
physics.step(world) -- manual pump; the seam steps unpaused worlds itself
world.paused = true -- freeze one world (the seam skips it)
physics.destroy(world) -- drop from the tick; empty the spatial grid


-- Util -- math

util.clamp(v, lo, hi)
util.sign(v)
util.round(v)
util.approach(current, target, max_delta)
util.lerp(a, b, t)
util.wrap(v, lo, hi)
util.flash(t, hz)
util.remap(v, start_a, end_a, start_b, end_b)

-- Util -- vectors & geometry
-- table args: vec {x, y}   rect {x, y, w, h}   circ {x, y, r}

util.vec_normalize(vec)
util.vec_dist(vec, vec)
util.vec_dist_sq(vec, vec)
util.vec_from_angle(angle, len)          -- len optional, default 1

util.point_in_rect(vec, rect)
util.point_in_circ(vec, circ)
util.rect_overlap(rect, rect)
util.circ_overlap(circ, circ)
util.circ_rect_overlap(circ, rect)

-- Util -- easing

util.ease.sine_in(a, b, progress)
util.ease.sine_out(a, b, progress)
util.ease.sine_in_out(a, b, progress)
util.ease.circ_in(a, b, progress)
util.ease.circ_out(a, b, progress)
util.ease.circ_in_out(a, b, progress)
util.ease.expo_in(a, b, progress)
util.ease.expo_out(a, b, progress)
util.ease.expo_in_out(a, b, progress)
```

### Callbacks

Define any of these as globals for Usagi to call them:

- `_init()` — once at start, and on [Reset](#reset). Initialize `State` (and any
  other cross-frame globals) here. Note the reset mechanics: `_init` re-runs on
  a hard reset, but a state *reload* does not re-run module-local initialization
  — anything held in module locals has to be re-initialized or it will error.
- `_update(dt)` — each frame, before draw. `dt` is seconds since last frame.
  Input reads, state mutation, effect calls, `sfx` / `music` calls live here.
- `_draw(dt)` — each frame, after update. `dt` same as above. Every `gfx.*`
  draw call lives here — drawing is illegal outside `_draw` and raises a
  catchable Lua error.

Calling a function outside its domain (a `gfx.*` draw in `_update`, an input
read in `_draw`) errors at the call site rather than corrupting state; if you
see that error, the call belongs in the other callback.

### Configuration

Configure your game with a `usagi.conf` file at the project root, or with
frontmatter comments at the top of `main.lua`. Both use the same `key = value`
format, one per line. Config is read once at startup, before the window opens.

`usagi.conf` is the recommended way for most games; it keeps config out of the
code and is easy for other tools to read. `usagi init` creates one for you.

```conf
# name = <string>                 // Project display name
# game_id = <string>              // Reverse-DNS persistence namespace
# pixel_perfect = <bool>          // false; integer-only upscale vs fill-with-aspect
# screen_fit = <string>           // "letterbox" (default) | "stretch" | "cover"
# screen_orientation = <string>   // unset (sensor) | "portrait" | "landscape"; Android export reads it
# pause_menu = <bool>             // true; enable pause overlay
# sprite_atlas = <bool>           // true; pack sprites/*.png into 2048x2048 pages (fewer texture binds; false = per-image textures)
# bind_btn3 = <keys>              // project default bindings: comma-separated KEY_* tokens (first = primary), e.g. "KEY_LSHIFT, KEY_U"
# bind_left/right/up/down/btn1/btn2/btn4/btn5/btn6/start = <keys>
# pause_on_focus_lost = <bool>    // true; auto-pause when unfocused
# initial_fullscreen = <bool>     // false; launch fullscreen on first run
# game_width = <number>           // 320.0; render width (>= 1.0, finite)
# game_height = <number>          // 180.0; render height (>= 1.0, finite)
# sprite_size = <int>             // 16; sprites.png cell side (>= 1)
# icon = <int>                    // 1-based sprites.png tile for window/launcher icon (>= 1)
# gif_length = <number>           // 5.0; rolling GIF buffer seconds (finite)
# max_fps = <int>                 // 60; native frame cap (>= 1; web keeps browser pacing)
# fixed_update = <seconds>        // unset; seconds per _update step ("1/60" or 0.0166) - opt-in fixed timestep
# splash = <bool>                 // true; the animated boot splash before the first frame
# console_key = <string>          // "KEY_BACKTICK"; dev console toggle key (Ctrl is fixed)
# show_touch_controls = <string>  // selection (see Touch); legacy true/false still parse
# touch_buttons = <string>        // ""; comma-separated ACTION_NAMES for the overlay (e.g. "LEFT, BTN1, START")
# touch_scale = <number>          // 1.0; overlay button scale multiplier
# touch_opacity = <number>        // 1.0; overlay button opacity (0.0..=1.0)
# android_version_code = <int>    // 1; APK versionCode
# android_version_name = <string> // "1.0"; APK versionName label
```

The `show_touch_controls` selection accepts platform tokens and combinations:

```conf
# show_touch_controls = never            # no overlay anywhere
# show_touch_controls = always           # overlay everywhere
# show_touch_controls = android          # android only
# show_touch_controls = web,android      # comma-separated platform tokens
# show_touch_controls = mobile           # alias: android + web
# show_touch_controls = detect           # hidden until the first real touch
# show_touch_controls = android,detect   # always on android, detect elsewhere
```

Frontmatter comments must start on the very first line of `main.lua` (no blank
line or code before them, or they're skipped). They're read line by line until
the first line that isn't a `--` comment (a blank line ends the block). Comment
lines without `=` are treated as prose and ignored, so descriptions can sit
alongside config lines. This keeps single-file games and dev tools
self-configuring:

```lua
-- name = Snake
-- game_id = com.example.snake
-- pixel_perfect = true

function _init() end
```

When both are present they merge per field, with frontmatter winning over
`usagi.conf`. This lets a single-file `mapeditor.lua` set its own resolution
without touching the project's `usagi.conf`. A field set in more than one place
logs a warning naming the winner.

Values are strings, coerced per field: `pixel_perfect = true`,
`game_width = 480`, `name = My Game` (no quotes, spaces kept). Blank lines and
`#` comments in `usagi.conf` are ignored.

Key meanings, briefly:

- `name` — display name; drives the window title and export file naming.
- `game_id` — reverse-DNS namespace (`com.you.mygame`) for save data.
- `pixel_perfect` — integer-only scaling (`true`) vs fill-with-aspect (`false`).
- `screen_fit` — how the game fills the window: `letterbox`, `stretch`,
  `cover`. The engine samples the live window size every frame and
  re-fits, so Android resizes (inset/immersive settle) re-fit without a
  restart; see `docs/0120-android-screen-fit.md` for the contract and the
  regression matrix.
- `screen_orientation` — Android screen orientation (`portrait` / `landscape`).
- `pause_menu` — the built-in pause overlay; `false` hands Esc/BKSPC/Enter/Start
  back to the game.
- `pause_on_focus_lost` — auto-pause when the window loses focus.
- `initial_fullscreen` — fullscreen on first launch; the player's saved
  preference wins after they toggle it themselves.
- `game_width` / `game_height` — the game's render resolution.
- `sprite_size` — `sprites.png` cell side; keep sheets within **8192px per
  axis** (GPU texture limits, especially on web).
- `icon` — 1-based `sprites.png` tile used as the window/launcher icon.
- `gif_length` — rolling GIF buffer seconds; `0` disables recording.
- `max_fps` — native frame cap; web keeps browser pacing.
- `fixed_update` — opt-in fixed timestep; unset keeps today's variable-dt
  loop. See [Fixed timestep](#fixed-timestep-opt-in).
- `splash` — the animated boot splash; `false` skips straight to the game.
  See [Splash screen](#splash-screen).
- `console_key` — the dev console toggle key (a `KEY_TABLE` name); Ctrl is
  fixed as the modifier. See [Console (Lua REPL)](#console-lua-repl).
- Touch overlay keys — see [Touch](#touch) and [ANDROID.md](ANDROID.md).
- `android_version_code` / `android_version_name` — APK identity; see
  [ANDROID.md](ANDROID.md).

Config is **read once at startup and cached**. Editing `usagi.conf` or the
frontmatter while the game is running won't update the title or any other config
field; restart the session to pick up changes.

The full per-key behavior reference (export naming, macOS bundle details,
resolution scaling caveats, the deprecated `_config()` hook) lives in
[README_DEV.md](README_DEV.md#configuration-reference).

#### Fixed timestep (opt-in)

`fixed_update = 1/60` in `usagi.conf` or frontmatter switches `_update` to a
fixed timestep: it then runs N times per rendered frame with dt **exactly**
equal to the step, and the engine-shipped subsystems (timer, tween, ...) step
with it — `timer.after(2)` fires after 120 steps no matter what the frame rate
does. The value accepts decimal seconds or a fraction (`1/60`, `1/30`); it must
be > 0.

`_draw` then receives a second argument, `alpha` — the leftover-accumulator
fraction (0..1) — for `prev + (curr - prev) * alpha` interpolation. Games that
declare `function _draw()` keep working; games that leave the key unset keep
today's one-argument call bit for bit, so a game with its own hand-rolled fixed
timestep is unaffected. A pathological frame runs at most 5 steps (the cap) and
drops the remainder with a one-time warning. Slow-mo scales the accumulator,
hitstop and the pause menu skip it, `usagi.elapsed` stays wall-clock, and
real-time effects (`effect.transition`, `input.rumble`) keep counting real
seconds — stepped delays belong to `timer`. See `examples/systems/fixed_step/`
for a runnable demo of both clocks and the interpolation, and
[README_DEV.md](README_DEV.md#configuration-reference) for the full loop
contract.

#### Window Sizing and Scaling

You don't have to think about window size with Usagi. Your game gets scaled to
the window. By default, games launch windowed at about 66% of the display's
size, floored to the closest integer scale. Players can toggle fullscreen based
on their preference and it's persisted as expected for the next launch. Windows
are resizeable by players.

You can set `pixel_perfect = true` in your config to ensure your game is never
not pixel perfect. For displays that might be lower res than your game, your
game's window is gets maximized.

If you want your game to launch fullscreen by default, set
`initial_fullscreen = true` in your config.

#### Splash screen

Every game boots with a short animated "MADE WITH USAGI ENGINE" splash before
its first frame — the branding gate. `splash = false` in `usagi.conf` or
frontmatter skips it entirely.

What it does while it plays:

- **The game does not run yet.** No `_update`, no `_draw`, no tick seam (so no
  `timer`/`tween`/`anim` movement), no pause menu, no GIF recording — captures
  start with the game. `_init` has already run (that is the boot contract), so
  games that play music there hear it under the splash; the clean opening
  pattern is starting the jingle from the first `_update` (see
  `examples/basics/splash.lua`).
- **Any input skips it** — a key press, a gamepad button, a mouse click, a tap.
  The skip lands on the fade-out, so the branding still finishes gracefully
  instead of hard-cutting.
- **The choreography is ~1.8 s**: the logo hops and lands with a squash, the
  "MADE WITH USAGI ENGINE" text fades in, then everything fades out. Timing is
  wall-clock — it plays at real speed even under `effect.slow_mo`.
- **Colors are fixed engine colors**, not palette slots: a custom
  `palette.png` cannot warp the splash. `usagi.elapsed` keeps ticking through
  it (it is the wall-clock engine clock, as documented elsewhere).

F5 does not replay the splash: it plays once per launch, and a hard reset
re-runs `_init` behind a finished splash without re-branding.

### `gfx`

Draws to the screen. Positions are in game-space pixels (320×180). Colors are
palette slot indices `1..16`; use the named constants.

Every `gfx` drawing call below takes an optional trailing `alpha` (opacity in
`0..1`); omit it or pass `1.0` for a fully opaque draw. This includes `text`,
`spr`, and `sspr` as well as the shape primitives.

- `gfx.clear(color)` — fill the screen.
- `gfx.rect(x, y, w, h, color, alpha?)` — 1-pixel rectangle outline.
- `gfx.rect_fill(x, y, w, h, color, alpha?)` — filled rectangle.
- `gfx.rect_ex(x, y, w, h, thickness, color, alpha?)` — rectangle outline with a
  custom stroke thickness in pixels.
- `gfx.circ(x, y, r, color, alpha?)` — 1-pixel circle outline centered at
  `(x, y)`.
- `gfx.circ_fill(x, y, r, color, alpha?)` — filled circle centered at `(x, y)`.
- `gfx.circ_ex(x, y, r, thickness, color, alpha?)` — circle outline with a
  custom stroke thickness. Stroke is centered on the nominal radius, so stacking
  adjacent-radius `circ_ex` calls produces flush concentric rings with no gaps.
- `gfx.line(x1, y1, x2, y2, color, alpha?)` — 1-pixel line from `(x1, y1)` to
  `(x2, y2)`.
- `gfx.line_ex(x1, y1, x2, y2, thickness, color, alpha?)` — line with a custom
  thickness in pixels.
- `gfx.tri(x1, y1, x2, y2, x3, y3, color, alpha?)` — 1-pixel triangle outline
  from three points. For a thicker outline, draw three `gfx.line_ex` calls.
- `gfx.tri_fill(x1, y1, x2, y2, x3, y3, color, alpha?)` — filled triangle from
  three points. Vertex order doesn't matter; the winding is corrected for you so
  arrows, spaceship nosecones, and the like just draw regardless of how you laid
  out the points.
- `gfx.px(x, y, color, alpha?)` — set a single pixel.
- `gfx.get_px(x, y)` returns `(r, g, b, palette_index)` for the pixel at
  `(x, y)` on the most recently rendered frame. Reads reflect the previous
  frame's finished image. The classic use is collision-by-color: paint walls
  into the framebuffer with a known color, then consult `gfx.get_px` on the
  proposed destination in `_update`.
  **PERFORMANCE**: this function is expensive, in particular on web. It will
  slow down your game by ~10% if you call it even just once. Use it with care.
- `gfx.text(text, x, y, color, alpha?)` — bundled monogram font (5×7 pixel font;
  see Credits below). Renders the engine's default Latin/Cyrillic/Greek glyph
  set, or your custom font if a `font.png` is present at the project root (see
  "Custom fonts" below). To measure text dimensions, use `usagi.measure_text` —
  it lives on `usagi` rather than `gfx` because measurement is a pure utility
  (no render side-effect) and is callable from any callback, including `_init`.
- `gfx.text_ex(text, x, y, scale, rotation, color, alpha, spacing?)` — extended
  `text`:
  - `scale` (number) — font-size multiplier. **Use integers** (`1`, `2`, `3`)
    for crisp text since atlas-baked fonts use POINT filtering and integer
    scales preserve the pixel-art look. Fractional values blur.
  - `rotation` (number) — radians. `0` is no rotation. Use `math.rad(45)` for
    literal-degree values. Rotation pivots around the **center** of the
    unrotated bounding box; `(x, y)` stays the top-left when `rotation = 0`.
    Useful for juice: wiggling subtitles, tilted labels, score popups.
  - `alpha` (number) — opacity in `0..1`. `1.0` is opaque, `0.0` is invisible.
    Use for fade-in/out, dimmed UI, ghosted previews.
  - `spacing` (number) — spacing between characters, defaults to `0`; `-1` will
    mean the characters are 1 pixel closer together.
- `gfx.spr(index, x, y, alpha?)` — draw the 16×16 sprite at `index` (1 =
  top-left) from `sprites.png`. Native size, no flips, no rotation, no tint;
  opaque unless you pass `alpha`.
- `gfx.spr_ex(index, x, y, flip_x, flip_y, rotation, tint, alpha)` — extended
  `spr`. All eight args required:
  - `flip_x` / `flip_y` (boolean) — mirror left/right or top/bottom.
  - `rotation` (number) — radians. Rotation pivots around the **center** of the
    sprite; `(x, y)` stays the top-left of the unrotated bounding box.
  - `tint` (palette color) — multiplied over the sprite. `gfx.COLOR_TRUE_WHITE`
    is the identity (no recolor). Other colors recolor the sprite (e.g.
    `gfx.COLOR_RED` for a hit flash). Multiplicative semantics, so this can't
    produce a full-white silhouette: for that, use a shader or draw a colored
    rect on top.
  - `alpha` (number) — opacity in `0..1`. `1.0` is opaque, `0.0` is invisible.
- `gfx.get_spr_px(index, x, y)` returns `(r, g, b, palette_index)` for a pixel
  inside the `index` sprite cell on `sprites.png`. All four returns are `nil`
  for an out-of-range index, out-of-cell coordinates, a project with no
  `sprites.png`, or a fully transparent source pixel. Unlike `gfx.get_px`,
  sprite reads are deterministic and unaffected by draw order: useful for
  pixel-perfect sprite collision and for levels where you paint the layout into
  the sheet and scan it at startup to spawn entities.
- `gfx.sspr(sx, sy, sw, sh, dx, dy, alpha?)` — draw an arbitrary
  `(sx, sy, sw, sh)` rectangle from `sprites.png` at `(dx, dy)` at original
  size; opaque unless you pass `alpha`.
- `gfx.sspr_ex(sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)`
  — extended `sspr`: stretches to `(dw, dh)`, flips per the booleans, then
  rotates / tints / sets alpha. Same semantics as `spr_ex`. All thirteen args
  required.
- `gfx.img(name, x, y, alpha?)` — draw the named image from `sprites/<name>.png`
  at its native size.
- `gfx.img_ex(name, x, y, flip_x, flip_y, rotation, tint, alpha)` — extended
  `img`, same semantics as `spr_ex`.
- `gfx.img_sspr(name, sx, sy, sw, sh, dx, dy, alpha?)` — draw an arbitrary
  rectangle of a named image.
- `gfx.img_sspr_ex(name, sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint, alpha)`
  — extended `img_sspr`, same semantics as `sspr_ex`.
- `gfx.img_size(name)` — `width, height` of a named image.
- `gfx.has_img(name)` — true when the project ships `sprites/<name>.png`.
- `gfx.COLOR_BLACK` … `gfx.COLOR_PEACH` — palette slot indices `1..16`, matching
  `gfx.spr` and Lua's array convention. The RGB at each slot is the default
  Pico-8 palette unless a `palette.png` overrides it (see below). The constants
  are slot indices, not RGB promises.
- `gfx.COLOR_TRUE_WHITE` — slot `0`, pure `(255, 255, 255)`. Off-palette: stays
  pure white even when a `palette.png` is loaded. Use as the identity tint for
  `gfx.spr_ex` / `gfx.sspr_ex` when you want sprites to draw with their source
  colors untouched. (Indices below `0` or above the active palette's length
  render as magenta as an obvious "unknown color" sentinel.)

The `_ex` variants pack every power-arg into one fixed signature instead of
trailing optionals. With a single `_ex` per primitive there's exactly one
decision per draw ("simple or extended?"). If you want shorter call sites, write
a thin wrapper.

#### Custom Palettes (`palette.png`)

Put a `palette.png` at your project root to override the engine's default Pico-8
palette. Pixels are read in **row-major** order (left-to-right, top-to-bottom):

- **Any rectangular shape.** A 16x1 strip, 16x2 grid (32 colors), or 4x4 (16
  colors) all work. Color count = `width × height`.
- **Each pixel = one slot.** Use lospec.com's "1px cells" export rather than the
  larger cell-block versions.
- **Slot indices are 1-based.** The top-left pixel is slot 1. The `gfx.COLOR_*`
  constants are `1..16` slot indices into the active palette.

Behavior:

- Missing `palette.png` → engine uses the Pico-8 default (16 colors).
- Live-reloads like `sprites.png`. Save a new `palette.png` over the old one and
  the running game flips colors immediately.
- Slot indices outside the palette range render as magenta — the "unknown
  color" sentinel. If your palette has 8 colors, `gfx.COLOR_RED` (slot 9) and
  higher will be magenta.
- Bundled into `usagi export` automatically when present.
- Custom color palettes do not apply to the Pause menu colors.

**Recommended pattern: name your own slots when using a custom color palette.**
With a custom palette, slot 9 might be a navy blue or a teal — the built-in
names don't match the colors anymore. Define your own constants once:

```lua
-- e.g. for sweetie16
local COLOR = {
  NIGHT = 1, PURPLE = 2, RED = 3,    ORANGE = 4,
  YELLOW = 5, LIME = 6,  GREEN = 7,  TEAL = 8,
  NAVY = 9,  BLUE = 10,  SKY = 11,   CYAN = 12,
  WHITE = 13, SILVER = 14, GRAY = 15, SHADOW = 16,
}

gfx.clear(COLOR.NIGHT)
gfx.rect_fill(x, y, w, h, COLOR.RED)
```

Workflow tip: `palette.png` loads directly into Aseprite's palette panel with
one click ("Edit → Preferences → Palette → Load"), so the same file drives both
your engine colors and the swatches you paint with.

Sprite palette recoloring (drawing a sprite with a `{[from]=to}` swap table at
draw time) has its own API family — `gfx.spr_swapped` and the `*_swapped`
variants listed in the cheatsheet. See
[`examples/sprites/swapped_and_buttons/main.lua`](https://github.com/rlyrvra/usagi/tree/feature/examples/sprites/swapped_and_buttons/main.lua)
for a runnable demo.

#### Custom Fonts (`font.png`)

Put a `font.png` at your project root to override the bundled monogram font used
by `gfx.text` / `gfx.text_ex` / `usagi.measure_text`. The PNG is a baked glyph
atlas with metadata embedded as a zTXt chunk (see "Baking" below).

Scope of the override is intentionally narrow:

- **Lua-drawn text uses the custom font.** Anything you draw with `gfx.text` or
  `gfx.text_ex`.
- **Engine UI uses the bundled font.** Pause menu, FPS overlay, error overlay,
  tools window. So a wildly-sized custom font can't break engine layout.

The font's natural line height drives `usagi.measure_text` and the per-glyph
positioning, so a smaller custom font renders smaller and a larger one renders
larger, both crisp at integer scales.

**Baking a font:**

```bash
usagi font bake <font.ttf> <size>
```

Examples:

```bash
# Drop into the current project (writes font.png in current working directory by default)
usagi font bake my_font.ttf 12

# Skip the kanji block for a font that covers it
usagi font bake misaki_gothic.ttf 8 --scripts all,-cjk

# Korean-only atlas (smaller output for a game that doesn't need other scripts)
usagi font bake silver.ttf 18 --scripts latin,latin-ext,punct,korean

# Write to a specific path
usagi font bake silver.ttf 18 --out my_proj/font.png
```

Behavior:

- Pass the font's **natural design size** as the size arg. Pixel fonts only
  rasterize crisply at the size their designer drew them at. Common sizes:
  monogram at `15`, Silver at `18`, Misaki Gothic at `8`, Geist Pixel at `16`.
- By default every supported script is included (Latin, Latin-ext, Greek,
  Cyrillic, punctuation, arrows, math operators, box drawing, geometric shapes,
  miscellaneous symbols, CJK punctuation, Hiragana, Katakana, Hangul,
  Halfwidth/Fullwidth Forms, and CJK Unified Ideographs). Codepoints the font
  doesn't cover are skipped via the font's cmap, so unused scripts cost nothing.
- Use `--scripts` to narrow or expand the set: comma-separated names, `all`
  (default) and `none` special values, a `-` prefix subtracts. Known names:
  `latin`, `latin-ext`, `greek`, `cyrillic`, `punct`, `arrows`, `math`,
  `box-drawing`, `geometric`, `symbols`, `cjk-punct`, `hiragana`, `katakana`,
  `hangul`, `cjk`, `halfwidth`. Examples: `--scripts all,-cjk` drops the Han
  ideographs, `--scripts latin,korean` for a focused atlas.
- `--no-cjk` is a deprecated alias for `--scripts all,-cjk`. It still works but
  prints a warning and will be removed in a future major release.
- Output is a single `font.png` with metadata in a zTXt chunk. Drop it next to
  your `main.lua` and the engine picks it up automatically.
- Bakes are reproducible: the same TTF + scripts + size yields byte-identical
  output.
- Missing `font.png` → engine uses the bundled monogram font.
- Bundled into `usagi export` automatically when present.

**Asian-language support:** the bundled monogram font covers Latin / Cyrillic /
partial Greek but no CJK. For Japanese, Chinese, or Korean text, grab a pixel
font that covers the scripts you need and bake it:

```bash
# Silver: 5x9-ish with broad European + ~8k CJK ideographs + ~2k Hangul.
# Download from https://poppyworks.itch.io/silver (CC-BY-4.0).
usagi font bake Silver.ttf 18
# Drop the resulting font.png next to your project's main.lua.
```

#### Scaling Sprites

There's no scale param on `spr` / `spr_ex` as those are fixed at the native
sprite size. To draw a sprite scaled, use `sspr_ex` with a destination size that
differs from the source size:

```lua
-- Draw sprite index 1 (16×16) at 2x scale at (x, y).
local sz = usagi.SPRITE_SIZE
gfx.sspr_ex(0, 0, sz, sz, x, y, sz * 2, sz * 2, false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0)
```

If you find yourself reaching for variants often, wrap them. These three helpers
cover most games:

```lua
-- Scaled draw of a source rect on the sheet. Doesn't go through `spr`
-- indexing — pick the source rect yourself with the TilePicker.
function sspr_scaled(sx, sy, sw, sh, dx, dy, scale)
  gfx.sspr_ex(
    sx, sy, sw, sh,
    dx, dy, sw * scale, sh * scale,
    false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0
  )
end

-- Sprite by 1-based index with rotation around its center, native size.
function spr_rot(index, x, y, rotation)
  gfx.spr_ex(index, x, y, false, false, rotation, gfx.COLOR_TRUE_WHITE, 1.0)
end

-- Sprite by 1-based index with a tint applied, native size.
function spr_tinted(index, x, y, tint)
  gfx.spr_ex(index, x, y, false, false, 0, tint, 1.0)
end
```

The engine intentionally doesn't ship these as every game has slightly different
conventions. Copy and adapt.

#### Fill-Buffer Batching

`gfx.buffer` is the highest-throughput draw path: the engine owns a flat `f32`
buffer, the game fills sprite positions into it, and one `*_batch_buf` call
draws them all in a single batch. No per-sprite table traffic, one draw call.

```lua
-- one-time setup
local buf = gfx.buffer(256)          -- 256 f32 slots = 128 sprites (2 per sprite)

function _draw(_dt)
  -- fill x, y pairs for 128 sprites
  buf:pack(string.pack("<" .. string.rep("f", N * 2), unpack(State.positions)))
  gfx.sspr_batch_buf(buf, N, 0, 0, 16, 16, 16, 16,
    false, false, 0, gfx.COLOR_TRUE_WHITE, 1.0)
end
```

- `gfx.buffer(capacity)` — allocate an engine-owned buffer of `capacity` f32
  slots, two per sprite. Capacity is fixed for the buffer's lifetime, and the
  buffer is pinned for the session: the pointer handed out by `gfx.buffer_addr`
  never dangles, even if the game drops its Lua reference.
- `gfx.buffer_addr(buf)` — pointer handle for the fill. Under **LuaJIT**, cast
  it with the FFI — `local p = ffi.cast("float*", gfx.buffer_addr(buf))` — and
  fill with plain stores (`p[0], p[1] = x, y`), zero engine crossings per
  sprite. It is a lightuserdata (type `"userdata"`), never a number: a Lua
  number is a double and would silently truncate pointer bits.
- `buf:put(slot, x, y)` — write one sprite position per call, on **both
  backends**. The Lua 5.5 fill path; also available under LuaJIT.
- `buf:pack(bytes)` — bulk-fill from a `string.pack` blob (`"<" ..
  string.rep("f", n)` fields), one engine crossing per frame, on **both
  backends**. This is the Lua 5.5 bulk path — `string.pack` does the byte work
  inside the VM.
- `gfx.sspr_batch_buf(buf, count, sx, sy, sw, sh, dw, dh, flip_x, flip_y,
  rotation, tint, alpha)` — draw `count` sprites from the buffer (x, y pairs
  from slot 0) with one shared source rect; same flip/rotation/tint semantics as
  `sspr_ex`. A `count` over capacity errors before any draw.
- `gfx.img_sspr_batch_buf(name, buf, count, ...)` — the same, from a named
  image's texture.

Both backends expose the identical API; only the fill mechanism differs, and
that difference lives in the engine, not in your game code.

#### GPU Compute

For workloads that outgrow the CPU — the particle system that wants a million
agents, field sims, curl noise — the engine exposes the GPU's compute pipeline:
`gfx.compute_load` compiles a compute shader, `gfx.ssbo_create` hands you a
shader storage buffer, `gfx.compute_dispatch` runs the sim entirely on the GPU,
and `gfx.gpu_points_draw` renders the result in **one draw call** (the GPU
expands one quad per particle straight from the buffer — the CPU never touches
the geometry). `examples/gpu/gpu_particles` is the full walk-through: a
million-particle galaxy at one dispatch + one draw call per frame.

Platform support, and how to write against it:

| Platform | Backend reported by `gfx.gpu_caps().backend` | Compute |
| --- | --- | --- |
| Windows / Linux desktop | `gl43` (GL 4.3) | yes |
| macOS | `gl33` (GL tops out at 4.1) | no |
| Android | `gles2` | no |
| Web | `webgl2` (WebGL2 has no compute) | no |
| `gles` build (linux-aarch64) | `gles2` | no |

The Lua surface is identical everywhere. On the "no" platforms every GPU call
raises a **catchable Lua error** naming the backend, so the pattern is one
probe plus a CPU fallback:

```lua
local caps = gfx.gpu_caps()
local gpu = caps.compute and pcall(function()
  prog = gfx.compute_load(usagi.read_text("compute/particles.cs"))
  state = gfx.ssbo_create(count * 24)
  ...
end)

function _draw(dt)
  if gpu then
    gfx.compute_uniform(prog, "u_dt", dt)
    gfx.compute_dispatch(prog, groups, 1, 1, { state })
    gfx.gpu_points_draw(state, count, 2.0)
  else
    -- CPU fallback: the pre-GPU path, unchanged
  end
end
```

- `gfx.gpu_caps()` — `{ backend, gl, compute, compute_invocations,
  compute_group }`. `gl` is the context version ("4.5" etc.) on desktop;
  `compute_invocations` / `compute_group` size your workgroups against the
  driver's limits. Call it once in `_init` and cache the result.
- `gfx.compute_load(source)` — compile a GLSL 430 compute shader from a
  string (`usagi.read_text` a `.cs` file). Errors (catchable) when the driver
  rejects it; the GL compiler log prints to stdout.
- `gfx.compute_uniform(prog, name, value)` — set a uniform: number = float,
  2/3/4-length table = vec2/3/4.
- `gfx.compute_dispatch(prog, gx, gy, gz, buffers?)` — run `gx*gy*gz`
  workgroups. `buffers` is an optional array of SSBOs: entry 1 binds to
  `binding = 0`, entry 2 to `binding = 1`, up to 8. An all-zero group count is
  a no-op.
- `gfx.ssbo_create(size_bytes, init?, usage?)` — allocate storage. `size_bytes`
  is a multiple of 4 (std430 float arrays); `init` fills the head from a
  `string.pack` blob (LuaJIT: build it with the FFI — see the example); `usage`
  is `"stream"` / `"dynamic"` (default) / `"static"`, a GL performance hint
  only.
- `gfx.ssbo_write(ssbo, offset, data)` — upload a `string.pack` blob at a
  4-byte-aligned offset.
- `gfx.ssbo_read(ssbo, count, offset?)` — read bytes back as a string
  (`string.unpack` to decode). Readbacks stall the GPU pipeline: use them for
  debugging and one-shot results, not the per-frame loop — the draw path reads
  the buffer directly on the GPU.
- `gfx.ssbo_copy(src, dst, count, src_off?, dst_off?)` — GPU-to-GPU copy (the
  backbone of ping-pong double-buffered sims).
- `gfx.ssbo_size(ssbo)` / `gfx.ssbo_unload(ssbo)` — capacity query / explicit
  delete. Handles are also GC-unloaded, so an unload before dropping the last
  reference is optional, never required.
- `gfx.gpu_points_draw(ssbo, count, size, mode?)` — the output path. Reads the
  SSBO in the vertex shader; layout contract (binding 0, std430): **6 f32 per
  particle at `index * 6` — `x`, `y` (quad center, game-space pixels) then
  `r`, `g`, `b`, `a` (0..1)**. `size` is the quad edge in game pixels; `mode`
  is 0 = square (default) or 1 = circle. Call it inside `_draw` like every
  other `gfx` draw.

Barriers are handled by the engine — every dispatch orders the previous one's
writes AND its own writes against everything that reads them later (other
dispatches, GPU draws, readbacks, and raylib's own texture sampling), so there
is no `glMemoryBarrier` to call from Lua. Colors in the SSBO are plain 0..1
floats and bypass the palette; `gpu_points_draw` blends like every other draw.

#### GPU Batch Draws

`gpu_points_draw` is the raw-color output path for compute sims. For
**engine-syntax** batches — the ones a particle library like dandelion draws
through — the same vertex-pulling construction ships as a family whose SSBO
row is the matching CPU batch entry flattened to floats:

| Lua draw | CPU twin | SSBO row (f32, in field order) |
| --- | --- | --- |
| `gfx.gpu_pxs_draw(ssbo, count)` | `gfx.pxs` | `x, y, slot, alpha` |
| `gfx.gpu_lines_draw(ssbo, count)` | `gfx.lines` | `x1, y1, x2, y2, slot, alpha` |
| `gfx.gpu_rects_fill_draw(ssbo, count)` | `gfx.rects_fill` | `x, y, w, h, slot, alpha` |
| `gfx.gpu_circs_fill_draw(ssbo, count)` | `gfx.circs_fill` | `x, y, r, slot, alpha` |
| `gfx.gpu_tris_fill_draw(ssbo, count)` | `gfx.tris_fill` | `x1, y1, x2, y2, x3, y3, slot, alpha` |

The sync contract is the whole point:

- **Colors are palette slots**, resolved through the ACTIVE palette exactly
  like `gfx.px` / `shape_color`: slot 0 is true white, out-of-range slots are
  the magenta sentinel, and the trailing alpha (0..1) multiplies the slot's
  own alpha. Pack `alpha` as 1.0 for opaque.
- **Geometry matches the CPU calls**: positions round the same way, pixels
  anchor top-left (a 1x1 quad at the rounded position, not a centered quad),
  rects cover `[x, x+w)`, circles are true discs of radius `r` (raylib's CPU
  circle fans a 36-gon, so sub-pixel edge pixels can differ), and filled
  triangles get the same winding fix, so vertex order is free.
- **One draw call per kind per frame**: pack the rows (`string.pack` chunks
  on lua55, an FFI float array on LuaJIT), `gfx.ssbo_write` once, call the
  draw once. Entries past `count` are ignored; `count` 0 skips everything,
  including the program build.
- Requires GL 4.3 like the rest of the GPU surface (the same
  `gfx.gpu_caps().compute` probe; the CPU batch call is the fallback twin).

`examples/gpu/dandelion.lua` is the walk-through: a particle system whose five
primitive kinds each land as ONE SSBO write + ONE draw call per frame, with
the CPU batch path drawing the identical staging rows for comparison.

The sprite batch has a GPU twin too — `gfx.gpu_sspr_draw(ssbo, count, sx, sy,
sw, sh, dw, dh, flip_x, flip_y, tint, alpha)`, the rotation-0 shape of
`gfx.sspr_batch_buf`: the SSBO holds flat `(x, y)` pairs (the same layout
`gfx.buffer` uses), the source rect / flips / tint / alpha are per-call args,
and the whole field draws in one call. Rotation stays on the CPU path.

#### GPU Image Binding

Compute shaders can read and write engine textures in place (image
load/store — the `rlBindImageTexture` path):

```lua
gfx.image_bind("feedback", 0, "read_write")  -- unit 0, GL_READ_WRITE
gfx.compute_dispatch(prog, groups, 1, 1)     -- shader: imageStore(img[0], ...)
gfx.image_unbind(0)
```

- `gfx.sheet_bind(unit, access?, format?)` — bind the root sprite sheet's
  texture to an image unit (0..7).
- `gfx.image_bind(name, unit, access?, format?)` — bind a named image's
  texture. Errors when no image is loaded under `name` — unlike `gfx.img`,
  which silently skips a missing image, a bind cannot silently leave the
  unit stale.
- `gfx.image_unbind(unit)` — unbind. Bindings persist until unbound or
  rebound (bind once, dispatch many times), and the engine's dispatch
  barriers make the writes visible to later draws (`gfx.spr` / `gfx.img`)
  and later dispatches with no Lua-side barrier.
- `access` is `"read"` (GL_READ_ONLY, the safe default) or `"read_write"`
  (the write path — GL's rlgl wrapper has no write-only mode).
- `format` is `"auto"` (default — the texture's own recorded format) or an
  uncompressed raylib pixel-format name (`grayscale`, `gray_alpha`, `r5g6b5`,
  `r8g8b8`, `r5g5b5a1`, `r4g4b4a4`, `r8g8b8a8`, `r32`, `r32g32b32`,
  `r32g32b32a32`, `r16`, `r16g16b16`, `r16g16b16a16`). The shader's image
  declaration must match: `layout(rgba8, binding = 0) uniform image2D u_img;`
  binds against `r8g8b8a8`. Compressed formats have no image-unit mapping and
  are rejected.

Requires GL 4.3, like every other GPU call.

#### GPU Particles

A spawn-and-forget particle pool whose simulation runs in the vertex shader:
desktop GL 3.3+ everywhere (Windows, Linux, macOS), ONE instanced draw call
for the whole pool, and zero per-frame CPU or Lua work after spawn. Motion is
closed-form kinematics baked at spawn time — velocity, acceleration, and
analytically-solved linear drag — while size, rotation, a two-slot palette
color mix, and alpha lerp over the particle's life. On GL 4.3 builds the
compute layer adds up to 8 attractor force fields (`gpu_part_attractor`),
integrated on the GPU per frame and layered additively on top of the
closed-form base.

```lua
function _init()
  if gfx.gpu_caps().particles then
    gfx.gpu_part_init(8192)
  end
end

function _update(dt)
  -- emitters are plain Lua: batch a whole wave into ONE crossing
  local specs = {}
  for i = 1, 8 do
    specs[i] = {
      x = 160, y = 170,
      vx = (math.random() - 0.5) * 14, vy = -20 - math.random() * 26,
      drag = 0.6, life = 1.4 + math.random() * 0.8,
      size = 4, size_end = 0.5,
      color = 12, color_end = 4,   -- ORANGE -> BROWN over life
      alpha = 1, alpha_end = 0,
      shape = "disc",
    }
  end
  gfx.gpu_part_spawn(specs)
end

function _draw(dt)
  gfx.clear(gfx.COLOR_BLACK)
  gfx.gpu_part_draw()            -- one call, painter's order is yours
end
```

- `gfx.gpu_part_init(cap)` — sized pool (1..=100000). Draw cost scales with
  the cap, not the alive count: dead slots collapse in the shader. Re-init
  replaces the pool.
- `gfx.gpu_part_spawn(specs)` — one spec or an array of specs (see the spec
  field table in `meta/gfx.lua`); returns the count accepted. Full pool =
  ring overwrites the oldest slot; a batch larger than the cap errors.
- `gfx.gpu_part_count()` / `gfx.gpu_part_clear()` — alive count / kill all.
- `gfx.gpu_part_draw()` — the draw (and on GL 4.3 builds the attractor
  simulation step). Must be inside `_draw`.
- `gfx.gpu_part_attractor(x, y, strength, radius)` — signed strength
  (positive attracts, negative repels), radius 0 = infinite, linear falloff.
  Compute-only (errors name the backend otherwise), at most 8 fields.
- `gfx.gpu_part_attractor_clear()` — remove all fields.
- Shapes: `"square"` (rotates), `"disc"`, `"ring"` (`ring_w` px stroke),
  `"spark"` (stretched along the current velocity). Colors are palette slots
  resolved through the active palette like every other gfx draw.
- Motion must be expressible as `(vx, vy, ax, ay, drag)` at spawn time.
  Per-frame chunk wiggle stays in CPU systems like dandelion.lua — the
  `examples/gpu/dandelion_gpu` example shows the declarative-defs authoring
  layer over this API.

`gfx.gpu_caps().particles` is the gate: `false` on Android, web, and the
`gles` build (the calls raise catchable errors naming the backend — degrade
with dandelion.lua or `gfx.pxs`).

#### Clip (Scissor)

`gfx.clip_begin(x, y, w, h)` / `gfx.clip_end()` confine drawing to a rect
inside the game RT, in game pixels — the cheapest unblock for minimap panels,
dialog portraits, and scrolling boxes. Stack depth 1 (a second `begin` is a
catchable error naming the rule); the rect clamps to the RT bounds; an
unclosed clip closes automatically at frame end, so it can never leak into
the blit. The `systems/clip` example self-runs a pixel probe under
`USAGI_CLIP_SMOKE=1` (clipped half vs untouched half via `gfx.get_px`).

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `gfx.clip_begin` / `gfx.clip_end` | yes | yes | yes | yes | yes (GLES2/WebGL2 scissor) |

### `input`

Abstract input actions. Each action is a union over keyboard, gamepad buttons,
and the left analog stick; any connected gamepad fires every action, so the
Steam Deck's built-in pad and an external pad both work, and hot-swapping is
transparent. Touch input maps onto the same actions (see [Touch](#touch)).

- `input.pressed(action)` — true only the frame the action first went down. Use
  for one-shot actions (fire, jump, menu select).
- `input.held(action)` — true while the action is held. Use for movement,
  charging meters, "hold to skip" prompts.
- `input.released(action)` — true only the frame the action first went up. Use
  for charge-and-release mechanics (jump-on-release, slingshot pull-back).

| Action  | Keyboard        | Gamepad                                          |
| ------- | --------------- | ------------------------------------------------ |
| `LEFT`  | arrow left / A  | dpad left / left stick left                      |
| `RIGHT` | arrow right / D | dpad right / left stick right                    |
| `UP`    | arrow up / W    | dpad up / left stick up                          |
| `DOWN`  | arrow down / S  | dpad down / left stick down                      |
| `BTN1`  | Z / J           | south face (Xbox A, PS Cross, Switch B), LB      |
| `BTN2`  | X / K           | east face (Xbox B, PS Circle, Switch A), RB      |
| `BTN3`  | C / L           | north face (Xbox Y, PS Triangle, Switch X)       |
| `BTN4`  | V / U           | west face  (Xbox X, PS Square, Switch Y)         |
| `BTN5`  | Q / I           | left shoulder  (Xbox LB, PS L1, Switch L)        |
| `BTN6`  | E / O           | right shoulder (Xbox RB, PS R1, Switch R)        |
| `START` | Esc / BKSP      | start button (Xbox Menu, PS Options, Switch +)   |


**Why this layout?** This fork is PS1-controller inspired. LT - BTN7, RT - BTN8 may be added in the future.

`input.pressed` and `input.released` are edge-detected across keyboard, gamepad
buttons, and analog sticks. Tilting the stick past the deadzone fires a single
press the frame it crosses; releasing fires the frame it falls back inside.

#### Control Glyphs (Source-Aware)

For UI prompts that adapt to the device the player is using:

- `input.mapping_for(action)`: string label of the active source's primary
  binding for `action` (e.g. `"Z"` on keyboard, `"A"` on Xbox, `"Cross"` on
  PlayStation). Gamepad family is auto-detected. It honors any keymap remap the
  player has set via the pause menu's Configure Keys flow. Returns `nil` if
  `action` is unknown or the active source has no binding for it.
- `input.last_source()`: string `"keyboard"`, `"gamepad"`, or `"touch"`, the
  source that most recently fired any bound action. A held finger slot is the
  active source (the touch overlay draws its own glyphs, so `mapping_for`
  returns nil while touching). Switches only when a _bound_ input fires, so
  menu keys (Esc/Enter) and idle activity don't flip it.
- `input.SOURCE_KEYBOARD`, `input.SOURCE_GAMEPAD`, `input.SOURCE_TOUCH`: the
  corresponding string constants for comparing against `last_source()`.

```lua
local btn = input.mapping_for(input.BTN1) or "?"
gfx.text("Press " .. btn .. " to jump", 10, 10, gfx.COLOR_WHITE)
```

#### Mouse

- `input.mouse()` — returns `x, y` for the cursor in game-space pixels (so the
  values line up with `gfx.*` coords regardless of window size or pixel-perfect
  scaling). When the cursor sits over the letterbox bars the values fall outside
  the play area, so a bounds check is the idiomatic way to detect "cursor is off
  the play area."
- `input.mouse_over()` — true when the cursor is over the drawn game area; false
  when it's outside the window or over the letterbox bars.
- `input.mouse_held(button)` — true while `button` is held.
- `input.mouse_pressed(button)` — true the frame `button` first went down.
- `input.mouse_released(button)` — true the frame `button` first went up.
- `input.mouse_scroll()` — per-frame vertical scroll delta. Match on
  `> 0` / `< 0` rather than `== 1` since trackpads emit fractional values.
- `input.MOUSE_LEFT`, `input.MOUSE_RIGHT`, `input.MOUSE_MIDDLE` — the supported
  buttons.
- `input.set_mouse_visible(visible)` — show or hide the OS cursor over the game
  window. Callable from `_init` to hide the cursor before the first frame draws.
- `input.mouse_visible()` — true when the OS cursor is currently shown.

#### Touch

Touch screens map onto the abstract actions. On Android and web builds the
engine can draw an on-screen button overlay (see `show_touch_controls` /
`touch_buttons` in [Configuration](#configuration) and
[ANDROID.md](ANDROID.md)); touches on those buttons fire the mapped actions
through the normal `input.pressed` / `held` / `released` API.

For raw touch reads (multi-touch, custom UI):

- `input.MAX_TOUCHES` — 8, the number of finger slots the engine tracks
  (raylib's `MAX_TOUCH_POINTS`); slots are 1-based.
- `input.touch_count()` — number of fingers currently down this frame.
- `input.touch(idx)` — `x, y` of the finger in slot `idx` in game-space
  pixels, or `nil, nil` when that slot is empty. Slots can gap:
  `input.touch(1)` and `input.touch(3)` may be live while
  `input.touch(2)` is `nil`, so loop `1..input.MAX_TOUCHES` and guard on
  the result rather than indexing by `touch_count()`.
- `input.touch_held(idx)` — true while that finger stays down.
- `input.touch_pressed(idx)` — true only on the frame the finger lands.
- `input.touch_released(idx)` — true only on the frame the finger lifts;
  `input.touch(idx)` still reports the finger's last position on that
  frame, so a release handler can act at the exact spot.

Finger slots are stable. The engine tracks fingers by their per-finger id
(raylib's `GetTouchPointId`), never by raylib's raw slot array, which
renumbers whenever a finger lifts — so a grabbed object keeps following
the finger that grabbed it. A new finger takes the lowest free slot; a
slot frees on the frame after its release, so it never flips from one
finger to another mid-frame. Indices outside `1..input.MAX_TOUCHES`
(including `0`) read as no touch (`nil` / `false`), the same way an
unknown action reads false, and on non-touch devices (desktop) every
touch read simply reports none without erroring. Taps that start and end
between two frames are missed; that is inherent to per-frame sampling.

#### Direct Keyboard (If You Really Need It)

For dev hotkeys (toggling debug overlays, screenshotting, F-key shortcuts) and
for keyboard-and-mouse-only games, you can read raw keyboard state by key:

- `input.key_pressed(key)` — true the frame `key` first went down.
- `input.key_held(key)` — true while `key` is held.
- `input.key_released(key)` — true the frame `key` first went up.

```lua
if usagi.IS_DEV and input.key_pressed(input.KEY_F1) then
  State.show_debug = not State.show_debug
end
```

**Use sparingly for gameplay.** These bypass the action/keymap system on
purpose, meaning they don't honor the player's pause-menu key remaps and they
don't fire from a gamepad. Anything a player should be able to remap, or that a
controller player needs to reach, belongs on `input.held` / `input.pressed` /
`input.released` with an abstract action.

Available constants (all `input.KEY_*`): letters `A`–`Z`, digits `0`–`9`,
function keys `F1`–`F12`, `SPACE`, `ENTER`, `ESCAPE`, `TAB`, `BACKSPACE`,
`DELETE`, arrows, modifiers, and punctuation. Numpad and the navigation cluster
aren't exposed.

Raw gamepad reads (analog sticks, triggers, individual face buttons by index)
are intentionally not exposed. The abstract `input.held(input.BTN1)` family
covers gamepad input; if you need finer-grained control than that, you've likely
outgrown Usagi. Fork the engine or use Love2D!

### `sfx`

- `sfx.play(name)` — play `sfx/<name>.wav`. Unknown names silently no-op. Each
  sfx has a pool of 8 voices that overlap; the 9th simultaneous play steals the
  oldest.
- `sfx.play_ex(name, volume, pitch, pan)` — fire-and-forget with per-call
  params. Useful for varied one-shot effects without needing to commit extra
  `.wav` files. All three params required:
  - `volume` (number) — `0..1` multiplier on the pause-menu sfx volume. Clamped.
  - `pitch` (number) — pitch multiplier. `1.0` is identity, `0.5` is an octave
    down, `2.0` is an octave up. Useful with `math.random` for varied footsteps
    from a single .wav.
  - `pan` (number) — stereo pan, `-1..1`. `-1` left, `0` center, `1` right.
    Clamped.
- `sfx.stop(name)` — stop every playing voice of `name`. Unknown or idle names
  silently no-op.
- `sfx.stop_all()` — stop every voice of every loaded sfx.
- `sfx.is_playing(name)` — `true` if any voice of `name` is currently playing,
  `false` for unknown or idle names.

### `music`

Background music streamed from disk (or the fused bundle). Only one track plays
at a time; calling `play`, `loop`, or `play_ex` while another is playing stops
the old one first.

- `music.play(name)` — play `music/<name>.<ext>` once and stop at the end.
- `music.loop(name)` — play and loop forever.
- `music.stop()` — stop whatever's playing. No-op if nothing is.
- `music.play_ex(name, volume, pitch, pan, loop)` — play with explicit initial
  params. `loop` is a boolean. The other params follow `sfx.play_ex`. The chosen
  volume / pitch / pan become the initial values that subsequent `music.mutate`
  calls modulate from.
- `music.mutate(volume, pitch, pan)` — modulate the **currently playing**
  track's params in place. Replace semantics: each call sets the absolute
  values, no stacking. Use this for ducking music under dialogue, pitch-warping
  during hitstun, and fade-outs on death. Track values in your own game state if
  you want to tween.

All four play / loop / stop / play_ex calls are callable from `_init`, so a
title track can start the moment the window opens.

Recognized extensions: `.ogg`, `.mp3`, `.wav`, `.flac`. **OGG is recommended for
music as they're small and cross-platform.**

The file stem is the name; `music/intro.ogg` is `music.play("intro")`. Music
lives in a separate directory from sfx because the formats and lifetimes differ
— sfx is loaded fully into memory and one-shotted, music is streamed.

#### Audio buses

Every sound passes through a bus before it reaches the speaker:
`final = call volume x master (the player's volume setting) x bus`. Two buses
exist, `"sfx"` and `"music"`, and every value clamps to `0..1`.

```lua
audio.bus_volume("music", 0.6)            -- direct set, audible immediately
audio.bus("music")                        -- read-back
audio.duck("music", 0.25, 0.6)            -- linear ramp toward 0.25, then hold
audio.mute("sfx") / audio.unmute("sfx")   -- mute remembers the prior level
audio.buses()                             -- { sfx = n, music = n }
```

- **A duck ramps and holds.** It restarts from the current level when a new
  duck replaces it; a zero-second duck lands immediately. A hand
  `bus_volume` set cancels that bus's duck — an intentional override.
- **Mute persists** until `unmute`, which restores the pre-mute level
  (1.0 when there was none). Muting twice keeps the first memory, so
  mute/mute/unmute restores honestly.
- **Composition with the track modulator**: `music.mutate` is a per-track
  game volume that plain `music.play` resets; the bus is above that layer
  and survives it — duck the music bus, and every current and future track
  is ducked.
- The sfx bus multiplies at play time (sounds are short); the music bus
  re-applies live so a ramp is audible while it moves. Ramps tick with
  real (wall-clock) dt, like `effect.transition` — slow-mo does not stretch
  them.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `audio.*` | yes | yes | yes | yes | yes |

### `util`

Drop-in math and geometry helpers. Pure Lua, no engine state, available as a
global `util` table.

Functions taking shaped tables (vectors `{x, y}`, rects `{x, y, w, h}`, circles
`{x, y, r}`) check their args and raise an error pointing at _your_ call site
when a field is missing.

**Scalar math:**

- `util.clamp(v, lo, hi)` — clamps `v` into `[lo, hi]`.
- `util.sign(v)` — returns `-1`, `0`, or `1`. Lua doesn't have this built-in.
- `util.round(v)` — half-up rounding to nearest integer. Pixel-snap world
  positions on draw to keep sprites crisp.
- `util.approach(current, target, max_delta)` — moves `current` toward `target`
  by at most `max_delta`. Pass a delta scaled by `dt` for frame-rate
  independence.
- `util.lerp(a, b, t)` — linear interpolation; `t = 0` → `a`, `t = 1` → `b`,
  values outside `[0, 1]` extrapolate.
- `util.wrap(v, lo, hi)` — wraps `v` into `[lo, hi)`. Cycle-safe for negatives.
- `util.flash(t, hz)` — boolean from time, toggles `hz` times per second.
- `util.remap(v, start_a, end_a, start_b, end_b)` — maps `v` from
  `[start_a, end_a]` to `[start_b, end_b]`.

**Vectors:** all take `{x, y}` tables and are pure (inputs never mutated).

- `util.vec_normalize(v)` — returns a new unit-length `{x, y}`. Zero in → zero
  out (no divide-by-zero).
- `util.vec_dist(a, b)` — straight-line distance between points.
- `util.vec_dist_sq(a, b)` — squared distance. Skips the sqrt for "is X closer
  than Y?" hot loops; compare against `r * r`.
- `util.vec_from_angle(angle, len)` — `angle` in radians, `len` the magnitude
  (optional, default 1). Returns an `{x, y}` vector. Pair with
  `math.atan(dy, dx)` to convert a direction into a velocity.

**Geometry overlap:** table args are points `{x, y}`, rects `{x, y, w, h}`
(top-left origin), and circles `{x, y, r}` (center + radius). All return a
boolean.

- `util.point_in_rect(p, r)` — half-open `[x, x+w)` on each axis: top/left edges
  count as inside, bottom/right as outside.
- `util.point_in_circ(p, c)` — boundary counts as outside (matches
  `circ_overlap`).
- `util.rect_overlap(a, b)` — AABB test; edge-adjacent rects don't overlap.
- `util.circ_overlap(a, b)` — tangent circles don't overlap.
- `util.circ_rect_overlap(c, r)` — closest-point method.

**Easing:** all take `a, b, progress` params and are pure (inputs never
mutated). `a` is the starting point, `b` is the point you want to end up in,
`progress` is the time progress of the animation (between 0 and 1). `progress`
is never clamped.

- `util.ease.sine_in(a, b, progress)` — sine ease-in.
- `util.ease.sine_out(a, b, progress)` — sine ease-out.
- `util.ease.sine_in_out(a, b, progress)` — sine ease-in-out.
- `util.ease.circ_in(a, b, progress)` — circular ease-in.
- `util.ease.circ_out(a, b, progress)` — circular ease-out.
- `util.ease.circ_in_out(a, b, progress)` — circular ease-in-out.
- `util.ease.expo_in(a, b, progress)` — exponential ease-in.
- `util.ease.expo_out(a, b, progress)` — exponential ease-out.
- `util.ease.expo_in_out(a, b, progress)` — exponential ease-in-out.

### `usagi`

Engine-level info and persistence.

- `usagi.GAME_W`, `usagi.GAME_H` — game render dimensions (320, 180).
- `usagi.SPRITE_SIZE` — side length, in pixels, of one cell in `sprites.png`
  (default 16, set via the `sprite_size` config). Use it for tile-grid math
  instead of hardcoding 16.
- `usagi.PLATFORM` — `"web"`, `"macos"`, `"linux"`, `"windows"`, `"android"`.
- `usagi.IS_DEV` — `true` when running under `usagi dev`; `false` under
  `usagi run` and inside exported binaries. Useful for gating debug overlays,
  dev menus, verbose logging:

  ```lua
  if usagi.IS_DEV then
    gfx.text("debug", 0, 0, gfx.COLOR_GREEN)
  end
  ```

- `usagi.IS_RELEASE` — the inverse of `usagi.IS_DEV`.
- `usagi.elapsed` — wall-clock seconds since the session started, updated once
  per frame before `_update`. Frame-stable. Survives [Reset](#reset); track your
  own counter from `_init` if you need a per-run timer.
- `usagi.measure_text(text)` — returns `width, height` in pixels for `text`
  rendered in the active font. Pure utility (no rendering); callable from any
  callback.
- `usagi.menu_item(label, callback)` — register a pause-menu item (up to 3).
  Registering a label that already exists replaces that entry's callback and
  keeps its position, so top-level registration is idempotent across live
  reloads. The callback returning `true` keeps the menu open.
- `usagi.clear_menu_items()` — remove all registered items.
- `usagi.toggle_fullscreen()` — flips fullscreen, returns the new state as bool.
- `usagi.is_fullscreen()` — current fullscreen state.
- `usagi.quit()` — end the session. On web it is a no-op visually (the browser
  owns the page lifecycle).
- `usagi.save(t)` — serialize a Lua table as JSON and persist it. Saves are
  per-game (namespaced by the `game_id` config) so games made with usagi don't
  clobber each other.
- `usagi.load()` — return the previously saved table, or `nil` on first run.

  ```lua
  -- usagi.conf: name = My Game / game_id = com.you.mygame

  function _init()
    State = usagi.load() or { score = 0, best = 0 }
  end

  function _update(dt)
    -- ... gameplay updates State.score, State.best ...
    usagi.save(State)  -- call whenever you want to persist
  end
  ```

  Save data is one JSON file. Nest your own structure inside it (settings,
  unlocks, run state). There are no slots at the engine level.

  Where saves live:
  - Linux: `~/.local/share/<game_id>/save.json`
  - macOS: `~/Library/Application Support/<game_id>/save.json`
  - Windows: `%APPDATA%\<game_id>\save.json`
  - Web: `localStorage`, key `usagi.save.<game_id>`
  - Android: the app's private storage, no permissions needed

  `game_id` is a reverse-DNS string like `com.brettmakesgames.snake`. It's
  required for save / load but optional for games that never persist anything.

  Native writes are atomic, so a crash mid-write leaves the previous save
  intact. JSON values must be representable: tables, strings, numbers,
  booleans, nil. Functions, userdata, NaN, and circular tables raise an error.

  **Table keys must be either all strings (a map) or a dense `1..n` integer
  array.** If you want a map indexed by integers, stringify the keys; if you
  want a list, fill `1..n`.

### Save Slots

`usagi.save(t, slot)` / `usagi.load(slot)` write and read NAMED slots
beside the base save: `save.json` stays the slotless base, a slot writes
`save-<slot>.json` next to it (web: `usagi.save.<game_id>.<slot>` under
localStorage). Slot names match `[a-z0-9_-]{1,32}` — lowercase letters,
digits, `_`, `-`; a bad slot is a catchable error naming the rule.

```lua
usagi.save(state, "autosave")
local auto = usagi.load("autosave")
local slots = usagi.save_slots()     -- sorted; the base save never appears
usagi.save_delete("autosave")        -- nil-safe; nil deletes the base save
```

Slotless calls (`usagi.save(t)` / `usagi.load()`) behave exactly as before
— existing games see zero change. Slot round-trips share the base save's
shape rules (JSON tables only). The SaveInspector tool inspects the base
save; a slot picker is the recorded follow-up.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `usagi.save(t, slot?)` / `usagi.load(slot?)` / `usagi.save_slots()` / `usagi.save_delete(slot?)` | yes | yes | yes | yes | yes |

### Loading Game Data: JSON and Text

Drop arbitrary game data (levels, dialog, tunable configs) under a `data/`
directory at your project root. `usagi export` bundles the whole tree, so the
same paths resolve identically in dev and in exported builds.

- `usagi.read_json(path)` — reads `data/<path>` as JSON and returns a Lua table.
  JSON arrays come back as 1-indexed Lua arrays; JSON objects come back as
  tables with string keys. Errors loudly on malformed JSON, missing file, or
  non-UTF-8 bytes.
- `usagi.read_text(path)` — reads `data/<path>` as a UTF-8 string. Use for
  hand-rolled formats: CSV grids, dialog scripts, anything you want to parse
  yourself in Lua.

Paths are forward-slash relative to `data/`. Nested subdirs are fine.
Backslashes, absolute paths, and `..` segments are rejected at the vfs boundary
so a malicious or buggy path can't escape `data/`.

```lua
-- usagi.conf: name = Tile Demo

-- Read at the top of the chunk so live reload picks up edits to the JSON.
local levels = usagi.read_json("levels.json")
local intro  = usagi.read_text("dialog/intro.txt")

function _draw(_dt)
  gfx.clear(gfx.COLOR_BLACK)
  gfx.text(intro, 4, 4, gfx.COLOR_WHITE)
  -- ... iterate `levels` ...
end
```

Live reload: any save to a file under `data/` triggers the same script re-run
that a `.lua` save does. State globals (capitalized vars set in `_init`) are
preserved across reloads; if you want a true reset, press F5. Bundled builds
have no filesystem to watch, so live reload is a dev-only convenience; exported
games read once from the bundle.

For CSV, use `read_text` + Lua splitting (see `examples/systems/level_from_csv/`).

### Encoding a Lua Table as JSON

`usagi.to_json(t)` returns a pretty-printed JSON string for any Lua table. It
shares the validator with `usagi.save`, so the same shape rules apply.

Useful when you want JSON without going through the save file: in-game devtools
overlays, structured stdout logs, ad-hoc state inspection, or feeding data into
another tool. Pair with `usagi.read_json` if you ever want to round-trip; reach
for `usagi.dump` instead when you want a forgiving pretty-print that tolerates
cycles and mixed-key tables.

```lua
local payload = { score = 200, run = { seed = 42, deaths = 1 } }
print(usagi.to_json(payload))
-- {
--   "score": 200,
--   "run": { "seed": 42, "deaths": 1 }
-- }
```

### Writing Game Data (dev-only)

`usagi.write_json(path, t)` and `usagi.write_text(path, s)` are the write-side
counterparts of the readers above: same forward-slash paths under `data/`, same
`..` / backslash / absolute-path refusal, missing parent dirs created, and the
JSON writer shares its shape validator with `usagi.save` / `usagi.to_json` — so
`usagi.read_json(path)` reads back exactly what `usagi.write_json(path, t)`
wrote.

```lua
-- A tool-level save: the level editor's SAVE writes the level straight into
-- the file the game demo loads.
usagi.write_json("level_test.json", State.level)

-- Plain text works too.
usagi.write_text("notes/ideas.txt", "jump feels floaty\ncoins too sparse")
```

Writes are **dev-only by construction**, not by flag: they ride the disk-backed
vfs, and every other backend refuses them. Bundled and web builds have no
project dir to write into, so a shipped game always errors here — loudly, at
the call site. The intended users are dev tools that run beside your project
(the built-in level editor, generators, one-off import scripts). For player
data — settings, run state, unlocks — use `usagi.save`, which works on every
target through the save-slot system.

One live-reload consequence to know: writing under `data/` triggers the same
reload a manual file save does (the running session re-execs the entry chunk
without `_init`, so your `State` globals survive — see [Writing
Reload-Friendly Scripts](#writing-reload-friendly-scripts)). The editor's save
story leans on exactly this: save, keep editing, and the game demo picks up
the new bytes on its next run.

### Effects: Hitstop, Screen Shake, Flash, Slow-mo

The `effect.*` module gives you four engine-level juice primitives. Each is a
single call from anywhere in `_init` / `_update` / `_draw`; the engine decays
them once per frame and threads them into the right point in the update / render
loop, so you don't have to plumb shake offsets through your draws or gate
`_update` on a freeze flag.

```lua
effect.hitstop(0.06)                     -- freeze _update for 60 ms
effect.screen_shake(0.3, 4)              -- shake 0.3 s, up to 4 game pixels
effect.flash(0.1, gfx.COLOR_WHITE)       -- white flash, fades over 100 ms
effect.slow_mo(1.5, 0.3)                 -- 1.5 s at 30% speed
```

- **`effect.hitstop(time)`** skips the call to `_update` for `time` seconds.
  `_draw` still runs so the world stays on screen.
- **`effect.screen_shake(time, intensity)`** offsets the RT-to-window blit.
  `intensity` is a max offset in _game pixels_ (try 2-6); the magnitude decays
  linearly to zero. Overlays drawn outside the world stay anchored.
- **`effect.flash(time, color)`** draws a full-screen overlay of palette `color`
  on top of `_draw`'s output. Alpha decays from opaque to transparent.
- **`effect.slow_mo(time, scale)`** multiplies the `dt` passed to `_update` by
  `scale`. The slow_mo timer itself counts down at real wall-clock, so the
  cinematic always ends on schedule.
- **`effect.stop()`** ends all currently running effects.

**Stacking.** Across all four, longer duration wins; for the magnitude
parameter, the latest call wins. Spam-calling is safe.

**Pause.** When the engine pause overlay is open, effect timers don't tick and
shake is suppressed under the "PAUSED" view, so nothing decays or rattles while
the game is held.

**Scene transitions.** `effect.transition(seconds, kind, color?, opts?)` covers
the screen (in-phase), holds it covered, then reveals it (out-phase) — the
classic scene switch without a pop. `seconds` is the per-phase duration (total
= `seconds * 2 + hold`); the transition plays at real time, so slow-mo never
stretches a switch. Kinds: `"fade"`, `"wipe_left"` (the cover enters from the
right edge moving left), `"wipe_right"`, `"wipe_up"` (enters from the bottom),
`"wipe_down"`, and `"iris"` (the screen closes to a circle). `opts` = `{ hold =
seconds (default 0), iris = { x, y } (default screen center) }`.

```lua
function _update(dt)
  if want_next_scene then
    want_next_scene = false
    effect.transition(0.5, "fade", gfx.COLOR_BLACK, { hold = 0.4 })
  end
  if effect.transition_covered() and not State.swapped then
    State.swapped = true
    switch_scene()               -- swap UNDER the covered window
  end
end
```

The overlay draws on the game RT in game pixels (captures and the post shader
see it; shake does not move it). A new call replaces the one in flight;
`effect.transition_cancel()` (mid-cover uncovers instantly), `effect.stop()`,
and F5 all clear it. Poll `effect.transition_covered()` — it is true only
during the hold window, exact to the frame.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `effect.transition*` | yes | yes | yes | yes | yes (shim renders every kind as a fade) |

### Timer: Callbacks on the Engine's Frame Loop

`timer.*` schedules Lua callbacks in *game time* — the engine pumps the
scheduler before `_update` each frame with the same scaled `dt` your game
receives, so timers slow down under `effect.slow_mo` and freeze under
`effect.hitstop` and the pause menu, exactly like your `_update` code. No
accumulator bookkeeping, no per-game pump call.

```lua
local id = timer.after(2.0, function()
  State.boss_phase = 2
end)
timer.every(0.5, function() spawn_wave() end, { count = 4 })  -- 4 waves, then removes itself
timer.every(1.0, function() blink = not blink end, { immediate = true })
timer.cancel(id)                                              -- nil-safe, idempotent
```

- **`timer.after(sec, fn)`** fires `fn` once, `sec` game-seconds from now.
  `sec = 0` fires on the next tick. Returns the timer id.
- **`timer.after_frames(n, fn)`** fires once after `n` engine ticks — frames,
  or fixed steps when `fixed_update` is configured (see "Fixed timestep").
- **`timer.every(sec, fn, opts?)`** repeats every `sec` seconds. `opts.count`
  stops after n fires (the timer removes itself); `opts.immediate` also fires
  once right now, at registration (not counted against `count`). `sec` must
  be > 0.
- **`timer.cancel(id)`** cancels a pending timer — nil-safe and idempotent,
  legal from inside any callback, including the cancelled timer's own.
- **`timer.clear()`** drops every pending timer.
- **`timer.pause_all()` / `timer.resume_all()`** gate firing for game-level
  pauses (cutscene hold, shop screen). Timers registered while paused are not
  paused. Engine-level pauses (pause menu, hitstop) already freeze the
  scheduler — this is for your own gating.
- **`timer.count()`** returns the pending count (debug/testing aid).

**Live reload.** Pending timers survive a save (the scheduler keeps its state
across reloads); callbacks may go stale — they close over the chunk that
registered them. Re-register per-session timers in `_init` (it runs on boot
and F5 only) and keep cross-frame flags in a `State` global. F5 resets
everything.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `timer.*` | yes | yes | yes | yes | yes |

### Tween: Value Animation on the Frame Loop

`tween.*` animates numeric fields of any table in *game time* — the engine
ticks it right after `timer` and before `_update` with the same scaled `dt`,
so tweens slow under `effect.slow_mo` and freeze under hitstop and the pause
menu. Eases are `util.ease` function names (sine/circ/expo in, out, in_out) —
zero new easing math, and editing an ease in `util.lua` applies to in-flight
tweens on the next save because eases resolve by name every tick.

```lua
tween.to(player, "x", { to = 320, time = 0.8, ease = "sine_in_out" })
tween.to(panel, { "y", "alpha" }, { to = { 40, 1 }, time = 0.3 })
local id = tween.to(sfx_vol, { to = 0, time = 1.0, on_done = stop_music })
tween.stop(id)             -- nil-safe, idempotent; on_done does not fire
tween.stop_all(panel)      -- stop every tween on one target
tween.count(panel)         -- live count for a target (debug)
```

- **`tween.to(target, fields, opts)`** animates one field (`fields` is a
  string, `opts.to` a number) or several (an array of names, `opts.to` an
  array of numbers in the same order). `opts.time` (game seconds) is
  required; `opts.ease` defaults to `"sine_out"` and is validated once at
  call time — an unknown name errors there, never per frame. Returns the
  tween id.
- **Last-wins.** A later `tween.to` on the same field takes it over from the
  earlier tween — which keeps driving its other fields. A tween whose every
  field is taken over removes itself.
- **`on_done`** fires once after the values land on normal completion (not
  after `stop`, a full takeover, or F5). Same stale-callback caveat as
  `timer` across live reload; re-arm per-session tweens in `_init`.
- The start values are captured at call time. State survives live reload;
  F5 resets everything.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `tween.*` | yes | yes | yes | yes | yes |

### Anim: Sprite-Clip Machines on the Frame Loop

`anim.*` is the sprite animation helper every non-trivial game ends up
hand-rolling over `gfx.spr` indices: named clips, per-clip fps, looping,
one-shot completion hooks. Machines are plain tables — `usagi.dump` prints
them and they satisfy the save-shape rules — advanced in *game time* by the
engine's seam right after `tween` (same scaled `dt`, so animations follow
slow-mo and freeze under hitstop), or advanced by hand per machine.

```lua
State.player_anim = anim.new_machine({
  idle = { frames = { 1, 2, 3, 4 }, fps = 6, loop = true },
  walk = { frames = { 10, 11, 12, 11 }, fps = 10, loop = true },
  boom = { frames = { 20, 21, 22 }, fps = 14, loop = false,
           on_complete = "despawn" },   -- State key, not a closure
})
anim.auto(State.player_anim)            -- optional: the seam ticks it
anim.play(State.player_anim, "walk")    -- (re)start at frame 1
anim.update(State.player_anim, dt)      -- advance manually instead
gfx.spr(anim.frame(State.player_anim), x, y)
anim.done(State.player_anim)            -- true after a non-looping clip ends
anim.halt(State.player_anim)            -- stop seam ticking
```

- **`anim.new_machine(defs)`** builds the machine. Clips need `frames` (a
  dense array of `gfx.spr` indices) and `fps` (> 0); `loop` defaults to
  false; `on_complete` is a STRING KEY resolved against the machine's owner
  table at fire time — reload-safe and dump-friendly. A missing key errors
  naming it.
- **`anim.play(m, name, owner?)`** starts (or restarts) a clip at its first
  frame and clears `done`. `owner` (typically your `State`) is where
  `on_complete` keys resolve; it sticks on the machine for later plays.
- **`anim.auto(m)` / `anim.halt(m)`** register / unregister the machine with
  the seam. The registry holds weak references: machines dropped from game
  state stop being ticked without an explicit `halt`. `auto` is idempotent.
- **`anim.update(m, dt)`** advances manually — both patterns work side by
  side (see `examples/sprites/anim/`). `anim.frame(m)` returns the current
  `gfx.spr` index (nil when nothing plays; a finished one-shot holds its
  last index). Restart only when the clip actually changes — calling
  `play` every frame would freeze the cycle at frame 1.
- Machines live in game state, so playback position survives live reload;
  F5 resets everything.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `anim.*` | yes | yes | yes | yes | yes |

### Camera: World-to-Screen View State

`camera.*` is one integer offset in game pixels: world content drawn at
`(x, y)` appears on screen at `(x - camera.x, y - camera.y)`. The engine
applies the offset as a single modelview translation for the whole frame, so
sprites, shapes, text, draw buffers, and gpu particles all move together with
no per-call math — there is nothing to opt into per draw. The offset is
always integer-valued (`camera.set` floors), which keeps the pixel grid
intact while still allowing smooth sub-pixel follow state.

```lua
-- _init: follow the player with a deadzone and frame-rate-independent lerp
camera.follow(State.player, { deadzone = { w = 40, h = 30 }, lerp = 0.2 })
camera.bounds(0, 0, 480, 300)  -- keep the view inside the world

-- _update: the follow tick runs on the engine frame loop, before _update
State.player.x = State.player.x + vx * dt  -- just move the target table

-- _draw: draw the world at world coords; HUD at screen coords
gfx.spr(1, State.player.x, State.player.y)
gfx.text("score", 4, 4, gfx.COLOR_WHITE)
```

Key behaviors:

- **`camera.follow(target, opts?)`** tracks a table with numeric `x`/`y`
  fields. The deadzone box sits around the view center: a target inside it
  moves the view not at all; the overshoot outside it is what moves the view,
  closed by `lerp` (fraction per 60Hz-frame, re-exponentiated for the real
  dt — equal under `fixed_update`, so the feel is frame-rate independent).
  The first tick snaps the view center onto the target instead of lerping
  across the world; `opts.instant = true` snaps immediately. The follow
  state lives in a Lua table, so live reload edits the feel like any other
  script state. `camera.follow(nil)` stops; the view stays put.
- **`camera.set` / `camera.push` / `camera.pop`** are the direct surface.
  `set` takes `(x, y)` or `{ x = n, y = n }`. `push` opens a nested view
  from the current offset (portal and minimap insets); `set` inside the
  nested scope moves only the nested view; `pop` restores. Popping nothing
  is a catchable error.
- **`camera.bounds(x, y, w, h)`** clamps the view rect (the game resolution
  in world pixels) inside a world region; a world smaller than the view
  centers instead of jittering. Bounds constrain the follow, not hand
  placement via `camera.set`.
- **`camera.screen_to_world(sx, sy)` / `camera.world_to_screen(wx, wy)`**
  convert for mouse picking (two returns each). Input stays in screen
  pixels — conversion is explicit, never implicit.
- **Composition rules**: `effect.screen_shake` moves the blit, so shake
  composes on top of any camera (camera translates inside the RT, shake
  offsets the RT-to-screen copy). `gfx.clip_begin` scissors in RT pixels and
  is unaffected by the camera — clip a panel, push a camera, draw the
  inset world, pop, unclip. `gfx.get_px` reads the finished RT, so pixel
  probes see camera-translated content, which is exactly what a smoke test
  wants. F5 resets the camera to the identity view with the fresh run.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `camera.*` | yes | yes | yes | yes | yes |

### Rng: Seeded Streams for Reproducible Runs

`rng.*` is the reproducibility layer over randomness: `math.random` stays the
engine's auto-seeded global (untouched), and each `rng.new(seed)` is its own
xoshiro128** stream you can pin to a seed, save, and replay — same seed, same
sequence, on every platform and both Lua flavors.

```lua
local r = rng.new(1234)            -- fixed seed: identical run every time
local roll = r:int(1, 6)           -- inclusive integer
local loot = r:pick(State.drops)   -- random element of a dense array (nil if empty)
r:shuffle(State.deck)              -- in-place Fisher-Yates, returns the table
local x, y = r:next(), r:next()    -- floats in [0, 1)
State.bookmark = r:state()         -- freeze the stream (opaque string)
r:set_state(State.bookmark)        -- rewind: the same draws happen again
```

- **`rng.new(seed?)`** returns a stream. `seed` is a 32-bit integer; nil
  seeds from `os.time()`. One seed expands through splitmix32 into the
  four state words, so neighboring seeds give unrelated streams.
- **`r:state()` / `r:set_state(s)`** is the replay seam — save at a run's
  start (or a boss room's) and restore for bit-identical replays. A
  malformed string is a catchable error naming the rule; the all-zero
  state is refused (it is the one stuck state of the generator).
- **Streams are plain data** (four numeric fields, no closures): keep them
  in game state, they survive live reload and dump/save cleanly.
- **`math.random` is never touched**: the stream never reseeds or draws
  from it, so your seeded gameplay and the engine's unseeded FX stay
  independent.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `rng.*` | yes | yes | yes | yes | yes |

### Tile: Boolean Solidity Grids

`tile.*` is the flat-map collision layer: a grid of boolean-solid tiles with
tile-space and pixel-space queries plus a DDA raycast for line of sight.
Pull-based — a map costs nothing per frame unless you call into it — and it
renders nothing (draw your own debug view).

```lua
local m = tile.new(16, 16, 20, 11)   -- tile px, grid cols x rows
tile.from_grid(m, grid)              -- flat row-major array, cols*rows long
tile.set_solid(m, 3, 2, false)       -- carve a door (default true)
if tile.solid_at(m, player.x, player.y) then ... end
for _, hit in ipairs(tile.query_rect(m, { x, y, w, h })) do ... end
local wall = tile.raycast(m, x0, y0, x1, y1)  -- first solid { tx, ty } or nil
```

- **Out of bounds reads as solid** — walls at the edges by default, so a
  movement bug stops at the map rim instead of falling into the void. A
  map with a deliberate open rim sets its border tiles false explicitly.
- **Half-open tiles**: tile (tx, ty) owns `[tx*w, (tx+1)*w)` — a point
  exactly on a gridline belongs to the tile on its positive side, and
  `query_rect` / `raycast` agree with `solid_at` on that rule.
- **`tile.raycast`** is Amanatides & Woo voxel traversal: the first solid
  tile `{ tx, ty }`, or nil. A start inside a solid tile returns
  immediately; an exact corner crossing checks both adjacent tiles
  (x-side first), so a diagonal squeeze between two solid corners reads
  as blocked.
- **Maps are plain data** (numbers + one flat boolean array, no
  closures): keep them in game state, they survive live reload. No
  coupling to `SPRITE_SIZE` — tile size is whatever the map says. Per-tile
  cost and one-way platforms are recorded follow-ups, not in v1.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `tile.*` | yes | yes | yes | yes | yes |

### Spatial: Uniform-Grid Broad Phase

`spatial.*` is the broad phase games with hundreds of movers need before
all-pairs overlap checks get expensive: bullet-hell bullet sweeps, enemy
awareness radii, the collision pass in a physics loop. Pull-based by
design — a grid costs nothing per frame unless you call it.

```lua
local grid = spatial.new(32, 32)          -- cell size; recreate per scene
spatial.insert(grid, enemy_id, x, y, 8, 8)
spatial.move(grid, enemy_id, x, y)        -- O(cells touched)
for _, id in ipairs(spatial.query_rect(grid, { x = px, y = py, w = 24, h = 24 })) do
  -- refine the actual overlap here (util.rect_overlap / circ_rect_overlap)
end
```

- **`query_rect` / `query_circle` return candidates, not collisions** — a
  dense array of ids with no duplicates, unrefined. Refine with
  `util.rect_overlap` / `util.circ_overlap` in the caller. A wide query
  covering a cell returns every body in that cell; that is the broad-phase
  contract, not a bug.
- **Circle bodies bucket by their bounding square**; queries return them
  without a distance check.
- **`id` is any non-nil Lua value** (entity reference or integer) — store
  entity tables, get entity tables back.
- Grids are plain data you own: keep them in game state (they survive live
  reload), recreate per scene, no engine reset needed. Out-of-bounds
  coordinates are legal (the signed grid has no fixed world bounds).

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `spatial.*` | yes | yes | yes | yes | yes |

### Nav: A* Pathfinding over a Cost Grid

`nav.*` is the other half of the enemy-AI pair: `spatial` answers "what is
near me", `nav` answers "how do I get there". A* over a small cost grid
with a binary-heap open set — pull-based like `spatial`: it costs nothing
per frame until you call it, and calling it per decision tick is affordable
(pixel-art grids are small; the recorded v1 decision is static costs plus
re-pathing, not a dynamic-cost update API).

```lua
local g = nav.grid(20, 15)                 -- cols x rows, every tile cost 1
nav.set_cost(g, 5, 3, math.huge)           -- wall
nav.set_cost(g, 6, 3, 3.0)                 -- mud: walkable, expensive
local path = nav.path(g, { x = 1, y = 1 }, { x = 10, y = 8 })
for i, tile in ipairs(path or {}) do       -- { x, y } tiles, start to goal
  -- steer the actor toward tile centers; smooth the polyline if you like
end
```

- **Tile coords are 1-based** `{ x = col, y = row }` (fractional values
  floor). Costs default to 1; `math.huge` blocks a tile; any finite number
  > 0 is legal — keep costs >= 1 for provable optimality (the octile
  heuristic assumes it; cheaper tiles still path, just near-optimally).
- **`nav.path(g, from, to, opts?)`** returns the dense array of tiles from
  start to goal inclusive, or `nil` when unreachable (walled off, or a
  blocked / out-of-bounds endpoint). Entering a tile costs 1 straight /
  sqrt(2) diagonal times the tile's cost. A self-path short-circuits to
  the one-tile array.
- **8-dir by default, no corner cutting.** `opts.diagonal = false` for
  4-dir; `opts.reject_diagonal_corners = false` lets a diagonal squeeze
  between two walls (both orthogonal neighbors open by default — walls
  stay walls, never hole-punched by a diagonal).
- **The budget guard.** `opts.limit` (default 2000) caps node expansions;
  exceeding it raises an error naming the limit instead of stalling the
  frame — a bad call (goal in a sealed vault, typo'd coords) fails loudly
  and immediately.
- **Path smoothing is left to games**: the returned tile polyline is the
  honest A* result; string-pull or line-of-sight shortcuts are a game-side
  pass over it.
- Grids are plain data you own: keep them in game state (they survive
  live reload), recreate per map, `nav.cost` reads back for debug views.
  A* scratch state lives on the grid and resets per call — repeated
  `nav.path` calls do not grow memory.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `nav.*` | yes | yes | yes | yes | yes |

### Physics: Arcade Stepping on the Frame Loop

`physics.*` generalizes the hand-rolled solver every mover demo ends up
writing (see `examples/input/mouse_physics/`): gravity, positional
push-out on the minimum-translation axis, and bounce/friction response —
auto-ticked on the engine's seam right after `anim`, with the same scaled
dt your game receives. Slow-mo slows bodies, hitstop and the pause menu
freeze them. No rigid-body kitchen sink: no joints, no sleeping, no CCD,
no mass — arcade rules.

```lua
local world = physics.new({ gravity_y = 300 })
local floor = physics.body(world, "rect", { x = 0, y = 200, w = 320, h = 20 },
                           { static = true, layer = "world" })
local ball = physics.body(world, "circle", { x = 40, y = 20, r = 6 },
                          { bounciness = 0.8, layer = "ball" })
ball.vx = 120                       -- plain data; integration reads it as-is
-- each frame, after the seam has stepped:
for _, hit in ipairs(physics.collisions(world, ball)) do
  if hit.ny < 0 then on_ground = true end
end
```

- **Shapes follow the util/spatial dialect exactly**: rects are
  `{ x, y, w, h }` (top-left + size), circles `{ x, y, r }` (center +
  radius). Body tables double as spatial queries and util overlap args.
- **Fixed step.** Each world accumulates scaled dt and simulates in
  world.fixed (default 1/60) slices, so behavior is frame-rate
  independent. When the project sets `fixed_update`, the seam passes the
  fixed step directly and the accumulator becomes a pass-through — one
  accumulator, not two (see "Fixed timestep").
- **Resolution.** Broad phase through the world's own `spatial` grid
  (query per dynamic body), `util.*_overlap` as the narrow-phase gate,
  then positional push-out (minimum-translation axis; two dynamic bodies
  split the push half/half and each responds off the other — no mass, no
  momentum) plus velocity response: the normal component reflects times
  `bounciness`, the tangential component scales by `1 - friction`.
  Positional passes repeat up to 8 iterations, then best-effort rest — a
  pathological wedge may rest slightly overlapping; that is the documented
  cap, not a bug.
- **Layers and masks.** Strings; contact allowed iff `other.layer` is in
  `body.mask` when mask is an array of names, and `nil` mask = all layers.
  The rule reads the SELF body's mask only — mask both ways to isolate a
  pair. Only dynamic bodies initiate contacts, so only they accumulate
  reports.
- **`physics.collisions(world, body)`** returns this step's contacts as a
  dense array of `{ other = body, nx = .., ny = .. }` (the push direction
  on that body), copied out, cleared at the start of the next step —
  read it after the tick, never cache it.
- **Plain data, explicit teardown.** Worlds live in a plain array (not a
  weak table: determinism beats GC elegance — worlds are few) and
  `physics.destroy(world)` removes its bodies from the spatial grid and
  the world from the tick. `world.paused = true` freezes one world at the
  seam; a manual `physics.step(world)` is an explicit request and runs
  even while paused. Worlds survive live reload; F5 resets everything.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `physics.*` | yes | yes | yes | yes | yes |

### ECS: The Engine-Shipped `evolved` Global

The engine ships an ECS — [evolved.lua](https://github.com/BlackMATov/evolved.lua)
v1.13.0 by Matvey Cherevko (MIT, vendored unmodified at `runtime/evolved.lua`,
docs/0107). Entities are ids; components (fragments) are ids carrying values;
systems are builder-built entities with include/exclude filters and an
execute callback; `evolved.process(system)` steps them. Pull-based and
game-owned: the engine never ticks the world — you call it from your
`_update`.

```lua
local pos_x, pos_y, vel_x, vel_y = evolved.id(4)

local movers = evolved.builder()
    :include(pos_x, pos_y, vel_x, vel_y)
    :build()

local integrate = evolved.builder()
    :query(movers)
    :execute(function(chunk, entities, count)
        local px = chunk:components(pos_x)
        local vx = chunk:components(vel_x)
        for i = 1, count do px[i] = px[i] + vx[i] end
    end)
    :build()

function _init()
  for i = 1, 10 do
    evolved.spawn { [pos_x] = i, [vel_x] = 20 }
  end
end

function _update(dt)
  evolved.process(integrate)  -- your loop, your order
end
```

- **Why**: the ImpactJS study (docs/0105/0106) showed every ported game
  rebuilds its object spine by hand; shipping the vocabulary removes that
  friction (docs/0107 supersedes the old "games bring their own" boundary).
- **The ImpactJS shim runs on it** (`examples/impactjs/`) — the OOP-to-ECS
  translation table lives in 0107.
- **Fragments are hooks too**: builders take `:on_set`/`:on_remove`
  callbacks; queries support include/exclude/variant filters; chunks store
  components in SoA arrays, so a system step reads flat arrays.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `evolved.*` | yes | yes | yes | yes | yes |

### Draw Queue: Layers, Z, and Y-Sort

`draw.*` solves the most hand-rolled pattern in top-down games: draw order.
Queue descriptors (plain tables, no closures) from `_update` or `_draw`,
flush once per frame in `_draw`: entries sort by declared layer order, then
`z`, then `y` (the y-sort), then insertion order, and draw through the
engine's normal immediate calls — same-call batches still batch.

```lua
draw.layers("floor", "world", "fx", "ui")   -- once, in _init

draw.queue({ img = "player", x = p.x, y = p.y, layer = "world" })
draw.queue({ img = "tree", x = t.x, y = t.y, layer = "world" })
draw.queue({ img = "shadow", x = p.x, y = p.y, layer = "floor" })
draw.queue({ kind = "custom", key = "draw_aura", owner = State,
             layer = "fx", z = 5 })

draw.flush()   -- in _draw, after all queues
```

- **Descriptor kinds**: `img`, `spr`, `rect_fill` (`{ x, y, w, h }` + `color`),
  `circ_fill` (`{ x, y, r }` + `color`), `text`, and `custom`. Unknown or
  ambiguous kinds error at the queue site, not mid-draw.
- **Custom entries** resolve `owner[key](entry)` at flush — keys, not
  closures (dump-safe, reload-safe). `owner` defaults to the globals, so a
  bare `key` resolves `State.draw_aura` when `State` is a global.
- **Every entry takes `layer`** (required when more than one layer is
  declared), optional `z` (default 0), and optional `y` (sort override;
  img/spr entries sort by their draw y automatically).
- **Entries are consumed by flush** (per-frame queue by design).
  `draw.clear()` / `draw.clear(layer)` drop queued entries; `draw.count()`
  counts them (debug).
- **Queue-point rule when `fixed_update` is set**: `_update` runs N times
  per rendered frame, so queue from `_draw` (once per frame) or rely on
  flush consuming the queue.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `draw.*` | yes | yes | yes | yes | yes |

### Preload: Hitch-Free Loading Screens

`preload.*` spreads data/ reads across frames. Files load synchronously
anyway; the spread is what removes the hitch — one path per step keeps each
frame cheap while a progress bar draws.

```lua
State.loader = preload.new({ "levels/01.json", "dialog/intro.txt" })

function _update(dt)
  if preload.step(State.loader) == "done" then   -- budget arg optional
    State.scene = "title"
  end
end

function _draw()
  gfx.rect_fill(0, 100, usagi.GAME_W * preload.progress(State.loader), 4,
    gfx.COLOR_GREEN)
end
```

- **Results land in `loader.results` keyed by path** — JSON decodes to a
  table, text to a string (exactly `usagi.read_json` / `read_text`
  semantics, VFS rules included).
- **Read errors never throw mid-loading-screen**: they land in
  `loader.errors[path]`; `step` keeps going and errors count as resolved
  (the bar reaches the end). Check `loader.errors` after done.
- `preload.step(loader, budget)` tunes the per-call budget; step after
  done is a no-op. A live reload re-runs the chunk that created the
  loader — guard creation with a `State` flag for per-session loaders.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `preload.*` | yes | yes | yes | yes | yes |

### I18n: Locale String Tables

`i18n.*` keeps user-facing strings in JSON files under `data/` with a
fallback chain (load order) and `{{var}}` interpolation — the pattern
`examples/ui/localization/` demonstrates by hand, as an API.

```lua
i18n.load({ en = "strings/en.json", es = "strings/es.json" })
i18n.locale("es")
gfx.text(i18n.t("menu.start"), 10, 10, gfx.COLOR_WHITE)
gfx.text(i18n.t("hud.score", { points = 120 }), 10, 20, gfx.COLOR_WHITE)
```

- **Fallback chain is load order**: the current locale first, then earlier
  loads. Missing keys render as `[key]` — visible and greppable, never
  blank.
- **Dot paths** walk nested tables (`{ menu = { start = "..." } }`).
- **`{{name}}` interpolation** renders any value error-free (tostring for
  non-strings); a missing var stays visible as `{{name}}`.
- **Locale files ride live reload**: the chunk that called `load` re-runs
  on save, so edited strings refresh without F5.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `i18n.*` | yes | yes | yes | yes | yes |

### Render Targets (Advanced)

`gfx.target_*` draws into named offscreen buffers and blits them back into
the frame at any size — the minimap / portal / "draw the world twice" family.
Up to 8 concurrent targets; POINT filter by default (pixel art stays crisp),
`filter = "linear"` opt-in for post-style buffers.

```lua
-- _init: queue the targets (created next frame; the engine owns the GL handle)
gfx.target_new("minimap", 64, 64)
gfx.target_new("portal", 96, 96, { filter = "linear" })

-- _draw: draw into a target at its own resolution...
gfx.target_begin("minimap")
gfx.clear(gfx.COLOR_BLACK)
gfx.rect_fill(0, 0, 64, 64, gfx.COLOR_DARK_BLUE)
gfx.circ_fill(32, 32, 4, gfx.COLOR_YELLOW)
gfx.target_end()

-- ...then blit it into the frame (native size, or stretched by the draw)
gfx.target_draw("minimap", 250, 20)
```

Locked behavior:

- **Targets are separate buffers.** The camera does not follow into a
  target (`BeginTextureMode` resets the modelview): draw in TARGET pixels.
  `camera.push/pop` + targets compose for in-target world views.
- **The switch is a flush round-trip, not nesting.** `target_end` returns
  to the parent (the main RT at the bottom); a target open while another
  begins is a catchable error; unclosed targets reset at frame end — an
  unclosed target can never eat a frame.
- **`gfx.clip_begin` + targets compose** (the clip scissors the blit), and
  clip state force-ends on a switch (a scissor rect in the old RT's pixels
  must not survive into the new one).
- **Creation defers one frame** (the engine owns `&mut rl`, the same
  discipline as shader loads): `target_begin` on an uncreated name is a
  catchable error that says so. Re-creating a name replaces it.
- **`gfx.target_px`** reads a pixel back (GPU→CPU copy per call — a debug
  tool, not a per-pixel loop; the TTL cache is the recorded follow-up).
- All platforms with render textures (GL/GLES/WebGL2 — every backend the
  fork ships) support targets; the compute-gated paths are unrelated.

| | Windows | macOS | Linux | Android | web |
| --- | --- | --- | --- | --- | --- |
| `gfx.target_*` | yes | yes | yes | yes | yes |
| `gfx.sprite_shader_*` | yes | yes | yes | yes | yes |

### Shader Chains (Advanced)

`gfx.shader_chain` runs up to 4 full-screen post passes IN ORDER at blit
time, over ping-ponged intermediates at the game resolution. The chain and
`gfx.shader_set` are mutually exclusive — the last call wins; `nil` returns
to the single-shader semantics.

```lua
gfx.shader_chain({ "crt", "bloom", "grade" })  -- applied in order at blit
gfx.shader_chain(nil)                          -- back to shader_set semantics
gfx.shader_uniform("crt", "u_time", t)         -- per-pass uniform routing
gfx.shader_uniform("u_time", t)                -- the active shader / pass
```

- **Uniform routing is per pass.** The 3-arg `shader_uniform(pass, name,
  value)` sends a uniform to the named chain pass; the 2-arg form feeds
  the active shader. Uniforms a pass does not declare are silent no-ops
  (the standing rule).
- **Each pass resolves its `_es` variants independently** — the platform
  fallback applies per pass, so mixing a GLES2-safe pass with a desktop
  one works.
- **Costs one intermediate per pass** (created lazily at the game
  resolution, reused across frames) and capped at 4 passes — a longer list
  errors naming the cap. The six-uniform light cap and bloom-4K costs
  documented in `docs/0100-gpu-improvements.md` apply verbatim.
- **Shake and the view transform compose with the FINAL blit**, unchanged
  from the single-pass path: the chain rewrites the RT contents, the blit
  still owns placement.
- Live reload rebuilds the whole chain on any pass's source change,
  preserving each pass's cached uniforms.

### Sprite Shaders (Advanced)

While `shader_set`/`shader_chain` rewrite the WHOLE frame at blit time,
`gfx.sprite_shader_*` scopes a shader to specific draws at emit time — one
effect on one enemy, a dissolve on a boss, nothing else touched. Loading
defers one frame (like `target_new`); the scope persists across frames and
survives target switches; F5 clears the scope (the pool keeps the shaders).

```lua
gfx.sprite_shader_load("wave")                   -- queued; ready next frame
gfx.sprite_shader_set("wave")                    -- scope begins (persists)
gfx.spr(1, 40, 40)                               -- drawn through "wave"
gfx.sprite_shader_uniform("u_time", t)           -- against the ACTIVE scope
gfx.sprite_shader_uniform("wave", "u_time", t)   -- by name (additive form)
gfx.sprite_shader_set(nil)                       -- scope ends
gfx.sprite_shader_active()                       -- read-back: "wave" or nil
```

- **Files and uniforms follow the post-shader conventions**: `shaders/<name>.fs`
  with the `_es` platform fallback, optional `.vs`; name your sampler
  `texture0` and declare `uniform mat4 mvp` if you transform vertices (the
  engine's batch sets it per flush when present).
- **The scope is exactly the draws between set and clear** — the vb fast
  path, immediate sprite calls, shapes, and text all render through the
  scope's program. Consecutive same-shader draws stay batched; the only
  extra cost is the flush at the scope's bind/unbind points.
- **Composes with everything landed**: draw inside targets (the scope
  survives the switch), ride the draw queue (set before flush, clear
  after), uniforms animate per frame like the post shaders.

### Palette Themes

The palette is the engine's color spine: every `gfx` color argument is a slot
index resolved against the active palette, and `palette.png` sets the slots at
boot. `gfx.palette_*` makes that spine runtime-swappable — the theme feature:

```lua
gfx.palette_define("night", { 0x0d0d1a, 0x1a1a3e, ... })  -- slot 1..n RGBs
gfx.palette_use("night")   -- whole palette swaps 1:1 by slot
gfx.palette_reset()        -- back to the boot palette
gfx.palette_active()       -- "night" or nil
gfx.palette_colors()       -- read-back: { "#0d0d1a", ... } (editor pickers)
```

- **1:1 by index, never renamed**: slot 9 is "slot 9" in every theme. A theme
  is a dense 1..n color array (`0xRRGGBB` integers or `"#rgb"`/`"#rrggbb"`
  strings); re-defining a name replaces it. Keep themes the same length as
  the boot palette for a true 1:1 swap — a shorter theme leaves its past-end
  slots at the old RGBs.
- **Art follows the theme**: on `palette_use` the sprite sheet and every
  named image re-bake — each pixel resolves to its palette slot and re-emits
  the new palette's color there — so plain `gfx.spr`/`gfx.img` draws show the
  new theme with no per-theme branches in your draw code. Off-palette pixels
  and fully transparent pixels pass through. The CPU mirrors re-bake with the
  textures, so `get_spr_px` stays truthful.
- **Call it from `_init` or `_update`, never `_draw`** (catchable error):
  the switch rewrites the textures the current frame is still reading.
- **Composes with swaps**: `gfx.spr_swapped` remaps slots; the theme colors
  them. The recolor cache clears per switch and rebuilds against the new
  palette.
- **Engine UI is pinned**: the pause menu and overlays render through the
  built-in Pico-8 palette, so a theme cannot break menu legibility.
- **F5 wipes the registry** and re-bakes back to base, so a fresh run starts
  from the boot palette state.

### Shaders (Advanced)

Post-process GLSL fragment shaders run as the final pass when the game's render
target is blitted to the window. Use them for CRT effects, palette swaps,
vignettes, color grading, and so on.

Captures have a known limitation (see below).

API:

- `gfx.shader_set("name")`: activate `shaders/<name>.fs` (and an optional
  `shaders/<name>.vs`).
- `gfx.shader_set(nil)`: clear the active shader.
- `gfx.shader_uniform("u_name", v)`: queue a uniform write. `v` may be a number
  (float) or a 2/3/4-length numeric table (vec2/vec3/vec4). Call this every
  frame inside `_update` or `_draw` for animated values.

```lua
function _init() gfx.shader_set("crt") end

function _draw(_dt)
  gfx.shader_uniform("u_time", usagi.elapsed)
  gfx.shader_uniform("u_resolution", { usagi.GAME_W, usagi.GAME_H })
  -- ... your normal gfx.* calls ...
end
```

**Cross-platform shader files.** Desktop GL targets compile GLSL `#version 330`.
GLES targets, the web build and the Linux ARM (Raspberry Pi) build, use GLSL ES
`#version 100` (WebGL 1 / GLES 2). Include two files alongside each other to
support both:

- `shaders/<name>.fs`: desktop, `#version 330`, `in`/`out`, `texture(...)`,
  custom `out vec4 finalColor`.
- `shaders/<name>_es.fs`: GLES, `#version 100`, `precision mediump float;`,
  `varying`, `texture2D(...)`, `gl_FragColor` output.

GLES targets prefer `_es.fs` and fall back to `.fs`; desktop GL is the reverse.
If only one is included, every platform that loads it runs that one, so ship the
`_es.fs` variant if you want Raspberry Pi and web support. See `examples/gpu/shader/`
for a runnable CRT effect plus a Game Boy palette swap with both variants.

**Live reload.** Saving the active shader's `.fs` or `.vs` file rebuilds it
in-place. Cached uniforms are replayed onto the new shader. Compile errors print
to the terminal and keep the previous shader live.

**Bundling.** `usagi export` walks `shaders/` and includes every `.fs` / `.vs`
in the bundle, so shaders work the same everywhere.

**Captures don't include the shader.** Screenshots and GIF recording read the
unshaded game render target, so post-process effects show up on screen but not
in the saved file. If you need the shader baked into a capture, use your OS's
screen recorder against the game window.

### Indexing

Sequence-style APIs (`gfx.spr`) are _1-based_ to match Lua conventions.
`gfx.spr(1, ...)` draws the top-left sprite.

Palette constants are 1-based too: `gfx.COLOR_BLACK` is `1`, `gfx.COLOR_RED` is
`9`. Pico-8's familiar `0..15` numbering is shifted up by one across the board
so slot indices double as Lua array indices. Slot `0` and any index above the
active palette's length render as a magenta sentinel.

### Randomness

Lua's `math.random` is available as-is. Lua auto-seeds its PRNG at startup, so
each run produces a fresh sequence. No engine call is needed before calling
`math.random()`.

```lua
local n = math.random(1, 100)   -- integer in [1, 100]
local f = math.random()         -- float in [0, 1)
```

If you want a deterministic sequence (replays, tests, repeatable level
generation) call stock Lua's `math.randomseed(n)` from `_init`.

### Coming from Pico-8?

Check out
[`./examples/shims/pico8`](https://github.com/rlyrvra/usagi/tree/feature/examples/shims/pico8)
to see how you can drop in a `pico8.lua`, `require "pico8"`, and have a lot of
the same functions as Pico-8.

The Pico-8 shim allows you to write code like in Pico-8:

```lua
-- check for input
if btn(0) then
  State.p.x = State.p.x - State.p.spd * dt
end

-- draw a sprite from sprites.png
spr(0, 20, 30)
```

Other Game Engines to Usagi Engine shims ship with the engine: the Love2D
shim (`examples/shims/loveify/` — the packed core + domain modules) is the
deepest one and is what `usagi loveify` packs (see
[Porting to Love2D](#porting-to-love2d)); the Pico-8 shim covers the
familiar drawing/input vocabulary.

### Console (Lua REPL)

Dev builds get a Lua REPL over the game's globals: **Ctrl+~** opens it, any
line runs exactly like game code (same globals, same `_ENV`), and everything
it prints lands in a 200-line scrollback. The game's `_update` pauses while
the console is open (same gate as the pause menu); `_draw` keeps running, so
the world stays visually alive behind the buffer, and typed keys are
swallowed before they reach Lua - nothing leaks into `_update` when the
console closes.

```lua
State.player.hp = 99          -- statement: mutates the live game state
State.player.hp               -- expression: prints `99`
/heal 99                      -- command: calls State["heal"]("99")
```

- **Expressions print their values** (the line is retried with `return`
  prepended); statements run bare and log `ok`. A bad line logs the error
  into the buffer - the console can never kill the session.
- **Commands are string keys, not closures** (reload-safe re-binding):
  `usagi.console_cmd("heal", "heal")` in your script means `/heal 99`
  resolves `State["heal"]` at invocation time and calls it with the argument
  string. A live reload re-binds for free because only the KEY was stored.
  Same name replaces in place.
- **`print` routes on dev builds**: every printed line still reaches stdout
  AND lands in the scrollback, so opening the console shows the session's
  recent history.
- The toggle key is `console_key` in `usagi.conf` (a `KEY_TABLE` name,
  default `KEY_BACKTICK`); Ctrl is fixed so a plain key never collides with
  game bindings. Typed input is lowercase in v1 (the input snapshot carries
  no shift state). Up/Down recall the submitted history.

## Shortcuts

- Press **~** (grave/tilde) to cycle the debug overlay: off -> FPS ->
  profiler -> off. The profiler shows the per-frame section times (update /
  draw / blit), the rolling 1s summary (avg / p50 / p99 / max), the emit
  counters (draw primitives, fast-path batches, GPU dispatches), the Lua
  heap, and the fixed-step readouts when `fixed_update` is set. Sampling
  follows the overlay - it needs no `USAGI_VERBOSE=1`.
- Press **Alt+Enter** to toggle borderless fullscreen. Persists and applies
  before the first frame on the next launch. The player owns this setting.
- Press **Esc**, **P**, or gamepad **Start** to pause. The same keys (plus
  **BTN2**) close the menu. While paused, `_update` is skipped but `_draw` still
  runs each frame, with the pause overlay rendered on top. Music pauses on menu
  open and resumes on close.
- Press **Shift+Esc** in dev mode to quit the game.
- Press **Ctrl+~** in dev mode to open the [console](#console-lua-repl): a Lua
  REPL over the game's globals (`console_key` in config renames the key; Ctrl
  is fixed so a plain key never collides with game bindings). While it is
  open the game's `_update` is paused, `_draw` keeps running behind the
  buffer, and typed input is swallowed before it reaches Lua. `print` lines
  land in the scrollback on dev builds. See [Console (Lua REPL)](#console-lua-repl).
- The engine keeps the last few seconds of gameplay (see `gif_length` in
  [Configuration](#configuration)) in memory at all times. Press **F9** or
  **Cmd/Ctrl + G** to write that buffer out as a GIF in your user Downloads dir.
  Upscaled 2x so they read well when embedded online. Rolling buffer: trigger
  the save after the cool moment, not before.
- Press **F8** or **Cmd/Ctrl + F** to save a PNG screenshot to the same
  Downloads bucket. Same 2x upscale, lossless, palette-exact.
- Press **Shift+M** to toggle audio mute. Settings live in the same per-game OS
  data dir as `save.json`; on web they're routed through `localStorage`, and on
  Android they live in the app's private storage.

## Writing Reload-Friendly Scripts

Live reload (the only term used here — you may see older texts say "hot
reload") re-runs your Lua on every save: user modules are cleared and the
main script re-executes, while `State` survives and `_init` does not run.
The engine keeps module tables' identity across reloads, so a class module
whose objects are already spawned picks up edited methods (see
[Reset](#reset)). These are the rules that make a script reload cleanly;
`usagi init` starts you out with them, and
`examples/systems/live_reload_demo/` demonstrates each one.

- **Mutable state goes in `State`.** One capitalized global, conventionally
  `State`, holding every counter, cache, flag, and entity list. `State =
  State or {}` and `State.x = State.x or default` let you add a field
  mid-session without pressing F5 — the idiom initializes where the field is
  used, so an old session grows the field on the next reload instead of
  losing it. Modules hold no mutable state: a module-local counter resets to
  zero on every save because the module chunk re-runs.
- **The top level of a file only declares things** — locals, functions,
  requires, data reads (`usagi.read_json` at the top of a chunk is the
  pattern). Actions go in `_init` or the callbacks. A `usagi.menu_item` call
  at the top level is fine: same-label registration replaces the entry
  instead of appending a duplicate. Starting a sound or spawning entities at
  the top level would repeat on every save.
- **Classes live in their own module.** The module table (its methods,
  constants, and metatable) keeps its identity across reloads, so objects
  created with `setmetatable(e, Enemy)` before a save call the edited
  methods after it. Class tables defined in the main script or held in other
  capitalized globals do NOT get this: their identity is whatever the last
  re-run created.
- **Store keys rather than closures in `State`.** A closure captured before
  a save keeps running the old code. Store the data (a scene name, a
  behavior key) and let the re-run code resolve it to a fresh function:
  `State.enemy_behaviour = "chase"` read against the module table each frame
  reloads cleanly; a stored `function() ... end` goes stale.
- **Constants** → file-scope `local` or module fields. Re-binding to the
  same value each reload is harmless.
- **Required modules** → either file-scope `local Foo = require("foo")`, or a
  capitalized global `Foo = require("foo")` if you want `Foo` reachable from
  every file without re-requiring.
- **A module may fill its own fields at runtime** (a config snapshot set by
  `M.refresh()`, a lazily built registry) as long as something re-derives
  them — a refresh call from a system, or a lazy `if not cache then ... end`
  on first use. Live reload removes runtime fields from the module table and
  rewires the re-run chunk's functions onto the live table, so the next
  refresh write is visible everywhere again. What a module must not do is
  treat a runtime field as its only copy of irreplaceable state: anything
  that cannot be re-derived belongs in `State` (see above).

General advice: if you want something to persist across the live reload, put it
into `State`. If you're tuning something and want to see it change
automatically, leave it inline.

The `.luarc.json` from `usagi init` enables the `lowercase-global` diagnostic to
catch the most common footgun: forgetting `local` and accidentally creating a
global named `score`, `timer`, etc.

## Reset

**Live reload** re-runs your Lua when you save. On the next frame the new
`_update` and `_draw` are live, your edits are applied, and the running game
keeps going:

- `State` and every global survive; `_init()` is **not** called.
- Module tables keep their identity: if a module returned a table before and
  returns a table again, the new fields are copied onto the old table, fields
  the new chunk no longer defines are removed, nested tables are replaced
  (not merged), and the old table adopts the new metatable. Objects whose
  metatable is a module — the standard `setmetatable(e, Enemy)` class style —
  call the edited methods. Modules that return something else (a function, a
  string) reload as they always did: the fresh value replaces the old one.
- The re-run chunk's functions are rewired onto that same old table before
  the merge, so a module that fills its own fields at runtime (an
  `M.refresh()`, `M.init()`-style snapshot, a lazily built registry) keeps writing the
  table every pre-save reference holds: one refresh call re-derives the
  runtime fields in place instead of leaking them into an orphaned copy
  (which showed up as permanent `nil` fields after a save). Fields nothing
  re-derives are still removed by the merge — that is what F5 is for.
- A save that doesn't compile is skipped entirely: no module is cleared, the
  previous callbacks keep running, and the overlay shows
  `reload skipped (compile)` with the error. Fix the file and the next save
  applies everything saved since the last good reload — including edits to
  other files saved while it was broken. An untouched broken file nothing
  requires never blocks a reload.
- `usagi.menu_item` with a label that already exists replaces that entry's
  callback and keeps its position, so top-level menu registration is
  idempotent across saves. A new label still appends.
- A runtime error during a reload still keeps the previous callbacks running
  and shows the error, same as before.

Press **F5** (or **Ctrl+R** / **Cmd+R**) for a hard reset — the full rebuild
when identity-keeping isn't what you want. The pause menu's
**Reset Game** item does the same thing. Reset re-runs `_init()` so anything you
build there starts from scratch, while leaving the rest of the session alone.

What a reset clears:

- `State` and any other globals you assign in `_init`, since `_init` re-runs.
  The module-identity stash is rebuilt with the VM, so a reset is a true
  from-scratch load.
- In-flight engine effects: `effect.flash`, `effect.screen_shake`,
  `effect.hitstop`, `effect.slow_mo`.
- `usagi.menu_item` registrations from Lua. Re-register them inside `_init` if
  you use them.

What a reset leaves alone:

- `usagi.elapsed` keeps counting from session start.
- Music and sfx currently playing. Stop them in `_init` if you want silence on
  reset.
- On-disk state: save data, pause-menu volumes, fullscreen setting, and keyboard
  / gamepad remaps.
- Loaded assets (`sprites.png`, sfx, music).
- Any Lua state outside `_init`.

You can also make use of `usagi.IS_DEV` to set up your `State` on a reset to
keep you within a given scene or setup you want to refine quickly.

## Examples

[View the examples in the fork.](https://github.com/rlyrvra/usagi/tree/feature/examples)

There are a variety of examples exercising the full Usagi API that you can
browse and adapt. Their source is all public domain, so do with them what you
want.

[Bomberfrog: Alpha](https://github.com/brettchalupa/bomberfrog/tree/alpha.1) is
a finished shoot-em-up made with Usagi that you can reference or use as a
starting point for your own game. It includes scene switching, dev-only
functionality, score tracking, and more.

[SokoWorld](https://github.com/brettchalupa/sokoworld) is a Sokoban puzzle game
made with Usagi with custom level parsing code, scene switching, and save data
tracking.

## Tools

`usagi tools [path]` opens a 1280×720 window with a tab bar for the available
tools. The path is optional; pass a project directory (or a `.lua` file) to load
its `sprites.png` and `sfx/` assets. Without a path the tools open with empty
state.

Switch tools via the tab buttons or with **1** (Jukebox), **2** (TilePicker),
**3** (SaveInspector), **4** (ColorPalette).

Jukebox and TilePicker live-reload their assets: drop a new WAV in `sfx/` or
save a new `sprites.png` and the tools pick it up on the next frame.

### Jukebox

Lists every `.wav` in `<project>/sfx/` and lets you audition them. Selected
sounds play automatically on selection change, so you can just arrow through the
list to hear each one.

- **up** / **down** or **W** / **S** to select.
- **space** or **enter** to replay the current selection.
- Click a name to select + play.

### TilePicker

Shows `<project>/sprites.png` with a 1-based grid overlay matching `gfx.spr`.
Click a tile to copy its index, or right-drag to grab a rectangle for `sspr`.

- **WASD**, hold **middle mouse** and drag, or hold **space** and drag with the
  left mouse to pan. **Q** / **E** or the **scroll wheel** to zoom. **0** resets
  the view.
- **R** toggles the grid and index overlay.
- **B** cycles the viewport background color.
- **Left click** a tile to copy its 1-based `spr` index.
- **Right click + drag** to select a tile-aligned rectangle and copy
  `sx,sy,sw,sh` ready to paste into `gfx.sspr(...)`.
- The header shows the current selection and the sheet pixel coords under the
  cursor.

### SaveInspector

Reads the project's `game_id` config and shows the current `save.json` contents
alongside the resolved file path.

- Save JSON is shown raw; the engine already pretty-prints it on write.
- **R** or the **Refresh** button rereads the file from disk.
- **Clear** deletes the save file. The next `usagi.load()` returns `nil`.
- **Open in File Manager** reveals the containing directory.

### ColorPalette

Shows swatches for each of the 16 default colors or your custom `palette.png`
with the ability to click to copy the Lua value to your clipboard.

### Bring Your Own Tools

Usagi doesn't include a sprite editor, sound effect generator, or music tracker.
You can find assets to use on [opengameart.org](https://opengameart.org/) and
[itch.io](https://itch.io) or make your own. Here are some tools worth checking
out that work well with Usagi:

- **Sprite Editors**:
  - [Aseprite](https://www.aseprite.org/): an excellent pixel art editor
  - [Piskel](https://www.piskelapp.com/): free, online sprite editor
- **Sound**:
  - [jsfxr](https://sfxr.me/): 8-bit sound effect generator; download WAVs
  - [1BITDRAGON](https://1bitdragon.com/): an easy-to-use music creation tool
- **Map Editors**:
  - [Tiled](https://www.mapeditor.org/): free and open source map editor with
    Lua export

## Export

`usagi export <path>` packages a game for distribution. Default output is every
platform plus a portable bundle:

```
$ usagi export examples/games/snake
$ tree export
export
├── snake-linux.zip          # Linux x86_64 fused exe
├── snake-linux-aarch64.zip  # Linux arm64 fused exe (Pi, ARM SBCs, ARM handhelds)
├── snake-macos.zip          # macOS universal (Apple Silicon + Intel) fused exe
├── snake-windows.zip        # Windows x86_64 fused exe
├── snake-web.zip            # web export: index.html + usagi.{js,wasm} + game.usagi
├── snake-android.apk        # Android app (when the runtime template is available)
└── snake.usagi              # portable bundle (usagi run snake.usagi)
```

Or pick one with `--target`:

```
$ usagi export examples/games/snake --target web
$ usagi export examples/games/snake --target windows
$ usagi export examples/games/snake --target android
$ usagi export examples/games/snake --target bundle
```

### macOS Notes

Exported `.app` bundles are unsigned, so the first launch is gated by
Gatekeeper: players right-click the app and choose Open. It's a one-time step per
download.

macOS may also prompt for microphone access on launch. That's the audio engine
initializing Core Audio, not usagi reading the mic (it never does). Players can
click Don't Allow and sound still works.

### Android

The Android export turns your game into a single installable `.apk` with no
Android SDK, NDK, or Java install required — Usagi downloads a small prebuilt
runtime package the first time and reuses it. Touch overlays, screen orientation,
versioning, Play Store signing, and troubleshooting all live in
[ANDROID.md](ANDROID.md).

### Cross-Platform Templates

Non-host platforms come from "runtime templates" published alongside each Usagi
release. The CLI fetches them on first use, caches them per-OS, and verifies
each archive against its `sha256` sidecar before extracting.

- **Cache**: Linux `~/.cache/usagi/templates/`, macOS
  `~/Library/Caches/com.usagiengine.usagi/templates/`, Windows
  `%LOCALAPPDATA%\usagiengine\usagi\cache\templates\`.
- **Inspect / wipe**: `usagi templates list`, `usagi templates clear`.
- **Force re-download**: `--no-cache`.
- **Mirror or fork**: set `USAGI_TEMPLATE_BASE` to override the default GitHub
  Releases base URL.

The host platform always works offline. First-time cross-platform export needs
network; subsequent runs are offline.

Override the template source explicitly:

- `--template-path PATH/TO/usagi-<ver>-<os>.{tar.gz|zip}` to point at a local
  archive. Skips verification and the cache.
- `--template-url https://example.com/usagi-...` to fetch from an arbitrary URL.
  Verification still runs (the URL must have a sibling `.sha256`).

### Building for Unsupported Platforms

Usagi publishes binaries for Linux x86_64, Linux aarch64, macOS universal (Apple
Silicon and Intel), Windows x86_64, and web (wasm). If you're on a platform
outside that set (FreeBSD, etc.) the official downloads won't work, but you can
build the engine from source and export games for yourself:

1. Grab the source for the release you want. Either clone the repo and
   `git checkout v<version>` or download the source archive from the
   [release page](https://github.com/rlyrvra/usagi/releases).
2. Build with `cargo build --release`. See
   [DEVELOPING.md](DEVELOPING.md#dependencies) for platform prerequisites
   (Windows in particular needs vcpkg + zlib).
3. Use the resulting binary at `target/release/usagi` to develop and export:

   ```sh
   target/release/usagi export path/to/game
   ```

On a host outside the published set, `usagi export` (default `--target all`)
also produces a host-fuse zip named `<slug>-<os>-<arch>.zip`. Use `--target
host` if you want only that zip without fetching the cross-platform templates.

The host zip only runs on the same OS/arch you built on; to ship to multiple
unsupported platforms, build the engine on each one.

### Web Shell

The web export ships a default HTML page that hosts the canvas. To use a custom
page, drop a `shell.html` next to your `main.lua` and `usagi export` picks it up
automatically. Override per-build with `--web-shell PATH`.

The default shell handles click-to-play (browsers gate audio until a user
gesture), bundle fetching, fullscreen, and a decode-worker capability probe.
Hosting with `Cross-Origin-Opener-Policy: same-origin` +
`Cross-Origin-Embedder-Policy: require-corp` enables the decode workers (see
[README_DEV.md](README_DEV.md#web-emscripten-constraints)); without the headers
the game still boots and runs, it just decodes assets on the main thread.

### Notes

- Native zips contain a single fused executable named after the project (the
  windows zip names it `<name>.exe`). The web zip is unzip-and-serve.
- `<name>` is the project directory name (or the script's stem for flat `.lua`
  files). `-o <path>` overrides the output location.
- Live-reload is disabled in exported artifacts; [Reset](#reset) still re-runs
  `_init()`.
- The fuse format is simple and additive: a magic footer at the end of the exe
  points back to an appended bundle. A `.usagi` file is the same bundle bytes
  without the footer; it runs on any platform via `usagi run`.

## Porting to Love2D

When a project outgrows Usagi (you want iOS, the full Love2D module
surface), the graduation path is the Love2D shim: `usagi loveify` (the
historical name of `usagi shim love2d`) scans your project and packs the
shim package INTO it. It is **non-invasive**: your game files are
read-only to the packer, and `main.lua` is never written.

```sh
usagi loveify path/to/your-game
# then add two lines to the TOP of main.lua:
#   require "lib.compat"
#   require "usagi_shim"
cd path/to/your-game && love .
```

The pack is **tree-shaken**: only the shim functions your project
actually calls get packed (plus the always-required core), so a game that
draws rects and reads buttons ships a shim measured in hundreds of lines,
not thousands. Every pack also lands:

- `usagi_shim/` — the packed package: `init.lua` (bootstrap), `core.lua`
  (the orchestrator: window/canvas/scale, palette, custom font, config,
  Love callback wiring), `domains/<name>.lua` (only the used API domains),
  and `manifest.json` (versions + sha256 per packed file).
- `lib/compat.lua` — the runtime compatibility layer (`math.atan2`,
  `compat.*` bit helpers, the `continue`/goto idioms; required first).
- `syntax_conversion.md` — the guide that replaced the old invasive
  rewrite: the exact Lua 5.5 → LuaJIT conversion for every syntax your
  project uses (compound assignments, `//`, bitwise operators,
  `<const>`, ...), with worked examples. Nothing is rewritten behind
  your back; you convert what the guide says, when you want.
- `conf.lua`, plus `font.png` (the bundled monogram) if your project has
  none — created, never overwritten.

Re-running is the **update path**: the manifest is checked first
(versions, and sha256 against your packed files). A shim you never
touched updates in place; a shim you DID touch is refused loudly — you
own your copy, so diff, merge, or delete the package yourself and
re-run (`--force` overrides). The packer never deletes anything.

To port into a copy instead of in place, copy the project first, then
pack the copy (the destination needs its own `main.lua` to receive the
require lines):

```sh
cp -r path/to/your-game path/to/your-game-love
usagi loveify path/to/your-game-love
cd path/to/your-game-love && love .
```

**What the shim covers:** the full registry (the draw primitives,
sprites/named images, render targets, pixel readback, input across
keyboard/gamepad/mouse/touch, saves + JSON, effects, `sfx`/`music`, and
the verbatim `tile`/`spatial`/`draw`/`preload`/`i18n` runtime ports) with
per-function semantic versions lives in
[`docs/0115-shim-love2d.md`](docs/0115-shim-love2d.md).

**Use cases the port unlocks:**

- iOS / Android, via [love-android](https://github.com/love2d/love-android)
  and [love-iOS](https://github.com/love2d/love-ios).
- Multiple sprite files.
- Render targets, and the rest of `love.graphics`.
- Steam / Steamworks integration via Love bindings.
- More than 3 action buttons, custom keymapping UI, etc.

**What's intentionally not carried over.** These are documented stubs in
the shim (they parse, load, and no-op) or absent by design; rebuild them
on Love's own terms in your fork:

- **Pause menu** (`usagi.menu_item` / `clear_menu_items`). The Lua calls
  are no-op stubs; no overlay renders.
- **Input remapping.** Roll your own remap UI on top of the shim's
  default bindings.
- **Live reload / Reset (F5), the FPS overlay, `usagi tools`,
  `usagi export`, `usagi font bake`.** Dev-loop features and Usagi CLI,
  not runtime APIs.

Web export with a loveified project is unverified. Love 11.5 doesn't ship
a web target. You'd run the port through
[love.js](https://github.com/Davidobot/love.js) or whatever the current
best fork is. Use `usagi export --target web` if web is the primary need.

**Shaders** (`gfx.shader_set` / `gfx.shader_uniform`) are real ports
against Love's shader API (a documented last-pass approximation for the
chain) — the 0115 registry is the source of truth for every family's
status.

The packed files are byte-identical copies of the canonical package under
[`examples/shims/loveify/`](examples/shims/loveify/); the update path
makes that diffable. Once you've ported, the package in your project is
yours — that's the intended outcome.

## Debugging

With live reload, the fastest debugging loop is usually `print`. Drop a `print`
into `_update` or `_draw` with the value you care about, save, and watch it tick
in the terminal while the game keeps running.

For tables, stock `print(my_table)` shows something like `table: 0x55a...` which
isn't useful. Use `usagi.dump(t)` to get a recursive pretty-print of any value:

```lua
print(usagi.dump(state))
```

Tables are recursed with sorted keys; arrays render in order; cycles show as
`<cycle>`; functions / userdata / threads show as placeholders. The result is a
string, so you can also draw it on screen during dev with `gfx.text`.

Other Lua tools worth knowing:

- `print(debug.traceback())` writes the current call stack to stdout.
- `assert(cond, msg)` raises an error when `cond` is falsy. A cheap way to guard
  invariants.
- `error(msg)` raises an error directly. In `usagi dev` it propagates to the
  in-game error overlay (the red screen with the traceback), so you can stop the
  world when state is clearly wrong.
- `pcall(fn, ...)` calls `fn` and returns `false, msg` instead of unwinding when
  it errors. Use it around code that might fail when the rest of the game should
  keep running.

A small amount of defensive programming pays off well in Lua. The language is
dynamic and silent: a typo turns a real value into `nil`, and you find out
several frames downstream when something unrelated tries to index that nil.
Asserting your assumptions, especially in `_init` and at function boundaries,
collapses that distance.

### Verbose Mode (`USAGI_VERBOSE=1`)

Set `USAGI_VERBOSE=1` in your shell to turn on two extra streams:

- **Startup snapshot.** A one-shot summary printed right after `_init`: build
  profile, platform, Lua GC params, resolution, sprite size, whether the pause
  menu / a custom palette / a custom font are in use, the script path, and Lua
  heap size after `_init`. Useful to paste into bug reports.
- **Per-second frame summary.** A rolling line emitted once per second with
  frame time stats (`avg / p50 / p99 / max` ms), the count of frames over the
  16.7 ms budget, and the current Lua heap in KB.

Raylib's own boot chatter and per-frame TEXTURE log are gated separately on
`USAGI_RAYLIB_VERBOSE=1`. Set both when you need everything:

```
USAGI_VERBOSE=1 USAGI_RAYLIB_VERBOSE=1 usagi dev path/to/game
```

Example output for a healthy 60 FPS game:

```
[usagi] -- startup snapshot --
[usagi] build release on linux
[usagi] gc inc pause=250 stepmul=200 stepsize=11200
[usagi] resolution 320x180 pixel-perfect=off sprite-size=16
[usagi] pause-menu=on palette=pico-8 font=bundled
[usagi] script=examples/basics/hello_usagi.lua lua-heap-after-init=80 KB
[usagi] -- end startup snapshot --
[usagi] frame avg 16.67ms (p50 16.67 / p99 16.67 / max 16.67); over-budget 0/61; lua heap 164 KB
```

`examples/perf/diagnostics` is purpose-built for this: short-lived table allocs in
`_update` with controls to scale the rate, plus a burst button.

Output is zero overhead when the env var is not set: the formatting macros
short-circuit before touching the format args.

Set `NO_COLOR=1` (any value, presence is what's checked) to suppress the ANSI
color escapes on `usagi`'s own log lines. Usagi follows the
[no-color.org](https://no-color.org) convention and also auto-disables color
when stdout/stderr isn't a terminal.

## Developing

- `just run` - run hello_usagi example
- `just ok` - run all checks
- `just fmt` - format Rust code
- `just serve-web` - build and serve the web build at <http://localhost:3535>
  (requires `emcc` on PATH; see
  [DEVELOPING.md](DEVELOPING.md#web-build-wasm32-unknown-emscripten-notes))

If you want to build, test, or contribute to the Usagi Engine itself:

- **[DEVELOPING.md](DEVELOPING.md)**: Guide on toolchains, dependencies, CI, and the release process.
- **[README_DEV.md](README_DEV.md)**: Technical specification, architecture, invariants, and future plans of the codebase.

## Reference and Inspiration

- Pico-8
- Pyxel
- Love2D
- Playdate SDK
- DragonRuby Game Toolkit (DRGTK)

## Engine Assets

[Download the Usagi Engine logo assets](https://chalupa.storageshare.net/s/Gp9Nzfy9dt7takH)
if you need them for any reason.

## Credits

Usagi is built with [Rust](https://rust-lang.org/).

**Zeafy-fork credits:**

- [Brett Chalupa](https://github.com/brettchalupa) — Author of the Usagi Engine.
- [Official Usagi Engine](https://github.com/brettchalupa/usagi) — Alignments
  from this fork come from the Official Usagi Engine.
- [dandelion.lua](github.com/spad4/dandelion) — A similar fork is being maintained here. [examples/dandelion](examples/gpu/dandelion.lua)
- [Usagi Engine Discord Community](https://usagiengine.com/discord) — Features
  and other helpful discussions are done here.

**Upstream credits:**

- **Raylib and the sola-raylib Rust bindings** — Usagi is powered by
  [Raylib](https://raylib.com), which does so much of the heavy lifting, from
  handling input to rendering to sound.

- **mlua** — the Rust bindings for Lua are essential for Usagi to work.

- **monogram-extended** — the bundled font used by `gfx.text` (when no custom
  font is dropped in) and by all engine UI overlays. 5×7 pixel font covering
  Basic Latin, Latin-1, Latin Extended-A, partial Greek, and partial Cyrillic.
  By [datagoblin](https://datagoblin.itch.io/monogram), released under Creative
  Commons Zero (CC0).

- **Silver** — used by the `examples/basics/custom_font` demo to showcase the custom
  font drop-in. A 5×9-ish pixel font with broad European + partial CJK coverage
  by Pop Works ([poppyworks.itch.io/silver](https://poppyworks.itch.io/silver)),
  licensed under
  [Creative Commons Attribution 4.0](https://creativecommons.org/licenses/by/4.0/).

- **evolved.lua** — the engine-shipped ECS (the `evolved` global), vendored
  unmodified at `runtime/evolved.lua`. Fast archetype ECS for Lua by
  [Matvey Cherevko (BlackMATov)](https://github.com/BlackMATov/evolved.lua),
  v1.13.0, MIT licensed (the full license text embeds in the vendored file
  as `evolved.__LICENSE`). Docs: `0107-ecs-evolved.md`.

- **FreeType** — used by `usagi font bake` to rasterize TTF/OTF outlines.
  Vendored and statically linked via the `freetype-rs` crate's `bundled`
  feature; no system install required at user-side. Licensed under the FreeType
  License (BSD-style).

The full list of every transitive Rust crate Usagi depends on, with each
license's text, lives at
[usagiengine.com/third-parties](https://usagiengine.com/third-parties) (also
bundled in every release archive as `THIRD_PARTY_LICENSES.md` next to the
binary).

## (Un)license

Usagi's source code is dedicated to the public domain. You can see the full
details in [UNLICENSE](./UNLICENSE).
