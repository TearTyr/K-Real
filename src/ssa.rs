use std::fmt::Write;

use crate::error::KError;
use crate::fasthash::FastMap;
use crate::regcode::{ConstVal, FuncCode, Op, Program, a_of, b_of, bx_of, c_of, op_of};
use crate::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SsaId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SsaOp {
    Nop,
    Param(u16),
    ConstNone,
    ConstBool(bool),
    ConstInt(i64),
    ConstFloat(u64),
    ConstText(u16),
    ConstFn(u32),
    LoadGlobal(u16),
    StoreGlobal(u16, SsaId),
    LoadLocal(u16),
    StoreLocal(u16, SsaId),
    Neg(SsaId),
    Not(SsaId),
    IsNone(SsaId),
    IsNotNone(SsaId),
    Add(SsaId, SsaId),
    Sub(SsaId, SsaId),
    Mul(SsaId, SsaId),
    Div(SsaId, SsaId),
    Mod(SsaId, SsaId),
    Pow(SsaId, SsaId),
    Eq(SsaId, SsaId),
    NotEq(SsaId, SsaId),
    Lt(SsaId, SsaId),
    Gt(SsaId, SsaId),
    LtEq(SsaId, SsaId),
    GtEq(SsaId, SsaId),
    In(SsaId, SsaId),
    AddIK(SsaId, u8),
    SubIK(SsaId, u8),
    LtIK(SsaId, u8),
    LeIK(SsaId, u8),
    GtIK(SsaId, u8),
    GeIK(SsaId, u8),
    GetField(SsaId, u16),
    SetField(SsaId, u16, SsaId),
    GetIndex(SsaId, SsaId),
    SetIndex(SsaId, SsaId, SsaId),
    Print(SsaId),
    Show(SsaId),
    Assert(SsaId, Option<SsaId>),
    CallSelf1(SsaId),
    Opaque(u8),
}

impl SsaOp {
    fn is_pure(self) -> bool {
        matches!(
            self,
            Self::Param(_)
                | Self::ConstNone
                | Self::ConstBool(_)
                | Self::ConstInt(_)
                | Self::ConstFloat(_)
                | Self::ConstText(_)
                | Self::ConstFn(_)
                | Self::Neg(_)
                | Self::Not(_)
                | Self::IsNone(_)
                | Self::IsNotNone(_)
                | Self::Add(_, _)
                | Self::Sub(_, _)
                | Self::Mul(_, _)
                | Self::Div(_, _)
                | Self::Mod(_, _)
                | Self::Pow(_, _)
                | Self::Eq(_, _)
                | Self::NotEq(_, _)
                | Self::Lt(_, _)
                | Self::Gt(_, _)
                | Self::LtEq(_, _)
                | Self::GtEq(_, _)
                | Self::AddIK(_, _)
                | Self::SubIK(_, _)
                | Self::LtIK(_, _)
                | Self::LeIK(_, _)
                | Self::GtIK(_, _)
                | Self::GeIK(_, _)
        )
    }

    /// True for a pure op that can still raise an error, so it must run even
    /// when nothing uses its value.
    fn can_fail(self) -> bool {
        self.is_pure()
            && !matches!(
                self,
                Self::Param(_)
                    | Self::ConstNone
                    | Self::ConstBool(_)
                    | Self::ConstInt(_)
                    | Self::ConstFloat(_)
                    | Self::ConstText(_)
                    | Self::ConstFn(_)
                    | Self::Not(_)
                    | Self::IsNone(_)
                    | Self::IsNotNone(_)
                    | Self::Eq(_, _)
                    | Self::NotEq(_, _)
            )
    }

    fn remap(&mut self, map: &[SsaId]) {
        let r = |id: &mut SsaId| {
            if let Some(&new_id) = map.get(id.0 as usize) {
                *id = new_id;
            }
        };
        match self {
            Self::StoreGlobal(_, v)
            | Self::StoreLocal(_, v)
            | Self::Neg(v)
            | Self::Not(v)
            | Self::IsNone(v)
            | Self::IsNotNone(v)
            | Self::AddIK(v, _)
            | Self::SubIK(v, _)
            | Self::LtIK(v, _)
            | Self::LeIK(v, _)
            | Self::GtIK(v, _)
            | Self::GeIK(v, _)
            | Self::GetField(v, _)
            | Self::Print(v)
            | Self::Show(v)
            | Self::CallSelf1(v) => r(v),
            Self::Add(a, b)
            | Self::Sub(a, b)
            | Self::Mul(a, b)
            | Self::Div(a, b)
            | Self::Mod(a, b)
            | Self::Pow(a, b)
            | Self::Eq(a, b)
            | Self::NotEq(a, b)
            | Self::Lt(a, b)
            | Self::Gt(a, b)
            | Self::LtEq(a, b)
            | Self::GtEq(a, b)
            | Self::In(a, b)
            | Self::GetIndex(a, b)
            | Self::SetField(a, _, b) => {
                r(a);
                r(b);
            }
            Self::SetIndex(a, b, c) => {
                r(a);
                r(b);
                r(c);
            }
            Self::Assert(c, m) => {
                r(c);
                if let Some(msg) = m {
                    r(msg);
                }
            }
            _ => {}
        }
    }

