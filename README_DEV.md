# Usagi Engine - Technical Specification

This document outlines the technical structure, architecture, and invariants of the Usagi Engine codebase. It is intended for engine developers working on the Rust source. 

- For user-facing API documentation, see `README.md`.
- For build processes, dependencies, CI, and release workflows, see `DEVELOPING.md`.

## Project Structure

The codebase is organized into a three-layer split with `session/` as the orchestrator, enforced by dependency rules.

```text
src/
 ├── main.rs                    # CLI parse, fused-bundle detect, dispatch
 ├── session/                   # The orchestrator (frame loop, boot, reload, shortcuts)
 │   ├── mod.rs                 # Session struct, re-exports
 │   ├── lifecycle.rs           # new(), install_apis()
 │   ├── frame.rs               # frame(), run_update(), run_draw(), blit_and_overlay()
 │   ├── reload.rs              # maybe_reload_assets()
 │   ├── reset.rs               # reset_game(), fire_menu_item()
 │   ├── shortcuts.rs           # handle_global_shortcuts(), toggle_fullscreen()
 │   ├── actions.rs             # apply_pause_action()
 │   └── helpers.rs             # Utility functions
 ├── core/                      # Shared subsystems (never depends on session/features/cli)
 │   ├── api/                   # Lua API surface (gfx, input, sfx, music, usagi, etc.)
 │   ├── assets/                # Script, sprite, audio, font loading
 │   ├── config/                # Project config parsing and merging
 │   ├── input/                 # Abstract input actions, keymap/padmap, mouse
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
 └── cli/                       # Distribution subcommands
     ├── mod.rs                 # Cli struct, Command enum, dispatch
     ├── export.rs              # Cross-platform export and bundling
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
6. **CLI** (`cli/`): Subcommands.
7. **Platform/Runtime**: sola-raylib, mlua, OS filesystem.

**Dependency Rule**: `core` ⟵ `features` ⟵ `session`/`cli`. Features never import session. Side effects that need session state are emitted as actions (e.g., `PauseAction`).

## Critical Invariants

1. **Session Field Drop Order**: GPU resources (`rt`, `sprites`, `images`, `recolor`, `shader`) must be declared before `thread` and `rl` in the `Session` struct. Structs drop fields in declaration order; if `rl` drops first, it calls `CloseWindow`, killing the GL context and causing a segfault during texture unloads.
2. **FFI-Boundary Guards (`wrap`)**: `wrap()` arity must exactly equal the raw closure's arity. String parameters must take `LuaString` + `to_string_lossy`, never `String`. Returning `Err` from a typed Rust callback re-raises via `lua_error` across Rust frames, which aborts on Windows MSVC. `wrap` validates in Lua-land so `longjmp` stays inside Lua/C frames.
3. **Persistent Closures & Draw Handoff**: Lua callbacks register once. Draw closures reach the per-frame `RaylibTextureMode` borrow through `core::draw_context`'s thread-local pointer. Never nest a `DrawScope`.
4. **Pause Side Effects**: Scene handlers in `features/pause` are pure. Only `Session::apply_pause_action` touches settings/disk/audio/VM.
5. **Two `ACTION_COUNT` Constants**: `pause::ACTION_COUNT` and `keymap::ACTION_COUNT` must move together with `input::ACTION_NAMES`.
6. **Bitmask Widths**: `KEY_TABLE` <= 128 entries (u128 mask); `InputState` action bitmask <= 32 actions (u32 mask).
7. **F5 Hard Reset**: `reset_game()` rebuilds the Lua VM. Anything persistent must be installed via `install_game_apis` to survive F5.
8. **VFS Boundary**: All asset reads go through `VirtualFs`. Slash-relative paths, no `\`, no `..`.

## Subsystem Notes

### Draw Context Handoff
`run_draw` enters texture mode, then `DrawScope::set(ptr)` stashes the borrow in a thread-local. Persistent gfx closures call `with_draw(f)`, which reconstitutes `&mut RaylibTextureMode` and runs `f`. Outside `_draw` the cell is empty, raising a catchable Lua error.

### Audio (SFX & Music)
- **SFX**: 8-voice pools per sound (round-robin steal). `VoicePool.aliases` must drop before `base` (field order is load-bearing).
- **Music**: Bytes are intentionally leaked (`Box::leak`) because raylib's decoders hold a raw pointer into the buffer and re-read it on every `update_stream`. `music.update()` must run every frame.

### Recolor Cache
`*_swapped` draws parse `{[from]=to}` swap tables, resolve source pixels to target palette slots, and upload to GPU textures keyed by `(kind, source id, swaps hash)`. Returns non-owning `WeakTexture2D` views. Must be drawn within the same frame; `tick`/`clear` run at frame start and can evict entries.

### Web (Emscripten) Constraints
- No CLI, tools, update, or capture.
- `localStorage` persistence.
- Fullscreen forced off at load (browser gesture requirement).
- Never call `WindowShouldClose()` on web (parks wasm for 12ms via `emscripten_sleep`).
- ASYNCIFY linked only for miniaudio's one-time WebAudio init.

## Refactor
The structural refactor is complete as of v1.5.0. Old crate-root paths stay valid via the compatibility facade in `main.rs` but new code should use `crate::core::*` / `crate::features::*` / `crate::cli::*`.