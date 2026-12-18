//! core/lua/vm.rs (v1.4)
//!
//! Lua VM factory shared by boot and the F5 hard reset, so both start from an
//! identically configured VM.
//!
//! Unsafe mode opens the full stdlib including `debug` (user logging,
//! traceback, third-party debuggers). Game scripts are trusted.
//!
//! GC: incremental on every flavor, with the engine's own pacing constants
//! (see `GC_PAUSE` / `GC_STEPMUL` below). A `0` for any param collapses the
//! heap-growth threshold / step work / step size and cripples the collector —
//! the session tests guard against that.
//!
//! On top of pacing, every frame runs the `HeapGuard` (bottom of this file):
//! a mode- and flavor-agnostic safety net that force-collects when the heap
//! sustains itself far above its recent low-water mark, whatever the cause
//! (a stalled collector, pathological allocation bursts, a misbehaving game).
//! Healthy games never see it fire; see the struct docs for the math.

use mlua::prelude::*;

// -- GC pacing constants -----------------------------------------------------
//
// Measured, not guessed: a frame-counted heap benchmark (220 particle tables
// per frame with ~150-frame lifetimes, HUD strings, rolling snapshot buffers)
// sampled `collectgarbage("count")` + RSS over 2400 frames showed Lua's stock
// defaults let the heap float far above the live set before a cycle runs:
//
//   pause=250 (5.5 default):  heap cycles ~10.5 MB <-> ~21.5 MB and drifts
//                             +10.6 MB over 2400 frames on the
//                             promotion-heavy workload
//   pause=120, stepmul=400:   heap flat at ~7.3 MB, drift +0.06 MB,
//                             CPU/frame within measurement noise of 250/200
//
// The same benchmark run under LOVE 2D 11.5 (LuaJIT, pause=200/stepmul=200
// stock) still drifts +11.3 MB on the same workload, so the tuned values put
// both Usagi flavors ahead of LOVE on heap growth. Games that want different
// pacing can retune at runtime with `collectgarbage("param", "pause", n)` /
// `collectgarbage("setpause", n)` (LuaJIT) — the constants are only the boot
// defaults. `GC_STEPSIZE` keeps Lua 5.5's stock 11200; LuaJIT has no
// equivalent knob.
//
// LuaJIT's pause semantics differ from 5.5's (threshold = estimate * pause%),
// so the flavors carry their own measured pair: lua55 120/400, luajit 110/500.
// Both measured flat (drift <= 0.5 MB, float <= 1.7 MB) with CPU parity vs
// the stock pacing.
#[cfg(not(feature = "luajit"))]
pub(crate) const GC_PAUSE: std::os::raw::c_int = 120;
#[cfg(not(feature = "luajit"))]
pub(crate) const GC_STEPMUL: std::os::raw::c_int = 400;
#[cfg(feature = "luajit")]
pub(crate) const GC_PAUSE: std::os::raw::c_int = 110;
#[cfg(feature = "luajit")]
pub(crate) const GC_STEPMUL: std::os::raw::c_int = 500;
pub(crate) const GC_STEPSIZE: std::os::raw::c_int = 11200;

pub(crate) fn new_lua() -> Lua {
    let lua = unsafe { Lua::unsafe_new() };
    #[cfg(not(feature = "luajit"))]
    lua.gc_inc(GC_PAUSE, GC_STEPMUL, GC_STEPSIZE);
    // LuaJIT exposes pause/stepmul (no step size); same tuned pair as the
    // benchmark above, applied at boot so both flavors start identically.
    #[cfg(feature = "luajit")]
    {
        lua.gc_set_pause(GC_PAUSE);
        lua.gc_set_step_multiplier(GC_STEPMUL);
    }
    // Android-only boot breadcrumb: the LuaJIT backend is a native (C + hand
    // written asm) engine, so a fault in VM creation never reaches the Rust
    // panic hook — it lands in `error.txt` via the signal logger instead.
    // This line brackets that window in logcat: a crash before "VM ready"
    // is inside LuaJIT/raylib init, after it is game boot.
    #[cfg(target_os = "android")]
    crate::msg::info!("boot: lua VM ready ({})", backend_name());
    lua
}

/// Compiled Lua backend: `"lua55"` or `"luajit"`. The mlua features are
/// mutually exclusive, so this is a compile-time fact. `run`/`dev --luajit`
/// validate against it; export uses it to pick a matching runtime template.
pub fn backend_name() -> &'static str {
    if cfg!(feature = "luajit") {
        "luajit"
    } else {
        "lua55"
    }
}

