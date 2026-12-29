use crate::error::KError;
use crate::regcode::{ConstVal, FuncCode, MAX_REGS, Op, Program, a_of, b_of, bx_of, c_of, op_of};

const MAX_TABLE_LEN: usize = u16::MAX as usize;

/// Validates every register, jump target, constant, global, IC slot, upvalue, and AUX boundary.
pub fn verify_program(program: &Program) -> Result<(), KError> {
    if program.global_names.len() > MAX_TABLE_LEN {
        return Err(KError::compile("Global table exceeds 65535 entries", 0, 0));
    }
    if program.consts.len() > MAX_TABLE_LEN {
        return Err(KError::compile("Constant pool exceeds 65535 entries", 0, 0));
    }
    if program.tests.len() > MAX_TABLE_LEN {
        return Err(KError::compile("Test table exceeds 65535 entries", 0, 0));
    }
    if program.modules.len() > MAX_TABLE_LEN {
        return Err(KError::compile("Module table exceeds 65535 entries", 0, 0));
    }
    if program.funcs.is_empty() || program.funcs.len() > MAX_TABLE_LEN {
        return Err(KError::compile("Invalid function table size", 0, 0));
    }
    if (program.entry_func as usize) >= program.funcs.len() {
        return Err(KError::compile("Invalid entry function index", 0, 0));
    }
    for &(_, fid) in &program.tests {
        if (fid as usize) >= program.funcs.len() {
            return Err(KError::compile("Invalid test function index", 0, 0));
        }
    }
    for module in &program.modules {
        if module.exports.len() > MAX_TABLE_LEN {
            return Err(KError::compile("Module export table too large", 0, 0));
        }
        let bad_slot = module
            .exports
            .iter()
            .any(|&(_, slot)| usize::from(slot) >= program.global_names.len());
        if (module.entry as usize) >= program.funcs.len() || bad_slot {
            return Err(KError::compile("Invalid bundled module", 0, 0));
        }
    }
    for func in &program.funcs {
        verify_func(func, program)?;
    }
    check_fn_consts(program)
}

/// Verifies `program.funcs[start..]` and `ConstVal::Fn` bounds (for incremental imports).
pub fn verify_funcs_from(program: &Program, start: usize) -> Result<(), KError> {
    if program.global_names.len() > MAX_TABLE_LEN {
        return Err(KError::compile("Global table exceeds 65535 entries", 0, 0));
    }
    if program.consts.len() > MAX_TABLE_LEN {
        return Err(KError::compile("Constant pool exceeds 65535 entries", 0, 0));
    }
    if program.funcs.len() > MAX_TABLE_LEN {
        return Err(KError::compile("Invalid function table size", 0, 0));
    }
    for func in program.funcs.iter().skip(start) {
        verify_func(func, program)?;
    }
    check_fn_consts(program)
}

fn check_fn_consts(program: &Program) -> Result<(), KError> {
    for c in &program.consts {
        if let ConstVal::Fn(fid) = c
            && (*fid as usize) >= program.funcs.len()
        {
            return Err(KError::compile(
                format!("Function constant {fid} out of bounds"),
                0,
                0,
            ));
        }
    }
    Ok(())
}

