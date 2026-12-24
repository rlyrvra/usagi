//! core/api/tests/particles.rs (v1.0)
//!
//! Pure-parser coverage for the shader particle pool's spawn layer: the
//! kin-record field order, the defaults, the single-spec vs array-spec
//! discrimination, and every validator guard the pool errors on. No GL
//! context involved — the draw-side coverage lives in the example's
//! USAGI_GPUPART_SMOKE (DEVELOPING.md). 6 tests.

use crate::core::api::gfx::particles::{
    SHAPE_DISC, SHAPE_RING, SHAPE_SPARK, SHAPE_SQUARE, parse_spec, parse_specs,
};
use mlua::prelude::*;

/// A 1-based {min, max} array table (integer keys - create_table_from with
/// string keys would hash them and t.get(1) would miss).
fn range_tbl(lua: &Lua, lo: f64, hi: f64) -> LuaTable {
    let t = lua.create_table().unwrap();
    t.raw_set(1, lo).unwrap();
    t.raw_set(2, hi).unwrap();
    t
}

/// A spec with no fields still parses: every default lands where the shader
/// expects it (birth left 0 — the spawn path stamps the engine clock there).
#[test]
fn parse_spec_defaults() {
    let lua = Lua::new();
    let tbl = lua.create_table().unwrap();
    tbl.raw_set("x", 10.0).unwrap();
    tbl.raw_set("y", 20.0).unwrap();
    let kin = parse_spec("gfx.gpu_part_spawn", &tbl, 16).unwrap();
    assert_eq!(kin[0], 10.0);
    assert_eq!(kin[1], 20.0);
    assert_eq!(kin[2], 0.0); // birth
    assert_eq!(kin[3], 1.0); // life
    assert_eq!(kin[4..8], [0.0, 0.0, 0.0, 0.0]); // vx, vy, ax, ay
    assert_eq!(kin[8], 0.0); // drag
    assert_eq!(kin[9..11], [3.0, 3.0]); // size, size_end
    assert_eq!(kin[11..13], [0.0, 0.0]); // rot, rot_end
    assert_eq!(kin[13..15], [0.0, 0.0]); // color, color_end (true white)
    assert_eq!(kin[15], SHAPE_SQUARE);
    assert_eq!(kin[16..18], [1.0, 1.0]); // alpha, alpha_end
    assert_eq!(kin[18], 1.0); // ring_w
    assert_eq!(kin[19], 0.0); // flicker
}

/// Every field of the full surface, in the documented KIN_FLOATS order.
#[test]
fn parse_spec_full() {
    let lua = Lua::new();
    let tbl = lua.create_table().unwrap();
    for (k, v) in [
        ("x", 1.0),
        ("y", 2.0),
        ("vx", 3.0),
        ("vy", 4.0),
        ("ax", 5.0),
        ("ay", 6.0),
        ("drag", 0.5),
        ("life", 2.5),
        ("size", 8.0),
        ("size_end", 1.0),
        ("rot", 0.25),
        ("rot_end", 1.5),
        ("ring_w", 2.0),
        ("flicker", 0.3),
        ("color", 12.0),
        ("color_end", 4.0),
        ("alpha", 0.9),
        ("alpha_end", 0.1),
        ("shape", 0.0), // shape set below
    ] {
        tbl.raw_set(k, v).unwrap();
    }
    tbl.raw_set("shape", "ring").unwrap();
    let kin = parse_spec("gfx.gpu_part_spawn", &tbl, 16).unwrap();
    assert_eq!(kin[0..3], [1.0, 2.0, 0.0]);
    assert_eq!(kin[3], 2.5);
    assert_eq!(kin[4..9], [3.0, 4.0, 5.0, 6.0, 0.5]);
    assert_eq!(kin[9..13], [8.0, 1.0, 0.25, 1.5]);
    assert_eq!(kin[13..16], [12.0, 4.0, SHAPE_RING]);
    assert_eq!(kin[16..20], [0.9, 0.1, 2.0, 0.3]);
}

