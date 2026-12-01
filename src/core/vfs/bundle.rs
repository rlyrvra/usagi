//! core/vfs/bundle.rs (v3.1)
//!
//! Flat name-to-bytes container for fused game binaries and portable `.usagi`
//! files. Sequential format, no offset table, so it reads with forward-only
//! streams:
//!
//! ```text
//! [BUNDLE_MAGIC 8][version u32 LE][entry_count u32 LE]
//! per entry: [name_len u32 LE][name][data_len u64 LE][data]
//! ```
//!
//! Fused onto a base binary, the bundle is appended followed by a 16-byte
//! footer: `[bundle_size u64 LE][EXE_MAGIC 8]`. The runtime reads its own last
//! 16 bytes, checks the magic, and seeks back `bundle_size`.
//!
//! Invariants:
//! - Keys use `/` on every platform so a bundle written on Windows resolves
//!   identically on Linux.
//! - The entry script is always keyed `main.lua` and never double-inserted
//!   under its source filename.
//! - `---@meta` files and dotfiles/dot-dirs are excluded. Meta stubs must not
//!   ship or be requireable.
//! - `data/` is walked at any depth with no extension filter, so
//!   `usagi.read_json` resolves identically in dev and exported builds.
//! - Entries are serialized in sorted-key order, which makes
//!   `GameId::from_bundle_hash` stable for identical content.
use super::walk::{for_each_data_file, for_each_lua_file};
use super::{MUSIC_EXTS, is_meta_chunk};

use std::collections::HashMap;
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;

const BUNDLE_MAGIC: &[u8; 8] = b"USAGIBND";
const EXE_MAGIC: &[u8; 8] = b"USAGIEXE";
const VERSION: u32 = 1;

#[derive(Default)]
pub struct Bundle {
    files: HashMap<String, Vec<u8>>,
}

