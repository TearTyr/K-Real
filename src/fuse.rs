//! Load-time translation for the fast interpreter loop (`src/vm/fast.rs`).
//!
//! The first time a function runs, its code is copied into 64-bit words, one per
//! original word and at the same position, so jump targets, line tables, `.gec`
//! files, the verifier and `kreal dis` all keep describing ordinary bytecode.
//!
//! A word is the original instruction with 32 extra bits, `D`: a jump target, a
//! small constant, or both targets of a comparison and the branch after it. The
//! first word of a common sequence gets a combined opcode; the rest stay put, so
//! jumping into the middle still works. The word after a two-word instruction
//! holds that place's inline cache.
//!
//! The fast loop handles only the plain cases. For anything else it stops at the
//! same position and `Vm::step` runs the original instruction, so errors,
//! coercions, fuel and line numbers come from one place.

use crate::intern::SymId;
use crate::regcode::{Op, a_of, b_of, bx_of, c_of, op_of};
use crate::value::Value;

// Numbers that `Op::from_u8` rejects, so a file cannot contain them.
pub const K_ADD: u8 = 66; // LoadK r,k ; Add a,b,r    (k is a small integer)
pub const K_SUB: u8 = 67;
pub const K_MUL: u8 = 68;
pub const K_MOD: u8 = 69; // k > 0
pub const K_EQ: u8 = 70; //  LoadK r,k ; Eq a,b,r ; maybe a branch on a
pub const K_LT: u8 = 71;
pub const INC_G: u8 = 72; // LoadG r,g ; AddIK s,r,imm ; StoreG s,g
pub const G2: u8 = 73; //    LoadG a,g ; LoadG c,h
pub const G_K_LT: u8 = 74; // LoadG a,g ; LoadK r,k ; Lt d,a,r ; maybe a branch on d
pub const JMP_STEP: u8 = 75; // Jmp to a StepIter over a register
pub const STEP_G: u8 = 76; //  StepIter over a global
pub const LIST_ADD: u8 = 77;
pub const LIST_POP: u8 = 78;
pub const MAP_GET: u8 = 79;
pub const SQRT: u8 = 80;
pub const FLOOR: u8 = 81;
pub const BIT_AND: u8 = 82;
pub const BIT_OR: u8 = 83;
pub const BIT_XOR: u8 = 84;
pub const BIT_SHL: u8 = 85;
pub const BIT_SHR: u8 = 86;
pub const RETURN_PLAIN: u8 = 87; // Return with no loop, handler or capture to undo
pub const TEXT_TEST: u8 = 88; // contains, starts_with or ends_with
/// Always handled by `Vm::step`.
pub const SLOW: u8 = 127;

/// An inline cache that matches nothing.
pub const NO_CACHE: u64 = u64::MAX;

/// Method names with their own opcode or shortcut.
#[derive(Clone, Copy)]
pub struct MethodSyms {
    pub add: SymId,
    pub pop: SymId,
    pub get: SymId,
    pub has: SymId,
    pub contains: SymId,
    pub starts_with: SymId,
    pub ends_with: SymId,
    pub sqrt: SymId,
    pub floor: SymId,
    pub split: SymId,
    pub upper: SymId,
    pub lower: SymId,
    pub replace: SymId,
    pub join: SymId,
    pub filter: SymId,
    pub map: SymId,
    pub band: SymId,
    pub bor: SymId,
    pub bxor: SymId,
    pub shl: SymId,
    pub shr: SymId,
}

/// The original instruction `word` with opcode `op` and extra bits `d`.
pub fn pack(op: u8, word: u32, d: u32) -> u64 {
    u64::from((word & !0xff) | u32::from(op)) | (u64::from(d) << 32)
}

fn method_op(name: SymId, argc: u8, syms: &MethodSyms) -> u8 {
    let table = [
        (syms.add, 1, LIST_ADD),
        (syms.pop, 0, LIST_POP),
        (syms.get, 2, MAP_GET),
        (syms.sqrt, 1, SQRT),
        (syms.floor, 1, FLOOR),
        (syms.band, 2, BIT_AND),
        (syms.bor, 2, BIT_OR),
        (syms.bxor, 2, BIT_XOR),
        (syms.shl, 2, BIT_SHL),
        (syms.shr, 2, BIT_SHR),
        (syms.contains, 1, TEXT_TEST),
        (syms.starts_with, 1, TEXT_TEST),
        (syms.ends_with, 1, TEXT_TEST),
    ];
    table
        .iter()
        .find(|(sym, args, _)| *sym == name && *args == argc)
        .map_or(Op::CallMethod as u8, |found| found.2)
}

