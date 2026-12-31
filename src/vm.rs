use std::collections::HashMap;
use std::rc::Rc;

use crate::Host;
use crate::arena::{Arena, GcStats};
use crate::error::{ErrorKind, KError};
use crate::fasthash::FastMap;
use crate::fuse::{self, MethodSyms};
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

mod fast;
use fast::{FastCode, WINDOW};

/// Texts at least this long share a buffer when something short is appended.
const GROW_MIN: usize = 256;
const MAX_CALL_DEPTH: usize = 10_000;
/// Calls made from inside `map`/`filter` and similar recurse on the Rust stack,
/// so they need a much lower limit than ordinary calls.
const MAX_SYNC_DEPTH: usize = 40;
/// Room for deep recursion; the register file grows only as it is used.
const MAX_STACK_REGS: usize = 1 << 20;
/// Longest call trace printed with an error, split between both ends.
const MAX_TRACE_LINES: usize = 20;
const NO_KEY: (u32, SymId) = (u32::MAX, SymId(0));
const DEFAULT_RNG_SEED: u64 = 0x9e37_79b9_7f4a_7c15;
const MODEL_TAG_BIT: u32 = 0x8000_0000;
/// Position of `range` in `BUILTIN_NAMES`.
const RANGE: u16 = 4;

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
struct CallFrame {
    func_id: u32,
    ip: u32,
    base: u32,
    handler_base: u32,
    loop_base: u32,
    closure: Option<ObjId>,
    ret_reg: u8,
}

#[derive(Clone, Copy, PartialEq)]
enum LoopKind {
    Repeat,
    Range,
    Items,
}

/// A running loop. All kinds count `next` up to `end`.
struct Loop {
    kind: LoopKind,
    next: i64,
    end: i64,
    items: Vec<Value>,
}

impl Loop {
    /// The value a `for each` loop gives its variable next.
    #[inline(always)]
    fn item(&self) -> Value {
        match self.kind {
            LoopKind::Range => Value::Int(self.next),
            _ => self
                .items
                .get(self.next as usize)
                .copied()
                .unwrap_or(Value::None),
        }
    }
}

#[derive(Clone, Copy)]
struct ExceptionHandler {
    frame_depth: usize,
    loop_depth: usize,
    catch_ip: u32,
    is_global: bool,
    slot: u16,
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
    fast: FastCode,
    method_syms: MethodSyms,
    /// The last computed text used as a map key, and its symbol.
    last_key: (u32, SymId),
    gc_roots: Vec<Value>,
    consts: Vec<Value>,
    globals: Vec<Value>,
    global_consts: Vec<bool>,
    regs: Vec<Value>,
    reg_top: usize,
    sync_depth: usize,
    frames: Vec<CallFrame>,
    loops: Vec<Loop>,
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
    /// Function and position of the callback frames an error has already left, outermost first.
    left_frames: Vec<(u32, u32)>,
    fuel: Option<u64>,
    rng_state: u64,
}

impl Vm {
    pub fn set_native(&mut self, native: Box<dyn NativeCalls>) {
        self.native = Some(native);
        self.fast.reset();
    }

    pub fn new(program: Program) -> Self {
        let mut intern = Interner::new();
        let mut sym = |name| intern.intern(name, 0).unwrap_or(SymId(0));
        let method_syms = MethodSyms {
            add: sym("add"),
            pop: sym("pop"),
            get: sym("get"),
            has: sym("has"),
            contains: sym("contains"),
            starts_with: sym("starts_with"),
            ends_with: sym("ends_with"),
            sqrt: sym("sqrt"),
            floor: sym("floor"),
            split: sym("split"),
            upper: sym("upper"),
            lower: sym("lower"),
            replace: sym("replace"),
            join: sym("join"),
            filter: sym("filter"),
            map: sym("map"),
            band: sym("band"),
            bor: sym("bor"),
            bxor: sym("bxor"),
            shl: sym("shl"),
            shr: sym("shr"),
        };
        let mut vm = Self {
            native: None,
            program,
            arena: Arena::new(),
            intern,
            shapes: ShapeTable::new(),
            fast: FastCode::new(),
            method_syms,
            last_key: NO_KEY,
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
            left_frames: Vec::new(),
            fuel: None,
            rng_state: DEFAULT_RNG_SEED,
        };
        let _ = vm.sync_tables(0);
        vm
    }