// -- Heap overshoot guard ----------------------------------------------------
//
// Pacing constants only shape how the collector works WHEN it runs. They
// cannot stop the two failure shapes that show up as "the heap doubled and
// never came back": a collector that stops making progress (stalled between
// cycles while a burst allocates far past the threshold) and float that
// climbs because the workload outgrew the tuning. Both look the same from
// outside: used_memory() sustains many multiples of what the game needs.
//
// The guard turns that observation into a guarantee: the heap may float
// freely while it stays within `GUARD_MULTIPLE` of its recent low-water
// mark, but a heap that runs `GUARD_MULTIPLE`x above the low-water for
// longer than one guard interval gets force-collected. The math is
// mode- and flavor-agnostic (incremental 5.5, generational 5.5, LuaJIT's
// estimate — all answer `used_memory()`), so it works everywhere the
// engine boots.
//
// Costs one `used_memory()` read per frame (an FFI call that the verbose
// sampler already pays once a second) and one branch; fires a full
// `collect` at most once per `GUARD_MIN_INTERVAL` frames. Measured on
// be-the-bullet (bullet-hell churn, 3-minute bot play): peak/low-water
// never exceeded ~2x in healthy runs, so `GUARD_MULTIPLE = 6` leaves ~3x
// of headroom above the worst healthy sawtooth — a wave-launch burst or a
// legitimate large-but-temporary build never trips it, while the runaway
// shapes fire within one interval and log what they saw.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum GuardAction {
    /// Heap is within bounds; keep sampling.
    None,
    /// Heap sustained far above the low-water mark; caller must run a full
    /// collect, then feed the post-collect heap back via `observe`.
    ForceCollect,
}

pub(crate) struct HeapGuard {
    /// Recent low-water mark of the Lua heap, KB. Proxy for the live set:
    /// the collector never shrinks the heap below it for long, so the
    /// minimum over time sits just above live. Starts at the boot heap.
    floor_kb: f64,
    /// Frames since the last forced collect (or since boot). Spacing keeps
    /// a persistently pathological game from spending more than one full
    /// collect per interval on the guard.
    frames_since_fire: u32,
    /// `return collectgarbage("isrunning")` compiled on the first tick and
    /// cached. Both flavors expose the option, and it is the one reading
    /// that reports a game-called `collectgarbage("stop")` — the deliberate
    /// opt-out the guard must respect. `None` until the first tick; a
    /// failed compile leaves the guard permissive (collect anyway).
    is_running: Option<mlua::Function>,
}

impl HeapGuard {
    /// Arms the guard at boot. `heap_kb` is the heap after `_init` ran,
    /// which is the first honest low-water sample the session has.
    pub(crate) fn new(heap_kb: f64) -> Self {
        Self {
            floor_kb: heap_kb,
            frames_since_fire: 0,
            is_running: None,
        }
    }

    /// One frame's decision from the current heap reading in KB. Pure
    /// state update + decision — no Lua involvement, so tests can drive it
    /// without a session.
    pub(crate) fn decide(&mut self, heap_kb: f64) -> GuardAction {
        self.frames_since_fire = self.frames_since_fire.saturating_add(1);
        // The floor decays upward very slowly (roughly doubles in 12
        // minutes of continuous play — see `GUARD_FLOOR_DRIFT`) so a live
        // set that legitimately outgrew the boot heap stops re-tripping
        // the interval; any dip below it snaps it straight back down.
        self.floor_kb *= 1.0 + GUARD_FLOOR_DRIFT;
        if heap_kb < self.floor_kb {
            self.floor_kb = heap_kb;
        }
        let limit_kb = (self.floor_kb * GUARD_MULTIPLE).max(GUARD_MIN_HEAP_KB);
        if self.frames_since_fire >= GUARD_MIN_INTERVAL && heap_kb >= limit_kb {
            self.frames_since_fire = 0;
            return GuardAction::ForceCollect;
        }
        GuardAction::None
    }

    /// Feeds the post-collect heap back in (KB). The heap right after a
    /// full collect is the closest thing to the true live set the guard
    /// ever sees, so it becomes the new floor.
    pub(crate) fn observe(&mut self, heap_kb: f64) {
        self.floor_kb = heap_kb;
        self.frames_since_fire = 0;
    }

