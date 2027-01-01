# Usagi Engine - Technical Specification

This document outlines the technical structure, architecture, invariants, and
future plans of the Usagi Engine codebase. It is intended for engine developers
working on the Rust source, and for game makers who want the full behavior
detail behind something `README.md` summarizes.

- For user-facing API documentation, see `README.md`.
- For build processes, dependencies, CI, and release workflows, see `DEVELOPING.md`.
- For the Android guide, see `ANDROID.md`.

## Contents

- [Project Structure](#project-structure)
- [Architecture & Layers](#architecture--layers)
- [Critical Invariants](#critical-invariants)
- [Subsystem Notes](#subsystem-notes)
  - [Draw Context Handoff](#draw-context-handoff)
  - [Audio (SFX & Music)](#audio-sfx--music)
  - [Recolor Cache](#recolor-cache)
  - [Draw Buffers](#draw-buffers)
  - [GPU Compute (desktop Windows/Linux)](#gpu-compute-desktop-windowslinux)
  - [Web (Emscripten) Constraints](#web-emscripten-constraints)
- [Configuration Reference](#configuration-reference)
- [Baseline Version](#baseline-version)
- [Plans for the Future](#plans-for-the-future)

## Project Structure

The codebase is organized into a three-layer split with `session/` as the orchestrator, enforced by dependency rules.

```text
src/
 ├── main.rs                    # thin desktop bin shell (v2.0: lib.rs is the crate root)
 ├── lib.rs                     # module tree + facade; android defines C `main` here
 ├── session/                   # The orchestrator (frame loop, boot, reload, shortcuts)
 │   ├── mod.rs                 # Session struct, re-exports, native/android/web entry
 │   ├── lifecycle.rs           # new(), install_apis()
 │   ├── frame.rs               # frame(), run_update(), run_draw(), blit_and_overlay()
 │   ├── reload.rs              # maybe_reload_assets(): compile gate + asset reload dispatch
 │   ├── reload_watcher.rs      # notify debouncer, path classification (desktop dev only)
 │   ├── reset.rs               # reset_game(), fire_menu_item()
 │   ├── shortcuts.rs           # handle_global_shortcuts(), toggle_fullscreen()
 │   ├── actions.rs             # apply_pause_action()
 │   └── helpers.rs             # Utility functions
 ├── core/                      # Shared subsystems (never depends on session/features/cli)
 │   ├── api/                   # Lua API surface (gfx, input, sfx, music, usagi, etc.)
 │   │   └── gfx/buffer.rs      # Engine-owned draw buffers (both backends)
 │   ├── assets/                # Script, sprite, audio, font loading
 │   │   └── threading.rs       # Capability-gated parallel decode
 │   ├── config/                # Project config parsing and merging
 │   ├── input/                 # Abstract input actions, keymap/padmap, mouse, finger tracker
 │   ├── palette/               # Color palette management
 │   ├── persistence/           # game_id, save, settings, keymap, pad_map
 │   ├── vfs/                   # Virtual File System (disk and bundle backends)
 │   ├── lua/                   # VM factory, FFI-boundary guards (wrap/fallible)
 │   ├── platform/              # Windowing, rendering, icons
 │   ├── draw_context.rs        # Thread-local per-frame draw-handle handoff
 │   ├── effect.rs              # Hitstop, shake, flash, slow-mo
 │   ├── shader.rs              # Deferred shader set/uniform queue
 │   ├── recolor.rs             # Palette-swap texture cache
 │   └── pixels.rs              # CPU pixel readback
 ├── features/                  # Self-contained capabilities (uses core, never session)
 │   ├── pause/                 # Pause menu state machine and UI
 │   ├── tools/                 # Jukebox, tilepicker, save inspector, color palette
 │   ├── capture.rs             # Rolling GIF recorder + PNG screenshots (native only)
 │   ├── menu_items.rs          # usagi.menu_item registry
 │   └── launcher.rs            # No-args drop-target window (native only)
 └── cli/                       # Distribution subcommands (compiled out on android/web)
     ├── mod.rs                 # Cli struct, Command enum, dispatch
     ├── export.rs              # Cross-platform export, bundling, android pipeline
     ├── templates.rs           # Runtime template fetch/verify/extract
     ├── init.rs                # Project bootstrapping
     ├── loveify.rs             # Love2D porting tool
     └── ...
```

## Architecture & Layers

1. **User Lua Game**: `main.lua`, modules, assets.
2. **Lua API Layer** (`core/api/`): Persistent closures registered once. Draw calls reach the render target via `core::draw_context`.
3. **Orchestrator** (`session/`): Frame loop, boot, reload, reset, shortcuts, PauseAction application.
4. **Features** (`features/`): Pause, tools, capture, launcher. Emits `PauseAction`s for side effects.
5. **Core** (`core/`): Shared subsystems.
6. **CLI** (`cli/`): Subcommands. Android and web compile it out entirely (`lib.rs` gates it), so nothing under `src/` may reach `crate::cli` from code that builds on those targets.
7. **Platform/Runtime**: sola-raylib, mlua, OS filesystem.

**Dependency Rule**: `core` ⟵ `features` ⟵ `session`/`cli`. Features never import session. Side effects that need session state are emitted as actions (e.g., `PauseAction`).

The crate root is `src/lib.rs` (v2.0): `main.rs` is a thin desktop bin shell calling `usagi::cli::run()` across the crate boundary, and the library target is what Android compiles into `libusagi.so` (its `main` symbol is defined in `lib.rs`).

## Critical Invariants

1. **Session Field Drop Order**: GPU resources (`rt`, `sprites`, `images`, `recolor`, `shader`) must be declared before `thread` and `rl` in the `Session` struct. Structs drop fields in declaration order; if `rl` drops first, it calls `CloseWindow`, killing the GL context and causing a segfault during texture unloads.
2. **FFI-Boundary Guards (`wrap`)**: `wrap()` arity must exactly equal the raw closure's arity. String parameters must take `LuaString` + `to_string_lossy`, never `String`. Returning `Err` from a typed Rust callback re-raises via `lua_error` across Rust frames, which aborts on Windows MSVC. `wrap` validates in Lua-land so `longjmp` stays inside Lua/C frames. Since wrap v2.3 BOTH flavors build generated fixed-arity validator chunks — the old luajit-only `_usagi_wrap` runtime loop (`select(i, ...)` with the loop variable) was NYI under the LuaJIT recorder and blacklisted, cascading "blacklisted @ usagi/wrap.lua:7" into every wrapped engine call; the JIT-friendliness contract is locked by `wrapped_bindings_stay_jit_compilable_no_wrap_abort`. The full story: `docs/0117-luajit-jit-friendly-guide.md`. `wrap()` arity must exactly equal the raw closure's arity. String parameters must take `LuaString` + `to_string_lossy`, never `String`. Returning `Err` from a typed Rust callback re-raises via `lua_error` across Rust frames, which aborts on Windows MSVC. `wrap` validates in Lua-land so `longjmp` stays inside Lua/C frames.
3. **Persistent Closures & Draw Handoff**: Lua callbacks register once. Draw closures reach the per-frame `RaylibTextureMode` borrow through `core::draw_context`'s thread-local pointer. Never nest a `DrawScope`.
4. **Pause Side Effects**: Scene handlers in `features/pause` are pure. Only `Session::apply_pause_action` touches settings/disk/audio/VM.
5. **Two `ACTION_COUNT` Constants**: `pause::ACTION_COUNT` and `keymap::ACTION_COUNT` must move together with `input::ACTION_NAMES`.
6. **Bitmask Widths**: `KEY_TABLE` <= 128 entries (u128 mask); `InputState` action bitmask <= 32 actions (u32 mask).
7. **F5 Hard Reset**: `reset_game()` rebuilds the Lua VM. Anything persistent must be installed via `install_game_apis` to survive F5.
8. **VFS Boundary**: All asset reads go through `VirtualFs`. Slash-relative paths, no `\`, no `..`.
9. **Draw-buffer addresses never travel through Lua numbers**: `gfx.buffer_addr` returns a lightuserdata (type `"userdata"`), and `buffer.rs` pins the buffer in the Lua registry for the session so a cached pointer can never dangle. A Lua number is a double; pointer bits above 2^53 silently truncate. See [Draw Buffers](#draw-buffers).
10. **Decode workers never touch GL or Lua**: `core/assets/threading.rs` runs pure CPU decode only; GPU upload happens on the main thread. Every spawn is gated behind `emscripten_has_threading_support()` on web. See [Web (Emscripten) Constraints](#web-emscripten-constraints).
11. **Live reload skips, never half-applies, on a compile error**: the reload seam compiles every changed `.lua` (same VFS read, same preprocessor, same chunk names) before clearing `package.loaded`; a failure leaves the running game untouched. The searcher's Rust closures stay infallible (invariant 2) — the reload identity rewire + merge run in Lua land via a registry-stored helper chunk.

## Subsystem Notes

### Draw Context Handoff
`run_draw` enters texture mode, then `DrawScope::set(ptr)` stashes the borrow in a thread-local. Persistent gfx closures call `with_draw(f)`, which reconstitutes `&mut RaylibTextureMode` and runs `f`. Outside `_draw` the cell is empty, raising a catchable Lua error.

On Android the blit composes with the sola glue's window sync
(`sola_android_sync_window`, fork v1.7): the glue re-adopts the live
ANativeWindow size on INIT_WINDOW / rebind / WINDOW_RESIZED and leaves the
identity screen-scale matrix in place, so the engine's per-frame
`game_view_transform` is the only fit layer. See
`docs/0120-android-screen-fit.md` for the root-cause chain and the fit
contract.

### Audio (SFX & Music)
- **SFX**: 8-voice pools per sound (round-robin steal). `VoicePool.aliases` must drop before `base` (field order is load-bearing).
- **Music**: Bytes are intentionally leaked (`Box::leak`) because raylib's decoders hold a raw pointer into the buffer and re-read it on every `update_stream`. `music.update()` must run every frame.

### Live Reload (desktop dev only)

The script part of `maybe_reload_assets` is a three-stage seam, and its
behavior is observable from Lua (the tests in `core/assets/tests.rs` drive
exactly these stages headlessly — no window needed):

1. **Accumulate + compile.** The watcher's `.lua` paths (slash-normalized at
   classify time so Windows events pass `read_file`'s backslash guard) land
   in `Session::pending_lua`. Before anything is cleared,
   `assets::compile_scripts` compiles — never runs — every pending path
   through the same VFS read, preprocessor, and chunk naming a real load
   uses. Deleted files and `---@meta` stubs are skipped. Any compile failure
   reports `reload skipped (compile): <file>: <error>` through the usual
   log + overlay channel and returns early; the pending set survives so the
   next good save applies the whole backlog.
2. **Clear with a stash.** `clear_user_modules` drops every VFS-resolvable
   `package.loaded` entry, but first moves each dropped table into a Lua
   registry table (`usagi.old_modules`). `package.preload`-backed names are
   neither dropped nor stashed: they aren't file-backed, and dropping them
   would re-run the preload function on every save.
3. **Re-run + rewire + merge.** `load_script` re-executes the entry chunk.
   When `require` hits a stashed module, the searcher hands require a
   Lua-side wrapper (compiled once into `usagi.reload_wrapper`) that runs
   the fresh chunk, rewires it onto the old identity, then merges. Rewiring
   exists because the merge alone splits a module in two: the re-run chunk's
   closures still close over the fresh table it built, so `M.refresh()`
   style runtime fields were written to an orphan nobody reads while every
   pre-save reference kept reading the old table (observed live as permanent
   `nil` fields and per-frame arithmetic errors in an ECS game after its
   first save). The wrapper walks the fresh return value — its fields, its
   metatable, and the upvalue graph of every reachable closure, which is
   where chunk-local helpers like a `build_groups()` that assigns
   `World.TICK` hide — and rebinds every upvalue that still points at the
   fresh table to the old one (`debug.getupvalue`/`setupvalue`; shared
   upvalue boxes make the first rebind stick for all closures sharing it).
   Only then does the merge run: fields onto the OLD table (rawset/rawget
   only, both metatables stripped during the merge so `__pairs`/`__newindex`
   guards can't interfere), removes keys missing from the new chunk, replaces
   nested tables wholesale, adopts the new metatable, and returns the old
   table so require caches the old identity. Non-table modules and shape
   changes replace wholesale, exactly as before. Stash entries a reload
   never re-required stay put, so a lazy require much later still merges
   into the old identity. F5 rebuilds the VM, so the stash never crosses a
   reset.

`usagi.menu_item` replaces by label (`features/menu_items.rs`): same-label
registration swaps the registry callback in place and keeps the position,
exempt from the 3-item cap — top-level menu registration re-runs on every
save and must be idempotent. New labels still append and still respect the
cap.

### Recolor Cache
`*_swapped` draws parse `{[from]=to}` swap tables, resolve source pixels to target palette slots, and upload to GPU textures keyed by `(kind, source id, swaps hash)`. Returns non-owning `WeakTexture2D` views. Must be drawn within the same frame; `tick`/`clear` run at frame start and can evict entries.

### Subsystem Tick Seam (`__usagi_tick`)

Engine-shipped Pure-Lua subsystems (`timer`, later `tween`/`anim`) tick
without the game pumping them. `runtime/tick.lua` installs the dispatcher as
the `__usagi_tick` global (underscore: not game-facing); `setup_api` wires it
right after `util` and then each subsystem module, whose eval-time tail
appends `{ name, fn }` to `__usagi_tick.order` — wiring order is tick order,
and runtime files never re-run on live reload so entries never duplicate. The
session caches the `run` function per VM (`Session::tick_run`, refreshed on
the F5 VM swap beside `_update`/`_draw`) and calls it inside the hitstop gate
immediately before `run_update` with the same scaled dt — errors surface
through `record_err` exactly like an `_update` error. When `config.fixed_update`
is set the same seam is invoked once per fixed step instead (see the
Fixed Stepper note and docs/0003 P2.11); the contract never changes, only the
cadence. Subsystems are documented for games in README (each ships meta stubs,
a shim-registry row per docs/0113 T1 — the shim code itself is decoupled —
an example, and an android
probe row); the seam itself is absent from cheatsheet and meta stubs on
purpose.

### Draw Buffers

`core/api/gfx/buffer.rs` owns the highest-throughput sprite draw path: the engine holds a flat `f32` buffer, the game fills positions into it, and `gfx.sspr_batch_buf` / `gfx.img_sspr_batch_buf` emit one draw call from it. The API surface is identical on both backends; the fill mechanism is the per-backend internal, and it lives here, not in game code:

- **LuaJIT** fills through the FFI: `ffi.cast("float*", gfx.buffer_addr(buf))` with plain JIT-compiled stores — zero crossings per sprite. `gfx.buffer_addr` returns a lightuserdata so the pointer rides LuaJIT's full 64-bit slot verbatim (invariant 9).
- **Lua 5.5** has no FFI, so the engine registers `buf:put(slot, x, y)` (one crossing per sprite, no table traffic) and `buf:pack(bytes)` (bulk fill from a `string.pack` blob, one crossing per frame) on the buffer userdata under both features.
- Buffers are pinned for the session in the Lua registry (`create_registry_value`): the address stays valid even if the game drops its last reference, so a cached `float*` can never dangle mid-frame. Capacity is fixed at creation; `count` is validated against capacity before any draw.
- Validation errors (`put` out of range, `pack` of a non-multiple-of-4 length or over capacity) fire before any draw work, same as the count check on the draw path.

### GPU Compute (desktop Windows/Linux)

`core/api/gfx/gpu.rs` exposes rlgl's compute pipeline to Lua: `gfx.gpu_caps` /
`compute_load` / `compute_uniform` / `compute_dispatch`, the SSBO API
(`ssbo_create` / `write` / `read` / `copy` / `size` / `unload`), and
`gpu_points_draw` — a stock vertex-pulling program that renders N quads in one
draw call straight from a binding-0 SSBO (layout: 6 f32 per particle, x y r g b
a). The design constraints:

- **Availability is cfg-split, not runtime-only.** rlgl compiles the compute
  API only under `GRAPHICS_API_OPENGL_43`, and the GL 4.3 symbols would be
  missing from the raylib static lib on GL 3.3 / ES2 builds — an unconditional
  reference would break the Android/web link. The engine's `build.rs` emits
  `has_compute` for desktop Windows/Linux (mirroring the fork's desktop GL 4.3
  default); every GL body in `gpu.rs` has a `#[cfg(has_compute)]`
  implementation and a `#[cfg(not(has_compute))]` stub, so stub targets never
  emit a 4.3 symbol reference. The Lua surface is identical everywhere: the
  stub arm raises a catchable error naming the backend, and `gpu_caps().compute`
  is the documented probe.
- **The fork is the context story.** The sola-raylib fork's build.rs picks
  `OPENGL_VERSION=4.3` for desktop Windows/Linux (CMake's fallback was 3.3,
  which compiles compute out and would leave glad's 4.3 entry points NULL).
  macOS (GL ≤ 4.1), Android/Web (GLES2), and the `gles` feature build stay
  untouched. `DEVELOPING.md` documents the sync requirement between the fork
  default and the engine's `has_compute` flag.
- **GL state discipline mirrors `vb.rs`.** Dispatches bind their program +
  SSBOs, barrier, dispatch, then restore the default program and unbind; the
  points draw flushes raylib's pending batch first (painter's order), barriers,
  draws through the engine's stock program with the render target's current
  MVP, and restores. The resting GL state after every call matches what
  raylib's own draws leave behind.
- **Barriers live in the engine.** A GPU barrier (storage + image-access +
  texture-fetch bits) sits between every compute-side write and its consumers
  (next dispatch, `ssbo_read`, any GPU draw, and raylib's own texture
  sampling — the post-dispatch barrier covers consumers the engine does not
  control) — games never issue `glMemoryBarrier` from Lua.
- **Handles are GC-unloaded userdatas.** `GpuProgram` / `Ssbo` delete their GL
  object on drop; an explicit `*_unload` zeroes the id first, so unload +
  drop never double-deletes. Creation paths that fail mid-build release
  everything they allocated before erroring.
- **Headless verification.** Mesa llvmpipe (GL 4.5 core, compute included)
  runs the whole pipeline under xvfb; `examples/gpu/gpu_particles` ships a smoke
  mode (`USAGI_GPU_SMOKE=1`) that asserts compute movement via `ssbo_read`
  and rasterization via `get_px`, then prints `GPU-SMOKE PASS/FAIL`, and
  `examples/gpu/dandelion.lua` ships the draw-family equivalent
  (`USAGI_DANDELION_SMOKE=1`, prints `DANDELION-SMOKE PASS/FAIL`). See
  `DEVELOPING.md` for the exact commands.

#### GPU Batch Draws + Image Binding (v2.0 of `gpu.rs`)

The stock batch draw family is the engine-syntax twin of the CPU geometric
batches (`gfx.gpu_pxs_draw` / `gpu_lines_draw` / `gpu_rects_fill_draw` /
`gpu_circs_fill_draw` / `gpu_tris_fill_draw`) plus the rotation-0 sprite twin
of `sspr_batch_buf` (`gfx.gpu_sspr_draw`). Design notes:

- **The SSBO row IS the Lua batch entry flattened** (see the stride consts
  + their doc comment in `gpu.rs`): one f32 per field, in the same field
  order the CPU batch tables use. Colors are palette slots, not raw floats —
  the generated shaders embed a `batch_color` lookup that mirrors
  `palette::lookup` + `shape_color` (slot 0 white, out-of-range magenta,
  alpha multiplies the slot's alpha).
- **The ACTIVE palette is baked into each program** as a `u_pal[N]` uniform
  array, uploaded once at first-draw build time (the palette is fixed per
  session — `palette.png` loads before any Lua runs). The array is capped at
  `MAX_PALETTE_SLOTS` (224, the GL 4.3 uniform-vector minimum with margin);
  a longer palette errors on first draw with the CPU fallback named.
- **One builder, six families.** `build_stock_program` compiles a VS/FS pair
  and a VAO whose single attribute is a per-vertex float INDEX into the
  instance's record (0..5 quads, 0..2 triangles, 0..1 line endpoints).
  Divisor stays 0 — the points draw's llvmpipe lesson (see
  `GPU-NOTES`/commit history): divisor 1 walks the index table past its six
  entries and every later instance degenerates, and attribute-LESS draws
  rasterize nothing on llvmpipe.
- **Sprite UVs reuse `rlgl.rs::batch_uv`**, so negative source extents flip
  exactly like the CPU path, and the texture protocol (rlSetTexture /
  rlActiveTextureSlot / rlEnableTexture, reset after) mirrors `vb.rs`'s
  flush — the same discipline DrawTexturePro keeps.
- **Image binding** (`gfx.sheet_bind` / `gfx.image_bind` /
  `gfx.image_unbind`) wraps `rlBindImageTexture` (compiled only under
  GL 4.3; the call site is has_compute-gated like every other GL body).
  Bindings persist until unbound, `unit` is validated 0..=7 (the GL 4.3
  minimum of 8 image units), and `format` accepts "auto" (the texture's
  recorded PixelFormat) or the uncompressed raylib format names — compressed
  formats have no image-unit mapping and are rejected. Bind errors name the
  missing image instead of leaving the unit stale (`gfx.img`'s silent
  no-op is a draw semantics, not a bind semantics).

### Web (Emscripten) Constraints

- No CLI, tools, update, or capture.
- `localStorage` persistence (main-thread sync API; `usagi.save` / `usagi.load` stay on the main thread).
- Fullscreen forced off at load (browser gesture requirement).
- **Never call `WindowShouldClose()` on web.** raylib's web backend implements it as `emscripten_sleep(12); return false;` — a blocking wait that needs ASYNCIFY. `Session::frame` cfg-guards the call out on emscripten; quit requests flow through the explicit `should_quit` / `lua_quit_requested` flags. `set_target_fps` stays native-only for the same reason.
- **No ASYNCIFY is linked.** A wasm build only needs Asyncify if C code blocks on the main thread, and nothing on this path does: the frame loop is browser-driven (`emscripten_set_main_loop_arg`), `window_should_close` is cfg'd out, and miniaudio's web backend runs the ScriptProcessorNode path, which creates the AudioContext synchronously inside one EM_ASM and never sleeps. (The `emscripten_sleep(1)` busy-wait sometimes cited lives in miniaudio's AudioWorklet branch, which only builds when `MA_ENABLE_AUDIO_WORKLETS` is defined alongside `-sAUDIO_WORKLET=1 -sWASM_WORKERS=1` — not the case here.) If either assumption changes, the wasm aborts loudly (`unreachable: blocking wait`), not silently.
- **Decode workers.** The build links `-sUSE_PTHREADS=1` + `PTHREAD_POOL_SIZE=navigator.hardwareConcurrency` (workers pre-spawned before `main`) with a 2GB `MAXIMUM_MEMORY` cap, and sets `-pthread` on every C compile (env `CFLAGS_*` for cc-rs deps; the `SOLA_WEB_PTHREADS=1` opt-in for sola-raylib's CMake flags). The named-image batch (`core/assets/sprite/library.rs`) decodes across the worker pool via `core/assets/threading.rs::decode_parallel`; GPU upload stays on the main thread. Capability is set by the page, before the runtime boots: pthread workers receive their shared `WebAssembly.Memory` over postMessage, and Chromium refuses that transfer on a non-cross-origin-isolated page (Firefox only excepts localhost), which kills the runtime before any engine code runs. `web/shell.html` probes transferability with a throwaway blob worker and shows the hosting fix on screen instead of a dead page; the engine-side `emscripten_has_threading_support()` gate remains as the guard on every `pthread_create` the engine issues.
- **Hosting for workers**: serve the page with `Cross-Origin-Opener-Policy: same-origin` + `Cross-Origin-Embedder-Policy: require-corp`. On itch.io: Embed options → Frame options → "SharedArrayBuffer support". Without them the runtime cannot start at all (not a degrade-to-sequential path); `web/shell.html` says so on the overlay.
- **Not threaded, on purpose**: Lua (the VM is single-threaded by design), raylib's GL context and frame loop, OGG/Vorbis decode (raudio's global device state is not thread-safe), and `usagi.save` / `usagi.load` (localStorage is a main-thread API). Threading the interpreter or the renderer is a different tier of work entirely.

## Configuration Reference

The deep behavior detail behind the config keys `README.md` summarizes. Config sources merge per field with precedence frontmatter > `usagi.conf` (a `_config()` Lua hook would rank last; see below). Values are strings, coerced per field; blank lines and `#` comments in `usagi.conf` are ignored. Config is read once at startup and cached — editing it while running changes nothing until restart.

- **`name`** — display name. Drives the window title bar, the macOS `.app` bundle directory (`Sprite Example.app`), the Info.plist `CFBundleName` / `CFBundleDisplayName`, and (after slugging to ASCII kebab-case) the archive filenames + Linux/Windows binary names produced by `usagi export`. Defaults to the project directory name (`examples/basics/shapes/main.lua` → "shapes"); falls back to "Usagi" if no path is available.
- **`pixel_perfect`** (default `false`) — when `true`, the game renders at integer scale multiples only (1×, 2×, 3×, ...) with black letterbox bars filling any leftover window space. When `false`, the game scales at any factor that fits the window while preserving the game's aspect ratio, so bars only appear on the axis with extra room, never distorting the image. The default is `false` because at common fullscreen resolutions (720p, 1080p, 4K) the game's 320×180 native size lands on an integer multiple anyway, and it still looks good in windowed mode.
- **`game_id`** — reverse-DNS string like `com.brettmakesgames.snake`, namespaces save data and the macOS bundle identifier. Optional.
- **`icon`** — 1-based tile index into `sprites.png`, used as the window icon and (on `usagi export --target macos`) the `.app` icon: the tile is scaled up and packed into `Resources/AppIcon.icns`. Optional, defaults to the Usagi bunny.
- **`sprite_size`** (default `16`) — side length, in pixels, of one cell in `sprites.png`. Drives `gfx.spr` indexing, the tilepicker tool's grid, and the window-icon slicer. `sprites.png` must use a multiple of this value on both axes; the window icon falls back to the default when the layout doesn't fit. Flows into `usagi.SPRITE_SIZE`.
- **Sheet dimension ceiling** — keep `sprites.png` within **8192px on each axis**. GPUs cap texture dimensions (usually 16384 on desktop, but often 8192 or less on web and older hardware); a sheet past the limit uploads clamped, so any sprite sourced beyond it renders as a black square with no error. Lay out hundreds of frames as a grid of rows rather than one very wide row; the engine logs a warning at load when a sheet is too large.
- **`game_width` / `game_height`** (default `320` / `180`) — the game's render resolution. The internal render target is sized to these dimensions; the window upscales to fit, preserving aspect ratio. Tested range is roughly 320x180 to 640x360. Outside that, the pause-menu and tools UI are pixel-fixed and may overflow at very small sizes or look sparse at very large ones. Sprite size (`usagi.SPRITE_SIZE`, 16) and the bundled font (5x7) don't scale with the resolution, so a 1280x720 game has tiny sprites and tiny text relative to the screen. The web export templates the canvas backing-store and aspect ratio from the configured resolution, so non-16:9 / non-default games ship correctly with the default shell and embed cleanly in itch at any iframe size.
- **`sprite_atlas`** (default `true`) — packs every `sprites/<name>.png` into 2048x2048 atlas pages at load, so N named images cost ~4 texture binds per frame instead of N (the baked-particles Android regression; `docs/0121-named-image-perf.md`). Oversize images and the g3d repeat-wrap paths keep full-size textures. `false` = the exact pre-atlas GPU shape (per-image textures).
- **`bind_<action>`** (default: none) — project-level default bindings, `bind_left/right/up/down/btn1..btn6/start = KEY_A, KEY_B` (first token = primary). Rows replace that action's default keyboard row while the gamepad columns stay built-in; the pause menu's runtime remap layers on top exactly as before. Row-wise merged across frontmatter/usagi.conf (frontmatter wins its own rows). Tokens validate against the Lua key names; an unknown token warns and the row falls back to the default.
- **`pause_menu`** (default `true`) — when `true`, the engine intercepts Esc / P / Enter / gamepad Start to open the built-in pause overlay. Set to `false` and those keys flow through to user code so the game can roll its own menu with `usagi.menu_item`, `usagi.toggle_fullscreen`, `usagi.quit`, and the `input.key_*` APIs. Disabling also turns off the keyboard remap UI, the Input Tester, and gamepad-driven menu nav (sub-views of the same overlay), and `usagi.menu_item` registrations no longer render.
- **`initial_fullscreen`** (default `false`) — when `true`, the game launches in fullscreen. This only sets the default for a player's first launch; once they toggle fullscreen from the pause menu, that saved preference wins on later launches.
- **`gif_length`** (default `5`) — length in seconds of the rolling GIF capture (Ctrl/Cmd+G, `usagi dev` builds only). Longer recording time leads to higher resource usage and performance drain while the engine gathers frame data. `0` disables GIF recording in all builds, removing the small overhead.
- **`fixed_update`** (default unset) — opt-in fixed timestep; the loop-contract knob behind the [README section](README.md#fixed-timestep-opt-in). Accepts decimal seconds or a `num/den` fraction in `usagi.conf` / frontmatter (the fraction form exists because `1/60` is the common value; `_config()` accepts Lua numbers only). Unset, the frame loop is today's variable-dt path bit for bit — the accumulator does not exist, `_draw` gets one argument, and no test or game can observe a difference. Set, each rendered frame feeds its scaled dt into an accumulator and runs `(steps) x (subsystem tick seam, _update)` with dt exactly the step:
  - The subsystem seam (`__usagi_tick`) is invoked once per step, not per frame — a 2 s `timer.after` is 120 steps at 1/60 regardless of frame rate. Timer/tween/anim/spatial/draw/preload/i18n/save-slots/effect-transition all inherit this cadence unchanged; the seam itself was not modified.
  - `_draw(dt, alpha)` receives the leftover accumulator divided by the step (0..1) as a second argument for interpolation; the accumulator keeps the sub-step remainder across frames, so alpha is continuous. When a frame runs 0 steps, alpha is the full accumulated remainder (leftover plus that frame's unconsumed dt), not 0 — games should read it as "how far between prev and curr to draw", not as an update indicator.
  - `MAX_STEPS = 5` bounds the spiral of death: a frame that cannot drain its accumulated time within 5 steps drops the remainder, zeroes the accumulator, and logs one warning per overrun episode (the latch clears on the first clean frame, so a sustained slow device logs once, not per frame). The dropped time is lost game time by design — catching up unbounded is the failure mode the cap exists to prevent.
  - Slow-mo scales the accumulator input (frame-rate-independent slow-mo); hitstop and the pause/focus gates skip accumulation entirely, matching where the variable-dt path already skipped. F5 resets the accumulator with the fresh run — game time never crosses a reset.
  - Real-time vs stepped: `usagi.elapsed`, `effect.transition`, `input.rumble`, and audio playback stay wall-clock (the engine ticks effects with real dt before the update branch; the audio device is outside the loop). Stepped delays belong to `timer`.
  - Interaction notes: queue `draw.*` descriptors from `_draw` (once per frame) or call `draw.flush()` — `_update` running N times per frame would otherwise queue N copies; `preload.step`'s budget is per call, so call it from `_draw` for a per-frame budget; a later `physics` subsystem rides the game's step when set (one accumulator, not two).
  - Read once at startup like every config key (cached for the session; F5 does not re-resolve config). All platforms: yes — pure loop logic with no platform gates.

### Deprecated: `_config()`

Older games return a config table from a global `_config()` function. This still works but is deprecated: it forces the engine (and `usagi tools` / `usagi export`) to boot a Lua VM just to read config, and it has a load-order footgun where top-level reads of `usagi.GAME_W` see the default before `_config()` runs. `_config()` has the lowest precedence (frontmatter, then `usagi.conf`, then `_config()`), and Usagi logs a deprecation warning when it's present. Move settings to `usagi.conf` or frontmatter.

## Baseline Version

The specification above describes the codebase as of **v2.2.4** (Rust edition 2024, Lua 5.5 default / LuaJIT opt-in via Cargo features, sola-raylib 6.4.x rlyrvra fork). The structural three-layer refactor is complete; old crate-root paths are superseded by `crate::core::*` / `crate::features::*` / `crate::cli::*`.

## Plans for the Future

Ordered by expected value, not urgency. Each item names what it unlocks and what it costs.

**1. iOS export.** Usagi already cross-compiles a game into a NativeActivity cdylib for Android (`export.rs` builds + packs the APK in-process). The same architecture maps to iOS: a `usagi export --target ios` that builds the engine as a static/cdylib against raylib's iOS-capable platform layer and wraps it in an Xcode project (or a cargo-built static lib + generated Swift shell). raylib's SDL/desktop backends run on iOS today. This is the one platform where "the engine already runs the game from a bundle on a phone OS" is true but shipping is missing. Effort: L — signing/provisioning is the real cost, not code. Reach gain: the largest single-market gap in the current matrix.

**2. wgpu / WebGPU renderer in sola-raylib.** WebGPU is shipped by default in all four engine lines (Chrome/Edge 113+, Firefox 141+ Windows / 145+ Apple Silicon, Safari 26), roughly 89% coverage with gaps on Linux desktops, Windows-on-ARM, older Android. raylib itself has no WebGPU backend; the community discussion (raysan5/raylib #4505) sketches the split needed: core modules + pluggable graphics backend. wgpu targets Dawn/wgpu-native through the converging `webgpu.h`, so the same backend can serve native later.

Honest assessment for Usagi: the renderer is already one draw call per batch; the emscripten GL→WebGL translation overhead sits mostly on rare calls now. A wgpu backend is worth it for (a) removing the GL shim entirely, (b) compute on **web** — desktop Windows/Linux got it through the GL 4.3 path (`core/api/gfx/gpu.rs`; WebGL2 has no compute, so web is the gap the wgpu backend would close), (c) longevity — not for an immediate frame-rate jump. Effort: large (an rlgl-equivalent surface in sola-raylib, texture/shader stack rework, `gles`-feature-style parity). Sequence it after a WebGL2 measurement so the comparison baseline is fair.

**3. Threading the remaining web decode targets.** PNG decode (the named-image batch) runs on pthread workers today. OGG/Vorbis decode and `usagi.save` / `usagi.load` stay on the main thread: raudio's global device state is not thread-safe for concurrent decode calls, and localStorage is a main-thread-only API. Both are moveable with real engineering — an off-thread vorbis decode that hands PCM to the audio thread, and an IDBFS-backed async save — and both are C-tier changes to subsystems that currently work everywhere, so they wait for a need (a game whose boot is audio-bound) rather than for curiosity.
