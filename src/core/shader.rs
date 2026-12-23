//! core/shader.rs (v2.0)
//!
//! Post-process shaders applied to the game RT during the final window blit.
//!
//! Lua surface: `gfx.shader_set(name?)` and `gfx.shader_uniform(name, value)`.
//! Both only *enqueue* against this manager. The session drains the queue once
//! per frame, after `_draw`, where `&mut RaylibHandle` is available.
//!
//! Invariants:
//! - Uniforms queued with no active shader are dropped, never carried forward.
//! - Source resolution prefers the platform variant (`_es` on GLES/web/Android)
//!   and falls back to the other. The key that hit is what reload stats against.
//! - Live reload replays the last value seen per uniform onto the new shader.
//! - A shader that fails to compile leaves the previously active one untouched.
//!
//! v4.1: Android joined emscripten/gles on the ES path. raylib's Android
//! backend always builds a GLES2 context (its CMake pins
//! GRAPHICS_API_OPENGL_ES2), so desktop-GLSL sources can't compile there —
//! the engine would silently drop every effect shader at boot.

use crate::core::vfs::VirtualFs;
use sola_raylib::prelude::*;
use std::collections::HashMap;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug)]
pub enum ShaderValue {
    Float(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
}

impl ShaderValue {
    pub(crate) fn apply(self, shader: &mut Shader, loc: i32) {
        if loc < 0 {
            return;
        }
        match self {
            ShaderValue::Float(v) => shader.set_shader_value(loc, v),
            ShaderValue::Vec2(v) => shader.set_shader_value(loc, v),
            ShaderValue::Vec3(v) => shader.set_shader_value(loc, v),
            ShaderValue::Vec4(v) => shader.set_shader_value(loc, v),
        }
    }
}

struct Active {
    name: String,
    shader: Shader,
    fs_key: String,
    vs_key: Option<String>,
    fs_mtime: Option<SystemTime>,
    vs_mtime: Option<SystemTime>,
    last_uniforms: HashMap<String, ShaderValue>,
}

#[derive(Default)]
pub struct ShaderManager {
    /// Outer Some = request pending. Inner Some(name) = activate; None = clear.
    pending_shader: Option<Option<String>>,
    pending_uniforms: Vec<(String, ShaderValue)>,
    active: Option<Active>,
    /// The multi-pass chain (P3.2). Exclusive with `active` (last call
    /// wins): a chain request clears the single and vice versa. Empty vec =
    /// no chain; the blit runs the single-pass path.
    chain: Vec<Active>,
    pending_chain: Option<Option<Vec<String>>>,
    /// Per-pass uniforms queued while no pass matched yet are held so an
    /// early uniform call is not lost (the pass loads on the next apply).
    pending_pass_uniforms: Vec<(String, String, ShaderValue)>,
}

/// The chain cap (P3.2): 4 full-screen passes. The error names it.
pub const MAX_CHAIN_PASSES: usize = 4;

impl ShaderManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn request_set(&mut self, name: Option<String>) {
        self.pending_shader = Some(name);
        // Mutual exclusivity: a shader_set replaces any chain (last call wins).
        self.pending_chain = None;
        if !self.chain.is_empty() {
            self.chain.clear();
        }
    }

    /// `gfx.shader_chain(list | nil)`. A list of 1..=MAX_CHAIN_PASSES names
    /// queues the chain (replacing the single, if any); nil returns to the
    /// `shader_set` semantics (clears the chain).
    pub fn request_chain(&mut self, names: Option<Vec<String>>) -> Result<(), String> {
        match names {
            Some(list) => {
                if list.is_empty() {
                    return Err(
                        "gfx.shader_chain: the list is empty - pass shader names or nil".into(),
                    );
                }
                if list.len() > MAX_CHAIN_PASSES {
                    return Err(format!(
                        "gfx.shader_chain: {} passes requested; the cap is {MAX_CHAIN_PASSES}",
                        list.len()
                    ));
                }
                self.pending_shader = None;
                self.active = None;
                self.pending_chain = Some(Some(list));
                Ok(())
            }
            None => {
                self.pending_chain = Some(None);
                Ok(())
            }
        }
    }