/// The four shape names map to the four shader ids.
#[test]
fn parse_spec_shapes() {
    let lua = Lua::new();
    for (name, want) in [
        ("square", SHAPE_SQUARE),
        ("disc", SHAPE_DISC),
        ("ring", SHAPE_RING),
        ("spark", SHAPE_SPARK),
    ] {
        let tbl = lua.create_table().unwrap();
        tbl.raw_set("shape", name).unwrap();
        let kin = parse_spec("gfx.gpu_part_spawn", &tbl, 16).unwrap();
        assert_eq!(kin[15], want, "shape '{name}'");
    }
    let tbl = lua.create_table().unwrap();
    tbl.raw_set("shape", "dandelion").unwrap();
    let err = parse_spec("gfx.gpu_part_spawn", &tbl, 16).unwrap_err();
    assert!(err.contains("must be \"square\", \"disc\", \"ring\" or \"spark\""));
}

/// The validator guards: life, drag, palette slots, alpha, non-finite input.
#[test]
fn parse_spec_guards() {
    let lua = Lua::new();
    let bad = |fields: &[(&str, f64)]| {
        let tbl = lua.create_table().unwrap();
        for (k, v) in fields {
            tbl.raw_set(*k, *v).unwrap();
        }
        parse_spec("gfx.gpu_part_spawn", &tbl, 16).err()
    };
    assert!(bad(&[("life", 0.0)]).unwrap().contains("'life'"));
    assert!(bad(&[("life", -1.0)]).unwrap().contains("'life'"));
    assert!(bad(&[("drag", -0.1)]).unwrap().contains("'drag'"));
    assert!(bad(&[("color", 17.0)]).unwrap().contains("palette slot"));
    assert!(bad(&[("color", 1.5)]).unwrap().contains("palette slot"));
    assert!(
        bad(&[("color_end", 99.0)])
            .unwrap()
            .contains("palette slot")
    );
    assert!(bad(&[("alpha", 1.2)]).unwrap().contains("alpha"));
    assert!(bad(&[("flicker", -0.1)]).unwrap().contains("flicker"));
    assert!(bad(&[("size", -1.0)]).unwrap().contains("size"));
    // a palette of 16 slots takes slot 16 exactly (the last real color)
    let tbl = lua.create_table().unwrap();
    tbl.raw_set("color", 16.0).unwrap();
    assert!(parse_spec("gfx.gpu_part_spawn", &tbl, 16).is_ok());
}

/// One table or an array of tables — both land, an empty table is rejected.
#[test]
fn parse_specs_single_and_array() {
    let lua = Lua::new();
    let single = lua.create_table().unwrap();
    single.raw_set("x", 1.0).unwrap();
    let one = parse_specs("gfx.gpu_part_spawn", LuaValue::Table(single), 16).unwrap();
    assert_eq!(one.len(), 1);

    let arr = lua.create_table().unwrap();
    let a = lua.create_table().unwrap();
    a.raw_set("x", 1.0).unwrap();
    let b = lua.create_table().unwrap();
    b.raw_set("x", 2.0).unwrap();
    arr.raw_set(1, a).unwrap();
    arr.raw_set(2, b).unwrap();
    let two = parse_specs("gfx.gpu_part_spawn", LuaValue::Table(arr), 16).unwrap();
    assert_eq!(two.len(), 2);
    assert_eq!(two[1][0], 2.0);

    let empty = lua.create_table().unwrap();
    assert!(parse_specs("gfx.gpu_part_spawn", LuaValue::Table(empty), 16).is_err());
    assert!(
        parse_specs("gfx.gpu_part_spawn", LuaValue::Number(3.0), 16).is_err(),
        "a bare number is not a spec"
    );
}

