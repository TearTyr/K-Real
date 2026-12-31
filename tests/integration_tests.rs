use kreal::{BufferHost, check_source, disassemble_source, run_source};

fn exec(src: &str) -> Result<String, String> {
    let mut host = BufferHost::new();
    run_source(src, &mut host).map_err(|e| e.to_string())?;
    Ok(host.output)
}

#[test]
fn ticket_system_print_and_show() {
    let src = r#"
customers = []
next_ticket = 1

when issue_ticket(customer):
    ticket = {
        id: next_ticket,
        owner: customer,
        status: "open"
    }
    customers.add(ticket)
    next_ticket += 1

    print "Ticket #{ticket.id} issued to {customer}"
    show ticket
    return ticket
end

issue_ticket("Kai")
issue_ticket("Mira")
print len(customers)
"#;
    let out = exec(src).expect("ticket system should succeed");
    assert!(out.contains("Ticket #1 issued to Kai\n"));
    assert!(out.contains("Ticket #2 issued to Mira\n"));
    assert!(out.contains(
        "[0.000ms] [line:15] [depth:1] [map] {id: 1, owner: \"Kai\", status: \"open\"}\n"
    ));
    assert!(out.ends_with("2\n"));
}

#[test]
fn print_is_raw_while_show_is_diagnostic() {
    let src = r#"
print "hello"
show "hello"
"#;
    let out = exec(src).expect("print/show should succeed");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "hello");
    assert_eq!(lines[1], "[0.000ms] [line:3] [depth:0] [text] \"hello\"");
}

