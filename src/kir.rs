use std::collections::{HashMap, HashSet};

use crate::ast::{
    AssignTarget, BinOp, Expr, ExprKind, Param, Stmt, StmtKind, TemplateExpr, UnaryOp, UseTarget,
};
use crate::error::KError;
use crate::regcode::{
    CallMeta, ConstVal, DebugSpan, FuncCode, MAX_REGS, ModelMeta, Op, Program, UpvalueDesc, abc,
    abx,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoopKind {
    While,
    Managed,
}

struct LoopCtx {
    kind: LoopKind,
    continue_ip: usize,
    cleanup_depth: usize,
    break_patches: Vec<usize>,
}

struct EnclosingScope {
    locals: HashMap<String, u8>,
    defined_consts: HashSet<String>,
    upvalues: Vec<UpvalueDesc>,
    upval_map: HashMap<String, u8>,
}

enum VarTarget {
    Global(u16),
    Local(u8),
    Upval(u8),
}

pub fn compile_program(stmts: &[Stmt]) -> Result<Program, KError> {
    let mut program = Program::new();
    let entry = compile_into(stmts, &mut program, false)?;
    program.entry_func = entry;
    Ok(program)
}

pub fn compile_into(
    stmts: &[Stmt],
    program: &mut Program,
    return_last_expr: bool,
) -> Result<u32, KError> {
    let orig_consts = program.consts.len();
    let orig_globals = program.global_names.len();
    let orig_funcs = program.funcs.len();
    let orig_tests = program.tests.len();

    let mut exports = Vec::new();
    let mut enclosing = Vec::new();
    let res = compile_entry(
        stmts,
        program,
        0,
        return_last_expr,
        &mut exports,
        &mut enclosing,
    );
    if res.is_err() {
        program.truncate_consts(orig_consts);
        while program.global_names.len() > orig_globals {
            if let Some(name) = program.global_names.pop() {
                program.global_index.remove(&name);
            }
        }
        program.funcs.truncate(orig_funcs);
        program.tests.truncate(orig_tests);
    }
    res
}

pub fn compile_module_into(
    stmts: &[Stmt],
    program: &mut Program,
    scope_id: u32,
) -> Result<(u32, Vec<(String, u16)>), KError> {
    let orig_consts = program.consts.len();
    let orig_globals = program.global_names.len();
    let orig_funcs = program.funcs.len();
    let orig_tests = program.tests.len();

    let mut exports = Vec::new();
    let mut enclosing = Vec::new();
    let res = compile_entry(
        stmts,
        program,
        scope_id,
        false,
        &mut exports,
        &mut enclosing,
    );
    match res {
        Ok(fid) => Ok((fid, exports)),
        Err(err) => {
            program.truncate_consts(orig_consts);
            while program.global_names.len() > orig_globals {
                if let Some(name) = program.global_names.pop() {
                    program.global_index.remove(&name);
                }
            }
            program.funcs.truncate(orig_funcs);
            program.tests.truncate(orig_tests);
            Err(err)
        }
    }
}

fn compile_entry(
    stmts: &[Stmt],
    program: &mut Program,
    scope_id: u32,
    return_last_expr: bool,
    exports: &mut Vec<(String, u16)>,
    enclosing: &mut Vec<EnclosingScope>,
) -> Result<u32, KError> {
    collect_top_level_globals(stmts, program, scope_id, exports)?;

    let func_id = u32::try_from(program.funcs.len())
        .map_err(|_| KError::compile("Function limit exceeded", 0, 0))?;
    program.funcs.push(FuncCode {
        name: if scope_id == 0 {
            "<script>".to_string()
        } else {
            format!("<module#{scope_id}>")
        },
        params: Vec::new(),
        max_regs: 1,
        ic_count: 0,
        upvalues: Vec::new(),
        code: Vec::new().into(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });

    let mut fc = FnCompiler {
        program,
        scope_id,
        is_top_level: true,
        exports,
        enclosing,
        locals: HashMap::new(),
        defined_local_consts: HashSet::new(),
        upvalues: Vec::new(),
        upval_map: HashMap::new(),
        temp_top: 0,
        max_regs: 0,
        ic_count: 0,
        code: Vec::new(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
        loop_stack: Vec::new(),
        cleanups: Vec::new(),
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

    let FnCompiler {
        max_regs,
        ic_count,
        code,
        spans,
        call_metas,
        model_metas,
        ..
    } = fc;
    let slot = &mut program.funcs[func_id as usize];
    slot.max_regs = max_regs.max(1);
    slot.ic_count = ic_count;
    slot.code = code.into();
    slot.spans = spans;
    slot.call_metas = call_metas;
    slot.model_metas = model_metas;
    Ok(func_id)
}

fn ensure_top_slot(
    program: &mut Program,
    scope_id: u32,
    name: &str,
    exports: &mut Vec<(String, u16)>,
) -> Result<u16, KError> {
    let slot = program.ensure_scoped_global(scope_id, name)?;
    if !exports.iter().any(|(n, _)| n == name) {
        exports.push((name.to_string(), slot));
    }
    Ok(slot)
}

fn collect_top_level_globals(
    stmts: &[Stmt],
    program: &mut Program,
    scope_id: u32,
    exports: &mut Vec<(String, u16)>,
) -> Result<(), KError> {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Assign {
                target: AssignTarget::Var(name),
                ..
            } => {
                ensure_top_slot(program, scope_id, name, exports)?;
            }
            StmtKind::Const { name, .. }
            | StmtKind::Function { name, .. }
            | StmtKind::Model { name, .. } => {
                ensure_top_slot(program, scope_id, name, exports)?;
            }
            StmtKind::Use(target) => {
                let binding = use_binding_name(target, stmt.line)?;
                ensure_top_slot(program, scope_id, &binding, exports)?;
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (_, body) in branches {
                    collect_top_level_globals(body, program, scope_id, exports)?;
                }
                if let Some(body) = else_body {
                    collect_top_level_globals(body, program, scope_id, exports)?;
                }
            }
            StmtKind::Match {
                arms, default_body, ..
            } => {
                for arm in arms {
                    collect_top_level_globals(
                        std::slice::from_ref(&arm.body),
                        program,
                        scope_id,
                        exports,
                    )?;
                }
                if let Some(def) = default_body {
                    collect_top_level_globals(
                        std::slice::from_ref(def.as_ref()),
                        program,
                        scope_id,
                        exports,
                    )?;
                }
            }
            StmtKind::ForEach { var_name, body, .. } => {
                ensure_top_slot(program, scope_id, var_name, exports)?;
                collect_top_level_globals(body, program, scope_id, exports)?;
            }
            StmtKind::Repeat { body, .. } | StmtKind::While { body, .. } => {
                collect_top_level_globals(body, program, scope_id, exports)?;
            }
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => {
                collect_top_level_globals(try_body, program, scope_id, exports)?;
                ensure_top_slot(program, scope_id, err_name, exports)?;
                collect_top_level_globals(catch_body, program, scope_id, exports)?;
            }
            StmtKind::Defer { cleanup, body } => {
                ensure_top_slot(program, scope_id, &format!("@defer{}", stmt.line), exports)?;
                collect_top_level_globals(body, program, scope_id, exports)?;
                collect_top_level_globals(cleanup, program, scope_id, exports)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn use_binding_name(target: &UseTarget, line: usize) -> Result<String, KError> {
    match target {
        UseTarget::Module(path) => path
            .last()
            .cloned()
            .ok_or_else(|| KError::compile("Empty module path", line, 1)),
        UseTarget::File { path, alias } => {
            if let Some(a) = alias {
                return Ok(a.clone());
            }
            let file_name = path.rsplit(['/', '\\']).next().unwrap_or("");
            let stem = file_name.strip_suffix(".kr").unwrap_or(file_name);
            let valid = !stem.is_empty()
                && stem.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !valid {
                return Err(KError::compile(
                    format!("Cannot derive valid identifier from '{path}'; use 'as <name>'"),
                    line,
                    1,
                ));
            }
            Ok(stem.to_string())
        }
    }
}

/// Local register map and register count for a compiled function.
type FnLocals = (HashMap<String, u8>, u8);

fn collect_fn_locals(
    params: &[Param],
    body: &[Stmt],
    program: &Program,
    scope_id: u32,
    enclosing: &[EnclosingScope],
    line: usize,
) -> Result<FnLocals, KError> {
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
    scan_block_locals(body, program, scope_id, enclosing, &mut add_local)?;
    Ok((locals, next))
}

fn in_enclosing(enclosing: &[EnclosingScope], name: &str) -> bool {
    enclosing.iter().any(|s| s.locals.contains_key(name))
}

fn has_scoped_global(program: &Program, scope_id: u32, name: &str) -> bool {
    if scope_id == 0 {
        program.global_index.contains_key(name)
    } else {
        program
            .global_index
            .contains_key(&format!("mod#{scope_id}.{name}"))
    }
}

fn scan_block_locals(
    stmts: &[Stmt],
    program: &Program,
    scope_id: u32,
    enclosing: &[EnclosingScope],
    add_local: &mut impl FnMut(&str) -> Result<(), KError>,
) -> Result<(), KError> {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Assign {
                target: AssignTarget::Var(name),
                ..
            } => {
                if !in_enclosing(enclosing, name) && !has_scoped_global(program, scope_id, name) {
                    add_local(name)?;
                }
            }
            StmtKind::Const { name, .. } => {
                add_local(name)?;
            }
            StmtKind::Model { name, .. } | StmtKind::Function { name, .. } => {
                add_local(name)?;
            }
            StmtKind::Use(target) => {
                let binding = use_binding_name(target, stmt.line)?;
                add_local(&binding)?;
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                for (_, body) in branches {
                    scan_block_locals(body, program, scope_id, enclosing, add_local)?;
                }
                if let Some(body) = else_body {
                    scan_block_locals(body, program, scope_id, enclosing, add_local)?;
                }
            }
            StmtKind::Match {
                arms, default_body, ..
            } => {
                for arm in arms {
                    scan_block_locals(
                        std::slice::from_ref(&arm.body),
                        program,
                        scope_id,
                        enclosing,
                        add_local,
                    )?;
                }
                if let Some(def) = default_body {
                    scan_block_locals(
                        std::slice::from_ref(def.as_ref()),
                        program,
                        scope_id,
                        enclosing,
                        add_local,
                    )?;
                }
            }
            StmtKind::ForEach { var_name, body, .. } => {
                add_local(var_name)?;
                scan_block_locals(body, program, scope_id, enclosing, add_local)?;
            }
            StmtKind::Repeat { body, .. } | StmtKind::While { body, .. } => {
                scan_block_locals(body, program, scope_id, enclosing, add_local)?;
            }
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => {
                scan_block_locals(try_body, program, scope_id, enclosing, add_local)?;
                add_local(err_name)?;
                scan_block_locals(catch_body, program, scope_id, enclosing, add_local)?;
            }
            StmtKind::Defer { cleanup, body } => {
                add_local(&format!("@defer{}", stmt.line))?;
                scan_block_locals(body, program, scope_id, enclosing, add_local)?;
                scan_block_locals(cleanup, program, scope_id, enclosing, add_local)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn resolve_upvalue_chain(
    scopes: &mut [EnclosingScope],
    upvalues: &mut Vec<UpvalueDesc>,
    upval_map: &mut HashMap<String, u8>,
    name: &str,
    writing: bool,
    line: usize,
) -> Result<Option<u8>, KError> {
    if scopes.is_empty() {
        return Ok(None);
    }
    if let Some(&idx) = upval_map.get(name) {
        if writing {
            let target_scope = scopes.iter().rev().find(|s| s.locals.contains_key(name));
            if target_scope.is_some_and(|s| s.defined_consts.contains(name)) {
                return Err(KError::compile(
                    format!("Cannot reassign constant '{name}'"),
                    line,
                    1,
                ));
            }
        }
        return Ok(Some(idx));
    }
    let last = scopes.len() - 1;
    if let Some(&local_reg) = scopes[last].locals.get(name) {
        if writing && scopes[last].defined_consts.contains(name) {
            return Err(KError::compile(
                format!("Cannot reassign constant '{name}'"),
                line,
                1,
            ));
        }
        let idx = u8::try_from(upvalues.len())
            .map_err(|_| KError::compile("Too many captured upvalues (max 255)", line, 1))?;
        upvalues.push(UpvalueDesc {
            is_local: true,
            index: local_reg,
        });
        upval_map.insert(name.to_string(), idx);
        return Ok(Some(idx));
    }
    let (head, tail) = scopes.split_at_mut(last);
    let parent = &mut tail[0];
    let Some(parent_uv) = resolve_upvalue_chain(
        head,
        &mut parent.upvalues,
        &mut parent.upval_map,
        name,
        writing,
        line,
    )?
    else {
        return Ok(None);
    };
    let idx = u8::try_from(upvalues.len())
        .map_err(|_| KError::compile("Too many captured upvalues (max 255)", line, 1))?;
    upvalues.push(UpvalueDesc {
        is_local: false,
        index: parent_uv,
    });
    upval_map.insert(name.to_string(), idx);
    Ok(Some(idx))
}

struct FnCompiler<'a> {
    program: &'a mut Program,
    scope_id: u32,
    is_top_level: bool,
    exports: &'a mut Vec<(String, u16)>,
    enclosing: &'a mut Vec<EnclosingScope>,
    locals: HashMap<String, u8>,
    defined_local_consts: HashSet<String>,
    upvalues: Vec<UpvalueDesc>,
    upval_map: HashMap<String, u8>,
    temp_top: u8,
    max_regs: u8,
    ic_count: u16,
    code: Vec<u32>,
    spans: Vec<DebugSpan>,
    call_metas: Vec<CallMeta>,
    model_metas: Vec<ModelMeta>,
    loop_stack: Vec<LoopCtx>,
    /// Open handlers, innermost last: `None` for `try`, else a `defer`.
    cleanups: Vec<Option<Vec<Stmt>>>,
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

    fn alloc_ic(&mut self, line: usize) -> Result<u16, KError> {
        let id = self.ic_count;
        self.ic_count = self
            .ic_count
            .checked_add(1)
            .ok_or_else(|| KError::compile("Too many field inline caches", line, 1))?;
        Ok(id)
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

    fn resolve_var(&mut self, name: &str, writing: bool, line: usize) -> Result<VarTarget, KError> {
        if !self.is_top_level {
            if let Some(&r) = self.locals.get(name) {
                if writing && self.defined_local_consts.contains(name) {
                    return Err(KError::compile(
                        format!("Cannot reassign constant '{name}'"),
                        line,
                        1,
                    ));
                }
                return Ok(VarTarget::Local(r));
            }
            if let Some(uv) = resolve_upvalue_chain(
                self.enclosing,
                &mut self.upvalues,
                &mut self.upval_map,
                name,
                writing,
                line,
            )? {
                return Ok(VarTarget::Upval(uv));
            }
        }
        // Inside an imported file, a built-in the file does not redefine is
        // the shared one, not an empty slot of the module's own.
        let builtin = self.scope_id != 0
            && !writing
            && crate::value::BUILTIN_NAMES.contains(&name)
            && !self
                .program
                .global_index
                .contains_key(&format!("mod#{}.{name}", self.scope_id));
        let scope = if builtin { 0 } else { self.scope_id };
        let slot = self
            .program
            .ensure_scoped_global(scope, name)
            .map_err(|mut e| {
                e.line = line;
                e
            })?;
        Ok(VarTarget::Global(slot))
    }

    /// Register of a function local, so operands can be read in place.
    fn local_reg(&self, expr: &Expr) -> Option<u8> {
        if self.is_top_level {
            return None;
        }
        match &expr.kind {
            ExprKind::Var(name) => self.locals.get(name).copied(),
            _ => None,
        }
    }

    /// Returns the local's own register, or evaluates into a new temporary.
    /// Callers restore `temp_top`; never `free_temp` the returned register.
    fn operand(&mut self, expr: &Expr, direct: bool) -> Result<u8, KError> {
        if direct && let Some(r) = self.local_reg(expr) {
            return Ok(r);
        }
        let t = self.alloc_temp(expr.line)?;
        self.compile_expr_into(expr, t)?;
        Ok(t)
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
            cleanup_depth: self.cleanups.len(),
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
                AssignTarget::Var(name) => match self.resolve_var(name, true, line)? {
                    VarTarget::Global(slot) => {
                        let tmp = self.alloc_temp(line)?;
                        if let Some(bin_op) = op {
                            self.emit_single(abx(Op::LoadG, tmp, slot), line);
                            self.compile_compound_rhs(*bin_op, tmp, value, line)?;
                        } else {
                            self.compile_expr_into(value, tmp)?;
                        }
                        self.emit_single(abx(Op::StoreG, tmp, slot), line);
                        self.free_temp(tmp);
                    }
                    VarTarget::Local(dst) => {
                        if let Some(bin_op) = op {
                            self.compile_compound_rhs(*bin_op, dst, value, line)?;
                        } else {
                            self.compile_expr_into(value, dst)?;
                        }
                    }
                    VarTarget::Upval(uv) => {
                        let tmp = self.alloc_temp(line)?;
                        if let Some(bin_op) = op {
                            self.emit_single(abc(Op::LoadUpval, tmp, uv, 0), line);
                            self.compile_compound_rhs(*bin_op, tmp, value, line)?;
                        } else {
                            self.compile_expr_into(value, tmp)?;
                        }
                        self.emit_single(abc(Op::StoreUpval, tmp, uv, 0), line);
                        self.free_temp(tmp);
                    }
                },
                AssignTarget::Field { object, name } => {
                    let k = self.add_const(ConstVal::Text(name.clone()))?;
                    let ic = self.alloc_ic(line)?;
                    let aux = (u32::from(ic) << 16) | u32::from(k);
                    let mark = self.temp_top;
                    let rhs_simple = matches!(
                        &value.kind,
                        ExprKind::Int(_)
                            | ExprKind::Float(_)
                            | ExprKind::Text(_)
                            | ExprKind::Bool(_)
                            | ExprKind::Var(_)
                    ) || matches!(
                        &value.kind,
                        ExprKind::Field { object: sub, .. } if matches!(sub.kind, ExprKind::Var(_))
                    );
                    let obj_r = self.operand(object, rhs_simple)?;
                    let val_r = self.alloc_temp(line)?;
                    if let Some(bin_op) = op {
                        self.emit_pair(abc(Op::GetField, val_r, obj_r, 0), aux, line);
                        self.compile_compound_rhs(*bin_op, val_r, value, line)?;
                    } else {
                        self.compile_expr_into(value, val_r)?;
                    }
                    self.emit_pair(abc(Op::SetField, obj_r, val_r, 0), aux, line);
                    self.temp_top = mark;
                }
                AssignTarget::Index { object, index } => {
                    let obj_r = self.alloc_temp(line)?;
                    self.compile_expr_into(object, obj_r)?;
                    let idx_r = self.alloc_temp(line)?;
                    self.compile_expr_into(index, idx_r)?;
                    let val_r = self.alloc_temp(line)?;
                    if let Some(bin_op) = op {
                        self.emit_single(abc(Op::GetIndex, val_r, obj_r, idx_r), line);
                        self.compile_compound_rhs(*bin_op, val_r, value, line)?;
                    } else {
                        self.compile_expr_into(value, val_r)?;
                    }
                    self.emit_single(abc(Op::SetIndex, obj_r, idx_r, val_r), line);
                    self.free_temp(obj_r);
                }
            },
            StmtKind::Const { name, value } => {
                if self.is_top_level {
                    let slot = ensure_top_slot(self.program, self.scope_id, name, self.exports)?;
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
                    let dst = self.locals[name];
                    self.compile_expr_into(value, dst)?;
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
            StmtKind::Use(target) => {
                let binding = use_binding_name(target, line)?;
                let (op, spec) = match target {
                    UseTarget::Module(path) => (Op::Import, path.join(".")),
                    UseTarget::File { path, .. } => (Op::ImportFile, path.clone()),
                };
                let k = self.add_const(ConstVal::Text(spec))?;
                match self.resolve_var(&binding, true, line)? {
                    VarTarget::Global(slot) => {
                        self.emit_pair(abx(op, 1, slot), u32::from(k), line);
                    }
                    VarTarget::Local(reg) => {
                        self.emit_pair(abx(op, 0, u16::from(reg)), u32::from(k), line);
                    }
                    VarTarget::Upval(_) => {
                        return Err(KError::compile(
                            "'use' target cannot be an upvalue",
                            line,
                            1,
                        ));
                    }
                }
            }
            StmtKind::Test {
                name,
                provide,
                body,
            } => {
                if !self.is_top_level {
                    return Err(KError::compile(
                        "'test' blocks must be defined at top level",
                        line,
                        1,
                    ));
                }
                let (fid, uvs) =
                    self.compile_child_function(&format!("test::{name}"), &[], body, line)?;
                if !uvs.is_empty() {
                    return Err(KError::compile(
                        "Top-level test cannot capture upvalues",
                        line,
                        1,
                    ));
                }
                self.program.tests.push((name.clone(), fid));
                let mask = crate::provide::mask(provide);
                if mask != 0 {
                    self.program.provided.push((fid, mask));
                }
            }
            StmtKind::Return(expr) => {
                // Cleanup may change a local, so it cannot be returned in place.
                if self.cleanups.is_empty()
                    && let Some(val) = expr
                    && let Some(local) = self.local_reg(val)
                {
                    self.emit_single(abc(Op::Return, local, 0, 0), line);
                    return Ok(());
                }
                let r = self.alloc_temp(line)?;
                if let Some(val) = expr {
                    self.compile_expr_into(val, r)?;
                } else {
                    self.emit_single(abc(Op::LoadNone, r, 0, 0), line);
                }
                self.unwind(0, line)?;
                self.emit_single(abc(Op::Return, r, 0, 0), line);
                self.free_temp(r);
            }
            StmtKind::Break => {
                let (depth, kind) = match self.loop_stack.last() {
                    Some(ctx) => (ctx.cleanup_depth, ctx.kind),
                    None => return Err(KError::compile("'break' used outside a loop", line, 1)),
                };
                self.unwind(depth, line)?;
                if kind == LoopKind::Managed {
                    self.emit_single(abc(Op::ExitLoop, 0, 0, 0), line);
                }
                let patch = self.emit_pair(abc(Op::Jmp, 0, 0, 0), 0, line);
                if let Some(ctx) = self.loop_stack.last_mut() {
                    ctx.break_patches.push(patch);
                }
            }
            StmtKind::Continue => {
                let (depth, continue_ip) = match self.loop_stack.last() {
                    Some(ctx) => (ctx.cleanup_depth, ctx.continue_ip),
                    None => {
                        return Err(KError::compile("'continue' used outside a loop", line, 1));
                    }
                };
                self.unwind(depth, line)?;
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
                let range_call = match &iterable.kind {
                    ExprKind::Call { callee, args }
                        if matches!(&callee.kind, ExprKind::Var(n) if n == "range")
                            && (1..=2).contains(&args.len())
                            && args.iter().all(|arg| arg.name.is_none()) =>
                    {
                        Some((callee, args))
                    }
                    _ => None,
                };
                let mark = self.temp_top;
                let iter_r = self.alloc_temp(line)?;
                let mut range_jump = None;
                if let Some((callee, args)) = range_call {
                    self.compile_expr_into(callee, iter_r)?;
                    for arg in args {
                        let r = self.alloc_temp(line)?;
                        self.compile_expr_into(&arg.value, r)?;
                    }
                    let argc = args.len() as u8;
                    let word = abc(Op::EnterRange, iter_r, argc, 0);
                    range_jump = Some(self.emit_pair(word, 0, line));
                    // Reached only if the program replaced `range` with its own.
                    self.emit_single(abc(Op::CallPos, iter_r, argc, iter_r), line);
                } else {
                    self.compile_expr_into(iterable, iter_r)?;
                }
                self.emit_single(abc(Op::EnterIter, iter_r, 0, 0), line);
                self.temp_top = mark;
                let (is_global, slot) = match self.resolve_var(var_name, true, line)? {
                    VarTarget::Global(s) => (1u8, s),
                    VarTarget::Local(r) => (0u8, u16::from(r)),
                    VarTarget::Upval(_) => {
                        return Err(KError::compile(
                            "Loop variable cannot be an upvalue",
                            line,
                            1,
                        ));
                    }
                };
                let cond_ip = self.code.len();
                if let Some(at) = range_jump {
                    self.patch_aux(at, cond_ip)?;
                }
                let exit_jmp = self.emit_pair(abx(Op::StepIter, is_global, slot), 0, line);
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
            StmtKind::Function {
                name, params, body, ..
            } => {
                let (child_id, uvs) = self.compile_child_function(name, params, body, line)?;
                match self.resolve_var(name, true, line)? {
                    VarTarget::Global(slot) => {
                        let tmp = self.alloc_temp(line)?;
                        if uvs.is_empty() {
                            let k = self.add_const(ConstVal::Fn(child_id))?;
                            self.emit_single(abx(Op::LoadK, tmp, k), line);
                        } else {
                            self.emit_pair(abc(Op::Closure, tmp, 0, 0), child_id, line);
                        }
                        self.emit_single(abx(Op::StoreG, tmp, slot), line);
                        self.free_temp(tmp);
                    }
                    VarTarget::Local(reg) => {
                        if uvs.is_empty() {
                            let k = self.add_const(ConstVal::Fn(child_id))?;
                            self.emit_single(abx(Op::LoadK, reg, k), line);
                        } else {
                            self.emit_pair(abc(Op::Closure, reg, 0, 0), child_id, line);
                        }
                    }
                    VarTarget::Upval(uv) => {
                        let tmp = self.alloc_temp(line)?;
                        if uvs.is_empty() {
                            let k = self.add_const(ConstVal::Fn(child_id))?;
                            self.emit_single(abx(Op::LoadK, tmp, k), line);
                        } else {
                            self.emit_pair(abc(Op::Closure, tmp, 0, 0), child_id, line);
                        }
                        self.emit_single(abc(Op::StoreUpval, tmp, uv, 0), line);
                        self.free_temp(tmp);
                    }
                }
            }
            StmtKind::Model {
                name,
                fields,
                methods,
            } => {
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
                let mut meta_methods = Vec::with_capacity(methods.len());
                for method in methods {
                    let mut mparams = Vec::with_capacity(1 + method.params.len());
                    if method.params.first().is_none_or(|p| p.name != "self") {
                        mparams.push(Param {
                            name: "self".to_string(),
                            default: None,
                        });
                    }
                    mparams.extend(method.params.iter().cloned());
                    let m_label = format!("{name}.{}", method.name);
                    let (mfid, uvs) =
                        self.compile_child_function(&m_label, &mparams, &method.body, method.line)?;
                    if !uvs.is_empty() {
                        return Err(KError::compile(
                            "Model methods cannot capture enclosing locals",
                            method.line,
                            1,
                        ));
                    }
                    meta_methods.push((method.name.clone(), mfid));
                }
                let model_idx = u32::try_from(self.model_metas.len())
                    .map_err(|_| KError::compile("Too many models in function", line, 1))?;
                self.model_metas.push(ModelMeta {
                    name: name.clone(),
                    fields: meta_fields,
                    methods: meta_methods,
                });
                let (is_global, slot) = match self.resolve_var(name, true, line)? {
                    VarTarget::Global(s) => (1u8, s),
                    VarTarget::Local(r) => (0u8, u16::from(r)),
                    VarTarget::Upval(_) => {
                        return Err(KError::compile("Model name cannot be an upvalue", line, 1));
                    }
                };
                self.emit_pair(abx(Op::DefineModel, is_global, slot), model_idx, line);
                self.temp_top = base_temp;
            }
            StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            } => {
                let (is_global, slot) = match self.resolve_var(err_name, true, line)? {
                    VarTarget::Global(s) => (1u8, s),
                    VarTarget::Local(r) => (0u8, u16::from(r)),
                    VarTarget::Upval(_) => {
                        return Err(KError::compile(
                            "Catch variable cannot be an upvalue",
                            line,
                            1,
                        ));
                    }
                };
                let push_ip = self.emit_pair(abx(Op::PushHandler, is_global, slot), 0, line);
                self.cleanups.push(None);
                self.compile_block(try_body)?;
                self.cleanups.pop();
                self.emit_single(abc(Op::PopHandler, 0, 0, 0), line);
                let end_jmp = self.emit_pair(abc(Op::Jmp, 0, 0, 0), 0, line);
                let catch_ip = self.code.len();
                self.patch_aux(push_ip, catch_ip)?;
                self.compile_block(catch_body)?;
                let end_ip = self.code.len();
                self.patch_aux(end_jmp, end_ip)?;
            }
            StmtKind::Raise(value) => {
                let r = self.alloc_temp(line)?;
                self.compile_expr_into(value, r)?;
                self.emit_single(abc(Op::Raise, r, 0, 0), line);
                self.free_temp(r);
            }
            StmtKind::Defer { cleanup, body } => self.compile_defer(cleanup, body, line)?,
            StmtKind::Expr(expr) => {
                let r = self.alloc_temp(line)?;
                self.compile_expr_into(expr, r)?;
                self.free_temp(r);
            }
        }
        Ok(())
    }

    /// Leaves every handler above `depth`, running its `defer` if it has one.
    fn unwind(&mut self, depth: usize, line: usize) -> Result<(), KError> {
        let all = self.cleanups.clone();
        for (i, entry) in all.iter().enumerate().skip(depth).rev() {
            self.cleanups.truncate(i);
            self.emit_single(abc(Op::PopHandler, 0, 0, 0), line);
            if let Some(cleanup) = entry {
                self.compile_block(cleanup)?;
            }
        }
        self.cleanups = all;
        Ok(())
    }

    /// The body runs under a handler; `cleanup` is emitted once for falling
    /// through and once for failing, which then re-raises.
    fn compile_defer(
        &mut self,
        cleanup: &[Stmt],
        body: &[Stmt],
        line: usize,
    ) -> Result<(), KError> {
        let target = self.resolve_var(&format!("@defer{line}"), true, line)?;
        let (is_global, slot) = match target {
            VarTarget::Global(s) => (1u8, s),
            VarTarget::Local(r) => (0u8, u16::from(r)),
            VarTarget::Upval(_) => {
                return Err(KError::compile(
                    "'defer' slot cannot be an upvalue",
                    line,
                    1,
                ));
            }
        };
        let push_ip = self.emit_pair(abx(Op::PushHandler, is_global, slot), 0, line);
        self.cleanups.push(Some(cleanup.to_vec()));
        self.compile_block(body)?;
        self.cleanups.pop();
        self.emit_single(abc(Op::PopHandler, 0, 0, 0), line);
        self.compile_block(cleanup)?;
        let end_jmp = self.emit_pair(abc(Op::Jmp, 0, 0, 0), 0, line);
        let catch_ip = self.code.len();
        self.patch_aux(push_ip, catch_ip)?;
        self.compile_block(cleanup)?;
        match target {
            VarTarget::Local(r) => {
                self.emit_single(abc(Op::Raise, r, 1, 0), line);
            }
            _ => {
                let r = self.alloc_temp(line)?;
                self.emit_single(abx(Op::LoadG, r, slot), line);
                self.emit_single(abc(Op::Raise, r, 1, 0), line);
                self.free_temp(r);
            }
        }
        let end_ip = self.code.len();
        self.patch_aux(end_jmp, end_ip)
    }

    fn compile_compound_rhs(
        &mut self,
        bin_op: BinOp,
        dst: u8,
        value: &Expr,
        line: usize,
    ) -> Result<(), KError> {
        if let ExprKind::Int(imm) = value.kind
            && let Ok(imm_u8) = u8::try_from(imm)
        {
            match bin_op {
                BinOp::Add => {
                    self.emit_single(abc(Op::AddIK, dst, dst, imm_u8), line);
                    return Ok(());
                }
                BinOp::Sub => {
                    self.emit_single(abc(Op::SubIK, dst, dst, imm_u8), line);
                    return Ok(());
                }
                _ => {}
            }
        }
        let rhs = self.alloc_temp(line)?;
        self.compile_expr_into(value, rhs)?;
        self.emit_bin_op(bin_op, dst, dst, rhs, line);
        self.free_temp(rhs);
        Ok(())
    }

    fn compile_child_function(
        &mut self,
        name: &str,
        params: &[Param],
        body: &[Stmt],
        line: usize,
    ) -> Result<(u32, Vec<UpvalueDesc>), KError> {
        let mut pushed_scope = false;
        if !self.is_top_level {
            self.enclosing.push(EnclosingScope {
                locals: self.locals.clone(),
                defined_consts: self.defined_local_consts.clone(),
                upvalues: std::mem::take(&mut self.upvalues),
                upval_map: std::mem::take(&mut self.upval_map),
            });
            pushed_scope = true;
        }

        let (locals, temp_start) = collect_fn_locals(
            params,
            body,
            self.program,
            self.scope_id,
            self.enclosing,
            line,
        )?;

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
            max_regs: 1,
            ic_count: 0,
            upvalues: Vec::new(),
            code: Vec::new().into(),
            spans: Vec::new(),
            call_metas: Vec::new(),
            model_metas: Vec::new(),
        });

        let res = (|| -> Result<Vec<UpvalueDesc>, KError> {
            let mut child = FnCompiler {
                program: self.program,
                scope_id: self.scope_id,
                is_top_level: false,
                exports: self.exports,
                enclosing: self.enclosing,
                locals,
                defined_local_consts: HashSet::new(),
                upvalues: Vec::new(),
                upval_map: HashMap::new(),
                temp_top: temp_start,
                max_regs: temp_start,
                ic_count: 0,
                code: Vec::new(),
                spans: Vec::new(),
                call_metas: Vec::new(),
                model_metas: Vec::new(),
                loop_stack: Vec::new(),
                cleanups: Vec::new(),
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
                ic_count,
                upvalues,
                code,
                spans,
                call_metas,
                model_metas,
                ..
            } = child;
            let uvs_clone = upvalues.clone();
            let slot = &mut self.program.funcs[func_id as usize];
            slot.max_regs = max_regs.max(1);
            slot.ic_count = ic_count;
            slot.upvalues = upvalues;
            slot.code = code.into();
            slot.spans = spans;
            slot.call_metas = call_metas;
            slot.model_metas = model_metas;
            Ok(uvs_clone)
        })();

        if pushed_scope && let Some(scope) = self.enclosing.pop() {
            self.upvalues = scope.upvalues;
            self.upval_map = scope.upval_map;
        }
        let uvs = res?;
        Ok((func_id, uvs))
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
            BinOp::And | BinOp::Or | BinOp::Otherwise => return,
        };
        self.emit_single(abc(code, dst, lhs, rhs), line);
    }

    fn is_local_dst(&self, dst: u8) -> bool {
        !self.is_top_level && self.locals.values().any(|&r| r == dst)
    }

    fn compile_expr_into(&mut self, expr: &Expr, dst: u8) -> Result<(), KError> {
        let line = expr.line;
        // These are built in steps. A local must keep its old value until the
        // end: the parts may read it, and one of them may fail.
        let in_steps = match &expr.kind {
            ExprKind::List(items) => items.len() > 32,
            ExprKind::Map(entries) => entries.len() > 16,
            ExprKind::Template(parts) => parts.len() > 32,
            _ => false,
        };
        if in_steps && self.is_local_dst(dst) {
            let out = self.alloc_temp(line)?;
            self.compile_expr_into(expr, out)?;
            self.emit_single(abc(Op::Move, dst, out, 0), line);
            self.free_temp(out);
            return Ok(());
        }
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
            ExprKind::Var(name) => match self.resolve_var(name, false, line)? {
                VarTarget::Local(r) => {
                    if r != dst {
                        self.emit_single(abc(Op::Move, dst, r, 0), line);
                    }
                }
                VarTarget::Upval(uv) => {
                    self.emit_single(abc(Op::LoadUpval, dst, uv, 0), line);
                }
                VarTarget::Global(g) => {
                    self.emit_single(abx(Op::LoadG, dst, g), line);
                }
            },
            ExprKind::Lambda { params, body } => {
                let (fid, uvs) = self.compile_child_function("<lambda>", params, body, line)?;
                if uvs.is_empty() {
                    let k = self.add_const(ConstVal::Fn(fid))?;
                    self.emit_single(abx(Op::LoadK, dst, k), line);
                } else {
                    self.emit_pair(abc(Op::Closure, dst, 0, 0), fid, line);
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
                let mark = self.temp_top;
                let src = if self.is_local_dst(dst) {
                    self.operand(sub, true)?
                } else {
                    self.compile_expr_into(sub, dst)?;
                    dst
                };
                let code = match op {
                    UnaryOp::Neg => Op::Neg,
                    UnaryOp::Not => Op::Not,
                    UnaryOp::IsNone => Op::IsNone,
                    UnaryOp::IsNotNone => Op::IsNotNone,
                };
                self.emit_single(abc(code, dst, src, 0), line);
                self.temp_top = mark;
            }
            ExprKind::Binary { op, left, right } => match op {
                BinOp::Otherwise => {
                    let out = self.alloc_temp(line)?;
                    self.compile_otherwise(expr, out)?;
                    self.emit_single(abc(Op::Move, dst, out, 0), line);
                    self.free_temp(out);
                }
                BinOp::And | BinOp::Or => {
                    // Writing straight into a local would clobber it before
                    // the right side reads it (`x = check() or x`).
                    let mark = self.temp_top;
                    let out = if self.is_local_dst(dst) {
                        self.alloc_temp(line)?
                    } else {
                        dst
                    };
                    self.compile_expr_into(left, out)?;
                    let jmp_op = if *op == BinOp::And {
                        Op::JmpIfFalse
                    } else {
                        Op::JmpIfTrue
                    };
                    let end = self.emit_pair(abc(jmp_op, out, 0, 0), 0, line);
                    self.compile_expr_into(right, out)?;
                    let end_ip = self.code.len();
                    self.patch_aux(end, end_ip)?;
                    if out != dst {
                        self.emit_single(abc(Op::Move, dst, out, 0), line);
                    }
                    self.temp_top = mark;
                }
                other => {
                    if let ExprKind::Int(imm) = right.kind
                        && let Ok(imm_u8) = u8::try_from(imm)
                        && let Some(imm_op) = match other {
                            BinOp::Add => Some(Op::AddIK),
                            BinOp::Sub => Some(Op::SubIK),
                            BinOp::Lt => Some(Op::LtIK),
                            BinOp::LtEq => Some(Op::LeIK),
                            BinOp::Gt => Some(Op::GtIK),
                            BinOp::GtEq => Some(Op::GeIK),
                            _ => None,
                        }
                    {
                        let mark = self.temp_top;
                        let lhs = self.operand(left, true)?;
                        self.emit_single(abc(imm_op, dst, lhs, imm_u8), line);
                        self.temp_top = mark;
                        return Ok(());
                    }
                    // The left local may only be read late if the right side
                    // cannot run code that changes it through a closure.
                    let right_is_simple = matches!(
                        right.kind,
                        ExprKind::Int(_)
                            | ExprKind::Float(_)
                            | ExprKind::Text(_)
                            | ExprKind::Bool(_)
                            | ExprKind::Var(_)
                    );
                    let mark = self.temp_top;
                    let lhs = self.operand(left, right_is_simple)?;
                    let rhs = self.operand(right, true)?;
                    self.emit_bin_op(*other, dst, lhs, rhs, line);
                    self.temp_top = mark;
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
                let ic = self.alloc_ic(line)?;
                let aux = (u32::from(ic) << 16) | u32::from(k);
                let mark = self.temp_top;
                let obj_r = self.operand(object, true)?;
                self.emit_pair(abc(Op::GetField, dst, obj_r, 0), aux, line);
                self.temp_top = mark;
            }
            ExprKind::MethodCall {
                object,
                method,
                args,
            } => {
                let k = self.add_const(ConstVal::Text(method.clone()))?;
                let obj_r = self.alloc_temp(line)?;
                self.compile_expr_into(object, obj_r)?;
                self.emit_method(obj_r, k, args, dst, line)?;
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

    /// Calls method `k` of the temporary `base`, and frees it.
    fn emit_method(
        &mut self,
        base: u8,
        k: u16,
        args: &[Expr],
        dst: u8,
        line: usize,
    ) -> Result<(), KError> {
        let argc = u8::try_from(args.len())
            .map_err(|_| KError::compile("Too many method arguments (max 255)", line, 1))?;
        for arg in args {
            let r = self.alloc_temp(line)?;
            self.compile_expr_into(arg, r)?;
        }
        self.emit_pair(abc(Op::CallMethod, base, argc, dst), u32::from(k), line);
        self.free_temp(base);
        Ok(())
    }

    /// `out = name(value)` with the built-in itself, whatever the file calls
    /// its own functions in an inner scope.
    fn emit_builtin(&mut self, name: &str, value: u8, out: u8, line: usize) -> Result<(), KError> {
        if self.scope_id == 0 && self.exports.iter().any(|(n, _)| n == name) {
            return Err(KError::compile(
                format!(
                    "This line needs the built-in '{name}', so give your own '{name}' another name"
                ),
                line,
                1,
            ));
        }
        let slot = self.program.ensure_global(name)?;
        let callee = self.alloc_temp(line)?;
        let arg = self.alloc_temp(line)?;
        self.emit_single(abx(Op::LoadG, callee, slot), line);
        self.emit_single(abc(Op::Move, arg, value, 0), line);
        self.emit_single(abc(Op::CallPos, callee, 1, out), line);
        self.free_temp(callee);
        Ok(())
    }

    /// Tests `op lhs rhs` and returns the jump taken when the answer is `on`.
    fn emit_test(
        &mut self,
        op: Op,
        lhs: u8,
        rhs: u8,
        on: Op,
        line: usize,
    ) -> Result<usize, KError> {
        let test = self.alloc_temp(line)?;
        self.emit_single(abc(op, test, lhs, rhs), line);
        self.free_temp(test);
        Ok(self.emit_pair(abc(on, test, 0, 0), 0, line))
    }

    /// The jump taken when `type_of(value)` is not `kind`.
    fn emit_unless_kind(&mut self, value: u8, kind: &str, line: usize) -> Result<usize, KError> {
        let have = self.alloc_temp(line)?;
        let want = self.alloc_temp(line)?;
        self.emit_builtin("type_of", value, have, line)?;
        let k = self.add_const(ConstVal::Text(kind.to_string()))?;
        self.emit_single(abx(Op::LoadK, want, k), line);
        let jump = self.emit_test(Op::Eq, have, want, Op::JmpIfFalse, line)?;
        self.free_temp(have);
        Ok(jump)
    }

    /// Points jumps at the next instruction.
    fn patch_all(&mut self, jumps: &[usize]) -> Result<(), KError> {
        let here = self.code.len();
        jumps.iter().try_for_each(|&ip| self.patch_aux(ip, here))
    }

    /// `a otherwise b otherwise c` into the temporary `out`.
    fn compile_otherwise(&mut self, mut expr: &Expr, out: u8) -> Result<(), KError> {
        let mut ends = Vec::new();
        while let ExprKind::Binary {
            op: BinOp::Otherwise,
            left,
            right,
        } = &expr.kind
        {
            let mut missing = Vec::new();
            self.compile_path(left, out, &mut missing)?;
            ends.push(self.emit_test(Op::IsNotNone, out, 0, Op::JmpIfTrue, expr.line)?);
            self.patch_all(&missing)?;
            expr = right;
        }
        self.compile_expr_into(expr, out)?;
        self.patch_all(&ends)
    }

    /// The left side of `otherwise`, into the temporary `out`. Adds a jump to
    /// `missing` wherever a step can find nothing: none, no such key in a map,
    /// a place outside a list or text. Any other mistake is still an error.
    fn compile_path(
        &mut self,
        expr: &Expr,
        out: u8,
        missing: &mut Vec<usize>,
    ) -> Result<(), KError> {
        let line = expr.line;
        let (object, name) = match &expr.kind {
            ExprKind::Field { object, name } => (object, Some(name)),
            ExprKind::MethodCall { object, method, .. } => (object, Some(method)),
            ExprKind::Index { object, .. } => (object, None),
            _ => return self.compile_expr_into(expr, out),
        };
        self.compile_path(object, out, missing)?;
        missing.push(self.emit_test(Op::IsNone, out, 0, Op::JmpIfTrue, line)?);
        let base = self.alloc_temp(line)?;
        if let ExprKind::MethodCall { method, args, .. } = &expr.kind {
            let k = self.add_const(ConstVal::Text(method.clone()))?;
            self.emit_single(abc(Op::Move, base, out, 0), line);
            return self.emit_method(base, k, args, out, line);
        }
        let key = self.alloc_temp(line)?;
        let mut name_k = 0;
        if let ExprKind::Index { index, .. } = &expr.kind {
            self.compile_expr_into(index, key)?;
        } else if let Some(name) = name {
            name_k = self.add_const(ConstVal::Text(name.clone()))?;
            self.emit_single(abx(Op::LoadK, key, name_k), line);
        }
        let not_map = self.emit_unless_kind(out, "map", line)?;
        self.emit_single(abc(Op::Move, base, out, 0), line);
        let get = self.add_const(ConstVal::Text("get".to_string()))?;
        self.emit_pair(abc(Op::CallMethod, base, 1, out), u32::from(get), line);
        let done = self.emit_pair(abc(Op::Jmp, 0, 0, 0), 0, line);
        self.patch_all(&[not_map])?;
        if name.is_some() {
            let aux = (u32::from(self.alloc_ic(line)?) << 16) | u32::from(name_k);
            self.emit_pair(abc(Op::GetField, out, out, 0), aux, line);
        } else {
            // Only a whole number can be past the end; the plain index
            // reports anything else.
            let plain = self.emit_unless_kind(key, "int", line)?;
            self.emit_builtin("len", out, base, line)?;
            missing.push(self.emit_test(Op::GtEq, key, base, Op::JmpIfTrue, line)?);
            self.emit_single(abc(Op::Neg, base, base, 0), line);
            missing.push(self.emit_test(Op::Lt, key, base, Op::JmpIfTrue, line)?);
            self.patch_all(&[plain])?;
            self.emit_single(abc(Op::GetIndex, out, out, key), line);
        }
        self.patch_all(&[done])?;
        self.free_temp(base);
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
