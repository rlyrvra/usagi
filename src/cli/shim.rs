//! cli/shim.rs (v3.1.0)
//!
//! `usagi shim <target> <src> [dst]`: the shimming feature of docs/0114.
//! Scans a project's Lua for the shim functions it actually calls, packs
//! the core orchestrator plus only the used domain modules, and writes
//! the package into the project (in place by default). Non-invasive:
//! game files are read-only to the packer; the only writes are the
//! package tree, `lib/compat.lua`, the target's guide, target extras,
//! the default font when absent, and the manifest. Re-runs are the
//! update path: the existing `manifest.json` is guarded first (version
//! check, sha256 user-edit detection, target match) and nothing is ever
//! deleted — `--force` is the only override, and it is loud.
//!
//! Invariants:
//! - Packed files are byte-identical to the canonical sources under
//!   `examples/shims/` (include-baked). The ONE packer-written line is
//!   `local PACKED_ORDER = ...` inside the packed core.
//! - The scanner is deliberately imprecise (comment/string-aware text
//!   matching, no parser). Conservative over-packing beats under-packing;
//!   the report names every dynamic-access fallback and every pending
//!   (registry-unknown) row.
//! - The old `usagi loveify` keeps its v2.1 behavior until the P5 alias
//!   flip; this command never touches it.
//!
//! Targets register through data only (`examples/shims/<target>/target.json`
//! plus the include-baked sources). Adding a target adds a directory and
//! a manifest, never a builder code path.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The shared runtime compatibility layer (packed for every target).
const COMPAT_LUA: &str = include_str!("../../examples/shims/lib/compat.lua");
/// The love2d target (canonical + include-baked).
const LOVE2D_TARGET_JSON: &str = include_str!("../../examples/shims/loveify/target.json");
const LOVE2D_INIT_LUA: &str = include_str!("../../examples/shims/loveify/init.lua");
const LOVE2D_CORE_LUA: &str = include_str!("../../examples/shims/loveify/core.lua");
const LOVE2D_GUIDE_MD: &str = include_str!("../../examples/shims/loveify/syntax_conversion.md");
const LOVE2D_CONF_LUA: &str = include_str!("../../examples/shims/loveify/conf.lua");
/// The love2d domain modules, canonical order (= the monolith section order;
/// the v3.1.0 wave-surface extension modules sit right after gfx — they
/// extend the same gfx global, deps-gated on it).
const LOVE2D_DOMAINS: &[(&str, &str)] = &[
    (
        "gfx",
        include_str!("../../examples/shims/loveify/domains/gfx.lua"),
    ),
    (
        "shapes",
        include_str!("../../examples/shims/loveify/domains/shapes.lua"),
    ),
    (
        "fx",
        include_str!("../../examples/shims/loveify/domains/fx.lua"),
    ),
    (
        "ambient",
        include_str!("../../examples/shims/loveify/domains/ambient.lua"),
    ),
    (
        "faux3",
        include_str!("../../examples/shims/loveify/domains/faux3.lua"),
    ),
    (
        "palette",
        include_str!("../../examples/shims/loveify/domains/palette.lua"),
    ),
    (
        "gpupart",
        include_str!("../../examples/shims/loveify/domains/gpupart.lua"),
    ),
    (
        "gpudraw",
        include_str!("../../examples/shims/loveify/domains/gpudraw.lua"),
    ),
    (
        "g3d",
        include_str!("../../examples/shims/loveify/domains/g3d.lua"),
    ),
    (
        "evolved",
        include_str!("../../examples/shims/loveify/domains/evolved.lua"),
    ),
    (
        "input",
        include_str!("../../examples/shims/loveify/domains/input.lua"),
    ),
    (
        "usagi",
        include_str!("../../examples/shims/loveify/domains/usagi.lua"),
    ),
    (
        "util",
        include_str!("../../examples/shims/loveify/domains/util.lua"),
    ),
    (
        "sfx",
        include_str!("../../examples/shims/loveify/domains/sfx.lua"),
    ),
    (
        "music",
        include_str!("../../examples/shims/loveify/domains/music.lua"),
    ),
    (
        "effect",
        include_str!("../../examples/shims/loveify/domains/effect.lua"),
    ),
    (
        "timer",
        include_str!("../../examples/shims/loveify/domains/timer.lua"),
    ),
    (
        "tween",
        include_str!("../../examples/shims/loveify/domains/tween.lua"),
    ),
    (
        "anim",
        include_str!("../../examples/shims/loveify/domains/anim.lua"),
    ),
    (
        "camera",
        include_str!("../../examples/shims/loveify/domains/camera.lua"),
    ),
    (
        "audio",
        include_str!("../../examples/shims/loveify/domains/audio.lua"),
    ),
    (
        "rng",
        include_str!("../../examples/shims/loveify/domains/rng.lua"),
    ),
    (
        "tile",
        include_str!("../../examples/shims/loveify/domains/tile.lua"),
    ),
    (
        "nav",
        include_str!("../../examples/shims/loveify/domains/nav.lua"),
    ),
    (
        "physics",
        include_str!("../../examples/shims/loveify/domains/physics.lua"),
    ),
    (
        "spatial",
        include_str!("../../examples/shims/loveify/domains/spatial.lua"),
    ),
    (
        "draw",
        include_str!("../../examples/shims/loveify/domains/draw.lua"),
    ),
    (
        "preload",
        include_str!("../../examples/shims/loveify/domains/preload.lua"),
    ),
    (
        "i18n",
        include_str!("../../examples/shims/loveify/domains/i18n.lua"),
    ),
];
/// The pico8 target (inbound; docs/0116). The monolith decomposes into a
/// require-driven core + five domains; the engine's VFS searcher maps the
/// dotted module names onto the packed file layout.
const PICO8_TARGET_JSON: &str = include_str!("../../examples/shims/pico8/target.json");
const PICO8_INIT_LUA: &str = include_str!("../../examples/shims/pico8/init.lua");
const PICO8_CORE_LUA: &str = include_str!("../../examples/shims/pico8/core.lua");
const PICO8_DOMAINS: &[(&str, &str)] = &[
    (
        "draw",
        include_str!("../../examples/shims/pico8/domains/draw.lua"),
    ),
    (
        "input",
        include_str!("../../examples/shims/pico8/domains/input.lua"),
    ),
    (
        "math",
        include_str!("../../examples/shims/pico8/domains/math.lua"),
    ),
    (
        "table",
        include_str!("../../examples/shims/pico8/domains/table.lua"),
    ),
    (
        "string",
        include_str!("../../examples/shims/pico8/domains/string.lua"),
    ),
];
/// Bundled default font (Usagi's baked PNG-with-zTXt layout). Created when
/// the project has no `font.png`; never overwritten.
const DEFAULT_FONT_PNG: &[u8] = include_bytes!("../../assets/monogram.png");

