use std::collections::HashMap;

use crate::intern::SymId;

pub const BUILTIN_NAMES: [&str; 6] = ["len", "type_of", "text", "num", "range", "input"];
pub const MODULE_NAMES: [&str; 6] = ["math", "json", "sys", "fs", "random", "dom"];

pub const MOD_MATH: u16 = 0;
pub const MOD_JSON: u16 = 1;
pub const MOD_SYS: u16 = 2;
pub const MOD_FS: u16 = 3;
pub const MOD_RANDOM: u16 = 4;
pub const MOD_DOM: u16 = 5;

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

#[derive(Debug)]
pub struct OrderedMap {
    entries: Vec<(SymId, Value)>,
    index: HashMap<SymId, usize>,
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
            index: HashMap::new(),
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
        let (_, val) = self.entries.remove(pos);
        for idx in self.index.values_mut() {
            if *idx > pos {
                *idx -= 1;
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
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn keys(&self) -> Vec<Value> {
        self.entries.iter().map(|(k, _)| Value::Sym(*k)).collect()
    }

    pub fn values(&self) -> Vec<Value> {
        self.entries.iter().map(|(_, v)| *v).collect()
    }

    pub fn entries(&self) -> &[(SymId, Value)] {
        &self.entries
    }
}

#[derive(Debug, Clone)]
pub struct ModelDef {
    pub name: SymId,
    pub fields: Vec<(SymId, Option<Value>)>,
}

/// Model instances store dense field slots in declaration order (zero per-instance HashMap).
#[derive(Debug)]
pub struct Instance {
    pub model_id: ObjId,
    pub fields: Vec<Value>,
}

#[derive(Debug)]
pub enum Obj {
    Text(String),
    List(Vec<Value>),
    Map(OrderedMap),
    Model(ModelDef),
    Instance(Instance),
}

pub fn builtin_name(id: u16) -> &'static str {
    BUILTIN_NAMES.get(id as usize).copied().unwrap_or("unknown")
}

pub fn module_name(id: u16) -> &'static str {
    MODULE_NAMES.get(id as usize).copied().unwrap_or("unknown")
}
