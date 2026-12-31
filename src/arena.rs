use std::rc::Rc;

use crate::error::KError;
use crate::fasthash::FastMap;
use crate::intern::{Interner, SymId};
use crate::shape::{ShapeId, ShapeTable};
use crate::value::{
    INLINE_TEXT_MAX, InlineText, Instance, MapRepr, ModelDef, Obj, ObjId, UpvalueState, Value,
    builtin_name, itoa, module_name,
};

/// Pairs `values_equal` compares before it starts remembering them.
const EQ_FREE_STEPS: usize = 256;
const MAX_FORMAT_DEPTH: usize = 16;
const MAX_FORMAT_BYTES: usize = 1024 * 1024;
const MAX_CLONE_DEPTH: usize = 64;
const INITIAL_GC_THRESHOLD: usize = 24_576;
/// The heap may reach this size before bytes alone trigger a collection.
const INITIAL_GC_BYTES: usize = 32 << 20;
/// Default heap limit: 1 GiB.
pub const DEFAULT_MEMORY_LIMIT: usize = 1 << 30;

/// Strings longer than this get a cached character index.
const SHORT_TEXT: usize = 64;

/// Where each character of a long string starts. Built once, on first use.
enum TextIndex {
    Ascii,
    Offsets(Box<[u32]>),
}

impl TextIndex {
    fn build(s: &str) -> Self {
        if s.is_ascii() {
            Self::Ascii
        } else {
            Self::Offsets(s.char_indices().map(|(at, _)| at as u32).collect())
        }
    }
}

fn text_key(val: Value) -> u64 {
    match val {
        Value::Obj(id) => u64::from(id.0) | (1 << 32),
        Value::Sym(sym) => u64::from(sym.0),
        _ => u64::MAX,
    }
}

/// Largest list or map buffer kept for reuse, in values, and how many of each size.
const SPARE_VALUES: usize = 8;
const SPARE_COUNT: usize = 1 << 15;

#[derive(Debug, Clone, Copy, Default)]
pub struct GcStats {
    pub live_objects: usize,
    pub total_slots: usize,
    pub collections: u64,
    pub gc_threshold: usize,
}

/// Bytes a slot takes: the object and its mark.
const SLOT_BYTES: usize = std::mem::size_of::<Option<Obj>>() + 1;

/// Bytes an object owns outside its slot.
#[inline]
fn owned_bytes(obj: &Obj) -> usize {
    const VALUE: usize = std::mem::size_of::<Value>();
    match obj {
        Obj::Text(s) => s.capacity(),
        Obj::List(items) => items.capacity() * VALUE,
        Obj::Map(MapRepr::Shaped { slots, .. }) => slots.capacity() * VALUE,
        // Entries plus the lookup index.
        Obj::Map(MapRepr::Dict(dict)) => dict.slots() * 3 * VALUE,
        Obj::Instance(inst) => inst.fields.capacity() * VALUE,
        _ => 0,
    }
}

/// Bytes a list gained when its full buffer last grew. Growing doubles the
/// buffer, so half of it is new.
pub fn grown_bytes(list: &Vec<Value>) -> usize {
    list.capacity() / 2 * std::mem::size_of::<Value>()
}

fn find_root(parents: &mut FastMap<u32, u32>, mut id: u32) -> u32 {
    while let Some(&up) = parents.get(&id) {
        if let Some(&higher) = parents.get(&up) {
            parents.insert(id, higher);
        }
        id = up;
    }
    id
}

/// Objects reached by the collection in progress.
struct Marker<'a> {
    marks: &'a mut [u8],
    epoch: u8,
    stack: &'a mut Vec<ObjId>,
}

impl Marker<'_> {
    #[inline(always)]
    fn id(&mut self, id: ObjId) {
        if let Some(mark) = self.marks.get_mut(id.0 as usize)
            && *mark != self.epoch
        {
            *mark = self.epoch;
            self.stack.push(id);
        }
    }

    #[inline(always)]
    fn values(&mut self, items: &[Value]) {
        for &item in items {
            if let Value::Obj(id) = item {
                self.id(id);
            }
        }
    }
}

/// Flat arena heap with slot reuse and iterative mark-sweep GC.
/// Collection runs strictly at VM instruction safepoints (never inside `alloc`).
pub struct Arena {
    slots: Vec<Option<Obj>>,
    /// For each slot, the epoch of the last collection that reached it.
    marks: Vec<u8>,
    epoch: u8,
    /// Slots below this one are taken. `alloc` looks for a free one from here.
    cursor: usize,
    /// Buffers of freed lists and maps, by capacity.
    spare: [Vec<Vec<Value>>; SPARE_VALUES + 1],
    live_count: usize,
    gc_threshold: usize,
    /// Bytes owned by objects: exact after a collection, then estimated.
    heap_bytes: usize,
    byte_threshold: usize,
    memory_limit: usize,
    collections: u64,
    mark_stack: Vec<ObjId>,
    text_index: FastMap<u64, TextIndex>,
}

impl Default for Arena {
    fn default() -> Self {
        Self::new()
    }
}

impl Arena {
    pub fn new() -> Self {
        Self {
            slots: Vec::with_capacity(256),
            marks: Vec::new(),
            epoch: 0,
            cursor: 0,
            spare: Default::default(),
            live_count: 0,
            gc_threshold: INITIAL_GC_THRESHOLD,
            heap_bytes: 0,
            byte_threshold: INITIAL_GC_BYTES,
            memory_limit: DEFAULT_MEMORY_LIMIT,
            collections: 0,
            mark_stack: Vec::new(),
            text_index: FastMap::default(),
        }
    }