    /// Clears VM-bound cached state after an F5 hard reset rebuilt the VM.
    ///
    /// `is_running` is compiled against whichever VM the first tick ran on,
    /// and mlua function values hold weak references to their VM: calling
    /// the stale probe after `reset_game` dropped the old state panics
    /// with "Lua instance is destroyed". The floor needs no reset — the
    /// fresh VM's heap sits far below it and snaps it down on the next
    /// tick (see the `floor_tracks_heap_drops` test).
    pub(crate) fn on_vm_reset(&mut self) {
        self.is_running = None;
    }

    /// Floor, for guard-test assertions. Not read by production code: the
    /// fire-time log line uses the field directly.
    #[cfg(test)]
    pub(crate) fn floor_kb(&self) -> f64 {
        self.floor_kb
    }

    /// Runs one guard tick against a live VM: skip entirely when the game
    /// stopped the collector on purpose (`collectgarbage("stop")` — a
    /// deliberate game decision the engine must not override), else decide
    /// and, on `ForceCollect`, collect and log the before/after heap.
    pub(crate) fn tick(&mut self, lua: &Lua) {
        if self.is_running.is_none() {
            self.is_running = lua
                .load("return collectgarbage('isrunning')")
                .set_name("=usagi/gc_guard_isrunning")
                .into_function()
                .ok();
        }
        let running = self
            .is_running
            .as_ref()
            .and_then(|f| f.call::<bool>(()).ok())
            .unwrap_or(true);
        if !running {
            return;
        }
        let heap_kb = (lua.used_memory() / 1024) as f64;
        if self.decide(heap_kb) == GuardAction::ForceCollect {
            // Capture what the decision was based on BEFORE observe()
            // overwrites the floor with the post-collect heap — the log
            // must describe the state that triggered the fire.
            let limit_kb = (self.floor_kb * GUARD_MULTIPLE).max(GUARD_MIN_HEAP_KB);
            let floor_kb = self.floor_kb;
            let _ = lua.gc_collect();
            let after_kb = (lua.used_memory() / 1024) as f64;
            self.observe(after_kb);
            crate::msg::info!(
                "gc-guard: lua heap {heap_kb} KB sustained above {limit_kb} KB \
                 (low-water {floor_kb} KB); forced full collect -> {after_kb} KB",
            );
        }
    }
}

/// How far above its recent low-water mark the heap may float before the
/// guard intervenes. Healthy sawtooth peaks measured <= ~2x; 6x leaves 3x
/// of headroom for bursts while still clamping every runaway shape within
/// one interval.
const GUARD_MULTIPLE: f64 = 6.0;

/// Absolute activation floor, KB. A heap this small is nothing regardless
/// of its ratio to live; the floor keeps micro-games' boot churn from
/// triggering collects.
const GUARD_MIN_HEAP_KB: f64 = 8192.0;

/// Minimum spacing between forced collects, in frames. One full collect
/// per 30 s at 60 Hz bounds the guard's worst-case cost no matter what the
/// game does.
const GUARD_MIN_INTERVAL: u32 = 1800;

/// Per-frame upward drift of the floor (fraction of itself). ~0.0000772
/// doubles the floor in about 12 minutes of continuous 60 fps play — slow
/// enough that ordinary slow live growth rides the drift, fast enough that
/// a permanently larger live set stops re-tripping the interval.
const GUARD_FLOOR_DRIFT: f64 = 1.0 / (60.0 * 60.0 * 12.0);

#[cfg(test)]
mod guard_tests {
    use super::*;

    /// 1800 healthy frames of the measured be-the-bullet sawtooth (heap
    /// floats 1.2x-2.0x the live set around a ~4 MB low-water): the guard
    /// must stay silent for the whole run.
    #[test]
    fn healthy_sawtooth_never_fires() {
        let mut g = HeapGuard::new(4000.0);
        for f in 0..1800u32 {
            // Sawtooth: 4.0 -> 8.0 MB, drop, repeat.
            let heap_kb = 4000.0 + 4000.0 * ((f % 600) as f64 / 600.0);
            assert_eq!(
                g.decide(heap_kb),
                GuardAction::None,
                "fired at frame {f} heap {heap_kb} KB"
            );
        }
    }

    /// The reported runaway shape: heap sustains ~16x the live set. The
    /// guard must fire exactly once per interval, not per frame.
    #[test]
    fn runaway_heap_fires_once_per_interval() {
        let mut g = HeapGuard::new(7000.0);
        for f in 0..GUARD_MIN_INTERVAL - 1 {
            assert_eq!(g.decide(115_000.0), GuardAction::None, "early fire at {f}");
        }
        assert_eq!(
            g.decide(115_000.0),
            GuardAction::ForceCollect,
            "must fire at the interval boundary"
        );
        // Right after firing, the same reading must NOT re-fire.
        assert_eq!(g.decide(115_000.0), GuardAction::None);
        // And the next interval fires again if the float is still there.
        // (The decide above is frame 1 of the new interval; this loop
        // covers frames 2..1799, so the explicit call below is 1800.)
        for _ in 0..GUARD_MIN_INTERVAL - 2 {
            g.decide(115_000.0);
        }
        assert_eq!(g.decide(115_000.0), GuardAction::ForceCollect);
    }

