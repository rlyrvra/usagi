//! core/api/tests/util.rs (v2.0)
//!
//! The pure-Lua surfaces: every `util.*` function against expected values, the
//! shape-assertion messages, and `usagi.dump` rendering. 4 tests, moved verbatim
//! from core/api/tests.rs.

use crate::core::api::setup_api;
use mlua::prelude::*;

/// Exercises every `util.*` function with valid inputs and expected
/// outputs. Pure-Lua, so we run a single chunk that returns true on
/// success or raises an assertion failure with a message.
#[test]
fn util_functions_compute_expected_values() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua.load(
        r#"
        local eq = function(a, b, label)
          assert(a == b, label .. ": expected " .. tostring(b) .. ", got " .. tostring(a))
        end
        local feq = function(a, b, label)
          assert(math.abs(a - b) < 1e-9, label .. ": expected ~" .. b .. ", got " .. a)
        end
        eq(util.clamp(5, 0, 10), 5, "clamp mid")
        eq(util.clamp(-1, 0, 10), 0, "clamp low")
        eq(util.clamp(11, 0, 10), 10, "clamp high")
        feq(util.lerp(0, 10, 0), 0, "lerp 0")
        feq(util.lerp(0, 10, 1), 10, "lerp 1")
        feq(util.lerp(0, 10, 0.5), 5, "lerp half")
        feq(util.lerp(0, 10, 2), 20, "lerp extrapolate")
        feq(util.wrap(0, 0, 4), 0, "wrap zero")
        feq(util.wrap(4, 0, 4), 0, "wrap upper")
        feq(util.wrap(-1, 0, 4), 3, "wrap negative")
        feq(util.wrap(5, 0, 4), 1, "wrap above")
        feq(util.wrap(0, 1, 5), 4, "wrap into shifted span")
        local n = util.vec_normalize({ x = 10, y = 0 })
        feq(n.x, 1, "normalize x"); feq(n.y, 0, "normalize y")
        local z = util.vec_normalize({ x = 0, y = 0 })
        feq(z.x, 0, "zero vec x"); feq(z.y, 0, "zero vec y")
        local d = util.vec_normalize({ x = 3, y = 4 })
        feq(d.x, 0.6, "diag x"); feq(d.y, 0.8, "diag y")
        assert(util.rect_overlap({x=0,y=0,w=10,h=10}, {x=5,y=5,w=10,h=10}), "rect overlap")
        assert(not util.rect_overlap({x=0,y=0,w=10,h=10}, {x=10,y=0,w=10,h=10}), "edge-adjacent rects do not overlap")
        assert(not util.rect_overlap({x=0,y=0,w=10,h=10}, {x=20,y=20,w=10,h=10}), "far rects")
        assert(util.circ_overlap({x=0,y=0,r=5}, {x=3,y=0,r=5}), "circ overlap")
        assert(not util.circ_overlap({x=0,y=0,r=5}, {x=10,y=0,r=5}), "tangent circs do not overlap")
        assert(not util.circ_overlap({x=0,y=0,r=5}, {x=20,y=0,r=5}), "far circs")
        assert(util.circ_rect_overlap({x=5,y=5,r=3}, {x=0,y=0,w=10,h=10}), "circ inside rect")
        assert(util.circ_rect_overlap({x=12,y=5,r=3}, {x=0,y=0,w=10,h=10}), "circ overlapping rect edge")
        assert(not util.circ_rect_overlap({x=20,y=20,r=3}, {x=0,y=0,w=10,h=10}), "circ far from rect")
        -- point_in_rect: half-open [x, x+w) on each axis.
        assert(util.point_in_rect({x=5,y=5}, {x=0,y=0,w=10,h=10}), "point inside rect")
        assert(util.point_in_rect({x=0,y=0}, {x=0,y=0,w=10,h=10}), "point at top-left edge is inside")
        assert(not util.point_in_rect({x=10,y=5}, {x=0,y=0,w=10,h=10}), "point at right edge is outside")
        assert(not util.point_in_rect({x=5,y=10}, {x=0,y=0,w=10,h=10}), "point at bottom edge is outside")
        assert(not util.point_in_rect({x=-1,y=5}, {x=0,y=0,w=10,h=10}), "point left of rect")
        -- point_in_circ: strict (boundary outside, matching circ_overlap).
        assert(util.point_in_circ({x=0,y=0}, {x=0,y=0,r=5}), "point at center")
        assert(util.point_in_circ({x=3,y=0}, {x=0,y=0,r=5}), "point inside circle")
        assert(not util.point_in_circ({x=5,y=0}, {x=0,y=0,r=5}), "point on boundary is outside")
        assert(not util.point_in_circ({x=10,y=0}, {x=0,y=0,r=5}), "point far from circle")
        eq(util.sign(5), 1, "sign positive")
        eq(util.sign(-3), -1, "sign negative")
        eq(util.sign(0), 0, "sign zero")
        feq(util.round(0.4), 0, "round down")
        feq(util.round(0.5), 1, "round half up")
        feq(util.round(0.51), 1, "round up")
        feq(util.round(-0.6), -1, "round neg down")
        -- approach caps so it never overshoots its target
        feq(util.approach(0, 10, 5), 5, "approach mid")
        feq(util.approach(8, 10, 5), 10, "approach caps at target")
        feq(util.approach(10, 0, 3), 7, "approach down")
        feq(util.approach(5, 5, 100), 5, "approach already there")
        feq(util.vec_dist({x=0,y=0}, {x=3,y=4}), 5, "vec_dist 3-4-5")
        feq(util.vec_dist({x=10,y=10}, {x=10,y=10}), 0, "vec_dist same point")
        feq(util.vec_dist_sq({x=0,y=0}, {x=3,y=4}), 25, "vec_dist_sq 3-4-25")
        local v = util.vec_from_angle(0, 10)
        feq(v.x, 10, "vec_from_angle 0 x"); feq(v.y, 0, "vec_from_angle 0 y")
        local u = util.vec_from_angle(math.pi / 2, 4)
        feq(u.y, 4, "vec_from_angle pi/2 y")
        assert(math.abs(u.x) < 1e-9, "vec_from_angle pi/2 x near zero")
        local unit = util.vec_from_angle(0)
        feq(unit.x, 1, "vec_from_angle default len = 1")
        -- flash: at 4 hz the on/off interval is 0.25s
        assert(util.flash(0, 4) == true, "flash true at t=0")
        assert(util.flash(0.125, 4) == true, "flash still on within first interval")
        assert(util.flash(0.25, 4) == false, "flash off after first interval")
        assert(util.flash(0.5, 4) == true, "flash on again")
        "#,
    )
    .exec()
    .expect("util correctness");
}

