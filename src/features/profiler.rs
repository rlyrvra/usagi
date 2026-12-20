//! features/profiler.rs (v1.0)
//!
//! The profiler overlay (docs/0003 P2.9): the second stop on the `~` cycle
//! (off -> FPS -> profiler -> off). Reads the session's ProfilerSnapshot
//! (section times, drained emit counters, the rolling summary, fixed-step
//! readouts, Lua heap) - no second sampling path, the diag::Sampler state IS
//! the data. Drawn in game pixels after `_draw`, inside the RT (captures see
//! it - they already see the FPS counter; the dev capture policy is
//! unchanged). GPU timing is explicitly out (GL timer queries would cost a
//! sync per read - the recorded rejection).

use crate::core::diag::ProfilerSnapshot;
use sola_raylib::prelude::*;

/// Draws the profiler panel: three section ms + p50/p99 from the rolling
/// summary, the emit counters, fixed-step readouts when set, heap KB.
pub fn draw<D: RaylibDraw>(
    d: &mut D,
    snap: &ProfilerSnapshot,
    summary: &crate::core::diag::Summary,
    font: &Font,
    fps: u32,
) {
    let line_h = crate::core::assets::font::MONOGRAM_SIZE as f32;
    let x = 4.0;
    let mut y = 4.0;
    let label = Color::new(200, 205, 210, 255);
    let value = Color::new(120, 220, 140, 255);
    let line = |d: &mut D, text: String, y: &mut f32, c: Color| {
        d.draw_text_ex(font, &text, Vector2::new(x, *y), line_h, 0.0, c);
        *y += line_h;
    };
    line(d, format!("fps {fps}"), &mut y, value);
    line(
        d,
        format!(
            "upd {:+.2}ms  draw {:+.2}ms  blit {:+.2}ms",
            snap.update_ms, snap.draw_ms, snap.blit_ms
        ),
        &mut y,
        label,
    );
    line(
        d,
        format!(
            "1s: avg {:+.2}  p50 {:+.2}  p99 {:+.2}  max {:+.2}  over {}",
            summary.avg_ms, summary.p50_ms, summary.p99_ms, summary.max_ms, summary.over_budget
        ),
        &mut y,
        label,
    );
    line(
        d,
        format!(
            "draws {}  batches {}  gpu {} ",
            snap.draw_calls, snap.batches, snap.gpu_dispatches
        ),
        &mut y,
        label,
    );
    if snap.fixed_steps > 0 {
        line(
            d,
            format!(
                "fixed {} steps  acc {:.2}",
                snap.fixed_steps, snap.fixed_acc
            ),
            &mut y,
            label,
        );
    }
    line(
        d,
        format!("lua heap {} KB", snap.lua_heap_kb),
        &mut y,
        label,
    );
}
