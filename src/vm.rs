use crate::Host;
use crate::arena::{Arena, GcStats};
use crate::error::KError;
use crate::intern::{Interner, SymId};
use crate::regcode::{ConstVal, Op, Program, a_of, b_of, bx_of, c_of, op_of};
use crate::stdlib::{
    RtCtx, as_float, call_builtin, call_dom, call_fs, call_json, call_list_method, call_map_method,
    call_math, call_random, call_sys, call_text_method, resolve_index,
};
use crate::value::{
    BUILTIN_NAMES, FuncId, Instance, MOD_DOM, MOD_FS, MOD_JSON, MOD_MATH, MOD_RANDOM, MOD_SYS,
    ModelDef, Obj, ObjId, OrderedMap, Value, builtin_name,
};

const MAX_CALL_DEPTH: usize = 256;
const MAX_STACK_REGS: usize = 32_768;
const DEFAULT_RNG_SEED: u64 = 0x9e37_79b9_7f4a_7c15;

#[derive(Clone, Copy)]
struct CallFrame {
    func_id: u32,
    ip: usize,
    base: usize,
    ret_reg: u8,
    handler_base: usize,
    loop_base: usize,
}

enum LoopState {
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

pub struct Vm {
    program: Program,
    arena: Arena,
    intern: Interner,
    consts: Vec<Value>,
    globals: Vec<Value>,
    global_consts: Vec<bool>,
    regs: Vec<Value>,
    reg_top: usize,
    frames: Vec<CallFrame>,
    loops: Vec<LoopState>,
    handlers: Vec<ExceptionHandler>,
    last_trace: Vec<(String, usize)>,
    fuel: Option<u64>,
    rng_state: u64,
}

impl Vm {
    pub fn new(program: Program) -> Self {
        let mut vm = Self {
            program,
            arena: Arena::new(),
            intern: Interner::new(),
            consts: Vec::new(),
            globals: Vec::new(),
            global_consts: Vec::new(),
            regs: vec![Value::None; 1024],
            reg_top: 0,
            frames: Vec::with_capacity(64),
            loops: Vec::with_capacity(32),
            handlers: Vec::with_capacity(16),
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

    pub fn program_mut(&mut self) -> &mut Program {
        &mut self.program
    }

    pub fn gc_stats(&self) -> GcStats {
        self.arena.stats()
    }

    pub fn format_value(&self, val: Value) -> String {
        self.arena.display_debug(val, &self.intern)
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
        for (name, line) in self.last_trace.iter().rev() {
            out.push_str(&format!("  in {name} (line {line})\n"));
        }
        out
    }

    pub fn user_vars(&self) -> Vec<(String, String)> {
        let mut entries = Vec::new();
        for (idx, name) in self.program.global_names.iter().enumerate() {
            if BUILTIN_NAMES.contains(&name.as_str()) {
                continue;
            }
            if let Some(&val) = self.globals.get(idx)
                && !matches!(val, Value::Uninit)
            {
                entries.push((name.clone(), self.arena.display_debug(val, &self.intern)));
            }
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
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
        Ok(())
    }

    pub fn run_func(&mut self, func_id: u32, host: &mut dyn Host) -> Result<Value, KError> {
        self.sync_tables(0)?;
        self.frames.clear();
        self.loops.clear();
        self.handlers.clear();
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
        });

        while let Some(cur) = self.frames.last().copied() {
            if self.arena.should_collect() {
                self.collect_garbage();
            }
            let func = &self.program.funcs[cur.func_id as usize];
            if cur.ip >= func.code.len() {
                self.frames.pop();
                self.loops.truncate(cur.loop_base);
                self.handlers.truncate(cur.handler_base);
                if let Some(caller) = self.frames.last() {
                    let cmax = usize::from(self.program.funcs[caller.func_id as usize].max_regs);
                    self.reg_top = caller.base + cmax;
                    self.regs[caller.base + usize::from(cur.ret_reg)] = Value::None;
                } else {
                    return Ok(Value::None);
                }
                continue;
            }
            let word = func.code[cur.ip];
            let Some(op) = Op::from_u8(op_of(word)) else {
                let err = KError::runtime("Invalid bytecode instruction", func.line_at(cur.ip));
                return Err(self.fail_with_trace(err));
            };
            let aux = if op.has_aux() {
                func.code[cur.ip + 1]
            } else {
                0
            };
            let step = if op.has_aux() { 2 } else { 1 };
            let inst_ip = cur.ip;
            if let Some(top) = self.frames.last_mut() {
                top.ip += step;
            }

            let res = self.exec_op(op, word, aux, cur.func_id, cur.base, inst_ip, host);
            match res {
                Ok(Some(ret_val)) => return Ok(ret_val),
                Ok(None) => {}
                Err(err) => {
                    if let Err(fatal) = self.recover(err) {
                        return Err(self.fail_with_trace(fatal));
                    }
                }
            }
        }
        Ok(Value::None)
    }

    fn fail_with_trace(&mut self, err: KError) -> KError {
        self.last_trace.clear();
        for frame in &self.frames {
            let func = &self.program.funcs[frame.func_id as usize];
            let prev_ip = frame.ip.saturating_sub(1);
            self.last_trace
                .push((func.name.clone(), func.line_at(prev_ip)));
        }
        self.frames.clear();
        self.loops.clear();
        self.handlers.clear();
        self.reg_top = 0;
        err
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

    fn collect_garbage(&mut self) {
        let mut roots =
            Vec::with_capacity(self.consts.len() + self.globals.len() + self.reg_top + 16);
        roots.extend_from_slice(&self.consts);
        roots.extend_from_slice(&self.globals);
        roots.extend_from_slice(&self.regs[..self.reg_top]);
        for loop_state in &self.loops {
            if let LoopState::Iter { items, .. } = loop_state {
                roots.extend_from_slice(items);
            }
        }
        self.arena.collect(roots);
    }

    fn recover(&mut self, err: KError) -> Result<(), KError> {
        let Some(handler) = self.handlers.pop() else {
            return Err(err);
        };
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

    #[allow(clippy::too_many_arguments)]
    fn exec_op(
        &mut self,
        op: Op,
        word: u32,
        aux: u32,
        func_id: u32,
        base: usize,
        ip: usize,
        host: &mut dyn Host,
    ) -> Result<Option<Value>, KError> {
        let a = usize::from(a_of(word));
        let b = usize::from(b_of(word));
        let c = usize::from(c_of(word));

        match op {
            Op::Nop => {}
            Op::LoadK => {
                self.regs[base + a] = self.consts[usize::from(bx_of(word))];
            }
            Op::LoadG => {
                let g = usize::from(bx_of(word));
                let val = self.globals[g];
                if matches!(val, Value::Uninit) {
                    let line = self.line_of(func_id, ip);
                    let name = self.program.global_names[g].clone();
                    let hint = suggest_name(&name, &self.program.global_names, &self.globals);
                    let msg = match hint {
                        Some(s) => format!("Undefined variable '{name}' (Did you mean '{s}'?)"),
                        None => format!("Undefined variable '{name}'"),
                    };
                    return Err(KError::runtime(msg, line));
                }
                self.regs[base + a] = val;
            }
            Op::StoreG => {
                let g = bx_of(word);
                let val = self.regs[base + a];
                let line = if self.global_consts[usize::from(g)] {
                    self.line_of(func_id, ip)
                } else {
                    0
                };
                self.store_slot(true, g, base, val, line)?;
            }
            Op::StoreConstG => {
                let g = usize::from(bx_of(word));
                let line = self.line_of(func_id, ip);
                if self.global_consts[g] || !matches!(self.globals[g], Value::Uninit) {
                    let name = &self.program.global_names[g];
                    return Err(KError::runtime(
                        format!("Constant '{name}' is already defined"),
                        line,
                    ));
                }
                self.global_consts[g] = true;
                self.globals[g] = self.regs[base + a];
            }
            Op::Move => {
                self.regs[base + a] = self.regs[base + b];
            }
            Op::LoadNone => {
                self.regs[base + a] = Value::None;
            }
            Op::BuildList => {
                let start = base + b;
                let items = self.regs[start..start + c].to_vec();
                let line = self.line_of(func_id, ip);
                self.regs[base + a] = self.arena.alloc_list(items, line)?;
            }
            Op::ListAppend => {
                let item = self.regs[base + b];
                if let Value::Obj(id) = self.regs[base + a]
                    && let Some(Obj::List(list)) = self.arena.get_mut(id)
                {
                    list.push(item);
                }
            }
            Op::BuildMap => {
                let line = self.line_of(func_id, ip);
                let mut map = OrderedMap::new();
                for pair_idx in 0..c {
                    let k = self.regs[base + b + pair_idx * 2];
                    let v = self.regs[base + b + pair_idx * 2 + 1];
                    let sym = self.intern_key(k, line)?;
                    map.insert(sym, v);
                }
                self.regs[base + a] = self.arena.alloc_map(map, line)?;
            }
            Op::MapSet => {
                let k = self.regs[base + b];
                let v = self.regs[base + c];
                let line = self.line_of(func_id, ip);
                if let Value::Obj(id) = self.regs[base + a] {
                    let sym = self.intern_key(k, line)?;
                    if let Some(Obj::Map(map)) = self.arena.get_mut(id) {
                        map.insert(sym, v);
                    }
                }
            }
            Op::Concat => {
                let line = self.line_of(func_id, ip);
                let mut out = String::new();
                for idx in 0..c {
                    let v = self.regs[base + b + idx];
                    out.push_str(&self.arena.display_raw(v, &self.intern));
                }
                self.regs[base + a] = self.arena.alloc_text(out, line)?;
            }
            Op::GetField => {
                let line = self.line_of(func_id, ip);
                let obj = self.regs[base + b];
                let name = self.const_str(aux as usize).to_string();
                self.regs[base + a] = self.get_field(obj, &name, line)?;
            }
            Op::SetField => {
                let line = self.line_of(func_id, ip);
                let obj = self.regs[base + a];
                let val = self.regs[base + b];
                let name = self.const_str(aux as usize).to_string();
                self.set_field(obj, &name, val, line)?;
            }
            Op::GetIndex => {
                let line = self.line_of(func_id, ip);
                let obj = self.regs[base + b];
                let idx = self.regs[base + c];
                self.regs[base + a] = self.get_index(obj, idx, line)?;
            }
            Op::SetIndex => {
                let line = self.line_of(func_id, ip);
                let obj = self.regs[base + a];
                let idx = self.regs[base + b];
                let val = self.regs[base + c];
                self.set_index(obj, idx, val, line)?;
            }
            Op::Neg => {
                let line = self.line_of(func_id, ip);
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
            Op::IsNone => {
                self.regs[base + a] = Value::Bool(matches!(self.regs[base + b], Value::None));
            }
            Op::IsNotNone => {
                self.regs[base + a] = Value::Bool(!matches!(self.regs[base + b], Value::None));
            }
            Op::Add => {
                let x = self.regs[base + b];
                let y = self.regs[base + c];
                if let (Value::Int(i), Value::Int(j)) = (x, y) {
                    let sum = i.checked_add(j).ok_or_else(|| {
                        KError::runtime("Integer overflow in addition", self.line_of(func_id, ip))
                    })?;
                    self.regs[base + a] = Value::Int(sum);
                } else {
                    let line = self.line_of(func_id, ip);
                    self.regs[base + a] = self.exec_add_slow(x, y, line)?;
                }
            }
            Op::Sub => {
                let x = self.regs[base + b];
                let y = self.regs[base + c];
                if let (Value::Int(i), Value::Int(j)) = (x, y) {
                    let d = i.checked_sub(j).ok_or_else(|| {
                        KError::runtime(
                            "Integer overflow in subtraction",
                            self.line_of(func_id, ip),
                        )
                    })?;
                    self.regs[base + a] = Value::Int(d);
                } else {
                    let line = self.line_of(func_id, ip);
                    self.regs[base + a] =
                        self.exec_num_slow(x, y, "subtraction", |p, q| p - q, line)?;
                }
            }
            Op::Mul => {
                let x = self.regs[base + b];
                let y = self.regs[base + c];
                if let (Value::Int(i), Value::Int(j)) = (x, y) {
                    let p = i.checked_mul(j).ok_or_else(|| {
                        KError::runtime(
                            "Integer overflow in multiplication",
                            self.line_of(func_id, ip),
                        )
                    })?;
                    self.regs[base + a] = Value::Int(p);
                } else {
                    let line = self.line_of(func_id, ip);
                    self.regs[base + a] =
                        self.exec_num_slow(x, y, "multiplication", |p, q| p * q, line)?;
                }
            }
            Op::Div => {
                let line = self.line_of(func_id, ip);
                self.regs[base + a] =
                    self.exec_div(self.regs[base + b], self.regs[base + c], line)?;
            }
            Op::Mod => {
                let line = self.line_of(func_id, ip);
                self.regs[base + a] =
                    self.exec_mod(self.regs[base + b], self.regs[base + c], line)?;
            }
            Op::Pow => {
                let line = self.line_of(func_id, ip);
                self.regs[base + a] =
                    self.exec_pow(self.regs[base + b], self.regs[base + c], line)?;
            }
            Op::Eq => {
                let x = self.regs[base + b];
                let y = self.regs[base + c];
                self.regs[base + a] = match (x, y) {
                    (Value::Int(i), Value::Int(j)) => Value::Bool(i == j),
                    _ => Value::Bool(self.arena.values_equal(x, y, &self.intern)),
                };
            }
            Op::NotEq => {
                let x = self.regs[base + b];
                let y = self.regs[base + c];
                self.regs[base + a] = match (x, y) {
                    (Value::Int(i), Value::Int(j)) => Value::Bool(i != j),
                    _ => Value::Bool(!self.arena.values_equal(x, y, &self.intern)),
                };
            }
            Op::Lt => {
                let x = self.regs[base + b];
                let y = self.regs[base + c];
                if let (Value::Int(i), Value::Int(j)) = (x, y) {
                    self.regs[base + a] = Value::Bool(i < j);
                } else {
                    let line = self.line_of(func_id, ip);
                    self.regs[base + a] =
                        self.exec_cmp_slow(x, y, |p, q| p < q, |p, q| p < q, line)?;
                }
            }
            Op::Gt => {
                let x = self.regs[base + b];
                let y = self.regs[base + c];
                if let (Value::Int(i), Value::Int(j)) = (x, y) {
                    self.regs[base + a] = Value::Bool(i > j);
                } else {
                    let line = self.line_of(func_id, ip);
                    self.regs[base + a] =
                        self.exec_cmp_slow(x, y, |p, q| p > q, |p, q| p > q, line)?;
                }
            }
            Op::LtEq => {
                let x = self.regs[base + b];
                let y = self.regs[base + c];
                if let (Value::Int(i), Value::Int(j)) = (x, y) {
                    self.regs[base + a] = Value::Bool(i <= j);
                } else {
                    let line = self.line_of(func_id, ip);
                    self.regs[base + a] =
                        self.exec_cmp_slow(x, y, |p, q| p <= q, |p, q| p <= q, line)?;
                }
            }
            Op::GtEq => {
                let x = self.regs[base + b];
                let y = self.regs[base + c];
                if let (Value::Int(i), Value::Int(j)) = (x, y) {
                    self.regs[base + a] = Value::Bool(i >= j);
                } else {
                    let line = self.line_of(func_id, ip);
                    self.regs[base + a] =
                        self.exec_cmp_slow(x, y, |p, q| p >= q, |p, q| p >= q, line)?;
                }
            }
            Op::In => {
                let line = self.line_of(func_id, ip);
                self.regs[base + a] =
                    self.exec_in(self.regs[base + b], self.regs[base + c], line)?;
            }
            Op::Jmp => {
                let target = aux as usize;
                if target <= ip {
                    let line = self.line_of(func_id, ip);
                    self.consume_fuel(line)?;
                }
                if let Some(top) = self.frames.last_mut() {
                    top.ip = target;
                }
            }
            Op::JmpIfFalse => {
                if !self.arena.is_truthy(self.regs[base + a], &self.intern) {
                    let target = aux as usize;
                    if target <= ip {
                        let line = self.line_of(func_id, ip);
                        self.consume_fuel(line)?;
                    }
                    if let Some(top) = self.frames.last_mut() {
                        top.ip = target;
                    }
                }
            }
            Op::JmpIfTrue => {
                if self.arena.is_truthy(self.regs[base + a], &self.intern) {
                    let target = aux as usize;
                    if target <= ip {
                        let line = self.line_of(func_id, ip);
                        self.consume_fuel(line)?;
                    }
                    if let Some(top) = self.frames.last_mut() {
                        top.ip = target;
                    }
                }
            }
            Op::JmpIfSet => {
                if !matches!(self.regs[base + a], Value::Uninit)
                    && let Some(top) = self.frames.last_mut()
                {
                    top.ip = aux as usize;
                }
            }
            Op::EnterIter => {
                let line = self.line_of(func_id, ip);
                let items = self.collect_iter_items(self.regs[base + a], line)?;
                self.loops.push(LoopState::Iter { items, index: 0 });
            }
            Op::StepIter => {
                let line = self.line_of(func_id, ip);
                self.consume_fuel(line)?;
                let next_val = match self.loops.last_mut() {
                    Some(LoopState::Iter { items, index }) => {
                        let val = items.get(*index).copied();
                        *index += 1;
                        val
                    }
                    _ => return Err(KError::runtime("Internal iterator state error", line)),
                };
                if let Some(val) = next_val {
                    self.store_slot(a == 1, bx_of(word), base, val, line)?;
                } else {
                    self.loops.pop();
                    if let Some(top) = self.frames.last_mut() {
                        top.ip = aux as usize;
                    }
                }
            }
            Op::EnterRepeat => {
                let line = self.line_of(func_id, ip);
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
            Op::StepRepeat => {
                let line = self.line_of(func_id, ip);
                self.consume_fuel(line)?;
                let keep_going = match self.loops.last_mut() {
                    Some(LoopState::Repeat { remaining }) if *remaining > 0 => {
                        *remaining -= 1;
                        true
                    }
                    Some(LoopState::Repeat { .. }) => false,
                    _ => return Err(KError::runtime("Internal repeat state error", line)),
                };
                if !keep_going {
                    self.loops.pop();
                    if let Some(top) = self.frames.last_mut() {
                        top.ip = aux as usize;
                    }
                }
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
            Op::CallPos => {
                let callee = self.regs[base + a];
                self.call_positional(callee, base + a + 1, b, c as u8, func_id, ip, host)?;
            }
            Op::CallNamed => {
                let line = self.line_of(func_id, ip);
                let callee = self.regs[base + a];
                let meta_idx = usize::from(bx_of(word));
                let arg_names = self.program.funcs[func_id as usize].call_metas[meta_idx]
                    .arg_names
                    .clone();
                let arg_start = base + a + 1;
                let args = self.regs[arg_start..arg_start + arg_names.len()].to_vec();
                self.call_named(callee, arg_names, args, aux as u8, func_id, line, host)?;
            }
            Op::CallMethod => {
                let line = self.line_of(func_id, ip);
                let obj = self.regs[base + a];
                let arg_start = base + a + 1;
                let args = self.regs[arg_start..arg_start + b].to_vec();
                let method = self.const_str(aux as usize).to_string();
                self.regs[base + c] = self.dispatch_method(obj, &method, &args, host, line)?;
            }
            Op::DefineModel => {
                let line = self.line_of(func_id, ip);
                let meta = self.program.funcs[func_id as usize].model_metas[aux as usize].clone();
                let mut fields = Vec::with_capacity(meta.fields.len());
                for (fname, def_reg) in meta.fields {
                    let fsym = self.intern.intern(&fname, line)?;
                    let def_val = def_reg.map(|r| self.regs[base + usize::from(r)]);
                    fields.push((fsym, def_val));
                }
                let name_sym = self.intern.intern(&meta.name, line)?;
                let model = self.arena.alloc_model(
                    ModelDef {
                        name: name_sym,
                        fields,
                    },
                    line,
                )?;
                self.store_slot(a == 1, bx_of(word), base, model, line)?;
            }
            Op::Import => {
                let line = self.line_of(func_id, ip);
                let joined = self.const_str(aux as usize).to_string();
                let module = match joined.as_str() {
                    "math" => Value::Module(MOD_MATH),
                    "json" => Value::Module(MOD_JSON),
                    "sys" => Value::Module(MOD_SYS),
                    "sys.fs" => Value::Module(MOD_FS),
                    "random" => Value::Module(MOD_RANDOM),
                    "web.dom" => Value::Module(MOD_DOM),
                    _ => return Err(KError::runtime(format!("Unknown module '{joined}'"), line)),
                };
                self.store_slot(a == 1, bx_of(word), base, module, line)?;
            }
            Op::Print => {
                let text = self.arena.display_raw(self.regs[base + a], &self.intern);
                host.write_out(&format!("{text}\n"));
            }
            Op::Show => {
                let line = self.line_of(func_id, ip);
                let val = self.regs[base + a];
                let elapsed = host.elapsed_ms();
                let depth = self.frames.len().saturating_sub(1);
                let out = format!(
                    "[{elapsed:.3}ms] [line:{line}] [depth:{depth}] [{}] {}\n",
                    self.arena.type_name(val),
                    self.arena.display_debug(val, &self.intern)
                );
                host.write_out(&out);
            }
            Op::Assert => {
                let line = self.line_of(func_id, ip);
                if !self.arena.is_truthy(self.regs[base + a], &self.intern) {
                    let msg = if c == 1 {
                        self.arena.display_raw(self.regs[base + b], &self.intern)
                    } else {
                        "Assertion failed".to_string()
                    };
                    return Err(KError::runtime(msg, line));
                }
            }
            Op::Return => {
                let ret = self.regs[base + a];
                let frame = self
                    .frames
                    .pop()
                    .ok_or_else(|| KError::runtime("Internal frame underflow", 0))?;
                self.handlers.truncate(frame.handler_base);
                self.loops.truncate(frame.loop_base);
                let Some(caller) = self.frames.last() else {
                    self.reg_top = 0;
                    return Ok(Some(ret));
                };
                let cmax = usize::from(self.program.funcs[caller.func_id as usize].max_regs);
                self.reg_top = caller.base + cmax;
                self.regs[caller.base + usize::from(frame.ret_reg)] = ret;
            }
        }
        Ok(None)
    }

    #[allow(clippy::too_many_arguments)]
    fn call_positional(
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
            Value::Fn(target_id) => {
                if self.frames.len() >= MAX_CALL_DEPTH {
                    let line = self.line_of(caller_func_id, ip);
                    return Err(KError::runtime(
                        format!("Maximum call depth ({MAX_CALL_DEPTH}) exceeded"),
                        line,
                    ));
                }
                if self.fuel.is_some() {
                    let line = self.line_of(caller_func_id, ip);
                    self.consume_fuel(line)?;
                }
                let caller_max = usize::from(self.program.funcs[caller_func_id as usize].max_regs);
                let new_base = self.frames.last().map_or(0, |f| f.base) + caller_max;
                let param_len = self.program.funcs[target_id.0 as usize].params.len();
                let callee_max = usize::from(self.program.funcs[target_id.0 as usize].max_regs);
                if argc > param_len {
                    let line = self.line_of(caller_func_id, ip);
                    let name = &self.program.funcs[target_id.0 as usize].name;
                    return Err(KError::runtime(
                        format!("Too many arguments for function '{name}'"),
                        line,
                    ));
                }
                if new_base + callee_max > self.regs.len() {
                    let line = self.line_of(caller_func_id, ip);
                    self.ensure_regs(new_base + callee_max, line)?;
                }
                self.regs[new_base..new_base + callee_max].fill(Value::None);
                for idx in 0..argc {
                    self.regs[new_base + idx] = self.regs[arg_start + idx];
                }
                for idx in argc..param_len {
                    let param = &self.program.funcs[target_id.0 as usize].params[idx];
                    if !param.has_default {
                        let line = self.line_of(caller_func_id, ip);
                        let fname = &self.program.funcs[target_id.0 as usize].name;
                        return Err(KError::runtime(
                            format!("Missing required argument '{}' for '{fname}'", param.name),
                            line,
                        ));
                    }
                    self.regs[new_base + idx] = Value::Uninit;
                }
                self.reg_top = new_base + callee_max;
                self.frames.push(CallFrame {
                    func_id: target_id.0,
                    ip: 0,
                    base: new_base,
                    ret_reg: dst_reg,
                    handler_base: self.handlers.len(),
                    loop_base: self.loops.len(),
                });
                Ok(())
            }
            Value::Builtin(id) => {
                let line = self.line_of(caller_func_id, ip);
                let args = self.regs[arg_start..arg_start + argc].to_vec();
                let mut ctx = RtCtx {
                    arena: &mut self.arena,
                    intern: &mut self.intern,
                    host,
                    rng_state: &mut self.rng_state,
                };
                let res = call_builtin(id, &args, &mut ctx, line)?;
                let caller_base = self.frames.last().map_or(0, |f| f.base);
                self.regs[caller_base + usize::from(dst_reg)] = res;
                Ok(())
            }
            Value::Obj(_) => {
                let line = self.line_of(caller_func_id, ip);
                let args = self.regs[arg_start..arg_start + argc].to_vec();
                self.call_named(
                    callee,
                    vec![None; argc],
                    args,
                    dst_reg,
                    caller_func_id,
                    line,
                    host,
                )
            }
            other => {
                let line = self.line_of(caller_func_id, ip);
                Err(KError::runtime(
                    format!(
                        "Value of type {} is not callable",
                        self.arena.type_name(other)
                    ),
                    line,
                ))
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn call_named(
        &mut self,
        callee: Value,
        arg_names: Vec<Option<String>>,
        args: Vec<Value>,
        dst_reg: u8,
        caller_func_id: u32,
        line: usize,
        host: &mut dyn Host,
    ) -> Result<(), KError> {
        let caller_base = self.frames.last().map_or(0, |f| f.base);
        match callee {
            Value::Fn(target_id) => {
                if self.frames.len() >= MAX_CALL_DEPTH {
                    return Err(KError::runtime(
                        format!("Maximum call depth ({MAX_CALL_DEPTH}) exceeded"),
                        line,
                    ));
                }
                self.consume_fuel(line)?;
                let target = self.program.funcs[target_id.0 as usize].clone();
                let caller_max = usize::from(self.program.funcs[caller_func_id as usize].max_regs);
                let new_base = caller_base + caller_max;
                let callee_max = usize::from(target.max_regs);
                self.ensure_regs(new_base + callee_max, line)?;
                self.regs[new_base..new_base + callee_max].fill(Value::None);
                self.regs[new_base..new_base + target.params.len()].fill(Value::Uninit);

                let mut pos_idx = 0usize;
                for (name_opt, val) in arg_names.into_iter().zip(args) {
                    let slot = if let Some(arg_name) = name_opt {
                        target
                            .params
                            .iter()
                            .position(|p| p.name == arg_name)
                            .ok_or_else(|| {
                                KError::runtime(
                                    format!(
                                        "Function '{}' has no parameter '{arg_name}'",
                                        target.name
                                    ),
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
                    func_id: target_id.0,
                    ip: 0,
                    base: new_base,
                    ret_reg: dst_reg,
                    handler_base: self.handlers.len(),
                    loop_base: self.loops.len(),
                });
                Ok(())
            }
            Value::Obj(model_id) => {
                let Some(def) = self.arena.model_def(model_id).cloned() else {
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
                    host,
                    rng_state: &mut self.rng_state,
                };
                let res = call_builtin(id, &args, &mut ctx, line)?;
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

    fn instantiate_model(
        &mut self,
        model_id: ObjId,
        def: &ModelDef,
        arg_names: Vec<Option<String>>,
        args: Vec<Value>,
        line: usize,
    ) -> Result<Value, KError> {
        let model_name = self.intern.get(def.name).to_string();
        let mut slots: Vec<Option<Value>> = vec![None; def.fields.len()];
        let mut pos_idx = 0usize;

        for (name_opt, val) in arg_names.into_iter().zip(args) {
            let pos = if let Some(field_name) = name_opt {
                let sym = self.intern.lookup(&field_name);
                sym.and_then(|s| def.fields.iter().position(|(n, _)| *n == s))
                    .ok_or_else(|| {
                        KError::runtime(
                            format!("Model '{model_name}' has no field '{field_name}'"),
                            line,
                        )
                    })?
            } else {
                if pos_idx >= def.fields.len() {
                    return Err(KError::runtime(
                        format!("Too many arguments for model '{model_name}'"),
                        line,
                    ));
                }
                let p = pos_idx;
                pos_idx += 1;
                p
            };
            if slots[pos].is_some() {
                let fname = self.intern.get(def.fields[pos].0);
                return Err(KError::runtime(
                    format!("Duplicate argument '{fname}' for '{model_name}'"),
                    line,
                ));
            }
            slots[pos] = Some(val);
        }

        let mut fields = Vec::with_capacity(def.fields.len());
        for (pos, &(fname, fdef)) in def.fields.iter().enumerate() {
            let val = match (slots[pos], fdef) {
                (Some(v), _) => v,
                (None, Some(default_val)) => self.arena.clone_default(default_val, 0, line)?,
                (None, None) => {
                    return Err(KError::runtime(
                        format!(
                            "Missing required field '{}' for model '{model_name}'",
                            self.intern.get(fname)
                        ),
                        line,
                    ));
                }
            };
            fields.push(val);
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

    fn intern_key(&mut self, val: Value, line: usize) -> Result<SymId, KError> {
        if let Value::Sym(sym) = val {
            return Ok(sym);
        }
        let Some(s) = self.arena.str_of(val, &self.intern) else {
            return Err(KError::runtime(
                format!("Expected text key, got {}", self.arena.type_name(val)),
                line,
            ));
        };
        let owned = s.to_string();
        self.intern.intern(&owned, line)
    }

    fn collect_iter_items(&mut self, iterable: Value, line: usize) -> Result<Vec<Value>, KError> {
        if let Some(s) = self.arena.str_of(iterable, &self.intern) {
            let chars: Vec<String> = s.chars().map(|c| c.to_string()).collect();
            let mut out = Vec::with_capacity(chars.len());
            for ch in chars {
                out.push(self.arena.alloc_text(ch, line)?);
            }
            return Ok(out);
        }
        match iterable {
            Value::Obj(id) => match self.arena.get(id) {
                Some(Obj::List(list)) => Ok(list.clone()),
                Some(Obj::Map(map)) => Ok(map.keys()),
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

    fn dispatch_method(
        &mut self,
        obj: Value,
        method: &str,
        args: &[Value],
        host: &mut dyn Host,
        line: usize,
    ) -> Result<Value, KError> {
        let mut ctx = RtCtx {
            arena: &mut self.arena,
            intern: &mut self.intern,
            host,
            rng_state: &mut self.rng_state,
        };
        if let Some(s) = ctx.arena.str_of(obj, ctx.intern) {
            let owned = s.to_string();
            return call_text_method(&owned, method, args, &mut ctx, line);
        }
        match obj {
            Value::Obj(id) => match ctx.arena.get(id) {
                Some(Obj::List(_)) => call_list_method(id, method, args, &mut ctx, line),
                Some(Obj::Map(_)) => call_map_method(id, method, args, &mut ctx, line),
                _ => Err(KError::runtime(
                    format!("{} has no method '{method}'", ctx.arena.type_name(obj)),
                    line,
                )),
            },
            Value::Module(MOD_MATH) => call_math(method, args, ctx.arena, line),
            Value::Module(MOD_JSON) => call_json(method, args, &mut ctx, line),
            Value::Module(MOD_SYS) => call_sys(method, args, &mut ctx, line),
            Value::Module(MOD_FS) => call_fs(method, args, &mut ctx, line),
            Value::Module(MOD_RANDOM) => call_random(method, args, &mut ctx, line),
            Value::Module(MOD_DOM) => call_dom(method, args, &mut ctx, line),
            other => Err(KError::runtime(
                format!("{} has no method '{method}'", ctx.arena.type_name(other)),
                line,
            )),
        }
    }

    fn get_field(&self, obj: Value, name: &str, line: usize) -> Result<Value, KError> {
        match obj {
            Value::Obj(id) => match self.arena.get(id) {
                Some(Obj::Map(map)) => self
                    .intern
                    .lookup(name)
                    .and_then(|sym| map.get(sym))
                    .ok_or_else(|| KError::runtime(format!("Map has no key '{name}'"), line)),
                Some(Obj::Instance(inst)) => {
                    let sym = self.intern.lookup(name);
                    let idx = sym.and_then(|s| self.arena.instance_field_index(id, s));
                    match idx.and_then(|i| inst.fields.get(i).copied()) {
                        Some(v) => Ok(v),
                        None => Err(KError::runtime(
                            format!(
                                "Model '{}' has no field '{name}'",
                                self.arena.instance_model_name(id, &self.intern)
                            ),
                            line,
                        )),
                    }
                }
                _ => Err(KError::runtime(
                    format!(
                        "Cannot read field '{name}' on {}",
                        self.arena.type_name(obj)
                    ),
                    line,
                )),
            },
            Value::Module(MOD_MATH) => match name {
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

    fn set_field(&mut self, obj: Value, name: &str, val: Value, line: usize) -> Result<(), KError> {
        let Value::Obj(id) = obj else {
            return Err(KError::runtime(
                format!("Cannot set field '{name}' on {}", self.arena.type_name(obj)),
                line,
            ));
        };
        match self.arena.get(id) {
            Some(Obj::Map(_)) => {
                let sym = self.intern.intern(name, line)?;
                if let Some(Obj::Map(map)) = self.arena.get_mut(id) {
                    map.insert(sym, val);
                }
                Ok(())
            }
            Some(Obj::Instance(_)) => {
                let idx = self
                    .intern
                    .lookup(name)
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
                if let Some(Obj::Instance(inst)) = self.arena.get_mut(id) {
                    inst.fields[pos] = val;
                }
                Ok(())
            }
            _ => Err(KError::runtime(
                format!("Cannot set field '{name}' on {}", self.arena.type_name(obj)),
                line,
            )),
        }
    }

    fn get_index(&mut self, obj: Value, idx: Value, line: usize) -> Result<Value, KError> {
        if let Some(s) = self.arena.str_of(obj, &self.intern) {
            if let Value::Int(i) = idx {
                let chars: Vec<char> = s.chars().collect();
                let pos = resolve_index(i, chars.len(), line)?;
                return self.arena.alloc_text(chars[pos].to_string(), line);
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
                    let Some(k) = self.arena.str_of(idx, &self.intern) else {
                        return Err(KError::runtime(
                            format!("Cannot index map with {}", self.arena.type_name(idx)),
                            line,
                        ));
                    };
                    self.intern
                        .lookup(k)
                        .and_then(|sym| map.get(sym))
                        .ok_or_else(|| KError::runtime(format!("Map has no key '{k}'"), line))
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
                let Some(k) = self.arena.str_of(idx, &self.intern) else {
                    return Err(KError::runtime(
                        format!("Cannot assign index {} on map", self.arena.type_name(idx)),
                        line,
                    ));
                };
                let key = k.to_string();
                let sym = self.intern.intern(&key, line)?;
                if let Some(Obj::Map(map)) = self.arena.get_mut(id) {
                    map.insert(sym, val);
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

    fn exec_add_slow(&mut self, a: Value, b: Value, line: usize) -> Result<Value, KError> {
        if let (Some(sx), Some(sy)) = (
            self.arena.str_of(a, &self.intern),
            self.arena.str_of(b, &self.intern),
        ) {
            let joined = format!("{sx}{sy}");
            return self.arena.alloc_text(joined, line);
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

    fn exec_in(&self, needle: Value, container: Value, line: usize) -> Result<Value, KError> {
        if let Some(s) = self.arena.str_of(container, &self.intern) {
            let Some(sub) = self.arena.str_of(needle, &self.intern) else {
                return Err(KError::runtime(
                    format!(
                        "'in' on text requires text needle, got {}",
                        self.arena.type_name(needle)
                    ),
                    line,
                ));
            };
            return Ok(Value::Bool(s.contains(sub)));
        }
        let found = match container {
            Value::Obj(id) => match self.arena.get(id) {
                Some(Obj::List(list)) => list
                    .iter()
                    .any(|&item| self.arena.values_equal(item, needle, &self.intern)),
                Some(Obj::Map(map)) => {
                    let Some(k) = self.arena.str_of(needle, &self.intern) else {
                        return Err(KError::runtime(
                            format!(
                                "'in' on map requires text key, got {}",
                                self.arena.type_name(needle)
                            ),
                            line,
                        ));
                    };
                    self.intern
                        .lookup(k)
                        .is_some_and(|sym| map.contains_key(sym))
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

fn suggest_name<'a>(target: &str, names: &'a [String], vals: &[Value]) -> Option<&'a str> {
    let mut best: Option<(&str, usize)> = None;
    for (idx, name) in names.iter().enumerate() {
        if idx >= vals.len() || matches!(vals[idx], Value::Uninit) {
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
