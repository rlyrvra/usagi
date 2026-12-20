//! Registry logic tests for the named render targets (P3.1). Creation and
//! the GL switch are window-only (the example's USAGI_TARGET_SMOKE covers
//! them); the headless surface locks validation, the cap, the queue, and the
//! replace-on-same-name rule.

use super::*;

#[test]
fn queue_rejects_empty_names_and_bad_sizes() {
    let mut r = TargetRegistry::new();
    assert!(r.queue_new("", 64.0, 64.0, false).is_err());
    assert!(r.queue_new("mini", 0.0, 64.0, false).is_err());
    assert!(r.queue_new("mini", 64.0, -1.0, false).is_err());
    assert!(r.pending.is_empty(), "nothing queued on failure");
}

#[test]
fn cap_errors_name_the_limit() {
    let mut r = TargetRegistry::new();
    for i in 0..MAX_TARGETS {
        r.queue_new(&format!("t{i}"), 8.0, 8.0, false).unwrap();
    }
    let err = r.queue_new("overflow", 8.0, 8.0, false).unwrap_err();
    assert!(
        err.contains(&MAX_TARGETS.to_string()),
        "the cap is named: {err}"
    );
    // Same-name re-queue is a replace, not a cap violation.
    assert!(r.queue_new("t0", 16.0, 16.0, false).is_ok());
}

#[test]
fn duplicate_names_replace_the_pending_request() {
    let mut r = TargetRegistry::new();
    r.queue_new("mini", 64.0, 64.0, false).unwrap();
    r.queue_new("mini", 32.0, 32.0, true).unwrap();
    assert_eq!(r.pending.len(), 1, "one pending request after the replace");
    let req = &r.pending[0];
    assert_eq!((req.w, req.h, req.linear), (32, 32, true));
}

#[test]
fn get_and_size_miss_on_unknown_names() {
    let r = TargetRegistry::new();
    assert!(r.get("nope").is_none());
    assert!(r.size("nope").is_none());
    assert!(!r.exists("nope"));
    assert_eq!(r.len(), 0);
}
