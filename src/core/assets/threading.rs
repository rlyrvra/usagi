//! core/assets/threading.rs (v1.0) — capability-gated parallel asset decode.
//!
//! Boot decodes every PNG on the main thread today: the sheet, each named
//! image, the palette, the font atlas — all sequential, all on the one
//! thread that also has to reach the first frame. With emscripten pthreads
//! enabled (`-sUSE_PTHREADS=1` + SharedArrayBuffer, see `.cargo/config.toml`)
//! the decodes can run on the pre-spawned worker pool instead, and the wall
//! clock cost of a multi-image game's boot drops to roughly the largest
//! single decode. Lua, raylib's GL context, and the frame loop stay strictly
//! on the main thread — threading the interpreter or the renderer is a
//! different tier of work entirely (see README_DEV.md, Web notes).
//!
//! Capability, not assumption: a pthreads-linked wasm still cannot spawn
//! workers when the browser lacks SharedArrayBuffer (old browsers, itch
//! embeds without the COOP/COEP opt-in, the itch desktop app). Every spawn
//! is gated behind [`thread_cap`], which consults
//! `emscripten_has_threading_support()` on web — it reports whether the
//! runtime can actually create threads, not how many cores the machine has.
//! Below two threads the helpers run jobs inline, in order: the sequential
//! fallback is the exact pre-pthreads code path, so a no-SAB browser boots
//! identically to today, just without the parallel win.
//!
//! Workers only ever run pure-CPU decode (`LoadImageFromMemory` — stb, no
//! GL) and pure-Rust CPU work. GPU upload stays on the main thread; see
//! `sprite/mod.rs` for the split.

#[cfg(target_os = "emscripten")]
unsafe extern "C" {
    /// emscripten.h. `true` when the runtime can create pthread workers —
    /// a `USE_PTHREADS` build without SharedArrayBuffer reports `false`,
    /// and any spawn attempt would abort the wasm, so this gate is
    /// load-bearing for the fallback.
    fn emscripten_has_threading_support() -> bool;
}

/// How many decode workers may run concurrently: `1` means "no threads",
/// where every helper below degrades to inline sequential execution.
pub(crate) fn thread_cap() -> usize {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    // `available_parallelism` reports hardware cores; only the emscripten
    // capability probe knows whether this build may actually spawn workers
    // (SharedArrayBuffer present). Without it, one thread: the sequential
    // path.
    #[cfg(target_os = "emscripten")]
    let cores = if unsafe { emscripten_has_threading_support() } {
        cores
    } else {
        1
    };
    cores
}

/// Runs independent CPU-bound jobs across up to `thread_cap()` workers and
/// returns the results in completion order (each result carries its own
/// key; the sprite library pairs stems, the order never matters).
///
/// With one worker's worth of capability — native single-core, or a web
/// browser without SharedArrayBuffer — every job runs inline in input
/// order, which is the exact pre-pthreads behavior.
///
/// Panics propagate: a panicking job aborts the scope, which is correct —
/// decode failures are `Err` values, panics mean the engine is broken.
pub(crate) fn decode_parallel<T, F>(jobs: Vec<F>) -> Vec<T>
where
    T: Send,
    F: FnOnce() -> T + Send,
{
    let workers = thread_cap().min(jobs.len());
    if workers < 2 {
        return jobs.into_iter().map(|job| job()).collect();
    }

    let queue: std::sync::Mutex<std::collections::VecDeque<F>> = std::sync::Mutex::new(jobs.into());
    let results: std::sync::Mutex<Vec<T>> = std::sync::Mutex::new(Vec::with_capacity(workers));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    // Claim a job under the lock, decode outside it: the mutex
                    // guards only the queue handoff, never the decode itself.
                    let job = queue
                        .lock()
                        .expect("decode queue lock poisoned")
                        .pop_front();
                    match job {
                        Some(job) => {
                            let out = job();
                            results
                                .lock()
                                .expect("decode results lock poisoned")
                                .push(out);
                        }
                        None => break,
                    }
                }
            });
        }
    });
    results.into_inner().expect("decode results lock poisoned")
}

#[cfg(test)]
mod tests {
    use super::{decode_parallel, thread_cap};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn sequential_fallback_preserves_order() {
        // Force the sequential path by submitting a single job: one job
        // always runs inline regardless of core count.
        let out = decode_parallel(vec![|| 41 + 1]);
        assert_eq!(out, vec![42]);
    }

    #[test]
    fn every_job_runs_exactly_once() {
        let runs = AtomicUsize::new(0);
        let jobs: Vec<_> = (0..64)
            .map(|i| {
                let runs = &runs;
                move || {
                    runs.fetch_add(1, Ordering::SeqCst);
                    i * 2
                }
            })
            .collect();
        let mut out = decode_parallel(jobs);
        out.sort_unstable();
        let expected: Vec<usize> = (0..64).map(|i| i * 2).collect();
        assert_eq!(out, expected);
        assert_eq!(runs.load(Ordering::SeqCst), 64);
        assert!(thread_cap() >= 1);
    }
}