/// Root-level directories the scan walks past (Usagi-specific or junk),
/// plus the package trees a previous pack may have left in place — their
/// internals reference the shim APIs and would poison the scan.
const SKIP_TOP_LEVEL_DIRS: &[&str] = &["export", "meta", ".git", "usagi_shim", "pico8", "lib"];

#[derive(Clone, Copy, PartialEq)]
enum Direction {
    Outbound,
    Inbound,
}

/// A registered target: everything the builder knows comes from the
/// target.json data plus the include-baked sources behind it.
pub(crate) struct Target {
    name: &'static str,
    direction: Direction,
    runtime: &'static str,
    shim_version: String,
    compat_version: String,
    core_deps: Vec<String>,
    /// domain name -> (declared deps), canonical order preserved
    domains: Vec<(String, Vec<String>)>,
    /// domain name -> the ENGINE global table(s) its module publishes into
    /// (docs/0114 §registry: the extension modules attach to the shared
    /// `gfx` table, so a module's engine prefix is not its domain key).
    /// Defaults to the domain key itself when target.json omits "tables".
    domain_tables: Vec<(String, Vec<String>)>,
    domain_sources: &'static [(&'static str, &'static str)],
    init_lua: &'static str,
    core_lua: &'static str,
    guide: Option<&'static str>,
    extras: &'static [(&'static str, &'static str)],
    require_prefix: &'static str,
    install_doc: Vec<String>,
    /// package-root-relative destinations
    layout: Layout,
}

struct Layout {
    core: &'static str,
    init: &'static str,
    domains_dir: &'static str,
    compat: &'static str,
    manifest: &'static str,
}

