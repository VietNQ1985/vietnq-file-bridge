//! RustyFiles directory engine, ported to this application's windows-rs version.
//! See PROVENANCE.md and LICENSE. Presentation remains in the existing v13 UI.
pub mod listing;
pub mod netprobe;
pub mod wide;

// Compact listing model adapted from rf-core/src/entry.rs. Folder display names
// stay literal to preserve the Arito and v13 interfaces.
pub mod attrs {
    pub const DIRECTORY: u32 = 0x10;
    pub const REPARSE_POINT: u32 = 0x400;
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Dir,
    File,
}
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    pub size: u64,
    pub created_ms: i64,
    pub modified_ms: i64,
    pub attrs: u32,
    pub link: bool,
}
impl Entry {
    pub fn is_dir(&self) -> bool {
        self.kind == EntryKind::Dir
    }
}

pub mod localized {
    use super::wide::wide;
    use std::path::Path;
    use windows::core::PCWSTR;
    /// Ported from rf-win/localized.rs; no network metadata request.
    pub fn is_network(p: &Path) -> bool {
        let s = p.to_string_lossy();
        let b = s.as_bytes();
        if s.starts_with(r"\\?\UNC\") || (s.starts_with(r"\\") && !s.starts_with(r"\\?\")) {
            return true;
        }
        let letter = match b {
            [l, b':', ..] => *l,
            [b'\\', b'\\', b'?', b'\\', l, b':', ..] => *l,
            _ => return false,
        };
        let root = wide(format!("{}:\\", letter as char));
        unsafe { windows::Win32::Storage::FileSystem::GetDriveTypeW(PCWSTR(root.as_ptr())) == 4 }
    }
}
