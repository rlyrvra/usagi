//! core/diag.rs (v2.3)
//!
//! Verbose-mode diagnostics, active when `USAGI_VERBOSE=1` or while the
//! profiler overlay is on (P2.9: sampling follows the overlay, not just the
//! env var). Two surfaces: a one-shot startup snapshot logged after session
//! init, and a per-second frame budget + Lua heap summary driven from the
//! frame loop.
//!
//! The profiler overlay (P2.9) reads three things from here: the rolling
//! summary the flush computes (`last_summary`), the per-frame section times
//! the frame loop writes directly (`sections`), and the emit counters the gfx
//! layer increments through the atomic helpers at the bottom (drained per
//! frame by the session). GPU timing is explicitly out: GL timer queries
//! would cost a sync per read - the recorded rejection.
//!
//! The summary exists to catch regressions where everything still runs but
//! slower: avg / p50 / p99 / max plus an over-budget count separates a spike
//! from steady pressure.
//!
//! All output goes through `msg::dbg!`, which short-circuits before
//! `format_args!`, so the sampler's hot path is a vec push and an elapsed check.

use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Emit counters the gfx layer increments (one choke point each: `with_draw`
/// counts Lua draw primitives, the vb flush counts batches, the gpu dispatch
/// site counts compute dispatches). The session drains them once per frame
/// into `ProfilerSnapshot`; the atomics keep the gfx closures allocation-free.
static DRAW_CALLS: AtomicU32 = AtomicU32::new(0);
static VB_BATCHES: AtomicU32 = AtomicU32::new(0);
static GPU_DISPATCHES: AtomicU32 = AtomicU32::new(0);
static TEXTURE_BINDS: AtomicU32 = AtomicU32::new(0);
static LAST_TEX_ID: AtomicI64 = AtomicI64::new(-1);

pub fn count_draw_call() {
    DRAW_CALLS.fetch_add(1, Ordering::Relaxed);
}

/// Counts a texture BIND: the sampled texture differs from the previous
/// sprite emit (the driver-visible state change the named-image atlas
/// collapses). The sprite emit sites call this once per batch.
pub fn count_texture_bind(tex_id: u32) {
    let prev = LAST_TEX_ID.swap(tex_id as i64, Ordering::Relaxed);
    if prev != tex_id as i64 {
        TEXTURE_BINDS.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn reset_texture_bind_window() {
    LAST_TEX_ID.store(-1, Ordering::Relaxed);
}

pub fn count_vb_batch() {
    VB_BATCHES.fetch_add(1, Ordering::Relaxed);
}

pub fn count_gpu_dispatch() {
    GPU_DISPATCHES.fetch_add(1, Ordering::Relaxed);
}

/// One frame's section timing (update / draw / blit+overlay) plus the drained
/// counters. Written by the frame loop each frame, read by the overlay draw.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProfilerSnapshot {
    pub update_ms: f32,
    pub draw_ms: f32,
    pub blit_ms: f32,
    pub draw_calls: u32,
    pub batches: u32,
    pub gpu_dispatches: u32,
    pub texture_binds: u32,
    /// Fixed-step readouts (P2.11 interaction): steps run this frame and the
    /// leftover accumulator fraction; both meaningless when unset.
    pub fixed_steps: u32,
    pub fixed_acc: f32,
    pub lua_heap_kb: u32,
}

/// The rolling summary the flush computes, kept for the overlay between
/// flushes (the overlay shows the last full second, like the log line).
#[derive(Debug, Clone, Copy, Default)]
pub struct Summary {
    pub avg_ms: f32,
    pub p50_ms: f32,
    pub p99_ms: f32,
    pub max_ms: f32,
    pub over_budget: u32,
    pub frames: u32,
    pub heap_kb: u32,
    /// Per-frame averages across the summary window (P2.9 counters).
    pub draw_calls: u64,
    pub batches: u64,
    pub texture_binds: u64,
}

/// Frame budget for 60 FPS, in milliseconds. Frames exceeding this are
/// counted toward the per-second over-budget tally.
const FRAME_BUDGET_MS: f32 = 16.7;

/// How often to flush the rolling frame-time summary to the log. Long
/// enough to read in a terminal, short enough that a regression caught
/// during a 30-second test session produces ~30 data points.
const FLUSH_INTERVAL: Duration = Duration::from_secs(1);

/// Per-second frame-time + Lua-heap summary. Pushes a sample every
/// frame; emits a log line once `FLUSH_INTERVAL` elapses.
///
/// Enabled is captured at construction. Verbose mode is intended to be
/// a launch-time decision (env var), so we don't pay the env lookup on
/// every `record` call.
pub struct Sampler {
    enabled: bool,
    frames_ms: Vec<f32>,
    last_flush: Instant,
    /// Window sums of the gfx emit counters (see `note_counters`), so the
    /// per-second line reports per-frame draw calls/batches — a draw-call
    /// explosion (the named-image kind) is visible from the log alone.
    draw_calls: u64,
    batches: u64,
    texture_binds: u64,
    /// The last flush's numbers, for the profiler overlay. Zeroed until the
    /// first flush.
    pub last_summary: Summary,
}

impl Sampler {
    pub fn new() -> Self {
        Self {
            enabled: crate::msg::dbg_enabled(),
            // Sized for a 1-second window at 120 FPS so the common case
            // never reallocates. Worst case (a stalled 1 FPS game)
            // grows the vec a handful of times and is irrelevant.
            frames_ms: Vec::with_capacity(120),
            last_flush: Instant::now(),
            draw_calls: 0,
            batches: 0,
            texture_binds: 0,
            last_summary: Summary::default(),
        }
    }

    /// The overlay can turn sampling on without the env var (P2.9: one
    /// flag). Verbose-mode stays sticky; the overlay only ever widens.
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = self.enabled || on;
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Accumulate one frame's gfx emit counters into the summary window.
    /// Cheap when sampling is off (the enabled short-circuit in `record`
    /// covers the common case; this mirrors it).
    pub fn note_counters(&mut self, draw_calls: u32, batches: u32, texture_binds: u32) {
        if !self.enabled {
            return;
        }
        self.draw_calls += draw_calls as u64;
        self.batches += batches as u64;
        self.texture_binds += texture_binds as u64;
    }

    /// Record one frame's wall-clock time. Cheap when sampling is off
    /// (`enabled` short-circuit); otherwise it pushes and maybe
    /// flushes. The `lua` handle is taken instead of a pre-fetched
    /// `used_memory()` value so that the mlua lock + userdata read are
    /// skipped entirely on the off path. Only the once-a-second flush
    /// actually consults it.
    pub fn record(&mut self, dt_seconds: f32, lua: &mlua::Lua) {
        if !self.enabled {
            return;
        }
        self.frames_ms.push(dt_seconds * 1000.0);
        if self.last_flush.elapsed() >= FLUSH_INTERVAL {
            self.flush(lua.used_memory());
        }
    }

    fn flush(&mut self, lua_heap_bytes: usize) {
        if self.frames_ms.is_empty() {
            self.last_flush = Instant::now();
            return;
        }
        // Copy + sort for percentiles. With ~60-120 entries this is
        // microseconds; not worth a heap-based selection algorithm.
        let mut sorted = self.frames_ms.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let n = sorted.len();
        let avg = sorted.iter().sum::<f32>() / n as f32;
        let p50 = sorted[n / 2];
        let p99 = sorted[((n * 99) / 100).min(n - 1)];
        let max = sorted[n - 1];
        let over_budget = self
            .frames_ms
            .iter()
            .filter(|&&t| t > FRAME_BUDGET_MS)
            .count();
        let heap_kb = (lua_heap_bytes / 1024) as u32;
        let dc = if n > 0 { self.draw_calls / n as u64 } else { 0 };
        let bt = if n > 0 { self.batches / n as u64 } else { 0 };
        let tb = if n > 0 {
            self.texture_binds / n as u64
        } else {
            0
        };
        crate::msg::dbg!(
            "frame avg {avg:.2}ms (p50 {p50:.2} / p99 {p99:.2} / max {max:.2}); over-budget {over_budget}/{n}; draws {dc}/frame (batches {bt}, binds {tb}); lua heap {heap_kb} KB"
        );
        self.last_summary = Summary {
            avg_ms: avg,
            p50_ms: p50,
            p99_ms: p99,
            max_ms: max,
            over_budget: over_budget as u32,
            frames: n as u32,
            heap_kb,
            draw_calls: dc,
            batches: bt,
            texture_binds: tb,
        };
        self.frames_ms.clear();
        self.draw_calls = 0;
        self.batches = 0;
        self.texture_binds = 0;
        self.last_flush = Instant::now();
    }

    /// Drains the gfx emit counters into a snapshot (P2.9). The section
    /// times and fixed-step readouts are set by the caller.
    pub fn drain_counters(&self) -> (u32, u32, u32, u32) {
        (
            DRAW_CALLS.swap(0, Ordering::Relaxed),
            VB_BATCHES.swap(0, Ordering::Relaxed),
            GPU_DISPATCHES.swap(0, Ordering::Relaxed),
            TEXTURE_BINDS.swap(0, Ordering::Relaxed),
        )
    }
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

/// One-shot environment snapshot emitted at startup when verbose is
/// on. Fields are kept narrow on purpose: each entry should help
/// reproduce a bug report or rule out a configuration as the cause.
/// raylib's own init chatter covers GL/audio details.
pub struct StartupSnapshot<'a> {
    pub build_profile: &'static str,
    pub platform: &'a str,
    pub gc_pause: i32,
    pub gc_stepmul: i32,
    pub gc_stepsize: i32,
    pub game_w: f32,
    pub game_h: f32,
    pub pixel_perfect: crate::config::PixelPerfect,
    pub sprite_size: i32,
    pub pause_menu: bool,
    pub palette_custom: bool,
    pub font_custom: bool,
    pub script_name: &'a str,
    pub lua_heap_bytes: usize,
}

impl StartupSnapshot<'_> {
    /// Compile-time profile string. Helps catch "user accidentally ran
    /// a debug build and is reporting perf numbers" cases.
    pub fn build_profile() -> &'static str {
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
    }

    pub fn emit(&self) {
        if !crate::msg::dbg_enabled() {
            return;
        }
        let palette = if self.palette_custom {
            "custom"
        } else {
            "pico-8"
        };
        let font = if self.font_custom {
            "custom"
        } else {
            "bundled"
        };
        let pixel_perfect = format!("{:?}", self.pixel_perfect).to_lowercase();
        let pause_menu = if self.pause_menu { "on" } else { "off" };
        let heap_kb = self.lua_heap_bytes / 1024;
        crate::msg::dbg!("-- startup snapshot --");
        crate::msg::dbg!(
            "build {profile} on {platform} ({backend})",
            profile = self.build_profile,
            platform = self.platform,
            backend = crate::core::lua::backend_name(),
        );
        crate::msg::dbg!(
            "gc inc pause={pause} stepmul={stepmul} stepsize={stepsize}",
            pause = self.gc_pause,
            stepmul = self.gc_stepmul,
            stepsize = self.gc_stepsize
        );
        crate::msg::dbg!(
            "resolution {w}x{h} pixel-perfect={pp} sprite-size={sz}",
            w = self.game_w as i32,
            h = self.game_h as i32,
            pp = pixel_perfect,
            sz = self.sprite_size
        );
        crate::msg::dbg!(
            "pause-menu={pm} palette={pal} font={font}",
            pm = pause_menu,
            pal = palette,
            font = font
        );
        crate::msg::dbg!(
            "script={script} lua-heap-after-init={kb} KB",
            script = self.script_name,
            kb = heap_kb
        );
        crate::msg::dbg!("-- end startup snapshot --");
    }
}
