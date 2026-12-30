use kreal::cache::{StoreEntry, decode_entry, encode_entry};
use kreal::fasthash::crc32;
use kreal::gec::{decode_gec, encode_gec};
use kreal::lexer::Lexer;
use kreal::lir::{LIR_NUM_REGS, lower_to_lir};
use kreal::ownership::{OwnershipClass, analyze_ownership, summarize_ownership};
use kreal::regcode::{ConstVal, FuncCode, Op, Program, abc, abx};
use kreal::ssa::{
    SsaBlock, SsaFunc, SsaId, SsaOp, SsaTerm, block_preds, eval_ssa_pure, is_native_i64_eligible,
    is_wasm_i64_eligible, lower_func, optimize, reachable_blocks, verify_ssa,
};
use kreal::value::{Value, itoa};
use kreal::verify::verify_program;
use kreal::{BufferHost, needs, parser, run_source};

fn parse_stmts(src: &str) -> Vec<kreal::ast::Stmt> {
    let toks = Lexer::new(src).tokenize().expect("lex");
    parser::parse(toks).expect("parse")
}

fn check_needs(src: &str) -> Result<(), String> {
    let stmts = parse_stmts(src);
    needs::check(&stmts).map_err(|e| e.to_string())
}

#[test]
fn decoupled_helpers_itoa_crc32_and_eligibility_reexports() {
    let mut buf = [0u8; 20];
    assert_eq!(itoa(0, &mut buf), "0");
    assert_eq!(itoa(42, &mut buf), "42");
    assert_eq!(itoa(-1, &mut buf), "-1");
    assert_eq!(itoa(i64::MAX, &mut buf), "9223372036854775807");
    assert_eq!(itoa(i64::MIN, &mut buf), "-9223372036854775808");

    assert_eq!(crc32(b""), 0x0000_0000);
    assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    assert_eq!(kreal::gec::crc32(b"kreal"), crc32(b"kreal"));

    let prog = kreal::compile_source("when id(x):\n    return x\nend\n").expect("compile");
    let fc = prog.funcs.iter().find(|f| f.name == "id").expect("id");
    let ssa = lower_func(fc, &prog);
    assert_eq!(
        is_wasm_i64_eligible(&ssa),
        kreal::wasm_emit::is_wasm_i64_eligible(&ssa)
    );
    assert_eq!(
        is_native_i64_eligible(&ssa),
        kreal::wasm_emit::is_native_i64_eligible(&ssa)
    );
}

#[test]
fn ssa_folds_bool_and_float_constants_and_preserves_div_zero() {
    let src = r#"
when flags():
    a = true == true
    b = true != false
    if a and b:
        return 1
    end
    return 0
end
when fmath():
    x = 1.5 + 2.5
    y = x * 2.0
    z = y / 4.0
    return z - 0.5
end
when fdiv0():
    return 1.0 / 0.0
end
"#;
    let prog = kreal::compile_source(src).expect("compile");

    let f_flags = prog
        .funcs
        .iter()
        .find(|f| f.name == "flags")
        .expect("flags");
    let mut s_flags = lower_func(f_flags, &prog);
    let st_flags = optimize(&mut s_flags);
    verify_ssa(&s_flags).expect("verify flags");
    assert!(st_flags.folded >= 2, "{st_flags:?}");
    let got_flags = eval_ssa_pure(&s_flags, &[], 100).expect("eval flags");
    assert!(matches!(got_flags, Value::Int(1)));

    let f_math = prog
        .funcs
        .iter()
        .find(|f| f.name == "fmath")
        .expect("fmath");
    let mut s_math = lower_func(f_math, &prog);
    let st_math = optimize(&mut s_math);
    verify_ssa(&s_math).expect("verify fmath");
    assert!(st_math.folded >= 4, "{st_math:?}");
    assert!(!is_wasm_i64_eligible(&s_math));
    let got_math = eval_ssa_pure(&s_math, &[], 100).expect("eval fmath");
    match got_math {
        Value::Float(v) => assert!((v - 1.5).abs() < 1e-12, "got {v}"),
        other => panic!("expected float, got {other:?}"),
    }

    let f_div0 = prog
        .funcs
        .iter()
        .find(|f| f.name == "fdiv0")
        .expect("fdiv0");
    let mut s_div0 = lower_func(f_div0, &prog);
    let _ = optimize(&mut s_div0);
    verify_ssa(&s_div0).expect("verify fdiv0");
    assert!(eval_ssa_pure(&s_div0, &[], 50).is_err());
}

