# 0124 · The Touch Overlay Regression: Window-Proportional Cells

Status: Active · Ships in v3.3.10 · Series `3_3_10`

Companion docs: `0120-android-screen-fit.md` (the screen-fit fix that
exposed this), `0123-bake-android-lag.md` (the other 3_3_10 field note).

## The field report

The first v3.3.4 screenshot (1400x900 downscaled onto a 1900x1200 device):
the touch overlay "works just fine". The v3.3.9 screenshot (1900x1200
native): "the controls are garbled mess, while they function well they
cover little area than before". The reporter suspected the resolution fix —
correct: "The stretch resolution now works properly, but the overlay have
regressed."

## The decode

v1.3 of `core/input/touch_overlay.rs` sized buttons at
`sprite size × touch_scale` in **raw window pixels**. The 3.3.5 screen-fit
fix (`0120`) made window size honest — and exposed the latent assumption.
be-the-bullet ships 64×64 touch sprites and no `touch_scale`, so the
overlay drew 64 **device** px buttons on a 1900×1200 surface: the
"garbled mess of small fragments" (the overlay still functioned because the
hit rects were honest, just tiny). v3.3.4 had *accidentally* looked right:
its buggy window size inflated the layout ~2.97×, landing near 190 px
buttons — a look nobody had specified, which the regression report asked
to get back.

## The fix — touch_overlay.rs v1.4

One **CELL** for the whole overlay:

```
cell = clamp(min(window_w, window_h) × 0.16, 48, 220) × touch_scale
```

- `0.16 × 1200 = 192 px` on the field device — the v3.3.4-era look,
  now by contract instead of by accident.
- The clamps keep small desktop windows tappable (≥48 px) and stop huge
  surfaces from ballooning the clusters (≤220 px).
- `touch_scale` stays a pure multiplier (README semantics unchanged);
  `touch_opacity` untouched.
- Clusters keep their cross/diamond geometry at every window size —
  `default_position` receives the same cell for every button.
- Sprites draw **aspect-fit and centered** inside the cell, so 64 px and
  128 px art packs render at the same physical size; hit rects are the full
  cell (slightly more forgiving than the art).
- Layout recomputes per frame as before, so window resize and the dormant
  → active detect-mode flip stay free.

## The verification

Xvfb at the field device shape (1900×1200, `initial_fullscreen`, the
NativeActivity shape from `0120`) running the touch playground:
D-pad cross bottom-left, face diamond bottom-right, START top-center — all
fully onscreen at the 192 px cell (measured bbox 196 px ≈ 192 + AA).
Three new tests lock the contract: the fraction on the field shape, the
clamps (and a NaN fallback), and the onscreen cluster geometry at
1900×1200.

## Intentionally not changed

- Edge margin (20 px) and cluster gap (4 px) stay fixed device px — they
  read correctly at every cell size and the pure-layout tests pin them.
- The detect-mode activation protocol (v1.3) is untouched.
