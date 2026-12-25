# `usagi loveify` Shim

Canonical files used by `usagi loveify`.

This directory exists for two reasons:

1. `usagi_shim.lua` and `conf.lua` here are the **source of truth**. The
   `usagi loveify` CLI embeds them via `include_str!` at build time, so edits
   here ship in the next `cargo build`.
2. This README documents how to USE the shim. Every fact about the shim —
   the supported-API registry with semantic versions, what is intentionally
   not shimmed, the Lua-syntax compatibility table, the known gaps — lives
   in its central doc: [`docs/0115-shim-love2d.md`](../../../docs/0115-shim-love2d.md)
   (one home per fact, per the docs conventions). The maintenance workflow
   and the shim registry live in
   [`docs/0113-shim-maintenance.md`](../../../docs/0113-shim-maintenance.md).

## What the canonical files do

- `usagi_shim.lua` (v2.18, ~4.9k lines): pure Lua. Reimplements Usagi's
  runtime API (`gfx.*`, `input.*`, `sfx.*`, `music.*`, `usagi.*`, `util.*`,
  `effect.*`) plus the `font.png` / `palette.png` / `sprites.png` autoloads,
  against Love2D 11.5's APIs. The per-domain registry — including what is a
  real port vs a documented stub vs a no-op — is the 0115 doc, not this file.
- `conf.lua`: sets `t.window = false` so the shim's `love.load` can open the
  window at your `_config().game_width / game_height` in one step. Without this,
  Love opens a default 800×600 window first and the shim resizes after, causing
  a visible flash.

## How to use the shim

Run `usagi loveify`. Don't copy these files in by hand.

```sh
usagi loveify path/to/your-usagi-game path/to/your-love-port
cd path/to/your-love-port
love .
```

See the "Porting to Love2D" section of `README.md` at the Usagi repo root for
the full workflow.

## What the shim covers

The full registry (92-function `gfx`, 23-function `input`, saves, JSON,
effects, audio, the documented-stub subsystems, the verbatim
`tile`/`spatial`/`draw`/`preload`/`i18n` ports, and the deliberately
not-shimmed engine features) lives in
[`docs/0115-shim-love2d.md`](../../../docs/0115-shim-love2d.md). Highlights:

- Real ports: the draw primitives, sprites/named images, render targets,
  pixel readback, input (keyboard/gamepad/mouse/touch), saves + JSON,
  effects (hitstop/shake/flash/slow-mo/transitions), `sfx`/`music`,
  `util`, and the five verbatim runtime ports.
- Documented stubs (parse, load, no-op): `timer`, `tween`, `anim`, `audio`,
  `nav`, `physics`, the `rng` stream, and half of `camera`.
- Compute/SSBO/GPU-batch calls: accepted no-ops behind the
  `gfx.gpu_caps().compute == false` probe.

## Lua compatibility

Love 11.5 runs on LuaJIT (Lua 5.1 plus cherry-picks); Usagi runs on Lua 5.5
plus a compound-assignment preprocessor. What differs and how to convert it
(`//`, bitwise operators, `string.pack`, `<const>/<close>`, `goto`) is a
table with exact conversions in
[`docs/0115-shim-love2d.md`](../../../docs/0115-shim-love2d.md#lua-syntax-compatibility).
Today `usagi loveify` expands compound assignments in the port and warns at
each remaining incompatibility; the planned non-invasive flow (shim package +
`lib/compat.lua` + a shipped `syntax_conversion.md` guide) is specified in
[`docs/0114-shim-package-architecture.md`](../../../docs/0114-shim-package-architecture.md).

## You own the shim

After `loveify`, the shim lives in your project as `usagi_shim.lua`. It's yours
now. Change it if you want. You can keep using the Usagi API or move away from
it. Replace chunks with idiomatic Love code as your game's needs diverge from
Usagi's API. Strip out modules you don't use. Add Love features the shim doesn't
expose. Future Usagi releases may iterate on this file, but once you've ported
you're on your own copy and that's the intended outcome. (The 0114 packer
honors this: it refuses to overwrite a shim you have edited unless you force
it.)
