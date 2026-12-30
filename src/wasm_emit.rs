use crate::error::KError;
use crate::regcode::Program;
use crate::ssa::{SsaFunc, SsaId, SsaOp, SsaTerm, is_well_typed, lower_func, optimize, verify_ssa};

const WASM_MAGIC: [u8; 4] = [0x00, 0x61, 0x73, 0x6d];
const WASM_VERSION: [u8; 4] = [0x01, 0x00, 0x00, 0x00];
const TY_I32: u8 = 0x7f;
const TY_I64: u8 = 0x7e;
const TY_FUNC: u8 = 0x60;
const BLOCK_EMPTY: u8 = 0x40;

const OP_UNREACHABLE: u8 = 0x00;
const OP_BLOCK: u8 = 0x02;
const OP_LOOP: u8 = 0x03;
const OP_IF: u8 = 0x04;
const OP_ELSE: u8 = 0x05;
const OP_END: u8 = 0x0b;
const OP_BR: u8 = 0x0c;
const OP_BR_TABLE: u8 = 0x0e;
const OP_RETURN: u8 = 0x0f;
const OP_LOCAL_GET: u8 = 0x20;
const OP_LOCAL_SET: u8 = 0x21;
const OP_LOCAL_TEE: u8 = 0x22;
const OP_I32_CONST: u8 = 0x41;
const OP_I64_CONST: u8 = 0x42;
const OP_I64_EQZ: u8 = 0x50;
const OP_I64_EQ: u8 = 0x51;
const OP_I64_NE: u8 = 0x52;
const OP_I64_LT_S: u8 = 0x53;
const OP_I64_GT_S: u8 = 0x55;
const OP_I64_LE_S: u8 = 0x57;
const OP_I64_GE_S: u8 = 0x59;
const OP_I32_AND: u8 = 0x71;
const OP_I64_ADD: u8 = 0x7c;
const OP_I64_SUB: u8 = 0x7d;
const OP_I64_MUL: u8 = 0x7e;
const OP_I64_DIV_S: u8 = 0x7f;
const OP_I64_REM_S: u8 = 0x81;
const OP_I64_AND: u8 = 0x83;
const OP_I64_XOR: u8 = 0x85;
const OP_I64_EXTEND_I32_U: u8 = 0xad;

pub use crate::ssa::{is_native_i64_eligible, is_wasm_i64_eligible};

/// Emits a zero-import WebAssembly binary exporting all eligible pure `i64` functions.
pub fn emit_wasm_program(program: &Program) -> Result<Vec<u8>, KError> {
    let mut lowered = Vec::new();
    for (idx, fc) in program.funcs.iter().enumerate() {
        if idx as u32 == program.entry_func
            || fc.name.starts_with('<')
            || fc.name.starts_with("test::")
        {
            continue;
        }
        let mut ssa = lower_func(fc, program);
        let typed = is_well_typed(&ssa, fc.params.len());
        let _ = optimize(&mut ssa);
        verify_ssa(&ssa)?;
        if typed && is_wasm_i64_eligible(&ssa) {
            lowered.push(ssa);
        }
    }
    if lowered.is_empty() {
        return Err(KError::compile(
            "No pure i64 functions eligible for --target wasm",
            0,
            0,
        ));
    }
    emit_wasm_module(&lowered)
}

