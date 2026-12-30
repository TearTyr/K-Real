use std::collections::HashMap;
use std::rc::Rc;

use crate::Host;
use crate::arena::{Arena, GcStats, grown_bytes};
use crate::error::{ErrorKind, KError};
use crate::fasthash::FastMap;
use crate::fuse;
use crate::intern::{Interner, SymId};
use crate::kir::compile_module_into;
use crate::lexer::Lexer;
use crate::parser;
use crate::regcode::{ConstVal, Op, Program, a_of, b_of, bx_of, c_of, op_of};
use crate::shape::{ShapeId, ShapeTable};
use crate::stdlib::{
    RtCtx, as_float, call_bit, call_builtin, call_dom, call_fs, call_json, call_list_method,
    call_map_method, call_math, call_path, call_py, call_random, call_sys, call_text_method,
    expect_argc, resolve_index, resolve_slice_bounds,
};
use crate::value::{
    BUILTIN_NAMES, FuncId, INLINE_TEXT_MAX, Instance, MOD_BIT, MOD_DOM, MOD_FS, MOD_JSON, MOD_MATH,
    MOD_PATH, MOD_PY, MOD_RANDOM, MOD_SYS, MapRepr, ModelDef, Obj, ObjId, UpvalueState, Value,
    builtin_name, itoa, itoa_bytes,
};
use crate::verify::verify_funcs_from;

/// Texts at least this long share a buffer when something short is appended.
const GROW_MIN: usize = 256;
const MAX_CALL_DEPTH: usize = 10_000;
/// A function's code as compiled, and the copy with combined opcodes.
type FusedCode = (Rc<[u32]>, Rc<[u32]>);
/// Calls made from inside `map`/`filter` and similar recurse on the Rust stack,
/// so they need a much lower limit than ordinary calls.
const MAX_SYNC_DEPTH: usize = 40;
/// Room for deep recursion; the register file grows only as it is used.
const MAX_STACK_REGS: usize = 1 << 20;
/// Longest call trace printed with an error, split between both ends.
const MAX_TRACE_LINES: usize = 20;
const DEFAULT_RNG_SEED: u64 = 0x9e37_79b9_7f4a_7c15;
const MODEL_TAG_BIT: u32 = 0x8000_0000;
const METHOD_IC_SIZE: usize = 256;
const MAP_IC_SIZE: usize = 128;
const OP_ADD: u8 = Op::Add as u8;
const OP_ADD_IK: u8 = Op::AddIK as u8;
const OP_BUILD_LIST: u8 = Op::BuildList as u8;
const OP_BUILD_MAP: u8 = Op::BuildMap as u8;
const OP_CALL_METHOD: u8 = Op::CallMethod as u8;
const OP_CALL_POS: u8 = Op::CallPos as u8;
const OP_CLOSE_UPVALS: u8 = Op::CloseUpvals as u8;
const OP_CONCAT: u8 = Op::Concat as u8;
const OP_DIV: u8 = Op::Div as u8;
const OP_ENTER_RANGE: u8 = Op::EnterRange as u8;
const OP_EQ: u8 = Op::Eq as u8;
const OP_GE_IK: u8 = Op::GeIK as u8;
const OP_GET_FIELD: u8 = Op::GetField as u8;
const OP_GET_INDEX: u8 = Op::GetIndex as u8;
const OP_GT: u8 = Op::Gt as u8;
const OP_GT_EQ: u8 = Op::GtEq as u8;
const OP_GT_IK: u8 = Op::GtIK as u8;
const OP_IS_NONE: u8 = Op::IsNone as u8;
const OP_IS_NOT_NONE: u8 = Op::IsNotNone as u8;
const OP_JMP: u8 = Op::Jmp as u8;
const OP_JMP_IF_FALSE: u8 = Op::JmpIfFalse as u8;
const OP_JMP_IF_SET: u8 = Op::JmpIfSet as u8;
const OP_JMP_IF_TRUE: u8 = Op::JmpIfTrue as u8;
const OP_LE_IK: u8 = Op::LeIK as u8;
const OP_LOAD_G: u8 = Op::LoadG as u8;
const OP_LOAD_K: u8 = Op::LoadK as u8;
const OP_LOAD_NONE: u8 = Op::LoadNone as u8;
const OP_LOAD_UPVAL: u8 = Op::LoadUpval as u8;
const OP_LT: u8 = Op::Lt as u8;
const OP_LT_EQ: u8 = Op::LtEq as u8;
const OP_LT_IK: u8 = Op::LtIK as u8;
const OP_MOD: u8 = Op::Mod as u8;
const OP_MOVE: u8 = Op::Move as u8;
const OP_MUL: u8 = Op::Mul as u8;
const OP_NOP: u8 = Op::Nop as u8;
const OP_NOT_EQ: u8 = Op::NotEq as u8;
const OP_RETURN: u8 = Op::Return as u8;
const OP_SET_FIELD: u8 = Op::SetField as u8;
const OP_SET_INDEX: u8 = Op::SetIndex as u8;
const OP_STEP_ITER: u8 = Op::StepIter as u8;
const OP_STEP_REPEAT: u8 = Op::StepRepeat as u8;
const OP_STORE_CONST_G: u8 = Op::StoreConstG as u8;
const OP_STORE_G: u8 = Op::StoreG as u8;
const OP_STORE_UPVAL: u8 = Op::StoreUpval as u8;
const OP_SUB: u8 = Op::Sub as u8;
const OP_SUB_IK: u8 = Op::SubIK as u8;

#[derive(Clone, Copy)]
struct MapIcEntry {
    func_id: u32,
    ip: u32,
    count: u8,
    keys: [SymId; 8],
    shape: ShapeId,
}
const EMPTY_MAP_IC: MapIcEntry = MapIcEntry {
    func_id: u32::MAX,
    ip: 0,
    count: 0,
    keys: [SymId(0); 8],
    shape: ShapeId(0),
};

#[derive(Clone, Copy)]
struct FuncMeta {
    max_regs: u8,
    has_defaults: bool,
    param_len: u16,
}

#[derive(Clone, Copy)]
struct MethodSyms {
    add: SymId,
    pop: SymId,
    get: SymId,
    has: SymId,
    contains: SymId,
    starts_with: SymId,
    ends_with: SymId,
    sqrt: SymId,
    floor: SymId,
    split: SymId,
    upper: SymId,
    lower: SymId,
    replace: SymId,
    join: SymId,
    filter: SymId,
    map: SymId,
    band: SymId,
    bor: SymId,
    bxor: SymId,
    bnot: SymId,
    shl: SymId,
    shr: SymId,
}

#[derive(Clone, Copy)]
enum PureKernel {
    FilterModEq {
        divisor: i64,
        rem: i64,
        negate: bool,
    },
    MapAddInt(i64),
    MapSubInt(i64),
    MapMulInt(i64),
    Bytecode([Value; 4]),
}

#[derive(Clone, Copy)]
struct MethodIcEntry {
    func_id: u32,
    ip: u32,
    len: u8,
    entries: [(u32, u32); 4],
}

const EMPTY_METHOD_IC: MethodIcEntry = MethodIcEntry {
    func_id: u32::MAX,
    ip: 0,
    len: 0,
    entries: [(0, 0); 4],
};

impl MethodIcEntry {
    #[inline(always)]
    fn lookup(&self, func_id: u32, ip: u32, model_id: u32) -> Option<u32> {
        if self.func_id != func_id || self.ip != ip {
            return None;
        }
        if self.len > 0 && self.entries[0].0 == model_id {
            return Some(self.entries[0].1);
        }
        for &(mid, fid) in self.entries.iter().take(usize::from(self.len)).skip(1) {
            if mid == model_id {
                return Some(fid);
            }
        }
        None
    }

    fn record(&mut self, func_id: u32, ip: u32, model_id: u32, fid: u32) {
        if self.func_id != func_id || self.ip != ip {
            *self = Self {
                func_id,
                ip,
                len: 1,
                entries: [(model_id, fid), (0, 0), (0, 0), (0, 0)],
            };
            return;
        }
        let count = usize::from(self.len);
        for pair in &mut self.entries[..count] {
            if pair.0 == model_id {
                pair.1 = fid;
                return;
            }
        }
        if count < 4 {
            self.entries[count] = (model_id, fid);
            self.len += 1;
        } else {
            self.entries[0] = (model_id, fid);
        }
    }
}

#[derive(Clone, Copy)]
enum IcState {
    Empty,
    Poly { len: u8, entries: [(u32, u16); 4] },
    Mega,
}

impl IcState {
    #[inline(always)]
    fn lookup(self, tag: u32) -> Option<u16> {
        if let Self::Poly { len, entries } = self {
            if len > 0 && entries[0].0 == tag {
                return Some(entries[0].1);
            }
            for entry in entries.iter().take(usize::from(len)).skip(1) {
                if entry.0 == tag {
                    return Some(entry.1);
                }
            }
        }
        None
    }

    fn record(&mut self, tag: u32, offset: u16) {
        match self {
            Self::Empty => {
                *self = Self::Poly {
                    len: 1,
                    entries: [(tag, offset), (0, 0), (0, 0), (0, 0)],
                };
            }
            Self::Poly { len, entries } => {
                let count = usize::from(*len);
                for entry in &mut entries[..count] {
                    if entry.0 == tag {
                        entry.1 = offset;
                        return;
                    }
                }
                if count < 4 {
                    entries[count] = (tag, offset);
                    *len += 1;
                } else {
                    *self = Self::Mega;
                }
            }
            Self::Mega => {}
        }
    }

