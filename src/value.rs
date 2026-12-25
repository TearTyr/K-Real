use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const MAX_EQ_DEPTH: usize = 64;

#[derive(Debug, Clone)]
pub struct OrderedMap {
    entries: Vec<(String, Value)>,
    index: HashMap<String, usize>,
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

    pub fn insert(&mut self, key: String, val: Value) {
        if let Some(&pos) = self.index.get(&key) {
            self.entries[pos].1 = val;
        } else {
            let pos = self.entries.len();
            self.index.insert(key.clone(), pos);
            self.entries.push((key, val));
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let pos = self.index.remove(key)?;
        let (_, val) = self.entries.remove(pos);
        for idx in self.index.values_mut() {
            if *idx > pos {
                *idx -= 1;
            }
        }
        Some(val)
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.index.get(key).map(|&pos| &self.entries[pos].1)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn keys(&self) -> Vec<Value> {
        self.entries
            .iter()
            .map(|(k, _)| Value::Text(k.clone()))
            .collect()
    }

    pub fn values(&self) -> Vec<Value> {
        self.entries.iter().map(|(_, v)| v.clone()).collect()
    }

    pub fn entries(&self) -> &[(String, Value)] {
        &self.entries
    }
}

#[derive(Debug, Clone)]
pub struct ModelDef {
    pub name: String,
    pub fields: Vec<(String, Option<Value>)>,
}

#[derive(Debug, Clone)]
pub struct Instance {
    pub model_name: String,
    pub fields: OrderedMap,
}

#[derive(Debug, Clone)]
pub enum Value {
    Int(i64),
    Float(f64),
    Text(String),
    Bool(bool),
    None,
    List(Rc<RefCell<Vec<Value>>>),
    Map(Rc<RefCell<OrderedMap>>),
    Model(Rc<ModelDef>),
    Instance(Rc<RefCell<Instance>>),
    Function(usize),
    Builtin(&'static str),
    Module(&'static str),
}

impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Int(_) => "int",
            Self::Float(_) => "float",
            Self::Text(_) => "text",
            Self::Bool(_) => "bool",
            Self::None => "none",
            Self::List(_) => "list",
            Self::Map(_) => "map",
            Self::Model(_) => "model",
            Self::Instance(_) => "instance",
            Self::Function(_) | Self::Builtin(_) => "function",
            Self::Module(_) => "module",
        }
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::None => false,
            Self::Int(n) => *n != 0,
            Self::Float(f) => *f != 0.0 && !f.is_nan(),
            Self::Text(s) => !s.is_empty(),
            Self::List(l) => !l.borrow().is_empty(),
            Self::Map(m) => !m.borrow().is_empty(),
            Self::Model(_)
            | Self::Instance(_)
            | Self::Function(_)
            | Self::Builtin(_)
            | Self::Module(_) => true,
        }
    }

    pub fn display_raw(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            other => other.display_debug(),
        }
    }

    pub fn display_debug(&self) -> String {
        self.format_inner(0)
    }

    fn format_inner(&self, depth: usize) -> String {
        if depth > 16 {
            return "...".to_string();
        }
        match self {
            Self::Int(n) => n.to_string(),
            Self::Float(f) => {
                if f.fract() == 0.0 && f.is_finite() {
                    format!("{f:.1}")
                } else {
                    f.to_string()
                }
            }
            Self::Text(s) => format!("\"{s}\""),
            Self::Bool(b) => b.to_string(),
            Self::None => "none".to_string(),
            Self::List(list) => {
                let items: Vec<String> = list
                    .borrow()
                    .iter()
                    .map(|v| v.format_inner(depth + 1))
                    .collect();
                format!("[{}]", items.join(", "))
            }
            Self::Map(map) => {
                let pairs: Vec<String> = map
                    .borrow()
                    .entries()
                    .iter()
                    .map(|(k, v)| format!("{k}: {}", v.format_inner(depth + 1)))
                    .collect();
                format!("{{{}}}", pairs.join(", "))
            }
            Self::Model(def) => format!("<model {}>", def.name),
            Self::Instance(inst) => {
                let borrowed = inst.borrow();
                let pairs: Vec<String> = borrowed
                    .fields
                    .entries()
                    .iter()
                    .map(|(k, v)| format!("{k}: {}", v.format_inner(depth + 1)))
                    .collect();
                format!("{}({})", borrowed.model_name, pairs.join(", "))
            }
            Self::Function(id) => format!("<fn#{id}>"),
            Self::Builtin(name) => format!("<builtin {name}>"),
            Self::Module(name) => format!("<module {name}>"),
        }
    }

    pub fn clone_default(&self) -> Value {
        match self {
            Self::List(l) => {
                let cloned = l.borrow().iter().map(Self::clone_default).collect();
                Self::List(Rc::new(RefCell::new(cloned)))
            }
            Self::Map(m) => {
                let mut out = OrderedMap::new();
                for (k, v) in m.borrow().entries() {
                    out.insert(k.clone(), v.clone_default());
                }
                Self::Map(Rc::new(RefCell::new(out)))
            }
            other => other.clone(),
        }
    }

    pub fn equals(&self, other: &Value) -> bool {
        self.equals_inner(other, 0)
    }

    fn equals_inner(&self, other: &Value, depth: usize) -> bool {
        if depth > MAX_EQ_DEPTH {
            return false;
        }
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Float(a), Self::Float(b)) => a == b,
            (Self::Int(a), Self::Float(b)) => (*a as f64) == *b,
            (Self::Float(a), Self::Int(b)) => *a == (*b as f64),
            (Self::Text(a), Self::Text(b)) => a == b,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::None, Self::None) => true,
            (Self::List(a), Self::List(b)) => {
                if Rc::ptr_eq(a, b) {
                    return true;
                }
                let ba = a.borrow();
                let bb = b.borrow();
                ba.len() == bb.len()
                    && ba
                        .iter()
                        .zip(bb.iter())
                        .all(|(x, y)| x.equals_inner(y, depth + 1))
            }
            (Self::Map(a), Self::Map(b)) => {
                if Rc::ptr_eq(a, b) {
                    return true;
                }
                let ba = a.borrow();
                let bb = b.borrow();
                if ba.len() != bb.len() {
                    return false;
                }
                ba.entries()
                    .iter()
                    .all(|(k, v)| bb.get(k).is_some_and(|ov| v.equals_inner(ov, depth + 1)))
            }
            (Self::Model(a), Self::Model(b)) => Rc::ptr_eq(a, b),
            (Self::Instance(a), Self::Instance(b)) => Rc::ptr_eq(a, b),
            (Self::Function(a), Self::Function(b)) => a == b,
            (Self::Builtin(a), Self::Builtin(b)) => a == b,
            (Self::Module(a), Self::Module(b)) => a == b,
            _ => false,
        }
    }
}