/// Emits a standalone WebAssembly module exporting the given pure `i64` SSA functions.
pub fn emit_wasm_module(funcs: &[SsaFunc]) -> Result<Vec<u8>, KError> {
    if funcs.is_empty() {
        return Err(KError::compile("Cannot emit empty .wasm module", 0, 0));
    }
    for f in funcs {
        verify_ssa(f)?;
        if !is_wasm_i64_eligible(f) {
            return Err(KError::compile(
                format!("Function '{}' is not pure i64 Wasm-eligible", f.name),
                0,
                0,
            ));
        }
    }

    let mut out = Vec::new();
    out.extend_from_slice(&WASM_MAGIC);
    out.extend_from_slice(&WASM_VERSION);

    // Type section (id = 1): one signature per function: (i64 * params) -> i64
    let mut type_sec = Vec::new();
    push_uleb(&mut type_sec, funcs.len() as u64);
    for f in funcs {
        type_sec.push(TY_FUNC);
        push_uleb(&mut type_sec, u64::from(f.param_len));
        type_sec.extend(std::iter::repeat_n(TY_I64, usize::from(f.param_len)));
        push_uleb(&mut type_sec, 1);
        type_sec.push(TY_I64);
    }
    push_section(&mut out, 1, &type_sec);

    // Function section (id = 3)
    let mut fn_sec = Vec::new();
    push_uleb(&mut fn_sec, funcs.len() as u64);
    for idx in 0..funcs.len() {
        push_uleb(&mut fn_sec, idx as u64);
    }
    push_section(&mut out, 3, &fn_sec);

    // Export section (id = 7)
    let mut exp_sec = Vec::new();
    push_uleb(&mut exp_sec, funcs.len() as u64);
    for (idx, f) in funcs.iter().enumerate() {
        push_name(&mut exp_sec, &f.name);
        exp_sec.push(0x00);
        push_uleb(&mut exp_sec, idx as u64);
    }
    push_section(&mut out, 7, &exp_sec);

    // Code section (id = 10)
    let mut code_sec = Vec::new();
    push_uleb(&mut code_sec, funcs.len() as u64);
    for f in funcs {
        let body = emit_func_body(f);
        push_uleb(&mut code_sec, body.len() as u64);
        code_sec.extend_from_slice(&body);
    }
    push_section(&mut out, 10, &code_sec);

    Ok(out)
}

// These run once per instruction emitted, so one shared copy of each is enough.
#[inline(never)]
fn put(buf: &mut Vec<u8>, byte: u8) {
    buf.push(byte);
}

