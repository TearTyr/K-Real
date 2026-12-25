use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::Host;
use crate::bytecode::{CompiledProgram, OpCode};
use crate::error::KError;
use crate::value::{Instance, ModelDef, OrderedMap, Value};

const MAX_CALL_DEPTH: usize = 256;
const MAX_STACK_SIZE: usize = 16_384;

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

pub struct Vm<'a> {
    program: CompiledProgram,
    host: &'a mut dyn Host,
    stack: Vec<Value>,
    globals: HashMap<String, Value>,
    global_consts: HashSet<String>,
    frames: Vec<CallFrame>,
    handlers: Vec<ExceptionHandler>,
}

impl<'a> Vm<'a> {
    pub fn new(program: CompiledProgram, host: &'a mut dyn Host) -> Self {
        let mut globals = HashMap::new();
        for name in ["len", "type_of", "text", "num", "range"] {
            globals.insert(name.to_string(), Value::Builtin(name));
        }
        let entry_chunk = program.entry_chunk;
        Self {
            program,
            host,
            stack: Vec::with_capacity(64),
            globals,
            global_consts: HashSet::new(),
            frames: vec![CallFrame {
                chunk_id: entry_chunk,
                ip: 0,
                locals: HashMap::new(),
                local_consts: HashSet::new(),
                loops: Vec::new(),
                handler_base: 0,
            }],
            handlers: Vec::new(),
        }
    }

    pub fn run(&mut self) -> Result<Value, KError> {
        while !self.frames.is_empty() {
            let (chunk_id, ip) = match self.frames.last() {
                Some(f) => (f.chunk_id, f.ip),
                None => break,
            };
            let chunk = &self.program.chunks[chunk_id];
            if ip >= chunk.code.len() {
                self.frames.pop();
                continue;
            }
            let op = chunk.code[ip].clone();
            let line = chunk.lines[ip];
            if let Some(frame) = self.frames.last_mut() {
                frame.ip += 1;
            }

            if let Err(err) = self.exec_op(op, line) {
                self.recover(err)?;
            }
        }
        Ok(self.stack.pop().unwrap_or(Value::None))
    }

    /// Unwinds to the nearest `catch`, or returns the error if there is none.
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

    /// Binds a loop variable, `catch` name or parameter default:
    /// global at the top level, local inside a function.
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

