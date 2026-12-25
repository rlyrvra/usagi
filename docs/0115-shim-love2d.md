# The Love2D Shim

Status: Active - Maintainers. Last reviewed: v3.2.0

Base: `rlyrvra/usagi@feature` = v3.1.0 (`67830bc`). This doc centralizes
every fact about the fork's outbound Love2D shim (0113 §per-shim docs).
Maintenance workflow: `0113-shim-maintenance.md`. The shimming-feature
overhaul that re-homes this shim as a package: `0114-shim-package-architecture.md`.

## Contents

- [Identity](#identity)
- [Why Love2D is the priority (the graduation pathway)](#why-love2d-is-the-priority-the-graduation-pathway)
- [Current state](#current-state)
- [The supported API registry](#the-supported-api-registry)
- [Lua-syntax compatibility](#lua-syntax-compatibility)
- [Engine-managed features intentionally not shimmed](#engine-managed-features-intentionally-not-shimmed)
- [Known gaps and caveats](#known-gaps-and-caveats)
- [Maintenance history](#maintenance-history)
- [Verification recipe](#verification-recipe)
- [What would change our mind](#what-would-change-our-mind)

## Identity

| Field | Value |
| --- | --- |
| Name | loveify (the Usagi → Love2D shim) |
| Direction | outbound — Usagi's API re-hosted on a foreign runtime (0113 §what counts as a shim) |
| Target runtime | Love2D 11.5 / LuaJIT (Lua 5.1 base + cherry-picks) |
| Source dir | `examples/shims/loveify/` (`init.lua` bootstrap, `core.lua` orchestrator, `domains/*.lua`, `conf.lua`, `syntax_conversion.md`, `target.json`; the v2.18 monolith at `legacy/` is the behavior oracle) |
| Shim version | v3.0.0 (`target.json`; the packed package) — the 0114 migration baseline |
| Status | **Active** — highest priority; the graduation pathway |
| Installed by | `usagi shim love2d <src> [dst]`, aka `usagi loveify <src> [dst]` (`src/cli/shim.rs`; the alias flip retired the invasive v2.1 port) |
| Verified against | engine v3.1.0 (`67830bc`) + the 3.2.0 shim series; the surface oracle test (split vs monolith, both flavors) and the packed notetris probe (`just loveify` + `love .`) |

## Why Love2D is the priority (the graduation pathway)

Love2D is the mature engine with a real release story, a huge library
ecosystem, and a Lua runtime the fork already speaks (the luajit flavor
targets the same Lua 5.1 semantics). It is the genuine pathway for Usagi
Engine "graduation": a game that outgrows the engine's managed model —
fixed-resolution game RT, engine-owned loop, the documented-stub subsystems
— moves onto Love and keeps its codebase, its assets, and its API muscle
memory. The shim is what makes that move a port instead of a rewrite.

That is why this shim (and only this shim, today) runs on the Active
cadence (0113 §the registry):

- an engine API change (T1) is mirrored here on the same commit in
  practice, not just recorded as a pending row;
- this doc is reviewed for drift on every engine release;
- the packing feature's first target (0114 P3) is this shim.

The graduation framing also fixes the shim's scope: the shim's job is to
keep *gameplay code* (`_update` / `_draw` and the APIs they call) working
under Love. Engine scaffolding the graduate is better off rebuilding on
Love's own terms (input remapping UI, dev console, live reload) ships as
documented stubs or not at all — see
[not shimmed](#engine-managed-features-intentionally-not-shimmed).

## Current state

As of shim v3.0.0 the shim ships as the 0114 package: `usagi_shim/init.lua`
(the bootstrap: the shared registry environment), `usagi_shim/core.lua`
(the orchestrator: palette, canvas/scale, font state, config resolution,
Love callback wiring, PACKED_ORDER-driven globals install), and
`usagi_shim/domains/*.lua` — one module per API domain, packed only when
the project calls it. Every pack also lands `lib/compat.lua` (v1.0.0, the
runtime compatibility layer), `syntax_conversion.md` (the Lua 5.5 → LuaJIT
guide that replaced the old invasive rewrite), `conf.lua`, and
`usagi_shim/manifest.json` (the update contract: versions, per-domain
function counts, sha256 per packed file). The installer is
`usagi shim love2d` (alias `usagi loveify`); it is non-invasive — game
files are read-only to the packer, main.lua is never written, and the two
require lines (`require "lib.compat"` then `require "usagi_shim"`) go into
main.lua by hand per the guide.

`conf.lua` sets `t.window = false` so the shim's `love.load` opens the
window at the project's `_config()` game size in one step (avoids the
default-800x600 flash).

The v2.18 monolith (`legacy/usagi_shim_v2.18.lua`, 4,932 lines) is the
behavior oracle: the registry's function set is the contract that survived
the decomposition unchanged, and the surface oracle test in
`src/cli/shim/tests.rs` deep-compares all twenty domain tables of the
split package against the monolith on both engine flavors. Registry rows
below still name `≤ v2.18` as their baseline (present at adoption,
introduction unrecorded); the function set inside the package is that
same set, re-homed into the domain modules.

## The supported API registry

Status values (0113 §API registry format): **real** = implemented on Love
APIs; **approx** = implemented as a documented approximation; **stub** =
validates and exists, does not act (the documented no-op policy); **no-op**
= accepted and ignored (compute/GPU family); **pending** = engine API the
shim does not carry yet.

`Since` semantics: everything at the registry's adoption is `≤ v2.18`
(present at baseline; exact introduction unrecorded). From adoption
forward, rows name the exact SHIM-SEMVER that changed them.

### gfx (92 functions, `usagi_shim.lua:295-1738` + clip `4510-4535`)

Constants: `gfx.COLOR_*` (1..16, `:303-318`), real. Palette + recolor
state (`:83-151`), real. Canvas/scale state (`:152-163`), real. Font
loader (`:164-294`), real.

| Function(s) | Status | Since | Notes |
| --- | --- | --- | --- |
| `clear`, `rect`, `rect_fill`, `rects`, `rects_fill`, `line`, `lines`, `tri`, `tris`, `tri_fill`, `tris_fill`, `circ`, `circ_fill`, `circs`, `circs_fill`, `px`, `pxs`, `text`, `texts` | real | ≤ v2.18 | painter's order over love.graphics primitives; the batch (`rects*`/`lines*`/`tris*`/`pxs`/`circs*`/`texts`) forms accept entry tables |
| `rect_ex`, `line_ex`, `circ_ex`, `circs_ex`, `spr_ex`, `sspr_ex`, `img_ex`, `img_sspr_ex`, and all `*_swapped*` variants | real | ≤ v2.18 | `_ex` adds thickness/flip/rotation/tint; rotation approximated per primitive (no love-native rotated rect) |
| `sspr`, `sspr_batch`, `img`, `img_sspr`, `img_sspr_batch`, `spr`, `spr_swapped*`, `img_swapped*`, `has_img`, `img_size` | real | ≤ v2.18 | sprites.png lazy-loaded on first sprite call (`:710-726`); named images from `sprites/<name>.png`; palette-swap via per-call recolor blits |
| `get_px`, `get_spr_px`, `get_img_px` | real | ≤ v2.18 | lazy readback — first `get_px` call enables a per-frame `newImageData` at draw tail (see caveats) |
| `target_new`, `target_begin`, `target_end`, `target_draw`, `target_size`, `target_px` | real | ≤ v2.18 | Love canvases; depth 1 stack enforced (`:1394-1400`); `target_px` reads the canvas ImageData |
| `clip_begin`, `clip_end` | real | ≤ v2.18 | love.graphics.intersectScissor; new at the tail of the file (`4510-4535`) |
| `shader_set`, `shader_uniform` | real | ≤ v2.18 | loads `shaders/<name>.fs`, compiles via `love.graphics.newShader`; uniform send pcall-guarded (`:639-663`). The example README's "no-op stubs" row was stale — corrected here at adoption |
| `shader_chain` | approx | ≤ v2.18 | last-pass approximation: applies only the final shader of the chain; documented on first call (`:1331-1363`) |
| `sprite_shader_load/set/uniform/active` | real | ≤ v2.18 | per-sprite shader scope over `love.graphics.setShader`; `set` errors loudly on load failure (`:1489-1532`) |
| `gpu_caps` | real | ≤ v2.18 | probes and reports; `.compute` is `false` under Love — the documented signal |
| `compute_load/unload/uniform/dispatch`, `ssbo_create/write/read/copy/size/unload`, `gpu_points_draw`, `gpu_pxs_draw`, `gpu_lines_draw`, `gpu_rects_fill_draw`, `gpu_circs_fill_draw`, `gpu_tris_fill_draw`, `gpu_sspr_draw`, `sheet_bind`, `image_bind`, `image_unbind` | no-op | ≤ v2.18 | placeholder tokens so probe-then-call code keeps running; one `[SHIM]` note on first use (`:1540-1667`) |
| `gpu_part_init/spawn/count/clear/draw/attractor/attractor_clear` | no-op | ≤ v2.18 | same family, same note |
| *(engine v3.1.0 shapes + g3d families)* | pending | — | wave 1-4 shape/effect calls and the `g3d` global are not in the v2.18 shim — T1 rows to land with the packing migration (0114 P1) |

### input (23 functions, `:1739-2325`)

| Function(s) | Status | Since | Notes |
| --- | --- | --- | --- |
| `held`, `pressed`, `released` (actions) | real | ≤ v2.18 | 11-action mask mapped from keyboard + gamepad; edge detection driven from Love callbacks into core frame state |
| `key_held`, `key_pressed`, `key_released` | real | ≤ v2.18 | direct key names |
| `mouse`, `mouse_over`, `mouse_held`, `mouse_pressed`, `mouse_released`, `mouse_scroll`, `set_mouse_visible`, `mouse_visible` | real | ≤ v2.18 | game-RT coordinate mapping through scale/letterbox |
| `touch_count`, `touch`, `touch_held`, `touch_pressed`, `touch_released` | real | ≤ v2.18 | finger-id → compact-index mapping (`:2112-2174`) |
| `last_source` | real | ≤ v2.18 | last input device that moved |
| `mapping_for` | real | ≤ v2.18 | default bindings only; remap overrides NOT implemented (see not-shimmed table) |
| `rumble`, `rumble_stop` | real | ≤ v2.18 | clamped, first connected joystick, `false` on motor-less platforms (`:2299-2311`) |

### usagi (17 functions, `:2326-2970`)

| Function(s) | Status | Since | Notes |
| --- | --- | --- | --- |
| `quit`, `toggle_fullscreen`, `is_fullscreen` | real | ≤ v2.18 | love.event.quit / window.setFullscreen |
| `menu_item`, `clear_menu_items` | stub | ≤ v2.18 | registry only; Love has no pause-menu hook |
| `measure_text` | real | ≤ v2.18 | via the loaded font atlas |
| `to_json`, `read_json`, `write_json`, `read_text`, `write_text` | real | ≤ v2.18 | JSON codec over love.filesystem; `data/` path rules preserved |
| `save`, `load`, `save_slots`, `save_delete` | real | ≤ v2.18 | `save[-<slot>].json` beside the base save; slot validation `[a-z0-9_-]{1,32}` matches the engine rule (`:2842-2860`); localStorage-style keys do NOT apply here — plain files in the Love save dir |
| `dump` | real | ≤ v2.18 | verbatim port from `runtime/usagi.lua` (`:2920+`) |
| `console_cmd` | stub | ≤ v2.18 | registry only; the dev console is engine-side |

### util (17 functions, `:2971-3107`)

All real — pure Lua (clamp, sign, round, approach, flash, lerp, wrap,
remap, vec_*, point_in_*, rect/circ/circ_rect overlap). No Love
dependency. Since ≤ v2.18.

### sfx (5 functions, `:3108-3207`) and music (5, `:3208-3291`)

| Function(s) | Status | Since | Notes |
| --- | --- | --- | --- |
| `sfx.play`, `play_ex`, `stop`, `stop_all`, `is_playing` | real | ≤ v2.18 | pools per name; `play_ex` pan silently ignored (Love 11.5 has no setPan; see caveats) |
| `music.play`, `loop`, `play_ex`, `mutate`, `stop` | real | ≤ v2.18 | streaming sources; pan ignored as above; `mutate` re-applies volume/pitch live |

### effect (8 functions, `:3292-3403`)

| Function(s) | Status | Since | Notes |
| --- | --- | --- | --- |
| `hitstop`, `screen_shake`, `flash`, `slow_mo`, `stop` | real | ≤ v2.18 | decay state applied by the callback wiring: hitstop gates `_update`, shake offsets the blit rect, flash overlays, slow-mo scales dt |
| `transition`, `transition_cancel`, `transition_covered` | real | ≤ v2.18 | fades/wipes/iris drawn on the Love canvas instead of the engine RT (`:3340+`) |

### Documented-stub subsystems (`:3404-3967`)

These exist so ported games parse, load, and run. Per the no-op policy,
each carries its follow-up note in source (the porting route when a
trigger fires):

| Domain | Functions | Status | Since | Follow-up (source-recorded) |
| --- | --- | --- | --- | --- |
| `timer` | after, after_frames, every, cancel, clear, pause_all, resume_all, count | stub | ≤ v2.18 | pure Lua; pump `timer.tick(dt)` from `love.update` |
| `tween` | to, stop, stop_all, count | stub | ≤ v2.18 | pump `tween.tick(dt)` |
| `anim` | new_machine, play, auto, frame, update, done, halt | stub | ≤ v2.18 | pump `anim.tick(dt)` |
| `camera` | set, screen_to_world, world_to_screen **real** (state math); push, pop, follow, bounds, tick **stub** | hybrid | ≤ v2.18 | wrap `love.graphics.translate` for the offset; the real half validates args |
| `audio` | bus, bus_volume, buses, duck, mute, unmute | stub | ≤ v2.18 | wrap `love.audio.setVolume` per source group |
| `rng` | new, next, int, pick, shuffle, state, set_state | stub | ≤ v2.18 | runtime/rng.lua uses 5.2+ bitwise operator syntax — blocked on LuaJIT; the 0114 compat layer (`compat.bxor` etc.) is the recorded unblock route |
| `nav` | grid, set_cost, cost, path | stub | ≤ v2.18 | `path` returns nil (unreachable) so chase logic no-ops; spatial-style verbatim port is the route |
| `physics` | new, body, step, collisions, destroy | stub | ≤ v2.18 | worlds/bodies hold shapes (rendering works); solver no-ops; pump `physics.tick(dt)` |

### Verbatim ports (real, pure Lua from `runtime/`)

| Domain | Functions | Since | Notes |
| --- | --- | --- | --- |
| `tile` | new, from_grid, set_row, set_solid, solid_at, is_solid, query_rect, raycast | ≤ v2.18 | verbatim from `runtime/tile.lua` |
| `spatial` | new, insert, insert_circle, move, remove, query_rect, query_circle, count | ≤ v2.18 | verbatim from `runtime/spatial.lua` |
| `draw` | queue, flush, clear, count, layers | ≤ v2.18 | verbatim from `runtime/draw.lua`; flushes onto the gfx path |
| `preload` | new, step, progress, state | ≤ v2.18 | verbatim from `runtime/preload.lua` |
| `i18n` | load, locale, t, locales | ≤ v2.18 | verbatim from `runtime/i18n.lua` |

### Engine surface added since v2.18 (pending rows, T1)

Verified against the v3.1.0 cheatsheet: `usagi_shapes` waves 1-4 (the
rotated/tapered/curved fills, the Draw/Fire/Follow effects core, the
composites and image fx, the clock ambients, the faux-3D solids —
`gfx.explosion`, `gfx.shatter`, `gfx.beam`, `gfx.aura`, `gfx.starfield`,
`gfx.iso_box`, and the rest of the wave sections) and the `g3d` global
(the true-3D surface, shipped by `init` per `README.md:505-526`) are NOT
in the v2.18 shim. These are the standing T1 rows; they land with the
packing migration (0114 P1 keeps v2.18 behavior as the oracle — the new
families are P4/P5 content, registered before they ship as `real`).

## Lua-syntax compatibility

Usagi's lua55 flavor and Love's LuaJIT differ in exactly these ways
(today's warning scan, `src/cli/loveify.rs:237-281`):

| Lua 5.5 feature | LuaJIT reality | Conversion |
| --- | --- | --- |
| `//` integer division | absent | `math.floor(a / b)` (or `math.idiv` after 0114's compat lands) |
| `&`, `\|`, `~`, `<<`, `>>` operators | absent (library only) | `bit.band/bor/bxor/bnot/lshift/rshift`, or route through `compat.*` (0114) |
| `string.pack` / `string.unpack` | absent | rewrite by hand over `string.byte/char` |
| `<const>` / `<close>` attributes | syntax error | strip the attribute |
| compound assignment `x += 1` (preprocessor sugar) | absent | expand by hand (the sugar's exact expansions are listed in the guide) |
| `goto` / labels | absent | compat emulation (top-level) or restructure; `compat.pcontinue` for loop-continue |
| two-arg `math.atan(y, x)` | `math.atan` is one-arg | compat back-fills `math.atan2`; the shim also rescues `math.atan` itself (`usagi_shim.lua:3-18`) |

Today the first four rows are per-line WARNINGS (reported, never
rewritten) and compound assignments are rewritten by the invasive copy.
The 0114 flow replaces both: no rewriting at all, `lib/compat.lua` fixes
the library-level gaps at runtime, and the shipped
`syntax_conversion.md` teaches the operator-level conversions with worked
examples.

## Engine-managed features intentionally not shimmed

| Usagi feature | Status in shim | Why |
| --- | --- | --- |
| Pause menu (`usagi.menu_item`) | stub (registry only) | Love has no pause-menu hook; a graduate rebuilds it on Love's terms |
| Input remapping (keymap/pad overrides) | not implemented | default bindings apply unconditionally; remap UI is engine scaffolding |
| Live reload / F5 reset | not implemented | Love games ship static; rebuild and relaunch |
| FPS overlay | not implemented | `love.timer.getFPS()` rolls your own |
| Dev console (`usagi.console_cmd`) | stub (registry only) | engine dev tool |
| `usagi tools` / `export` / `font bake` | N/A | CLI subcommands, not runtime APIs |
| fixed_update / alpha interpolation | config parsed, not honored | Love owns the loop; documented no-op (P2.11 policy, `:4588-4597`) |

## Known gaps and caveats

- **Pan** on `sfx.play_ex` / `music.play_ex` / `music.mutate` is silently
  ignored (Love 11.5 has no setPan; Love 12 will).
- **`gfx.get_px` is lazy**: once anything calls it, a
  `canvas:newImageData()` runs every frame at draw tail. Cheap on desktop,
  less so on mobile/web. First-frame `get_px` returns four nils (matches
  engine semantics).
- **Nintendo BTN1/BTN2 face-button swap** is detected by gamepad-name
  string match; verified for Switch Pro Controller only — other Nintendo
  pads may need their name added to the detector.
- **Web and mobile targets untested** (love.js path). The shim has no
  platform-specific code that should block it, but nothing has verified it.
- **Shader chain** is a last-pass approximation (single final shader), not
  a true chain.
- **`_config()` numeric fields** (`game_width`, `sprite_size`, …) coerce
  through the engine's text-config rules; `fixed_update` coerces but does
  not honor (table above).

## Maintenance history

| Version | Trigger | Change |
| --- | --- | --- |
| v2.18 | T3/T1 (engine v2.18 cycle) | `fixed_update` config coercion added (documented no-op); baseline for this registry |
| ≤ v2.18 | — | everything in the registry above; per-function introductions unrecorded (baseline rule, 0113) |

*(This log starts at the registry's adoption, engine v3.1.0. Earlier shim
history lives in the file header and the upstream commit log.)*

## Verification recipe

The shim's `cargo test` equivalent (0113 §maintenance workflow step 3):

1. Regenerate the standing port:
   `just loveify` (wipes and re-ports `examples/games/notetris` →
   `examples/shims/loveify/notetris`).
2. Run it on the target runtime: `love examples/shims/loveify/notetris`.
   Playability = green: boot, both actions, audio, save + reload of the
   score.
3. After 0114 P1 lands, the packed notetris port replaces step 1's output
   as the oracle (pixel/callback parity against the monolith run).
4. Flavor rule (0113): every shim Lua parses under LuaJIT — no 5.3+
   operator syntax outside compat-gated chunks.

## What would change our mind

- If Love 12 lands with pan support, the pan caveats close (PATCH + doc
  row).
- If the graduation pathway moves (e.g. a different engine becomes the
  real porting target), this doc flips Semi-Active and the new target
  inherits Active — the registry decides, this doc records.
- If the packing feature makes the monolith's registry mechanically
  checkable (0113 §what would change our mind item 2), this doc's tables
  become the summary of a machine-checked manifest instead of the home.
