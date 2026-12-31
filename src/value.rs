use std::rc::Rc;

use crate::fasthash::FastMap;
use crate::intern::{IdTable, NO_ID, SymId, hash_id};
use crate::shape::{ShapeId, ShapeTable};

pub const BUILTIN_NAMES: [&str; 6] = ["len", "type_of", "text", "num", "range", "input"];
pub const MODULE_NAMES: [&str; 9] = [
    "math", "json", "sys", "fs", "random", "dom", "bit", "path", "py",
];

pub const MOD_MATH: u16 = 0;
pub const MOD_JSON: u16 = 1;
pub const MOD_SYS: u16 = 2;
pub const MOD_FS: u16 = 3;
pub const MOD_RANDOM: u16 = 4;
pub const MOD_DOM: u16 = 5;
pub const MOD_BIT: u16 = 6;
pub const MOD_PATH: u16 = 7;
pub const MOD_PY: u16 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FuncId(pub u32);

/// Compact 16-byte Copy value with 4-byte arena handles and full 64-bit int/float.
#[derive(Debug, Clone, Copy)]
pub enum Value {
    None,
    Uninit,
    Bool(bool),
    Int(i64),
    Float(f64),
    Sym(SymId),
    Obj(ObjId),
    Fn(FuncId),
    Builtin(u16),
    Module(u16),
}

const _: () = assert!(std::mem::size_of::<Value>() == 16);

/// A map that keeps insertion order. Removing a key leaves `Value::Uninit` in its
/// place. Once such gaps outnumber the live entries, `remove` closes them.
#[derive(Debug, Clone, Default)]
pub struct OrderedMap {
    entries: Vec<(SymId, Value)>,
    /// Finds the newest entry for a key. It may be a gap.
    index: IdTable,
    live: usize,
}

impl OrderedMap {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline(always)]
    fn find(&self, key: SymId) -> (usize, u32) {
        self.index.probe(hash_id(key.0), |at| {
            Some(self.entries.get(at as usize)?.0 == key)
        })
    }

    pub fn insert(&mut self, key: SymId, val: Value) {
        let (slot, at) = self.find(key);
        if let Some((_, old)) = self.entries.get_mut(at as usize)
            && !matches!(old, Value::Uninit)
        {
            *old = val;
            return;
        }
        let end = self.entries.len() as u32;
        self.entries.push((key, val));
        self.live += 1;
        if at != NO_ID {
            // A removed key comes back at the end.
            self.index.replace(slot, end);
        } else if !self.index.fill(slot, end) {
            self.rebuild();
        }
    }

    /// Closes the gaps and indexes what is left.
    #[inline(never)]
    fn rebuild(&mut self) {
        self.entries.retain(|(_, v)| !matches!(v, Value::Uninit));
        self.index.reset(self.entries.len());
        for (at, (key, _)) in self.entries.iter().enumerate() {
            self.index.place(hash_id(key.0), at as u32);
        }
    }

    pub fn remove(&mut self, key: SymId) -> Option<Value> {
        let (_, at) = self.find(key);
        let (_, slot) = self.entries.get_mut(at as usize)?;
        let val = std::mem::replace(slot, Value::Uninit);
        if matches!(val, Value::Uninit) {
            return None;
        }
        self.live -= 1;
        if self.entries.len() > 32 && self.entries.len() > self.live * 2 {
            self.rebuild();
        }
        Some(val)
    }

    #[inline]
    pub fn get(&self, key: SymId) -> Option<Value> {
        let (_, at) = self.find(key);
        match self.entries.get(at as usize) {
            Some(&(_, val)) if !matches!(val, Value::Uninit) => Some(val),
            _ => None,
        }
    }

    pub fn contains_key(&self, key: SymId) -> bool {
        self.get(key).is_some()
    }

    pub fn len(&self) -> usize {
        self.live
    }

    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    pub fn keys(&self) -> Vec<Value> {
        let mut out = Vec::with_capacity(self.live);
        out.extend(self.entries().map(|(k, _)| Value::Sym(k)));
        out
    }

    pub fn values(&self) -> Vec<Value> {
        let mut out = Vec::with_capacity(self.live);
        out.extend(self.entries().map(|(_, v)| v));
        out
    }

    pub fn entries(&self) -> impl Iterator<Item = (SymId, Value)> + '_ {
        let live = |&(_, v): &(SymId, Value)| !matches!(v, Value::Uninit);
        self.entries.iter().copied().filter(live)
    }

    /// Entry slots in use, counting the gaps.
    pub fn slots(&self) -> usize {
        self.entries.len()
    }
}

/// Dynamic maps use hidden shapes up to 16 keys and fall back cleanly to dictionary mode.
#[derive(Debug, Clone)]
pub enum MapRepr {
    Shaped { shape: ShapeId, slots: Vec<Value> },
    Dict(Box<OrderedMap>),
}

