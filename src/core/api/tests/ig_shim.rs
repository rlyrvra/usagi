//! core/api/tests/ig_shim.rs
//!
//! The ImpactJS shim on the ECS (docs/0105 + docs/0107): the shim compiles
//! as one chunk through the engine's own Lua on BOTH flavors, and the sim
//! drives the real contract headlessly — facade/fragment binding, the
//! integrator + tile trace, the check()/kill()/sweep round trip, deferred
//! mid-iteration spawns, and level load from a Weltmeister-shaped table.
//! Window-only bits (gfx draws, input bindings, sfx) stay out of the sim.

use crate::core::api::setup_api;
use mlua::prelude::*;

const SHIM_PATH: &str = "examples/impactjs/ig_shim.lua";

fn shim_src() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/examples/impactjs/ig_shim.lua"
    ))
    .expect("ig_shim.lua is in the repo")
}

/// Loads the shim chunk and registers it on `package.preload`, so the sim
/// chunk's `require("ig_shim")` resolves the same way the engine's session
/// `require` resolves it in a real project.
fn preload_shim(lua: &Lua) {
    let src = shim_src();
    let ig: LuaTable = lua
        .load(src)
        .set_name(SHIM_PATH)
        .eval()
        .expect("the shim compiles and evaluates as one chunk");
    let package: LuaTable = lua.globals().get("package").unwrap();
    let preload: LuaTable = package.get("preload").unwrap();
    preload
        .set(
            "ig_shim",
            lua.create_function(move |_, ()| Ok(ig.clone())).unwrap(),
        )
        .unwrap();
}

#[test]
fn ig_shim_compiles_as_one_chunk_on_setup_api() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    preload_shim(&lua);
    let ig: LuaTable = lua
        .load(r#"return require("ig_shim")"#)
        .eval()
        .expect("require resolves the shim");
    let fragments: LuaTable = ig
        .get("fragments")
        .expect("the shim published its fragment registry");
    let pos_x: LuaValue = fragments.get("pos_x").expect("pos_x fragment id");
    assert!(!pos_x.is_nil(), "the registry carries real evolved ids");
}