fn verify_func(func: &FuncCode, program: &Program) -> Result<(), KError> {
    let max_regs = usize::from(func.max_regs);
    if max_regs == 0 || max_regs > MAX_REGS {
        return Err(KError::compile(
            format!("Invalid max_regs {max_regs} in '{}'", func.name),
            0,
            0,
        ));
    }
    if func.params.len() > max_regs {
        return Err(KError::compile(
            format!("Parameter count exceeds max_regs in '{}'", func.name),
            0,
            0,
        ));
    }
    if func.upvalues.len() > MAX_TABLE_LEN {
        return Err(KError::compile("Upvalue table exceeds 65535 entries", 0, 0));
    }
    if func.call_metas.len() > MAX_TABLE_LEN || func.model_metas.len() > MAX_TABLE_LEN {
        return Err(KError::compile(
            "Metadata table exceeds 65535 entries",
            0,
            0,
        ));
    }
    for cm in &func.call_metas {
        if cm.arg_names.len() > 255 {
            return Err(KError::compile("Call metadata exceeds 255 arguments", 0, 0));
        }
    }
    for mm in &func.model_metas {
        if mm.fields.len() > MAX_TABLE_LEN || mm.methods.len() > MAX_TABLE_LEN {
            return Err(KError::compile("Model metadata table too large", 0, 0));
        }
    }
    let len = func.code.len();
    if !func.spans.is_empty() && func.spans.len() != len {
        return Err(KError::compile(
            format!("Debug span count mismatch in '{}'", func.name),
            0,
            0,
        ));
    }
    let mut is_boundary = vec![false; len];
    let mut ip = 0usize;
    while ip < len {
        is_boundary[ip] = true;
        let word = func.code[ip];
        let op = Op::from_u8(op_of(word))
            .ok_or_else(|| KError::compile(format!("Invalid opcode byte at {ip}"), 0, 0))?;
        if op.has_aux() {
            if ip + 1 >= len {
                return Err(KError::compile(
                    format!("Truncated AUX word for {op:?} at {ip}"),
                    0,
                    0,
                ));
            }
            ip += 2;
        } else {
            ip += 1;
        }
    }

    let check_reg = |r: u8, what: &str| -> Result<(), KError> {
        if usize::from(r) >= max_regs {
            return Err(KError::compile(
                format!("{what} register {r} out of bounds (max {max_regs})"),
                0,
                0,
            ));
        }
        Ok(())
    };
    let check_target = |t: u32, what: &str| -> Result<(), KError> {
        let idx = t as usize;
        if idx >= len || !is_boundary[idx] {
            return Err(KError::compile(
                format!("Invalid {what} target {t} in '{}'", func.name),
                0,
                0,
            ));
        }
        Ok(())
    };
    let check_const = |k: usize| -> Result<(), KError> {
        if k >= program.consts.len() {
            return Err(KError::compile(
                format!("Constant index {k} out of bounds"),
                0,
                0,
            ));
        }
        Ok(())
    };
    let check_text_const = |k: usize, what: &str| -> Result<(), KError> {
        match program.consts.get(k) {
            Some(ConstVal::Text(_)) => Ok(()),
            Some(_) => Err(KError::compile(
                format!("{what} constant {k} must be text"),
                0,
                0,
            )),
            None => Err(KError::compile(
                format!("Constant index {k} out of bounds"),
                0,
                0,
            )),
        }
    };
    let check_slot = |is_global: u8, slot: u16| -> Result<(), KError> {
        match is_global {
            1 if usize::from(slot) < program.global_names.len() => Ok(()),
            0 if usize::from(slot) < max_regs => Ok(()),
            _ => Err(KError::compile(
                format!("Invalid slot ({is_global}, {slot})"),
                0,
                0,
            )),
        }
    };

    ip = 0;
    while ip < len {
        let word = func.code[ip];
        let op = Op::from_u8(op_of(word)).ok_or_else(|| KError::compile("Invalid opcode", 0, 0))?;
        let a = a_of(word);
        let b = b_of(word);
        let c = c_of(word);
        let bx = bx_of(word);
        let aux = if op.has_aux() { func.code[ip + 1] } else { 0 };

        match op {
            Op::Nop | Op::ExitLoop | Op::PopHandler => {}
            Op::LoadNone
            | Op::Print
            | Op::Show
            | Op::Return
            | Op::EnterIter
            | Op::EnterRepeat
            | Op::CloseUpvals => {
                check_reg(a, "operand")?;
            }
            Op::LoadK => {
                check_reg(a, "dst")?;
                check_const(usize::from(bx))?;
            }
            Op::LoadG | Op::StoreG | Op::StoreConstG => {
                check_reg(a, "operand")?;
                if usize::from(bx) >= program.global_names.len() {
                    return Err(KError::compile(
                        format!("Global slot {bx} out of bounds"),
                        0,
                        0,
                    ));
                }
            }
            Op::Move | Op::Neg | Op::Not | Op::IsNone | Op::IsNotNone | Op::ListAppend => {
                check_reg(a, "a")?;
                check_reg(b, "b")?;
            }
            Op::AddIK | Op::SubIK | Op::LtIK | Op::LeIK | Op::GtIK | Op::GeIK => {
                check_reg(a, "dst")?;
                check_reg(b, "lhs")?;
            }
            Op::LoadUpval | Op::StoreUpval => {
                check_reg(a, "reg")?;
                if usize::from(b) >= func.upvalues.len() {
                    return Err(KError::compile(
                        format!("Upvalue index {b} out of bounds"),
                        0,
                        0,
                    ));
                }
            }
            Op::BuildList | Op::Concat => {
                check_reg(a, "dst")?;
                if c > 0 && usize::from(b) + usize::from(c) > max_regs {
                    return Err(KError::compile("Range register window out of bounds", 0, 0));
                }
            }
            Op::BuildMap => {
                check_reg(a, "dst")?;
                if c > 0 && usize::from(b) + usize::from(c) * 2 > max_regs {
                    return Err(KError::compile("Map register window out of bounds", 0, 0));
                }
            }
            Op::MapSet
            | Op::GetIndex
            | Op::SetIndex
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
            | Op::In => {
                check_reg(a, "a")?;
                check_reg(b, "b")?;
                check_reg(c, "c")?;
            }
            Op::Raise => check_reg(a, "error")?,
            Op::Assert => {
                check_reg(a, "cond")?;
                if c == 1 {
                    check_reg(b, "msg")?;
                }
            }
            Op::CallPos => {
                check_reg(a, "callee")?;
                check_reg(c, "dst")?;
                if usize::from(a) + 1 + usize::from(b) > max_regs {
                    return Err(KError::compile("Call argument window out of bounds", 0, 0));
                }
            }
            Op::Jmp | Op::StepRepeat => {
                check_target(aux, "jump")?;
            }
            Op::JmpIfFalse | Op::JmpIfTrue | Op::JmpIfSet => {
                check_reg(a, "cond")?;
                check_target(aux, "branch")?;
            }
            Op::StepIter | Op::PushHandler => {
                check_slot(a, bx)?;
                check_target(aux, "target")?;
            }
            Op::GetField | Op::SetField => {
                check_reg(a, "a")?;
                check_reg(b, "b")?;
                let const_idx = (aux & 0xffff) as usize;
                let ic_id = (aux >> 16) as u16;
                check_text_const(const_idx, "Field name")?;
                if ic_id >= func.ic_count {
                    return Err(KError::compile(
                        format!("Field IC index {ic_id} out of bounds"),
                        0,
                        0,
                    ));
                }
            }
            Op::CallNamed => {
                check_reg(a, "callee")?;
                let meta = func
                    .call_metas
                    .get(usize::from(bx))
                    .ok_or_else(|| KError::compile("Call metadata index out of bounds", 0, 0))?;
                if usize::from(a) + 1 + meta.arg_names.len() > max_regs {
                    return Err(KError::compile("Named call args out of bounds", 0, 0));
                }
                if aux >= max_regs as u32 {
                    return Err(KError::compile("Named call dst out of bounds", 0, 0));
                }
            }
            Op::EnterRange => {
                check_reg(a, "callee")?;
                if !(1..=2).contains(&b) {
                    return Err(KError::compile("EnterRange expects 1 or 2 args", 0, 0));
                }
                if usize::from(a) + 1 + usize::from(b) > max_regs {
                    return Err(KError::compile("Range argument window out of bounds", 0, 0));
                }
                check_target(aux, "range loop")?;
            }
            Op::CallMethod => {
                check_reg(a, "object")?;
                check_reg(c, "dst")?;
                if usize::from(a) + 1 + usize::from(b) > max_regs {
                    return Err(KError::compile("Method arg window out of bounds", 0, 0));
                }
                check_text_const(aux as usize, "Method name")?;
            }
            Op::DefineModel => {
                check_slot(a, bx)?;
                let meta = func
                    .model_metas
                    .get(aux as usize)
                    .ok_or_else(|| KError::compile("Model metadata index out of bounds", 0, 0))?;
                for &(_, def_reg) in &meta.fields {
                    if let Some(r) = def_reg {
                        check_reg(r, "model default")?;
                    }
                }
                for &(_, mfid) in &meta.methods {
                    let Some(mf) = program.funcs.get(mfid as usize) else {
                        return Err(KError::compile("Model method func_id out of bounds", 0, 0));
                    };
                    if mf.params.is_empty() {
                        return Err(KError::compile("Model method must accept 'self'", 0, 0));
                    }
                }
            }
            Op::Import | Op::ImportFile => {
                check_slot(a, bx)?;
                check_text_const(aux as usize, "Import path")?;
            }
            Op::Closure => {
                check_reg(a, "closure dst")?;
                let Some(child) = program.funcs.get(aux as usize) else {
                    return Err(KError::compile("Closure func_id out of bounds", 0, 0));
                };
                for uv in &child.upvalues {
                    if uv.is_local {
                        check_reg(uv.index, "captured local")?;
                    } else if usize::from(uv.index) >= func.upvalues.len() {
                        return Err(KError::compile("Captured upvalue out of bounds", 0, 0));
                    }
                }
            }
        }
        ip += if op.has_aux() { 2 } else { 1 };
    }

    Ok(())
}