fn emit_func_body(func: &SsaFunc) -> Vec<u8> {
    let param_count = u32::from(func.param_len);
    let reg_count = u32::from(func.max_regs);
    let ssa_count = func.insts.len() as u32;
    let reg_base = param_count;
    let ssa_base = reg_base + reg_count;
    let tmp_a = ssa_base + ssa_count;
    let tmp_b = tmp_a + 1;
    let tmp_r = tmp_b + 1;
    let pc = tmp_r + 1;

    let extra_i64 = reg_count + ssa_count + 3;
    let mut buf = Vec::new();
    push_uleb(&mut buf, 2);
    push_uleb(&mut buf, u64::from(extra_i64));
    put(&mut buf, TY_I64);
    push_uleb(&mut buf, 1);
    put(&mut buf, TY_I32);

    for p in 0..param_count {
        if p < reg_count {
            emit_local_op(&mut buf, OP_LOCAL_GET, p);
            emit_local_op(&mut buf, OP_LOCAL_SET, reg_base + p);
        }
    }

    put(&mut buf, OP_I32_CONST);
    push_sleb(&mut buf, i64::from(func.entry_bb));
    emit_local_op(&mut buf, OP_LOCAL_SET, pc);

    let n = func.blocks.len();
    put(&mut buf, OP_BLOCK);
    put(&mut buf, BLOCK_EMPTY);
    put(&mut buf, OP_LOOP);
    put(&mut buf, BLOCK_EMPTY);
    for _ in 0..n {
        put(&mut buf, OP_BLOCK);
        put(&mut buf, BLOCK_EMPTY);
    }

    emit_local_op(&mut buf, OP_LOCAL_GET, pc);
    put(&mut buf, OP_BR_TABLE);
    push_uleb(&mut buf, n as u64);
    for k in 0..n {
        push_uleb(&mut buf, k as u64);
    }
    push_uleb(&mut buf, (n + 1) as u64);

    for (k, bb) in func.blocks.iter().enumerate() {
        put(&mut buf, OP_END);
        let dispatch_depth = (n - 1 - k) as u64;
        for &id in &bb.insts {
            emit_inst(
                &mut buf,
                func.insts[id.0 as usize],
                id,
                reg_base,
                ssa_base,
                tmp_a,
                tmp_b,
                tmp_r,
            );
        }
        match bb.term {
            SsaTerm::Return(v) => {
                emit_local_op(&mut buf, OP_LOCAL_GET, ssa_base + v.0);
                put(&mut buf, OP_RETURN);
            }
            SsaTerm::Jmp(target) => {
                put(&mut buf, OP_I32_CONST);
                push_sleb(&mut buf, i64::from(target));
                emit_local_op(&mut buf, OP_LOCAL_SET, pc);
                put(&mut buf, OP_BR);
                push_uleb(&mut buf, dispatch_depth);
            }
            SsaTerm::Branch {
                cond,
                then_bb,
                else_bb,
            } => {
                emit_local_op(&mut buf, OP_LOCAL_GET, ssa_base + cond.0);
                put(&mut buf, OP_I64_EQZ);
                put(&mut buf, OP_IF);
                put(&mut buf, BLOCK_EMPTY);
                put(&mut buf, OP_I32_CONST);
                push_sleb(&mut buf, i64::from(else_bb));
                emit_local_op(&mut buf, OP_LOCAL_SET, pc);
                put(&mut buf, OP_ELSE);
                put(&mut buf, OP_I32_CONST);
                push_sleb(&mut buf, i64::from(then_bb));
                emit_local_op(&mut buf, OP_LOCAL_SET, pc);
                put(&mut buf, OP_END);
                put(&mut buf, OP_BR);
                push_uleb(&mut buf, dispatch_depth);
            }
            SsaTerm::Unreachable => put(&mut buf, OP_UNREACHABLE),
        }
    }

    put(&mut buf, OP_UNREACHABLE);
    put(&mut buf, OP_END);
    put(&mut buf, OP_END);
    put(&mut buf, OP_I64_CONST);
    push_sleb(&mut buf, 0);
    put(&mut buf, OP_END);
    buf
}