/// Wrong field types name the field (the batch-validator convention).
#[test]
fn parse_spec_field_named_errors() {
    let lua = Lua::new();
    let tbl = lua.create_table().unwrap();
    tbl.raw_set("x", "not a number").unwrap();
    let err = parse_spec("gfx.gpu_part_spawn", &tbl, 16).unwrap_err();
    assert!(err.contains("field 'x' must be a number"));
    let tbl = lua.create_table().unwrap();
    tbl.raw_set("shape", true).unwrap();
    let err = parse_spec("gfx.gpu_part_spawn", &tbl, 16).unwrap_err();
    assert!(err.contains("field 'shape' must be a string"));
}

// ---------------------------------------------------------------------------
// v2 expansion: the spawn helpers, the init opts, the kin tail
// ---------------------------------------------------------------------------

use crate::core::api::gfx::particles::{expand_spec, parse_pool_opts, parse_range};

/// The v2 kin tail lands in the documented slots: turb, turb_freq, seed
/// (0 until the expansion randomizes it), ease, delay, pads.
#[test]
fn parse_spec_v2_tail() {
    let lua = Lua::new();
    let tbl = lua.create_table().unwrap();
    tbl.raw_set("turb", 6.0).unwrap();
    tbl.raw_set("turb_freq", 3.5).unwrap();
    tbl.raw_set("ease", 2.0).unwrap();
    tbl.raw_set("delay", 0.5).unwrap();
    let kin = parse_spec("gfx.gpu_part_spawn", &tbl, 16).unwrap();
    assert_eq!(kin[20], 6.0); // turb
    assert_eq!(kin[21], 3.5); // turb_freq
    assert_eq!(kin[22], 0.0); // seed placeholder
    assert_eq!(kin[23], 2.0); // ease (ease-out quad)
    assert_eq!(kin[24], 0.5); // delay
    assert_eq!(kin[25..], [0.0, 0.0, 0.0]); // pads
    let bad = lua.create_table().unwrap();
    bad.raw_set("ease", 7.0).unwrap();
    let err = parse_spec("gfx.gpu_part_spawn", &bad, 16).unwrap_err();
    assert!(err.contains("'ease'"), "got: {err}");
}

/// The spawn helpers: count clones, the spread cone sweeps evenly, speed
/// derives velocity along the angle, life ranges jitter, delay rides slot 24.
#[test]
fn expand_spec_burst() {
    let lua = Lua::new();
    let tbl = lua.create_table().unwrap();
    tbl.raw_set("x", 100.0).unwrap();
    tbl.raw_set("y", 50.0).unwrap();
    tbl.raw_set("count", 5.0).unwrap();
    tbl.raw_set("angle", 0.0).unwrap();
    tbl.raw_set("spread", std::f64::consts::PI).unwrap();
    tbl.raw_set("speed", range_tbl(&lua, 20.0, 90.0)).unwrap();
    let mut out = Vec::new();
    expand_spec("gfx.gpu_part_spawn", &tbl, 16, &mut out).unwrap();
    assert_eq!(out.len(), 5);
    // The cone sweeps -PI/2 .. +PI/2 (5 even slices across a full PI).
    let mut angles: Vec<f64> = out
        .iter()
        .map(|r| (r[5] as f64).atan2(r[4] as f64))
        .collect();
    angles.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert!((angles[0] - -std::f64::consts::FRAC_PI_2).abs() < 0.01, "angles {angles:?}");
    assert!((angles[4] - std::f64::consts::FRAC_PI_2).abs() < 0.01);
    // Speeds land in the requested range.
    for r in &out {
        let spd = (r[4] * r[4] + r[5] * r[5]).sqrt();
        assert!((20.0..=90.0).contains(&spd), "speed {spd}");
    }
    // No life field: the base life passes through untouched.
    assert_eq!(out[0][3], 1.0);
}

