//! core/targets.rs (v1.0)
//!
//! The named render-target registry (docs/0003 P3.1). Owned by the session
//! behind an `Rc<RefCell<>>` so the Lua `gfx.target_*` closures and the
//! frame loop share one fact. The invariant that matters: GPU resources drop
//! before `RaylibHandle` - the registry is a Session field declared before
//! `rl`, and every handle inside drops with it.
//!
//! Creation is DEFERRED like the shader manager's pending loads: the Lua
//! `gfx.target_new` closure validates and queues a request (it cannot touch
//! `&mut rl` from inside a draw), and the frame loop drains the queue right
//! after `_draw` with the live handle. `target_begin` on an uncreated name
//! is a catchable error naming the rule.
//!
//! Caps: 8 concurrent targets (the error names the cap). POINT filter by
//! default (pixel-art targets stay crisp); `linear` opt-in for post buffers.

use sola_raylib::prelude::*;
use std::collections::HashMap;

/// The concurrent-target cap. The error names it, matching the house style.
pub const MAX_TARGETS: usize = 8;

/// A queued creation request (the frame loop drains it with `&mut rl`).
#[derive(Debug, Clone)]
pub(crate) struct TargetRequest {
    pub name: String,
    pub w: i32,
    pub h: i32,
    pub linear: bool,
}

/// The registry: insertion-ordered (drop determinism and predictable
/// re-creation order) plus a name map.
#[derive(Default)]
pub struct TargetRegistry {
    /// Insertion-ordered OWNERS. These rs handles carry the unload-on-drop;
    /// declared before `rl` on the Session so the drop invariant holds.
    /// `owner_names[i]` names `owners[i]`.
    pub(crate) owners: Vec<RenderTexture2D>,
    pub(crate) owner_names: Vec<String>,
    /// Passive ffi copies keyed by name (RenderTexture2D is repr(transparent)
    /// over the Copy ffi struct): what target_begin/target_draw read.
    map: HashMap<String, ffi::RenderTexture2D>,
    /// Queued creations the frame loop still owes.
    pub(crate) pending: Vec<TargetRequest>,
}

/// POINT by default (pixel-art targets stay crisp), `linear` opt-in.
fn tex_filter(linear: bool) -> TextureFilter {
    if linear {
        TextureFilter::TEXTURE_FILTER_BILINEAR
    } else {
        TextureFilter::TEXTURE_FILTER_POINT
    }
}

impl TargetRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues a creation request. Validation errors are Lua-catchable and
    /// named; duplicates re-queue as a replace (same name, new size - the
    /// frame loop drops the old texture before loading the new one).
    pub fn queue_new(&mut self, name: &str, w: f32, h: f32, linear: bool) -> Result<(), String> {
        if name.is_empty() {
            return Err("gfx.target_new: name must be non-empty".into());
        }
        let (w, h) = (w as i32, h as i32);
        if w <= 0 || h <= 0 {
            return Err(format!(
                "gfx.target_new: width and height must be > 0, got {w}x{h}"
            ));
        }
        if self.map.len() + self.pending.len() >= MAX_TARGETS
            && !self.map.contains_key(name)
            && !self.pending.iter().any(|p| p.name == name)
        {
            return Err(format!(
                "gfx.target_new: the registry holds {MAX_TARGETS} targets (the cap) - drop one first"
            ));
        }
        self.pending.retain(|p| p.name != name);
        self.pending.push(TargetRequest {
            name: name.to_string(),
            w,
            h,
            linear,
        });
        Ok(())
    }

    /// The frame loop drains the pending queue. Returns the names created
    /// (and replaced) this frame for logging.
    pub(crate) fn apply_pending(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
    ) -> Vec<String> {
        let mut created = Vec::new();
        for req in std::mem::take(&mut self.pending) {
            match rl.load_render_texture(thread, req.w as u32, req.h as u32) {
                Ok(tex) => {
                    tex.texture()
                        .set_texture_filter(thread, tex_filter(req.linear));
                    // Re-creation drops the previous owner first (matched
                    // by name). repr(transparent) makes the owner -> weak
                    // conversion a plain value move (the weak handle does
                    // not unload on drop; unload_render_texture does).
                    if let Some(pos) = self.owner_names.iter().position(|n| n == &req.name) {
                        self.owner_names.remove(pos);
                        let old = self.owners.remove(pos);
                        // repr(transparent): unwrap to the raw ffi struct,
                        // rewrap as the no-drop weak handle, and unload
                        // through the documented handle API.
                        let raw = unsafe { old.unwrap() };
                        let weak = unsafe { WeakRenderTexture2D::from_raw(raw) };
                        unsafe { rl.unload_render_texture(thread, weak) };
                    }
                    let raw = *tex;
                    self.owners.push(tex);
                    self.owner_names.push(req.name.clone());
                    self.map.insert(req.name.clone(), raw);
                    created.push(req.name);
                }
                Err(e) => {
                    crate::msg::err!("target '{}': creation failed: {e}", req.name);
                }
            }
        }
        created
    }

    /// The passive ffi handle for the switch/draw paths. `None` for unknown
    /// names (the API layer turns that into a named error).
    pub fn get(&self, name: &str) -> Option<ffi::RenderTexture2D> {
        self.map.get(name).copied()
    }

    /// True when the name exists (tests).
    #[cfg(test)]
    pub(crate) fn exists(&self, name: &str) -> bool {
        self.map.contains_key(name)
    }

    /// `(w, h)` for `gfx.target_size`; `None` for unknown names.
    pub fn size(&self, name: &str) -> Option<(i32, i32)> {
        self.map
            .get(name)
            .map(|t| (t.texture.width, t.texture.height))
    }

    /// The live-target count (tests).
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.map.len()
    }
}

#[cfg(test)]
mod tests;
