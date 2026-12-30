use std::fmt::Write;

use crate::error::KError;
use crate::lir::{LirFunc, LirLoc};
use crate::ssa::{SsaId, SsaOp, SsaTerm, is_native_i64_eligible};

// SysV AMD64 ABI: args rdi(7), rsi(6), rdx(2), rcx(1), r8(8), r9(9); ret rax(0).
// Scratch: rax(0), rcx(1), rdx(2), r10(10), r11(11).
// Callee-saved: rbx(3), r12(12), r13(13), r14(14), r15(15).
const RAX: u8 = 0;
const RDX: u8 = 2;
const R10: u8 = 10;
const R11: u8 = 11;
const ARG_REGS: [u8; 6] = [7, 6, 2, 1, 8, 9];
const CALLEE_REGS: [u8; 5] = [3, 12, 13, 14, 15];

const CC_O: u8 = 0x00;
const CC_E: u8 = 0x04;
const CC_NE: u8 = 0x05;
const CC_L: u8 = 0x0c;
const CC_GE: u8 = 0x0d;
const CC_LE: u8 = 0x0e;
const CC_G: u8 = 0x0f;

#[derive(Clone, Copy)]
enum Label {
    Entry,
    Block(usize),
    Epilogue,
    Trap,
}

struct PendingFixup {
    disp_off: usize,
    next_off: usize,
    label: Label,
}

/// Emits position-independent SysV AMD64 (x86-64) machine code for a pure `i64` LIR function.
/// Uses hardware overflow flags (`add`/`sub`/`imul`/`neg` + `jo`) and terminates traps with `ud2`.
pub fn emit_x64_func(lir: &LirFunc) -> Result<Vec<u8>, KError> {
    emit(lir, false)
}

/// Like [`emit_x64_func`], but for functions of at most one parameter that must never crash:
/// the code takes `(arg, depth)` and returns `(value, trapped)` in `rax:rdx`.
pub fn emit_x64_checked(lir: &LirFunc) -> Result<Vec<u8>, KError> {
    emit(lir, true)
}

