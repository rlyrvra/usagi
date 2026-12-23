//! core/shader/tests.rs (v3.1)
//!
//! Headless only: shader compilation needs a GL context, so these cover key
//! resolution and queue state, not GPU behavior. v3.1 adds the wrapped
//! 2-arg uniform regression (the android-probe luajit failure).
use super::*;
use mlua::prelude::*;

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

// --- The wrapped 2-arg uniform call (the android-probe v3.0.0 regression) ---

#[test]
fn wrapped_two_arg_uniform_reaches_the_queue() {
    // The android probe called `gfx.shader_uniform("u_time", 0.5)` and got
    // "bad argument #3" on the luajit flavor: the shared wrap helper checked
    // the arg count BEFORE skipping `any` tags, so the legal 2-arg form
    // against the 3-arity ["any","any","any"] wrap died at the validator.
    // lua55's generated chunk never validates an `any` position and passed.
    // This drives the REAL wrapped binding (setup_api + register_shader_api)
    // on whichever flavor cargo compiled; the wrap-shape contract is also
    // locked from the guards side (wrap_any_trailing_tags_accept_short_calls)
    // so neither flavor can regress the other's behavior again.
    let lua = Lua::new();
    crate::core::api::setup_api(&lua, false).unwrap();
    let mgr = std::rc::Rc::new(std::cell::RefCell::new(ShaderManager::new()));
    crate::core::api::register_shader_api(&lua, &mgr).unwrap();
    // The 2-arg form (name, value): the exact probe call.
    lua.load("gfx.shader_uniform('u_time', 0.5)")
        .exec()
        .expect("2-arg uniform must pass the validator on both flavors");
    // The 3-arg form (pass, name, value) rides the same wrap.
    lua.load("gfx.shader_uniform('crt', 'u_bloom', 2)")
        .exec()
        .expect("3-arg uniform must pass the validator on both flavors");
    let m = mgr.borrow();
    assert_eq!(m.pending_uniforms.len(), 1, "the 2-arg form queued once");
    assert_eq!(m.pending_uniforms[0].0, "u_time");
    assert!(matches!(&m.pending_uniforms[0].1, ShaderValue::Float(f) if *f == 0.5));
    assert_eq!(
        m.pending_pass_uniforms.len(),
        1,
        "the 3-arg form routed once"
    );
    assert_eq!(m.pending_pass_uniforms[0].0, "crt");
    assert_eq!(m.pending_pass_uniforms[0].1, "u_bloom");
    assert!(matches!(&m.pending_pass_uniforms[0].2, ShaderValue::Float(f) if *f == 2.0));
}
