use std::fmt::Write;

use crate::ssa::{SsaFunc, SsaId, SsaOp, SsaTerm};

/// Number of callee-saved general-purpose registers (maps to AArch64 `X19..=X28`).
pub const LIR_NUM_REGS: u8 = 10;

/// Physical location assigned by the linear-scan register allocator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LirLoc {
    Reg(u8),
    Spill(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveInterval {
    pub id: SsaId,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeoptSnapshot {
    pub bb_id: u32,
    pub live: Vec<(SsaId, LirLoc)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RegAllocStats {
    pub total_values: usize,
    pub regs_used: u8,
    pub spilled: usize,
}

#[derive(Debug, Clone)]
pub struct LirFunc {
    pub name: String,
    pub param_len: u16,
    pub max_regs: u8,
    pub entry_bb: u32,
    pub spill_slots: u32,
    pub stats: RegAllocStats,
    pub locs: Vec<LirLoc>,
    pub intervals: Vec<LiveInterval>,
    pub deopt_snapshots: Vec<DeoptSnapshot>,
    pub ssa: SsaFunc,
}

/// Lowers an SSA function into LIR with Poletto-Sarkar linear-scan register allocation.
pub fn lower_to_lir(ssa: &SsaFunc) -> LirFunc {
    let n = ssa.insts.len();
    let mut start = vec![usize::MAX; n];
    let mut end = vec![0usize; n];
    let mut pos = 0usize;
    let mut block_end_pos = Vec::with_capacity(ssa.blocks.len());

    for bb in &ssa.blocks {
        for &id in &bb.insts {
            let i = id.0 as usize;
            let op = ssa.insts[i];
            if op != SsaOp::Nop {
                if start[i] == usize::MAX {
                    start[i] = pos;
                }
                if end[i] < pos {
                    end[i] = pos;
                }
                extend_uses(op, pos, &mut end);
            }
            pos += 1;
        }
        match bb.term {
            SsaTerm::Return(v) => {
                if let Some(slot) = end.get_mut(v.0 as usize)
                    && *slot < pos
                {
                    *slot = pos;
                }
            }
            SsaTerm::Branch { cond, .. } => {
                if let Some(slot) = end.get_mut(cond.0 as usize)
                    && *slot < pos
                {
                    *slot = pos;
                }
            }
            SsaTerm::Jmp(_) | SsaTerm::Unreachable => {}
        }
        block_end_pos.push((bb.id, pos));
        pos += 1;
    }

    let mut intervals = Vec::new();
    for i in 0..n {
        if start[i] != usize::MAX {
            intervals.push(LiveInterval {
                id: SsaId(i as u32),
                start: start[i],
                end: end[i],
            });
        }
    }
    // Built in id order, so a stable sort by start also orders equal starts by id.
    crate::sorting::sort_by(&mut intervals, |a, b| a.start < b.start);

    let mut locs = vec![LirLoc::Spill(0); n];
    let mut free_regs: Vec<u8> = (0..LIR_NUM_REGS).rev().collect();
    let mut active: Vec<(usize, u8)> = Vec::new();
    let mut spill_slots = 0u32;
    let mut max_reg_used = 0u8;
    let mut spilled = 0usize;

    for idx in 0..intervals.len() {
        let cur = intervals[idx];
        active.retain(|&(aidx, reg)| {
            if intervals[aidx].end < cur.start {
                free_regs.push(reg);
                false
            } else {
                true
            }
        });
        if let Some(reg) = free_regs.pop() {
            locs[cur.id.0 as usize] = LirLoc::Reg(reg);
            if reg + 1 > max_reg_used {
                max_reg_used = reg + 1;
            }
            insert_by_end(&mut active, &intervals, (idx, reg));
        } else if let Some(&(last_aidx, last_reg)) = active.last()
            && intervals[last_aidx].end > cur.end
        {
            let spill_id = spill_slots;
            spill_slots += 1;
            spilled += 1;
            locs[intervals[last_aidx].id.0 as usize] = LirLoc::Spill(spill_id);
            locs[cur.id.0 as usize] = LirLoc::Reg(last_reg);
            active.pop();
            insert_by_end(&mut active, &intervals, (idx, last_reg));
        } else {
            let spill_id = spill_slots;
            spill_slots += 1;
            spilled += 1;
            locs[cur.id.0 as usize] = LirLoc::Spill(spill_id);
        }
    }

    let mut deopt_snapshots = Vec::with_capacity(block_end_pos.len());
    for (bb_id, bpos) in block_end_pos {
        let mut live = Vec::new();
        for iv in &intervals {
            if iv.start <= bpos && bpos <= iv.end {
                live.push((iv.id, locs[iv.id.0 as usize]));
            }
        }
        deopt_snapshots.push(DeoptSnapshot { bb_id, live });
    }

    let stats = RegAllocStats {
        total_values: intervals.len(),
        regs_used: max_reg_used,
        spilled,
    };

    LirFunc {
        name: ssa.name.clone(),
        param_len: ssa.param_len,
        max_regs: ssa.max_regs,
        entry_bb: ssa.entry_bb,
        spill_slots,
        stats,
        locs,
        intervals,
        deopt_snapshots,
        ssa: ssa.clone(),
    }
}

/// Keeps `active` ordered by where each interval ends.
fn insert_by_end(active: &mut Vec<(usize, u8)>, intervals: &[LiveInterval], item: (usize, u8)) {
    let end = intervals[item.0].end;
    let at = active.partition_point(|&(aidx, _)| intervals[aidx].end <= end);
    active.insert(at, item);
}

pub fn dump_lir(func: &LirFunc) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "lir {} (vals: {}, regs: {}/{}, spills: {}):",
        func.name, func.stats.total_values, func.stats.regs_used, LIR_NUM_REGS, func.stats.spilled
    );
    for bb in &func.ssa.blocks {
        let _ = writeln!(out, "  bb{}:", bb.id);
        for &id in &bb.insts {
            let op = func.ssa.insts[id.0 as usize];
            if op == SsaOp::Nop {
                continue;
            }
            let loc = func
                .locs
                .get(id.0 as usize)
                .copied()
                .unwrap_or(LirLoc::Spill(0));
            let _ = writeln!(out, "    v{} [{loc:?}] = {op:?}", id.0);
        }
        let _ = writeln!(out, "    term {:?}", bb.term);
    }
    out
}

fn extend_uses(op: SsaOp, pos: usize, end: &mut [usize]) {
    let mut bump = |id: SsaId| {
        if let Some(slot) = end.get_mut(id.0 as usize)
            && *slot < pos
        {
            *slot = pos;
        }
    };
    match op {
        SsaOp::StoreGlobal(_, v)
        | SsaOp::StoreLocal(_, v)
        | SsaOp::Neg(v)
        | SsaOp::Not(v)
        | SsaOp::IsNone(v)
        | SsaOp::IsNotNone(v)
        | SsaOp::AddIK(v, _)
        | SsaOp::SubIK(v, _)
        | SsaOp::LtIK(v, _)
        | SsaOp::LeIK(v, _)
        | SsaOp::GtIK(v, _)
        | SsaOp::GeIK(v, _)
        | SsaOp::GetField(v, _)
        | SsaOp::Print(v)
        | SsaOp::Show(v)
        | SsaOp::CallSelf1(v) => bump(v),
        SsaOp::Add(a, b)
        | SsaOp::Sub(a, b)
        | SsaOp::Mul(a, b)
        | SsaOp::Div(a, b)
        | SsaOp::Mod(a, b)
        | SsaOp::Pow(a, b)
        | SsaOp::Eq(a, b)
        | SsaOp::NotEq(a, b)
        | SsaOp::Lt(a, b)
        | SsaOp::Gt(a, b)
        | SsaOp::LtEq(a, b)
        | SsaOp::GtEq(a, b)
        | SsaOp::In(a, b)
        | SsaOp::GetIndex(a, b)
        | SsaOp::SetField(a, _, b) => {
            bump(a);
            bump(b);
        }
        SsaOp::SetIndex(a, b, c) => {
            bump(a);
            bump(b);
            bump(c);
        }
        SsaOp::Assert(c, m) => {
            bump(c);
            if let Some(msg) = m {
                bump(msg);
            }
        }
        _ => {}
    }
}