    fn for_each_use(self, mut f: impl FnMut(SsaId)) {
        match self {
            Self::StoreGlobal(_, v)
            | Self::StoreLocal(_, v)
            | Self::Neg(v)
            | Self::Not(v)
            | Self::IsNone(v)
            | Self::IsNotNone(v)
            | Self::AddIK(v, _)
            | Self::SubIK(v, _)
            | Self::LtIK(v, _)
            | Self::LeIK(v, _)
            | Self::GtIK(v, _)
            | Self::GeIK(v, _)
            | Self::GetField(v, _)
            | Self::Print(v)
            | Self::Show(v)
            | Self::CallSelf1(v) => f(v),
            Self::Add(a, b)
            | Self::Sub(a, b)
            | Self::Mul(a, b)
            | Self::Div(a, b)
            | Self::Mod(a, b)
            | Self::Pow(a, b)
            | Self::Eq(a, b)
            | Self::NotEq(a, b)
            | Self::Lt(a, b)
            | Self::Gt(a, b)
            | Self::LtEq(a, b)
            | Self::GtEq(a, b)
            | Self::In(a, b)
            | Self::GetIndex(a, b)
            | Self::SetField(a, _, b) => {
                f(a);
                f(b);
            }
            Self::SetIndex(a, b, c) => {
                f(a);
                f(b);
                f(c);
            }
            Self::Assert(c, m) => {
                f(c);
                if let Some(msg) = m {
                    f(msg);
                }
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SsaTerm {
    Return(SsaId),
    Jmp(u32),
    Branch {
        cond: SsaId,
        then_bb: u32,
        else_bb: u32,
    },
    Unreachable,
}

#[derive(Debug, Clone)]
pub struct SsaBlock {
    pub id: u32,
    pub insts: Vec<SsaId>,
    pub term: SsaTerm,
}

#[derive(Debug, Clone)]
pub struct SsaFunc {
    pub name: String,
    pub max_regs: u8,
    pub param_len: u16,
    pub entry_bb: u32,
    pub insts: Vec<SsaOp>,
    pub blocks: Vec<SsaBlock>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OptStats {
    pub folded: usize,
    pub gvn_eliminated: usize,
    pub dce_eliminated: usize,
}

struct BlockBuilder<'a> {
    ssa: &'a mut SsaFunc,
    insts: Vec<SsaId>,
    regs: Vec<Option<SsaId>>,
    dirty: Vec<bool>,
}

impl BlockBuilder<'_> {
    fn emit(&mut self, op: SsaOp) -> SsaId {
        let id = SsaId(self.ssa.insts.len() as u32);
        self.ssa.insts.push(op);
        self.insts.push(id);
        id
    }

    fn read(&mut self, r: usize) -> SsaId {
        if let Some(id) = self.regs.get(r).copied().flatten() {
            return id;
        }
        let id = self.emit(SsaOp::LoadLocal(r as u16));
        if let Some(slot) = self.regs.get_mut(r) {
            *slot = Some(id);
        }
        id
    }

    fn write(&mut self, r: usize, v: SsaId) {
        if let Some(slot) = self.regs.get_mut(r) {
            *slot = Some(v);
            if let Some(d) = self.dirty.get_mut(r) {
                *d = true;
            }
        }
    }

    fn flush(&mut self) {
        for r in 0..self.dirty.len() {
            if self.dirty[r] {
                if let Some(val) = self.regs.get(r).copied().flatten() {
                    self.emit(SsaOp::StoreLocal(r as u16, val));
                }
                self.dirty[r] = false;
            }
        }
    }
}

/// Lowers a verified `.gec` v3 function into a flat index-addressed SSA IR.
pub fn lower_func(func: &FuncCode, program: &Program) -> SsaFunc {
    let code = &func.code;
    let leaders = collect_leaders(code);
    let mut ip_to_bb: FastMap<usize, u32> = FastMap::default();
    for (idx, &leader) in leaders.iter().enumerate() {
        ip_to_bb.insert(leader, idx as u32);
    }

    let self_global = (!func.name.starts_with('<')
        && !func.name.contains('.')
        && func.upvalues.is_empty()
        && func.params.len() == 1
        && !func.params[0].has_default
        && program.funcs.iter().filter(|f| f.name == func.name).count() == 1)
        .then(|| program.global_index.get(&func.name).copied())
        .flatten()
        .filter(|&g| {
            let mut i = 0;
            while i < code.len() {
                let word = code[i];
                let Some(op) = Op::from_u8(op_of(word)) else {
                    break;
                };
                if matches!(op, Op::StoreG | Op::StoreConstG) && bx_of(word) == g {
                    return false;
                }
                i += if op.has_aux() { 2 } else { 1 };
            }
            true
        });
    let mut self_loads: Vec<SsaId> = Vec::new();

    let mut ssa = SsaFunc {
        name: func.name.clone(),
        max_regs: func.max_regs,
        param_len: func.params.len() as u16,
        entry_bb: 0,
        insts: Vec::new(),
        blocks: Vec::with_capacity(leaders.len()),
    };

    for (bb_idx, &start_ip) in leaders.iter().enumerate() {
        let end_ip = leaders.get(bb_idx + 1).copied().unwrap_or(code.len());
        let reg_count = usize::from(func.max_regs);
        let mut bb = BlockBuilder {
            ssa: &mut ssa,
            insts: Vec::new(),
            regs: vec![None; reg_count],
            dirty: vec![false; reg_count],
        };
        if bb_idx == 0 {
            for p in 0..func.params.len() {
                if p < reg_count {
                    bb.regs[p] = Some(bb.emit(SsaOp::Param(p as u16)));
                }
            }
        }

        let mut term: Option<SsaTerm> = None;
        let mut ip = start_ip;
        while ip < end_ip {
            let word = code[ip];
            let Some(op) = Op::from_u8(op_of(word)) else {
                break;
            };
            let aux = if op.has_aux() {
                code.get(ip + 1).copied().unwrap_or(0)
            } else {
                0
            };
            let next_ip = ip + if op.has_aux() { 2 } else { 1 };
            let a = usize::from(a_of(word));
            let b = usize::from(b_of(word));
            let c = usize::from(c_of(word));
            let bx = bx_of(word);

            match op {
                Op::Nop => {}
                Op::LoadNone => {
                    let v = bb.emit(SsaOp::ConstNone);
                    bb.write(a, v);
                }
                Op::LoadK => {
                    let cop = match program.consts.get(usize::from(bx)) {
                        Some(ConstVal::None) | None => SsaOp::ConstNone,
                        Some(ConstVal::Bool(v)) => SsaOp::ConstBool(*v),
                        Some(ConstVal::Int(n)) => SsaOp::ConstInt(*n),
                        Some(ConstVal::Float(f)) => SsaOp::ConstFloat(f.to_bits()),
                        Some(ConstVal::Text(_)) => SsaOp::ConstText(bx),
                        Some(ConstVal::Fn(fid)) => SsaOp::ConstFn(*fid),
                    };
                    let v = bb.emit(cop);
                    bb.write(a, v);
                }
                Op::LoadG => {
                    let v = bb.emit(SsaOp::LoadGlobal(bx));
                    bb.write(a, v);
                }
                Op::CallPos
                    if b == 1
                        && let Some(sg) = self_global
                        && let Some(cid) = bb.regs.get(a).copied().flatten()
                        && bb.ssa.insts[cid.0 as usize] == SsaOp::LoadGlobal(sg) =>
                {
                    let arg0 = bb.read(a + 1);
                    let v = bb.emit(SsaOp::CallSelf1(arg0));
                    self_loads.push(cid);
                    bb.write(c, v);
                }
                Op::StoreG | Op::StoreConstG => {
                    let v = bb.read(a);
                    bb.emit(SsaOp::StoreGlobal(bx, v));
                }
                Op::Move => {
                    let v = bb.read(b);
                    bb.write(a, v);
                }
                Op::Neg => {
                    let x = bb.read(b);
                    let v = bb.emit(SsaOp::Neg(x));
                    bb.write(a, v);
                }
                Op::Not => {
                    let x = bb.read(b);
                    let v = bb.emit(SsaOp::Not(x));
                    bb.write(a, v);
                }
                Op::IsNone => {
                    let x = bb.read(b);
                    let v = bb.emit(SsaOp::IsNone(x));
                    bb.write(a, v);
                }
                Op::IsNotNone => {
                    let x = bb.read(b);
                    let v = bb.emit(SsaOp::IsNotNone(x));
                    bb.write(a, v);
                }
                Op::Add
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
                | Op::GetIndex => {
                    let x = bb.read(b);
                    let y = bb.read(c);
                    let sop = match op {
                        Op::Add => SsaOp::Add(x, y),
                        Op::Sub => SsaOp::Sub(x, y),
                        Op::Mul => SsaOp::Mul(x, y),
                        Op::Div => SsaOp::Div(x, y),
                        Op::Mod => SsaOp::Mod(x, y),
                        Op::Pow => SsaOp::Pow(x, y),
                        Op::Eq => SsaOp::Eq(x, y),
                        Op::NotEq => SsaOp::NotEq(x, y),
                        Op::Lt => SsaOp::Lt(x, y),
                        Op::Gt => SsaOp::Gt(x, y),
                        Op::LtEq => SsaOp::LtEq(x, y),
                        Op::GtEq => SsaOp::GtEq(x, y),
                        Op::In => SsaOp::In(x, y),
                        _ => SsaOp::GetIndex(x, y),
                    };
                    let v = bb.emit(sop);
                    bb.write(a, v);
                }
                Op::AddIK | Op::SubIK | Op::LtIK | Op::LeIK | Op::GtIK | Op::GeIK => {
                    let x = bb.read(b);
                    let imm = c as u8;
                    let sop = match op {
                        Op::AddIK => SsaOp::AddIK(x, imm),
                        Op::SubIK => SsaOp::SubIK(x, imm),
                        Op::LtIK => SsaOp::LtIK(x, imm),
                        Op::LeIK => SsaOp::LeIK(x, imm),
                        Op::GtIK => SsaOp::GtIK(x, imm),
                        _ => SsaOp::GeIK(x, imm),
                    };
                    let v = bb.emit(sop);
                    bb.write(a, v);
                }
                Op::GetField => {
                    let obj = bb.read(b);
                    let v = bb.emit(SsaOp::GetField(obj, (aux & 0xffff) as u16));
                    bb.write(a, v);
                }
                Op::SetField => {
                    let obj = bb.read(a);
                    let val = bb.read(b);
                    bb.emit(SsaOp::SetField(obj, (aux & 0xffff) as u16, val));
                }
                Op::SetIndex => {
                    let obj = bb.read(a);
                    let idx = bb.read(b);
                    let val = bb.read(c);
                    bb.emit(SsaOp::SetIndex(obj, idx, val));
                }
                Op::Print => {
                    let v = bb.read(a);
                    bb.emit(SsaOp::Print(v));
                }
                Op::Show => {
                    let v = bb.read(a);
                    bb.emit(SsaOp::Show(v));
                }
                Op::Assert => {
                    let cond = bb.read(a);
                    let msg = (c == 1).then(|| bb.read(b));
                    bb.emit(SsaOp::Assert(cond, msg));
                }
                Op::Return => {
                    let v = bb.read(a);
                    term = Some(SsaTerm::Return(v));
                }
                Op::Jmp => {
                    bb.flush();
                    let target = ip_to_bb.get(&(aux as usize)).copied().unwrap_or(0);
                    term = Some(SsaTerm::Jmp(target));
                }
                Op::JmpIfFalse | Op::JmpIfTrue => {
                    let cond = bb.read(a);
                    bb.flush();
                    let target = ip_to_bb.get(&(aux as usize)).copied().unwrap_or(0);
                    let fall = ip_to_bb.get(&next_ip).copied().unwrap_or(target);
                    term = Some(if op == Op::JmpIfTrue {
                        SsaTerm::Branch {
                            cond,
                            then_bb: target,
                            else_bb: fall,
                        }
                    } else {
                        SsaTerm::Branch {
                            cond,
                            then_bb: fall,
                            else_bb: target,
                        }
                    });
                }
                other => {
                    let cond = bb.emit(SsaOp::Opaque(other as u8));
                    if matches!(
                        other,
                        Op::JmpIfSet | Op::StepIter | Op::StepRepeat | Op::EnterRange
                    ) {
                        bb.flush();
                        let target = ip_to_bb.get(&(aux as usize)).copied().unwrap_or(0);
                        let fall = ip_to_bb.get(&next_ip).copied().unwrap_or(target);
                        term = Some(SsaTerm::Branch {
                            cond,
                            then_bb: fall,
                            else_bb: target,
                        });
                    }
                }
            }
            if term.is_some() {
                break;
            }
            ip = next_ip;
        }

        let final_term = match term {
            Some(t) => t,
            None => {
                bb.flush();
                if let Some(&fall) = ip_to_bb.get(&end_ip) {
                    SsaTerm::Jmp(fall)
                } else {
                    SsaTerm::Unreachable
                }
            }
        };
        let block_insts = bb.insts;
        ssa.blocks.push(SsaBlock {
            id: bb_idx as u32,
            insts: block_insts,
            term: final_term,
        });
    }

    if !self_loads.is_empty() {
        let mut used = vec![false; ssa.insts.len()];
        for bb in &ssa.blocks {
            match bb.term {
                SsaTerm::Return(v) => used[v.0 as usize] = true,
                SsaTerm::Branch { cond, .. } => used[cond.0 as usize] = true,
                SsaTerm::Jmp(_) | SsaTerm::Unreachable => {}
            }
            for &id in &bb.insts {
                ssa.insts[id.0 as usize].for_each_use(|u| used[u.0 as usize] = true);
            }
        }
        for id in self_loads {
            if !used[id.0 as usize] {
                ssa.insts[id.0 as usize] = SsaOp::Nop;
            }
        }
    }

    ssa
}

/// Runs constant folding, per-block GVN/CSE, and liveness DCE.
pub fn optimize(func: &mut SsaFunc) -> OptStats {
    let mut stats = OptStats::default();
    let mut remap: Vec<SsaId> = (0..func.insts.len() as u32).map(SsaId).collect();

    for bb in &mut func.blocks {
        let mut gvn: FastMap<SsaOp, SsaId> = FastMap::default();
        for &id in &bb.insts {
            let idx = id.0 as usize;
            let mut op = func.insts[idx];
            op.remap(&remap);
            if let Some(folded) = fold_op(op, &func.insts) {
                op = folded;
                stats.folded += 1;
            }
            func.insts[idx] = op;
            if op.is_pure() {
                let key = canonical_key(op);
                if let Some(&prev) = gvn.get(&key) {
                    remap[idx] = prev;
                    func.insts[idx] = SsaOp::Nop;
                    stats.gvn_eliminated += 1;
                } else {
                    gvn.insert(key, id);
                }
            }
        }
        match &mut bb.term {
            SsaTerm::Return(v) => {
                if let Some(&r) = remap.get(v.0 as usize) {
                    *v = r;
                }
            }
            SsaTerm::Branch {
                cond,
                then_bb,
                else_bb,
            } => {
                if let Some(&r) = remap.get(cond.0 as usize) {
                    *cond = r;
                }
                if let Some(truthy) = const_truthy(func.insts[cond.0 as usize]) {
                    bb.term = SsaTerm::Jmp(if truthy { *then_bb } else { *else_bb });
                    stats.folded += 1;
                }
            }
            SsaTerm::Jmp(_) | SsaTerm::Unreachable => {}
        }
    }

    let reachable = reachable_blocks(func);
    let mut live = vec![false; func.insts.len()];
    let mut work = Vec::new();
    let mark = |id: SsaId, live: &mut [bool], work: &mut Vec<SsaId>| {
        let i = id.0 as usize;
        if let Some(slot) = live.get_mut(i)
            && !*slot
        {
            *slot = true;
            work.push(id);
        }
    };
    for (idx, bb) in func.blocks.iter().enumerate() {
        if !reachable[idx] {
            continue;
        }
        match bb.term {
            SsaTerm::Return(v) => mark(v, &mut live, &mut work),
            SsaTerm::Branch { cond, .. } => mark(cond, &mut live, &mut work),
            SsaTerm::Jmp(_) | SsaTerm::Unreachable => {}
        }
        for &id in &bb.insts {
            let op = func.insts[id.0 as usize];
            if (!op.is_pure() || op.can_fail()) && op != SsaOp::Nop {
                mark(id, &mut live, &mut work);
            }
        }
    }
    while let Some(id) = work.pop() {
        func.insts[id.0 as usize].for_each_use(|u| mark(u, &mut live, &mut work));
    }
    for (idx, op) in func.insts.iter_mut().enumerate() {
        if !live[idx] && *op != SsaOp::Nop {
            *op = SsaOp::Nop;
            stats.dce_eliminated += 1;
        }
    }
    stats
}

pub fn verify_ssa(func: &SsaFunc) -> Result<(), KError> {
    let n_insts = func.insts.len();
    let n_blocks = func.blocks.len();
    if n_blocks == 0 || (func.entry_bb as usize) >= n_blocks {
        return Err(KError::compile("Invalid SSA entry block", 0, 0));
    }
    let mut seen_defs = vec![false; n_insts];
    for (bb_idx, bb) in func.blocks.iter().enumerate() {
        if bb.id != bb_idx as u32 {
            return Err(KError::compile("SSA block id does not match index", 0, 0));
        }
        for &id in &bb.insts {
            let raw = id.0 as usize;
            if raw >= n_insts {
                return Err(KError::compile("SSA instruction id out of bounds", 0, 0));
            }
            if seen_defs[raw] {
                return Err(KError::compile(
                    "Duplicate SSA instruction definition",
                    0,
                    0,
                ));
            }
            seen_defs[raw] = true;
            let op = func.insts[raw];
            match op {
                SsaOp::Param(i) if i >= func.param_len => {
                    return Err(KError::compile("SSA param index out of bounds", 0, 0));
                }
                SsaOp::LoadLocal(r) | SsaOp::StoreLocal(r, _)
                    if usize::from(r) >= usize::from(func.max_regs) =>
                {
                    return Err(KError::compile("SSA local register out of bounds", 0, 0));
                }
                SsaOp::CallSelf1(_) if func.param_len != 1 => {
                    return Err(KError::compile("SSA CallSelf1 requires 1 param", 0, 0));
                }
                _ => {}
            }
            let mut bad_use = None;
            op.for_each_use(|u| {
                if (u.0 as usize) >= n_insts {
                    bad_use = Some("SSA operand id out of bounds");
                } else if u == id {
                    bad_use = Some("SSA instruction references itself");
                }
            });
            if let Some(msg) = bad_use {
                return Err(KError::compile(msg, 0, 0));
            }
        }
        match bb.term {
            SsaTerm::Return(v) if (v.0 as usize) >= n_insts => {
                return Err(KError::compile("SSA return id out of bounds", 0, 0));
            }
            SsaTerm::Jmp(t) if (t as usize) >= n_blocks => {
                return Err(KError::compile("SSA jump target out of bounds", 0, 0));
            }
            SsaTerm::Branch {
                cond,
                then_bb,
                else_bb,
            } if (cond.0 as usize) >= n_insts
                || (then_bb as usize) >= n_blocks
                || (else_bb as usize) >= n_blocks =>
            {
                return Err(KError::compile("SSA branch target out of bounds", 0, 0));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Returns `true` when `op` is supported by the pure `i64` WebAssembly backend.
pub fn is_wasm_i64_op(op: SsaOp) -> bool {
    matches!(
        op,
        SsaOp::Nop
            | SsaOp::Param(_)
            | SsaOp::ConstNone
            | SsaOp::ConstBool(_)
            | SsaOp::ConstInt(_)
            | SsaOp::LoadLocal(_)
            | SsaOp::StoreLocal(_, _)
            | SsaOp::Neg(_)
            | SsaOp::Not(_)
            | SsaOp::IsNone(_)
            | SsaOp::IsNotNone(_)
            | SsaOp::Add(_, _)
            | SsaOp::Sub(_, _)
            | SsaOp::Mul(_, _)
            | SsaOp::Div(_, _)
            | SsaOp::Mod(_, _)
            | SsaOp::Eq(_, _)
            | SsaOp::NotEq(_, _)
            | SsaOp::Lt(_, _)
            | SsaOp::Gt(_, _)
            | SsaOp::LtEq(_, _)
            | SsaOp::GtEq(_, _)
            | SsaOp::AddIK(_, _)
            | SsaOp::SubIK(_, _)
            | SsaOp::LtIK(_, _)
            | SsaOp::LeIK(_, _)
            | SsaOp::GtIK(_, _)
            | SsaOp::GeIK(_, _)
    )
}

/// Returns `true` when `func` uses only pure `i64`/`bool`/`none` SSA ops.
pub fn is_wasm_i64_eligible(func: &SsaFunc) -> bool {
    !func.blocks.is_empty() && func.insts.iter().all(|&op| is_wasm_i64_op(op))
}

/// Returns `true` when `func` is eligible for native ARM64/x86-64 codegen.
pub fn is_native_i64_eligible(func: &SsaFunc) -> bool {
    !func.blocks.is_empty()
        && func
            .insts
            .iter()
            .all(|&op| matches!(op, SsaOp::CallSelf1(_)) || is_wasm_i64_op(op))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ty {
    Int,
    Bool,
}

/// True when every value has one type where it is used, every local is assigned
/// before it is read, and every path returns an integer. Registers are reused,
/// so types are tracked along each path rather than per register.
pub fn is_well_typed(f: &SsaFunc, params: usize) -> bool {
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
                SsaOp::ConstInt(_) => Some(Ty::Int),
                SsaOp::Param(i) => (usize::from(i) < params).then_some(Ty::Int),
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

/// Marks basic blocks reachable from `func.entry_bb`.
pub fn reachable_blocks(func: &SsaFunc) -> Vec<bool> {
    let mut seen = vec![false; func.blocks.len()];
    let start = func.entry_bb as usize;
    if start >= seen.len() {
        return seen;
    }
    let mut stack = vec![start];
    while let Some(idx) = stack.pop() {
        if seen[idx] {
            continue;
        }
        seen[idx] = true;
        match func.blocks[idx].term {
            SsaTerm::Jmp(t) => {
                if (t as usize) < seen.len() {
                    stack.push(t as usize);
                }
            }
            SsaTerm::Branch {
                then_bb, else_bb, ..
            } => {
                if (then_bb as usize) < seen.len() {
                    stack.push(then_bb as usize);
                }
                if (else_bb as usize) < seen.len() {
                    stack.push(else_bb as usize);
                }
            }
            SsaTerm::Return(_) | SsaTerm::Unreachable => {}
        }
    }
    seen
}

/// Computes predecessor block IDs for each basic block in `func`.
pub fn block_preds(func: &SsaFunc) -> Vec<Vec<u32>> {
    let mut preds = vec![Vec::new(); func.blocks.len()];
    for bb in &func.blocks {
        match bb.term {
            SsaTerm::Jmp(t) => {
                if let Some(list) = preds.get_mut(t as usize) {
                    list.push(bb.id);
                }
            }
            SsaTerm::Branch {
                then_bb, else_bb, ..
            } => {
                if let Some(list) = preds.get_mut(then_bb as usize) {
                    list.push(bb.id);
                }
                if else_bb != then_bb
                    && let Some(list) = preds.get_mut(else_bb as usize)
                {
                    list.push(bb.id);
                }
            }
            SsaTerm::Return(_) | SsaTerm::Unreachable => {}
        }
    }
    preds
}

/// Deterministic human-readable SSA dump used by `kreal dump --ir`.
pub fn dump_ir(program: &Program, run_opt: bool) -> String {
    let mut out = String::new();
    for (idx, func) in program.funcs.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let mut ssa = lower_func(func, program);
        let stats = if run_opt {
            optimize(&mut ssa)
        } else {
            OptStats::default()
        };
        let _ = writeln!(
            out,
            "fn {} (regs: {}, fold: {}, gvn: {}, dce: {}):",
            ssa.name, ssa.max_regs, stats.folded, stats.gvn_eliminated, stats.dce_eliminated
        );
        for bb in &ssa.blocks {
            let _ = writeln!(out, "  bb{}:", bb.id);
            for &id in &bb.insts {
                let op = ssa.insts[id.0 as usize];
                if op == SsaOp::Nop {
                    continue;
                }
                let _ = writeln!(out, "    v{} = {op:?}", id.0);
            }
            let _ = writeln!(out, "    term {:?}", bb.term);
        }
    }
    out
}

const MAX_SSA_CALL_DEPTH: usize = 64;

/// Evaluates pure numeric/boolean/none SSA functions for differential testing against the VM.
pub fn eval_ssa_pure(func: &SsaFunc, args: &[Value], fuel: u64) -> Result<Value, KError> {
    let mut rem = fuel;
    eval_ssa_inner(func, args, &mut rem, 0)
}

fn eval_ssa_inner(
    func: &SsaFunc,
    args: &[Value],
    rem: &mut u64,
    depth: usize,
) -> Result<Value, KError> {
    if depth >= MAX_SSA_CALL_DEPTH {
        return Err(KError::runtime("SSA recursion limit exceeded", 0));
    }
    let mut vals = vec![Value::None; func.insts.len()];
    let mut locals = vec![Value::None; usize::from(func.max_regs)];
    for (i, &arg) in args.iter().enumerate() {
        if let Some(slot) = locals.get_mut(i) {
            *slot = arg;
        }
    }
    let mut bb_id = func.entry_bb as usize;
    loop {
        if *rem == 0 {
            return Err(KError::runtime("SSA fuel budget exhausted", 0));
        }
        *rem -= 1;
        let bb = func
            .blocks
            .get(bb_id)
            .ok_or_else(|| KError::runtime("Invalid SSA block", 0))?;
        for &id in &bb.insts {
            let op = func.insts[id.0 as usize];
            let v = match op {
                SsaOp::Nop => Value::None,
                SsaOp::Param(i) => args.get(usize::from(i)).copied().unwrap_or(Value::None),
                SsaOp::ConstNone => Value::None,
                SsaOp::ConstBool(b) => Value::Bool(b),
                SsaOp::ConstInt(n) => Value::Int(n),
                SsaOp::ConstFloat(bits) => Value::Float(f64::from_bits(bits)),
                SsaOp::LoadLocal(r) => locals.get(usize::from(r)).copied().unwrap_or(Value::None),
                SsaOp::StoreLocal(r, src) => {
                    let sv = vals[src.0 as usize];
                    if let Some(slot) = locals.get_mut(usize::from(r)) {
                        *slot = sv;
                    }
                    Value::None
                }
                SsaOp::Neg(x) => match vals[x.0 as usize] {
                    Value::Int(n) => Value::Int(
                        n.checked_neg()
                            .ok_or_else(|| KError::runtime("Integer overflow in negation", 0))?,
                    ),
                    Value::Float(f) => Value::Float(-f),
                    _ => return Err(KError::runtime("Unsupported SSA Neg type", 0)),
                },
                SsaOp::Not(x) => Value::Bool(!val_truthy(vals[x.0 as usize])),
                SsaOp::IsNone(x) => Value::Bool(matches!(vals[x.0 as usize], Value::None)),
                SsaOp::IsNotNone(x) => Value::Bool(!matches!(vals[x.0 as usize], Value::None)),
                SsaOp::Add(a, b) => eval_bin(vals[a.0 as usize], vals[b.0 as usize], BinKind::Add)?,
                SsaOp::Sub(a, b) => eval_bin(vals[a.0 as usize], vals[b.0 as usize], BinKind::Sub)?,
                SsaOp::Mul(a, b) => eval_bin(vals[a.0 as usize], vals[b.0 as usize], BinKind::Mul)?,
                SsaOp::Div(a, b) => eval_bin(vals[a.0 as usize], vals[b.0 as usize], BinKind::Div)?,
                SsaOp::Mod(a, b) => eval_bin(vals[a.0 as usize], vals[b.0 as usize], BinKind::Mod)?,
                SsaOp::Eq(a, b) => eval_bin(vals[a.0 as usize], vals[b.0 as usize], BinKind::Eq)?,
                SsaOp::NotEq(a, b) => {
                    eval_bin(vals[a.0 as usize], vals[b.0 as usize], BinKind::NotEq)?
                }
                SsaOp::Lt(a, b) => eval_bin(vals[a.0 as usize], vals[b.0 as usize], BinKind::Lt)?,
                SsaOp::Gt(a, b) => eval_bin(vals[a.0 as usize], vals[b.0 as usize], BinKind::Gt)?,
                SsaOp::LtEq(a, b) => {
                    eval_bin(vals[a.0 as usize], vals[b.0 as usize], BinKind::LtEq)?
                }
                SsaOp::GtEq(a, b) => {
                    eval_bin(vals[a.0 as usize], vals[b.0 as usize], BinKind::GtEq)?
                }
                SsaOp::AddIK(a, k) => {
                    eval_bin(vals[a.0 as usize], Value::Int(i64::from(k)), BinKind::Add)?
                }
                SsaOp::SubIK(a, k) => {
                    eval_bin(vals[a.0 as usize], Value::Int(i64::from(k)), BinKind::Sub)?
                }
                SsaOp::LtIK(a, k) => {
                    eval_bin(vals[a.0 as usize], Value::Int(i64::from(k)), BinKind::Lt)?
                }
                SsaOp::LeIK(a, k) => {
                    eval_bin(vals[a.0 as usize], Value::Int(i64::from(k)), BinKind::LtEq)?
                }
                SsaOp::GtIK(a, k) => {
                    eval_bin(vals[a.0 as usize], Value::Int(i64::from(k)), BinKind::Gt)?
                }
                SsaOp::GeIK(a, k) => {
                    eval_bin(vals[a.0 as usize], Value::Int(i64::from(k)), BinKind::GtEq)?
                }
                SsaOp::CallSelf1(x) => eval_ssa_inner(func, &[vals[x.0 as usize]], rem, depth + 1)?,
                _ => return Err(KError::runtime("Unsupported op in pure SSA eval", 0)),
            };
            vals[id.0 as usize] = v;
        }
        match bb.term {
            SsaTerm::Return(id) => return Ok(vals[id.0 as usize]),
            SsaTerm::Jmp(t) => bb_id = t as usize,
            SsaTerm::Branch {
                cond,
                then_bb,
                else_bb,
            } => {
                bb_id = if val_truthy(vals[cond.0 as usize]) {
                    then_bb as usize
                } else {
                    else_bb as usize
                };
            }
            SsaTerm::Unreachable => return Ok(Value::None),
        }
    }
}

fn collect_leaders(code: &[u32]) -> Vec<usize> {
    if code.is_empty() {
        return vec![0];
    }
    let mut leaders = vec![0usize];
    let mut ip = 0usize;
    while ip < code.len() {
        let word = code[ip];
        let Some(op) = Op::from_u8(op_of(word)) else {
            break;
        };
        let aux = if op.has_aux() {
            code.get(ip + 1).copied().unwrap_or(0) as usize
        } else {
            0
        };
        let next = ip + if op.has_aux() { 2 } else { 1 };
        match op {
            Op::Jmp | Op::PushHandler => {
                if aux < code.len() {
                    leaders.push(aux);
                }
                if next < code.len() && op == Op::Jmp {
                    leaders.push(next);
                }
            }
            Op::JmpIfFalse
            | Op::JmpIfTrue
            | Op::JmpIfSet
            | Op::StepIter
            | Op::StepRepeat
            | Op::EnterRange => {
                if aux < code.len() {
                    leaders.push(aux);
                }
                if next < code.len() {
                    leaders.push(next);
                }
            }
            Op::Return if next < code.len() => leaders.push(next),
            _ => {}
        }
        ip = next;
    }
    crate::sorting::merge_sort(&mut leaders, |a, b| a < b);
    leaders.dedup();
    leaders
}

fn canonical_key(op: SsaOp) -> SsaOp {
    match op {
        SsaOp::Add(a, b) if a.0 > b.0 => SsaOp::Add(b, a),
        SsaOp::Mul(a, b) if a.0 > b.0 => SsaOp::Mul(b, a),
        SsaOp::Eq(a, b) if a.0 > b.0 => SsaOp::Eq(b, a),
        SsaOp::NotEq(a, b) if a.0 > b.0 => SsaOp::NotEq(b, a),
        other => other,
    }
}

fn const_truthy(op: SsaOp) -> Option<bool> {
    match op {
        SsaOp::ConstNone => Some(false),
        SsaOp::ConstBool(b) => Some(b),
        SsaOp::ConstInt(n) => Some(n != 0),
        SsaOp::ConstFloat(bits) => {
            let f = f64::from_bits(bits);
            Some(f != 0.0 && !f.is_nan())
        }
        _ => None,
    }
}

fn val_truthy(v: Value) -> bool {
    match v {
        Value::Bool(b) => b,
        Value::Int(n) => n != 0,
        Value::Float(f) => f != 0.0 && !f.is_nan(),
        _ => false,
    }
}

fn fold_op(op: SsaOp, insts: &[SsaOp]) -> Option<SsaOp> {
    let get = |id: SsaId| insts.get(id.0 as usize).copied();
    match op {
        SsaOp::Neg(x) => match get(x)? {
            SsaOp::ConstInt(n) => Some(SsaOp::ConstInt(n.checked_neg()?)),
            SsaOp::ConstFloat(bits) => Some(SsaOp::ConstFloat((-f64::from_bits(bits)).to_bits())),
            _ => None,
        },
        SsaOp::Not(x) => Some(SsaOp::ConstBool(!const_truthy(get(x)?)?)),
        SsaOp::IsNone(x) => match get(x)? {
            SsaOp::ConstNone => Some(SsaOp::ConstBool(true)),
            SsaOp::ConstBool(_)
            | SsaOp::ConstInt(_)
            | SsaOp::ConstFloat(_)
            | SsaOp::ConstText(_)
            | SsaOp::ConstFn(_) => Some(SsaOp::ConstBool(false)),
            _ => None,
        },
        SsaOp::IsNotNone(x) => match get(x)? {
            SsaOp::ConstNone => Some(SsaOp::ConstBool(false)),
            SsaOp::ConstBool(_)
            | SsaOp::ConstInt(_)
            | SsaOp::ConstFloat(_)
            | SsaOp::ConstText(_)
            | SsaOp::ConstFn(_) => Some(SsaOp::ConstBool(true)),
            _ => None,
        },
        SsaOp::AddIK(x, k) => match get(x)? {
            SsaOp::ConstInt(n) => Some(SsaOp::ConstInt(n.checked_add(i64::from(k))?)),
            _ => None,
        },
        SsaOp::SubIK(x, k) => match get(x)? {
            SsaOp::ConstInt(n) => Some(SsaOp::ConstInt(n.checked_sub(i64::from(k))?)),
            _ => None,
        },
        SsaOp::LtIK(x, k) => match get(x)? {
            SsaOp::ConstInt(n) => Some(SsaOp::ConstBool(n < i64::from(k))),
            _ => None,
        },
        SsaOp::LeIK(x, k) => match get(x)? {
            SsaOp::ConstInt(n) => Some(SsaOp::ConstBool(n <= i64::from(k))),
            _ => None,
        },
        SsaOp::GtIK(x, k) => match get(x)? {
            SsaOp::ConstInt(n) => Some(SsaOp::ConstBool(n > i64::from(k))),
            _ => None,
        },
        SsaOp::GeIK(x, k) => match get(x)? {
            SsaOp::ConstInt(n) => Some(SsaOp::ConstBool(n >= i64::from(k))),
            _ => None,
        },
        SsaOp::Add(a, b) => fold_int_bin(get(a)?, get(b)?, BinKind::Add),
        SsaOp::Sub(a, b) => fold_int_bin(get(a)?, get(b)?, BinKind::Sub),
        SsaOp::Mul(a, b) => fold_int_bin(get(a)?, get(b)?, BinKind::Mul),
        SsaOp::Div(a, b) => fold_int_bin(get(a)?, get(b)?, BinKind::Div),
        SsaOp::Mod(a, b) => fold_int_bin(get(a)?, get(b)?, BinKind::Mod),
        SsaOp::Eq(a, b) => fold_int_bin(get(a)?, get(b)?, BinKind::Eq),
        SsaOp::NotEq(a, b) => fold_int_bin(get(a)?, get(b)?, BinKind::NotEq),
        SsaOp::Lt(a, b) => fold_int_bin(get(a)?, get(b)?, BinKind::Lt),
        SsaOp::Gt(a, b) => fold_int_bin(get(a)?, get(b)?, BinKind::Gt),
        SsaOp::LtEq(a, b) => fold_int_bin(get(a)?, get(b)?, BinKind::LtEq),
        SsaOp::GtEq(a, b) => fold_int_bin(get(a)?, get(b)?, BinKind::GtEq),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum BinKind {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
}

fn fold_int_bin(a: SsaOp, b: SsaOp, kind: BinKind) -> Option<SsaOp> {
    match (a, b) {
        (SsaOp::ConstBool(x), SsaOp::ConstBool(y)) => match kind {
            BinKind::Eq => Some(SsaOp::ConstBool(x == y)),
            BinKind::NotEq => Some(SsaOp::ConstBool(x != y)),
            _ => None,
        },
        (SsaOp::ConstFloat(xb), SsaOp::ConstFloat(yb)) => {
            let (x, y) = (f64::from_bits(xb), f64::from_bits(yb));
            match kind {
                BinKind::Add => Some(SsaOp::ConstFloat((x + y).to_bits())),
                BinKind::Sub => Some(SsaOp::ConstFloat((x - y).to_bits())),
                BinKind::Mul => Some(SsaOp::ConstFloat((x * y).to_bits())),
                BinKind::Div if y != 0.0 => Some(SsaOp::ConstFloat((x / y).to_bits())),
                BinKind::Mod if y != 0.0 => Some(SsaOp::ConstFloat((x % y).to_bits())),
                BinKind::Eq => Some(SsaOp::ConstBool(x == y)),
                BinKind::NotEq => Some(SsaOp::ConstBool(x != y)),
                BinKind::Lt => Some(SsaOp::ConstBool(x < y)),
                BinKind::Gt => Some(SsaOp::ConstBool(x > y)),
                BinKind::LtEq => Some(SsaOp::ConstBool(x <= y)),
                BinKind::GtEq => Some(SsaOp::ConstBool(x >= y)),
                _ => None,
            }
        }
        (SsaOp::ConstInt(x), SsaOp::ConstInt(y)) => match kind {
            BinKind::Add => Some(SsaOp::ConstInt(x.checked_add(y)?)),
            BinKind::Sub => Some(SsaOp::ConstInt(x.checked_sub(y)?)),
            BinKind::Mul => Some(SsaOp::ConstInt(x.checked_mul(y)?)),
            BinKind::Div => {
                if y == 0 {
                    return None;
                }
                let rem = x.checked_rem(y)?;
                if rem == 0 {
                    Some(SsaOp::ConstInt(x / y))
                } else {
                    Some(SsaOp::ConstFloat((x as f64 / y as f64).to_bits()))
                }
            }
            BinKind::Mod => {
                if y == 0 {
                    return None;
                }
                Some(SsaOp::ConstInt(x.checked_rem(y)?))
            }
            BinKind::Eq => Some(SsaOp::ConstBool(x == y)),
            BinKind::NotEq => Some(SsaOp::ConstBool(x != y)),
            BinKind::Lt => Some(SsaOp::ConstBool(x < y)),
            BinKind::Gt => Some(SsaOp::ConstBool(x > y)),
            BinKind::LtEq => Some(SsaOp::ConstBool(x <= y)),
            BinKind::GtEq => Some(SsaOp::ConstBool(x >= y)),
        },
        _ => None,
    }
}

fn eval_bin(a: Value, b: Value, kind: BinKind) -> Result<Value, KError> {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => match kind {
            BinKind::Add => x
                .checked_add(y)
                .map(Value::Int)
                .ok_or_else(|| KError::runtime("Integer overflow in addition", 0)),
            BinKind::Sub => x
                .checked_sub(y)
                .map(Value::Int)
                .ok_or_else(|| KError::runtime("Integer overflow in subtraction", 0)),
            BinKind::Mul => x
                .checked_mul(y)
                .map(Value::Int)
                .ok_or_else(|| KError::runtime("Integer overflow in multiplication", 0)),
            BinKind::Div => {
                if y == 0 {
                    return Err(KError::runtime("Division by zero", 0));
                }
                let rem = x
                    .checked_rem(y)
                    .ok_or_else(|| KError::runtime("Integer overflow in division", 0))?;
                if rem == 0 {
                    Ok(Value::Int(x / y))
                } else {
                    Ok(Value::Float(x as f64 / y as f64))
                }
            }
            BinKind::Mod => {
                if y == 0 {
                    return Err(KError::runtime("Modulo by zero", 0));
                }
                x.checked_rem(y)
                    .map(Value::Int)
                    .ok_or_else(|| KError::runtime("Integer overflow in modulo", 0))
            }
            BinKind::Eq => Ok(Value::Bool(x == y)),
            BinKind::NotEq => Ok(Value::Bool(x != y)),
            BinKind::Lt => Ok(Value::Bool(x < y)),
            BinKind::Gt => Ok(Value::Bool(x > y)),
            BinKind::LtEq => Ok(Value::Bool(x <= y)),
            BinKind::GtEq => Ok(Value::Bool(x >= y)),
        },
        (Value::Float(x), Value::Float(y)) => eval_float_bin(x, y, kind),
        (Value::Int(x), Value::Float(y)) => eval_float_bin(x as f64, y, kind),
        (Value::Float(x), Value::Int(y)) => eval_float_bin(x, y as f64, kind),
        _ => Err(KError::runtime("Unsupported operand types in SSA eval", 0)),
    }
}

fn eval_float_bin(x: f64, y: f64, kind: BinKind) -> Result<Value, KError> {
    Ok(match kind {
        BinKind::Add => Value::Float(x + y),
        BinKind::Sub => Value::Float(x - y),
        BinKind::Mul => Value::Float(x * y),
        BinKind::Div => {
            if y == 0.0 {
                return Err(KError::runtime("Division by zero", 0));
            }
            Value::Float(x / y)
        }
        BinKind::Mod => {
            if y == 0.0 {
                return Err(KError::runtime("Modulo by zero", 0));
            }
            Value::Float(x % y)
        }
        BinKind::Eq => Value::Bool(x == y),
        BinKind::NotEq => Value::Bool(x != y),
        BinKind::Lt => Value::Bool(x < y),
        BinKind::Gt => Value::Bool(x > y),
        BinKind::LtEq => Value::Bool(x <= y),
        BinKind::GtEq => Value::Bool(x >= y),
    })
}
