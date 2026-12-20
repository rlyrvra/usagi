//! core/api/audio.rs (v1.0)
//!
//! The `audio` global (P2.2): bus levels between the game's call volume and
//! the raylib voices. Formula: `final = call x master(user level) x bus`.
//! The closures share the session's `Rc<RefCell<Buses>>` and push applied
//! values into both libraries immediately; a duck ramp re-applies per frame
//! from the frame loop (`buses.tick` reports whether anything moved).
//!
//! v1 has two buses, `sfx` and `music` (parse errors name the set).
//! `music.mutate` semantics are unchanged (per-track game modulator); the
//! bus composes on top and survives a plain `music.play` (it is not a game
//! modulator).

use crate::core::assets::audio::buses::Bus;
use crate::core::assets::audio::buses::Buses;
use crate::core::assets::{MusicLibrary, SfxLibrary};
use mlua::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

type SharedBuses = Rc<RefCell<Buses>>;

/// Applies both bus levels into the libraries. The frame loop calls this on
/// ramp ticks; the API calls it on every direct set so the effect is audible
/// this frame, not next tick.
fn apply_all(
    buses: &SharedBuses,
    sfx: &Rc<RefCell<SfxLibrary<'_>>>,
    music: &Rc<RefCell<MusicLibrary<'_>>>,
) {
    let b = buses.borrow();
    sfx.borrow_mut().apply_bus(b.level(Bus::Sfx));
    music.borrow_mut().apply_bus(b.level(Bus::Music));
}

/// Registers the `audio` table. Registered from `install_game_apis` (it
/// needs the shared library handles) and from headless tests with empty
/// libraries.
pub(crate) fn register_audio_api(
    lua: &Lua,
    buses: SharedBuses,
    sfx: Rc<RefCell<SfxLibrary<'static>>>,
    music: Rc<RefCell<MusicLibrary<'static>>>,
) -> LuaResult<()> {
    let audio = lua.create_table()?;

    // audio.bus_volume(bus, v) - direct set (cancels that bus's duck).
    let bus_volume_buses = buses.clone();
    let bus_volume_sfx = sfx.clone();
    let bus_volume_music = music.clone();
    let bus_volume = lua.create_function(move |_, (bus, v): (String, f32)| {
        let bus = Bus::parse(&bus).map_err(mlua::Error::external)?;
        bus_volume_buses.borrow_mut().set(bus, v);
        apply_all(&bus_volume_buses, &bus_volume_sfx, &bus_volume_music);
        Ok(())
    })?;
    audio.set("bus_volume", bus_volume)?;

    // audio.bus(bus) - read-back (the ramped value while a duck runs).
    let bus_read_buses = buses.clone();
    let bus_read = lua.create_function(move |_, bus: String| {
        let bus = Bus::parse(&bus).map_err(mlua::Error::external)?;
        Ok(bus_read_buses.borrow().level(bus))
    })?;
    audio.set("bus", bus_read)?;

    // audio.duck(bus, to, seconds) - linear ramp toward `to`, then hold.
    // Restarts from the current level when a new duck replaces it.
    let duck_buses = buses.clone();
    let duck_sfx = sfx.clone();
    let duck_music = music.clone();
    let duck = lua.create_function(move |_, (bus, to, seconds): (String, f32, f32)| {
        let bus = Bus::parse(&bus).map_err(mlua::Error::external)?;
        if !(to.is_finite()) {
            return Err(mlua::Error::external("audio.duck: target must be finite"));
        }
        if !(seconds.is_finite()) || seconds < 0.0 {
            return Err(mlua::Error::external(
                "audio.duck: seconds must be a finite number >= 0",
            ));
        }
        duck_buses.borrow_mut().duck(bus, to, seconds);
        apply_all(&duck_buses, &duck_sfx, &duck_music);
        Ok(())
    })?;
    audio.set("duck", duck)?;

    // audio.mute(bus) / audio.unmute(bus) - mute remembers the prior level.
    let mute_buses = buses.clone();
    let mute_sfx = sfx.clone();
    let mute_music = music.clone();
    let mute = lua.create_function(move |_, bus: String| {
        let bus = Bus::parse(&bus).map_err(mlua::Error::external)?;
        mute_buses.borrow_mut().mute(bus);
        apply_all(&mute_buses, &mute_sfx, &mute_music);
        Ok(())
    })?;
    audio.set("mute", mute)?;

    let unmute_buses = buses.clone();
    let unmute_sfx = sfx.clone();
    let unmute_music = music.clone();
    let unmute = lua.create_function(move |_, bus: String| {
        let bus = Bus::parse(&bus).map_err(mlua::Error::external)?;
        unmute_buses.borrow_mut().unmute(bus);
        apply_all(&unmute_buses, &unmute_sfx, &unmute_music);
        Ok(())
    })?;
    audio.set("unmute", unmute)?;

    // audio.buses() - both levels as a table. mlua's `Lua` handle is
    // cheaply cloneable (Rc-backed), so the closure can build tables.
    let snapshot_buses = buses.clone();
    let snapshot_lua = lua.clone();
    let snapshot = lua.create_function(move |_, ()| {
        let b = snapshot_buses.borrow();
        let t = snapshot_lua.create_table()?;
        t.set("sfx", b.level(Bus::Sfx))?;
        t.set("music", b.level(Bus::Music))?;
        Ok(t)
    })?;
    audio.set("buses", snapshot)?;

    lua.globals().set("audio", audio)?;
    Ok(())
}
