//! cli/loveify.rs (v2.1)
//!
//! `usagi loveify`: one-time port of an Usagi project to Love2D 11.5. Copies the
//! source tree to a new destination, expands compound assignments via
//! `crate::preprocess` for LuaJIT, drops in the embedded Love shim
//! (`usagi_shim.lua`, `conf.lua`), and bundles the default monogram font when
//! the source has no `font.png`.
//!
//! Invariants:
//! - Refuses a destination that already exists, and one nested inside the
//!   source: the walk would descend into the fresh dst and copy forever.
//! - `require "usagi_shim"` is prepended to `main.lua` only.
//! - `SKIP_TOP_LEVEL_DIRS` applies at the project root only; a nested
//!   `data/export/` is still copied.
//! - Shim, conf, and font are include-baked, so `examples/loveify/` stays the
//!   single source of truth.
//! - The LuaJIT warning scan is line-level and deliberately imprecise. It
//!   reports, never rewrites.

use std::fs;
use std::path::{Path, PathBuf};

/// Canonical Love shim source. Edits in the example dir bake in on the next
/// `cargo build`.
///
/// P1 of the shim-package overhaul (docs/0114) moved the v2.18 monolith to
/// `legacy/usagi_shim_v2.18.lua` (the behavior oracle for the core+domains
/// decomposition). This v2.1 command still ships the monolith verbatim, so
/// its behavior is byte-identical to before the move; the new builder
/// (`usagi shim`) lands in P3 and the alias flip in P5.
const SHIM_LUA: &str = include_str!("../../examples/shims/loveify/legacy/usagi_shim_v2.18.lua");
const CONF_LUA: &str = include_str!("../../examples/shims/loveify/conf.lua");

/// Bundled default font in Usagi's baked PNG-with-zTXt format — the exact
/// layout the shim's font loader expects.
const DEFAULT_FONT_PNG: &[u8] = include_bytes!("../../assets/monogram.png");

pub fn run(src: &str, dst: &str) -> Result<(), String> {
    let src_path = Path::new(src);
    let dst_path = Path::new(dst);
    if !src_path.exists() {
        return Err(format!("source path '{src}' does not exist"));
    }
    if !src_path.is_dir() {
        return Err(format!("source path '{src}' is not a directory"));
    }
    let main_lua = src_path.join("main.lua");
    if !main_lua.exists() {
        return Err(format!(
            "source '{src}' has no main.lua at its root. \
             loveify expects an Usagi project directory."
        ));
    }
    if dst_path.exists() {
        return Err(format!(
            "destination '{dst}' already exists. \
             Refusing to overwrite — remove it or pick a different path."
        ));
    }
    // Refuse when the destination lives inside the source: the walk
    // would descend into the freshly-created dst and copy forever
    // (classic `usagi loveify . love_example` from within a project).
    if dst_inside_src(src_path, dst_path) {
        return Err(format!(
            "destination '{dst}' is inside the source project '{src}'. \
             loveify can't port a project into itself. Pick a \
             destination outside the source directory."
        ));
    }
    fs::create_dir_all(dst_path).map_err(|e| format!("creating destination '{dst}': {e}"))?;
    let mut stats = Stats::default();
    walk_and_port(src_path, src_path, dst_path, &mut stats)?;
    // Embedded runtime files.
    write_file(&dst_path.join("usagi_shim.lua"), SHIM_LUA.as_bytes())
        .map_err(|e| format!("writing usagi_shim.lua: {e}"))?;
    write_file(&dst_path.join("conf.lua"), CONF_LUA.as_bytes())
        .map_err(|e| format!("writing conf.lua: {e}"))?;
    // Default monogram font when the source had no custom font.
    let dst_font = dst_path.join("font.png");
    let mut dropped_default_font = false;
    if !dst_font.exists() {
        write_file(&dst_font, DEFAULT_FONT_PNG).map_err(|e| format!("writing font.png: {e}"))?;
        dropped_default_font = true;
    }
    println!("loveify: {src} -> {dst}");
    println!(
        "  {} file(s) copied, {} .lua file(s) transformed",
        stats.files_copied, stats.lua_transformed
    );
    println!("  + usagi_shim.lua and conf.lua dropped at the destination root");
    println!("  + 'require \"usagi_shim\"' prepended to main.lua");
    if dropped_default_font {
        println!("  + font.png (bundled monogram) dropped at the destination root");
    } else {
        println!("  + font.png from source preserved");
    }
    if !stats.warnings.is_empty() {
        println!();
        println!(
            "warnings: {} feature(s) the shim doesn't transform automatically:",
            stats.warnings.len()
        );
        for w in &stats.warnings {
            println!("  {}:{}  {}", w.file, w.line, w.feature);
            println!("    {}", w.hint);
        }
    }
    println!();
    println!("next step:  cd {dst} && love .");
    Ok(())
}

