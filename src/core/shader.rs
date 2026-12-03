//! core/shader.rs (v4.1)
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
    fn apply(self, shader: &mut Shader, loc: i32) {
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
}

impl ShaderManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn request_set(&mut self, name: Option<String>) {
        self.pending_shader = Some(name);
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
        if let Some(req) = self.pending_shader.take() {
            match req {
                Some(name) => self.load(rl, thread, vfs, &name),
                None => self.active = None,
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

    fn load(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn VirtualFs,
        name: &str,
    ) {
        let Some((fs_key, fs_bytes)) = read_with_fallback(vfs, name, "fs") else {
            crate::msg::err!("shader '{name}': no shaders/{name}.fs (or _es.fs) found");
            self.active = None;
            return;
        };
        let vs_pair = read_with_fallback(vfs, name, "vs");
        let fs_src = match std::str::from_utf8(&fs_bytes) {
            Ok(s) => s.to_string(),
            Err(e) => {
                crate::msg::err!("shader '{name}': fragment source not valid utf-8: {e}");
                self.active = None;
                return;
            }
        };
        let vs_src = match vs_pair.as_ref() {
            Some((_, bytes)) => match std::str::from_utf8(bytes) {
                Ok(s) => Some(s.to_string()),
                Err(e) => {
                    crate::msg::err!("shader '{name}': vertex source not valid utf-8: {e}");
                    self.active = None;
                    return;
                }
            },
            None => None,
        };
        let shader = match rl.load_shader_from_memory(thread, vs_src.as_deref(), Some(&fs_src)) {
            Ok(shader) => shader,
            Err(e) => {
                crate::msg::err!("shader '{name}': failed to load: {e}");
                return;
            }
        };
        if !shader.is_shader_valid() {
            crate::msg::err!("shader '{name}': compile/link failed (see GL log above)");
            return;
        }
        let fs_mtime = file_mtime(vfs, &fs_key);
        let vs_key = vs_pair.as_ref().map(|(k, _)| k.clone());
        let vs_mtime = vs_key.as_deref().and_then(|k| file_mtime(vfs, k));
        self.active = Some(Active {
            name: name.to_string(),
            shader,
            fs_key,
            vs_key,
            fs_mtime,
            vs_mtime,
            last_uniforms: HashMap::new(),
        });
    }
}

/// Returns the key that hit alongside its bytes, so reload stats the same file.
fn read_with_fallback(vfs: &dyn VirtualFs, name: &str, ext: &str) -> Option<(String, Vec<u8>)> {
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

fn file_mtime(vfs: &dyn VirtualFs, key: &str) -> Option<SystemTime> {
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

