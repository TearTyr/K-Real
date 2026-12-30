use std::fmt::Write;

use crate::error::KError;
use crate::lir::{LirFunc, LirLoc};
use crate::ssa::{SsaId, SsaOp, SsaTerm, is_native_i64_eligible};

// AAPCS64 register conventions: X0..X7 args, X0 return, X9..X11 scratch, X19..X28 callee-saved.
const SCR0: u32 = 9;
const SCR1: u32 = 10;
const SCR2: u32 = 11;
const XZR: u32 = 31;
const SP: u32 = 31;

const COND_EQ: u32 = 0;
const COND_NE: u32 = 1;
const COND_VS: u32 = 6;
const COND_GE: u32 = 10;
const COND_LT: u32 = 11;
const COND_GT: u32 = 12;
const COND_LE: u32 = 13;

#[derive(Clone, Copy)]
enum FixupKind {
    B,
    Bl,
    BCond(u32),
    Cbz(u32),
    Cbnz(u32),
}

struct Fixup {
    word_idx: usize,
    target: usize,
    kind: FixupKind,
}

#[derive(Clone, Copy)]
enum Label {
    Entry,
    Block(usize),
    Epilogue,
    Trap,
}

struct PendingFixup {
    word_idx: usize,
    label: Label,
    kind: FixupKind,
}

/// Emits position-independent AArch64 (ARMv8-A) machine code for a pure `i64` LIR function.
/// Uses hardware overflow flags (`ADDS`/`SUBS` + `B.VS`, `MUL`/`SMULH` + `CMP`/`B.NE`) and
/// terminates trap paths with `BRK #1`.
pub fn emit_arm64_func(lir: &LirFunc) -> Result<Vec<u8>, KError> {
    emit(lir, false)
}

/// Like [`emit_arm64_func`], but for functions of at most one parameter that must never crash:
/// the code takes `(arg, depth)` and returns `(value, trapped)` in `x0:x1`.
pub fn emit_arm64_checked(lir: &LirFunc) -> Result<Vec<u8>, KError> {
    emit(lir, true)
}

