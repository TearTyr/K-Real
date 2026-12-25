use std::collections::{HashMap, HashSet};

use crate::Host;
use crate::arena::{Arena, GcStats};
use crate::bytecode::{CompiledProgram, ConstLit, OpCode};
use crate::error::KError;
use crate::intern::Interner;
use crate::stdlib::{
    RtCtx, as_float, call_builtin, call_dom, call_fs, call_json, call_list_method, call_map_method,
    call_math, call_random, call_sys, call_text_method, resolve_index,
};
use crate::value::{
    BUILTIN_NAMES, FuncId, Instance, MOD_DOM, MOD_FS, MOD_JSON, MOD_MATH, MOD_RANDOM, MOD_SYS,
    ModelDef, Obj, ObjId, OrderedMap, Value, builtin_name,
};

const MAX_CALL_DEPTH: usize = 256;
const MAX_STACK_SIZE: usize = 16_384;
const DEFAULT_RNG_SEED: u64 = 0x9e37_79b9_7f4a_7c15;

enum LoopState {
    Iter { items: Vec<Value>, index: usize },
    Repeat { remaining: i64 },
}

struct CallFrame {
    chunk_id: usize,
    ip: usize,
    locals: HashMap<String, Value>,
    local_consts: HashSet<String>,
    loops: Vec<LoopState>,
    handler_base: usize,
}

struct ExceptionHandler {
    frame_depth: usize,
    stack_len: usize,
    loop_depth: usize,
    catch_ip: usize,
    err_name: String,
}

pub struct Vm {
    program: CompiledProgram,
    arena: Arena,
    intern: Interner,
    stack: Vec<Value>,
    globals: HashMap<String, Value>,
    global_consts: HashSet<String>,
    frames: Vec<CallFrame>,
    handlers: Vec<ExceptionHandler>,
    rng_state: u64,
}

impl Vm {
    pub fn new(program: CompiledProgram) -> Self {
        let mut globals = HashMap::new();
        for (idx, &name) in BUILTIN_NAMES.iter().enumerate() {
            globals.insert(name.to_string(), Value::Builtin(idx as u16));
        }
        Self {
            program,
            arena: Arena::new(),
            intern: Interner::new(),
            stack: Vec::with_capacity(64),
            globals,
            global_consts: HashSet::new(),
            frames: Vec::new(),
            handlers: Vec::new(),
            rng_state: DEFAULT_RNG_SEED,
        }
    }

    pub fn program_mut(&mut self) -> &mut CompiledProgram {
        &mut self.program
    }

    pub fn gc_stats(&self) -> GcStats {
        self.arena.stats()
    }

    pub fn format_value(&self, val: Value) -> String {
        self.arena.display_debug(val, &self.intern)
    }

    pub fn user_vars(&self) -> Vec<(String, String)> {
        let mut entries: Vec<(String, String)> = self
            .globals
            .iter()
            .filter(|(k, _)| !BUILTIN_NAMES.contains(&k.as_str()))
            .map(|(k, &v)| (k.clone(), self.arena.display_debug(v, &self.intern)))
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        entries
    }

    pub fn run_chunk(&mut self, chunk_id: usize, host: &mut dyn Host) -> Result<Value, KError> {
        self.frames.clear();
        self.stack.clear();
        self.handlers.clear();
        self.frames.push(CallFrame {
            chunk_id,
            ip: 0,
            locals: HashMap::new(),
            local_consts: HashSet::new(),
            loops: Vec::new(),
            handler_base: 0,
        });

        while !self.frames.is_empty() {
            if self.arena.should_collect() {
                self.collect_garbage();
            }
            let (cur_chunk, ip) = match self.frames.last() {
                Some(f) => (f.chunk_id, f.ip),
                None => break,
            };
            let chunk = &self.program.chunks[cur_chunk];
            if ip >= chunk.code.len() {
                self.frames.pop();
                continue;
            }
            let op = chunk.code[ip].clone();
            let line = chunk.lines[ip];
            if let Some(frame) = self.frames.last_mut() {
                frame.ip += 1;
            }

            if let Err(err) = self.exec_op(op, line, host)
                && let Err(fatal) = self.recover(err)
            {
                self.frames.clear();
                self.stack.clear();
                self.handlers.clear();
                return Err(fatal);
            }
        }
        Ok(self.stack.pop().unwrap_or(Value::None))
    }

