//! features/capture.rs (v3.0)
//!
//! Dev-mode capture, native only. Rolling GIF buffer (F9 / Cmd+G / Ctrl+G) and
//! one-shot PNG screenshots (F8 / Cmd+F / Ctrl+F). Both write to the user's
//! Downloads dir so shipped binaries land artifacts somewhere findable
//! regardless of cwd. Both upscale 2x.
//!
//! GIF pipeline: per-frame RT readback into a ring holding `gif_length` seconds.
//! Palette build, upscale, LZW and disk write all run on a worker at save time,
//! so the idle per-frame cost is just the readback and the save never hitches
//! the main loop or underruns audio.
//!
//! Invariants:
//! - Each GIF frame carries a *local* palette. <=256 unique RGB triples is
//!   bit-exact; above that NeuQuant quantizes. No global palette is written.
//! - `tick_timing` carries a signed remainder across frames, otherwise a 60fps
//!   game plays back ~10% slow from per-frame rounding.
//! - Recording self-disables when `gif_length <= 0` or above MAX_RECORDING_PIXELS.
//! - A resolution change clears the ring; the encoder must never see mixed dims.
//! - `save` reserves the filename on the main thread before the worker writes,
//!   and leaves the ring intact so repeat hotkeys yield overlapping captures.

use sola_raylib::prelude::*;
use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// ~30fps floor on output. Frames inside this window coalesce; the accumulated
/// dt carries into the next kept frame.
const MIN_DELAY_CS: u16 = 3;
const RECORDING_SCALE: u16 = 2;
/// NeuQuant speed (1 = best, 30 = fastest). Only used above 256 unique colors.
const NEUQUANT_SPEED: i32 = 10;
/// Above this the per-frame GPU readback dominates the frame budget. The game
/// still runs at any resolution; only recording stops.
const MAX_RECORDING_PIXELS: u32 = 1280 * 720;
/// Defensive cap on collision suffixes so a polluted dir can't spin `.exists()`.
const MAX_SUFFIX: u32 = 1000;

/// One ring entry: raw RGB at game resolution (pre-upscale) plus the real
/// elapsed time since the previous kept frame. `Arc<[u8]>` so handing the
/// buffer to the save worker costs refcount bumps, not a multi-MB copy.
#[derive(Clone)]
struct CapturedFrame {
    rgb: Arc<[u8]>,
    delay_cs: u16,
}

/// Adds dt to the accumulator and decides whether to keep a frame. Returns the
/// kept frame's GIF delay, decrementing the accumulator by exactly that amount
/// so the remainder carries forward. Pure — unit tests drive it without a GPU.
fn tick_timing(accumulated_dt: &mut f32, dt: f32) -> Option<u16> {
    *accumulated_dt += dt.max(0.0);
    let min_delay_seconds = MIN_DELAY_CS as f32 / 100.0;
    if *accumulated_dt < min_delay_seconds {
        return None;
    }
    let delay_cs_raw = (*accumulated_dt * 100.0).round() as i32;
    let delay_cs = delay_cs_raw.clamp(MIN_DELAY_CS as i32, u16::MAX as i32) as u16;
    *accumulated_dt -= delay_cs as f32 / 100.0;
    Some(delay_cs)
}

pub struct Recorder {
    frames: VecDeque<CapturedFrame>,
    total_seconds: f32,
    accumulated_dt: f32,
    width: u16,
    height: u16,
    oversize_logged: bool,
    gif_length: f32,
}

impl Recorder {
    pub fn new(gif_length: f32) -> Self {
        Self {
            frames: VecDeque::new(),
            total_seconds: 0.0,
            accumulated_dt: 0.0,
            width: 0,
            height: 0,
            oversize_logged: false,
            gif_length,
        }
    }