impl Bundle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, name: impl Into<String>, data: Vec<u8>) {
        self.files.insert(name.into(), data);
    }

    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.files.get(name).map(Vec::as_slice)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    pub fn total_bytes(&self) -> usize {
        self.files.values().map(Vec::len).sum()
    }

    pub fn serialize(&self, w: &mut impl Write) -> io::Result<()> {
        w.write_all(BUNDLE_MAGIC)?;
        w.write_all(&VERSION.to_le_bytes())?;
        w.write_all(&(self.files.len() as u32).to_le_bytes())?;
        let mut entries: Vec<_> = self.files.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        for (name, data) in entries {
            let name_bytes = name.as_bytes();
            w.write_all(&(name_bytes.len() as u32).to_le_bytes())?;
            w.write_all(name_bytes)?;
            w.write_all(&(data.len() as u64).to_le_bytes())?;
            w.write_all(data)?;
        }
        Ok(())
    }

    pub fn deserialize(r: &mut impl Read) -> io::Result<Self> {
        let mut magic = [0u8; 8];
        r.read_exact(&mut magic)?;
        if &magic != BUNDLE_MAGIC {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "not a usagi bundle",
            ));
        }
        let version = read_u32(r)?;
        if version != VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unsupported bundle version {version}"),
            ));
        }
        let count = read_u32(r)?;
        let mut files = HashMap::new();
        for _ in 0..count {
            let name_len = read_u32(r)? as usize;
            let mut name_bytes = vec![0u8; name_len];
            r.read_exact(&mut name_bytes)?;
            let name = String::from_utf8(name_bytes).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "non-utf8 file name in bundle")
            })?;
            let data_len = read_u64(r)? as usize;
            let mut data = vec![0u8; data_len];
            r.read_exact(&mut data)?;
            files.insert(name, data);
        }
        Ok(Self { files })
    }

    /// Gathers the entry script, every sibling/nested `.lua`, `usagi.conf`,
    /// the three root PNGs, `sprites/*.png`, `sfx/*.wav`, `shaders/*.fs|.vs`,
    /// recognized `music/*`, and all of `data/`.
    pub fn from_project(script_path: &Path) -> io::Result<Self> {
        let mut bundle = Self::new();
        bundle.insert("main.lua", std::fs::read(script_path)?);
        let root = script_path.parent().unwrap_or_else(|| Path::new("."));

        // Compare canonical paths so an alt-named entry script isn't also
        // inserted under its source name by the walk below.
        let script_canon = std::fs::canonicalize(script_path).ok();
        for (rel, path) in walk_lua_files(root) {
            if script_canon.as_deref() == std::fs::canonicalize(&path).ok().as_deref() {
                continue;
            }
            let bytes = std::fs::read(&path)?;
            if is_meta_chunk(&bytes) {
                continue;
            }
            bundle.insert(rel, bytes);
        }

        let config = root.join("usagi.conf");
        if config.is_file() {
            bundle.insert("usagi.conf", std::fs::read(&config)?);
        }
        let sprites = root.join("sprites.png");
        if sprites.is_file() {
            bundle.insert("sprites.png", std::fs::read(&sprites)?);
        }

        let sprites_dir = root.join("sprites");
        if sprites_dir.is_dir() {
            for entry in std::fs::read_dir(&sprites_dir)?.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) != Some("png") {
                    continue;
                }
                let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                bundle.insert(format!("sprites/{name}"), std::fs::read(&p)?);
            }
        }

        let palette = root.join("palette.png");
        if palette.is_file() {
            bundle.insert("palette.png", std::fs::read(&palette)?);
        }
        let font_png = root.join("font.png");
        if font_png.is_file() {
            bundle.insert("font.png", std::fs::read(&font_png)?);
        }

        let sfx_dir = root.join("sfx");
        if sfx_dir.is_dir() {
            for entry in std::fs::read_dir(&sfx_dir)?.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) != Some("wav") {
                    continue;
                }
                let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                bundle.insert(format!("sfx/{name}"), std::fs::read(&p)?);
            }
        }

        let shaders_dir = root.join("shaders");
        if shaders_dir.is_dir() {
            for entry in std::fs::read_dir(&shaders_dir)?.flatten() {
                let p = entry.path();
                if !matches!(
                    p.extension().and_then(|e| e.to_str()),
                    Some("fs") | Some("vs")
                ) {
                    continue;
                }
                let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                bundle.insert(format!("shaders/{name}"), std::fs::read(&p)?);
            }
        }

        let music_dir = root.join("music");
        if music_dir.is_dir() {
            for entry in std::fs::read_dir(&music_dir)?.flatten() {
                let p = entry.path();
                let Some(ext) = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase)
                else {
                    continue;
                };
                if !MUSIC_EXTS.contains(&ext.as_str()) {
                    continue;
                }
                let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                bundle.insert(format!("music/{name}"), std::fs::read(&p)?);
            }
        }

        // The data walk can't use `?` inside the closure, so it latches the
        // first error and surfaces it after the walk completes.
        let data_dir = root.join("data");
        if data_dir.is_dir() {
            let mut walk_err: Option<io::Error> = None;
            for_each_data_file(&data_dir, |entry, rel| {
                if walk_err.is_some() {
                    return;
                }
                match std::fs::read(entry.path()) {
                    Ok(bytes) => bundle.insert(format!("data/{rel}"), bytes),
                    Err(e) => walk_err = Some(e),
                }
            });
            if let Some(e) = walk_err {
                return Err(e);
            }
        }
        Ok(bundle)
    }

    /// Copies `base` to `out`, appends this bundle plus the footer, and on
    /// unix marks the result executable.
    pub fn fuse(&self, base: &Path, out: &Path) -> io::Result<()> {
        std::fs::copy(base, out)?;
        let mut f = std::fs::OpenOptions::new().append(true).open(out)?;
        let start = f.metadata()?.len();
        self.serialize(&mut f)?;
        let bundle_size = f.metadata()?.len() - start;
        f.write_all(&bundle_size.to_le_bytes())?;
        f.write_all(EXE_MAGIC)?;
        drop(f);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(out)?.permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(out, perms)?;
        }
        Ok(())
    }

    pub fn load_from_path(path: &Path) -> io::Result<Self> {
        let mut f = std::fs::File::open(path)?;
        Self::deserialize(&mut f)
    }

    pub fn write_to_path(&self, path: &Path) -> io::Result<()> {
        let mut f = std::fs::File::create(path)?;
        self.serialize(&mut f)
    }

    /// `None` when the running exe isn't fused (the normal dev case).
    pub fn load_from_current_exe() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        let mut f = std::fs::File::open(&exe).ok()?;
        let size = f.metadata().ok()?.len();
        if size < 16 {
            return None;
        }
        f.seek(SeekFrom::End(-16)).ok()?;
        let mut footer = [0u8; 16];
        f.read_exact(&mut footer).ok()?;
        if &footer[8..16] != EXE_MAGIC {
            return None;
        }
        let bundle_size = u64::from_le_bytes(footer[0..8].try_into().ok()?);
        if bundle_size >= size - 16 {
            return None;
        }
        let offset: i64 = -(16 + bundle_size as i64);
        f.seek(SeekFrom::End(offset)).ok()?;
        let mut buf = vec![0u8; bundle_size as usize];
        f.read_exact(&mut buf).ok()?;
        Self::deserialize(&mut Cursor::new(buf)).ok()
    }
}

/// `(relative_path, full_path)` for every `.lua` under `root`, with `/`
/// separators on every platform.
fn walk_lua_files(root: &Path) -> Vec<(String, std::path::PathBuf)> {
    let mut out = Vec::new();
    for_each_lua_file(root, |entry| {
        let p = entry.path();
        let Ok(rel) = p.strip_prefix(root) else {
            return;
        };
        let rel_str: String = rel
            .components()
            .filter_map(|c| match c {
                std::path::Component::Normal(s) => s.to_str().map(String::from),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/");
        out.push((rel_str, p));
    });
    out
}

fn read_u32(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64(r: &mut impl Read) -> io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

#[cfg(test)]
mod tests;
