//! core/api/tests/camera.rs (v1.0)
//!
//! Headless coverage for the camera pair (P2.1): the engine state machine in
//! draw_context (set/push/pop/reset, integer floor) and the Lua surface in
//! runtime/camera.lua (mirrors, follow snap + deadzone + lerp, bounds clamp,
//! world/screen transforms, table-form set). The on-GPU modelview behavior is
//! probed by the example's USAGI_CAMERA_SMOKE self-run; headless asserts the
//! state both halves agree on.

use crate::core::api::setup_api;
use crate::core::draw_context::{
    cam_offset, cam_pop, cam_push, cam_set, camera_reset, matrix_translation,
};
use mlua::prelude::*;

fn boot() -> Lua {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    lua
}

/// Ticks the subsystem seam once with the given dt.
fn tick(lua: &Lua, dt: f64) {
    lua.load(format!("__usagi_tick.run({dt})")).exec().unwrap();
}

// --- engine state machine -------------------------------------------------

#[test]
fn default_offset_is_identity() {
    camera_reset();
    assert_eq!(
        cam_offset(),
        crate::core::draw_context::Camera {
            x: 0,
            y: 0,
            zoom: 1.0
        }
    );
}

#[test]
fn set_floors_to_integers() {
    camera_reset();
    cam_set(10.7, -3.2);
    assert_eq!(
        cam_offset(),
        crate::core::draw_context::Camera {
            x: 10,
            y: -4,
            zoom: 1.0
        }
    );
    // Integer input is bit-exact.
    cam_set(160.0, 90.0);
    assert_eq!(
        cam_offset(),
        crate::core::draw_context::Camera {
            x: 160,
            y: 90,
            zoom: 1.0
        }
    );
    camera_reset();
}

#[test]
fn push_set_pop_roundtrip() {
    camera_reset();
    cam_set(50.0, 20.0);
    cam_push();
    cam_set(-30.0, 5.0);
    assert_eq!(
        cam_offset(),
        crate::core::draw_context::Camera {
            x: -30,
            y: 5,
            zoom: 1.0
        }
    );
    cam_pop().unwrap();
    assert_eq!(
        cam_offset(),
        crate::core::draw_context::Camera {
            x: 50,
            y: 20,
            zoom: 1.0
        }
    );
    camera_reset();
}

#[test]
fn nested_pushes_restore_in_order() {
    camera_reset();
    cam_set(1.0, 1.0);
    cam_push();
    cam_set(2.0, 2.0);
    cam_push();
    cam_set(3.0, 3.0);
    cam_pop().unwrap();
    assert_eq!(
        cam_offset(),
        crate::core::draw_context::Camera {
            x: 2,
            y: 2,
            zoom: 1.0
        }
    );
    cam_pop().unwrap();
    assert_eq!(
        cam_offset(),
        crate::core::draw_context::Camera {
            x: 1,
            y: 1,
            zoom: 1.0
        }
    );
    camera_reset();
}

#[test]
fn pop_underflow_is_a_catchable_error() {
    camera_reset();
    assert!(cam_pop().is_err());
    // One push, two pops: the second fails, the first restored cleanly.
    cam_push();
    cam_pop().unwrap();
    assert!(cam_pop().is_err());
    camera_reset();
}

#[test]
fn reset_clears_stack_and_offset() {
    camera_reset();
    cam_set(9.0, 9.0);
    cam_push();
    cam_set(11.0, 11.0);
    camera_reset();
    assert_eq!(
        cam_offset(),
        crate::core::draw_context::Camera {
            x: 0,
            y: 0,
            zoom: 1.0
        }
    );
    assert!(cam_pop().is_err(), "reset cleared the stack");
}

#[test]
fn translation_matrix_layout_matches_rlgl_column_major() {
    let m = matrix_translation(40.0, -7.0);
    // rlgl matrices are column-major with translation in m12/m13 (the same
    // convention MatrixTranslate uses; the vb fast path multiplies the same
    // layout).
    assert_eq!(m.m0, 1.0);
    assert_eq!(m.m5, 1.0);
    assert_eq!(m.m10, 1.0);
    assert_eq!(m.m15, 1.0);
    assert_eq!(m.m12, 40.0);
    assert_eq!(m.m13, -7.0);
    assert_eq!(m.m3, 0.0);
    assert_eq!(m.m7, 0.0);
    assert_eq!(m.m14, 0.0);
}

