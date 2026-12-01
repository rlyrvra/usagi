//! core/vfs/walk.rs (v1.0)
//!
//! Best-effort tree walkers shared by the disk backend and the bundler.
//! Dotfiles/dot-dirs are skipped; read errors are swallowed so a transient
//! permission blip can't abort a reload check or an export.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Visits every `*.lua` file under `root`, skipping dot entries.
pub(crate) fn for_each_lua_file<F: FnMut(&std::fs::DirEntry)>(root: &Path, mut visit: F) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                stack.push(p);
                continue;
            }
            if p.extension().and_then(|e| e.to_str()) != Some("lua") {
                continue;
            }
            visit(&entry);
        }
    }
}

/// Visits every regular file under `dir`, yielding the entry plus its
/// slash-joined relative path. No extension filter: `data/` holds any shape.
pub(crate) fn for_each_data_file<F: FnMut(&std::fs::DirEntry, &str)>(dir: &Path, mut visit: F) {
    let mut stack: Vec<(PathBuf, String)> = vec![(dir.to_path_buf(), String::new())];
    while let Some((current, prefix)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(String::from) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let rel = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            if file_type.is_dir() {
                stack.push((entry.path(), rel));
                continue;
            }
            visit(&entry, &rel);
        }
    }
}

/// Returns the real on-disk casing when any segment of `rel` differs, None
/// on an exact match. A case-insensitive read succeeds here but fails in the
/// exported case-sensitive bundle.
pub(super) fn on_disk_case(root: &Path, rel: &str) -> Option<String> {
    let mut dir = root.to_path_buf();
    let mut actual = Vec::new();
    let mut mismatched = false;
    for seg in rel.split('/') {
        let entries = std::fs::read_dir(&dir).ok()?;
        let mut real_name = None;
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if name.eq_ignore_ascii_case(seg) {
                if name != seg {
                    mismatched = true;
                }
                real_name = Some(name);
                break;
            }
        }
        let real_name = real_name?;
        dir.push(&real_name);
        actual.push(real_name);
    }
    mismatched.then(|| actual.join("/"))
}

/// Newest mtime across reload-relevant `.lua` files. The `meta/usagi.lua`
/// LSP stub is skipped by name (never executable); other `meta/` files count.
pub(super) fn freshest_lua_mtime_under(root: &Path) -> Option<SystemTime> {
    let usagi_meta_stub = Path::new("meta").join("usagi.lua");
    let mut newest: Option<SystemTime> = None;
    for_each_lua_file(root, |entry| {
        let p = entry.path();
        if p.strip_prefix(root)
            .map(|rel| rel == usagi_meta_stub)
            .unwrap_or(false)
        {
            return;
        }
        let Ok(t) = entry.metadata().and_then(|m| m.modified()) else {
            return;
        };
        newest = Some(match newest {
            Some(prev) => prev.max(t),
            None => t,
        });
    });
    newest
}
