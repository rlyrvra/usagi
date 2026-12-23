//! core/sprite_shaders.rs (v1.0)
//!
//! The per-sprite shader pool (docs/0003 P3.3): named fragment/vertex shader
//! files loaded once, then bound around emit-time draws - `gfx.sprite_shader_set`
//! scopes the sprite shader to everything drawn between set and clear, the
//! engine equivalent of raylib's BeginShaderMode/EndShaderMode (and it composes
//! with the draw queue, whose flush paths just emit while the mode is active).
//!
//! Split from the post-process `ShaderManager` (P3.2/P3.1 lineage) on purpose:
//! that manager defers ALL work to the blit after `_draw`, while sprite shaders
//! must hold a live `Shader` handle during `_draw` (the vb fast path re-binds
//! through it, and rlgl's tracked current program picks it up for immediate
//! draws). Loading still defers one frame - the Lua closures cannot touch
//! `&mut rl` from inside a draw - the same discipline as `target_new`.
//!
//! Invariants:
//! - A sprite shader lives for the session (the pool never unloads; the OS
//!   reclaims on exit, same story as the vb VAO/VBO). A reload of the name
//!   re-queues through `queue_load`, which drops the old handle at the drain
//!   point and loads fresh.
//! - `active` persists across frames (like the camera): the DrawScope drop
//!   resets the GL binding so the engine's overlay draws stay clean, and the
//!   next scope entry re-binds. F5/reset clears it via `reset`.
//! - The active shader is GL context state, so it survives target switches
//!   (unlike clip, whose scissor rects are target pixels); the switch's flush
//!   round-trip draws whatever was batched under the shader that was active
//!   when the batching happened.
//! - Uniforms apply immediately through `SetShaderValue` semantics (raylib
//!   enables the target program for the set, then leaves binding discipline
//!   to the tracked state) - no queue, no deferral.

use crate::core::shader::{ShaderValue, read_with_fallback};
use sola_raylib::prelude::*;
use std::collections::HashMap;

/// A queued load request (the frame loop drains it with `&mut rl`).
#[derive(Debug, Clone)]
pub(crate) struct SpriteShaderRequest {
    pub name: String,
}

/// The registry: name map plus insertion-ordered owners for predictable
/// re-creation order on reload. Owned by the session behind `Rc<RefCell<>>`,
/// shared with the Lua closures exactly like the target registry.
#[derive(Default)]
pub struct SpriteShaderRegistry {
    /// Loaded shaders keyed by name. Session-lifetime (see the module
    /// header): entries only drop on a re-queue of the same name.
    map: HashMap<String, Shader>,
    /// Insertion order of `map` keys (drop/re-creation determinism).
    order: Vec<String>,
    /// Queued (re)loads the frame loop still owes.
    pending: Vec<SpriteShaderRequest>,
    /// The active sprite shader (emit-time scope). `Some(name)` means every
    /// draw after the bind point renders through it until cleared.
    active: Option<String>,
}

