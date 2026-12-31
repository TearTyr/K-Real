use std::cell::Cell;
use std::rc::Rc;

use crate::error::KError;

/// A backstop: the memory limit normally stops a program first.
const MAX_SYMBOLS: usize = 1 << 26;
/// Lookups of new texts to risk after a key was found.
const HUNCHES: u8 = 4;
/// What a symbol costs besides its text: handles, hash and table slot.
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

/// Spreads a small integer key over the low bits of the result.
#[inline(always)]
pub fn hash_id(id: u32) -> u32 {
    let h = id.wrapping_mul(0x9e37_79b9);
    h ^ (h >> 16)
}

/// Hashes text eight bytes at a time. Up to eight bytes, two texts of the same
/// length never share a hash: every step below can be undone.
#[inline(always)]
fn hash_text(bytes: &[u8]) -> u64 {
    let mix = |h: u64, word: u64| (h.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    let mut h = bytes.len() as u64;
    let mut rest = bytes;
    while let Some((word, after)) = rest.split_first_chunk::<8>() {
        h = mix(h, u64::from_le_bytes(*word));
        rest = after;
    }
    let last = if let (Some(a), Some(b)) = (rest.first_chunk::<4>(), rest.last_chunk::<4>()) {
        u64::from(u32::from_le_bytes(*a)) << 32 | u64::from(u32::from_le_bytes(*b))
    } else if let (Some(&a), Some(&b)) = (rest.first(), rest.last()) {
        u64::from(a) << 16 | u64::from(rest[rest.len() / 2]) << 8 | u64::from(b)
    } else {
        0
    };
    mix(h, last)
}

/// The low bits pick a table slot, so mix the high ones into them.
#[inline(always)]
fn fold(hash: u64) -> u32 {
    (hash ^ (hash >> 32)) as u32
}

/// Marks a free slot in an `IdTable`.
pub const NO_ID: u32 = u32::MAX;

/// Open-addressing hash table of `u32` ids. The caller keeps the keys, supplies
/// their hashes and compares them, so one small type serves symbols, shapes and maps.
#[derive(Debug, Clone, Default)]
pub struct IdTable {
    /// Empty, or a power of two at least twice the number of ids.
    slots: Vec<u32>,
    used: usize,
}

impl IdTable {
    /// The slot holding the id for which `same` is `Some(true)`, with that id.
    /// Without one, the free slot where it belongs, with `NO_ID`. `same` gives
    /// `None` for `NO_ID`, which is out of range for every caller.
    #[inline(always)]
    pub fn probe(&self, hash: u32, same: impl Fn(u32) -> Option<bool>) -> (usize, u32) {
        let mask = self.slots.len().wrapping_sub(1);
        let mut at = hash as usize & mask;
        while let Some(&id) = self.slots.get(at) {
            match same(id) {
                Some(false) => at = (at + 1) & mask,
                Some(true) => return (at, id),
                None => break,
            }
        }
        (at, NO_ID)
    }

    /// Points a slot that already holds an id at another one.
    #[inline]
    pub fn replace(&mut self, slot: usize, id: u32) {
        self.slots[slot] = id;
    }

    /// Fills the free slot `probe` found. Returns false, without storing the id,
    /// when the table is full and must be rebuilt with `reset` and `place`.
    #[inline]
    pub fn fill(&mut self, slot: usize, id: u32) -> bool {
        if (self.used + 1) * 2 > self.slots.len() {
            return false;
        }
        self.slots[slot] = id;
        self.used += 1;
        true
    }

    /// Empties the table and makes room for `count` ids and some more.
    #[inline(never)]
    pub fn reset(&mut self, count: usize) {
        let size = (count * 3).next_power_of_two().max(8);
        self.slots.clear();
        self.slots.resize(size, NO_ID);
        self.used = 0;
    }

    /// Adds an id that is known not to be in the table, right after `reset`.
    #[inline]
    pub fn place(&mut self, hash: u32, id: u32) {
        let (slot, _) = self.probe(hash, |id| (id != NO_ID).then_some(false));
        self.slots[slot] = id;
        self.used += 1;
    }
}

/// Global string interner storing deduplicated strings with memoized hashes.
pub struct Interner {
    strings: Vec<Rc<str>>,
    hashes: Vec<u64>,
    table: IdTable,
    bytes: usize,
    /// How many more new texts are worth looking up: see `likely_key`.
    hunches: Cell<u8>,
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
            table: IdTable::default(),
            bytes: 0,
            hunches: Cell::new(0),
        };
        let _ = this.intern("", 0);
        this
    }

    pub fn intern(&mut self, s: &str, line: usize) -> Result<SymId, KError> {
        let (hash, slot, id) = self.probe(s.as_bytes());
        if id != NO_ID {
            return Ok(SymId(id));
        }
        if self.strings.len() >= MAX_SYMBOLS {
            return Err(KError::runtime("Interned symbol limit exceeded", line));
        }
        let id = self.strings.len() as u32;
        self.bytes += s.len() + SYMBOL_BYTES;
        self.strings.push(Rc::from(s));
        self.hashes.push(hash);
        if !self.table.fill(slot, id) {
            self.table.reset(self.hashes.len());
            for (id, &hash) in self.hashes.iter().enumerate() {
                self.table.place(fold(hash), id as u32);
            }
        }
        Ok(SymId(id))
    }

    pub fn lookup(&self, s: &str) -> Option<SymId> {
        self.lookup_bytes(s.as_bytes())
    }

    #[inline]
    pub fn lookup_bytes(&self, bytes: &[u8]) -> Option<SymId> {
        let (_, _, id) = self.probe(bytes);
        if id == NO_ID {
            return None;
        }
        self.hunches.set(HUNCHES);
        Some(SymId(id))
    }

    /// The symbol for a text just built, if it seems to be a map key. Programs
    /// that look up built keys, like `"k{i % 500}"`, get there without a new
    /// object. Few lookups are wasted on others: a miss uses up a hunch, and
    /// only finding a key brings hunches back.
    #[inline]
    pub fn likely_key(&self, bytes: &[u8]) -> Option<SymId> {
        let left = self.hunches.get().checked_sub(1)?;
        self.hunches.set(left);
        self.lookup_bytes(bytes)
    }

    /// The hash of `bytes`, then what `IdTable::probe` found.
    #[inline(never)]
    fn probe(&self, bytes: &[u8]) -> (u64, usize, u32) {
        let hash = hash_text(bytes);
        let (slot, id) = self.table.probe(fold(hash), |id| {
            let known = *self.hashes.get(id as usize)?;
            let text = self.strings.get(id as usize)?.as_bytes();
            Some(known == hash && text.len() == bytes.len() && (bytes.len() <= 8 || text == bytes))
        });
        (hash, slot, id)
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
}
