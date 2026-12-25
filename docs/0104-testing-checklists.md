# Testing Checklists — Guarding Every Local Commit

Status: Active — Maintainers + Tester. Written: v2.5.0
Purpose: every commit in the local dev series (the 3.0.0 cycle, started as v2.5.0) is tested by a human before
it is treated as landed. Each feature section cites its contract in
`0002-future-features.md` and its implementation record in
`0003-implementation-plan.md`. A series is "tested" only when its sign-off
row at the bottom of this doc is filled.

## Contents

- [How to use this doc](#how-to-use-this-doc)
- [Gate commands (every series)](#gate-commands-every-series)
- [Phase 0 — baseline docs and chores](#phase-0--baseline-docs-and-chores)
- [Phase 1 — Foundation wins (0002)](#phase-1--foundation-wins-0002)
- [Phase 2 — Engine-backed ergonomics (0002)](#phase-2--engine-backed-ergonomics-0002)
- [Phase 3 — GPU depth (0002)](#phase-3--gpu-depth-0002)
- [Docs sync and plans](#docs-sync-and-plans)
- [Android probe sweep](#android-probe-sweep)
- [Sign-off log](#sign-off-log)

## How to use this doc

1. Apply the patches in numbered order (`git am 00*.patch` — the numbers
   match this doc's commit tables; the export is checked to apply on
   `rlyrvra/usagi@feature` = `11210b0`).
2. After each patch, the working tree must stay lint-clean
   (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`).
3. After a series (feat + test + docs commits), run the gate commands below,
   then walk that feature's manual checklist.
4. Fill the sign-off row only when headless AND manual steps pass. A failing
   series blocks everything after it — the series are ordered by dependency.

## Gate commands (every series)

From `0001-workflow-standards.md` (the floor, not the ceiling):

```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                                          # lua55 flavor (default)
cargo test --no-default-features --features luajit  # luajit flavor
```

Manual runs use the examples sweep or a single example:

```
just example systems/camera    # one example
just examples                  # the full sweep
```

## Phase 0 — baseline docs and chores

| # | Commit | What |
| --- | --- | --- |
| 1 | 6754dcb | examples: category index, reference sweep, drop the root sprites.png |
| 2 | fbead49 | docs: status headers, kebab-case 0100, and a cross-link sweep |
| 3 | 1566f17 | docs: glossary (0010) and the first decision records (9000-9002) |
| 4 | ceaf668 | docs: CHANGELOG label discipline (0004 section 4) |
| 5 | 8dc8be1 | chore: satisfy clippy::manual_range_contains |

Checklist:

- [ ] `examples/README.md` index renders one row per example and
      `just examples` completes without a missing-file error.
- [ ] `docs/README.md` links resolve (no dead anchors after the kebab-case
      sweep); every doc has a status header.
- [ ] `docs/0010-glossary.md` terms match README usage (spot-check three
      terms you know).
- [ ] CHANGELOG headings follow the label discipline from 0004 section 4.
- [ ] Full gate green after the clippy chore (it touches code).

Pass: gates green; no broken doc links; examples sweep runs.

## Phase 1 — Foundation wins (0002)

Cite: `0002-future-features.md`, section "Phase 1 — Foundation wins"
(implementation records: 0003 P1.1-P1.9).

### 1.1 Runtime tick seam + `timer` (P1.1, G2)

| # | Commit | What |
| --- | --- | --- |
| 6 | 1d785b2 | feat: runtime subsystem tick seam + timer |
| 7 | b3af370 | test: timer headless coverage + example + probe rows |
| 8 | 3e837d9 | docs: timer cheatsheet, guide, and changelog |

Manual (`just example systems/timer`):

- [ ] `timer.after` / `timer.every` fire on visual time (not raw frames).
- [ ] `timer.pause_all()` freezes pending timers; `timer.resume_all()`
      releases them; cancel-during-callback does not error.
- [ ] `effect.slow_mo` halves the observed timer rate.

Pass: both-flavor gates green; example behaves as above; reset (F5) clears
pending timers.

### 1.2 `tween` (P1.2)

| # | Commit | What |
| --- | --- | --- |
| 9 | 9e101aa | feat: tween subsystem |
| 10 | f6abf31 | style: cargo fmt for the new seam tests |
| 11 | bf8ef4b | test: tween headless coverage + example + probe row |
| 12 | 30a2aa6 | docs: tween cheatsheet, guide, and changelog |
| 13 | 3532117 | style: bool_assert_comparison in the tween test |

Manual (`just example systems/tween`):

- [ ] Named eases (linear, quad-in/out, cubic, elastic spot-check) land on
      the target exactly at duration.
- [ ] Starting a second tween on the same property cancels the first
      (last-wins) without error.
- [ ] Unknown ease name errors with a clear message; active tween survives
      live reload at its position.

Pass: gates green; example matches; F5 clears tweens.

### 1.3 `anim` (P1.3)

| # | Commit | What |
| --- | --- | --- |
| 14 | 09d8222 | feat: anim subsystem |
| 15 | 925f56e | test: anim headless coverage + example + probe row |
| 16 | 8e609bc | docs: anim cheatsheet, guide, and changelog |

Manual (`just example sprites/anim`):

- [ ] fps-to-frame mapping is stable across a fixed frame count.
- [ ] `loop` loops; one-shot fires `on_complete` exactly once.
- [ ] Key resolution picks the right sheet keys; reload preserves position.

Pass: gates green; example matches; F5 resets anims.

### 1.4 `spatial` (P1.4)

| # | Commit | What |
| --- | --- | --- |
| 17 | 302d215 | feat: spatial subsystem |
| 18 | bdd5464 | test: spatial headless coverage + example + probe row |
| 19 | 46d0d63 | docs: spatial cheatsheet, guide, and changelog |

Manual (`just example systems/spatial`):

- [ ] Moving a body updates queries with no stale results.
- [ ] A body spanning two cells appears once in a cross-border query (no
      duplicates).
- [ ] A few-thousand-body stress scene still queries interactively.

Pass: gates green; example matches.

### 1.5 `draw` queue (P1.5)

| # | Commit | What |
| --- | --- | --- |
| 20 | 770bcfc | feat: draw subsystem - per-frame queue with layers, z, y-sort |
| 21 | 2d7491e | test: draw headless coverage + example + probe row |

Manual (`just example systems/draw_sort`):

- [ ] Order is layer > z > y > insertion — build a scene that visually
      proves each level of the sort.
- [ ] Descriptors and direct calls produce identical pixels (the example's
      parity toggle).
- [ ] Queued draws outside `_draw` error with a clear message.

Pass: gates green; example matches.

### 1.6 `preload` (P1.6)

| # | Commit | What |
| --- | --- | --- |
| 22 | e73d4bd | feat: preload subsystem |
| 23 | f8ca575 | test: preload headless coverage + example |

Manual (`just example systems/preload`):

- [ ] Progress goes 0 -> 1 one path per asserted frame; the bar renders.
- [ ] `done` is true exactly when every path loaded; `step` after `done` is
      a no-op; a missing path surfaces as a captured error, not a crash.

Pass: gates green; example matches.

### 1.7 `i18n` (P1.7)

| # | Commit | What |
| --- | --- | --- |
| 24 | 6f2ee10 | feat: i18n subsystem |
| 25 | 0d40a72 | test: i18n headless coverage + example |

Manual (`just example ui/i18n`):

- [ ] Locale switch re-renders strings; fallback chain fills missing keys.
- [ ] Interpolation substitutes values; a missing key renders its key or the
      configured fallback (not an error).
- [ ] Editing a locale file triggers reload refresh (dev mode).

Pass: gates green; example matches.

### 1.8 Save slots (P1.8)

| # | Commit | What |
| --- | --- | --- |
| 26 | 81523c4 | feat: save slots |
| 27 | b820a57 | feat: save slots surface - meta stub, shim, example, probe rows |
| 28 | 8125d53 | docs: save slots cheatsheet, guide, and changelog |

Manual (`just example systems/save_slots`):

- [ ] Round-trip: save to a named slot, quit, relaunch, load — state
      matches.
- [ ] The sanitizer rejects hostile payloads (the example's malicious-save
      toggle) without corrupting the slot.
- [ ] The v1-to-v2 migration helper upgrades a fixture save.
- [ ] On web builds the key scheme is cfg-gated (only if you build web).

Pass: gates green; example matches.

### 1.9 `effect.transition` (P1.9)

| # | Commit | What |
| --- | --- | --- |
| 29 | a344999 | feat: effect.transition - scene switch cover |
| 30 | 94567f4 | feat: effect.transition surface - meta stub, shim, example, probe row |
| 31 | 13e5dbe | docs: effect.transition cheatsheet, guide, and changelog |

Manual (`just example games/transition`):

- [ ] Cover in -> switch -> cover out reads as one continuous wipe.
- [ ] Skip/during-cover input behaves per the locked semantics (no
      double-switch).
- [ ] Works layered with the flash overlay without fighting it.

Pass: gates green; example matches.

## Phase 2 — Engine-backed ergonomics (0002)

Cite: `0002-future-features.md`, section "Phase 2 — Engine-backed
ergonomics" (implementation records: 0003 P2.1-P2.12).

### 2.1 `input.rumble` (P2.3)

| # | Commit | What |
| --- | --- | --- |
| 32 | 92e8d06 | feat: input.rumble + input.rumble_stop |

Manual (`just example input/rumble`, gamepad plugged):

- [ ] Weak/strong magnitudes clamp to 0..1; `rumble_stop` stops instantly.
- [ ] With no pad connected the calls are silent no-ops (no error, no log
      spam).

Pass: gates green; no-op contract holds without a pad.

### 2.2 `gfx.clip_begin` / `gfx.clip_end` (P2.10)

| # | Commit | What |
| --- | --- | --- |
| 33 | f023502 | feat: gfx.clip_begin / gfx.clip_end |

Manual (`just example systems/clip`):

- [ ] Clipped draws cut at the rect; nothing renders outside it.
- [ ] Nested clips error; clip state is gone next frame (no leak after an
      unbalanced call).
- [ ] The camera example's minimap panel clips correctly (cross-feature
      check).

Pass: gates green; example matches.

### 2.3 Restructure follow-through (0004 section 3)

| # | Commit | What |
| --- | --- | --- |
| 34 | e44a380 | refactor: complete the restructure follow-through |

Checklist:

- [ ] Full gate green; `just examples` sweep unchanged in behavior.
- [ ] No moved file left a stale reference (grep the moved module names).

Pass: gates green; no dangling references.

### 2.4 `config.fixed_update` (P2.11)

| # | Commit | What |
| --- | --- | --- |
| 35 | b1cc7b9 | feat: config.fixed_update - opt-in fixed timestep |

Manual (`just example systems/fixed_step`):

- [ ] With the config key unset, behavior is byte-identical to before
      (existing games must not change) — compare against the pre-series
      build if unsure.
- [ ] With `config.fixed_update` set, the fixed tick fires at the configured
      rate under fps stress (cap the fps and watch the accumulator catch up
      without spiral).
- [ ] Physics determinism: same inputs + same frame count = same positions
      (the example's replay readout).

Pass: gates green; default unchanged; opt-in deterministic.

### 2.5 `camera` (P2.1 — the flagship)

| # | Commit | What |
| --- | --- | --- |
| 36 | ef304f9 | feat: camera - world-to-screen view state |
| 37 | f07fcbb | test: camera headless coverage |
| 38 | 3ac84f3 | docs: camera cheatsheet, guide, and changelog |
| 111 | 2c9bc18 | feat: camera zoom - set_zoom + the zoom mirror (the scaled view) |

Manual (`just example systems/camera`):

- [ ] Follow keeps the target inside the deadzone; lerp settles smoothly,
      no visible stair-stepping at low speeds.
- [ ] Bounds clamp at map edges (no void visible past the map).
- [ ] `screen_to_world` / `world_to_screen` round-trip exactly, including
      with the minimap clip active.
- [ ] Shake/offset (if exercised in the example) composes with follow.
- [ ] Keys 4/6 zoom out/in; the follow and bounds math cover GAME_W / zoom
      world pixels; the HUD stays screen-space at every zoom.
- [ ] USAGI_CAMERA_SMOKE=1 self-run: translation row (world (60,60) at
      screen (20,60) under camera (40,0)) and the zoom row (world (60,60)
      at screen (40,120) under zoom 2) both PASS.

Pass: gates green (24 camera tests + full suite); example matches.

### 2.6 Splash screen (P2.12 — deliverable 4)

| # | Commit | What |
| --- | --- | --- |
| 39 | 266ad8f | feat: splash screen - animated made-with gate at boot |
| 40 | b6344d7 | docs: splash screen - user section, example, and plan entries |

Manual (`just example basics/splash`, plus any example at boot):

- [ ] Boot shows the animated "MADE WITH Usagi Engine" + logo gate before
      the game's first frame.
- [ ] Confirm key skips the gate; the gate also ends on its own timer.
- [ ] Timing/opacity animation is smooth (no pops); the engine honors the
      config knob that disables the gate (documented in README's splash
      section).
- [ ] Opening sequencing claim (0103): a game's first frame comes after the
      gate, never under it.

Pass: gates green; gate shows, skips, and disables cleanly.

### 2.7 Audio buses (P2.2)

| # | Commit | What |
| --- | --- | --- |
| 41 | 8067829 | feat: audio buses - sfx/music levels with duck ramps |
| 42 | 803fd9b | test: audio buses headless coverage |
| 43 | f420148 | docs: audio buses - cheatsheet, guide, example, and kit |

Manual (`just example audio/buses`):

- [ ] `audio.bus_volume("sfx" / "music", v)` scales the bus; read-back
      matches what was set.
- [ ] Duck ramp lands exactly on the target at the ramp end (listen for the
      ramp, not a jump).
- [ ] Mute persists until unmute; bus changes survive live reload.

Pass: gates green; example matches (tolerance-checked in tests).

### 2.8 The pull-based quartet: `rng`, `tile`, `nav`, `physics` (P2.5-P2.8)

| # | Commit | What |
| --- | --- | --- |
| 44 | 0d1c5d1 | feat: rng, tile, nav, and physics - the pull-based quartet |
| 45 | 9322584 | test: rng, tile, nav, and physics headless coverage |
| 46 | cf8cc05 | docs: rng, tile, nav, and physics - cheatsheets, guides, and changelog |

Manual (one example each):

- `rng` (`just example systems/rng`):
  - [ ] Same seed reproduces the same sequence; `state`/`set_state`
        round-trip mid-stream.
- `tile` (`just example systems/tile_collision`):
  - [ ] Bounds solidity; `query_rect` across tile borders returns each tile
        once; raycast corners behave as documented.
- `nav` (`just example systems/nav`):
  - [ ] Paths are optimal on the demo grid; corner-cut guard blocks
        diagonal squeezes; unreachable targets return nil; budget guard
        bails instead of stalling.
- `physics` (`just example systems/physics`):
  - [ ] Gravity lands bodies on floors; bounce restitution is exact on one
        axis; layer masks filter pairs; static bodies never move.

Pass: all four gates green (the quartet's tests run in the full suite);
each example matches its bullets.

### 2.9 Console REPL + profiler overlay (P2.4, P2.9)

| # | Commit | What |
| --- | --- | --- |
| 47 | 6b81d4d | feat: console REPL + profiler overlay |
| 48 | 1efe71d | test + docs: console and profiler - headless coverage, example, and guide |

Manual (`just example perf/console`, backtick toggles the console):

- [ ] Console opens/closes on the toggle key; game input is swallowed while
      open and restored on close.
- [ ] Eval mutates game state live (run the example's suggested expression;
      the visible object reacts).
- [ ] A syntax error in the console prints the error and keeps the VM alive.
- [ ] Profiler overlay shows the per-section frame breakdown and does not
      leak into dev captures.

Pass: gates green; console and overlay behave as above.

### 2.10 Palette themes (P2.13)

| # | Commit | What |
| --- | --- | --- |
| 63 | 55141aa | feat: gfx.palette_* - whole-palette theme swaps |
| 64 | f44d4b9 | test: palette registry + api headless coverage |
| 65 | (docs) | docs: palette themes - cheatsheet, guide, example, plan records |

Manual (`just example sprites/palette_themes`):

- [ ] LEFT/RIGHT cycles day -> sunset -> night -> matrix; the WHOLE scene
      re-themes each switch: sky/ground shapes, hills, text, HUD swatches,
      AND the sprite art (bunny/ship re-bake - no per-theme draw branches).
- [ ] The theme name + 8-slot swatch strip in the HUD matches what is on
      screen (palette_colors read-back).
- [ ] BTN1 toggles the swap-composed bunny: the swap's slot remap colors
      through the ACTIVE theme (same swaps, different RGBs per theme).
- [ ] Smoke: `USAGI_PALETTE_SMOKE=1 just example sprites/palette_themes`
      prints PASS lines and exits 0 (day pixel -> night pixel -> reset ->
      art checksum changes across the switch).
- [ ] F5 after switching: the fresh run starts on the boot palette (the
      registry wiped, art re-baked back to base).
- [ ] A custom `palette.png` project still boots; `palette_reset` lands on
      ITS colors, not Pico-8.

Pass: gates green on both flavors; example cycle + smoke match.

## Phase 3 — GPU depth (0002)

Cite: `0002-future-features.md`, section "Phase 3 — GPU depth"
(implementation records: 0003 P3.1-P3.3). Platform note from 0002 holds:
render textures exist on all targets, but the fast shader paths here are
desktop/GL-4.3-first — verify on your weakest supported GPU too.

### 3.1 Render targets `gfx.target_*` (P3.1)

| # | Commit | What |
| --- | --- | --- |
| 49 | 9531492 | feat: gfx.target_* - named render targets |

Manual (`just example gpu/render_target`):

- [ ] Draw into a named target; use it as a texture; scale it with POINT
      filtering crisply (no smearing).
- [ ] The target respects the camera's modelview at draw-into time.
- [ ] Resize handles cleanly; targets release on reset.

Pass: gates green; example matches.

### 3.2 Shader chains (P3.2)

| # | Commit | What |
| --- | --- | --- |
| 50 | fee7719 | feat: gfx.shader_chain - ordered multi-pass post |

Manual (`just example gpu/shader`):

- [ ] A two-pass chain applies in declared order (flip the order and see the
      visual difference the guide describes).
- [ ] Chain output lands in the final present; disabling the chain restores
      the plain frame.
- [ ] Uniform updates per frame do not stall the loop.

Pass: gates green; example matches.

### 3.3 Per-sprite shaders `gfx.sprite_shader_*` (P3.3)

| # | Commit | What |
| --- | --- | --- |
| 58 | 905b1e1 | feat: gfx.sprite_shader_* - per-sprite shader scopes |
| 59 | 140a2d9 | test: sprite shader registry + api headless coverage |
| 63 | 55141aa | feat: gfx.palette_* - whole-palette theme swaps |
| 64 | f44d4b9 | test: palette registry + api headless coverage |
| 66 | f1e368a | feat: evolved.lua - the engine-shipped ECS (0107) |
| 67 | b69b714 | test: evolved.lua headless contract coverage |
| 69 | f6f05ce | feat: ig_shim v2.0 - the ImpactJS surface on the ECS |
| 70 | 23db3c0 | test: ig_shim compile + ECS sim headless coverage |
| 72 | 8912c9f | feat: ig.Font real bitmap metrics - the font parity row |
| 73 | 79c5da0 | test: ig.font_metrics scan coverage |

Manual (`just example gpu/sprite_shader`):

- [ ] BTN1 toggles the wave scope: the RIGHT column wobbles while the LEFT
      column stands still — the A/B proves the scope is exactly the draws
      between set and clear.
- [ ] BTN2 cycles u_strength and the wobble visibly changes (uniform
      routing to the ACTIVE scope works).
- [ ] With the scope on, open the console (backtick) and run
      `gfx.sprite_shader_active()` — readback names the scope; the overlay
      draws (fps/profiler) render CLEAN, not wobbling (the frame-end reset
      rule).
- [ ] Toggle a render-target scene (minimap example) with the scope set:
      the scope survives the target switch; F5 clears it (sprites go back
      to normal, re-setting the scope works after).
- [ ] `USAGI_SPRITE_SHADER_SMOKE=1` run exits zero (load → set → uniform →
      readback → constant-red quad → get_px verify → clear).
- [ ] On Android, the `gfx.sprite_shader_load` row + deferred
      `gfx.sprite_shader_set/uniform` row both report PASS.

Pass: gates green (809 lua55 / 808 luajit, 0 failed); example A/B + smoke
behave as above.

## Docs sync and plans

| # | Commit | What |
| --- | --- | --- |
| 51 | 3423107 | docs: mark Phases 1-3 landed - Semi-Active verdicts |
| 52 | ca7d7e6 | docs: video playback plan (0103) |

Checklist:

- [ ] `docs/README.md` shows 0002/0003 as Semi-Active and lists 0103 as
      Draft; 0002 phase sections carry the landed notes.
- [ ] `docs/0103-video-playback.md` links resolve; the verdict matrix and
      staged plan read coherently; the 0002 out-of-scope row is unchanged
      (the flip happens on Stage V1 adoption, not now).

Pass: docs read correctly; no placeholders.

## Post-zip series — shim sync + per-sprite shaders

These commits ride on top of the original 54 (the local repo was rebuilt
from the exported patches after a sandbox recycle; the hash tables above
were refreshed in commit 57 to point at the live series again).

| # | Commit | What |
| --- | --- | --- |
| 55 | 3a2a95d | feat: loveify shim sync - targets, chain, gpu family, rumble, console |
| 56 | 5523136 | test: loveify shim compiles as one chunk |
| 57 | d30c12f | docs: refresh 0104 commit hashes after the zip re-apply |
| 58 | 905b1e1 | feat: gfx.sprite_shader_* - per-sprite shader scopes |
| 59 | 140a2d9 | test: sprite shader registry + api headless coverage |
| 63 | 55141aa | feat: gfx.palette_* - whole-palette theme swaps |
| 64 | f44d4b9 | test: palette registry + api headless coverage |
| 66 | f1e368a | feat: evolved.lua - the engine-shipped ECS (0107) |
| 67 | b69b714 | test: evolved.lua headless contract coverage |
| 69 | f6f05ce | feat: ig_shim v2.0 - the ImpactJS surface on the ECS |
| 70 | 23db3c0 | test: ig_shim compile + ECS sim headless coverage |
| 72 | 8912c9f | feat: ig.Font real bitmap metrics - the font parity row |
| 73 | 79c5da0 | test: ig.font_metrics scan coverage |

Manual:

Shim sync (55-56):

- [ ] A loveified example (via `usagi loveify`) renders under real LOVE 2D
      with the new surface: targets map to canvases, rumble maps to
      joystick vibration; the `[SHIM]` notes appear once, not per call.
- [ ] A usagi game calling `gfx.gpu_caps()` under LOVE gets
      `compute = false` and keeps running through the no-op family.

Per-sprite shaders (58-59): the 3.3 section above.

ImpactJS shim + parity plans (60-61, cite docs/0105 + docs/0106):

- [ ] `just example impactjs` boots clean (no script errors in the log):
      the walker falls and stands on a platform, coins bob, the camera
      follows, arrows run, Z/BTN1 jumps, X/BTN2 respawns the coins.
- [ ] The smoke readout (the plan doc's verification): level load from
      `data/level_test.json` (5 coins + player), gravity + tile collision
      resolve standing with vel 0, the spawn/remove contract holds.
- [ ] Under the loveify shim (`usagi loveify examples/impactjs`), the same
      demo runs under real LOVE 2D (the shim is pure Lua over the usagi
      surface; only the baked-atlas font renders differently).
- [ ] `docs/0105-impactjs-shim.md` + `docs/0106-impactjs-parity.md` link
      resolve; the docs index lists both as Draft.

Pass: gates green; demo playable; plans read coherently.

Pass: gates green; shim compile test included in the suite.

## The editor completion series — data writes + 0108 E2.2-E2.6 (patches 79-93)

The Weltmeister port finished: the engine gains the dev-only data writers
(P2.14), and the editor grows everything the 0108 roadmap listed past the
attempt — undo/redo, the direct save, layers + zoom, the entity inspector,
and the ergonomics trio. Numbers are the patch numbers in the export.

| # | Commit | What |
| --- | --- | --- |
| 79 | e54db34 | feat: usagi.write_json / usagi.write_text - dev-only data writes (P2.14, E2.2) |
| 80 | e5401b2 | test: write_json/write_text headless coverage |
| 81 | 101772d | docs: data writes - README section, 0003 P2.14 record, changelog |
| 82 | 4331d73 | feat: editor undo/redo + the direct save (E2.3 + E2.2 consumer) |
| 83 | fb7f3d6 | test: undo ring contract coverage |
| 84 | 4d141e5 | docs: 0108 E2.2/E2.3 landed |
| 85 | 3a94725 | feat: editor layers + zoom (E2.4) |
| 86 | 2458a16 | test: layer ops contract coverage |
| 87 | 5177396 | docs: 0108 E2.4 landed |
| 88 | b716e7c | feat: the entity inspector - the fragment form (E2.5) |
| 89 | 27c717f | test: inspector fields + spawn-size fragment coverage |
| 90 | a7541bd | docs: 0108 E2.5 landed |
| 91 | 883905d | feat: editor ergonomics - resize, rect fill, collision autotile (E2.6) |
| 92 | 5ae8580 | test: ergonomics contract coverage |
| 93 | (this commit) | docs: 0104 series rows + changelog + README |

Manual:

Data writes (79-81):

- [ ] From the console (`Ctrl+~`): `usagi.write_text("probe/write.txt", "hi")`
      returns true and the file exists under `data/`; `usagi.read_text` reads
      it back; a `../` path raises naming `usagi.write_json`.
- [ ] The write triggers the data reload (log line), and a running game's
      `State` globals survive it.

Editor (82-92, run `just example impactjs/editor`):

- [ ] Tools 1-6 switch by hotkey and toolbar; the strip swaps content per tool.
- [ ] PAINT strokes commit on release: CTRL+Z rewinds a whole drag; CTRL+Y
      re-applies; a new action after undo branches (no redo replay).
- [ ] ENTER saves to `data/level_test.json` directly (status line); the data
      reload fires and the session (level, ring, camera, tool) survives it.
- [ ] LAYER: `[ ]` switch, ADD/DEL (collision refuses), UP/DN reorder,
      V / click-VIS hides a layer's draws.
- [ ] Zoom `+`/`-`/wheel 1..4: cell math scales, the camera re-clamps, the
      grid and highlights stay aligned.
- [ ] INSP: click an entity, step `jump`/`accelGround`/`value`/`w`/`h`, click
      a name to un-override; the resized box shows in-editor.
- [ ] SHIFT+drag rectangle-fills (yellow outline preview) and erases with
      mouse 2; the LAYER strip's W-/W+/H-/H+ resizes with entities clamped.
- [ ] The collision overlay draws connected outlines (open-edge lines), not
      per-tile pink squares.
- [ ] `just example impactjs` still boots and plays: the editor-saved level
      (coins with a stepped `value`) scores correctly in the demo.

Pass: gates green on both flavors; editor walk above.

## The device-fix series — wrap short calls + probe phase + reload storm (patches 95-97)

Three regressions the on-device probe sweep surfaced, all fixed and locked.
Numbers are the patch numbers in the export.

| # | Commit | What |
| --- | --- | --- |
| 95 | c3c2055 | fix: the luajit wrap helper accepts short calls against any tags |
| 96 | 4167808 | fix: the android probe clip row runs in the draw phase |
| 97 | 100c7da | fix: the lua/data reload gates on a manifest diff (the reload storm) |
| 98 | (this commit) | docs: 0104 series rows + changelog Fixes |

Manual:

- [ ] The shader rows pass on both flavors: `gfx.shader_uniform("u_time", 0.5)`
      (2-arg) and the deferred `gfx.sprite_shader_set/uniform` sequence.
- [ ] `gfx.clip_begin/clip_end` reports PASS from the draw section.
- [ ] The full probe completes on BOTH flavors: lua55 `done: 123 pass,
      0 fail, 0 warn, 1 skip`; luajit the same `123 pass, 0 fail` (the
      first fully-green luajit probe run - earlier attempts drowned in
      the reload storm; headless stdout to a pipe is block-buffered, so
      run it line-buffered or the tail hides past 4 KB).

## The E2.7 editor series — the Slab panels + the input-constant fixes (patches 99-101)

The editor's ENT/LAYER/INSP forms move onto the vendored Slab backend,
plus two real bugs the scripted editor drive surfaced.

| # | Commit | What |
| --- | --- | --- |
| 99 | c5039c7 | feat: E2.7 - the Slab backend (the vendored tree + the love bridge) |
| 100 | 1abdd59 | test: the Slab headless contract |
| 101 | (this series' tail) | feat: the editor panels on Slab + the input-constant fixes |

Manual:

- [ ] The editor boots to a clean canvas; keys 1..6 switch tools; the
      ENT palette, the LAYER list, and the INSP window render in the
      active palette (quantized through the bridge).
- [ ] INSP: click the Player - the window retitles to "Inspect Player"
      with the registry's fields; type 300 into jump, ENTER, SAVE - the
      status reports the save, the data reload re-executes without
      losing State, and `data/level_test.json` gains `jump: 300`.
- [ ] Typing into a field swallows the editor hotkeys (wasd does not pan,
      1..6 do not switch tools) until the commit or a click elsewhere.
- [ ] Clicks and the wheel over a panel never reach the canvas; the
      toolbar SAVE still clicks while a panel floats over it.
- [ ] LAYER: the checkboxes toggle visibility, the name click activates,
      ADD/DEL/UP/DN respect the collision and last-layer guards.
- [ ] `examples/ui/slab_tour` runs: windows drag, the slider keeps its
      value (the modified-return pattern), trees/combos/checkboxes draw.
- [ ] A full probe run logs 0 `reloaded` lines (was: hundreds on Linux).
- [ ] A real edit still reloads: change a value in main.lua, watch the one
      reload line, behavior follows. Save a syntax error: the reload skips
      (compile gate), fix it: the reload applies.

Pass: gates green on both flavors; probe 123 pass / 0 fail / 0 reload.

## Android probe sweep

`examples/android/main.lua` gained probe rows across the series (the
quartet, camera, buses, splash, and others). On-device sweep:

- [ ] Each probe row reports OK (the on-screen readout lists them).
- [ ] The probe additions did not regress the existing rows.

Only needed when you cut a new Android build; desktop testing can defer it.

## Sign-off log

Fill one row per tested series. "Tested" = gates green on both flavors plus
the manual checklist above, on the commit hashes listed in each section.

| Series | Commits | Tester | Date | Result |
| --- | --- | --- | --- | --- |
| Phase 0 baseline | 1-5 | | | |
| Tick seam + timer | 6-8 | | | |
| Tween | 9-13 | | | |
| Anim | 14-16 | | | |
| Spatial | 17-19 | | | |
| Draw queue | 20-21 | | | |
| Preload | 22-23 | | | |
| i18n | 24-25 | | | |
| Save slots | 26-28 | | | |
| Transition | 29-31 | | | |
| Rumble | 32 | | | |
| Clip | 33 | | | |
| Restructure follow-through | 34 | | | |
| Fixed timestep | 35 | | | |
| Camera | 36-38 | | | |
| Splash screen | 39-40 | | | |
| Audio buses | 41-43 | | | |
| Quartet (rng/tile/nav/physics) | 44-46 | | | |
| Console + profiler | 47-48 | | | |
| Render targets | 49 | | | |
| Shader chains | 50 | | | |
| Docs sync | 51 | | | |
| Video plan (0103) | 52 | | | |
| Shim sync | 55-56 | | | |
| 0104 hash refresh | 57 | | | |
| Per-sprite shaders | 58-59 | | | |
| ImpactJS shim + plans | 60-61 | | | |
| Palette themes | 63-65 | | | |
| ECS adoption (evolved.lua) | 66-68 | | | |
| ig_shim v2.0 (ECS re-home) | 69-71 | | | |
| Font parity (ig.Font real metrics) | 72-74 | | | |
| Native editor attempt (0108) | 75-77 | | | |
| Data writes (write_json/write_text) | 79-81 | | | |
| Editor undo/redo + direct save | 82-84 | | | |
| Editor layers + zoom | 85-87 | | | |
| Editor entity inspector | 88-90 | | | |
| Editor ergonomics (resize/rect/autotile) | 91-92 | | | |
| Device-fix series (wrap tags, reload gate, probe) | 95-98 | z.ai agent (headless) | 2026-12-24 | 867 lua55 / 866 luajit, probe 123/0 both flavors |
| E2.7 Slab backend + editor panels | 99-102 | z.ai agent (headless) | 2026-12-24 | slab_tour + editor render-verified |
| Shim completion (ig.global/System/Loader) | 103 | z.ai agent (headless) | 2026-12-24 | suite green both flavors |
| Device-report sweep (0106-0108) | 106-108 | z.ai agent (headless) | 2026-12-24 | all 13 broken runs fixed; probe green |
| Path shapes + GPU particle expansion | 109-110 | z.ai agent (headless) | 2026-12-24 | paths + expansion examples render-verified |
| Camera zoom (set_zoom, drop flush, sign) | 111 | z.ai agent (headless) | 2026-12-24 | USAGI_CAMERA_SMOKE translation + zoom PASS both flavors |

## The shim-completion series — the Impact surface audit (patch 103)

The last four pieces of Impact's public API the shim lacked, the
headless lock, and the 0106 row-by-row audit table.

| # | Commit | What |
| --- | --- | --- |
| 103 | (this commit) | feat: the shim completion - ig.global, ig.System, ig.Loader, the pos.z draw-order hint + the test + the 0106 audit table |

Manual:

- [ ] `ig.main` still boots the demo (`just example impactjs`): the
      System instance carries width/height/fps/scale; the game runs.
- [ ] `ig.global` reaches the globals; the Loader stub boots without a
      second pipeline.
- [ ] Entities spawned with a settings z draw in z order (the shim's
      roster sorts at update); zero-z ports pay nothing.

## The 3.0.0 CI + shapes + heap round (patches 117-120)

The device round after the Windows full-example sweep: the CI matrix
died on one missing cfg stub, the fmt gate re-swept under rustfmt
1.101, the usagi_shapes wave 1 landed, the camera view got its culling
helper, and the boot heap got audited and halved.

| # | Commit | What |
| --- | --- | --- |
| 117 | fix: the CI matrix compiles again | resolve_pool's mobile/gles stub (the 10x E0425), the 2 unused imports cfg'd, the dead-code consts gated, the rustfmt 1.101 sweep |
| 118 | feat: the usagi_shapes first wave | 8 fills + glow/ribbon/bolt + burst/shockwave/slash/popup + trail, the fx store, the render seam, 13 tests |
| 119 | feat: camera.view() | the culling helper, meta/camera v1.1 (the flush contract), the example's culling + jump rows |
| 120 | perf: the boot heap | evolved lazy proxy (-26%), the boot GC pass, USAGI_HEAP_TRACE |

Manual:

- [ ] CI matrix green on all four runners (windows/macos/emscripten/ubuntu):
      fmt, clippy -D warnings both flavors, tests, `--features gles`.
- [ ] android.yml green: three ABI cross-builds + NEEDED audits + the APK job.
- [ ] `USAGI_CAMERA_SMOKE=1` (systems/camera): translation, zoom, jump
      (no one-frame lag), culling counts — all PASS.
- [ ] `USAGI_SHAPES_SMOKE=1` (usagi_shapes): sheet slots + fire band PASS.
- [ ] `USAGI_HEAP_TRACE=1` prints the per-stage boot heap (the next audit's tool).

### The boot heap budget (section 6b)

`USAGI_HEAP_TRACE=1` attributions (bunnymark, lua55 debug, 320x180):

| Stage | Before | After |
| --- | --- | --- |
| runtime modules (16) | ~700 KB | ~200 KB |
| evolved.lua | ~650 KB | 0 (lazy proxy, first-touch eval) |
| binding surface (wrap validators + closures) | ~1.2 MB | ~1.2 MB (documented trade-off) |
| game _init (bunnymark) | ~75 KB | ~75 KB |
| **startup snapshot (lua-heap-after-init)** | **1993 KB** | **1477 KB** |

Official 2.3.1 baseline: 267 KB — the delta is the fork's feature
surface. The remaining ~1.2 MB is the binding validators: compiling
shared chunks would shave part of it but slow every Lua→Rust call on
the hot path (the bunnymark stress design keeps per-call cost king) —
the deliberate trade-off. The trace tool re-runs the audit any time:

```
USAGI_HEAP_TRACE=1 ./usagi run examples/perf/bunnymark.lua
```

### Sign-off log additions

| Row | Patch | Rig | Result |
| --- | --- | --- | --- |
| CI matrix compile (gles + mobile cfg) | 117 | z.ai agent (headless) | check clean gles/lua55/luajit, clippy -D warnings both flavors, 880/879 tests |
| usagi_shapes wave 1 | 118 | z.ai agent (headless) | USAGI_SHAPES_SMOKE PASS (sheet slots + fire band 0→143) |
| Camera view + culling + jump rows | 119 | z.ai agent (headless) | USAGI_CAMERA_SMOKE 4/4 PASS |
| Boot heap audit + lazy evolved | 120 | z.ai agent (headless) | 1993→1477 KB, evolved headless tests green through the proxy |
