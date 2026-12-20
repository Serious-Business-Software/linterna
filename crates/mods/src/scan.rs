//! The first look at a module's bytes (rule 21): a non-validating parse that refuses what the interpreter should
//! never see and counts what instantiation costs.

use std::collections::BTreeSet;
use wasmparser::{ElementItems, Encoding, Parser, Payload, TypeRef};

/// What a module declares, from its bytes alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Scan {
    pub imports: u32,
    pub exports: u32,
    pub types: u32,
    pub functions: u32,
    pub globals: u32,
    pub element_items: u32,
    pub table_elements: u32,
    /// The defined memory's initial pages (0 with none).
    pub pages: u32,
    pub data_bytes: u64,
}

impl Scan {
    /// Fuel that instantiating the module costs on every call (rule 22).
    pub fn charge(&self) -> u64 {
        let items = [
            self.imports,
            self.functions,
            self.globals,
            self.element_items,
            self.table_elements,
        ];
        let items: u64 = items.iter().map(|&n| u64::from(n)).sum();
        // The interpreter builds every export and type again on each call; the base covers a small module's.
        let extra = [self.exports, self.types].map(|n| u64::from(n.saturating_sub(FREE_PER_KIND)));
        2_000
            + 512 * u64::from(self.pages)
            + self.data_bytes / 16
            + 8 * (items + extra[0] + extra[1])
    }
}

pub(crate) const MAX_IMPORTS: u32 = 256;
pub(crate) const MAX_EXPORTS: u32 = 256;
pub(crate) const MAX_TYPES: u32 = 1024;
/// Exports and types the charge's base already pays for, each.
const FREE_PER_KIND: u32 = 16;
pub(crate) const MAX_FUNCTIONS: u32 = 4096;
/// `EnforcedLimits::strict()` allows 1,000 globals and data segments, so the scan matches it.
pub(crate) const MAX_GLOBALS: u32 = 1000;
pub(crate) const MAX_ELEMENT_ITEMS: u32 = 4096;
pub(crate) const MAX_DATA_SEGMENTS: u32 = 1000;
pub(crate) const MAX_TABLE_ELEMENTS: u64 = 1024;

fn cap(what: &str, count: u64, max: u32) -> Result<(), String> {
    if count > u64::from(max) {
        return Err(format!(
            "declares {count} {what}, more than the limit of {max}"
        ));
    }
    Ok(())
}

/// Scans `bytes`; an error names the problem and, for unreadable bytes, the offset.
pub(crate) fn scan(bytes: &[u8]) -> Result<Scan, String> {
    let mut s = Scan::default();
    let (mut imports, mut items, mut segments, mut tables) = (BTreeSet::new(), 0u64, 0u64, 0u32);
    // The non-validating parser accepts a section twice; a cap per section would then not bound the module.
    let mut seen = BTreeSet::new();
    let unreadable = |e: wasmparser::BinaryReaderError| {
        format!(
            "is not a readable WebAssembly module (at byte {}: {})",
            e.offset(),
            e.message()
        )
    };
    for payload in Parser::new(0).parse_all(bytes) {
        let payload = payload.map_err(unreadable)?;
        if let Some((id, _)) = payload.as_section()
            && id != 0
            && !seen.insert(id)
        {
            return Err(format!("repeats section {id}"));
        }
        match payload {
            Payload::Version { num, encoding, .. } if encoding != Encoding::Module || num != 1 => {
                return Err("is not a WebAssembly 1 module".into());
            }
            Payload::ImportSection(reader) => {
                cap("imports", u64::from(reader.count()), MAX_IMPORTS)?;
                for import in reader {
                    let import = import.map_err(unreadable)?;
                    let key = (import.module.to_string(), import.name.to_string());
                    if matches!(import.ty, TypeRef::Table(_)) {
                        tables += 1;
                    }
                    if !imports.insert(key) {
                        return Err(format!("imports {}.{} twice", import.module, import.name));
                    }
                }
            }
            Payload::FunctionSection(r) => s.functions = r.count(),
            Payload::TypeSection(r) => s.types = r.count(),
            Payload::ExportSection(r) => s.exports = r.count(),
            Payload::GlobalSection(r) => s.globals = r.count(),
            Payload::TableSection(reader) => {
                for table in reader {
                    tables += 1;
                    let initial = table.map_err(unreadable)?.ty.initial;
                    if initial > MAX_TABLE_ELEMENTS {
                        return Err(format!(
                            "declares a table of {initial} elements, more than the limit of {MAX_TABLE_ELEMENTS}"
                        ));
                    }
                    s.table_elements = initial as u32;
                }
            }
            Payload::MemorySection(reader) => {
                for memory in reader {
                    let initial = memory.map_err(unreadable)?.initial;
                    s.pages = u32::try_from(initial).unwrap_or(u32::MAX);
                }
            }
            Payload::ElementSection(reader) => {
                for element in reader {
                    items += u64::from(match element.map_err(unreadable)?.items {
                        ElementItems::Functions(f) => f.count(),
                        ElementItems::Expressions(_, e) => e.count(),
                    });
                    cap("element items", items, MAX_ELEMENT_ITEMS)?;
                }
            }
            Payload::DataSection(reader) => {
                for data in reader {
                    segments += 1;
                    cap("data segments", segments, MAX_DATA_SEGMENTS)?;
                    s.data_bytes += data.map_err(unreadable)?.data.len() as u64;
                }
            }
            Payload::UnknownSection { id, .. } => {
                return Err(format!("has an unknown section {id}"));
            }
            _ => {}
        }
        if tables > 1 {
            return Err("declares more than one table".into());
        }
    }
    s.imports = imports.len() as u32;
    s.element_items = items as u32;
    cap("functions", u64::from(s.functions), MAX_FUNCTIONS)?;
    cap("globals", u64::from(s.globals), MAX_GLOBALS)?;
    cap("exports", u64::from(s.exports), MAX_EXPORTS)?;
    cap("types", u64::from(s.types), MAX_TYPES)?;
    Ok(s)
}