/// target.json strings live for the process's lifetime; leak them instead
/// of threading a parse-time lifetime through the builder.
fn leak_str(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

fn parse_target(json: &'static str, domains: &'static [(&'static str, &'static str)]) -> Target {
    let v: serde_json::Value = serde_json::from_str(json).expect("target.json must parse");
    let get_map = |key: &str| -> Vec<(String, Vec<String>)> {
        v[key]
            .as_object()
            .map(|m| {
                let mut rows: Vec<(String, Vec<String>)> = m
                    .iter()
                    .map(|(k, d)| {
                        (
                            k.clone(),
                            d["deps"]
                                .as_array()
                                .map(|a| {
                                    a.iter()
                                        .filter_map(|x| x.as_str().map(String::from))
                                        .collect()
                                })
                                .unwrap_or_default(),
                        )
                    })
                    .collect();
                // canonical order (target.json "canonical_order") keeps the
                // monolith's load order; fall back to sorted for safety.
                if let Some(order) = v["canonical_order"].as_array() {
                    let pos = |n: &str| {
                        order
                            .iter()
                            .position(|x| x.as_str() == Some(n))
                            .unwrap_or(usize::MAX)
                    };
                    rows.sort_by_key(|(n, _)| pos(n));
                }
                rows
            })
            .unwrap_or_default()
    };
    let layout = &v["packed_layout"];
    let compat_version = v["compat_version"]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| {
            // Fall back to the compat.lua header stamp ("v1.0.0").
            COMPAT_LUA
                .lines()
                .next()
                .and_then(|l| l.split("(v").nth(1))
                .and_then(|rest| rest.split(')').next())
                .map(String::from)
                .unwrap_or_else(|| "0.0.0".into())
        });
    Target {
        name: leak_str(v["name"].as_str().unwrap_or("unknown")),
        direction: match v["direction"].as_str() {
            Some("inbound") => Direction::Inbound,
            _ => Direction::Outbound,
        },
        runtime: leak_str(v["runtime"].as_str().unwrap_or("")),
        shim_version: v["shim_version"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| "0.0.0".into()),
        compat_version,
        core_deps: v["core_deps"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        domains: get_map("domains"),
        domain_tables: {
            let mut rows: Vec<(String, Vec<String>)> = v["domains"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .map(|(k, d)| {
                            let tables = d["tables"]
                                .as_array()
                                .map(|a| {
                                    a.iter()
                                        .filter_map(|x| x.as_str().map(String::from))
                                        .collect()
                                })
                                .unwrap_or_else(|| vec![k.clone()]);
                            (k.clone(), tables)
                        })
                        .collect()
                })
                .unwrap_or_default();
            // keep canonical order so owner resolution is deterministic
            if let Some(order) = v["canonical_order"].as_array() {
                let pos = |n: &str| {
                    order
                        .iter()
                        .position(|x| x.as_str() == Some(n))
                        .unwrap_or(usize::MAX)
                };
                rows.sort_by_key(|(n, _)| pos(n));
            }
            rows
        },
        domain_sources: domains,
        init_lua: match v["name"].as_str() {
            Some("pico8") => PICO8_INIT_LUA,
            _ => LOVE2D_INIT_LUA,
        },
        core_lua: match v["name"].as_str() {
            Some("pico8") => PICO8_CORE_LUA,
            _ => LOVE2D_CORE_LUA,
        },
        guide: match v["guide"].as_str() {
            Some(_) => Some(LOVE2D_GUIDE_MD),
            None => None,
        },
        extras: match v["name"].as_str() {
            Some("pico8") => &[],
            _ => &[("conf.lua", LOVE2D_CONF_LUA)],
        },
        require_prefix: leak_str(v["require_prefix"].as_str().unwrap_or("")),
        install_doc: v["install_doc"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        layout: Layout {
            core: leak_str(layout["core"].as_str().unwrap_or("")),
            init: leak_str(layout["init"].as_str().unwrap_or("")),
            domains_dir: leak_str(layout["domains"].as_str().unwrap_or("")),
            compat: leak_str(layout["compat"].as_str().unwrap_or("")),
            manifest: leak_str(layout["manifest"].as_str().unwrap_or("")),
        },
    }
}

/// The registered targets. Aliases resolve onto the same Target.
pub(crate) fn registered_targets() -> Vec<Target> {
    vec![
        parse_target(LOVE2D_TARGET_JSON, LOVE2D_DOMAINS),
        parse_target(PICO8_TARGET_JSON, PICO8_DOMAINS),
    ]
}

fn resolve_target(name: &str) -> Result<Target, String> {
    let targets = registered_targets();
    // `loveify` is the historical name of the love2d target.
    let want = if name == "loveify" { "love2d" } else { name };
    targets.into_iter().find(|t| t.name == want).ok_or_else(|| {
        let names: Vec<&str> = vec!["love2d", "pico8"];
        format!(
            "unknown shim target '{name}'. Registered targets: {}",
            names.join(", ")
        )
    })
}

// ─── scan ───────────────────────────────────────────────────────────────────

/// Strips Lua long comments, short comments, and string literals (single
/// pass, escape-aware). Deliberately not a parser — the same honesty
/// contract as the v2.1 warning scan, promoted to string-awareness because
/// this scan feeds packing.
fn strip_lua_noise(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let n = bytes.len();
    while i < n {
        let c = bytes[i];
        if c == b'-' && i + 1 < n && bytes[i + 1] == b'-' {
            // long comment?  --[[ or --[=[
            let long = src[i..]
                .find(|ch| ch != '-')
                .map(|off| i + off)
                .and_then(|bracket| {
                    if bytes.get(bracket) == Some(&b'[') {
                        let eqs = src[bracket..].bytes().take_while(|&b| b == b'=').count();
                        if src[bracket + eqs..].starts_with('[') {
                            let close = format!("{}]", "=".repeat(eqs));
                            return src[bracket + eqs + 1..]
                                .find(&close)
                                .map(|end| bracket + eqs + 1 + end + close.len());
                        }
                    }
                    None
                });
            match long {
                Some(end) => {
                    out.push('\n');
                    i = end;
                    continue;
                }
                None => {
                    while i < n && bytes[i] != b'\n' {
                        i += 1;
                    }
                    continue;
                }
            }
        }
        if c == b'"' || c == b'\'' {
            let quote = c;
            out.push(' ');
            i += 1;
            while i < n {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote || bytes[i] == b'\n' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if c == b'[' && src[i..].starts_with("[[") || src[i..].starts_with("[=[") {
            let eqs = src[i..].bytes().take_while(|&b| b == b'=').count();
            if src[i + eqs..].starts_with('[') {
                let close = format!("{}]", "=".repeat(eqs));
                match src[i + eqs + 1..].find(&close) {
                    Some(end) => {
                        // keep the newlines inside long strings so line
                        // numbers survive for the report
                        let inner = &src[i + eqs + 1..i + eqs + 1 + end];
                        for ch in inner.chars() {
                            if ch == '\n' {
                                out.push('\n');
                            }
                        }
                        i += eqs + 1 + end + close.len();
                        continue;
                    }
                    None => {
                        i = n;
                        continue;
                    }
                }
            }
        }
        out.push(c as char);
        i += 1;
    }
    out
}

/// Harvests the bare-global names an inbound domain installs (`cls =
/// function ...`). Top-level assignments only — `local` lines and
/// `table.field` shapes are skipped.
fn domain_global_names(source: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for line in source.lines() {
        let trimmed = line.trim_start();
        if line.starts_with(' ') || trimmed.starts_with("local ") || trimmed.starts_with("--") {
            continue;
        }
        if let Some(eq) = trimmed.find('=') {
            let name = trimmed[..eq].trim();
            if !name.is_empty()
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !name.contains('.')
            {
                names.insert(name.to_string());
            }
        }
    }
    names
}

/// Harvests the API names a domain module defines (`function gfx.name`,
/// `gfx.name = ...`). Definition-shaped lines only, so intra-module calls
/// do not inflate the map.
fn domain_api_names(source: &str, tables: &[String]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let needles: Vec<String> = tables.iter().map(|t| format!("{t}.")).collect();
    for line in source.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("--") {
            // usage examples in comments are not definitions
            continue;
        }
        let after = if trimmed.starts_with("function ") {
            trimmed.strip_prefix("function ").unwrap().trim_start()
        } else {
            trimmed
        };
        for needle_dot in &needles {
            if let Some(rest) = after.strip_prefix(needle_dot.as_str()) {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if name.is_empty() {
                    continue;
                }
                let tail = rest[name.len()..].trim_start();
                // definition shapes: `function dom.name(` and `dom.name = ...`
                if tail.starts_with('(') || tail.starts_with('=') {
                    names.insert(name);
                }
            }
        }
    }
    names
}

#[derive(Default)]
struct ScanResult {
    /// domain -> detected function names
    used: BTreeMap<String, BTreeSet<String>>,
    /// domain -> (file, line) hits for the report
    hits: BTreeMap<String, Vec<(String, usize)>>,
    /// domains detected through dynamic access (whole domain packed)
    dynamic: BTreeMap<String, Vec<(String, usize)>>,
    /// detected `dom.name` rows the registry does not know (pending)
    pending: Vec<(String, String, String, usize)>,
    /// boundary-valid qualified `dom.name` mentions that are NOT uses under
    /// the call-adjacency rule (reads, bare references) — reported so the
    /// "not counted" decision stays auditable (docs/0114 §scanner 2)
    references: Vec<(String, String, String, usize)>,
}

fn scan_project(src: &Path, target: &Target) -> Result<ScanResult, String> {
    let mut result = ScanResult::default();
    // For the pico8 inbound target the "domain table" is not a table — its
    // API surface is bare globals, so the scan keys on the bare name with a
    // word boundary.
    let inbound = target.direction == Direction::Inbound;
    // The registry model (docs/0114 §registry, refined 3_3_1): a domain
    // module publishes into one or more ENGINE global tables ("tables",
    // default its own key). Detection keys on the engine table (the needle
    // the game's calls use); attribution maps (table, name) back to the
    // FIRST domain module that declares it, in canonical order.
    let mut maps: Vec<(String, BTreeSet<String>)> = Vec::new();
    let mut owner: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut table_keys: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (key, _deps) in &target.domains {
        let Some(src) = target
            .domain_sources
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, s)| *s)
        else {
            continue;
        };
        let tables = target
            .domain_tables
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, t)| t.clone())
            .unwrap_or_else(|| vec![key.clone()]);
        let names = if inbound {
            domain_global_names(src)
        } else {
            domain_api_names(src, &tables)
        };
        for t in &tables {
            table_keys.entry(t.clone()).or_default().push(key.clone());
            let names_slot = match maps.iter_mut().find(|(table, _)| table == t) {
                Some((_, slot)) => slot,
                None => {
                    maps.push((t.clone(), BTreeSet::new()));
                    &mut maps.last_mut().unwrap().1
                }
            };
            for n in &names {
                if names_slot.insert(n.clone()) {
                    owner.insert((t.clone(), n.clone()), key.clone());
                }
            }
        }
    }

    let mut files = Vec::new();
    walk_lua(src, src, &mut files)?;

    for path in files {
        let rel = path
            .strip_prefix(src)
            .map_err(|e| format!("strip_prefix: {e}"))?
            .to_string_lossy()
            .to_string();
        let bytes = fs::read(&path).map_err(|e| format!("reading '{}': {e}", path.display()))?;
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        let clean = strip_lua_noise(text);
        let lines: Vec<&str> = clean.lines().collect();
        for (idx, line) in lines.iter().enumerate() {
            let line_no = idx + 1;
            let next_line = lines.get(idx + 1).copied();
            for (table, names) in &maps {
                // qualified + method/colon forms: `gfx.rect_fill(` and the
                // like; every registry name is explicit in the map, so no
                // stem inference is needed. Detection keys on the engine
                // table; attribution goes through the owner map.
                if !inbound && find_bare_dynamic(line, table).is_some() {
                    for key in table_keys.get(table).into_iter().flatten() {
                        result
                            .dynamic
                            .entry(key.clone())
                            .or_default()
                            .push((rel.clone(), line_no));
                    }
                    continue;
                }
                if inbound && find_bare_dynamic(line, table).is_some() {
                    // an inbound domain's whole surface is bare globals; a
                    // bare hit IS a use of the domain.
                    for key in table_keys.get(table).into_iter().flatten() {
                        result
                            .dynamic
                            .entry(key.clone())
                            .or_default()
                            .push((rel.clone(), line_no));
                    }
                    continue;
                }
                for name in names {
                    let hit = if inbound {
                        find_bare_word(line, name)
                    } else {
                        find_qualified_use(line, next_line, table, name)
                    };
                    if hit {
                        let key = owner
                            .get(&(table.clone(), name.clone()))
                            .cloned()
                            .unwrap_or_else(|| table.clone());
                        result
                            .used
                            .entry(key.clone())
                            .or_default()
                            .insert(name.clone());
                        result
                            .hits
                            .entry(key.clone())
                            .or_default()
                            .push((rel.clone(), line_no));
                    }
                }
                // dynamic computed access: `gfx[` or `gfx.` + non-identifier
                if find_computed_access(line, table) {
                    for key in table_keys.get(table).into_iter().flatten() {
                        result
                            .dynamic
                            .entry(key.clone())
                            .or_default()
                            .push((rel.clone(), line_no));
                    }
                }
                // references: boundary-valid qualified mentions that are not
                // uses under the adjacency rule (dedup per table+name). Only
                // registry-known names are API references; unknown ones are
                // prose and stay invisible.
                for (name, is_use) in qualified_mentions(line, next_line, table) {
                    if !is_use
                        && names.contains(&name)
                        && !result
                            .references
                            .iter()
                            .any(|(d, n, _, _)| d == table && n == &name)
                    {
                        result
                            .references
                            .push((table.clone(), name.clone(), rel.clone(), line_no));
                    }
                }
            }
            // pending rows: a detected `dom.name` CALL the registry does not
            // know means the shim is older than the project (T1 trigger).
            // The left boundary and the call-adjacency rule both apply — a
            // `fx.` needle must not match inside `gfx.`/`sfx.` (the 3_3_1
            // phantom-pending bug).
            for (table, names) in &maps {
                for (name, is_use) in qualified_mentions(line, next_line, table) {
                    if name.is_empty() || !is_use {
                        continue;
                    }
                    if !names.contains(&name)
                        && !result.used.iter().any(|(_, set)| set.contains(&name))
                    {
                        // only report once per (dom, name)
                        if !result
                            .pending
                            .iter()
                            .any(|(d, n, _, _)| d == table && n == &name)
                        {
                            result.pending.push((
                                table.clone(),
                                name.clone(),
                                rel.clone(),
                                line_no,
                            ));
                        }
                    }
                }
            }
        }
    }
    Ok(result)
}

