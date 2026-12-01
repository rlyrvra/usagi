# batching

One-frame demo of every `gfx.*_batch` function. Compare with
`examples/bunnymark` for the same shape of workload drawn one call at a
time — the frame-time difference is what batching buys you.

## Run it

```
usagi dev examples/batching
```

or `just example batching` from the repo root.

For the two sprite waves:

```
# sprites.png       — sprite sheet, SPRITE_SIZE cells (gfx.sspr_batch)
# sprites/character.png — single-frame named image (gfx.img_sspr_batch)
```

Any size works for `character.png`; the wave spacing adapts to the
image's native dimensions. `sprites.png` must use the project's
`usagi.SPRITE_SIZE` cell grid (16×16 by default).

Both sprite waves are silent no-ops when their asset is missing, so the
demo runs cleanly with just `sprites.png`, just `sprites/character.png`,
or neither.

## What it draws

| Batch | Workload | Visual |
|---|---|---|
| `gfx.lines` | 100 horizontal starfield segments | left-to-right drift |
| `gfx.circs_fill` | 1200 drifting particles | confetti field |
| `gfx.tris_fill` | 60 rotating triangles | twinkling shards |
| `gfx.rects_fill` | 200 bouncing rects + HUD bg | brick blizzard |
| `gfx.pxs` | 500 scattered pixels | dust layer |
| `gfx.sspr_batch` | 500 sprites in a sine wave | bottom-third wave, needs `sprites.png` |
| `gfx.img_sspr_batch` | ~14 character sprites in a wave | middle wave, needs `sprites/character.png` |
| `gfx.texts` | floating damage numbers + HUD | scoring readout |
| `gfx.circs` / `gfx.circs_ex` / `gfx.lines_ex` / `gfx.tris` / `gfx.rects_ex` | corner rosette | spinning ornament, top-right |

All 14 batch functions are exercised. Each is one FFI crossing per
frame regardless of entry count — the 500-sprite wave and the 1200-dot
confetti field cost the same as one sprite and one dot apiece.

## `img_sspr_batch` vs `sspr_batch`

Identical batch pattern; the only difference is the source:

- `sspr_batch(sx, sy, sw, sh, positions, dw, dh, ...)` — slice of the
  shared `sprites.png` sheet. `sx, sy, sw, sh` index into the sheet in
  pixels.
- `img_sspr_batch(name, sx, sy, sw, sh, positions, dw, dh, ...)` — slice
  of `sprites/<name>.png`. The whole image is used here, so `sx, sy, sw,
  sh = 0, 0, cw, ch`.

A game using frame-by-frame animation would pass a per-frame slice of a
character sprite strip; the batch still fires in one call.

## Sprite assets

To see both waves:

```
cp path/to/sprites.png examples/batching/sprites.png
mkdir -p examples/batching/sprites
cp path/to/character.png examples/batching/sprites/character.png
```

`sprites.png` example: copy from `examples/spr/sprites.png` for the
default 16×16 sheet. Any `character.png` works — the wave spacing and
count adapt to the image width.