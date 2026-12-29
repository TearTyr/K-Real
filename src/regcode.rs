use std::collections::HashMap;

use crate::fasthash::FastMap;
use crate::intern::fnv1a_64;

pub const MAX_REGS: usize = 250;

/// Fixed-width 32-bit register instruction opcodes (Lua 5.4 / Luau inspired).
/// Single-word ops occupy `0..=49`; two-word ops (with trailing AUX `u32`) occupy `50..`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Nop = 0,
    LoadK = 1,
    LoadG = 2,
    StoreG = 3,
    StoreConstG = 4,
    Move = 5,
    LoadNone = 6,
    BuildList = 7,
    ListAppend = 8,
    BuildMap = 9,
    MapSet = 10,
    Concat = 11,
    GetIndex = 12,
    SetIndex = 13,
    Neg = 14,
    Not = 15,
    IsNone = 16,
    IsNotNone = 17,
    Add = 18,
    Sub = 19,
    Mul = 20,
    Div = 21,
    Mod = 22,
    Pow = 23,
    Eq = 24,
    NotEq = 25,
    Lt = 26,
    Gt = 27,
    LtEq = 28,
    GtEq = 29,
    In = 30,
    CallPos = 31,
    EnterIter = 32,
    EnterRepeat = 33,
    ExitLoop = 34,
    PopHandler = 35,
    Print = 36,
    Show = 37,
    Assert = 38,
    Return = 39,
    AddIK = 40,
    SubIK = 41,
    LtIK = 42,
    LeIK = 43,
    GtIK = 44,
    GeIK = 45,
    LoadUpval = 46,
    StoreUpval = 47,
    CloseUpvals = 48,
    /// Raise `R[A]`. `B = 1` re-raises a caught message, keeping its line.
    Raise = 49,

    // Two-word instructions (followed by a single `AUX: u32` word).
    Jmp = 50,
    JmpIfFalse = 51,
    JmpIfTrue = 52,
    JmpIfSet = 53,
    StepIter = 54,
    StepRepeat = 55,
    PushHandler = 56,
    GetField = 57,
    SetField = 58,
    CallNamed = 59,
    CallMethod = 60,
    DefineModel = 61,
    Import = 62,
    Closure = 63,
    ImportFile = 64,
    /// `for each x in range(..)`: count without building the list. Jumps to AUX
    /// when the callee is the built-in `range`, else falls through to the call.
    EnterRange = 65,
}

impl Op {
    #[inline(always)]
    pub fn from_u8(byte: u8) -> Option<Self> {
        let op = match byte {
            0 => Self::Nop,
            1 => Self::LoadK,
            2 => Self::LoadG,
            3 => Self::StoreG,
            4 => Self::StoreConstG,
            5 => Self::Move,
            6 => Self::LoadNone,
            7 => Self::BuildList,
            8 => Self::ListAppend,
            9 => Self::BuildMap,
            10 => Self::MapSet,
            11 => Self::Concat,
            12 => Self::GetIndex,
            13 => Self::SetIndex,
            14 => Self::Neg,
            15 => Self::Not,
            16 => Self::IsNone,
            17 => Self::IsNotNone,
            18 => Self::Add,
            19 => Self::Sub,
            20 => Self::Mul,
            21 => Self::Div,
            22 => Self::Mod,
            23 => Self::Pow,
            24 => Self::Eq,
            25 => Self::NotEq,
            26 => Self::Lt,
            27 => Self::Gt,
            28 => Self::LtEq,
            29 => Self::GtEq,
            30 => Self::In,
            31 => Self::CallPos,
            32 => Self::EnterIter,
            33 => Self::EnterRepeat,
            34 => Self::ExitLoop,
            35 => Self::PopHandler,
            36 => Self::Print,
            37 => Self::Show,
            38 => Self::Assert,
            39 => Self::Return,
            40 => Self::AddIK,
            41 => Self::SubIK,
            42 => Self::LtIK,
            43 => Self::LeIK,
            44 => Self::GtIK,
            45 => Self::GeIK,
            46 => Self::LoadUpval,
            47 => Self::StoreUpval,
            48 => Self::CloseUpvals,
            49 => Self::Raise,
            50 => Self::Jmp,
            51 => Self::JmpIfFalse,
            52 => Self::JmpIfTrue,
            53 => Self::JmpIfSet,
            54 => Self::StepIter,
            55 => Self::StepRepeat,
            56 => Self::PushHandler,
            57 => Self::GetField,
            58 => Self::SetField,
            59 => Self::CallNamed,
            60 => Self::CallMethod,
            61 => Self::DefineModel,
            62 => Self::Import,
            63 => Self::Closure,
            64 => Self::ImportFile,
            65 => Self::EnterRange,
            _ => return None,
        };
        Some(op)
    }