    /// Per-frame entry point, called after `_draw`. Reads the RT back and
    /// appends top-down RGB to the ring, evicting past `gif_length`.
    pub fn capture(
        &mut self,
        rt: &RenderTexture2D,
        dt: f32,
        res: crate::config::Resolution,
        g: f32,
    ) {
        if self.gif_length <= 0. {
            return;
        }
        if (res.w as u32) * (res.h as u32) > MAX_RECORDING_PIXELS {
            if !self.oversize_logged {
                self.oversize_logged = true;
                crate::msg::info!(
                    "screen recording disabled at {}x{}: too high-res for the rolling recorder",
                    res.w as i32,
                    res.h as i32
                );
            }
            return;
        }
        let Some(delay_cs) = tick_timing(&mut self.accumulated_dt, dt) else {
            return;
        };
        let used_seconds = delay_cs as f32 / 100.0;

        let new_w = res.w as u16;
        let new_h = res.h as u16;
        if self.width != new_w || self.height != new_h {
            self.frames.clear();
            self.total_seconds = 0.0;
            self.width = new_w;
            self.height = new_h;
            self.gif_length = g;
        }

        let Ok(image) = rt.texture().load_image() else {
            crate::msg::err!("recorder: failed to read RT pixels");
            return;
        };
        let pixels = image.get_image_data();
        let src_w = self.width as usize;
        let src_h = self.height as usize;
        if pixels.len() != src_w * src_h {
            crate::msg::err!(
                "recorder: unexpected RT size: got {}, expected {}",
                pixels.len(),
                src_w * src_h
            );
            return;
        }

        // RTs are bottom-up under OpenGL; flip during the copy so save time
        // can palette-build and upscale linearly without re-flipping.
        let mut rgb = vec![0u8; src_w * src_h * 3];
        for sy in 0..src_h {
            let flipped = src_h - 1 - sy;
            let src_off = flipped * src_w;
            let dst_off = sy * src_w * 3;
            for sx in 0..src_w {
                let p = pixels[src_off + sx];
                rgb[dst_off + sx * 3] = p.r;
                rgb[dst_off + sx * 3 + 1] = p.g;
                rgb[dst_off + sx * 3 + 2] = p.b;
            }
        }

        self.frames.push_back(CapturedFrame {
            rgb: Arc::from(rgb.into_boxed_slice()),
            delay_cs,
        });
        self.total_seconds += used_seconds;
        while self.total_seconds > self.gif_length {
            match self.frames.pop_front() {
                Some(front) => self.total_seconds -= front.delay_cs as f32 / 100.0,
                None => {
                    self.total_seconds = 0.0;
                    break;
                }
            }
        }
    }

    /// Spawns the encode/write worker and returns the reserved output path
    /// immediately. `Ok(None)` when the buffer is empty or recording is off.
    pub fn save(&self, dest_dir: &Path, prefix: &str) -> std::io::Result<Option<PathBuf>> {
        if self.gif_length <= 0. {
            return Ok(None);
        }
        if self.frames.is_empty() {
            crate::msg::warn!("recorder: nothing buffered yet, save skipped");
            return Ok(None);
        }
        let path = next_capture_path(dest_dir, prefix, "gif")?;
        // Reserve the name now: a second hotkey press would otherwise get the
        // same path from `.exists()` while this worker is still in flight.
        File::create(&path)?;

        let width = self.width;
        let height = self.height;
        let total_seconds = self.total_seconds;
        let frames: Vec<CapturedFrame> = self.frames.iter().cloned().collect();
        let frame_count = frames.len();
        let path_for_thread = path.clone();

        std::thread::spawn(
            move || match write_gif(&path_for_thread, width, height, &frames) {
                Ok(()) => crate::msg::info!(
                    "recording saved: {} ({} frame(s), {:.1}s)",
                    path_for_thread.display(),
                    frame_count,
                    total_seconds,
                ),
                Err(e) => crate::msg::err!(
                    "recording write failed for {}: {e}",
                    path_for_thread.display(),
                ),
            },
        );
        Ok(Some(path))
    }
}

impl Default for Recorder {
    fn default() -> Self {
        Self::new(5.0)
    }
}

fn write_gif(
    path: &Path,
    width: u16,
    height: u16,
    frames: &[CapturedFrame],
) -> std::io::Result<()> {
    let file = File::create(path)?;
    let writer = BufWriter::new(file);
    let scale = RECORDING_SCALE;
    let gif_w = width.saturating_mul(scale);
    let gif_h = height.saturating_mul(scale);
    let mut encoder = gif::Encoder::new(writer, gif_w, gif_h, &[]).map_err(io_err)?;
    encoder.set_repeat(gif::Repeat::Infinite).map_err(io_err)?;
    for f in frames {
        let frame = encode_frame(width, height, &f.rgb, f.delay_cs, scale);
        encoder.write_frame(&frame).map_err(io_err)?;
    }
    drop(encoder);
    Ok(())
}