    pub fn stats(&self) -> GcStats {
        GcStats {
            live_objects: self.live_count,
            total_slots: self.slots.len(),
            collections: self.collections,
            gc_threshold: self.gc_threshold,
        }
    }

    pub fn should_collect(&self) -> bool {
        cfg!(feature = "gc-stress") || self.live_count >= self.gc_threshold
    }

    pub fn set_memory_limit(&mut self, bytes: usize) {
        self.memory_limit = bytes;
        self.byte_threshold = self.byte_threshold.min(bytes);
    }

    #[cold]
    #[inline(never)]
    pub fn out_of_memory(&self, line: usize) -> KError {
        let mb = self.memory_limit >> 20;
        KError::runtime(
            format!("Memory limit ({mb} MB) exceeded — raise it with --max-memory"),
            line,
        )
    }

    /// Records `bytes` of new heap. Enough of them bring the next collection forward.
    #[inline]
    pub fn charge(&mut self, bytes: usize) {
        self.heap_bytes = self.heap_bytes.saturating_add(bytes);
        if self.heap_bytes >= self.byte_threshold {
            self.gc_threshold = 0;
        }
    }

    /// Fails when a single new object of `bytes` could never fit.
    pub fn check_size(&self, bytes: usize, line: usize) -> Result<(), KError> {
        if bytes > self.memory_limit {
            return Err(self.out_of_memory(line));
        }
        Ok(())
    }

    /// Whether the last collection left more than the limit alive. `extra` is
    /// memory held outside the arena.
    pub fn over_limit(&self, extra: usize) -> bool {
        self.heap_bytes.saturating_add(extra) > self.memory_limit
    }

    pub fn alloc(&mut self, obj: Obj, line: usize) -> Result<ObjId, KError> {
        let bytes = owned_bytes(&obj);
        if bytes != 0 {
            self.charge(bytes);
            // Garbage may take the heap past the limit until the next safepoint,
            // but a single built-in must not run away.
            if self.heap_bytes / 2 > self.memory_limit {
                return Err(self.out_of_memory(line));
            }
        }
        self.place(obj, line)
    }

    /// `alloc` for an object that owns no memory outside its slot.
    #[inline(always)]
    fn place(&mut self, obj: Obj, line: usize) -> Result<ObjId, KError> {
        match self.fill_slot(obj) {
            Some(id) => Ok(id),
            None => Err(self.no_slot(line)),
        }
    }

    #[inline(never)]
    fn fill_slot(&mut self, obj: Obj) -> Option<ObjId> {
        self.live_count += 1;
        while let Some(slot) = self.slots.get_mut(self.cursor) {
            let at = self.cursor;
            self.cursor += 1;
            if slot.is_none() {
                *slot = Some(obj);
                return Some(ObjId(at as u32));
            }
        }
        self.add_slot(obj)
    }

    #[inline(never)]
    fn add_slot(&mut self, obj: Obj) -> Option<ObjId> {
        let len = self.slots.len();
        if len == self.slots.capacity() {
            // Double as usual, but never past what the limit allows.
            let most = (self.memory_limit / SLOT_BYTES).min(u32::MAX as usize);
            let more = len.max(1).min(most.saturating_sub(len));
            if more == 0 {
                self.live_count -= 1;
                return None;
            }
            self.slots.reserve_exact(more);
            self.charge(more * SLOT_BYTES);
        }
        self.slots.push(Some(obj));
        self.cursor = len + 1;
        Some(ObjId(len as u32))
    }

    #[cold]
    #[inline(never)]
    fn no_slot(&self, line: usize) -> KError {
        if self.slots.len() >= u32::MAX as usize {
            return KError::runtime("Arena object limit exceeded", line);
        }
        self.out_of_memory(line)
    }

    /// An empty buffer for `len` values, reusing one from a freed list or map.
    #[inline]
    fn buffer(&mut self, len: usize) -> Vec<Value> {
        match self.spare.get_mut(len).and_then(Vec::pop) {
            Some(buffer) => buffer,
            None => Vec::with_capacity(len),
        }
    }

    /// A new list with a copy of `items`.
    pub fn list_of(&mut self, items: &[Value], line: usize) -> Result<Value, KError> {
        let mut list = self.buffer(items.len());
        list.extend_from_slice(items);
        self.alloc_list(list, line)
    }

    /// A new map of a known shape from alternating keys and values.
    pub fn map_of(
        &mut self,
        shape: ShapeId,
        pairs: &[Value],
        line: usize,
    ) -> Result<Value, KError> {
        let mut slots = self.buffer(pairs.len() / 2);
        slots.extend(pairs.as_chunks::<2>().0.iter().map(|pair| pair[1]));
        self.alloc_map(MapRepr::Shaped { shape, slots }, line)
    }

    pub fn alloc_text(&mut self, text: String, line: usize) -> Result<Value, KError> {
        if text.is_empty() {
            return Ok(Value::Sym(SymId(0)));
        }
        Ok(Value::Obj(self.alloc(Obj::Text(text), line)?))
    }

