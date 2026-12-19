# Live Reload Demo

`usagi dev examples/systems/live_reload_demo/main.lua`, then edit `enemy.lua` or
`slogan.lua` in any editor and save. The running game applies the edit on the
next frame and keeps its state. `Esc`/`P` opens the pause menu (one `poke`
row, however often you saved); `F5` is still the full reset.

What each line on screen proves:

| Screen line | Mechanic |
| --- | --- |
| `reload #N` | top-level code re-runs per save; `State` survives |
| `spawned_at=0` | `_init` is not called on save-triggered reloads |
| `slogan` | non-table modules reload as they always did |
| `Enemy.VERSION` / `TUNING.speed` | edited module fields reach the old table |
| `TUNING.legacy` / `Enemy.LEGACY` | fields removed from the file are really gone |
| `Enemy.EXTRA` | fields added mid-session appear |
| `1: hp=3 @v1` | enemies spawned before the save call the edited method |
| `live: damage=5 ticks=N` | runtime module fields (`live.lua`'s `refresh`) re-derive through the rewired identity instead of sticking nil |
| `pokes=N` | the same-label `usagi.menu_item` replaced, not appended |

Edits that do not compile (a half-typed save) are skipped: the overlay says
`reload skipped (compile)`, the previous code keeps running, and the next
good save applies everything saved since.

`src/core/assets/tests.rs` drives this exact folder through the reload seam
headlessly (`live_reload_demo_*` tests), so the demo is CI-tested, not just
documented.