#[allow(clippy::too_many_arguments)]
fn emit_inst(
    buf: &mut Vec<u8>,
    op: SsaOp,
    id: SsaId,
    reg_base: u32,
    ssa_base: u32,
    tmp_a: u32,
    tmp_b: u32,
    tmp_r: u32,
) {
    let dst = ssa_base + id.0;
    let load_ssa = |buf: &mut Vec<u8>, x: SsaId| emit_local_op(buf, OP_LOCAL_GET, ssa_base + x.0);
    match op {
        SsaOp::Nop => {}
        SsaOp::Param(i) => {
            emit_local_op(buf, OP_LOCAL_GET, u32::from(i));
            emit_local_op(buf, OP_LOCAL_SET, dst);
        }
        SsaOp::ConstNone => {
            put(buf, OP_I64_CONST);
            push_sleb(buf, 0);
            emit_local_op(buf, OP_LOCAL_SET, dst);
        }
        SsaOp::ConstBool(b) => {
            put(buf, OP_I64_CONST);
            push_sleb(buf, i64::from(b));
            emit_local_op(buf, OP_LOCAL_SET, dst);
        }
        SsaOp::ConstInt(n) => {
            put(buf, OP_I64_CONST);
            push_sleb(buf, n);
            emit_local_op(buf, OP_LOCAL_SET, dst);
        }
        SsaOp::LoadLocal(r) => {
            emit_local_op(buf, OP_LOCAL_GET, reg_base + u32::from(r));
            emit_local_op(buf, OP_LOCAL_SET, dst);
        }
        SsaOp::StoreLocal(r, src) => {
            load_ssa(buf, src);
            emit_local_op(buf, OP_LOCAL_SET, reg_base + u32::from(r));
        }
        SsaOp::Neg(x) => {
            load_ssa(buf, x);
            emit_local_op(buf, OP_LOCAL_TEE, tmp_a);
            put(buf, OP_I64_CONST);
            push_sleb(buf, i64::MIN);
            put(buf, OP_I64_EQ);
            emit_trap_if(buf);
            put(buf, OP_I64_CONST);
            push_sleb(buf, 0);
            emit_local_op(buf, OP_LOCAL_GET, tmp_a);
            put(buf, OP_I64_SUB);
            emit_local_op(buf, OP_LOCAL_SET, dst);
        }
        SsaOp::Not(x) | SsaOp::IsNone(x) => {
            load_ssa(buf, x);
            put(buf, OP_I64_EQZ);
            put(buf, OP_I64_EXTEND_I32_U);
            emit_local_op(buf, OP_LOCAL_SET, dst);
        }
        SsaOp::IsNotNone(x) => {
            load_ssa(buf, x);
            put(buf, OP_I64_CONST);
            push_sleb(buf, 0);
            put(buf, OP_I64_NE);
            put(buf, OP_I64_EXTEND_I32_U);
            emit_local_op(buf, OP_LOCAL_SET, dst);
        }
        SsaOp::Add(a, b) => {
            load_pair(buf, a, b, ssa_base, tmp_a, tmp_b);
            emit_checked_add(buf, tmp_a, tmp_b, tmp_r, dst);
        }
        SsaOp::AddIK(a, k) => {
            load_ssa(buf, a);
            emit_local_op(buf, OP_LOCAL_SET, tmp_a);
            put(buf, OP_I64_CONST);
            push_sleb(buf, i64::from(k));
            emit_local_op(buf, OP_LOCAL_SET, tmp_b);
            emit_checked_add(buf, tmp_a, tmp_b, tmp_r, dst);
        }
        SsaOp::Sub(a, b) => {
            load_pair(buf, a, b, ssa_base, tmp_a, tmp_b);
            emit_checked_sub(buf, tmp_a, tmp_b, tmp_r, dst);
        }
        SsaOp::SubIK(a, k) => {
            load_ssa(buf, a);
            emit_local_op(buf, OP_LOCAL_SET, tmp_a);
            put(buf, OP_I64_CONST);
            push_sleb(buf, i64::from(k));
            emit_local_op(buf, OP_LOCAL_SET, tmp_b);
            emit_checked_sub(buf, tmp_a, tmp_b, tmp_r, dst);
        }
        SsaOp::Mul(a, b) => {
            load_pair(buf, a, b, ssa_base, tmp_a, tmp_b);
            emit_local_op(buf, OP_LOCAL_GET, tmp_a);
            emit_local_op(buf, OP_LOCAL_GET, tmp_b);
            put(buf, OP_I64_MUL);
            emit_local_op(buf, OP_LOCAL_SET, tmp_r);
            emit_local_op(buf, OP_LOCAL_GET, tmp_b);
            put(buf, OP_I64_CONST);
            push_sleb(buf, 0);
            put(buf, OP_I64_NE);
            put(buf, OP_IF);
            put(buf, BLOCK_EMPTY);
            emit_local_op(buf, OP_LOCAL_GET, tmp_r);
            emit_local_op(buf, OP_LOCAL_GET, tmp_b);
            put(buf, OP_I64_DIV_S);
            emit_local_op(buf, OP_LOCAL_GET, tmp_a);
            put(buf, OP_I64_NE);
            emit_trap_if(buf);
            put(buf, OP_END);
            emit_local_op(buf, OP_LOCAL_GET, tmp_r);
            emit_local_op(buf, OP_LOCAL_SET, dst);
        }
        SsaOp::Div(a, b) => {
            load_pair(buf, a, b, ssa_base, tmp_a, tmp_b);
            emit_div_mod_guards(buf, tmp_a, tmp_b);
            emit_local_op(buf, OP_LOCAL_GET, tmp_a);
            emit_local_op(buf, OP_LOCAL_GET, tmp_b);
            put(buf, OP_I64_REM_S);
            put(buf, OP_I64_CONST);
            push_sleb(buf, 0);
            put(buf, OP_I64_NE);
            emit_trap_if(buf);
            emit_local_op(buf, OP_LOCAL_GET, tmp_a);
            emit_local_op(buf, OP_LOCAL_GET, tmp_b);
            put(buf, OP_I64_DIV_S);
            emit_local_op(buf, OP_LOCAL_SET, dst);
        }
        SsaOp::Mod(a, b) => {
            load_pair(buf, a, b, ssa_base, tmp_a, tmp_b);
            emit_div_mod_guards(buf, tmp_a, tmp_b);
            emit_local_op(buf, OP_LOCAL_GET, tmp_a);
            emit_local_op(buf, OP_LOCAL_GET, tmp_b);
            put(buf, OP_I64_REM_S);
            emit_local_op(buf, OP_LOCAL_SET, dst);
        }
        SsaOp::Eq(a, b) => emit_cmp(buf, ssa_base, a, b, OP_I64_EQ, dst),
        SsaOp::NotEq(a, b) => emit_cmp(buf, ssa_base, a, b, OP_I64_NE, dst),
        SsaOp::Lt(a, b) => emit_cmp(buf, ssa_base, a, b, OP_I64_LT_S, dst),
        SsaOp::Gt(a, b) => emit_cmp(buf, ssa_base, a, b, OP_I64_GT_S, dst),
        SsaOp::LtEq(a, b) => emit_cmp(buf, ssa_base, a, b, OP_I64_LE_S, dst),
        SsaOp::GtEq(a, b) => emit_cmp(buf, ssa_base, a, b, OP_I64_GE_S, dst),
        SsaOp::LtIK(a, k) => emit_cmp_imm(buf, ssa_base, a, k, OP_I64_LT_S, dst),
        SsaOp::LeIK(a, k) => emit_cmp_imm(buf, ssa_base, a, k, OP_I64_LE_S, dst),
        SsaOp::GtIK(a, k) => emit_cmp_imm(buf, ssa_base, a, k, OP_I64_GT_S, dst),
        SsaOp::GeIK(a, k) => emit_cmp_imm(buf, ssa_base, a, k, OP_I64_GE_S, dst),
        _ => put(buf, OP_UNREACHABLE),
    }
}