    #[inline]
    pub fn alloc_text_str(&mut self, s: &str, line: usize) -> Result<Value, KError> {
        if s.is_empty() {
            return Ok(Value::Sym(SymId(0)));
        }
        if let Some(it) = InlineText::from_str_fit(s) {
            return Ok(Value::Obj(self.place(Obj::InlineText(it), line)?));
        }
        Ok(Value::Obj(self.alloc(Obj::Text(s.to_string()), line)?))
    }

    #[inline]
    pub fn alloc_inline_bytes(&mut self, bytes: &[u8], line: usize) -> Result<Value, KError> {
        if bytes.is_empty() {
            return Ok(Value::Sym(SymId(0)));
        }
        if let Some(it) = InlineText::from_utf8_bytes(bytes) {
            return Ok(Value::Obj(self.place(Obj::InlineText(it), line)?));
        }
        let s =
            std::str::from_utf8(bytes).map_err(|_| KError::runtime("Invalid UTF-8 text", line))?;
        Ok(Value::Obj(self.alloc(Obj::Text(s.to_string()), line)?))
    }

    pub fn alloc_list(&mut self, items: Vec<Value>, line: usize) -> Result<Value, KError> {
        Ok(Value::Obj(self.alloc(Obj::List(items), line)?))
    }

    pub fn alloc_map(&mut self, map: MapRepr, line: usize) -> Result<Value, KError> {
        Ok(Value::Obj(self.alloc(Obj::Map(map), line)?))
    }

    pub fn alloc_model(&mut self, def: ModelDef, line: usize) -> Result<Value, KError> {
        Ok(Value::Obj(self.alloc(Obj::Model(Rc::new(def)), line)?))
    }

    pub fn alloc_instance(&mut self, inst: Instance, line: usize) -> Result<Value, KError> {
        Ok(Value::Obj(self.alloc(Obj::Instance(inst), line)?))
    }

    pub fn alloc_upvalue(&mut self, state: UpvalueState, line: usize) -> Result<ObjId, KError> {
        self.place(Obj::Upvalue(state), line)
    }

    pub fn alloc_closure(
        &mut self,
        func_id: u32,
        upvalues: Vec<ObjId>,
        line: usize,
    ) -> Result<Value, KError> {
        Ok(Value::Obj(
            self.alloc(Obj::Closure { func_id, upvalues }, line)?,
        ))
    }

    pub fn get(&self, id: ObjId) -> Option<&Obj> {
        self.slots.get(id.0 as usize)?.as_ref()
    }

    pub fn get_mut(&mut self, id: ObjId) -> Option<&mut Obj> {
        self.slots.get_mut(id.0 as usize)?.as_mut()
    }

    fn text_index(&mut self, val: Value, intern: &Interner) -> Option<&TextIndex> {
        let key = text_key(val);
        if !self.text_index.contains_key(&key) {
            let built = TextIndex::build(self.str_of(val, intern)?);
            self.text_index.insert(key, built);
        }
        self.text_index.get(&key)
    }

    /// Number of characters, or `None` if `val` is not text.
    pub fn char_len(&mut self, val: Value, intern: &Interner) -> Option<usize> {
        if let Value::Obj(id) = val
            && let Some(Obj::InlineText(it)) = self.get(id)
        {
            return Some(it.char_count());
        }
        let s = self.str_of(val, intern)?;
        let bytes = s.len();
        if bytes <= SHORT_TEXT {
            return Some(s.chars().count());
        }
        Some(match self.text_index(val, intern)? {
            TextIndex::Ascii => bytes,
            TextIndex::Offsets(offsets) => offsets.len(),
        })
    }

    /// Byte position where character `i` starts. `i` may equal the length,
    /// which gives the end of the string.
    pub fn byte_of_char(&mut self, val: Value, intern: &Interner, i: usize) -> Option<usize> {
        let s = self.str_of(val, intern)?;
        let bytes = s.len();
        if bytes <= SHORT_TEXT {
            return Some(s.char_indices().nth(i).map_or(bytes, |(at, _)| at));
        }
        Some(match self.text_index(val, intern)? {
            TextIndex::Ascii => i.min(bytes),
            TextIndex::Offsets(offsets) => offsets.get(i).map_or(bytes, |&at| at as usize),
        })
    }

    /// Byte range `(start, end)` of character `i` in a single index lookup.
    pub fn char_byte_range(
        &mut self,
        val: Value,
        intern: &Interner,
        i: usize,
    ) -> Option<(usize, usize)> {
        let s = self.str_of(val, intern)?;
        let bytes = s.len();
        if bytes <= SHORT_TEXT {
            let (start, ch) = s.char_indices().nth(i)?;
            return Some((start, start + ch.len_utf8()));
        }
        Some(match self.text_index(val, intern)? {
            TextIndex::Ascii => (i, (i + 1).min(bytes)),
            TextIndex::Offsets(offsets) => {
                let start = *offsets.get(i)? as usize;
                let end = offsets.get(i + 1).map_or(bytes, |&at| at as usize);
                (start, end)
            }
        })
    }

    /// The text held by an object, whichever way it is stored.
    #[inline]
    pub fn text(&self, id: ObjId) -> Option<&str> {
        match self.get(id)? {
            Obj::Text(s) => Some(s.as_str()),
            Obj::InlineText(it) => Some(it.as_str()),
            Obj::Grown { .. } => self.grown_text(id),
            _ => None,
        }
    }