/// One boundary-valid qualified `dom.<name>` mention, with whether it is a
/// USE under the call-adjacency rule (docs/0114 scanner §2).
///
/// The adjacency rule (the 3_3_1 refinement): `dom.name` counts as a use
/// when it sits in a call or argument position — after the name (and any
/// horizontal whitespace) comes `(`, `"`, `'`, `{` (call forms), `,`, `)`,
/// `]` (argument and index forms), or a single `=` (assignment target; `==`
/// reads as a comparison and does NOT count). A mention followed by anything
/// else — an operator, a comparison, end of line — is a reference, not a
/// use: it names the API without calling it, which is exactly the class of
/// false positives that packed whole domains on prose. A mention at end of
/// line looks ONE line ahead (first non-blank char of the next line) so a
/// call split across lines (`gfx.rect_fill(\n  0, 0, ...)`) still counts.
fn qualified_use_char(line: &str, next_line: Option<&str>, name_end: usize) -> (bool, bool) {
    // returns (has_char, is_use); has_char=false means end of line AND no
    // usable lookahead (the mention is a bare trailing reference)
    let bytes = line.as_bytes();
    let mut j = name_end;
    while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
        j += 1;
    }
    if j < bytes.len() {
        let c = bytes[j];
        let is_use = matches!(c, b'(' | b'"' | b'\'' | b'{' | b',' | b')' | b']')
            || (c == b'=' && !(j + 1 < bytes.len() && bytes[j + 1] == b'='));
        return (true, is_use);
    }
    // end of line: one-line lookahead, first non-blank char
    if let Some(next) = next_line {
        let nb = next.as_bytes();
        let mut k = 0;
        while k < nb.len() && (nb[k] == b' ' || nb[k] == b'\t') {
            k += 1;
        }
        if k < nb.len() {
            let c = nb[k];
            let is_use = matches!(c, b'(' | b'"' | b'\'' | b'{' | b',' | b')' | b']')
                || (c == b'=' && !(k + 1 < nb.len() && nb[k + 1] == b'='));
            return (true, is_use);
        }
    }
    (false, false)
}

