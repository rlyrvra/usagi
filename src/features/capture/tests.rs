//! features/capture/tests.rs (v2.0)
//!
//! Palette build, filename allocation, and ring timing. GPU readback is stubbed
//! by `push_synthetic_frame`, which drives the same `tick_timing` the real
//! `capture` uses. 10 tests.

use super::*;

#[test]
fn exact_palette_round_trips_low_color_frame() {
    let rgb = vec![10, 20, 30, 200, 100, 50, 10, 20, 30, 200, 100, 50];
    let (indexed, palette) = build_palette_exact(&rgb).expect("two colors fit in 256");
    assert_eq!(indexed, vec![0, 1, 0, 1]);
    assert_eq!(palette, vec![10, 20, 30, 200, 100, 50]);
}

#[test]
fn exact_palette_returns_none_when_over_256_colors() {
    let mut rgb: Vec<u8> = Vec::with_capacity(257 * 3);
    for i in 0..257u32 {
        rgb.push((i & 0xFF) as u8);
        rgb.push(((i >> 8) & 0xFF) as u8);
        rgb.push(((i ^ 0xA5) & 0xFF) as u8);
    }
    assert!(build_palette_exact(&rgb).is_none());
}

#[test]
fn quantized_palette_fits_in_256_for_high_color_frame() {
    let mut rgb: Vec<u8> = Vec::with_capacity(16 * 16 * 3);
    for i in 0..(16 * 16) {
        rgb.push((i * 3) as u8);
        rgb.push((i * 5) as u8);
        rgb.push((i * 7) as u8);
    }
    let (indexed, palette) = build_palette_quantized(16, 16, &rgb);
    assert_eq!(indexed.len(), 16 * 16);
    assert!(palette.len() <= 256 * 3, "got {} bytes", palette.len());
}

#[test]
fn next_capture_path_creates_dir_and_uses_prefix() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("captures");
    let path = next_capture_path(&dest, "snake", "gif").unwrap();
    assert!(dest.exists(), "dest dir should be created");
    assert_eq!(
        path.extension().and_then(|s: &std::ffi::OsStr| s.to_str()),
        Some("gif")
    );
    let stem = path.file_stem().unwrap().to_str().unwrap();
    assert!(stem.starts_with("snake-"), "got: {stem}");
}

#[test]
fn next_capture_path_honors_extension_arg() {
    let tmp = tempfile::tempdir().unwrap();
    let png = next_capture_path(tmp.path(), "usagi", "png").unwrap();
    assert_eq!(
        png.extension().and_then(|s: &std::ffi::OsStr| s.to_str()),
        Some("png")
    );
}

#[test]
fn next_capture_path_avoids_collision_with_suffix() {
    let tmp = tempfile::tempdir().unwrap();
    let first = next_capture_path(tmp.path(), "usagi", "gif").unwrap();
    std::fs::write(&first, b"").unwrap();
    let second = next_capture_path(tmp.path(), "usagi", "gif").unwrap();
    assert_ne!(first, second, "should not return the same path twice");
}

/// Mirrors `capture`'s bookkeeping with a zeroed RGB buffer instead of a GPU
/// readback, so eviction and timing are exercisable headless.
fn push_synthetic_frame(rec: &mut Recorder, dt: f32, w: u16, h: u16, g: f32) -> Option<u16> {
    let delay_cs = tick_timing(&mut rec.accumulated_dt, dt)?;
    rec.width = w;
    rec.height = h;
    rec.gif_length = g;
    rec.frames.push_back(CapturedFrame {
        rgb: Arc::from(vec![0u8; w as usize * h as usize * 3].into_boxed_slice()),
        delay_cs,
    });
    rec.total_seconds += delay_cs as f32 / 100.0;
    while rec.total_seconds > rec.gif_length {
        match rec.frames.pop_front() {
            Some(front) => rec.total_seconds -= front.delay_cs as f32 / 100.0,
            None => {
                rec.total_seconds = 0.0;
                break;
            }
        }
    }
    Some(delay_cs)
}

#[test]
fn sub_floor_dts_coalesce_into_one_kept_frame() {
    let mut rec = Recorder::new(5.0);
    let dt = 1.0 / 60.0;
    assert_eq!(push_synthetic_frame(&mut rec, dt, 8, 8, 5.0), None);
    let kept = push_synthetic_frame(&mut rec, dt, 8, 8, 5.0);
    assert_eq!(kept, Some(3));
    assert_eq!(rec.frames.len(), 1);
}

#[test]
fn long_dt_is_kept_as_is_above_the_floor() {
    let mut rec = Recorder::new(5.0);
    let kept = push_synthetic_frame(&mut rec, 0.1, 8, 8, 5.0);
    assert_eq!(kept, Some(10));
    assert_eq!(rec.frames.len(), 1);
}

#[test]
fn ring_evicts_oldest_once_total_exceeds_buffer_seconds() {
    let mut rec = Recorder::new(5.0);
    for _ in 0..60 {
        push_synthetic_frame(&mut rec, 0.1, 8, 8, 5.0);
    }
    assert!(
        rec.total_seconds <= rec.gif_length + 0.01,
        "ring should keep total ~5s, got {}",
        rec.total_seconds
    );
    assert!(rec.frames.len() <= 50);
}

#[test]
fn carry_remainder_keeps_average_close_to_real_time() {
    let mut rec = Recorder::new(5.0);
    let dt = 1.0 / 60.0;
    let mut total_kept_cs: u32 = 0;
    let frame_count = 600;
    for _ in 0..frame_count {
        if let Some(delay) = push_synthetic_frame(&mut rec, dt, 8, 8, 5.0) {
            total_kept_cs += delay as u32;
        }
    }
    let real_seconds = frame_count as f32 * dt;
    let kept_seconds = total_kept_cs as f32 / 100.0;
    let gif_length_param = rec.gif_length;
    assert!(
        (rec.total_seconds - rec.gif_length).abs() < 0.05,
        "ring should hold ~{gif_length_param}s, got {}",
        rec.total_seconds
    );
    assert!(
        (kept_seconds - real_seconds).abs() < 0.1,
        "kept ~{kept_seconds}s vs real {real_seconds}s",
    );
}