    /// Per-pass uniform (the 3-arg `gfx.shader_uniform("crt", "u_time", t)`).
    /// Falls back to the single shader when the first arg does not match a
    /// chain pass name (documented additive form).
    pub fn queue_pass_uniform(&mut self, pass: &str, name: String, value: ShaderValue) {
        self.pending_pass_uniforms
            .push((pass.to_string(), name, value));
    }

    pub fn queue_uniform(&mut self, name: String, value: ShaderValue) {
        self.pending_uniforms.push((name, value));
    }

    /// Drains pending requests. Called once per frame after `_draw` so the
    /// blit that follows uses the newly active shader.
    pub fn apply_pending(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
    ) {
        if let Some(req) = self.pending_chain.take() {
            match req {
                Some(names) => {
                    self.chain.clear();
                    for name in &names {
                        let active = self.load_active(rl, thread, vfs, name);
                        if let Some(a) = active {
                            self.chain.push(a);
                        }
                    }
                }
                None => self.chain.clear(),
            }
        }
        if let Some(req) = self.pending_shader.take() {
            match req {
                Some(name) => self.load(rl, thread, vfs, &name),
                None => self.active = None,
            }
        }
        // Per-pass uniforms: route by pass name; unmatched names fall back
        // to the single shader (the additive form).
        for (pass, uname, value) in self.pending_pass_uniforms.drain(..) {
            let target = self
                .chain
                .iter_mut()
                .find(|a| a.name == pass)
                .or(self.active.as_mut().filter(|a| a.name == pass));
            if let Some(a) = target {
                let loc = a.shader.get_shader_location(&uname);
                value.apply(&mut a.shader, loc);
                a.last_uniforms.insert(uname, value);
            }
        }
        if let Some(active) = self.active.as_mut() {
            for (uname, value) in self.pending_uniforms.drain(..) {
                let loc = active.shader.get_shader_location(&uname);
                value.apply(&mut active.shader, loc);
                active.last_uniforms.insert(uname, value);
            }
        } else {
            self.pending_uniforms.clear();
        }
    }

    pub fn reload_if_changed(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
    ) -> bool {
        // Chain mode: any pass's source change rebuilds the whole chain
        // (uniforms re-cached per pass from last_uniforms).
        if !self.chain.is_empty() {
            let stale = self.chain.iter().any(|a| {
                let fs = file_mtime(vfs, &a.fs_key);
                let vs = a.vs_key.as_deref().and_then(|k| file_mtime(vfs, k));
                fs != a.fs_mtime || vs != a.vs_mtime
            });
            if !stale {
                return false;
            }
            let names: Vec<String> = self.chain.iter().map(|a| a.name.clone()).collect();
            let cached: Vec<HashMap<String, ShaderValue>> =
                self.chain.iter().map(|a| a.last_uniforms.clone()).collect();
            self.chain.clear();
            for (i, name) in names.iter().enumerate() {
                if let Some(mut a) = self.load_active(rl, thread, vfs, name) {
                    if let Some(u) = cached.get(i) {
                        for (uname, value) in u {
                            let loc = a.shader.get_shader_location(uname);
                            value.apply(&mut a.shader, loc);
                        }
                        a.last_uniforms = u.clone();
                    }
                    self.chain.push(a);
                }
            }
            return true;
        }
        let Some(active) = self.active.as_ref() else {
            return false;
        };
        let fs_mtime = file_mtime(vfs, &active.fs_key);
        let vs_mtime = active.vs_key.as_deref().and_then(|k| file_mtime(vfs, k));
        if fs_mtime == active.fs_mtime && vs_mtime == active.vs_mtime {
            return false;
        }
        let name = active.name.clone();
        let cached = active.last_uniforms.clone();
        self.load(rl, thread, vfs, &name);
        if let Some(active) = self.active.as_mut() {
            for (uname, value) in &cached {
                let loc = active.shader.get_shader_location(uname);
                value.apply(&mut active.shader, loc);
            }
            active.last_uniforms = cached;
        }
        true
    }

    pub fn active_shader_mut(&mut self) -> Option<&mut Shader> {
        self.active.as_mut().map(|a| &mut a.shader)
    }

    /// Loads into the SINGLE slot (the historical path).
    fn load(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
        name: &str,
    ) {
        self.active = self.load_active(rl, thread, vfs, name);
    }

