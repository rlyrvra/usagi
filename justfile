# One-time per-clone setup: point git at .githooks/ so the pre-push hook (which runs `just ok`) fires for everyone working in this repo.
setup:
    git config core.hooksPath .githooks
    cargo install cargo-about --features=cli
    @echo "[usagi] git hooks installed (pre-push runs 'just ok')"

# Run all checks and tests
ok: layers
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test

layers:
    #!/usr/bin/env bash
    set -euo pipefail
    if rg -q "crate::session::|crate::features::|crate::cli::" src/core/; then
        echo "ERROR: src/core/ imports a higher layer. See DEVELOPING.md" >&2
        rg -n "crate::session::|crate::features::|crate::cli::" src/core/ >&2
        exit 1
    fi
    if rg -q "crate::session::" src/features/; then
        echo "ERROR: src/features/ imports session/. Invert the dependency." >&2
        rg -n "crate::session::" src/features/ >&2
        exit 1
    fi

run:
    cargo run -- dev examples/basics/hello_usagi.lua

test:
    cargo test

fmt:
    cargo fmt
    deno fmt *.md **/*.md **/*.html book/* book/**/* book/src/*.md

push:
    git push origin
    git push gh --no-verify
    # always deploy the website when pushing so I don't forget
    cd website && just deploy

# Regenerate examples/shims/loveify/notetris/ from the canonical sources. Run after editing notetris or the Love shim.
# P5 (docs/0114): the port is a project copy packed in place - the pack is
# non-invasive and re-runnable, so the copy step is the recipe's job.
loveify:
    rm -rf examples/shims/loveify/notetris
    cp -r examples/games/notetris examples/shims/loveify/notetris
    cargo run -- loveify examples/shims/loveify/notetris

[doc("""
Regenerate THIRD_PARTY_LICENSES.md from the current Cargo.lock. Requires
`cargo install cargo-about --features cli`. CI fails if this output
drifts from what's committed, so re-run after touching deps.

The perl step normalizes CRLF -> LF; some upstream license texts ship
with Windows line endings, and git would otherwise warn on commit and
the CI sync check would see false drift.
""")]
licenses:
    cargo about generate about.md.hbs --output-file THIRD_PARTY_LICENSES.md
    perl -i -pe 's/\r\n/\n/g' THIRD_PARTY_LICENSES.md

# Open the Usagi tools window. Optional path is forwarded to `usagi tools`.

# Example: `just tools basics/shapes`.
tools *args:
    cargo run -- tools {{ args }}

[doc("""
One-time toolchain setup for the web build: emscripten + wasm target +
a tiny static server.

emscripten itself is not installed by this recipe — install it from
<https://emscripten.org/docs/getting_started/downloads.html>. After
install, run `source emsdk_env.sh` in your shell so `emcc` is on PATH.
""")]
setup-web:
    rustup target add wasm32-unknown-emscripten
    cargo install simple-http-server

build:
    cargo build

build-release:
    cargo build --release

[doc("""
Build the web (wasm) runtime. The runtime is game-agnostic: the bundle
(game.usagi) is fetched by the JS shell at startup, so swapping games
does not require an emcc rebuild. `just example-web <name>` rebundles
without touching the runtime.

Requires `emcc` on PATH (see `just setup-web` for the setup notes).
`EMCC_CFLAGS` extends emcc's default flags for *every* invocation
(emscripten ports, raylib's CMake, etc.). See `DEVELOPING.md` for
the wasm-eh ABI rationale.
""")]
build-web:
    bash -c 'set -e; \
      command -v emcc >/dev/null 2>&1 || source ~/.local/share/emsdk/emsdk_env.sh >/dev/null 2>&1 || { echo "[usagi] emcc not on PATH and no emsdk at ~/.local/share/emsdk/. Run scripts/setup_emscripten.sh first." >&2; exit 1; }; \
      EMCC_CFLAGS="-fwasm-exceptions -sSUPPORT_LONGJMP=wasm -s USE_LIBPNG=1 -s USE_OGG=1 -s USE_VORBIS=1" \
        cargo +nightly -Z build-std=std build --target wasm32-unknown-emscripten'
    mkdir -p target/web
    rm -rf target/web/*
    cp web/shell.html target/web/index.html
    cp web/mock-itch.html target/web/
    cp target/wasm32-unknown-emscripten/debug/usagi.wasm target/web/
    cp target/wasm32-unknown-emscripten/debug/usagi.js target/web/
    cargo run --quiet -- export examples/games/snake --target bundle -o target/web/game.usagi

build-web-release:
    bash -c 'set -e; \
      command -v emcc >/dev/null 2>&1 || source ~/.local/share/emsdk/emsdk_env.sh >/dev/null 2>&1 || { echo "[usagi] emcc not on PATH and no emsdk at ~/.local/share/emsdk/. Run scripts/setup_emscripten.sh first." >&2; exit 1; }; \
      EMCC_CFLAGS="-fwasm-exceptions -sSUPPORT_LONGJMP=wasm -s USE_LIBPNG=1 -s USE_OGG=1 -s USE_VORBIS=1" \
        cargo +nightly -Z build-std=std build --release --target wasm32-unknown-emscripten'
    mkdir -p target/web
    rm -rf target/web/*
    cp web/shell.html target/web/index.html
    cp web/mock-itch.html target/web/
    cp target/wasm32-unknown-emscripten/release/usagi.wasm target/web/
    cp target/wasm32-unknown-emscripten/release/usagi.js target/web/
    cargo run --release --quiet -- export examples/games/snake --target bundle -o target/web/game.usagi

[doc("""
Rebundle target/web/game.usagi from a different example without
rebuilding the runtime. Refresh the browser tab to load the new game.
Example: `just example-web spr`.
""")]
example-web name:
    cargo run --quiet -- export examples/{{ name }} --target bundle -o target/web/game.usagi
    @echo "[usagi] target/web/game.usagi swapped to examples/{{ name }}"

[doc("""
Serve target/web/ locally on port 3535. Does NOT rebuild; pair with
`just build-web` (one-time runtime build) and `just example-web <name>`
(swap games without clobbering the runtime).

--coop/--coep add `Cross-Origin-Opener-Policy: same-origin` and
`Cross-Origin-Embedder-Policy: require-corp`. The pthreads runtime
(cargo/web build links -sUSE_PTHREADS=1) cannot hand its workers the
shared memory without those headers — Chromium rejects the worker
handshake outright and web/shell.html will hold the game on a "Needs
SharedArrayBuffer" overlay. plain-http serving was enough for the
pre-pthreads runtime; it is not anymore. Requires simple-http-server
new enough for the flags (cargo install simple-http-server).
""")]
serve-web:
    simple-http-server --index --nocache --coop --coep -p ${PORT:=3535} target/web

[doc("""
Package the current local web runtime + a named example as an
itch-ready zip at `target/<name>-web.zip`. Use this for pre-release
testing of the engine itself (verifies the in-development wasm
against itch's actual iframe wrapper). Example: `just package-web-zip notetris`.

Distinct from `usagi export --target web`: that ships with the
*released* engine binary; this ships with whatever's in the local
working tree, which is what you want when validating an RC. The
mock-itch.html dev harness is intentionally excluded.
""")]
package-web-zip name:
    just build-web-release
    cargo run --release --quiet -- export examples/{{ name }} --target bundle -o target/web/game.usagi
    cd target/web && rm -f ../{{ name }}-web.zip && zip -q ../{{ name }}-web.zip index.html usagi.js usagi.wasm game.usagi
    @echo "[usagi] target/{{ name }}-web.zip"

[doc("""
Package and push a named example to brettchalupa/usagi-web-test on
itch via butler. Pair with the release checklist in DEVELOPING.md
to validate web behavior in the actual itch wrapper before tagging
an engine release. Requires `butler login` once. Example:
`just push-web-test notetris`.
""")]
push-web-test name:
    just package-web-zip {{ name }}
    butler push target/{{ name }}-web.zip brettchalupa/usagi-web-test:html

# Smoke-test a `.usagi` bundle: export it, then run via `usagi run`. Drops the bundle file in the cwd. Example: `just bundle snake`.
bundle name:
    cargo run --quiet -- export examples/{{ name }} --target bundle
    cargo run --quiet -- run {{ name }}.usagi

[doc("""
Push usagi release archives to itch.io via butler. Defaults to the latest
published GitHub release; pass a tag to push a different version. Use
--dry-run to download archives without pushing.

Examples:
  just push-itch
  just push-itch v0.6.0
  just push-itch --dry-run
""")]
push-itch *args:
    ruby scripts/push_itch.rb {{ args }}

# Release-build the usagi binary and copy it to ~/.local/bin/ for testing.
install:
    cargo build --release
    mkdir -p ~/.local/bin
    cp target/release/usagi ~/.local/bin/
    @echo "[usagi] installed to ~/.local/bin/usagi"

# Run a specific example in dev mode (live-reload on). Works for flat files (`just example basics/hello_usagi`) and directory examples `just example games/snake` -> examples/games/snake/main.lua.
example name:
    cargo run -- dev examples/{{ name }}

examples:
    just example basics/hello_usagi
    just example basics/shapes
    just example basics/spinning_tri
    just example basics/demoscene
    just example input/input
    just example input/input_test
    just example input/last_source
    just example audio/sound
    just example basics/multifile
    just example basics/operators
    just example games/snake
    just example games/notetris
    just example sprites/px
    just example sprites/palette_themes
    just example sprites/spr
    just example shims/pico8
    just example ui/dialog
    just example audio/music
    just example audio/buses
    just example systems/save
    just example systems/save_slots
    just example basics/easing
    just example input/mouse
    just example input/mouse_physics
    just example games/waypoint
    just example impactjs
    just example impactjs/editor
    just example games/transition
    just example gpu/render_target
    just example gpu/sprite_shader
    just example gpu/shader
    just example gpu/2d_gpu_particles
    just example gpu/3d_gpu_particles
    just example gpu/gpu_particles
    just example gpu/dandelion
    just example gpu/dandelion_2
    just example gpu/dandelion_3
    just example gpu/dandelion_4
    just example gpu/dandelion_gpu
    just example gpu/hd2d_attempt
    just example gpu/playdate
    just example basics/text
    just example input/keyboard
    just example input/mouse_ui
    just example input/touch
    just example input/rumble
    just example basics/effect
    just example basics/util
    just example basics/resolution/vertical
    just example basics/resolution/high_res
    just example basics/resolution/c64
    just example basics/resolution/fourthree
    just example basics/resolution/gameboy
    just example basics/resolution/low_res
    just example basics/resolution/p8
    just example basics/resolution/picotron
    just example basics/resolution/square
    just example basics/custom_sprite_size
    just example ui/custom_menu
    just example ui/menu_item
    just example basics/custom_font
    just example basics/palette_swap
    just example systems/level_from_csv
    just example systems/level_from_json
    just example parsers/tiled
    just example parsers/ldtk
    just example systems/scene_switching
    just example systems/live_reload_demo
    just example systems/rng
    just example ui/localization
    just example ui/i18n
    just example systems/to_json
    just example systems/timer
    just example systems/fixed_step
    just example systems/tween
    just example systems/spatial
    just example systems/clip
    just example systems/draw_sort
    just example systems/camera
    just example systems/tile_collision
    just example systems/nav
    just example systems/physics
    just example systems/preload
    just example perf/bunnymark
    just example basics/pixel_perfect
    just example basics/splash
    just example sprites/multiple_sprites
    just example sprites/anim
    just example perf/usagi_stress_test
    just example sprites/swapped_and_buttons
    just example perf/batching
    USAGI_VERBOSE=1 just example perf/diagnostics