/// True when `dst` equals `src` or is nested inside it. Both resolve to
/// absolute first so `.`, `..`, and relative forms can't fool the comparison.
/// `dst` need not exist yet.
fn dst_inside_src(src: &Path, dst: &Path) -> bool {
    match (abs_lenient(src), abs_lenient(dst)) {
        (Some(s), Some(d)) => d.starts_with(&s),
        _ => false,
    }
}

/// Best-effort absolute path for a path that may not exist yet: canonicalize
/// the longest existing ancestor and re-join the missing tail.
fn abs_lenient(p: &Path) -> Option<PathBuf> {
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(p)
    };
    if let Ok(c) = fs::canonicalize(&abs) {
        return Some(c);
    }
    for ancestor in abs.ancestors().skip(1) {
        if let Ok(base) = fs::canonicalize(ancestor) {
            let rest = abs.strip_prefix(ancestor).ok()?;
            return Some(base.join(rest));
        }
    }
    Some(abs)
}

#[derive(Default)]
struct Stats {
    files_copied: usize,
    lua_transformed: usize,
    warnings: Vec<Warning>,
}

struct Warning {
    file: String,
    line: usize,
    feature: &'static str,
    hint: &'static str,
}

/// Project-root directories skipped entirely: Usagi-specific or VCS/OS junk.
/// Top-level only — a `meta/` subdir inside `data/` is still copied.
const SKIP_TOP_LEVEL_DIRS: &[&str] = &[
    "export", // `usagi export` artifacts (.zip, .usagi)
    "meta",   // LSP stubs (Usagi-specific)
    ".git",   // VCS
];

fn walk_and_port(
    root: &Path,
    cur: &Path,
    dst_root: &Path,
    stats: &mut Stats,
) -> Result<(), String> {
    let entries = fs::read_dir(cur).map_err(|e| format!("reading dir '{}': {e}", cur.display()))?;
    let mut sorted: Vec<_> = entries.filter_map(|e| e.ok()).collect();
    sorted.sort_by_key(|e| e.path());
    for entry in sorted {
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .map_err(|e| format!("strip_prefix: {e}"))?;
        let dst_path = dst_root.join(rel);
        let ft = entry.file_type().map_err(|e| format!("file_type: {e}"))?;
        if ft.is_dir() {
            // Skip Usagi-specific dirs at the project root.
            if path.parent() == Some(root)
                && let Some(name) = path.file_name().and_then(|n| n.to_str())
                && SKIP_TOP_LEVEL_DIRS.contains(&name)
            {
                continue;
            }
            fs::create_dir_all(&dst_path)
                .map_err(|e| format!("mkdir '{}': {e}", dst_path.display()))?;
            walk_and_port(root, &path, dst_root, stats)?;
        } else if ft.is_file() {
            port_file(&path, &dst_path, rel, stats)?;
        }
        // Symlinks: skip; Usagi projects don't use them and following
        // would complicate the loop with little upside.
    }
    Ok(())
}

