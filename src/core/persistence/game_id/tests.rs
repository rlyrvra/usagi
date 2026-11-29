//! core/persistence/game_id/tests.rs (v2.0)
//!
//! Sanitization, the four-layer fallback chain, `short_name`, and hash
//! determinism. The `export_path` submodule covers the export-time resolver
//! against a real throwaway VM. 26 tests (21 + 5).

use super::*;

#[test]
fn sanitize_lowercases_and_keeps_hyphens_underscores() {
    assert_eq!(sanitize("My-Cool_Game"), "my-cool_game");
}

#[test]
fn sanitize_rewrites_disallowed_and_trims_separators() {
    assert_eq!(sanitize("My Game!"), "my-game");
    assert_eq!(sanitize("a/b.c"), "a-b-c");
    assert_eq!(sanitize("--game--"), "game");
    assert_eq!(sanitize("__game__"), "game");
}

#[test]
fn sanitize_returns_empty_for_pure_punctuation() {
    assert_eq!(sanitize("!!!"), "");
}

#[test]
fn resolve_prefers_explicit_when_valid() {
    let gid = GameId::resolve(Some("com.example.game"), Some("hint"), None);
    assert_eq!(gid.as_str(), "com.example.game");
}

#[test]
fn resolve_falls_through_invalid_explicit_to_name_hint() {
    let gid = GameId::resolve(Some(""), Some("snake"), None);
    assert_eq!(gid.as_str(), "com.usagiengine.snake");
}

#[test]
fn resolve_uses_unknown_sentinel_when_all_inputs_missing() {
    let gid = GameId::resolve(None, None, None);
    assert_eq!(gid.as_str(), "com.usagiengine.unknown");
}

#[test]
fn short_name_returns_last_dot_segment() {
    assert_eq!(
        GameId::resolve(Some("com.brettmakesgames.snake"), None, None).short_name(),
        "snake"
    );
    assert_eq!(
        GameId::resolve(Some("com.usagiengine.notetris"), None, None).short_name(),
        "notetris"
    );
}

#[test]
fn short_name_substitutes_usagi_for_unknown_sentinel() {
    let gid = GameId::resolve(None, None, None);
    assert_eq!(gid.short_name(), "usagi");
}

#[test]
fn short_name_handles_id_without_dots() {
    let gid = GameId::resolve(Some("snake"), None, None);
    assert_eq!(gid.short_name(), "snake");
}

#[test]
fn try_from_explicit_accepts_valid_id() {
    assert!(GameId::try_from_explicit("com.test.foo").is_some());
}

#[test]
fn try_from_explicit_rejects_path_traversal() {
    assert!(GameId::try_from_explicit("../bad").is_none());
    assert!(GameId::try_from_explicit("a/b").is_none());
}

#[test]
fn try_from_explicit_rejects_empty() {
    assert!(GameId::try_from_explicit("").is_none());
}

#[test]
fn from_explicit_keeps_valid_id_verbatim() {
    assert_eq!(
        from_explicit(Some("com.test.foo")).as_deref(),
        Some("com.test.foo"),
    );
}

#[test]
fn from_explicit_returns_none_for_invalid() {
    assert!(from_explicit(None).is_none());
    assert!(from_explicit(Some("")).is_none());
    assert!(from_explicit(Some("../bad")).is_none());
}

#[test]
fn from_name_returns_namespaced_id_for_normal_name() {
    assert_eq!(from_name("snake").as_deref(), Some("com.usagiengine.snake"));
}

#[test]
fn from_name_returns_none_when_sanitization_empties_the_name() {
    assert!(from_name("!!!").is_none());
    assert!(from_name("").is_none());
}

#[test]
fn from_bundle_hash_is_deterministic_and_well_formed() {
    let mut b = Bundle::new();
    b.insert("main.lua", b"-- a".to_vec());
    let id1 = from_bundle_hash(&b);
    let id2 = from_bundle_hash(&b);
    assert_eq!(id1, id2);
    assert!(id1.starts_with("com.usagiengine.auto"));
    let suffix = id1.trim_start_matches("com.usagiengine.auto");
    assert_eq!(suffix.len(), 16);
    assert!(
        suffix
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_uppercase())
    );
}

