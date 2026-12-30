use std::rc::Rc;

use crate::error::KError;
use crate::fasthash::FastMap;

/// A backstop: the memory limit normally stops a program first.
const MAX_SYMBOLS: usize = 1 << 26;
/// What a symbol costs besides its text: handles, hash and bucket.
const SYMBOL_BYTES: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SymId(pub u32);

pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Global string interner storing deduplicated strings with memoized 64-bit hashes.
pub struct Interner {
    strings: Vec<Rc<str>>,
    hashes: Vec<u64>,
    /// The newest symbol for each hash. `older` chains the rest, if any.
    buckets: FastMap<u64, SymId>,
    older: Vec<u32>,
    bytes: usize,
}

impl Default for Interner {
    fn default() -> Self {
        Self::new()
    }
}

impl Interner {
    pub fn new() -> Self {
        let mut this = Self {
            strings: Vec::with_capacity(64),
            hashes: Vec::with_capacity(64),
            buckets: FastMap::with_capacity_and_hasher(64, Default::default()),
            older: Vec::with_capacity(64),
            bytes: 0,
        };
        let _ = this.intern_inner("");
        this
    }

    pub fn intern(&mut self, s: &str, line: usize) -> Result<SymId, KError> {
        let hash = fnv1a_64(s.as_bytes());
        if let Some(id) = self.find(hash, s.as_bytes()) {
            return Ok(id);
        }
        if self.strings.len() >= MAX_SYMBOLS {
            return Err(KError::runtime("Interned symbol limit exceeded", line));
        }
        Ok(self.push_new(s, hash))
    }

    pub fn lookup(&self, s: &str) -> Option<SymId> {
        self.lookup_bytes(s.as_bytes())
    }

    #[inline]
    pub fn lookup_bytes(&self, bytes: &[u8]) -> Option<SymId> {
        self.find(fnv1a_64(bytes), bytes)
    }

    #[inline]
    fn find(&self, hash: u64, bytes: &[u8]) -> Option<SymId> {
        let mut at = self.buckets.get(&hash)?.0;
        while let Some(s) = self.strings.get(at as usize) {
            if s.as_bytes() == bytes {
                return Some(SymId(at));
            }
            at = self.older[at as usize];
        }
        None
    }

    pub fn get(&self, id: SymId) -> &str {
        self.strings.get(id.0 as usize).map_or("", |s| &**s)
    }

    /// A shared handle to a symbol's text: cloning it does not copy the string.
    pub fn shared(&self, id: SymId) -> Option<Rc<str>> {
        self.strings.get(id.0 as usize).cloned()
    }

    pub fn hash_of(&self, id: SymId) -> u64 {
        self.hashes.get(id.0 as usize).copied().unwrap_or(0)
    }

    /// Estimated memory held. Symbols live as long as the program.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.strings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.strings.is_empty()
    }

    fn intern_inner(&mut self, s: &str) -> SymId {
        let hash = fnv1a_64(s.as_bytes());
        self.push_new(s, hash)
    }

    fn push_new(&mut self, s: &str, hash: u64) -> SymId {
        let id = SymId(self.strings.len() as u32);
        self.bytes += s.len() + SYMBOL_BYTES;
        self.strings.push(Rc::from(s));
        self.hashes.push(hash);
        let previous = self.buckets.insert(hash, id);
        self.older.push(previous.map_or(u32::MAX, |p| p.0));
        id
    }
}
