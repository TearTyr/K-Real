use std::collections::{HashMap, HashSet};

use crate::ast::{
    AssignTarget, BinOp, Expr, ExprKind, Param, Stmt, StmtKind, TemplateExpr, UnaryOp,
};
use crate::error::KError;
use crate::regcode::{
    CallMeta, ConstVal, DebugSpan, FuncCode, MAX_REGS, ModelMeta, Op, Program, abc, abx,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoopKind {
    While,
    Managed,
}

struct LoopCtx {
    kind: LoopKind,
    continue_ip: usize,
    try_depth: usize,
    break_patches: Vec<usize>,
}

/// Lowers AST through K-Real IR conventions into verified 32-bit register bytecode.
pub fn compile_program(stmts: &[Stmt]) -> Result<Program, KError> {
    let mut program = Program::new();
    let entry = compile_into(stmts, &mut program, false)?;
    program.entry_func = entry;
    Ok(program)
}

/// Compiles statements into an existing `Program` (for REPL sessions) with atomic rollback.
pub fn compile_into(
    stmts: &[Stmt],
    program: &mut Program,
    return_last_expr: bool,
) -> Result<u32, KError> {
    let orig_consts = program.consts.len();
    let orig_globals = program.global_names.len();
    let orig_funcs = program.funcs.len();

    let res = compile_entry(stmts, program, return_last_expr);
    if res.is_err() {
        program.consts.truncate(orig_consts);
        while program.global_names.len() > orig_globals {
            if let Some(name) = program.global_names.pop() {
                program.global_index.remove(&name);
            }
        }
        program.funcs.truncate(orig_funcs);
    }
    res
}

fn compile_entry(
    stmts: &[Stmt],
    program: &mut Program,
    return_last_expr: bool,
) -> Result<u32, KError> {
    collect_top_level_globals(stmts, program)?;

    let func_id = u32::try_from(program.funcs.len())
        .map_err(|_| KError::compile("Function limit exceeded", 0, 0))?;
    program.funcs.push(FuncCode {
        name: "<script>".to_string(),
        params: Vec::new(),
        max_regs: 0,
        code: Vec::new(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });

    let mut fc = FnCompiler {
        program,
        func_id,
        is_top_level: true,
        locals: HashMap::new(),
        defined_local_consts: HashSet::new(),
        temp_top: 0,
        max_regs: 0,
        code: Vec::new(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
        loop_stack: Vec::new(),
        try_depth: 0,
    };

    let mut returned = false;
    if let Some((last, prefix)) = stmts.split_last() {
        for s in prefix {
            fc.compile_stmt(s)?;
        }
        if return_last_expr && let StmtKind::Expr(expr) = &last.kind {
            let r = fc.alloc_temp(last.line)?;
            fc.compile_expr_into(expr, r)?;
            fc.emit_single(abc(Op::Return, r, 0, 0), last.line);
            fc.free_temp(r);
            returned = true;
        } else {
            fc.compile_stmt(last)?;
        }
    }
    if !returned {
        let r = fc.alloc_temp(0)?;
        fc.emit_single(abc(Op::LoadNone, r, 0, 0), 0);
        fc.emit_single(abc(Op::Return, r, 0, 0), 0);
        fc.free_temp(r);
    }

    let code = fc.code;
    let spans = fc.spans;
    let call_metas = fc.call_metas;
    let model_metas = fc.model_metas;
    let max_regs = fc.max_regs.max(1);

    let slot = &mut program.funcs[func_id as usize];
    slot.max_regs = max_regs;
    slot.code = code;
    slot.spans = spans;
    slot.call_metas = call_metas;
    slot.model_metas = model_metas;
    Ok(func_id)
}

fn collect_top_level_globals(stmts: &[Stmt], program: &mut Program) -> Result<(), KError> {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Assign {
                target: AssignTarget::Var(name),
                ..
            } => {
                program.ensure_global(name)?;
            }
            StmtKind::Const { name, .. }
            | StmtKind::Function { name, .. }
            | StmtKind::Model { name, .. } => {
                program.ensure_global(name)?;
            }
            StmtKind::Use(path) => {
                if let Some(last) = path.last() {
                    program.ensure_global(last)?;
                }
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (_, body) in branches {
                    collect_top_level_globals(body, program)?;
                }
                if let Some(body) = else_body {
                    collect_top_level_globals(body, program)?;
                }
            }
            StmtKind::Match {
                arms, default_body, ..
            } => {
                for arm in arms {
                    collect_top_level_globals(std::slice::from_ref(&arm.body), program)?;
                }
                if let Some(def) = default_body {
                    collect_top_level_globals(std::slice::from_ref(def.as_ref()), program)?;
                }
            }
            StmtKind::ForEach { var_name, body, .. } => {
                program.ensure_global(var_name)?;
                collect_top_level_globals(body, program)?;
            }
            StmtKind::Repeat { body, .. } | StmtKind::While { body, .. } => {
                collect_top_level_globals(body, program)?;
            }
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => {
                collect_top_level_globals(try_body, program)?;
                program.ensure_global(err_name)?;
                collect_top_level_globals(catch_body, program)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn collect_fn_locals(
    params: &[Param],
    body: &[Stmt],
    global_index: &HashMap<String, u16>,
    line: usize,
) -> Result<(HashMap<String, u8>, u8), KError> {
    let mut locals: HashMap<String, u8> = HashMap::new();
    let mut next = 0u8;

    let mut add_local = |name: &str| -> Result<(), KError> {
        if locals.contains_key(name) {
            return Ok(());
        }
        if usize::from(next) >= MAX_REGS {
            return Err(KError::compile(
                format!("Function exceeds register limit ({MAX_REGS})"),
                line,
                1,
            ));
        }
        locals.insert(name.to_string(), next);
        next += 1;
        Ok(())
    };

    for p in params {
        add_local(&p.name)?;
    }
    scan_block_locals(body, global_index, &mut add_local)?;
    Ok((locals, next))
}

fn scan_block_locals(
    stmts: &[Stmt],
    global_index: &HashMap<String, u16>,
    add_local: &mut impl FnMut(&str) -> Result<(), KError>,
) -> Result<(), KError> {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Assign {
                target: AssignTarget::Var(name),
                ..
            } => {
                if !global_index.contains_key(name) {
                    add_local(name)?;
                }
            }
            StmtKind::Const { name, .. }
            | StmtKind::Model { name, .. }
            | StmtKind::Function { name, .. } => {
                add_local(name)?;
            }
            StmtKind::Use(path) => {
                if let Some(last) = path.last() {
                    add_local(last)?;
                }
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (_, body) in branches {
                    scan_block_locals(body, global_index, add_local)?;
                }
                if let Some(body) = else_body {
                    scan_block_locals(body, global_index, add_local)?;
                }
            }
            StmtKind::Match {
                arms, default_body, ..
            } => {
                for arm in arms {
                    scan_block_locals(std::slice::from_ref(&arm.body), global_index, add_local)?;
                }
                if let Some(def) = default_body {
                    scan_block_locals(std::slice::from_ref(def.as_ref()), global_index, add_local)?;
                }
            }
            StmtKind::ForEach { var_name, body, .. } => {
                add_local(var_name)?;
                scan_block_locals(body, global_index, add_local)?;
            }
            StmtKind::Repeat { body, .. } | StmtKind::While { body, .. } => {
                scan_block_locals(body, global_index, add_local)?;
            }
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => {
                scan_block_locals(try_body, global_index, add_local)?;
                add_local(err_name)?;
                scan_block_locals(catch_body, global_index, add_local)?;
            }
            _ => {}
        }
    }
    Ok(())
}

struct FnCompiler<'a> {
    program: &'a mut Program,
    func_id: u32,
    is_top_level: bool,
    locals: HashMap<String, u8>,
    defined_local_consts: HashSet<String>,
    temp_top: u8,
    max_regs: u8,
    code: Vec<u32>,
    spans: Vec<DebugSpan>,
    call_metas: Vec<CallMeta>,
    model_metas: Vec<ModelMeta>,
    loop_stack: Vec<LoopCtx>,
    try_depth: usize,
}

impl FnCompiler<'_> {
    fn alloc_temp(&mut self, line: usize) -> Result<u8, KError> {
        if usize::from(self.temp_top) >= MAX_REGS {
            return Err(KError::compile(
                format!("Expression exceeds register limit ({MAX_REGS})"),
                line,
                1,
            ));
        }
        let r = self.temp_top;
        self.temp_top += 1;
        if self.temp_top > self.max_regs {
            self.max_regs = self.temp_top;
        }
        Ok(r)
    }

    fn free_temp(&mut self, r: u8) {
        debug_assert!(r < self.temp_top);
        self.temp_top = r;
    }

    fn span(&self, line: usize) -> DebugSpan {
        DebugSpan {
            line: line.min(u32::MAX as usize) as u32,
            col: 1,
        }
    }

    fn emit_single(&mut self, word: u32, line: usize) -> usize {
        let ip = self.code.len();
        self.code.push(word);
        self.spans.push(self.span(line));
        ip
    }

    fn emit_pair(&mut self, word: u32, aux: u32, line: usize) -> usize {
        let ip = self.code.len();
        let sp = self.span(line);
        self.code.push(word);
        self.code.push(aux);
        self.spans.push(sp);
        self.spans.push(sp);
        ip
    }

    fn patch_aux(&mut self, ip: usize, target: usize) -> Result<(), KError> {
        let target_u32 = u32::try_from(target)
            .map_err(|_| KError::compile("Jump target exceeds 32-bit offset", 0, 0))?;
        if let Some(slot) = self.code.get_mut(ip + 1) {
            *slot = target_u32;
            Ok(())
        } else {
            Err(KError::compile("Internal jump patch error", 0, 0))
        }
    }

    fn add_const(&mut self, val: ConstVal) -> Result<u16, KError> {
        self.program.add_const(val)
    }

    fn resolve_target(&mut self, name: &str, line: usize) -> Result<(bool, u16), KError> {
        if !self.is_top_level
            && let Some(&r) = self.locals.get(name)
        {
            return Ok((false, u16::from(r)));
        }
        let slot = self.program.ensure_global(name).map_err(|mut e| {
            e.line = line;
            e
        })?;
        Ok((true, slot))
    }

    fn compile_block(&mut self, body: &[Stmt]) -> Result<(), KError> {
        for s in body {
            self.compile_stmt(s)?;
        }
        Ok(())
    }

    fn compile_loop(
        &mut self,
        kind: LoopKind,
        continue_ip: usize,
        exit_jmp: usize,
        body: &[Stmt],
        line: usize,
    ) -> Result<(), KError> {
        self.loop_stack.push(LoopCtx {
            kind,
            continue_ip,
            try_depth: self.try_depth,
            break_patches: Vec::new(),
        });
        self.compile_block(body)?;
        self.emit_pair(abc(Op::Jmp, 0, 0, 0), continue_ip as u32, line);
        let end_ip = self.code.len();
        self.patch_aux(exit_jmp, end_ip)?;
        if let Some(ctx) = self.loop_stack.pop() {
            for patch in ctx.break_patches {
                self.patch_aux(patch, end_ip)?;
            }
        }
        Ok(())
    }

    fn compile_stmt(&mut self, stmt: &Stmt) -> Result<(), KError> {
        let line = stmt.line;
        match &stmt.kind {
            StmtKind::Assign { target, op, value } => match target {
                AssignTarget::Var(name) => {
                    if !self.is_top_level && self.defined_local_consts.contains(name) {
                        return Err(KError::compile(
                            format!("Cannot reassign constant '{name}'"),
                            line,
                            1,
                        ));
                    }
                    let (is_global, slot) = self.resolve_target(name, line)?;
                    if is_global {
                        let tmp = self.alloc_temp(line)?;
                        if let Some(bin_op) = op {
                            self.emit_single(abx(Op::LoadG, tmp, slot), line);
                            let rhs = self.alloc_temp(line)?;
                            self.compile_expr_into(value, rhs)?;
                            self.emit_bin_op(*bin_op, tmp, tmp, rhs, line);
                            self.free_temp(rhs);
                        } else {
                            self.compile_expr_into(value, tmp)?;
                        }
                        self.emit_single(abx(Op::StoreG, tmp, slot), line);
                        self.free_temp(tmp);
                    } else {
                        let dst = slot as u8;
                        if let Some(bin_op) = op {
                            let rhs = self.alloc_temp(line)?;
                            self.compile_expr_into(value, rhs)?;
                            self.emit_bin_op(*bin_op, dst, dst, rhs, line);
                            self.free_temp(rhs);
                        } else {
                            self.compile_expr_into(value, dst)?;
                        }
                    }
                }
                AssignTarget::Field { object, name } => {
                    let k = self.add_const(ConstVal::Text(name.clone()))?;
                    let obj_r = self.alloc_temp(line)?;
                    self.compile_expr_into(object, obj_r)?;
                    let val_r = self.alloc_temp(line)?;
                    if let Some(bin_op) = op {
                        self.emit_pair(abc(Op::GetField, val_r, obj_r, 0), u32::from(k), line);
                        let rhs = self.alloc_temp(line)?;
                        self.compile_expr_into(value, rhs)?;
                        self.emit_bin_op(*bin_op, val_r, val_r, rhs, line);
                        self.free_temp(rhs);
                    } else {
                        self.compile_expr_into(value, val_r)?;
                    }
                    self.emit_pair(abc(Op::SetField, obj_r, val_r, 0), u32::from(k), line);
                    self.free_temp(obj_r);
                }
                AssignTarget::Index { object, index } => {
                    let obj_r = self.alloc_temp(line)?;
                    self.compile_expr_into(object, obj_r)?;
                    let idx_r = self.alloc_temp(line)?;
                    self.compile_expr_into(index, idx_r)?;
                    let val_r = self.alloc_temp(line)?;
                    if let Some(bin_op) = op {
                        self.emit_single(abc(Op::GetIndex, val_r, obj_r, idx_r), line);
                        let rhs = self.alloc_temp(line)?;
                        self.compile_expr_into(value, rhs)?;
                        self.emit_bin_op(*bin_op, val_r, val_r, rhs, line);
                        self.free_temp(rhs);
                    } else {
                        self.compile_expr_into(value, val_r)?;
                    }
                    self.emit_single(abc(Op::SetIndex, obj_r, idx_r, val_r), line);
                    self.free_temp(obj_r);
                }
            },
            StmtKind::Const { name, value } => {
                if self.is_top_level {
                    let slot = self.program.ensure_global(name)?;
                    let tmp = self.alloc_temp(line)?;
                    self.compile_expr_into(value, tmp)?;
                    self.emit_single(abx(Op::StoreConstG, tmp, slot), line);
                    self.free_temp(tmp);
                } else {
                    if self.defined_local_consts.contains(name) {
                        return Err(KError::compile(
                            format!("Constant '{name}' is already defined"),
                            line,
                            1,
                        ));
                    }
                    let (_, slot) = self.resolve_target(name, line)?;
                    self.compile_expr_into(value, slot as u8)?;
                    self.defined_local_consts.insert(name.clone());
                }
            }
            StmtKind::Print(expr) => {
                let r = self.alloc_temp(line)?;
                self.compile_expr_into(expr, r)?;
                self.emit_single(abc(Op::Print, r, 0, 0), line);
                self.free_temp(r);
            }
            StmtKind::Show(expr) => {
                let r = self.alloc_temp(line)?;
                self.compile_expr_into(expr, r)?;
                self.emit_single(abc(Op::Show, r, 0, 0), line);
                self.free_temp(r);
            }
            StmtKind::Assert { condition, message } => {
                let cond_r = self.alloc_temp(line)?;
                self.compile_expr_into(condition, cond_r)?;
                if let Some(msg) = message {
                    let msg_r = self.alloc_temp(line)?;
                    self.compile_expr_into(msg, msg_r)?;
                    self.emit_single(abc(Op::Assert, cond_r, msg_r, 1), line);
                } else {
                    self.emit_single(abc(Op::Assert, cond_r, 0, 0), line);
                }
                self.free_temp(cond_r);
            }
            StmtKind::Use(path) => {
                let joined = path.join(".");
                let binding = path
                    .last()
                    .ok_or_else(|| KError::compile("Empty module path", line, 1))?;
                if !self.is_top_level && self.defined_local_consts.contains(binding) {
                    return Err(KError::compile(
                        format!("Cannot reassign constant '{binding}'"),
                        line,
                        1,
                    ));
                }
                let k = self.add_const(ConstVal::Text(joined))?;
                let (is_global, slot) = self.resolve_target(binding, line)?;
                let flag = u8::from(is_global);
                self.emit_pair(abx(Op::Import, flag, slot), u32::from(k), line);
            }
            StmtKind::Return(expr) => {
                let r = self.alloc_temp(line)?;
                if let Some(val) = expr {
                    self.compile_expr_into(val, r)?;
                } else {
                    self.emit_single(abc(Op::LoadNone, r, 0, 0), line);
                }
                self.emit_single(abc(Op::Return, r, 0, 0), line);
                self.free_temp(r);
            }
            StmtKind::Break => {
                let (try_delta, kind) = match self.loop_stack.last() {
                    Some(ctx) => (self.try_depth - ctx.try_depth, ctx.kind),
                    None => return Err(KError::compile("'break' used outside a loop", line, 1)),
                };
                for _ in 0..try_delta {
                    self.emit_single(abc(Op::PopHandler, 0, 0, 0), line);
                }
                if kind == LoopKind::Managed {
                    self.emit_single(abc(Op::ExitLoop, 0, 0, 0), line);
                }
                let patch = self.emit_pair(abc(Op::Jmp, 0, 0, 0), 0, line);
                if let Some(ctx) = self.loop_stack.last_mut() {
                    ctx.break_patches.push(patch);
                }
            }
            StmtKind::Continue => {
                let (try_delta, continue_ip) = match self.loop_stack.last() {
                    Some(ctx) => (self.try_depth - ctx.try_depth, ctx.continue_ip),
                    None => {
                        return Err(KError::compile("'continue' used outside a loop", line, 1));
                    }
                };
                for _ in 0..try_delta {
                    self.emit_single(abc(Op::PopHandler, 0, 0, 0), line);
                }
                self.emit_pair(abc(Op::Jmp, 0, 0, 0), continue_ip as u32, line);
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut end_jumps = Vec::new();
                for (cond, body) in branches {
                    let cond_r = self.alloc_temp(line)?;
                    self.compile_expr_into(cond, cond_r)?;
                    let false_jmp = self.emit_pair(abc(Op::JmpIfFalse, cond_r, 0, 0), 0, line);
                    self.free_temp(cond_r);
                    self.compile_block(body)?;
                    end_jumps.push(self.emit_pair(abc(Op::Jmp, 0, 0, 0), 0, line));
                    let next_ip = self.code.len();
                    self.patch_aux(false_jmp, next_ip)?;
                }
                if let Some(body) = else_body {
                    self.compile_block(body)?;
                }
                let end_ip = self.code.len();
                for j in end_jumps {
                    self.patch_aux(j, end_ip)?;
                }
            }
            StmtKind::Match {
                subject,
                arms,
                default_body,
            } => {
                let subj_r = self.alloc_temp(line)?;
                self.compile_expr_into(subject, subj_r)?;
                let mut end_jumps = Vec::new();
                for arm in arms {
                    let pat_r = self.alloc_temp(arm.pattern.line)?;
                    self.compile_expr_into(&arm.pattern, pat_r)?;
                    self.emit_single(abc(Op::Eq, pat_r, subj_r, pat_r), arm.pattern.line);
                    let next_arm =
                        self.emit_pair(abc(Op::JmpIfFalse, pat_r, 0, 0), 0, arm.pattern.line);
                    self.free_temp(pat_r);
                    self.compile_stmt(&arm.body)?;
                    end_jumps.push(self.emit_pair(abc(Op::Jmp, 0, 0, 0), 0, arm.body.line));
                    let after_arm = self.code.len();
                    self.patch_aux(next_arm, after_arm)?;
                }
                self.free_temp(subj_r);
                if let Some(def) = default_body {
                    self.compile_stmt(def)?;
                }
                let end_ip = self.code.len();
                for j in end_jumps {
                    self.patch_aux(j, end_ip)?;
                }
            }
            StmtKind::ForEach {
                var_name,
                iterable,
                body,
            } => {
                if !self.is_top_level && self.defined_local_consts.contains(var_name) {
                    return Err(KError::compile(
                        format!("Cannot reassign constant '{var_name}'"),
                        line,
                        1,
                    ));
                }
                let iter_r = self.alloc_temp(line)?;
                self.compile_expr_into(iterable, iter_r)?;
                self.emit_single(abc(Op::EnterIter, iter_r, 0, 0), line);
                self.free_temp(iter_r);
                let (is_global, slot) = self.resolve_target(var_name, line)?;
                let cond_ip = self.code.len();
                let exit_jmp =
                    self.emit_pair(abx(Op::StepIter, u8::from(is_global), slot), 0, line);
                self.compile_loop(LoopKind::Managed, cond_ip, exit_jmp, body, line)?;
            }
            StmtKind::Repeat { count, body } => {
                let count_r = self.alloc_temp(line)?;
                self.compile_expr_into(count, count_r)?;
                self.emit_single(abc(Op::EnterRepeat, count_r, 0, 0), line);
                self.free_temp(count_r);
                let cond_ip = self.code.len();
                let exit_jmp = self.emit_pair(abc(Op::StepRepeat, 0, 0, 0), 0, line);
                self.compile_loop(LoopKind::Managed, cond_ip, exit_jmp, body, line)?;
            }
            StmtKind::While { condition, body } => {
                let cond_ip = self.code.len();
                let cond_r = self.alloc_temp(line)?;
                self.compile_expr_into(condition, cond_r)?;
                let exit_jmp = self.emit_pair(abc(Op::JmpIfFalse, cond_r, 0, 0), 0, line);
                self.free_temp(cond_r);
                self.compile_loop(LoopKind::While, cond_ip, exit_jmp, body, line)?;
            }
            StmtKind::Function { name, params, body } => {
                if !self.is_top_level && self.defined_local_consts.contains(name) {
                    return Err(KError::compile(
                        format!("Cannot reassign constant '{name}'"),
                        line,
                        1,
                    ));
                }
                let child_id = self.compile_child_function(name, params, body, line)?;
                let k = self.add_const(ConstVal::Fn(child_id))?;
                let (is_global, slot) = self.resolve_target(name, line)?;
                if is_global {
                    let tmp = self.alloc_temp(line)?;
                    self.emit_single(abx(Op::LoadK, tmp, k), line);
                    self.emit_single(abx(Op::StoreG, tmp, slot), line);
                    self.free_temp(tmp);
                } else {
                    self.emit_single(abx(Op::LoadK, slot as u8, k), line);
                }
            }
            StmtKind::Model { name, fields } => {
                if !self.is_top_level && self.defined_local_consts.contains(name) {
                    return Err(KError::compile(
                        format!("Cannot reassign constant '{name}'"),
                        line,
                        1,
                    ));
                }
                let base_temp = self.temp_top;
                let mut meta_fields = Vec::with_capacity(fields.len());
                for field in fields {
                    let def_reg = if let Some(def) = &field.default {
                        let r = self.alloc_temp(line)?;
                        self.compile_expr_into(def, r)?;
                        Some(r)
                    } else {
                        None
                    };
                    meta_fields.push((field.name.clone(), def_reg));
                }
                let model_idx = u32::try_from(self.model_metas.len())
                    .map_err(|_| KError::compile("Too many models in function", line, 1))?;
                self.model_metas.push(ModelMeta {
                    name: name.clone(),
                    fields: meta_fields,
                });
                let (is_global, slot) = self.resolve_target(name, line)?;
                self.emit_pair(
                    abx(Op::DefineModel, u8::from(is_global), slot),
                    model_idx,
                    line,
                );
                self.temp_top = base_temp;
            }
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => {
                if !self.is_top_level && self.defined_local_consts.contains(err_name) {
                    return Err(KError::compile(
                        format!("Cannot reassign constant '{err_name}'"),
                        line,
                        1,
                    ));
                }
                let (is_global, slot) = self.resolve_target(err_name, line)?;
                let push_ip =
                    self.emit_pair(abx(Op::PushHandler, u8::from(is_global), slot), 0, line);
                self.try_depth += 1;
                self.compile_block(try_body)?;
                self.try_depth -= 1;
                self.emit_single(abc(Op::PopHandler, 0, 0, 0), line);
                let end_jmp = self.emit_pair(abc(Op::Jmp, 0, 0, 0), 0, line);
                let catch_ip = self.code.len();
                self.patch_aux(push_ip, catch_ip)?;
                self.compile_block(catch_body)?;
                let end_ip = self.code.len();
                self.patch_aux(end_jmp, end_ip)?;
            }
            StmtKind::Expr(expr) => {
                let r = self.alloc_temp(line)?;
                self.compile_expr_into(expr, r)?;
                self.free_temp(r);
            }
        }
        Ok(())
    }

    fn compile_child_function(
        &mut self,
        name: &str,
        params: &[Param],
        body: &[Stmt],
        line: usize,
    ) -> Result<u32, KError> {
        let (locals, temp_start) =
            collect_fn_locals(params, body, &self.program.global_index, line)?;
        let func_id = u32::try_from(self.program.funcs.len())
            .map_err(|_| KError::compile("Function limit exceeded", line, 1))?;
        self.program.funcs.push(FuncCode {
            name: name.to_string(),
            params: params
                .iter()
                .map(|p| crate::regcode::ParamMeta {
                    name: p.name.clone(),
                    has_default: p.default.is_some(),
                })
                .collect(),
            max_regs: 0,
            code: Vec::new(),
            spans: Vec::new(),
            call_metas: Vec::new(),
            model_metas: Vec::new(),
        });

        let mut child = FnCompiler {
            program: self.program,
            func_id,
            is_top_level: false,
            locals,
            defined_local_consts: HashSet::new(),
            temp_top: temp_start,
            max_regs: temp_start,
            code: Vec::new(),
            spans: Vec::new(),
            call_metas: Vec::new(),
            model_metas: Vec::new(),
            loop_stack: Vec::new(),
            try_depth: 0,
        };

        for p in params {
            if let Some(def) = &p.default {
                let reg = child.locals[&p.name];
                let skip = child.emit_pair(abc(Op::JmpIfSet, reg, 0, 0), 0, line);
                child.compile_expr_into(def, reg)?;
                let after = child.code.len();
                child.patch_aux(skip, after)?;
            }
        }
        child.compile_block(body)?;
        let r = child.alloc_temp(line)?;
        child.emit_single(abc(Op::LoadNone, r, 0, 0), line);
        child.emit_single(abc(Op::Return, r, 0, 0), line);
        child.free_temp(r);

        let FnCompiler {
            max_regs,
            code,
            spans,
            call_metas,
            model_metas,
            ..
        } = child;
        let slot = &mut self.program.funcs[func_id as usize];
        slot.max_regs = max_regs.max(1);
        slot.code = code;
        slot.spans = spans;
        slot.call_metas = call_metas;
        slot.model_metas = model_metas;
        let _ = self.func_id;
        Ok(func_id)
    }

    fn emit_bin_op(&mut self, op: BinOp, dst: u8, lhs: u8, rhs: u8, line: usize) {
        let code = match op {
            BinOp::Add => Op::Add,
            BinOp::Sub => Op::Sub,
            BinOp::Mul => Op::Mul,
            BinOp::Div => Op::Div,
            BinOp::Mod => Op::Mod,
            BinOp::Pow => Op::Pow,
            BinOp::Eq => Op::Eq,
            BinOp::NotEq => Op::NotEq,
            BinOp::Lt => Op::Lt,
            BinOp::Gt => Op::Gt,
            BinOp::LtEq => Op::LtEq,
            BinOp::GtEq => Op::GtEq,
            BinOp::In => Op::In,
            BinOp::And | BinOp::Or => return,
        };
        self.emit_single(abc(code, dst, lhs, rhs), line);
    }

    fn compile_expr_into(&mut self, expr: &Expr, dst: u8) -> Result<(), KError> {
        let line = expr.line;
        match &expr.kind {
            ExprKind::Int(v) => {
                let k = self.add_const(ConstVal::Int(*v))?;
                self.emit_single(abx(Op::LoadK, dst, k), line);
            }
            ExprKind::Float(v) => {
                let k = self.add_const(ConstVal::Float(*v))?;
                self.emit_single(abx(Op::LoadK, dst, k), line);
            }
            ExprKind::Text(s) => {
                let k = self.add_const(ConstVal::Text(s.clone()))?;
                self.emit_single(abx(Op::LoadK, dst, k), line);
            }
            ExprKind::Bool(b) => {
                let k = self.add_const(ConstVal::Bool(*b))?;
                self.emit_single(abx(Op::LoadK, dst, k), line);
            }
            ExprKind::None => {
                self.emit_single(abc(Op::LoadNone, dst, 0, 0), line);
            }
            ExprKind::Var(name) => {
                if !self.is_top_level
                    && let Some(&r) = self.locals.get(name)
                {
                    if r != dst {
                        self.emit_single(abc(Op::Move, dst, r, 0), line);
                    }
                } else {
                    let g = self.program.ensure_global(name).map_err(|mut e| {
                        e.line = line;
                        e
                    })?;
                    self.emit_single(abx(Op::LoadG, dst, g), line);
                }
            }
            ExprKind::Template(parts) => {
                self.compile_template_into(parts, dst, line)?;
            }
            ExprKind::List(items) => {
                if items.len() <= 32 {
                    let base = self.temp_top;
                    for item in items {
                        let r = self.alloc_temp(line)?;
                        self.compile_expr_into(item, r)?;
                    }
                    self.emit_single(abc(Op::BuildList, dst, base, items.len() as u8), line);
                    self.temp_top = base;
                } else {
                    self.emit_single(abc(Op::BuildList, dst, 0, 0), line);
                    let tmp = self.alloc_temp(line)?;
                    for item in items {
                        self.compile_expr_into(item, tmp)?;
                        self.emit_single(abc(Op::ListAppend, dst, tmp, 0), line);
                    }
                    self.free_temp(tmp);
                }
            }
            ExprKind::Map(entries) => {
                if entries.len() <= 16 {
                    let base = self.temp_top;
                    for (k, v) in entries {
                        let kr = self.alloc_temp(line)?;
                        let kc = self.add_const(ConstVal::Text(k.clone()))?;
                        self.emit_single(abx(Op::LoadK, kr, kc), line);
                        let vr = self.alloc_temp(line)?;
                        self.compile_expr_into(v, vr)?;
                    }
                    self.emit_single(abc(Op::BuildMap, dst, base, entries.len() as u8), line);
                    self.temp_top = base;
                } else {
                    self.emit_single(abc(Op::BuildMap, dst, 0, 0), line);
                    let kr = self.alloc_temp(line)?;
                    let vr = self.alloc_temp(line)?;
                    for (k, v) in entries {
                        let kc = self.add_const(ConstVal::Text(k.clone()))?;
                        self.emit_single(abx(Op::LoadK, kr, kc), line);
                        self.compile_expr_into(v, vr)?;
                        self.emit_single(abc(Op::MapSet, dst, kr, vr), line);
                    }
                    self.free_temp(kr);
                }
            }
            ExprKind::Unary { op, expr: sub } => {
                self.compile_expr_into(sub, dst)?;
                let code = match op {
                    UnaryOp::Neg => Op::Neg,
                    UnaryOp::Not => Op::Not,
                    UnaryOp::IsNone => Op::IsNone,
                    UnaryOp::IsNotNone => Op::IsNotNone,
                };
                self.emit_single(abc(code, dst, dst, 0), line);
            }
            ExprKind::Binary { op, left, right } => match op {
                BinOp::And | BinOp::Or => {
                    self.compile_expr_into(left, dst)?;
                    let jmp_op = if *op == BinOp::And {
                        Op::JmpIfFalse
                    } else {
                        Op::JmpIfTrue
                    };
                    let end = self.emit_pair(abc(jmp_op, dst, 0, 0), 0, line);
                    self.compile_expr_into(right, dst)?;
                    let end_ip = self.code.len();
                    self.patch_aux(end, end_ip)?;
                }
                other => {
                    let lhs = self.alloc_temp(line)?;
                    self.compile_expr_into(left, lhs)?;
                    let rhs = self.alloc_temp(line)?;
                    self.compile_expr_into(right, rhs)?;
                    self.emit_bin_op(*other, dst, lhs, rhs, line);
                    self.free_temp(lhs);
                }
            },
            ExprKind::Call { callee, args } => {
                let base = self.temp_top;
                let callee_r = self.alloc_temp(line)?;
                self.compile_expr_into(callee, callee_r)?;
                let has_named = args.iter().any(|a| a.name.is_some());
                let argc = u8::try_from(args.len())
                    .map_err(|_| KError::compile("Too many call arguments (max 255)", line, 1))?;
                for arg in args {
                    let r = self.alloc_temp(line)?;
                    self.compile_expr_into(&arg.value, r)?;
                }
                if !has_named {
                    self.emit_single(abc(Op::CallPos, callee_r, argc, dst), line);
                } else {
                    let meta_idx = u16::try_from(self.call_metas.len()).map_err(|_| {
                        KError::compile("Too many named calls in function", line, 1)
                    })?;
                    self.call_metas.push(CallMeta {
                        arg_names: args.iter().map(|a| a.name.clone()).collect(),
                    });
                    self.emit_pair(abx(Op::CallNamed, callee_r, meta_idx), u32::from(dst), line);
                }
                self.temp_top = base;
            }
            ExprKind::Field { object, name } => {
                let k = self.add_const(ConstVal::Text(name.clone()))?;
                let obj_r = self.alloc_temp(line)?;
                self.compile_expr_into(object, obj_r)?;
                self.emit_pair(abc(Op::GetField, dst, obj_r, 0), u32::from(k), line);
                self.free_temp(obj_r);
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
            } => {
                let k = self.add_const(ConstVal::Text(method.clone()))?;
                let base = self.temp_top;
                let obj_r = self.alloc_temp(line)?;
                self.compile_expr_into(object, obj_r)?;
                let argc = u8::try_from(args.len())
                    .map_err(|_| KError::compile("Too many method arguments (max 255)", line, 1))?;
                for arg in args {
                    let r = self.alloc_temp(line)?;
                    self.compile_expr_into(arg, r)?;
                }
                self.emit_pair(abc(Op::CallMethod, obj_r, argc, dst), u32::from(k), line);
                self.temp_top = base;
            }
            ExprKind::Index { object, index } => {
                let obj_r = self.alloc_temp(line)?;
                self.compile_expr_into(object, obj_r)?;
                let idx_r = self.alloc_temp(line)?;
                self.compile_expr_into(index, idx_r)?;
                self.emit_single(abc(Op::GetIndex, dst, obj_r, idx_r), line);
                self.free_temp(obj_r);
            }
        }
        Ok(())
    }

    fn compile_template_into(
        &mut self,
        parts: &[TemplateExpr],
        dst: u8,
        line: usize,
    ) -> Result<(), KError> {
        if parts.is_empty() {
            let k = self.add_const(ConstVal::Text(String::new()))?;
            self.emit_single(abx(Op::LoadK, dst, k), line);
            return Ok(());
        }
        let mut first_batch = true;
        for chunk in parts.chunks(32) {
            let base = self.temp_top;
            let mut count = 0u8;
            if !first_batch {
                let acc = self.alloc_temp(line)?;
                self.emit_single(abc(Op::Move, acc, dst, 0), line);
                count += 1;
            }
            for part in chunk {
                let r = self.alloc_temp(line)?;
                match part {
                    TemplateExpr::Literal(s) => {
                        let k = self.add_const(ConstVal::Text(s.clone()))?;
                        self.emit_single(abx(Op::LoadK, r, k), line);
                    }
                    TemplateExpr::Expr(sub) => {
                        self.compile_expr_into(sub, r)?;
                    }
                }
                count += 1;
            }
            self.emit_single(abc(Op::Concat, dst, base, count), line);
            self.temp_top = base;
            first_batch = false;
        }
        Ok(())
    }
}