// --- Lua surface ------------------------------------------------------------

#[test]
fn lua_set_syncs_mirrors_and_engine() {
    let lua = boot();
    lua.load("camera.set(42, -8)").exec().unwrap();
    assert_eq!(
        cam_offset(),
        crate::core::draw_context::Camera {
            x: 42,
            y: -8,
            zoom: 1.0
        }
    );
    let (x, y): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert_eq!((x, y), (42, -8));
    lua.load("camera.set{ x = 7, y = 9 }").exec().unwrap();
    assert_eq!(
        cam_offset(),
        crate::core::draw_context::Camera {
            x: 7,
            y: 9,
            zoom: 1.0
        }
    );
    camera_reset();
}

#[test]
fn lua_set_rejects_non_numbers() {
    let lua = boot();
    let err = lua
        .load("camera.set('a', 1)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("must be numbers"), "got: {err}");
    let err = lua
        .load("camera.set{ x = 1 }")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("must be numbers"), "got: {err}");
}

#[test]
fn lua_push_pop_keeps_mirrors_honest() {
    let lua = boot();
    lua.load("camera.set(5, 6); camera.push(); camera.set(1, 1)")
        .exec()
        .unwrap();
    let (x, y): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert_eq!((x, y), (1, 1));
    lua.load("camera.pop()").exec().unwrap();
    let (x, y): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert_eq!((x, y), (5, 6));
    camera_reset();
}

#[test]
fn follow_snaps_then_deadzone_holds() {
    let lua = boot();
    lua.load(
        "
        target = { x = 200, y = 120 }
        camera.follow(target)
        ",
    )
    .exec()
    .unwrap();
    // First tick: the view snaps so its center sits on the target
    // (320x180 default view: top-left = target - center).
    tick(&lua, 1.0 / 60.0);
    let (x, y): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert_eq!((x, y), (200 - 160, 120 - 90), "snap: {x},{y}");
    // Restart follow with a real deadzone; the snap centers the new target.
    lua.load("target.x, target.y = 300, 150; camera.follow(target, { deadzone = { w = 16, h = 16 }, lerp = 0.2 })")
        .exec()
        .unwrap();
    tick(&lua, 1.0 / 60.0);
    let (x0, y0): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert_eq!((x0, y0), (300 - 160, 150 - 90), "re-snap on follow restart");
    // Target jiggles inside the deadzone box: the view must not move.
    lua.load("target.x, target.y = target.x + 2, target.y - 3")
        .exec()
        .unwrap();
    tick(&lua, 1.0 / 60.0);
    let (x2, y2): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert_eq!(
        (x2, y2),
        (x0, y0),
        "overshoot inside the deadzone holds the view"
    );
    camera_reset();
}

#[test]
fn follow_lerps_toward_overshoot() {
    let lua = boot();
    lua.load(
        "
        target = { x = 160, y = 90 }
        camera.follow(target, { lerp = 0.5 })
        __usagi_tick.run(1/60)
        target.x = 360 -- 200px overshoot to the right
        ",
    )
    .exec()
    .unwrap();
    // Camera snapped to (0, 0); overshoot dx = 360 - (0 + 160) = 200.
    // lerp 0.5 at dt=1/60: k = 1 - 0.5^1 = 0.5 -> view moves 100.
    tick(&lua, 1.0 / 60.0);
    let (x, y): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert_eq!(
        (x, y),
        (100, 0),
        "half the overshoot in one 1/60 tick: {x},{y}"
    );
    tick(&lua, 1.0 / 60.0);
    let (x2, _): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert_eq!(x2, 150, "and half of the remaining 100");
    camera_reset();
}

