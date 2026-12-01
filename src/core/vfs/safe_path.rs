//! core/vfs/safe_path.rs (v1.0)
//!
//! Input guards shared by both backends so they accept the same vocabulary:
//! slash-relative paths only, no traversal, no backslashes, no empty segments.

/// True for paths safe to read off the project root.
pub(super) fn safe_rel_path(rel: &str) -> bool {
    if rel.is_empty() || rel.contains('\\') {
        return false;
    }
    if rel.starts_with('/') {
        return false;
    }
    rel.split('/')
        .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// Dotted Lua module name → candidate paths in check order (`name.lua`,
/// `name/init.lua`). None for separators, empty/dot segments, or `..`.
pub(super) fn module_candidates(name: &str) -> Option<Vec<String>> {
    if name.is_empty() {
        return None;
    }
    if name.contains(['/', '\\']) {
        return None;
    }
    let rel: String = name.replace('.', "/");
    if rel
        .split('/')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return None;
    }
    Some(vec![format!("{rel}.lua"), format!("{rel}/init.lua")])
}
