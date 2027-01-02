# 0125 · The 1.99 CI Hygiene: fmt + clippy on rustc 1.99

Status: Active · Ships in v3.3.11 · Series `3_3_11`

Companion docs: `0123-bake-android-lag.md` and `0124-touch-overlay-cells.md`
(the 3_3_10 field notes whose code this note cleans up).

## The field report

The 3_3_10 series applied cleanly and `cargo build` + `cargo test` were
green — but `cargo fmt --check` and `cargo clippy --all-targets -- -D
warnings` failed on the reporter's toolchain (rustc 1.99.0, rustfmt
1.10.0-stable, clippy 0.1.99), which is the toolchain CI pins via
`dtolnay/rust-toolchain@stable`. Four rustfmt diffs and four clippy
errors, all in 3_3_10 code:

- `vb.rs:334` — the flush-time modelview row wrapped after `mv.m10`;
  1.99's 100-col budget fits `mv.m11` on the first line.
- `input/mod.rs:39` — the `#[cfg(test)]` re-export tree collapsed to one
  line.
- `input/tests/touch_overlay.rs:80` — the phone-shape cell `assert!`
  wrapped its message onto its own lines.
- `session/lifecycle.rs:322` — the honest-vsync `set_target_fps` ternary
  grew past the one-liner budget.
- `vb.rs:22-24` — clippy `doc_lazy_continuation`: the module doc's
  flush-point list ran straight into the painter-order paragraph, so the
  paragraph parsed as lazy continuation of the last list item.
- `vb.rs:389` — clippy `collapsible_if`: `flush_pending`'s
  `if let Some(st)` + `if st.quads > 0` is one edition-2024 let-chain.

## Root cause

The 3_3_10 series was verified with build + tests but the fmt/clippy half
of the `ok` recipe ran against an older local toolchain, not the CI
pinned one. rustfmt and clippy are versioned tools: their output moves
with the compiler release, so "green" is only meaningful per toolchain.

## The fix

Formatting-only, statement-for-statement: the doc paragraphs get blank
`//!` separators, `flush_pending` collapses to
`if let Some(st) = st.as_mut() && st.quads > 0`, and rustfmt re-wraps the
four sites it names. No order, no logic, no safety comment moved — the
0123 pixel-hash identity contract does not budge (the quads still append
into the same window and flush at the same barriers).

## Verified

Same toolchain as CI (rustc 1.99.0): `cargo fmt --check` clean,
`cargo clippy --all-targets -- -D warnings` clean on both flavors, 948
tests green (lua55) and 949 (luajit), `cargo build --release` green on
both flavors.

## Intentionally not changed

- The pre-existing `crate::features::console` import in
  `src/core/api/usagi_console.rs` (from 0116) — CI does not run the
  justfile `layers` recipe and re-layering console is a 0116 decision,
  not a hygiene one.
- The `SOLA_WEB_PTHREADS` / wasm config blocks — untouched, they are not
  part of any check CI runs.