#[test]
fn follow_lerp_is_frame_rate_independent_per_fixed_step() {
    // 6 ticks at 1/360 must equal 1 tick at 1/60 for the same target move.
    let run = |script: &str, pattern: &str| -> (i32, i32) {
        let lua = boot();
        lua.load(script).exec().unwrap();
        lua.load(pattern).exec().unwrap();
        let r: (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
        camera_reset();
        r
    };
    let base = "target = { x = 160, y = 90 }
        camera.follow(target, { lerp = 0.3 })
        __usagi_tick.run(1/60)
        target.x = 260";
    let one = run(base, "__usagi_tick.run(1/60)");
    let six = run(base, "for i = 1, 6 do __usagi_tick.run(1/360) end");
    // The exponentiation makes them exactly equal for a single movement
    // (0.7^1 either way); integer flooring keeps both on the grid.
    assert_eq!(one.0, six.0, "1/60 {one:?} vs 6x1/360 {six:?}");
    assert!(one.0 > 0, "the view actually moved");
}

#[test]
fn follow_nil_stops_and_view_stays() {
    let lua = boot();
    lua.load("camera.set(33, 44); camera.follow(nil)")
        .exec()
        .unwrap();
    tick(&lua, 1.0 / 60.0);
    let (x, y): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert_eq!((x, y), (33, 44), "no follow: no movement");
    camera_reset();
}

#[test]
fn follow_validates_its_arguments() {
    let lua = boot();
    let err = lua
        .load("camera.follow('nope')")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("table with x/y"), "got: {err}");
    let err = lua
        .load("camera.follow({ x = 1, y = 1 }, { lerp = 5 })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("0..1"), "got: {err}");
    let err = lua
        .load("camera.follow({ x = 1, y = 1 }, { deadzone = { w = 'x' } })")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("deadzone"), "got: {err}");
}