fn emit(lir: &LirFunc, checked: bool) -> Result<Vec<u8>, KError> {
    if !is_native_i64_eligible(&lir.ssa) {
        return Err(KError::compile(
            format!("Function '{}' is not pure i64 x86-64-eligible", lir.name),
            0,
            0,
        ));
    }
    if checked && lir.param_len > 1 {
        return Err(KError::compile(
            "checked code takes at most one parameter",
            0,
            0,
        ));
    }
    if lir.param_len > 6 {
        return Err(KError::compile(
            format!("Function '{}' exceeds 6 register params", lir.name),
            0,
            0,
        ));
    }
    let local_slots = u32::from(lir.max_regs);
    let extra_reg_slots = 5u32;
    let total_slots = local_slots
        .saturating_add(lir.spill_slots)
        .saturating_add(extra_reg_slots)
        .saturating_add(u32::from(checked));
    let frame_bytes = total_slots.saturating_mul(8).next_multiple_of(16);
    if frame_bytes > 65_536 {
        return Err(KError::compile("x86-64 stack frame too large", 0, 0));
    }

    let mut code = Vec::new();
    let mut fixups = Vec::new();
    let mut bb_offsets = vec![0usize; lir.ssa.blocks.len()];

    for &r in &CALLEE_REGS {
        emit_push(&mut code, r);
    }
    if frame_bytes > 0 {
        emit_sub_rsp(&mut code, frame_bytes);
    }

    for (p, &reg) in ARG_REGS.iter().enumerate().take(usize::from(lir.param_len)) {
        if p < local_slots as usize {
            emit_store_rsp(&mut code, (p * 8) as i32, reg);
        }
    }

    // The depth budget lives in the last frame slot.
    let depth_off = (total_slots.saturating_sub(1) * 8) as i32;
    if checked {
        emit_store_rsp(&mut code, depth_off, ARG_REGS[1]);
        emit_test_rr(&mut code, ARG_REGS[1], ARG_REGS[1]);
        emit_jcc_fixup(&mut code, &mut fixups, CC_E, Label::Trap);
    }

    if lir.entry_bb != 0 {
        emit_jmp_fixup(&mut code, &mut fixups, Label::Block(lir.entry_bb as usize));
    }

    let reg_spill_base = local_slots + lir.spill_slots;
    for (bb_idx, bb) in lir.ssa.blocks.iter().enumerate() {
        bb_offsets[bb_idx] = code.len();
        for &id in &bb.insts {
            let op = lir.ssa.insts[id.0 as usize];
            if op == SsaOp::Nop {
                continue;
            }
            let dst = loc_of(lir, id);
            if checked && let SsaOp::CallSelf1(x) = op {
                let arg = loc_of(lir, x);
                load_val(&mut code, local_slots, reg_spill_base, arg, ARG_REGS[0]);
                emit_load_rsp(&mut code, ARG_REGS[1], depth_off);
                code.extend_from_slice(&[0x48, 0xff, 0xce]); // dec rsi
                emit_call_fixup(&mut code, &mut fixups, Label::Entry);
                emit_test_rr(&mut code, RDX, RDX);
                emit_jcc_fixup(&mut code, &mut fixups, CC_NE, Label::Trap);
                store_val(&mut code, local_slots, reg_spill_base, dst, RAX);
                continue;
            }
            emit_op(
                &mut code,
                &mut fixups,
                lir,
                local_slots,
                reg_spill_base,
                op,
                dst,
            );
        }
        match bb.term {
            SsaTerm::Return(v) => {
                load_val(&mut code, local_slots, reg_spill_base, loc_of(lir, v), RAX);
                if checked {
                    emit_mov_ri64(&mut code, RDX, 0);
                }
                emit_jmp_fixup(&mut code, &mut fixups, Label::Epilogue);
            }
            SsaTerm::Jmp(t) => emit_jmp_fixup(&mut code, &mut fixups, Label::Block(t as usize)),
            SsaTerm::Branch {
                cond,
                then_bb,
                else_bb,
            } => {
                load_val(
                    &mut code,
                    local_slots,
                    reg_spill_base,
                    loc_of(lir, cond),
                    RAX,
                );
                emit_test_rr(&mut code, RAX, RAX);
                emit_jcc_fixup(&mut code, &mut fixups, CC_E, Label::Block(else_bb as usize));
                emit_jmp_fixup(&mut code, &mut fixups, Label::Block(then_bb as usize));
            }
            SsaTerm::Unreachable => emit_jmp_fixup(&mut code, &mut fixups, Label::Trap),
        }
    }

    let epilogue_off = code.len();
    emit_epilogue(&mut code, frame_bytes);

    let trap_off = code.len();
    if checked {
        emit_mov_ri64(&mut code, RDX, 1);
        emit_epilogue(&mut code, frame_bytes);
    } else {
        code.extend_from_slice(&[0x0f, 0x0b]); // ud2
    }

    for f in fixups {
        let target = match f.label {
            Label::Entry => 0,
            Label::Block(idx) => bb_offsets.get(idx).copied().unwrap_or(trap_off),
            Label::Epilogue => epilogue_off,
            Label::Trap => trap_off,
        };
        let delta = i64::try_from(target)
            .ok()
            .and_then(|t| i64::try_from(f.next_off).ok().map(|n| t - n))
            .ok_or_else(|| KError::compile("x86-64 jump overflow", 0, 0))?;
        let rel32 = i32::try_from(delta)
            .map_err(|_| KError::compile("x86-64 jump out of rel32 range", 0, 0))?;
        code[f.disp_off..f.disp_off + 4].copy_from_slice(&rel32.to_le_bytes());
    }

    Ok(code)
}

