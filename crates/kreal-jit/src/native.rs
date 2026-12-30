//! Picks the functions that are safe to run as native code and runs them.
//!
//! A function qualifies only if it takes at most one argument and, given an integer,
//! every value in it is provably an integer or a boolean. Such code has no side
//! effects, so when it traps the VM can simply run the same call again.

use kreal::lir::lower_to_lir;
use kreal::regcode::{FuncCode, Program};
use kreal::ssa::{SsaFunc, SsaId, SsaOp, SsaTerm, is_native_i64_eligible, lower_func, verify_ssa};
use kreal::vm::NativeCalls;

use crate::JitCode;
use crate::ranges::lower_ranges;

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
    params: usize,
    max_depth: usize,
}

pub struct Native {
    funcs: Vec<Option<Compiled>>,
}

impl Native {
    pub fn new(program: &Program) -> Self {
        let mut work = program.clone();
        // Range loops are rewritten only while `range` still means the builtin.
        let shadowed = stored(program, &lower_all(&program.funcs, program), "range") > 0;
        let funcs: Vec<FuncCode> = program
            .funcs
            .iter()
            .map(|f| {
                let rewritten = (!shadowed).then(|| lower_ranges(f, &mut work)).flatten();
                rewritten.unwrap_or_else(|| f.clone())
            })
            .collect();
        let lowered = lower_all(&funcs, &work);
        let funcs = funcs
            .iter()
            .zip(&lowered)
            .map(|(code, ssa)| {
                let params = code.params.len();
                let recursive = ssa.insts.iter().any(|o| matches!(o, SsaOp::CallSelf1(_)));
                // A recursive call is only direct if nothing rebinds the name.
                let blocked = params > 1
                    || code.params.iter().any(|p| p.has_default)
                    || !code.upvalues.is_empty()
                    || (recursive && stored(program, &lowered, &code.name) > 1);
                if blocked { None } else { compile(ssa, params) }
            })
            .collect();
        Self { funcs }
    }

    pub fn compiled(&self) -> usize {
        self.funcs.iter().flatten().count()
    }
}

fn lower_all(funcs: &[FuncCode], program: &Program) -> Vec<SsaFunc> {
    funcs.iter().map(|f| lower_func(f, program)).collect()
}

/// How many instructions assign the global `name`; unknown names count as many.
fn stored(program: &Program, funcs: &[SsaFunc], name: &str) -> usize {
    let Some(&global) = program.global_index.get(name) else {
        return usize::MAX;
    };
    funcs
        .iter()
        .flat_map(|f| &f.insts)
        .filter(|op| matches!(op, SsaOp::StoreGlobal(g, _) if *g == global))
        .count()
}

fn compile(ssa: &SsaFunc, params: usize) -> Option<Compiled> {
    // No `optimize` here: it drops unused arithmetic, and with it the overflow
    // and divide-by-zero errors that the VM would report.
    if verify_ssa(ssa).is_err() || !is_native_i64_eligible(ssa) || !well_typed(ssa, params) {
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
        params,
        max_depth: (STACK_BUDGET / frame).min(MAX_NATIVE_DEPTH),
    })
}

/// True when every value has one type where it is used, every local is assigned
/// before it is read, and every path returns an integer. Registers are reused,
/// so types are tracked along each path rather than per register.
fn well_typed(f: &SsaFunc, params: usize) -> bool {
    let slots = usize::from(f.max_regs.max(1));
    let entry = f.entry_bb as usize;
    // Local types on entry to each block reached so far; `None` is unusable.
    let mut states: Vec<Option<Vec<Option<Ty>>>> = vec![None; f.blocks.len()];
    let Some(first) = states.get_mut(entry) else {
        return false;
    };
    *first = Some(
        (0..slots)
            .map(|i| (i < params).then_some(Ty::Int))
            .collect(),
    );
    let mut types: Vec<Option<Ty>> = vec![None; f.insts.len()];
    let mut work = vec![entry];
    // States only lose information, so this ends and early failure is safe.
    while let Some(at) = work.pop() {
        let (Some(bb), Some(Some(state))) = (f.blocks.get(at), states.get(at)) else {
            return false;
        };
        let mut locals = state.clone();
        for &id in &bb.insts {
            let op = f.insts[id.0 as usize];
            let get = |v: SsaId| types.get(v.0 as usize).copied().flatten();
            let int = |v| get(v) == Some(Ty::Int);
            let ty = match op {
                SsaOp::Nop => continue,
                SsaOp::Param(0) | SsaOp::ConstInt(_) => Some(Ty::Int),
                SsaOp::ConstBool(_) => Some(Ty::Bool),
                SsaOp::LoadLocal(r) => locals.get(usize::from(r)).copied().flatten(),
                SsaOp::StoreLocal(r, v) => {
                    let (Some(slot), Some(new)) = (locals.get_mut(usize::from(r)), get(v)) else {
                        return false;
                    };
                    *slot = Some(new);
                    continue;
                }
                SsaOp::Neg(a) | SsaOp::CallSelf1(a) | SsaOp::AddIK(a, _) | SsaOp::SubIK(a, _) => {
                    int(a).then_some(Ty::Int)
                }
                SsaOp::Add(a, b)
                | SsaOp::Sub(a, b)
                | SsaOp::Mul(a, b)
                | SsaOp::Div(a, b)
                | SsaOp::Mod(a, b) => (int(a) && int(b)).then_some(Ty::Int),
                SsaOp::Lt(a, b) | SsaOp::Gt(a, b) | SsaOp::LtEq(a, b) | SsaOp::GtEq(a, b) => {
                    (int(a) && int(b)).then_some(Ty::Bool)
                }
                SsaOp::Eq(a, b) | SsaOp::NotEq(a, b) => {
                    (get(a).is_some() && get(a) == get(b)).then_some(Ty::Bool)
                }
                SsaOp::LtIK(a, _) | SsaOp::LeIK(a, _) | SsaOp::GtIK(a, _) | SsaOp::GeIK(a, _) => {
                    int(a).then_some(Ty::Bool)
                }
                SsaOp::Not(a) => (get(a) == Some(Ty::Bool)).then_some(Ty::Bool),
                _ => None,
            };
            let (Some(ty), Some(slot)) = (ty, types.get_mut(id.0 as usize)) else {
                return false;
            };
            *slot = Some(ty);
        }
        let get = |v: SsaId| types.get(v.0 as usize).copied().flatten();
        let next = match bb.term {
            SsaTerm::Return(v) if get(v) == Some(Ty::Int) => Vec::new(),
            SsaTerm::Jmp(t) => vec![t as usize],
            SsaTerm::Branch {
                cond,
                then_bb,
                else_bb,
            } if get(cond) == Some(Ty::Bool) => vec![then_bb as usize, else_bb as usize],
            _ => return false,
        };
        for t in next {
            let Some(into) = states.get_mut(t) else {
                return false;
            };
            let changed = match into {
                None => {
                    *into = Some(locals.clone());
                    true
                }
                Some(old) => {
                    let mut changed = false;
                    for (slot, new) in old.iter_mut().zip(&locals) {
                        if slot.is_some() && slot != new {
                            *slot = None;
                            changed = true;
                        }
                    }
                    changed
                }
            };
            if changed {
                work.push(t);
            }
        }
    }
    true
}

