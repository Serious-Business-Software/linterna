//! Palm Resource Database (`.prc`) binary encoder and parser.
//!
//! Layout per the Palm File Format Specification:
//! - 78-byte big-endian database header (`dmHdrAttrResDB = 0x0001` set in attributes)
//! - `num_records` x 10-byte resource entries (`[u8; 4]` kind, `u16` id, `u32` file offset)
//! - 2-byte zero pad aligning the first resource payload to an even file offset (Palm OS Data Manager aligns chunks on install)
//! - Concatenated resource payloads, each bounded by [`MAX_RESOURCE_BYTES`].

use anyhow::{Result, bail, ensure};

/// Palm OS Data Manager single-chunk limit for `.prc` resources (just under 64 KiB).
pub const MAX_RESOURCE_BYTES: usize = 65_500;
/// Database attribute bit marking a `.prc` resource database (`dmHdrAttrResDB`).
pub const ATTR_RES_DB: u16 = 0x0001;
const HEADER_LEN: usize = 78;
const ENTRY_LEN: usize = 10;
const PAD_LEN: usize = 2;

/// One resource record inside a Palm `.prc` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrcResource {
    pub kind: [u8; 4],
    pub id: u16,
    pub data: Vec<u8>,
}

/// In-memory representation of a Palm `.prc` resource database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrcDatabase {
    pub name: String,
    pub attributes: u16,
    pub version: u16,
    pub creation_date: u32,
    pub modification_date: u32,
    pub db_type: [u8; 4],
    pub creator: [u8; 4],
    pub resources: Vec<PrcResource>,
}

impl PrcDatabase {
    /// Creates an empty `.prc` resource database with validated header fields.
    pub fn new(name: &str, db_type: [u8; 4], creator: [u8; 4]) -> Result<Self> {
        ensure!(
            !name.is_empty() && name.len() <= 31 && name.is_ascii() && !name.contains('\0'),
            "PRC database name must be 1..=31 non-NUL ASCII bytes, got {name:?}"
        );
        Ok(Self {
            name: name.to_string(),
            attributes: ATTR_RES_DB,
            version: 1,
            creation_date: 0,
            modification_date: 0,
            db_type,
            creator,
            resources: Vec::new(),
        })
    }

    /// Appends a resource record, enforcing the 65,500-byte chunk limit and unique `(kind, id)`.
    pub fn add_resource(&mut self, kind: [u8; 4], id: u16, data: Vec<u8>) -> Result<()> {
        ensure!(
            data.len() <= MAX_RESOURCE_BYTES,
            "PRC resource {:?} #{} is {} bytes, exceeding the {} byte Palm OS chunk limit",
            String::from_utf8_lossy(&kind),
            id,
            data.len(),
            MAX_RESOURCE_BYTES
        );
        if self.find(kind, id).is_some() {
            bail!(
                "duplicate PRC resource {:?} #{}",
                String::from_utf8_lossy(&kind),
                id
            );
        }
        self.resources.push(PrcResource { kind, id, data });
        Ok(())
    }

    /// Finds a resource by its 4-byte type tag and 16-bit numeric ID.
    pub fn find(&self, kind: [u8; 4], id: u16) -> Option<&PrcResource> {
        self.resources.iter().find(|r| r.kind == kind && r.id == id)
    }