fn emit_epilogue(code: &mut Vec<u8>, frame_bytes: u32) {
    if frame_bytes > 0 {
        emit_add_rsp(code, frame_bytes);
    }
    for &r in CALLEE_REGS.iter().rev() {
        emit_pop(code, r);
    }
    code.push(0xc3); // ret
}

pub fn dump_x64_hex(name: &str, bytes: &[u8]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "x64 {name} ({} bytes):", bytes.len());
    for (idx, chunk) in bytes.chunks(16).enumerate() {
        let _ = write!(out, "  +{:04x}:", idx * 16);
        for b in chunk {
            let _ = write!(out, " {b:02x}");
        }
        out.push('\n');
    }
    out
}

fn loc_of(lir: &LirFunc, id: SsaId) -> LirLoc {
    lir.locs
        .get(id.0 as usize)
        .copied()
        .unwrap_or(LirLoc::Spill(0))
}

fn load_val(code: &mut Vec<u8>, local_slots: u32, reg_spill_base: u32, loc: LirLoc, dst: u8) {
    match loc {
        LirLoc::Reg(r) if (r as usize) < CALLEE_REGS.len() => {
            emit_mov_rr(code, dst, CALLEE_REGS[r as usize]);
        }
        LirLoc::Reg(r) => {
            let slot = reg_spill_base + u32::from(r - CALLEE_REGS.len() as u8);
            emit_load_rsp(code, dst, (slot * 8) as i32);
        }
        LirLoc::Spill(s) => emit_load_rsp(code, dst, ((local_slots + s) * 8) as i32),
    }
}