#[test]
fn from_bundle_hash_changes_with_bundle_contents() {
    let mut a = Bundle::new();
    a.insert("main.lua", b"-- a".to_vec());
    let mut b = Bundle::new();
    b.insert("main.lua", b"-- b".to_vec());
    assert_ne!(from_bundle_hash(&a), from_bundle_hash(&b));
}

#[test]
fn resolve_uses_name_when_no_explicit() {
    let gid = GameId::resolve(None, Some("snake"), None);
    assert_eq!(gid.as_str(), "com.usagiengine.snake");
}

#[test]
fn resolve_uses_bundle_hash_when_no_useful_name() {
    let mut b = Bundle::new();
    b.insert("main.lua", b"-- contents".to_vec());
    let gid = GameId::resolve(None, Some("!!!"), Some(&b));
    assert!(gid.as_str().starts_with("com.usagiengine.auto"));
}

#[test]
fn resolve_uses_bundle_hash_when_no_name_hint() {
    let mut b = Bundle::new();
    b.insert("main.lua", b"-- contents".to_vec());
    let gid = GameId::resolve(None, None, Some(&b));
    assert!(gid.as_str().starts_with("com.usagiengine.auto"));
}

#[cfg(not(target_os = "emscripten"))]
mod export_path {
    use super::super::*;
    use std::fs;
    use tempfile::tempdir;

    /// Stages a temp project and reads its config once, so each test reads as
    /// read -> resolve -> assert without re-spinning Lua.
    fn config_from_main(body: &str) -> (tempfile::TempDir, crate::config::Config) {
        let dir = tempdir().unwrap();
        let script = dir.path().join("main.lua");
        fs::write(&script, body).unwrap();
        let cfg = crate::config::Config::read_for_export(&script);
        (dir, cfg)
    }

    #[test]
    fn resolve_for_export_reads_explicit_game_id_from_config() {
        let (_d, cfg) =
            config_from_main(r#"function _config() return { game_id = "com.test.foo" } end"#);
        let bundle = Bundle::new();
        assert_eq!(
            resolve_for_export(&cfg, "ignored", &bundle).as_str(),
            "com.test.foo",
        );
    }

    #[test]
    fn resolve_for_export_falls_through_invalid_explicit_to_name() {
        let (_d, cfg) =
            config_from_main(r#"function _config() return { game_id = "../bad" } end"#);
        let bundle = Bundle::new();
        assert_eq!(
            resolve_for_export(&cfg, "snake", &bundle).as_str(),
            "com.usagiengine.snake",
        );
    }

    #[test]
    fn resolve_for_export_falls_through_missing_config_to_name() {
        let (_d, cfg) = config_from_main(r#"-- no _config defined"#);
        let bundle = Bundle::new();
        assert_eq!(
            resolve_for_export(&cfg, "snake", &bundle).as_str(),
            "com.usagiengine.snake",
        );
    }

    #[test]
    fn resolve_for_export_falls_through_to_bundle_hash_when_name_empty() {
        let (_d, cfg) = config_from_main(r#"-- no _config defined"#);
        let mut bundle = Bundle::new();
        bundle.insert("main.lua", b"-- contents".to_vec());
        let id = resolve_for_export(&cfg, "!!!", &bundle);
        assert!(id.as_str().starts_with("com.usagiengine.auto"));
    }

    #[test]
    fn resolve_for_export_swallows_top_level_script_errors() {
        let (_d, cfg) = config_from_main(r#"function _config( -- broken"#);
        let bundle = Bundle::new();
        assert_eq!(
            resolve_for_export(&cfg, "snake", &bundle).as_str(),
            "com.usagiengine.snake",
        );
    }
}