    /// Encodes the database into deterministic big-endian `.prc` bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        ensure!(
            self.attributes & ATTR_RES_DB != 0,
            "PRC database attributes must set dmHdrAttrResDB (0x0001)"
        );
        let count = u16::try_from(self.resources.len())
            .map_err(|_| anyhow::anyhow!("too many PRC resources: {}", self.resources.len()))?;
        let data_start = HEADER_LEN + self.resources.len() * ENTRY_LEN + PAD_LEN;
        let total_payload: usize = self.resources.iter().map(|r| r.data.len()).sum();
        let mut out = Vec::with_capacity(data_start + total_payload);

        let mut name_buf = [0u8; 32];
        let raw_name = self.name.as_bytes();
        ensure!(
            !self.name.is_empty()
                && self.name.len() <= 31
                && self.name.is_ascii()
                && !self.name.contains('\0'),
            "invalid PRC database name: {:?}",
            self.name
        );
        for res in &self.resources {
            ensure!(
                res.data.len() <= MAX_RESOURCE_BYTES,
                "PRC resource {:?} #{} exceeds {} bytes",
                String::from_utf8_lossy(&res.kind),
                res.id,
                MAX_RESOURCE_BYTES
            );
        }
        name_buf[..raw_name.len()].copy_from_slice(raw_name);
        out.extend_from_slice(&name_buf);
        out.extend_from_slice(&self.attributes.to_be_bytes());
        out.extend_from_slice(&self.version.to_be_bytes());
        out.extend_from_slice(&self.creation_date.to_be_bytes());
        out.extend_from_slice(&self.modification_date.to_be_bytes());
        out.extend_from_slice(&0u32.to_be_bytes()); // last_backup_date
        out.extend_from_slice(&0u32.to_be_bytes()); // modification_number
        out.extend_from_slice(&0u32.to_be_bytes()); // app_info_id
        out.extend_from_slice(&0u32.to_be_bytes()); // sort_info_id
        out.extend_from_slice(&self.db_type);
        out.extend_from_slice(&self.creator);
        out.extend_from_slice(&0u32.to_be_bytes()); // unique_id_seed
        out.extend_from_slice(&0u32.to_be_bytes()); // next_record_list_id
        out.extend_from_slice(&count.to_be_bytes());

        let mut offset = u32::try_from(data_start)
            .map_err(|_| anyhow::anyhow!("PRC header exceeds 32-bit offset"))?;
        for res in &self.resources {
            out.extend_from_slice(&res.kind);
            out.extend_from_slice(&res.id.to_be_bytes());
            out.extend_from_slice(&offset.to_be_bytes());
            let len = u32::try_from(res.data.len())
                .map_err(|_| anyhow::anyhow!("PRC resource exceeds 32-bit length"))?;
            offset = offset
                .checked_add(len)
                .ok_or_else(|| anyhow::anyhow!("PRC file size overflows u32"))?;
        }
        out.extend_from_slice(&[0u8; PAD_LEN]);
        for res in &self.resources {
            out.extend_from_slice(&res.data);
        }
        Ok(out)
    }

    /// Parses and validates a `.prc` resource database from bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.len() >= HEADER_LEN,
            "PRC truncated: {} bytes (need at least {HEADER_LEN})",
            bytes.len()
        );
        let name_end = bytes[..32].iter().position(|&b| b == 0).unwrap_or(32);
        ensure!(name_end > 0 && name_end <= 31, "invalid PRC database name");
        let name = std::str::from_utf8(&bytes[..name_end])
            .map_err(|_| anyhow::anyhow!("non-UTF8 PRC database name"))?;
        let attributes = read_u16(bytes, 32);
        ensure!(
            attributes & ATTR_RES_DB != 0,
            "not a Palm resource database (missing dmHdrAttrResDB bit 0x0001)"
        );
        let version = read_u16(bytes, 34);
        let creation_date = read_u32(bytes, 36);
        let modification_date = read_u32(bytes, 40);
        let db_type: [u8; 4] = bytes[60..64].try_into().expect("4-byte db_type");
        let creator: [u8; 4] = bytes[64..68].try_into().expect("4-byte creator");
        let count = usize::from(read_u16(bytes, 76));

        let table_end = HEADER_LEN + count * ENTRY_LEN;
        ensure!(
            bytes.len() >= table_end,
            "PRC resource table truncated at {count} entries"
        );
        let mut entries = Vec::with_capacity(count);
        for i in 0..count {
            let base = HEADER_LEN + i * ENTRY_LEN;
            let kind: [u8; 4] = bytes[base..base + 4].try_into().expect("4-byte kind");
            let id = read_u16(bytes, base + 4);
            let off = read_u32(bytes, base + 6) as usize;
            ensure!(
                off >= table_end && off <= bytes.len(),
                "PRC resource #{i} offset {off} out of range ({table_end}..={})",
                bytes.len()
            );
            entries.push((kind, id, off));
        }

        let mut db = Self::new(name, db_type, creator)?;
        db.attributes = attributes;
        db.version = version;
        db.creation_date = creation_date;
        db.modification_date = modification_date;
        for i in 0..entries.len() {
            let (kind, id, start) = entries[i];
            let end = entries.get(i + 1).map_or(bytes.len(), |e| e.2);
            ensure!(
                end >= start,
                "PRC resource offsets are not monotonic ({start} > {end})"
            );
            db.add_resource(kind, id, bytes[start..end].to_vec())?;
        }
        Ok(db)
    }
}

fn read_u16(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}
