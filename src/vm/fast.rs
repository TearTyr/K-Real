//! The fast interpreter loop.
//!
//! It runs the words made by `fuse` and handles only plain cases, leaving no
//! trace when it cannot: `Vm::step` then runs the same instruction in full.
//! Nothing here allocates objects, collects garbage, uses fuel or builds errors.

use super::{
    Arena, CallFrame, MAX_CALL_DEPTH, MODEL_TAG_BIT, ObjId, Vm, fast_mod_pos, floats, key_sym,
    text_test,
};
use std::rc::Rc;

use crate::fuse;
use crate::regcode::{FuncCode, Op};
use crate::value::{MOD_BIT, MOD_MATH, MapRepr, Obj, UpvalueState, Value};

/// Registers one function can name, so an 8-bit register number is always valid.
pub(super) const WINDOW: usize = 256;

/// Most instructions a function can have and still run here, so a 16-bit
/// position is always valid.
const MAX_CODE: usize = 1 << 16;

struct FastFn {
    /// Where its code starts, or 0 until it is translated.
    start: u32,
    max_regs: u32,
    params: u32,
}

/// Every function as the fast loop runs it.
pub(super) struct FastCode {
    funcs: Vec<FastFn>,
    /// The bytecode each entry of `funcs` was made from.
    from: Vec<Rc<[u32]>>,
    /// The code of all translated functions. A zero word stops the fast loop, so
    /// one comes first, for untranslated functions, and one follows each function.
    /// The end always has `MAX_CODE` spare words.
    words: Vec<u64>,
    used: usize,
}

impl FastCode {
    pub fn new() -> Self {
        Self {
            funcs: Vec::new(),
            from: Vec::new(),
            words: vec![0; MAX_CODE + 4096],
            used: 1,
        }
    }

    /// Notes function `id`, dropping an older translation of different code.
    pub fn declare(&mut self, id: usize, func: &FuncCode) {
        if matches!(self.from.get(id), Some(from) if Rc::ptr_eq(from, &func.code)) {
            return;
        }
        let entry = FastFn {
            start: 0,
            max_regs: u32::from(func.max_regs),
            params: func.params.len() as u32,
        };
        if id < self.funcs.len() {
            self.funcs[id] = entry;
            self.from[id] = Rc::clone(&func.code);
        } else {
            self.funcs.push(entry);
            self.from.push(Rc::clone(&func.code));
        }
    }

    pub fn is_ready(&self, id: u32) -> bool {
        self.funcs[id as usize].start != 0
    }

    /// Stores the translation of `id`, unless it is too long.
    pub fn add(&mut self, id: u32, code: &[u64]) -> bool {
        if code.len() >= MAX_CODE {
            return false;
        }
        let end = self.used + code.len();
        if end + 1 + MAX_CODE > self.words.len() {
            // Fresh zeroed memory costs nothing until it is used.
            let mut words = vec![0; end * 2 + MAX_CODE];
            words[..self.used].copy_from_slice(&self.words[..self.used]);
            self.words = words;
        }
        self.words[self.used..end].copy_from_slice(code);
        self.words[end] = 0;
        self.funcs[id as usize].start = self.used as u32;
        self.used = end + 1;
        true
    }

    /// Drops all translated code: it holds inline caches and depends on fuel and
    /// native calls. Functions are translated again when next needed.
    pub fn reset(&mut self) {
        for func in &mut self.funcs {
            func.start = 0;
        }
        self.used = 1;
    }

    pub fn word_mut(&mut self, id: u32, at: usize) -> Option<&mut u64> {
        match self.funcs[id as usize].start as usize {
            0 => None,
            start => self.words.get_mut(start + at),
        }
    }

    /// Whether the fast loop would only hand the instruction at `at` back.
    #[inline(always)]
    pub fn is_slow(&self, id: u32, at: usize) -> bool {
        let start = self.funcs[id as usize].start as usize;
        let Some(&[word, next]) = self.words.get(start + at..start + at + 2) else {
            return false;
        };
        let op = word as u8;
        ALWAYS_SLOW >> (op & 127) & 1 != 0 || (op == CALL_METHOD && next == fuse::NO_CACHE)
    }

    pub fn max_regs(&self, id: u32) -> usize {
        self.funcs[id as usize].max_regs as usize
    }
}