    pub fn set_fuel(&mut self, fuel: Option<u64>) {
        self.fuel = fuel;
        self.fast.reset();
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
        for (idx, func) in self.program.funcs.iter().enumerate() {
            self.fast.declare(idx, func);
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
            handler_base: 0,
            loop_base: 0,
            closure: None,
            ret_reg: 0,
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
            base: base_reg as u32,
            handler_base: saved_handlers as u32,
            loop_base: saved_loops as u32,
            closure: None,
            ret_reg: 0,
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
                _ => return Err(self.not_callable_err(callee, line)),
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
            other => return Err(self.not_callable_err(other, line)),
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
            base: new_base as u32,
            handler_base: saved_handlers as u32,
            loop_base: saved_loops as u32,
            closure,
            ret_reg: 0,
        });
        let res = self.run_until_depth(stop_depth, host);
        if !self.open_upvalues.is_empty() {
            self.close_upvalues(saved_reg_top);
        }
        if res.is_err() {
            let left = self.frames.iter().skip(stop_depth);
            self.left_frames
                .splice(0..0, left.map(|frame| (frame.func_id, frame.ip)));
        }
        self.frames.truncate(stop_depth);
        self.handlers.truncate(saved_handlers);
        self.loops.truncate(saved_loops);
        self.reg_top = saved_reg_top;
        res
    }

    fn run_until_depth(&mut self, stop_depth: usize, host: &mut dyn Host) -> Result<Value, KError> {
        loop {
            if let Some(done) = self.run_fast(stop_depth) {
                return Ok(done);
            }
            let func_id = self.frames.last().map_or(0, |f| f.func_id);
            if self.prepare(func_id) {
                continue;
            }
            // Stay here while the next instruction is a slow one too.
            let result = loop {
                let result = self.step(stop_depth, host);
                if matches!(result, Ok(None))
                    && let Some(own) = self.frames.last()
                    && self.fast.is_slow(own.func_id, own.ip as usize)
                {
                    continue;
                }
                break result;
            };
            match result {
                Ok(None) => {}
                Ok(Some(done)) => return Ok(done),
                Err(err) => {
                    let caught = err.kind != ErrorKind::Exit
                        && self
                            .handlers
                            .last()
                            .is_some_and(|top| top.frame_depth > stop_depth);
                    if !caught {
                        return Err(err);
                    }
                    self.recover(err)?;
                }
            }
        }
    }

    /// Translates a function for the fast loop. Returns whether it had to.
    fn prepare(&mut self, func_id: u32) -> bool {
        if self.fast.is_ready(func_id) {
            return false;
        }
        let words = fuse::fuse(
            &self.program.funcs[func_id as usize].code,
            &self.consts,
            &self.method_syms,
            self.fuel.is_some(),
            self.native.is_some(),
        );
        self.fast.add(func_id, &words)
    }

    /// Fills the inline cache of the two-word instruction at `at`.
    fn remember(&mut self, func_id: u32, at: usize, key: u32, found: u32) {
        if let Some(slot) = self.fast.word_mut(func_id, at + 1) {
            *slot = u64::from(key) | (u64::from(found) << 32);
        }
    }

    /// Leaves the current function. Gives `ret` back if the caller is outside
    /// this run of the interpreter, else stores it in the caller's register.
    fn leave(&mut self, ret: Value, stop_depth: usize) -> Option<Value> {
        let Some(frame) = self.frames.pop() else {
            return Some(ret);
        };
        if !self.open_upvalues.is_empty() {
            self.close_upvalues(frame.base as usize);
        }
        self.handlers.truncate(frame.handler_base as usize);
        self.loops.truncate(frame.loop_base as usize);
        match self.frames.last() {
            Some(caller) if self.frames.len() > stop_depth => {
                let base = caller.base as usize;
                self.reg_top = base + self.max_regs(caller.func_id);
                self.regs[base + usize::from(frame.ret_reg)] = ret;
                None
            }
            _ => {
                self.reg_top = frame.base as usize;
                Some(ret)
            }
        }
    }

    fn max_regs(&self, func_id: u32) -> usize {
        self.fast.max_regs(func_id)
    }

    /// Runs one instruction in full. This is the reference for what each
    /// instruction does; the fast loop only takes shortcuts through it.
    /// Returns the result once the frame at `stop_depth` has been left.
    #[inline(never)]
    fn step(&mut self, stop_depth: usize, host: &mut dyn Host) -> Result<Option<Value>, KError> {
        let top = self.frames.len() - 1;
        let CallFrame {
            func_id,
            ip,
            base,
            closure,
            ..
        } = self.frames[top];
        let (at, base) = (ip as usize, base as usize);
        let func = &self.program.funcs[func_id as usize];
        let Some(&word) = func.code.get(at) else {
            return Ok(self.leave(Value::None, stop_depth));
        };
        let line = func.line_at(at);
        let Some(op) = Op::from_u8(op_of(word)) else {
            return Err(KError::runtime("Invalid bytecode instruction", line));
        };
        let aux = if op.has_aux() { func.code[at + 1] } else { 0 };
        self.frames[top].ip = ip + if op.has_aux() { 2 } else { 1 };

        let a = base + usize::from(a_of(word));
        let b = base + usize::from(b_of(word));
        let c = base + usize::from(c_of(word));
        let argc = usize::from(b_of(word));
        let slot = bx_of(word);
        let imm = Value::Int(i64::from(c_of(word)));

        'done: {
            let val = match op {
                Op::Nop => break 'done,
                Op::LoadK => self.consts[usize::from(slot)],
                Op::LoadG => {
                    let val = self.globals[usize::from(slot)];
                    if matches!(val, Value::Uninit) {
                        return Err(self.undefined_global_err(usize::from(slot), line));
                    }
                    val
                }
                Op::StoreG => {
                    self.store_slot(true, slot, base, self.regs[a], line)?;
                    break 'done;
                }
                Op::StoreConstG => {
                    let g = usize::from(slot);
                    if self.global_consts[g] || !matches!(self.globals[g], Value::Uninit) {
                        let name = &self.program.global_names[g];
                        return Err(KError::runtime(
                            format!("Constant '{name}' is already defined"),
                            line,
                        ));
                    }
                    self.global_consts[g] = true;
                    self.globals[g] = self.regs[a];
                    break 'done;
                }
                Op::Move => self.regs[b],
                Op::LoadNone => Value::None,
                Op::Add => self.exec_add(self.regs[b], self.regs[c], line)?,
                Op::AddIK => self.exec_add(self.regs[b], imm, line)?,
                Op::Sub | Op::Mul => self.exec_num(op, self.regs[b], self.regs[c], line)?,
                Op::SubIK => self.exec_num(op, self.regs[b], imm, line)?,
                Op::Div => self.exec_div(self.regs[b], self.regs[c], line)?,
                Op::Mod => self.exec_mod(self.regs[b], self.regs[c], line)?,
                Op::Pow => self.exec_pow(self.regs[b], self.regs[c], line)?,
                Op::In => self.exec_in(self.regs[b], self.regs[c], line)?,
                Op::Lt | Op::Gt | Op::LtEq | Op::GtEq => {
                    self.exec_cmp(op, self.regs[b], self.regs[c], line)?
                }
                Op::LtIK | Op::GtIK | Op::LeIK | Op::GeIK => {
                    self.exec_cmp(op, self.regs[b], imm, line)?
                }
                Op::Eq | Op::NotEq => {
                    let (x, y) = (self.regs[b], self.regs[c]);
                    let same = self.arena.values_equal(x, y, &self.intern, &self.shapes);
                    Value::Bool(same == (op == Op::Eq))
                }
                Op::IsNone => Value::Bool(matches!(self.regs[b], Value::None)),
                Op::IsNotNone => Value::Bool(!matches!(self.regs[b], Value::None)),
                Op::Not => Value::Bool(!self.arena.is_truthy(self.regs[b], &self.intern)),
                Op::Neg => match self.regs[b] {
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
                },
                Op::Jmp | Op::JmpIfFalse | Op::JmpIfTrue => {
                    let taken = op == Op::Jmp
                        || self.arena.is_truthy(self.regs[a], &self.intern)
                            == (op == Op::JmpIfTrue);
                    if taken {
                        if aux <= ip {
                            self.consume_fuel(line)?;
                        }
                        self.frames[top].ip = aux;
                    }
                    break 'done;
                }
                Op::JmpIfSet => {
                    if !matches!(self.regs[a], Value::Uninit) {
                        self.frames[top].ip = aux;
                    }
                    break 'done;
                }
                Op::CallPos => {
                    let callee = self.regs[a];
                    if let Some(native) = self.native.as_mut()
                        && self.fuel.is_none()
                        && let Value::Fn(id) = callee
                        && let Some(arg) = match (argc, self.regs[a + 1]) {
                            (0, _) => Some(None),
                            (1, Value::Int(n)) => Some(Some(n)),
                            _ => None,
                        }
                        && let depth = MAX_CALL_DEPTH.saturating_sub(self.frames.len())
                        && let Some(out) = native.call(id.0, arg, depth)
                    {
                        self.regs[c] = Value::Int(out);
                        return Ok(None);
                    }
                    self.call_pos(callee, a + 1, argc, c_of(word), base, line, host)?;
                    break 'done;
                }
                Op::CallMethod => {
                    self.exec_call_method(word, aux, func_id, base, at, line, host)?;
                    break 'done;
                }
                Op::Return => return Ok(self.leave(self.regs[a], stop_depth)),
                Op::GetField => self.get_field(func_id, at, aux, self.regs[b], line)?,
                Op::SetField => {
                    self.set_field(func_id, at, aux, self.regs[a], self.regs[b], line)?;
                    break 'done;
                }
                Op::GetIndex => self.get_index(self.regs[b], self.regs[c], line)?,
                Op::SetIndex => {
                    self.set_index(self.regs[a], self.regs[b], self.regs[c], line)?;
                    break 'done;
                }
                Op::BuildList => {
                    let items = self.regs[b..b + usize::from(c_of(word))].to_vec();
                    self.arena.alloc_list(items, line)?
                }
                Op::BuildMap => {
                    self.exec_build_map(func_id, at, b, usize::from(c_of(word)), line)?
                }
                Op::Concat => self.exec_concat(b, usize::from(c_of(word)), line)?,
                Op::LoadUpval => self
                    .upvalue(closure, argc)
                    .map_or(Value::None, |slot| *slot),
                Op::StoreUpval => {
                    let val = self.regs[a];
                    if let Some(slot) = self.upvalue(closure, argc) {
                        *slot = val;
                    }
                    break 'done;
                }
                Op::CloseUpvals => {
                    self.close_upvalues(a);
                    break 'done;
                }
                Op::StepIter | Op::StepRepeat => {
                    self.consume_fuel(line)?;
                    let Some(state) = self.loops.last_mut() else {
                        return Err(KError::runtime("Internal loop state error", line));
                    };
                    if state.next >= state.end {
                        self.loops.pop();
                        self.frames[top].ip = aux;
                        break 'done;
                    }
                    let val = state.item();
                    state.next += 1;
                    if op == Op::StepIter {
                        self.store_slot(a_of(word) != 0, slot, base, val, line)?;
                    }
                    break 'done;
                }
                Op::EnterRange => {
                    let bounds = match (self.regs[a], argc, self.regs[a + 1], self.regs[a + 2]) {
                        (Value::Builtin(RANGE), 1, Value::Int(end), _) => Some((0, end)),
                        (Value::Builtin(RANGE), 2, Value::Int(start), Value::Int(end)) => {
                            Some((start, end))
                        }
                        _ => None,
                    };
                    // Bad arguments and oversize ranges go to `range` for its error.
                    if let Some((next, end)) = bounds
                        && end.saturating_sub(next) <= 1_000_000
                    {
                        self.start_loop(LoopKind::Range, next, end, Vec::new());
                        self.frames[top].ip = aux;
                    }
                    break 'done;
                }
                Op::ListAppend => {
                    let item = self.regs[b];
                    if let Value::Obj(id) = self.regs[a]
                        && let Some(added) = self.arena.push_item(id, item)
                    {
                        self.arena.charge(added);
                    }
                    break 'done;
                }
                Op::MapSet => {
                    let val = self.regs[c];
                    if let Value::Obj(id) = self.regs[a] {
                        let sym = self.intern_key(self.regs[b], line)?;
                        if let Some(Obj::Map(map)) = self.arena.get_mut(id) {
                            map.insert(sym, val, &mut self.shapes);
                        }
                    }
                    break 'done;
                }
                Op::EnterIter => {
                    let items = self.collect_iter_items(self.regs[a], line)?;
                    self.start_loop(LoopKind::Items, 0, items.len() as i64, items);
                    break 'done;
                }
                Op::EnterRepeat => {
                    let n = match self.regs[a] {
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
                    self.start_loop(LoopKind::Repeat, 0, n, Vec::new());
                    break 'done;
                }
                Op::ExitLoop => {
                    self.loops.pop();
                    break 'done;
                }
                Op::PushHandler => {
                    self.handlers.push(ExceptionHandler {
                        frame_depth: self.frames.len(),
                        loop_depth: self.loops.len(),
                        catch_ip: aux,
                        is_global: a_of(word) == 1,
                        slot,
                    });
                    break 'done;
                }
                Op::PopHandler => {
                    self.handlers.pop();
                    break 'done;
                }
                Op::CallNamed => {
                    let callee = self.regs[a];
                    let meta_idx = usize::from(slot);
                    // Lent out for the call: copying the names each time is slow.
                    let meta = &mut self.program.funcs[func_id as usize].call_metas[meta_idx];
                    let names = std::mem::take(&mut meta.arg_names);
                    let start = a + 1;
                    let mut few = [Value::None; 8];
                    let many;
                    let args: &[Value] = if names.len() <= few.len() {
                        few[..names.len()].copy_from_slice(&self.regs[start..start + names.len()]);
                        &few[..names.len()]
                    } else {
                        many = self.regs[start..start + names.len()].to_vec();
                        &many
                    };
                    let res = self.call_named(callee, &names, args, aux as u8, base, line, host);
                    self.program.funcs[func_id as usize].call_metas[meta_idx].arg_names = names;
                    res?;
                    break 'done;
                }
                Op::DefineModel => {
                    let meta =
                        self.program.funcs[func_id as usize].model_metas[aux as usize].clone();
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
                    self.store_slot(a_of(word) == 1, slot, base, model, line)?;
                    break 'done;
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
                        _ => {
                            return Err(KError::runtime(
                                format!("Unknown module '{joined}'"),
                                line,
                            ));
                        }
                    };
                    self.store_slot(a_of(word) == 1, slot, base, module, line)?;
                    break 'done;
                }
                Op::ImportFile => {
                    let spec = self.const_str(aux as usize).to_string();
                    let exported = self.import_file(&spec, host, line)?;
                    self.store_slot(a_of(word) == 1, slot, base, exported, line)?;
                    break 'done;
                }
                Op::Closure => {
                    let descs = self.program.funcs[aux as usize].upvalues.clone();
                    let mut uvs = Vec::with_capacity(descs.len());
                    for uv in descs {
                        if uv.is_local {
                            uvs.push(self.capture_upvalue(base + usize::from(uv.index), line)?);
                        } else {
                            let Some(cid) = closure else {
                                return Err(KError::runtime("Missing closure context", line));
                            };
                            let Some(Obj::Closure { upvalues, .. }) = self.arena.get(cid) else {
                                return Err(KError::runtime("Invalid closure object", line));
                            };
                            let captured = upvalues
                                .get(usize::from(uv.index))
                                .copied()
                                .ok_or_else(|| {
                                    KError::runtime("Upvalue index out of bounds", line)
                                })?;
                            uvs.push(captured);
                        }
                    }
                    self.arena.alloc_closure(aux, uvs, line)?
                }
                Op::Print => {
                    let val = self.regs[a];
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
                    break 'done;
                }
                Op::Show => {
                    let val = self.regs[a];
                    let elapsed = host.elapsed_ms();
                    let out = format!(
                        "[{elapsed:.3}ms] [line:{line}] [depth:{top}] [{}] {}\n",
                        self.arena.type_name(val),
                        self.arena.display_debug(val, &self.intern, &self.shapes)
                    );
                    host.write_out(&out);
                    break 'done;
                }
                Op::Raise => {
                    let text = self
                        .arena
                        .display_raw(self.regs[a], &self.intern, &self.shapes);
                    // A caught message reads "[line:N] message".
                    let original = (b_of(word) == 1)
                        .then(|| text.strip_prefix("[line:")?.split_once("] "))
                        .flatten()
                        .and_then(|(n, msg)| Some((n.parse::<usize>().ok()?, msg)));
                    return Err(match original {
                        Some((at, msg)) => KError::runtime(msg.to_string(), at),
                        None => KError::runtime(text, line),
                    });
                }
                Op::Assert => {
                    if self.arena.is_truthy(self.regs[a], &self.intern) {
                        break 'done;
                    }
                    let msg = if c_of(word) == 1 {
                        self.arena
                            .display_raw(self.regs[b], &self.intern, &self.shapes)
                    } else {
                        "Assertion failed".to_string()
                    };
                    return Err(KError::runtime(msg, line));
                }
            };
            self.regs[a] = val;
        }
        if self.arena.should_collect() {
            self.collect_garbage()?;
        }
        Ok(None)
    }

    fn push_fn_frame(
        &mut self,
        target_id: u32,
        closure: Option<ObjId>,
        arg_start: usize,
        argc: usize,
        ret_reg: u8,
        line: usize,
    ) -> Result<(), KError> {
        if self.frames.len() >= MAX_CALL_DEPTH {
            return Err(KError::runtime(
                format!("Maximum call depth ({MAX_CALL_DEPTH}) exceeded"),
                line,
            ));
        }
        self.consume_fuel(line)?;
        // The callee's registers start at its first argument (see `run_fast`).
        let new_base = arg_start;
        let callee_max = self.max_regs(target_id);
        let param_len = self.program.funcs[target_id as usize].params.len();
        if argc > param_len {
            let name = &self.program.funcs[target_id as usize].name;
            return Err(KError::runtime(
                format!("Too many arguments for function '{name}'"),
                line,
            ));
        }
        self.ensure_regs(new_base + callee_max, line)?;
        self.regs[new_base + argc..new_base + callee_max].fill(Value::None);
        let target = &self.program.funcs[target_id as usize];
        for (idx, param) in target.params.iter().enumerate().skip(argc) {
            if !param.has_default {
                return Err(KError::runtime(
                    format!(
                        "Missing required argument '{}' for '{}'",
                        param.name, target.name
                    ),
                    line,
                ));
            }
            self.regs[new_base + idx] = Value::Uninit;
        }
        self.enter(target_id, closure, new_base, ret_reg);
        Ok(())
    }

    fn start_loop(&mut self, kind: LoopKind, next: i64, end: i64, items: Vec<Value>) {
        self.loops.push(Loop {
            kind,
            next,
            end,
            items,
        });
    }

    /// Where the registers of a function called from the current one start.
    fn next_base(&self) -> usize {
        self.frames
            .last()
            .map_or(0, |f| f.base as usize + self.max_regs(f.func_id))
    }

    fn enter(&mut self, func_id: u32, closure: Option<ObjId>, base: usize, ret_reg: u8) {
        self.reg_top = base + self.max_regs(func_id);
        self.frames.push(CallFrame {
            func_id,
            ip: 0,
            base: base as u32,
            handler_base: self.handlers.len() as u32,
            loop_base: self.loops.len() as u32,
            closure,
            ret_reg,
        });
    }

    /// A map literal. The word at `at` remembers the shape made there last, so
    /// a literal with the same keys as before needs no lookups.
    fn exec_build_map(
        &mut self,
        func_id: u32,
        at: usize,
        start: usize,
        count: usize,
        line: usize,
    ) -> Result<Value, KError> {
        let word = self.fast.word_mut(func_id, at).map_or(0, |word| *word);
        let shape = ShapeId((word >> 32) as u32);
        let keys = self.shapes.keys_of(shape);
        let pairs = self.regs[start..start + count * 2]
            .as_chunks::<2>()
            .0
            .iter();
        let known = keys.len() == count
            && keys
                .iter()
                .zip(pairs.clone())
                .all(|(key, pair)| matches!(pair[0], Value::Sym(sym) if sym == *key));
        if known {
            let slots = pairs.map(|pair| pair[1]).collect();
            return self.arena.alloc_map(MapRepr::Shaped { shape, slots }, line);
        }
        let mut map = MapRepr::Shaped {
            shape: ShapeId(0),
            slots: Vec::with_capacity(count.min(crate::shape::MAX_SHAPE_FIELDS)),
        };
        for pair in (start..start + count * 2).step_by(2) {
            let sym = self.intern_key(self.regs[pair], line)?;
            map.insert(sym, self.regs[pair + 1], &mut self.shapes);
        }
        if let MapRepr::Shaped { shape, .. } = &map
            && let Some(word) = self.fast.word_mut(func_id, at)
        {
            *word = u64::from(*word as u32) | (u64::from(shape.0) << 32);
        }
        self.arena.alloc_map(map, line)
    }

    #[inline]
    fn exec_concat(&mut self, start: usize, count: usize, line: usize) -> Result<Value, KError> {
        let mut buf = [0u8; INLINE_TEXT_MAX];
        let mut pos = 0usize;
        let mut overflow_at = count;
        for idx in 0..count {
            let v = self.regs[start + idx];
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
            return self.arena.alloc_inline_bytes(&buf[..pos], line);
        }
        let mut out = String::with_capacity(pos + (count - overflow_at) * 8);
        if let Ok(prefix) = std::str::from_utf8(&buf[..pos]) {
            out.push_str(prefix);
        }
        for idx in overflow_at..count {
            let v = self.regs[start + idx];
            if let Some(s) = self.arena.str_of(v, &self.intern) {
                out.push_str(s);
            } else if let Value::Int(n) = v {
                out.push_str(itoa(n, &mut [0; 20]));
            } else {
                out.push_str(&self.arena.display_raw(v, &self.intern, &self.shapes));
            }
        }
        self.arena.alloc_text(out, line)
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

    fn upvalue(&mut self, closure: Option<ObjId>, idx: usize) -> Option<&mut Value> {
        let Obj::Closure { upvalues, .. } = self.arena.get(closure?)? else {
            return None;
        };
        let cell = *upvalues.get(idx)?;
        match self.arena.get_mut(cell)? {
            Obj::Upvalue(UpvalueState::Closed(val)) => Some(val),
            Obj::Upvalue(UpvalueState::Open(at)) => self.regs.get_mut(*at),
            _ => None,
        }
    }

    #[cold]
    #[inline(never)]
    fn fail_with_trace(&mut self, err: KError) -> KError {
        self.last_trace.clear();
        if err.kind == ErrorKind::Exit {
            self.left_frames.clear();
            self.frames.clear();
            self.loops.clear();
            self.handlers.clear();
            self.open_upvalues.clear();
            self.pinned_roots.clear();
            self.reg_top = 0;
            return err;
        }
        let own = self.frames.iter().map(|frame| (frame.func_id, frame.ip));
        for (id, ip) in own.chain(self.left_frames.iter().copied()) {
            let func = &self.program.funcs[id as usize];
            let prev_ip = ip.saturating_sub(1) as usize;
            self.last_trace
                .push((func.name.clone(), func.line_at(prev_ip)));
        }
        self.left_frames.clear();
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
    fn undefined_global_err(&self, g: usize, line: usize) -> KError {
        let name = &self.program.global_names[g];
        let hint = suggest_name(name, &self.program.global_names, &self.globals);
        let msg = match hint {
            Some(s) => format!("Undefined variable '{name}' (Did you mean '{s}'?)"),
            None => format!("Undefined variable '{name}'"),
        };
        KError::runtime(msg, line)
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
        // The fast loop borrows a whole window, whatever the function uses.
        if needed + WINDOW > self.regs.len() {
            self.regs
                .resize((needed + WINDOW).max(self.regs.len() * 2), Value::None);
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
        for state in &self.loops {
            roots.extend_from_slice(&state.items);
        }
        let freed_model = self.arena.collect(roots.iter().copied());
        self.gc_roots = roots;
        self.last_key = NO_KEY;
        if freed_model {
            // Inline caches name models by object number, which may be reused.
            self.fast.reset();
        }
        if self.arena.over_limit(self.intern.bytes()) {
            let line = self.frames.last().map_or(0, |f| {
                self.program.funcs[f.func_id as usize].line_at(f.ip.saturating_sub(1) as usize)
            });
            return Err(self.arena.out_of_memory(line));
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn recover(&mut self, err: KError) -> Result<(), KError> {
        let Some(handler) = self.handlers.pop() else {
            return Err(err);
        };
        self.left_frames.clear();
        if !self.open_upvalues.is_empty() && handler.frame_depth < self.frames.len() {
            let unwind_base = self.frames[handler.frame_depth].base as usize;
            self.close_upvalues(unwind_base);
        }
        self.frames.truncate(handler.frame_depth);
        self.loops.truncate(handler.loop_depth);
        let Some(frame) = self.frames.last_mut() else {
            return Err(err);
        };
        let fmax = usize::from(self.program.funcs[frame.func_id as usize].max_regs);
        let base = frame.base as usize;
        self.reg_top = base + fmax;
        frame.ip = handler.catch_ip;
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

    #[allow(clippy::too_many_arguments)]
    fn call_pos(
        &mut self,
        callee: Value,
        arg_start: usize,
        argc: usize,
        dst_reg: u8,
        base: usize,
        line: usize,
        host: &mut dyn Host,
    ) -> Result<(), KError> {
        let result = match callee {
            Value::Fn(id) => {
                return self.push_fn_frame(id.0, None, arg_start, argc, dst_reg, line);
            }
            Value::Builtin(id) => {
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
                call_builtin(id, args, &mut ctx, line)?
            }
            Value::Obj(obj_id) => match self.arena.get(obj_id) {
                Some(&Obj::Closure { func_id, .. }) => {
                    let closure = Some(obj_id);
                    return self.push_fn_frame(func_id, closure, arg_start, argc, dst_reg, line);
                }
                Some(Obj::Model(_)) => self.instantiate_model_pos(obj_id, arg_start, argc, line)?,
                _ => return Err(self.not_callable_err(callee, line)),
            },
            other => return Err(self.not_callable_err(other, line)),
        };
        self.regs[base + usize::from(dst_reg)] = result;
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn not_callable_err(&self, val: Value, line: usize) -> KError {
        let kind = self.arena.type_name(val);
        KError::runtime(format!("Value of type {kind} is not callable"), line)
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn call_named(
        &mut self,
        callee: Value,
        arg_names: &[Option<String>],
        args: &[Value],
        dst_reg: u8,
        base: usize,
        line: usize,
        host: &mut dyn Host,
    ) -> Result<(), KError> {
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
            let new_base = self.next_base();
            let callee_max = self.max_regs(target_id);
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
            self.enter(target_id, closure, new_base, dst_reg);
            return Ok(());
        }

        match callee {
            Value::Obj(model_id) => {
                let Some(def) = self.arena.shared_model_def(model_id) else {
                    return Err(self.not_callable_err(callee, line));
                };
                let inst = self.instantiate_model(model_id, &def, arg_names, args, line)?;
                self.regs[base + usize::from(dst_reg)] = inst;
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
                self.regs[base + usize::from(dst_reg)] = res;
                Ok(())
            }
            other => Err(self.not_callable_err(other, line)),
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
        at: usize,
        line: usize,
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
            at,
            line,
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
        if let Some(val) = self.dispatch_method(obj, &method, args, c as u8, line, host)? {
            self.regs[base + c] = val;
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
        at: usize,
        line: usize,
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
            // A method may share its name with a built-in one, so the place gets
            // the general opcode back.
            if self.fuel.is_none()
                && let Some(word) = self.fast.word_mut(func_id, at)
            {
                *word = (*word & !0xff) | u64::from(Op::CallMethod as u8);
            }
            self.remember(func_id, at, model_id.0, fid);
            // `self` and the arguments already sit in consecutive registers.
            self.push_fn_frame(fid, None, obj_reg, argc + 1, dst_reg, line)?;
            return Ok(true);
        }
        let syms = self.method_syms;
        let first = obj_reg + 1;
        // Text tests return a bool, so the receiver never needs copying.
        if argc == 1
            && (name_sym == syms.contains
                || name_sym == syms.starts_with
                || name_sym == syms.ends_with)
            && let Some(hay) = self.arena.bytes_of(self.regs[obj_reg], &self.intern)
            && let Some(needle) = self.arena.bytes_of(self.regs[first], &self.intern)
        {
            self.regs[dst] = Value::Bool(text_test(name_sym, &syms, hay, needle));
            return Ok(true);
        }
        match self.regs[obj_reg] {
            Value::Module(MOD_MATH) => {
                let name = self.intern.get(name_sym);
                let val = call_math(name, &self.regs[first..first + argc], &self.arena, line)?;
                self.regs[dst] = val;
                Ok(true)
            }
            Value::Obj(id) => match self.arena.get(id) {
                Some(Obj::List(_))
                    if (name_sym == syms.filter || name_sym == syms.map) && argc == 1 =>
                {
                    let cb = self.regs[first];
                    let res =
                        self.list_higher_order(id, cb, name_sym == syms.filter, host, line)?;
                    self.regs[dst] = res;
                    Ok(true)
                }
                Some(Obj::List(_)) if name_sym == syms.join && argc == 1 => {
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
                    let key = self.regs[first];
                    if !matches!(key, Value::Sym(_))
                        && self.arena.str_of(key, &self.intern).is_none()
                    {
                        return Ok(false);
                    }
                    let sym = key_sym(key, &self.arena, &self.intern, &mut self.last_key);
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
        line: usize,
        host: &mut dyn Host,
    ) -> Result<Option<Value>, KError> {
        if matches!(method, "len" | "slice") && self.arena.str_of(obj, &self.intern).is_some() {
            let val = self.text_len_or_slice(obj, method, args, line)?;
            return Ok(Some(val));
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
            return Ok(Some(call_text_method(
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
            return Ok(Some(call_text_method(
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
            return Ok(Some(res?));
        }

        if let Value::Obj(id) = obj {
            match self.arena.get(id) {
                Some(Obj::List(_)) => {
                    if method == "map" || method == "filter" {
                        expect_argc(method, 1, args.len(), line)?;
                        return Ok(Some(self.list_higher_order(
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
                    return Ok(Some(call_list_method(id, method, args, &mut ctx, line)?));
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
                            let base = self.frames.last().map_or(0, |f| f.base as usize);
                            let depth = self.frames.len();
                            let names = vec![None; args.len()];
                            self.call_named(callee, &names, args, dst_reg, base, line, host)?;
                            let done = self.frames.len() == depth;
                            return Ok(done.then(|| self.regs[base + usize::from(dst_reg)]));
                        }
                    }
                    let mut ctx = RtCtx {
                        arena: &mut self.arena,
                        intern: &mut self.intern,
                        shapes: &mut self.shapes,
                        host,
                        rng_state: &mut self.rng_state,
                    };
                    return Ok(Some(call_map_method(id, method, args, &mut ctx, line)?));
                }
                Some(Obj::Instance(_)) => {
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
            return Ok(Some(Value::None));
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
        Ok(Some(val))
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

    fn get_field(
        &mut self,
        func_id: u32,
        at: usize,
        aux: u32,
        obj: Value,
        line: usize,
    ) -> Result<Value, KError> {
        let name_idx = usize::from(aux as u16);
        let sym = self.name_sym(name_idx);
        match obj {
            Value::Obj(id) => match self.arena.get(id) {
                Some(Obj::Map(map)) => {
                    if let MapRepr::Shaped { shape, slots } = map
                        && let Some(off) = self.shapes.field_offset(*shape, sym)
                        && let Some(&val) = slots.get(usize::from(off))
                    {
                        self.remember(func_id, at, shape.0, u32::from(off));
                        return Ok(val);
                    }
                    if let Some(val) = map.get(sym, &self.shapes) {
                        return Ok(val);
                    }
                    let name = self.const_str(name_idx);
                    return Err(KError::runtime(format!("Map has no key '{name}'"), line));
                }
                Some(Obj::Instance(inst)) => {
                    if let Some(pos) = self.arena.instance_field_index(id, sym)
                        && let Some(&val) = inst.fields.get(pos)
                    {
                        self.remember(func_id, at, MODEL_TAG_BIT | inst.model_id.0, pos as u32);
                        return Ok(val);
                    }
                    return Err(self.no_field_err(id, name_idx, line));
                }
                _ => {}
            },
            Value::Module(MOD_MATH) => match self.const_str(name_idx) {
                "PI" => return Ok(Value::Float(std::f64::consts::PI)),
                "E" => return Ok(Value::Float(std::f64::consts::E)),
                name => {
                    return Err(KError::runtime(
                        format!("math has no member '{name}'"),
                        line,
                    ));
                }
            },
            _ => {}
        }
        Err(self.field_err("read", name_idx, obj, line))
    }

    fn set_field(
        &mut self,
        func_id: u32,
        at: usize,
        aux: u32,
        obj: Value,
        val: Value,
        line: usize,
    ) -> Result<(), KError> {
        let name_idx = usize::from(aux as u16);
        let sym = self.name_sym(name_idx);
        if let Value::Obj(id) = obj {
            let pos = self.arena.instance_field_index(id, sym);
            match self.arena.get_mut(id) {
                Some(Obj::Map(map)) => {
                    map.insert(sym, val, &mut self.shapes);
                    if let MapRepr::Shaped { shape, .. } = map
                        && let Some(off) = self.shapes.field_offset(*shape, sym)
                    {
                        let key = shape.0;
                        self.remember(func_id, at, key, u32::from(off));
                    }
                    return Ok(());
                }
                Some(Obj::Instance(inst)) => {
                    let Some(pos) = pos else {
                        return Err(self.no_field_err(id, name_idx, line));
                    };
                    let key = MODEL_TAG_BIT | inst.model_id.0;
                    inst.fields[pos] = val;
                    self.remember(func_id, at, key, pos as u32);
                    return Ok(());
                }
                _ => {}
            }
        }
        Err(self.field_err("set", name_idx, obj, line))
    }

    /// The symbol of a name constant. All text constants are interned on load.
    fn name_sym(&self, idx: usize) -> SymId {
        match self.consts.get(idx) {
            Some(&Value::Sym(sym)) => sym,
            _ => SymId(0),
        }
    }

    #[cold]
    #[inline(never)]
    fn no_field_err(&self, id: ObjId, name_idx: usize, line: usize) -> KError {
        let model = self.arena.instance_model_name(id, &self.intern);
        let name = self.const_str(name_idx);
        KError::runtime(format!("Model '{model}' has no field '{name}'"), line)
    }

    #[cold]
    #[inline(never)]
    fn field_err(&self, verb: &str, name_idx: usize, obj: Value, line: usize) -> KError {
        let (name, kind) = (self.const_str(name_idx), self.arena.type_name(obj));
        KError::runtime(format!("Cannot {verb} field '{name}' on {kind}"), line)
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
                    if self.arena.str_of(idx, &self.intern).is_none() {
                        return Err(KError::runtime(
                            format!("Cannot index map with {}", self.arena.type_name(idx)),
                            line,
                        ));
                    }
                    let sym = key_sym(idx, &self.arena, &self.intern, &mut self.last_key);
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
                    Value::Obj(kid) if kid.0 == self.last_key.0 => self.last_key.1,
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
                            self.last_key = (kid.0, sym);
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

    #[inline(never)]
    fn exec_add(&mut self, a: Value, b: Value, line: usize) -> Result<Value, KError> {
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
        if let (Value::Int(x), Value::Int(y)) = (a, b) {
            return x
                .checked_add(y)
                .map(Value::Int)
                .ok_or_else(|| KError::runtime("Integer overflow in addition", line));
        }
        if let Some((x, y)) = floats(a, b) {
            return Ok(Value::Float(x + y));
        }
        Err(self.operand_err("Cannot apply '+' to", a, b, line))
    }

    #[cold]
    #[inline(never)]
    fn operand_err(&self, what: &str, a: Value, b: Value, line: usize) -> KError {
        let (a, b) = (self.arena.type_name(a), self.arena.type_name(b));
        KError::runtime(format!("{what} {a} and {b}"), line)
    }

    /// Subtraction and multiplication.
    fn exec_num(&self, op: Op, a: Value, b: Value, line: usize) -> Result<Value, KError> {
        let times = op == Op::Mul;
        let name = if times {
            "multiplication"
        } else {
            "subtraction"
        };
        if let (Value::Int(x), Value::Int(y)) = (a, b) {
            let val = if times {
                x.checked_mul(y)
            } else {
                x.checked_sub(y)
            };
            return val
                .map(Value::Int)
                .ok_or_else(|| KError::runtime(format!("Integer overflow in {name}"), line));
        }
        if let Some((x, y)) = floats(a, b) {
            return Ok(Value::Float(if times { x * y } else { x - y }));
        }
        Err(self.operand_err(&format!("Cannot apply {name} to"), a, b, line))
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

    fn exec_cmp(&self, op: Op, a: Value, b: Value, line: usize) -> Result<Value, KError> {
        let order = if let (Value::Int(x), Value::Int(y)) = (a, b) {
            Some(x.cmp(&y))
        } else if let Some((x, y)) = floats(a, b) {
            x.partial_cmp(&y)
        } else if let (Some(x), Some(y)) = (
            self.arena.bytes_of(a, &self.intern),
            self.arena.bytes_of(b, &self.intern),
        ) {
            Some(x.cmp(y))
        } else {
            return Err(self.operand_err("Cannot compare", a, b, line));
        };
        // Nothing holds between a number and "not a number".
        let hit = order.is_some_and(|order| match op {
            Op::Lt | Op::LtIK => order.is_lt(),
            Op::Gt | Op::GtIK => order.is_gt(),
            Op::LtEq | Op::LeIK => order.is_le(),
            _ => order.is_ge(),
        });
        Ok(Value::Bool(hit))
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

#[inline(never)]
/// `hay.contains(needle)`, or `starts_with` or `ends_with`, as `name` says.
fn text_test(name: SymId, syms: &MethodSyms, hay: &[u8], needle: &[u8]) -> bool {
    if name == syms.contains {
        bytes_contains(hay, needle)
    } else if name == syms.starts_with {
        hay.starts_with(needle)
    } else {
        hay.ends_with(needle)
    }
}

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

/// The symbol of a map key, if it is text that is already interned. Computed
/// text is often used twice in a row, so the last one is kept in `last`.
#[inline(always)]
fn key_sym(key: Value, arena: &Arena, intern: &Interner, last: &mut (u32, SymId)) -> Option<SymId> {
    match key {
        Value::Sym(sym) => Some(sym),
        Value::Obj(id) if id.0 == last.0 => Some(last.1),
        Value::Obj(id) => find_key(id, arena, intern, last),
        _ => None,
    }
}

#[inline(never)]
fn find_key(id: ObjId, arena: &Arena, intern: &Interner, last: &mut (u32, SymId)) -> Option<SymId> {
    let bytes = arena.bytes_of(Value::Obj(id), intern)?;
    let sym = intern.lookup_bytes(bytes)?;
    *last = (id.0, sym);
    Some(sym)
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
#[inline(always)]
fn floats(x: Value, y: Value) -> Option<(f64, f64)> {
    match (x, y) {
        (Value::Float(p), Value::Float(q)) => Some((p, q)),
        (Value::Int(p), Value::Float(q)) => Some((p as f64, q)),
        (Value::Float(p), Value::Int(q)) => Some((p, q as f64)),
        _ => None,
    }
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