impl SpriteShaderRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues a load (or a re-load) of `shaders/<name>.fs`. Validation errors
    /// are Lua-catchable and named; re-queues replace in place.
    pub fn queue_load(&mut self, name: &str) -> Result<(), String> {
        if name.is_empty() {
            return Err("gfx.sprite_shader_load: name must be non-empty".into());
        }
        self.pending.retain(|p| p.name != name);
        self.pending.push(SpriteShaderRequest {
            name: name.to_string(),
        });
        Ok(())
    }

    /// The frame loop drains the pending queue (owns `&mut rl`). Re-loads
    /// drop the old handle first. Failures log and leave the previous pool
    /// state untouched (a failed shader never poisons the active name).
    pub(crate) fn apply_pending(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        vfs: &dyn crate::core::vfs::VirtualFs,
    ) -> Vec<String> {
        let mut loaded = Vec::new();
        for req in std::mem::take(&mut self.pending) {
            if let Some(shader) = load_sprite_shader(rl, thread, vfs, &req.name) {
                if !self.map.contains_key(&req.name) {
                    self.order.push(req.name.clone());
                }
                self.map.insert(req.name.clone(), shader);
                loaded.push(req.name);
            }
        }
        loaded
    }

    /// `gfx.sprite_shader_set(name)`: activates a loaded shader for the
    /// emit-time scope. Unknown names error with the load-first rule.
    /// Mirrors the binding into draw_context (which applies it now when a
    /// draw scope is live).
    pub fn set_active(&mut self, name: &str) -> Result<(), String> {
        let shader = self.map.get(name).ok_or_else(|| {
            format!(
                "gfx.sprite_shader_set: no sprite shader '{name}' (not loaded yet? \
                 sprite_shader_load applies next frame)"
            )
        })?;
        crate::core::draw_context::sprite_shader_bind(shader.id, shader.locs);
        self.active = Some(name.to_string());
        Ok(())
    }

    /// `gfx.sprite_shader_set(nil)`: ends the scope. Always succeeds (the
    /// nil-safe cleanup semantics, like clip_end).
    pub fn clear_active(&mut self) {
        crate::core::draw_context::sprite_shader_unbind();
        self.active = None;
    }

    /// The active name, for read-back (`gfx.sprite_shader_active()`).
    pub fn active_name(&self) -> Option<&str> {
        self.active.as_deref()
    }

    /// `gfx.sprite_shader_uniform(name, value)` against the ACTIVE shader, or
    /// the 3-arg form `(shader_name, name, value)` against a loaded shader by
    /// name (the same additive routing the post chain uses). Errors are
    /// Lua-catchable and name what is missing.
    pub fn set_uniform(
        &mut self,
        target: Option<&str>,
        name: &str,
        value: ShaderValue,
    ) -> Result<(), String> {
        let target_name = match target {
            Some(t) => t.to_string(),
            None => self.active.clone().ok_or_else(|| {
                "gfx.sprite_shader_uniform: no sprite shader is active (set one \
                 with sprite_shader_set first, or pass the shader name)"
                    .to_string()
            })?,
        };
        let shader = self.map.get_mut(&target_name).ok_or_else(|| {
            format!("gfx.sprite_shader_uniform: no sprite shader '{target_name}'")
        })?;
        let loc = shader.get_shader_location(name);
        value.apply(shader, loc);
        Ok(())
    }

    /// F5/reset hook: clears the active scope (loaded shaders stay - they
    /// are assets, like the sprite sheet). Mirrors `camera_reset`.
    pub fn reset(&mut self) {
        crate::core::draw_context::sprite_shader_unbind();
        self.active = None;
    }
}

/// Loads one named sprite shader (fresh `Shader`, session-lifetime). Failure
/// logs and returns None; the pool keeps its previous state.
fn load_sprite_shader(
    rl: &mut RaylibHandle,
    thread: &RaylibThread,
    vfs: &dyn crate::core::vfs::VirtualFs,
    name: &str,
) -> Option<Shader> {
    let (fs_key, fs_bytes) = read_with_fallback(vfs, name, "fs")?;
    let vs_pair = read_with_fallback(vfs, name, "vs");
    let fs_src = match std::str::from_utf8(&fs_bytes) {
        Ok(s) => s.to_string(),
        Err(e) => {
            crate::msg::err!("sprite shader '{name}': fragment source not valid utf-8: {e}");
            return None;
        }
    };
    let vs_src = match vs_pair.as_ref() {
        Some((_, bytes)) => match std::str::from_utf8(bytes) {
            Ok(s) => Some(s.to_string()),
            Err(e) => {
                crate::msg::err!("sprite shader '{name}': vertex source not valid utf-8: {e}");
                return None;
            }
        },
        None => None,
    };
    let shader = match rl.load_shader_from_memory(thread, vs_src.as_deref(), Some(&fs_src)) {
        Ok(shader) => shader,
        Err(e) => {
            crate::msg::err!("sprite shader '{name}': failed to load: {e}");
            return None;
        }
    };
    if !shader.is_shader_valid() {
        crate::msg::err!("sprite shader '{name}': compile/link failed (see GL log above)");
        return None;
    }
    let _ = fs_key; // named for the reload story (v1 keeps the pool, no mtime watch)
    Some(shader)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
impl SpriteShaderRegistry {
    /// Test-only: the pending queue length (api-layer tests assert the queue).
    pub(crate) fn pending_len(&self) -> usize {
        self.pending.len()
    }
}