    fn collect_garbage(&mut self) {
        let mut roots = Vec::with_capacity(self.stack.len() + self.globals.len() + 32);
        roots.extend_from_slice(&self.stack);
        roots.extend(self.globals.values().copied());
        for frame in &self.frames {
            roots.extend(frame.locals.values().copied());
            for loop_state in &frame.loops {
                if let LoopState::Iter { items, .. } = loop_state {
                    roots.extend_from_slice(items);
                }
            }
        }
        self.arena.collect(roots);
    }

    fn recover(&mut self, err: KError) -> Result<(), KError> {
        let Some(handler) = self.handlers.pop() else {
            return Err(err);
        };
        self.frames.truncate(handler.frame_depth);
        self.stack.truncate(handler.stack_len);
        let Some(frame) = self.frames.last_mut() else {
            return Err(err);
        };
        frame.loops.truncate(handler.loop_depth);
        frame.ip = handler.catch_ip;
        let msg = self
            .arena
            .alloc_text(format!("[line:{}] {}", err.line, err.message), err.line)?;
        self.bind(handler.err_name, msg, err.line)
    }

    fn bind(&mut self, name: String, val: Value, line: usize) -> Result<(), KError> {
        let top_level = self.frames.len() == 1;
        let is_const = if top_level {
            self.global_consts.contains(&name)
        } else {
            self.frames
                .last()
                .is_some_and(|f| f.local_consts.contains(&name))
        };
        if is_const {
            return Err(KError::runtime(
                format!("Cannot reassign constant '{name}'"),
                line,
            ));
        }
        if top_level {
            self.globals.insert(name, val);
        } else if let Some(frame) = self.frames.last_mut() {
            frame.locals.insert(name, val);
        }
        Ok(())
    }

    fn push(&mut self, val: Value, line: usize) -> Result<(), KError> {
        if self.stack.len() >= MAX_STACK_SIZE {
            return Err(KError::runtime("VM value stack overflow", line));
        }
        self.stack.push(val);
        Ok(())
    }

    fn pop(&mut self, line: usize) -> Result<Value, KError> {
        self.stack
            .pop()
            .ok_or_else(|| KError::runtime("Internal stack underflow", line))
    }