#[test]
fn ssa_cfg_reachability_preds_and_dead_branch_dce() {
    let src = r#"
when pick(x):
    if true:
        return x + 1
    else:
        print x
        return x + 2
    end
end
"#;
    let prog = kreal::compile_source(src).expect("compile");
    let fc = prog.funcs.iter().find(|f| f.name == "pick").expect("pick");
    let mut ssa = lower_func(fc, &prog);
    let stats = optimize(&mut ssa);
    verify_ssa(&ssa).expect("verify pick");
    assert!(stats.folded > 0 && stats.dce_eliminated > 0, "{stats:?}");

    let reach = reachable_blocks(&ssa);
    assert!(reach[ssa.entry_bb as usize]);
    assert!(
        reach.iter().any(|&r| !r),
        "expected unreachable else block: {reach:?}"
    );
    let preds = block_preds(&ssa);
    assert_eq!(preds.len(), ssa.blocks.len());
    for (idx, &is_reach) in reach.iter().enumerate() {
        if !is_reach {
            for &id in &ssa.blocks[idx].insts {
                assert_eq!(ssa.insts[id.0 as usize], SsaOp::Nop);
            }
        }
    }
    let got = eval_ssa_pure(&ssa, &[Value::Int(41)], 50).expect("eval pick");
    assert!(matches!(got, Value::Int(42)));
}

