//! Picks the functions that are safe to run as native code and runs them.
//!
//! A function qualifies only if it takes one argument and, given an integer,
//! every value in it is provably an integer or a boolean. Such code has no side
//! effects, so when it traps the VM can simply run the same call again.

use kreal::lir::lower_to_lir;
use kreal::regcode::Program;
use kreal::ssa::{
    SsaFunc, SsaId, SsaOp, SsaTerm, is_native_i64_eligible, lower_func, reachable_blocks,
    verify_ssa,
};
use kreal::vm::NativeCalls;

use crate::JitCode;

/// Native recursion stays within this much of the default 8 MiB stack.
const STACK_BUDGET: usize = 4 << 20;
const MAX_NATIVE_DEPTH: usize = 10_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ty {
    Int,
    Bool,
}

struct Compiled {
    code: JitCode,
    max_depth: usize,
}

pub struct Native {
    funcs: Vec<Option<Compiled>>,
}

impl Native {
    pub fn new(program: &Program) -> Self {
        let lowered: Vec<SsaFunc> = program
            .funcs
            .iter()
            .map(|f| lower_func(f, program))
            .collect();
        // A recursive call is only direct if nothing ever rebinds the name.
        let rebound = |name: &str| {
            let Some(&global) = program.global_index.get(name) else {
                return true;
            };
            let stores = lowered
                .iter()
                .flat_map(|f| &f.insts)
                .filter(|op| matches!(op, SsaOp::StoreGlobal(g, _) if *g == global))
                .count();
            stores > 1
        };
        let blocked: Vec<bool> = program
            .funcs
            .iter()
            .zip(&lowered)
            .map(|(code, ssa)| {
                let recursive = ssa.insts.iter().any(|o| matches!(o, SsaOp::CallSelf1(_)));
                code.params.len() != 1
                    || code.params[0].has_default
                    || !code.upvalues.is_empty()
                    || (recursive && rebound(&code.name))
            })
            .collect();
        let funcs = lowered
            .iter()
            .zip(blocked)
            .map(|(ssa, blocked)| if blocked { None } else { compile(ssa) })
            .collect();
        Self { funcs }
    }

    pub fn compiled(&self) -> usize {
        self.funcs.iter().flatten().count()
    }
}

fn compile(ssa: &SsaFunc) -> Option<Compiled> {
    // No `optimize` here: it drops unused arithmetic, and with it the overflow
    // and divide-by-zero errors that the VM would report.
    if verify_ssa(ssa).is_err() || !is_native_i64_eligible(ssa) || !well_typed(ssa) {
        return None;
    }
    let lir = lower_to_lir(ssa);
    #[cfg(target_arch = "x86_64")]
    let bytes = kreal::emit_x64::emit_x64_checked(&lir).ok()?;
    #[cfg(target_arch = "aarch64")]
    let bytes = kreal::emit_arm64::emit_arm64_checked(&lir).ok()?;
    // Slots, plus saved registers, the return address and alignment.
    let frame = (usize::from(lir.max_regs) + lir.spill_slots as usize + 8) * 8 + 96;
    Some(Compiled {
        code: JitCode::compile_bytes(&bytes).ok()?,
        max_depth: (STACK_BUDGET / frame).min(MAX_NATIVE_DEPTH),
    })
}