fn port_file(src: &Path, dst: &Path, rel: &Path, stats: &mut Stats) -> Result<(), String> {
    let bytes = fs::read(src).map_err(|e| format!("reading '{}': {e}", src.display()))?;
    let rel_str = rel.to_string_lossy().to_string();
    let is_lua = rel.extension().is_some_and(|e| e == "lua");
    let is_main = rel_str == "main.lua";
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir '{}': {e}", parent.display()))?;
    }
    let final_bytes = if is_lua {
        let transformed = crate::preprocess::preprocess(&bytes);
        if transformed != bytes {
            stats.lua_transformed += 1;
        }
        scan_for_warnings(&transformed, &rel_str, &mut stats.warnings);
        if is_main {
            // Prepend `require "usagi_shim"` so the shim takes over
            // Love's callbacks.
            let mut out = Vec::with_capacity(transformed.len() + 32);
            out.extend_from_slice(b"require \"usagi_shim\"\n\n");
            out.extend_from_slice(&transformed);
            out
        } else {
            transformed
        }
    } else {
        bytes
    };
    write_file(dst, &final_bytes).map_err(|e| format!("writing '{}': {e}", dst.display()))?;
    stats.files_copied += 1;
    Ok(())
}

fn write_file(dst: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(dst, bytes)
}

/// Surfaces features LuaJIT (Love's runtime) doesn't support so the developer
/// can hand-fix them. Cheap line-level scan; not precise about strings or
/// comments, so false positives are possible — the user reads and decides.
fn scan_for_warnings(bytes: &[u8], file: &str, out: &mut Vec<Warning>) {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    for (i, raw_line) in text.lines().enumerate() {
        let line_no = i + 1;
        // Strip a trailing short comment so we don't false-positive on
        // operators in comment text. Doesn't handle long comments.
        let line = match raw_line.find("--") {
            Some(j) => &raw_line[..j],
            None => raw_line,
        };
        if line.contains("//") {
            out.push(Warning {
                file: file.to_string(),
                line: line_no,
                feature: "// (integer division, Lua 5.3+)",
                hint: "rewrite as math.floor(a / b); LuaJIT has no // operator",
            });
        }
        if line.contains("string.pack") || line.contains("string.unpack") {
            out.push(Warning {
                file: file.to_string(),
                line: line_no,
                feature: "string.pack / string.unpack (Lua 5.3+)",
                hint: "no LuaJIT equivalent; rewrite by hand using string.byte/char",
            });
        }
        if line.contains("<const>") || line.contains("<close>") {
            out.push(Warning {
                file: file.to_string(),
                line: line_no,
                feature: "<const>/<close> attribute (Lua 5.4+)",
                hint: "strip the attribute; LuaJIT will reject the syntax",
            });
        }
        if looks_like_bitwise(line) {
            out.push(Warning {
                file: file.to_string(),
                line: line_no,
                feature: "bitwise operator (Lua 5.3+)",
                hint: "use LuaJIT's bit module: bit.band, bor, bxor, lshift, rshift",
            });
        }
    }
}

fn looks_like_bitwise(line: &str) -> bool {
    // Avoid the common false-positives: `or` (could match `|`-ish only
    // if we matched `|`), bitwise `~` vs unary not, table key `[~x]`.
    // Heuristic: a binary `&`, `|`, `<<`, or `>>` between two
    // word-ish tokens.
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if (c == b'&' || c == b'|') && i > 0 && i + 1 < bytes.len() {
            // Not `&&` or `||` (Lua doesn't have those; presence
            // probably means we're looking at the wrong language file
            // anyway, but skip just in case).
            if bytes[i + 1] == c {
                i += 2;
                continue;
            }
            // Surrounded by spaces (or alnum) on both sides → looks
            // like a binary op rather than syntactic punctuation.
            if is_token_boundary_byte(bytes[i - 1])
                && i + 1 < bytes.len()
                && is_token_boundary_byte(bytes[i + 1])
            {
                return true;
            }
        }
        if c == b'<' && i + 1 < bytes.len() && bytes[i + 1] == b'<' {
            return true;
        }
        if c == b'>' && i + 1 < bytes.len() && bytes[i + 1] == b'>' {
            return true;
        }
        i += 1;
    }
    false
}

fn is_token_boundary_byte(b: u8) -> bool {
    b == b' '
        || b == b'\t'
        || b.is_ascii_alphanumeric()
        || b == b'_'
        || b == b')'
        || b == b']'
        || b == b'('
}

#[cfg(test)]
mod tests;