    fn exec_op(&mut self, op: OpCode, line: usize, host: &mut dyn Host) -> Result<(), KError> {
        match op {
            OpCode::Const(lit) => {
                let val = match lit {
                    ConstLit::Int(n) => Value::Int(n),
                    ConstLit::Float(f) => Value::Float(f),
                    ConstLit::Text(s) => Value::Sym(self.intern.intern(&s, line)?),
                    ConstLit::Bool(b) => Value::Bool(b),
                    ConstLit::None => Value::None,
                    ConstLit::Function(id) => Value::Fn(FuncId(id as u32)),
                };
                self.push(val, line)?;
            }
            OpCode::Pop => {
                self.pop(line)?;
            }
            OpCode::Dup => {
                let top = self
                    .stack
                    .last()
                    .copied()
                    .ok_or_else(|| KError::runtime("Internal stack underflow", line))?;
                self.push(top, line)?;
            }
            OpCode::Dup2 => {
                if self.stack.len() < 2 {
                    return Err(KError::runtime("Internal stack underflow", line));
                }
                let a = self.stack[self.stack.len() - 2];
                let b = self.stack[self.stack.len() - 1];
                self.push(a, line)?;
                self.push(b, line)?;
            }
            OpCode::LoadVar(name) => {
                let found = self
                    .frames
                    .last()
                    .and_then(|f| f.locals.get(&name))
                    .or_else(|| self.globals.get(&name))
                    .copied();
                match found {
                    Some(v) => self.push(v, line)?,
                    None => {
                        return Err(KError::runtime(
                            format!("Undefined variable '{name}'"),
                            line,
                        ));
                    }
                }
            }
            OpCode::StoreLocal(name) => {
                let val = self.pop(line)?;
                self.bind(name, val, line)?;
            }
            OpCode::StoreVar(name) => {
                let val = self.pop(line)?;
                let in_local = self
                    .frames
                    .last()
                    .is_some_and(|f| f.locals.contains_key(&name));
                if in_local {
                    if let Some(frame) = self.frames.last_mut() {
                        if frame.local_consts.contains(&name) {
                            return Err(KError::runtime(
                                format!("Cannot reassign constant '{name}'"),
                                line,
                            ));
                        }
                        frame.locals.insert(name, val);
                    }
                } else if self.frames.len() == 1 || self.globals.contains_key(&name) {
                    if self.global_consts.contains(&name) {
                        return Err(KError::runtime(
                            format!("Cannot reassign constant '{name}'"),
                            line,
                        ));
                    }
                    self.globals.insert(name, val);
                } else if let Some(frame) = self.frames.last_mut() {
                    frame.locals.insert(name, val);
                }
            }
            OpCode::StoreConst(name) => {
                let val = self.pop(line)?;
                if self.frames.len() == 1 {
                    if self.global_consts.contains(&name) || self.globals.contains_key(&name) {
                        return Err(KError::runtime(
                            format!("Constant '{name}' is already defined"),
                            line,
                        ));
                    }
                    self.global_consts.insert(name.clone());
                    self.globals.insert(name, val);
                } else if let Some(frame) = self.frames.last_mut() {
                    if frame.local_consts.contains(&name) || frame.locals.contains_key(&name) {
                        return Err(KError::runtime(
                            format!("Constant '{name}' is already defined"),
                            line,
                        ));
                    }
                    frame.local_consts.insert(name.clone());
                    frame.locals.insert(name, val);
                }
            }
            OpCode::DefaultJumpIfSet { name, target } => {
                if let Some(frame) = self.frames.last_mut()
                    && frame.locals.contains_key(&name)
                {
                    frame.ip = target;
                }
            }
            OpCode::BuildList(count) => {
                let start = self.stack.len().saturating_sub(count);
                let items: Vec<Value> = self.stack.drain(start..).collect();
                let list = self.arena.alloc_list(items, line)?;
                self.push(list, line)?;
            }
            OpCode::BuildMap(count) => {
                let start = self.stack.len().saturating_sub(count * 2);
                let raw: Vec<Value> = self.stack.drain(start..).collect();
                let mut map = OrderedMap::new();
                for pair in raw.as_chunks::<2>().0 {
                    if let Value::Sym(sym) = pair[0] {
                        map.insert(sym, pair[1]);
                    } else if let Some(s) = self.arena.str_of(pair[0], &self.intern) {
                        let owned = s.to_string();
                        let sym = self.intern.intern(&owned, line)?;
                        map.insert(sym, pair[1]);
                    }
                }
                let val = self.arena.alloc_map(map, line)?;
                self.push(val, line)?;
            }
            OpCode::Concat(count) => {
                let start = self.stack.len().saturating_sub(count);
                let parts: Vec<Value> = self.stack.drain(start..).collect();
                let mut out = String::new();
                for part in parts {
                    out.push_str(&self.arena.display_raw(part, &self.intern));
                }
                let val = self.arena.alloc_text(out, line)?;
                self.push(val, line)?;
            }
            OpCode::DefineModel { name, fields } => {
                let mut resolved = Vec::with_capacity(fields.len());
                for (fname, has_default) in fields.into_iter().rev() {
                    let def = if has_default {
                        Some(self.pop(line)?)
                    } else {
                        None
                    };
                    let fsym = self.intern.intern(&fname, line)?;
                    resolved.push((fsym, def));
                }
                resolved.reverse();
                let name_sym = self.intern.intern(&name, line)?;
                let model = self.arena.alloc_model(
                    ModelDef {
                        name: name_sym,
                        fields: resolved,
                    },
                    line,
                )?;
                self.bind(name, model, line)?;
            }
            OpCode::Import(path) => {
                let joined = path.join(".");
                let binding = path
                    .last()
                    .cloned()
                    .ok_or_else(|| KError::runtime("Empty module path", line))?;
                let module = match joined.as_str() {
                    "math" => Value::Module(MOD_MATH),
                    "json" => Value::Module(MOD_JSON),
                    "sys" => Value::Module(MOD_SYS),
                    "sys.fs" => Value::Module(MOD_FS),
                    "random" => Value::Module(MOD_RANDOM),
                    "web.dom" => Value::Module(MOD_DOM),
                    _ => {
                        return Err(KError::runtime(format!("Unknown module '{joined}'"), line));
                    }
                };
                self.bind(binding, module, line)?;
            }
            OpCode::GetField(name) => {
                let obj = self.pop(line)?;
                let val = self.get_field(obj, &name, line)?;
                self.push(val, line)?;
            }
            OpCode::SetField(name) => {
                let val = self.pop(line)?;
                let obj = self.pop(line)?;
                self.set_field(obj, &name, val, line)?;
            }
            OpCode::GetIndex => {
                let idx = self.pop(line)?;
                let obj = self.pop(line)?;
                let val = self.get_index(obj, idx, line)?;
                self.push(val, line)?;
            }
            OpCode::SetIndex => {
                let val = self.pop(line)?;
                let idx = self.pop(line)?;
                let obj = self.pop(line)?;
                self.set_index(obj, idx, val, line)?;
            }
            OpCode::CallMethod { method, argc } => {
                let start = self.stack.len().saturating_sub(argc);
                let args: Vec<Value> = self.stack.drain(start..).collect();
                let obj = self.pop(line)?;
                let res = self.dispatch_method(obj, &method, &args, host, line)?;
                self.push(res, line)?;
            }
            OpCode::Call(arg_names) => {
                let start = self.stack.len().saturating_sub(arg_names.len());
                let args: Vec<Value> = self.stack.drain(start..).collect();
                let callee = self.pop(line)?;
                self.call_value(callee, arg_names, args, host, line)?;
            }
            OpCode::Neg => {
                let v = self.pop(line)?;
                match v {
                    Value::Int(n) => {
                        let r = n
                            .checked_neg()
                            .ok_or_else(|| KError::runtime("Integer overflow in negation", line))?;
                        self.push(Value::Int(r), line)?;
                    }
                    Value::Float(f) => self.push(Value::Float(-f), line)?,
                    other => {
                        return Err(KError::runtime(
                            format!("Cannot negate {}", self.arena.type_name(other)),
                            line,
                        ));
                    }
                }
            }
            OpCode::Not => {
                let v = self.pop(line)?;
                let truthy = self.arena.is_truthy(v, &self.intern);
                self.push(Value::Bool(!truthy), line)?;
            }
            OpCode::IsNone => {
                let v = self.pop(line)?;
                self.push(Value::Bool(matches!(v, Value::None)), line)?;
            }
            OpCode::IsNotNone => {
                let v = self.pop(line)?;
                self.push(Value::Bool(!matches!(v, Value::None)), line)?;
            }
            OpCode::Add => self.exec_add(line)?,
            OpCode::Sub => {
                self.exec_numeric(line, "subtraction", i64::checked_sub, |a, b| a - b)?
            }
            OpCode::Mul => {
                self.exec_numeric(line, "multiplication", i64::checked_mul, |a, b| a * b)?
            }
            OpCode::Div => self.exec_div(line)?,
            OpCode::Mod => self.exec_mod(line)?,
            OpCode::Pow => self.exec_pow(line)?,
            OpCode::Eq => {
                let b = self.pop(line)?;
                let a = self.pop(line)?;
                let eq = self.arena.values_equal(a, b, &self.intern);
                self.push(Value::Bool(eq), line)?;
            }
            OpCode::NotEq => {
                let b = self.pop(line)?;
                let a = self.pop(line)?;
                let eq = self.arena.values_equal(a, b, &self.intern);
                self.push(Value::Bool(!eq), line)?;
            }
            OpCode::Lt => self.exec_cmp(line, |a, b| a < b, |a, b| a < b, |a, b| a < b)?,
            OpCode::Gt => self.exec_cmp(line, |a, b| a > b, |a, b| a > b, |a, b| a > b)?,
            OpCode::LtEq => self.exec_cmp(line, |a, b| a <= b, |a, b| a <= b, |a, b| a <= b)?,
            OpCode::GtEq => self.exec_cmp(line, |a, b| a >= b, |a, b| a >= b, |a, b| a >= b)?,
            OpCode::In => self.exec_in(line)?,
            OpCode::Jump(target) => {
                if let Some(frame) = self.frames.last_mut() {
                    frame.ip = target;
                }
            }
            OpCode::JumpIfFalse(target) => {
                let v = self.pop(line)?;
                if !self.arena.is_truthy(v, &self.intern)
                    && let Some(frame) = self.frames.last_mut()
                {
                    frame.ip = target;
                }
            }
            OpCode::JumpIfTrue(target) => {
                let v = self.pop(line)?;
                if self.arena.is_truthy(v, &self.intern)
                    && let Some(frame) = self.frames.last_mut()
                {
                    frame.ip = target;
                }
            }
            OpCode::EnterIter => {
                let iterable = self.pop(line)?;
                let items = self.collect_iter_items(iterable, line)?;
                if let Some(frame) = self.frames.last_mut() {
                    frame.loops.push(LoopState::Iter { items, index: 0 });
                }
            }
            OpCode::StepIter(exit_ip) => {
                let next_val = match self.frames.last_mut().and_then(|f| f.loops.last_mut()) {
                    Some(LoopState::Iter { items, index }) => {
                        let val = items.get(*index).copied();
                        *index += 1;
                        val
                    }
                    _ => return Err(KError::runtime("Internal iterator state error", line)),
                };
                if let Some(val) = next_val {
                    self.push(val, line)?;
                } else if let Some(frame) = self.frames.last_mut() {
                    frame.loops.pop();
                    frame.ip = exit_ip;
                }
            }
            OpCode::EnterRepeat => {
                let count = self.pop(line)?;
                let n = match count {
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
                if let Some(frame) = self.frames.last_mut() {
                    frame.loops.push(LoopState::Repeat { remaining: n });
                }
            }
            OpCode::StepRepeat(exit_ip) => {
                let keep_going = match self.frames.last_mut().and_then(|f| f.loops.last_mut()) {
                    Some(LoopState::Repeat { remaining }) => {
                        if *remaining > 0 {
                            *remaining -= 1;
                            true
                        } else {
                            false
                        }
                    }
                    _ => return Err(KError::runtime("Internal repeat state error", line)),
                };
                if !keep_going && let Some(frame) = self.frames.last_mut() {
                    frame.loops.pop();
                    frame.ip = exit_ip;
                }
            }
            OpCode::ExitLoop => {
                if let Some(frame) = self.frames.last_mut() {
                    frame.loops.pop();
                }
            }
            OpCode::PushHandler { err_name, target } => {
                let frame_depth = self.frames.len();
                let loop_depth = self.frames.last().map_or(0, |f| f.loops.len());
                self.handlers.push(ExceptionHandler {
                    frame_depth,
                    stack_len: self.stack.len(),
                    loop_depth,
                    catch_ip: target,
                    err_name,
                });
            }
            OpCode::PopHandler => {
                self.handlers.pop();
            }
            OpCode::Print => {
                let val = self.pop(line)?;
                let text = self.arena.display_raw(val, &self.intern);
                host.write_out(&format!("{text}\n"));
            }
            OpCode::Show => {
                let val = self.pop(line)?;
                let elapsed = host.elapsed_ms();
                let depth = self.frames.len().saturating_sub(1);
                let out = format!(
                    "[{elapsed:.3}ms] [line:{line}] [depth:{depth}] [{}] {}\n",
                    self.arena.type_name(val),
                    self.arena.display_debug(val, &self.intern)
                );
                host.write_out(&out);
            }
            OpCode::Assert { has_msg } => {
                let msg = if has_msg {
                    let v = self.pop(line)?;
                    Some(self.arena.display_raw(v, &self.intern))
                } else {
                    None
                };
                let cond = self.pop(line)?;
                if !self.arena.is_truthy(cond, &self.intern) {
                    let text = msg.unwrap_or_else(|| "Assertion failed".to_string());
                    return Err(KError::runtime(text, line));
                }
            }
            OpCode::Return => {
                let ret = self.pop(line)?;
                if let Some(frame) = self.frames.pop() {
                    self.handlers.truncate(frame.handler_base);
                }
                if self.frames.is_empty() {
                    self.stack.push(ret);
                } else {
                    self.push(ret, line)?;
                }
            }
        }
        Ok(())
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

    fn set_field(
        &mut self,
        obj: Value,
        name: &str,
        val: Value,
        line: usize,
    ) -> Result<(), KError> {
        let Value::Obj(id) = obj else {
            return Err(KError::runtime(
                format!(
                    "Cannot set field '{name}' on {}",
                    self.arena.type_name(obj)
                ),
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
                format!(
                    "Cannot set field '{name}' on {}",
                    self.arena.type_name(obj)
                ),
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

    fn call_value(
        &mut self,
        callee: Value,
        arg_names: Vec<Option<String>>,
        args: Vec<Value>,
        host: &mut dyn Host,
        line: usize,
    ) -> Result<(), KError> {
        match callee {
            Value::Fn(func_id) => {
                if self.frames.len() >= MAX_CALL_DEPTH {
                    return Err(KError::runtime(
                        format!("Maximum call depth ({MAX_CALL_DEPTH}) exceeded"),
                        line,
                    ));
                }
                let meta = self.program.functions[func_id.0 as usize].clone();
                let mut locals = HashMap::new();
                let mut positional_idx = 0usize;

                for (name_opt, val) in arg_names.into_iter().zip(args) {
                    if let Some(arg_name) = name_opt {
                        if !meta.params.iter().any(|p| p.name == arg_name) {
                            return Err(KError::runtime(
                                format!("Function '{}' has no parameter '{arg_name}'", meta.name),
                                line,
                            ));
                        }
                        if locals.contains_key(&arg_name) {
                            return Err(KError::runtime(
                                format!("Duplicate argument '{arg_name}' for '{}'", meta.name),
                                line,
                            ));
                        }
                        locals.insert(arg_name, val);
                    } else {
                        if positional_idx >= meta.params.len() {
                            return Err(KError::runtime(
                                format!("Too many arguments for function '{}'", meta.name),
                                line,
                            ));
                        }
                        let pname = meta.params[positional_idx].name.clone();
                        if locals.contains_key(&pname) {
                            return Err(KError::runtime(
                                format!("Duplicate argument '{pname}' for '{}'", meta.name),
                                line,
                            ));
                        }
                        locals.insert(pname, val);
                        positional_idx += 1;
                    }
                }

                for param in &meta.params {
                    if !param.has_default && !locals.contains_key(&param.name) {
                        return Err(KError::runtime(
                            format!(
                                "Missing required argument '{}' for '{}'",
                                param.name, meta.name
                            ),
                            line,
                        ));
                    }
                }

                self.frames.push(CallFrame {
                    chunk_id: meta.chunk_id,
                    ip: 0,
                    locals,
                    local_consts: HashSet::new(),
                    loops: Vec::new(),
                    handler_base: self.handlers.len(),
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
                self.instantiate_model(model_id, &def, arg_names, args, line)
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
                self.push(res, line)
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
    ) -> Result<(), KError> {
        let model_name = self.intern.get(def.name).to_string();
        let mut slots: Vec<Option<Value>> = vec![None; def.fields.len()];
        let mut positional_idx = 0usize;

        for (name_opt, val) in arg_names.into_iter().zip(args) {
            let pos = if let Some(field_name) = name_opt {
                let sym = self.intern.lookup(&field_name);
                let found = sym.and_then(|s| def.fields.iter().position(|(n, _)| *n == s));
                found.ok_or_else(|| {
                    KError::runtime(
                        format!("Model '{model_name}' has no field '{field_name}'"),
                        line,
                    )
                })?
            } else {
                if positional_idx >= def.fields.len() {
                    return Err(KError::runtime(
                        format!("Too many arguments for model '{model_name}'"),
                        line,
                    ));
                }
                let p = positional_idx;
                positional_idx += 1;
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

        let inst = self
            .arena
            .alloc_instance(Instance { model_id, fields }, line)?;
        self.push(inst, line)
    }

    fn exec_add(&mut self, line: usize) -> Result<(), KError> {
        let b = self.pop(line)?;
        let a = self.pop(line)?;
        if let (Some(sx), Some(sy)) = (
            self.arena.str_of(a, &self.intern),
            self.arena.str_of(b, &self.intern),
        ) {
            let joined = format!("{sx}{sy}");
            let val = self.arena.alloc_text(joined, line)?;
            return self.push(val, line);
        }
        let res = match (a, b) {
            (Value::Int(x), Value::Int(y)) => Value::Int(
                x.checked_add(y)
                    .ok_or_else(|| KError::runtime("Integer overflow in addition", line))?,
            ),
            (Value::Float(x), Value::Float(y)) => Value::Float(x + y),
            (Value::Int(x), Value::Float(y)) => Value::Float(x as f64 + y),
            (Value::Float(x), Value::Int(y)) => Value::Float(x + y as f64),
            (x, y) => {
                return Err(KError::runtime(
                    format!(
                        "Cannot apply '+' to {} and {}",
                        self.arena.type_name(x),
                        self.arena.type_name(y)
                    ),
                    line,
                ));
            }
        };
        self.push(res, line)
    }

    fn exec_numeric(
        &mut self,
        line: usize,
        op_name: &str,
        int_op: fn(i64, i64) -> Option<i64>,
        float_op: fn(f64, f64) -> f64,
    ) -> Result<(), KError> {
        let b = self.pop(line)?;
        let a = self.pop(line)?;
        let res =
            match (a, b) {
                (Value::Int(x), Value::Int(y)) => Value::Int(int_op(x, y).ok_or_else(|| {
                    KError::runtime(format!("Integer overflow in {op_name}"), line)
                })?),
                (Value::Float(x), Value::Float(y)) => Value::Float(float_op(x, y)),
                (Value::Int(x), Value::Float(y)) => Value::Float(float_op(x as f64, y)),
                (Value::Float(x), Value::Int(y)) => Value::Float(float_op(x, y as f64)),
                (x, y) => {
                    return Err(KError::runtime(
                        format!(
                            "Cannot apply {op_name} to {} and {}",
                            self.arena.type_name(x),
                            self.arena.type_name(y)
                        ),
                        line,
                    ));
                }
            };
        self.push(res, line)
    }

    fn exec_div(&mut self, line: usize) -> Result<(), KError> {
        let b = self.pop(line)?;
        let a = self.pop(line)?;
        let res = match (a, b) {
            (Value::Int(_), Value::Int(0)) => {
                return Err(KError::runtime("Division by zero", line));
            }
            (Value::Int(x), Value::Int(y)) => {
                let rem = x
                    .checked_rem(y)
                    .ok_or_else(|| KError::runtime("Integer overflow in division", line))?;
                if rem == 0 {
                    Value::Int(x / y)
                } else {
                    Value::Float(x as f64 / y as f64)
                }
            }
            (x, y) => {
                let fx = as_float(x, &self.arena, "/", line)?;
                let fy = as_float(y, &self.arena, "/", line)?;
                if fy == 0.0 {
                    return Err(KError::runtime("Division by zero", line));
                }
                Value::Float(fx / fy)
            }
        };
        self.push(res, line)
    }

    fn exec_mod(&mut self, line: usize) -> Result<(), KError> {
        let b = self.pop(line)?;
        let a = self.pop(line)?;
        let res = match (a, b) {
            (Value::Int(_), Value::Int(0)) => {
                return Err(KError::runtime("Modulo by zero", line));
            }
            (Value::Int(x), Value::Int(y)) => Value::Int(
                x.checked_rem(y)
                    .ok_or_else(|| KError::runtime("Integer overflow in modulo", line))?,
            ),
            (x, y) => {
                let fx = as_float(x, &self.arena, "%", line)?;
                let fy = as_float(y, &self.arena, "%", line)?;
                if fy == 0.0 {
                    return Err(KError::runtime("Modulo by zero", line));
                }
                Value::Float(fx % fy)
            }
        };
        self.push(res, line)
    }

    fn exec_pow(&mut self, line: usize) -> Result<(), KError> {
        let b = self.pop(line)?;
        let a = self.pop(line)?;
        let res = match (a, b) {
            (Value::Int(x), Value::Int(y)) if y >= 0 => {
                if let Ok(exp) = u32::try_from(y) {
                    Value::Int(
                        x.checked_pow(exp)
                            .ok_or_else(|| KError::runtime("Integer overflow in power", line))?,
                    )
                } else {
                    Value::Float((x as f64).powf(y as f64))
                }
            }
            (x, y) => {
                let fx = as_float(x, &self.arena, "^", line)?;
                let fy = as_float(y, &self.arena, "^", line)?;
                Value::Float(fx.powf(fy))
            }
        };
        self.push(res, line)
    }

    fn exec_cmp(
        &mut self,
        line: usize,
        int_cmp: fn(i64, i64) -> bool,
        float_cmp: fn(f64, f64) -> bool,
        text_cmp: fn(&str, &str) -> bool,
    ) -> Result<(), KError> {
        let b = self.pop(line)?;
        let a = self.pop(line)?;
        if let (Some(sx), Some(sy)) = (
            self.arena.str_of(a, &self.intern),
            self.arena.str_of(b, &self.intern),
        ) {
            return self.push(Value::Bool(text_cmp(sx, sy)), line);
        }
        let res = match (a, b) {
            (Value::Int(x), Value::Int(y)) => int_cmp(x, y),
            (Value::Float(x), Value::Float(y)) => float_cmp(x, y),
            (Value::Int(x), Value::Float(y)) => float_cmp(x as f64, y),
            (Value::Float(x), Value::Int(y)) => float_cmp(x, y as f64),
            (x, y) => {
                return Err(KError::runtime(
                    format!(
                        "Cannot compare {} and {}",
                        self.arena.type_name(x),
                        self.arena.type_name(y)
                    ),
                    line,
                ));
            }
        };
        self.push(Value::Bool(res), line)
    }

    fn exec_in(&mut self, line: usize) -> Result<(), KError> {
        let container = self.pop(line)?;
        let needle = self.pop(line)?;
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
            return self.push(Value::Bool(s.contains(sub)), line);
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
        self.push(Value::Bool(found), line)
    }
}