impl NativeCalls for Native {
    fn call(&mut self, func_id: u32, arg: Option<i64>, depth: usize) -> Option<i64> {
        let slot = self.funcs.get_mut(func_id as usize)?;
        // A wrong argument count is the VM's error to report.
        let compiled = slot
            .as_ref()
            .filter(|c| c.params == usize::from(arg.is_some()))?;
        let depth = i64::try_from(depth.min(compiled.max_depth)).ok()?;
        // SAFETY: `compile` only builds checked code for this architecture.
        let (value, trapped) = unsafe { compiled.code.call_checked(arg.unwrap_or(0), depth) };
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
        assert_eq!(jit.call(id, Some(20), 100), Some(6765));
        assert_eq!(jit.call(id, Some(50), 10), None);
        assert_eq!(
            jit.call(id, Some(2), 100),
            None,
            "stays with the VM after a trap"
        );
    }

    #[test]
    fn unused_arithmetic_still_traps() {
        let src = "when f(n):\n    unused = n / 0\n    return n\nend\n";
        let (mut jit, id) = native(src);
        assert_eq!(jit.call(id, Some(1), 10), None);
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

    #[test]
    fn range_loops_run_natively_and_keep_the_range_limit() {
        let src = "when f(n):\n    t = 0\n    for each i in range(n):\n        t += i\n    end\n    return t\nend\n";
        let (mut jit, id) = native(src);
        assert_eq!(jit.call(id, Some(10), 10), Some(45));
        assert_eq!(jit.call(id, Some(-3), 10), Some(0));
        assert_eq!(jit.call(id, Some(1_000_001), 10), None);

        let shadowed = format!("{src}when range(n):\n    return n\nend\n");
        let (mut jit, id) = native(&shadowed);
        assert_eq!(jit.call(id, Some(3), 10), None);
    }

    #[test]
    fn sequential_range_loops_and_const_mod_match_vm() {
        let src = r#"
when f(n):
    acc = 0
    for each i in range(n):
        if i % 3 == 0:
            acc += i
        else:
            acc -= 1
        end
    end
    for each j in range(1, 5):
        if j == 2:
            continue
        end
        acc += j
    end
    return acc
end
"#;
        let (mut jit, id) = native(src);
        assert_eq!(jit.call(id, Some(10), 10), Some(20));
        assert_eq!(jit.call(id, Some(0), 10), Some(8));
    }

    #[test]
    fn nested_and_conditional_range_loops_match_vm() {
        let src = r#"
when f(n):
    acc = 0
    if n > 3:
        acc = 100
    end
    for each i in range(n):
        for each j in range(i):
            acc += j
        end
        for each k in range(2):
            acc += k
        end
    end
    for each m in range(n):
        acc += m
    end
    return acc
end
"#;
        let (mut jit, id) = native(src);
        for n in [0, 1, 3, 4, 9] {
            let mut host = kreal::BufferHost::new();
            kreal::run_source(&format!("{src}print f({n})\n"), &mut host).expect("vm");
            let vm = host.output.trim().parse::<i64>().expect("number");
            assert_eq!(jit.call(id, Some(n), 10), Some(vm), "n = {n}");
        }
    }

    #[test]
    fn dynamic_and_negative_div_mod_still_trap() {
        let (mut jit, id) = native("when f(d):\n    return -9223372036854775807 / d\nend\n");
        assert_eq!(jit.call(id, Some(0), 10), None);

        let (mut jit, id) = native("when f(n):\n    return (n - 1) / -1\nend\n");
        assert_eq!(jit.call(id, Some(i64::MIN + 1), 10), None);

        let (mut jit, id) = native("when f(n):\n    return n % 3\nend\n");
        assert_eq!(jit.call(id, Some(-7), 10), Some(-1));
        assert_eq!(jit.call(id, Some(i64::MIN), 10), Some(-2));
    }
}
