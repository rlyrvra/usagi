# Video Playback — Options and Plan

Status: Draft — Maintainers. Written: v2.5.0
Revisits: the `0002-future-features.md` "Out of scope" row (`Networking, video
playback`). This doc is the home for the video verdict once adopted; until
then 0002's row stays as is.

## Contents

- [Why revisit the 0002 rejection](#why-revisit-the-0002-rejection)
- [What the use cases actually need](#what-the-use-cases-actually-need)
- [Hard constraints from the engine](#hard-constraints-from-the-engine)
- [The options, verified](#the-options-verified)
- [Verdict matrix](#verdict-matrix)
- [Recommendation: the staged plan](#recommendation-the-staged-plan)
- [The Lua surface sketch](#the-lua-surface-sketch)
- [Engine fit: what landed work buys this](#engine-fit-what-landed-work-buys-this)
- [Testing strategy](#testing-strategy)
- [Licensing notes](#licensing-notes)
- [What would change our mind](#what-would-change-our-mind)

## Why revisit the 0002 rejection

The 0002 verdict was correct at the time it was written: no caller existed,
and the engine's scope was single-machine 2D pixel-art. Two things changed.

First, there is now a caller-shaped demand: cinematic cutscenes, opening
videos, and tutorial clips are named as real needs, not hypothetical ones.
Second, the cost side dropped — Phase 1-3 landed the machinery a video
surface composes with: named render targets (`gfx.target_*`, P3.1), audio
buses with the music bus (P2.2), the opt-in fixed timestep (P2.11) that gives
a stable time base, the transition overlay (P1.9) that skip-handling rides,
and the boot splash (P2.12) that an opening video must sequence against.

Adoption of this plan would flip 0002's row to point here; that edit happens
on the same commit as Stage V1, not before.

## What the use cases actually need

| Use case | Shape | What it stresses |
| --- | --- | --- |
| Cinematic cutscenes | 30-90 s, H.264+AAC MP4, plays over or instead of gameplay | Skip handling, A/V sync, teardown on state change |
| Opening videos | One-shot at boot, before the menu | Sequencing against the splash gate (P2.12) |
| Tutorial clips | Pausable, seekable, possibly looping segments | Seek, loop, pause; also honestly served by mdBook for textual tutorials — video is for showing, not explaining |

Common denominator: decode a compressed stream to pixels per frame, route the
audio track into the engine's audio graph, keep the frame loop unblocked, and
tear down deterministically (reset rule, live reload, resource counting).

## Hard constraints from the engine

1. **Default build stays dependency-light.** A video backend cannot ride into
   every shipped binary. The engine's pattern is opt-in enrichment: compile-time
   cfg feature, runtime capability check, meta stubs present everywhere, clear
   error on unsupported platforms (the `input.rumble` pattern, P2.3).
2. **All-platform honesty.** Desktop (Windows/Linux/macOS) is the real target.
   Android is buildable with NDK cross-compiles the repo already practices.
   Web cannot use the desktop decode backends; it gets the browser's own
   pipeline as a separate stage, not a promise inside V1.
3. **License posture.** The engine ships permissive (UNLICENSE). Default builds
   must avoid GPL-only components; LGPL dynamic linking with notices is the
   acceptable floor.
4. **Binary size discipline.** Android APK and web payload budgets are a
   documented concern in this repo. A backend that adds tens of MB must be a
   choice the game maker makes, not a default.

## The options, verified

Verification sources are named per option. Sizes are order-of-magnitude
estimates (marked Est.), not measured against this repo's builds.

### Option 0 — Image-sequence cutscenes (no new dependencies)

A "video" is a folder of frames plus an audio file, played through the landed
`preload` (P1.6) + `anim` (P1.3) + audio (P2.2). Zero engine code; a pure-Lua
helper at most. For pixel-art openings and simple cutscenes this covers more
than expected, works on every target including web, and costs zero bytes of
binary. It does not cover real footage, long compressible scenes, or streamed
audio sync — that is exactly where the options below begin.

### Option 1 — libVLC (the trikko reference)

Verified against `trikko/raylib-libvlc-example` (github.com/trikko/raylib-libvlc-example):
libvlc decodes on its own threads and pushes frames through
`libvlc_video_set_callbacks()` into a triple-buffered memory block; the main
thread picks the latest frame and uploads with raylib's `UpdateTexture()`.
Plays every format VLC opens, plus network streams and webcams. Desktop only
(Linux, macOS, Windows) in that example; macOS requires the user's VLC.app
plus `VLC_PLUGIN_PATH` pointing at its plugins. `cloudofoz/raylib-media` is a
cleaner packaged take on the same idea via FFmpeg's libav* — see Option 2.

- Strengths: fastest integration path in existence (the example is ~200 lines
  of C), format coverage nobody else matches, decoding/sync handled entirely
  by VLC.
- Weaknesses: distribution is the killer. Players need the VLC runtime —
  bundled that is tens of MB of libraries plus a plugin cache (Est. 50-100 MB
  for full coverage), on macOS the example relies on an installed VLC.app. No
  web target. Android exists as LibVLC Android but is a separate SDK with its
  own packaging story. License is LGPL (VLC itself is GPL; libvlc is
  LGPL-2.1+) — linkable, but the plugin architecture makes "what exactly is
  in my binary" harder to answer than a fixed codec set.

### Option 2 — FFmpeg libav* direct (libavformat/libavcodec/swscale)

Verified against `cloudofoz/raylib-media` (github.com/cloudofoz/raylib-media),
which streams audio and video into raylib through the libav* libraries, and
against FFmpeg's license split (core LGPL-2.1+, optional GPL components such
as x264; a LGPL-only build is a standard, supported configuration — the
Vysion player ships exactly that: github.com/LauroSeibert/Vysion, "an LGPL
build of FFmpeg 7.1"). Integration shape is ours to write: demux, decode
H.264 to YUV, swscale to RGBA, upload per frame — the same callback-to-texture
mechanism as Option 1 but with the loop in our hands and no plugin cache.

- Strengths: distribution is a fixed, trimmable set of DLLs/so files (Est.
  10-20 MB trimmed LGPL build), NDK-cross-compiles for Android, no runtime
  env vars, no external player install. Full control of threading and of the
  frame clock — which lets the engine's fixed timestep own the pacing.
- Weaknesses: the most integration work of the native options (demux/decode/
  scale/sync loop, roughly 600-900 lines of Rust behind a backend trait);
  codec coverage is what we enable, not "everything VLC plays"; FFmpeg's
  version churn requires pinning.

### Option 3 — libmpv render API

Verified against libmpv's documented license (LGPLv2.1+ or GPLv2+ depending
on build components — pkg.go.dev/github.com/gen2brain/go-mpv README states
both and that distributed binaries take libmpv's terms) and its render API
(`RenderGL(fbo, width, height, flipY)` draws the video directly into an
OpenGL framebuffer; the fyne project's issue #449 describes exactly that
compositing model).

- Strengths: the cleanest GL fit of all — mpv composites into an FBO we own,
  zero CPU copy loop, mpv handles A/V sync internally. Best-in-class playback
  correctness (it is a media player core).
- Weaknesses: commonly distributed builds are GPL builds ( LGPL builds exist
  but are on us to produce and verify); a config/property surface designed
  for a desktop player is a maintenance tail we do not want; size Est. 20-50
  MB; no web; Android builds exist but are the least documented path of the
  three native options.

### Option 4 — GStreamer

Pipeline-based, plugin-runtime architecture like VLC's, with the same
distribution story (runtime + plugin packs) and a larger API surface. It
solves problems (live pipelines, editing graphs) this engine does not have.
Rejected on size and complexity alone; listed so the rejection is on record.

### Option 5 — Rust-side minimal decode (mp4 + openh264 + symphonia)

Decode exactly one codec set ourselves: MP4 container parsing (mp4 crate),
H.264 Baseline via Cisco's openh264, audio via symphonia (AAC-LC/MP3), YUV to
RGB either on CPU or in a tiny shader (shader chains, P3.2, can carry it).

- Strengths: smallest footprint by an order of magnitude (Est. 1-3 MB added),
  pure-Rust glue, we own the loop, works everywhere the engine does including
  Android; symphonia is pure Rust (no patent-encumbered binary questions on
  the audio side).
- Weaknesses: H.264 Baseline only (no HEVC/VP9/AV1 without more deps);
  openh264's patent story needs care — see Licensing notes. Self-authored
  decode loop means self-authored edge cases. This is the small-binary future,
  not the fastest path to shipped video.

### Web — the browser pipeline (its own track)

None of the desktop backends are viable under Emscripten; the browser already
ships a full decode stack. The web shape is an HTML5 `<video>`/MSE element
driven from JS interop, pixels uploaded to a GL texture (`texImage2D` from
the video element), audio left to the element. This is real engineering in
the web runtime (which exists in this repo) but is a different subsystem from
the desktop one and is deliberately Stage V2, not a V1 promise.

## Verdict matrix

| Option | Integration effort | Desktop | Android | Web | Binary cost (Est.) | License posture | Verdict |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 0 Image sequences | None (helper at most) | Yes | Yes | Yes | 0 | Clean | **Do now** (Stage V0) |
| 1 libVLC | Trivial (example exists) | Yes | Separate SDK | No | 50-100 MB runtime | LGPL + plugin opacity | Power-user backend, documented, not default |
| 2 libav* direct | High (~600-900 lines) | Yes | Yes (NDK) | No | 10-20 MB | LGPL-able, pinned | **Default backend** (Stage V1) |
| 3 libmpv | Medium | Yes | Weakly documented | No | 20-50 MB | GPL risk in practice | Watchlist |
| 4 GStreamer | High | Yes | Yes | Partial | 100 MB+ | LGPL | Rejected (size, overlap) |
| 5 openh264+symphonia | High (codec-limited) | Yes | Yes | Decoder only | 1-3 MB | BSD + patent nuance | Stage V1.5 if size budget bites |
| Web `<video>` | High (JS interop) | — | — | Yes | 0 (browser) | Clean | Stage V2 |

## Recommendation: the staged plan

- **Stage V0 — cutscene helper (pure Lua, ships with the kit).** A `cutscene`
  recipe/example built on preload + anim + audio: folder-of-frames or sheet +
  audio, skip on the standard confirm action, rides `effect.transition` for
  the cover. No engine diff. This alone unblocks opening videos today and
  sets the API vocabulary Stage V1 adopts.
- **Stage V1 — `video` subsystem, libav backend (desktop, opt-in cfg).** New
  `src/features/video.rs` (layering-safe, the console/profiler pattern) with
  a backend trait; the libav implementation behind the `video` cargo feature
  (off by default). Decode thread + ring buffer; upload in `_update` time;
  audio PCM into the music bus (P2.2); engine clock owns pacing so
  `config.fixed_update` (P2.11) stays truthful. Full kit per the rollout
  discipline: meta stubs, shim entries, example, probe rows, headless
  coverage, cheatsheet + guide, CHANGELOG. Same commit flips 0002's row to
  point here.
- **Stage V1.5 — openh264 track (conditional).** Only if the libav binary
  cost fails a real game's size budget; see What would change our mind.
- **Stage V2 — web shim.** `<video>`/MSE + texture upload behind the same
  Lua surface; capability check returns a clear error on desktop-without-
  backend and on web-before-V2 alike.

libVLC stays documented as a power-user backend (a `video-libvlc` backend
implementation of the same trait, referencing the trikko mechanism) for
makers who want every format and accept the runtime — it is the fastest way
to prove a game's video needs before the default backend matures.

## The Lua surface sketch

Design sketch for Stage V1 (not landed; Draft). The vocabulary intentionally
matches Stage V0's helper so game code survives the backend swap.

```lua
local v = video.load("assets/intro.mp4", {
    loop = false,            -- default false
    bus = "music",           -- audio routes through the music bus (P2.2)
    on_finished = function() end,
})

video.play(v)
video.pause(v) / video.resume(v)
video.stop(v)                 -- frees the decode pipeline; handle invalid after
video.seek(v, seconds)        -- tutorial clips
video.info(v)                 -- width, height, duration, fps, has_audio
video.position(v)             -- current time in seconds
video.finished(v)             -- bool
video.draw(v, x, y, w, h)     -- draws the current frame; joins the draw
                              -- queue (P1.5) like any textured quad
video.volume(v, 0..1)         -- per-video multiplier on top of the bus
```

Lifecycle rules (locked at implementation): `video.stop` on engine reset
(F5 rule) like every other resource; reload re-resolves the asset path; the
frame texture is nearest-filtered by default — pixel-art scaling stays
POINT (the renderer's standing decision); `video.draw` outside `_draw` is an
error, matching the draw queue's rule.

## Engine fit: what landed work buys this

| Landed piece | Commit | Role in Stage V1 |
| --- | --- | --- |
| Render targets (P3.1) | f63eb04 | Optional: decode upload into a named target; chains (P3.2) post-process the frame |
| Audio buses (P2.2) | 52e60f0 | Video audio rides the music bus; duck ramps mute cutscene audio cleanly |
| Fixed timestep (P2.11) | e6c1794 | Stable pacing clock; decode thread decouples from render dt |
| Transition overlay (P1.9) | 7bbbf90 | Skip cover; cutscene-to-gameplay handoff |
| Splash gate (P2.12) | 138d836 | Opening video sequences after the splash, before the menu |
| Draw queue (P1.5) | 6dcd2d2 | `video.draw` participates in layer/z ordering |
| Console + profiler (P2.4/P2.9) | c70245a | `video.` eval surface; decode-thread frames dropped shown in the overlay |

## Testing strategy

- **Fixture.** One committed test asset: ~2 s, 320x180, 24 fps, H.264
  Baseline + AAC, generated with the ffmpeg CLI (the exact command is in the
  cheatsheet when V1 lands), kept under ~300 KB.
- **Headless, both flavors** (`cargo test` and
  `cargo test --no-default-features --features luajit`): decode determinism
  (frame count == fps x duration for the fixture), seek stability, stop
  frees the pipeline, `on_finished` fires exactly once, missing file errors
  cleanly, audio PCM length matches duration, reload survival of position,
  reset stops playback. The decoder is CPU-side, so headless coverage is real
  coverage, not a stub.
- **Raster probes.** First-frame average-color assertion on the fixture;
  clipped draw (P2.10) respects the video quad.
- **Manual.** The per-commit checklist lives in
  `0104-testing-checklists.md` and gains a video section when Stage V1 lands.

## Licensing notes

Not legal advice; the maintainers verify before shipping.

- FFmpeg: keep GPL components (x264) out of default builds; ship an
  LGPL-2.1+ build, dynamically linked, with the notices file updated.
- libVLC: LGPL-2.1+ library; the plugin cache is what makes "what is in the
  binary" hard to answer — document rather than assume.
- openh264: BSD-licensed source; Cisco's royalty waiver covers binaries
  downloaded from Cisco (the Firefox distribution model), not self-built
  copies redistributed by us — a self-built default would put MPEG-LA
  questions on this repo (verified against cisco/openh264 issue #943 and the
  original Cisco announcement).
- AAC decode: pool-licensed territory on the encode side historically;
  decode-only distribution is the lower-risk lane but stays on the
  pre-ship checklist.

## What would change our mind

- A real game's Android APK budget rejects a 10-20 MB libav add-on -> the
  openh264 track (Stage V1.5) becomes the default plan.
- Web demand arrives before desktop adoption matures -> Stage V2 swaps ahead
  of V1; the Lua surface sketch is written so the web shim can implement it
  without a breaking change.
- libVLC distribution simplifies (a documented single-plugin bundle story) ->
  libVLC becomes a default-backend candidate instead of the power-user path.
- mpv ships a clean LGPL default build story -> Option 3 re-enters the matrix
  as a backend, most attractive on macOS where libav packaging is heaviest.
