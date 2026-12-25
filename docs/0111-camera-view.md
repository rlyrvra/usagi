# 0111 — camera view: the flicker fix, the zoom model, and the culling pattern

Status: **landed** (patch series 3.0.0). This note records what the camera
round changed, why the player stopped flickering, and the culling pattern
games are expected to run themselves.

## 1. The flicker root cause (the drop flushes the batch with the camera live)

The report: the player sprite flickered whenever the camera moved.

Mechanism: rlgl uploads `State.modelview` as a shader uniform **at flush
time** (`rlDrawRenderBatchActive` → the `matMVP` glUniformMatrix4fv in
rlgl.h). `DrawScope::drop` — the frame-end guard — cleared the camera
matrix *before* the guard's `EndTextureMode` flushed the frame's pending
batch. So every queued draw of that frame flushed with the **identity**
matrix: the world rendered unshifted for exactly one frame, then snapped
back on the next frame's flush. Under a moving camera that reads as the
sprite flickering between two positions.

The fix (draw_context.rs): `DrawScope::drop` now flushes the pending batch
(`rlDrawRenderBatchActive`) *before* `cam_clear_matrix`, while the camera
modelview is still live. The EndTextureMode flush then sees an empty batch.
A live clip already flushed everything through `clip_force_end`
(EndScissorMode flushes), so that path just pays an empty-flush no-op.

Contract for everything that follows: **a camera move is never one frame
behind.** The camera smoke's jump row locks it in — `camera.set` far away,
then the very next frame's `gfx.get_px` snapshot must already show the
world at the new offset.

## 2. The zoom model (3.0)

`camera.set_zoom(z)` (clamped 0.05..20) rides the RT modelview as
`S(zoom) * T(-offset)`:

```
screen = (world - offset) * zoom
```

- The zoom **pivots at the camera position** (the offset), not the screen
  center — zooming keeps the view's top-left anchored.
- zoom = 1 keeps the historical pure-translation path bit-for-bit (the
  pixel-grid contract stays the default).
- The view covers `GAME_W / zoom × GAME_H / zoom` world pixels; the
  follow/bounds math and `screen_to_world` / `world_to_screen` all speak
  the scaled view.
- The sign is `-offset`: content moves opposite the camera (the earlier
  +offset build read as reversed controls on the device).

Headless locks: opposite-sign translation, zoom pivot at the camera,
set_zoom clamp + mirror sync (src/core/api/tests/camera.rs).

## 3. The culling pattern (`camera.view()`)

The engine deliberately does **not** cull draws outside the view: a queued
draw outside the RT is a cheap clipped batch entry, and silently skipping
draws would break deliberate off-view tricks (get_px staging, target
staging). Instead the camera hands the decision to the game:

```lua
local vx, vy, vw, vh = camera.view() -- visible world rect (zoom-aware)
for _, e in ipairs(entities) do
  if e.x + e.w >= vx and e.x <= vx + vw
     and e.y + e.h >= vy and e.y <= vy + vh then
    draw(e)
  end
end
```

- `camera.view()` returns `(x, y, w, h)` in world pixels at the current
  offset **and zoom** — the same numbers the follow/bounds math uses.
- Read it once per `_draw`, not per entity.
- Worth it when the scene has thousands of entities whose draw calls do
  Lua-side work before queuing (measured text, per-entity color math).
  Not worth it for a hundred static sprites.

`examples/systems/camera/` demos the pattern on key 5 / BTN4 with a live
drawn/skipped counter, and the smoke's culling row asserts the counts add
up. meta/camera.lua documents the helper plus the flush contract above.

## 4. Sign-off rows

| Row | Patch | Rig | Result |
| --- | --- | --- | --- |
| Camera zoom (set_zoom, drop flush, sign) | 0111 | headless both flavors | USAGI_CAMERA_SMOKE translation + zoom PASS |
| Camera jump renders at the new offset (flicker regression) | this round | headless | USAGI_CAMERA_SMOKE jump row PASS |
| Culling counts add up (view() box test) | this round | headless | USAGI_CAMERA_SMOKE culling row PASS |
