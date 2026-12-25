//! cli/loveify.rs (v3.2.0)
//!
//! `usagi loveify <src> [dst]` — the historical name of the love2d shim
//! target pack. P5 of the docs/0114 migration (the alias flip): this is
//! now thin delegation to `crate::cli::shim::pack("love2d", ...)`.
//!
//! The invasive v2.1 port path is retired: no project copy, no compound-
//! assignment rewrite, no monolith drop, no `require "usagi_shim"`
//! prepend to main.lua. The pack is non-invasive (game files are
//! read-only to the packer), tree-shaken (only the shim functions the
//! project calls, plus the always-required core), idempotent (re-runs
//! are the guarded update path), and self-teaching (`syntax_conversion.md`
//! ships with every pack). The name and the positionals survive so the
//! README workflow and muscle memory keep working; `dst` is now optional
//! because the default destination is the project itself.
//!
//! The v2.18 monolith remains at `legacy/usagi_shim_v2.18.lua` as the
//! behavior oracle (0114 P1) and stays compile-checked by tests; it is no
//! longer shipped by any command.

pub fn run(src: &str, dst: Option<&str>) -> Result<(), String> {
    let command_line = match dst {
        Some(d) => format!("usagi loveify {src} {d}"),
        None => format!("usagi loveify {src}"),
    };
    crate::cli::shim::pack("love2d", src, dst, false, false, &command_line)
}

#[cfg(test)]
mod tests;