    /// Loads one named shader into a fresh Active slot (shared by the single
    /// path and the chain). Failure logs and returns None; the chain skips
    /// the missing pass instead of dropping the whole chain.
    fn load_active(
        &self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
        name: &str,
    ) -> Option<Active> {
        let (fs_key, fs_bytes) = read_with_fallback(vfs, name, "fs")?;
        let vs_pair = read_with_fallback(vfs, name, "vs");
        let fs_src = match std::str::from_utf8(&fs_bytes) {
            Ok(s) => s.to_string(),
            Err(e) => {
                crate::msg::err!("shader '{name}': fragment source not valid utf-8: {e}");
                return None;
            }
        };
        let vs_src = match vs_pair.as_ref() {
            Some((_, bytes)) => match std::str::from_utf8(bytes) {
                Ok(s) => Some(s.to_string()),
                Err(e) => {
                    crate::msg::err!("shader '{name}': vertex source not valid utf-8: {e}");
                    return None;
                }
            },
            None => None,
        };
        let shader = match rl.load_shader_from_memory(thread, vs_src.as_deref(), Some(&fs_src)) {
            Ok(shader) => shader,
            Err(e) => {
                crate::msg::err!("shader '{name}': failed to load: {e}");
                return None;
            }
        };
        if !shader.is_shader_valid() {
            crate::msg::err!("shader '{name}': compile/link failed (see GL log above)");
            return None;
        }
        let fs_mtime = file_mtime(vfs, &fs_key);
        let vs_key = vs_pair.as_ref().map(|(k, _)| k.clone());
        let vs_mtime = vs_key.as_deref().and_then(|k| file_mtime(vfs, k));
        Some(Active {
            name: name.to_string(),
            shader,
            fs_key,
            vs_key,
            fs_mtime,
            vs_mtime,
            last_uniforms: HashMap::new(),
        })
    }

    /// The chain pass count for the blit loop (0 = single/no shader).
    pub fn chain_len(&self) -> usize {
        self.chain.len()
    }

    /// `pass[i]`'s shader for the blit loop's begin_shader_mode.
    pub fn chain_pass(&mut self, i: usize) -> Option<&mut Shader> {
        self.chain.get_mut(i).map(|a| &mut a.shader)
    }

    /// GL-free drain for headless tests: consumes the queues without
    /// touching the loader.
    #[cfg(test)]
    pub(crate) fn apply_pending_no_gl(&mut self) {
        let _ = self.pending_chain.take();
        self.pending_pass_uniforms.clear();
        self.pending_uniforms.clear();
    }

    /// Whether pass uniforms are still queued (tests).
    #[cfg(test)]
    pub(crate) fn has_pending_pass_uniforms(&self) -> bool {
        !self.pending_pass_uniforms.is_empty()
    }
}

/// Returns the key that hit alongside its bytes, so reload stats the same file.
/// Shared with the per-sprite shader registry (P3.3), which loads through the
/// same `_es`-fallback rules but into its own session-lifetime pool.
pub(crate) fn read_with_fallback(
    vfs: &dyn VirtualFs,
    name: &str,
    ext: &str,
) -> Option<(String, Vec<u8>)> {
    let primary = primary_key(name, ext);
    if let Some(bytes) = vfs.read_file(&primary) {
        return Some((primary, bytes));
    }
    let alt = alt_key(name, ext);
    if let Some(bytes) = vfs.read_file(&alt) {
        return Some((alt, bytes));
    }
    None
}

pub(crate) fn file_mtime(vfs: &dyn VirtualFs, key: &str) -> Option<SystemTime> {
    vfs.file_mtime(key)
}

#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn primary_key(name: &str, ext: &str) -> String {
    format!("shaders/{name}_es.{ext}")
}

#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn alt_key(name: &str, ext: &str) -> String {
    format!("shaders/{name}.{ext}")
}

#[cfg(not(any(target_os = "emscripten", target_os = "android", feature = "gles")))]
fn primary_key(name: &str, ext: &str) -> String {
    format!("shaders/{name}.{ext}")
}

#[cfg(not(any(target_os = "emscripten", target_os = "android", feature = "gles")))]
fn alt_key(name: &str, ext: &str) -> String {
    format!("shaders/{name}_es.{ext}")
}

#[cfg(test)]
mod tests;
