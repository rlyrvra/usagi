//! core/api/usagi/tests.rs (v2.0)
//!
//! The quit flag bridge: Lua's `usagi.quit()` must flip the same cell the frame
//! guard reads. 1 test, moved verbatim from session/tests.rs.

use super::*;
use crate::core::api::setup_api;

#[test]
fn usagi_quit_flips_the_shared_flag() {
    // The Lua closure must reach the same flag the frame guard reads, so a
    // one-line `usagi.quit()` from script is enough to terminate the loop next
    // frame.
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let flag = Rc::new(Cell::new(false));
    register_quit_api(&lua, &flag).unwrap();
    assert!(!flag.get());
    lua.load("usagi.quit()").exec().unwrap();
    assert!(flag.get());
}