    pub fn has_aux(self) -> bool {
        (self as u8) >= 50
    }
}

#[inline]
pub fn abc(op: Op, a: u8, b: u8, c: u8) -> u32 {
    (op as u32) | (u32::from(a) << 8) | (u32::from(b) << 16) | (u32::from(c) << 24)
}

#[inline]
pub fn abx(op: Op, a: u8, bx: u16) -> u32 {
    (op as u32) | (u32::from(a) << 8) | (u32::from(bx) << 16)
}

#[inline]
pub fn op_of(w: u32) -> u8 {
    (w & 0xff) as u8
}

#[inline]
pub fn a_of(w: u32) -> u8 {
    ((w >> 8) & 0xff) as u8
}

#[inline]
pub fn b_of(w: u32) -> u8 {
    ((w >> 16) & 0xff) as u8
}

#[inline]
pub fn c_of(w: u32) -> u8 {
    ((w >> 24) & 0xff) as u8
}

#[inline]
pub fn bx_of(w: u32) -> u16 {
    (w >> 16) as u16
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConstVal {
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    Fn(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebugSpan {
    pub line: u32,
    pub col: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpvalueDesc {
    pub is_local: bool,
    pub index: u8,
}

#[derive(Debug, Clone)]
pub struct ParamMeta {
    pub name: String,
    pub has_default: bool,
}

#[derive(Debug, Clone)]
pub struct CallMeta {
    pub arg_names: Vec<Option<String>>,
}

#[derive(Debug, Clone)]
pub struct ModelMeta {
    pub name: String,
    pub fields: Vec<(String, Option<u8>)>,
    pub methods: Vec<(String, u32)>,
}

#[derive(Debug, Clone)]
pub struct FuncCode {
    pub name: String,
    pub params: Vec<ParamMeta>,
    pub max_regs: u8,
    pub ic_count: u16,
    pub upvalues: Vec<UpvalueDesc>,
    pub code: std::rc::Rc<[u32]>,
    /// Cold debug side table aligned with `code` (never read on hot dispatch path).
    pub spans: Vec<DebugSpan>,
    pub call_metas: Vec<CallMeta>,
    pub model_metas: Vec<ModelMeta>,
}

impl FuncCode {
    pub fn line_at(&self, ip: usize) -> usize {
        self.spans.get(ip).map_or(0, |s| s.line as usize)
    }

    pub fn disassemble(&self, label: &str) -> String {
        let mut out = format!("=== {label} (regs: {}) ===\n", self.max_regs);
        let mut ip = 0usize;
        while ip < self.code.len() {
            let word = self.code[ip];
            let line = self.line_at(ip);
            let Some(op) = Op::from_u8(op_of(word)) else {
                out.push_str(&format!("{ip:04}  line {line:4}  Invalid({word:#x})\n"));
                ip += 1;
                continue;
            };
            if op.has_aux() {
                let aux = self.code.get(ip + 1).copied().unwrap_or(0);
                out.push_str(&format!(
                    "{ip:04}  line {line:4}  {op:?} a={} bx={} aux={aux}\n",
                    a_of(word),
                    bx_of(word)
                ));
                ip += 2;
            } else {
                out.push_str(&format!(
                    "{ip:04}  line {line:4}  {op:?} a={} b={} c={}\n",
                    a_of(word),
                    b_of(word),
                    c_of(word)
                ));
                ip += 1;
            }
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct Program {
    pub consts: Vec<ConstVal>,
    pub const_index: FastMap<u64, Vec<u16>>,
    pub global_names: Vec<String>,
    pub global_index: HashMap<String, u16>,
    pub funcs: Vec<FuncCode>,
    pub tests: Vec<(String, u32)>,
    /// Stand-in services per test function (`provide`). Source runs only:
    /// `.gec` files do not carry it.
    pub provided: Vec<(u32, u8)>,
    pub entry_func: u32,
    /// Imported files compiled into this program (`kreal build` only).
    pub modules: Vec<BundledModule>,
}

#[derive(Debug, Clone)]
pub struct BundledModule {
    pub entry: u32,
    pub exports: Vec<(String, u16)>,
}

impl Default for Program {
    fn default() -> Self {
        Self::new()
    }
}

impl Program {
    pub fn new() -> Self {
        let mut program = Self {
            consts: Vec::new(),
            const_index: FastMap::default(),
            global_names: Vec::new(),
            global_index: HashMap::new(),
            funcs: Vec::new(),
            tests: Vec::new(),
            provided: Vec::new(),
            entry_func: 0,
            modules: Vec::new(),
        };
        for name in crate::value::BUILTIN_NAMES {
            let _ = program.ensure_global(name);
        }
        program
    }

    pub fn ensure_global(&mut self, name: &str) -> Result<u16, crate::error::KError> {
        if let Some(&idx) = self.global_index.get(name) {
            return Ok(idx);
        }
        let idx = u16::try_from(self.global_names.len())
            .map_err(|_| crate::error::KError::compile("Global slot limit exceeded", 0, 0))?;
        self.global_names.push(name.to_string());
        self.global_index.insert(name.to_string(), idx);
        Ok(idx)
    }

    pub fn ensure_scoped_global(
        &mut self,
        scope_id: u32,
        name: &str,
    ) -> Result<u16, crate::error::KError> {
        if scope_id == 0 {
            return self.ensure_global(name);
        }
        let scoped_key = format!("mod#{scope_id}.{name}");
        self.ensure_global(&scoped_key)
    }

    pub fn truncate_consts(&mut self, len: usize) {
        self.consts.truncate(len);
        self.const_index.clear();
    }

    pub fn add_const(&mut self, val: ConstVal) -> Result<u16, crate::error::KError> {
        if self.const_index.is_empty() && !self.consts.is_empty() {
            for (pos, existing) in self.consts.iter().enumerate() {
                if let Some(h) = const_hash(existing) {
                    self.const_index.entry(h).or_default().push(pos as u16);
                }
            }
        }
        let hash = const_hash(&val);
        if let Some(h) = hash
            && let Some(bucket) = self.const_index.get(&h)
        {
            for &pos in bucket {
                if self.consts.get(usize::from(pos)) == Some(&val) {
                    return Ok(pos);
                }
            }
        }
        let idx = u16::try_from(self.consts.len())
            .map_err(|_| crate::error::KError::compile("Constant pool limit exceeded", 0, 0))?;
        self.consts.push(val);
        if let Some(h) = hash {
            self.const_index.entry(h).or_default().push(idx);
        }
        Ok(idx)
    }

    pub fn disassemble(&self) -> String {
        let mut out = String::new();
        for (idx, func) in self.funcs.iter().enumerate() {
            if idx > 0 {
                out.push('\n');
            }
            let label = if idx as u32 == self.entry_func {
                "<script>".to_string()
            } else {
                format!("when {}", func.name)
            };
            out.push_str(&func.disassemble(&label));
        }
        out
    }
}

fn const_hash(val: &ConstVal) -> Option<u64> {
    let mut buf = [0u8; 9];
    match val {
        ConstVal::None => Some(fnv1a_64(&[0])),
        ConstVal::Bool(b) => Some(fnv1a_64(&[1, u8::from(*b)])),
        ConstVal::Int(n) => {
            buf[0] = 2;
            buf[1..9].copy_from_slice(&n.to_le_bytes());
            Some(fnv1a_64(&buf))
        }
        ConstVal::Float(f) if f.is_nan() => None,
        ConstVal::Float(f) => {
            let bits = if *f == 0.0 { 0 } else { f.to_bits() };
            buf[0] = 3;
            buf[1..9].copy_from_slice(&bits.to_le_bytes());
            Some(fnv1a_64(&buf))
        }
        ConstVal::Text(s) => {
            let mut h = 0xcbf2_9ce4_8422_2325_u64;
            h ^= 4;
            h = h.wrapping_mul(0x0100_0000_01b3);
            for &b in s.as_bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
            Some(h)
        }
        ConstVal::Fn(fid) => {
            let mut fb = [0u8; 5];
            fb[0] = 5;
            fb[1..5].copy_from_slice(&fid.to_le_bytes());
            Some(fnv1a_64(&fb))
        }
    }
}
