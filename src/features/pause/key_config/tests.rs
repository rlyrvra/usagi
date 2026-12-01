//! features/pause/key_config/tests.rs (v2.0)
//!
//! The reserved-key predicate is the contract; the raw read in `update`
//! filters against it. 1 test.

use super::*;

#[test]
fn reserved_keys_are_skipped_in_capture_filter() {
    assert!(is_reserved_key(KeyboardKey::KEY_ESCAPE));
    assert!(is_reserved_key(KeyboardKey::KEY_ENTER));
    assert!(is_reserved_key(KeyboardKey::KEY_DELETE));
    assert!(is_reserved_key(KeyboardKey::KEY_F5));
    assert!(is_reserved_key(KeyboardKey::KEY_LEFT_SHIFT));
    assert!(!is_reserved_key(KeyboardKey::KEY_W));
    assert!(!is_reserved_key(KeyboardKey::KEY_SPACE));
}
