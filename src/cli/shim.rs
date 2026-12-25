//! cli/shim.rs (v3.0.0, P1 of the docs/0114 migration)
//!
//! The shim-package feature. P1 lands the canonical package surface
//! (`examples/shims/loveify/{init,core}.lua` + `domains/*.lua`) and its
//! oracle tests: the v2.18 monolith at `legacy/usagi_shim_v2.18.lua` stays
//! the behavior baseline, and the split package must mirror its global
//! surface exactly. P3 lands the builder (`usagi shim <target> <src> [dst]`);
//! P5 flips `usagi loveify` onto it.
//!
//! Invariants (docs/0114):
//! - Packed files are byte-identical to canonical files. No generation, no
//!   dead-code stripping inside a module — the ONE packer-written line is
//!   `local PACKED_ORDER = ...` in core.lua.
//! - The include-bake contract holds: canonical sources live under
//!   `examples/shims/` and bake in on build.
//! - The shared registry environment (init.lua) is how the monolith's
//!   cross-section file-locals keep their semantics: top-level assignments
//!   land in the registry, bare references resolve through it with a _G
//!   fallback.

#[cfg(test)]
mod tests;