#[inline(always)]
fn code_at(words: &[u64], start: u32) -> Option<&[u64; MAX_CODE]> {
    let start = start as usize;
    words.get(start..start + MAX_CODE)?.first_chunk()
}

#[inline(always)]
fn window(regs: &mut [Value], base: usize) -> Option<&mut [Value; WINDOW]> {
    regs.get_mut(base..base + WINDOW)?.first_chunk_mut()
}

/// Picks one of the two targets that `fuse` stored after a condition.
#[inline(always)]
fn pick(word: u64, hit: bool) -> u16 {
    (word >> if hit { 32 } else { 48 }) as u16
}

/// The method called `name` of a model, for a call that sees several models.
#[inline(never)]
fn find_method(arena: &Arena, model: ObjId, name: Option<&Value>) -> Option<u32> {
    match name {
        Some(Value::Sym(name)) => arena.model_def(model)?.methods.get(name).copied(),
        _ => None,
    }
}

impl Vm {
    /// Runs until the current frame leaves `stop_depth`, giving its result, or
    /// until an instruction needs `step`, giving `None`.
    #[inline(never)]
    pub(super) fn run_fast(&mut self, stop_depth: usize) -> Option<Value> {
        let consts: &[Value] = &self.consts;
        let globals: &mut [Value] = &mut self.globals;
        let regs: &mut [Value] = &mut self.regs;
        let funcs: &[FastFn] = &self.fast.funcs;
        let words: &[u64] = &self.fast.words;
        let frames = &mut self.frames;
        let loops = &mut self.loops;
        let arena = &mut self.arena;

        let own = frames.last()?;
        let func = funcs.get(own.func_id as usize)?;
        if func.start == 0 {
            return None;
        }
        let mut code = code_at(words, func.start)?;
        let mut win = window(regs, own.base as usize)?;
        let mut ip = own.ip as u16;

        'run: loop {
            let w = code[usize::from(ip)];
            // The word `n` places further on.
            macro_rules! word {
                ($n:expr) => {
                    code[usize::from(ip.wrapping_add($n))]
                };
            }
            macro_rules! a {
                () => {
                    usize::from((w >> 8) as u8)
                };
            }
            macro_rules! b {
                () => {
                    usize::from((w >> 16) as u8)
                };
            }
            macro_rules! c {
                () => {
                    usize::from((w >> 24) as u8)
                };
            }
            macro_rules! bx {
                () => {
                    usize::from((w >> 16) as u16)
                };
            }
            macro_rules! d {
                () => {
                    (w >> 32) as u16
                };
            }
            // Register A + n, wrapped like every 8-bit register number.
            macro_rules! arg {
                ($n:expr) => {
                    win[usize::from(((w >> 8) as u8).wrapping_add($n))]
                };
            }
            macro_rules! next {
                ($val:expr) => {{
                    win[a!()] = $val;
                    ip = ip.wrapping_add(1);
                    continue 'run;
                }};
            }
            macro_rules! arith {
                ($x:expr, $y:expr, $dst:expr, $len:expr, $checked:ident, $op:tt) => {{
                    match ($x, $y) {
                        (Value::Int(i), Value::Int(j)) => {
                            let Some(v) = i.$checked(j) else { break };
                            win[$dst] = Value::Int(v);
                        }
                        (x, y) => {
                            let Some((p, q)) = floats(x, y) else { break };
                            win[$dst] = Value::Float(p $op q);
                        }
                    }
                    ip = ip.wrapping_add($len);
                    continue 'run;
                }};
            }
            macro_rules! compare {
                ($x:expr, $y:expr, $dst:expr, $word:expr, $op:tt) => {{
                    let hit = match ($x, $y) {
                        (Value::Int(i), Value::Int(j)) => i $op j,
                        (x, y) => {
                            let Some((p, q)) = floats(x, y) else { break };
                            p $op q
                        }
                    };
                    win[$dst] = Value::Bool(hit);
                    ip = pick($word, hit);
                    continue 'run;
                }};
            }
            macro_rules! flag {
                ($hit:expr) => {{
                    let hit = $hit;
                    win[a!()] = Value::Bool(hit);
                    ip = pick(w, hit);
                    continue 'run;
                }};
            }
            // The body of a `for each` step: `$slot` gets the next item.
            macro_rules! step {
                ($exit:expr, $slot:expr) => {{
                    match loops.last_mut() {
                        Some(state) if state.next < state.end => {
                            $slot = state.item();
                            state.next += 1;
                            ip = ip.wrapping_add(2);
                        }
                        Some(_) => {
                            loops.pop();
                            ip = $exit;
                        }
                        None => break,
                    }
                    continue 'run;
                }};
            }
            // The parts of `LoadK r,k ; op a,b,r`: the second word, k, R[b] and a.
            macro_rules! operands {
                () => {{
                    let n = word!(1);
                    let k = Value::Int((w as i64) >> 32);
                    // Load first: the other operand may be this same register.
                    win[a!()] = k;
                    let x = win[usize::from((n >> 16) as u8)];
                    (n, k, x, usize::from((n >> 8) as u8))
                }};
            }
            macro_rules! bits {
                (|$x:ident, $y:ident| $val:expr) => {{
                    let (Value::Module(MOD_BIT), Value::Int($x), Value::Int($y)) =
                        (win[a!()], arg!(1), arg!(2))
                    else {
                        break;
                    };
                    win[c!()] = Value::Int($val);
                    ip = ip.wrapping_add(2);
                    continue 'run;
                }};
            }

            // Only the two call instructions leave the match, with the callee,
            // its closure, the first argument's register, the argument count and
            // the instruction length.
            let (target, closure, first, argc, len) = match w as u8 & 127 {
                LOAD_K => {
                    let Some(&val) = consts.get(bx!()) else { break };
                    next!(val)
                }
                LOAD_G => {
                    let Some(&val) = globals.get(bx!()) else {
                        break;
                    };
                    if matches!(val, Value::Uninit) {
                        break;
                    }
                    next!(val)
                }
                STORE_G => {
                    let g = bx!();
                    let (Some(slot), Some(&false)) =
                        (globals.get_mut(g), self.global_consts.get(g))
                    else {
                        break;
                    };
                    *slot = win[a!()];
                    ip = ip.wrapping_add(1);
                    continue;
                }
                MOVE => next!(win[b!()]),
                LOAD_NONE => next!(Value::None),
                ADD => arith!(win[b!()], win[c!()], a!(), 1, checked_add, +),
                SUB => arith!(win[b!()], win[c!()], a!(), 1, checked_sub, -),
                MUL => arith!(win[b!()], win[c!()], a!(), 1, checked_mul, *),
                ADD_IK => arith!(win[b!()], Value::Int(c!() as i64), a!(), 1, checked_add, +),
                SUB_IK => arith!(win[b!()], Value::Int(c!() as i64), a!(), 1, checked_sub, -),
                DIV => match floats(win[b!()], win[c!()]) {
                    Some((p, q)) if q != 0.0 => next!(Value::Float(p / q)),
                    _ => break,
                },
                MOD => match (win[b!()], win[c!()]) {
                    (Value::Int(i), Value::Int(j)) if j > 0 => {
                        next!(Value::Int(fast_mod_pos(i, j)))
                    }
                    _ => break,
                },
                LT => compare!(win[b!()], win[c!()], a!(), w, <),
                GT => compare!(win[b!()], win[c!()], a!(), w, >),
                LT_EQ => compare!(win[b!()], win[c!()], a!(), w, <=),
                GT_EQ => compare!(win[b!()], win[c!()], a!(), w, >=),
                LT_IK => compare!(win[b!()], Value::Int(c!() as i64), a!(), w, <),
                GT_IK => compare!(win[b!()], Value::Int(c!() as i64), a!(), w, >),
                LE_IK => compare!(win[b!()], Value::Int(c!() as i64), a!(), w, <=),
                GE_IK => compare!(win[b!()], Value::Int(c!() as i64), a!(), w, >=),
                EQ | NOT_EQ => {
                    let same = match (win[b!()], win[c!()]) {
                        (Value::Int(i), Value::Int(j)) => i == j,
                        (x, y) => arena.values_equal(x, y, &self.intern, &self.shapes),
                    };
                    flag!(same == (w as u8 == EQ))
                }
                IS_NONE => flag!(matches!(win[b!()], Value::None)),
                IS_NOT_NONE => flag!(!matches!(win[b!()], Value::None)),
                NOT => next!(Value::Bool(!arena.is_truthy(win[b!()], &self.intern))),
                JMP => {
                    ip = d!();
                    continue;
                }
                JMP_IF_FALSE => {
                    let hit = match win[a!()] {
                        Value::Bool(hit) => hit,
                        other => arena.is_truthy(other, &self.intern),
                    };
                    ip = pick(w, hit);
                    continue;
                }
                JMP_IF_SET => {
                    ip = match win[a!()] {
                        Value::Uninit => ip.wrapping_add(2),
                        _ => d!(),
                    };
                    continue;
                }
                fuse::JMP_STEP => {
                    ip = d!();
                    let w = word!(0);
                    step!((w >> 32) as u16, win[usize::from((w >> 16) as u8)])
                }
                STEP_ITER => step!(d!(), win[b!()]),
                STEP_REPEAT => {
                    match loops.last_mut() {
                        Some(state) if state.next < state.end => {
                            state.next += 1;
                            ip = ip.wrapping_add(2);
                        }
                        Some(_) => {
                            loops.pop();
                            ip = d!();
                        }
                        None => break,
                    }
                    continue;
                }
                fuse::STEP_G => {
                    let g = bx!();
                    let (Some(slot), Some(&false)) =
                        (globals.get_mut(g), self.global_consts.get(g))
                    else {
                        break;
                    };
                    step!(d!(), *slot)
                }
                fuse::K_ADD => {
                    let (_, k, x, dst) = operands!();
                    arith!(x, k, dst, 2, checked_add, +)
                }
                fuse::K_SUB => {
                    let (_, k, x, dst) = operands!();
                    arith!(x, k, dst, 2, checked_sub, -)
                }
                fuse::K_MUL => {
                    let (_, k, x, dst) = operands!();
                    arith!(x, k, dst, 2, checked_mul, *)
                }
                fuse::K_LT => {
                    let (n, k, x, dst) = operands!();
                    compare!(x, k, dst, n, <)
                }
                fuse::K_MOD => {
                    let (_, k, x, dst) = operands!();
                    let (Value::Int(i), Value::Int(k)) = (x, k) else {
                        break;
                    };
                    if k <= 0 {
                        break;
                    }
                    win[dst] = Value::Int(fast_mod_pos(i, k));
                    ip = ip.wrapping_add(2);
                    continue;
                }
                fuse::K_EQ => {
                    let (n, k, x, dst) = operands!();
                    let (Value::Int(i), Value::Int(k)) = (x, k) else {
                        break;
                    };
                    win[dst] = Value::Bool(i == k);
                    ip = pick(n, i == k);
                    continue;
                }
                fuse::INC_G => {
                    let g = bx!();
                    let n = word!(1);
                    if self.global_consts.get(g) != Some(&false) {
                        break;
                    }
                    let Some(Value::Int(slot)) = globals.get_mut(g) else {
                        break;
                    };
                    let old = *slot;
                    let Some(sum) = old.checked_add(((n >> 24) & 0xff) as i64) else {
                        break;
                    };
                    *slot = sum;
                    win[a!()] = Value::Int(old);
                    win[usize::from((n >> 8) as u8)] = Value::Int(sum);
                    ip = ip.wrapping_add(3);
                    continue;
                }
                fuse::G_K_LT => {
                    let (n, m) = (word!(1), word!(2));
                    let Some(&Value::Int(i)) = globals.get(bx!()) else {
                        break;
                    };
                    let k = (w as i64) >> 32;
                    win[a!()] = Value::Int(i);
                    win[usize::from((n >> 8) as u8)] = Value::Int(k);
                    win[usize::from((m >> 8) as u8)] = Value::Bool(i < k);
                    ip = pick(m, i < k);
                    continue;
                }
                fuse::G2 => {
                    let (Some(&x), Some(&y)) =
                        (globals.get(bx!()), globals.get((w >> 48) as usize))
                    else {
                        break;
                    };
                    if matches!(x, Value::Uninit) || matches!(y, Value::Uninit) {
                        break;
                    }
                    win[a!()] = x;
                    win[usize::from((w >> 40) as u8)] = y;
                    ip = ip.wrapping_add(2);
                    continue;
                }
                GET_FIELD | SET_FIELD => {
                    let set = w as u8 == SET_FIELD;
                    let Value::Obj(id) = win[if set { a!() } else { b!() }] else {
                        break;
                    };
                    let (tag, slots) = match arena.get_mut(id) {
                        Some(Obj::Instance(inst)) => {
                            (MODEL_TAG_BIT | inst.model_id.0, &mut inst.fields)
                        }
                        Some(Obj::Map(MapRepr::Shaped { shape, slots })) => (shape.0, slots),
                        _ => break,
                    };
                    let cache = word!(1);
                    if cache as u32 != tag {
                        break;
                    }
                    let Some(slot) = slots.get_mut((cache >> 32) as usize) else {
                        break;
                    };
                    if set {
                        *slot = win[b!()];
                    } else {
                        win[a!()] = *slot;
                    }
                    ip = ip.wrapping_add(2);
                    continue;
                }
                GET_INDEX => {
                    let Value::Obj(id) = win[b!()] else { break };
                    match (arena.get(id), win[c!()]) {
                        (Some(Obj::List(list)), Value::Int(i)) => {
                            let Some(&val) = usize::try_from(i).ok().and_then(|i| list.get(i))
                            else {
                                break;
                            };
                            next!(val)
                        }
                        (Some(Obj::Map(map)), key) => {
                            let sym = key_sym(key, arena, &self.intern, &mut self.last_key);
                            let Some(val) = sym.and_then(|sym| map.get(sym, &self.shapes)) else {
                                break;
                            };
                            next!(val)
                        }
                        _ => break,
                    }
                }
                SET_INDEX => {
                    let Value::Obj(id) = win[a!()] else { break };
                    let val = win[c!()];
                    match win[b!()] {
                        Value::Int(i) => {
                            let (Some(Obj::List(list)), Ok(i)) =
                                (arena.get_mut(id), usize::try_from(i))
                            else {
                                break;
                            };
                            let Some(slot) = list.get_mut(i) else { break };
                            *slot = val;
                        }
                        key => {
                            let sym = key_sym(key, arena, &self.intern, &mut self.last_key);
                            let (Some(Obj::Map(map)), Some(sym)) = (arena.get_mut(id), sym) else {
                                break;
                            };
                            map.insert(sym, val, &mut self.shapes);
                        }
                    }
                    ip = ip.wrapping_add(1);
                    continue;
                }
                LOAD_UPVAL | STORE_UPVAL => {
                    let Some(own) = frames.last() else { break };
                    let cell = own.closure.and_then(|id| match arena.get(id) {
                        Some(Obj::Closure { upvalues, .. }) => upvalues.get(b!()).copied(),
                        _ => None,
                    });
                    let Some(Obj::Upvalue(cell)) = cell.and_then(|id| arena.get_mut(id)) else {
                        break;
                    };
                    let mine = win[a!()];
                    let slot = match cell {
                        UpvalueState::Closed(val) => val,
                        UpvalueState::Open(at) => {
                            let Some(slot) = regs.get_mut(*at) else { break };
                            slot
                        }
                    };
                    let val = if w as u8 == LOAD_UPVAL {
                        *slot
                    } else {
                        *slot = mine;
                        mine
                    };
                    let Some(same) = window(regs, own.base as usize) else {
                        break;
                    };
                    win = same;
                    next!(val)
                }
                fuse::LIST_ADD => {
                    let Value::Obj(id) = win[a!()] else { break };
                    match arena.get_mut(id) {
                        Some(Obj::List(list)) if list.len() < list.capacity() => {
                            list.push(arg!(1));
                        }
                        _ => break,
                    }
                    win[c!()] = Value::None;
                    ip = ip.wrapping_add(2);
                    continue;
                }
                fuse::LIST_POP => {
                    let Value::Obj(id) = win[a!()] else { break };
                    let Some(Obj::List(list)) = arena.get_mut(id) else {
                        break;
                    };
                    let Some(val) = list.pop() else { break };
                    win[c!()] = val;
                    ip = ip.wrapping_add(2);
                    continue;
                }
                fuse::MAP_GET => {
                    let Value::Obj(id) = win[a!()] else { break };
                    let Some(Obj::Map(map)) = arena.get(id) else {
                        break;
                    };
                    let sym = key_sym(arg!(1), arena, &self.intern, &mut self.last_key);
                    let Some(sym) = sym else { break };
                    win[c!()] = map.get(sym, &self.shapes).unwrap_or(arg!(2));
                    ip = ip.wrapping_add(2);
                    continue;
                }
                fuse::SQRT => match (win[a!()], arg!(1)) {
                    (Value::Module(MOD_MATH), Value::Float(x)) if x >= 0.0 => {
                        win[c!()] = Value::Float(x.sqrt());
                        ip = ip.wrapping_add(2);
                        continue;
                    }
                    _ => break,
                },
                fuse::FLOOR => match (win[a!()], arg!(1)) {
                    (Value::Module(MOD_MATH), Value::Float(x)) => {
                        let whole = x.floor();
                        if !(-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0)
                            .contains(&whole)
                        {
                            break;
                        }
                        win[c!()] = Value::Int(whole as i64);
                        ip = ip.wrapping_add(2);
                        continue;
                    }
                    _ => break,
                },
                fuse::BIT_AND => bits!(|x, y| x & y),
                fuse::BIT_OR => bits!(|x, y| x | y),
                fuse::BIT_XOR => bits!(|x, y| x ^ y),
                fuse::BIT_SHL => bits!(|x, y| {
                    if !(0..64).contains(&y) {
                        break;
                    }
                    ((x as u64) << y) as i64
                }),
                fuse::BIT_SHR => bits!(|x, y| {
                    if !(0..64).contains(&y) {
                        break;
                    }
                    ((x as u64) >> y) as i64
                }),
                fuse::TEXT_TEST => {
                    let name = consts.get((w >> 32) as usize);
                    let (Some(hay), Some(needle), Some(&Value::Sym(name))) = (
                        arena.bytes_of(win[a!()], &self.intern),
                        arena.bytes_of(arg!(1), &self.intern),
                        name,
                    ) else {
                        break;
                    };
                    win[c!()] = Value::Bool(text_test(name, &self.method_syms, hay, needle));
                    ip = ip.wrapping_add(2);
                    continue;
                }
                CALL_POS => match win[a!()] {
                    Value::Fn(id) => (id.0, None, a!() + 1, b!(), 1),
                    Value::Obj(id) => match arena.get(id) {
                        Some(Obj::Closure { func_id, .. }) => {
                            (*func_id, Some(id), a!() + 1, b!(), 1)
                        }
                        _ => break,
                    },
                    Value::Builtin(0) if b!() == 1 => {
                        let val = arg!(1);
                        let Value::Obj(id) = val else { break };
                        let len = match arena.get(id) {
                            Some(Obj::List(list)) => list.len(),
                            _ => match arena.char_len(val, &self.intern) {
                                Some(len) => len,
                                None => break,
                            },
                        };
                        win[c!()] = Value::Int(len as i64);
                        ip = ip.wrapping_add(1);
                        continue;
                    }
                    _ => break,
                },
                CALL_METHOD => {
                    let Value::Obj(id) = win[a!()] else { break };
                    let Some(Obj::Instance(inst)) = arena.get(id) else {
                        break;
                    };
                    let cache = word!(1);
                    let target = if cache as u32 == inst.model_id.0 {
                        (cache >> 32) as u32
                    } else {
                        let name = consts.get((w >> 32) as usize);
                        match find_method(arena, inst.model_id, name) {
                            Some(id) if cache != fuse::NO_CACHE => id,
                            _ => break,
                        }
                    };
                    (target, None, a!(), b!() + 1, 2)
                }
                RETURN | fuse::RETURN_PLAIN => {
                    let [.., caller, own] = frames.as_slice() else {
                        break;
                    };
                    if frames.len() <= stop_depth + 1 {
                        break;
                    }
                    if w as u8 == RETURN
                        && (self.handlers.len() != own.handler_base as usize
                            || loops.len() != own.loop_base as usize
                            || !self.open_upvalues.is_empty())
                    {
                        break;
                    }
                    let Some(func) = funcs.get(caller.func_id as usize) else {
                        break;
                    };
                    let val = win[a!()];
                    let (Some(outer_code), Some(outer)) = (
                        code_at(words, func.start),
                        window(regs, caller.base as usize),
                    ) else {
                        break;
                    };
                    if func.start == 0 {
                        break;
                    }
                    outer[usize::from(own.ret_reg)] = val;
                    win = outer;
                    code = outer_code;
                    ip = caller.ip as u16;
                    frames.pop();
                    continue;
                }
                // Naming every other number lets the compiler skip a range check.
                0 | 4 | 7 | 8 | 9 | 10 | 11 | 14 | 23 | 30 | 32 | 33 | 34 | 35 | 36 | 37 | 38
                | 48 | 49 | 52 | 56 | 59 | 61 | 62 | 63 | 64 | 65 | 89 | 90 | 91 | 92 | 93 | 94
                | 95 | 96 | 97 | 98 | 99 | 100 | 101 | 102 | 103 | 104 | 105 | 106 | 107 | 108
                | 109 | 110 | 111 | 112 | 113 | 114 | 115 | 116 | 117 | 118 | 119 | 120 | 121
                | 122 | 123 | 124 | 125 | 126 | 127 => break,
                _ => return None,
            };

            // The arguments are already where the callee expects them: its registers
            // start at the first one. Nothing above them is in use here, because
            // calls are compiled with their operands on top.
            let depth = frames.len();
            let (Some(func), Some(own)) = (funcs.get(target as usize), frames.last_mut()) else {
                break;
            };
            if func.params as usize != argc || depth >= MAX_CALL_DEPTH {
                break;
            }
            let inner = own.base as usize + first;
            let (Some(inner_code), Some(fresh)) = (code_at(words, func.start), window(regs, inner))
            else {
                break;
            };
            if let Some(rest) = fresh.get_mut(argc..func.max_regs as usize) {
                rest.fill(Value::None);
            }
            own.ip = u32::from(ip.wrapping_add(len));
            frames.push(CallFrame {
                func_id: target,
                ip: 0,
                base: inner as u32,
                handler_base: self.handlers.len() as u32,
                loop_base: loops.len() as u32,
                closure,
                ret_reg: (w >> 24) as u8,
            });
            win = fresh;
            code = inner_code;
            ip = 0;
        }