fn store_val(code: &mut Vec<u8>, local_slots: u32, reg_spill_base: u32, dst: LirLoc, src: u8) {
    match dst {
        LirLoc::Reg(r) if (r as usize) < CALLEE_REGS.len() => {
            emit_mov_rr(code, CALLEE_REGS[r as usize], src);
        }
        LirLoc::Reg(r) => {
            let slot = reg_spill_base + u32::from(r - CALLEE_REGS.len() as u8);
            emit_store_rsp(code, (slot * 8) as i32, src);
        }
        LirLoc::Spill(s) => emit_store_rsp(code, ((local_slots + s) * 8) as i32, src),
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_op(
    code: &mut Vec<u8>,
    fixups: &mut Vec<PendingFixup>,
    lir: &LirFunc,
    local_slots: u32,
    reg_spill_base: u32,
    op: SsaOp,
    dst: LirLoc,
) {
    match op {
        SsaOp::Nop => {}
        SsaOp::Param(i) => {
            emit_load_rsp(code, RAX, i32::from(i) * 8);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::ConstNone => {
            emit_mov_ri64(code, RAX, 0);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::ConstBool(b) => {
            emit_mov_ri64(code, RAX, i64::from(b));
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::ConstInt(n) => {
            emit_mov_ri64(code, RAX, n);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::LoadLocal(r) => {
            emit_load_rsp(code, RAX, i32::from(r) * 8);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::StoreLocal(r, src) => {
            load_val(code, local_slots, reg_spill_base, loc_of(lir, src), RAX);
            emit_store_rsp(code, i32::from(r) * 8, RAX);
        }
        SsaOp::Neg(x) => {
            load_val(code, local_slots, reg_spill_base, loc_of(lir, x), RAX);
            emit_neg_r(code, RAX);
            emit_jcc_fixup(code, fixups, CC_O, Label::Trap);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::Not(x) | SsaOp::IsNone(x) => {
            load_val(code, local_slots, reg_spill_base, loc_of(lir, x), RAX);
            emit_test_rr(code, RAX, RAX);
            emit_setcc_rax(code, CC_E);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::IsNotNone(x) => {
            load_val(code, local_slots, reg_spill_base, loc_of(lir, x), RAX);
            emit_test_rr(code, RAX, RAX);
            emit_setcc_rax(code, CC_NE);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::Add(a, b) => {
            load_pair(code, lir, local_slots, reg_spill_base, a, b);
            emit_add_rr(code, RAX, R10);
            emit_jcc_fixup(code, fixups, CC_O, Label::Trap);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::AddIK(a, k) => {
            load_val(code, local_slots, reg_spill_base, loc_of(lir, a), RAX);
            emit_mov_ri64(code, R10, i64::from(k));
            emit_add_rr(code, RAX, R10);
            emit_jcc_fixup(code, fixups, CC_O, Label::Trap);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::Sub(a, b) => {
            load_pair(code, lir, local_slots, reg_spill_base, a, b);
            emit_sub_rr(code, RAX, R10);
            emit_jcc_fixup(code, fixups, CC_O, Label::Trap);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::SubIK(a, k) => {
            load_val(code, local_slots, reg_spill_base, loc_of(lir, a), RAX);
            emit_mov_ri64(code, R10, i64::from(k));
            emit_sub_rr(code, RAX, R10);
            emit_jcc_fixup(code, fixups, CC_O, Label::Trap);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::Mul(a, b) => {
            load_pair(code, lir, local_slots, reg_spill_base, a, b);
            emit_imul_rr(code, RAX, R10);
            emit_jcc_fixup(code, fixups, CC_O, Label::Trap);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::Div(a, b) => {
            load_pair(code, lir, local_slots, reg_spill_base, a, b);
            if !is_const_pos_int(lir, b) {
                emit_div_guards(code, fixups);
            }
            code.extend_from_slice(&[0x48, 0x99]);
            emit_idiv_r(code, R10);
            emit_test_rr(code, RDX, RDX);
            emit_jcc_fixup(code, fixups, CC_NE, Label::Trap);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        SsaOp::Mod(a, b) => {
            load_pair(code, lir, local_slots, reg_spill_base, a, b);
            if !is_const_pos_int(lir, b) {
                emit_div_guards(code, fixups);
            }
            code.extend_from_slice(&[0x48, 0x99]);
            emit_idiv_r(code, R10);
            store_val(code, local_slots, reg_spill_base, dst, RDX);
        }
        SsaOp::Eq(a, b) => emit_cmp(code, lir, local_slots, reg_spill_base, a, b, CC_E, dst),
        SsaOp::NotEq(a, b) => emit_cmp(code, lir, local_slots, reg_spill_base, a, b, CC_NE, dst),
        SsaOp::Lt(a, b) => emit_cmp(code, lir, local_slots, reg_spill_base, a, b, CC_L, dst),
        SsaOp::Gt(a, b) => emit_cmp(code, lir, local_slots, reg_spill_base, a, b, CC_G, dst),
        SsaOp::LtEq(a, b) => emit_cmp(code, lir, local_slots, reg_spill_base, a, b, CC_LE, dst),
        SsaOp::GtEq(a, b) => emit_cmp(code, lir, local_slots, reg_spill_base, a, b, CC_GE, dst),
        SsaOp::LtIK(a, k) => emit_cmp_imm(code, lir, local_slots, reg_spill_base, a, k, CC_L, dst),
        SsaOp::LeIK(a, k) => emit_cmp_imm(code, lir, local_slots, reg_spill_base, a, k, CC_LE, dst),
        SsaOp::GtIK(a, k) => emit_cmp_imm(code, lir, local_slots, reg_spill_base, a, k, CC_G, dst),
        SsaOp::GeIK(a, k) => emit_cmp_imm(code, lir, local_slots, reg_spill_base, a, k, CC_GE, dst),
        SsaOp::CallSelf1(x) => {
            load_val(
                code,
                local_slots,
                reg_spill_base,
                loc_of(lir, x),
                ARG_REGS[0],
            );
            emit_call_fixup(code, fixups, Label::Entry);
            store_val(code, local_slots, reg_spill_base, dst, RAX);
        }
        _ => emit_jmp_fixup(code, fixups, Label::Trap),
    }
}

fn load_pair(
    code: &mut Vec<u8>,
    lir: &LirFunc,
    local_slots: u32,
    reg_spill_base: u32,
    a: SsaId,
    b: SsaId,
) {
    load_val(code, local_slots, reg_spill_base, loc_of(lir, a), RAX);
    load_val(code, local_slots, reg_spill_base, loc_of(lir, b), R10);
}

fn is_const_pos_int(lir: &LirFunc, id: SsaId) -> bool {
    matches!(lir.ssa.insts.get(id.0 as usize), Some(SsaOp::ConstInt(k)) if *k > 0)
}

fn emit_div_guards(code: &mut Vec<u8>, fixups: &mut Vec<PendingFixup>) {
    emit_test_rr(code, R10, R10);
    emit_jcc_fixup(code, fixups, CC_E, Label::Trap);
    emit_mov_ri64(code, R11, i64::MIN);
    emit_cmp_rr(code, RAX, R11);
    code.extend_from_slice(&[0x0f, 0x85, 0, 0, 0, 0]);
    let skip_disp = code.len() - 4;
    let skip_next = code.len();
    emit_mov_ri64(code, R11, -1);
    emit_cmp_rr(code, R10, R11);
    emit_jcc_fixup(code, fixups, CC_E, Label::Trap);
    let after = (code.len() - skip_next) as i32;
    code[skip_disp..skip_disp + 4].copy_from_slice(&after.to_le_bytes());
}

#[allow(clippy::too_many_arguments)]
fn emit_cmp(
    code: &mut Vec<u8>,
    lir: &LirFunc,
    local_slots: u32,
    reg_spill_base: u32,
    a: SsaId,
    b: SsaId,
    cc: u8,
    dst: LirLoc,
) {
    load_pair(code, lir, local_slots, reg_spill_base, a, b);
    emit_cmp_rr(code, RAX, R10);
    emit_setcc_rax(code, cc);
    store_val(code, local_slots, reg_spill_base, dst, RAX);
}

#[allow(clippy::too_many_arguments)]
fn emit_cmp_imm(
    code: &mut Vec<u8>,
    lir: &LirFunc,
    local_slots: u32,
    reg_spill_base: u32,
    a: SsaId,
    k: u8,
    cc: u8,
    dst: LirLoc,
) {
    load_val(code, local_slots, reg_spill_base, loc_of(lir, a), RAX);
    emit_mov_ri64(code, R10, i64::from(k));
    emit_cmp_rr(code, RAX, R10);
    emit_setcc_rax(code, cc);
    store_val(code, local_slots, reg_spill_base, dst, RAX);
}

fn emit_rex(code: &mut Vec<u8>, w: u8, r: u8, x: u8, b: u8) {
    code.push(0x40 | (w << 3) | (r << 2) | (x << 1) | b);
}
fn modrm(md: u8, reg: u8, rm: u8) -> u8 {
    (md << 6) | ((reg & 7) << 3) | (rm & 7)
}
fn emit_push(code: &mut Vec<u8>, r: u8) {
    if r >= 8 {
        emit_rex(code, 0, 0, 0, 1);
    }
    code.push(0x50 + (r & 7));
}
fn emit_pop(code: &mut Vec<u8>, r: u8) {
    if r >= 8 {
        emit_rex(code, 0, 0, 0, 1);
    }
    code.push(0x58 + (r & 7));
}
fn emit_mov_rr(code: &mut Vec<u8>, dst: u8, src: u8) {
    if dst == src {
        return;
    }
    emit_rex(code, 1, src >> 3, 0, dst >> 3);
    code.push(0x89);
    code.push(modrm(3, src, dst));
}
fn emit_mov_ri64(code: &mut Vec<u8>, dst: u8, imm: i64) {
    emit_rex(code, 1, 0, 0, dst >> 3);
    code.push(0xb8 + (dst & 7));
    code.extend_from_slice(&imm.to_le_bytes());
}
fn emit_load_rsp(code: &mut Vec<u8>, dst: u8, off: i32) {
    emit_rex(code, 1, dst >> 3, 0, 0);
    code.push(0x8b);
    code.push(modrm(2, dst, 4));
    code.push(0x24);
    code.extend_from_slice(&off.to_le_bytes());
}
fn emit_store_rsp(code: &mut Vec<u8>, off: i32, src: u8) {
    emit_rex(code, 1, src >> 3, 0, 0);
    code.push(0x89);
    code.push(modrm(2, src, 4));
    code.push(0x24);
    code.extend_from_slice(&off.to_le_bytes());
}
fn emit_sub_rsp(code: &mut Vec<u8>, imm: u32) {
    code.extend_from_slice(&[0x48, 0x81, 0xec]);
    code.extend_from_slice(&imm.to_le_bytes());
}
fn emit_add_rsp(code: &mut Vec<u8>, imm: u32) {
    code.extend_from_slice(&[0x48, 0x81, 0xc4]);
    code.extend_from_slice(&imm.to_le_bytes());
}
fn emit_add_rr(code: &mut Vec<u8>, dst: u8, src: u8) {
    emit_rex(code, 1, src >> 3, 0, dst >> 3);
    code.push(0x01);
    code.push(modrm(3, src, dst));
}
fn emit_sub_rr(code: &mut Vec<u8>, dst: u8, src: u8) {
    emit_rex(code, 1, src >> 3, 0, dst >> 3);
    code.push(0x29);
    code.push(modrm(3, src, dst));
}
fn emit_cmp_rr(code: &mut Vec<u8>, a: u8, b: u8) {
    emit_rex(code, 1, b >> 3, 0, a >> 3);
    code.push(0x39);
    code.push(modrm(3, b, a));
}
fn emit_imul_rr(code: &mut Vec<u8>, dst: u8, src: u8) {
    emit_rex(code, 1, dst >> 3, 0, src >> 3);
    code.extend_from_slice(&[0x0f, 0xaf, modrm(3, dst, src)]);
}
fn emit_neg_r(code: &mut Vec<u8>, r: u8) {
    emit_rex(code, 1, 0, 0, r >> 3);
    code.extend_from_slice(&[0xf7, modrm(3, 3, r)]);
}
fn emit_test_rr(code: &mut Vec<u8>, a: u8, b: u8) {
    emit_rex(code, 1, b >> 3, 0, a >> 3);
    code.push(0x85);
    code.push(modrm(3, b, a));
}
fn emit_idiv_r(code: &mut Vec<u8>, r: u8) {
    emit_rex(code, 1, 0, 0, r >> 3);
    code.extend_from_slice(&[0xf7, modrm(3, 7, r)]);
}
fn emit_setcc_rax(code: &mut Vec<u8>, cc: u8) {
    code.extend_from_slice(&[0x0f, 0x90 | cc, 0xc0, 0x48, 0x0f, 0xb6, 0xc0]);
}
fn emit_call_fixup(code: &mut Vec<u8>, fixups: &mut Vec<PendingFixup>, label: Label) {
    code.push(0xe8);
    let disp_off = code.len();
    code.extend_from_slice(&0i32.to_le_bytes());
    fixups.push(PendingFixup {
        disp_off,
        next_off: code.len(),
        label,
    });
}
fn emit_jmp_fixup(code: &mut Vec<u8>, fixups: &mut Vec<PendingFixup>, label: Label) {
    code.push(0xe9);
    let disp_off = code.len();
    code.extend_from_slice(&0i32.to_le_bytes());
    fixups.push(PendingFixup {
        disp_off,
        next_off: code.len(),
        label,
    });
}
fn emit_jcc_fixup(code: &mut Vec<u8>, fixups: &mut Vec<PendingFixup>, cc: u8, label: Label) {
    code.extend_from_slice(&[0x0f, 0x80 | cc]);
    let disp_off = code.len();
    code.extend_from_slice(&0i32.to_le_bytes());
    fixups.push(PendingFixup {
        disp_off,
        next_off: code.len(),
        label,
    });
}
