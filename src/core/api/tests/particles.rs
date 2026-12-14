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