#[test]
fn follow_target_without_x_errors_on_tick() {
    let lua = boot();
    lua.load("camera.follow({})").exec().unwrap();
    let err = lua
        .load("__usagi_tick.run(1/60)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("numeric x and y"), "got: {err}");
    camera_reset();
}

#[test]
fn bounds_clamp_keeps_view_inside_world() {
    let lua = boot();
    // World 400x300; view 320x180. Max offset x = 400-320 = 80. Direct set
    // alone is unclamped (bounds constrain the FOLLOW, not hand placement).
    lua.load("camera.bounds(0, 0, 400, 300); camera.set(200, 0)")
        .exec()
        .unwrap();
    let (x, _): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert_eq!(x, 200, "bounds do not clamp camera.set: {x}");
    // Through follow: the instant snap centers the target at (0, 0), then a
    // target past the right edge pushes the view against the bound at 80.
    lua.load("target = { x = 160, y = 90 }; camera.follow(target, { instant = true })")
        .exec()
        .unwrap();
    tick(&lua, 1.0 / 60.0);
    let (x, y): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert_eq!((x, y), (0, 0), "instant snap centers the target: {x},{y}");
    lua.load("target.x = 300").exec().unwrap();
    // The lerp converges over ticks; the bound caps it at 80 and no tick
    // ever exceeds it.
    for _ in 0..120 {
        tick(&lua, 1.0 / 60.0);
    }
    let (x, y): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert_eq!((x, y), (80, 0), "converged at the world bound: {x},{y}");
    // Clear bounds and move the target right: unclamped again.
    lua.load("camera.bounds(nil); target.x = 360")
        .exec()
        .unwrap();
    tick(&lua, 1.0 / 60.0);
    let (x2, _): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert!(x2 > 80, "bounds cleared: {x2}");
    camera_reset();
}

#[test]
fn bounds_smaller_than_view_centers() {
    let lua = boot();
    lua.load("camera.bounds(10, 20, 100, 60); target = { x = 50, y = 30 }; camera.follow(target, { instant = true })")
        .exec()
        .unwrap();
    tick(&lua, 1.0 / 60.0);
    let (x, y): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    // World (100-320)/2 + 10 = -100; (60-180)/2 + 20 = -40.
    assert_eq!((x, y), (-100, -40), "centered: {x},{y}");
    camera_reset();
}

#[test]
fn world_screen_round_trip() {
    let lua = boot();
    lua.load("camera.set(17, 23)").exec().unwrap();
    let (wx, wy): (f64, f64) = lua
        .load("return camera.screen_to_world(5, 6)")
        .eval()
        .unwrap();
    assert_eq!((wx, wy), (22.0, 29.0));
    let (sx, sy): (f64, f64) = lua
        .load("return camera.world_to_screen(22, 29)")
        .eval()
        .unwrap();
    assert_eq!((sx, sy), (5.0, 6.0));
    camera_reset();
}

#[test]
fn seam_carries_the_camera_entry_once() {
    let lua = boot();
    let names: Vec<String> = lua
        .load("local out = {} for _, e in ipairs(__usagi_tick.order) do out[#out+1] = e.name end return out")
        .eval()
        .unwrap();
    let count = names.iter().filter(|n| n.as_str() == "camera").count();
    assert_eq!(count, 1, "exactly one camera registration: {names:?}");
    // And it sits after anim (wiring order = tick order).
    let cam_pos = names.iter().position(|n| n.as_str() == "camera").unwrap();
    if let Some(anim_pos) = names.iter().position(|n| n.as_str() == "anim") {
        assert!(cam_pos > anim_pos, "camera ticks after anim: {names:?}");
    }
}

#[test]
fn engine_reset_is_invisible_to_the_mirrors_contract() {
    // reset_game (F5) rebuilds the VM, so the stale-mirror case only exists
    // for an engine-side reset with a live VM. The contract: the ENGINE is
    // the truth; the mirrors describe what the Lua side last set. After an
    // engine reset, `camera.pop()` after a `push` still reads engine truth.
    let lua = boot();
    lua.load("camera.set(100, 100)").exec().unwrap();
    camera_reset();
    lua.load("camera.push()").exec().unwrap();
    lua.load("camera.pop()").exec().unwrap();
    let (x, y): (i32, i32) = lua.load("return camera.x, camera.y").eval().unwrap();
    assert_eq!(
        (x, y),
        (0, 0),
        "pop after engine reset reads engine truth: {x},{y}"
    );
}

// --- the zoom composition (3.0) --------------------------------------------
//
// The modelview the engine installs is S(zoom) * T(-offset): content moves
// OPPOSITE the camera (the device report called the +offset build "controls
// are reversed") and the zoom pivots at the camera position. zoom=1 must
// stay the historical pure-translation path bit-for-bit. The matrix here is
// assertable headless; the on-GPU end is the example's USAGI_CAMERA_SMOKE.

fn compose(cam: crate::core::draw_context::Camera) -> sola_raylib::ffi::Matrix {
    use crate::core::draw_context::{matrix_multiply, matrix_scale};
    let t = matrix_translation(-(cam.x as f32), -(cam.y as f32));
    if cam.zoom == 1.0 {
        t
    } else {
        matrix_multiply(&t, &matrix_scale(cam.zoom))
    }
}

/// The screen point a world pixel lands on under the composed modelview:
/// x' = m0*x + m4*y + m12 (column vectors, affine 2D).
fn to_screen(m: &sola_raylib::ffi::Matrix, x: f32, y: f32) -> (f32, f32) {
    (m.m0 * x + m.m4 * y + m.m12, m.m1 * x + m.m5 * y + m.m13)
}

#[test]
fn translation_moves_content_opposite_the_camera() {
    let m = compose(crate::core::draw_context::Camera {
        x: 40,
        y: 0,
        zoom: 1.0,
    });
    // World (60,60) under camera (40,0) renders at screen (20,60).
    assert_eq!(to_screen(&m, 60.0, 60.0), (20.0, 60.0));
    // The historical path: zoom 1 composes NO scale (m0 stays 1).
    assert_eq!(m.m0, 1.0);
    assert_eq!(m.m12, -40.0);
}

#[test]
fn zoom_pivots_at_the_camera_position() {
    let m = compose(crate::core::draw_context::Camera {
        x: 40,
        y: 0,
        zoom: 2.0,
    });
    // screen = (world - offset) * zoom: world (60,60) lands at (40,120).
    assert_eq!(to_screen(&m, 60.0, 60.0), (40.0, 120.0));
    // The camera position itself stays pinned at the view origin.
    assert_eq!(to_screen(&m, 40.0, 0.0), (0.0, 0.0));
    // The composition wrote the scale into the translation slot: m12 = s*tx.
    assert_eq!((m.m0, m.m12), (2.0, -80.0));
}

#[test]
fn lua_set_zoom_clamps_and_syncs_the_mirror() {
    let lua = boot();
    lua.load("camera.set_zoom(2.5)").exec().unwrap();
    let z: f64 = lua.load("return camera.zoom").eval().unwrap();
    assert_eq!(z, 2.5);
    assert_eq!(crate::core::draw_context::cam_zoom(), 2.5);
    // The engine-side belt clamps the degenerate values.
    lua.load("camera.set_zoom(0.001)").exec().unwrap();
    assert_eq!(crate::core::draw_context::cam_zoom(), 0.05);
    lua.load("camera.set_zoom(999)").exec().unwrap();
    assert_eq!(crate::core::draw_context::cam_zoom(), 20.0);
    // And rejects the junk with the runtime's message.
    let err = lua.load("camera.set_zoom(0)").exec();
    assert!(err.is_err(), "zoom 0 must error");
    camera_reset();
}
