//! session/reload_watcher.rs (v1.1)
//!
//! Dev-mode filesystem watcher. `notify-debouncer-mini` wraps `notify` with a
//! 100ms coalescing window, so a text-editor save (typically 5–15 raw events)
//! fires one trigger. `Session::maybe_reload_assets` drains once per frame and
//! dispatches per-flag reloads to the asset libraries.
//!
//! Paths are classified by the same rules the old mtime walk used:
//! `.lua` and `data/` re-exec the entry chunk; `sprites.png`, `sprites/`,
//! `palette.png`, `sfx/`, `music/`, `shaders/` each reload their library.
//! Dot-prefixed entries and known-heavy dirs (`.git`, `target`, `node_modules`)
//! are skipped so build churn can't spuriously fire reload.

use notify_debouncer_mini::{
    DebounceEventResult, Debouncer, new_debouncer,
    notify::{RecommendedWatcher, RecursiveMode},
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// Coalesce raw editor events. 100ms is the common editor-reload window;
/// 500ms would feel laggy, and uncoalesced events fire one reload per keystroke
/// on some editors.
const DEBOUNCE_WINDOW: Duration = Duration::from_millis(100);

/// Which reload paths the drained event batch triggers. A single drain can set
/// multiple flags (e.g. moving a file touches both `sprites/` and `data/`).
/// `lua_paths` carries every `.lua` path seen (slash-relative, deduplicated
/// by the session's pending set) so the reload seam can compile-check exactly
/// the changed files before applying anything.
#[derive(Default, Clone, Debug)]
pub(super) struct ReloadFlags {
    pub lua: bool,
    pub data: bool,
    pub sprites_png: bool,
    pub sprites_dir: bool,
    pub palette: bool,
    pub sfx: bool,
    pub music: bool,
    pub shaders: bool,
    pub lua_paths: Vec<PathBuf>,
}

impl ReloadFlags {
    pub fn any(&self) -> bool {
        self.lua
            || self.data
            || self.sprites_png
            || self.sprites_dir
            || self.palette
            || self.sfx
            || self.music
            || self.shaders
    }
}

/// Owns the debouncer (which owns the worker thread). Dropped at session end;
/// the notify thread stops when its handle is freed. `_debouncer`'s underscore
/// prefix keeps the "held, not read" intent clear — the field is the lifetime.
pub(super) struct ReloadWatcher {
    _debouncer: Debouncer<RecommendedWatcher>,
    rx: Receiver<DebounceEventResult>,
    root: PathBuf,
}

impl ReloadWatcher {
    pub fn new(root: &Path) -> std::io::Result<Self> {
        // Canonicalize so notify event paths and our strip_prefix agree even
        // when the CLI passed a relative script path like `main.lua`.
        let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let (tx, rx) = channel();
        let mut debouncer = new_debouncer(DEBOUNCE_WINDOW, tx)
            .map_err(|e| std::io::Error::other(format!("debouncer: {e}")))?;
        debouncer
            .watcher()
            .watch(&root, RecursiveMode::Recursive)
            .map_err(|e| std::io::Error::other(format!("watch {root:?}: {e}")))?;
        Ok(Self {
            _debouncer: debouncer,
            rx,
            root,
        })
    }

    /// Non-blocking drain of every event since the last call. Callers run this
    /// once per frame; an idle project yields zero events and returns
    /// `ReloadFlags::default()` in O(1).
    pub fn drain(&self) -> ReloadFlags {
        let mut flags = ReloadFlags::default();
        while let Ok(result) = self.rx.try_recv() {
            let events = match result {
                Ok(events) => events,
                Err(_) => continue,
            };
            for event in events {
                let Ok(rel) = event.path.strip_prefix(&self.root) else {
                    continue;
                };
                if should_skip(rel) {
                    continue;
                }
                classify(rel, &mut flags);
            }
        }
        flags
    }
}

/// Skips dot-prefixed entries and the dirs that fire constantly during builds.
/// Matches the vfs walker's "skip dot entries" rule so reload classification
/// and bundle gathering stay in sync.
pub(super) fn should_skip(rel: &Path) -> bool {
    for comp in rel.components() {
        let Some(s) = comp.as_os_str().to_str() else {
            return true;
        };
        if s.starts_with('.') {
            return true;
        }
        if s == "target" || s == "node_modules" {
            return true;
        }
    }
    false
}

pub(super) fn classify(rel: &Path, flags: &mut ReloadFlags) {
    let file_name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let parent_is_root = rel.parent().is_none_or(|p| p.as_os_str().is_empty());
    let first = rel.components().next().and_then(|c| c.as_os_str().to_str());

    if parent_is_root && file_name == "sprites.png" {
        flags.sprites_png = true;
        return;
    }
    if parent_is_root && file_name == "palette.png" {
        flags.palette = true;
        return;
    }
    if rel.extension().and_then(|e| e.to_str()) == Some("lua") {
        flags.lua = true;
        // Normalized to forward slashes so `VirtualFs::read_file` (which
        // rejects backslashes) accepts Windows watcher paths unchanged.
        if let Some(s) = rel.to_str() {
            flags.lua_paths.push(PathBuf::from(s.replace('\\', "/")));
        }
    }
    match first {
        Some("data") => flags.data = true,
        Some("sprites") => flags.sprites_dir = true,
        Some("sfx") => flags.sfx = true,
        Some("music") => flags.music = true,
        Some("shaders") => flags.shaders = true,
        _ => {}
    }
}
