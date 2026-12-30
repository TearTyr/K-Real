//! Load-time superinstructions.
//!
//! The VM runs a private copy of each function's code in which the first word of
//! a common sequence gets a combined opcode. Nothing else changes: the other
//! words stay put, so jump targets, line tables, `.gec` files, the verifier and
//! `kreal dis` all see ordinary bytecode.
//!
//! A combined opcode handles only the plain case (integers, initialised globals).
//! Otherwise the VM switches back to the original code at the same position, so
//! errors, coercions and line numbers come from the ordinary instructions.

use std::rc::Rc;

use crate::regcode::{ConstVal, Op, a_of, b_of, bx_of, c_of, op_of};

// Opcode numbers that `Op::from_u8` rejects, so a file cannot contain them.
/// Lowest combined opcode; these carry no AUX word of their own.
pub const FIRST: u8 = 200;
pub const K_ADD: u8 = 200; // LoadK r,k ; Add a,b,r
pub const K_MUL: u8 = 201; // LoadK r,k ; Mul a,b,r
pub const K_MOD: u8 = 202; // LoadK r,k ; Mod a,b,r
pub const K_EQ: u8 = 203; //  LoadK r,k ; Eq a,b,r
pub const K_LT: u8 = 204; //  LoadK r,k ; Lt a,b,r
pub const INC_G: u8 = 205; // LoadG r,g ; AddIK s,r,imm ; StoreG s,g
pub const G2: u8 = 206; //    LoadG a,g ; LoadG c,h
pub const K_SUB: u8 = 207; // LoadK r,k ; Sub a,b,r
pub const G_K_LT: u8 = 208; // LoadG a,g ; LoadK r,k ; Lt d,a,r

/// Return `code` with combined opcodes written over sequence heads.
pub fn fuse(code: &Rc<[u32]>, consts: &[ConstVal]) -> Rc<[u32]> {
    let mut out: Vec<u32> = code.to_vec();
    let mut changed = false;
    let mut i = 0;
    while i < code.len() {
        let word = code[i];
        let Some(op) = Op::from_u8(op_of(word)) else {
            break;
        };
        let mut len = if op.has_aux() { 2 } else { 1 };
        let next = code.get(i + 1).copied();
        let mut head = None;
        if let Some(next) = next {
            if op == Op::LoadK
                && matches!(consts.get(usize::from(bx_of(word))), Some(ConstVal::Int(_)))
                && c_of(next) == a_of(word)
            {
                head = match Op::from_u8(op_of(next)) {
                    Some(Op::Add) => Some(K_ADD),
                    Some(Op::Sub) => Some(K_SUB),
                    Some(Op::Mul) => Some(K_MUL),
                    Some(Op::Mod) => Some(K_MOD),
                    Some(Op::Eq) => Some(K_EQ),
                    Some(Op::Lt) => Some(K_LT),
                    _ => None,
                };
                if head.is_some() {
                    len = 2;
                }
            } else if op == Op::LoadG {
                if op_of(next) == Op::AddIK as u8
                    && b_of(next) == a_of(word)
                    && let Some(&store) = code.get(i + 2)
                    && op_of(store) == Op::StoreG as u8
                    && a_of(store) == a_of(next)
                    && bx_of(store) == bx_of(word)
                {
                    head = Some(INC_G);
                    len = 3;
                } else if op_of(next) == Op::LoadK as u8
                    && a_of(next) != a_of(word)
                    && matches!(consts.get(usize::from(bx_of(next))), Some(ConstVal::Int(_)))
                    && let Some(&cmp) = code.get(i + 2)
                    && op_of(cmp) == Op::Lt as u8
                    && b_of(cmp) == a_of(word)
                    && c_of(cmp) == a_of(next)
                {
                    head = Some(G_K_LT);
                    len = 3;
                } else if op_of(next) == Op::LoadG as u8 {
                    head = Some(G2);
                    len = 2;
                }
            }
        }
        if let Some(head) = head {
            out[i] = (word & !0xff) | u32::from(head);
            changed = true;
        }
        i += len;
    }
    if changed { out.into() } else { Rc::clone(code) }
}
