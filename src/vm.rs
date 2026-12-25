use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::Host;
use crate::bytecode::{CompiledProgram, OpCode};
use crate::error::KError;
use crate::stdlib::{
    as_float, call_builtin, call_dom, call_fs, call_json, call_list_method, call_map_method,
    call_math, call_random, call_sys, call_text_method, resolve_index,
};
use crate::value::{Instance, ModelDef, OrderedMap, Value};

const MAX_CALL_DEPTH: usize = 256;
const MAX_STACK_SIZE: usize = 16_384;
const BUILTIN_NAMES: [&str; 6] = ["len", "type_of", "text", "num", "range", "input"];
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
        for name in BUILTIN_NAMES {
            globals.insert(name.to_string(), Value::Builtin(name));
        }
        Self {
            program,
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

    pub fn user_vars(&self) -> Vec<(String, String)> {
        let mut entries: Vec<(String, String)> = self
            .globals
            .iter()
            .filter(|(k, _)| !BUILTIN_NAMES.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.display_debug()))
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
        let message = Value::Text(format!("[line:{}] {}", err.line, err.message));
        self.bind(handler.err_name, message, err.line)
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
            OpCode::Const(val) => self.push(val, line)?,
            OpCode::Pop => {
                self.pop(line)?;
            }
            OpCode::Dup => {
                let top = self
                    .stack
                    .last()
                    .cloned()
                    .ok_or_else(|| KError::runtime("Internal stack underflow", line))?;
                self.push(top, line)?;
            }
            OpCode::Dup2 => {
                if self.stack.len() < 2 {
                    return Err(KError::runtime("Internal stack underflow", line));
                }
                let a = self.stack[self.stack.len() - 2].clone();
                let b = self.stack[self.stack.len() - 1].clone();
                self.push(a, line)?;
                self.push(b, line)?;
            }
            OpCode::LoadVar(name) => {
                let found = self
                    .frames
                    .last()
                    .and_then(|f| f.locals.get(&name))
                    .or_else(|| self.globals.get(&name))
                    .cloned();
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
                self.push(Value::List(Rc::new(RefCell::new(items))), line)?;
            }
            OpCode::BuildMap(count) => {
                let start = self.stack.len().saturating_sub(count * 2);
                let raw: Vec<Value> = self.stack.drain(start..).collect();
                let mut map = OrderedMap::new();
                for pair in raw.as_chunks::<2>().0 {
                    if let Value::Text(k) = &pair[0] {
                        map.insert(k.clone(), pair[1].clone());
                    }
                }
                self.push(Value::Map(Rc::new(RefCell::new(map))), line)?;
            }
            OpCode::Concat(count) => {
                let start = self.stack.len().saturating_sub(count);
                let parts: Vec<Value> = self.stack.drain(start..).collect();
                let out: String = parts.iter().map(Value::display_raw).collect();
                self.push(Value::Text(out), line)?;
            }
            OpCode::DefineModel { name, fields } => {
                let mut resolved = Vec::with_capacity(fields.len());
                for (fname, has_default) in fields.into_iter().rev() {
                    let def = if has_default {
                        Some(self.pop(line)?)
                    } else {
                        None
                    };
                    resolved.push((fname, def));
                }
                resolved.reverse();
                let model = Value::Model(Rc::new(ModelDef {
                    name: name.clone(),
                    fields: resolved,
                }));
                self.bind(name, model, line)?;
            }
            OpCode::Import(path) => {
                let joined = path.join(".");
                let binding = path
                    .last()
                    .cloned()
                    .ok_or_else(|| KError::runtime("Empty module path", line))?;
                let module = match joined.as_str() {
                    "math" => Value::Module("math"),
                    "json" => Value::Module("json"),
                    "sys" => Value::Module("sys"),
                    "sys.fs" => Value::Module("fs"),
                    "random" => Value::Module("random"),
                    "web.dom" => Value::Module("dom"),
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
                match obj {
                    Value::Map(map) => {
                        map.borrow_mut().insert(name, val);
                    }
                    Value::Instance(inst) => {
                        let mut b = inst.borrow_mut();
                        if !b.fields.contains_key(&name) {
                            return Err(KError::runtime(
                                format!("Model '{}' has no field '{name}'", b.model_name),
                                line,
                            ));
                        }
                        b.fields.insert(name, val);
                    }
                    other => {
                        return Err(KError::runtime(
                            format!("Cannot set field '{name}' on {}", other.type_name()),
                            line,
                        ));
                    }
                }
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
                let res = match obj {
                    Value::List(list) => call_list_method(list, &method, args, line)?,
                    Value::Text(s) => call_text_method(s, &method, args, line)?,
                    Value::Map(map) => call_map_method(map, &method, args, line)?,
                    Value::Module("math") => call_math(&method, &args, line)?,
                    Value::Module("json") => call_json(&method, &args, line)?,
                    Value::Module("sys") => call_sys(&method, &args, host, line)?,
                    Value::Module("fs") => call_fs(&method, &args, host, line)?,
                    Value::Module("random") => {
                        call_random(&method, &args, &mut self.rng_state, line)?
                    }
                    Value::Module("dom") => call_dom(&method, &args, host, line)?,
                    other => {
                        return Err(KError::runtime(
                            format!("{} has no method '{method}'", other.type_name()),
                            line,
                        ));
                    }
                };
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
                            format!("Cannot negate {}", other.type_name()),
                            line,
                        ));
                    }
                }
            }
            OpCode::Not => {
                let v = self.pop(line)?;
                self.push(Value::Bool(!v.is_truthy()), line)?;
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
                self.push(Value::Bool(a.equals(&b)), line)?;
            }
            OpCode::NotEq => {
                let b = self.pop(line)?;
                let a = self.pop(line)?;
                self.push(Value::Bool(!a.equals(&b)), line)?;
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
                if !v.is_truthy()
                    && let Some(frame) = self.frames.last_mut()
                {
                    frame.ip = target;
                }
            }
            OpCode::JumpIfTrue(target) => {
                let v = self.pop(line)?;
                if v.is_truthy()
                    && let Some(frame) = self.frames.last_mut()
                {
                    frame.ip = target;
                }
            }
            OpCode::EnterIter => {
                let iterable = self.pop(line)?;
                let items = match iterable {
                    Value::List(l) => l.borrow().clone(),
                    Value::Text(s) => s.chars().map(|c| Value::Text(c.to_string())).collect(),
                    Value::Map(m) => m.borrow().keys(),
                    other => {
                        return Err(KError::runtime(
                            format!("Cannot iterate over {}", other.type_name()),
                            line,
                        ));
                    }
                };
                if let Some(frame) = self.frames.last_mut() {
                    frame.loops.push(LoopState::Iter { items, index: 0 });
                }
            }
            OpCode::StepIter(exit_ip) => {
                let next_val = match self.frames.last_mut().and_then(|f| f.loops.last_mut()) {
                    Some(LoopState::Iter { items, index }) => {
                        let val = items.get(*index).cloned();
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
                            format!("repeat count must be int, got {}", other.type_name()),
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
                host.write_out(&format!("{}\n", val.display_raw()));
            }
            OpCode::Show => {
                let val = self.pop(line)?;
                let elapsed = host.elapsed_ms();
                let depth = self.frames.len().saturating_sub(1);
                let out = format!(
                    "[{elapsed:.3}ms] [line:{line}] [depth:{depth}] [{}] {}\n",
                    val.type_name(),
                    val.display_debug()
                );
                host.write_out(&out);
            }
            OpCode::Assert { has_msg } => {
                let msg = if has_msg {
                    Some(self.pop(line)?.display_raw())
                } else {
                    None
                };
                let cond = self.pop(line)?;
                if !cond.is_truthy() {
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

    fn get_field(&self, obj: Value, name: &str, line: usize) -> Result<Value, KError> {
        match obj {
            Value::Map(map) => map
                .borrow()
                .get(name)
                .cloned()
                .ok_or_else(|| KError::runtime(format!("Map has no key '{name}'"), line)),
            Value::Instance(inst) => {
                let b = inst.borrow();
                b.fields.get(name).cloned().ok_or_else(|| {
                    KError::runtime(
                        format!("Model '{}' has no field '{name}'", b.model_name),
                        line,
                    )
                })
            }
            Value::Module("math") => match name {
                "PI" => Ok(Value::Float(std::f64::consts::PI)),
                "E" => Ok(Value::Float(std::f64::consts::E)),
                _ => Err(KError::runtime(
                    format!("math has no member '{name}'"),
                    line,
                )),
            },
            other => Err(KError::runtime(
                format!("Cannot read field '{name}' on {}", other.type_name()),
                line,
            )),
        }
    }

    fn get_index(&self, obj: Value, idx: Value, line: usize) -> Result<Value, KError> {
        match (obj, idx) {
            (Value::List(list), Value::Int(i)) => {
                let b = list.borrow();
                let pos = resolve_index(i, b.len(), line)?;
                Ok(b[pos].clone())
            }
            (Value::Text(s), Value::Int(i)) => {
                let chars: Vec<char> = s.chars().collect();
                let pos = resolve_index(i, chars.len(), line)?;
                Ok(Value::Text(chars[pos].to_string()))
            }
            (Value::Map(map), Value::Text(k)) => map
                .borrow()
                .get(&k)
                .cloned()
                .ok_or_else(|| KError::runtime(format!("Map has no key '{k}'"), line)),
            (o, i) => Err(KError::runtime(
                format!("Cannot index {} with {}", o.type_name(), i.type_name()),
                line,
            )),
        }
    }

    fn set_index(&self, obj: Value, idx: Value, val: Value, line: usize) -> Result<(), KError> {
        match (obj, idx) {
            (Value::List(list), Value::Int(i)) => {
                let mut b = list.borrow_mut();
                let pos = resolve_index(i, b.len(), line)?;
                b[pos] = val;
                Ok(())
            }
            (Value::Map(map), Value::Text(k)) => {
                map.borrow_mut().insert(k, val);
                Ok(())
            }
            (o, i) => Err(KError::runtime(
                format!("Cannot assign index {} on {}", i.type_name(), o.type_name()),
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
            Value::Function(func_id) => {
                if self.frames.len() >= MAX_CALL_DEPTH {
                    return Err(KError::runtime(
                        format!("Maximum call depth ({MAX_CALL_DEPTH}) exceeded"),
                        line,
                    ));
                }
                let meta = self.program.functions[func_id].clone();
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
            Value::Model(def) => {
                let mut given = OrderedMap::new();
                let mut positional_idx = 0usize;
                for (name_opt, val) in arg_names.into_iter().zip(args) {
                    let field_name = if let Some(field_name) = name_opt {
                        if !def.fields.iter().any(|(n, _)| n == &field_name) {
                            return Err(KError::runtime(
                                format!("Model '{}' has no field '{field_name}'", def.name),
                                line,
                            ));
                        }
                        field_name
                    } else {
                        let Some((fname, _)) = def.fields.get(positional_idx) else {
                            return Err(KError::runtime(
                                format!("Too many arguments for model '{}'", def.name),
                                line,
                            ));
                        };
                        positional_idx += 1;
                        fname.clone()
                    };
                    if given.contains_key(&field_name) {
                        return Err(KError::runtime(
                            format!("Duplicate argument '{field_name}' for '{}'", def.name),
                            line,
                        ));
                    }
                    given.insert(field_name, val);
                }
                let mut fields = OrderedMap::new();
                for (fname, fdef) in &def.fields {
                    let val = match (given.get(fname), fdef) {
                        (Some(v), _) => v.clone(),
                        (None, Some(default_val)) => default_val.clone_default(),
                        (None, None) => {
                            return Err(KError::runtime(
                                format!(
                                    "Missing required field '{fname}' for model '{}'",
                                    def.name
                                ),
                                line,
                            ));
                        }
                    };
                    fields.insert(fname.clone(), val);
                }
                self.push(
                    Value::Instance(Rc::new(RefCell::new(Instance {
                        model_name: def.name.clone(),
                        fields,
                    }))),
                    line,
                )
            }
            Value::Builtin(name) => {
                if arg_names.iter().any(Option::is_some) {
                    return Err(KError::runtime(
                        format!("Built-in '{name}' does not accept named arguments"),
                        line,
                    ));
                }
                let res = call_builtin(name, &args, host, line)?;
                self.push(res, line)
            }
            other => Err(KError::runtime(
                format!("Value of type {} is not callable", other.type_name()),
                line,
            )),
        }
    }

    fn exec_add(&mut self, line: usize) -> Result<(), KError> {
        let b = self.pop(line)?;
        let a = self.pop(line)?;
        let res = match (a, b) {
            (Value::Int(x), Value::Int(y)) => Value::Int(
                x.checked_add(y)
                    .ok_or_else(|| KError::runtime("Integer overflow in addition", line))?,
            ),
            (Value::Float(x), Value::Float(y)) => Value::Float(x + y),
            (Value::Int(x), Value::Float(y)) => Value::Float(x as f64 + y),
            (Value::Float(x), Value::Int(y)) => Value::Float(x + y as f64),
            (Value::Text(x), Value::Text(y)) => Value::Text(format!("{x}{y}")),
            (x, y) => {
                return Err(KError::runtime(
                    format!(
                        "Cannot apply '+' to {} and {}",
                        x.type_name(),
                        y.type_name()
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
                            x.type_name(),
                            y.type_name()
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
                let fx = as_float(&x, "/", line)?;
                let fy = as_float(&y, "/", line)?;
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
                let fx = as_float(&x, "%", line)?;
                let fy = as_float(&y, "%", line)?;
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
            (x, y) => Value::Float(as_float(&x, "^", line)?.powf(as_float(&y, "^", line)?)),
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
        let res = match (a, b) {
            (Value::Int(x), Value::Int(y)) => int_cmp(x, y),
            (Value::Float(x), Value::Float(y)) => float_cmp(x, y),
            (Value::Int(x), Value::Float(y)) => float_cmp(x as f64, y),
            (Value::Float(x), Value::Int(y)) => float_cmp(x, y as f64),
            (Value::Text(x), Value::Text(y)) => text_cmp(&x, &y),
            (x, y) => {
                return Err(KError::runtime(
                    format!("Cannot compare {} and {}", x.type_name(), y.type_name()),
                    line,
                ));
            }
        };
        self.push(Value::Bool(res), line)
    }

    fn exec_in(&mut self, line: usize) -> Result<(), KError> {
        let container = self.pop(line)?;
        let needle = self.pop(line)?;
        let found = match container {
            Value::List(list) => list.borrow().iter().any(|item| item.equals(&needle)),
            Value::Text(s) => match needle {
                Value::Text(sub) => s.contains(sub.as_str()),
                other => {
                    return Err(KError::runtime(
                        format!(
                            "'in' on text requires text needle, got {}",
                            other.type_name()
                        ),
                        line,
                    ));
                }
            },
            Value::Map(map) => match needle {
                Value::Text(k) => map.borrow().contains_key(&k),
                other => {
                    return Err(KError::runtime(
                        format!("'in' on map requires text key, got {}", other.type_name()),
                        line,
                    ));
                }
            },
            other => {
                return Err(KError::runtime(
                    format!("Cannot check membership in {}", other.type_name()),
                    line,
                ));
            }
        };
        self.push(Value::Bool(found), line)
    }
}