fn emit(lir: &LirFunc, checked: bool) -> Result<Vec<u8>, KError> {
    if !is_native_i64_eligible(&lir.ssa) {
        return Err(KError::compile(
            format!("Function '{}' is not pure i64 ARM64-eligible", lir.name),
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
    if lir.param_len > 8 {
        return Err(KError::compile(
            format!("Function '{}' exceeds 8 register params", lir.name),
            0,
            0,
        ));
    }
    let local_slots = u32::from(lir.max_regs);
    let total_slots = local_slots
        .saturating_add(lir.spill_slots)
        .saturating_add(u32::from(checked));
    let frame_bytes = total_slots.saturating_mul(8).next_multiple_of(16);
    if frame_bytes > 4080 {
        return Err(KError::compile(
            "ARM64 stack frame exceeds 4080 bytes",
            0,
            0,
        ));
    }

    let mut code: Vec<u32> = Vec::new();
    let mut fixups: Vec<PendingFixup> = Vec::new();
    let mut bb_offsets = vec![0usize; lir.ssa.blocks.len()];

    code.push(enc_stp_pre(29, 30, SP, -16));
    code.push(enc_stp_pre(19, 20, SP, -16));
    code.push(enc_stp_pre(21, 22, SP, -16));
    code.push(enc_stp_pre(23, 24, SP, -16));
    code.push(enc_stp_pre(25, 26, SP, -16));
    code.push(enc_stp_pre(27, 28, SP, -16));
    if frame_bytes > 0 {
        code.push(enc_sub_sp_imm(frame_bytes));
    }

    for p in 0..u32::from(lir.param_len) {
        if p < local_slots {
            code.push(enc_str_uimm(p, SP, p * 8));
        }
    }

    // The depth budget lives in the last frame slot.
    let depth_off = total_slots.saturating_sub(1) * 8;
    if checked {
        code.push(enc_str_uimm(1, SP, depth_off));
        push_fixup(&mut code, &mut fixups, Label::Trap, FixupKind::Cbz(1));
    }

    if lir.entry_bb != 0 {
        push_fixup(
            &mut code,
            &mut fixups,
            Label::Block(lir.entry_bb as usize),
            FixupKind::B,
        );
    }

    for (bb_idx, bb) in lir.ssa.blocks.iter().enumerate() {
        bb_offsets[bb_idx] = code.len();
        for &id in &bb.insts {
            let op = lir.ssa.insts[id.0 as usize];
            if op == SsaOp::Nop {
                continue;
            }
            let dst = loc_of(lir, id);
            if checked && let SsaOp::CallSelf1(x) = op {
                load_val(&mut code, local_slots, loc_of(lir, x), 0);
                code.push(enc_ldr_uimm(1, SP, depth_off));
                code.push(0xD100_0421); // sub x1, x1, #1
                push_fixup(&mut code, &mut fixups, Label::Entry, FixupKind::Bl);
                push_fixup(&mut code, &mut fixups, Label::Trap, FixupKind::Cbnz(1));
                store_val(&mut code, local_slots, dst, 0);
                continue;
            }
            emit_op(&mut code, &mut fixups, lir, local_slots, op, dst);
        }
        match bb.term {
            SsaTerm::Return(v) => {
                load_val(&mut code, local_slots, loc_of(lir, v), 0);
                if checked {
                    emit_imm64(&mut code, 1, 0);
                }
                push_fixup(&mut code, &mut fixups, Label::Epilogue, FixupKind::B);
            }
            SsaTerm::Jmp(t) => {
                push_fixup(
                    &mut code,
                    &mut fixups,
                    Label::Block(t as usize),
                    FixupKind::B,
                );
            }
            SsaTerm::Branch {
                cond,
                then_bb,
                else_bb,
            } => {
                load_val(&mut code, local_slots, loc_of(lir, cond), SCR0);
                push_fixup(
                    &mut code,
                    &mut fixups,
                    Label::Block(else_bb as usize),
                    FixupKind::Cbz(SCR0),
                );
                push_fixup(
                    &mut code,
                    &mut fixups,
                    Label::Block(then_bb as usize),
                    FixupKind::B,
                );
            }
            SsaTerm::Unreachable => {
                push_fixup(&mut code, &mut fixups, Label::Trap, FixupKind::B);
            }
        }
    }

    let epilogue_off = code.len();
    emit_epilogue(&mut code, frame_bytes);

    let trap_off = code.len();
    if checked {
        emit_imm64(&mut code, 1, 1);
        emit_epilogue(&mut code, frame_bytes);
    } else {
        code.push(enc_brk(1));
    }

    let resolved: Vec<Fixup> = fixups
        .into_iter()
        .map(|f| Fixup {
            word_idx: f.word_idx,
            target: match f.label {
                Label::Entry => 0,
                Label::Block(idx) => bb_offsets.get(idx).copied().unwrap_or(trap_off),
                Label::Epilogue => epilogue_off,
                Label::Trap => trap_off,
            },
            kind: f.kind,
        })
        .collect();
    for f in resolved {
        let delta = f.target as isize - f.word_idx as isize;
        code[f.word_idx] = match f.kind {
            FixupKind::B => {
                if !(-33_554_432..=33_554_431).contains(&delta) {
                    return Err(KError::compile("ARM64 B offset out of range", 0, 0));
                }
                enc_b(delta as i32)
            }
            FixupKind::Bl => {
                if !(-33_554_432..=33_554_431).contains(&delta) {
                    return Err(KError::compile("ARM64 BL offset out of range", 0, 0));
                }
                enc_bl(delta as i32)
            }
            FixupKind::BCond(c) => {
                check_imm19(delta)?;
                enc_b_cond(c, delta as i32)
            }
            FixupKind::Cbz(rt) => {
                check_imm19(delta)?;
                enc_cbz(rt, delta as i32)
            }
            FixupKind::Cbnz(rt) => {
                check_imm19(delta)?;
                enc_cbnz(rt, delta as i32)
            }
        };
    }

    let mut out = Vec::with_capacity(code.len() * 4);
    for w in code {
        out.extend_from_slice(&w.to_le_bytes());
    }
    Ok(out)
}

fn emit_epilogue(code: &mut Vec<u32>, frame_bytes: u32) {
    if frame_bytes > 0 {
        code.push(enc_add_sp_imm(frame_bytes));
    }
    for pair in [27, 25, 23, 21, 19, 29] {
        code.push(enc_ldp_post(pair, pair + 1, SP, 16));
    }
    code.push(enc_ret());
}

pub fn dump_arm64_hex(name: &str, bytes: &[u8]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "arm64 {name} ({} bytes, {} insns):",
        bytes.len(),
        bytes.len() / 4
    );
    for (idx, chunk) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let w = u32::from_le_bytes(*chunk);
        let _ = writeln!(out, "  +{:04x}: {w:08x}", idx * 4);
    }
    out
}

fn check_imm19(delta: isize) -> Result<(), KError> {
    if !(-262_144..=262_143).contains(&delta) {
        return Err(KError::compile(
            "ARM64 conditional branch out of range",
            0,
            0,
        ));
    }
    Ok(())
}

fn loc_of(lir: &LirFunc, id: SsaId) -> LirLoc {
    lir.locs
        .get(id.0 as usize)
        .copied()
        .unwrap_or(LirLoc::Spill(0))
}

fn phys_reg(r: u8) -> u32 {
    19 + u32::from(r)
}

fn load_val(code: &mut Vec<u32>, local_slots: u32, loc: LirLoc, dst: u32) {
    match loc {
        LirLoc::Reg(r) => {
            let pr = phys_reg(r);
            if pr != dst {
                code.push(enc_mov_reg(dst, pr));
            }
        }
        LirLoc::Spill(s) => {
            code.push(enc_ldr_uimm(dst, SP, (local_slots + s) * 8));
        }
    }
}

fn store_val(code: &mut Vec<u32>, local_slots: u32, dst: LirLoc, src: u32) {
    match dst {
        LirLoc::Reg(r) => {
            let pr = phys_reg(r);
            if pr != src {
                code.push(enc_mov_reg(pr, src));
            }
        }
        LirLoc::Spill(s) => {
            code.push(enc_str_uimm(src, SP, (local_slots + s) * 8));
        }
    }
}

fn emit_imm64(code: &mut Vec<u32>, dst: u32, imm: i64) {
    let u = imm as u64;
    let mut emitted = false;
    for hw in 0..4u32 {
        let part = ((u >> (hw * 16)) & 0xffff) as u32;
        if part != 0 {
            if !emitted {
                code.push(enc_movz(dst, part, hw));
                emitted = true;
            } else {
                code.push(enc_movk(dst, part, hw));
            }
        }
    }
    if !emitted {
        code.push(enc_movz(dst, 0, 0));
    }
}

fn push_fixup(code: &mut Vec<u32>, fixups: &mut Vec<PendingFixup>, label: Label, kind: FixupKind) {
    let word_idx = code.len();
    code.push(0);
    fixups.push(PendingFixup {
        word_idx,
        label,
        kind,
    });
}

fn emit_op(
    code: &mut Vec<u32>,
    fixups: &mut Vec<PendingFixup>,
    lir: &LirFunc,
    local_slots: u32,
    op: SsaOp,
    dst: LirLoc,
) {
    match op {
        SsaOp::Nop => {}
        SsaOp::Param(i) => store_val(code, local_slots, dst, u32::from(i)),
        SsaOp::ConstNone => {
            code.push(enc_movz(SCR0, 0, 0));
            store_val(code, local_slots, dst, SCR0);
        }
        SsaOp::ConstBool(b) => {
            code.push(enc_movz(SCR0, u32::from(b), 0));
            store_val(code, local_slots, dst, SCR0);
        }
        SsaOp::ConstInt(n) => {
            emit_imm64(code, SCR0, n);
            store_val(code, local_slots, dst, SCR0);
        }
        SsaOp::LoadLocal(r) => {
            code.push(enc_ldr_uimm(SCR0, SP, u32::from(r) * 8));
            store_val(code, local_slots, dst, SCR0);
        }
        SsaOp::StoreLocal(r, src) => {
            load_val(code, local_slots, loc_of(lir, src), SCR0);
            code.push(enc_str_uimm(SCR0, SP, u32::from(r) * 8));
        }
        SsaOp::Neg(x) => {
            load_val(code, local_slots, loc_of(lir, x), SCR0);
            code.push(enc_subs_reg(SCR0, XZR, SCR0));
            push_fixup(code, fixups, Label::Trap, FixupKind::BCond(COND_VS));
            store_val(code, local_slots, dst, SCR0);
        }
        SsaOp::Not(x) | SsaOp::IsNone(x) => {
            load_val(code, local_slots, loc_of(lir, x), SCR0);
            code.push(enc_cmp_reg(SCR0, XZR));
            code.push(enc_cset(SCR0, COND_EQ));
            store_val(code, local_slots, dst, SCR0);
        }
        SsaOp::IsNotNone(x) => {
            load_val(code, local_slots, loc_of(lir, x), SCR0);
            code.push(enc_cmp_reg(SCR0, XZR));
            code.push(enc_cset(SCR0, COND_NE));
            store_val(code, local_slots, dst, SCR0);
        }
        SsaOp::Add(a, b) => {
            load_val(code, local_slots, loc_of(lir, a), SCR0);
            load_val(code, local_slots, loc_of(lir, b), SCR1);
            code.push(enc_adds_reg(SCR0, SCR0, SCR1));
            push_fixup(code, fixups, Label::Trap, FixupKind::BCond(COND_VS));
            store_val(code, local_slots, dst, SCR0);
        }
        SsaOp::AddIK(a, k) => {
            load_val(code, local_slots, loc_of(lir, a), SCR0);
            code.push(enc_movz(SCR1, u32::from(k), 0));
            code.push(enc_adds_reg(SCR0, SCR0, SCR1));
            push_fixup(code, fixups, Label::Trap, FixupKind::BCond(COND_VS));
            store_val(code, local_slots, dst, SCR0);
        }
        SsaOp::Sub(a, b) => {
            load_val(code, local_slots, loc_of(lir, a), SCR0);
            load_val(code, local_slots, loc_of(lir, b), SCR1);
            code.push(enc_subs_reg(SCR0, SCR0, SCR1));
            push_fixup(code, fixups, Label::Trap, FixupKind::BCond(COND_VS));
            store_val(code, local_slots, dst, SCR0);
        }
        SsaOp::SubIK(a, k) => {
            load_val(code, local_slots, loc_of(lir, a), SCR0);
            code.push(enc_movz(SCR1, u32::from(k), 0));
            code.push(enc_subs_reg(SCR0, SCR0, SCR1));
            push_fixup(code, fixups, Label::Trap, FixupKind::BCond(COND_VS));
            store_val(code, local_slots, dst, SCR0);
        }
        SsaOp::Mul(a, b) => {
            load_val(code, local_slots, loc_of(lir, a), SCR0);
            load_val(code, local_slots, loc_of(lir, b), SCR1);
            code.push(enc_mul(SCR2, SCR0, SCR1));
            code.push(enc_smulh(SCR0, SCR0, SCR1));
            code.push(enc_asr_imm(SCR1, SCR2, 63));
            code.push(enc_cmp_reg(SCR0, SCR1));
            push_fixup(code, fixups, Label::Trap, FixupKind::BCond(COND_NE));
            store_val(code, local_slots, dst, SCR2);
        }
        SsaOp::Div(a, b) => {
            load_val(code, local_slots, loc_of(lir, a), SCR0);
            load_val(code, local_slots, loc_of(lir, b), SCR1);
            if !is_const_pos_int(lir, b) {
                emit_div_guards(code, fixups);
            }
            code.push(enc_sdiv(SCR2, SCR0, SCR1));
            code.push(enc_msub(SCR0, SCR2, SCR1, SCR0));
            push_fixup(code, fixups, Label::Trap, FixupKind::Cbnz(SCR0));
            store_val(code, local_slots, dst, SCR2);
        }
        SsaOp::Mod(a, b) => {
            load_val(code, local_slots, loc_of(lir, a), SCR0);
            load_val(code, local_slots, loc_of(lir, b), SCR1);
            if !is_const_pos_int(lir, b) {
                emit_div_guards(code, fixups);
            }
            code.push(enc_sdiv(SCR2, SCR0, SCR1));
            code.push(enc_msub(SCR0, SCR2, SCR1, SCR0));
            store_val(code, local_slots, dst, SCR0);
        }
        SsaOp::Eq(a, b) => emit_cmp(code, lir, local_slots, a, b, COND_EQ, dst),
        SsaOp::NotEq(a, b) => emit_cmp(code, lir, local_slots, a, b, COND_NE, dst),
        SsaOp::Lt(a, b) => emit_cmp(code, lir, local_slots, a, b, COND_LT, dst),
        SsaOp::Gt(a, b) => emit_cmp(code, lir, local_slots, a, b, COND_GT, dst),
        SsaOp::LtEq(a, b) => emit_cmp(code, lir, local_slots, a, b, COND_LE, dst),
        SsaOp::GtEq(a, b) => emit_cmp(code, lir, local_slots, a, b, COND_GE, dst),
        SsaOp::LtIK(a, k) => emit_cmp_imm(code, lir, local_slots, a, k, COND_LT, dst),
        SsaOp::LeIK(a, k) => emit_cmp_imm(code, lir, local_slots, a, k, COND_LE, dst),
        SsaOp::GtIK(a, k) => emit_cmp_imm(code, lir, local_slots, a, k, COND_GT, dst),
        SsaOp::GeIK(a, k) => emit_cmp_imm(code, lir, local_slots, a, k, COND_GE, dst),
        SsaOp::CallSelf1(x) => {
            load_val(code, local_slots, loc_of(lir, x), 0);
            push_fixup(code, fixups, Label::Entry, FixupKind::Bl);
            store_val(code, local_slots, dst, 0);
        }
        _ => push_fixup(code, fixups, Label::Trap, FixupKind::B),
    }
}

fn is_const_pos_int(lir: &LirFunc, id: SsaId) -> bool {
    matches!(lir.ssa.insts.get(id.0 as usize), Some(SsaOp::ConstInt(k)) if *k > 0)
}

fn emit_div_guards(code: &mut Vec<u32>, fixups: &mut Vec<PendingFixup>) {
    push_fixup(code, fixups, Label::Trap, FixupKind::Cbz(SCR1));
    emit_imm64(code, SCR2, i64::MIN);
    code.push(enc_cmp_reg(SCR0, SCR2));
    let skip_min = code.len();
    code.push(0);
    emit_imm64(code, SCR2, -1);
    code.push(enc_cmp_reg(SCR1, SCR2));
    push_fixup(code, fixups, Label::Trap, FixupKind::BCond(COND_EQ));
    let after_min = code.len() as isize - skip_min as isize;
    code[skip_min] = enc_b_cond(COND_NE, after_min as i32);
}

fn emit_cmp(
    code: &mut Vec<u32>,
    lir: &LirFunc,
    local_slots: u32,
    a: SsaId,
    b: SsaId,
    cond: u32,
    dst: LirLoc,
) {
    load_val(code, local_slots, loc_of(lir, a), SCR0);
    load_val(code, local_slots, loc_of(lir, b), SCR1);
    code.push(enc_cmp_reg(SCR0, SCR1));
    code.push(enc_cset(SCR0, cond));
    store_val(code, local_slots, dst, SCR0);
}

fn emit_cmp_imm(
    code: &mut Vec<u32>,
    lir: &LirFunc,
    local_slots: u32,
    a: SsaId,
    k: u8,
    cond: u32,
    dst: LirLoc,
) {
    load_val(code, local_slots, loc_of(lir, a), SCR0);
    code.push(enc_movz(SCR1, u32::from(k), 0));
    code.push(enc_cmp_reg(SCR0, SCR1));
    code.push(enc_cset(SCR0, cond));
    store_val(code, local_slots, dst, SCR0);
}

const fn enc_ret() -> u32 {
    0xd65f_03c0
}
const fn enc_brk(imm16: u32) -> u32 {
    0xd420_0000 | (imm16 << 5)
}
const fn enc_movz(rd: u32, imm16: u32, hw: u32) -> u32 {
    0xd280_0000 | (hw << 21) | (imm16 << 5) | rd
}
const fn enc_movk(rd: u32, imm16: u32, hw: u32) -> u32 {
    0xf280_0000 | (hw << 21) | (imm16 << 5) | rd
}
const fn enc_mov_reg(rd: u32, rm: u32) -> u32 {
    0xaa00_03e0 | (rm << 16) | rd
}
const fn enc_adds_reg(rd: u32, rn: u32, rm: u32) -> u32 {
    0xab00_0000 | (rm << 16) | (rn << 5) | rd
}
const fn enc_subs_reg(rd: u32, rn: u32, rm: u32) -> u32 {
    0xeb00_0000 | (rm << 16) | (rn << 5) | rd
}
const fn enc_cmp_reg(rn: u32, rm: u32) -> u32 {
    enc_subs_reg(XZR, rn, rm)
}
const fn enc_mul(rd: u32, rn: u32, rm: u32) -> u32 {
    0x9b00_7c00 | (rm << 16) | (rn << 5) | rd
}
const fn enc_smulh(rd: u32, rn: u32, rm: u32) -> u32 {
    0x9b40_7c00 | (rm << 16) | (rn << 5) | rd
}
const fn enc_asr_imm(rd: u32, rn: u32, shift: u32) -> u32 {
    0x9340_fc00 | (shift << 16) | (rn << 5) | rd
}
const fn enc_sdiv(rd: u32, rn: u32, rm: u32) -> u32 {
    0x9ac0_0c00 | (rm << 16) | (rn << 5) | rd
}
const fn enc_msub(rd: u32, rn: u32, rm: u32, ra: u32) -> u32 {
    0x9b00_8000 | (rm << 16) | (ra << 10) | (rn << 5) | rd
}
const fn enc_cset(rd: u32, cond: u32) -> u32 {
    0x9a9f_07e0 | ((cond ^ 1) << 12) | rd
}
const fn enc_b(off_words: i32) -> u32 {
    0x1400_0000 | ((off_words as u32) & 0x03ff_ffff)
}
const fn enc_bl(off_words: i32) -> u32 {
    0x9400_0000 | ((off_words as u32) & 0x03ff_ffff)
}
const fn enc_b_cond(cond: u32, off_words: i32) -> u32 {
    0x5400_0000 | (((off_words as u32) & 0x0007_ffff) << 5) | cond
}
const fn enc_cbz(rt: u32, off_words: i32) -> u32 {
    0xb400_0000 | (((off_words as u32) & 0x0007_ffff) << 5) | rt
}
const fn enc_cbnz(rt: u32, off_words: i32) -> u32 {
    0xb500_0000 | (((off_words as u32) & 0x0007_ffff) << 5) | rt
}
const fn enc_stp_pre(rt: u32, rt2: u32, rn: u32, imm_bytes: i32) -> u32 {
    let imm7 = ((imm_bytes / 8) as u32) & 0x7f;
    0xa980_0000 | (imm7 << 15) | (rt2 << 10) | (rn << 5) | rt
}
const fn enc_ldp_post(rt: u32, rt2: u32, rn: u32, imm_bytes: i32) -> u32 {
    let imm7 = ((imm_bytes / 8) as u32) & 0x7f;
    0xa8c0_0000 | (imm7 << 15) | (rt2 << 10) | (rn << 5) | rt
}
const fn enc_ldr_uimm(rt: u32, rn: u32, off_bytes: u32) -> u32 {
    0xf940_0000 | ((off_bytes / 8) << 10) | (rn << 5) | rt
}
const fn enc_str_uimm(rt: u32, rn: u32, off_bytes: u32) -> u32 {
    0xf900_0000 | ((off_bytes / 8) << 10) | (rn << 5) | rt
}
const fn enc_sub_sp_imm(imm12: u32) -> u32 {
    0xd100_03ff | ((imm12 & 0xfff) << 10)
}
const fn enc_add_sp_imm(imm12: u32) -> u32 {
    0x9100_03ff | ((imm12 & 0xfff) << 10)
}