    // Out of line so the check costs the interpreter loop only a branch.
    #[inline(never)]
    fn grown_text(&self, id: ObjId) -> Option<&str> {
        let (buf, len) = self.text_buffer(id)?;
        match self.get(buf) {
            Some(Obj::Text(s)) => s.get(..len),
            _ => None,
        }
    }

    /// The `Text` object that stores this text, and how much of it is used.
    pub fn text_buffer(&self, id: ObjId) -> Option<(ObjId, usize)> {
        match self.get(id)? {
            Obj::Text(s) => Some((id, s.len())),
            Obj::Grown { buf, len } => Some((*buf, *len as usize)),
            _ => None,
        }
    }

    #[inline]
    pub fn bytes_of<'a>(&'a self, val: Value, intern: &'a Interner) -> Option<&'a [u8]> {
        match val {
            Value::Sym(sym) => Some(intern.get(sym).as_bytes()),
            Value::Obj(id) => match self.get(id) {
                Some(Obj::Text(s)) => Some(s.as_bytes()),
                Some(Obj::InlineText(it)) => Some(it.as_bytes()),
                Some(Obj::Grown { .. }) => self.grown_text(id).map(str::as_bytes),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn str_of<'a>(&'a self, val: Value, intern: &'a Interner) -> Option<&'a str> {
        match val {
            Value::Sym(sym) => Some(intern.get(sym)),
            Value::Obj(id) => self.text(id),
            _ => None,
        }
    }

    /// `base + piece`, sharing `base`'s buffer when nothing follows it there.
    #[inline(never)]
    pub fn append_text(
        &mut self,
        base: Value,
        piece: &str,
        intern: &Interner,
        line: usize,
    ) -> Result<Value, KError> {
        let owner = match base {
            Value::Obj(id) => match self.get(id) {
                Some(&Obj::Grown { buf, len }) => Some((buf, len as usize)),
                _ => None,
            },
            _ => None,
        };
        if let Some((buf, len)) = owner
            && let Some(Obj::Text(s)) = self.get_mut(buf)
            && s.len() == len
        {
            let before = s.capacity();
            s.push_str(piece);
            let (after, total) = (s.capacity(), s.len());
            self.charge(after - before);
            return self.alloc_grown(buf, total, line);
        }
        let old = self.str_of(base, intern).unwrap_or("");
        let total = old.len() + piece.len();
        let mut joined = String::with_capacity(total);
        joined.push_str(old);
        joined.push_str(piece);
        let buf = self.alloc(Obj::Text(joined), line)?;
        self.alloc_grown(buf, total, line)
    }

    /// `upper` or `lower` of a short text, if it is all ASCII.
    pub fn short_case(
        &mut self,
        text: InlineText,
        upper: bool,
        line: usize,
    ) -> Result<Option<Value>, KError> {
        if !text.is_ascii() {
            return Ok(None);
        }
        self.alloc_inline(text.ascii_case(upper), line).map(Some)
    }

    /// `replace` in a short text, if it swaps one printable ASCII character.
    pub fn short_replace(
        &mut self,
        text: InlineText,
        from: Value,
        to: Value,
        intern: &Interner,
        line: usize,
    ) -> Result<Option<Value>, KError> {
        match (self.bytes_of(from, intern), self.bytes_of(to, intern)) {
            (Some(&[from @ b' '..=0x7f]), Some(&[to])) => self
                .alloc_inline(text.replace_ascii(from, to), line)
                .map(Some),
            _ => Ok(None),
        }
    }

    /// `split` of a short text, if the separator is one character of ASCII.
    pub fn short_split(
        &mut self,
        text: InlineText,
        sep: Value,
        intern: &Interner,
        line: usize,
    ) -> Result<Option<Value>, KError> {
        match self.bytes_of(sep, intern) {
            Some(&[sep]) => self.split_byte(text.as_bytes(), sep, line).map(Some),
            _ => Ok(None),
        }
    }

    /// Splits text at each ASCII character `sep`.
    pub fn split_byte(&mut self, text: &[u8], sep: u8, line: usize) -> Result<Value, KError> {
        let mut parts = self.buffer(4);
        let mut start = 0;
        for at in 0..=text.len() {
            if text.get(at).is_none_or(|&b| b == sep) {
                parts.push(self.alloc_piece(&text[start..at], line)?);
                start = at + 1;
            }
        }
        self.alloc_list(parts, line)
    }

    /// Text for bytes that were cut from other text between characters.
    fn alloc_piece(&mut self, bytes: &[u8], line: usize) -> Result<Value, KError> {
        let mut text = InlineText::EMPTY;
        if text.push(bytes) {
            return self.alloc_inline(text, line);
        }
        let long = std::str::from_utf8(bytes).unwrap_or("");
        self.alloc_text(long.to_string(), line)
    }

    /// The items of a list joined by `sep`, if all are text and the result is short.
    pub fn short_join(
        &mut self,
        list: ObjId,
        sep: Value,
        intern: &Interner,
        line: usize,
    ) -> Result<Option<Value>, KError> {
        let (Some(Obj::List(items)), Some(sep)) = (self.get(list), self.bytes_of(sep, intern))
        else {
            return Ok(None);
        };
        let mut text = InlineText::EMPTY;
        for (at, &item) in items.iter().enumerate() {
            let piece = self.bytes_of(item, intern);
            if (at > 0 && !text.push(sep)) || !piece.is_some_and(|bytes| text.push(bytes)) {
                return Ok(None);
            }
        }
        self.alloc_inline(text, line).map(Some)
    }

    fn alloc_inline(&mut self, text: InlineText, line: usize) -> Result<Value, KError> {
        if text.is_empty() {
            return Ok(Value::Sym(SymId(0)));
        }
        Ok(Value::Obj(self.place(Obj::InlineText(text), line)?))
    }

    /// The text `"{a}{b}.."` builds from its parts.
    pub fn concat(
        &mut self,
        parts: &[Value],
        intern: &Interner,
        shapes: &ShapeTable,
        line: usize,
    ) -> Result<Value, KError> {
        let mut text = InlineText::EMPTY;
        for (at, &part) in parts.iter().enumerate() {
            let fits = match part {
                Value::Int(n) => text.push_int(n),
                _ => self
                    .bytes_of(part, intern)
                    .is_some_and(|bytes| text.push(bytes)),
            };
            if !fits {
                return self.concat_long(text, &parts[at..], intern, shapes, line);
            }
        }
        if let Some(sym) = intern.likely_key(text.as_bytes()) {
            return Ok(Value::Sym(sym));
        }
        self.alloc_inline(text, line)
    }

    #[inline(never)]
    fn concat_long(
        &mut self,
        start: InlineText,
        parts: &[Value],
        intern: &Interner,
        shapes: &ShapeTable,
        line: usize,
    ) -> Result<Value, KError> {
        let mut out = String::with_capacity(INLINE_TEXT_MAX + parts.len() * 8);
        out.push_str(start.as_str());
        for &part in parts {
            if let Some(s) = self.str_of(part, intern) {
                out.push_str(s);
            } else if let Value::Int(n) = part {
                out.push_str(itoa(n, &mut [0; 20]));
            } else {
                out.push_str(&self.display_raw(part, intern, shapes));
            }
        }
        self.alloc_text(out, line)
    }

    fn alloc_grown(&mut self, buf: ObjId, len: usize, line: usize) -> Result<Value, KError> {
        let len = u32::try_from(len).map_err(|_| KError::runtime("Text exceeds 4 GB", line))?;
        Ok(Value::Obj(self.place(Obj::Grown { buf, len }, line)?))
    }

    /// Appends to a list. Returns the bytes to charge when its buffer grew.
    pub fn push_item(&mut self, id: ObjId, item: Value) -> Option<usize> {
        let Some(Obj::List(list)) = self.get_mut(id) else {
            return None;
        };
        let full = list.len() == list.capacity();
        list.push(item);
        full.then(|| grown_bytes(list))
    }

    pub fn take_list(&mut self, id: ObjId, line: usize) -> Result<Vec<Value>, KError> {
        match self.get_mut(id) {
            Some(Obj::List(v)) => Ok(std::mem::take(v)),
            _ => Err(KError::runtime(
                "Internal error: expected list object",
                line,
            )),
        }
    }

    pub fn put_list(&mut self, id: ObjId, items: Vec<Value>) {
        if let Some(Obj::List(v)) = self.get_mut(id) {
            *v = items;
        }
    }

    pub fn take_text(&mut self, id: ObjId) -> Option<String> {
        match self.get_mut(id) {
            Some(Obj::Text(s)) => Some(std::mem::take(s)),
            _ => None,
        }
    }

    pub fn put_text(&mut self, id: ObjId, text: String) {
        if let Some(Obj::Text(s)) = self.get_mut(id) {
            *s = text;
        }
    }

    pub fn type_name(&self, val: Value) -> &'static str {
        match val {
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Sym(_) => "text",
            Value::Bool(_) => "bool",
            Value::None | Value::Uninit => "none",
            Value::Fn(_) | Value::Builtin(_) => "function",
            Value::Module(_) => "module",
            Value::Obj(id) => match self.get(id) {
                Some(Obj::Text(_) | Obj::InlineText(_) | Obj::Grown { .. }) => "text",
                Some(Obj::List(_)) => "list",
                Some(Obj::Map(_)) => "map",
                Some(Obj::Model(_)) => "model",
                Some(Obj::Instance(_)) => "instance",
                Some(Obj::Closure { .. }) => "function",
                Some(Obj::Upvalue(_)) | None => "none",
            },
        }
    }

    pub fn is_truthy(&self, val: Value, _intern: &Interner) -> bool {
        match val {
            Value::Bool(b) => b,
            Value::None | Value::Uninit => false,
            Value::Int(n) => n != 0,
            Value::Float(f) => f != 0.0 && !f.is_nan(),
            Value::Sym(sym) => sym.0 != 0,
            Value::Fn(_) | Value::Builtin(_) | Value::Module(_) => true,
            Value::Obj(id) => match self.get(id) {
                Some(Obj::Text(s)) => !s.is_empty(),
                Some(Obj::InlineText(it)) => !it.is_empty(),
                Some(Obj::Grown { len, .. }) => *len != 0,
                Some(Obj::List(l)) => !l.is_empty(),
                Some(Obj::Map(m)) => !m.is_empty(),
                Some(Obj::Model(_)) | Some(Obj::Instance(_)) | Some(Obj::Closure { .. }) => true,
                Some(Obj::Upvalue(_)) | None => false,
            },
        }
    }

    pub fn model_def(&self, model_id: ObjId) -> Option<&ModelDef> {
        match self.get(model_id) {
            Some(Obj::Model(def)) => Some(def),
            _ => None,
        }
    }

    /// A shared handle to the definition: cloning it does not copy the model.
    pub fn shared_model_def(&self, model_id: ObjId) -> Option<Rc<ModelDef>> {
        match self.get(model_id) {
            Some(Obj::Model(def)) => Some(Rc::clone(def)),
            _ => None,
        }
    }

    pub fn instance_field_index(&self, inst_id: ObjId, field: SymId) -> Option<usize> {
        let Obj::Instance(inst) = self.get(inst_id)? else {
            return None;
        };
        let def = self.model_def(inst.model_id)?;
        def.fields.iter().position(|(name, _)| *name == field)
    }

    pub fn instance_model_name<'a>(&'a self, inst_id: ObjId, intern: &'a Interner) -> &'a str {
        let Some(Obj::Instance(inst)) = self.get(inst_id) else {
            return "<unknown>";
        };
        let Some(def) = self.model_def(inst.model_id) else {
            return "<unknown>";
        };
        intern.get(def.name)
    }

    pub fn clone_default(
        &mut self,
        val: Value,
        shapes: &mut ShapeTable,
        depth: usize,
        line: usize,
    ) -> Result<Value, KError> {
        if depth > MAX_CLONE_DEPTH {
            return Err(KError::runtime(
                "Default value nesting exceeds limit (64)",
                line,
            ));
        }
        let Value::Obj(id) = val else {
            return Ok(val);
        };
        match self.get(id) {
            Some(Obj::List(items)) => {
                let snapshot = items.clone();
                let mut cloned = Vec::with_capacity(snapshot.len());
                for item in snapshot {
                    cloned.push(self.clone_default(item, shapes, depth + 1, line)?);
                }
                self.alloc_list(cloned, line)
            }
            Some(Obj::Map(map)) => {
                let snapshot = map.entries_vec(shapes);
                let mut out = MapRepr::new();
                for (k, v) in snapshot {
                    let cv = self.clone_default(v, shapes, depth + 1, line)?;
                    out.insert(k, cv, shapes);
                }
                self.alloc_map(out, line)
            }
            _ => Ok(val),
        }
    }

    /// Iterative structural equality (never recurses on the native stack).
    pub fn values_equal(&self, a: Value, b: Value, intern: &Interner, shapes: &ShapeTable) -> bool {
        // Scalars, text pairs, and identical handles first to avoid allocating the work stack.
        match (a, b) {
            (Value::Int(i), Value::Int(j)) => return i == j,
            (Value::Float(i), Value::Float(j)) => return i == j,
            (Value::Int(i), Value::Float(j)) => return (i as f64) == j,
            (Value::Float(i), Value::Int(j)) => return i == (j as f64),
            (Value::Sym(i), Value::Sym(j)) => return i == j,
            (Value::Bool(i), Value::Bool(j)) => return i == j,
            (Value::None, Value::None) => return true,
            (Value::Fn(i), Value::Fn(j)) => return i == j,
            (Value::Builtin(i), Value::Builtin(j)) => return i == j,
            (Value::Module(i), Value::Module(j)) => return i == j,
            (Value::Obj(i), Value::Obj(j)) if i == j => return true,
            (Value::Sym(s), Value::Obj(o)) | (Value::Obj(o), Value::Sym(s)) => {
                return self.bytes_of(Value::Obj(o), intern) == Some(intern.get(s).as_bytes());
            }
            _ => {}
        }
        let mut stack = vec![(a, b)];
        let mut steps = 0usize;
        // Containers already compared with each other share a root here. Shared
        // or cyclic parts are then visited once instead of once per path.
        let mut same: FastMap<u32, u32> = FastMap::default();
        while let Some((x, y)) = stack.pop() {
            steps += 1;
            if steps > EQ_FREE_STEPS
                && let (Value::Obj(i), Value::Obj(j)) = (x, y)
                && matches!(self.get(i), Some(Obj::List(_) | Obj::Map(_)))
            {
                let (i, j) = (find_root(&mut same, i.0), find_root(&mut same, j.0));
                if i == j {
                    continue;
                }
                same.insert(i, j);
            }
            match (x, y) {
                (Value::Int(i), Value::Int(j)) if i == j => {}
                (Value::Float(i), Value::Float(j)) if i == j => {}
                (Value::Int(i), Value::Float(j)) if (i as f64) == j => {}
                (Value::Float(i), Value::Int(j)) if i == (j as f64) => {}
                (Value::Sym(i), Value::Sym(j)) if i == j => {}
                (Value::Bool(i), Value::Bool(j)) if i == j => {}
                (Value::None, Value::None) => {}
                (Value::Fn(i), Value::Fn(j)) if i == j => {}
                (Value::Builtin(i), Value::Builtin(j)) if i == j => {}
                (Value::Module(i), Value::Module(j)) if i == j => {}
                (Value::Obj(i), Value::Obj(j)) if i == j => {}
                (Value::Sym(s), Value::Obj(o)) | (Value::Obj(o), Value::Sym(s)) => {
                    if self.bytes_of(Value::Obj(o), intern) != Some(intern.get(s).as_bytes()) {
                        return false;
                    }
                }
                (Value::Obj(i), Value::Obj(j)) => match (self.get(i), self.get(j)) {
                    (Some(Obj::List(l1)), Some(Obj::List(l2))) if l1.len() == l2.len() => {
                        for (&v1, &v2) in l1.iter().zip(l2.iter()) {
                            stack.push((v1, v2));
                        }
                    }
                    (Some(Obj::Map(m1)), Some(Obj::Map(m2))) if m1.len() == m2.len() => {
                        if let (
                            MapRepr::Shaped {
                                shape: s1,
                                slots: sl1,
                            },
                            MapRepr::Shaped {
                                shape: s2,
                                slots: sl2,
                            },
                        ) = (m1, m2)
                            && s1 == s2
                        {
                            for (&v1, &v2) in sl1.iter().zip(sl2.iter()) {
                                stack.push((v1, v2));
                            }
                        } else {
                            for (k, v1) in m1.entries_vec(shapes) {
                                let Some(v2) = m2.get(k, shapes) else {
                                    return false;
                                };
                                stack.push((v1, v2));
                            }
                        }
                    }
                    _ => match (self.bytes_of(x, intern), self.bytes_of(y, intern)) {
                        (Some(s1), Some(s2)) if s1 == s2 => {}
                        _ => return false,
                    },
                },
                _ => return false,
            }
        }
        true
    }

    pub fn display_raw(&self, val: Value, intern: &Interner, shapes: &ShapeTable) -> String {
        if let Some(s) = self.str_of(val, intern) {
            return s.to_string();
        }
        self.display_debug(val, intern, shapes)
    }

    /// Iterative, cycle-safe formatter matching K-Real v0.2 output format.
    pub fn display_debug(&self, val: Value, intern: &Interner, shapes: &ShapeTable) -> String {
        enum Task {
            Val(Value, usize),
            Lit(&'static str),
            Owned(String),
            Exit(ObjId),
        }

        let mut out = String::new();
        let mut active: Vec<ObjId> = Vec::new();
        let mut tasks = vec![Task::Val(val, 0)];

        while let Some(task) = tasks.pop() {
            if out.len() >= MAX_FORMAT_BYTES {
                out.push_str("...");
                break;
            }
            match task {
                Task::Lit(s) => out.push_str(s),
                Task::Owned(s) => out.push_str(&s),
                Task::Exit(id) => {
                    if let Some(pos) = active.iter().rposition(|&x| x == id) {
                        active.remove(pos);
                    }
                }
                Task::Val(cur, depth) => {
                    if depth > MAX_FORMAT_DEPTH {
                        out.push_str("...");
                        continue;
                    }
                    match cur {
                        Value::Int(n) => out.push_str(&n.to_string()),
                        Value::Float(f) => {
                            if f.fract() == 0.0 && f.is_finite() {
                                out.push_str(&format!("{f:.1}"));
                            } else {
                                out.push_str(&f.to_string());
                            }
                        }
                        Value::Sym(sym) => {
                            out.push('"');
                            out.push_str(intern.get(sym));
                            out.push('"');
                        }
                        Value::Bool(b) => out.push_str(if b { "true" } else { "false" }),
                        Value::None | Value::Uninit => out.push_str("none"),
                        Value::Fn(id) => out.push_str(&format!("<fn#{}>", id.0)),
                        Value::Builtin(id) => {
                            out.push_str(&format!("<builtin {}>", builtin_name(id)))
                        }
                        Value::Module(id) => out.push_str(&format!("<module {}>", module_name(id))),
                        Value::Obj(id) => match self.get(id) {
                            Some(Obj::Text(_) | Obj::InlineText(_) | Obj::Grown { .. }) => {
                                out.push('"');
                                out.push_str(self.text(id).unwrap_or(""));
                                out.push('"');
                            }
                            Some(Obj::Model(def)) => {
                                out.push_str(&format!("<model {}>", intern.get(def.name)));
                            }
                            Some(Obj::Closure { func_id, .. }) => {
                                out.push_str(&format!("<fn#{func_id}>"));
                            }
                            Some(Obj::Upvalue(_)) => out.push_str("<upvalue>"),
                            Some(Obj::List(items)) => {
                                if active.contains(&id) {
                                    out.push_str("[...]");
                                    continue;
                                }
                                active.push(id);
                                out.push('[');
                                tasks.push(Task::Exit(id));
                                tasks.push(Task::Lit("]"));
                                for (idx, &item) in items.iter().enumerate().rev() {
                                    tasks.push(Task::Val(item, depth + 1));
                                    if idx > 0 {
                                        tasks.push(Task::Lit(", "));
                                    }
                                }
                            }
                            Some(Obj::Map(map)) => {
                                if active.contains(&id) {
                                    out.push_str("{...}");
                                    continue;
                                }
                                active.push(id);
                                out.push('{');
                                tasks.push(Task::Exit(id));
                                tasks.push(Task::Lit("}"));
                                let entries = map.entries_vec(shapes);
                                for (idx, &(k, v)) in entries.iter().enumerate().rev() {
                                    tasks.push(Task::Val(v, depth + 1));
                                    tasks.push(Task::Owned(format!("{}: ", intern.get(k))));
                                    if idx > 0 {
                                        tasks.push(Task::Lit(", "));
                                    }
                                }
                            }
                            Some(Obj::Instance(inst)) => {
                                let Some(def) = self.model_def(inst.model_id) else {
                                    out.push_str("<instance>");
                                    continue;
                                };
                                let mname = intern.get(def.name);
                                if active.contains(&id) {
                                    out.push_str(&format!("{mname}(...)"));
                                    continue;
                                }
                                active.push(id);
                                out.push_str(mname);
                                out.push('(');
                                tasks.push(Task::Exit(id));
                                tasks.push(Task::Lit(")"));
                                for (idx, (&(fname, _), &fval)) in
                                    def.fields.iter().zip(inst.fields.iter()).enumerate().rev()
                                {
                                    tasks.push(Task::Val(fval, depth + 1));
                                    tasks.push(Task::Owned(format!("{}: ", intern.get(fname))));
                                    if idx > 0 {
                                        tasks.push(Task::Lit(", "));
                                    }
                                }
                            }
                            None => out.push_str("none"),
                        },
                    }
                }
            }
        }
        out
    }

    /// Iterative mark-sweep collector. Reclaims cycles without native recursion.
    /// Returns whether a model was freed, so that its id may be reused.
    pub fn collect(&mut self, roots: impl IntoIterator<Item = Value>) -> bool {
        // A new epoch makes every old mark stale, so none needs clearing.
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.marks.fill(0);
            self.epoch = 1;
        }
        self.marks.resize(self.slots.len(), 0);
        self.mark_stack.clear();
        let mut marker = Marker {
            marks: &mut self.marks,
            epoch: self.epoch,
            stack: &mut self.mark_stack,
        };
        // Values this collection has to look at. It sets how soon the next one runs.
        let mut scanned = 0usize;
        let mut bytes = 0usize;
        let mut live = 0usize;
        for root in roots {
            scanned += 1;
            marker.values(&[root]);
        }
        while let Some(id) = marker.stack.pop() {
            let Some(Some(obj)) = self.slots.get(id.0 as usize) else {
                continue;
            };
            live += 1;
            bytes += owned_bytes(obj);
            match obj {
                Obj::Text(_) | Obj::InlineText(_) | Obj::Upvalue(UpvalueState::Open(_)) => {}
                Obj::Grown { buf, .. } => marker.id(*buf),
                Obj::Upvalue(UpvalueState::Closed(v)) => marker.values(&[*v]),
                Obj::Closure { upvalues, .. } => {
                    for &id in upvalues {
                        marker.id(id);
                    }
                }
                Obj::List(items) | Obj::Map(MapRepr::Shaped { slots: items, .. }) => {
                    scanned += items.len();
                    marker.values(items);
                }
                Obj::Map(MapRepr::Dict(dict)) => {
                    scanned += dict.slots();
                    for (_, v) in dict.entries() {
                        marker.values(&[v]);
                    }
                }
                Obj::Model(def) => {
                    for &(_, def_val) in &def.fields {
                        marker.values(&[def_val.unwrap_or(Value::None)]);
                    }
                }
                Obj::Instance(inst) => {
                    scanned += inst.fields.len();
                    marker.id(inst.model_id);
                    marker.values(&inst.fields);
                }
            }
        }

        let mut freed_model = false;
        for (idx, slot) in self.slots.iter_mut().enumerate() {
            if self.marks[idx] == self.epoch {
                continue;
            }
            match slot {
                None => {}
                // Nothing to release, so skip the drop code.
                Some(Obj::InlineText(_) | Obj::Upvalue(_)) => std::mem::forget(slot.take()),
                Some(
                    Obj::List(items)
                    | Obj::Map(MapRepr::Shaped { slots: items, .. })
                    | Obj::Instance(Instance { fields: items, .. }),
                ) => {
                    let mut buffer = std::mem::take(items);
                    std::mem::forget(slot.take());
                    if buffer.capacity() != 0
                        && let Some(spare) = self.spare.get_mut(buffer.capacity())
                        && spare.len() < SPARE_COUNT
                    {
                        buffer.clear();
                        spare.push(buffer);
                    }
                }
                Some(obj) => {
                    freed_model |= matches!(obj, Obj::Model(_));
                    *slot = None;
                    // The slot can be reused, so drop any index for the old text.
                    if !self.text_index.is_empty() {
                        self.text_index.remove(&(idx as u64 | (1 << 32)));
                    }
                }
            }
        }
        self.cursor = 0;
        self.live_count = live;
        self.collections += 1;
        // Without the `scanned` term, a long list of numbers would be rescanned
        // every few hundred allocations.
        self.gc_threshold = live
            .saturating_mul(2)
            .max(live.saturating_add(scanned / 4))
            .max(INITIAL_GC_THRESHOLD);
        // Slots are reused but never given back, so they all count.
        self.heap_bytes = bytes + self.slots.capacity() * SLOT_BYTES;
        // Keep buffers for reuse only while memory is plentiful.
        let kept: usize = self
            .spare
            .iter()
            .enumerate()
            .map(|(n, s)| n * s.len())
            .sum();
        self.heap_bytes += kept * std::mem::size_of::<Value>();
        if self.heap_bytes > self.memory_limit / 2 {
            self.heap_bytes -= kept * std::mem::size_of::<Value>();
            self.spare = Default::default();
        }
        // Near the limit, still leave some room so that collections do not repeat.
        self.byte_threshold = self.heap_bytes.saturating_mul(2).max(INITIAL_GC_BYTES).min(
            self.memory_limit
                .max(self.heap_bytes + self.memory_limit / 16),
        );
        freed_model
    }
}
