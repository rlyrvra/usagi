# Android API Probe

Exercises **every public engine API** declared in `meta/*.lua` and reports
PASS/FAIL per call — on the screen and in the log. Built to answer "exactly
which API call is broken on this device/flavor" with one install, instead of
"somewhere in _init".

## What it touches

| Phase | Surface |
| --- | --- |
| init | `usagi.GAME_W/GAME_H/SPRITE_SIZE/PLATFORM/IS_DEV/IS_RELEASE/elapsed`, `usagi.measure_text`, `usagi.dump`, **`usagi.save` → `usagi.load` round-trip** (the Android data-dir probe), `usagi.to_json`, `usagi.read_json`, `usagi.read_text`, `usagi.menu_item`, `usagi.clear_menu_items`, `usagi.toggle_fullscreen`, `usagi.is_fullscreen`, `usagi.console_cmd`, `sfx.play/play_ex/stop/stop_all/is_playing`, `music.play/loop/mutate/play_ex/stop`, the whole `util` math kit incl. `util.ease.*`, the **`evolved` ECS** (id/spawn/set/get/has/remove/clear/each/clone/destroy/alive/builder/execute/process), `timer.clear`, `tile.from_grid/set_row`, `spatial.query_circle`, `i18n.locales` |
| update | every `input.*` read (actions, mouse, keys, touch, mapping/source, cursor visibility), `effect.hitstop/screen_shake/flash/slow_mo/stop`, the shapes Fire/Follow calls, the timer/tween/anim/spatial/tile/nav subsystem round-trips, `camera.set/push/pop` **+ the v1.7 camera extras** (`set_zoom`, `view`, `bounds`, `follow`/`tick`), `anim.auto/frame/halt`, `audio.bus_volume/duck/mute` |
| draw | every `gfx.*` primitive, batch, extended, image, palette-swap variant, pixel reads, **the wave-1 outline families** (arc, bez2/bez3, capsule, elli, ngon, pie, rrect, poly + `_ex`/fill/batch forms), `tri_ex`/`tris_ex`, the shapes fills/effects/ambients/faux-3D rows, the **wave-4 `g3d` surface** incl. `line`/`tri_fill`, the **render targets** (deferred poll), the **palette family** (deferred poll — `palette_use` is refused inside `_draw`), `shader_chain`, the **GPU family with probe-then-call semantics** (`gpu_caps` gates; compute rows SKIP naming the backend on Android/web/gles and run on desktop GL 4.3; the shader particle pool row runs wherever `caps.particles` is true), the LuaJIT FFI draw-buffer family (`gfx.buffer` / `gfx.buffer_addr` / `gfx.sspr_batch_buf` / `gfx.img_sspr_batch_buf` — SKIP rows on the lua55 flavor), and `gfx.shader_set("probe")` + `gfx.shader_uniform`, **`draw.flush`** |

`usagi.quit` is intentionally never called (it ends the app).

## Reading the results

- Header line 1: the Lua backend (`_VERSION`, plus `jit.version` on the
  LuaJIT flavor) — so you always know which flavor you are looking at.
- Header line 3: `pass N fail M skip K page X`. Rows are green/red/yellow.
- Tap the screen or press BTN1 to page through the results (18 rows/page).
- The first page also draws one live sample of each primitive family, so a
  rendering problem is visible, not just reported.
- Every result also goes through `print()`, so the full transcript is in:

```
adb logcat -s usagi
```

## Why the harness is shaped this way

- **Results live in top-level state**, not in globals set by `_init`. An
  `_init` that dies at its first probe still leaves `_draw` something to
  render (the notetris failure mode: `attempt to index a nil value (global
  'State')` in `_draw`).
- **Every probe is `pcall`-wrapped.** One broken API cannot abort the
  suite; it becomes a FAIL row with the error text truncated to one line.
- **Probes are phase-tagged** because the engine gates calls: `gfx.*`
  drawing errors outside `_draw`, input reads and effect calls belong to
  `_update`. The tag (`init`/`upd`/`draw`) prefixes each row.

## Assets it needs (all included)

`sprites.png` (2 tiles), `sprites/probe.png` (named-image probes),
`sfx/probe.wav`, `music/probe.ogg`, `shaders/probe.fs` + `shaders/probe_es.fs`
(post-process probe shader), `data/probe.json`, `data/probe.txt`.

## The save/load probe

`game_id = com.usagiengine.androidprobe` is set in `usagi.conf`, so
`usagi.save`/`usagi.load` run for real: a table with a nested table and an
array is written, read back, and field-compared. On Android this exercises
the app-private data dir (`<files>/<game_id>/save.json`) end to end; on
desktop it lands in the OS data dir. If this row FAILs, everything else is
suspicious too — persistence is shared by saves, settings, keymaps, and
pad maps.

## Exporting it

```
usagi export --target android .            # lua55 flavor
usagi export --target android --luajit .   # luajit flavor (requires the -luajit runtime template)
```

Install with `adb install -r export/android-probe-android.apk` (name varies
with `name` in `usagi.conf`), or sideload the produced APK.