    /// observe() after a collect resets to the post-collect heap: the
    /// runaway float is gone and the floor tracks the true live set.
    #[test]
    fn observe_resets_floor_to_live_set() {
        let mut g = HeapGuard::new(7000.0);
        for _ in 0..GUARD_MIN_INTERVAL - 1 {
            g.decide(115_000.0);
        }
        assert_eq!(g.decide(115_000.0), GuardAction::ForceCollect);
        // Full collect brought the heap back to the 7 MB live set.
        g.observe(7000.0);
        for f in 0..1800u32 {
            assert_eq!(
                g.decide(7000.0 + 700.0 * ((f % 300) as f64 / 300.0)),
                GuardAction::None,
                "fired on the healthy post-collect sawtooth at frame {f}"
            );
        }
    }

    /// A heap below the absolute activation floor never fires, no matter
    /// its ratio to a tiny live set.
    #[test]
    fn absolute_floor_blocks_micro_games() {
        let mut g = HeapGuard::new(300.0);
        for _ in 0..GUARD_MIN_INTERVAL * 2 {
            assert_eq!(
                g.decide(GUARD_MIN_HEAP_KB - 1.0),
                GuardAction::None,
                "fired below the absolute floor"
            );
        }
    }

    /// A live set that legitimately outgrows the boot heap must not keep
    /// re-tripping the guard forever: the floor drifts up until the heap
    /// sits inside the band again.
    #[test]
    fn live_set_growth_settles_via_floor_drift() {
        let mut g = HeapGuard::new(4000.0);
        // Live grew 10x while the game was in the menu. First interval:
        // fires (the boot-era floor is stale).
        for _ in 0..GUARD_MIN_INTERVAL - 1 {
            g.decide(45_000.0);
        }
        assert_eq!(g.decide(45_000.0), GuardAction::ForceCollect);
        g.observe(44_000.0);
        // Now the heap rides just above the real live set: silent.
        for f in 0..3600u32 {
            assert_eq!(
                g.decide(44_000.0 + 2000.0 * ((f % 600) as f64 / 600.0)),
                GuardAction::None,
                "re-fired on the settled live set at frame {f}"
            );
        }
    }

    /// The floor must never exceed the current heap: a heap that drops
    /// hard (F5 reset, level unload) snaps the floor down with it.
    #[test]
    fn floor_tracks_heap_drops() {
        let mut g = HeapGuard::new(50_000.0);
        g.decide(5_000.0);
        assert!(
            g.floor_kb() <= 5_000.0,
            "floor {} must snap down with the heap",
            g.floor_kb()
        );
    }

    /// F5 rebuilds the VM. mlua function values hold weak references to
    /// their VM, so the guard's cached `is_running` probe panics on its
    /// next call once `reset_game` dropped the boot VM ("Lua instance is
    /// destroyed"). `on_vm_reset` must clear the cache so the next tick
    /// recompiles the probe against the new VM and keeps guarding.
    #[test]
    fn vm_reset_recompiles_the_probe_on_the_new_vm() {
        let old = Lua::new();
        let mut g = HeapGuard::new(100.0);
        g.tick(&old); // compiles + caches the probe on the boot VM
        let new = Lua::new();
        drop(old); // F5: the boot VM is gone
        g.on_vm_reset();
        g.tick(&new); // must recompile against `new`, not panic
    }

    /// Documents the hazard `on_vm_reset` exists for: a probe left over
    /// from a dropped VM panics on its next call (mlua holds weak refs
    /// from function values to the VM, so the drop destroys the state
    /// under them). If a future mlua keeps the state alive behind
    /// function values, this stops panicking — delete it and rely on the
    /// recompile test above, which covers the safe path either way.
    #[test]
    #[should_panic(expected = "Lua instance is destroyed")]
    fn stale_probe_from_a_dropped_vm_panics() {
        let old = Lua::new();
        let mut g = HeapGuard::new(100.0);
        g.tick(&old);
        let probe = g.is_running.clone().expect("probe cached on first tick");
        drop(old);
        let _ = probe.call::<bool>(());
    }
}
