# The Pico-8 Shim

Status: Semi-Active - Maintainers. Last reviewed: v3.2.0

Base: `rlyrvra/usagi@feature` = v3.1.0 (`67830bc`). This doc centralizes
the facts about the inbound Pico-8 shim (0113 §per-shim docs). It is a
Semi-Active seed: maintained only when a trigger fires (0113 §maintenance
triggers) or a maintainer pushes it back into relevance.

## Contents

- [Identity](#identity)
- [What it covers](#what-it-covers)
- [Behaviors preserved from Pico-8](#behaviors-preserved-from-pico-8)
- [What it does not cover](#what-it-does-not-cover)
- [Maintenance notes](#maintenance-notes)
- [What would change our mind](#what-would-change-our-mind)

## Identity

| Field | Value |
| --- | --- |
| Name | pico8 |
| Direction | inbound — Pico-8 muscle memory hosted on the usagi surface (0113 §what counts as a shim) |
| Target runtime | the usagi engine itself (both flavors) |
| Source dir | `examples/shims/pico8/` (`pico8.lua` 271 lines, `main.lua` example, `sprites.png`) |
| Shim version | unversioned; registry baseline is engine v3.1.0 (`67830bc`) |
| Installed by | `require "pico8"` inside a Usagi project (installs bare globals) |
| Status | Semi-Active — minor priority |

The direction matters: this is NOT a way to run Pico-8 carts in Usagi and
not a way to run a Usagi project outside the engine. It is a thin global
layer (`spr`, `cls`, `rectfill`, `btn`, `flr`, …) so hands trained on
Pico-8 keep working inside Usagi. The header of `pico8.lua` states this
contract in its first line.

## What it covers

From the source header (`pico8.lua:9-14`), the subset that maps cleanly
onto the current usagi API:

| Group | Functions |
| --- | --- |
| draw | `cls`, `rect`, `rectfill`, `circ`, `circfill`, `line`, `print`, `pset`, `spr` (flip args), `sspr` (stretch + flip args) |
| input | `btn`, `btnp` |
| math | `flr`, `ceil`, `abs`, `min`, `max`, `mid`, `sqrt`, `sgn`, `cos`, `sin`, `atan2`, `rnd`, `srand`, `time`, `t` |
| table | `add`, `del`, `foreach`, `count`, `all` |
| string | `sub`, `chr`, `ord`, `tostr`, `tonum` |

## Behaviors preserved from Pico-8

The wrappers adjust the index conventions so cart literals keep working
(`pico8.lua:5-35`):

- `spr(0)` draws the first sprite — Pico-8 is 0-based, usagi is 1-based;
  the wrapper adds 1.
- Colors are 0-based in Pico-8 (`rectfill(..., 8)` is red) but 1-based in
  usagi (`gfx.rect_fill(..., 9)` is red); each color argument bumps by 1.
- `cos`/`sin` take turns (0.0-1.0), not radians, and `sin` is negated for
  Pico-8's screen-Y-down convention.
- `rect`/`rectfill` take inclusive corner coordinates (x0, y0, x1, y1)
  while usagi takes (x, y, w, h) — the wrapper converts.
- `print` shadows Lua's stdout `print`; a pico8 example that needs stdout
  uses `io.write`.

## What it does not cover

From the source header (`pico8.lua:15-18`), with the blocking reason per
row (the T1-style record for future work):

| Missing | Why it is missing |
| --- | --- |
| music | usagi `music.*` is name-keyed; Pico-8 carts use index keys — needs a cart-shape mapping decision, not just a wrapper |
| palette swap (`pal`/`palt`) | usagi's recolor path is per-call swap tables; the Pico-8 persistent-palette model differs |
| camera, clip | the engine owns the view; a shim-level camera would fight the real one |
| `fillp` | no usagi equivalent |
| `peek`/`poke` | no memory model on the usagi surface |
| map, `mget`/`mset` | tile maps exist in usagi (`tile.*`) but the Pico-8 map-string format needs a loader decision |
| sfx (index-keyed) | usagi sfx are name-keyed, same decision as music |

## Packing (as of shim v1.0.0 — the 0114 P6 target)

pico8 packs through the same builder, the same logistics, zero new code
paths (0114's "adding a target = adding data" claim, realized):

- **Registration**: `examples/shims/pico8/target.json` — inbound, shim
  v1.0.0, compat v1.0.0, five domains (`draw`, `input`, `math`, `table`,
  `string`), no guide, no extras, no assets.
- **Decomposition**: the single-file `pico8.lua` monolith (271 lines)
  decomposed into `pico8/init.lua` (bootstrap: the compat safety net +
  `require("pico8.core")`), `pico8/core.lua` (PACKED_ORDER-driven domain
  requires; the one packer-written line), and
  `pico8/domains/{draw,input,math,table,string}.lua` — verbatim extracts.
  The inbound shim has no cross-domain file-local state, so the love2d
  target's shared registry environment is not needed here: the domains
  are plain require-able chunks whose top-level global assignments ARE
  the install (the engine's VFS searcher maps
  `require("pico8.domains.draw")` onto `pico8/domains/draw.lua`). The
  monolith stays at `pico8.lua` as the probe example's require target and
  the single-file alternative.
- **Scan mode**: the API surface is bare globals (`cls`, `spr`, `btn`,
  `flr`, ...), so the scanner runs its inbound mode — bare-globals name
  maps harvested from the domain sources, word-boundary matching.
- **Packed layout**: `pico8/init.lua`, `pico8/core.lua`,
  `pico8/domains/<used>.lua`, `lib/compat.lua`, `pico8/manifest.json`.
  Tree-shaken like every target: only the globals the cart calls pack
  (plus their domain's declared deps). The manifest follows the same
  update contract — version check, sha256 user-edit guard, refuse-don't-
  delete.
- **Shadow warning**: require resolves `pico8.lua` (file) BEFORE
  `pico8/init.lua` (directory), so a legacy hand-copied monolith would
  silently win over a packed package. The packer warns loudly when the
  root has `pico8.lua`; it never deletes it (non-invasive).
- **Verified**: the engine-path test packs a cart project and requires
  `pico8` through the real VFS searcher + engine API — globals live,
  pico-8 semantics preserved (`sgn(0) == 1`, `mid(3,1,2) == 2`,
  `flr(1.5) == 1`).
- Install lines for the cart's `main.lua`, in this order:
  `require "lib.compat"` then `require "pico8"` (the compat layer serves
  carts that use `//` or bitwise operators under the luajit flavor).

## Maintenance notes

- Triggers: T1 (a usagi API the covered list maps onto changes — e.g. the
  gfx call shapes or the input mask), T2 (a cart pattern misbehaves), T6
  (a maintainer revives it). Everything else leaves this shim alone.
- Flavor rule: the shim is engine-side Lua and already honors the
  two-flavor gate (no 5.3+-only syntax); keep it that way (0113 §workflow,
  flavor note).

## What would change our mind

- If real cart porting becomes a goal (loading `.p8` files), this stops
  being a muscle-memory shim and becomes a cart loader project with its
  own doc — the covered/missing tables would be rewritten around cart
  semantics.
- If the index-keyed audio mapping gets a decision, music/sfx move from
  the missing table to the covered one (MINOR bump in the packing flow,
  doc row here).