impl Default for MapRepr {
    fn default() -> Self {
        Self::new()
    }
}

impl MapRepr {
    pub fn new() -> Self {
        Self::Shaped {
            shape: ShapeId(0),
            slots: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Shaped { slots, .. } => slots.len(),
            Self::Dict(d) => d.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, key: SymId, shapes: &ShapeTable) -> Option<Value> {
        match self {
            Self::Shaped { shape, slots } => shapes
                .field_offset(*shape, key)
                .and_then(|off| slots.get(off as usize).copied()),
            Self::Dict(d) => d.get(key),
        }
    }

    pub fn contains_key(&self, key: SymId, shapes: &ShapeTable) -> bool {
        match self {
            Self::Shaped { shape, .. } => shapes.field_offset(*shape, key).is_some(),
            Self::Dict(d) => d.contains_key(key),
        }
    }

    pub fn insert(&mut self, key: SymId, val: Value, shapes: &mut ShapeTable) {
        match self {
            Self::Shaped { shape, slots } => {
                if let Some(off) = shapes.field_offset(*shape, key) {
                    slots[off as usize] = val;
                    return;
                }
                if let Some(next_shape) = shapes.transition(*shape, key) {
                    *shape = next_shape;
                    slots.push(val);
                    return;
                }
                self.promote_to_dict(shapes);
                if let Self::Dict(d) = self {
                    d.insert(key, val);
                }
            }
            Self::Dict(d) => d.insert(key, val),
        }
    }

    pub fn remove(&mut self, key: SymId, shapes: &ShapeTable) -> Option<Value> {
        if matches!(self, Self::Shaped { .. }) {
            self.promote_to_dict(shapes);
        }
        match self {
            Self::Dict(d) => d.remove(key),
            Self::Shaped { .. } => None,
        }
    }

    pub fn keys(&self, shapes: &ShapeTable) -> Vec<Value> {
        match self {
            Self::Shaped { shape, .. } => shapes
                .keys_of(*shape)
                .iter()
                .map(|&k| Value::Sym(k))
                .collect(),
            Self::Dict(d) => d.keys(),
        }
    }

    pub fn values(&self) -> Vec<Value> {
        match self {
            Self::Shaped { slots, .. } => slots.clone(),
            Self::Dict(d) => d.values(),
        }
    }

    pub fn entries_vec(&self, shapes: &ShapeTable) -> Vec<(SymId, Value)> {
        match self {
            Self::Shaped { shape, slots } => shapes
                .keys_of(*shape)
                .iter()
                .copied()
                .zip(slots.iter().copied())
                .collect(),
            Self::Dict(d) => d.entries().collect(),
        }
    }

    fn promote_to_dict(&mut self, shapes: &ShapeTable) {
        let Self::Shaped { shape, slots } = self else {
            return;
        };
        let mut dict = OrderedMap::new();
        for (&k, &v) in shapes.keys_of(*shape).iter().zip(slots.iter()) {
            dict.insert(k, v);
        }
        *self = Self::Dict(Box::new(dict));
    }
}

#[derive(Debug, Clone)]
pub struct ModelDef {
    pub name: SymId,
    pub fields: Vec<(SymId, Option<Value>)>,
    pub methods: FastMap<SymId, u32>,
}

/// Model instances store dense field slots in declaration order.
#[derive(Debug)]
pub struct Instance {
    pub model_id: ObjId,
    pub fields: Vec<Value>,
}

#[derive(Debug, Clone, Copy)]
pub enum UpvalueState {
    Open(usize),
    Closed(Value),
}

pub const INLINE_TEXT_MAX: usize = 31;

/// Small UTF-8 string stored inline inside an arena `Obj` slot (zero heap alloc).
/// The text comes first, then zeros, and the last byte is its length. A length
/// never looks like a letter or part of a longer character, so most operations
/// can treat all 32 bytes alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InlineText {
    raw: [u8; INLINE_TEXT_MAX + 1],
}

/// Copies up to `INLINE_TEXT_MAX` bytes without calling `memcpy`. Two copies of
/// a fixed size that overlap in the middle cover every length in between.
#[inline(always)]
fn copy_short(dst: &mut [u8], src: &[u8]) {
    let n = src.len().min(dst.len());
    macro_rules! ends {
        ($size:literal) => {{
            dst[..$size].copy_from_slice(&src[..$size]);
            dst[n - $size..n].copy_from_slice(&src[n - $size..n]);
        }};
    }
    match n {
        0 => {}
        1..=3 => {
            dst[0] = src[0];
            dst[n / 2] = src[n / 2];
            dst[n - 1] = src[n - 1];
        }
        4..=7 => ends!(4),
        8..=15 => ends!(8),
        _ => ends!(16),
    }
}