#[test]
fn strict_type_safety_rejects_implicit_coercion() {
    let err = exec(r#"x = 5 + "hi""#).expect_err("int + text must error");
    assert!(err.contains("Cannot apply '+' to int and text"));
}

#[test]
fn const_cannot_be_reassigned() {
    let err = exec(
        r#"
const MAX = 10
MAX = 20
"#,
    )
    .expect_err("const reassignment must fail");
    assert!(err.contains("Cannot reassign constant 'MAX'"));
}

#[test]
fn models_defaults_match_and_math() {
    let src = r#"
use math

model Ticket:
    id
    owner
    status = "open"
end

t = Ticket(id: 7, owner: "Kai")
t.status = "done"

match t.status:
    "open"  -> print "wait"
    "done"  -> print "ok"
    default -> print "other"
end

print math.sqrt(81)
print t.owner
"#;
    let out = exec(src).expect("models/match/math should succeed");
    assert_eq!(out, "ok\n9.0\nKai\n");
}

#[test]
fn fresh_default_list_per_function_call() {
    let src = r#"
when collect(val, items = []):
    items.add(val)
    return len(items)
end

print collect("a")
print collect("b")
"#;
    let out = exec(src).expect("default list should be fresh per call");
    assert_eq!(out, "1\n1\n");
}

#[test]
fn try_catch_and_break_inside_loops() {
    let src = r#"
try:
    x = 10 / 0
catch err:
    print "caught"
end

total = 0
for each n in range(1, 10):
    try:
        if n == 5:
            break
        end
        if n == 2:
            continue
        end
        total += n
    catch e:
        print e
    end
end
print total

r = 0
repeat 4 times:
    r += 1
end
print r
"#;
    let out = exec(src).expect("try/catch and loop controls should succeed");
    assert_eq!(out, "caught\n8\n4\n");
}

#[test]
fn recursion_limit_prevents_crash() {
    let err = exec(
        r#"
when boom():
    return boom()
end
boom()
"#,
    )
    .expect_err("infinite recursion must fail cleanly");
    assert!(err.contains("Maximum call depth"));
}

#[test]
fn invalid_inputs_return_errors_instead_of_panicking() {
    let bad_inputs = [
        "when (",
        "if true:",
        "\"unterminated",
        "\"empty {}\"",
        "break",
        "continue",
        "x = 1 @ 2",
        "a = [1, 2]\nprint a[9]",
    ];
    for input in bad_inputs {
        assert!(exec(input).is_err(), "expected error for: {input}");
    }
}

#[test]
fn check_and_disassemble_work() {
    let src = "x = 1 + 2\nprint x\n";
    assert!(check_source(src).is_ok());
    let dis = disassemble_source(src).expect("disassemble should work");
    assert!(dis.contains("Add"));
    assert!(dis.contains("Print"));
}

#[test]
fn smallest_int_with_minus_one_errors_instead_of_panicking() {
    for op in ["/", "%"] {
        let src = format!("x = -9223372036854775807 - 1\nprint x {op} -1\n");
        let err = exec(&src).expect_err("overflow must be reported");
        assert!(err.contains("Integer overflow"), "{err}");
    }
}

#[test]
fn top_level_loop_and_catch_names_are_visible_in_functions() {
    let src = r#"
n = 100
when peek():
    return n
end
for each n in [1, 2]:
    print peek()
end

when last_error():
    return err
end
try:
    assert false, "boom"
catch err:
    print last_error()
end
"#;
    let out = exec(src).expect("top-level names should be global");
    assert_eq!(out, "1\n2\n[line:14] boom\n");
}

#[test]
fn loop_variable_cannot_overwrite_a_constant() {
    let err = exec("const X = 1\nfor each X in [2]:\n    print X\nend\n")
        .expect_err("loop must not overwrite a constant");
    assert!(err.contains("Cannot reassign constant 'X'"));
}

#[test]
fn deeply_nested_source_errors_instead_of_crashing() {
    let n = 100_000;
    let sources = [
        format!("x = {}1{}", "(".repeat(n), ")".repeat(n)),
        format!("x = {}1{}", "[".repeat(n), "]".repeat(n)),
        format!("x = {}1", "-".repeat(n)),
        format!("x = {}true", "not ".repeat(n)),
        format!("x = 1{}", " ^ 1".repeat(n)),
        format!("x = 1{}", " + 1".repeat(n)),
        format!("x = a{}", "[0]".repeat(n)),
        format!("{}{}", "if true:\n".repeat(n), "end\n".repeat(n)),
        format!("match 1:\n{}print 1\nend", "1 -> match 1:\n".repeat(n)),
    ];
    for src in sources {
        assert!(check_source(&src).is_err());
    }
}

#[test]
fn reasonable_nesting_and_long_literals_still_work() {
    let nested = format!("x = {}1{}\n", "(".repeat(40), ")".repeat(40));
    assert!(check_source(&nested).is_ok());
    let long_list = format!("x = [{}]\n", "1, ".repeat(5_000));
    assert!(check_source(&long_list).is_ok());
}

#[test]
fn model_fields_keep_declaration_order_and_reject_duplicates() {
    let model = "model T:\n    id\n    owner\n    status = \"open\"\nend\n";
    let out = exec(&format!("{model}print T(owner: \"Kai\", id: 1)\n")).expect("should build");
    assert_eq!(out, "T(id: 1, owner: \"Kai\", status: \"open\")\n");
    let err = exec(&format!("{model}x = T(1, \"Kai\", id: 2)\n")).expect_err("duplicate field");
    assert!(err.contains("Duplicate argument 'id'"));
}

#[test]
fn v02_text_list_and_map_methods() {
    let src = r#"
s = "  hello,world,kreal  "
parts = s.trim().split(",")
print parts.join(" | ")
print s.trim().replace("world", "web")
print "kreal".starts_with("kr")
print "kreal".ends_with("al")
print "héllo".slice(0, 3)

nums = [3, 1, 2.5, 2]
nums.sort()
print nums
nums.reverse()
print nums.slice(1, 3)
print nums.remove(0)
nums.clear()
print len(nums)

m = { a: 1, b: 2 }
print m.values()
print m.get("missing", 99)
print m.remove("a")
print m.keys()
"#;
    let out = exec(src).expect("v0.2 stdlib methods should succeed");
    assert_eq!(
        out,
        "hello | world | kreal\nhello,web,kreal\ntrue\ntrue\nhél\n[1, 2, 2.5, 3]\n[2.5, 2]\n3\n0\n[1, 2]\n99\n1\n[\"b\"]\n"
    );
}

#[test]
fn v02_sort_rejects_mixed_types_and_nan() {
    let err = exec(r#"x = [1, "a"]; x.sort()"#).expect_err("mixed sort must fail");
    assert!(err.contains("all numbers or all text"));
    let err = exec("x = [1.0, (-1.0) ^ 0.5]; x.sort()").expect_err("NaN sort must fail");
    assert!(err.contains("NaN"));
}

#[test]
fn v02_math_floor_ceil_round_reject_non_finite() {
    for fn_name in ["floor", "ceil", "round"] {
        let src = format!("use math\nprint math.{fn_name}((-1.0) ^ 0.5)\n");
        let err = exec(&src).expect_err("NaN conversion must error");
        assert!(err.contains("out of int range"), "{err}");
    }
}

#[test]
fn v02_fs_works_when_allowed_and_errors_when_blocked() {
    let src = r#"
use sys.fs
fs.write("note.txt", "hello")
fs.append("note.txt", " kreal")
print fs.exists("note.txt")
print fs.read("note.txt")
print fs.list_dir(".")
"#;
    let mut host = BufferHost::new();
    run_source(src, &mut host).expect("fs should work on BufferHost");
    assert_eq!(host.output, "true\nhello kreal\n[\"note.txt\"]\n");

    let mut locked = BufferHost::new();
    locked.allow_fs = false;
    let err = run_source(src, &mut locked).expect_err("locked fs must fail");
    assert!(err.to_string().contains("--allow-fs"));
}

#[test]
fn v02_import_respects_const_and_dom_bridge() {
    let err = exec("const fs = 1\nuse sys.fs\n").expect_err("import must not overwrite const");
    assert!(err.contains("Cannot reassign constant 'fs'"));

    let src = r#"
use web.dom
dom.set_text("title", "K-Real Live")
print dom.get_text("title")
dom.clear("title")
print dom.get_text("title")
"#;
    let mut host = BufferHost::new();
    run_source(src, &mut host).expect("dom calls should succeed on BufferHost");
    assert_eq!(host.output, "K-Real Live\n\n");
    assert_eq!(host.dom_log.len(), 4);
}

#[test]
fn v02_input_and_replace_guards() {
    let mut host = BufferHost::new();
    host.inputs.push_back("Kai".to_string());
    run_source("name = input(\"> \")\nprint \"Hi {name}\"\n", &mut host)
        .expect("input should succeed");
    assert_eq!(host.output, "> Hi Kai\n");

    let err = exec(r#"print "abc".replace("", "x")"#).expect_err("empty replace must fail");
    assert!(err.contains("cannot be empty"));
}

#[test]
fn v02_repl_session_persists_state_and_recovers_from_errors() {
    let mut session = kreal::Session::new();
    let mut host = BufferHost::new();

    let v1 = session
        .eval_source("x = 10", &mut host)
        .expect("assign should work");
    assert_eq!(session.format_value(v1), "none");

    let v2 = session
        .eval_source("when add_x(n): return x + n end", &mut host)
        .expect("fn def should work");
    assert_eq!(session.format_value(v2), "none");

    assert!(session.eval_source("1 / 0", &mut host).is_err());
    assert!(session.eval_source("break", &mut host).is_err());

    let v3 = session
        .eval_source("add_x(5)", &mut host)
        .expect("state must survive runtime and compile errors");
    assert_eq!(session.format_value(v3), "15");
    assert!(session.user_vars().iter().any(|(k, _)| k == "x"));
}

#[test]
fn v02_fs_list_dir_respects_directory_boundary() {
    let mut host = BufferHost::new();
    host.files.insert("dir/a.txt".to_string(), "1".to_string());
    host.files
        .insert("dir_other/b.txt".to_string(), "2".to_string());
    let src = "use sys.fs\nprint fs.list_dir(\"dir\")\n";
    run_source(src, &mut host).expect("list_dir should succeed");
    assert_eq!(host.output, "[\"dir/a.txt\"]\n");
}

#[test]
fn v02_json_parse_stringify_and_guards() {
    let src = r#"
use json
data = json.parse("\{\"name\":\"Kai\",\"scores\":[1,2.5,true,null],\"emo\":\"\\uD83D\\uDE00\"\}")
print data.name
print data.scores[1]
print data.emo
print json.stringify({ a: 1, b: [true, none] })
"#;
    let out = exec(src).expect("json should work");
    assert_eq!(out, "Kai\n2.5\n\u{1F600}\n{\"a\":1,\"b\":[true,null]}\n");

    let deep = format!("{}{}", "[".repeat(80), "]".repeat(80));
    let src_deep = format!("use json\nprint json.parse(\"{deep}\")\n");
    let err = exec(&src_deep).expect_err("deep JSON must error");
    assert!(err.contains("nesting exceeds limit"));

    let err = exec("use json\na = []\na.add(a)\nprint json.stringify(a)\n")
        .expect_err("cycle must error");
    assert!(err.contains("circular"));

    let err = exec("use json\nprint json.stringify(10.0 ^ 400)\n").expect_err("inf must error");
    assert!(err.contains("NaN or Infinity"));
}

#[test]
fn v02_sys_args_time_and_gated_env() {
    let mut host = BufferHost::new();
    host.args = vec!["alpha".to_string(), "beta".to_string()];
    host.env.insert("APP_MODE".to_string(), "dev".to_string());
    let src = r#"
use sys
print sys.args()
print sys.env("APP_MODE")
print sys.env("UNSET_KEY")
print sys.time_ms()
"#;
    run_source(src, &mut host).expect("sys should work when allowed");
    assert_eq!(
        host.output,
        "[\"alpha\", \"beta\"]\ndev\nnone\n1700000000000.0\n"
    );

    let mut locked = BufferHost::new();
    locked.allow_env = false;
    let err = run_source("use sys\nprint sys.env(\"HOME\")\n", &mut locked)
        .expect_err("locked env must error");
    assert!(err.to_string().contains("--allow-env"));
}

#[test]
fn v02_random_determinism_and_math_extras() {
    let src = r#"
use random
use math
random.seed(123)
a = random.int(1, 100)
b = random.float()
random.seed(123)
print a == random.int(1, 100)
print b == random.float()
print math.E > 2.7
print math.sin(0)
print math.cos(0)
print math.clamp(12, 0, 10)
"#;
    let out = exec(src).expect("random and math extras should succeed");
    assert_eq!(out, "true\ntrue\ntrue\n0.0\n1.0\n10\n");
}

#[test]
fn v03_value_is_16_bytes_copy() {
    assert_eq!(std::mem::size_of::<kreal::value::Value>(), 16);
}

#[test]
fn v03_interner_deduplicates_and_caches_hash() {
    let mut intern = kreal::intern::Interner::new();
    let a = intern.intern("ticket", 1).expect("intern should work");
    let b = intern.intern("ticket", 1).expect("intern should work");
    let c = intern.intern("owner", 1).expect("intern should work");
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert_eq!(intern.hash_of(a), intern.hash_of(b));
    assert_eq!(intern.get(a), "ticket");
    assert_eq!(intern.lookup("missing"), None);
}

#[test]
fn v03_gc_collects_cyclic_lists_and_maps() {
    let src = r#"
repeat 25000 times:
    a = []
    a.add(a)
    m = { link: a }
    a.add(m)
end
print "done"
"#;
    let mut host = BufferHost::new();
    let (_, stats) = kreal::run_source_with_stats(src, &mut host).expect("gc loop should work");
    assert_eq!(host.output, "done\n");
    assert!(stats.collections > 0, "GC should have triggered: {stats:?}");
    assert!(
        stats.live_objects < 4096,
        "cyclic garbage leaked: {stats:?}"
    );
}

#[test]
fn v03_deep_runtime_nesting_and_cyclic_print_safe() {
    let src = r#"
a = []
repeat 50000 times:
    a = [a]
end
print a
c = []
c.add(c)
c.add(c)
print c
"#;
    let out = exec(src).expect("deep nesting and cyclic print must not crash");
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines[0].contains("..."));
    assert_eq!(lines[1], "[[...], [...]]");
}

#[test]
fn v03_cyclic_equality_terminates_cleanly() {
    let src = r#"
a = []
a.add(a)
b = []
b.add(b)
print a == a
print a == b
c = [1]
c.add(c)
print a == c
"#;
    // `a` and `b` have the same shape, so no comparison can tell them apart.
    let out = exec(src).expect("cyclic equality must terminate safely");
    assert_eq!(out, "true\ntrue\nfalse\n");
}

#[test]
fn v032_regcode_instruction_is_4_bytes() {
    use kreal::regcode::{Op, a_of, abc, abx, b_of, bx_of, c_of, op_of};
    let w = abc(Op::Add, 1, 2, 3);
    assert_eq!(std::mem::size_of_val(&w), 4);
    assert_eq!(op_of(w), Op::Add as u8);
    assert_eq!((a_of(w), b_of(w), c_of(w)), (1, 2, 3));
    let k = abx(Op::LoadK, 7, 513);
    assert_eq!(op_of(k), Op::LoadK as u8);
    assert_eq!((a_of(k), bx_of(k)), (7, 513));
}

#[test]
fn v032_gec_roundtrip_and_corruption_rejected() {
    let src = "x = 10\ny = 32\nprint x + y\n";
    let expected = exec(src).expect("source should run");
    let program = kreal::compile_source(src).expect("compile should succeed");
    let mut bytes = kreal::gec::encode_gec(&program).expect("gec encode should succeed");
    assert!(kreal::gec::is_gec_bytes(&bytes));

    let decoded = kreal::gec::decode_gec(&bytes).expect("gec decode should succeed");
    let mut host = BufferHost::new();
    kreal::run_program_with_fuel(decoded, &mut host, None, None).expect("gec run ok");
    assert_eq!(host.output, expected);

    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    assert!(kreal::gec::decode_gec(&bytes).is_err());

    bytes[0] = b'X';
    assert!(kreal::gec::decode_gec(&bytes).is_err());
}

#[test]
fn v032_verifier_rejects_bad_jumps_and_regs() {
    use kreal::regcode::{FuncCode, Op, Program, abc, abx};
    use kreal::verify::verify_program;

    let mut bad_op = Program::new();
    bad_op.funcs.push(FuncCode {
        name: "bad".to_string(),
        params: Vec::new(),
        max_regs: 2,
        ic_count: 0,
        upvalues: Vec::new(),
        code: vec![0xff].into(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });
    assert!(verify_program(&bad_op).is_err());

    let mut bad_jmp = Program::new();
    bad_jmp.funcs.push(FuncCode {
        name: "aux_jmp".to_string(),
        params: Vec::new(),
        max_regs: 2,
        ic_count: 0,
        upvalues: Vec::new(),
        code: vec![abc(Op::Jmp, 0, 0, 0), 1].into(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });
    assert!(verify_program(&bad_jmp).is_err());

    let mut bad_reg = Program::new();
    bad_reg.funcs.push(FuncCode {
        name: "oob_reg".to_string(),
        params: Vec::new(),
        max_regs: 2,
        ic_count: 0,
        upvalues: Vec::new(),
        code: vec![abc(Op::LoadNone, 9, 0, 0)].into(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });
    assert!(verify_program(&bad_reg).is_err());

    let mut bad_const = Program::new();
    bad_const.funcs.push(FuncCode {
        name: "oob_const".to_string(),
        params: Vec::new(),
        max_regs: 2,
        ic_count: 0,
        upvalues: Vec::new(),
        code: vec![abx(Op::LoadK, 0, 99)].into(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });
    assert!(verify_program(&bad_const).is_err());
}

#[test]
fn v032_fuel_budget_stops_infinite_loop() {
    let mut host = BufferHost::new();
    let err = kreal::run_source_with_fuel("while true:\nend\n", &mut host, Some(500))
        .expect_err("infinite loop must stop when fuel runs out");
    assert!(err.contains("Fuel budget exhausted"), "{err}");
}

#[test]
fn v032_rich_diagnostics_caret_backtrace_and_typo_hint() {
    let src = "when inner():\n    x = 1 / 0\nend\nwhen outer():\n    inner()\nend\nouter()\n";
    let mut host = BufferHost::new();
    let diag = kreal::run_source_with_fuel(src, &mut host, None)
        .expect_err("divide by zero must produce diagnostic");
    assert!(diag.contains("^"), "{diag}");
    assert!(diag.contains("in inner"), "{diag}");
    assert!(diag.contains("in outer"), "{diag}");
    assert!(diag.contains("in <script>"), "{diag}");

    let typo_src = "next_ticket = 1\nprint next_tiket\n";
    let mut host2 = BufferHost::new();
    let typo_err = kreal::run_source_with_fuel(typo_src, &mut host2, None)
        .expect_err("undefined typo must error");
    assert!(typo_err.contains("next_ticket"), "{typo_err}");
}

#[test]
fn errors_in_callbacks_name_every_function_on_the_way() {
    let src = "when inner(q):\n    return 10 / q\nend\nwhen outer(p):\n    return [1, 0].map(inner)\nend\n";
    let trace = "  in inner (line 2)\n  in outer (line 5)\n  in <script> (line ";
    for before in ["", "try:\n    [0].map(inner)\ncatch e:\n    print e\nend\n"] {
        let mut host = BufferHost::new();
        let source = format!("{src}{before}print [1].map(outer)\n");
        let err = kreal::run_source_with_fuel(&source, &mut host, None)
            .expect_err("dividing by zero must stop the program");
        assert!(err.contains(trace), "{err}");
        assert_eq!(err.matches("  in ").count(), 3, "{err}");
    }
}

#[test]
fn v032_seeded_fuzzer_1000_programs_never_panic() {
    fn next(s: &mut u64) -> usize {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        *s as usize
    }

    let frags = [
        "x = 1\n",
        "y = 2.5\n",
        "z = x + y\n",
        "s = \"hi {x}\"\n",
        "a = [1, 2, 3]\n",
        "a.add(x)\n",
        "m = { k: 1 }\n",
        "if x > 0:\n print x\nend\n",
        "while true:\n break\nend\n",
        "try:\n v = 1 / 0\ncatch e:\n print e\nend\n",
        "repeat 3 times:\n x += 1\nend\n",
        "when f(n):\n return n\nend\n",
        "f(1)\n",
        "1 % 0\n",
        "a[9]\n",
        "bad syntax (\n",
        "model M:\n id\nend\n",
    ];
    let mut seed = 0x1234_5678_9abc_def0_u64;
    for _ in 0..1000 {
        let len = 1 + (next(&mut seed) % 6);
        let mut src = String::new();
        for _ in 0..len {
            src.push_str(frags[next(&mut seed) % frags.len()]);
        }
        let mut host = BufferHost::new();
        let _ = kreal::run_source_with_fuel(&src, &mut host, Some(200));
    }
}

#[test]
fn v033_shapes_and_inline_caches_work_with_dict_fallback() {
    let src = r#"
tickets = []
i = 0
while i < 50:
    t = { id: i, owner: "Kai", status: "open" }
    t.status = "done"
    tickets.add(t)
    i += 1
end
print tickets[49].id
print tickets[49].status

big = {}
big.k0 = 0; big.k1 = 1; big.k2 = 2; big.k3 = 3
big.k4 = 4; big.k5 = 5; big.k6 = 6; big.k7 = 7
big.k8 = 8; big.k9 = 9; big.k10 = 10; big.k11 = 11
big.k12 = 12; big.k13 = 13; big.k14 = 14; big.k15 = 15
big.k16 = 16; big.k17 = 17
print len(big)
print big.k17

s = { a: 1, b: 2 }
s.remove("a")
print s == { b: 2 }
"#;
    let out = exec(src).expect("shapes, ICs, and dict fallback should work");
    assert_eq!(out, "49\ndone\n18\n17\ntrue\n");
}

#[test]
fn v033_model_methods_and_self() {
    let src = r##"
model Ticket:
    id
    owner
    status = "open"

    when close():
        self.status = "done"
    end

    when label(prefix = "#"):
        return "{prefix}{self.id}:{self.owner}:{self.status}"
    end
end

t = Ticket(id: 7, owner: "Kai")
t.close()
print t.label()
print t.label("@")
"##;
    let out = exec(src).expect("model methods should work");
    assert_eq!(out, "#7:Kai:done\n@7:Kai:done\n");

    let bad = "when outer():\n x = 1\n model M:\n when f(): return x end\n end\nend\n";
    let err = exec(bad).expect_err("model method capturing local must fail cleanly");
    assert!(err.contains("cannot capture"), "{err}");
}

#[test]
fn v033_closures_upvalues_and_list_higher_order() {
    let src = r#"
when make_counter(start):
    n = start
    return when():
        n += 1
        return n
    end
end

c1 = make_counter(10)
c2 = make_counter(100)
print c1()
print c1()
print c2()

when pair(init):
    v = init
    inc = when(d): v += d end
    get = when(): return v end
    return [inc, get]
end
p = pair(5)
p[0](3)
print p[1]()

when nest(a):
    return when(b):
        return when(c):
            return a + b + c
        end
    end
end
print nest(1)(2)(3)

nums = [1, 2, 3, 4]
res = nums.filter(when(x): return x % 2 == 0 end).map(when(x): return x * 10 end)
print res
"#;
    let out = exec(src).expect("closures and higher-order list methods should work");
    assert_eq!(out, "11\n12\n101\n8\n6\n[20, 40]\n");
}

#[test]
fn v033_multi_file_imports_cache_and_cycle_detection() {
    let mut host = BufferHost::new();
    host.modules.insert(
        "sub/math_extra.kv".to_string(),
        "const FACTOR = 3\nwhen triple(x): return x * FACTOR end\n".to_string(),
    );
    host.modules.insert(
        "helpers.kv".to_string(),
        concat!(
            "use \"./sub/math_extra.kv\"\n",
            "init_count = 0\n",
            "init_count += 1\n",
            "when run(v): return math_extra.triple(v) end\n",
        )
        .to_string(),
    );
    let src = r#"
use "./helpers.kv" as h1
use "./helpers.kv" as h2
print h1.run(4)
print h1.init_count == h2.init_count
"#;
    run_source(src, &mut host).expect("multi-file imports should work");
    assert_eq!(host.output, "12\ntrue\n");

    let mut cyc = BufferHost::new();
    cyc.modules
        .insert("a.kv".to_string(), "use \"./b.kv\"\n".to_string());
    cyc.modules
        .insert("b.kv".to_string(), "use \"./a.kv\"\n".to_string());
    let err = run_source("use \"./a.kv\"\n", &mut cyc).expect_err("cycle must fail");
    assert!(
        err.to_string().contains("Circular import detected"),
        "{err}"
    );
}

#[test]
fn v033_builtin_test_runner_and_dom_on_click() {
    let src = r#"
when add(a, b):
    return a + b
end
test "adds ints":
    assert add(2, 3) == 5
end
test "fails cleanly":
    assert false, "boom"
end
print "main ok"
"#;
    let run_out = exec(src).expect("run mode should skip test blocks");
    assert_eq!(run_out, "main ok\n");

    let mut thost = BufferHost::new();
    let report = kreal::run_tests_source(src, &mut thost, None).expect("test runner ok");
    assert_eq!(report.passed, 1);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].0, "fails cleanly");

    let mut session = kreal::Session::new();
    let mut whost = BufferHost::new();
    let click_src = r#"
use web.dom
clicks = 0
dom.on_click("btn", when():
    clicks += 1
    dom.set_text("lbl", "clicks={clicks}")
end)
"#;
    session
        .eval_source(click_src, &mut whost)
        .expect("dom.on_click setup ok");
    assert!(
        session
            .trigger_dom_event("btn", &mut whost)
            .expect("click 1")
    );
    assert!(
        session
            .trigger_dom_event("btn", &mut whost)
            .expect("click 2")
    );
    assert_eq!(
        whost.dom_text.get("lbl").map(String::as_str),
        Some("clicks=2")
    );
}

#[test]
fn v033_immediate_ops_preserve_overflow_and_float_semantics() {
    let out = exec("print 1.5 + 2\nprint 10 - 3\n").expect("mixed immediate math ok");
    assert_eq!(out, "3.5\n7\n");
    let err = exec("print 9223372036854775807 + 1\n").expect_err("overflow must error");
    assert!(err.contains("Integer overflow"), "{err}");
    let cmp_err = exec("print \"a\" < 5\n").expect_err("cmp mismatch must error");
    assert!(cmp_err.contains("Cannot compare"), "{cmp_err}");
}

#[test]
fn local_operands_and_logic_keep_evaluation_order() {
    let src = r#"
when run():
    x = true
    x = false or x
    print x
    n = 1
    when bump():
        n = 100
        return 0
    end
    print n + bump()
    a = 7
    b = 2
    a = b - a
    print a
end
run()
"#;
    assert_eq!(exec(src).expect("runs"), "true\n1\n-5\n");
}

#[test]
fn list_add_repeat_and_text_equality_fast_paths() {
    let src = r#"
items = []
repeat 3 times:
    items.add("a")
end
print len(items)
print items[0] == "a"
print items[0] == "b"
"#;
    assert_eq!(exec(src).expect("runs"), "3\ntrue\nfalse\n");
}

#[test]
fn method_fast_paths_loops_and_modulo() {
    let src = r#"
use math

model Counter:
    n = 0
    when bump(by):
        self.n += by
        return self.n
    end
end

when run():
    c = Counter()
    m = { a: 1 }
    total = 0
    for each i in range(10):
        total += i % 3
    end
    print total
    print c.bump(2)
    print c.bump(3)
    print m.get("a")
    print m.get("zz", 9)
    print m.has("a")
    print m.has("zz")
    print math.floor(2.5)
    print -7 % 3
end
run()
"#;
    assert_eq!(
        exec(src).expect("runs"),
        "9\n2\n5\n1\n9\ntrue\nfalse\n2\n-1\n"
    );
}

#[test]
fn lazy_range_loops_and_replaced_range() {
    let src = r#"
when run():
    total = 0
    for each i in range(2, 6):
        for each j in range(i):
            if j == 3:
                break
            end
            total += 1
        end
    end
    print total
    for each i in range(0):
        print "never"
    end
    n = -12
    print "n={n}"
    print "abc".contains("b")
end
run()

when range(n):
    return [n, n]
end
for each v in range(7):
    print v
end
"#;
    assert_eq!(exec(src).expect("runs"), "11\nn=-12\ntrue\n7\n7\n");
}

#[test]
fn fused_compare_and_branch_keeps_both_paths_and_the_bool() {
    let src = r#"
when pick(n):
    small = n < 3
    if n < 3:
        return "low {small}"
    end
    if n >= 10:
        return "high {small}"
    end
    return "mid {small}"
end
print pick(1)
print pick(5)
print pick(12)
print pick(2.5)
i = 0
while i < 3:
    i += 1
end
print i
"#;
    let mut host = kreal::BufferHost::new();
    kreal::run_source(src, &mut host).expect("should run");
    assert_eq!(
        host.output,
        "low true\nmid false\nhigh false\nlow true\n3\n"
    );
}

#[test]
fn inline_float_arithmetic_matches_mixed_int_rules() {
    let src = "a = 7\nb = 2.0\nprint a + b\nprint a - b\nprint a * b\nprint a / b\nprint a < b\nprint b < a\nprint a / 2\n";
    let mut host = kreal::BufferHost::new();
    kreal::run_source(src, &mut host).expect("should run");
    assert_eq!(host.output, "9.0\n5.0\n14.0\n3.5\nfalse\ntrue\n3.5\n");
    let mut host = kreal::BufferHost::new();
    assert!(kreal::run_source("print 1.0 / 0.0\n", &mut host).is_err());
}

fn run_out(src: &str) -> Result<String, String> {
    let mut host = kreal::BufferHost::new();
    host.allow_fs = true;
    kreal::run_source(src, &mut host).map_err(|e| e.to_string())?;
    Ok(host.output)
}

#[test]
fn text_indexing_handles_long_ascii_and_unicode() {
    let src = r#"
a = "abcdefghij"
while len(a) < 200:
    a = a + a
end
u = "héllo✓" + a
print a[0] + a[-1] + a.slice(1, 4)
print u[1] + u[5] + u[6] + u[-1]
print "{len(u)} {u.len()}"
print u.slice(4, 8)
"#;
    assert_eq!(
        run_out(src).expect("should run"),
        "ajbcd\né✓aj\n326 326\no✓ab\n"
    );
}

#[test]
fn text_index_cache_survives_garbage_collection() {
    let src = r#"
base = "é"
while len(base) < 100:
    base = base + base
end
i = 0
while i < 3000:
    t = base + text(i)
    assert t[len(base)] == text(i)[0], "stale index"
    i += 1
end
print "ok"
"#;
    assert_eq!(run_out(src).expect("should run"), "ok\n");
}

#[test]
fn recursion_is_deep_but_still_bounded() {
    let down =
        "when d(n):\n    if n == 0:\n        return 0\n    end\n    return d(n - 1) + 1\nend\n";
    assert_eq!(
        run_out(&format!("{down}print d(9000)\n")).expect("ok"),
        "9000\n"
    );
    let err = run_out(&format!("{down}print d(20000)\n")).expect_err("limit");
    assert!(err.contains("Maximum call depth"), "{err}");
}

#[test]
fn nested_callbacks_stop_with_an_error_not_a_crash() {
    let src = "when f(x):\n    return [x].map(f)\nend\nprint f(1)\n";
    let err = run_out(src).expect_err("limit");
    assert!(err.contains("Maximum callback depth"), "{err}");
}

#[test]
fn bit_operations_and_byte_files() {
    let src = r#"
use bit
use sys.fs
print bit.band(12, 10)
print bit.bor(12, 10)
print bit.bxor(12, 10)
print bit.shl(1, 8)
print bit.shr(-1, 60)
print bit.float_from_bits(bit.float_bits(2.5))
print "A".code()
print bit.chr(10003)
print "é".bytes()
fs.write_bytes("o.bin", [75, 82, 76, 3, 0, 255])
print fs.read_bytes("o.bin")
"#;
    assert_eq!(
        run_out(src).expect("should run"),
        "8\n14\n6\n256\n15\n2.5\n65\n✓\n[195, 169]\n[75, 82, 76, 3, 0, 255]\n"
    );
    assert!(run_out("use sys.fs\nfs.write_bytes(\"o\", [256])\n").is_err());
    assert!(run_out("use bit\nprint bit.shl(1, 64)\n").is_err());
}

#[test]
fn text_method_with_aliased_self_argument() {
    let src = r#"
s = "abc" + "def"
print s.replace(s, "ok")
print s.split(s)
"#;
    assert_eq!(run_out(src).expect("should run"), "ok\n[\"\", \"\"]\n");
}

// `for each` walks the list as it was when the loop started. These tests pin that
// down so a faster iterator cannot change what programs print.
#[test]
fn for_each_list_ignores_every_mutation_made_by_the_body() {
    let src = r##"
use math
for each op in ["add", "pop", "set", "clear", "remove", "reverse", "sort"]:
    xs = [3, 1, 2]
    seen = []
    for each x in xs:
        seen.add(x)
        if op == "add":
            xs.add(9)
        elseif op == "pop" and len(xs) > 0:
            xs.pop()
        elseif op == "set":
            xs[2] = 100
        elseif op == "clear":
            xs.clear()
        elseif op == "remove" and len(xs) > 0:
            xs.remove(0)
        elseif op == "reverse":
            xs.reverse()
        elseif op == "sort":
            xs.sort()
        end
    end
    print "{op} {seen} {xs}"
end
"##;
    assert_eq!(
        run_out(src).expect("should run"),
        "add [3, 1, 2] [3, 1, 2, 9, 9, 9]\n\
         pop [3, 1, 2] []\n\
         set [3, 1, 2] [3, 1, 100]\n\
         clear [3, 1, 2] []\n\
         remove [3, 1, 2] []\n\
         reverse [3, 1, 2] [2, 1, 3]\n\
         sort [3, 1, 2] [1, 2, 3]\n"
    );
}

#[test]
fn for_each_snapshot_survives_gc_nesting_break_and_errors() {
    let src = r##"
xs = []
for each i in range(50):
    xs.add({ id: i, tag: "item #{i}" })
end
total = 0
for each a in xs:
    xs.clear()
    for each j in range(2000):
        junk = { n: j, s: "junk #{j}" }
    end
    total += a.id
end
print total

ys = [1, 2, 3]
count = 0
for each a in ys:
    for each b in ys:
        ys.add(0)
        count += 1
        if b == 2:
            break
        end
    end
end
print "{count} {len(ys)}"

when boom(list):
    for each v in list:
        list.add(v)
        assert v < 2, "stop"
    end
end
zs = [1, 2, 3]
try:
    boom(zs)
catch err:
    print "caught"
end
print zs
"##;
    assert_eq!(
        run_out(src).expect("should run"),
        "1225\n6 9\ncaught\n[1, 2, 3, 1, 2]\n"
    );
}

#[test]
fn float_comparisons_branch_the_same_as_their_values() {
    let src = r##"
nan = num("nan")
for each v in [0.5, 1.0, 1.5, nan]:
    hits = ""
    if v < 1.0:
        hits = hits + "lt "
    end
    if v > 1.0:
        hits = hits + "gt "
    end
    if v <= 1.0:
        hits = hits + "le "
    end
    if v >= 1.0:
        hits = hits + "ge "
    end
    print "{v < 1.0} {v >= 1.0} {hits}"
end
i = 0.0
while i < 3.0:
    i += 1.0
end
print i
"##;
    let out = run_out(src).expect("should run");
    assert_eq!(out.lines().count(), 5, "{out}");
    assert!(out.starts_with("true false lt le \n"), "{out}");
}

// These hold values that are reachable only through VM-internal roots while more
// objects are allocated. Run with `--features gc-stress` to make them bite.
#[test]
fn gc_keeps_temporaries_alive_across_callbacks_and_closures() {
    let src = r##"
when make():
    xs = []
    for each i in range(30):
        xs.add({ id: i, name: "n{i}" })
    end
    return xs
end
when wrap(x):
    junk = { a: [x.name, "junk {x.id}"] }
    return { id: x.id, label: "label {x.name}" }
end
when even(x):
    junk = ["junk {x.id}"]
    return x.id % 2 == 0
end
mapped = make().map(wrap)
kept = make().map(wrap).filter(even)
print mapped[29].label
print "{len(kept)} {kept[3].label}"

when counter():
    seen = ["start"]
    when add(v):
        seen.add("v{v}")
        return seen
    end
    return add
end
add = counter()
for each i in range(30):
    junk = { s: "junk {i}" }
    add(i)
end
print len(add(30))
"##;
    assert_eq!(
        run_out(src).expect("should run"),
        "label n29\n15 label n6\n32\n"
    );
}

// The first closure dies while its captured local is still live. A second closure
// must then find the same, still valid, upvalue cell.
#[test]
fn gc_keeps_open_upvalues_after_their_closure_dies() {
    let src = r##"
when f():
    n = 1
    when first():
        return n
    end
    first = 0
    for each i in range(50):
        junk = { s: "junk {i}" }
    end
    when second():
        return n
    end
    n = 2
    return second()
end
print f()
"##;
    assert_eq!(run_out(src).expect("should run"), "2\n");
}

// The VM combines common instruction pairs (`src/fuse.rs`). Each case below takes
// the combined path first, then hits something it must hand back.
#[test]
fn combined_instructions_fall_back_without_changing_results() {
    let src = r##"
when mixed():
    out = []
    for each x in [7, -7, 2.5]:
        out.add("{x % 3} {x * 3} {x + 3} {x == 7} {x < 3}")
    end
    return out
end
for each row in mixed():
    print row
end
i = 0
total = 0
while i < 3:
    total += i
    i += 1
end
i = 0.5
i += 1
print "{total} {i}"
"##;
    assert_eq!(
        run_out(src).expect("should run"),
        "1 21 10 true false\n-1 -21 -4 false true\n2.5 7.5 5.5 false true\n3 1.5\n"
    );
}

#[test]
fn combined_instructions_keep_errors_and_lines() {
    for (src, line, needle) in [
        (
            "const K = 1\ni = 0\nwhile i < 3:\n    i += 1\nend\nK += 1\n",
            6,
            "K",
        ),
        ("x = 9223372036854775807\ny = 1\nx += 1\n", 3, "overflow"),
        ("a = 1\nc = a + nothing\nnothing = 2\n", 2, "nothing"),
        ("a = 5\nb = a % 0\n", 2, "zero"),
    ] {
        let err = run_out(src).expect_err(src);
        assert!(err.contains(&format!("line {line}")), "{src}: {err}");
        assert!(err.contains(needle), "{src}: {err}");
    }
}

#[test]
fn gc_redefined_model_invalidates_field_ic() {
    let src = r#"
when read_second(o):
    return o.b
end
when run():
    i = 0
    total = 0
    while i < 200:
        model Pair:
            a
            b
        end
        p = Pair(a: 1, b: i)
        total += read_second(p)
        Pair = 0
        p = 0
        model Shifted:
            b
            a
        end
        s = Shifted(b: i + 1, a: 99)
        total += read_second(s)
        Shifted = 0
        s = 0
        i += 1
    end
    return total
end
print run()
"#;
    assert_eq!(run_out(src).expect("should run"), "40000\n");
}

#[test]
fn verifier_rejects_mismatched_spans_and_oversized_tables() {
    use kreal::regcode::{CallMeta, DebugSpan, FuncCode, Op, Program, abc};
    use kreal::verify::verify_program;

    let mut bad_spans = Program::new();
    bad_spans.funcs.push(FuncCode {
        name: "spans".to_string(),
        params: Vec::new(),
        max_regs: 1,
        ic_count: 0,
        upvalues: Vec::new(),
        code: vec![abc(Op::LoadNone, 0, 0, 0), abc(Op::Return, 0, 0, 0)].into(),
        spans: vec![DebugSpan { line: 1, col: 1 }],
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });
    assert!(verify_program(&bad_spans).is_err());

    let mut bad_args = Program::new();
    bad_args.funcs.push(FuncCode {
        name: "args".to_string(),
        params: Vec::new(),
        max_regs: 1,
        ic_count: 0,
        upvalues: Vec::new(),
        code: vec![abc(Op::LoadNone, 0, 0, 0), abc(Op::Return, 0, 0, 0)].into(),
        spans: Vec::new(),
        call_metas: vec![CallMeta {
            arg_names: vec![None; 256],
        }],
        model_metas: Vec::new(),
    });
    assert!(verify_program(&bad_args).is_err());
}

// The compiler never gives both operands the constant's register, but a verified
// `.gec` may. The combined opcode must still see the constant on both sides.
#[test]
fn combined_instruction_reads_operands_after_loading_the_constant() {
    use kreal::regcode::{ConstVal, FuncCode, Op, Program, abc, abx};

    let mut program = Program::new();
    program.consts = vec![ConstVal::Int(5), ConstVal::Int(1)];
    program.funcs.push(FuncCode {
        name: "same_register".to_string(),
        params: Vec::new(),
        max_regs: 2,
        ic_count: 0,
        upvalues: Vec::new(),
        code: vec![
            abx(Op::LoadK, 0, 0),
            abx(Op::LoadK, 0, 1),
            abc(Op::Add, 1, 0, 0),
            abc(Op::Return, 1, 0, 0),
        ]
        .into(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });
    kreal::verify::verify_program(&program).expect("valid bytecode");
    let mut host = kreal::BufferHost::new();
    let value = kreal::vm::Vm::new(program)
        .run_func(0, &mut host)
        .expect("should run");
    assert!(
        matches!(value, kreal::value::Value::Int(2)),
        "got {value:?}"
    );
}

#[test]
fn phase1_store_sha256_hashes_caps_and_json() {
    use kreal::store::{
        CAP_CLOCK, CAP_DOM, CAP_ENV, CAP_FS, CAP_IO, CAP_RAND, analyze_source, error_json,
        sha256_hex, summary_json,
    };

    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );

    let a = analyze_source("when add(x, y):\n    return x + y\nend\n").expect("analyze a");
    let b = analyze_source("when add(x, y):\n    return y + x\nend\n").expect("analyze b");
    let c = analyze_source("when add(x, y = 0):\n    return x + y\nend\n").expect("analyze c");
    assert_eq!(a.iface_hash, b.iface_hash);
    assert_ne!(a.body_hash, b.body_hash);
    assert_ne!(a.iface_hash, c.iface_hash);
    assert_eq!(a.caps.0, 0);

    let src = r#"
use sys
use sys.fs
use random
use web.dom
when run_all(p):
    t = sys.time_ms()
    e = sys.env("HOME")
    r = random.int(1, 3)
    dom.set_text("id", "ok")
    return fs.read(p) + input("> ")
end
when shadowed(input):
    fs = { read: when(): return 1 end }
    return input + fs.read()
end
"#;
    let s = analyze_source(src).expect("analyze caps");
    assert_eq!(
        s.caps.0,
        CAP_FS | CAP_ENV | CAP_CLOCK | CAP_RAND | CAP_IO | CAP_DOM
    );
    let sh = s
        .symbols
        .iter()
        .find(|sym| sym.name == "shadowed")
        .expect("shadowed fn");
    assert_eq!(sh.caps.0, 0);

    let unimported = analyze_source("print fs.read(\"x\")\n").expect("unimported");
    assert_eq!(unimported.caps.0, 0);

    let json = summary_json(&s, Some("app.kv")).expect("summary json");
    let err_j =
        error_json(&kreal::error::KError::parse("bad", 2, 4), Some("app.kv")).expect("error json");
    let mut arena = kreal::arena::Arena::new();
    let mut intern = kreal::intern::Interner::new();
    let mut shapes = kreal::shape::ShapeTable::new();
    assert!(kreal::json::parse_json(&json, &mut arena, &mut intern, &mut shapes, 0).is_ok());
    assert!(kreal::json::parse_json(&err_j, &mut arena, &mut intern, &mut shapes, 0).is_ok());
    assert!(json.starts_with("{\"body_hash\":"));
    assert!(err_j.contains("\"ok\":false"));
}

#[test]
fn batch1_crc32_const_index_json_concat_and_verify() {
    use kreal::gec::crc32;
    use kreal::json::push_json_string;
    use kreal::regcode::{ConstVal, FuncCode, Op, Program, abc};
    use kreal::verify::verify_funcs_from;

    assert_eq!(crc32(b"123456789"), 0xcbf4_3926);

    let mut prog = Program::new();
    let p0 = prog.add_const(ConstVal::Float(0.0)).expect("0.0");
    let pn0 = prog.add_const(ConstVal::Float(-0.0)).expect("-0.0");
    assert_eq!(p0, pn0);
    let n1 = prog.add_const(ConstVal::Float(f64::NAN)).expect("nan1");
    let n2 = prog.add_const(ConstVal::Float(f64::NAN)).expect("nan2");
    assert_ne!(n1, n2);
    let t1 = prog.add_const(ConstVal::Text("hi".into())).expect("t1");
    let t2 = prog.add_const(ConstVal::Text("hi".into())).expect("t2");
    assert_eq!(t1, t2);
    prog.truncate_consts(1);
    assert_eq!(prog.consts.len(), 1);
    prog.consts = vec![ConstVal::Int(42)];
    let i_dup = prog.add_const(ConstVal::Int(42)).expect("rebuild dedup");
    assert_eq!(i_dup, 0);

    let mut jout = String::new();
    push_json_string(&mut jout, "a\"b\\c\n\x07é✓", 0).expect("json escape");
    assert_eq!(jout, "\"a\\\"b\\\\c\\n\\u0007é✓\"");

    let concat_src = r#"
a = "hello"
b = " world"
c = a + b
d = "x"
while len(d) < 35:
    d = d + "y"
end
xs = [10, 20]
print "{c}|{len(d)}|{xs.pop()}|{xs.pop()}"
"#;
    assert_eq!(
        exec(concat_src).expect("concat and pop"),
        "hello world|35|20|10\n"
    );
    assert!(exec("xs = []\nxs.pop()\n").is_err());

    let mut vprog = Program::new();
    vprog.consts.push(ConstVal::Fn(9));
    vprog.funcs.push(FuncCode {
        name: "ok".to_string(),
        params: Vec::new(),
        max_regs: 1,
        ic_count: 0,
        upvalues: Vec::new(),
        code: vec![abc(Op::LoadNone, 0, 0, 0), abc(Op::Return, 0, 0, 0)].into(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });
    assert!(verify_funcs_from(&vprog, 1).is_err());
}

#[test]
fn phase3_ssa_fold_gvn_dce_and_diff_eval_match_vm() {
    use kreal::ssa::{dump_ir, eval_ssa_pure, lower_func, optimize, verify_ssa};
    use kreal::value::Value;

    let src = r#"
when calc(x):
    a = 2 + 3 * 4
    b = x + a
    c = a + x
    dead = 99 * 100
    if true:
        return b + c
    else:
        return dead
    end
end
when sum_to(n):
    i = 0
    s = 0
    while i < n:
        s += i
        i += 1
    end
    return s
end
print calc(5)
print sum_to(10)
"#;
    let prog = kreal::compile_source(src).expect("compile");
    let ir = dump_ir(&prog, true);
    assert!(ir.contains("fn calc"), "{ir}");
    assert!(ir.contains("fn sum_to"), "{ir}");

    let calc_fn = prog
        .funcs
        .iter()
        .find(|f| f.name == "calc")
        .expect("calc fn");
    let calc_raw = lower_func(calc_fn, &prog);
    verify_ssa(&calc_raw).expect("verify raw calc");
    let mut calc_opt = calc_raw.clone();
    let stats = optimize(&mut calc_opt);
    verify_ssa(&calc_opt).expect("verify opt calc");
    assert!(stats.folded > 0, "expected constant folding: {stats:?}");
    assert!(stats.gvn_eliminated > 0, "expected GVN CSE: {stats:?}");
    assert!(stats.dce_eliminated > 0, "expected DCE: {stats:?}");

    for x in [-10_i64, 0, 5, 42] {
        let r_raw = eval_ssa_pure(&calc_raw, &[Value::Int(x)], 500).expect("raw eval");
        let r_opt = eval_ssa_pure(&calc_opt, &[Value::Int(x)], 500).expect("opt eval");
        match (r_raw, r_opt) {
            (Value::Int(a), Value::Int(b)) => {
                assert_eq!(a, (x + 14) * 2);
                assert_eq!(a, b);
            }
            other => panic!("unexpected SSA result: {other:?}"),
        }
    }

    let sum_fn = prog
        .funcs
        .iter()
        .find(|f| f.name == "sum_to")
        .expect("sum_to fn");
    let mut sum_ssa = lower_func(sum_fn, &prog);
    verify_ssa(&sum_ssa).expect("verify raw sum_to");
    let _ = optimize(&mut sum_ssa);
    verify_ssa(&sum_ssa).expect("verify opt sum_to");
    let s10 = eval_ssa_pure(&sum_ssa, &[Value::Int(10)], 500).expect("sum_to(10)");
    assert!(matches!(s10, Value::Int(45)));
    assert_eq!(exec(src).expect("vm run"), "38\n45\n");

    let ov_src = "when boom(x): return x + 1 end\n";
    let ov_prog = kreal::compile_source(ov_src).expect("compile ov");
    let ov_ssa = lower_func(&ov_prog.funcs[1], &ov_prog);
    assert!(eval_ssa_pure(&ov_ssa, &[Value::Int(i64::MAX)], 50).is_err());
}

#[test]
fn phase1_testkit_overlay_replay_and_ddmin_shrink() {
    use kreal::testkit::{
        Budget, OverlayHost, TapeRng, parse_replay_token, record_replay_token, shrink_tape,
    };

    let mut host = OverlayHost::new().with_budget(Budget {
        max_fuel: 1000,
        max_output_bytes: 5,
        max_dom_ops: 2,
    });
    assert!(kreal::run_source("use sys.fs\nprint fs.exists(\"a\")\n", &mut host).is_err());
    kreal::run_source("print \"abcdefghij\"\n", &mut host).expect("print capped");
    assert_eq!(host.output, "abcde");
    assert!(host.truncated);

    let mut rng1 = TapeRng::new(77);
    let mut rng2 = TapeRng::new(77);
    let a = [rng1.next_u64(), rng1.next_range(10), rng1.next_u64()];
    let b = [rng2.next_u64(), rng2.next_range(10), rng2.next_u64()];
    assert_eq!(a, b);
    let tok = record_replay_token(77, &rng1.tape);
    let (seed, tape) = parse_replay_token(&tok).expect("parse token");
    assert_eq!((seed, tape), (77, rng1.tape));
    assert!(parse_replay_token("bad-token").is_err());

    let big: Vec<u64> = (0..32).collect();
    let shrunk = shrink_tape(&big, |xs| xs.contains(&7) && xs.contains(&23));
    assert_eq!(shrunk, vec![7, 23]);
}

#[test]
fn phase2_zero_copy_json_parser_edge_cases() {
    let src = r#"
use json
doc = json.parse("\{\"k\":\"plain\",\"u\":\"\\u0041\\uD83D\\uDE00\",\"n\":-42,\"f\":1.5e2,\"a\":[null,true,false]}")
print "{doc.k}|{doc.u}|{doc.n}|{doc.f}|{doc.a[0]}|{doc.a[1]}|{doc.a[2]}"
"#;
    assert_eq!(
        exec(src).expect("json ok"),
        "plain|A\u{1F600}|-42|150.0|none|true|false\n"
    );
    for bad in [
        "123 trailing",
        "\"a\x01b\"",
        "\"\\u12\"",
        "\"\\uD800\"",
        "1.",
        "1e",
    ] {
        let mut arena = kreal::arena::Arena::new();
        let mut intern = kreal::intern::Interner::new();
        let mut shapes = kreal::shape::ShapeTable::new();
        assert!(
            kreal::json::parse_json(bad, &mut arena, &mut intern, &mut shapes, 1).is_err(),
            "expected error for {bad:?}"
        );
    }
}

#[test]
fn phase3_wasm_emit_produces_valid_zero_import_module() {
    use kreal::wasm_emit::emit_wasm_program;

    let src = r#"
when add_check(a, b):
    x = a + b
    return x * 2
end
when sum_to(n):
    i = 0
    s = 0
    while i < n:
        s += i
        i += 1
    end
    return s
end
print add_check(2, 3)
print sum_to(10)
"#;
    let prog = kreal::compile_source(src).expect("compile");
    let wasm = emit_wasm_program(&prog).expect("emit wasm");
    assert_eq!(&wasm[..4], b"\0asm");
    assert_eq!(&wasm[4..8], &[1, 0, 0, 0]);

    let read_uleb = |pos: &mut usize| -> u64 {
        let mut val = 0u64;
        let mut shift = 0u32;
        loop {
            let b = wasm[*pos];
            *pos += 1;
            val |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return val;
            }
            shift += 7;
        }
    };

    let mut pos = 8usize;
    let mut ids = Vec::new();
    let mut exports = Vec::new();
    while pos < wasm.len() {
        let id = wasm[pos];
        pos += 1;
        let len = read_uleb(&mut pos) as usize;
        let end = pos + len;
        assert!(end <= wasm.len(), "truncated wasm section {id}");
        assert_ne!(id, 2, "must have zero import section");
        ids.push(id);
        if id == 7 {
            let mut ep = pos;
            let count = read_uleb(&mut ep);
            for _ in 0..count {
                let nlen = read_uleb(&mut ep) as usize;
                let name = std::str::from_utf8(&wasm[ep..ep + nlen]).expect("utf8 export");
                ep += nlen;
                let kind = wasm[ep];
                ep += 1;
                let _idx = read_uleb(&mut ep);
                assert_eq!(kind, 0);
                exports.push(name.to_string());
            }
            assert_eq!(ep, end);
        }
        pos = end;
    }
    assert_eq!(pos, wasm.len());
    assert_eq!(ids, vec![1, 3, 7, 10]);
    assert_eq!(exports, vec!["add_check", "sum_to"]);

    let bad = kreal::compile_source("print \"only script\"\n").expect("compile bad");
    assert!(emit_wasm_program(&bad).is_err());
}

#[test]
fn phase2_ownership_escape_inference_and_json() {
    use kreal::lexer::Lexer;
    use kreal::ownership::{OwnershipClass, analyze_ownership, format_ownership, ownership_json};
    use kreal::parser;

    let src = r#"
when demo(p):
    local = 1
    acc = 0
    acc += local
    tmp = [1]
    print len(tmp)
    cap = 10
    inc = when(): cap += 1 end
    out = p + acc
    return out
end
"#;
    let tokens = Lexer::new(src).tokenize().expect("lex");
    let stmts = parser::parse(tokens).expect("parse");
    let report = analyze_ownership(&stmts);
    assert_eq!(report.len(), 1);
    let vars = &report[0].vars;
    let find = |n: &str| vars.iter().find(|v| v.name == n).expect(n);

    assert_eq!(find("local").class, OwnershipClass::StackLocal);
    assert!(!find("local").mutated);
    assert_eq!(find("acc").class, OwnershipClass::StackLocal);
    assert!(find("acc").mutated);
    assert_eq!(find("tmp").class, OwnershipClass::Borrowed);
    assert_eq!(find("cap").class, OwnershipClass::Escaping);
    assert!(find("cap").mutated);
    assert_eq!(find("out").class, OwnershipClass::Escaping);
    assert!(find("out").move_candidate);

    let txt = format_ownership(&report);
    assert!(txt.contains("out: escape move"), "{txt}");
    let json = ownership_json(&report).expect("json");
    let mut arena = kreal::arena::Arena::new();
    let mut intern = kreal::intern::Interner::new();
    let mut shapes = kreal::shape::ShapeTable::new();
    assert!(kreal::json::parse_json(&json, &mut arena, &mut intern, &mut shapes, 0).is_ok());
}

#[test]
fn phase3_lir_linear_scan_arm64_emitter_and_store_cache() {
    use kreal::cache::{StoreCache, StoreEntry, decode_entry, encode_entry};
    use kreal::emit_arm64::{dump_arm64_hex, emit_arm64_func};
    use kreal::lir::{LIR_NUM_REGS, dump_lir, lower_to_lir};
    use kreal::ssa::{lower_func, optimize, verify_ssa};

    let src = r#"
when compute(a, b):
    x = a + b
    y = a - b
    z = x * y
    q = z / 2
    r = z % 3
    if q > r:
        return -q
    end
    return r
end
"#;
    let prog = kreal::compile_source(src).expect("compile");
    let fc = prog
        .funcs
        .iter()
        .find(|f| f.name == "compute")
        .expect("compute fn");
    let mut ssa = lower_func(fc, &prog);
    let _ = optimize(&mut ssa);
    verify_ssa(&ssa).expect("verify ssa");

    let lir = lower_to_lir(&ssa);
    assert!(lir.stats.regs_used <= LIR_NUM_REGS);
    assert_eq!(lir.deopt_snapshots.len(), ssa.blocks.len());
    let lir_txt = dump_lir(&lir);
    assert!(lir_txt.contains("lir compute"), "{lir_txt}");

    let mc = emit_arm64_func(&lir).expect("emit arm64");
    assert_eq!(mc.len() % 4, 0);
    let words: Vec<u32> = mc
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    // Prologue starts with STP X29, X30, [SP, #-16]!
    assert_eq!(words[0], 0xa9bf_7bfd);
    // Ends with RET followed by cold BRK #1 trap stub
    assert_eq!(words[words.len() - 2], 0xd65f_03c0);
    assert_eq!(words[words.len() - 1], 0xd420_0020);
    assert!(dump_arm64_hex("compute", &mc).contains("arm64 compute"));

    // Store cache round-trip and tamper/version/hash checks
    let entry = StoreEntry {
        compiler_version: "0.4.0".to_string(),
        source_hash: "abc123".to_string(),
        iface_hash: "if1".to_string(),
        body_hash: "bd1".to_string(),
        caps: 0b101,
        gec_bytes: vec![75, 82, 76, 3, 1, 2, 3],
    };
    let encoded = encode_entry(&entry).expect("encode cache");
    let decoded = decode_entry(&encoded, "abc123", "0.4.0").expect("decode cache");
    assert_eq!(decoded, entry);
    assert!(decode_entry(&encoded, "wrong", "0.4.0").is_err());
    assert!(decode_entry(&encoded, "abc123", "0.3.0").is_err());
    let mut bad = encoded.clone();
    let last = bad.len() - 1;
    bad[last] ^= 0xff;
    assert!(decode_entry(&bad, "abc123", "0.4.0").is_err());

    let mut cache = StoreCache::new();
    cache.insert(entry);
    assert_eq!(cache.len(), 1);
    assert!(cache.get("abc123", "0.4.0").is_some());
    assert!(cache.get("abc123", "0.9.0").is_none());
}

#[test]
fn phase5_x64_emitter_and_elf64_writer() {
    use kreal::emit_arm64::emit_arm64_func;
    use kreal::emit_elf64::{ElfArch, wrap_elf64_exit};
    use kreal::emit_x64::{dump_x64_hex, emit_x64_func};
    use kreal::lir::lower_to_lir;
    use kreal::ssa::{lower_func, optimize, verify_ssa};

    let src = "when main():\n    x = 20 + 22\n    return x\nend\n";
    let prog = kreal::compile_source(src).expect("compile");
    let fc = prog.funcs.iter().find(|f| f.name == "main").expect("main");
    let mut ssa = lower_func(fc, &prog);
    let _ = optimize(&mut ssa);
    verify_ssa(&ssa).expect("verify ssa");
    let lir = lower_to_lir(&ssa);

    let x64 = emit_x64_func(&lir).expect("emit x64");
    assert_eq!(x64[0], 0x53); // push rbx
    assert_eq!(&x64[x64.len() - 3..], &[0xc3, 0x0f, 0x0b]); // ret; ud2
    assert!(dump_x64_hex("main", &x64).contains("x64 main"));

    let arm = emit_arm64_func(&lir).expect("emit arm64");
    for (arch, mc, want_mach) in [
        (ElfArch::X86_64, &x64, 62u16),
        (ElfArch::Arm64, &arm, 183u16),
    ] {
        let elf = wrap_elf64_exit(arch, mc).expect("wrap elf64");
        assert_eq!(&elf[..4], b"\x7fELF");
        assert_eq!(elf[4], 2); // ELF64
        assert_eq!(elf[5], 1); // little-endian
        assert_eq!(u16::from_le_bytes([elf[16], elf[17]]), 2); // ET_EXEC
        assert_eq!(u16::from_le_bytes([elf[18], elf[19]]), want_mach);
        assert_eq!(u32::from_le_bytes([elf[64], elf[65], elf[66], elf[67]]), 1); // PT_LOAD
        assert_eq!(u32::from_le_bytes([elf[68], elf[69], elf[70], elf[71]]), 5); // PF_R|PF_X
    }
    assert!(wrap_elf64_exit(ElfArch::Arm64, &[1, 2, 3]).is_err());
}

#[test]
fn inline_bit_list_fast_paths_and_poly_method_ic() {
    let src = r#"
use bit
model A:
    when v(): return 1 end
end
model B:
    when v(): return 2 end
end
model C:
    when v(): return 3 end
end
model D:
    when v(): return 4 end
end
model E:
    when v(): return 5 end
end
xs = [A(), B(), C(), D(), E()]
sum = 0
for each o in xs:
    sum += o.v()
end
xs.add(bit.bxor(bit.bor(bit.band(15, 6), 8), bit.shl(1, 2)))
last = xs.pop()
print "{sum}|{last}|{bit.shr(-1, 60)}|{bit.bnot(0)}"
"#;
    assert_eq!(exec(src).expect("fast paths ok"), "15|10|15|-1\n");
    assert!(exec("use bit\nprint bit.shl(1, 64)\n").is_err());
    assert!(exec("use bit\nprint bit.shr(1, -1)\n").is_err());
    assert!(exec("use bit\nprint bit.band(1, \"x\")\n").is_err());
    assert!(exec("xs = []\nxs.pop()\n").is_err());
}

#[test]
fn json_parse_zero_copy_preserves_text_and_errors() {
    let src = r#"
use json
lit = json.parse("\{\"a\":1}")
inline = json.parse("\{\"k\":" + "2}")
heap = "\{\"long\":\"" + "abcdefghijklmnopqrstuvwxyz012345" + "\"}"
parsed = json.parse(heap)
bad = "\{\"bad\":true," + "abcdefghijklmnopqrstuvwxyz012345}"
try:
    json.parse(bad)
catch e:
    assert e.contains("string key")
end
print "{lit.a}|{inline.k}|{len(parsed.long)}|{len(heap)}|{len(bad)}"
"#;
    assert_eq!(exec(src).expect("json ok"), "1|2|32|43|45\n");
    assert!(exec("use json\njson.parse(123)\n").is_err());
}

#[test]
fn bytes_fast_paths_unicode_and_map_get_inline() {
    let src = r#"
u = "hé✓"
c0 = u.contains("")
c1 = u.contains("é")
c2 = u.contains("z")
sw = u.starts_with("hé")
ew = u.ends_with("✓")
j1 = ["a", "b"].join(";")
j2 = [].join(",")
j3 = ["a", 1].join(":")
long_j = ["0123456789abcdef", "0123456789abcdef"].join(",")
m = { k1: 7 }
g1 = m.get("k" + "1", 0)
g2 = m.get("miss", 99)
heap_k = "0123456789abcdef0123456789abcdef"
m[heap_k] = 42
g3 = m.get(heap_k, 0)
print "{len(u)}|{c0}|{c1}|{c2}|{sw}|{ew}|{j1}|{j2}|{j3}|{len(long_j)}|{g1}|{g2}|{g3}"
"#;
    assert_eq!(
        exec(src).expect("bytes fast paths ok"),
        "3|true|true|false|true|true|a;b||a:1|33|7|99|42\n"
    );
    assert!(exec("m = {}\nprint m.get(123, 0)\n").is_err());
}

#[test]
fn fast_mod_pos_and_inline_split_edge_cases() {
    let src = r#"
u = "hé,✓" + ","
ps = u.split(",")
print "{len(ps)}|{ps[0]}|{ps[1]}|{ps[2]}"
a = 513 % 256
b = 4294967295 % 3
c = 4294967296 % 3
d = 9223372036854775807 % 7
e = -7 % 3
f = (-9223372036854775807 - 1) % 1
g = 2147483653 % 2147483648
print "{a}|{b}|{c}|{d}|{e}|{f}|{g}"
"#;
    assert_eq!(
        exec(src).expect("mod and split ok"),
        "3|hé|✓|\n1|0|1|0|-1|0|5\n"
    );
    assert!(exec("print 5 % 0\n").is_err());
}

#[test]
fn batch5_fast_paths_and_edge_cases() {
    let src = r#"
print "{text(42)}|{text(-99)}|{text(true)}|{text(false)}|{text(none)}"
s1 = "  hi  ".trim()
s2 = "abcdef".slice(1, 4)
s3 = "héllo✓".slice(1, 5)
s4 = "héllo✓".slice(-3)
print "{s1}|{s2}|{s3}|{s4}"
if "":
    t1 = true
else:
    t1 = false
end
if "a":
    t2 = true
else:
    t2 = false
end
e1 = ("h" + "é✓") == "hé✓"
e2 = num("nan") == num("nan")
e3 = 0.0 == -0.0
e4 = 1 == 1.0
xs = [1]
ys = [1]
e5 = xs == xs
e6 = xs != ys
i1 = "é" in ("h" + "é✓")
i2 = "" in "a"
m = { k1: 7 }
i3 = ("k" + "1") in m
mv = m["k" + "1"]
print "{t1}|{t2}|{e1}|{e2}|{e3}|{e4}|{e5}|{e6}|{i1}|{i2}|{i3}|{mv}"
print 42
print "ok"
"#;
    assert_eq!(
        exec(src).expect("batch5 ok"),
        "42|-99|true|false|none\nhi|bcd|éllo|lo✓\nfalse|true|true|false|true|true|true|false|true|true|true|7\n42\nok\n"
    );
    assert!(exec("m = {}\nprint m[\"missing\"]\n").is_err());
}

fn needs_check(src: &str) -> Result<(), String> {
    let tokens = kreal::lexer::Lexer::new(src)
        .tokenize()
        .map_err(|e| e.to_string())?;
    let stmts = kreal::parser::parse(tokens).map_err(|e| e.to_string())?;
    kreal::needs::check(&stmts).map_err(|e| e.to_string())
}

#[test]
fn needs_accepts_what_it_can_follow() {
    for src in [
        "when add(a, b) needs {}:\n    return a + b\nend\nprint add(1, 2)\n",
        "use sys.fs\nwhen load(p) needs {fs}:\n    return fs.read(p)\nend\n",
        "when say(x) needs {io}:\n    print x\nend\n",
        "when double(x) needs {}:\n    return x * 2\nend\nwhen all(xs) needs {}:\n    xs.add(1)\n    return xs.map(double)\nend\n",
        "use sys.fs\nprint fs.exists(\".\")\n",
    ] {
        assert_eq!(needs_check(src), Ok(()), "{src}");
    }
}

#[test]
fn needs_rejects_every_way_around_it() {
    let head = "use sys.fs\nwhen f(x) needs {}:\n";
    for src in [
        format!("{head}    return fs.read(x)\nend\n"),
        format!("{head}    print x\nend\n"),
        format!("{head}    return x()\nend\n"),
        format!("{head}    return g(x)\nend\nwhen g(x):\n    return fs.read(x)\nend\n"),
        format!("{head}    return x\nend\nm = fs\n"),
        format!("{head}    return x\nend\nr = fs.read\n"),
        format!(
            "{head}    return x\nend\nwhen g():\n    return 1\nend\nm = {{}}\nm[\"add\"] = g\n"
        ),
        format!("{head}    return x\nend\ncb = input\n"),
        format!("{head}    return fs.read(x)\nend\nwhen g(fs):\n    return fs\nend\n"),
        format!(
            "{head}    return x.save()\nend\nmodel M:\n    when save():\n        return 1\n    end\nend\n"
        ),
        format!(
            "{head}    return x\nend\nmodel M:\n    when save():\n        return 1\n    end\nend\ns = M().save\n"
        ),
        format!("{head}    return x\nend\nuse \"other.kv\"\n"),
        format!(
            "{head}    return x\nend\nif true:\n    when g() needs {{}}:\n        return 1\n    end\nend\n"
        ),
        "when f() needs {disk}:\n    return 1\nend\n".to_string(),
    ] {
        assert!(needs_check(&src).is_err(), "{src}");
    }
}

#[test]
fn provide_gives_each_test_an_empty_memory_filesystem() {
    let src = r#"
use sys.fs

test "writes stay in memory" provide {fs, clock}:
    fs.write("d/a.txt", "1")
    fs.append("d/a.txt", "2")
    assert fs.read("d/a.txt") == "12"
    assert fs.exists("d")
    assert fs.list_dir("d") == ["a.txt"]
end

test "the next test starts empty" provide {fs}:
    assert not fs.exists("d/a.txt")
end

test "without provide writes reach the host":
    fs.write("real.txt", "1")
end
"#;
    let mut host = BufferHost::new();
    let report = kreal::run_tests_source(src, &mut host, None).unwrap();
    assert_eq!(report.passed, 3, "{:?}", report.failed);
    assert!(kreal::Host::fs_exists(&host, "real.txt").unwrap());
    assert!(!kreal::Host::fs_exists(&host, "d/a.txt").unwrap());
}

#[test]
fn provide_rejects_unknown_services() {
    let src = "test \"x\" provide {net}:\nend\n";
    assert!(check_source(src).is_err());
}

fn printed(src: &str) -> String {
    let mut host = BufferHost::new();
    kreal::run_source(src, &mut host).unwrap();
    host.output
}

#[test]
fn defer_runs_on_every_way_out_in_reverse_order() {
    let src = r#"
when f(x):
    defer print "first"
    defer print "second"
    if x:
        return "early"
    end
    print "fell"
end
print f(true)
print f(false)
for each i in range(3):
    defer print "end {i}"
    if i == 0:
        continue
    end
    if i == 1:
        break
    end
end
"#;
    assert_eq!(
        printed(src),
        "second\nfirst\nearly\nfell\nsecond\nfirst\nnone\nend 0\nend 1\n"
    );
}

#[test]
fn defer_re_raises_with_the_original_line_and_message() {
    let plain = "try:\n    x = 1 / 0\ncatch e:\n    print e\nend\n";
    let deferred = "try:\n    defer print \"a\"\n    defer print \"b\"\n    x = 1 / 0\ncatch e:\n    print e\nend\n";
    assert_eq!(printed(plain), "[line:2] Division by zero\n");
    assert_eq!(printed(deferred), "b\na\n[line:4] Division by zero\n");
}

#[test]
fn defer_cannot_change_a_returned_value() {
    let src = "when f():\n    v = 1\n    defer v = 2\n    return v\nend\nprint f()\n";
    assert_eq!(printed(src), "1\n");
}

#[test]
fn raise_is_catchable_and_words_stay_usable_as_names() {
    let src = "defer = 3\nraise = 4\nprint defer + raise\ntry:\n    raise \"no {raise}\"\ncatch e:\n    print e\nend\n";
    assert_eq!(printed(src), "7\n[line:5] no 4\n");
}

#[test]
fn defer_rejects_control_flow_in_its_cleanup() {
    for bad in [
        "when f():\n    defer:\n        return 1\n    end\nend\n",
        "while true:\n    defer:\n        break\n    end\nend\n",
        "defer:\n    defer print 1\nend\n",
    ] {
        assert!(check_source(bad).is_err(), "{bad}");
    }
}

#[test]
fn fails_accepts_declared_and_caught_errors() {
    for src in [
        "when f(x) fails {bad}:\n    raise \"bad: {x}\"\nend\n",
        "when f() fails {bad}:\n    raise \"bad: no\"\nend\nwhen g() fails {bad, worse}:\n    f()\nend\n",
        "when f() fails {bad}:\n    raise \"bad: no\"\nend\nwhen g() fails {}:\n    try:\n        f()\n    catch e:\n        print e\n    end\nend\n",
    ] {
        assert_eq!(needs_check(src), Ok(()), "{src}");
    }
}

#[test]
fn fails_rejects_errors_that_can_escape_undeclared() {
    let f = "when f() fails {bad}:\n    raise \"bad: no\"\nend\n";
    for src in [
        "when g() fails {}:\n    raise \"bad: no\"\nend\n".to_string(),
        "when g(m) fails {bad}:\n    raise m\nend\n".to_string(),
        "when g() fails {bad}:\n    raise \"no tag\"\nend\n".to_string(),
        format!("{f}when g() fails {{}}:\n    f()\nend\n"),
        format!(
            "{f}when g() fails {{}}:\n    try:\n        f()\n    catch e:\n        f()\n    end\nend\n"
        ),
        "when h():\n    return 1\nend\nwhen g() fails {}:\n    h()\nend\n".to_string(),
        "when g(cb) fails {}:\n    cb()\nend\n".to_string(),
        "when g() fails {}:\n    defer raise \"bad: late\"\nend\n".to_string(),
    ] {
        assert!(needs_check(&src).is_err(), "{src}");
    }
}

#[test]
fn comptime_folds_whole_number_arithmetic() {
    let src = "comptime = 2\nprint comptime 60 * 60 * 24\nprint comptime 7 - 10 % 4\nprint comptime + 1\n";
    assert_eq!(printed(src), "86400\n5\n3\n");
    for bad in [
        "print comptime 9223372036854775807 + 1\n",
        "print comptime 1 % 0\n",
        "x = 1\nprint comptime 1 + x\n",
    ] {
        assert!(check_source(bad).is_err(), "{bad}");
    }
}

#[test]
fn caps_report_shows_declared_and_direct_use() {
    let src = "use sys.fs\nwhen load(p) needs {fs} fails {}:\n    return fs.read(p)\nend\nwhen other():\n    print 1\nend\n";
    let tokens = kreal::lexer::Lexer::new(src).tokenize().unwrap();
    let stmts = kreal::parser::parse(tokens).unwrap();
    let summary = kreal::store::analyze_source(src).unwrap();
    assert_eq!(
        kreal::needs::report(&stmts, &summary),
        "load  needs {fs}  fails {}  uses {fs}\nother  needs ?  fails ?  uses {io}\n"
    );
}

#[test]
fn ssa_and_native_emitters_handle_self_recursive_fib() {
    use kreal::emit_arm64::emit_arm64_func;
    use kreal::emit_x64::emit_x64_func;
    use kreal::lir::lower_to_lir;
    use kreal::ssa::{SsaOp, eval_ssa_pure, lower_func, optimize, verify_ssa};
    use kreal::value::Value;
    use kreal::wasm_emit::{is_native_i64_eligible, is_wasm_i64_eligible};

    let src = r#"
when fib(n):
    if n < 2:
        return n
    end
    return fib(n - 1) + fib(n - 2)
end
print fib(10)
"#;
    let prog = kreal::compile_source(src).expect("compile");
    let fc = prog.funcs.iter().find(|f| f.name == "fib").expect("fib");
    let mut ssa = lower_func(fc, &prog);
    let _ = optimize(&mut ssa);
    verify_ssa(&ssa).expect("verify ssa");

    assert!(ssa.insts.iter().any(|op| matches!(op, SsaOp::CallSelf1(_))));
    assert!(is_native_i64_eligible(&ssa));
    assert!(!is_wasm_i64_eligible(&ssa));

    let got = eval_ssa_pure(&ssa, &[Value::Int(10)], 2_000).expect("eval fib(10)");
    assert!(matches!(got, Value::Int(55)));
    assert_eq!(exec(src).expect("vm fib(10)"), "55\n");

    let lir = lower_to_lir(&ssa);
    assert!(emit_x64_func(&lir).is_ok());
    assert!(emit_arm64_func(&lir).is_ok());

    let inf_src = "when loop_forever(n):\n    return loop_forever(n)\nend\n";
    let inf_prog = kreal::compile_source(inf_src).expect("compile inf");
    let inf_fn = inf_prog
        .funcs
        .iter()
        .find(|f| f.name == "loop_forever")
        .expect("loop_forever");
    let inf_ssa = lower_func(inf_fn, &inf_prog);
    assert!(eval_ssa_pure(&inf_ssa, &[Value::Int(1)], 10_000).is_err());
}

fn lint_src(src: &str) -> kreal::lint::LintReport {
    let tokens = kreal::lexer::Lexer::new(src).tokenize().expect("lex");
    let stmts = kreal::parser::parse(tokens).expect("parse");
    kreal::lint::check(&stmts)
}

#[test]
fn lint_flags_and_accepts_every_provable_check() {
    // use-before-set (error)
    let r = lint_src("when f(c):\n    if c:\n        x = 1\n    end\n    return x\nend\n");
    assert!(r.errors.iter().any(|e| e.code == "use-before-set"));
    let ok = lint_src(concat!(
        "when f(c):\n    if c:\n        x = 1\n    else:\n        x = 2\n",
        "    end\n    return x\nend\n",
    ));
    assert!(ok.errors.is_empty(), "{ok:?}");

    // use-before-set must stay quiet for globals and loop-carried writes
    let g_ok = lint_src("g = 1\nwhen f():\n    return g\nend\n");
    assert!(g_ok.errors.is_empty(), "{g_ok:?}");
    let l_ok = lint_src(concat!(
        "when f(xs):\n    first = true\n    for each x in xs:\n",
        "        if first:\n            p = x\n            first = false\n",
        "        else:\n            print p\n        end\n    end\nend\n",
    ));
    assert!(l_ok.errors.is_empty(), "{l_ok:?}");

    // use-before-set must catch `a = a` and compound `a += 1`
    for bad in [
        "when f():\n    a = a\nend\n",
        "when f():\n    a += 1\nend\n",
    ] {
        assert!(
            lint_src(bad)
                .errors
                .iter()
                .any(|e| e.code == "use-before-set")
        );
    }

    // dead-code (warning)
    let d_bad = lint_src("when f():\n    return 1\n    print 2\nend\n");
    assert!(d_bad.warnings.iter().any(|w| w.code == "dead-code"));
    let d_ok = lint_src("when f(c):\n    if c:\n        return 1\n    end\n    print 2\nend\n");
    assert!(d_ok.warnings.is_empty(), "{d_ok:?}");

    // unused-import (warning)
    let u_bad = lint_src("use math\nprint 1\n");
    assert!(u_bad.warnings.iter().any(|w| w.code == "unused-import"));
    let u_ok = lint_src("use math\nprint math.sqrt(4)\n");
    assert!(u_ok.warnings.is_empty(), "{u_ok:?}");

    // defer-raise (warning)
    let dr_bad = lint_src("when f():\n    defer raise \"boom\"\n    print 1\nend\n");
    assert!(dr_bad.warnings.iter().any(|w| w.code == "defer-raise"));
    let dr_ok = lint_src(concat!(
        "when f():\n    defer:\n        try:\n            raise \"x\"\n",
        "        catch e:\n            print e\n        end\n    end\n    print 1\nend\n",
    ));
    assert!(dr_ok.warnings.is_empty(), "{dr_ok:?}");

    // empty-test (warning)
    let t_bad = lint_src("test \"noop\":\n    x = 1\nend\n");
    assert!(t_bad.warnings.iter().any(|w| w.code == "empty-test"));
    let t_ok = lint_src("test \"ok\":\n    assert 1 == 1\nend\n");
    assert!(t_ok.warnings.is_empty(), "{t_ok:?}");

    // warnings_json produces valid JSON
    let wj = kreal::lint::warnings_json(&d_bad.warnings).expect("warnings json");
    let mut arena = kreal::arena::Arena::new();
    let mut intern = kreal::intern::Interner::new();
    let mut shapes = kreal::shape::ShapeTable::new();
    assert!(kreal::json::parse_json(&wj, &mut arena, &mut intern, &mut shapes, 0).is_ok());
}

#[test]
fn example_desugars_to_test_and_stays_unreserved() {
    let src = r#"
when double(n):
    return n * 2
end
example double(2) == 4
example double(3) == 7
example = 9
print example
"#;
    assert_eq!(printed(src), "9\n");
    let mut host = BufferHost::new();
    let report = kreal::run_tests_source(src, &mut host, None).expect("test runner ok");
    assert_eq!(report.passed, 1, "{:?}", report.failed);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].0, "example line 6");

    assert!(check_source("when f():\n    example 1 == 1\nend\n").is_err());
    assert!(check_source("defer example 1 == 1\n").is_err());
    assert_eq!(
        printed("when example():\n    return 5\nend\nprint example()\n"),
        "5\n"
    );
}

#[test]
fn mutation_testing_kills_weak_ops_and_reports_survivors() {
    let strong = concat!(
        "when add(a, b):\n    return a + b\nend\n",
        "test \"checks add\":\n    assert add(2, 3) == 5\nend\n",
    );
    let s_stmts = kreal::parser::parse(kreal::lexer::Lexer::new(strong).tokenize().expect("lex"))
        .expect("parse");
    let s_rep = kreal::mutate::run_mutations(&s_stmts, 10_000);
    assert_eq!(s_rep.killed, 1);
    assert!(s_rep.survived.is_empty(), "{s_rep:?}");

    let weak = concat!(
        "when add(a, b):\n    return a + b\nend\n",
        "test \"weak\":\n    add(2, 3)\n    assert true\nend\n",
    );
    let w_stmts = kreal::parser::parse(kreal::lexer::Lexer::new(weak).tokenize().expect("lex"))
        .expect("parse");
    let w_rep = kreal::mutate::run_mutations(&w_stmts, 10_000);
    assert_eq!(w_rep.killed, 0);
    assert_eq!(w_rep.survived.len(), 1);
    assert_eq!(w_rep.survived[0].from, "+");
    assert_eq!(w_rep.survived[0].to, "-");

    let json = kreal::mutate::report_json(&w_rep).expect("json");
    let mut arena = kreal::arena::Arena::new();
    let mut intern = kreal::intern::Interner::new();
    let mut shapes = kreal::shape::ShapeTable::new();
    assert!(kreal::json::parse_json(&json, &mut arena, &mut intern, &mut shapes, 0).is_ok());
}

#[test]
fn capability_diff_flags_widening_and_ignores_unchanged() {
    let parse_pair = |src: &str| {
        let toks = kreal::lexer::Lexer::new(src).tokenize().expect("lex");
        let stmts = kreal::parser::parse(toks).expect("parse");
        let sum = kreal::store::analyze_stmts(src, &stmts);
        (stmts, sum)
    };
    let (old_s, old_sum) = parse_pair("when a():\n    return 1\nend\n");
    let (same_s, same_sum) = parse_pair("when a():\n    return 2\nend\n");
    let (d0, w0) = kreal::needs::diff_caps(&old_s, &old_sum, &same_s, &same_sum);
    assert!(!w0 && d0.is_empty(), "{d0}");

    let (wide_s, wide_sum) = parse_pair(
        "use sys.fs\nwhen a():\n    return fs.read(\"x\")\nend\nwhen b():\n    print 1\nend\n",
    );
    let (d1, w1) = kreal::needs::diff_caps(&old_s, &old_sum, &wide_s, &wide_sum);
    assert!(w1);
    assert!(d1.contains("~ a  +fs"), "{d1}");
    assert!(d1.contains("+ b  {io}"), "{d1}");

    let (d2, w2) = kreal::needs::diff_caps(&wide_s, &wide_sum, &old_s, &old_sum);
    assert!(!w2);
    assert!(d2.contains("~ a  -fs"), "{d2}");
    assert!(d2.contains("- b  {io}"), "{d2}");
}

#[test]
fn templates_keep_ascii_and_non_ascii_text_intact() {
    let src = r#"
for each n in [-9223372036854775807, 0, 42]:
    print "n={n}"
end
word = "héllo ✓"
print "{word}!"
print len("{word}!")
"#;
    assert_eq!(
        exec(src),
        Ok("n=-9223372036854775807\nn=0\nn=42\nhéllo ✓!\n8\n".to_string())
    );
}

#[test]
fn phase3_fused_k_sub_g_k_lt_and_bytes_contains_edges() {
    let src = r#"
i = 0
acc = 0
while i < 300:
    acc += (i - 10) % 7
    i += 1
end
print "{i}|{acc}"
print 10.5 - 300
print "" in "abc"
print "a" in "abc"
print "ab" in "abc"
print "bc" in "abc"
print "ax" in "abc"
print "é✓" in "hé✓!"
"#;
    assert_eq!(
        exec(src).expect("fused and scan ok"),
        "300|837\n-289.5\ntrue\ntrue\ntrue\ntrue\nfalse\ntrue\n"
    );
    let err =
        exec("a = -9223372036854775807\nb = a - 300\n").expect_err("K_SUB overflow must fall back");
    assert!(err.contains("overflow") && err.contains("line 2"), "{err}");
    let uninit = exec("while nope < 300:\n    break\nend\n")
        .expect_err("G_K_LT uninit global must fall back");
    assert!(
        uninit.contains("nope") && uninit.contains("line 1"),
        "{uninit}"
    );
}

#[test]
fn track3_sys_io_exit_monotonic_and_path_module() {
    let mut host = BufferHost::new();
    host.inputs.push_back("first".to_string());
    let src = r#"
use sys
use path
print sys.read_line()
print sys.read_line()
print sys.monotonic_ms()
sys.eprint("err line")
print path.normalize("a/b/../c\\d")
print path.join("a/b", "c.kv")
print path.join("a/b", "/root.kv")
print path.dirname("a/b/c.kv")
print path.dirname("/c.kv")
print path.basename("a/b/")
print path.ext("a/b/c.kv")
print path.ext(".gitignore")
"#;
    run_source(src, &mut host).expect("sys and path ok");
    assert_eq!(
        host.output,
        "first\nnone\n0.0\na/c/d\na/b/c.kv\n/root.kv\na/b\n/\nb\nkv\n\n"
    );
    assert_eq!(host.stderr, "err line\n");

    let exit_src = r#"
use sys
try:
    defer print "skip"
    sys.exit(7)
catch e:
    print "caught"
end
"#;
    let mut ehost = BufferHost::new();
    let err = run_source(exit_src, &mut ehost).expect_err("exit must unwind");
    assert_eq!(err.exit_code(), Some(7));
    assert_eq!(ehost.output, "");

    assert_eq!(
        needs_check("use path\nwhen f(a, b) needs {}:\n    return path.join(a, b)\nend\n"),
        Ok(())
    );
}

#[test]
#[cfg(unix)]
fn make_runnable_lets_readers_run_a_file() {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::temp_dir().join(format!("kreal_runnable_{}", std::process::id()));
    std::fs::write(&path, "x").expect("write");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).expect("mode");
    let src = format!(
        "use sys.fs\nfs.make_runnable(\"{}\")\nfs.make_runnable(\"/no/such/file\")\n",
        path.display()
    );
    let mut host = kreal::NativeHost::with_fs(true);
    let err = run_source(&src, &mut host).expect_err("the second file does not exist");
    let mode = std::fs::metadata(&path).expect("file").permissions().mode() & 0o777;
    std::fs::remove_file(&path).expect("remove");
    assert_eq!(mode, 0o750);
    let text = err.to_string();
    assert!(
        text.contains("Cannot make runnable '/no/such/file'"),
        "{text}"
    );

    let mut locked = BufferHost::new();
    locked.allow_fs = false;
    let err = run_source("use sys.fs\nfs.make_runnable(\"x\")\n", &mut locked).expect_err("no");
    assert!(err.to_string().contains("--allow-fs"));
}

#[test]
fn track3_fs_metadata_mkdir_remove_and_read_lines() {
    let src = r#"
use sys.fs

test "fs helpers work in memory" provide {fs}:
    fs.mkdir("sub")
    assert fs.is_dir("sub")
    fs.write("sub/data.txt", "alpha\r\nbeta\ngamma\n")
    assert fs.size("sub/data.txt") == 18
    assert fs.read_lines("sub/data.txt") == ["alpha", "beta", "gamma"]
    fs.remove("sub/data.txt")
    assert not fs.exists("sub/data.txt")
    fs.remove("sub")
    assert not fs.is_dir("sub")
end
"#;
    let mut host = BufferHost::new();
    let report = kreal::run_tests_source(src, &mut host, None).expect("tests run");
    assert_eq!(report.passed, 1, "{:?}", report.failed);

    let mut locked = BufferHost::new();
    locked.allow_fs = false;
    let err = run_source("use sys.fs\nfs.mkdir(\"x\")\n", &mut locked).expect_err("blocked");
    assert!(err.to_string().contains("--allow-fs"));
}

#[test]
fn track4_model_method_needs_and_fails_clauses() {
    let ok = concat!(
        "use sys.fs\n",
        "model Store:\n",
        "    path\n",
        "    when load() needs {fs} fails {missing}:\n",
        "        if not fs.exists(self.path):\n",
        "            raise \"missing: gone\"\n",
        "        end\n",
        "        return fs.read(self.path)\n",
        "    end\n",
        "end\n",
        "when read_it(s) needs {fs} fails {missing}:\n",
        "    return s.load()\n",
        "end\n",
    );
    assert_eq!(needs_check(ok), Ok(()));

    let missing_cap = concat!(
        "use sys.fs\n",
        "model Store:\n",
        "    when load() needs {fs} fails {}:\n",
        "        return fs.read(\"a\")\n",
        "    end\n",
        "end\n",
        "when read_it(s) needs {} fails {}:\n",
        "    return s.load()\n",
        "end\n",
    );
    assert!(needs_check(missing_cap).is_err());

    let multi_partial = concat!(
        "model A:\n    when go() needs {fs}:\n        return 1\n    end\nend\n",
        "model B:\n    when go() needs {io}:\n        print 2\n    end\nend\n",
        "when run(x) needs {fs}:\n    return x.go()\nend\n",
    );
    assert!(needs_check(multi_partial).is_err());

    let bad_body = "model Bad:\n    when say() needs {}:\n        print 1\n    end\nend\n";
    assert!(needs_check(bad_body).is_err());
}

#[test]
fn manifest_reads_known_keys_and_rejects_bad_values() {
    use kreal::project::parse_manifest;
    let m = parse_manifest(
        "# demo\nname = \"demo\"\nversion = \"0.1.0\" # first\nentry = \"src/app.kv\"\nedition = 1\n\n[android]\nmin_sdk = 24\n",
    )
    .expect("valid manifest");
    assert_eq!(m.name.as_deref(), Some("demo"));
    assert_eq!(m.version.as_deref(), Some("0.1.0"));
    assert_eq!(m.entry.as_deref(), Some("src/app.kv"));
    assert_eq!(m.unknown, [("edition".to_string(), 5)]);
    assert_eq!(parse_manifest("").expect("empty").entry, None);

    for (text, line, part) in [
        ("name = \"a\"\nentry\n", 2, "expected key"),
        ("entry = main.kv\n", 1, "double quotes"),
        ("entry = \"main.kv\n", 1, "double quotes"),
        ("entry = \"\"\n", 1, "is empty"),
        ("entry = \"a\\\\b.kv\"\n", 1, "write paths with '/'"),
        ("entry = \"a.kv\" b\n", 1, "after its value"),
        ("entry = \"a.kv\"\nentry = \"b.kv\"\n", 2, "set twice"),
    ] {
        let err = parse_manifest(text).expect_err(text);
        assert_eq!(err.line, line, "{text}");
        assert!(err.message.contains(part), "{text}: {}", err.message);
    }
}

#[test]
fn doc_lists_public_items_with_their_comments() {
    let src = "# Shapes.\n# Two lines.\n\nconst LIMIT = -3\n\n# Area of a box.\nwhen area(w, h = 2, note = \"a\\\"b\") needs {} fails {bad}:\n    return w * h\nend\n\nwhen _hidden():\n    return 1\nend\n\n# A point.\nmodel Point:\n    x\n    y = 0\n    # Distance from zero.\n    when size(scale = [1]):\n        return self.x * self.x\n    end\nend\n";
    let tokens = kreal::lexer::Lexer::new(src).tokenize().expect("lex");
    let stmts = kreal::parser::parse(tokens).expect("parse");
    let expected = "# shapes.kv\n\nShapes.\nTwo lines.\n\n## Functions\n\n### `area(w, h = 2, note = \"a\\\"b\") needs {} fails {bad}`\n\nArea of a box.\n\n## Models\n\n### `Point`\n\nA point.\n\nFields:\n\n- `x`\n- `y = 0`\n\n#### `size(scale = …)`\n\nDistance from zero.\n\n## Constants\n\n### `LIMIT = -3`\n";
    assert_eq!(
        kreal::project::api_markdown("shapes.kv", src, &stmts),
        expected
    );

    // A comment that belongs to the first item is not also the file's summary.
    let src = "# Adds.\nwhen add(a, b):\n    return a + b\nend\n";
    let tokens = kreal::lexer::Lexer::new(src).tokenize().expect("lex");
    let stmts = kreal::parser::parse(tokens).expect("parse");
    let out = kreal::project::api_markdown("a.kv", src, &stmts);
    assert_eq!(out.matches("Adds.").count(), 1, "{out}");
}

#[test]
fn local_keeps_its_value_until_an_expression_is_done() {
    let items = ["x"; 40].join(", ");
    let entries: Vec<String> = (0..20).map(|i| format!("k{i}: x")).collect();
    let parts = "{x},".repeat(40);
    let src = format!(
        "when list():\n    x = 7\n    x = [{items}]\n    return x[0]\nend\n\
         when map():\n    x = 8\n    x = {{ {} }}\n    return x.k0\nend\n\
         when text_parts():\n    x = 9\n    x = \"{parts}\"\n    return x\nend\n\
         when failed():\n    x = 1\n    y = \"a\"\n    try:\n        x = -y\n    catch err:\n        return x\n    end\nend\n\
         print list()\nprint map()\nprint text_parts()\nprint failed()\n",
        entries.join(", ")
    );
    let out = run_out(&src).unwrap();
    assert_eq!(out, format!("7\n8\n{}\n1\n", "9,".repeat(40)));
}

#[test]
fn integer_targets_refuse_what_they_would_get_wrong() {
    use kreal::ssa::{SsaOp, is_well_typed, lower_func, optimize};
    let ssa = |src: &str| {
        let program = kreal::compile_source(src).unwrap();
        let func = program.funcs.iter().find(|f| f.name == "f").unwrap();
        lower_func(func, &program)
    };
    // none, false and 0 are the same machine word, so these must be refused.
    for body in ["return n is none", "return (n > 0) == n", "return n > 0"] {
        let f = ssa(&format!("when f(n):\n    {body}\nend\n"));
        assert!(!is_well_typed(&f, 1), "{body}");
    }
    let mut f = ssa("when f(n):\n    unused = 5 / n\n    return 3\nend\n");
    assert!(is_well_typed(&f, 1));
    let _ = optimize(&mut f);
    let kept = f.insts.iter().any(|op| matches!(op, SsaOp::Div(..)));
    assert!(kept, "an error was optimized away");
}

#[test]
fn otherwise_fills_in_for_what_is_not_there() {
    let setup = "model P:\n    name\n    pal = none\nend\np = P(name: \"Ann\")\n\
                 m = {a: {b: [7, 8]}, zero: 0, no: false, gone: none}\n";
    let value = |expr: &str| run_out(&format!("{setup}print {expr} otherwise \"x\"\n"));
    for (expr, want) in [
        ("m.a.b[1]", "8"),
        ("m.a.b[-2]", "7"),
        ("m.a.b[2]", "x"),
        ("m.a.b[-3]", "x"),
        ("m.c.d[0].e", "x"),
        ("m[\"c\"]", "x"),
        ("m.gone.size", "x"),
        ("m.zero", "0"),
        ("m.no", "false"),
        ("\"abc\"[3]", "x"),
        ("p.name", "Ann"),
        ("p.pal.name.upper()", "x"),
        ("m.gone otherwise m.a.b[0]", "7"),
        ("1 + 1", "2"),
    ] {
        assert_eq!(value(expr).unwrap(), format!("{want}\n"), "{expr}");
    }
    for expr in ["p.nope", "m.a.b[\"k\"]", "m.zero.size", "1 / 0"] {
        assert!(value(expr).is_err(), "{expr}");
    }
    // The right side runs only when it is needed, and the word can still be a name.
    let src = "otherwise = 5\nprint 1 otherwise 1 / 0\nprint none otherwise otherwise\n";
    assert_eq!(run_out(src).unwrap(), "1\n5\n");
}