#[test]
fn ig_font_metrics_scan_matches_the_impact_format() {
    // The pure metrics scan (docs/0106 P3): markers in row 0, glyph widths
    // from marker distances, height = image height - 1. The demo's
    // font_default.png bake feeds the same function in the windowed run.
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    preload_shim(&lua);
    lua.load(
        r##"
        local ig = require("ig_shim")
        -- 4 glyphs: marker at 0 (w 5), 6 (w 1), 8 (w 3), 12 (runs to edge w 3).
        local row0 = {}
        for x = 0, 14 do row0[x + 1] = 0 end
        row0[1] = 255   -- marker at x=0
        row0[7] = 255   -- marker at x=6
        row0[9] = 255   -- marker at x=8
        row0[13] = 255  -- marker at x=12
        local m = ig.font_metrics(15, 13, row0)
        assert(#m.widthMap == 4, "four markers -> four glyphs, got " .. #m.widthMap)
        assert(m.widthMap[1] == 5, "first glyph spans to the next marker")
        assert(m.widthMap[2] == 1, "single-column glyph")
        assert(m.widthMap[3] == 3, "third glyph width")
        assert(m.widthMap[4] == 2, "last glyph runs to the image edge (14 - 12)")
        assert(m.markerX[1] == 0 and m.markerX[2] == 6 and m.markerX[3] == 8
          and m.markerX[4] == 12, "marker x positions read back")
        assert(m.height == 12, "height excludes the marker row")
        -- No markers: empty metrics, no crash.
        local empty = ig.font_metrics(8, 9, { 0, 0, 0, 0, 0, 0, 0, 0 })
        assert(#empty.widthMap == 0 and #empty.markerX == 0, "no markers, no glyphs")
        "##,
    )
    .exec()
    .unwrap();
}

#[test]
fn ig_shim_sim_facade_fragments_and_game_round_trip() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    preload_shim(&lua);
    lua.load(
        r##"
        local ig = require("ig_shim")

        -- Fragment registry sanity: the shim published its ids.
        assert(ig.fragments and ig.fragments.pos_x, "fragment registry published")

        -- A walker on a floor: pure class surface, ECS underneath.
        Walker = ig.Entity.extend({
          size = { x = 12, y = 14 },
          maxVel = { x = 100, y = 200 },
          friction = { x = 400, y = 0 },
          type = ig.Entity.TYPE.A,
          checkAgainst = ig.Entity.TYPE.B,
          collides = ig.Entity.COLLIDES.LITE,
          update = function(self)
            if self.standing then
              self.vel.y = 0
            end
            self.parent()
          end,
        })

        Coin = ig.Entity.extend({
          size = { x = 8, y = 8 },
          type = ig.Entity.TYPE.B,
          gravityFactor = 0,
          init = function(self, x, y, settings)
            self.parent(x, y, settings)
            self.coin = true
          end,
        })

        Game = ig.Game.extend({
          init = function(self)
            self.gravity = 400
            self.score = 0
            self.spawn_queued = false
            -- One solid floor row at tile row 20 (tilesize 8 -> y 160),
            -- walls at the map edges (outside = solid).
            local w, h = 40, 24
            local floor = {}
            for i = 1, w do floor[i] = 1 end
            self:loadLevel({
              layers = {
                { name = "collision", tilesize = 8, width = w, height = h,
                  tiles = floor },
              },
              entities = {
                { type = "Walker", x = 40, y = 100, settings = {} },
                -- The editor inspector writes settings (0108 E2.5): a
                -- per-entity size override + a game-read value fragment.
                { type = "Coin", x = 90, y = 100,
                  settings = { w = 20, h = 20, value = 3 } },
              },
            })
          end,
          update = function(self)
            self.parent()
            -- Queue one mid-iteration spawn on the first step: the demo's
            -- reset flow (spawnEntity from inside update).
            if not self.spawn_queued then
              self.spawn_queued = true
              self:spawnEntity("Coin", 200, 100, {})
            end
          end,
        })

        ig.main("#canvas", Game, 60, 320, 180, 1)
        local game = ig.boot()
        local walker = game:getEntitiesByType("Walker")[1]
        local coin = game:getEntitiesByType("Coin")[1]
        assert(walker and coin, "level spawned both entities")

        local E = evolved
        local F = ig.fragments
        local ev = ig.entity_id(walker)
        assert(ev ~= nil and E.alive(ev), "the facade binds a living evolved entity")
        -- loadLevel treats level x/y as CENTER coords (the Weltmeister
        -- convention), so spawn x = 40 - size.x/2 = 34.
        assert(E.get(ev, F.pos_x) == 34, "pos_x fragment carries the centered spawn x")
        assert(E.get(ev, F.size_x) == 12, "size_x fragment carries the class default")
        assert(E.get(ev, F.health) == 10, "scalar default landed in a fragment")

        -- The inspector's settings fragments (0108 E2.5): the Coin's w/h
        -- override the class size at spawn (centered on 20 now), and the
        -- game-read value lands on the instance through the settings merge.
        local coin_ev = ig.entity_id(coin)
        assert(E.get(coin_ev, F.size_x) == 20, "settings.w overrides the class size")
        assert(E.get(coin_ev, F.size_y) == 20, "settings.h overrides the class size")
        assert(E.get(coin_ev, F.pos_x) == 80, "the bigger box re-centers: 90 - 20/2")
        assert(coin.value == 3, "the value fragment rides the settings merge")

        -- The facade proxy reads THROUGH the ECS: mutate the fragment, read
        -- the facade; mutate the facade, read the fragment.
        E.set(ev, F.pos_x, 55)
        assert(walker.pos.x == 55, "facade reads the fragment")
        walker.pos.x = 60
        assert(E.get(ev, F.pos_x) == 60, "facade writes the fragment")
        walker.vel.y = -150
        assert(E.get(ev, F.vel_y) == -150, "vel proxy writes the fragment")

        -- Step the sim: gravity pulls, the trace lands the walker on the
        -- floor (standing), velocity resolves to 0.
        for i = 1, 120 do
          ig.step(1 / 60)
        end
        assert(walker.standing == true, "the trace stood the walker on the floor")
        assert(math.abs(walker.vel.y) < 0.001, "standing resolves vel.y")
        assert(walker.pos.y > 100, "the walker fell to the floor row, at " .. walker.pos.y)
        assert(walker.pos.x == 60, "no input means no horizontal drift")

        -- check() contract: the walker's checkAgainst is TYPE.B; give it a
        -- check that kills the coin and scores.
        local check_ran = false
        walker.score = 0
        walker.check = function(self, other)
          check_ran = true
          if other.coin then
            self.score = self.score + 1
            other:kill()
          end
        end
        -- Move the coin onto the walker (fragment write, facade read).
        local coin_ev = ig.entity_id(coin)
        E.set(coin_ev, F.pos_x, walker.pos.x + 1)
        E.set(coin_ev, F.pos_y, walker.pos.y + 1)
        ig.step(1 / 60)
        assert(check_ran, "check() ran on the overlap")
        assert(walker.score == 1, "the check scored")
        assert(not E.alive(coin_ev), "the killed coin's evolved entity is destroyed")

        -- The game's first update queued a Coin from INSIDE the ECS
        -- iteration (the demo's reset flow); the step-end flush made it a
        -- real, queryable entity while the killed one dropped out.
        local remaining = game:getEntitiesByType("Coin")
        assert(#remaining == 1, "killed coin dropped; the mid-iteration spawn remains")
        assert(E.alive(ig.entity_id(remaining[1])), "the deferred coin has a living evolved entity")

        -- removeEntity destroys the world row too.
        local doomed = remaining[1]
        game:removeEntity(doomed)
        assert(not E.alive(ig.entity_id(doomed)), "removeEntity destroyed the row")
        assert(#game:getEntitiesByType("Coin") == 0, "the mirror list dropped the removed coin")
        "##,
    )
    .exec()
    .unwrap();
}

/// The completion shims (the 3.0.0 audit): ig.global, the ig.System class
/// ig.main constructs, the ig.Loader stub, and the pos.z draw-order hint
/// with ig.Game.sortEntities' flag contract - the last few pieces of
/// Impact's public surface the shim did not carry yet (docs/0106).
#[test]
fn ig_shim_completion_global_system_loader_and_z_sort() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    preload_shim(&lua);
    lua.load(
        r##"
        local ig = require("ig_shim")

        -- ig.global is the host global table (Impact's `window`).
        assert(ig.global == _G, "ig.global aliases the global table")

        -- ig.main constructs a real ig.System instance (class surface).
        assert(type(ig.System) == "table" and ig.System.prototype, "ig.System is a class")
        ig.main("#canvas", nil, 42, 320, 180, 2)
        assert(ig.system.width == 320 and ig.system.height == 180, "System carries the size")
        assert(ig.system.fps == 42 and math.abs(ig.system.tick - 1 / 42) < 1e-9, "System carries fps/tick")
        assert(ig.system.scale == 2, "System carries the scale")

        -- The Loader stub: records, load/end flip done, no second pipeline.
        local loader = ig.Loader(function() end)
        assert(loader.done == false, "the Loader starts unfinished")
        loader:load()
        assert(loader.done == true, "load completes immediately (the engine owns loading)")

        -- pos.z: the draw-order hint round trips without an ECS fragment.
        Zig = ig.Entity.extend({
          size = { x = 4, y = 4 },
          gravityFactor = 0,
          init = function(self, x, y, settings)
            self.parent(x, y, settings)
            if settings and settings.z then
              self.pos.z = settings.z
            end
          end,
        })
        local game = ig.Game()
        local high = game:spawnEntity("Zig", 8, 0, {})
        local again = game:spawnEntity("Zig", 16, 0, {})
        assert(high.pos.z == 0, "z defaults to 0")

        -- A post-spawn write round trips on the proxy (ports that reach in
        -- after spawnEntity get the real value back).
        high.pos.z = 5
        assert(high.pos.z == 5, "the z hint round trips")
        high.pos.z = 0

        -- The flag contract: a non-zero z AT SPAWN (the Impact flow - init
        -- reads settings) flips the sort; the next update reorders the
        -- roster; a zero-z spawn pays nothing.
        local low = game:spawnEntity("Zig", 0, 0, { z = 5 })
        assert(game._doSortEntities == true, "the non-zero z flipped the sort flag")
        game:update()
        assert(game.entities[1] == high and game.entities[2] == again
          and game.entities[3] == low,
          "the roster sorted by z (z=0 draws first, z=5 last)")
        assert(game._doSortEntities == false, "the sort cleared its flag")
        "##,
    )
    .exec()
    .unwrap();
}