fn load_pair(buf: &mut Vec<u8>, a: SsaId, b: SsaId, ssa_base: u32, tmp_a: u32, tmp_b: u32) {
    emit_local_op(buf, OP_LOCAL_GET, ssa_base + a.0);
    emit_local_op(buf, OP_LOCAL_SET, tmp_a);
    emit_local_op(buf, OP_LOCAL_GET, ssa_base + b.0);
    emit_local_op(buf, OP_LOCAL_SET, tmp_b);
}

fn emit_checked_add(buf: &mut Vec<u8>, tmp_a: u32, tmp_b: u32, tmp_r: u32, dst: u32) {
    emit_local_op(buf, OP_LOCAL_GET, tmp_a);
    emit_local_op(buf, OP_LOCAL_GET, tmp_b);
    put(buf, OP_I64_ADD);
    emit_local_op(buf, OP_LOCAL_SET, tmp_r);
    emit_local_op(buf, OP_LOCAL_GET, tmp_a);
    emit_local_op(buf, OP_LOCAL_GET, tmp_r);
    put(buf, OP_I64_XOR);
    emit_local_op(buf, OP_LOCAL_GET, tmp_b);
    emit_local_op(buf, OP_LOCAL_GET, tmp_r);
    put(buf, OP_I64_XOR);
    put(buf, OP_I64_AND);
    put(buf, OP_I64_CONST);
    push_sleb(buf, 0);
    put(buf, OP_I64_LT_S);
    emit_trap_if(buf);
    emit_local_op(buf, OP_LOCAL_GET, tmp_r);
    emit_local_op(buf, OP_LOCAL_SET, dst);
}

