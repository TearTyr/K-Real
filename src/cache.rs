use std::collections::HashMap;

use crate::error::KError;
use crate::fasthash::crc32;

pub const CACHE_MAGIC: &[u8; 4] = b"KRS\x01";
const CACHE_HEADER_BYTES: usize = 12;
const MAX_ENTRY_BYTES: usize = 16 * 1024 * 1024;

/// Content-addressed compilation artifact keyed by source SHA-256 and compiler version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreEntry {
    pub compiler_version: String,
    pub source_hash: String,
    pub iface_hash: String,
    pub body_hash: String,
    pub caps: u8,
    pub gec_bytes: Vec<u8>,
}

/// In-memory cache shared across native CLI and `wasm32` hosts.
#[derive(Debug, Default)]
pub struct StoreCache {
    entries: HashMap<String, StoreEntry>,
}

impl StoreCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, entry: StoreEntry) {
        self.entries.insert(entry.source_hash.clone(), entry);
    }

    pub fn get(&self, source_hash: &str, compiler_version: &str) -> Option<&StoreEntry> {
        let entry = self.entries.get(source_hash)?;
        (entry.compiler_version == compiler_version).then_some(entry)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

pub fn encode_entry(entry: &StoreEntry) -> Result<Vec<u8>, KError> {
    let mut payload = Vec::new();
    write_str(&mut payload, &entry.compiler_version)?;
    write_str(&mut payload, &entry.source_hash)?;
    write_str(&mut payload, &entry.iface_hash)?;
    write_str(&mut payload, &entry.body_hash)?;
    payload.push(entry.caps);
    let glen = u32::try_from(entry.gec_bytes.len())
        .map_err(|_| KError::io("Cache artifact exceeds u32 length"))?;
    payload.extend_from_slice(&glen.to_le_bytes());
    payload.extend_from_slice(&entry.gec_bytes);
    if payload.len() > MAX_ENTRY_BYTES {
        return Err(KError::io("Cache entry exceeds 16 MiB limit"));
    }
    let checksum = crc32(&payload);
    let mut out = Vec::with_capacity(CACHE_HEADER_BYTES + payload.len());
    out.extend_from_slice(CACHE_MAGIC);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

pub fn decode_entry(
    bytes: &[u8],
    expected_source_hash: &str,
    expected_version: &str,
) -> Result<StoreEntry, KError> {
    if bytes.len() < CACHE_HEADER_BYTES || bytes.len() > MAX_ENTRY_BYTES + CACHE_HEADER_BYTES {
        return Err(KError::io("Invalid cache entry size"));
    }
    if &bytes[..4] != CACHE_MAGIC {
        return Err(KError::io("Invalid cache magic header"));
    }
    let payload_len = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let want_crc = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if payload_len != bytes.len() - CACHE_HEADER_BYTES {
        return Err(KError::io("Corrupted cache entry length"));
    }
    let payload = &bytes[CACHE_HEADER_BYTES..];
    if crc32(payload) != want_crc {
        return Err(KError::io("Corrupted cache entry checksum"));
    }
    let mut pos = 0usize;
    let compiler_version = read_str(payload, &mut pos)?;
    let source_hash = read_str(payload, &mut pos)?;
    let iface_hash = read_str(payload, &mut pos)?;
    let body_hash = read_str(payload, &mut pos)?;
    let caps = *payload
        .get(pos)
        .ok_or_else(|| KError::io("Truncated cache entry caps"))?;
    pos += 1;
    let glen_bytes = payload
        .get(pos..pos.saturating_add(4))
        .ok_or_else(|| KError::io("Truncated cache artifact length"))?;
    let glen =
        u32::from_le_bytes([glen_bytes[0], glen_bytes[1], glen_bytes[2], glen_bytes[3]]) as usize;
    pos += 4;
    let gec_bytes = payload
        .get(pos..pos.saturating_add(glen))
        .ok_or_else(|| KError::io("Truncated cache artifact bytes"))?
        .to_vec();
    pos += glen;
    if pos != payload.len() {
        return Err(KError::io("Unexpected trailing bytes in cache entry"));
    }
    if compiler_version != expected_version {
        return Err(KError::io("Stale cache compiler version"));
    }
    if source_hash != expected_source_hash {
        return Err(KError::io("Cache source hash mismatch"));
    }
    Ok(StoreEntry {
        compiler_version,
        source_hash,
        iface_hash,
        body_hash,
        caps,
        gec_bytes,
    })
}

fn write_str(out: &mut Vec<u8>, s: &str) -> Result<(), KError> {
    let len = u32::try_from(s.len()).map_err(|_| KError::io("Cache string too long"))?;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(s.as_bytes());
    Ok(())
}

fn read_str(buf: &[u8], pos: &mut usize) -> Result<String, KError> {
    let len_bytes = buf
        .get(*pos..pos.saturating_add(4))
        .ok_or_else(|| KError::io("Truncated cache string length"))?;
    let len = u32::from_le_bytes([len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3]]) as usize;
    *pos += 4;
    let end = pos
        .checked_add(len)
        .ok_or_else(|| KError::io("Cache string overflow"))?;
    let slice = buf
        .get(*pos..end)
        .ok_or_else(|| KError::io("Truncated cache string"))?;
    *pos = end;
    std::str::from_utf8(slice)
        .map(ToString::to_string)
        .map_err(|_| KError::io("Invalid UTF-8 in cache entry"))
}