/// True when types never mix, every local is assigned before it is read, and
/// every path returns an integer.
fn well_typed(f: &SsaFunc) -> bool {
    let live = reachable_blocks(f);
    let slots = usize::from(f.max_regs.max(1));
    let mut types: Vec<Option<Ty>> = vec![None; f.insts.len()];
    let mut locals: Vec<Option<Ty>> = vec![None; slots];
    locals[0] = Some(Ty::Int);
    // `assigned[b]` holds the locals written on every path into block `b`.
    let mut assigned = vec![vec![true; slots]; f.blocks.len()];
    let entry = f.entry_bb as usize;
    if entry >= f.blocks.len() {
        return false;
    }
    assigned[entry] = (0..slots).map(|i| i == 0).collect();

    // Types and assignments settle within a few passes over the blocks.
    let mut ok = true;
    for _ in 0..=f.blocks.len() + 1 {
        ok = true;
        for (at, bb) in f.blocks.iter().enumerate() {
            if !live[at] {
                continue;
            }
            let mut have = assigned[at].clone();
            for &id in &bb.insts {
                let op = f.insts[id.0 as usize];
                let get = |v: SsaId| types.get(v.0 as usize).copied().flatten();
                let ints = |a, b| get(a) == Some(Ty::Int) && get(b) == Some(Ty::Int);
                let ty = match op {
                    SsaOp::Nop => continue,
                    SsaOp::Param(0) | SsaOp::ConstInt(_) => Some(Ty::Int),
                    SsaOp::ConstBool(_) => Some(Ty::Bool),
                    SsaOp::LoadLocal(r) => {
                        let r = usize::from(r);
                        ok &= have.get(r) == Some(&true);
                        locals.get(r).copied().flatten()
                    }
                    SsaOp::StoreLocal(r, v) => {
                        let r = usize::from(r);
                        let new = get(v);
                        if r >= slots || new.is_none() {
                            ok = false;
                        } else {
                            ok &= locals[r].is_none() || locals[r] == new;
                            locals[r] = new;
                            have[r] = true;
                        }
                        continue;
                    }
                    SsaOp::Neg(a) | SsaOp::CallSelf1(a) => {
                        ok &= get(a) == Some(Ty::Int);
                        Some(Ty::Int)
                    }
                    SsaOp::AddIK(a, _) | SsaOp::SubIK(a, _) => {
                        ok &= get(a) == Some(Ty::Int);
                        Some(Ty::Int)
                    }
                    SsaOp::Add(a, b)
                    | SsaOp::Sub(a, b)
                    | SsaOp::Mul(a, b)
                    | SsaOp::Div(a, b)
                    | SsaOp::Mod(a, b) => {
                        ok &= ints(a, b);
                        Some(Ty::Int)
                    }
                    SsaOp::Lt(a, b) | SsaOp::Gt(a, b) | SsaOp::LtEq(a, b) | SsaOp::GtEq(a, b) => {
                        ok &= ints(a, b);
                        Some(Ty::Bool)
                    }
                    SsaOp::Eq(a, b) | SsaOp::NotEq(a, b) => {
                        ok &= get(a).is_some() && get(a) == get(b);
                        Some(Ty::Bool)
                    }
                    SsaOp::LtIK(a, _)
                    | SsaOp::LeIK(a, _)
                    | SsaOp::GtIK(a, _)
                    | SsaOp::GeIK(a, _) => {
                        ok &= get(a) == Some(Ty::Int);
                        Some(Ty::Bool)
                    }
                    SsaOp::Not(a) => {
                        ok &= get(a) == Some(Ty::Bool);
                        Some(Ty::Bool)
                    }
                    _ => {
                        ok = false;
                        None
                    }
                };
                if let Some(slot) = types.get_mut(id.0 as usize) {
                    *slot = ty;
                }
            }
            let get = |v: SsaId| types.get(v.0 as usize).copied().flatten();
            let next: Vec<u32> = match bb.term {
                SsaTerm::Return(v) => {
                    ok &= get(v) == Some(Ty::Int);
                    Vec::new()
                }
                SsaTerm::Jmp(t) => vec![t],
                SsaTerm::Branch {
                    cond,
                    then_bb,
                    else_bb,
                } => {
                    ok &= get(cond) == Some(Ty::Bool);
                    vec![then_bb, else_bb]
                }
                SsaTerm::Unreachable => {
                    ok = false;
                    Vec::new()
                }
            };
            for t in next {
                if let Some(into) = assigned.get_mut(t as usize) {
                    for (slot, &h) in into.iter_mut().zip(&have) {
                        *slot &= h;
                    }
                }
            }
        }
    }
    ok
}

impl NativeCalls for Native {
    fn call(&mut self, func_id: u32, arg: i64, depth: usize) -> Option<i64> {
        let slot = self.funcs.get_mut(func_id as usize)?;
        let compiled = slot.as_ref()?;
        let depth = i64::try_from(depth.min(compiled.max_depth)).ok()?;
        // SAFETY: `compile` only builds checked code for this architecture.
        let (value, trapped) = unsafe { compiled.code.call_checked(arg, depth) };
        if trapped {
            // Leave this function to the VM from now on, which also reports
            // the error, and avoid retrying at every level of the recursion.
            *slot = None;
            return None;
        }
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::Native;
    use kreal::vm::NativeCalls;

    fn native(src: &str) -> (Native, u32) {
        let program = kreal::compile_source(src).expect("compile");
        let id = program.funcs.iter().position(|f| f.name == "f").expect("f");
        (Native::new(&program), id as u32)
    }

    #[test]
    fn recursion_runs_natively_within_the_depth_budget() {
        let src = "when f(n):\n    if n < 2:\n        return n\n    end\n    return f(n - 1) + f(n - 2)\nend\n";
        let (mut jit, id) = native(src);
        assert_eq!(jit.call(id, 20, 100), Some(6765));
        assert_eq!(jit.call(id, 50, 10), None);
        assert_eq!(jit.call(id, 2, 100), None, "stays with the VM after a trap");
    }

    #[test]
    fn unused_arithmetic_still_traps() {
        let src = "when f(n):\n    unused = n / 0\n    return n\nend\n";
        let (mut jit, id) = native(src);
        assert_eq!(jit.call(id, 1, 10), None);
    }

    #[test]
    fn mixed_types_and_rebound_names_are_not_compiled() {
        for src in [
            "when f(n):\n    return n > 0\nend\n",
            "when f(n):\n    return n * 1.5\nend\n",
            "when f(n):\n    if n < 1:\n        return 0\n    end\n    return f(n - 1)\nend\nf = 3\n",
        ] {
            let (jit, _) = native(src);
            assert_eq!(jit.compiled(), 0, "{src}");
        }
    }
}