/// Translates `code`. With `fuel`, everything that uses fuel is left to
/// `Vm::step`; with `native`, so are plain calls.
pub fn fuse(
    code: &[u32],
    consts: &[Value],
    syms: &MethodSyms,
    fuel: bool,
    native: bool,
) -> Box<[u64]> {
    let mut out = vec![NO_CACHE; code.len()];
    let op_at = |i: usize| code.get(i).and_then(|&w| Op::from_u8(op_of(w)));
    let aux_at = |i: usize| code.get(i + 1).copied().unwrap_or(0);
    // Both targets of a comparison must fit in 16 bits.
    let small = code.len() <= usize::from(u16::MAX);
    // Where a jump really ends up. Fuel counts jumps, so there it stays as is.
    let land = |mut to: u32| {
        for _ in 0..4 {
            if fuel || op_at(to as usize) != Some(Op::Jmp) {
                break;
            }
            to = aux_at(to as usize);
        }
        to
    };
    // The targets of a branch at `at` that jumps to AUX when `on` holds.
    let pair = |at: usize, on: bool| {
        let (next, to) = (at as u32 + 2, land(aux_at(at)));
        if on {
            to | (next << 16)
        } else {
            next | (to << 16)
        }
    };
    let back = |at: usize| fuel && aux_at(at) as usize <= at;

    let mut plain = true;
    let mut i = 0;
    while let Some(op) = op_at(i) {
        let word = code[i];
        let next = code.get(i + 1).copied().unwrap_or(0);
        let mut d = if op.has_aux() { next } else { 0 };
        let mut head = op as u8;
        match op {
            Op::LoadK => {
                if let Some(&Value::Int(k)) = consts.get(usize::from(bx_of(word)))
                    && let Ok(k) = i32::try_from(k)
                    && c_of(next) == a_of(word)
                {
                    d = k as u32;
                    head = match op_at(i + 1) {
                        Some(Op::Add) => K_ADD,
                        Some(Op::Sub) => K_SUB,
                        Some(Op::Mul) => K_MUL,
                        Some(Op::Mod) if k > 0 => K_MOD,
                        Some(Op::Eq) if small => K_EQ,
                        Some(Op::Lt) if small => K_LT,
                        _ => head,
                    };
                }
            }
            Op::LoadG => {
                let third = code.get(i + 2).copied().unwrap_or(0);
                if op_at(i + 1) == Some(Op::AddIK)
                    && b_of(next) == a_of(word)
                    && op_at(i + 2) == Some(Op::StoreG)
                    && a_of(third) == a_of(next)
                    && bx_of(third) == bx_of(word)
                {
                    head = INC_G;
                } else if op_at(i + 1) == Some(Op::LoadK)
                    && a_of(next) != a_of(word)
                    && let Some(&Value::Int(k)) = consts.get(usize::from(bx_of(next)))
                    && let Ok(k) = i32::try_from(k)
                    && op_at(i + 2) == Some(Op::Lt)
                    && b_of(third) == a_of(word)
                    && c_of(third) == a_of(next)
                    && small
                {
                    head = G_K_LT;
                    d = k as u32;
                } else if op_at(i + 1) == Some(Op::LoadG) {
                    head = G2;
                    d = next;
                }
            }
            Op::Eq
            | Op::NotEq
            | Op::Lt
            | Op::Gt
            | Op::LtEq
            | Op::GtEq
            | Op::LtIK
            | Op::LeIK
            | Op::GtIK
            | Op::GeIK
            | Op::IsNone
            | Op::IsNotNone => {
                let after = i as u32 + 1;
                d = after | (after << 16);
                if a_of(next) == a_of(word) && !back(i + 1) {
                    match op_at(i + 1) {
                        Some(Op::JmpIfFalse) => d = pair(i + 1, false),
                        Some(Op::JmpIfTrue) => d = pair(i + 1, true),
                        _ => {}
                    }
                }
                if !small {
                    head = SLOW;
                }
            }
            Op::JmpIfFalse | Op::JmpIfTrue => {
                d = pair(i, op == Op::JmpIfTrue);
                head = Op::JmpIfFalse as u8;
                if !small || back(i) {
                    head = SLOW;
                }
            }
            Op::Jmp => {
                d = land(next);
                if back(i) {
                    head = SLOW;
                } else if !fuel
                    && op_at(d as usize) == Some(Op::StepIter)
                    && a_of(code[d as usize]) == 0
                {
                    head = JMP_STEP;
                }
            }
            Op::StepRepeat | Op::StepIter if fuel => head = SLOW,
            Op::StepIter if a_of(word) != 0 => head = STEP_G,
            Op::CallPos if fuel || native => head = SLOW,
            Op::CallMethod => {
                if let Some(&Value::Sym(name)) = consts.get(next as usize) {
                    head = method_op(name, b_of(word), syms);
                }
                if fuel && head == op as u8 {
                    head = SLOW;
                }
            }
            Op::EnterIter | Op::EnterRange | Op::EnterRepeat | Op::PushHandler | Op::Closure => {
                plain = false
            }
            _ => {}
        }
        out[i] = pack(head, word, d);
        i += if op.has_aux() { 2 } else { 1 };
    }
    if plain {
        // Caches are all ones here, so only real instructions can match.
        for word in &mut out {
            if *word as u8 == Op::Return as u8 {
                *word += u64::from(RETURN_PLAIN - Op::Return as u8);
            }
        }
    }
    out.into()
}