#[test]
fn ssa_lowering_stops_at_first_terminator_in_block() {
    let mut prog = Program::new();
    prog.consts.push(ConstVal::Int(7));
    prog.funcs.push(FuncCode {
        name: "early_ret".to_string(),
        params: Vec::new(),
        max_regs: 1,
        ic_count: 0,
        upvalues: Vec::new(),
        code: vec![
            abx(Op::LoadK, 0, 0),
            abc(Op::Return, 0, 0, 0),
            abc(Op::Print, 0, 0, 0),
        ]
        .into(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });
    let mut ssa = lower_func(&prog.funcs[0], &prog);
    verify_ssa(&ssa).expect("valid ssa");
    assert!(matches!(ssa.blocks[0].term, SsaTerm::Return(_)));
    assert!(
        ssa.blocks[0]
            .insts
            .iter()
            .all(|&id| !matches!(ssa.insts[id.0 as usize], SsaOp::Print(_))),
        "dead instruction after return must not enter bb0"
    );
    let _ = optimize(&mut ssa);
    assert!(!ssa.insts.iter().any(|op| matches!(op, SsaOp::Print(_))));
}

#[test]
fn verify_ssa_rejects_structural_invariant_violations() {
    let good = SsaFunc {
        name: "ok".to_string(),
        max_regs: 2,
        param_len: 1,
        entry_bb: 0,
        insts: vec![SsaOp::Param(0)],
        blocks: vec![SsaBlock {
            id: 0,
            insts: vec![SsaId(0)],
            term: SsaTerm::Return(SsaId(0)),
        }],
    };
    verify_ssa(&good).expect("baseline valid");

    let mut bad_bb = good.clone();
    bad_bb.blocks[0].id = 3;
    assert!(verify_ssa(&bad_bb).is_err());

    let mut dup_def = good.clone();
    dup_def.blocks[0].insts.push(SsaId(0));
    assert!(verify_ssa(&dup_def).is_err());

    let mut bad_param = good.clone();
    bad_param.insts[0] = SsaOp::Param(1);
    assert!(verify_ssa(&bad_param).is_err());

    let mut bad_local = good.clone();
    bad_local.insts[0] = SsaOp::LoadLocal(2);
    assert!(verify_ssa(&bad_local).is_err());

    let mut self_ref = good.clone();
    self_ref.insts[0] = SsaOp::Neg(SsaId(0));
    assert!(verify_ssa(&self_ref).is_err());

    let mut bad_self_call = good;
    bad_self_call.param_len = 2;
    bad_self_call.insts.push(SsaOp::ConstInt(1));
    bad_self_call.insts[0] = SsaOp::CallSelf1(SsaId(1));
    bad_self_call.blocks[0].insts.push(SsaId(1));
    assert!(verify_ssa(&bad_self_call).is_err());
}

#[test]
fn ssa_differential_eval_matches_vm_on_branches_and_loops() {
    let src = r#"
when abs_diff(a, b):
    if a >= b:
        return a - b
    end
    return b - a
end
when sum_even(n):
    i = 0
    s = 0
    while i < n:
        if i % 2 == 0:
            s += i
        end
        i += 1
    end
    return s
end
print abs_diff(12, 30)
print abs_diff(7, -2)
print sum_even(10)
"#;
    let prog = kreal::compile_source(src).expect("compile");
    let mut host = BufferHost::new();
    run_source(src, &mut host).expect("vm run");
    assert_eq!(host.output, "18\n9\n20\n");

    let abs_fc = prog
        .funcs
        .iter()
        .find(|f| f.name == "abs_diff")
        .expect("abs_diff");
    let mut abs_ssa = lower_func(abs_fc, &prog);
    let _ = optimize(&mut abs_ssa);
    verify_ssa(&abs_ssa).expect("verify abs_diff");
    for (a, b, want) in [(12, 30, 18), (7, -2, 9), (-5, -5, 0)] {
        let got = eval_ssa_pure(&abs_ssa, &[Value::Int(a), Value::Int(b)], 200).expect("eval");
        assert!(matches!(got, Value::Int(v) if v == want));
    }

    let sum_fc = prog
        .funcs
        .iter()
        .find(|f| f.name == "sum_even")
        .expect("sum_even");
    let mut sum_ssa = lower_func(sum_fc, &prog);
    let _ = optimize(&mut sum_ssa);
    verify_ssa(&sum_ssa).expect("verify sum_even");
    let got = eval_ssa_pure(&sum_ssa, &[Value::Int(10)], 2_000).expect("eval sum_even");
    assert!(matches!(got, Value::Int(20)));
}

#[test]
fn lir_spills_cleanly_when_more_than_ten_values_live() {
    let src = r#"
when wide(x):
    a0 = x + 1
    a1 = x + 2
    a2 = x + 3
    a3 = x + 4
    a4 = x + 5
    a5 = x + 6
    a6 = x + 7
    a7 = x + 8
    a8 = x + 9
    a9 = x + 10
    a10 = x + 11
    a11 = x + 12
    return a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9 + a10 + a11
end
"#;
    let prog = kreal::compile_source(src).expect("compile");
    let fc = prog.funcs.iter().find(|f| f.name == "wide").expect("wide");
    let mut ssa = lower_func(fc, &prog);
    let _ = optimize(&mut ssa);
    verify_ssa(&ssa).expect("verify wide");
    let lir = lower_to_lir(&ssa);
    assert_eq!(lir.stats.regs_used, LIR_NUM_REGS);
    assert!(lir.stats.spilled >= 2, "expected spills: {:?}", lir.stats);
    assert_eq!(lir.deopt_snapshots.len(), ssa.blocks.len());
}

#[test]
fn ownership_scans_defaults_models_and_summarizes() {
    let src = r#"
when outer(d1, d2, d3):
    when inner(a = d1):
        return a
    end
    lam = when(b = d2):
        return b
    end
    model Box:
        v = d3
    end
    arg = 10
    print len(arg)
    res = 42
    return res
end
"#;
    let rep = analyze_ownership(&parse_stmts(src));
    let vars = &rep[0].vars;
    let cls = |n: &str| vars.iter().find(|v| v.name == n).expect(n).class;
    assert_eq!(cls("d1"), OwnershipClass::Escaping);
    assert_eq!(cls("d2"), OwnershipClass::Escaping);
    assert_eq!(cls("d3"), OwnershipClass::Escaping);
    assert_eq!(cls("arg"), OwnershipClass::Borrowed);
    assert_eq!(cls("res"), OwnershipClass::Escaping);

    let sum = summarize_ownership(&rep);
    assert_eq!(sum.functions, 1);
    assert_eq!(sum.escaping, 4);
    assert_eq!(sum.borrowed, 1);
    assert!(sum.stack_local >= 1);
    assert_eq!(sum.move_candidates, 1);
}

#[test]
fn needs_rejects_lambda_param_shadowing_checked_fn() {
    let bad = concat!(
        "when g():\n",
        "    return 1\n",
        "end\n",
        "when f(xs) needs {}:\n",
        "    return xs.map(when(g): return g() end)\n",
        "end\n",
    );
    assert!(check_needs(bad).is_err());

    let ok = concat!(
        "when g(x) needs {}:\n",
        "    return x + 1\n",
        "end\n",
        "when f(xs) needs {}:\n",
        "    return xs.map(when(v): return g(v) end)\n",
        "end\n",
    );
    assert_eq!(check_needs(ok), Ok(()));
}

#[test]
fn verify_program_rejects_non_text_metadata_consts_and_bad_range_arity() {
    let mut base = Program::new();
    base.consts.push(ConstVal::Int(123));

    for bad_code in [
        vec![abc(Op::GetField, 0, 0, 0), 0],
        vec![abc(Op::CallMethod, 0, 0, 0), 0],
        vec![abx(Op::Import, 0, 0), 0],
        vec![abx(Op::ImportFile, 0, 0), 0],
        vec![abc(Op::EnterRange, 0, 0, 0), 0],
        vec![abc(Op::EnterRange, 0, 3, 0), 0],
    ] {
        let mut p = base.clone();
        p.funcs.push(FuncCode {
            name: "bad".to_string(),
            params: Vec::new(),
            max_regs: 5,
            ic_count: 1,
            upvalues: Vec::new(),
            code: bad_code.into(),
            spans: Vec::new(),
            call_metas: Vec::new(),
            model_metas: Vec::new(),
        });
        assert!(verify_program(&p).is_err());
    }
}

#[test]
fn lint_detects_dead_code_after_exhaustive_match() {
    let bad = concat!(
        "when f(x):\n",
        "    match x:\n",
        "        1 -> return 10\n",
        "        default -> return 20\n",
        "    end\n",
        "    print 99\n",
        "end\n",
    );
    let rep = kreal::lint::check(&parse_stmts(bad));
    assert!(
        rep.warnings.iter().any(|w| w.code == "dead-code"),
        "{rep:?}"
    );

    let ok = concat!(
        "when f(x):\n",
        "    match x:\n",
        "        1 -> return 10\n",
        "        default -> print 20\n",
        "    end\n",
        "    print 99\n",
        "end\n",
    );
    let ok_rep = kreal::lint::check(&parse_stmts(ok));
    assert!(ok_rep.warnings.is_empty(), "{ok_rep:?}");
}

#[test]
fn gec_and_cache_enforce_payload_plus_header_upper_bound() {
    let entry = StoreEntry {
        compiler_version: "0.4.0".to_string(),
        source_hash: "h".to_string(),
        iface_hash: "i".to_string(),
        body_hash: "b".to_string(),
        caps: 0,
        gec_bytes: vec![1, 2, 3],
    };
    let ok = encode_entry(&entry).expect("encode");
    assert_eq!(decode_entry(&ok, "h", "0.4.0").expect("decode"), entry);

    let too_big_cache = vec![0u8; 16 * 1024 * 1024 + 13];
    assert!(decode_entry(&too_big_cache, "h", "0.4.0").is_err());

    let prog = kreal::compile_source("print 1\n").expect("compile");
    let gec = encode_gec(&prog).expect("encode gec");
    assert!(decode_gec(&gec).is_ok());

    let too_big_gec = vec![0u8; 16 * 1024 * 1024 + 15];
    assert!(decode_gec(&too_big_gec).is_err());
}

#[test]
fn ownership_interprocedural_summaries_and_list_add() {
    use kreal::ownership::analyze_ownership_summaries;

    let src = r#"
when sink(x):
    box = []
    box.add(x)
end
when read_only(x):
    return len(x)
end
when caller(keep, fwd, named, sh):
    sink(fwd)
    sink(x: named)
    print read_only(keep)
    bag = []
    item = 42
    bag.add(item)
    return sh
end
"#;
    let stmts = parse_stmts(src);
    let sums = analyze_ownership_summaries(&stmts);
    assert_eq!(sums.get("sink"), Some(&vec![true]));
    assert_eq!(sums.get("read_only"), Some(&vec![false]));

    let rep = analyze_ownership(&stmts);
    let caller = rep.iter().find(|f| f.name == "caller").expect("caller");
    let cls = |n: &str| caller.vars.iter().find(|v| v.name == n).expect(n).class;
    assert_eq!(cls("fwd"), OwnershipClass::Escaping);
    assert_eq!(cls("named"), OwnershipClass::Escaping);
    assert_eq!(cls("keep"), OwnershipClass::Borrowed);
    assert_eq!(cls("item"), OwnershipClass::Escaping);
    assert!(
        caller
            .vars
            .iter()
            .find(|v| v.name == "bag")
            .expect("bag")
            .mutated
    );
}