    fn exec_op(&mut self, op: OpCode, line: usize) -> Result<(), KError> {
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
                match joined.as_str() {
                    "math" => {
                        self.globals.insert(joined, Value::Module("math"));
                    }
                    "web.dom" | "sys.fs" => {
                        return Err(KError::runtime(
                            format!("Module '{joined}' is planned for K-Real v0.2"),
                            line,
                        ));
                    }
                    _ => {
                        return Err(KError::runtime(format!("Unknown module '{joined}'"), line));
                    }
                }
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
                let res = self.call_method(obj, &method, args, line)?;
                self.push(res, line)?;
            }
            OpCode::Call(arg_names) => {
                let start = self.stack.len().saturating_sub(arg_names.len());
                let args: Vec<Value> = self.stack.drain(start..).collect();
                let callee = self.pop(line)?;
                self.call_value(callee, arg_names, args, line)?;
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
                self.host.write_out(&format!("{}\n", val.display_raw()));
            }
            OpCode::Show => {
                let val = self.pop(line)?;
                let elapsed = self.host.elapsed_ms();
                let depth = self.frames.len().saturating_sub(1);
                let out = format!(
                    "[{elapsed:.3}ms] [line:{line}] [depth:{depth}] [{}] {}\n",
                    val.type_name(),
                    val.display_debug()
                );
                self.host.write_out(&out);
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

    fn call_method(
        &self,
        obj: Value,
        method: &str,
        args: Vec<Value>,
        line: usize,
    ) -> Result<Value, KError> {
        match obj {
            Value::List(list) => match method {
                "add" => {
                    expect_argc(method, 1, args.len(), line)?;
                    list.borrow_mut().push(args[0].clone());
                    Ok(Value::None)
                }
                "pop" => {
                    expect_argc(method, 0, args.len(), line)?;
                    list.borrow_mut()
                        .pop()
                        .ok_or_else(|| KError::runtime("Cannot pop from empty list", line))
                }
                "len" => {
                    expect_argc(method, 0, args.len(), line)?;
                    Ok(Value::Int(list.borrow().len() as i64))
                }
                "get" => {
                    expect_argc(method, 1, args.len(), line)?;
                    let i = as_int(&args[0], method, line)?;
                    let b = list.borrow();
                    let pos = resolve_index(i, b.len(), line)?;
                    Ok(b[pos].clone())
                }
                _ => Err(KError::runtime(
                    format!("list has no method '{method}'"),
                    line,
                )),
            },
            Value::Text(s) => match method {
                "len" => {
                    expect_argc(method, 0, args.len(), line)?;
                    Ok(Value::Int(s.chars().count() as i64))
                }
                "upper" => {
                    expect_argc(method, 0, args.len(), line)?;
                    Ok(Value::Text(s.to_uppercase()))
                }
                "lower" => {
                    expect_argc(method, 0, args.len(), line)?;
                    Ok(Value::Text(s.to_lowercase()))
                }
                "contains" => {
                    expect_argc(method, 1, args.len(), line)?;
                    match &args[0] {
                        Value::Text(sub) => Ok(Value::Bool(s.contains(sub.as_str()))),
                        other => Err(KError::runtime(
                            format!("contains() expects text, got {}", other.type_name()),
                            line,
                        )),
                    }
                }
                _ => Err(KError::runtime(
                    format!("text has no method '{method}'"),
                    line,
                )),
            },
            Value::Map(map) => match method {
                "len" => {
                    expect_argc(method, 0, args.len(), line)?;
                    Ok(Value::Int(map.borrow().len() as i64))
                }
                "keys" => {
                    expect_argc(method, 0, args.len(), line)?;
                    Ok(Value::List(Rc::new(RefCell::new(map.borrow().keys()))))
                }
                "has" => {
                    expect_argc(method, 1, args.len(), line)?;
                    match &args[0] {
                        Value::Text(k) => Ok(Value::Bool(map.borrow().contains_key(k))),
                        other => Err(KError::runtime(
                            format!("has() expects text key, got {}", other.type_name()),
                            line,
                        )),
                    }
                }
                _ => Err(KError::runtime(
                    format!("map has no method '{method}'"),
                    line,
                )),
            },
            Value::Module("math") => call_math(method, &args, line),
            other => Err(KError::runtime(
                format!("{} has no method '{method}'", other.type_name()),
                line,
            )),
        }
    }

    fn call_value(
        &mut self,
        callee: Value,
        arg_names: Vec<Option<String>>,
        args: Vec<Value>,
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
                // Build in declaration order so `show` output is predictable.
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
                let res = call_builtin(name, &args, line)?;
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
                // `checked_rem` is None for i64::MIN and -1, where `%` would panic.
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

fn resolve_index(i: i64, len: usize, line: usize) -> Result<usize, KError> {
    let resolved = if i < 0 {
        (len as i64).checked_add(i)
    } else {
        Some(i)
    };
    match resolved {
        Some(pos) if pos >= 0 && (pos as usize) < len => Ok(pos as usize),
        _ => Err(KError::runtime(
            format!("Index {i} out of bounds for length {len}"),
            line,
        )),
    }
}

fn expect_argc(name: &str, expected: usize, got: usize, line: usize) -> Result<(), KError> {
    if expected != got {
        return Err(KError::runtime(
            format!("'{name}' expected {expected} argument(s), got {got}"),
            line,
        ));
    }
    Ok(())
}

fn as_int(val: &Value, ctx: &str, line: usize) -> Result<i64, KError> {
    match val {
        Value::Int(n) => Ok(*n),
        other => Err(KError::runtime(
            format!("'{ctx}' expected int, got {}", other.type_name()),
            line,
        )),
    }
}

fn as_float(val: &Value, ctx: &str, line: usize) -> Result<f64, KError> {
    match val {
        Value::Int(n) => Ok(*n as f64),
        Value::Float(f) => Ok(*f),
        other => Err(KError::runtime(
            format!("'{ctx}' expected number, got {}", other.type_name()),
            line,
        )),
    }
}

fn call_builtin(name: &str, args: &[Value], line: usize) -> Result<Value, KError> {
    match name {
        "len" => {
            expect_argc("len", 1, args.len(), line)?;
            match &args[0] {
                Value::List(l) => Ok(Value::Int(l.borrow().len() as i64)),
                Value::Text(s) => Ok(Value::Int(s.chars().count() as i64)),
                Value::Map(m) => Ok(Value::Int(m.borrow().len() as i64)),
                other => Err(KError::runtime(
                    format!("len() unsupported for {}", other.type_name()),
                    line,
                )),
            }
        }
        "type_of" => {
            expect_argc("type_of", 1, args.len(), line)?;
            Ok(Value::Text(args[0].type_name().to_string()))
        }
        "text" => {
            expect_argc("text", 1, args.len(), line)?;
            Ok(Value::Text(args[0].display_raw()))
        }
        "num" => {
            expect_argc("num", 1, args.len(), line)?;
            match &args[0] {
                Value::Int(n) => Ok(Value::Int(*n)),
                Value::Float(f) => Ok(Value::Float(*f)),
                Value::Text(s) => {
                    let trimmed = s.trim();
                    if let Ok(n) = trimmed.parse::<i64>() {
                        Ok(Value::Int(n))
                    } else if let Ok(f) = trimmed.parse::<f64>() {
                        Ok(Value::Float(f))
                    } else {
                        Err(KError::runtime(
                            format!("Cannot convert '{s}' to number"),
                            line,
                        ))
                    }
                }
                other => Err(KError::runtime(
                    format!("Cannot convert {} to number", other.type_name()),
                    line,
                )),
            }
        }
        "range" => {
            let (start, end) = match args.len() {
                1 => (0, as_int(&args[0], "range", line)?),
                2 => (
                    as_int(&args[0], "range", line)?,
                    as_int(&args[1], "range", line)?,
                ),
                got => {
                    return Err(KError::runtime(
                        format!("range() expected 1 or 2 arguments, got {got}"),
                        line,
                    ));
                }
            };
            if end.saturating_sub(start) > 1_000_000 {
                return Err(KError::runtime(
                    "range() size limit (1,000,000) exceeded",
                    line,
                ));
            }
            let items: Vec<Value> = (start..end).map(Value::Int).collect();
            Ok(Value::List(Rc::new(RefCell::new(items))))
        }
        _ => Err(KError::runtime(format!("Unknown built-in '{name}'"), line)),
    }
}

fn call_math(method: &str, args: &[Value], line: usize) -> Result<Value, KError> {
    match method {
        "abs" => {
            expect_argc("math.abs", 1, args.len(), line)?;
            match args[0] {
                Value::Int(n) => {
                    Ok(Value::Int(n.checked_abs().ok_or_else(|| {
                        KError::runtime("Integer overflow in math.abs", line)
                    })?))
                }
                Value::Float(f) => Ok(Value::Float(f.abs())),
                ref other => Err(KError::runtime(
                    format!("math.abs expects number, got {}", other.type_name()),
                    line,
                )),
            }
        }
        "sqrt" => {
            expect_argc("math.sqrt", 1, args.len(), line)?;
            let x = as_float(&args[0], "math.sqrt", line)?;
            if x < 0.0 {
                return Err(KError::runtime(
                    "math.sqrt domain error: negative input",
                    line,
                ));
            }
            Ok(Value::Float(x.sqrt()))
        }
        "floor" => {
            expect_argc("math.floor", 1, args.len(), line)?;
            let x = as_float(&args[0], "math.floor", line)?;
            Ok(Value::Int(x.floor() as i64))
        }
        "ceil" => {
            expect_argc("math.ceil", 1, args.len(), line)?;
            let x = as_float(&args[0], "math.ceil", line)?;
            Ok(Value::Int(x.ceil() as i64))
        }
        "round" => {
            expect_argc("math.round", 1, args.len(), line)?;
            let x = as_float(&args[0], "math.round", line)?;
            Ok(Value::Int(x.round() as i64))
        }
        "min" => {
            expect_argc("math.min", 2, args.len(), line)?;
            let a = as_float(&args[0], "math.min", line)?;
            let b = as_float(&args[1], "math.min", line)?;
            Ok(if a <= b {
                args[0].clone()
            } else {
                args[1].clone()
            })
        }
        "max" => {
            expect_argc("math.max", 2, args.len(), line)?;
            let a = as_float(&args[0], "math.max", line)?;
            let b = as_float(&args[1], "math.max", line)?;
            Ok(if a >= b {
                args[0].clone()
            } else {
                args[1].clone()
            })
        }
        "pow" => {
            expect_argc("math.pow", 2, args.len(), line)?;
            let a = as_float(&args[0], "math.pow", line)?;
            let b = as_float(&args[1], "math.pow", line)?;
            Ok(Value::Float(a.powf(b)))
        }
        _ => Err(KError::runtime(
            format!("math has no function '{method}'"),
            line,
        )),
    }
}
