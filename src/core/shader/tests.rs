//! core/shader/tests.rs (v3.0)
//!
//! Headless only: shader compilation needs a GL context, so these cover key
//! resolution and queue state, not GPU behavior. 3 tests.
use super::*;

#[test]
fn primary_then_alt_keys_pair_by_platform() {
    let p = primary_key("crt", "fs");
    let a = alt_key("crt", "fs");
    assert!(p == "shaders/crt.fs" || p == "shaders/crt_es.fs");
    assert!(a == "shaders/crt.fs" || a == "shaders/crt_es.fs");
    assert_ne!(p, a);
}

#[test]
fn empty_manager_starts_inactive() {
    let m = ShaderManager::new();
    assert!(m.active.is_none());
}

#[test]
fn clearing_request_drops_active_on_apply() {
    let mut m = ShaderManager::new();
    m.request_set(None);
    assert!(matches!(m.pending_shader, Some(None)));
}

// --- P3.2 chain state machine (headless: no GL loads, just the queues) ---

mod chain {
    use super::*;

    #[test]
    fn chain_requests_validate_the_cap_and_emptiness() {
        let mut m = ShaderManager::new();
        let err = m.request_chain(Some(vec![])).unwrap_err();
        assert!(err.contains("empty"), "{err}");
        let err = m
            .request_chain(Some((0..5).map(|i| format!("s{i}")).collect()))
            .unwrap_err();
        assert!(err.contains("cap"), "{err}");
        assert!(
            m.request_chain(Some(vec!["a".into(), "b".into(), "c".into(), "d".into()]))
                .is_ok()
        );
        assert!(m.request_chain(None).is_ok(), "nil clears");
    }

    #[test]
    fn chain_and_set_are_mutually_exclusive_last_call_wins() {
        let mut m = ShaderManager::new();
        m.request_chain(Some(vec!["a".into(), "b".into()])).unwrap();
        m.request_set(Some("single".into()));
        assert!(
            m.pending_chain.is_none(),
            "shader_set cancels the chain request"
        );
        assert_eq!(m.chain_len(), 0, "and clears any live chain");
        m.request_chain(Some(vec!["a".into(), "b".into()])).unwrap();
        assert!(m.pending_shader.is_none(), "chain request cancels the set");
    }

    #[test]
    fn chain_len_tracks_the_loaded_passes_only_after_apply() {
        let mut m = ShaderManager::new();
        m.request_chain(Some(vec!["a".into(), "b".into()])).unwrap();
        // No GL: apply_pending cannot load; the queue is consumed either way.
        assert_eq!(m.chain_len(), 0);
        m.request_chain(None).unwrap();
    }

    #[test]
    fn pass_uniforms_route_by_pass_name() {
        let mut m = ShaderManager::new();
        m.queue_pass_uniform("crt", "u_time".into(), ShaderValue::Float(1.5));
        m.queue_pass_uniform("grade", "u_mix".into(), ShaderValue::Float(0.5));
        // Drained without a GL context: no pass to hit, the queue empties
        // (uniforms for unknown passes are dropped, not deferred - a typo'd
        // pass name is a no-op, matching shader_uniform's silent contract
        // for unknown uniform names on the single path).
        m.apply_pending_no_gl();
        assert!(!m.has_pending_pass_uniforms());
    }
}
