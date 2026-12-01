//! cli/font_bake/tests.rs (v2.0)
//!
//! `--scripts` spec parsing: all/none tokens, aliases, subtraction,
//! whitespace tolerance, dedupe, and every rejection path. 13 tests, moved
//! verbatim from the inline module.
use super::*;

fn names(scripts: &[&Script]) -> Vec<&'static str> {
    scripts.iter().map(|s| s.name).collect()
}

#[test]
fn parse_all_includes_every_script() {
    let got = parse_scripts("all").unwrap();
    assert_eq!(got.len(), SCRIPTS.len());
}

#[test]
fn parse_none_yields_empty_set() {
    let got = parse_scripts("none").unwrap();
    assert!(got.is_empty());
}

#[test]
fn parse_explicit_list() {
    let got = parse_scripts("latin,hangul").unwrap();
    assert_eq!(names(&got), vec!["latin", "hangul"]);
}

#[test]
fn parse_subtraction_drops_named_script() {
    let got = parse_scripts("all,-cjk").unwrap();
    assert!(!names(&got).contains(&"cjk"));
    assert_eq!(got.len(), SCRIPTS.len() - 1);
}

#[test]
fn parse_resolves_aliases() {
    let by_alias = parse_scripts("korean,han").unwrap();
    assert_eq!(names(&by_alias), vec!["hangul", "cjk"]);
}

#[test]
fn parse_subtracts_by_alias() {
    let got = parse_scripts("all,-korean,-han").unwrap();
    let names = names(&got);
    assert!(!names.contains(&"hangul"));
    assert!(!names.contains(&"cjk"));
}

#[test]
fn parse_handles_whitespace_around_commas() {
    let got = parse_scripts("  latin ,  hangul  ").unwrap();
    assert_eq!(names(&got), vec!["latin", "hangul"]);
}

#[test]
fn parse_empty_spec_errors() {
    assert!(parse_scripts("").is_err());
    assert!(parse_scripts(" , , ").is_err());
}

#[test]
fn parse_unknown_script_errors_with_known_list() {
    let err = parse_scripts("klingon").unwrap_err();
    assert!(err.contains("klingon"));
    assert!(err.contains("Known:"));
}

#[test]
fn parse_leading_subtraction_errors() {
    let err = parse_scripts("-cjk").unwrap_err();
    assert!(err.contains("cannot start with a subtraction"));
}

#[test]
fn parse_cannot_subtract_all() {
    assert!(parse_scripts("all,-all").is_err());
}

#[test]
fn parse_none_resets_then_adds() {
    let got = parse_scripts("all,none,latin").unwrap();
    assert_eq!(names(&got), vec!["latin"]);
}

#[test]
fn parse_dedupes_repeated_entries() {
    let got = parse_scripts("latin,latin,latin").unwrap();
    assert_eq!(names(&got), vec!["latin"]);
}