    fn clear_models(&mut self) {
        if let Self::Poly { len, entries } = self {
            let count = usize::from(*len);
            let mut kept = [(0u32, 0u16); 4];
            let mut write = 0;
            for &entry in &entries[..count] {
                if entry.0 & MODEL_TAG_BIT == 0 {
                    kept[write] = entry;
                    write += 1;
                }
            }
            if write == 0 {
                *self = Self::Empty;
            } else {
                *entries = kept;
                *len = write as u8;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct CallFrame {
    func_id: u32,
    ip: usize,
    base: usize,
    ret_reg: u8,
    handler_base: usize,
    loop_base: usize,
    closure: Option<ObjId>,
}

enum LoopState {
    Range { next: i64, end: i64 },
    Iter { items: Vec<Value>, index: usize },
    Repeat { remaining: i64 },
}

#[derive(Clone, Copy)]
struct ExceptionHandler {
    frame_depth: usize,
    loop_depth: usize,
    catch_ip: usize,
    is_global: bool,
    slot: u16,
}

enum MethodOutcome {
    Value(Value),
    Pushed,
}

pub struct TestReport {
    pub passed: usize,
    pub failed: Vec<(String, String)>,
}

/// Runs some calls outside the interpreter (see the `kreal-jit` crate).
pub trait NativeCalls {
    /// Returns `None` to have the VM run the call, for instance when native
    /// code would overflow or go more than `depth` calls deep.
    fn call(&mut self, func_id: u32, arg: Option<i64>, depth: usize) -> Option<i64>;
}

pub struct Vm {
    native: Option<Box<dyn NativeCalls>>,
    program: Program,
    arena: Arena,
    intern: Interner,
    shapes: ShapeTable,
    func_ics: Vec<Vec<IcState>>,
    func_metas: Vec<FuncMeta>,
    /// Per function: the original code and its `fuse`d copy.
    fused: Vec<FusedCode>,
    method_ics: Vec<MethodIcEntry>,
    map_ics: Vec<MapIcEntry>,
    method_syms: MethodSyms,
    last_key_obj: u32,
    last_key_sym: SymId,
    gc_roots: Vec<Value>,
    consts: Vec<Value>,
    globals: Vec<Value>,
    global_consts: Vec<bool>,
    regs: Vec<Value>,
    reg_top: usize,
    sync_depth: usize,
    frames: Vec<CallFrame>,
    loops: Vec<LoopState>,
    handlers: Vec<ExceptionHandler>,
    open_upvalues: Vec<(usize, ObjId)>,
    pinned_roots: Vec<Value>,
    /// Reused buffer for the piece being appended in `exec_add_slow`.
    scratch: String,
    module_cache: HashMap<String, Value>,
    loading_modules: Vec<String>,
    module_paths: Vec<Option<String>>,
    next_module_scope: u32,
    dom_handlers: HashMap<String, Value>,
    last_trace: Vec<(String, usize)>,
    fuel: Option<u64>,
    rng_state: u64,
}

impl Vm {
    pub fn set_native(&mut self, native: Box<dyn NativeCalls>) {
        self.native = Some(native);
    }

    pub fn new(program: Program) -> Self {
        let mut intern = Interner::new();
        let method_syms = MethodSyms {
            add: intern.intern("add", 0).unwrap_or(SymId(0)),
            pop: intern.intern("pop", 0).unwrap_or(SymId(0)),
            get: intern.intern("get", 0).unwrap_or(SymId(0)),
            has: intern.intern("has", 0).unwrap_or(SymId(0)),
            contains: intern.intern("contains", 0).unwrap_or(SymId(0)),
            starts_with: intern.intern("starts_with", 0).unwrap_or(SymId(0)),
            ends_with: intern.intern("ends_with", 0).unwrap_or(SymId(0)),
            sqrt: intern.intern("sqrt", 0).unwrap_or(SymId(0)),
            floor: intern.intern("floor", 0).unwrap_or(SymId(0)),
            split: intern.intern("split", 0).unwrap_or(SymId(0)),
            upper: intern.intern("upper", 0).unwrap_or(SymId(0)),
            lower: intern.intern("lower", 0).unwrap_or(SymId(0)),
            replace: intern.intern("replace", 0).unwrap_or(SymId(0)),
            join: intern.intern("join", 0).unwrap_or(SymId(0)),
            filter: intern.intern("filter", 0).unwrap_or(SymId(0)),
            map: intern.intern("map", 0).unwrap_or(SymId(0)),
            band: intern.intern("band", 0).unwrap_or(SymId(0)),
            bor: intern.intern("bor", 0).unwrap_or(SymId(0)),
            bxor: intern.intern("bxor", 0).unwrap_or(SymId(0)),
            bnot: intern.intern("bnot", 0).unwrap_or(SymId(0)),
            shl: intern.intern("shl", 0).unwrap_or(SymId(0)),
            shr: intern.intern("shr", 0).unwrap_or(SymId(0)),
        };
        let mut vm = Self {
            native: None,
            program,
            arena: Arena::new(),
            intern,
            shapes: ShapeTable::new(),
            func_ics: Vec::new(),
            func_metas: Vec::new(),
            fused: Vec::new(),
            method_ics: vec![EMPTY_METHOD_IC; METHOD_IC_SIZE],
            map_ics: vec![EMPTY_MAP_IC; MAP_IC_SIZE],
            method_syms,
            last_key_obj: u32::MAX,
            last_key_sym: SymId(0),
            gc_roots: Vec::new(),
            consts: Vec::new(),
            globals: Vec::new(),
            global_consts: Vec::new(),
            regs: vec![Value::None; 1024],
            reg_top: 0,
            sync_depth: 0,
            frames: Vec::with_capacity(64),
            loops: Vec::with_capacity(32),
            handlers: Vec::with_capacity(16),
            open_upvalues: Vec::new(),
            pinned_roots: Vec::new(),
            scratch: String::new(),
            module_cache: HashMap::new(),
            loading_modules: Vec::new(),
            module_paths: vec![None],
            next_module_scope: 1,
            dom_handlers: HashMap::new(),
            last_trace: Vec::new(),
            fuel: None,
            rng_state: DEFAULT_RNG_SEED,
        };
        let _ = vm.sync_tables(0);
        vm
    }

    pub fn set_fuel(&mut self, fuel: Option<u64>) {
        self.fuel = fuel;
    }

    /// Caps the memory the program's values may use.
    pub fn set_memory_limit(&mut self, bytes: usize) {
        self.arena.set_memory_limit(bytes);
    }

    pub fn set_entry_path(&mut self, path: Option<String>) {
        if self.module_paths.is_empty() {
            self.module_paths.push(path);
        } else {
            self.module_paths[0] = path;
        }
    }

    pub fn program_mut(&mut self) -> &mut Program {
        &mut self.program
    }

    pub fn gc_stats(&self) -> GcStats {
        self.arena.stats()
    }

    pub fn format_value(&self, val: Value) -> String {
        self.arena.display_debug(val, &self.intern, &self.shapes)
    }

    pub fn last_trace(&self) -> &[(String, usize)] {
        &self.last_trace
    }

    pub fn format_diagnostic(&self, err: &KError, source: Option<&str>) -> String {
        let mut out = format!("{err}\n");
        if let Some(src) = source
            && err.line > 0
            && let Some(src_line) = src.lines().nth(err.line - 1)
        {
            out.push_str(&format!("  {:>4} | {src_line}\n", err.line));
            let pad = err.col.saturating_sub(1);
            out.push_str(&format!("       | {}^\n", " ".repeat(pad)));
        }
        let total = self.last_trace.len();
        for (i, (name, line)) in self.last_trace.iter().rev().enumerate() {
            if total > MAX_TRACE_LINES && i == MAX_TRACE_LINES / 2 {
                out.push_str(&format!(
                    "  ... {} more calls ...\n",
                    total - MAX_TRACE_LINES
                ));
            }
            if total <= MAX_TRACE_LINES
                || i < MAX_TRACE_LINES / 2
                || i >= total - MAX_TRACE_LINES / 2
            {
                out.push_str(&format!("  in {name} (line {line})\n"));
            }
        }
        out
    }

    pub fn user_vars(&self) -> Vec<(String, String)> {
        let mut entries = Vec::new();
        for (idx, name) in self.program.global_names.iter().enumerate() {
            if BUILTIN_NAMES.contains(&name.as_str()) || name.starts_with("mod#") {
                continue;
            }
            if let Some(&val) = self.globals.get(idx)
                && !matches!(val, Value::Uninit)
            {
                entries.push((
                    name.clone(),
                    self.arena.display_debug(val, &self.intern, &self.shapes),
                ));
            }
        }
        crate::sorting::sort_by(&mut entries, |a, b| a.0 < b.0);
        entries
    }

    fn sync_tables(&mut self, line: usize) -> Result<(), KError> {
        let prev_globals = self.globals.len();
        let target_globals = self.program.global_names.len();
        if prev_globals < target_globals {
            self.globals.resize(target_globals, Value::Uninit);
            self.global_consts.resize(target_globals, false);
            for (idx, name) in BUILTIN_NAMES.iter().enumerate() {
                if idx < self.globals.len() && self.program.global_names[idx] == *name {
                    self.globals[idx] = Value::Builtin(idx as u16);
                }
            }
        }
        while self.consts.len() < self.program.consts.len() {
            let idx = self.consts.len();
            let cv = match &self.program.consts[idx] {
                ConstVal::None => Value::None,
                ConstVal::Bool(b) => Value::Bool(*b),
                ConstVal::Int(n) => Value::Int(*n),
                ConstVal::Float(f) => Value::Float(*f),
                ConstVal::Text(s) => Value::Sym(self.intern.intern(s, line)?),
                ConstVal::Fn(fid) => Value::Fn(FuncId(*fid)),
            };
            self.consts.push(cv);
        }
        while self.func_ics.len() < self.program.funcs.len() {
            let idx = self.func_ics.len();
            let ic_len = usize::from(self.program.funcs[idx].ic_count);
            self.func_ics.push(vec![IcState::Empty; ic_len]);
        }
        for (idx, func) in self.program.funcs.iter().enumerate() {
            let current =
                matches!(self.fused.get(idx), Some((from, _)) if Rc::ptr_eq(from, &func.code));
            if !current {
                let entry = (
                    Rc::clone(&func.code),
                    fuse::fuse(&func.code, &self.program.consts),
                );
                match self.fused.get_mut(idx) {
                    Some(slot) => *slot = entry,
                    None => self.fused.push(entry),
                }
            }
        }
        while self.func_metas.len() < self.program.funcs.len() {
            let f = &self.program.funcs[self.func_metas.len()];
            self.func_metas.push(FuncMeta {
                max_regs: f.max_regs,
                has_defaults: f.params.iter().any(|p| p.has_default),
                param_len: f.params.len() as u16,
            });
        }
        Ok(())
    }

    pub fn run_func(&mut self, func_id: u32, host: &mut dyn Host) -> Result<Value, KError> {
        self.sync_tables(0)?;
        self.frames.clear();
        self.loops.clear();
        self.handlers.clear();
        self.open_upvalues.clear();
        self.pinned_roots.clear();
        self.last_trace.clear();

        let max_regs = usize::from(self.program.funcs[func_id as usize].max_regs);
        self.ensure_regs(max_regs, 0)?;
        self.regs[..max_regs].fill(Value::None);
        self.reg_top = max_regs;
        self.frames.push(CallFrame {
            func_id,
            ip: 0,
            base: 0,
            ret_reg: 0,
            handler_base: 0,
            loop_base: 0,
            closure: None,
        });
        match self.run_until_depth(0, host) {
            Ok(v) => Ok(v),
            Err(err) => Err(self.fail_with_trace(err)),
        }
    }

    pub fn run_tests(&mut self, host: &mut dyn Host) -> Result<TestReport, KError> {
        let entry = self.program.entry_func;
        self.run_func(entry, host)?;
        let tests = self.program.tests.clone();
        let mut passed = 0usize;
        let mut failed = Vec::new();
        for (name, fid) in tests {
            let mask = self
                .program
                .provided
                .iter()
                .find(|(f, _)| *f == fid)
                .map_or(0, |(_, m)| *m);
            let mut stand_in = crate::provide::Provided::new(&mut *host, mask);
            match self.run_func_keep_state(fid, &mut stand_in) {
                Ok(_) => passed += 1,
                Err(err) => failed.push((name, err.to_string())),
            }
        }
        Ok(TestReport { passed, failed })
    }

    pub fn trigger_dom_event(&mut self, id: &str, host: &mut dyn Host) -> Result<bool, KError> {
        let Some(cb) = self.dom_handlers.get(id).copied() else {
            return Ok(false);
        };
        let _ = self.call_callable_sync(cb, &[], host, 0)?;
        Ok(true)
    }

    fn run_func_keep_state(&mut self, func_id: u32, host: &mut dyn Host) -> Result<Value, KError> {
        self.sync_tables(0)?;
        let base_depth = self.frames.len();
        let base_reg = self.reg_top;
        let saved_handlers = self.handlers.len();
        let saved_loops = self.loops.len();
        let max_regs = usize::from(self.program.funcs[func_id as usize].max_regs);
        self.ensure_regs(base_reg + max_regs, 0)?;
        self.regs[base_reg..base_reg + max_regs].fill(Value::None);
        self.reg_top = base_reg + max_regs;
        self.frames.push(CallFrame {
            func_id,
            ip: 0,
            base: base_reg,
            ret_reg: 0,
            handler_base: saved_handlers,
            loop_base: saved_loops,
            closure: None,
        });
        match self.run_until_depth(base_depth, host) {
            Ok(v) => {
                self.reg_top = base_reg;
                Ok(v)
            }
            Err(err) => {
                if base_depth == 0 {
                    Err(self.fail_with_trace(err))
                } else {
                    if !self.open_upvalues.is_empty() {
                        self.close_upvalues(base_reg);
                    }
                    self.frames.truncate(base_depth);
                    self.handlers.truncate(saved_handlers);
                    self.loops.truncate(saved_loops);
                    self.reg_top = base_reg;
                    Err(err)
                }
            }
        }
    }

    /// Runs a callback for `map`, `filter` and similar, limiting how deeply
    /// these can nest because each level uses the Rust stack.
    fn call_callable_sync(
        &mut self,
        callee: Value,
        args: &[Value],
        host: &mut dyn Host,
        line: usize,
    ) -> Result<Value, KError> {
        if self.sync_depth >= MAX_SYNC_DEPTH {
            return Err(KError::runtime(
                format!("Maximum callback depth ({MAX_SYNC_DEPTH}) exceeded"),
                line,
            ));
        }
        self.sync_depth += 1;
        let result = self.call_callable_inner(callee, args, host, line);
        self.sync_depth -= 1;
        result
    }

    fn call_callable_inner(
        &mut self,
        callee: Value,
        args: &[Value],
        host: &mut dyn Host,
        line: usize,
    ) -> Result<Value, KError> {
        let stop_depth = self.frames.len();
        let saved_reg_top = self.reg_top;
        let saved_handlers = self.handlers.len();
        let saved_loops = self.loops.len();

        let (target_id, closure) = match callee {
            Value::Fn(fid) => (fid.0, None),
            Value::Obj(cid) => match self.arena.get(cid) {
                Some(Obj::Closure { func_id, .. }) => (*func_id, Some(cid)),
                _ => {
                    return Err(KError::runtime(
                        format!(
                            "Value of type {} is not callable",
                            self.arena.type_name(callee)
                        ),
                        line,
                    ));
                }
            },
            Value::Builtin(id) => {
                let mut ctx = RtCtx {
                    arena: &mut self.arena,
                    intern: &mut self.intern,
                    shapes: &mut self.shapes,
                    host,
                    rng_state: &mut self.rng_state,
                };
                return call_builtin(id, args, &mut ctx, line);
            }
            other => {
                return Err(KError::runtime(
                    format!(
                        "Value of type {} is not callable",
                        self.arena.type_name(other)
                    ),
                    line,
                ));
            }
        };

        if self.frames.len() >= MAX_CALL_DEPTH {
            return Err(KError::runtime(
                format!("Maximum call depth ({MAX_CALL_DEPTH}) exceeded"),
                line,
            ));
        }
        self.consume_fuel(line)?;
        let param_len = self.program.funcs[target_id as usize].params.len();
        let callee_max = usize::from(self.program.funcs[target_id as usize].max_regs);
        if args.len() > param_len {
            let fname = &self.program.funcs[target_id as usize].name;
            return Err(KError::runtime(
                format!("Too many arguments for function '{fname}'"),
                line,
            ));
        }
        let new_base = saved_reg_top;
        self.ensure_regs(new_base + callee_max, line)?;
        self.regs[new_base..new_base + callee_max].fill(Value::None);
        for (idx, &arg) in args.iter().enumerate() {
            self.regs[new_base + idx] = arg;
        }
        for idx in args.len()..param_len {
            let param = &self.program.funcs[target_id as usize].params[idx];
            if !param.has_default {
                let fname = &self.program.funcs[target_id as usize].name;
                return Err(KError::runtime(
                    format!("Missing required argument '{}' for '{fname}'", param.name),
                    line,
                ));
            }
            self.regs[new_base + idx] = Value::Uninit;
        }
        self.reg_top = new_base + callee_max;
        self.frames.push(CallFrame {
            func_id: target_id,
            ip: 0,
            base: new_base,
            ret_reg: 0,
            handler_base: saved_handlers,
            loop_base: saved_loops,
            closure,
        });
        let res = self.run_until_depth(stop_depth, host);
        if !self.open_upvalues.is_empty() {
            self.close_upvalues(saved_reg_top);
        }
        self.frames.truncate(stop_depth);
        self.handlers.truncate(saved_handlers);
        self.loops.truncate(saved_loops);
        self.reg_top = saved_reg_top;
        res
    }

    fn run_until_depth(&mut self, stop_depth: usize, host: &mut dyn Host) -> Result<Value, KError> {
        let mut frame_idx = self.frames.len() - 1;
        let mut cur_func = self.frames[frame_idx].func_id;
        let mut cur_base = self.frames[frame_idx].base;
        let mut ip = self.frames[frame_idx].ip;
        let mut cur_closure = self.frames[frame_idx].closure;
        let has_fuel = self.fuel.is_some();
        // Kept beside `cur_func` so the loop does not index `funcs` on every
        // instruction. Every write to `cur_func` below must go through `enter!`.
        let mut cur_code = self.code_of(cur_func);
        macro_rules! enter {
            ($target:expr) => {{
                let target = $target;
                if target != cur_func {
                    cur_func = target;
                    cur_code = self.code_of(cur_func);
                }
            }};
        }

        'run: loop {
            let code: &[u32] = &cur_code;
            if ip >= code.len() {
                if !self.open_upvalues.is_empty() {
                    self.close_upvalues(cur_base);
                }
                let frame = self
                    .frames
                    .pop()
                    .ok_or_else(|| KError::runtime("Internal frame underflow", 0))?;
                self.handlers.truncate(frame.handler_base);
                self.loops.truncate(frame.loop_base);
                if self.frames.len() <= stop_depth {
                    self.reg_top = frame.base;
                    return Ok(Value::None);
                }
                frame_idx = self.frames.len() - 1;
                let caller = self.frames[frame_idx];
                enter!(caller.func_id);
                cur_base = caller.base;
                ip = caller.ip;
                cur_closure = caller.closure;
                let cmax = usize::from(self.func_metas[cur_func as usize].max_regs);
                self.reg_top = cur_base + cmax;
                self.regs[cur_base + usize::from(frame.ret_reg)] = Value::None;
                continue;
            }

            let word = code[ip];
            let op_byte = op_of(word);
            let inst_ip = ip;
            let aux = if (50..fuse::FIRST).contains(&op_byte) {
                ip += 2;
                code[inst_ip + 1]
            } else {
                ip += 1;
                0
            };

            let a = usize::from(a_of(word));
            let b = usize::from(b_of(word));
            let c = usize::from(c_of(word));

            let step_res: Result<(), KError> = match op_byte {
                OP_NOP => Ok(()),
                OP_LOAD_K => {
                    self.regs[cur_base + a] = self.consts[usize::from(bx_of(word))];
                    continue;
                }
                OP_LOAD_G => {
                    let g = usize::from(bx_of(word));
                    let val = self.globals[g];
                    if matches!(val, Value::Uninit) {
                        Err(self.undefined_global_err(g, cur_func, inst_ip))
                    } else {
                        self.regs[cur_base + a] = val;
                        continue;
                    }
                }
                OP_STORE_G => {
                    let g = bx_of(word);
                    let val = self.regs[cur_base + a];
                    if self.global_consts[usize::from(g)] {
                        let line = self.line_of(cur_func, inst_ip);
                        self.store_slot(true, g, cur_base, val, line)
                    } else {
                        self.globals[usize::from(g)] = val;
                        continue;
                    }
                }
                OP_STORE_CONST_G => {
                    let g = usize::from(bx_of(word));
                    if self.global_consts[g] || !matches!(self.globals[g], Value::Uninit) {
                        Err(self.const_redef_err(g, cur_func, inst_ip))
                    } else {
                        self.global_consts[g] = true;
                        self.globals[g] = self.regs[cur_base + a];
                        continue;
                    }
                }
                OP_MOVE => {
                    self.regs[cur_base + a] = self.regs[cur_base + b];
                    continue;
                }
                OP_LOAD_NONE => {
                    self.regs[cur_base + a] = Value::None;
                    continue;
                }
                OP_ADD => {
                    let x = self.regs[cur_base + b];
                    let y = self.regs[cur_base + c];
                    if let (Value::Int(i), Value::Int(j)) = (x, y) {
                        match i.checked_add(j) {
                            Some(sum) => {
                                self.regs[cur_base + a] = Value::Int(sum);
                                continue;
                            }
                            None => Err(self.overflow_err("addition", cur_func, inst_ip)),
                        }
                    } else if let Some((p, q)) = floats(x, y) {
                        self.regs[cur_base + a] = Value::Float(p + q);
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        let r = self.exec_add_slow(x, y, line).map(|v| {
                            self.regs[cur_base + a] = v;
                        });
                        if r.is_ok() && self.arena.should_collect() {
                            self.frames[frame_idx].ip = ip;
                            self.collect_garbage()
                        } else {
                            r
                        }
                    }
                }
                OP_SUB => {
                    let x = self.regs[cur_base + b];
                    let y = self.regs[cur_base + c];
                    if let (Value::Int(i), Value::Int(j)) = (x, y) {
                        match i.checked_sub(j) {
                            Some(d) => {
                                self.regs[cur_base + a] = Value::Int(d);
                                continue;
                            }
                            None => Err(self.overflow_err("subtraction", cur_func, inst_ip)),
                        }
                    } else if let Some((p, q)) = floats(x, y) {
                        self.regs[cur_base + a] = Value::Float(p - q);
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_num_slow(x, y, "subtraction", |p, q| p - q, line)
                            .map(|v| {
                                self.regs[cur_base + a] = v;
                            })
                    }
                }
                OP_MUL => {
                    let x = self.regs[cur_base + b];
                    let y = self.regs[cur_base + c];
                    if let (Value::Int(i), Value::Int(j)) = (x, y) {
                        match i.checked_mul(j) {
                            Some(p) => {
                                self.regs[cur_base + a] = Value::Int(p);
                                continue;
                            }
                            None => Err(self.overflow_err("multiplication", cur_func, inst_ip)),
                        }
                    } else if let Some((p, q)) = floats(x, y) {
                        self.regs[cur_base + a] = Value::Float(p * q);
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_num_slow(x, y, "multiplication", |p, q| p * q, line)
                            .map(|v| {
                                self.regs[cur_base + a] = v;
                            })
                    }
                }
                OP_ADD_IK => {
                    let x = self.regs[cur_base + b];
                    let imm = c as i64;
                    if let Value::Int(i) = x {
                        match i.checked_add(imm) {
                            Some(sum) => {
                                self.regs[cur_base + a] = Value::Int(sum);
                                continue;
                            }
                            None => Err(self.overflow_err("addition", cur_func, inst_ip)),
                        }
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_add_slow(x, Value::Int(imm), line).map(|v| {
                            self.regs[cur_base + a] = v;
                        })
                    }
                }
                OP_SUB_IK => {
                    let x = self.regs[cur_base + b];
                    let imm = c as i64;
                    if let Value::Int(i) = x {
                        match i.checked_sub(imm) {
                            Some(d) => {
                                self.regs[cur_base + a] = Value::Int(d);
                                continue;
                            }
                            None => Err(self.overflow_err("subtraction", cur_func, inst_ip)),
                        }
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_num_slow(x, Value::Int(imm), "subtraction", |p, q| p - q, line)
                            .map(|v| {
                                self.regs[cur_base + a] = v;
                            })
                    }
                }
                OP_LT => {
                    let x = self.regs[cur_base + b];
                    let y = self.regs[cur_base + c];
                    if let (Value::Int(i), Value::Int(j)) = (x, y) {
                        self.regs[cur_base + a] = Value::Bool(i < j);
                        ip = branch_after(code, ip, a, i < j);
                        continue;
                    } else if let Some((p, q)) = floats(x, y) {
                        let cond = p < q;
                        self.regs[cur_base + a] = Value::Bool(cond);
                        ip = branch_after(code, ip, a, cond);
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_cmp_slow(x, y, |p, q| p < q, |p, q| p < q, line)
                            .map(|v| {
                                self.regs[cur_base + a] = v;
                            })
                    }
                }
                OP_LT_IK => {
                    let x = self.regs[cur_base + b];
                    let imm = c as i64;
                    if let Value::Int(i) = x {
                        self.regs[cur_base + a] = Value::Bool(i < imm);
                        ip = branch_after(code, ip, a, i < imm);
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_cmp_slow(x, Value::Int(imm), |p, q| p < q, |p, q| p < q, line)
                            .map(|v| {
                                self.regs[cur_base + a] = v;
                            })
                    }
                }
                OP_LE_IK => {
                    let x = self.regs[cur_base + b];
                    let imm = c as i64;
                    if let Value::Int(i) = x {
                        self.regs[cur_base + a] = Value::Bool(i <= imm);
                        ip = branch_after(code, ip, a, i <= imm);
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_cmp_slow(x, Value::Int(imm), |p, q| p <= q, |p, q| p <= q, line)
                            .map(|v| {
                                self.regs[cur_base + a] = v;
                            })
                    }
                }
                OP_GT_IK => {
                    let x = self.regs[cur_base + b];
                    let imm = c as i64;
                    if let Value::Int(i) = x {
                        self.regs[cur_base + a] = Value::Bool(i > imm);
                        ip = branch_after(code, ip, a, i > imm);
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_cmp_slow(x, Value::Int(imm), |p, q| p > q, |p, q| p > q, line)
                            .map(|v| {
                                self.regs[cur_base + a] = v;
                            })
                    }
                }
                OP_GE_IK => {
                    let x = self.regs[cur_base + b];
                    let imm = c as i64;
                    if let Value::Int(i) = x {
                        self.regs[cur_base + a] = Value::Bool(i >= imm);
                        ip = branch_after(code, ip, a, i >= imm);
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_cmp_slow(x, Value::Int(imm), |p, q| p >= q, |p, q| p >= q, line)
                            .map(|v| {
                                self.regs[cur_base + a] = v;
                            })
                    }
                }
                OP_GT => {
                    let x = self.regs[cur_base + b];
                    let y = self.regs[cur_base + c];
                    if let (Value::Int(i), Value::Int(j)) = (x, y) {
                        self.regs[cur_base + a] = Value::Bool(i > j);
                        ip = branch_after(code, ip, a, i > j);
                        continue;
                    } else if let Some((p, q)) = floats(x, y) {
                        let cond = p > q;
                        self.regs[cur_base + a] = Value::Bool(cond);
                        ip = branch_after(code, ip, a, cond);
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_cmp_slow(x, y, |p, q| p > q, |p, q| p > q, line)
                            .map(|v| {
                                self.regs[cur_base + a] = v;
                            })
                    }
                }
                OP_LT_EQ => {
                    let x = self.regs[cur_base + b];
                    let y = self.regs[cur_base + c];
                    if let (Value::Int(i), Value::Int(j)) = (x, y) {
                        self.regs[cur_base + a] = Value::Bool(i <= j);
                        ip = branch_after(code, ip, a, i <= j);
                        continue;
                    } else if let Some((p, q)) = floats(x, y) {
                        let cond = p <= q;
                        self.regs[cur_base + a] = Value::Bool(cond);
                        ip = branch_after(code, ip, a, cond);
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_cmp_slow(x, y, |p, q| p <= q, |p, q| p <= q, line)
                            .map(|v| {
                                self.regs[cur_base + a] = v;
                            })
                    }
                }
                OP_GT_EQ => {
                    let x = self.regs[cur_base + b];
                    let y = self.regs[cur_base + c];
                    if let (Value::Int(i), Value::Int(j)) = (x, y) {
                        self.regs[cur_base + a] = Value::Bool(i >= j);
                        ip = branch_after(code, ip, a, i >= j);
                        continue;
                    } else if let Some((p, q)) = floats(x, y) {
                        let cond = p >= q;
                        self.regs[cur_base + a] = Value::Bool(cond);
                        ip = branch_after(code, ip, a, cond);
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_cmp_slow(x, y, |p, q| p >= q, |p, q| p >= q, line)
                            .map(|v| {
                                self.regs[cur_base + a] = v;
                            })
                    }
                }
                OP_EQ => {
                    let x = self.regs[cur_base + b];
                    let y = self.regs[cur_base + c];
                    let eq = match (x, y) {
                        (Value::Int(i), Value::Int(j)) => i == j,
                        (Value::Sym(i), Value::Sym(j)) => i == j,
                        (Value::Bool(i), Value::Bool(j)) => i == j,
                        (Value::None, Value::None) => true,
                        (Value::Obj(i), Value::Obj(j)) if i == j => true,
                        _ => self.arena.values_equal(x, y, &self.intern, &self.shapes),
                    };
                    self.regs[cur_base + a] = Value::Bool(eq);
                    ip = branch_after(code, ip, a, eq);
                    continue;
                }
                OP_NOT_EQ => {
                    let x = self.regs[cur_base + b];
                    let y = self.regs[cur_base + c];
                    let neq = match (x, y) {
                        (Value::Int(i), Value::Int(j)) => i != j,
                        (Value::Sym(i), Value::Sym(j)) => i != j,
                        (Value::Bool(i), Value::Bool(j)) => i != j,
                        (Value::None, Value::None) => false,
                        (Value::Obj(i), Value::Obj(j)) if i == j => false,
                        _ => !self.arena.values_equal(x, y, &self.intern, &self.shapes),
                    };
                    self.regs[cur_base + a] = Value::Bool(neq);
                    ip = branch_after(code, ip, a, neq);
                    continue;
                }
                OP_JMP => {
                    let target = aux as usize;
                    if self.fuel.is_none() {
                        ip = target;
                        continue;
                    }
                    let r = if target <= inst_ip {
                        let line = self.line_of(cur_func, inst_ip);
                        self.consume_fuel(line)
                    } else {
                        Ok(())
                    };
                    if r.is_ok() {
                        ip = target;
                    }
                    r
                }
                OP_JMP_IF_FALSE => {
                    let cond = self.regs[cur_base + a];
                    let truthy = match cond {
                        Value::Bool(b) => b,
                        Value::Int(n) => n != 0,
                        Value::None | Value::Uninit => false,
                        Value::Sym(sym) => sym.0 != 0,
                        _ => self.arena.is_truthy(cond, &self.intern),
                    };
                    if !truthy {
                        let target = aux as usize;
                        let r = if target <= inst_ip && self.fuel.is_some() {
                            let line = self.line_of(cur_func, inst_ip);
                            self.consume_fuel(line)
                        } else {
                            Ok(())
                        };
                        if r.is_ok() {
                            ip = target;
                        }
                        r
                    } else {
                        Ok(())
                    }
                }
                OP_JMP_IF_TRUE => {
                    let cond = self.regs[cur_base + a];
                    let truthy = match cond {
                        Value::Bool(b) => b,
                        Value::Int(n) => n != 0,
                        Value::None | Value::Uninit => false,
                        Value::Sym(sym) => sym.0 != 0,
                        _ => self.arena.is_truthy(cond, &self.intern),
                    };
                    if truthy {
                        let target = aux as usize;
                        let r = if target <= inst_ip && self.fuel.is_some() {
                            let line = self.line_of(cur_func, inst_ip);
                            self.consume_fuel(line)
                        } else {
                            Ok(())
                        };
                        if r.is_ok() {
                            ip = target;
                        }
                        r
                    } else {
                        Ok(())
                    }
                }
                OP_JMP_IF_SET => {
                    if !matches!(self.regs[cur_base + a], Value::Uninit) {
                        ip = aux as usize;
                    }
                    Ok(())
                }
                OP_CALL_POS => {
                    self.frames[frame_idx].ip = ip;
                    let callee = self.regs[cur_base + a];
                    if let Some(native) = self.native.as_mut()
                        && !has_fuel
                        && let Value::Fn(id) = callee
                        && let Some(arg) = match (b, self.regs.get(cur_base + a + 1)) {
                            (0, _) => Some(None),
                            (1, Some(&Value::Int(n))) => Some(Some(n)),
                            _ => None,
                        }
                        && let depth = MAX_CALL_DEPTH.saturating_sub(self.frames.len())
                        && let Some(out) = native.call(id.0, arg, depth)
                    {
                        self.regs[cur_base + c] = Value::Int(out);
                        continue;
                    }
                    let direct = match callee {
                        Value::Fn(target_id) => Some((target_id.0, None)),
                        Value::Builtin(0) if b == 1 => {
                            let val = self.regs[cur_base + a + 1];
                            if let Value::Obj(obj) = val {
                                if let Some(Obj::List(l)) = self.arena.get(obj) {
                                    self.regs[cur_base + c] = Value::Int(l.len() as i64);
                                    continue;
                                }
                                if let Some(Obj::Map(m)) = self.arena.get(obj) {
                                    self.regs[cur_base + c] = Value::Int(m.len() as i64);
                                    continue;
                                }
                            }
                            if let Some(n) = self.arena.char_len(val, &self.intern) {
                                self.regs[cur_base + c] = Value::Int(n as i64);
                                continue;
                            }
                            None
                        }
                        Value::Obj(obj_id) => match self.arena.get(obj_id) {
                            Some(Obj::Closure { func_id, .. }) => Some((*func_id, Some(obj_id))),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some((target_id, closure)) = direct
                        && !has_fuel
                        && self.frames.len() < MAX_CALL_DEPTH
                    {
                        let caller_max = usize::from(self.func_metas[cur_func as usize].max_regs);
                        let new_base = cur_base + caller_max;
                        let meta = self.func_metas[target_id as usize];
                        let callee_max = usize::from(meta.max_regs);
                        if b == usize::from(meta.param_len)
                            && new_base + callee_max <= self.regs.len()
                        {
                            let arg_start = cur_base + a + 1;
                            if b == 1 {
                                self.regs[new_base] = self.regs[arg_start];
                            } else if b > 0 {
                                self.regs.copy_within(arg_start..arg_start + b, new_base);
                            }
                            if b < callee_max {
                                self.regs[new_base + b..new_base + callee_max].fill(Value::None);
                            }
                            self.reg_top = new_base + callee_max;
                            frame_idx = self.frames.len();
                            self.frames.push(CallFrame {
                                func_id: target_id,
                                ip: 0,
                                base: new_base,
                                ret_reg: c as u8,
                                handler_base: self.handlers.len(),
                                loop_base: self.loops.len(),
                                closure,
                            });
                            enter!(target_id);
                            cur_base = new_base;
                            ip = 0;
                            cur_closure = closure;
                            continue;
                        }
                    }
                    let mut r = if let Some((target_id, closure)) = direct {
                        self.push_fn_frame(
                            target_id,
                            closure,
                            cur_base + a + 1,
                            b,
                            c as u8,
                            cur_func,
                            cur_base,
                            inst_ip,
                        )
                    } else {
                        self.call_pos_slow(
                            callee,
                            cur_base + a + 1,
                            b,
                            c as u8,
                            cur_func,
                            inst_ip,
                            host,
                        )
                    };
                    if r.is_ok() {
                        frame_idx = self.frames.len() - 1;
                        let f = self.frames[frame_idx];
                        enter!(f.func_id);
                        cur_base = f.base;
                        ip = f.ip;
                        cur_closure = f.closure;
                        if direct.is_none() && self.arena.should_collect() {
                            r = self.collect_garbage();
                        }
                    }
                    r
                }
                OP_RETURN => {
                    let ret = self.regs[cur_base + a];
                    if !self.open_upvalues.is_empty() {
                        self.close_upvalues(cur_base);
                    }
                    let frame = self
                        .frames
                        .pop()
                        .ok_or_else(|| KError::runtime("Internal frame underflow", 0))?;
                    if self.handlers.len() != frame.handler_base {
                        self.handlers.truncate(frame.handler_base);
                    }
                    if self.loops.len() != frame.loop_base {
                        self.loops.truncate(frame.loop_base);
                    }
                    if self.frames.len() <= stop_depth {
                        self.reg_top = frame.base;
                        return Ok(ret);
                    }
                    frame_idx = self.frames.len() - 1;
                    let caller = self.frames[frame_idx];
                    enter!(caller.func_id);
                    cur_base = caller.base;
                    ip = caller.ip;
                    cur_closure = caller.closure;
                    let cmax = usize::from(self.func_metas[cur_func as usize].max_regs);
                    self.reg_top = cur_base + cmax;
                    self.regs[cur_base + usize::from(frame.ret_reg)] = ret;
                    continue;
                }
                OP_GET_FIELD => {
                    let obj = self.regs[cur_base + b];
                    let ic_id = (aux >> 16) as usize;
                    let const_idx = (aux & 0xffff) as usize;
                    if let Some(val) = self.get_field_fast(cur_func, ic_id, obj) {
                        self.regs[cur_base + a] = val;
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.get_field_slow(cur_func, ic_id, const_idx, obj, line)
                            .map(|v| {
                                self.regs[cur_base + a] = v;
                            })
                    }
                }
                OP_SET_FIELD => {
                    let obj = self.regs[cur_base + a];
                    let val = self.regs[cur_base + b];
                    let ic_id = (aux >> 16) as usize;
                    let const_idx = (aux & 0xffff) as usize;
                    if self.set_field_fast(cur_func, ic_id, obj, val) {
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.set_field_slow(cur_func, ic_id, const_idx, obj, val, line)
                    }
                }
                OP_BUILD_LIST => {
                    let line = self.line_of(cur_func, inst_ip);
                    let items = if c == 0 {
                        Vec::new()
                    } else {
                        self.regs[cur_base + b..cur_base + b + c].to_vec()
                    };
                    let r = self
                        .arena
                        .alloc_list(items, line)
                        .map(|v| self.regs[cur_base + a] = v);
                    if r.is_ok() && self.arena.should_collect() {
                        self.frames[frame_idx].ip = ip;
                        self.collect_garbage()
                    } else {
                        r
                    }
                }
                OP_BUILD_MAP => {
                    let line = self.line_of(cur_func, inst_ip);
                    let r = self.exec_build_map(cur_func, inst_ip, cur_base, a, b, c, line);
                    if r.is_ok() && self.arena.should_collect() {
                        self.frames[frame_idx].ip = ip;
                        self.collect_garbage()
                    } else {
                        r
                    }
                }
                OP_CONCAT => {
                    let line = self.line_of(cur_func, inst_ip);
                    let r = self.exec_concat(cur_base, a, b, c, line);
                    if r.is_ok() && self.arena.should_collect() {
                        self.frames[frame_idx].ip = ip;
                        self.collect_garbage()
                    } else {
                        r
                    }
                }
                OP_IS_NONE => {
                    let is_none = matches!(self.regs[cur_base + b], Value::None);
                    self.regs[cur_base + a] = Value::Bool(is_none);
                    ip = branch_after(code, ip, a, is_none);
                    continue;
                }
                OP_IS_NOT_NONE => {
                    let not_none = !matches!(self.regs[cur_base + b], Value::None);
                    self.regs[cur_base + a] = Value::Bool(not_none);
                    ip = branch_after(code, ip, a, not_none);
                    continue;
                }
                OP_GET_INDEX => {
                    let obj = self.regs[cur_base + b];
                    let idx = self.regs[cur_base + c];
                    if let Value::Obj(id) = obj {
                        if let Value::Int(i) = idx
                            && i >= 0
                            && let Some(Obj::List(list)) = self.arena.get(id)
                            && let Some(&val) = list.get(i as usize)
                        {
                            self.regs[cur_base + a] = val;
                            continue;
                        }
                        let map_sym = match idx {
                            Value::Sym(sym) => Some(sym),
                            Value::Obj(kid) if kid.0 == self.last_key_obj => {
                                Some(self.last_key_sym)
                            }
                            _ => None,
                        };
                        if let Some(sym) = map_sym
                            && let Some(Obj::Map(map)) = self.arena.get(id)
                            && let Some(val) = map.get(sym, &self.shapes)
                        {
                            self.regs[cur_base + a] = val;
                            continue;
                        }
                    }
                    let line = self.line_of(cur_func, inst_ip);
                    let r = self
                        .get_index(obj, idx, line)
                        .map(|v| self.regs[cur_base + a] = v);
                    if r.is_ok() && self.arena.should_collect() {
                        self.frames[frame_idx].ip = ip;
                        self.collect_garbage()
                    } else {
                        r
                    }
                }
                OP_SET_INDEX => {
                    let obj = self.regs[cur_base + a];
                    let idx = self.regs[cur_base + b];
                    let val = self.regs[cur_base + c];
                    if let Value::Obj(id) = obj {
                        if let Value::Int(i) = idx
                            && i >= 0
                            && let Some(Obj::List(list)) = self.arena.get_mut(id)
                            && let Some(slot) = list.get_mut(i as usize)
                        {
                            *slot = val;
                            continue;
                        }
                        let map_sym = match idx {
                            Value::Sym(sym) => Some(sym),
                            Value::Obj(kid) if kid.0 == self.last_key_obj => {
                                Some(self.last_key_sym)
                            }
                            _ => None,
                        };
                        if let Some(sym) = map_sym
                            && let Some(Obj::Map(map)) = self.arena.get_mut(id)
                        {
                            map.insert(sym, val, &mut self.shapes);
                            continue;
                        }
                    }
                    let line = self.line_of(cur_func, inst_ip);
                    self.set_index(obj, idx, val, line)
                }
                OP_CALL_METHOD => 'call: {
                    self.frames[frame_idx].ip = ip;
                    let obj_reg = cur_base + a;
                    let recv = self.regs[obj_reg];
                    if b == 1
                        && let Some(&Value::Sym(name_sym)) = self.consts.get(aux as usize)
                    {
                        let arg = self.regs[obj_reg + 1];
                        let syms = self.method_syms;
                        if name_sym == syms.add {
                            if let Value::Obj(id) = recv
                                && let Some(Obj::List(list)) = self.arena.get_mut(id)
                            {
                                let full = list.len() == list.capacity();
                                list.push(arg);
                                self.regs[cur_base + c] = Value::None;
                                if !full {
                                    continue 'run;
                                }
                                break 'call self.list_grew(id);
                            }
                        } else if name_sym == syms.contains
                            || name_sym == syms.starts_with
                            || name_sym == syms.ends_with
                        {
                            if let Some(hay) = self.arena.bytes_of(recv, &self.intern)
                                && let Some(needle) = self.arena.bytes_of(arg, &self.intern)
                            {
                                let hit = if name_sym == syms.contains {
                                    bytes_contains(hay, needle)
                                } else if name_sym == syms.starts_with {
                                    hay.starts_with(needle)
                                } else {
                                    hay.ends_with(needle)
                                };
                                self.regs[cur_base + c] = Value::Bool(hit);
                                continue 'run;
                            }
                        } else if let Value::Module(MOD_MATH) = recv {
                            if name_sym == syms.sqrt
                                && let Value::Float(x) = arg
                                && x >= 0.0
                            {
                                self.regs[cur_base + c] = Value::Float(x.sqrt());
                                continue 'run;
                            }
                            if name_sym == syms.floor
                                && let Value::Float(x) = arg
                            {
                                let f = x.floor();
                                if f.is_finite()
                                    && (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0)
                                        .contains(&f)
                                {
                                    self.regs[cur_base + c] = Value::Int(f as i64);
                                    continue 'run;
                                }
                            }
                        } else if let Value::Module(MOD_BIT) = recv
                            && name_sym == syms.bnot
                            && let Value::Int(x) = arg
                        {
                            self.regs[cur_base + c] = Value::Int(!x);
                            continue 'run;
                        }
                    } else if b == 2
                        && let Value::Module(MOD_BIT) = recv
                        && let Some(&Value::Sym(name_sym)) = self.consts.get(aux as usize)
                        && let (Value::Int(x), Value::Int(y)) =
                            (self.regs[obj_reg + 1], self.regs[obj_reg + 2])
                    {
                        let syms = self.method_syms;
                        let val = if name_sym == syms.band {
                            Some(x & y)
                        } else if name_sym == syms.bor {
                            Some(x | y)
                        } else if name_sym == syms.bxor {
                            Some(x ^ y)
                        } else if name_sym == syms.shl && (0..64).contains(&y) {
                            Some(((x as u64) << (y as u32)) as i64)
                        } else if name_sym == syms.shr && (0..64).contains(&y) {
                            Some(((x as u64) >> (y as u32)) as i64)
                        } else {
                            None
                        };
                        if let Some(v) = val {
                            self.regs[cur_base + c] = Value::Int(v);
                            continue 'run;
                        }
                    } else if b == 0
                        && let Some(&Value::Sym(name_sym)) = self.consts.get(aux as usize)
                        && name_sym == self.method_syms.pop
                        && let Value::Obj(id) = recv
                        && let Some(Obj::List(list)) = self.arena.get_mut(id)
                        && let Some(val) = list.pop()
                    {
                        self.regs[cur_base + c] = val;
                        continue 'run;
                    }
                    if b == 2
                        && let Value::Obj(id) = recv
                        && let Some(&Value::Sym(name_sym)) = self.consts.get(aux as usize)
                        && name_sym == self.method_syms.get
                        && let Some(Obj::Map(map)) = self.arena.get(id)
                    {
                        let key_val = self.regs[obj_reg + 1];
                        let found_sym = match key_val {
                            Value::Sym(sym) => Some(Some(sym)),
                            Value::Obj(kid) if kid.0 == self.last_key_obj => {
                                Some(Some(self.last_key_sym))
                            }
                            other => {
                                if let Some(kb) = self.arena.bytes_of(other, &self.intern) {
                                    let looked = self.intern.lookup_bytes(kb);
                                    if let (Value::Obj(kid), Some(s)) = (other, looked) {
                                        self.last_key_obj = kid.0;
                                        self.last_key_sym = s;
                                    }
                                    Some(looked)
                                } else {
                                    None
                                }
                            }
                        };
                        if let Some(sym_opt) = found_sym {
                            let val = sym_opt
                                .and_then(|sym| map.get(sym, &self.shapes))
                                .unwrap_or(self.regs[obj_reg + 2]);
                            self.regs[cur_base + c] = val;
                            continue 'run;
                        }
                    }
                    let cached = if let Value::Obj(id) = recv
                        && let Some(Obj::Instance(inst)) = self.arena.get(id)
                    {
                        let slot =
                            ((cur_func as usize).wrapping_mul(31) ^ inst_ip) & (METHOD_IC_SIZE - 1);
                        self.method_ics[slot].lookup(cur_func, inst_ip as u32, inst.model_id.0)
                    } else {
                        None
                    };
                    if let Some(target_fid) = cached
                        && !has_fuel
                        && self.frames.len() < MAX_CALL_DEPTH
                    {
                        let caller_max = usize::from(self.func_metas[cur_func as usize].max_regs);
                        let new_base = cur_base + caller_max;
                        let meta = self.func_metas[target_fid as usize];
                        let callee_max = usize::from(meta.max_regs);
                        let argc = b + 1;
                        if argc == usize::from(meta.param_len)
                            && new_base + callee_max <= self.regs.len()
                        {
                            if argc == 2 {
                                self.regs[new_base] = self.regs[obj_reg];
                                self.regs[new_base + 1] = self.regs[obj_reg + 1];
                            } else {
                                self.regs.copy_within(obj_reg..obj_reg + argc, new_base);
                            }
                            if argc < callee_max {
                                self.regs[new_base + argc..new_base + callee_max].fill(Value::None);
                            }
                            self.reg_top = new_base + callee_max;
                            frame_idx = self.frames.len();
                            self.frames.push(CallFrame {
                                func_id: target_fid,
                                ip: 0,
                                base: new_base,
                                ret_reg: c as u8,
                                handler_base: self.handlers.len(),
                                loop_base: self.loops.len(),
                                closure: None,
                            });
                            enter!(target_fid);
                            cur_base = new_base;
                            ip = 0;
                            cur_closure = None;
                            continue 'run;
                        }
                    }
                    let mut r = if let Some(target_fid) = cached {
                        self.push_fn_frame(
                            target_fid,
                            None,
                            obj_reg,
                            b + 1,
                            c as u8,
                            cur_func,
                            cur_base,
                            inst_ip,
                        )
                    } else {
                        self.exec_call_method(word, aux, cur_func, cur_base, inst_ip, host)
                    };
                    if r.is_ok() {
                        frame_idx = self.frames.len() - 1;
                        let f = self.frames[frame_idx];
                        enter!(f.func_id);
                        cur_base = f.base;
                        ip = f.ip;
                        cur_closure = f.closure;
                        if cached.is_none() && self.arena.should_collect() {
                            r = self.collect_garbage();
                        }
                    }
                    r
                }
                OP_LOAD_UPVAL => {
                    let val = self.read_upvalue(cur_closure, b);
                    self.regs[cur_base + a] = val;
                    continue;
                }
                OP_STORE_UPVAL => {
                    let val = self.regs[cur_base + a];
                    self.write_upvalue(cur_closure, b, val);
                    continue;
                }
                OP_CLOSE_UPVALS => {
                    self.close_upvalues(cur_base + a);
                    Ok(())
                }
                OP_DIV => {
                    let x = self.regs[cur_base + b];
                    let y = self.regs[cur_base + c];
                    if let Some((p, q)) = floats(x, y)
                        && q != 0.0
                    {
                        self.regs[cur_base + a] = Value::Float(p / q);
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_div(x, y, line).map(|v| {
                            self.regs[cur_base + a] = v;
                        })
                    }
                }
                OP_MOD => {
                    let x = self.regs[cur_base + b];
                    let y = self.regs[cur_base + c];
                    // A positive divisor can neither divide by zero nor overflow.
                    if let (Value::Int(i), Value::Int(j)) = (x, y)
                        && j > 0
                    {
                        self.regs[cur_base + a] = Value::Int(fast_mod_pos(i, j));
                        continue;
                    } else {
                        let line = self.line_of(cur_func, inst_ip);
                        self.exec_mod(x, y, line).map(|v| {
                            self.regs[cur_base + a] = v;
                        })
                    }
                }
                OP_STEP_ITER => {
                    let mut r = Ok(());
                    if self.fuel.is_some() {
                        let line = self.line_of(cur_func, inst_ip);
                        r = self.consume_fuel(line);
                    }
                    let mut next = None;
                    if r.is_ok() {
                        match self.loops.last_mut() {
                            Some(LoopState::Iter { items, index }) => {
                                next = items.get(*index).copied();
                                *index += 1;
                                if next.is_none() {
                                    self.loops.pop();
                                    ip = aux as usize;
                                }
                            }
                            Some(LoopState::Range { next: at, end }) => {
                                if *at < *end {
                                    next = Some(Value::Int(*at));
                                    *at += 1;
                                } else {
                                    self.loops.pop();
                                    ip = aux as usize;
                                }
                            }
                            _ => {
                                r = Err(KError::runtime(
                                    "Internal iterator state error",
                                    self.line_of(cur_func, inst_ip),
                                ));
                            }
                        }
                    }
                    if let Some(val) = next {
                        if a == 0 {
                            self.regs[cur_base + usize::from(bx_of(word))] = val;
                        } else {
                            let line = self.line_of(cur_func, inst_ip);
                            r = self.store_slot(true, bx_of(word), cur_base, val, line);
                        }
                    }
                    r
                }
                OP_ENTER_RANGE => {
                    let bounds = match (self.regs[cur_base + a], b) {
                        (Value::Builtin(id), 1) if builtin_name(id) == "range" => {
                            match self.regs[cur_base + a + 1] {
                                Value::Int(end) => Some((0, end)),
                                _ => None,
                            }
                        }
                        (Value::Builtin(id), 2) if builtin_name(id) == "range" => {
                            match (self.regs[cur_base + a + 1], self.regs[cur_base + a + 2]) {
                                (Value::Int(start), Value::Int(end)) => Some((start, end)),
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    // Bad arguments and oversize ranges go to `range` for its error.
                    if let Some((next, end)) = bounds
                        && end.saturating_sub(next) <= 1_000_000
                    {
                        self.loops.push(LoopState::Range { next, end });
                        ip = aux as usize;
                        continue;
                    }
                    Ok(())
                }
                OP_STEP_REPEAT => {
                    let mut r = Ok(());
                    if self.fuel.is_some() {
                        let line = self.line_of(cur_func, inst_ip);
                        r = self.consume_fuel(line);
                    }
                    if r.is_ok() {
                        match self.loops.last_mut() {
                            Some(LoopState::Repeat { remaining }) => {
                                if *remaining > 0 {
                                    *remaining -= 1;
                                } else {
                                    self.loops.pop();
                                    ip = aux as usize;
                                }
                            }
                            _ => {
                                r = Err(KError::runtime(
                                    "Internal repeat state error",
                                    self.line_of(cur_func, inst_ip),
                                ));
                            }
                        }
                    }
                    r
                }
                // Combined opcodes written by `fuse`. When the plain case does not
                // apply, rerun this position from the original code.
                fuse::K_ADD | fuse::K_SUB | fuse::K_MUL | fuse::K_MOD | fuse::K_EQ | fuse::K_LT => {
                    let k = self.consts[usize::from(bx_of(word))];
                    let next = code[ip];
                    // Load first: the other operand may be this same register.
                    self.regs[cur_base + a] = k;
                    let x = self.regs[cur_base + usize::from(b_of(next))];
                    let dst = cur_base + usize::from(a_of(next));
                    let done = match (x, k) {
                        (Value::Int(i), Value::Int(j)) => match op_byte {
                            fuse::K_ADD => i.checked_add(j).map(Value::Int),
                            fuse::K_SUB => i.checked_sub(j).map(Value::Int),
                            fuse::K_MUL => i.checked_mul(j).map(Value::Int),
                            fuse::K_MOD => (j > 0).then(|| Value::Int(fast_mod_pos(i, j))),
                            fuse::K_EQ => Some(Value::Bool(i == j)),
                            _ => Some(Value::Bool(i < j)),
                        },
                        _ => None,
                    };
                    if let Some(value) = done {
                        self.regs[dst] = value;
                        ip += 1;
                        if let Value::Bool(cond) = value {
                            ip = branch_after(code, ip, usize::from(a_of(next)), cond);
                        }
                    } else {
                        cur_code = Rc::clone(&self.program.funcs[cur_func as usize].code);
                        ip = inst_ip;
                    }
                    continue;
                }
                fuse::INC_G => {
                    let g = usize::from(bx_of(word));
                    let step = code[ip];
                    let sum = match self.globals[g] {
                        Value::Int(i) if !self.global_consts[g] => {
                            i.checked_add(i64::from(c_of(step))).map(|sum| (i, sum))
                        }
                        _ => None,
                    };
                    if let Some((old, sum)) = sum {
                        self.regs[cur_base + a] = Value::Int(old);
                        self.regs[cur_base + usize::from(a_of(step))] = Value::Int(sum);
                        self.globals[g] = Value::Int(sum);
                        ip += 2;
                    } else {
                        cur_code = Rc::clone(&self.program.funcs[cur_func as usize].code);
                        ip = inst_ip;
                    }
                    continue;
                }
                fuse::G_K_LT => {
                    let next = code[ip];
                    let cmp = code[ip + 1];
                    let x = self.globals[usize::from(bx_of(word))];
                    let k = self.consts[usize::from(bx_of(next))];
                    if let (Value::Int(i), Value::Int(j)) = (x, k) {
                        self.regs[cur_base + a] = x;
                        self.regs[cur_base + usize::from(a_of(next))] = k;
                        let cond = i < j;
                        self.regs[cur_base + usize::from(a_of(cmp))] = Value::Bool(cond);
                        ip = branch_after(code, ip + 2, usize::from(a_of(cmp)), cond);
                    } else {
                        cur_code = Rc::clone(&self.program.funcs[cur_func as usize].code);
                        ip = inst_ip;
                    }
                    continue;
                }
                fuse::G2 => {
                    let next = code[ip];
                    let x = self.globals[usize::from(bx_of(word))];
                    let y = self.globals[usize::from(bx_of(next))];
                    if matches!(x, Value::Uninit) || matches!(y, Value::Uninit) {
                        cur_code = Rc::clone(&self.program.funcs[cur_func as usize].code);
                        ip = inst_ip;
                    } else {
                        self.regs[cur_base + a] = x;
                        self.regs[cur_base + usize::from(a_of(next))] = y;
                        ip += 1;
                    }
                    continue;
                }
                _ => {
                    self.frames[frame_idx].ip = ip;
                    let Some(op) = Op::from_u8(op_byte) else {
                        return Err(KError::runtime(
                            "Invalid bytecode instruction",
                            self.line_of(cur_func, inst_ip),
                        ));
                    };
                    let mut res = self.exec_cold_op(
                        op,
                        word,
                        aux,
                        cur_func,
                        cur_base,
                        inst_ip,
                        cur_closure,
                        host,
                    );
                    if res.is_ok() {
                        frame_idx = self.frames.len() - 1;
                        let f = self.frames[frame_idx];
                        enter!(f.func_id);
                        cur_base = f.base;
                        ip = f.ip;
                        cur_closure = f.closure;
                        if self.arena.should_collect() {
                            res = self.collect_garbage();
                        }
                    }
                    res
                }
            };

            if let Err(err) = step_res {
                self.frames[frame_idx].ip = ip;
                if err.kind != ErrorKind::Exit
                    && let Some(top) = self.handlers.last()
                    && top.frame_depth > stop_depth
                {
                    self.recover(err)?;
                    frame_idx = self.frames.len() - 1;
                    let f = self.frames[frame_idx];
                    enter!(f.func_id);
                    cur_base = f.base;
                    ip = f.ip;
                    cur_closure = f.closure;
                } else {
                    return Err(err);
                }
            }
        }
    }

    /// The code the dispatch loop should run for `func_id`: the fused copy when
    /// it matches the current program, else the original.
    #[inline]
    fn code_of(&self, func_id: u32) -> Rc<[u32]> {
        let original = &self.program.funcs[func_id as usize].code;
        match self.fused.get(func_id as usize) {
            Some((from, fused)) if Rc::ptr_eq(from, original) => Rc::clone(fused),
            _ => Rc::clone(original),
        }
    }

    #[inline(always)]
    fn get_field_fast(&self, func_id: u32, ic_id: usize, obj: Value) -> Option<Value> {
        let Value::Obj(id) = obj else {
            return None;
        };
        let ic = self.func_ics[func_id as usize][ic_id];
        match self.arena.get(id)? {
            Obj::Map(MapRepr::Shaped { shape, slots }) => {
                let off = ic.lookup(shape.0)?;
                slots.get(usize::from(off)).copied()
            }
            Obj::Instance(inst) => {
                let off = ic.lookup(MODEL_TAG_BIT | inst.model_id.0)?;
                inst.fields.get(usize::from(off)).copied()
            }
            _ => None,
        }
    }

    #[inline(always)]
    fn set_field_fast(&mut self, func_id: u32, ic_id: usize, obj: Value, val: Value) -> bool {
        let Value::Obj(id) = obj else {
            return false;
        };
        let ic = self.func_ics[func_id as usize][ic_id];
        match self.arena.get_mut(id) {
            Some(Obj::Map(MapRepr::Shaped { shape, slots })) => {
                if let Some(off) = ic.lookup(shape.0)
                    && let Some(slot) = slots.get_mut(usize::from(off))
                {
                    *slot = val;
                    return true;
                }
                false
            }
            Some(Obj::Instance(inst)) => {
                if let Some(off) = ic.lookup(MODEL_TAG_BIT | inst.model_id.0)
                    && let Some(slot) = inst.fields.get_mut(usize::from(off))
                {
                    *slot = val;
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn push_fn_frame(
        &mut self,
        target_id: u32,
        closure: Option<ObjId>,
        arg_start: usize,
        argc: usize,
        dst_reg: u8,
        caller_func_id: u32,
        caller_base: usize,
        ip: usize,
    ) -> Result<(), KError> {
        if self.frames.len() >= MAX_CALL_DEPTH {
            return Err(KError::runtime(
                format!("Maximum call depth ({MAX_CALL_DEPTH}) exceeded"),
                self.line_of(caller_func_id, ip),
            ));
        }
        if self.fuel.is_some() {
            let line = self.line_of(caller_func_id, ip);
            self.consume_fuel(line)?;
        }
        let caller_max = usize::from(self.func_metas[caller_func_id as usize].max_regs);
        let new_base = caller_base + caller_max;
        let meta = self.func_metas[target_id as usize];
        let param_len = usize::from(meta.param_len);
        let callee_max = usize::from(meta.max_regs);
        if argc > param_len {
            let line = self.line_of(caller_func_id, ip);
            let name = &self.program.funcs[target_id as usize].name;
            return Err(KError::runtime(
                format!("Too many arguments for function '{name}'"),
                line,
            ));
        }
        if new_base + callee_max > self.regs.len() {
            let line = self.line_of(caller_func_id, ip);
            self.ensure_regs(new_base + callee_max, line)?;
        }
        if arg_start != new_base {
            for idx in 0..argc {
                self.regs[new_base + idx] = self.regs[arg_start + idx];
            }
        }
        if argc < callee_max {
            self.regs[new_base + argc..new_base + callee_max].fill(Value::None);
        }
        if argc < param_len {
            let params = &self.program.funcs[target_id as usize].params;
            if !meta.has_defaults {
                let line = self.line_of(caller_func_id, ip);
                let fname = &self.program.funcs[target_id as usize].name;
                return Err(KError::runtime(
                    format!(
                        "Missing required argument '{}' for '{fname}'",
                        params[argc].name
                    ),
                    line,
                ));
            }
            for (idx, param) in params.iter().enumerate().skip(argc) {
                if !param.has_default {
                    let line = self.line_of(caller_func_id, ip);
                    let fname = &self.program.funcs[target_id as usize].name;
                    return Err(KError::runtime(
                        format!("Missing required argument '{}' for '{fname}'", param.name),
                        line,
                    ));
                }
                self.regs[new_base + idx] = Value::Uninit;
            }
        }
        self.reg_top = new_base + callee_max;
        self.frames.push(CallFrame {
            func_id: target_id,
            ip: 0,
            base: new_base,
            ret_reg: dst_reg,
            handler_base: self.handlers.len(),
            loop_base: self.loops.len(),
            closure,
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn exec_build_map(
        &mut self,
        func_id: u32,
        inst_ip: usize,
        base: usize,
        dst: usize,
        start: usize,
        count: usize,
        line: usize,
    ) -> Result<(), KError> {
        if count <= 8 {
            let ic_slot = ((func_id as usize).wrapping_mul(31) ^ inst_ip) & (MAP_IC_SIZE - 1);
            let entry = &self.map_ics[ic_slot];
            if entry.func_id == func_id
                && entry.ip == inst_ip as u32
                && usize::from(entry.count) == count
            {
                let mut matched = true;
                for pair_idx in 0..count {
                    if !matches!(self.regs[base + start + pair_idx * 2], Value::Sym(sym) if sym == entry.keys[pair_idx])
                    {
                        matched = false;
                        break;
                    }
                }
                if matched {
                    let mut slots = Vec::with_capacity(count);
                    for pair_idx in 0..count {
                        slots.push(self.regs[base + start + pair_idx * 2 + 1]);
                    }
                    self.regs[base + dst] = self.arena.alloc_map(
                        MapRepr::Shaped {
                            shape: entry.shape,
                            slots,
                        },
                        line,
                    )?;
                    return Ok(());
                }
            }
            let mut map = MapRepr::Shaped {
                shape: ShapeId(0),
                slots: Vec::with_capacity(count),
            };
            let mut keys = [SymId(0); 8];
            let mut all_syms = true;
            for (pair_idx, key) in keys.iter_mut().enumerate().take(count) {
                let k = self.regs[base + start + pair_idx * 2];
                let v = self.regs[base + start + pair_idx * 2 + 1];
                let sym = if let Value::Sym(s) = k {
                    s
                } else {
                    all_syms = false;
                    self.intern_key(k, line)?
                };
                *key = sym;
                map.insert(sym, v, &mut self.shapes);
            }
            if all_syms
                && let MapRepr::Shaped { shape, slots } = &map
                && slots.len() == count
            {
                self.map_ics[ic_slot] = MapIcEntry {
                    func_id,
                    ip: inst_ip as u32,
                    count: count as u8,
                    keys,
                    shape: *shape,
                };
            }
            self.regs[base + dst] = self.arena.alloc_map(map, line)?;
            return Ok(());
        }
        let mut map = MapRepr::Shaped {
            shape: ShapeId(0),
            slots: Vec::with_capacity(count.min(crate::shape::MAX_SHAPE_FIELDS)),
        };
        for pair_idx in 0..count {
            let k = self.regs[base + start + pair_idx * 2];
            let v = self.regs[base + start + pair_idx * 2 + 1];
            let sym = self.intern_key(k, line)?;
            map.insert(sym, v, &mut self.shapes);
        }
        self.regs[base + dst] = self.arena.alloc_map(map, line)?;
        Ok(())
    }

    #[inline]
    fn exec_concat(
        &mut self,
        base: usize,
        dst: usize,
        start: usize,
        count: usize,
        line: usize,
    ) -> Result<(), KError> {
        let mut buf = [0u8; INLINE_TEXT_MAX];
        let mut pos = 0usize;
        let mut overflow_at = count;
        for idx in 0..count {
            let v = self.regs[base + start + idx];
            if let Some(bytes) = self.arena.bytes_of(v, &self.intern) {
                if pos.saturating_add(bytes.len()) <= INLINE_TEXT_MAX {
                    buf[pos..pos + bytes.len()].copy_from_slice(bytes);
                    pos += bytes.len();
                    continue;
                }
            } else if let Value::Int(n) = v {
                let mut ibuf = [0u8; 20];
                let bytes = itoa_bytes(n, &mut ibuf);
                if pos.saturating_add(bytes.len()) <= INLINE_TEXT_MAX {
                    buf[pos..pos + bytes.len()].copy_from_slice(bytes);
                    pos += bytes.len();
                    continue;
                }
            }
            overflow_at = idx;
            break;
        }
        if overflow_at == count {
            self.regs[base + dst] = self.arena.alloc_inline_bytes(&buf[..pos], line)?;
            return Ok(());
        }
        let mut out = String::with_capacity(pos + (count - overflow_at) * 8);
        if let Ok(prefix) = std::str::from_utf8(&buf[..pos]) {
            out.push_str(prefix);
        }
        for idx in overflow_at..count {
            let v = self.regs[base + start + idx];
            if let Some(s) = self.arena.str_of(v, &self.intern) {
                out.push_str(s);
            } else if let Value::Int(n) = v {
                out.push_str(itoa(n, &mut [0; 20]));
            } else {
                out.push_str(&self.arena.display_raw(v, &self.intern, &self.shapes));
            }
        }
        self.regs[base + dst] = self.arena.alloc_text(out, line)?;
        Ok(())
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn exec_cold_op(
        &mut self,
        op: Op,
        word: u32,
        aux: u32,
        func_id: u32,
        base: usize,
        inst_ip: usize,
        cur_closure: Option<ObjId>,
        host: &mut dyn Host,
    ) -> Result<(), KError> {
        let a = usize::from(a_of(word));
        let b = usize::from(b_of(word));
        let c = usize::from(c_of(word));
        let line = self.line_of(func_id, inst_ip);

        match op {
            Op::ListAppend => {
                let item = self.regs[base + b];
                if let Value::Obj(id) = self.regs[base + a]
                    && let Some(added) = self.arena.push_item(id, item)
                {
                    self.arena.charge(added);
                }
            }
            Op::MapSet => {
                let k = self.regs[base + b];
                let v = self.regs[base + c];
                if let Value::Obj(id) = self.regs[base + a] {
                    let sym = self.intern_key(k, line)?;
                    if let Some(Obj::Map(map)) = self.arena.get_mut(id) {
                        map.insert(sym, v, &mut self.shapes);
                    }
                }
            }
            Op::Neg => {
                self.regs[base + a] = match self.regs[base + b] {
                    Value::Int(n) => Value::Int(
                        n.checked_neg()
                            .ok_or_else(|| KError::runtime("Integer overflow in negation", line))?,
                    ),
                    Value::Float(f) => Value::Float(-f),
                    other => {
                        return Err(KError::runtime(
                            format!("Cannot negate {}", self.arena.type_name(other)),
                            line,
                        ));
                    }
                };
            }
            Op::Not => {
                let truthy = self.arena.is_truthy(self.regs[base + b], &self.intern);
                self.regs[base + a] = Value::Bool(!truthy);
            }
            Op::Div => {
                self.regs[base + a] =
                    self.exec_div(self.regs[base + b], self.regs[base + c], line)?;
            }
            Op::Pow => {
                self.regs[base + a] =
                    self.exec_pow(self.regs[base + b], self.regs[base + c], line)?;
            }
            Op::In => {
                self.regs[base + a] =
                    self.exec_in(self.regs[base + b], self.regs[base + c], line)?;
            }
            Op::EnterIter => {
                let items = self.collect_iter_items(self.regs[base + a], line)?;
                self.loops.push(LoopState::Iter { items, index: 0 });
            }
            Op::EnterRepeat => {
                let n = match self.regs[base + a] {
                    Value::Int(n) if n >= 0 => n,
                    Value::Int(_) => {
                        return Err(KError::runtime("repeat count cannot be negative", line));
                    }
                    other => {
                        return Err(KError::runtime(
                            format!(
                                "repeat count must be int, got {}",
                                self.arena.type_name(other)
                            ),
                            line,
                        ));
                    }
                };
                self.loops.push(LoopState::Repeat { remaining: n });
            }
            Op::ExitLoop => {
                self.loops.pop();
            }
            Op::PushHandler => {
                self.handlers.push(ExceptionHandler {
                    frame_depth: self.frames.len(),
                    loop_depth: self.loops.len(),
                    catch_ip: aux as usize,
                    is_global: a == 1,
                    slot: bx_of(word),
                });
            }
            Op::PopHandler => {
                self.handlers.pop();
            }
            Op::CallNamed => {
                let callee = self.regs[base + a];
                let meta_idx = usize::from(bx_of(word));
                // Lent out for the call: copying the names each time is slow.
                let slot = &mut self.program.funcs[func_id as usize].call_metas[meta_idx];
                let names = std::mem::take(&mut slot.arg_names);
                let start = base + a + 1;
                let mut few = [Value::None; 8];
                let many;
                let args: &[Value] = if names.len() <= few.len() {
                    few[..names.len()].copy_from_slice(&self.regs[start..start + names.len()]);
                    &few[..names.len()]
                } else {
                    many = self.regs[start..start + names.len()].to_vec();
                    &many
                };
                let res = self.call_named(callee, &names, args, aux as u8, func_id, line, host);
                self.program.funcs[func_id as usize].call_metas[meta_idx].arg_names = names;
                res?;
            }
            Op::DefineModel => {
                let meta = self.program.funcs[func_id as usize].model_metas[aux as usize].clone();
                let mut fields = Vec::with_capacity(meta.fields.len());
                for (fname, def_reg) in meta.fields {
                    let fsym = self.intern.intern(&fname, line)?;
                    let def_val = def_reg.map(|r| self.regs[base + usize::from(r)]);
                    fields.push((fsym, def_val));
                }
                let mut methods =
                    FastMap::with_capacity_and_hasher(meta.methods.len(), Default::default());
                for (mname, fid) in meta.methods {
                    let msym = self.intern.intern(&mname, line)?;
                    methods.insert(msym, fid);
                }
                let name_sym = self.intern.intern(&meta.name, line)?;
                let model = self.arena.alloc_model(
                    ModelDef {
                        name: name_sym,
                        fields,
                        methods,
                    },
                    line,
                )?;
                self.store_slot(a == 1, bx_of(word), base, model, line)?;
            }
            Op::Import => {
                let joined = self.const_str(aux as usize).to_string();
                let module = match joined.as_str() {
                    "math" => Value::Module(MOD_MATH),
                    "bit" => Value::Module(MOD_BIT),
                    "json" => Value::Module(MOD_JSON),
                    "sys" => Value::Module(MOD_SYS),
                    "sys.fs" => Value::Module(MOD_FS),
                    "random" => Value::Module(MOD_RANDOM),
                    "web.dom" => Value::Module(MOD_DOM),
                    "path" => Value::Module(MOD_PATH),
                    "py" => Value::Module(MOD_PY),
                    _ => return Err(KError::runtime(format!("Unknown module '{joined}'"), line)),
                };
                self.store_slot(a == 1, bx_of(word), base, module, line)?;
            }
            Op::ImportFile => {
                let spec = self.const_str(aux as usize).to_string();
                let exported = self.import_file(&spec, host, line)?;
                self.store_slot(a == 1, bx_of(word), base, exported, line)?;
            }
            Op::Closure => {
                let child_id = aux;
                let descs = self.program.funcs[child_id as usize].upvalues.clone();
                let mut uvs = Vec::with_capacity(descs.len());
                for uv in descs {
                    if uv.is_local {
                        let reg_idx = base + usize::from(uv.index);
                        uvs.push(self.capture_upvalue(reg_idx, line)?);
                    } else {
                        let Some(cid) = cur_closure else {
                            return Err(KError::runtime("Missing closure context", line));
                        };
                        let Some(Obj::Closure { upvalues, .. }) = self.arena.get(cid) else {
                            return Err(KError::runtime("Invalid closure object", line));
                        };
                        let captured = upvalues
                            .get(usize::from(uv.index))
                            .copied()
                            .ok_or_else(|| KError::runtime("Upvalue index out of bounds", line))?;
                        uvs.push(captured);
                    }
                }
                self.regs[base + a] = self.arena.alloc_closure(child_id, uvs, line)?;
            }
            Op::Print => {
                let val = self.regs[base + a];
                if let Some(s) = self.arena.str_of(val, &self.intern) {
                    host.write_out(s);
                    host.write_out("\n");
                } else if let Value::Int(n) = val {
                    let mut buf = [0u8; 20];
                    host.write_out(itoa(n, &mut buf));
                    host.write_out("\n");
                } else {
                    let mut text = self.arena.display_raw(val, &self.intern, &self.shapes);
                    text.push('\n');
                    host.write_out(&text);
                }
            }
            Op::Show => {
                let val = self.regs[base + a];
                let elapsed = host.elapsed_ms();
                let depth = self.frames.len().saturating_sub(1);
                let out = format!(
                    "[{elapsed:.3}ms] [line:{line}] [depth:{depth}] [{}] {}\n",
                    self.arena.type_name(val),
                    self.arena.display_debug(val, &self.intern, &self.shapes)
                );
                host.write_out(&out);
            }
            Op::Raise => {
                let text = self
                    .arena
                    .display_raw(self.regs[base + a], &self.intern, &self.shapes);
                // A caught message reads "[line:N] message".
                let original = (b == 1)
                    .then(|| text.strip_prefix("[line:")?.split_once("] "))
                    .flatten()
                    .and_then(|(n, msg)| Some((n.parse::<usize>().ok()?, msg)));
                return Err(match original {
                    Some((at, msg)) => KError::runtime(msg.to_string(), at),
                    None => KError::runtime(text, line),
                });
            }
            Op::Assert if !self.arena.is_truthy(self.regs[base + a], &self.intern) => {
                let msg = if c == 1 {
                    self.arena
                        .display_raw(self.regs[base + b], &self.intern, &self.shapes)
                } else {
                    "Assertion failed".to_string()
                };
                return Err(KError::runtime(msg, line));
            }
            _ => {}
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    /// Runs a module's top level and returns its exports as a map.
    fn run_module(
        &mut self,
        entry_fid: u32,
        exports: &[(String, u16)],
        host: &mut dyn Host,
        line: usize,
    ) -> Result<Value, KError> {
        let _ = self.run_func_keep_state(entry_fid, host)?;
        let mut map = MapRepr::new();
        for (name, slot) in exports {
            if let Some(&val) = self.globals.get(usize::from(*slot))
                && !matches!(val, Value::Uninit)
            {
                let sym = self.intern.intern(name, line)?;
                map.insert(sym, val, &mut self.shapes);
            }
        }
        self.arena.alloc_map(map, line)
    }

    /// An import that `kreal build` already compiled into the program.
    fn import_bundled(
        &mut self,
        key: &str,
        index: &str,
        host: &mut dyn Host,
        line: usize,
    ) -> Result<Value, KError> {
        if let Some(&cached) = self.module_cache.get(key) {
            return Ok(cached);
        }
        let module = index
            .parse::<usize>()
            .ok()
            .and_then(|i| self.program.modules.get(i).cloned())
            .ok_or_else(|| KError::runtime("Unknown bundled module", line))?;
        if self.loading_modules.iter().any(|m| m == key) {
            return Err(KError::runtime("Circular import detected", line));
        }
        self.loading_modules.push(key.to_string());
        let result = self.run_module(module.entry, &module.exports, host, line);
        self.loading_modules.pop();
        let obj = result?;
        self.module_cache.insert(key.to_string(), obj);
        Ok(obj)
    }

    fn import_file(
        &mut self,
        spec: &str,
        host: &mut dyn Host,
        line: usize,
    ) -> Result<Value, KError> {
        if !self.program.modules.is_empty()
            && let Some(index) = spec.strip_prefix("bundle:")
        {
            return self.import_bundled(spec, index, host, line);
        }
        let from_path = self.module_paths.last().and_then(Clone::clone);
        let (canonical, source) = host
            .read_module(from_path.as_deref(), spec)
            .map_err(|e| KError::runtime(e.message, line))?;

        if let Some(pos) = self.loading_modules.iter().position(|p| p == &canonical) {
            let mut chain: Vec<String> = self.loading_modules[pos..].to_vec();
            chain.push(canonical);
            return Err(KError::runtime(
                format!("Circular import detected: {}", chain.join(" -> ")),
                line,
            ));
        }
        if let Some(&cached) = self.module_cache.get(&canonical) {
            return Ok(cached);
        }

        self.loading_modules.push(canonical.clone());
        self.module_paths.push(Some(canonical.clone()));
        let res = (|| -> Result<Value, KError> {
            let tokens = Lexer::new(&source).tokenize()?;
            let stmts = parser::parse(tokens)?;
            let scope_id = self.next_module_scope;
            self.next_module_scope = self
                .next_module_scope
                .checked_add(1)
                .ok_or_else(|| KError::runtime("Module scope limit exceeded", line))?;
            let orig_consts = self.program.consts.len();
            let orig_globals = self.program.global_names.len();
            let orig_funcs = self.program.funcs.len();
            let orig_tests = self.program.tests.len();
            let (entry_fid, exports) = compile_module_into(&stmts, &mut self.program, scope_id)?;
            if let Err(err) =
                verify_funcs_from(&self.program, orig_funcs).and_then(|()| self.sync_tables(line))
            {
                self.program.truncate_consts(orig_consts);
                while self.program.global_names.len() > orig_globals {
                    if let Some(name) = self.program.global_names.pop() {
                        self.program.global_index.remove(&name);
                    }
                }
                self.program.funcs.truncate(orig_funcs);
                self.program.tests.truncate(orig_tests);
                return Err(err);
            }
            let obj = self.run_module(entry_fid, &exports, host, line)?;
            self.module_cache.insert(canonical.clone(), obj);
            Ok(obj)
        })();
        self.module_paths.pop();
        self.loading_modules.pop();
        res
    }

    fn capture_upvalue(&mut self, reg_idx: usize, line: usize) -> Result<ObjId, KError> {
        for &(existing_reg, id) in &self.open_upvalues {
            if existing_reg == reg_idx {
                return Ok(id);
            }
        }
        let id = self
            .arena
            .alloc_upvalue(UpvalueState::Open(reg_idx), line)?;
        self.open_upvalues.push((reg_idx, id));
        Ok(id)
    }

    fn close_upvalues(&mut self, from_reg: usize) {
        let mut idx = 0usize;
        while idx < self.open_upvalues.len() {
            let (reg_idx, uv_id) = self.open_upvalues[idx];
            if reg_idx >= from_reg {
                self.open_upvalues.swap_remove(idx);
                let val = self.regs[reg_idx];
                if let Some(Obj::Upvalue(state)) = self.arena.get_mut(uv_id) {
                    *state = UpvalueState::Closed(val);
                }
            } else {
                idx += 1;
            }
        }
    }

    fn read_upvalue(&self, closure: Option<ObjId>, idx: usize) -> Value {
        let Some(cid) = closure else {
            return Value::None;
        };
        let Some(Obj::Closure { upvalues, .. }) = self.arena.get(cid) else {
            return Value::None;
        };
        let Some(&uv_id) = upvalues.get(idx) else {
            return Value::None;
        };
        match self.arena.get(uv_id) {
            Some(Obj::Upvalue(UpvalueState::Open(reg_idx))) => self.regs[*reg_idx],
            Some(Obj::Upvalue(UpvalueState::Closed(v))) => *v,
            _ => Value::None,
        }
    }

    fn write_upvalue(&mut self, closure: Option<ObjId>, idx: usize, val: Value) {
        let Some(cid) = closure else {
            return;
        };
        let uv_id = match self.arena.get(cid) {
            Some(Obj::Closure { upvalues, .. }) => upvalues.get(idx).copied(),
            _ => None,
        };
        let Some(uv_id) = uv_id else {
            return;
        };
        match self.arena.get_mut(uv_id) {
            Some(Obj::Upvalue(UpvalueState::Open(reg_idx))) => {
                let r = *reg_idx;
                self.regs[r] = val;
            }
            Some(Obj::Upvalue(UpvalueState::Closed(slot))) => {
                *slot = val;
            }
            _ => {}
        }
    }

    #[cold]
    #[inline(never)]
    fn fail_with_trace(&mut self, err: KError) -> KError {
        self.last_trace.clear();
        if err.kind == ErrorKind::Exit {
            self.frames.clear();
            self.loops.clear();
            self.handlers.clear();
            self.open_upvalues.clear();
            self.pinned_roots.clear();
            self.reg_top = 0;
            return err;
        }
        for frame in &self.frames {
            let func = &self.program.funcs[frame.func_id as usize];
            let prev_ip = frame.ip.saturating_sub(1);
            self.last_trace
                .push((func.name.clone(), func.line_at(prev_ip)));
        }
        self.frames.clear();
        self.loops.clear();
        self.handlers.clear();
        self.open_upvalues.clear();
        self.pinned_roots.clear();
        self.reg_top = 0;
        err
    }

    #[cold]
    #[inline(never)]
    fn undefined_global_err(&self, g: usize, func_id: u32, ip: usize) -> KError {
        let line = self.line_of(func_id, ip);
        let name = &self.program.global_names[g];
        let hint = suggest_name(name, &self.program.global_names, &self.globals);
        let msg = match hint {
            Some(s) => format!("Undefined variable '{name}' (Did you mean '{s}'?)"),
            None => format!("Undefined variable '{name}'"),
        };
        KError::runtime(msg, line)
    }

    #[cold]
    #[inline(never)]
    fn const_redef_err(&self, g: usize, func_id: u32, ip: usize) -> KError {
        let line = self.line_of(func_id, ip);
        let name = &self.program.global_names[g];
        KError::runtime(format!("Constant '{name}' is already defined"), line)
    }

    #[cold]
    #[inline(never)]
    fn overflow_err(&self, op_name: &str, func_id: u32, ip: usize) -> KError {
        KError::runtime(
            format!("Integer overflow in {op_name}"),
            self.line_of(func_id, ip),
        )
    }

    fn line_of(&self, func_id: u32, ip: usize) -> usize {
        self.program.funcs[func_id as usize].line_at(ip)
    }

    fn consume_fuel(&mut self, line: usize) -> Result<(), KError> {
        if let Some(ref mut f) = self.fuel {
            if *f == 0 {
                return Err(KError::runtime("Fuel budget exhausted", line));
            }
            *f -= 1;
        }
        Ok(())
    }

    fn ensure_regs(&mut self, needed: usize, line: usize) -> Result<(), KError> {
        if needed > MAX_STACK_REGS {
            return Err(KError::runtime("VM register stack overflow", line));
        }
        if needed > self.regs.len() {
            self.regs
                .resize(needed.max(self.regs.len() * 2), Value::None);
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn collect_garbage(&mut self) -> Result<(), KError> {
        let mut roots = std::mem::take(&mut self.gc_roots);
        roots.clear();
        roots.extend_from_slice(&self.consts);
        roots.extend_from_slice(&self.globals);
        roots.extend_from_slice(&self.regs[..self.reg_top]);
        roots.extend_from_slice(&self.pinned_roots);
        roots.extend(self.module_cache.values().copied());
        roots.extend(self.dom_handlers.values().copied());
        for &(_, uv_id) in &self.open_upvalues {
            roots.push(Value::Obj(uv_id));
        }
        for loop_state in &self.loops {
            if let LoopState::Iter { items, .. } = loop_state {
                roots.extend_from_slice(items);
            }
        }
        let freed_model = self.arena.collect(roots.iter().copied());
        self.gc_roots = roots;
        self.last_key_obj = u32::MAX;
        if freed_model {
            self.method_ics.fill(EMPTY_METHOD_IC);
            for ics in &mut self.func_ics {
                for ic in ics {
                    ic.clear_models();
                }
            }
        }
        if self.arena.over_limit(self.intern.bytes()) {
            let line = self
                .frames
                .last()
                .map_or(0, |f| self.line_of(f.func_id, f.ip.saturating_sub(1)));
            return Err(self.arena.out_of_memory(line));
        }
        Ok(())
    }

    /// Accounts for a list whose buffer just grew, collecting if that is due.
    #[cold]
    #[inline(never)]
    fn list_grew(&mut self, id: ObjId) -> Result<(), KError> {
        if let Some(Obj::List(list)) = self.arena.get(id) {
            self.arena.charge(grown_bytes(list));
        }
        if self.arena.should_collect() {
            return self.collect_garbage();
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn recover(&mut self, err: KError) -> Result<(), KError> {
        let Some(handler) = self.handlers.pop() else {
            return Err(err);
        };
        if !self.open_upvalues.is_empty() && handler.frame_depth < self.frames.len() {
            let unwind_base = self.frames[handler.frame_depth].base;
            self.close_upvalues(unwind_base);
        }
        self.frames.truncate(handler.frame_depth);
        self.loops.truncate(handler.loop_depth);
        let Some(frame) = self.frames.last_mut() else {
            return Err(err);
        };
        let fmax = usize::from(self.program.funcs[frame.func_id as usize].max_regs);
        self.reg_top = frame.base + fmax;
        frame.ip = handler.catch_ip;
        let base = frame.base;
        let msg = self
            .arena
            .alloc_text(format!("[line:{}] {}", err.line, err.message), err.line)?;
        self.store_slot(handler.is_global, handler.slot, base, msg, err.line)
    }

    fn store_slot(
        &mut self,
        is_global: bool,
        slot: u16,
        base: usize,
        val: Value,
        line: usize,
    ) -> Result<(), KError> {
        if is_global {
            let idx = usize::from(slot);
            if self.global_consts[idx] {
                let name = &self.program.global_names[idx];
                return Err(KError::runtime(
                    format!("Cannot reassign constant '{name}'"),
                    line,
                ));
            }
            self.globals[idx] = val;
        } else {
            self.regs[base + usize::from(slot)] = val;
        }
        Ok(())
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn call_pos_slow(
        &mut self,
        callee: Value,
        arg_start: usize,
        argc: usize,
        dst_reg: u8,
        caller_func_id: u32,
        ip: usize,
        host: &mut dyn Host,
    ) -> Result<(), KError> {
        match callee {
            Value::Builtin(id) => {
                let caller_base = self.frames.last().map_or(0, |f| f.base);
                if id == 0 && argc == 1 {
                    let val = self.regs[arg_start];
                    if let Value::Obj(obj) = val {
                        if let Some(Obj::List(l)) = self.arena.get(obj) {
                            self.regs[caller_base + usize::from(dst_reg)] =
                                Value::Int(l.len() as i64);
                            return Ok(());
                        }
                        if let Some(Obj::Map(m)) = self.arena.get(obj) {
                            self.regs[caller_base + usize::from(dst_reg)] =
                                Value::Int(m.len() as i64);
                            return Ok(());
                        }
                    }
                    if let Some(n) = self.arena.char_len(val, &self.intern) {
                        self.regs[caller_base + usize::from(dst_reg)] = Value::Int(n as i64);
                        return Ok(());
                    }
                }
                let line = self.line_of(caller_func_id, ip);
                let mut few = [Value::None; 4];
                let many;
                let args: &[Value] = if argc <= few.len() {
                    few[..argc].copy_from_slice(&self.regs[arg_start..arg_start + argc]);
                    &few[..argc]
                } else {
                    many = self.regs[arg_start..arg_start + argc].to_vec();
                    &many
                };
                let mut ctx = RtCtx {
                    arena: &mut self.arena,
                    intern: &mut self.intern,
                    shapes: &mut self.shapes,
                    host,
                    rng_state: &mut self.rng_state,
                };
                let res = call_builtin(id, args, &mut ctx, line)?;
                self.regs[caller_base + usize::from(dst_reg)] = res;
                Ok(())
            }
            Value::Obj(obj_id) => {
                if let Some(Obj::Closure { func_id, .. }) = self.arena.get(obj_id) {
                    let fid = *func_id;
                    let caller_base = self.frames.last().map_or(0, |f| f.base);
                    return self.push_fn_frame(
                        fid,
                        Some(obj_id),
                        arg_start,
                        argc,
                        dst_reg,
                        caller_func_id,
                        caller_base,
                        ip,
                    );
                }
                if matches!(self.arena.get(obj_id), Some(Obj::Model(_))) {
                    let line = self.line_of(caller_func_id, ip);
                    let inst = self.instantiate_model_pos(obj_id, arg_start, argc, line)?;
                    let caller_base = self.frames.last().map_or(0, |f| f.base);
                    self.regs[caller_base + usize::from(dst_reg)] = inst;
                    return Ok(());
                }
                let line = self.line_of(caller_func_id, ip);
                let args = self.regs[arg_start..arg_start + argc].to_vec();
                self.call_named(
                    callee,
                    &vec![None; argc],
                    &args,
                    dst_reg,
                    caller_func_id,
                    line,
                    host,
                )
            }
            other => Err(KError::runtime(
                format!(
                    "Value of type {} is not callable",
                    self.arena.type_name(other)
                ),
                self.line_of(caller_func_id, ip),
            )),
        }
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn call_named(
        &mut self,
        callee: Value,
        arg_names: &[Option<String>],
        args: &[Value],
        dst_reg: u8,
        caller_func_id: u32,
        line: usize,
        host: &mut dyn Host,
    ) -> Result<(), KError> {
        let caller_base = self.frames.last().map_or(0, |f| f.base);
        let closure_info = match callee {
            Value::Fn(fid) => Some((fid.0, None)),
            Value::Obj(cid) => match self.arena.get(cid) {
                Some(Obj::Closure { func_id, .. }) => Some((*func_id, Some(cid))),
                _ => None,
            },
            _ => None,
        };
        if let Some((target_id, closure)) = closure_info {
            if self.frames.len() >= MAX_CALL_DEPTH {
                return Err(KError::runtime(
                    format!("Maximum call depth ({MAX_CALL_DEPTH}) exceeded"),
                    line,
                ));
            }
            self.consume_fuel(line)?;
            let caller_max = usize::from(self.program.funcs[caller_func_id as usize].max_regs);
            let new_base = caller_base + caller_max;
            let callee_max = usize::from(self.program.funcs[target_id as usize].max_regs);
            self.ensure_regs(new_base + callee_max, line)?;
            let target = &self.program.funcs[target_id as usize];
            self.regs[new_base..new_base + callee_max].fill(Value::None);
            self.regs[new_base..new_base + target.params.len()].fill(Value::Uninit);

            let mut pos_idx = 0usize;
            for (name_opt, &val) in arg_names.iter().zip(args) {
                let slot = if let Some(arg_name) = name_opt {
                    target
                        .params
                        .iter()
                        .position(|p| p.name == *arg_name)
                        .ok_or_else(|| {
                            KError::runtime(
                                format!("Function '{}' has no parameter '{arg_name}'", target.name),
                                line,
                            )
                        })?
                } else {
                    if pos_idx >= target.params.len() {
                        return Err(KError::runtime(
                            format!("Too many arguments for function '{}'", target.name),
                            line,
                        ));
                    }
                    let p = pos_idx;
                    pos_idx += 1;
                    p
                };
                if !matches!(self.regs[new_base + slot], Value::Uninit) {
                    return Err(KError::runtime(
                        format!(
                            "Duplicate argument '{}' for '{}'",
                            target.params[slot].name, target.name
                        ),
                        line,
                    ));
                }
                self.regs[new_base + slot] = val;
            }
            for (idx, param) in target.params.iter().enumerate() {
                if !param.has_default && matches!(self.regs[new_base + idx], Value::Uninit) {
                    return Err(KError::runtime(
                        format!(
                            "Missing required argument '{}' for '{}'",
                            param.name, target.name
                        ),
                        line,
                    ));
                }
            }
            self.reg_top = new_base + callee_max;
            self.frames.push(CallFrame {
                func_id: target_id,
                ip: 0,
                base: new_base,
                ret_reg: dst_reg,
                handler_base: self.handlers.len(),
                loop_base: self.loops.len(),
                closure,
            });
            return Ok(());
        }

        match callee {
            Value::Obj(model_id) => {
                let Some(def) = self.arena.shared_model_def(model_id) else {
                    return Err(KError::runtime(
                        format!(
                            "Value of type {} is not callable",
                            self.arena.type_name(callee)
                        ),
                        line,
                    ));
                };
                let inst = self.instantiate_model(model_id, &def, arg_names, args, line)?;
                self.regs[caller_base + usize::from(dst_reg)] = inst;
                Ok(())
            }
            Value::Builtin(id) => {
                if arg_names.iter().any(Option::is_some) {
                    return Err(KError::runtime(
                        format!(
                            "Built-in '{}' does not accept named arguments",
                            builtin_name(id)
                        ),
                        line,
                    ));
                }
                let mut ctx = RtCtx {
                    arena: &mut self.arena,
                    intern: &mut self.intern,
                    shapes: &mut self.shapes,
                    host,
                    rng_state: &mut self.rng_state,
                };
                let res = call_builtin(id, args, &mut ctx, line)?;
                self.regs[caller_base + usize::from(dst_reg)] = res;
                Ok(())
            }
            other => Err(KError::runtime(
                format!(
                    "Value of type {} is not callable",
                    self.arena.type_name(other)
                ),
                line,
            )),
        }
    }

    #[inline(never)]
    fn instantiate_model(
        &mut self,
        model_id: ObjId,
        def: &ModelDef,
        arg_names: &[Option<String>],
        args: &[Value],
        line: usize,
    ) -> Result<Value, KError> {
        let fail = |intern: &Interner, what: &str, field: &str| {
            let model = intern.get(def.name);
            KError::runtime(format!("{what} '{field}' for model '{model}'"), line)
        };
        let mut fields = vec![Value::Uninit; def.fields.len()];
        let mut pos_idx = 0usize;
        for (name_opt, &val) in arg_names.iter().zip(args) {
            let pos = if let Some(wanted) = name_opt {
                def.fields
                    .iter()
                    .position(|(n, _)| self.intern.get(*n) == wanted)
                    .ok_or_else(|| {
                        let model = self.intern.get(def.name);
                        KError::runtime(format!("Model '{model}' has no field '{wanted}'"), line)
                    })?
            } else {
                pos_idx += 1;
                pos_idx - 1
            };
            let Some(field) = fields.get_mut(pos) else {
                let model = self.intern.get(def.name);
                return Err(KError::runtime(
                    format!("Too many arguments for model '{model}'"),
                    line,
                ));
            };
            if !matches!(field, Value::Uninit) {
                let name = self.intern.get(def.fields[pos].0);
                return Err(fail(&self.intern, "Duplicate argument", name));
            }
            *field = val;
        }
        for (field, &(name, default)) in fields.iter_mut().zip(&def.fields) {
            if matches!(field, Value::Uninit) {
                let Some(default) = default else {
                    let name = self.intern.get(name);
                    return Err(fail(&self.intern, "Missing required field", name));
                };
                *field = self
                    .arena
                    .clone_default(default, &mut self.shapes, 0, line)?;
            }
        }
        self.arena
            .alloc_instance(Instance { model_id, fields }, line)
    }

    fn const_str(&self, idx: usize) -> &str {
        match self.program.consts.get(idx) {
            Some(ConstVal::Text(s)) => s.as_str(),
            _ => "",
        }
    }

    #[inline(never)]
    fn intern_key(&mut self, val: Value, line: usize) -> Result<SymId, KError> {
        if let Value::Sym(sym) = val {
            return Ok(sym);
        }
        if let Value::Obj(id) = val
            && let Some(s) = self.arena.text(id)
        {
            return self.intern.intern(s, line);
        }
        Err(KError::runtime(
            format!("Expected text key, got {}", self.arena.type_name(val)),
            line,
        ))
    }

    fn collect_iter_items(&mut self, iterable: Value, line: usize) -> Result<Vec<Value>, KError> {
        if let Some(s) = self.arena.str_of(iterable, &self.intern) {
            let text = s.to_string();
            let mut out = Vec::with_capacity(text.len());
            // Each ASCII character is one shared symbol, looked up once.
            let mut ascii = [None; 128];
            for (at, c) in text.char_indices() {
                let piece = &text[at..at + c.len_utf8()];
                let val = match ascii.get_mut(c as usize) {
                    Some(Some(sym)) => Value::Sym(*sym),
                    Some(slot) => {
                        let sym = self.intern.intern(piece, line)?;
                        *slot = Some(sym);
                        Value::Sym(sym)
                    }
                    None => self.arena.alloc_text_str(piece, line)?,
                };
                out.push(val);
            }
            return Ok(out);
        }
        match iterable {
            Value::Obj(id) => match self.arena.get(id) {
                Some(Obj::List(list)) => Ok(list.clone()),
                Some(Obj::Map(map)) => Ok(map.keys(&self.shapes)),
                _ => Err(KError::runtime(
                    format!("Cannot iterate over {}", self.arena.type_name(iterable)),
                    line,
                )),
            },
            other => Err(KError::runtime(
                format!("Cannot iterate over {}", self.arena.type_name(other)),
                line,
            )),
        }
    }

    /// Common method calls that need no argument `Vec` or method `String`.
    /// Returns `false` to fall back to `dispatch_method`.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn exec_call_method(
        &mut self,
        word: u32,
        aux: u32,
        func_id: u32,
        base: usize,
        inst_ip: usize,
        host: &mut dyn Host,
    ) -> Result<(), KError> {
        let a = usize::from(a_of(word));
        let b = usize::from(b_of(word));
        let c = usize::from(c_of(word));
        let obj = self.regs[base + a];
        let arg_start = base + a + 1;
        if self.call_method_fast(
            base + a,
            b,
            c as u8,
            base + c,
            aux as usize,
            func_id,
            inst_ip,
            host,
        )? {
            return Ok(());
        }
        // Short argument lists stay on the stack; no allocation per call.
        let mut few = [Value::None; 4];
        let many;
        let args: &[Value] = if b <= few.len() {
            few[..b].copy_from_slice(&self.regs[arg_start..arg_start + b]);
            &few[..b]
        } else {
            many = self.regs[arg_start..arg_start + b].to_vec();
            &many
        };
        let method: Rc<str> = match self.consts.get(aux as usize) {
            Some(&Value::Sym(sym)) => self.intern.shared(sym),
            _ => None,
        }
        .unwrap_or_else(|| Rc::from(self.const_str(aux as usize)));
        match self.dispatch_method(obj, &method, args, c as u8, func_id, inst_ip, host)? {
            MethodOutcome::Value(v) => {
                self.regs[base + c] = v;
            }
            MethodOutcome::Pushed => {}
        }
        Ok(())
    }

    fn instantiate_model_pos(
        &mut self,
        model_id: ObjId,
        arg_start: usize,
        argc: usize,
        line: usize,
    ) -> Result<Value, KError> {
        let Some(field_count) = self.arena.model_def(model_id).map(|d| d.fields.len()) else {
            return Err(KError::runtime("Value of type model is not callable", line));
        };
        if argc > field_count {
            let mname = self
                .arena
                .model_def(model_id)
                .map_or("<unknown>", |d| self.intern.get(d.name));
            return Err(KError::runtime(
                format!("Too many arguments for model '{mname}'"),
                line,
            ));
        }
        let mut fields = Vec::with_capacity(field_count);
        for i in 0..argc {
            fields.push(self.regs[arg_start + i]);
        }
        for pos in argc..field_count {
            let Some((fname, fdef)) = self.arena.model_def(model_id).map(|d| d.fields[pos]) else {
                return Err(KError::runtime("Invalid model definition", line));
            };
            let Some(default_val) = fdef else {
                let mname = self
                    .arena
                    .model_def(model_id)
                    .map_or("<unknown>", |d| self.intern.get(d.name));
                return Err(KError::runtime(
                    format!(
                        "Missing required field '{}' for model '{mname}'",
                        self.intern.get(fname)
                    ),
                    line,
                ));
            };
            let val = if matches!(default_val, Value::Obj(_)) {
                self.arena
                    .clone_default(default_val, &mut self.shapes, 0, line)?
            } else {
                default_val
            };
            fields.push(val);
        }
        self.arena
            .alloc_instance(Instance { model_id, fields }, line)
    }

    #[allow(clippy::too_many_arguments)]
    fn call_method_fast(
        &mut self,
        obj_reg: usize,
        argc: usize,
        dst_reg: u8,
        dst: usize,
        name_idx: usize,
        func_id: u32,
        ip: usize,
        host: &mut dyn Host,
    ) -> Result<bool, KError> {
        // Constants are interned at load time, so the name is already a symbol.
        let Some(&Value::Sym(name_sym)) = self.consts.get(name_idx) else {
            return Ok(false);
        };
        if let Value::Obj(id) = self.regs[obj_reg]
            && let Some(Obj::Instance(inst)) = self.arena.get(id)
        {
            let model_id = inst.model_id;
            let method = self
                .arena
                .model_def(model_id)
                .and_then(|model| model.methods.get(&name_sym).copied());
            let Some(fid) = method else {
                return Ok(false);
            };
            let slot = ((func_id as usize).wrapping_mul(31) ^ ip) & (METHOD_IC_SIZE - 1);
            self.method_ics[slot].record(func_id, ip as u32, model_id.0, fid);
            let caller_base = self.frames.last().map_or(0, |f| f.base);
            // `self` and the arguments already sit in consecutive registers.
            self.push_fn_frame(
                fid,
                None,
                obj_reg,
                argc + 1,
                dst_reg,
                func_id,
                caller_base,
                ip,
            )?;
            return Ok(true);
        }
        let syms = self.method_syms;
        let first = obj_reg + 1;
        // Text tests return a bool, so the receiver never needs copying.
        if argc == 1
            && (name_sym == syms.contains
                || name_sym == syms.starts_with
                || name_sym == syms.ends_with)
            && let Some(hay) = self.arena.str_of(self.regs[obj_reg], &self.intern)
            && let Some(needle) = self.arena.str_of(self.regs[first], &self.intern)
        {
            let hit = if name_sym == syms.contains {
                hay.contains(needle)
            } else if name_sym == syms.starts_with {
                hay.starts_with(needle)
            } else {
                hay.ends_with(needle)
            };
            self.regs[dst] = Value::Bool(hit);
            return Ok(true);
        }
        match self.regs[obj_reg] {
            Value::Module(MOD_MATH) => {
                let name = self.intern.get(name_sym);
                let line = self.line_of(func_id, ip);
                let val = call_math(name, &self.regs[first..first + argc], &self.arena, line)?;
                self.regs[dst] = val;
                Ok(true)
            }
            Value::Obj(id) => match self.arena.get(id) {
                Some(Obj::List(_))
                    if (name_sym == syms.filter || name_sym == syms.map) && argc == 1 =>
                {
                    let line = self.line_of(func_id, ip);
                    let cb = self.regs[first];
                    let res =
                        self.list_higher_order(id, cb, name_sym == syms.filter, host, line)?;
                    self.regs[dst] = res;
                    Ok(true)
                }
                Some(Obj::List(_)) if name_sym == syms.join && argc == 1 => {
                    let line = self.line_of(func_id, ip);
                    let arg0 = self.regs[first];
                    let mut ctx = RtCtx {
                        arena: &mut self.arena,
                        intern: &mut self.intern,
                        shapes: &mut self.shapes,
                        host,
                        rng_state: &mut self.rng_state,
                    };
                    self.regs[dst] = call_list_method(id, "join", &[arg0], &mut ctx, line)?;
                    Ok(true)
                }
                Some(Obj::InlineText(it))
                    if ((name_sym == syms.upper || name_sym == syms.lower) && argc == 0)
                        || (name_sym == syms.split && argc == 1)
                        || (name_sym == syms.replace && argc == 2) =>
                {
                    let copy = *it;
                    let raw = copy.as_bytes();
                    let line = self.line_of(func_id, ip);
                    if argc == 0 && raw.is_ascii() {
                        let mut buf = [0u8; INLINE_TEXT_MAX];
                        let is_up = name_sym == syms.upper;
                        for (dst_b, &src_b) in buf.iter_mut().zip(raw) {
                            *dst_b = if is_up {
                                src_b.to_ascii_uppercase()
                            } else {
                                src_b.to_ascii_lowercase()
                            };
                        }
                        self.regs[dst] = self.arena.alloc_inline_bytes(&buf[..raw.len()], line)?;
                        return Ok(true);
                    }
                    if name_sym == syms.replace
                        && argc == 2
                        && let Some(from) = self.arena.bytes_of(self.regs[first], &self.intern)
                        && let Some(to) = self.arena.bytes_of(self.regs[first + 1], &self.intern)
                        && from.len() == 1
                        && to.len() == 1
                        && from[0].is_ascii()
                        && to[0].is_ascii()
                    {
                        let (fb, tb) = (from[0], to[0]);
                        let mut buf = [0u8; INLINE_TEXT_MAX];
                        for (dst_b, &src_b) in buf.iter_mut().zip(raw) {
                            *dst_b = if src_b == fb { tb } else { src_b };
                        }
                        self.regs[dst] = self.arena.alloc_inline_bytes(&buf[..raw.len()], line)?;
                        return Ok(true);
                    }
                    if name_sym == syms.split
                        && argc == 1
                        && let Value::Sym(sep_sym) = self.regs[first]
                        && let &[sep_b] = self.intern.get(sep_sym).as_bytes()
                        && sep_b.is_ascii()
                    {
                        let mut parts = Vec::with_capacity(4);
                        for piece in raw.split(|&byte| byte == sep_b) {
                            parts.push(self.arena.alloc_inline_bytes(piece, line)?);
                        }
                        self.regs[dst] = self.arena.alloc_list(parts, line)?;
                        return Ok(true);
                    }
                    let mname = if name_sym == syms.upper {
                        "upper"
                    } else if name_sym == syms.lower {
                        "lower"
                    } else if name_sym == syms.split {
                        "split"
                    } else {
                        "replace"
                    };
                    let mut few = [Value::None; 2];
                    few[..argc].copy_from_slice(&self.regs[first..first + argc]);
                    let mut ctx = RtCtx {
                        arena: &mut self.arena,
                        intern: &mut self.intern,
                        shapes: &mut self.shapes,
                        host,
                        rng_state: &mut self.rng_state,
                    };
                    self.regs[dst] =
                        call_text_method(copy.as_str(), mname, &few[..argc], &mut ctx, line)?;
                    Ok(true)
                }
                Some(Obj::Map(map))
                    if (name_sym == syms.get && (1..=2).contains(&argc))
                        || (name_sym == syms.has && argc == 1) =>
                {
                    let sym = match self.regs[first] {
                        Value::Sym(sym) => Some(sym),
                        Value::Obj(kid) if kid.0 == self.last_key_obj => Some(self.last_key_sym),
                        other => {
                            let Some(key) = self.arena.bytes_of(other, &self.intern) else {
                                return Ok(false);
                            };
                            let looked = self.intern.lookup_bytes(key);
                            if let (Value::Obj(kid), Some(s)) = (other, looked) {
                                self.last_key_obj = kid.0;
                                self.last_key_sym = s;
                            }
                            looked
                        }
                    };
                    let found = sym.and_then(|sym| map.get(sym, &self.shapes));
                    let val = if name_sym == syms.has {
                        Value::Bool(found.is_some())
                    } else if argc == 2 {
                        found.unwrap_or(self.regs[first + 1])
                    } else {
                        found.unwrap_or(Value::None)
                    };
                    self.regs[dst] = val;
                    Ok(true)
                }
                _ => Ok(false),
            },
            _ => Ok(false),
        }
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn dispatch_method(
        &mut self,
        obj: Value,
        method: &str,
        args: &[Value],
        dst_reg: u8,
        caller_func_id: u32,
        ip: usize,
        host: &mut dyn Host,
    ) -> Result<MethodOutcome, KError> {
        let line = self.line_of(caller_func_id, ip);
        if matches!(method, "len" | "slice") && self.arena.str_of(obj, &self.intern).is_some() {
            let val = self.text_len_or_slice(obj, method, args, line)?;
            return Ok(MethodOutcome::Value(val));
        }
        if let Value::Sym(sym) = obj {
            let shared = self.intern.shared(sym).unwrap_or_else(|| Rc::from(""));
            let mut ctx = RtCtx {
                arena: &mut self.arena,
                intern: &mut self.intern,
                shapes: &mut self.shapes,
                host,
                rng_state: &mut self.rng_state,
            };
            return Ok(MethodOutcome::Value(call_text_method(
                &shared, method, args, &mut ctx, line,
            )?));
        }
        if let Value::Obj(id) = obj
            && let Some(Obj::InlineText(it)) = self.arena.get(id)
        {
            let copy = *it;
            let mut ctx = RtCtx {
                arena: &mut self.arena,
                intern: &mut self.intern,
                shapes: &mut self.shapes,
                host,
                rng_state: &mut self.rng_state,
            };
            return Ok(MethodOutcome::Value(call_text_method(
                copy.as_str(),
                method,
                args,
                &mut ctx,
                line,
            )?));
        }
        if let Value::Obj(id) = obj
            && let Some((buf, len)) = self.arena.text_buffer(id)
        {
            // Borrow the text by taking it out of the arena, unless an argument
            // reads the same buffer.
            let aliased = args.iter().any(|v| {
                matches!(v, Value::Obj(other)
                    if self.arena.text_buffer(*other).is_some_and(|(b, _)| b == buf))
            });
            let owned = if aliased {
                self.arena.text(id).unwrap_or("").to_string()
            } else {
                self.arena.take_text(buf).unwrap_or_default()
            };
            let mut ctx = RtCtx {
                arena: &mut self.arena,
                intern: &mut self.intern,
                shapes: &mut self.shapes,
                host,
                rng_state: &mut self.rng_state,
            };
            let res = call_text_method(&owned[..len], method, args, &mut ctx, line);
            if !aliased {
                self.arena.put_text(buf, owned);
            }
            return Ok(MethodOutcome::Value(res?));
        }

        if let Value::Obj(id) = obj {
            match self.arena.get(id) {
                Some(Obj::List(_)) => {
                    if method == "map" || method == "filter" {
                        expect_argc(method, 1, args.len(), line)?;
                        return Ok(MethodOutcome::Value(self.list_higher_order(
                            id,
                            args[0],
                            method == "filter",
                            host,
                            line,
                        )?));
                    }
                    let mut ctx = RtCtx {
                        arena: &mut self.arena,
                        intern: &mut self.intern,
                        shapes: &mut self.shapes,
                        host,
                        rng_state: &mut self.rng_state,
                    };
                    return Ok(MethodOutcome::Value(call_list_method(
                        id, method, args, &mut ctx, line,
                    )?));
                }
                Some(Obj::Map(_)) => {
                    if !matches!(method, "len" | "keys" | "values" | "has" | "get" | "remove") {
                        let callee = self.intern.lookup(method).and_then(|sym| {
                            let Some(Obj::Map(map)) = self.arena.get(id) else {
                                return None;
                            };
                            let val = map.get(sym, &self.shapes)?;
                            let ok = match val {
                                Value::Fn(_) | Value::Builtin(_) => true,
                                Value::Obj(cid) => {
                                    let obj = self.arena.get(cid);
                                    matches!(obj, Some(Obj::Closure { .. } | Obj::Model(_)))
                                }
                                _ => false,
                            };
                            ok.then_some(val)
                        });
                        if let Some(callee) = callee {
                            let pushes = match callee {
                                Value::Fn(_) => true,
                                Value::Obj(cid) => {
                                    let obj = self.arena.get(cid);
                                    matches!(obj, Some(Obj::Closure { .. }))
                                }
                                _ => false,
                            };
                            self.call_named(
                                callee,
                                &vec![None; args.len()],
                                args,
                                dst_reg,
                                caller_func_id,
                                line,
                                host,
                            )?;
                            if pushes {
                                return Ok(MethodOutcome::Pushed);
                            }
                            let caller_base = self.frames.last().map_or(0, |f| f.base);
                            let val = self.regs[caller_base + usize::from(dst_reg)];
                            return Ok(MethodOutcome::Value(val));
                        }
                    }
                    let mut ctx = RtCtx {
                        arena: &mut self.arena,
                        intern: &mut self.intern,
                        shapes: &mut self.shapes,
                        host,
                        rng_state: &mut self.rng_state,
                    };
                    return Ok(MethodOutcome::Value(call_map_method(
                        id, method, args, &mut ctx, line,
                    )?));
                }
                Some(Obj::Instance(inst)) => {
                    let model_id = inst.model_id;
                    let method_fid = self
                        .intern
                        .lookup(method)
                        .and_then(|sym| self.arena.model_def(model_id)?.methods.get(&sym).copied());
                    if let Some(fid) = method_fid {
                        let caller_base = self.frames.last().map_or(0, |f| f.base);
                        let caller_max =
                            usize::from(self.program.funcs[caller_func_id as usize].max_regs);
                        let scratch_start = caller_base + caller_max;
                        self.ensure_regs(scratch_start + 1 + args.len(), line)?;
                        let orig_top = self.reg_top;
                        self.regs[scratch_start] = obj;
                        for (idx, &a) in args.iter().enumerate() {
                            self.regs[scratch_start + 1 + idx] = a;
                        }
                        self.reg_top = scratch_start + 1 + args.len();
                        let res = self.push_fn_frame(
                            fid,
                            None,
                            scratch_start,
                            1 + args.len(),
                            dst_reg,
                            caller_func_id,
                            caller_base,
                            ip,
                        );
                        if res.is_err() {
                            self.reg_top = orig_top;
                        }
                        res?;
                        return Ok(MethodOutcome::Pushed);
                    }
                    let mname = self.arena.instance_model_name(id, &self.intern).to_string();
                    return Err(KError::runtime(
                        format!("Model '{mname}' has no method '{method}'"),
                        line,
                    ));
                }
                _ => {}
            }
        }

        if obj_is_dom_on_click(obj, method) {
            expect_argc("dom.on_click", 2, args.len(), line)?;
            let id_str = self
                .arena
                .str_of(args[0], &self.intern)
                .ok_or_else(|| {
                    KError::runtime(
                        format!(
                            "'dom.on_click' expected text element id, got {}",
                            self.arena.type_name(args[0])
                        ),
                        line,
                    )
                })?
                .to_string();
            let cb = args[1];
            let is_callable = matches!(cb, Value::Fn(_))
                || matches!(cb, Value::Obj(cid) if matches!(self.arena.get(cid), Some(Obj::Closure { .. })));
            if !is_callable {
                return Err(KError::runtime(
                    format!(
                        "'dom.on_click' callback must be function, got {}",
                        self.arena.type_name(cb)
                    ),
                    line,
                ));
            }
            self.dom_handlers.insert(id_str.clone(), cb);
            host.dom_call("on_click", &[id_str])
                .map_err(|e| KError::runtime(e.message, line))?;
            return Ok(MethodOutcome::Value(Value::None));
        }

        let mut ctx = RtCtx {
            arena: &mut self.arena,
            intern: &mut self.intern,
            shapes: &mut self.shapes,
            host,
            rng_state: &mut self.rng_state,
        };
        let val = match obj {
            Value::Module(MOD_MATH) => call_math(method, args, ctx.arena, line)?,
            Value::Module(MOD_BIT) => call_bit(method, args, &mut ctx, line)?,
            Value::Module(MOD_JSON) => call_json(method, args, &mut ctx, line)?,
            Value::Module(MOD_SYS) => call_sys(method, args, &mut ctx, line)?,
            Value::Module(MOD_FS) => call_fs(method, args, &mut ctx, line)?,
            Value::Module(MOD_RANDOM) => call_random(method, args, &mut ctx, line)?,
            Value::Module(MOD_DOM) => call_dom(method, args, &mut ctx, line)?,
            Value::Module(MOD_PATH) => call_path(method, args, &mut ctx, line)?,
            Value::Module(MOD_PY) => call_py(method, args, &mut ctx, line)?,
            other => {
                return Err(KError::runtime(
                    format!("{} has no method '{method}'", ctx.arena.type_name(other)),
                    line,
                ));
            }
        };
        Ok(MethodOutcome::Value(val))
    }

    fn compile_pure_callback(&self, func_id: u32, closure: Option<ObjId>) -> Option<PureKernel> {
        let func = &self.program.funcs[func_id as usize];
        if func.params.len() != 1
            || func.params[0].has_default
            || usize::from(func.max_regs) > 16
            || func.code.is_empty()
        {
            return None;
        }
        let mut uvs = [Value::None; 4];
        if let Some(cid) = closure {
            let Some(Obj::Closure { upvalues, .. }) = self.arena.get(cid) else {
                return None;
            };
            if upvalues.len() > uvs.len() {
                return None;
            }
            for (i, &uv_id) in upvalues.iter().enumerate() {
                uvs[i] = match self.arena.get(uv_id) {
                    Some(Obj::Upvalue(UpvalueState::Open(reg_idx))) => self.regs[*reg_idx],
                    Some(Obj::Upvalue(UpvalueState::Closed(v))) => *v,
                    _ => return None,
                };
            }
        }
        let code = &func.code;
        for &word in code.iter() {
            let op = Op::from_u8(op_of(word))?;
            if op.has_aux() {
                return None;
            }
            if !matches!(
                op,
                Op::LoadK
                    | Op::LoadNone
                    | Op::Move
                    | Op::LoadUpval
                    | Op::Add
                    | Op::Sub
                    | Op::Mul
                    | Op::Mod
                    | Op::AddIK
                    | Op::SubIK
                    | Op::Eq
                    | Op::NotEq
                    | Op::Lt
                    | Op::Gt
                    | Op::LtEq
                    | Op::GtEq
                    | Op::LtIK
                    | Op::LeIK
                    | Op::GtIK
                    | Op::GeIK
                    | Op::Not
                    | Op::Neg
                    | Op::IsNone
                    | Op::IsNotNone
                    | Op::Return
            ) {
                return None;
            }
        }
        if code.len() >= 5
            && Op::from_u8(op_of(code[0])) == Some(Op::LoadK)
            && Op::from_u8(op_of(code[1])) == Some(Op::Mod)
            && Op::from_u8(op_of(code[2])) == Some(Op::LoadK)
            && matches!(Op::from_u8(op_of(code[3])), Some(Op::Eq | Op::NotEq))
            && Op::from_u8(op_of(code[4])) == Some(Op::Return)
            && b_of(code[1]) == 0
            && c_of(code[1]) == a_of(code[0])
            && a_of(code[4]) == a_of(code[3])
            && let Value::Int(divisor) = self.consts[usize::from(bx_of(code[0]))]
            && divisor > 0
            && let Value::Int(rem) = self.consts[usize::from(bx_of(code[2]))]
            && ((b_of(code[3]) == a_of(code[1]) && c_of(code[3]) == a_of(code[2]))
                || (c_of(code[3]) == a_of(code[1]) && b_of(code[3]) == a_of(code[2])))
        {
            return Some(PureKernel::FilterModEq {
                divisor,
                rem,
                negate: Op::from_u8(op_of(code[3])) == Some(Op::NotEq),
            });
        }
        if code.len() >= 2
            && Op::from_u8(op_of(code[1])) == Some(Op::Return)
            && b_of(code[0]) == 0
            && a_of(code[1]) == a_of(code[0])
        {
            match Op::from_u8(op_of(code[0])) {
                Some(Op::AddIK) => return Some(PureKernel::MapAddInt(i64::from(c_of(code[0])))),
                Some(Op::SubIK) => return Some(PureKernel::MapSubInt(i64::from(c_of(code[0])))),
                _ => {}
            }
        }
        if code.len() >= 3
            && Op::from_u8(op_of(code[2])) == Some(Op::Return)
            && a_of(code[2]) == a_of(code[1])
        {
            let kv = match Op::from_u8(op_of(code[0])) {
                Some(Op::LoadUpval) => Some(uvs[usize::from(b_of(code[0]))]),
                Some(Op::LoadK) => Some(self.consts[usize::from(bx_of(code[0]))]),
                _ => None,
            };
            if let Some(Value::Int(k)) = kv {
                let kr = a_of(code[0]);
                let (b, c) = (b_of(code[1]), c_of(code[1]));
                match Op::from_u8(op_of(code[1])) {
                    Some(Op::Add) if (b == 0 && c == kr) || (b == kr && c == 0) => {
                        return Some(PureKernel::MapAddInt(k));
                    }
                    Some(Op::Sub) if b == 0 && c == kr => {
                        return Some(PureKernel::MapSubInt(k));
                    }
                    Some(Op::Mul) if (b == 0 && c == kr) || (b == kr && c == 0) => {
                        return Some(PureKernel::MapMulInt(k));
                    }
                    _ => {}
                }
            }
        }
        Some(PureKernel::Bytecode(uvs))
    }

    fn list_higher_order(
        &mut self,
        list_id: ObjId,
        callback: Value,
        is_filter: bool,
        host: &mut dyn Host,
        line: usize,
    ) -> Result<Value, KError> {
        let mut cached_kernel = None;
        if self.fuel.is_none() && self.sync_depth < MAX_SYNC_DEPTH {
            let cb_target = match callback {
                Value::Fn(fid) => Some((fid.0, None)),
                Value::Obj(cid) => match self.arena.get(cid) {
                    Some(Obj::Closure { func_id, .. }) => Some((*func_id, Some(cid))),
                    _ => None,
                },
                _ => None,
            };
            if let Some((fid, closure)) = cb_target
                && let Some(kernel) = self.compile_pure_callback(fid, closure)
                && let Some(Obj::List(src)) = self.arena.get(list_id)
            {
                let mut fast_out = None;
                match (is_filter, kernel) {
                    (
                        true,
                        PureKernel::FilterModEq {
                            divisor,
                            rem,
                            negate,
                        },
                    ) => {
                        let mask = divisor - 1;
                        let pow2 = divisor.unsigned_abs().is_power_of_two();
                        let mut out = Vec::with_capacity(src.len());
                        let mut ok = true;
                        for &item in src {
                            let Value::Int(i) = item else {
                                ok = false;
                                break;
                            };
                            let m = if pow2 && i >= 0 {
                                i & mask
                            } else {
                                i % divisor
                            };
                            if (m == rem) != negate {
                                out.push(item);
                            }
                        }
                        if ok {
                            fast_out = Some(out);
                        }
                    }
                    (false, PureKernel::MapAddInt(k)) => {
                        let mut out = Vec::with_capacity(src.len());
                        let mut ok = true;
                        for &item in src {
                            if let Value::Int(i) = item
                                && let Some(v) = i.checked_add(k)
                            {
                                out.push(Value::Int(v));
                            } else {
                                ok = false;
                                break;
                            }
                        }
                        if ok {
                            fast_out = Some(out);
                        }
                    }
                    (false, PureKernel::MapSubInt(k)) => {
                        let mut out = Vec::with_capacity(src.len());
                        let mut ok = true;
                        for &item in src {
                            if let Value::Int(i) = item
                                && let Some(v) = i.checked_sub(k)
                            {
                                out.push(Value::Int(v));
                            } else {
                                ok = false;
                                break;
                            }
                        }
                        if ok {
                            fast_out = Some(out);
                        }
                    }
                    (false, PureKernel::MapMulInt(k)) => {
                        let mut out = Vec::with_capacity(src.len());
                        let mut ok = true;
                        for &item in src {
                            if let Value::Int(i) = item
                                && let Some(v) = i.checked_mul(k)
                            {
                                out.push(Value::Int(v));
                            } else {
                                ok = false;
                                break;
                            }
                        }
                        if ok {
                            fast_out = Some(out);
                        }
                    }
                    (_, PureKernel::Bytecode(uvs)) => {
                        cached_kernel = Some((fid, uvs));
                    }
                    _ => {}
                }
                if let Some(out) = fast_out {
                    return self.arena.alloc_list(out, line);
                }
            }
        }
        let (len, pin_base, items_start) = {
            let Some(Obj::List(v)) = self.arena.get(list_id) else {
                return Err(KError::runtime("Internal error: expected list", line));
            };
            let pin_base = self.pinned_roots.len();
            self.pinned_roots.push(Value::Obj(list_id));
            self.pinned_roots.push(callback);
            let items_start = self.pinned_roots.len();
            self.pinned_roots.extend_from_slice(v);
            (v.len(), pin_base, items_start)
        };
        let out_val = match self.arena.alloc_list(Vec::with_capacity(len), line) {
            Ok(v) => v,
            Err(err) => {
                self.pinned_roots.truncate(pin_base);
                return Err(err);
            }
        };
        self.pinned_roots.push(out_val);
        let Value::Obj(out_id) = out_val else {
            self.pinned_roots.truncate(pin_base);
            return Ok(out_val);
        };
        let mut start_idx = 0usize;
        if let Some((fid, uvs)) = cached_kernel {
            let mut out = match self.arena.take_list(out_id, line) {
                Ok(v) => v,
                Err(err) => {
                    self.pinned_roots.truncate(pin_base);
                    return Err(err);
                }
            };
            let code: &[u32] = &self.program.funcs[fid as usize].code;
            let items = &self.pinned_roots[items_start..items_start + len];
            while start_idx < len {
                let item = items[start_idx];
                let Some(produced) = run_pure_callback(code, &self.consts, &uvs, item) else {
                    break;
                };
                if is_filter {
                    match produced {
                        Value::Bool(true) => out.push(item),
                        Value::Bool(false) | Value::Int(0) => {}
                        Value::Int(_) => out.push(item),
                        _ => break,
                    }
                } else {
                    out.push(produced);
                }
                start_idx += 1;
            }
            self.arena.put_list(out_id, out);
        }
        let res = (|| -> Result<(), KError> {
            for idx in start_idx..len {
                let item = self.pinned_roots[items_start + idx];
                let produced = self.call_callable_sync(callback, &[item], host, line)?;
                if is_filter {
                    if self.arena.is_truthy(produced, &self.intern)
                        && let Some(Obj::List(out)) = self.arena.get_mut(out_id)
                    {
                        out.push(item);
                    }
                } else if let Some(Obj::List(out)) = self.arena.get_mut(out_id) {
                    out.push(produced);
                }
            }
            Ok(())
        })();
        self.pinned_roots.truncate(pin_base);
        res?;
        Ok(out_val)
    }

    #[cold]
    #[inline(never)]
    fn get_field_slow(
        &mut self,
        func_id: u32,
        ic_id: usize,
        const_idx: usize,
        obj: Value,
        line: usize,
    ) -> Result<Value, KError> {
        let name = self.const_str(const_idx).to_string();
        match obj {
            Value::Obj(id) => match self.arena.get(id) {
                Some(Obj::Map(map)) => {
                    let sym = self.intern.lookup(&name);
                    if let (Some(sym), MapRepr::Shaped { shape, slots }) = (sym, map)
                        && let Some(off) = self.shapes.field_offset(*shape, sym)
                        && let Some(&v) = slots.get(usize::from(off))
                    {
                        self.func_ics[func_id as usize][ic_id].record(shape.0, off);
                        return Ok(v);
                    }
                    sym.and_then(|s| map.get(s, &self.shapes))
                        .ok_or_else(|| KError::runtime(format!("Map has no key '{name}'"), line))
                }
                Some(Obj::Instance(inst)) => {
                    let sym = self.intern.lookup(&name);
                    let model_id = inst.model_id;
                    let idx = sym.and_then(|s| self.arena.instance_field_index(id, s));
                    if let (Some(pos), Some(v)) =
                        (idx, idx.and_then(|i| inst.fields.get(i).copied()))
                    {
                        self.func_ics[func_id as usize][ic_id]
                            .record(MODEL_TAG_BIT | model_id.0, pos as u16);
                        return Ok(v);
                    }
                    Err(KError::runtime(
                        format!(
                            "Model '{}' has no field '{name}'",
                            self.arena.instance_model_name(id, &self.intern)
                        ),
                        line,
                    ))
                }
                _ => Err(KError::runtime(
                    format!(
                        "Cannot read field '{name}' on {}",
                        self.arena.type_name(obj)
                    ),
                    line,
                )),
            },
            Value::Module(MOD_MATH) => match name.as_str() {
                "PI" => Ok(Value::Float(std::f64::consts::PI)),
                "E" => Ok(Value::Float(std::f64::consts::E)),
                _ => Err(KError::runtime(
                    format!("math has no member '{name}'"),
                    line,
                )),
            },
            other => Err(KError::runtime(
                format!(
                    "Cannot read field '{name}' on {}",
                    self.arena.type_name(other)
                ),
                line,
            )),
        }
    }

    #[cold]
    #[inline(never)]
    fn set_field_slow(
        &mut self,
        func_id: u32,
        ic_id: usize,
        const_idx: usize,
        obj: Value,
        val: Value,
        line: usize,
    ) -> Result<(), KError> {
        let name = self.const_str(const_idx).to_string();
        let Value::Obj(id) = obj else {
            return Err(KError::runtime(
                format!("Cannot set field '{name}' on {}", self.arena.type_name(obj)),
                line,
            ));
        };
        match self.arena.get(id) {
            Some(Obj::Map(_)) => {
                let sym = self.intern.intern(&name, line)?;
                if let Some(Obj::Map(map)) = self.arena.get_mut(id) {
                    map.insert(sym, val, &mut self.shapes);
                    if let MapRepr::Shaped { shape, .. } = map
                        && let Some(off) = self.shapes.field_offset(*shape, sym)
                    {
                        self.func_ics[func_id as usize][ic_id].record(shape.0, off);
                    }
                }
                Ok(())
            }
            Some(Obj::Instance(inst)) => {
                let model_id = inst.model_id;
                let idx = self
                    .intern
                    .lookup(&name)
                    .and_then(|sym| self.arena.instance_field_index(id, sym));
                let Some(pos) = idx else {
                    return Err(KError::runtime(
                        format!(
                            "Model '{}' has no field '{name}'",
                            self.arena.instance_model_name(id, &self.intern)
                        ),
                        line,
                    ));
                };
                if let Some(Obj::Instance(inst_mut)) = self.arena.get_mut(id) {
                    inst_mut.fields[pos] = val;
                }
                self.func_ics[func_id as usize][ic_id]
                    .record(MODEL_TAG_BIT | model_id.0, pos as u16);
                Ok(())
            }
            _ => Err(KError::runtime(
                format!("Cannot set field '{name}' on {}", self.arena.type_name(obj)),
                line,
            )),
        }
    }

    /// The character at `pos` (already bounds checked) as a text value.
    /// ASCII characters are interned, so reading them does not allocate.
    fn char_value(&mut self, text: Value, pos: usize, line: usize) -> Result<Value, KError> {
        let range = self.arena.char_byte_range(text, &self.intern, pos);
        let piece = match (range, self.arena.str_of(text, &self.intern)) {
            (Some((a, b)), Some(s)) => &s[a..b],
            _ => return Err(KError::runtime("Internal error: expected text", line)),
        };
        if piece.len() == 1 {
            let mut buf = [0u8; 4];
            let ch = char::from(piece.as_bytes()[0]).encode_utf8(&mut buf);
            return Ok(Value::Sym(self.intern.intern(ch, line)?));
        }
        let owned = piece.to_string();
        self.arena.alloc_text(owned, line)
    }

    /// `len` and `slice` on text, without copying the whole string first.
    fn text_len_or_slice(
        &mut self,
        obj: Value,
        method: &str,
        args: &[Value],
        line: usize,
    ) -> Result<Value, KError> {
        let len = self
            .arena
            .char_len(obj, &self.intern)
            .ok_or_else(|| KError::runtime("Internal error: expected text", line))?;
        if method == "len" {
            expect_argc(method, 0, args.len(), line)?;
            return Ok(Value::Int(len as i64));
        }
        let (start, end) = resolve_slice_bounds(args, len, &self.arena, "slice", line)?;
        let from = self.arena.byte_of_char(obj, &self.intern, start);
        let to = self.arena.byte_of_char(obj, &self.intern, end);
        let piece = match (from, to, self.arena.str_of(obj, &self.intern)) {
            (Some(a), Some(b), Some(s)) => s[a..b].to_string(),
            _ => return Err(KError::runtime("Internal error: expected text", line)),
        };
        self.arena.alloc_text(piece, line)
    }

    fn get_index(&mut self, obj: Value, idx: Value, line: usize) -> Result<Value, KError> {
        if let Some(len) = self.arena.char_len(obj, &self.intern) {
            if let Value::Int(i) = idx {
                let pos = resolve_index(i, len, line)?;
                return self.char_value(obj, pos, line);
            }
            return Err(KError::runtime(
                format!("Cannot index text with {}", self.arena.type_name(idx)),
                line,
            ));
        }
        match obj {
            Value::Obj(id) => match self.arena.get(id) {
                Some(Obj::List(list)) => {
                    let Value::Int(i) = idx else {
                        return Err(KError::runtime(
                            format!("Cannot index list with {}", self.arena.type_name(idx)),
                            line,
                        ));
                    };
                    let pos = resolve_index(i, list.len(), line)?;
                    Ok(list[pos])
                }
                Some(Obj::Map(map)) => {
                    let sym = match idx {
                        Value::Sym(s) => Some(s),
                        Value::Obj(kid) if kid.0 == self.last_key_obj => Some(self.last_key_sym),
                        _ => {
                            let Some(kb) = self.arena.bytes_of(idx, &self.intern) else {
                                return Err(KError::runtime(
                                    format!("Cannot index map with {}", self.arena.type_name(idx)),
                                    line,
                                ));
                            };
                            self.intern.lookup_bytes(kb)
                        }
                    };
                    sym.and_then(|s| map.get(s, &self.shapes)).ok_or_else(|| {
                        let k = self.arena.str_of(idx, &self.intern).unwrap_or("");
                        KError::runtime(format!("Map has no key '{k}'"), line)
                    })
                }
                _ => Err(KError::runtime(
                    format!(
                        "Cannot index {} with {}",
                        self.arena.type_name(obj),
                        self.arena.type_name(idx)
                    ),
                    line,
                )),
            },
            other => Err(KError::runtime(
                format!(
                    "Cannot index {} with {}",
                    self.arena.type_name(other),
                    self.arena.type_name(idx)
                ),
                line,
            )),
        }
    }

    fn set_index(&mut self, obj: Value, idx: Value, val: Value, line: usize) -> Result<(), KError> {
        let Value::Obj(id) = obj else {
            return Err(KError::runtime(
                format!(
                    "Cannot assign index {} on {}",
                    self.arena.type_name(idx),
                    self.arena.type_name(obj)
                ),
                line,
            ));
        };
        match self.arena.get(id) {
            Some(Obj::List(list)) => {
                let Value::Int(i) = idx else {
                    return Err(KError::runtime(
                        format!("Cannot assign index {} on list", self.arena.type_name(idx)),
                        line,
                    ));
                };
                let pos = resolve_index(i, list.len(), line)?;
                if let Some(Obj::List(list_mut)) = self.arena.get_mut(id) {
                    list_mut[pos] = val;
                }
                Ok(())
            }
            Some(Obj::Map(_)) => {
                let sym = match idx {
                    Value::Sym(sym) => sym,
                    Value::Obj(kid) if kid.0 == self.last_key_obj => self.last_key_sym,
                    _ => {
                        let Some(kb) = self.arena.bytes_of(idx, &self.intern) else {
                            return Err(KError::runtime(
                                format!("Cannot assign index {} on map", self.arena.type_name(idx)),
                                line,
                            ));
                        };
                        let sym = match self.intern.lookup_bytes(kb) {
                            Some(sym) => sym,
                            None => {
                                let k = std::str::from_utf8(kb)
                                    .map_err(|_| KError::runtime("Invalid UTF-8 key", line))?;
                                let key = k.to_string();
                                self.intern.intern(&key, line)?
                            }
                        };
                        if let Value::Obj(kid) = idx {
                            self.last_key_obj = kid.0;
                            self.last_key_sym = sym;
                        }
                        sym
                    }
                };
                if let Some(Obj::Map(map)) = self.arena.get_mut(id) {
                    map.insert(sym, val, &mut self.shapes);
                }
                Ok(())
            }
            _ => Err(KError::runtime(
                format!(
                    "Cannot assign index {} on {}",
                    self.arena.type_name(idx),
                    self.arena.type_name(obj)
                ),
                line,
            )),
        }
    }

    #[cold]
    #[inline(never)]
    fn exec_add_slow(&mut self, a: Value, b: Value, line: usize) -> Result<Value, KError> {
        if let (Some(bx), Some(by)) = (
            self.arena.bytes_of(a, &self.intern),
            self.arena.bytes_of(b, &self.intern),
        ) {
            let total = bx.len().saturating_add(by.len());
            self.arena.check_size(total, line)?;
            if total <= INLINE_TEXT_MAX {
                let mut buf = [0u8; INLINE_TEXT_MAX];
                buf[..bx.len()].copy_from_slice(bx);
                buf[bx.len()..total].copy_from_slice(by);
                return self.arena.alloc_inline_bytes(&buf[..total], line);
            }
            // Adding a little to a long text usually means it is being built up.
            if bx.len() >= GROW_MIN && by.len() <= bx.len() / 2 {
                let mut piece = std::mem::take(&mut self.scratch);
                piece.clear();
                piece.push_str(self.arena.str_of(b, &self.intern).unwrap_or(""));
                let res = self.arena.append_text(a, &piece, &self.intern, line);
                // Keep the buffer for next time unless it is unusually big.
                if piece.capacity() <= 64 * 1024 {
                    self.scratch = piece;
                }
                return res;
            }
            let mut joined = String::with_capacity(total);
            if let (Ok(sx), Ok(sy)) = (std::str::from_utf8(bx), std::str::from_utf8(by)) {
                joined.push_str(sx);
                joined.push_str(sy);
                return self.arena.alloc_text(joined, line);
            }
            return Err(KError::runtime("Invalid UTF-8 text", line));
        }
        match (a, b) {
            (Value::Float(x), Value::Float(y)) => Ok(Value::Float(x + y)),
            (Value::Int(x), Value::Float(y)) => Ok(Value::Float(x as f64 + y)),
            (Value::Float(x), Value::Int(y)) => Ok(Value::Float(x + y as f64)),
            _ => Err(KError::runtime(
                format!(
                    "Cannot apply '+' to {} and {}",
                    self.arena.type_name(a),
                    self.arena.type_name(b)
                ),
                line,
            )),
        }
    }

    #[inline]
    fn exec_num_slow(
        &self,
        a: Value,
        b: Value,
        op_name: &str,
        float_op: fn(f64, f64) -> f64,
        line: usize,
    ) -> Result<Value, KError> {
        match (a, b) {
            (Value::Float(x), Value::Float(y)) => Ok(Value::Float(float_op(x, y))),
            (Value::Int(x), Value::Float(y)) => Ok(Value::Float(float_op(x as f64, y))),
            (Value::Float(x), Value::Int(y)) => Ok(Value::Float(float_op(x, y as f64))),
            _ => Err(KError::runtime(
                format!(
                    "Cannot apply {op_name} to {} and {}",
                    self.arena.type_name(a),
                    self.arena.type_name(b)
                ),
                line,
            )),
        }
    }

    #[cold]
    #[inline(never)]
    fn exec_div(&self, a: Value, b: Value, line: usize) -> Result<Value, KError> {
        match (a, b) {
            (Value::Int(_), Value::Int(0)) => Err(KError::runtime("Division by zero", line)),
            (Value::Int(x), Value::Int(y)) => {
                let rem = x
                    .checked_rem(y)
                    .ok_or_else(|| KError::runtime("Integer overflow in division", line))?;
                if rem == 0 {
                    Ok(Value::Int(x / y))
                } else {
                    Ok(Value::Float(x as f64 / y as f64))
                }
            }
            _ => {
                let fx = as_float(a, &self.arena, "/", line)?;
                let fy = as_float(b, &self.arena, "/", line)?;
                if fy == 0.0 {
                    return Err(KError::runtime("Division by zero", line));
                }
                Ok(Value::Float(fx / fy))
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn exec_mod(&self, a: Value, b: Value, line: usize) -> Result<Value, KError> {
        match (a, b) {
            (Value::Int(_), Value::Int(0)) => Err(KError::runtime("Modulo by zero", line)),
            (Value::Int(x), Value::Int(y)) => {
                Ok(Value::Int(x.checked_rem(y).ok_or_else(|| {
                    KError::runtime("Integer overflow in modulo", line)
                })?))
            }
            _ => {
                let fx = as_float(a, &self.arena, "%", line)?;
                let fy = as_float(b, &self.arena, "%", line)?;
                if fy == 0.0 {
                    return Err(KError::runtime("Modulo by zero", line));
                }
                Ok(Value::Float(fx % fy))
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn exec_pow(&self, a: Value, b: Value, line: usize) -> Result<Value, KError> {
        match (a, b) {
            (Value::Int(x), Value::Int(y)) if y >= 0 => {
                if let Ok(exp) = u32::try_from(y) {
                    Ok(Value::Int(x.checked_pow(exp).ok_or_else(|| {
                        KError::runtime("Integer overflow in power", line)
                    })?))
                } else {
                    Ok(Value::Float((x as f64).powf(y as f64)))
                }
            }
            _ => {
                let fx = as_float(a, &self.arena, "^", line)?;
                let fy = as_float(b, &self.arena, "^", line)?;
                Ok(Value::Float(fx.powf(fy)))
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn exec_cmp_slow(
        &self,
        a: Value,
        b: Value,
        float_cmp: fn(f64, f64) -> bool,
        text_cmp: fn(&str, &str) -> bool,
        line: usize,
    ) -> Result<Value, KError> {
        if let (Some(sx), Some(sy)) = (
            self.arena.str_of(a, &self.intern),
            self.arena.str_of(b, &self.intern),
        ) {
            return Ok(Value::Bool(text_cmp(sx, sy)));
        }
        let res = match (a, b) {
            (Value::Float(x), Value::Float(y)) => float_cmp(x, y),
            (Value::Int(x), Value::Float(y)) => float_cmp(x as f64, y),
            (Value::Float(x), Value::Int(y)) => float_cmp(x, y as f64),
            _ => {
                return Err(KError::runtime(
                    format!(
                        "Cannot compare {} and {}",
                        self.arena.type_name(a),
                        self.arena.type_name(b)
                    ),
                    line,
                ));
            }
        };
        Ok(Value::Bool(res))
    }

    #[cold]
    #[inline(never)]
    fn exec_in(&self, needle: Value, container: Value, line: usize) -> Result<Value, KError> {
        if let Some(hay) = self.arena.bytes_of(container, &self.intern) {
            let Some(sub) = self.arena.bytes_of(needle, &self.intern) else {
                return Err(KError::runtime(
                    format!(
                        "'in' on text requires text needle, got {}",
                        self.arena.type_name(needle)
                    ),
                    line,
                ));
            };
            return Ok(Value::Bool(bytes_contains(hay, sub)));
        }
        let found = match container {
            Value::Obj(id) => match self.arena.get(id) {
                Some(Obj::List(list)) => list.iter().any(|&item| {
                    self.arena
                        .values_equal(item, needle, &self.intern, &self.shapes)
                }),
                Some(Obj::Map(map)) => {
                    let Some(kb) = self.arena.bytes_of(needle, &self.intern) else {
                        return Err(KError::runtime(
                            format!(
                                "'in' on map requires text key, got {}",
                                self.arena.type_name(needle)
                            ),
                            line,
                        ));
                    };
                    self.intern
                        .lookup_bytes(kb)
                        .is_some_and(|sym| map.contains_key(sym, &self.shapes))
                }
                _ => {
                    return Err(KError::runtime(
                        format!(
                            "Cannot check membership in {}",
                            self.arena.type_name(container)
                        ),
                        line,
                    ));
                }
            },
            other => {
                return Err(KError::runtime(
                    format!("Cannot check membership in {}", self.arena.type_name(other)),
                    line,
                ));
            }
        };
        Ok(Value::Bool(found))
    }
}

#[inline]
fn run_pure_callback(
    code: &[u32],
    consts: &[Value],
    uvs: &[Value; 4],
    arg: Value,
) -> Option<Value> {
    let mut r = [Value::None; 16];
    r[0] = arg;
    for &word in code {
        let op = Op::from_u8(op_of(word))?;
        let (a, b, c) = (
            usize::from(a_of(word)),
            usize::from(b_of(word)),
            usize::from(c_of(word)),
        );
        match op {
            Op::LoadK => r[a] = consts[usize::from(bx_of(word))],
            Op::LoadNone => r[a] = Value::None,
            Op::Move => r[a] = r[b],
            Op::LoadUpval => r[a] = uvs[b],
            Op::Add => {
                if let (Value::Int(i), Value::Int(j)) = (r[b], r[c]) {
                    r[a] = Value::Int(i.checked_add(j)?);
                } else {
                    return None;
                }
            }
            Op::Sub => {
                if let (Value::Int(i), Value::Int(j)) = (r[b], r[c]) {
                    r[a] = Value::Int(i.checked_sub(j)?);
                } else {
                    return None;
                }
            }
            Op::Mul => {
                if let (Value::Int(i), Value::Int(j)) = (r[b], r[c]) {
                    r[a] = Value::Int(i.checked_mul(j)?);
                } else {
                    return None;
                }
            }
            Op::Mod => {
                if let (Value::Int(i), Value::Int(j)) = (r[b], r[c])
                    && j > 0
                {
                    r[a] = Value::Int(fast_mod_pos(i, j));
                } else {
                    return None;
                }
            }
            Op::AddIK => {
                if let Value::Int(i) = r[b] {
                    r[a] = Value::Int(i.checked_add(c as i64)?);
                } else {
                    return None;
                }
            }
            Op::SubIK => {
                if let Value::Int(i) = r[b] {
                    r[a] = Value::Int(i.checked_sub(c as i64)?);
                } else {
                    return None;
                }
            }
            Op::Eq => {
                if let (Value::Int(i), Value::Int(j)) = (r[b], r[c]) {
                    r[a] = Value::Bool(i == j);
                } else {
                    return None;
                }
            }
            Op::NotEq => {
                if let (Value::Int(i), Value::Int(j)) = (r[b], r[c]) {
                    r[a] = Value::Bool(i != j);
                } else {
                    return None;
                }
            }
            Op::Lt => {
                if let (Value::Int(i), Value::Int(j)) = (r[b], r[c]) {
                    r[a] = Value::Bool(i < j);
                } else {
                    return None;
                }
            }
            Op::Gt => {
                if let (Value::Int(i), Value::Int(j)) = (r[b], r[c]) {
                    r[a] = Value::Bool(i > j);
                } else {
                    return None;
                }
            }
            Op::LtEq => {
                if let (Value::Int(i), Value::Int(j)) = (r[b], r[c]) {
                    r[a] = Value::Bool(i <= j);
                } else {
                    return None;
                }
            }
            Op::GtEq => {
                if let (Value::Int(i), Value::Int(j)) = (r[b], r[c]) {
                    r[a] = Value::Bool(i >= j);
                } else {
                    return None;
                }
            }
            Op::LtIK => {
                if let Value::Int(i) = r[b] {
                    r[a] = Value::Bool(i < c as i64);
                } else {
                    return None;
                }
            }
            Op::LeIK => {
                if let Value::Int(i) = r[b] {
                    r[a] = Value::Bool(i <= c as i64);
                } else {
                    return None;
                }
            }
            Op::GtIK => {
                if let Value::Int(i) = r[b] {
                    r[a] = Value::Bool(i > c as i64);
                } else {
                    return None;
                }
            }
            Op::GeIK => {
                if let Value::Int(i) = r[b] {
                    r[a] = Value::Bool(i >= c as i64);
                } else {
                    return None;
                }
            }
            Op::Not => match r[b] {
                Value::Bool(v) => r[a] = Value::Bool(!v),
                Value::Int(v) => r[a] = Value::Bool(v == 0),
                _ => return None,
            },
            Op::Neg => {
                if let Value::Int(i) = r[b] {
                    r[a] = Value::Int(i.checked_neg()?);
                } else {
                    return None;
                }
            }
            Op::IsNone => r[a] = Value::Bool(matches!(r[b], Value::None)),
            Op::IsNotNone => r[a] = Value::Bool(!matches!(r[b], Value::None)),
            Op::Return => return Some(r[a]),
            _ => return None,
        }
    }
    Some(Value::None)
}

#[inline(always)]
fn bytes_contains(hay: &[u8], needle: &[u8]) -> bool {
    let n = needle.len();
    if n == 0 {
        return true;
    }
    if n > hay.len() {
        return false;
    }
    let first = needle[0];
    if n == 1 {
        return hay.contains(&first);
    }
    let last = needle[n - 1];
    let limit = hay.len() - n;
    let mut i = 0;
    while i <= limit {
        if hay[i] == first && hay[i + n - 1] == last && hay[i + 1..i + n - 1] == needle[1..n - 1] {
            return true;
        }
        i += 1;
    }
    false
}

#[inline(always)]
fn fast_mod_pos(i: i64, j: i64) -> i64 {
    if i >= 0 {
        if (j & (j - 1)) == 0 {
            return i & (j - 1);
        }
        if ((i as u64) | (j as u64)) <= u64::from(u32::MAX) {
            return i64::from((i as u32) % (j as u32));
        }
    }
    i % j
}

/// Both operands as floats when at least one is a float and both are numbers.
fn floats(x: Value, y: Value) -> Option<(f64, f64)> {
    match (x, y) {
        (Value::Float(p), Value::Float(q)) => Some((p, q)),
        (Value::Int(p), Value::Float(q)) => Some((p as f64, q)),
        (Value::Float(p), Value::Int(q)) => Some((p, q as f64)),
        _ => None,
    }
}

/// Called right after a comparison wrote `cond` to register `reg`. If the next
/// instruction is a forward `JmpIfFalse` on that register, do its job now.
/// Backward jumps are left alone so fuel accounting stays in one place.
#[inline(always)]
fn branch_after(code: &[u32], ip: usize, reg: usize, cond: bool) -> usize {
    if let Some(&word) = code.get(ip)
        && op_of(word) == Op::JmpIfFalse as u8
        && usize::from(a_of(word)) == reg
    {
        if cond {
            return ip + 2;
        }
        if let Some(&target) = code.get(ip + 1)
            && target as usize > ip
        {
            return target as usize;
        }
    }
    ip
}

fn obj_is_dom_on_click(obj: Value, method: &str) -> bool {
    matches!(obj, Value::Module(MOD_DOM)) && method == "on_click"
}

fn suggest_name<'a>(target: &str, names: &'a [String], vals: &[Value]) -> Option<&'a str> {
    let mut best: Option<(&str, usize)> = None;
    for (idx, name) in names.iter().enumerate() {
        if name.starts_with("mod#") || idx >= vals.len() || matches!(vals[idx], Value::Uninit) {
            continue;
        }
        let dist = edit_distance(target, name);
        let limit = (target.len().max(name.len()) / 3).clamp(1, 3);
        if dist > 0 && dist <= limit && best.is_none_or(|(_, bd)| dist < bd) {
            best = Some((name.as_str(), dist));
        }
    }
    best.map(|(n, _)| n)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    if ac.is_empty() {
        return bc.len();
    }
    if bc.is_empty() {
        return ac.len();
    }
    let mut prev: Vec<usize> = (0..=bc.len()).collect();
    let mut cur = vec![0usize; bc.len() + 1];
    for (i, &ca) in ac.iter().enumerate() {
        cur[0] = i + 1;
        for (j, &cb) in bc.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (cur[j] + 1).min(prev[j + 1] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[bc.len()]
}