/// Palette assignment happens at source resolution, then the *indexed* buffer
/// is upscaled nearest-neighbor, so the quantizer never sees interpolated pixels.
fn encode_frame(
    src_w: u16,
    src_h: u16,
    rgb: &[u8],
    delay_cs: u16,
    scale: u16,
) -> gif::Frame<'static> {
    let src_w_us = src_w as usize;
    let src_h_us = src_h as usize;
    let s = scale as usize;
    let out_w = src_w_us * s;
    let out_h = src_h_us * s;

    let (indexed_src, palette) =
        build_palette_exact(rgb).unwrap_or_else(|| build_palette_quantized(src_w, src_h, rgb));

    let mut upscaled = vec![0u8; out_w * out_h];
    for sy in 0..src_h_us {
        let src_row = sy * src_w_us;
        let dst_y0 = sy * s;
        for sx in 0..src_w_us {
            let idx = indexed_src[src_row + sx];
            let dst_x0 = sx * s;
            for dy in 0..s {
                let row_off = (dst_y0 + dy) * out_w;
                for dx in 0..s {
                    upscaled[row_off + dst_x0 + dx] = idx;
                }
            }
        }
    }

    let mut frame =
        gif::Frame::from_indexed_pixels(out_w as u16, out_h as u16, upscaled, None);
    frame.palette = Some(palette);
    frame.delay = delay_cs;
    frame
}

/// Bit-exact local palette in first-seen order. `None` signals "over 256
/// colors, fall back to NeuQuant".
fn build_palette_exact(rgb: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let n = rgb.len() / 3;
    let mut color_to_idx: HashMap<(u8, u8, u8), u8> = HashMap::new();
    let mut palette: Vec<u8> = Vec::new();
    let mut indexed: Vec<u8> = Vec::with_capacity(n);
    for chunk in rgb.as_chunks::<3>().0 {
        let key = (chunk[0], chunk[1], chunk[2]);
        let idx = if let Some(&i) = color_to_idx.get(&key) {
            i
        } else {
            if color_to_idx.len() >= 256 {
                return None;
            }
            let i = color_to_idx.len() as u8;
            color_to_idx.insert(key, i);
            palette.extend_from_slice(&[chunk[0], chunk[1], chunk[2]]);
            i
        };
        indexed.push(idx);
    }
    Some((indexed, palette))
}

fn build_palette_quantized(src_w: u16, src_h: u16, rgb: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let frame = gif::Frame::from_rgb_speed(src_w, src_h, rgb, NEUQUANT_SPEED);
    let palette = frame
        .palette
        .clone()
        .expect("gif::Frame::from_rgb_speed always sets a palette");
    (frame.buffer.into_owned(), palette)
}

fn io_err(e: gif::EncodingError) -> std::io::Error {
    std::io::Error::other(format!("gif encoder: {e}"))
}

/// Downloads dir on all three desktop platforms; `<cwd>/captures` if the OS
/// exposes none, so odd shells and CI still work.
pub fn default_captures_dir() -> PathBuf {
    if let Some(dirs) = directories::UserDirs::new()
        && let Some(dl) = dirs.download_dir()
    {
        return dl.to_path_buf();
    }
    let fallback = std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("captures");
    crate::msg::warn!(
        "capture: no Downloads dir from the OS; falling back to {}",
        fallback.display(),
    );
    fallback
}

/// `<prefix>-YYYYMMDD-HHMMSS.<ext>`, with a `-N` suffix on same-second
/// collisions. Creates `dest_dir`. Shared by the GIF and PNG paths.
pub(crate) fn next_capture_path(
    dest_dir: &Path,
    prefix: &str,
    ext: &str,
) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dest_dir)?;
    let now = time::OffsetDateTime::now_utc();
    let stem = format!(
        "{prefix}-{:04}{:02}{:02}-{:02}{:02}{:02}",
        now.year(),
        now.month() as u8,
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
    );
    let mut candidate = dest_dir.join(format!("{stem}.{ext}"));
    let mut n: u32 = 1;
    while candidate.exists() {
        if n > MAX_SUFFIX {
            return Err(std::io::Error::other(format!(
                "no free capture filename in {} after {MAX_SUFFIX} attempts",
                dest_dir.display(),
            )));
        }
        candidate = dest_dir.join(format!("{stem}-{n}.{ext}"));
        n += 1;
    }
    Ok(candidate)
}

pub fn save_screenshot(
    rt: &RenderTexture2D,
    dest_dir: &Path,
    prefix: &str,
    res: crate::config::Resolution,
) -> std::io::Result<PathBuf> {
    let mut image = rt
        .texture()
        .load_image()
        .map_err(|e| std::io::Error::other(format!("read RT pixels: {e}")))?;
    image.flip_vertical();
    let scale = RECORDING_SCALE as i32;
    image.resize_nn((res.w as i32) * scale, (res.h as i32) * scale);
    let path = next_capture_path(dest_dir, prefix, "png")?;
    let path_str = path
        .to_str()
        .ok_or_else(|| std::io::Error::other("screenshot path is not valid UTF-8"))?;
    image.export_image(path_str);
    crate::msg::info!("screenshot saved: {}", path.display());
    Ok(path)
}

#[cfg(test)]
mod tests;