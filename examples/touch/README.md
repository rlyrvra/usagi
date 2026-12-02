# touch playground

Demo of the two touch APIs and how they interact with the existing input
pipeline. Runs on web, on native touchscreens, and on plain desktops
(with keyboard/gamepad driving the same actions).

## Run it

```
usagi dev examples/touch
```

or `just example touch` from the repo root.

## What it does

Two independent visual layers:

1. **Overlay-driven** (via the abstract `ACTION_*` pipeline):
   - Yellow cursor moves with LEFT/RIGHT/UP/DOWN from keyboard, gamepad,
     or the virtual D-pad.
   - BTN1 fires a sparkle burst at the cursor (keyboard Z/J, gamepad
     South, or virtual BTN1).
   - START toggles the pause menu (keyboard Esc, gamepad Start, or
     virtual START). The pause menu itself responds to virtual
     LEFT/RIGHT/UP/DOWN/BTN1.

2. **Raw touch API** (`input.touch(i)`):
   - Touching anywhere draws a white circle at the exact touch point
     with a per-index label. Even touches on letterbox bars render
     (with out-of-game coords — that's honest data).
   - Pressed touches spawn a green expanding ghost.
   - Released touches spawn a red expanding ghost (position tracked
     from the last frame the touch was held, because `input.touch(i)`
     returns nil the frame it lifts).

## Two modes, one config line

`usagi.conf`:

```
show_touch_controls = true
touch_buttons = LEFT, RIGHT, UP, DOWN, BTN1, START
```

Setting `show_touch_controls = false` disables the overlay but keeps
`input.touch()` fully live — you see the raw circles, no virtual
buttons. That's the mode for building a custom touch UI (swipe,
pinch, tap-to-select, nonstandard button layout, etc.).

The `input.touch(i)` API is **always** available regardless of
`show_touch_controls`. The overlay is one consumer of it; your game
can be another.

## What you need to supply

The overlay needs one PNG per listed action at `sprites/touch_<ACTION>.png`:

| Action | File | Suggested size |
|---|---|---|
| LEFT   | `sprites/touch_LEFT.png`   | 32×32 |
| RIGHT  | `sprites/touch_RIGHT.png`  | 32×32 |
| UP     | `sprites/touch_UP.png`     | 32×32 |
| DOWN   | `sprites/touch_DOWN.png`   | 32×32 |
| BTN1   | `sprites/touch_BTN1.png`   | 40×40 |
| START  | `sprites/touch_START.png`  | 32×32 |

Hit-testing uses each sprite's native dimensions, so 32×32 is a
comfortable finger target. Missing sprites log a warning and skip;
the demo runs without them (just no virtual button for that action).
If you supply only a subset, only those buttons appear.

## Testing without a touch device

**Web (easiest):** open the demo in a desktop browser, then in Chrome /
Edge / Firefox DevTools toggle device emulation (`Ctrl+Shift+M` on
Windows/Linux, `Cmd+Shift+M` on macOS) and enable touch. Simulated
touch events flow through raylib's emscripten backend into both the
raw API and the overlay.

**Native touchscreen:** works out of the box. Both Windows touch and
touchscreen Chromebooks / tablets are covered by raylib's native
`GetTouchPointCount`.

**Desktop with mouse:** touch stays at 0. The cursor still moves by
keyboard and BTN1 still fires. The virtual buttons are drawn but
inert (mouse clicks do not simulate touch — that's raylib's design).
This is the honest answer: no touch device, no touch events.

## Pause menu from touch

Tapping virtual START toggles the pause menu. Inside the menu,
virtual UP/DOWN move the selection, virtual BTN1 confirms, virtual
BTN2 back outs. The overlay sits above the pause chrome (it draws
after the RT blit), so its buttons remain visible while paused.

`InputSwallow` masks touch state during the pause close frame — the
dismiss tap does not leak into `_update`. Same rule as the mouse and
gamepad.

## API surface at a glance

| Function | Returns | Notes |
|---|---|---|
| `input.MAX_TOUCHES` | `10` | Engine constant |
| `input.touch_count()` | `0..10` | Active touch count this frame |
| `input.touch(i)` | `(x, y)` or `(nil, nil)` | 0-based; `nil` when `i >= count` |
| `input.touch_held(i)` | `bool` | |
| `input.touch_pressed(i)` | `bool` | Fires once per down edge |
| `input.touch_released(i)` | `bool` | Fires once per up edge |

Positions are game-space pixels — same inversion as `input.mouse()`.
Touches landing on letterbox bars yield out-of-bounds coords, matching
mouse behavior; games should bounds-check.

## Web mouse-synthesis note

On web, raylib synthesizes mouse events from touch. A tap fires both
`input.mouse_pressed(MOUSE_LEFT)` **and** `input.touch_pressed(0)`.
The raw API is great for one-finger gestures — you don't need to
check both — but games with mouse handlers should branch on
`usagi.PLATFORM == "web"` if the distinction matters. The overlay's
virtual buttons work through the action pipeline, so they don't have
this issue (the hit-test fires only when the touch lands inside the
button's rect).

## Visual cheat sheet

| Element | What it shows |
|---|---|
| Yellow square | Cursor moved by directional actions |
| Orange sparkles | BTN1 burst, fires from keyboard/gamepad/virtual |
| White circles + numbers | Raw touch positions, per-index labels |
| Green expanding ring | `touch_pressed(i)` fired |
| Red expanding ring | `touch_released(i)` fired |
| HUD "touches: N" | `input.touch_count()` |
| HUD "peak: N/10" | Peak touch count this session |