        if let Some(own) = frames.last_mut() {
            own.ip = u32::from(ip);
            let max = funcs.get(own.func_id as usize).map_or(0, |f| f.max_regs);
            self.reg_top = (own.base + max) as usize;
        }
        None
    }
}

/// Common instructions with no fast version, as a set of bits.
const ALWAYS_SLOW: u128 = 1 << Op::BuildList as u8
    | 1 << Op::BuildMap as u8
    | 1 << Op::Concat as u8
    | 1 << Op::CallNamed as u8
    | 1 << Op::EnterIter as u8
    | 1 << Op::Print as u8
    | 1 << fuse::SLOW;

const ADD: u8 = Op::Add as u8;
const ADD_IK: u8 = Op::AddIK as u8;
const CALL_METHOD: u8 = Op::CallMethod as u8;
const CALL_POS: u8 = Op::CallPos as u8;
const DIV: u8 = Op::Div as u8;
const EQ: u8 = Op::Eq as u8;
const GET_FIELD: u8 = Op::GetField as u8;
const GET_INDEX: u8 = Op::GetIndex as u8;
const GE_IK: u8 = Op::GeIK as u8;
const GT: u8 = Op::Gt as u8;
const GT_EQ: u8 = Op::GtEq as u8;
const GT_IK: u8 = Op::GtIK as u8;
const IS_NONE: u8 = Op::IsNone as u8;
const IS_NOT_NONE: u8 = Op::IsNotNone as u8;
const JMP: u8 = Op::Jmp as u8;
const JMP_IF_FALSE: u8 = Op::JmpIfFalse as u8;
const JMP_IF_SET: u8 = Op::JmpIfSet as u8;
const LE_IK: u8 = Op::LeIK as u8;
const LOAD_G: u8 = Op::LoadG as u8;
const LOAD_K: u8 = Op::LoadK as u8;
const LOAD_NONE: u8 = Op::LoadNone as u8;
const LOAD_UPVAL: u8 = Op::LoadUpval as u8;
const LT: u8 = Op::Lt as u8;
const LT_EQ: u8 = Op::LtEq as u8;
const LT_IK: u8 = Op::LtIK as u8;
const MOD: u8 = Op::Mod as u8;
const MOVE: u8 = Op::Move as u8;
const MUL: u8 = Op::Mul as u8;
const NOT: u8 = Op::Not as u8;
const NOT_EQ: u8 = Op::NotEq as u8;
const RETURN: u8 = Op::Return as u8;
const SET_FIELD: u8 = Op::SetField as u8;
const SET_INDEX: u8 = Op::SetIndex as u8;
const STEP_ITER: u8 = Op::StepIter as u8;
const STEP_REPEAT: u8 = Op::StepRepeat as u8;
const STORE_G: u8 = Op::StoreG as u8;
const STORE_UPVAL: u8 = Op::StoreUpval as u8;
const SUB: u8 = Op::Sub as u8;
const SUB_IK: u8 = Op::SubIK as u8;