/// Life ranges jitter per clone inside [min, max]; delay rides slot 24.
#[test]
fn expand_spec_life_range_and_delay() {
    let lua = Lua::new();
    let tbl = lua.create_table().unwrap();
    tbl.raw_set("count", 20.0).unwrap();
    tbl.raw_set("life", range_tbl(&lua, 0.3, 0.8)).unwrap();
    tbl.raw_set("delay", 0.25).unwrap();
    let mut out = Vec::new();
    expand_spec("gfx.gpu_part_spawn", &tbl, 16, &mut out).unwrap();
    assert_eq!(out.len(), 20);
    for r in &out {
        assert!((0.3..=0.8).contains(&(r[3] as f64)), "life {}", r[3]);
        assert_eq!(r[24], 0.25, "delay slot");
        assert_eq!(r[2], 0.0, "birth stays 0 until spawn stamps it");
    }
}

/// count guards, range guards, and the empty-table rejection still fire.
#[test]
fn expand_spec_guards() {
    let lua = Lua::new();
    let bad_count = lua.create_table().unwrap();
    bad_count.raw_set("count", 0.0).unwrap();
    let mut out = Vec::new();
    let err = expand_spec("gfx.gpu_part_spawn", &bad_count, 16, &mut out).unwrap_err();
    assert!(err.contains("'count'"), "got: {err}");

    let bad_life = lua.create_table().unwrap();
    bad_life.raw_set("life", range_tbl(&lua, 0.9, 0.1)).unwrap();
    let err = expand_spec("gfx.gpu_part_spawn", &bad_life, 16, &mut out).unwrap_err();
    assert!(err.contains("'life'") && err.contains("min <= max"), "got: {err}");

    let bad_speed = lua.create_table().unwrap();
    bad_speed.raw_set("speed", "fast").unwrap();
    let err = expand_spec("gfx.gpu_part_spawn", &bad_speed, 16, &mut out).unwrap_err();
    assert!(err.contains("'speed'"), "got: {err}");
}

/// Init opts: blend + time_scale parse, unknown keys error, negatives error.
#[test]
fn pool_opts_parse() {
    let lua = Lua::new();
    let tbl = lua.create_table().unwrap();
    tbl.raw_set("blend", "add").unwrap();
    tbl.raw_set("time_scale", 0.5).unwrap();
    let opts = parse_pool_opts("gfx.gpu_part_init", &tbl).unwrap();
    assert!(opts.blend_add);
    assert_eq!(opts.time_scale, 0.5);

    let plain = lua.create_table().unwrap();
    let opts = parse_pool_opts("gfx.gpu_part_init", &plain).unwrap();
    assert!(!opts.blend_add);
    assert_eq!(opts.time_scale, 1.0);

    let unknown = lua.create_table().unwrap();
    unknown.raw_set("gravity", 9.8).unwrap();
    let err = parse_pool_opts("gfx.gpu_part_init", &unknown).unwrap_err();
    assert!(err.contains("gravity"), "got: {err}");

    let neg = lua.create_table().unwrap();
    neg.raw_set("time_scale", -1.0).unwrap();
    let err = parse_pool_opts("gfx.gpu_part_init", &neg).unwrap_err();
    assert!(err.contains("time_scale"), "got: {err}");
}

/// The range parser: numbers collapse to lo == hi, tables open up.
#[test]
fn parse_range_shapes() {
    let lua = Lua::new();
    let scalar = parse_range("t", "speed", LuaValue::Number(30.0)).unwrap();
    assert_eq!(scalar, (30.0, 30.0));
    let ranged = parse_range(
        "t",
        "speed",
        LuaValue::Table(range_tbl(&lua, 10.0, 40.0)),
    )
    .unwrap();
    assert_eq!(ranged, (10.0, 40.0));
    let err = parse_range(
        "t",
        "speed",
        LuaValue::Table(range_tbl(&lua, 40.0, 10.0)),
    )
    .unwrap_err();
    assert!(err.contains("min <= max"), "got: {err}");
}