/// All boundary-valid `dom.<name>` mentions on the line, each tagged with
/// whether it is a use under the call-adjacency rule. The left boundary is
/// the same as `find_qualified`'s — a `fx.` needle must not match inside
/// `gfx.` or `sfx.`.
fn qualified_mentions(line: &str, next_line: Option<&str>, dom: &str) -> Vec<(String, bool)> {
    let needle = format!("{dom}.");
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(pos) = line[from..].find(&needle) {
        let abs = from + pos;
        let before_ok = abs == 0
            || !(bytes[abs - 1].is_ascii_alphanumeric()
                || bytes[abs - 1] == b'_'
                || bytes[abs - 1] == b'.');
        let name_start = abs + needle.len();
        let name: String = line[name_start..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if before_ok && !name.is_empty() {
            let (_, is_use) = qualified_use_char(line, next_line, name_start + name.len());
            out.push((name, is_use));
        }
        from = abs + needle.len().max(1);
        if from >= line.len() {
            break;
        }
    }
    out
}

/// True when `dom.name` occurs with token boundaries AND in a use position
/// (the call-adjacency rule). `.`/`:` after the table name both count (the
/// doc's method-form note).
fn find_qualified_use(line: &str, next_line: Option<&str>, dom: &str, name: &str) -> bool {
    let needle = format!("{dom}.{name}");
    let bytes = line.as_bytes();
    let mut from = 0;
    while let Some(pos) = line[from..].find(&needle) {
        let abs = from + pos;
        let before_ok = abs == 0
            || !(bytes[abs - 1].is_ascii_alphanumeric()
                || bytes[abs - 1] == b'_'
                || bytes[abs - 1] == b'.');
        let after = abs + needle.len();
        let after_ok =
            after >= bytes.len() || !(bytes[after].is_ascii_alphanumeric() || bytes[after] == b'_');
        if before_ok && after_ok {
            let (_, is_use) = qualified_use_char(line, next_line, after);
            if is_use {
                return true;
            }
        }
        from = abs + needle.len().max(1);
        if from >= line.len() {
            break;
        }
    }
    false
}

/// Bare dynamic access: `gfx[`, `_G.gfx`, or the table used as a value
/// (`pack(gfx)`, `local g = gfx`). Marks the whole domain (doc §scanner 3).
fn find_bare_dynamic(line: &str, dom: &str) -> Option<()> {
    if line.contains(&format!("_G.{dom}")) || line.contains(&format!("{dom}[")) {
        return Some(());
    }
    // bare name as a value: `gfx` NOT followed by `.`/`[`/word char, and
    // not preceded by a word char / dot (so `mygfx` and `x.gfx` don't hit).
    let bytes = line.as_bytes();
    let mut from = 0;
    while let Some(pos) = line[from..].find(dom) {
        let abs = from + pos;
        let end = abs + dom.len();
        let before_ok = abs == 0
            || !(bytes[abs - 1].is_ascii_alphanumeric()
                || bytes[abs - 1] == b'_'
                || bytes[abs - 1] == b'.');
        let after_ok = end >= bytes.len()
            || !(bytes[end].is_ascii_alphanumeric()
                || bytes[end] == b'_'
                || bytes[end] == b'.'
                || bytes[end] == b'[');
        if before_ok && after_ok {
            return Some(());
        }
        from = abs + dom.len().max(1);
        if from >= line.len() {
            break;
        }
    }
    None
}

/// Bare-word occurrence of a global name (inbound mode): word-bounded on
/// both sides, no member access or bracket after it. Conservative: any
/// such occurrence counts as use.
fn find_bare_word(line: &str, name: &str) -> bool {
    let bytes = line.as_bytes();
    let mut from = 0;
    while let Some(pos) = line[from..].find(name) {
        let abs = from + pos;
        let end = abs + name.len();
        let before_ok = abs == 0
            || !(bytes[abs - 1].is_ascii_alphanumeric()
                || bytes[abs - 1] == b'_'
                || bytes[abs - 1] == b'.');
        let after_ok = end >= bytes.len()
            || !(bytes[end].is_ascii_alphanumeric()
                || bytes[end] == b'_'
                || bytes[end] == b'.'
                || bytes[end] == b'[');
        if before_ok && after_ok {
            return true;
        }
        from = abs + name.len().max(1);
        if from >= line.len() {
            break;
        }
    }
    false
}

/// Computed-key access: `gfx.` followed by a non-identifier char (e.g. a
/// line break or `("name")`).
fn find_computed_access(line: &str, dom: &str) -> bool {
    let needle = format!("{dom}.");
    let bytes = line.as_bytes();
    let mut from = 0;
    while let Some(pos) = line[from..].find(&needle) {
        let abs = from + pos;
        let before_ok =
            abs == 0 || !(bytes[abs - 1].is_ascii_alphanumeric() || bytes[abs - 1] == b'_');
        let after = abs + needle.len();
        if before_ok && after < bytes.len() {
            let c = bytes[after];
            if !(c.is_ascii_alphanumeric() || c == b'_' || c == b' ') {
                return true;
            }
        }
        from = abs + needle.len().max(1);
        if from >= line.len() {
            break;
        }
    }
    false
}

fn walk_lua(root: &Path, cur: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(cur).map_err(|e| format!("reading dir '{}': {e}", cur.display()))?;
    let mut sorted: Vec<_> = entries.filter_map(|e| e.ok()).collect();
    sorted.sort_by_key(|e| e.path());
    for entry in sorted {
        let path = entry.path();
        let ft = entry.file_type().map_err(|e| format!("file_type: {e}"))?;
        if ft.is_dir() {
            if path.parent() == Some(root)
                && let Some(name) = path.file_name().and_then(|n| n.to_str())
                && SKIP_TOP_LEVEL_DIRS.contains(&name)
            {
                continue;
            }
            walk_lua(root, &path, out)?;
        } else if ft.is_file()
            && path.extension().is_some_and(|e| e == "lua")
            && path.file_name().and_then(|n| n.to_str()) != Some("conf.lua")
        {
            out.push(path);
        }
    }
    Ok(())
}

// ─── pack ───────────────────────────────────────────────────────────────────

fn dependency_closure(seed: &BTreeSet<String>, target: &Target) -> Vec<String> {
    let mut packed: BTreeSet<String> = BTreeSet::new();
    let mut queue: Vec<String> = target
        .core_deps
        .iter()
        .chain(seed.iter())
        .cloned()
        .collect();
    while let Some(dom) = queue.pop() {
        if packed.contains(&dom) {
            continue;
        }
        packed.insert(dom.clone());
        if let Some((_, deps)) = target.domains.iter().find(|(n, _)| n == &dom) {
            for d in deps.clone() {
                queue.push(d);
            }
        }
    }
    // canonical order = the monolith's load order, filtered to the packed set
    target
        .domains
        .iter()
        .filter(|(n, _)| packed.contains(n))
        .map(|(n, _)| n.clone())
        .collect()
}

/// The one packer-written line: `local PACKED_ORDER = { ... }` inside the
/// packed core.
fn bake_packed_order(core_src: &str, order: &[String]) -> Result<String, String> {
    let line = format!(
        "local PACKED_ORDER = {{ {} }}",
        order
            .iter()
            .map(|d| format!("\"{d}\""))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let mut out = Vec::new();
    let mut replaced = false;
    for l in core_src.lines() {
        if l.starts_with("local PACKED_ORDER = ") {
            out.push(line.clone());
            replaced = true;
        } else {
            out.push(l.to_string());
        }
    }
    if !replaced {
        return Err("canonical core.lua lost its PACKED_ORDER line — the \
                    packer's single generated line has no anchor"
            .to_string());
    }
    Ok(out.join("\n") + "\n")
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    let d = h.finalize();
    d.iter().map(|b| format!("{b:02x}")).collect()
}

struct PackedFile {
    rel: String,
    content: Vec<u8>,
}

fn build_packed_files(
    target: &Target,
    order: &[String],
    used: &BTreeMap<String, BTreeSet<String>>,
) -> Result<Vec<PackedFile>, String> {
    let mut files = Vec::new();
    // The packed init + core. The core gets its PACKED_ORDER substituted;
    // every other byte is verbatim.
    files.push(PackedFile {
        rel: target.layout.init.to_string(),
        content: target.init_lua.as_bytes().to_vec(),
    });
    files.push(PackedFile {
        rel: target.layout.core.to_string(),
        content: bake_packed_order(target.core_lua, order)?.into_bytes(),
    });
    let domains_dir = target.layout.domains_dir;
    for dom in order {
        let (_, src) = target
            .domain_sources
            .iter()
            .find(|(n, _)| n == dom)
            .ok_or_else(|| format!("domain '{dom}' has no canonical source"))?;
        files.push(PackedFile {
            rel: format!("{domains_dir}{dom}.lua"),
            content: src.as_bytes().to_vec(),
        });
    }
    files.push(PackedFile {
        rel: target.layout.compat.to_string(),
        content: COMPAT_LUA.as_bytes().to_vec(),
    });
    if let Some(guide) = target.guide {
        files.push(PackedFile {
            rel: "syntax_conversion.md".to_string(),
            content: guide.as_bytes().to_vec(),
        });
    }
    for (rel, content) in target.extras {
        files.push(PackedFile {
            rel: rel.to_string(),
            content: content.as_bytes().to_vec(),
        });
    }
    let _ = used; // function counts land in the manifest, not the file set
    Ok(files)
}

/// The manifest's function counts: detected (used) names per packed domain.
fn function_counts(
    order: &[String],
    used: &BTreeMap<String, BTreeSet<String>>,
) -> BTreeMap<String, usize> {
    order
        .iter()
        .map(|d| (d.clone(), used.get(d).map(|s| s.len()).unwrap_or(0)))
        .collect()
}

fn manifest_path(dst: &Path, target: &Target) -> PathBuf {
    dst.join(target.layout.manifest)
}

/// The manifest is plain JSON the packer (not the user) owns; fields are
/// ordered for stable diffs (docs/0114 determinism note). The whole format
/// is parsed so the contract stays honest; not every field feeds a
/// decision, hence the allow.
#[allow(dead_code)]
struct Manifest {
    shim_target: String,
    shim_version: String,
    compat_version: String,
    engine_verified: String,
    packed_at: String,
    packed_command: String,
    domains: Vec<String>,
    functions: BTreeMap<String, usize>,
    user_edited: bool,
    files: BTreeMap<String, String>,
}

fn read_manifest(path: &Path) -> Option<Manifest> {
    let bytes = fs::read(path).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let get_str = |k: &str| v[k].as_str().map(String::from).unwrap_or_default();
    Some(Manifest {
        shim_target: get_str("shim_target"),
        shim_version: get_str("shim_version"),
        compat_version: get_str("compat_version"),
        engine_verified: get_str("engine_verified"),
        packed_at: get_str("packed_at"),
        packed_command: get_str("packed_command"),
        domains: v["domains"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        functions: v["functions"].as_object().map(|m| {
            m.iter()
                .filter_map(|(k, x)| x.as_u64().map(|n| (k.clone(), n as usize)))
                .collect()
        })?,
        user_edited: v["user_edited"].as_bool().unwrap_or(false),
        files: v["files"].as_object().map(|m| {
            m.iter()
                .filter_map(|(k, x)| x.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })?,
    })
}

fn detect_user_edited(dst: &Path, manifest: &Manifest) -> bool {
    for (rel, hash) in &manifest.files {
        let path = dst.join(rel);
        match fs::read(&path) {
            Ok(bytes) => {
                if sha256_hex(&bytes) != *hash {
                    return true;
                }
            }
            Err(_) => return true, // a listed file went missing: treat as edited
        }
    }
    false
}

/// Pack (or update) the target's shim package into `dst`. `dry_run` scans
/// and reports without writing a byte.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pack(
    target_name: &str,
    src: &str,
    dst: Option<&str>,
    dry_run: bool,
    force: bool,
    command_line: &str,
) -> Result<(), String> {
    let target = resolve_target(target_name)?;
    let src_path = Path::new(src);
    if !src_path.exists() {
        return Err(format!("source path '{src}' does not exist"));
    }
    if !src_path.is_dir() {
        return Err(format!("source path '{src}' is not a directory"));
    }
    if !src_path.join("main.lua").exists() {
        return Err(format!(
            "source '{src}' has no main.lua at its root. \
             the shim packer expects an Usagi project directory."
        ));
    }
    // Default destination is the source project itself (in place — the
    // non-invasive feature has no reason to copy). An explicit dst that is
    // nested inside src would make the scan see the fresh package; refuse.
    let dst_owned = dst.map(String::from).unwrap_or_else(|| src.to_string());
    let dst_path = Path::new(&dst_owned);
    if !in_place(src_path, dst_path) && dst_inside_src(src_path, dst_path) {
        return Err(format!(
            "destination '{dst_owned}' is inside the source project '{src}'. \
             Pick a destination outside the source directory."
        ));
    }
    if target.direction == Direction::Outbound && !in_place(src_path, dst_path) {
        // An outbound pack into a foreign directory requires an Usagi-shaped
        // project there (main.lua), so the require lines have a home.
        if !dst_path.join("main.lua").exists() {
            return Err(format!(
                "destination '{dst_owned}' has no main.lua. The shim packs ON TOP \
                 of an Usagi project — pass the project itself (the default) or a \
                 copy of it."
            ));
        }
    }

    let scan = scan_project(src_path, &target)?;
    let mut seed: BTreeSet<String> = scan.used.keys().cloned().collect();
    seed.extend(scan.dynamic.keys().cloned());
    let order = dependency_closure(&seed, &target);
    let counts = function_counts(&order, &scan.used);
    let files = build_packed_files(&target, &order, &scan.used)?;

    // ── report (shared by dry-run and real packs) ──
    println!(
        "shim: target '{}' ({}), {} -> {}",
        target.name, target.runtime, src, dst_owned
    );
    if dry_run {
        println!("  dry run: nothing written");
    }
    println!("  {} domain(s) packed: {}", order.len(), order.join(", "));
    let total_fns: usize = counts.values().sum();
    println!("  {total_fns} shim function(s) detected across the project");
    for (dom, n) in &counts {
        let hits = scan.hits.get(dom).map(|v| v.len()).unwrap_or(0);
        println!("    {dom}: {n} function(s), {hits} call site(s)");
    }
    for (dom, locs) in &scan.dynamic {
        println!("  dynamic access in '{dom}': whole domain packed");
        for (file, line) in locs.iter().take(5) {
            println!("    {file}:{line}");
        }
        if locs.len() > 5 {
            println!("    … {} more", locs.len() - 5);
        }
    }
    if !scan.pending.is_empty() {
        println!(
            "  pending: {} call(s) the '{}' shim does not cover (the shim is \
             older than this project — see docs/0113 §T1):",
            scan.pending.len(),
            target.name
        );
        for (dom, name, file, line) in scan.pending.iter().take(10) {
            println!("    {dom}.{name}  {file}:{line}");
        }
    }
    if !scan.references.is_empty() {
        println!(
            "  references (not counted — qualified mentions that are not \
             calls, per docs/0114 §scanner 2):"
        );
        for (dom, name, file, line) in scan.references.iter().take(10) {
            println!("    {dom}.{name}  {file}:{line}");
        }
    }

    // Look for ANY registered target's manifest under dst: targets never
    // mix, and layouts differ per target, so the same-target manifest may
    // not be the one another pack left behind.
    let mut existing = None;
    for other in registered_targets() {
        let other_manifest_path = dst_path.join(other.layout.manifest);
        if let Some(manifest) = read_manifest(&other_manifest_path) {
            if manifest.shim_target != target.name {
                return Err(format!(
                    "project is packed for target '{}' ({}); refusing to pack '{}' over it. \
                     Targets never mix in one project.",
                    manifest.shim_target, manifest.shim_version, target.name
                ));
            }
            existing = Some(manifest);
            break;
        }
    }
    if let Some(manifest) = &existing {
        if manifest.shim_target != target.name {
            return Err(format!(
                "project is packed for target '{}' ({}); refusing to pack '{}' over it. \
                 Targets never mix in one project.",
                manifest.shim_target, manifest.shim_version, target.name
            ));
        }
        let user_edited = manifest.user_edited || detect_user_edited(dst_path, manifest);
        if user_edited && !force {
            return Err(format!(
                "the existing shim package ({}) was modified after packing \
                 (user_edited). You own your copy: diff, merge, or delete the \
                 package yourself and re-run. --force overwrites, loudly.",
                manifest.shim_version
            ));
        }
        let available = semver_parts(&target.shim_version);
        let installed = semver_parts(&manifest.shim_version);
        match installed.cmp(&available) {
            std::cmp::Ordering::Greater => {
                return Err(format!(
                    "the project's shim ({}) is NEWER than this binary ships ({}). \
                     Refusing to downgrade it; update the engine binary.",
                    manifest.shim_version, target.shim_version
                ));
            }
            std::cmp::Ordering::Equal
                if files_hash_equal(dst_path, &files, &manifest.files) && !user_edited =>
            {
                println!(
                    "  shim is current ({}); {} domain(s), {} function(s). Nothing to write.",
                    manifest.shim_version,
                    order.len(),
                    total_fns
                );
                return Ok(());
            }
            _ => {
                println!(
                    "  updating shim: {} -> {}",
                    manifest.shim_version, target.shim_version
                );
            }
        }
        if user_edited {
            println!("  --force: overwriting a user-edited shim package");
        }
    }

    if target.direction == Direction::Inbound && !target.require_prefix.is_empty() {
        let shadow = dst_path.join(format!("{}.lua", target.require_prefix));
        if shadow.exists() {
            println!(
                "  warning: {}.lua at the project root shadows the packed package                  (require resolves the file before the directory). Delete the                  single-file shim to run the packed one.",
                target.require_prefix
            );
        }
    }

    if dry_run {
        return Ok(());
    }

    // Write the package tree (create dirs; overwrite only inside the
    // writable set). The default font lands only when absent. main.lua is
    // never written.
    for f in &files {
        write_file(&dst_path.join(&f.rel), &f.content)
            .map_err(|e| format!("writing '{}': {e}", f.rel))?;
    }
    let font_dst = dst_path.join("font.png");
    let mut dropped_font = false;
    if !font_dst.exists() {
        write_file(&font_dst, DEFAULT_FONT_PNG).map_err(|e| format!("writing font.png: {e}"))?;
        dropped_font = true;
    }

    // The manifest LAST: a crash mid-write leaves no manifest, so the next
    // run sees a fresh pack instead of a half-updated one.
    let manifest_json = serde_json::json!({
        "shim_target": target.name,
        "shim_version": target.shim_version,
        "compat_version": target.compat_version,
        "engine_verified": crate::core::version::DISPLAY,
        "packed_at": today(),
        "packed_command": command_line,
        "domains": order,
        "functions": counts.iter().map(|(k, v)| (k.clone(), *v as u64)).collect::<BTreeMap<String, u64>>(),
        "user_edited": false,
        "files": files.iter().map(|f| (f.rel.clone(), sha256_hex(&f.content))).collect::<BTreeMap<String, String>>(),
    });
    let manifest_bytes = serde_json::to_vec_pretty(&manifest_json)
        .map_err(|e| format!("serializing manifest: {e}"))?;
    write_file(&manifest_path(dst_path, &target), &manifest_bytes)
        .map_err(|e| format!("writing manifest: {e}"))?;

    if dropped_font {
        println!("  + font.png (bundled monogram) created; never overwritten");
    }
    println!("  next steps:");
    println!("    add these lines to the TOP of main.lua (in this order):");
    for l in &target.install_doc {
        println!("      {l}");
    }
    println!("    read syntax_conversion.md for the Lua 5.5 -> LuaJIT conversion steps");
    Ok(())
}

// ─── list ───────────────────────────────────────────────────────────────────

pub(crate) fn list() -> Result<(), String> {
    println!("registered shim targets:");
    for t in registered_targets() {
        let direction = match t.direction {
            Direction::Outbound => "outbound",
            Direction::Inbound => "inbound",
        };
        println!(
            "  {:<8} shim v{} (compat v{}) - {} - {}",
            t.name, t.shim_version, t.compat_version, direction, t.runtime
        );
        println!(
            "           domains: {}",
            t.domains
                .iter()
                .map(|(n, _)| n.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    Ok(())
}

// ─── small helpers ──────────────────────────────────────────────────────────

fn in_place(src: &Path, dst: &Path) -> bool {
    match (abs_lenient(src), abs_lenient(dst)) {
        (Some(s), Some(d)) => s == d,
        _ => false,
    }
}

fn dst_inside_src(src: &Path, dst: &Path) -> bool {
    match (abs_lenient(src), abs_lenient(dst)) {
        (Some(s), Some(d)) => d.starts_with(&s) && s != d,
        _ => false,
    }
}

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

fn write_file(dst: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(dst, bytes)
}

fn semver_parts(v: &str) -> Vec<u64> {
    v.split('.')
        .map(|p| p.parse::<u64>().unwrap_or(0))
        .collect()
}

fn files_hash_equal(
    dst: &Path,
    files: &[PackedFile],
    manifest_files: &BTreeMap<String, String>,
) -> bool {
    if manifest_files.len() != files.len() {
        return false;
    }
    for f in files {
        match manifest_files.get(&f.rel) {
            Some(hash) => {
                if fs::read(dst.join(&f.rel))
                    .map(|b| sha256_hex(&b) == *hash)
                    .unwrap_or(false)
                {
                    continue;
                }
                return false;
            }
            None => return false,
        }
    }
    true
}

fn today() -> String {
    // The engine already depends on `time` (export uses it); the formatting
    // feature is off, so the ISO date is hand-assembled. Kept stable within
    // a pack; determinism note in docs/0114 covers repacks.
    let d = time::OffsetDateTime::now_utc().date();
    format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())
}

#[cfg(test)]
mod tests;
