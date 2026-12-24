# The Native Editor — Weltmeister, Folded Into Usagi

Status: Active — Maintainers. Written: v2.5.0; completed through E2.7 in
the 3.0.0 cycle — the editor is the finished Weltmeister port.
Builds on: `0105-impactjs-shim.md` (the shim + the level format),
`0106-impactjs-parity.md` (the porting plan; the P2 authoring story), and
`0107-ecs-evolved.md` (the entity vocabulary the editor edits). The
editor: `examples/impactjs/editor.lua` + `editor_lib.lua` (run: `just example
impactjs/editor`).

## Contents

- [The decision](#the-decision)
- [What Weltmeister is, feature by feature](#what-weltmeister-is-feature-by-feature)
- [Research: how a native editor gets built here](#research-how-a-native-editor-gets-built-here)
- [The attempt (what landed)](#the-attempt-what-landed)
- [The roadmap](#the-roadmap)
- [What would change our mind](#what-would-change-our-mind)

## The decision

ImpactJS shipped Weltmeister, a browser-based level editor — the piece of
the Impact story no engine swap replaces, because it is an AUTHORING tool,
not a runtime. The 0106 plan first proposed a web tile painter; that
decision is superseded. The editor goes NATIVE, inside the engine, the way
the tools (console, profiler, pause menu) already are:

- **Zero web dependency.** Authoring happens in the same window the game
  runs in, on every target the engine runs on.
- **The engine IS the toolkit.** The editor draws with `gfx`, reads the
  mouse through `input`, persists through the save-slot system, and prints
  exports through the console. No external app, no GUI framework port, no
  new platform story.
- **One vocabulary end to end.** The level format is the Weltmeister JSON
  the shim loads (docs/0105); the entities the editor places are the same
  names the 0107 ECS world spawns; `usagi.read_json` feeds both editor and
  game. The friction the mission targets — "creating games" — is exactly
  the editor-to-game seam.

## What Weltmeister is, feature by feature

| Weltmeister (Impact's editor) | The native counterpart | Status |
| --- | --- | --- |
| Tile layer painting (paint/erase, brush from the tileset) | `editor.lua` paint/erase modes, the sheet-paged brush strip, SHIFT+drag rectangle fill with a live outline preview | **Landed (E2.6)** |
| Multiple layers + the collision layer | the LAYER tool: `[ ]` switch + the E2.7 Slab panel (visibility checkboxes, click-name-to-activate, ADD/DEL with collision and last-layer protected, UP/DN reorder, W/H map-resize steppers), V visibility shortcut | **Landed (E2.4 + E2.7)** |
| Entity placement (arbitrary classes + settings form) | entity palette (`editor_lib.ENTITY_PALETTE`, the E2.7 Slab window), center-coord placement, sizes from `editor_lib.ENTITY_SIZES` | **Landed (attempt + E2.7)** |
| Entity settings form (Weltmeister's per-class fields) | the INSP tool: `editor_lib.ENTITY_FIELDS` registry, click-to-select, then the E2.7 Slab inspector - NumbersOnly text inputs (exact entry, ENTER commits through `field_set`), name-click reset (un-override), delete + reset-all; each edit commits to the ring | **Landed (E2.5 + E2.7)** |
| Entity move/resize | grab-and-drag move; resize = settings w/h steppers, honored in-editor by `entity_box` and at spawn by the shim (a real size write through the facade proxy) | **Landed (E2.5)** |
| Level save/export (Weltmeister writes level JS) | `usagi.write_json` writes `data/level_test.json` directly (P2.14, dev-only by construction); refused targets fall back to the save slot + stdout export | **Landed** |
| Load existing levels | `usagi.read_json("level_test.json")` (the demo's level) | **Landed (attempt)** |
| Pan/zoom the level view | camera pan (arrows/WASD, shift = fast) + integer zoom 1..4 (`+`/`-`/wheel, view re-clamps, `img_sspr_ex` scaled cells, tint 0 = palette-independent white) | **Landed (E2.4)** |
| Undo/redo | CTRL+Z / CTRL+Y over the `editor_lib` cursor ring — one step per committed action (stroke, place, delete, drag, new level), 40 deep, plain-data snapshots | **Landed (E2.3)** |
| Layer visibility toggles | per-layer (`V` / click-VIS, the `visible` field) + TAB toggles the collision overlay, which draws as an autotile-style outline (open-edge bitmask, world edges included) | **Landed (E2.4 + E2.6)** |
| Grid rendering | the 8px grid overlay | **Landed (attempt)** |

The goal is not a byte-for-byte Weltmeister clone — it is the feature set
that made Impact small-games-friendly, running natively and composing with
the engine's own (better) pieces: the engine's camera, save slots, console,
and the ECS entity model all do work Weltmeister hand-rolled.

## Research: how a native editor gets built here

The constraint set: pure Lua or pure Rust (no `.dll`/native-only features —
the standing rule), must run on every engine target (desktop, web, Android),
and must render INSIDE the game view (the editor shares the frame with the
game, like the console and profiler overlays do).

| Option | Verdict |
| --- | --- |
| **Hand-rolled immediate-mode UI on `gfx` + `input`** | **Chosen for the attempt.** The widget vocabulary an editor needs at v1 is tiny: buttons, strips, a canvas, a highlight — every one is a `rect_fill` + `text` + a point test. The console and profiler overlays prove the engine renders this cleanly at 60fps. No dependency, no adaptation layer, works everywhere today. |
| **Slab** (love2d immediate-mode GUI, MIT, pure Lua — on awesome-love2d) | **The upgrade candidate.** Slab draws through LOVE's graphics calls; on usagi it would need its backend pointed at `gfx` (the loveify shim's drawing mappings cover most of what Slab touches). If the editor's widget needs grow beyond hand-rolling (trees, docks, text inputs for the settings inspector), porting Slab's backend is the move — it is pure Lua, so no `.dll` concern. |
| **Tiled** (the external map editor) | **Format-compat path, not the product.** Tiled's JSON differs from Weltmeister's shape (but both are flat tile arrays + object lists; a converter is a one-file Lua script). Documented as an interop route for people who already author in Tiled; the native editor remains the built-in story. |
| **egui / iced / a Rust GUI** | **Rejected for now.** A Rust-side GUI renders in a separate pass/window and splits the platform story (web has no egui); the engine's UI convention is in-frame Lua-drawn, and the editor follows it. |
| **A web tile painter** (the old 0106 P2) | **Superseded** by this decision — the whole point is not needing the browser. |

Library access note: the sandbox/awesome-love2d surface gives us Slab's
source under MIT whenever the E2.7 trigger fires. Nothing in this doc
requires a native-only dependency, honoring the no-`.dll` rule.

## The attempt (what landed)

`examples/impactjs/editor.lua` (the tool) + `editor_lib.lua` (the pure
level-model helpers, headless-tested in `src/core/api/tests/editor_lib.rs`):

- **Load**: `usagi.read_json("level_test.json")` — the demo's level, as-is.
  Missing file → a fresh blank 40x22 level (`editor_lib.new_level`).
- **Tools**: PAINT (drag tiles from the brush strip), ERASE, ENT (place /
  grab entities; the palette is Player/Coin with center coords and sizes
  from `ENTITY_SIZES`), MOVE (grab-and-drag, right-click deletes). Hotkeys
  1-4, plus toolbar buttons.
- **Layers**: the tiles layer paints through the tileset (`tileset.png`,
  the demo's own); the collision layer paints the same way and ALSO draws
  as a pink overlay (TAB toggles).
- **View**: camera pan with clamping, the 8px grid overlay, the mouse cell
  highlight, the world-coords readout.
- **Persist**: ENTER (or SAVE) → `usagi.write_json("level_test.json", level)`
  — the exact file the demo loads (E2.2); on targets that refuse writes the
  save falls back to `usagi.save("editor_level", level)` + the full JSON via
  `usagi.to_json` printed to stdout. N → new blank level. CTRL+Z / CTRL+Y →
  undo/redo over the committed-action ring (E2.3).
- **Composition**: the demo's `main.lua` loads the same JSON through
  `ig.load_level_json` — edit, save, run, no conversion step.

Known gaps: none open from the E2 list — the collision overlay's
"separate render layer" gap closed as the E2.6 autotile outline (a
bitmask draw, not a second pass). E2.7 (Slab adoption) stays on its
trigger, which has not fired: the widget vocabulary (buttons, strips, a
canvas, steppers) has not outgrown hand-rolling.

## The roadmap

- **E2.1 — the attempt (DONE, this series).** The feature set above,
  headless model coverage, 0108.
- **E2.2 — direct file export (DONE).** `usagi.write_json(path, table)` /
  `usagi.write_text(path, s)` landed as 0003 P2.14: `VirtualFs::write_file`
  with a refusing default (bundles are immutable, web/Android have no
  project dir) and the disk backend the one override — dev-only by
  construction, not by flag. The editor's SAVE writes
  `data/level_test.json` directly and falls back to the save-slot + stdout
  export exactly where a write is refused. The write triggers the data
  reload (chunk re-exec without `_init`), so the editor keeps its session
  across its own save — `State` is a reload-safe global now.
- **E2.3 — undo/redo (DONE).** `editor_lib.ring_new/push/undo/redo`: an
  after-style cursor ring of plain-data deep copies, cap 40, push drops the
  redo tail. The editor commits once per action — a paint/erase stroke
  commits on release, entity place/delete and drags commit per action, new
  level commits. CTRL+Z / CTRL+Y. Headless contract coverage in
  `editor_lib.rs` (copy independence, floor/head, branch-over-redo,
  nested settings, cap eviction).
- **E2.4 — layers + zoom (DONE).** `editor_lib.add_layer/remove_layer/
  reorder_layer/layer_visible/set_layer_visible` (pure, headless-tested:
  insert-before-collision, both load-bearing refusals, visibility as an
  editor-view flag with pre-E2.4 levels needing no migration) + the LAYER
  tool strip (`[ ]` switch, ADD/DEL/UP/DN, click-VIS) + integer zoom 1..4
  on `+`/`-`/wheel with re-clamping and `img_sspr_ex` scaled cells (tint 0
  = the palette-independent white). The brush strip grew sheet navigation
  (`,`/`.` page through a sheet-dims-aware tile count from `gfx.img_size`,
  multi-row sampling — which also fixes the attempt's 8-brush strip
  sampling past the demo sheet's 6 tiles). The shim loads every layer
  (collision by name, the rest as background maps), so extra layers are
  game-safe; visibility stays editor-view-only by design.
- **E2.5 — the entity inspector (DONE).** `editor_lib.ENTITY_FIELDS` is
  the fragment registry the form edits (a project extends it by mutating
  the table after require — the `ig.fragments`-style publish, editor
  side): Player exposes jump/accelGround (the demo's real physics
  scalars), Coin exposes value (the demo's check scores it), both expose
  w/h. `fields_for/field_value/field_step/field_reset` are pure and
  headless-tested; the INSP tool (hotkey 6) renders the form with name-"
  click reset (un-override) and < > steppers, each step committed. Resize
  survives the run: the shim's loadLevel translates settings w/h into a
  real size write through the facade's size proxy (settings merge onto
  the spawn = the 0107 fragment translation), class prototype as the
  fallback. The demo's Player check reads the coin's value fragment — the
  editor-to-game seam runs end to end.
- **E2.6 — ergonomics (DONE).** `editor_lib.resize_level/fill_rect/
  collision_edges`, pure and headless-tested: map resize (every layer,
  overlap preserved, entities clamped per their effective size, refusals),
  rectangle fill (any corner order, clamped, id 0 erases), and the open-edge
  bitmask the overlay now draws (dim fill + bright lines on open edges —
  the collision layer reads as connected shapes). The editor: SHIFT+drag
  rect fill with a live preview, and W-/W+/H-/H+ steppers in the LAYER
  strip, each step committed.
- **E2.7 — Slab adoption (DONE, patches 99-101).** The trigger fired
  exactly where the research table predicted: exact numeric entry,
  dropdowns, checkboxes, and scrollable lists were past what rects+lines
  can soundly do. Slab (MIT, pure Lua) is vendored at `runtime/slab/`
  behind a `love` bridge (`runtime/slab_bridge.lua`, the draw/input
  backend pointed at `gfx`/`input`); the editor's ENT palette, LAYER
  list, and INSP inspector run as floating Slab windows while the
  toolbar and the brush strip stay hand-rolled (sprite thumbnails are
  the one form rects+lines still do better). The panels settle first in
  `_update` and the editor stands its own input down while a panel has
  it: keys under `IsAnyInputFocused`, clicks and wheel under per-frame
  window rects. The inspector commits exact values through
  `editor_lib.field_set` on ENTER; the tour example
  (`examples/ui/slab_tour`) doubles as the bridge's living manual. Two
  marked vendored diffs keep the tree flavor-parity clean: the Lua 5.5
  for-loop assignment in Dialog.lua and the utf8 fallback in Input.lua
  (the luajit flavor has no utf8 module; the single call site falls back
  to a byte-wise backstep, exact for the ASCII bitmap font).

## What would change our mind

- If `usagi.write_json`'s sandbox review shows the FS-backed write path is
  unsound on any target, E2.2 falls back to the save-slot + console export
  story permanently (the attempt's current behavior), and the editor keeps
  full utility without file writes.
- If a real port brings its own editor workflow (Tiled-native teams), the
  format-conversion route may graduate to a supported `usagi tileconvert`
  CLI subcommand instead of editor features.
- If hand-rolled UI starts leaking editor logic into draw code (the
  console/profiler boundary), E2.7's Slab trigger fires early. (It did —
  the vocabulary outgrew rects+lines and E2.7 landed.)
