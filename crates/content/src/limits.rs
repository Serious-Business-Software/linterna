//! Caps on what a pack and a content set may hold (contract rule 4).

const MIB: u64 = 1024 * 1024;

/// Caps every reader checks before it allocates. [`Limits::DEFAULT`] is the engine's; a host may lower any of them
/// with [`Limits::new`], never raise them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Uncompressed file data per pack.
    pub pack_bytes: u64,
    /// Bytes per file.
    pub file_bytes: u64,
    /// Files per pack, in either form.
    pub files: u32,
    /// Entries walked in a pack folder: files, folders and skipped names.
    pub entries: u32,
    /// Bytes of `pack.json`.
    pub manifest_bytes: u32,
    /// Mods per pack.
    pub mods: u32,
    /// Bytes per WebAssembly module.
    pub module_bytes: u64,
    /// Packs per content set.
    pub packs: u32,
    /// File data per content set.
    pub set_bytes: u64,
    /// Mods per content set.
    pub set_mods: u32,
}

impl Limits {
    pub const DEFAULT: Limits = Limits {
        pack_bytes: 512 * MIB,
        file_bytes: 128 * MIB,
        files: 65_536,
        entries: 131_072,
        manifest_bytes: 64 * 1024,
        mods: 16,
        module_bytes: 4 * MIB,
        packs: 64,
        set_bytes: 2048 * MIB,
        set_mods: 64,
    };

    /// `wanted` with every cap clamped to at most the engine's default.
    pub fn new(wanted: Limits) -> Limits {
        let d = Limits::DEFAULT;
        Limits {
            pack_bytes: wanted.pack_bytes.min(d.pack_bytes),
            file_bytes: wanted.file_bytes.min(d.file_bytes),
            files: wanted.files.min(d.files),
            entries: wanted.entries.min(d.entries),
            manifest_bytes: wanted.manifest_bytes.min(d.manifest_bytes),
            mods: wanted.mods.min(d.mods),
            module_bytes: wanted.module_bytes.min(d.module_bytes),
            packs: wanted.packs.min(d.packs),
            set_bytes: wanted.set_bytes.min(d.set_bytes),
            set_mods: wanted.set_mods.min(d.set_mods),
        }
    }
}

impl Default for Limits {
    fn default() -> Limits {
        Limits::DEFAULT
    }
}