impl InlineText {
    pub const EMPTY: Self = Self {
        raw: [0; INLINE_TEXT_MAX + 1],
    };

    #[inline]
    pub fn from_str_fit(s: &str) -> Option<Self> {
        let mut text = Self::EMPTY;
        text.push(s.as_bytes()).then_some(text)
    }

    #[inline]
    pub fn from_utf8_bytes(bytes: &[u8]) -> Option<Self> {
        let mut text = Self::EMPTY;
        let fits = text.push(bytes);
        // Most text is ASCII, which is valid UTF-8 and far cheaper to check.
        (fits && (text.is_ascii() || std::str::from_utf8(bytes).is_ok())).then_some(text)
    }

    #[inline(always)]
    fn len(&self) -> usize {
        usize::from(self.raw[INLINE_TEXT_MAX])
    }

    /// Appends whole characters. Returns false, changing nothing, without room.
    #[inline]
    pub fn push(&mut self, bytes: &[u8]) -> bool {
        let len = self.len();
        let end = len + bytes.len();
        if end > INLINE_TEXT_MAX {
            return false;
        }
        copy_short(&mut self.raw[len..end], bytes);
        self.raw[INLINE_TEXT_MAX] = end as u8;
        true
    }

    /// Appends a number in decimal. Returns false, changing nothing, without room.
    #[inline]
    pub fn push_int(&mut self, n: i64) -> bool {
        let mut rest = n.unsigned_abs();
        let start = self.len();
        let mut end = start + 1 + usize::from(n < 0);
        // The largest magnitude has 19 digits, so `limit` stays in range.
        let mut limit = 10u64;
        while rest >= limit {
            end += 1;
            limit = limit.wrapping_mul(10);
        }
        if end > INLINE_TEXT_MAX {
            return false;
        }
        self.raw[INLINE_TEXT_MAX] = end as u8;
        for slot in self.raw[start..end].iter_mut().rev() {
            *slot = b'0' + (rest % 10) as u8;
            rest /= 10;
        }
        if n < 0 {
            self.raw[start] = b'-';
        }
        true
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.raw[..self.len()]
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(self.as_bytes()).unwrap_or("")
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn is_ascii(&self) -> bool {
        self.raw.iter().fold(0, |all, b| all | b) < 0x80
    }

    #[inline]
    pub fn char_count(&self) -> usize {
        let later = |n: u8, b: &u8| n + u8::from(b & 0xc0 == 0x80);
        self.len() - usize::from(self.raw.iter().fold(0, later))
    }

    /// Changes the case of ASCII letters only.
    #[inline]
    pub fn ascii_case(mut self, upper: bool) -> Self {
        let first = if upper { b'a' } else { b'A' };
        for b in &mut self.raw {
            *b ^= u8::from(b.wrapping_sub(first) < 26) << 5;
        }
        self
    }

    /// Replaces one ASCII character by another. `from` must be printable, so
    /// that it cannot match the length or the zeros after the text.
    #[inline]
    pub fn replace_ascii(mut self, from: u8, to: u8) -> Self {
        for b in &mut self.raw {
            *b = if *b == from { to } else { *b };
        }
        self
    }
}

#[derive(Debug)]
pub enum Obj {
    Text(String),
    /// The first `len` bytes of the `Text` at `buf`, which is only ever appended
    /// to. This makes `s = s + piece` cheap while older values stay unchanged.
    Grown {
        buf: ObjId,
        len: u32,
    },
    InlineText(InlineText),
    List(Vec<Value>),
    Map(MapRepr),
    Model(Rc<ModelDef>),
    Instance(Instance),
    Upvalue(UpvalueState),
    Closure {
        func_id: u32,
        upvalues: Vec<ObjId>,
    },
}

pub fn builtin_name(id: u16) -> &'static str {
    BUILTIN_NAMES.get(id as usize).copied().unwrap_or("unknown")
}

pub fn module_name(id: u16) -> &'static str {
    MODULE_NAMES.get(id as usize).copied().unwrap_or("unknown")
}

/// Formats an `i64` into a stack buffer with zero heap allocation.
pub fn itoa(n: i64, buf: &mut [u8; 20]) -> &str {
    std::str::from_utf8(itoa_bytes(n, buf)).unwrap_or("")
}

/// `itoa` for callers that only need bytes, skipping the UTF-8 check.
pub fn itoa_bytes(n: i64, buf: &mut [u8; 20]) -> &[u8] {
    let mut rest = n.unsigned_abs();
    let mut at = buf.len();
    loop {
        at -= 1;
        buf[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    if n < 0 {
        at -= 1;
        buf[at] = b'-';
    }
    &buf[at..]
}
