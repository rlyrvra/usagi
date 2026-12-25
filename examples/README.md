# Examples Index

One row per example: what it teaches, the APIs it exercises, and the level to
attempt it at. Run any of them from the repo root:

```
just example basics/shapes      # directory example
just example basics/easing      # loose-file example
just examples                   # the full sweep
```

`usagi dev <path>` works the same way. Categories are teach-first: read
`basics/` in order during your first hour; everything else is a shelf, not a
sequence. New examples land in the matching category — never at the root
(the root stays index-only, same rule as `docs/`). Categories that host
loose-file examples carry their own `sprites.png` copy so nothing depends on
a file one level up.

## Contents

- [android](#android) - [basics](#basics) - [input](#input) - [ui](#ui) -
  [sprites](#sprites) - [audio](#audio) - [systems](#systems) -
  [gpu](#gpu) - [perf](#perf) - [games](#games) - [impactjs](#impactjs) -
  [shims](#shims) -
  [parsers](#parsers)

## android

| Example | What it teaches | Key APIs | Level |
| --- | --- | --- | --- |
| `android/` | On-device conformance probe: pcall-drives every public API and reports PASS/FAIL per row, on screen and in the log. Extend it with one row per new API surface (the workflow-standards rule) | everything | dev tool |

## basics

First hour: read top to bottom.

| Example | What it teaches | Key APIs | Level |
| --- | --- | --- | --- |
| `hello_usagi.lua` | First run; the cross-frame `State` global pattern and what live reload does (and does not) preserve | `_init`, `_update`, `_draw` | starter |
| `shapes.lua` | Kitchen sink of every shape primitive | `gfx.rect_fill`, `gfx.circ_fill`, `gfx.line`, `gfx.tri` | starter |
| `usagi_shapes.lua` | Wireframe cube, starfield, rasterbar: math-heavy drawing | `gfx.*`, trig | medium |
| `spinning_tri.lua` | Rotating a triangle by hand: compute rotated vertices, no `_ex` rotation | `gfx.tri`, `gfx.tri_fill`, trig | starter |
| `text.lua` | Scaled and rotated text; extended-character coverage | `gfx.text`, `gfx.text_ex` | starter |
| `easing.lua` | Every easing function side by side | `util.ease`, `util.lerp` | starter |
| `effect.lua` | All four juice primitives with buttons mapped to each | `effect.hitstop`, `effect.screen_shake`, `effect.flash`, `effect.slow_mo` | starter |
| `util.lua` | Tiny shooter scene exercising the whole `util` library | `util.*` | easy |
| `operators/` | Compound assignment sugar and its line-start limits | `+=` preprocessor | starter |
| `multifile/` | Splitting a project across files with `require` | `require` | starter |
| `pixel_perfect.lua` | The `pixel_perfect` config and what changes visually | config | starter |
| `splash.lua` | The boot splash: the gate before the first frame, what runs (and does not) during it, the music-after-the-gate pattern | config (`splash`), `_init` vs `_update` timing | starter |
| `resolution/` | Nine `game_width`/`game_height` presets (c64, gameboy, p8, ...) | config | starter |
| `custom_font/` | Baking and loading a custom `font.png` (`usagi font bake`) | config, `gfx.text` | easy |
| `custom_sprite_size/` | Non-default `sprite_size` (32px grid) | config | easy |
| `palette_swap/` | Drop-in `palette.png` recoloring | `gfx.*_swapped` | easy |
| `demoscene.lua` | Wireframe cube, starfield, rasterbar: math-heavy drawing | `gfx.*`, trig | medium |

## input

| Example | What it teaches | Key APIs | Level |
| --- | --- | --- | --- |
| `input.lua` | Actions, held vs pressed, the basics | `input.pressed`, `input.down` | starter |
| `keyboard.lua` | Direct key capture (Esc/P/Enter) with the pause menu off | `input.key_pressed`, config | easy |
| `rumble/` | Gamepad vibration contract: graceful false without a pad or on unsupported platforms | `input.rumble`, `input.rumble_stop` | easy |
| `mouse/` | Custom cursor with a particle trail | `input.mouse_x/y`, `gfx.img` | easy |
| `mouse_ui/` | Click-vs-drag: one-shot button clicks, drag tracking | `input.mouse_pressed`, `input.mouse_held` | easy |
| `mouse_physics/` | Drag a box, push others: cascading AABB push-out | `input.mouse_*`, collision math | medium |
| `touch/` | Both touch APIs: raw finger slots and the virtual overlay | `input.touch`, `show_touch_controls` | easy |
| `input_test/` | Visual tester for actions, sticks, and the touch overlay | `input.*` | dev tool |

## ui

| Example | What it teaches | Key APIs | Level |
| --- | --- | --- | --- |
| `dialog/` | Typewriter dialog box | `gfx.text`, timers via dt | easy |
| `menu_item.lua` | Contextual pause-menu rows: register per scene, replace by label | `usagi.menu_item` | easy |
| `custom_menu.lua` | Hand-rolled menu with the built-in pause overlay disabled | config `pause_menu`, `gfx.*` | medium |
| `localization/` | String tables in JSON, language swap at runtime | `usagi.read_json` | easy |
| `i18n/` | The i18n subsystem: locale fallback chain, dot paths, {{var}} interpolation, live-reload refresh | `i18n.load`, `i18n.t` | easy |

## sprites

| Example | What it teaches | Key APIs | Level |
| --- | --- | --- | --- |
| `spr/` | Sprite-sheet indexing and animation basics | `gfx.spr`, `gfx.sspr` | starter |
| `multiple_sprites/` | Named images from `sprites/` and frame-by-frame animation | `gfx.img`, sheets | easy |
| `swapped_and_buttons/` | Palette-swapped draws plus the BTN4-6 image family in one grid | `gfx.spr_swapped`, `gfx.img_*` | easy |
| `palette_themes/` | Whole-palette theme swaps: day/sunset/night/matrix cycle, the sheet re-bakes on the switch | `gfx.palette_*` | easy |
| `px.lua` | Reading pixels back: screen and sprite-sheet probes | `gfx.get_px`, `gfx.get_spr_px` | easy |
| `anim/` | The anim subsystem: clip machines, 4-direction walker, one-shot explosion with an owner-keyed on_complete, auto vs manual ticking | `anim.new_machine`, `anim.play`, `anim.frame` | easy |

## audio

| Example | What it teaches | Key APIs | Level |
| --- | --- | --- | --- |
| `sound/` | Sound-effect playback, random pitch variation | `sfx.play` | starter |
| `music/` | Track playback and per-track modulation (duck while held) | `music.play`, `music.mutate` | easy |
| `buses/` | Bus levels: independent sfx/music buses, linear duck ramps that hold, mute/unmute persistence, live meters + the smoke probe | `audio.bus_volume`, `audio.duck`, `audio.mute` | easy |

## systems

| Example | What it teaches | Key APIs | Level |
| --- | --- | --- | --- |
| `save/` | Persistence across runs, the save shape rules | `usagi.save`, `usagi.load` | starter |
| `save_slots/` | Named slots beside the base save: save/load/delete per slot, slot listing | `usagi.save(t, slot)`, `usagi.save_slots` | easy |
| `rng.lua` | The auto-seeded PRNG: reroll a scene deterministically | `math.random` | starter |
| `to_json.lua` | Serializing tables to JSON strings | `usagi.to_json` | easy |
| `level_from_csv/` | Loading a tile grid from CSV with two `gmatch` loops | `usagi.read_text` | easy |
| `level_from_json/` | Loading tile grids from JSON; dev/bundle read parity | `usagi.read_json` | easy |
| `preload/` | The preload subsystem: per-frame load budget, progress bar, captured read errors | `preload.new`, `preload.step` | easy |
| `scene_switching/` | Scene tables with `init`/`update`/`draw`/`close` | `require`, structure | easy |
| `live_reload_demo/` | The reload seam end to end: module identity, rewired closures, what survives a save | `require`, reload rules | medium |
| `timer/` | The timer subsystem: one-shots, frame counters, count-limited repeats, pause gating, slow-mo coupling | `timer.after`, `timer.every` | easy |
| `fixed_step/` | The `fixed_update` config: opt-in fixed timestep — step clock vs wall clock, steps/second, the `_draw(dt, alpha)` interpolation, the 5-step cap | `fixed_update`, `timer.after`, `effect.slow_mo` | easy |
| `tween/` | The tween subsystem: single/multi-field tweens, ease-name gallery, last-wins takeover, on_done | `tween.to`, `tween.stop_all` | easy |
| `spatial/` | The spatial subsystem: uniform-grid broad phase, movers vs a cursor query, candidates vs refined overlap | `spatial.new`, `spatial.query_rect` | medium |
| `clip/` | The clip subsystem: scissor panels (minimap, ticker), the nesting error, a pixel-probe smoke | `gfx.clip_begin`, `gfx.clip_end` | easy |
| `draw_sort/` | The draw subsystem: layer/z/y-sorted descriptors, custom keys, layer debug view | `draw.layers`, `draw.queue`, `draw.flush` | medium |
| `camera/` | The camera subsystem: follow with deadzone + lerp, tight vs manual, world bounds via the demo world, mouse picking through `screen_to_world`, HUD that stays in screen space | `camera.follow`, `camera.set`, `camera.screen_to_world` | easy |

## gpu

| Example | What it teaches | Key APIs | Level |
| --- | --- | --- | --- |
| `render_target/` | Named render targets: minimap + portal pair drawn into offscreen buffers, blitted at any size, linear vs point A/B, clip + target composition | `gfx.target_new`, `gfx.target_begin`, `gfx.target_draw` | medium |
| `sprite_shader/` | Per-sprite shaders: a wave scope on the right column while the left stands still (the A/B IS the lesson), strength uniform cycling, and a constant-color smoke probe that proves the quad went through the custom program | `gfx.sprite_shader_load`, `gfx.sprite_shader_set`, `gfx.sprite_shader_uniform` | medium |
| `dandelion.lua` | GPU particle system authored through the dandelion library | `gfx.gpu_part_*` | advanced |
| `dandelion_gpu/` | The same pool driven by declarative defs + emitters | `gfx.gpu_part_*` | advanced |
| `dandelion_2/`, `dandelion_3/`, `dandelion_4/` | Playground iterations over the pool (A/B against the original, effects) | `gfx.gpu_part_*` | advanced |
| `gpu_particles/` | Compute-shader galaxy (gl43) with CPU fallback showcase and the petri reaction-diffusion compute demo | `gfx.gpu_*` compute + SSBO | advanced |
| `2d_gpu_particles/` | One compute shader integrating a million particles | `gfx.compute` | advanced |
| `3d_gpu_particles/` | The same idea in 3D space | `gfx.compute`, 3D math | advanced |
| `hd2d_attempt/` | HD-2D diorama: 3D world, boxy house, lighting, 2D sprites | 3D + `gfx.*` | advanced |
| `playdate/` | Playdate-style palette shader prototype | `gfx.shader_set` | medium |
| `shader/` | Full-screen post-processing: CRT and gameboy shaders, uniforms | `gfx.shader_set`, `gfx.shader_uniform` | medium |

## perf

| Example | What it teaches | Key APIs | Level |
| --- | --- | --- | --- |
| `batching/` | Every `gfx.*_batch` function in one scene | `gfx.spr_batch`, family | medium |
| `bunnymark/`, `bunnymark.lua` | Sprite throughput stress; the classic benchmark | `gfx.spr` | stress |
| `usagi_stress_test/` | Benchmark harness: fixed trials, min/median, JSON report | benchmarks, `usagi.save` | dev tool |
| `diagnostics.lua` | GC and verbose-diagnostics stress (run with `USAGI_VERBOSE=1`) | diagnostics | dev tool |
| `console/` | The dev console + the `~` profiler cycle: live REPL on game state, `/commands` with reload-safe State keys, print scrollback, section times + counters | `usagi.console_cmd`, console, profiler | dev tool |

## games

| Example | What it teaches | Key APIs | Level |
| --- | --- | --- | --- |
| `snake/` | Classic grid game on the stock loop | `input.*`, `gfx.spr` | easy |
| `notetris/` | Tetris-alike: 7-bag randomizer, ghost piece, DAS/ARR autorepeat, multi-file layout | structure, `input.*` | medium |
| `waypoint/` | Click to drop waypoints, walk them in order | `input.mouse_*`, state | easy |
| `transition/` | Scene switches under `effect.transition`'s covered window: fade, wipes, iris, slow-mo coupling | `effect.transition`, `effect.transition_covered` | easy |

## impactjs

The ImpactJS compatibility layer (docs/0105-impactjs-shim.md): Impact's game
model on the usagi surface. Sits at the examples root per its plan doc (the
category rule bends to the documented path).

| Example | What it teaches | Key APIs | Level |
| --- | --- | --- | --- |
| `impactjs/` | A playable Impact-shaped game on the ECS underlay (docs/0107): `ig.Class` extend/parent over evolved entities (fragment-backed state), entity integrator + tile trace, Weltmeister-JSON level load, input bindings over the fixed action mask, camera via `camera.follow` | `ig.main`, `ig.Game`, `ig.Entity`, `ig.input.bind` | medium |
| `impactjs/editor` | The native level editor (docs/0108, the Weltmeister feature set finished): tile paint/erase + SHIFT+drag rect fill on a sheet-paged strip, entity place/move/delete + the INSP fragment form (jump/accelGround/value/w-h), a layer picker (add/reorder/visibility, collision protected), map resize, integer zoom, undo/redo ring, camera pan, and the direct `usagi.write_json` save into the file the game demo loads | `editor_lib`, `usagi.read_json`, `usagi.write_json`, `gfx.img_sspr_ex` | medium |

## shims

| Example | What it teaches | Key APIs | Level |
| --- | --- | --- | --- |
| `pico8/` | Pico-8 flavor: bare globals installed by a local module | `require "pico8"` | easy |
| `loveify/` | Love2D compatibility shim output (generated by `usagi loveify`) | `love.*` shim | reference |
| `transpile/` | Fennel, MoonScript, Teal, TypeScript, YueScript builds | transpilers | medium |

## parsers

| Example | What it teaches | Key APIs | Level |
| --- | --- | --- | --- |
| `tiled/` | Loading a Tiled TMX level with a camera and visible-tile culling (drop-in render function) | `usagi.read_json`/read_text, `gfx.*` | medium |
| `ldtk/` | Same story for LDtk levels (drop-in render function) | `usagi.read_json`, `gfx.*` | medium |
