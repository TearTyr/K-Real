use std::rc::Rc;

use crate::fasthash::FastMap;
use crate::intern::SymId;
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
/// place, and `remove` closes the gaps once they outnumber the live entries.
#[derive(Debug, Clone)]
pub struct OrderedMap {
    entries: Vec<(SymId, Value)>,
    index: FastMap<SymId, usize>,
}

impl Default for OrderedMap {
    fn default() -> Self {
        Self::new()
    }
}

impl OrderedMap {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            index: FastMap::default(),
        }
    }

    pub fn insert(&mut self, key: SymId, val: Value) {
        if let Some(&pos) = self.index.get(&key) {
            self.entries[pos].1 = val;
        } else {
            let pos = self.entries.len();
            self.index.insert(key, pos);
            self.entries.push((key, val));
        }
    }

    pub fn remove(&mut self, key: SymId) -> Option<Value> {
        let pos = self.index.remove(&key)?;
        let val = std::mem::replace(&mut self.entries[pos].1, Value::Uninit);
        if self.entries.len() > 32 && self.entries.len() > self.index.len() * 2 {
            self.entries.retain(|(_, v)| !matches!(v, Value::Uninit));
            for (at, (k, _)) in self.entries.iter().enumerate() {
                self.index.insert(*k, at);
            }
        }
        Some(val)
    }

    pub fn get(&self, key: SymId) -> Option<Value> {
        self.index.get(&key).map(|&pos| self.entries[pos].1)
    }

    pub fn contains_key(&self, key: SymId) -> bool {
        self.index.contains_key(&key)
    }

    pub fn len(&self) -> usize {
        self.index.len()
    }

    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    pub fn keys(&self) -> Vec<Value> {
        self.entries().map(|(k, _)| Value::Sym(k)).collect()
    }

    pub fn values(&self) -> Vec<Value> {
        self.entries().map(|(_, v)| v).collect()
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
#[derive(Debug, Clone, Copy)]
pub struct InlineText {
    len: u8,
    buf: [u8; INLINE_TEXT_MAX],
}

impl InlineText {
    #[inline]
    pub fn from_str_fit(s: &str) -> Option<Self> {
        let bytes = s.as_bytes();
        if bytes.len() > INLINE_TEXT_MAX {
            return None;
        }
        let mut buf = [0u8; INLINE_TEXT_MAX];
        buf[..bytes.len()].copy_from_slice(bytes);
        Some(Self {
            len: bytes.len() as u8,
            buf,
        })
    }

    #[inline]
    pub fn from_utf8_bytes(bytes: &[u8]) -> Option<Self> {
        // Most text is ASCII, which is valid UTF-8 and far cheaper to check.
        if bytes.len() > INLINE_TEXT_MAX
            || (!bytes.is_ascii() && std::str::from_utf8(bytes).is_err())
        {
            return None;
        }
        let mut buf = [0u8; INLINE_TEXT_MAX];
        buf[..bytes.len()].copy_from_slice(bytes);
        Some(Self {
            len: bytes.len() as u8,
            buf,
        })
    }

    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..usize::from(self.len)]
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(self.as_bytes()).unwrap_or("")
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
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