fn emit_checked_sub(buf: &mut Vec<u8>, tmp_a: u32, tmp_b: u32, tmp_r: u32, dst: u32) {
    emit_local_op(buf, OP_LOCAL_GET, tmp_a);
    emit_local_op(buf, OP_LOCAL_GET, tmp_b);
    put(buf, OP_I64_SUB);
    emit_local_op(buf, OP_LOCAL_SET, tmp_r);
    emit_local_op(buf, OP_LOCAL_GET, tmp_a);
    emit_local_op(buf, OP_LOCAL_GET, tmp_b);
    put(buf, OP_I64_XOR);
    emit_local_op(buf, OP_LOCAL_GET, tmp_a);
    emit_local_op(buf, OP_LOCAL_GET, tmp_r);
    put(buf, OP_I64_XOR);
    put(buf, OP_I64_AND);
    put(buf, OP_I64_CONST);
    push_sleb(buf, 0);
    put(buf, OP_I64_LT_S);
    emit_trap_if(buf);
    emit_local_op(buf, OP_LOCAL_GET, tmp_r);
    emit_local_op(buf, OP_LOCAL_SET, dst);
}

fn emit_div_mod_guards(buf: &mut Vec<u8>, tmp_a: u32, tmp_b: u32) {
    emit_local_op(buf, OP_LOCAL_GET, tmp_b);
    put(buf, OP_I64_EQZ);
    emit_trap_if(buf);
    emit_local_op(buf, OP_LOCAL_GET, tmp_a);
    put(buf, OP_I64_CONST);
    push_sleb(buf, i64::MIN);
    put(buf, OP_I64_EQ);
    emit_local_op(buf, OP_LOCAL_GET, tmp_b);
    put(buf, OP_I64_CONST);
    push_sleb(buf, -1);
    put(buf, OP_I64_EQ);
    put(buf, OP_I32_AND);
    emit_trap_if(buf);
}

fn emit_cmp(buf: &mut Vec<u8>, ssa_base: u32, a: SsaId, b: SsaId, cmp_op: u8, dst: u32) {
    emit_local_op(buf, OP_LOCAL_GET, ssa_base + a.0);
    emit_local_op(buf, OP_LOCAL_GET, ssa_base + b.0);
    put(buf, cmp_op);
    put(buf, OP_I64_EXTEND_I32_U);
    emit_local_op(buf, OP_LOCAL_SET, dst);
}

fn emit_cmp_imm(buf: &mut Vec<u8>, ssa_base: u32, a: SsaId, k: u8, cmp_op: u8, dst: u32) {
    emit_local_op(buf, OP_LOCAL_GET, ssa_base + a.0);
    put(buf, OP_I64_CONST);
    push_sleb(buf, i64::from(k));
    put(buf, cmp_op);
    put(buf, OP_I64_EXTEND_I32_U);
    emit_local_op(buf, OP_LOCAL_SET, dst);
}

fn emit_trap_if(buf: &mut Vec<u8>) {
    put(buf, OP_IF);
    put(buf, BLOCK_EMPTY);
    put(buf, OP_UNREACHABLE);
    put(buf, OP_END);
}

#[inline(never)]
fn emit_local_op(buf: &mut Vec<u8>, op: u8, idx: u32) {
    put(buf, op);
    push_uleb(buf, u64::from(idx));
}

fn push_section(out: &mut Vec<u8>, id: u8, payload: &[u8]) {
    out.push(id);
    push_uleb(out, payload.len() as u64);
    out.extend_from_slice(payload);
}

fn push_name(out: &mut Vec<u8>, s: &str) {
    push_uleb(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

#[inline(never)]
fn push_uleb(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
}

#[inline(never)]
fn push_sleb(out: &mut Vec<u8>, mut v: i64) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        let done = (v == 0 && (b & 0x40) == 0) || (v == -1 && (b & 0x40) != 0);
        if !done {
            b |= 0x80;
        }
        out.push(b);
        if done {
            break;
        }
    }
}
