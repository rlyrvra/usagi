//! core/api/tests/audio.rs (v1.0)
//!
//! Headless coverage for the `audio` bus surface (P2.2): the Lua closures
//! driving the shared Buses cell, the immediate apply into both libraries
//! (empty libraries - no audio device needed), mute/unmute persistence
//! through the Lua surface, the duck ramp reaching its target through the
//! frame-loop tick entry, and validation errors naming the rule. The buses'
//! pure ramp math has its own unit tests (`assets/audio/buses/tests.rs`).

use crate::core::api::{audio, setup_api};
use crate::core::assets::audio::buses::Bus;
use crate::core::assets::{Buses, MusicLibrary, SfxLibrary};
use mlua::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

struct Rig {
    lua: Lua,
    buses: Rc<RefCell<Buses>>,
    sfx: Rc<RefCell<SfxLibrary<'static>>>,
    music: Rc<RefCell<MusicLibrary<'static>>>,
}

fn boot() -> Rig {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let buses = Rc::new(RefCell::new(Buses::new()));
    let sfx = Rc::new(RefCell::new(SfxLibrary::empty()));
    let music = Rc::new(RefCell::new(MusicLibrary::empty()));
    audio::register_audio_api(&lua, buses.clone(), sfx.clone(), music.clone()).unwrap();
    Rig {
        lua,
        buses,
        sfx,
        music,
    }
}

#[test]
fn bus_volume_set_and_read_back() {
    let r = boot();
    r.lua.load("audio.bus_volume('sfx', 0.5)").exec().unwrap();
    let v: f64 = r.lua.load("return audio.bus('sfx')").eval().unwrap();
    assert_eq!(v, 0.5);
    // The library received the applied value too.
    assert_eq!(r.sfx.borrow().bus(), 0.5);
    assert_eq!(r.music.borrow().bus(), 1.0, "the other bus is untouched");
}

#[test]
fn bus_volume_clamps_out_of_range_values() {
    let r = boot();
    r.lua.load("audio.bus_volume('music', 9)").exec().unwrap();
    let v: f64 = r.lua.load("return audio.bus('music')").eval().unwrap();
    assert_eq!(v, 1.0);
    r.lua.load("audio.bus_volume('music', -3)").exec().unwrap();
    let v: f64 = r.lua.load("return audio.bus('music')").eval().unwrap();
    assert_eq!(v, 0.0);
}

#[test]
fn unknown_bus_names_the_valid_set() {
    let r = boot();
    let err = r
        .lua
        .load("audio.bus_volume('voice', 0.5)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("sfx") && err.contains("music"), "{err}");
}

#[test]
fn buses_snapshot_has_both_levels() {
    let r = boot();
    r.lua
        .load("audio.bus_volume('sfx', 0.25); audio.bus_volume('music', 0.75)")
        .exec()
        .unwrap();
    let (s, m): (f64, f64) = r
        .lua
        .load("local b = audio.buses() return b.sfx, b.music")
        .eval()
        .unwrap();
    assert_eq!((s, m), (0.25, 0.75));
}

#[test]
fn mute_persists_until_unmute_through_the_lua_surface() {
    let r = boot();
    r.lua
        .load("audio.bus_volume('sfx', 0.6); audio.mute('sfx')")
        .exec()
        .unwrap();
    let v: f64 = r.lua.load("return audio.bus('sfx')").eval().unwrap();
    assert_eq!(v, 0.0);
    assert_eq!(r.sfx.borrow().bus(), 0.0, "the mute is audible immediately");
    r.lua.load("audio.unmute('sfx')").exec().unwrap();
    let v: f64 = r.lua.load("return audio.bus('sfx')").eval().unwrap();
    assert!(
        (v - 0.6).abs() < 1e-5,
        "unmute restores the pre-mute level: {v}"
    );
    assert!((r.sfx.borrow().bus() - 0.6).abs() < 1e-5);
}

#[test]
fn duck_ramp_runs_through_the_tick_entry() {
    let r = boot();
    r.lua.load("audio.duck('music', 0.2, 1.0)").exec().unwrap();
    // The ramp starts from the current level; first apply landed 1.0.
    assert_eq!(r.music.borrow().bus(), 1.0);
    // Drive the session-side tick (what frame() calls per frame).
    r.buses.borrow_mut().tick(0.5);
    // Re-apply like the frame loop does on change.
    let level = r.buses.borrow().level(Bus::Music);
    r.music.borrow_mut().apply_bus(level);
    assert!(
        (r.music.borrow().bus() - 0.6).abs() < 1e-5,
        "halfway: {}",
        r.music.borrow().bus()
    );
    r.buses.borrow_mut().tick(0.6);
    let level = r.buses.borrow().level(Bus::Music);
    r.music.borrow_mut().apply_bus(level);
    assert!(
        (r.music.borrow().bus() - 0.2).abs() < 1e-5,
        "landed exactly"
    );
    let v: f64 = r.lua.load("return audio.bus('music')").eval().unwrap();
    assert!((v - 0.2).abs() < 1e-5, "{v}");
}

#[test]
fn duck_validates_its_arguments() {
    let r = boot();
    let err = r
        .lua
        .load("audio.duck('music', 0.2, -1)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("seconds"), "{err}");
    let err = r
        .lua
        .load("audio.duck('music', 0/0, 1)")
        .exec()
        .unwrap_err()
        .to_string();
    assert!(err.contains("finite"), "{err}");
}

#[test]
fn hand_set_cancels_a_duck() {
    let r = boot();
    r.lua.load("audio.duck('sfx', 0.0, 2.0)").exec().unwrap();
    r.lua.load("audio.bus_volume('sfx', 0.8)").exec().unwrap();
    assert!(
        !r.buses.borrow().ducking(Bus::Sfx),
        "the hand set cancelled it"
    );
    let v: f64 = r.lua.load("return audio.bus('sfx')").eval().unwrap();
    assert!((v - 0.8).abs() < 1e-5, "{v}");
}

#[test]
fn bus_read_reflects_the_ramp_mid_flight() {
    let r = boot();
    r.lua.load("audio.duck('music', 0.0, 1.0)").exec().unwrap();
    r.buses.borrow_mut().tick(0.5);
    let v: f64 = r.lua.load("return audio.bus('music')").eval().unwrap();
    assert!((v - 0.5).abs() < 1e-5, "read-back is the ramped value: {v}");
}