/// Each shape-checked util raises a helpful error when given a
/// table missing a required field, so users see "missing field 'h'"
/// instead of "attempt to perform arithmetic on a nil value."
#[test]
fn util_shape_assertions_fire_with_helpful_messages() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let cases: &[(&str, &str, &str)] = &[
        (
            "util.rect_overlap({x=0,y=0,w=10,h=10}, {x=0,y=0,w=10})",
            "rect_overlap",
            "'h'",
        ),
        (
            "util.rect_overlap({x=0,y=0,w=10,h=10}, 'nope')",
            "rect_overlap",
            "must be a table",
        ),
        (
            "util.circ_overlap({x=0,y=0}, {x=0,y=0,r=5})",
            "circ_overlap",
            "'r'",
        ),
        (
            "util.circ_rect_overlap({x=0,y=0,r=5}, {x=0,y=0,w=10})",
            "circ_rect_overlap",
            "'h'",
        ),
        ("util.vec_normalize({x=0})", "vec_normalize", "'y'"),
        ("util.vec_dist({x=0,y=0}, {x=0})", "vec_dist", "'y'"),
        (
            "util.vec_dist_sq({x=0,y=0}, 'oops')",
            "vec_dist_sq",
            "must be a table",
        ),
        (
            "util.point_in_rect({x=0}, {x=0,y=0,w=10,h=10})",
            "point_in_rect",
            "'y'",
        ),
        (
            "util.point_in_circ({x=0,y=0}, {x=0,y=0})",
            "point_in_circ",
            "'r'",
        ),
    ];
    for (snippet, fn_name, expected) in cases {
        let err = lua
            .load(*snippet)
            .exec()
            .expect_err(&format!("expected {snippet} to error"));
        let msg = err.to_string();
        assert!(
            msg.contains(fn_name),
            "{snippet}: error should mention '{fn_name}', got: {msg}"
        );
        assert!(
            msg.contains(expected),
            "{snippet}: error should mention '{expected}', got: {msg}"
        );
    }
}

#[test]
fn usagi_dump_renders_nested_table_with_sorted_keys() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let usagi: LuaTable = lua.globals().get("usagi").unwrap();
    let dump: LuaFunction = usagi.get("dump").unwrap();
    let t: LuaTable = lua
        .load(
            r#"
            return {
                name = "snake",
                level = 3,
                tags = { "fast", "small" },
            }
            "#,
        )
        .eval()
        .unwrap();
    let s: String = dump.call(t).unwrap();
    assert!(s.contains("name = \"snake\""), "got: {s}");
    assert!(s.contains("level = 3"), "got: {s}");
    // Array entries render in order, no `[1] =` prefix.
    assert!(s.contains("\"fast\""), "got: {s}");
    assert!(s.contains("\"small\""), "got: {s}");
    // Keys are sorted: level comes before name comes before tags.
    let lvl = s.find("level").unwrap();
    let nm = s.find("name").unwrap();
    let tg = s.find("tags").unwrap();
    assert!(lvl < nm && nm < tg, "keys not sorted: {s}");
}

#[test]
fn usagi_dump_handles_primitives_and_cycles() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let usagi: LuaTable = lua.globals().get("usagi").unwrap();
    let dump: LuaFunction = usagi.get("dump").unwrap();
    assert_eq!(dump.call::<String>(42i32).unwrap(), "42");
    assert_eq!(dump.call::<String>(true).unwrap(), "true");
    assert_eq!(dump.call::<String>(LuaValue::Nil).unwrap(), "nil");
    // %q quotes the string.
    assert_eq!(dump.call::<String>("hi").unwrap(), "\"hi\"");
    // Empty table is the literal "{}".
    let empty: LuaTable = lua.create_table().unwrap();
    assert_eq!(dump.call::<String>(empty).unwrap(), "{}");
    // A self-referencing table renders <cycle> instead of recursing forever.
    let t: LuaTable = lua
        .load(
            r#"
            local a = {}
            a.self = a
            return a
            "#,
        )
        .eval()
        .unwrap();
    let s: String = dump.call(t).unwrap();
    assert!(s.contains("<cycle>"), "got: {s}");
}
