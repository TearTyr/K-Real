//! Rewrites `for each i in range(..)` into compare-and-jump bytecode, which the
//! SSA lowering understands. The VM still runs the original code.

use kreal::regcode::{ConstVal, FuncCode, Op, Program, a_of, abc, abx, b_of, bx_of, c_of, op_of};

/// The VM rejects longer ranges, so those are left for it to report.
const MAX_RANGE: i64 = 1_000_000;

fn op_at(code: &[u32], ip: usize) -> Option<Op> {
    Op::from_u8(op_of(*code.get(ip)?))
}

fn is_branch_op(op: Op) -> bool {
    matches!(
        op,
        Op::Jmp
            | Op::JmpIfFalse
            | Op::JmpIfTrue
            | Op::JmpIfSet
            | Op::StepIter
            | Op::StepRepeat
            | Op::PushHandler
            | Op::EnterRange
    )
}

/// Marks every instruction index targeted by a jump within `code`.
fn jump_targets(code: &[u32]) -> Vec<bool> {
    let mut targets = vec![false; code.len()];
    let mut ip = 0;
    while ip < code.len() {
        let Some(op) = op_at(code, ip) else {
            break;
        };
        if is_branch_op(op)
            && let Some(&aux) = code.get(ip + 1)
            && let Some(slot) = targets.get_mut(aux as usize)
        {
            *slot = true;
        }
        ip += if op.has_aux() { 2 } else { 1 };
    }
    targets
}

/// Returns the register written by `op`, if any.
fn written_reg(op: Op, word: u32, aux: u32) -> Option<u8> {
    match op {
        Op::CallPos | Op::CallMethod => Some(c_of(word)),
        Op::CallNamed => u8::try_from(aux).ok(),
        Op::StepIter | Op::PushHandler | Op::DefineModel | Op::Import | Op::ImportFile => {
            if a_of(word) == 0 {
                u8::try_from(bx_of(word)).ok()
            } else {
                None
            }
        }
        Op::LoadK
        | Op::LoadG
        | Op::Move
        | Op::LoadNone
        | Op::BuildList
        | Op::BuildMap
        | Op::Concat
        | Op::GetIndex
        | Op::Neg
        | Op::Not
        | Op::IsNone
        | Op::IsNotNone
        | Op::Add
        | Op::Sub
        | Op::Mul
        | Op::Div
        | Op::Mod
        | Op::Pow
        | Op::Eq
        | Op::NotEq
        | Op::Lt
        | Op::Gt
        | Op::LtEq
        | Op::GtEq
        | Op::In
        | Op::AddIK
        | Op::SubIK
        | Op::LtIK
        | Op::LeIK
        | Op::GtIK
        | Op::GeIK
        | Op::LoadUpval
        | Op::GetField
        | Op::Closure => Some(a_of(word)),
        _ => None,
    }
}

/// Returns the rewritten function. Loops it cannot rewrite are left alone,
/// which keeps the function out of native code.
pub fn lower_ranges(func: &FuncCode, program: &mut Program) -> Option<FuncCode> {
    let range = *program.global_index.get("range")?;
    let limit = program.add_const(ConstVal::Int(MAX_RANGE)).ok()?;
    let mut code = func.code.to_vec();
    let mut regs = func.max_regs;
    let original = code.len();
    let is_target = jump_targets(&code);
    let mut trampolines: Vec<(u32, u32)> = Vec::new();
    let mut ip = 0;
    let mut callee_load: [Option<usize>; 256] = [None; 256];
    while ip < original {
        // A jump landing between the load and its use would skip the load. One
        // landing on the load itself (as when a loop follows a loop) runs it.
        if is_target[ip] {
            callee_load = [None; 256];
        }
        let op = op_at(&code, ip)?;
        let word = code[ip];
        let aux = if op.has_aux() { *code.get(ip + 1)? } else { 0 };
        let width = if op.has_aux() { 2 } else { 1 };
        if op == Op::LoadG && bx_of(word) == range {
            callee_load[usize::from(a_of(word))] = Some(ip);
        } else if let Some(dst) = written_reg(op, word, aux) {
            callee_load[usize::from(dst)] = None;
        }
        if op != Op::EnterRange {
            ip += width;
            continue;
        }
        let (at, argc) = (a_of(word), b_of(word));
        let step = *code.get(ip + 1)? as usize;
        let shape = (1..=2).contains(&argc)
            && step == ip + 4
            && op_at(&code, ip + 2) == Some(Op::CallPos)
            && op_at(&code, ip + 3) == Some(Op::EnterIter)
            && op_at(&code, step) == Some(Op::StepIter)
            && a_of(*code.get(step)?) == 0;
        let load = callee_load[usize::from(at)];
        let (true, Some(load)) = (shape, load) else {
            ip += width;
            continue;
        };
        let var = u8::try_from(bx_of(code[step])).ok()?;
        let exit = *code.get(step + 1)?;
        // Five hidden registers: counter, end, length, limit and condition.
        let [next, end, len, max, more] = [regs, regs + 1, regs + 2, regs + 3, regs + 4];
        regs = regs.checked_add(5)?;
        let here = |code: &Vec<u32>| u32::try_from(code.len()).ok();
        let jmp = abc(Op::Jmp, 0, 0, 0);

        let enter = here(&code)?;
        code.push(abc(Op::Move, end, at.checked_add(argc)?, 0));
        code.push(if argc == 2 {
            abc(Op::Move, next, at.checked_add(1)?, 0)
        } else {
            abc(Op::Sub, next, end, end)
        });
        code.push(abc(Op::Sub, len, end, next));
        code.push(abx(Op::LoadK, max, limit));
        code.push(abc(Op::Gt, more, len, max));
        let too_long = code.len() + 1;
        code.extend([abc(Op::JmpIfTrue, more, 0, 0), 0]);
        let enter_done = code.len() + 1;
        code.extend([jmp, 0]);

        // `0 % 0` traps, which hands the call back to the VM for its error.
        code[too_long] = here(&code)?;
        code.push(abc(Op::Sub, len, len, len));
        code.push(abc(Op::Mod, len, len, len));
        code.extend([jmp, u32::try_from(step).ok()?]);

        let advance = here(&code)?;
        code[enter_done] = advance;
        code.push(abc(Op::Lt, more, next, end));
        code.extend([abc(Op::JmpIfFalse, more, 0, 0), exit]);
        code.push(abc(Op::Move, var, next, 0));
        code.push(abc(Op::AddIK, next, next, 1));
        code.extend([jmp, u32::try_from(step + 2).ok()?]);

        let nop = abc(Op::Nop, 0, 0, 0);
        code[load] = nop;
        code[ip..ip + 4].copy_from_slice(&[jmp, enter, nop, nop]);
        code[step..step + 2].copy_from_slice(&[jmp, advance]);
        trampolines.push((u32::try_from(step).ok()?, advance));
        callee_load[usize::from(at)] = None;
        ip = step + 2;
    }
    // Redirect loop back-edges and `continue` jumps straight to `advance`.
    if !trampolines.is_empty() {
        let mut j = 0;
        while j < original {
            let Some(op) = op_at(&code, j) else {
                break;
            };
            if is_branch_op(op)
                && let Some(target) = code.get_mut(j + 1)
                && let Some(&(_, adv)) = trampolines.iter().find(|&&(s, _)| s == *target)
            {
                *target = adv;
            }
            j += if op.has_aux() { 2 } else { 1 };
        }
    }
    Some(FuncCode {
        code: code.into(),
        max_regs: regs,
        ..func.clone()
    })
}
