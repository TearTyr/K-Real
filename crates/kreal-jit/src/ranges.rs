//! Rewrites `for each i in range(..)` into compare-and-jump bytecode, which the
//! SSA lowering understands. The VM still runs the original code.

use kreal::regcode::{ConstVal, FuncCode, Op, Program, a_of, abc, abx, b_of, bx_of, op_of};

/// The VM rejects longer ranges, so those are left for it to report.
const MAX_RANGE: i64 = 1_000_000;

fn op_at(code: &[u32], ip: usize) -> Option<Op> {
    Op::from_u8(op_of(*code.get(ip)?))
}

/// Returns the rewritten function. Loops it cannot rewrite are left alone,
/// which keeps the function out of native code.
pub fn lower_ranges(func: &FuncCode, program: &mut Program) -> Option<FuncCode> {
    let range = *program.global_index.get("range")?;
    let limit = program.add_const(ConstVal::Int(MAX_RANGE)).ok()?;
    let mut code = func.code.to_vec();
    let mut regs = func.max_regs;
    let original = code.len();
    let mut ip = 0;
    let mut callee_load: [Option<usize>; 256] = [None; 256];
    while ip < original {
        let op = op_at(&code, ip)?;
        let word = code[ip];
        let width = if op.has_aux() { 2 } else { 1 };
        if op == Op::LoadG && bx_of(word) == range {
            callee_load[usize::from(a_of(word))] = Some(ip);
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
        code.extend([jmp, u32::try_from(step).ok()?]);

        // `0 % 0` traps, which hands the call back to the VM for its error.
        code[too_long] = here(&code)?;
        code.push(abc(Op::Sub, len, len, len));
        code.push(abc(Op::Mod, len, len, len));
        code.extend([jmp, u32::try_from(step).ok()?]);

        let advance = here(&code)?;
        code.push(abc(Op::Lt, more, next, end));
        code.extend([abc(Op::JmpIfFalse, more, 0, 0), exit]);
        code.push(abc(Op::Move, var, next, 0));
        code.push(abc(Op::AddIK, next, next, 1));
        code.extend([jmp, u32::try_from(step + 2).ok()?]);

        let nop = abc(Op::Nop, 0, 0, 0);
        code[load] = nop;
        code[ip..ip + 4].copy_from_slice(&[jmp, enter, nop, nop]);
        code[step..step + 2].copy_from_slice(&[jmp, advance]);
        ip = step + 2;
    }
    Some(FuncCode {
        code: code.into(),
        max_regs: regs,
        ..func.clone()
    })
}
