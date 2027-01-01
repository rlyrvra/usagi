# Android window size — the 16:10 regression, the root cause chain, and the fit contract

Status: Active — Devs, Maintainers. Written: 3_3_5 series.
Companion docs: `0117-luajit-jit-friendly-guide.md`, `0118-luajit-jit-abort-field-guide.md`
(previous field reports in the same release train), and the sola side: the
v1.7 header changelog in `raylib-sys/build.rs` (sola-raylib fork).

## Contents

- [Why this doc exists](#why-this-doc-exists)
- [The field report, decoded](#the-field-report-decoded)
- [The root cause, layer by layer](#the-root-cause-layer-by-layer)
- [The fix, layer by layer](#the-fix-layer-by-layer)
- [The fit contract](#the-fit-contract)
- [The regression matrix](#the-regression-matrix)
- [How to verify on a device](#how-to-verify-on-a-device)
- [Intentionally not changed](#intentionally-not-changed)

## Why this doc exists

USAGI SURVIVORS (854x480, `screen_fit = cover`) rendered full-bleed on a
1920x1200 Android 14 tablet: the game's top was cropped above the screen,
the bottom ~280 native rows were black, and the UI anchored to the physical
corners. All three `screen_fit` values produced the identical picture, and
BE THE BULLETFISH (320x180, `stretch`) on the same device was fine. Windows,
web, and desktop were fine. This doc records the pixel-level decode, the
root cause chain (three engine-independent layers compounding), and the
contract the fit math must keep from now on — with the golden matrix that
locks it.

## The field report, decoded

The screenshot was measured against the game's known menu geometry
(`ui/main_menu.lua`: panel at (35,90) 210x290, "Start Game" button at
(51,126) 178x32, note text at y=76, score text at (gw/2+45, 75)). Solving
the linear game->screen transform from nine landmarks gave:

| landmark | game px | screen px | model prediction |
| --- | --- | --- | --- |
| panel note top | y=76 | 28.8 | 29.2 |
| panel top | y=90 | 60.3 | 60.4 |
| button 1 top | y=126 | 129.7 | 129.6 |
| button 2 top | y=166 | 219.7 | 219.6 |
| panel bottom | y=380 | 712.8 | 712.6 |
| subtitle row | y=422 | 807.7 | 807.4 |
| RT bottom edge | y=480 | 937.5 | 937.5 |
| black band below | — | 269 rows | 268.5 |
| giant title (cropped) | y=40 | not visible | 40 -> -52.1 |

The transform is **uniform scale 2.2482 = 1920/854 with the top-left at
(0, -141.6)**. That is exactly `cover` computed against a **1920x796**
window: the footprint is 1920 x 1079.157, the top 141.6 rows (63 game rows)
sit above the screen, and 796 - 141.6 leaves the RT bottom at 937.5 with a
268.5-row band below. It is not stretch (x and y scales differ), not
letterbox on 1920x1200 (scale would be 2.2482 with top-left at
(0, +60.4)), and not cover on 1920x1200 (scale 2.5, top-left (-107.5, 0)).

Desktop reproduction: an Xvfb screen sized **1920x796** with the same conf
(`initial_fullscreen = true`, so window == display, the NativeActivity
shape) reproduces the phone screenshot pixel-for-pixel, and the engine's
own diagnostic logs `window 1920x796 logical, fit Cover, scale 2.25x2.25`
(rounded). The engine was innocent; it was fitting against a lying window
size.

## The root cause, layer by layer

1. **raylib freezes `CORE.Window.screen` at the `InitWindow()` request.**
   On Android the only writer of `screen` is the boot path. The engine
   requests `res * 2` (1708x960 for USAGI SURVIVORS); that value never
   changes again, no matter what the real window does. `GetScreenWidth()`
   on Android therefore answers a number the device never displayed.

2. **The hidden adaptation layer bakes geometry from stale numbers.**
   raylib's Android platform runs its own display-fit (`SetupFramebuffer`)
   when the surface is created: it letterboxes/downscales `screen` against
   whatever `display` size it saw *at that moment*, and bakes
   `screenScale` (a modelview matrix), `renderOffset`, the viewport and
   the ortho from it. The engine then draws its own screen_fit transform
   *on top* of that baked matrix. Two independent fit layers multiply;
   when the baked one is stale, every `screen_fit` value in the conf
   produces the same wrong picture — exactly the "all three modes look
   identical" symptom.

3. **There is no `APP_CMD_WINDOW_RESIZED` case.** Android 14 reports the
   activity window as display-minus-insets (status bar, nav bar, display
   cutout) — on the field device the window starts around 1920x796, not
   1920x1200. The orientation lock settles after the first surface, and
   the engine's immersive-mode JNI call relayouts the window again. All
   of that arrives as lifecycle commands — and raylib's
   `AndroidCommandCallback` (6.2 and master) handles neither RESIZED nor
   re-adapts geometry on INIT_WINDOW-after-rebind. Whatever size the
   first surface saw is what the baked geometry keeps, forever.

BE THE BULLETFISH worked by luck: 320x180 stretched to 2x = 640x360, and
the compounding of the stale baked matrix with the engine's stretch
happened to land inside its tolerance at that aspect pairing. "Used to
work before" = the devices it used to work on had window sizes whose
stale bake was less visible.

## The fix, layer by layer

**sola v1.7 (`sola_android_sync_window`)** — the fork owns the platform
divergence, so the fix lives in the glue the fork already appends:

- one idempotent C hook that re-adopts the **live ANativeWindow size**:
  `screen == display == window`, `screenScale = MatrixIdentity()`,
  `SetupFramebuffer` degenerates to its pass-through branch (render ==
  window, no bars, no matrix), the buffers are re-geometry'd
  (`ANativeWindow_setBuffersGeometry` with the config's visual id), and
  `SetupViewport` re-derives from the real size. `GetScreenWidth/Height`
  then answer the true window, and the engine's per-frame screen_fit math
  becomes the *only* fit layer.
- wired into three sites: the boot `APP_CMD_INIT_WINDOW` else-branch
  (before `InitTimer()`, so the first frame delta is measured against the
  settled size), the `contextRebindRequired` rebind branch (surface
  recreated after TERM_WINDOW), and a **new `APP_CMD_WINDOW_RESIZED`
  case** (inset settle / immersive relayout resize the window in place).
- the glue patcher strips and re-appends byte-stably (the prototype block
  grew from two declarations to three; the skip is dynamic now).

**engine U1 (resize diagnostic)** — every window-size change (including
the first frame) logs
`display: window resized to WxH, game WxH, fit ..., scale XxY`, so a
field report can be diagnosed from `adb logcat` alone. The one-shot boot
line cannot catch late settles; this one fires on every change.

**engine U2 (the golden matrix)** — the fit contract below is locked by
exact-value tests; see [The regression matrix](#the-regression-matrix).

## The fit contract

Given game resolution `R = (rw, rh)` and window `W = (ww, wh)` (the *live*
window, never a boot request):

| mode | scale | top-left | guarantee |
| --- | --- | --- | --- |
| `letterbox` | uniform, `min(ww/rw, wh/rh)` | centered | symmetric bars on the looser axis; no overflow when the raw fit >= 1.0 |
| `cover` | uniform, `max(ww/rw, wh/rh)` | centered | no bars ever; the tighter axis overflows symmetrically (top-left negative) |
| `stretch` | per-axis `ww/rw`, `wh/rh` | pinned (0,0) | fills the window exactly; aspect not preserved |
| sub-1.0 fit | clamped to 1.0 (letterbox/cover only) | centered | a 0.6x frame is unreadably small; stretch is NOT clamped |
| `pixel_perfect = on` | floors the uniform fit to an integer (min 1) | centered | stays uniform and integer after flooring |
| `pixel_perfect = auto` | floors only when flooring wastes <= 15% | centered | stays uniform either way |
| rotation 90/270 | fit against the swapped footprint | centered | `vt(rot=90) == vt(swapped resolution, rot=0)` exactly |

The engine samples `GetScreenWidth/Height` every frame and recomputes this
transform; input inversion (`crate::input`) and shake go through the same
`ViewTransform`, so a resize can never desync pointer hit-testing from the
picture.

## The regression matrix

`src/core/platform/render/tests.rs` v2.1 locks exact golden values for:

- **11 shapes**: 854x480 and 320x180 and 960x540 and 640x360 and 480x270
  (16:9 games) into 1920x1200 / 1920x796 / 1920x1080 / 608x342 / 1280x1024
  / 400x800 / 2400x1080; 480x854 (portrait game) into 1920x1200 and
  1200x1920; 400x400 (square) into 1920x1200.
- **3 fits** x every shape (letterbox / cover / stretch), exact scale and
  top-left per shape.
- **pixel-perfect** on/off/auto: uniform and integer (on), uniform (auto)
  on every shape.
- **the clamp**: 640x360 into 400x800 letterbox stays 1.0 at top-left
  (-120, 220); 320x180 cover into 200x150 stays 1.0 at (-60, -15);
  stretch keeps 0.625.
- **the field regression**: cover on 1920x796 is uniform `1920/854` with
  top-left `(0, -141.577)` (footprint height 1079.157, NOT 1080 — the
  inset window cuts it); letterbox on the same window bars on x only.
- **rotation**: rot-90 equals the swapped-resolution fit for every shape
  and mode.

Any change to `game_view_transform` or `footprint` that drifts a golden
value fails with the specific shape and numbers, not a vague visual bug.

## How to verify on a device

1. Build the APK with the sola v1.7 fork and install.
2. `adb logcat -s usagi` (or the engine's tag) while launching: expect
   one boot line and one or more `display: window resized to ...` lines
   as the orientation lock and immersive settle land; the last line must
   show the live window (1920x1200 or the inset-settled size) and a
   plausible fit scale (2.25x/2.25x cover for USAGI SURVIVORS on the
   field device would mean the bug is back: the settled window is
   1920x1200, so cover must log 2.50x).
3. The picture: no black band, no cropped top, UI anchored to the *game*
   corners under the fit mode you set.
4. Rotate the device / toggle system bars: the resize diagnostic must
   fire and the picture must re-fit without restart.

## Intentionally not changed

- The engine still boots Android at `res * 2` (a HiDPI hint for the
  surface the OS creates first); the sync hook makes the follow-up
  correction cheap and correct.
- The sub-1.0 clamp stays (locked by test): uniform fits below 1.0 are
  clamped to 1.0 on purpose.
- Desktop and web paths are untouched — their window size is exact from
  `InitWindow` onward, and their fit math already matches the contract
  (the 1920x1200 letterbox reference shot is textbook-correct).
- raylib upstream is not modified; the divergence lives in the sola glue
  where it can be stripped, versioned and tested independently.
