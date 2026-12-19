# Developing Usagi

Guide to how to work on the engine. For the engine's architecture and
invariants see `README_DEV.md`; for the player/game-maker Android guide see
`ANDROID.md`.

## Contents

- [Style](#style)
- [Dependencies](#dependencies)
- [Third-party Licenses](#third-party-licenses)
- [Adding New Functions and Constants](#adding-new-functions-and-constants)
- [Docs](#docs)
- [Local](#local)
- [Adding Lua API Bindings](#adding-lua-api-bindings)
- [GPU Compute Internals (`core/api/gfx/gpu.rs`)](#gpu-compute-internals-coreapigfxgpurs)
- [Testing the Web Build Locally](#testing-the-web-build-locally)
- [CI (`.github/workflows/ci.yml`)](#ci-githubworkflowsciyml)
- [Releases (`.github/workflows/release.yml`)](#releases-githubworkflowsreleaseyml)
  - [Release Prep](#release-prep)
  - [Tagging](#tagging)
  - [Publishing the Release](#publishing-the-release)
  - [Release Artifacts](#release-artifacts)
  - [Android release artifacts (`release-android.yml`)](#android-release-artifacts-release-androidyml)
  - [Update itch.io](#update-itchio)
  - [Update Homebrew](#update-homebrew)
  - [Post Release](#post-release)
- [Build Environment Notes](#build-environment-notes)
- [Web Build (wasm32-unknown-emscripten) Notes](#web-build-wasm32-unknown-emscripten-notes)
  - [Toolchain](#toolchain)
  - [The wasm exception ABI: what you need to know](#the-wasm-exception-abi-what-you-need-to-know)
  - [Frame loop](#frame-loop)
  - [Decode workers (pthreads)](#decode-workers-pthreads)
  - [Performance and size](#performance-and-size)
  - [Game data: runtime is decoupled from the game](#game-data-runtime-is-decoupled-from-the-game)
  - [Developing and testing examples in the browser](#developing-and-testing-examples-in-the-browser)
  - [Click-to-play overlay](#click-to-play-overlay)
  - [Side modules need PIC (`-fPIC`) — raylib's C too](#side-modules-need-pic--fpic--raylibs-c-too)
- [Android Build Notes](#android-build-notes-aarch64-linux-android--armv7-linux-androideabi--x86_64-linux-android)
  - [What ships](#what-ships)
  - [Two export modes](#two-export-modes)
  - [The framework-jar arsc trap](#the-framework-jar-arsc-trap)
  - [The load-time crash class](#the-load-time-crash-class)
  - [Signing and identity](#signing-and-identity)
  - [CI](#ci)

## Style

The Rust code uses the default styles from `cargo fmt`.

Pull requests will be renamed to follow
[the Conventional Commits spec](https://www.conventionalcommits.org/en/v1.0.0/).

### Lua style

- 2 spaces for indentation. `snake_case` for locals, function names, table
  fields, and helper module names (e.g. `enemy.lua`, `local fresh_state`).
- `SCREAMING_SNAKE_CASE` for compile-time-ish constants (file-scope
  `local TICK = 0.12`, `local MAX_BULLETS = 12`, the engine's `gfx.COLOR_*`
  table). Distinguishes "tunable knob" from "runtime variable."
- Engine API is lowercase (`gfx`, `input`, `sfx`, `music`, `usagi`). It's
  declared in `meta/<domain>.lua` so the LSP treats it as predefined; reads in user
  code don't trip `lowercase-global`.
- **Cross-frame globals are `Capitalized`.** This includes the canonical
  game-state container (`State = { ... }` set inside `_init`) and module imports
  kept as globals (`Player = require("player")`). The capitalization signals
  "intentional global, lives across reloads"; anything lowercase at file scope
  is treated by `lowercase-global` as an accident (forgot a `local`).
- Why `State` is a global: live reload re-execs the chunk on every saved edit. A
  `local State` at module scope would get re-bound to a fresh table every save
  and obliterate the running game. Setting `State` in `_init` (and only in
  `_init`, which only runs at startup and on F5) lets the table outlive reloads.
- If you have a real cross-frame need that isn't `State`, the convention scales:
  capitalize and document it. Module-bound require results (`Enemy`, `Bullet`)
  are the common second case.

This pattern (engine-API lowercase / game-state capitalized / locals snake_case)
is the same one shipped in `.luarc.json` and the `usagi init` template, and is
what every example under `examples/` follows.

## Dependencies

Install Rust: https://rustup.rs

### Windows build prerequisites

Use the **MSVC** toolchain (`stable-x86_64-pc-windows-msvc`). The `gnu`
toolchain is not supported: it lacks `dlltool.exe`, which other deps in our tree
require, and switching does not fix the zlib issue below.

The `usagi font bake` subcommand brings in `freetype-rs` with vendored FreeType.
FreeType's bundled build compiles libpng, which `#include`s `zlib.h`, and
freetype-sys 0.23.0 doesn't expose zlib's include path properly on Windows.

Install [vcpkg](https://vcpkg.io/) (the Microsoft C/C++ package manager), then
install zlib and point `cl` at it before building:

```pwsh
vcpkg install zlib:x64-windows-static-md
$env:CFLAGS_x86_64_pc_windows_msvc = "-IC:\vcpkg\installed\x64-windows-static-md\include"
cargo build
```

Linux and macOS find a usable zlib path automatically and don't need this step.
The canonical reference for the Windows setup is the
`Install Windows zlib for freetype-sys` step in
[ci.yml](https://github.com/brettchalupa/usagi/blob/main/.github/workflows/ci.yml).

### Linux with apt (elementary OS, Ubuntu)

Here are the various dependencies needed to be installed to compile Usagi on
elementary OS (and possibly Ubuntu):

```console
sudo apt-get install -y \
        libasound2-dev \
        libudev-dev \
        libx11-dev \
        libxcursor-dev \
        libxinerama-dev \
        libxrandr-dev \
        libxi-dev \
        libgl1-mesa-dev \
        libgles-dev \
        libglvnd-dev \
        libegl-dev \
        libfreetype6-dev \
        libglu1-mesa-dev \
        libwayland-dev \
        libxkbcommon-dev \
        libclang-dev \
        cmake
```

## Third-party licenses

`THIRD_PARTY_LICENSES.md` is generated from `Cargo.lock` by
[cargo-about](https://github.com/EmbarkStudios/cargo-about) and committed. It's
regenerated as part of release prep, not on every CI run: cargo-about picks one
"representative" LICENSE file per SPDX group and the pick varies between
environments, so a CI sync check produces flaky diffs that don't reflect real
problems. Run it locally before tagging a release:

```sh
cargo install cargo-about --features cli  # one-time
just licenses
git diff THIRD_PARTY_LICENSES.md          # review
```

The accepted-licenses list lives in `about.toml`. If a new dep brings in a
license that's not in the list, cargo-about errors; add the SPDX ID after
eyeballing the terms, or replace the dep.

## Adding New Functions and Constants

When new Lua functions and enum-like table entries are added, the following
needs to happen to ensure everywhere is properly updated:

- `README.md` cheatsheet and user-facing documentation
- `README_DEV.md` technical specifications (if the change affects engine architecture)
- `meta/usagi.lua` docs
- Changelog entry
- Loveify implementation (no-op is fine if not viable)
- An example that exercises the new function for easy testing; it should be run
  with `just examples`

## Docs

Documentation is written in Markdown. It's formatted with `deno fmt`, but it's
not a huge deal if there's drift there, so CI doesn't enforce this.

- `README.md` is the user-facing documentation.
- `ANDROID.md` is the player/game-maker-facing Android guide (export,
  sideload, Play Store, conf keys, troubleshooting — no engine internals).
- `README_DEV.md` is the technical specification and architecture guide for engine developers.
- `DEVELOPING.md` (this file) covers the build, test, and release workflows.
- `CHANGELOG.md` contains a list of changes for each version. Pre-release notes
  get squashed into the full release when it happens.

## Local

After cloning, run `just setup` once. It points git at `.githooks/`, so
`just ok` runs automatically before every push (skip with `--no-verify` in a
pinch).

`just ok` runs fmt, clippy, and tests. Run before any commit.

`just example <name>` boots an example in dev mode with live reload.

While developing Usagi itself, replace `usagi` with `cargo run --` (for example
`cargo run -- dev examples/basics/hello_usagi.lua`).

`just build-web` then `just serve-web` builds the wasm runtime and serves it
locally on port 3535. Needs emscripten on PATH; run
`./scripts/setup_emscripten.sh` once to install it on Fedora.
`brew install emscripten` works on macOS.

See `justfile` for the full list of recipes.

## Developing

- `just run` - run hello_usagi example
- `just ok` - run all checks
- `just fmt` - format Rust code
- `just serve-web` - build and serve the web build at <http://localhost:3535>
  (requires `emcc` on PATH; see
  [Web Build notes](#web-build-wasm32-unknown-emscripten-notes))

### Testing the loveify command / Regenerating the loveify reference port

Generate the gitignored notetris to test out that `usagi loveify` is working as
expected:

```sh
just loveify
```

### Garbage collector pacing

The engine pins the Lua GC's pacing at boot in `core/lua/vm.rs`: incremental
mode on both flavors, lua55 pause=120 / stepmul=400, luajit pause=110 /
stepmul=500 (`GC_PAUSE` / `GC_STEPMUL` there). Lua's stock pacing (pause=250
on 5.5, pause=200 on LuaJIT) was measured — with a frame-counted benchmark
that allocates particle tables, HUD strings and rolling buffers, sampling
`collectgarbage("count")` and RSS every 100 frames — to let the heap float
roughly 2x the live set and drift +10 MB over 2400 frames on promotion-heavy
games. The pinned values hold the heap flat at CPU parity, and ahead of
LOVE 2D 11.5's stock pacing on the same workload.

A game can retune any of it at runtime without touching the engine:

```lua
-- Lua 5.5 backend: named params, all optional
collectgarbage("param", "pause", 250)     -- stock 5.5 pacing
collectgarbage("param", "stepmul", 200)
-- LuaJIT backend
collectgarbage("setpause", 200)
collectgarbage("setstepmul", 200)
```

Never pass `0`: a zeroed param collapses the heap-growth threshold, the step
work, or the step size and cripples the collector (the session tests guard
the engine's own constants against exactly that — see
`gc_constants_never_encode_to_zero` in `src/session/tests.rs`).

### Heap overshoot guard

Pacing cannot stop a heap that sustains itself far above what the game
needs — a stalled collector, a pathological allocation burst, or float that
climbed with the workload all look identical from outside. The frame loop
therefore runs the `HeapGuard` (`core/lua/vm.rs`) as a mode- and
flavor-agnostic safety net on top of whatever collector is active:

- Every frame it reads `used_memory()` and tracks a low-water mark (proxy
  for the live set: boot heap at first, then the minimum seen, with a slow
  upward drift so a legitimately larger live set settles in).
- If the heap runs 6x above that low-water mark (never below an 8 MB
  absolute floor) for more than 1800 frames, the guard force-collects —
  at most once per 30 s at 60 Hz — and logs the before/after heap:

  ```
  [usagi] gc-guard: lua heap 115000 KB sustained above 8192 KB
  (low-water 4000 KB); forced full collect -> 7000 KB
  ```

- A game that calls `collectgarbage("stop")` opts out entirely; the guard
  skips its tick while the collector is stopped.
- The stop-check probe is compiled against the VM it first ticked on and
  cached. mlua function values hold weak references to their VM, so a
  probe left over from a dropped VM would panic on its next call — F5
  rebuilds the VM every time it fires. `reset_game` therefore clears the
  cache via `HeapGuard::on_vm_reset` right after the VM swap, and the
  next tick recompiles the probe against the new VM. Any future
  session-side cache that stores a `LuaFunction` must be refreshed at
  the swap the same way (see `session/reset.rs`).

Healthy games never see it fire: on be-the-bullet (bullet-hell churn, 3
minutes of scripted play) the peak/low-water ratio stayed <= ~2x. The guard
math is unit-tested in `core::lua::vm::guard_tests`.

## Adding Lua API bindings

Every Rust callback exposed to user Lua (anything registered with
`lua.create_function` or `scope.create_function` and assigned onto `gfx`,
`input`, `sfx`, `music`, `usagi`, `effect`, etc.) MUST go through the `wrap`
helper in `src/core/lua/wrap.rs` before being attached to its public table.

Pattern:

```rust
let raw = lua.create_function(|_, c: i32| { /* ... */ })?;
gfx.set("clear", wrap(lua, raw, "gfx.clear", &["number"])?)?;
```

`types` is a slice of expected `type()` strings (`"number"`, `"string"`,
`"boolean"`, `"function"`, `"table"`, `"nil"`, or `"any"` to skip a check). The
wrapper calls `error(...)` from Lua-land when validation fails.

### Why this is mandatory

Lua's only error mechanism is `lua_error`, which is `longjmp`. When a Rust
callback returns `Err`, mlua re-raises via `lua_error`, and the longjmp has to
unwind back to the nearest `lua_pcall`, crossing every Rust frame on the way. On
Windows MSVC that trips the GS stack-cookie check and aborts the process with
`STATUS_STACK_BUFFER_OVERRUN`.

The wrapper sidesteps this by validating in Lua-land first. When a user calls
`gfx.clear(nil)`, the validator's `error(...)` originates from Lua's `error`
builtin, so the longjmp traverses Lua/C frames only and lands safely at the
outer pcall on every platform.

This applies to BOTH stable callbacks (registered once at session start) and
per-frame scoped callbacks inside `lua.scope` blocks. The wrap call goes inside
the scope alongside the `scope.create_function` call.

If the new binding accepts something mlua's typed conversion can't easily
express (an `Option<T>`, a serializable `LuaValue`, a multi-type union), use
`"any"` for that arg and let the Rust closure handle the variant.

## GPU Compute Internals (`core/api/gfx/gpu.rs`)

The compute surface is desktop Windows/Linux only. Two facts force that shape:

1. rlgl compiles the compute API (`rlLoadShader` with `RL_COMPUTE_SHADER`,
   `rlLoadShaderProgramCompute`, `rlComputeShaderDispatch`, the SSBO functions,
   `rlBindImageTexture`) only under `GRAPHICS_API_OPENGL_43` — every one of
   them is a `#if defined(GRAPHICS_API_OPENGL_43)` block in rlgl.h. A GL 3.3
   or ES2 raylib build doesn't even contain those symbols.
2. glad loads the 4.3 entry points only for a 4.3+ context. macOS GL tops out
   at 4.1, Android and Web are GLES2, and WebGL2 has no compute at all.

The resulting contract, which any future GPU work must keep:

- **The sola-raylib fork** (see its CHANGELOG, 6.4.4-zeafy) builds raylib with
  `OPENGL_VERSION=4.3` for desktop Windows/Linux when no explicit GL feature is
  selected; macOS stays 3.3, Android/Web stay GLES2, and `opengl_33`/`_21`/
  `_es_20`/`_es_30` still override. The fork commit must be IN the build for
  the desktop link to resolve the 4.3-only rlgl symbols — after updating the
  fork, refresh the pin once: `cargo update -p sola-raylib` (a stale lock
  leaves the desktop build failing at link with undefined
  `rlLoadShaderBuffer` / `rlComputeShaderDispatch`).
- **The engine's `src/build.rs`** emits the `has_compute` cfg flag for exactly
  the same targets (desktop Windows/Linux, not the ES2 `gles` feature build).
  That flag is the single source of the predicate inside `gpu.rs`; the fork's
  build.rs is the single source on the C side. **Keep the two in sync** — if
  one widens without the other, desktop builds either lose compute silently or
  fail to link against missing rlgl symbols.
- **Every GL-touching body in `gpu.rs` is cfg-split** into a
  `#[cfg(has_compute)]` real implementation and a
  `#[cfg(not(has_compute))]` stub that errors. This is what keeps the
  Android/web link free of GL 4.3 symbol references — `cargo check
  --target aarch64-linux-android` after touching `gpu.rs`, every time.
- Extern rlgl declarations follow the `rlgl.rs`/`vb.rs` pattern (declarations
  only, resolved from the statically linked raylib at final link). The glad
  data symbols (`glad_glMemoryBarrier`, `glad_glDispatchCompute`, ...) are
  checked for `None` before use — they are NULL until the context loads them.
- Lua handles (`GpuProgram`, `Ssbo`) are GC-unloaded userdatas; an explicit
  `*_unload` zeroes the id so a later GC drop never double-deletes.
- The stock batch programs bake the ACTIVE palette into a generated `u_pal[N]`
  uniform array (N = palette size at first draw, capped at 224 — the GL 4.3
  uniform-vector minimum; a longer palette errors with the CPU fallback
  named). If the palette-loading story ever becomes runtime-swappable, the
  bake-at-build assumption in `build_stock_program` must be revisited — the
  `palette_f32` snapshot and the one-time upload are its only coupling.

### Verifying compute headlessly (no GPU required)

Mesa's llvmpipe is a full GL 4.5 core implementation including compute, so the
whole pipeline can be exercised in a container:

```sh
# Start a virtual display (xvfb-run also works if xauth is installed).
Xvfb :99 -screen 0 320x180x24 &            # one-time per shell
# Then run the example against it; USAGI_RAYLIB_VERBOSE=1 adds the GL logs.
DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe \
  USAGI_GPU_SMOKE=1 \
  ./target/debug/usagi run examples/gpu/gpu_particles
```

The example's smoke mode asserts that the compute actually moved the particles
(SSBO readback through `gfx.ssbo_read`) and that the draw rasterized (a dense
`gfx.get_px` scan), prints `GPU-SMOKE PASS` / `FAIL`, and quits. Verified
output on Mesa 25 (llvmpipe, GL 4.5 core): `GPU-SMOKE backend=gl43 gl=4.5
compute=true count=100000 compute_moved=true rasterized=true` then `PASS`. Run
it after any change to `gpu.rs`, the fork's GL version logic, or the
points-draw shaders.

The stock batch draw family has its own smoke, exercising the six stock
programs (palette lookup, vertex pulling, the sprite sampler) without any
compute shader:

```sh
DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe \
  USAGI_DANDELION_SMOKE=1 \
  ./target/debug/usagi run examples/gpu/dandelion.lua
```

It prints `DANDELION-SMOKE ... alive=<n> lit_gpu=<n> lit_cpu=<n>
lines_gpu=<n> lines_cpu=<n>` then `DANDELION-SMOKE PASS` or `FAIL`. The
smoke gates the lines family specifically (a palette-blue pixel probe —
the generic non-black scan cannot catch one silent family among six). Run
it after any change to the batch draw shaders, the palette prelude, or
`build_stock_program`. `examples/perf/bunnymark` exercises `gpu_sspr_draw`
interactively (BTN3 flips CPU/GPU drawing — flip it under llvmpipe once to
see both paths rasterize).

The image-binding path (compute imageStore into a live engine texture) has
its own smoke: `examples/gpu/gpu_particles/petri` drives a Gray-Scott reaction
grid through SSBO ping-pong and presents through `gfx.image_bind` +
`gfx.img`:

```sh
DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe \
  USAGI_PETRI_SMOKE=1 \
  ./target/debug/usagi run examples/gpu/gpu_particles/petri
```

It prints `PETRI-SMOKE ...` then `PASS` / `FAIL`. Run it after any change
to the dispatch barrier protocol, image binding, or the named-image upload.

The shader particle pool has its own smoke, exercising BOTH draw-shader
variants and the attractor compute layer:

```sh
DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe \
  USAGI_GPUPART_SMOKE=1 \
  ./target/debug/usagi run examples/gpu/dandelion_gpu
# second run: the exact GLSL 330 base draw shader (the macOS GL 3.3 variant);
# the displacement phases skip because the 430 draw shader is what reads them
DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe \
  USAGI_GPUPART_SMOKE=1 USAGI_GPUPART_150=1 \
  ./target/debug/usagi run examples/gpu/dandelion_gpu
```

It prints `GPUPART-SMOKE ... spawn= shapes= decay= ring_guard= attractor=`
then `PASS` / `FAIL`. The phases assert the spawn contract, the raster (a
`gfx.get_px` scan across all three burn-in shapes), the zero-bookkeeping
life decay, the over-batch guard, and — on compute builds — that a repeller
actually displaces a cluster (annulus lit-pixel counts, control vs. field).
Run both after any change to `particles.rs`. NOTE: use `run`, not `dev` —
on sandbox/overlay filesystems the notify watcher fires every frame and a
reload wipes the smoke's Lua state mid-test.

The pool compiles the GL body only on desktop targets; Android (GLES2),
web, and the `gles` build take the stub path — `cargo check --target
aarch64-linux-android` is the compile gate for those (with the NDK on
`PATH`).

## Testing the Web Build Locally

`usagi export --target web` normally fetches a runtime template from the
matching release tag. On a `-dev` build there's no published release, so point
the CLI at the locally-built runtime instead. `--template-path` accepts an
extracted directory in addition to an archive:

```sh
just build-web                          # one-time: build the wasm runtime
cargo run -- export examples/games/snake --target web \
    --template-path target/wasm32-unknown-emscripten/release
```

That writes `snake-web.zip` in the cwd. To run it in a browser:

```sh
unzip -d /tmp/snake-web snake-web.zip
simple-http-server --index --nocache -p 3535 /tmp/snake-web
# open http://localhost:3535
```

`simple-http-server` is the same server `just serve-web` uses (installed by
`just setup-web`).

`shell.html` is auto-picked up from `web/shell.html` in the source tree when
running from the repo root, so you don't need to stage it. Pass
`--web-shell PATH` (or drop a `shell.html` next to your script) to use a custom
one.

`just push-web-test EXAMPLE_NAME` can be used to push an example game's web
build to a private testing project on itch.io to ensure web builds work. Best
used with `notetris`.

## CI (`.github/workflows/ci.yml`)

Runs on every push to `main` and every pull request. Three jobs:

- `check`: matrix of Linux x86_64 (`ubuntu-22.04`), Linux aarch64
  (`ubuntu-22.04-arm`), macOS (`macos-15`, Apple Silicon), and Windows
  (`windows-2022`). Runs fmt, clippy, tests, and a release build. Uploads the
  binary as an artifact.
- `web`: builds the emscripten wasm runtime. Uploads `usagi.js` and
  `usagi.wasm`.

CI artifacts expire after 90 days and require a GitHub login to download. Use
them for spot-checking a PR. For distribution, cut a release.

## Releases (`.github/workflows/release.yml`)

### Release Prep

1. Run `just ok` to ensure all checks pass
2. Run `just examples` to verify everything is working as expected
3. Test syntax error recovery in a `require` to ensure it works
4. Test `usagi tools`
5. Verify web builds (and gamepad input) work with `just push-web-test notetris`
   and test at
   [https://brettchalupa.itch.io/usagi-web-test](https://brettchalupa.itch.io/usagi-web-test)
6. Verify gamepads work
7. Bump `version` in `Cargo.toml` and run `cargo update -p usagi` to refresh
   `Cargo.lock` before tagging. The tag should match the manifest version
8. Run `just licenses` to regenerate `THIRD_PARTY_LICENSES.md` from the current
   `Cargo.lock`. Review the diff and commit it. (See
   [Third-party licenses](#third-party-licenses) for setup.)
9. Update `CHANGELOG.md` with the new release notes, then grep it for
   headings that do not start with `## v` — a conversational heading belongs
   to the nearest version section (the 0004 section 4 rule)
10. Update `README.md` with the new version number and any user-facing changes

### Tagging

Push a tag matching `v*` to trigger a release build:

```sh
git tag -a v1.5.0
# paste in the changelog into the tag
git push origin v1.5.0
```

### Publishing the Release

The workflow builds release binaries on every supported target, packages them,
and creates a GitHub Release **as a draft** with the archives attached. Once the
workflow finishes, there will be a draft release.

Copy the Changelog notes and assets on the Releases page, then click Publish to
make it public. Tags containing a hyphen (`v1.5.0-rc.1`) are flagged as
prereleases following semver convention.

Then copy and paste the release notes and the artifacts (e.g.,
`gh release download v1.5.0 --dir tmp/gh/v1.5.0`) into the Codeberg release.

### Release Artifacts

| File                               | Target                                                                                       |
| ---------------------------------- | -------------------------------------------------------------------------------------------- |
| `usagi-<ver>-linux-x86_64.tar.gz`  | Linux x86_64, glibc 2.35+                                                                    |
| `usagi-<ver>-linux-aarch64.tar.gz` | Linux aarch64 (Pi, ARM SBCs, ARM handhelds, ARM VMs)                                         |
| `usagi-<ver>-macos.tar.gz`         | macOS universal (Apple Silicon + Intel)                                                      |
| `usagi-<ver>-macos-aarch64.tar.gz` | Alias of the universal binary; kept so `usagi update` from <= v1.1.x arm Macs still resolves |
| `usagi-<ver>-windows-x86_64.zip`   | Windows 10+                                                                                  |
| `usagi-<ver>-wasm.tar.gz`          | Web runtime (`usagi.js` + `usagi.wasm` + shell.html)                                         |
| `usagi-<ver>-android.tar.gz`       | Android runtime template, Lua 5.5 (`release-android.yml`)                                    |
| `usagi-<ver>-android-luajit.tar.gz`| Android runtime template, LuaJIT (`release-android.yml`)                                     |
| `demo-game-<ver>-android.apk`      | Installable demo APK built through the template path (`release-android.yml`)                 |

Each artifact also publishes a `<file>.sha256` sidecar (sha256sum format).
`usagi export` fetches the sidecar alongside the archive and verifies before
extraction; mismatches fail loudly.

### Android release artifacts (`release-android.yml`)

Fires on `release: published` (and on `workflow_dispatch`, which uploads to
the release matching the manifest version, `v<version>`). Per flavor
(lua55 / luajit): three ABI cdylibs → E3 bionic audit → template tar.gz +
sha256 → a demo APK exported through the template path with every `ANDROID_*`
env var blanked. Two traps this workflow already stepped in:

- The cdylibs are copied to `usagi/libusagi-<triple>.so` by the build step
  (its `working-directory` is `usagi/`); the assembly step runs at the repo
  root, so every `cp` there needs the `usagi/` prefix.
- The **luajit flavor needs `gcc-multilib`** on the runner: LuaJIT's armv7
  build compiles its host `minilua` tool with `cc -m32`, and the runner's
  glibc lacks the 32-bit headers without it
  (`bits/libc-header-start.h: No such file or directory`).

Filenames carry the architecture so future arm/x86 splits drop in without
renaming. `usagi export` resolves `--target linux` to the matching artifact via
the URL convention `${USAGI_TEMPLATE_BASE}/v<ver>/<file>`.

### Update itch.io

1. `just push-itch`
2. Publish a devlog with the changes

### Update Homebrew

Run `ruby scripts/update_homebrew.rb` (after the GitHub release is published) to
refresh the version, download URLs, and sha256 values in `Formula/usagi.rb` from
the release's `.sha256` sidecars. Pass a tag to target a specific release, or
`--dry-run` to preview. Review the diff and commit.

### Post Release

Share the release:

- Bluesky
- Mastodon
- r/UsagiEngine
- YouTube post
- Discord

Push a new version of notetris to itch.io: `./examples/games/notetris/push.rb`

After the release is made, bump the version in `Cargo.toml` to the next version
that will be worked on and add the `-dev` suffix. So if `v1.5.0` was just
released, update it to `1.6.1-dev` and run `cargo update -p usagi`. Commit and
push this to GitHub. This helps make it clear that what's on `main` is not the
published version nor the upcoming version (yet).

## Build Environment Notes

- The Linux x86_64 runner is `ubuntu-22.04` (glibc 2.35) for portability.
  Binaries should run on Debian 12+, RHEL 9+, Fedora, Arch, openSUSE Leap 15.4+.
- The Linux aarch64 runner is `ubuntu-22.04-arm`, GitHub's free arm64 Linux
  runner. Same glibc floor as the x86_64 build.
- macOS ships a universal binary, built on one Apple Silicon runner
  (`macos-15`): `cargo build` runs for both `aarch64-apple-darwin` and
  `x86_64-apple-darwin`, then `lipo` fuses them. Cross-compiling the x86_64
  slice works because the `cmake` crate sets `CMAKE_OSX_ARCHITECTURES` per
  target (raylib) and the `cc` crate passes `-arch` (vendored Lua, freetype);
  ring ships x86_64-darwin asm and LuaJIT isn't built. One runner, no Intel
  hardware needed, so it survives the Intel (`macos-13`) runner retirement.

## Web Build (wasm32-unknown-emscripten) Notes

The non-obvious bits of getting Usagi to compile and link for the web. If the
web build breaks, start here.

### Toolchain

- Stable Rust (currently 1.95.0 verified). No `rust-toolchain.toml` pin.
- Emscripten via emsdk. `scripts/setup_emscripten.sh` installs to
  `$XDG_DATA_HOME/emsdk` (or `~/.local/share/emsdk`); source
  `~/.local/share/emsdk/emsdk_env.sh` to put `emcc` on `PATH`. On macOS, you can
  do `brew install emscripten`.
- emcc 5.0.6 verified.

Build with `just build-web` (or `just build-web-release`).

### The wasm exception ABI: what you need to know

Rust 1.93+ unconditionally passes `-fwasm-exceptions` to emcc when targeting
`wasm32-unknown-emscripten`. This was [rust-lang/rust#147224][r147224]. The
older `panic = "abort"`-disables-it advice from blog posts and Stack Overflow no
longer applies: rustc emits `-fwasm-exceptions` regardless of panic strategy
because the prebuilt stable sysroot is itself built with wasm-eh (see
[rust-lang/rust#135450][r135450]).

That means _every_ C/C++ object file in the link must also use the wasm-eh ABI.
If anything is built with the legacy JS-EH ABI, the link fails with undefined
symbols like `__cxa_find_matching_catch_3`.

[r147224]: https://github.com/rust-lang/rust/pull/147224
[r135450]: https://github.com/rust-lang/rust/pull/135450

#### Three places to keep in sync

1. **rustc link args** in `.cargo/config.toml` rustflags:
   `-C link-arg=-sSUPPORT_LONGJMP=wasm`. emcc rejects
   `SUPPORT_LONGJMP=emscripten` (the legacy setjmp ABI) when wasm-eh is on, so
   we use the wasm-native pairing. mlua's vendored Lua uses setjmp for error
   handling, which is why this matters.
2. **cc-rs CFLAGS** in `.cargo/config.toml` `[env]`:
   `CFLAGS_wasm32_unknown_emscripten` and `CXXFLAGS_wasm32_unknown_emscripten`
   set to `-fwasm-exceptions -sSUPPORT_LONGJMP=wasm`. cc-rs reads these when
   compiling C deps for the target, including mlua's vendored Lua.
3. **emcc CFLAGS** via `EMCC_CFLAGS` in the justfile recipes:
   `-fwasm-exceptions -sSUPPORT_LONGJMP=wasm` (alongside the raylib port flags).
   raylib's CMake build is invoked through emcc directly, bypassing cc-rs, so it
   needs the same flags via `EMCC_CFLAGS`.

If you change one of these, change them together. A mismatch shows up as either a
`__cxa_find_matching_catch_*` undefined symbol error (some object file used
JS-EH ABI) or as a
`SUPPORT_LONGJMP=emscripten is not compatible
with -fwasm-exceptions` rejection
(legacy longjmp ABI).

#### What `panic = "abort"` is and isn't doing

The `[profile.dev]` and `[profile.release]` `panic = "abort"` settings in
`Cargo.toml` are there for binary size, on all targets. They are NOT what makes
the web build link. (The 2024-era articles claiming panic=abort disables
`-fwasm-exceptions` are stale; that path was removed.)

Cargo automatically uses `panic = "unwind"` for the test profile, so
`cargo test` is unaffected by these settings.

### Frame loop

Usagi's wasm build uses `emscripten_set_main_loop_arg`, so the browser drives
the per-frame body at requestAnimationFrame rate. The session struct owns all
per-frame state so it can hand a single `&mut Session` to emscripten's main
loop.

Two things about the web backend are easy to get wrong and cost a lot of frame
time:

- **Never call `WindowShouldClose()` on web.** raylib implements it as
  `emscripten_sleep(12); return false;`. That parks the wasm for 12ms every
  frame (most of a 60Hz budget), adds a frame of input latency, and is a
  blocking call that would need ASYNCIFY to serve. `Session::frame` only calls
  it on non-emscripten targets; quit requests flow through the explicit
  `should_quit` / `lua_quit_requested` flags instead. For the same reason
  `set_target_fps` stays native-only: it also paces via `emscripten_sleep`.
- **No ASYNCIFY is linked.** A wasm build only needs Asyncify if C code blocks
  on the main thread, and nothing on this path does: the frame loop is
  browser-driven (`emscripten_set_main_loop_arg`), `window_should_close` is
  cfg'd out, and miniaudio's web backend runs the ScriptProcessorNode path,
  which creates the AudioContext synchronously inside one EM_ASM and never
  sleeps. The `emscripten_sleep(1)` busy-wait an older comment cited lives in
  miniaudio's AudioWorklet branch, which only builds when
  `MA_ENABLE_AUDIO_WORKLETS` is defined alongside `-sAUDIO_WORKLET=1
  -sWASM_WORKERS=1` — no flag here defines it. sola-raylib 864c0c0 is the
  standing empirical proof that a non-Asyncify build works once
  `window_should_close` calls are guarded. Dropping the flag removes ~100 KB
  of instrumentation and a small per-call overhead. If an assumption ever
  changes, the wasm aborts loudly (`unreachable: blocking wait`), not
  silently.

### Decode workers (pthreads)

The web build links `-sUSE_PTHREADS=1` +
`-sPTHREAD_POOL_SIZE=navigator.hardwareConcurrency` (workers pre-spawned
before `main`) with `-sMAXIMUM_MEMORY=2147483648` for the shared memory, and
compiles every C object with `-pthread` — the compile side of
`-sUSE_PTHREADS`. The env `CFLAGS_wasm32_unknown_emscripten` carries it for
cc-rs deps (mlua's vendored Lua); sola-raylib's build.rs appends it to
raylib's CMake flags when `SOLA_WEB_PTHREADS=1` is set in the `[env]` block.
Mixed pthread / non-pthread objects link into subtle breakage instead of an
error, so the ABI has to be uniform on every object.

What runs on workers: pure CPU decode only. `core/assets/threading.rs`
provides `thread_cap()` (capability-gated: `emscripten_has_threading_support()`
on web) and `decode_parallel` (a scoped-thread job queue); the named-image
batch in `core/assets/sprite/library.rs` decodes across it, and the main
thread does every GPU upload. A decoded image crosses the pool boundary
inside `sprite/mod.rs`'s `DecodedImage` — a narrow `Send` carrier around the
raw `ffi::Image`, re-owned via `Image::from_raw` on the main thread — so the
engine compiles against any sola-raylib 6.4.x; the fork additionally carries
its own `unsafe impl Send for Image` (plain MemAlloc buffer, no GL names)
since the pthread patch.

Capability, not assumption: pthread workers are handed their shared
WebAssembly.Memory over postMessage, and a browser refuses that transfer
unless the page is cross-origin isolated. Chromium is the strict one — it
constructs shared memory on any page but rejects the worker handshake
without the headers, killing the runtime before any engine code runs;
Firefox grants real SAB access on localhost as a dev exception. Every
`pthread_create` the engine itself issues stays gated behind
`emscripten_has_threading_support()` (`decode_parallel` runs jobs inline
below two capable threads, the exact pre-pthreads path) — but the
user-facing story is set earlier, in `web/shell.html`: it probes shared-
memory transferability with a throwaway blob worker and, on refusal,
keeps the start button down and names the missing headers instead of
dying on the handshake. Hosting for workers: send
`Cross-Origin-Opener-Policy: same-origin` +
`Cross-Origin-Embedder-Policy: require-corp`; on itch.io enable Embed
options → Frame options → "SharedArrayBuffer support".

Never threaded: Lua (single-threaded VM), raylib's GL context and frame
loop, OGG/Vorbis decode (raudio's global device state is not thread-safe),
and `usagi.save` / `usagi.load` (localStorage is a main-thread API).

### Performance and size

- `[profile.release] lto = "thin"` in `Cargo.toml` lets the Rust FFI wrappers
  inline across crates. Release web builds are the shipped artifact, so this
  matters more there than for native dev builds.
- `-sENVIRONMENT=web` in `.cargo/config.toml` drops the Node/shell/work-worker
  environment detection and fallbacks from `usagi.js`: less to download and
  less to parse before `main` runs.
- `-sINITIAL_MEMORY` replaces the deprecated `TOTAL_MEMORY` alias (same
  128 MiB). Spelling the current name avoids a link-time warning and documents
  that the heap is sized up front rather than grown from a small default.
- `web/shell.html` starts fetching `game.usagi` as soon as the page parses, in
  parallel with the wasm download/compile, instead of waiting for the
  click-to-play gesture. The click handler still writes the bytes into the
  virtual FS, so the game doesn't start early.

### Game data: runtime is decoupled from the game

The wasm runtime is game-agnostic. It does NOT have a game baked in via
`--preload-file`. Instead:

1. The JS shell (`web/shell.html`) fetches `game.usagi` (overridable via
   `window.USAGI_BUNDLE_URL`) over HTTP. The fetch starts as soon as the page
   parses so it overlaps the wasm download/compile; the bytes are written to
   the virtual FS from the click-to-play handler.
2. JS writes the bytes into the wasm virtual FS at `/game.usagi` using
   `Module.FS.writeFile` (which is why `FS` is in `EXPORTED_RUNTIME_METHODS`).
3. JS calls `Module.callMain([])`. Rust's `main()` on the emscripten target
   loads `/game.usagi`, builds a `BundleBacked` vfs, and runs.

This is the same `.usagi` bundle format `usagi export --target bundle` produces
on native. So the build artifacts in `target/web/` are:

| File         | Role                                     | Game-specific? |
| ------------ | ---------------------------------------- | -------------- |
| `index.html` | Shell with click-to-play overlay         | No             |
| `usagi.js`   | Emscripten loader / glue                 | No             |
| `usagi.wasm` | Usagi runtime                            | No             |
| `game.usagi` | Bundled `main.lua` + `sprites.png` + sfx | **Yes**        |

To swap games you only need to replace `game.usagi`; the other three files are
reusable across games. That's also what makes `usagi export --target web` viable
without an emcc rebuild on the user's machine.

### Developing and testing examples in the browser

Quickstart:

1. One-time setup (per machine):
   - `bash scripts/setup_emscripten.sh` (installs emsdk to
     `~/.local/share/emsdk`).
   - `just setup-web` (adds the wasm target and a tiny static server).
2. Each new shell session, source emsdk so `emcc` is on PATH:
   ```sh
   source ~/.local/share/emsdk/emsdk_env.sh
   ```
3. Build + serve at `http://localhost:3535`:
   ```sh
   just serve-web
   ```
   Or just build (no server):
   ```sh
   just build-web        # debug
   just build-web-release # release, much smaller, no source maps
   ```

#### Running a different example

The runtime in `target/web/` is game-agnostic. To swap the game without
rebuilding the runtime:

```sh
just example-web games/snake   # rebundles examples/games/snake -> target/web/game.usagi
# refresh the browser tab
```

This works for any path that `usagi export --target bundle` accepts: a directory
with a `main.lua`, a single `.lua` file, etc. If you change something in the
bundled game's source, rerun `just example-web <name>` and refresh.

Skip `just build-web` between examples; the runtime is identical across games.

### Click-to-play overlay

`web/shell.html` shows a "Click to play" overlay that holds `Module.main()`
until the user clicks. It does three things on click:

1. Writes the already-prefetched `game.usagi` bytes to the wasm virtual FS
   (the download itself started at page load, in parallel with the runtime).
2. Resumes any suspended AudioContext (browsers gate audio behind a user
   gesture).
3. Calls `Module.callMain([])` to start the game.

`Module.noInitialRun = true` is used so emscripten doesn't auto-run main() the
moment the runtime initializes; the click handler drives it instead. The bundle
URL defaults to `game.usagi` (relative to the page); set
`window.USAGI_BUNDLE_URL` before loading `usagi.js` to override.

### Side modules need PIC (`-fPIC`) — raylib's C too

A cdylib on `wasm32-unknown-emscripten` is linked by rustc as an emscripten
**side module** (`-sSIDE_MODULE=2` comes from rustc's emscripten target spec,
`late_link_args_dynamic` — it is not in `.cargo/config.toml`). Everything
linked into a side module must be position-independent. Upstream's
fastcomp-era builds got this for free because `emcc -c` produced LLVM bitcode
(`libraylib.bc`), which was compiled to machine code at *link* time with the
final side-module flags. Modern emsdk emits real wasm objects from
`emcc -c`, so the C side must now say PIC explicitly:

- rlyrvra/sola-raylib fork `rlyrvra/sola-raylib/raylib-sys/build.rs` (v1.6): the Web arm defines
  `CMAKE_C_FLAGS`/`CMAKE_CXX_FLAGS`/`CMAKE_ASM_FLAGS` =
  `-fPIC -fwasm-exceptions -sSUPPORT_LONGJMP=wasm` on **every host** (it used
  to be Windows-only). Without `-fPIC` the link dies with
  `relocation R_WASM_MEMORY_ADDR_LEB cannot be used against symbol
  '.L__const.ma_get_bytes_per_sample.sizes'; recompile with -fPIC`
  against miniaudio's local data symbols in `raudio.c.o`; without the
  exception flags on a host that doesn't export `EMCC_CFLAGS`, the C objects
  use the legacy JS-EH ABI and the link fails on `__cxa_find_matching_catch_*`.
- cc-rs compiles (vendored Lua etc.) pick `-fPIC` up from cc-rs defaults and
  the exception ABI from `CFLAGS_wasm32_unknown_emscripten`.

If wasm-ld ever complains about relocations against `.L*` symbols again, a
newly-added C/C++ dependency was compiled without `-fPIC` — teach its build
script the same flags.

## Android Build Notes (aarch64-linux-android / armv7-linux-androideabi / x86_64-linux-android)

The non-obvious bits of the `usagi export --target android` pipeline. For the
player-facing side (installing, sideloading, troubleshooting) see `ANDROID.md`.

### What ships

One APK per game. The engine is a single cdylib per ABI (`libusagi.so`,
NativeActivity, `lib_name=usagi`); the game ships as `assets/game.usagi` and
is read back through `AAssetManager` (`core/platform/android.rs`). No Java,
no Gradle, no `aapt2` — the manifest, binary XML, `resources.arsc`, icon
mipmaps, and the v2 signature block are all written by the `apk` crate (0.4).

Floors and sizes: minSdk 28 (bionic APIs the Rust std calls — `getrandom` et
al. — only exist from 28; a cdylib referencing a newer bionic symbol than the
device's API dies at `dlopen` with `UnsatisfiedLinkError`), targetSdk 30 when
an icon is present (needs the icon's `resources.arsc`) else 29, and
`-Wl,-z,max-page-size=16384` on every link for 16KB-page devices.

### Two export modes

Plain `usagi export` (`--target all`) includes the android leg since export
v4.6, always in template mode: a template the release page doesn't carry for
this version/backend skips android with a warning exactly like a missing
desktop template, and `all` never cross-compiles (that stays an explicit
`--target android` decision).

1. **Template mode (default — no NDK, no SDK)**: fetches
   `usagi-<version>-android[-luajit].tar.gz` + its mandatory `.sha256` from
   the release page (`USAGI_TEMPLATE_BASE`), caches it, and checks the
   template's version *and* Lua backend against the running CLI before
   trusting it (a stale cache fused against a foreign runtime is the
   "installs fine, crashes on launch" generator). `--template-path` uses a
   local template instead. The template carries the per-ABI `libusagi.so`
   (built with `-static-libstdc++`, so no `libc++_shared.so` NEEDED), and
   `framework/android.jar` for the manifest compiler.
2. **Engine mode (`--engine-path <checkout>`)**: cross-compiles the checkout
   for all three ABIs (needs the rustup targets, NDK r27d via
   `ANDROID_NDK_HOME`, and an SDK platform jar), then packs. C2 signing,
   C3 versionCode/Name, A1 orientation and C1 icons work in both modes.

### The framework-jar arsc trap

The apk crate resolves `android:*` attribute IDs against the framework
`resources.arsc` inside `android.jar`, and its parser only understands the
classic table chunk set. API 35/36 framework jars (what current GitHub
runner images and fresh Android Studio installs carry) fail that import —
API 35 errors with `unrecognized chunk`, API 36 with `failed to fill whole
buffer`, both mid-export at `Apk::add_res`.

Defense in depth:

- `find_android_platform_jar` (export.rs) probe-parses candidates
  newest-first through `apk::res::Chunk::parse` (public API; `apk` re-exports
  the same zip reader) and skips unreadable platforms. Templates bundle an
  android-34 jar, so the zero-install path never touches the local SDK.
- The CI template jobs blank **all three** of `ANDROID_HOME`,
  `ANDROID_SDK_ROOT` and `ANDROID_NDK_HOME` — runner images preinstall an
  SDK and export `ANDROID_SDK_ROOT`, which discovery would otherwise pick.
- When your own SDK has only new platforms, install a parseable one:
  `sdkmanager "platforms;android-34"` (any N in 24..=34 works).

### The load-time crash class

Every dynamic import must resolve at `dlopen`, before any engine code runs —
an unresolved symbol means "app has stopped" with zero logs (the engine's
fault handler hasn't been installed yet, so `logcat -s usagi` and
`files/error.txt` are both empty). Three guards:

- sola input.rs (v1.1) keeps the desktop-GLFW joystick extern out of Android
  builds.
- The immersive-mode JNI bridge lives in the sola glue; the engine's build.rs
  compiles a **weak** `sola_android_set_immersive` fallback into the cdylib
  (target-gated `[target.'cfg(target_os = "android")'.build-dependencies] cc`
  — target-gated so other targets don't warn about an unused build dep), so
  a glue older than the bridge degrades to a logcat warning instead of an
  unloadable cdylib. The script lives at `src/build.rs`, wired via
  `build = "src/build.rs"` in Cargo.toml — without that key cargo never
  runs it and the protection is silently dead.
- The E3 audit in `android.yml` / `release-android.yml` diffs each cdylib's
  UND symbols against the API-28 bionic exports per ABI and fails the build
  on anything unsatisfied (plus a GLFW-leak check).

### Signing and identity

The APK ships signed with the bundled debug key (fine for sideloading);
`usagi export --target android --android-keystore release.pem` signs for a
Play upload. `android_version_code` / `android_version_name` in `usagi.conf`
set the manifest identity (versionCode must strictly increase for Play
updates; sideload updates only need the package name to match).

### CI

- `android.yml`: per-ABI cross-build matrix → bionic audit → host unit
  tests → an `assemble-apk` job that downloads the three cdylibs, bundles an
  android-34 framework jar into a local template, and exports a real APK
  with every `ANDROID_*` variable blanked (the C4 zero-install proof).
- `release-android.yml`: on release, publishes the lua55 and luajit runtime
  templates (+ mandatory sha256 sidecars) and a demo APK. E3 runs here too,
  on the exact cdylibs that go into the published template.