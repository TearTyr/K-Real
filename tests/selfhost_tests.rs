//! v0.4: the compiler written in K-Real must agree with the Rust compiler.

use std::sync::OnceLock;

use kreal::bundle::compile_bundle;
use kreal::gec::{decode_gec, encode_gec};
use kreal::lexer::Lexer;
use kreal::{BufferHost, dump, parser, run_program_with_fuel, run_source};

const LEXER: &str = include_str!("../compiler/lexer.kv");
const PARSER: &str = include_str!("../compiler/parser.kv");
const DRIVER: &str = include_str!("../compiler/dump_tokens.kv");
const AST_DRIVER: &str = include_str!("../compiler/dump_ast.kv");
const GEC_WRITER: &str = include_str!("../compiler/gec.kv");
const CODEGEN: &str = include_str!("../compiler/codegen.kv");
const FOREIGN: &str = include_str!("../compiler/foreign.kv");

fn rust_tokens(src: &str) -> String {
    match Lexer::new(src).tokenize() {
        Ok(tokens) => dump::tokens(&tokens),
        Err(err) => format!("{err}\n"),
    }
}

fn kreal_tokens(src: &str) -> String {
    static GEC: OnceLock<Vec<u8>> = OnceLock::new();
    let bytes = GEC.get_or_init(|| {
        let mut h = BufferHost::new();
        h.modules.insert("lexer.kv".to_string(), LEXER.to_string());
        let p = compile_bundle(DRIVER, "dump_tokens.kv", &mut h).expect("bundle token driver");
        encode_gec(&p).expect("encode token driver")
    });
    let mut host = BufferHost::new();
    host.allow_fs = true;
    host.args = vec!["input.kv".to_string()];
    host.files.insert("input.kv".to_string(), src.to_string());
    let prog = decode_gec(bytes).expect("decode token driver");
    run_program_with_fuel(prog, &mut host, None, None).expect("K-Real lexer should run");
    host.output
}

#[test]
fn lexers_agree_on_real_programs() {
    for src in [
        LEXER,
        DRIVER,
        include_str!("../examples/basics.kv"),
        include_str!("../examples/ticket_system.kv"),
    ] {
        assert_eq!(kreal_tokens(src), rust_tokens(src));
    }
}

#[test]
fn lexers_agree_on_edge_cases_and_errors() {
    let cases = [
        "",
        "\n\n# only a comment\r\n",
        "a+=1 -= *= /= == != <= >= -> % ^ ; . , : ()[]{}",
        "x = 1_000_000 + 3.25 + 1. + 0007 + 0.1_5",
        "9223372036854775807",
        "-9223372036854775808",
        "9223372036854775808",
        "09223372036854775808",
        "9223372036854775809",
        "99999999999999999999",
        "123456789012345678901234567890.5",
        "\"é✓ {a + 1} \\{ } \\n \\t \\\\ \\\"\"",
        "\"{m[\"k\"]} and {{x: 1}}\"",
        "\"unterminated",
        "\"bad \\q escape\"",
        "\"tail \\",
        "\"{ }\"",
        "\"{open",
        "a ! b",
        "a @ b",
        "é = 1",
    ];
    for src in cases {
        assert_eq!(kreal_tokens(src), rust_tokens(src), "source: {src:?}");
    }
}

#[test]
fn lexers_agree_on_random_input() {
    // A small seeded generator, so a failure can be reproduced.
    let pieces = [
        "a", "if", "1", "9", ".", "_", " ", "\n", "\"", "\\", "{", "}", "#", "-", "=", "!", ">",
        "é", "n", "\t",
    ];
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    for _ in 0..400 {
        let mut src = String::new();
        for _ in 0..24 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            src.push_str(pieces[(seed % pieces.len() as u64) as usize]);
        }
        assert_eq!(kreal_tokens(&src), rust_tokens(&src), "source: {src:?}");
    }
}

#[test]
fn bundled_bytecode_runs_without_its_sources() {
    let main = "use \"./a.kv\"\nprint a.total([1, 2, 3])\nprint -9223372036854775808\n";
    let mut host = BufferHost::new();
    host.modules.insert(
        "a.kv".to_string(),
        "use \"./b.kv\"\nwhen total(xs):\n    return b.double(len(xs))\nend\n".to_string(),
    );
    host.modules.insert(
        "b.kv".to_string(),
        "when double(n):\n    return n * 2\nend\n".to_string(),
    );
    let program = compile_bundle(main, "main.kv", &mut host).expect("bundle");
    assert_eq!(program.modules.len(), 2);
    let bytes = encode_gec(&program).expect("encode");

    let mut clean = BufferHost::new();
    run_program_with_fuel(decode_gec(&bytes).expect("decode"), &mut clean, None, None)
        .expect("run");
    assert_eq!(clean.output, "6\n-9223372036854775808\n");
}

#[test]
fn bundling_reports_import_cycles() {
    let mut host = BufferHost::new();
    host.modules
        .insert("a.kv".to_string(), "use \"./b.kv\"\n".to_string());
    host.modules
        .insert("b.kv".to_string(), "use \"./a.kv\"\n".to_string());
    let err = compile_bundle("use \"./a.kv\"\n", "main.kv", &mut host).expect_err("cycle");
    assert!(err.message.contains("Circular import"), "{err}");
}

fn rust_ast(src: &str) -> String {
    let tokens = match Lexer::new(src).tokenize() {
        Ok(tokens) => tokens,
        Err(err) => return format!("{err}\n"),
    };
    match parser::parse(tokens) {
        Ok(stmts) => dump::ast(&stmts),
        Err(err) => format!("{err}\n"),
    }
}

fn kreal_ast(src: &str) -> String {
    static GEC: OnceLock<Vec<u8>> = OnceLock::new();
    let bytes = GEC.get_or_init(|| {
        let mut h = BufferHost::new();
        h.modules.insert("lexer.kv".to_string(), LEXER.to_string());
        h.modules
            .insert("parser.kv".to_string(), PARSER.to_string());
        let p = compile_bundle(AST_DRIVER, "dump_ast.kv", &mut h).expect("bundle ast driver");
        encode_gec(&p).expect("encode ast driver")
    });
    let mut host = BufferHost::new();
    host.allow_fs = true;
    host.args = vec!["input.kv".to_string()];
    host.files.insert("input.kv".to_string(), src.to_string());
    let prog = decode_gec(bytes).expect("decode ast driver");
    run_program_with_fuel(prog, &mut host, None, None).expect("K-Real parser should run");
    host.output
}

#[test]
fn parsers_agree_on_real_programs() {
    for src in [
        LEXER,
        PARSER,
        DRIVER,
        AST_DRIVER,
        include_str!("../examples/basics.kv"),
        include_str!("../examples/ticket_system.kv"),
    ] {
        assert_eq!(kreal_ast(src), rust_ast(src));
    }
}

#[test]
fn parsers_agree_on_edge_cases_and_errors() {
    let cases = [
        "",
        "print -9223372036854775808\n",
        "print 9223372036854775808\n",
        "print -9223372036854775808 ^ 2\n",
        "when(x): return x + 1 end\n",
        "a = { \"k\": [1, 2,], b: (3 + 4) }\n",
        "if x is none:\n    return\nelseif x is not none:\n    return x\nend\n",
        "use \"./a.kv\" as a\nuse sys.fs\n",
        "test \"t\":\n    assert 1 == 1, \"ok\"\nend\n",
        "1 = 2\n",
        "if true:\n",
        "print (1 +\n",
        "print a.b[0].c() otherwise d + 1 otherwise otherwise > 2\n",
        "print a otherwise\n",
    ];
    for src in cases {
        assert_eq!(kreal_ast(src), rust_ast(src), "source: {src:?}");
    }
}

#[test]
fn gec_writer_matches_rust_byte_for_byte() {
    use kreal::regcode::{
        BundledModule, CallMeta, ConstVal, DebugSpan, FuncCode, ModelMeta, Op, ParamMeta, Program,
        UpvalueDesc, abc, abx,
    };

    let mut program = Program::new();
    let x_slot = program.ensure_global("x").expect("global x");
    let mod_hi = program.ensure_scoped_global(1, "hi").expect("mod global");
    program.consts = vec![
        ConstVal::None,
        ConstVal::Bool(true),
        ConstVal::Bool(false),
        ConstVal::Int(i64::MIN),
        ConstVal::Float(-0.0),
        ConstVal::Float(3.25),
        ConstVal::Text(String::new()),
        ConstVal::Text("é✓".to_string()),
        ConstVal::Fn(1),
    ];
    program.entry_func = 0;
    program.tests = vec![("t1".to_string(), 1)];
    program.modules = vec![BundledModule {
        entry: 2,
        exports: vec![("hi".to_string(), mod_hi)],
    }];
    program.funcs = vec![
        FuncCode {
            name: "<script>".to_string(),
            params: Vec::new(),
            max_regs: 4,
            ic_count: 1,
            upvalues: Vec::new(),
            code: vec![
                abx(Op::LoadK, 0, 3),
                abx(Op::StoreG, 0, x_slot),
                abx(Op::CallNamed, 0, 0),
                3,
                abx(Op::DefineModel, 1, x_slot),
                0,
                abc(Op::LoadNone, 0, 0, 0),
                abc(Op::Return, 0, 0, 0),
            ]
            .into(),
            spans: vec![
                DebugSpan { line: 1, col: 1 },
                DebugSpan { line: 1, col: 1 },
                DebugSpan { line: 2, col: 1 },
                DebugSpan { line: 2, col: 1 },
                DebugSpan { line: 3, col: 1 },
                DebugSpan { line: 3, col: 1 },
                DebugSpan { line: 0, col: 1 },
                DebugSpan { line: 0, col: 1 },
            ],
            call_metas: vec![CallMeta {
                arg_names: vec![None, Some("owner".to_string())],
            }],
            model_metas: vec![ModelMeta {
                name: "T".to_string(),
                fields: vec![("a".to_string(), Some(0)), ("b".to_string(), None)],
                methods: vec![("m".to_string(), 1)],
            }],
        },
        FuncCode {
            name: "m".to_string(),
            params: vec![
                ParamMeta {
                    name: "self".to_string(),
                    has_default: false,
                },
                ParamMeta {
                    name: "owner".to_string(),
                    has_default: true,
                },
            ],
            max_regs: 2,
            ic_count: 0,
            upvalues: vec![UpvalueDesc {
                is_local: true,
                index: 0,
            }],
            code: vec![
                abc(Op::LoadUpval, 1, 0, 0),
                abc(Op::LoadNone, 0, 0, 0),
                abc(Op::Return, 0, 0, 0),
            ]
            .into(),
            spans: vec![
                DebugSpan { line: 4, col: 1 },
                DebugSpan { line: 4, col: 1 },
                DebugSpan { line: 4, col: 1 },
            ],
            call_metas: Vec::new(),
            model_metas: Vec::new(),
        },
        FuncCode {
            name: "<module#1>".to_string(),
            params: Vec::new(),
            max_regs: 1,
            ic_count: 0,
            upvalues: Vec::new(),
            code: vec![abc(Op::LoadNone, 0, 0, 0), abc(Op::Return, 0, 0, 0)].into(),
            spans: vec![DebugSpan { line: 0, col: 1 }, DebugSpan { line: 0, col: 1 }],
            call_metas: Vec::new(),
            model_metas: Vec::new(),
        },
    ];

    let rust_bytes = encode_gec(&program).expect("rust encode");
    let driver = r#"
use bit
use sys.fs
use "./gec.kv"

program = {
    global_names: ["len", "type_of", "text", "num", "range", "input", "x", "mod#1.hi"],
    consts: [
        { kind: "None", value: none },
        { kind: "Bool", value: true },
        { kind: "Bool", value: false },
        { kind: "Int", value: -9223372036854775808 },
        { kind: "Float", value: bit.float_bits(-0.0) },
        { kind: "Float", value: bit.float_bits(3.25) },
        { kind: "Text", value: "" },
        { kind: "Text", value: "é✓" },
        { kind: "Fn", value: 1 }
    ],
    entry_func: 0,
    tests: [{ name: "t1", func_id: 1 }],
    modules: [{ entry: 2, exports: [{ name: "hi", slot: 7 }] }],
    funcs: [
        {
            name: "<script>",
            params: [],
            max_regs: 4,
            ic_count: 1,
            upvalues: [],
            code: [
                gec.abx(1, 0, 3),
                gec.abx(3, 0, 6),
                gec.abx(59, 0, 0),
                3,
                gec.abx(61, 1, 6),
                0,
                gec.abc(6, 0, 0, 0),
                gec.abc(39, 0, 0, 0)
            ],
            spans: [
                { line: 1, col: 1 }, { line: 1, col: 1 },
                { line: 2, col: 1 }, { line: 2, col: 1 },
                { line: 3, col: 1 }, { line: 3, col: 1 },
                { line: 0, col: 1 }, { line: 0, col: 1 }
            ],
            call_metas: [{ arg_names: [none, "owner"] }],
            model_metas: [{
                name: "T",
                fields: [{ name: "a", default_reg: 0 }, { name: "b", default_reg: none }],
                methods: [{ name: "m", func_id: 1 }]
            }]
        },
        {
            name: "m",
            params: [
                { name: "self", has_default: false },
                { name: "owner", has_default: true }
            ],
            max_regs: 2,
            ic_count: 0,
            upvalues: [{ is_local: true, index: 0 }],
            code: [
                gec.abc(46, 1, 0, 0),
                gec.abc(6, 0, 0, 0),
                gec.abc(39, 0, 0, 0)
            ],
            spans: [
                { line: 4, col: 1 },
                { line: 4, col: 1 },
                { line: 4, col: 1 }
            ],
            call_metas: [],
            model_metas: []
        },
        {
            name: "<module#1>",
            params: [],
            max_regs: 1,
            ic_count: 0,
            upvalues: [],
            code: [gec.abc(6, 0, 0, 0), gec.abc(39, 0, 0, 0)],
            spans: [{ line: 0, col: 1 }, { line: 0, col: 1 }],
            call_metas: [],
            model_metas: []
        }
    ]
}

res = gec.encode(program)
assert res.error is none
fs.write_bytes("out.gec", res.bytes)
"#;

    let mut host = BufferHost::new();
    host.allow_fs = true;
    host.modules
        .insert("gec.kv".to_string(), GEC_WRITER.to_string());
    run_source(driver, &mut host).expect("K-Real gec writer should run");
    let kreal_bytes = host.byte_files.get("out.gec").expect("out.gec written");
    assert_eq!(kreal_bytes, &rust_bytes);
    assert!(decode_gec(kreal_bytes).is_ok());
}

#[test]
fn gec_writer_rejects_invalid_programs() {
    use kreal::regcode::{FuncCode, Op, Program, abc};

    let mut empty = Program::new();
    empty.entry_func = 0;
    assert!(encode_gec(&empty).is_err());

    let mut zero_regs = Program::new();
    zero_regs.funcs.push(FuncCode {
        name: "zero".to_string(),
        params: Vec::new(),
        max_regs: 0,
        ic_count: 0,
        upvalues: Vec::new(),
        code: vec![abc(Op::LoadNone, 0, 0, 0), abc(Op::Return, 0, 0, 0)].into(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });
    assert!(encode_gec(&zero_regs).is_err());

    let mut too_many = Program::new();
    too_many.funcs.push(FuncCode {
        name: "big".to_string(),
        params: Vec::new(),
        max_regs: 251,
        ic_count: 0,
        upvalues: Vec::new(),
        code: vec![abc(Op::LoadNone, 0, 0, 0), abc(Op::Return, 0, 0, 0)].into(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });
    assert!(encode_gec(&too_many).is_err());

    let driver = r#"
use "./gec.kv"

empty = {
    global_names: [],
    consts: [],
    entry_func: 0,
    tests: [],
    modules: [],
    funcs: []
}
assert gec.encode(empty).error is not none

base_fn = {
    name: "<script>",
    params: [],
    max_regs: 0,
    ic_count: 0,
    upvalues: [],
    code: [gec.abc(6, 0, 0, 0), gec.abc(39, 0, 0, 0)],
    spans: [{ line: 0, col: 1 }, { line: 0, col: 1 }],
    call_metas: [],
    model_metas: []
}
zero_regs = {
    global_names: [],
    consts: [],
    entry_func: 0,
    tests: [],
    modules: [],
    funcs: [base_fn]
}
assert gec.encode(zero_regs).error is not none

base_fn.max_regs = 251
assert gec.encode(zero_regs).error is not none

base_fn.max_regs = 1
bad_const = {
    global_names: [],
    consts: [{ kind: "Bogus", value: none }],
    entry_func: 0,
    tests: [],
    modules: [],
    funcs: [base_fn]
}
assert gec.encode(bad_const).error is not none
print "rejected"
"#;

    let mut host = BufferHost::new();
    host.modules
        .insert("gec.kv".to_string(), GEC_WRITER.to_string());
    run_source(driver, &mut host).expect("negative gec writer checks should run");
    assert_eq!(host.output, "rejected\n");
}

fn kreal_compile_slice1(src: &str) -> Vec<u8> {
    static GEC: OnceLock<Vec<u8>> = OnceLock::new();
    let bytes = GEC.get_or_init(|| {
        let driver = r#"
use sys
use sys.fs
use "./lexer.kv"
use "./parser.kv"
use "./codegen.kv"
use "./gec.kv"

lexed = lexer.tokenize(fs.read(sys.args()[0]))
assert lexed.error is none
parsed = parser.parse(lexed.tokens)
assert parsed.error is none
compiled = codegen.compile_program(parsed.stmts)
assert compiled.error is none
encoded = gec.encode(compiled.program)
assert encoded.error is none
fs.write_bytes("out.gec", encoded.bytes)
"#;
        let mut h = BufferHost::new();
        h.modules.insert("lexer.kv".to_string(), LEXER.to_string());
        h.modules
            .insert("parser.kv".to_string(), PARSER.to_string());
        h.modules
            .insert("gec.kv".to_string(), GEC_WRITER.to_string());
        h.modules
            .insert("codegen.kv".to_string(), CODEGEN.to_string());
        h.modules
            .insert("foreign.kv".to_string(), FOREIGN.to_string());
        let p = compile_bundle(driver, "slice1.kv", &mut h).expect("bundle slice1 driver");
        encode_gec(&p).expect("encode slice1 driver")
    });

    let mut host = BufferHost::new();
    host.allow_fs = true;
    host.args = vec!["input.kv".to_string()];
    host.files.insert("input.kv".to_string(), src.to_string());
    let prog = decode_gec(bytes).expect("decode slice1 driver");
    run_program_with_fuel(prog, &mut host, None, None).expect("K-Real compiler should run");
    host.byte_files
        .get("out.gec")
        .expect("out.gec written")
        .clone()
}

#[test]
fn codegen_slice1_matches_rust_byte_for_byte() {
    let list_32 = (0..32)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let list_33 = (0..33)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let map_16 = (0..16)
        .map(|i| format!("k{i}: {i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let map_17 = (0..17)
        .map(|i| format!("k{i}: {i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let tmpl_35 = (0..35).map(|i| format!("p{i}{{x}}")).collect::<String>();

    let cases = [
        "".to_string(),
        concat!(
            "const A = none\n",
            "const B = true\n",
            "const C = false\n",
            "const D = -9223372036854775808\n",
            "const E = 0.0\n",
            "const F = -0.0\n",
            "const G = 3.25\n",
            "const H = \"é✓\"\n",
            "print H\n",
            "show F\n",
        )
        .to_string(),
        concat!(
            "x = 10\n",
            "x += 255\n",
            "x -= 256\n",
            "x *= 3\n",
            "x /= 2\n",
            "print x < 0\n",
            "print x <= 5\n",
            "print x > 5\n",
            "print x >= 5\n",
            "print x + 256\n",
            "print x % 7\n",
            "print x ^ 2\n",
            "print x and false\n",
            "print false or x\n",
            "print -x\n",
            "print not (x is none)\n",
            "print x is not none\n",
            "assert true\n",
            "assert true, \"ok\"\n",
        )
        .to_string(),
        format!("x = 1\nprint \"\"\nprint \"hello {{x}}!\"\nprint \"{tmpl_35}\"\n"),
        format!("a = []\nb = [{list_32}]\nc = [{list_33}]\n"),
        format!("m0 = {{}}\nm1 = {{{map_16}}}\nm2 = {{{map_17}}}\n"),
        concat!(
            "a = { b: { c: 1 } }\n",
            "a.b.c = 3\n",
            "a.b.c += 2\n",
            "xs = [1, 2]\n",
            "xs[0] = 9\n",
            "xs[0] += 1\n",
            "print a.b.c\n",
            "print xs[0]\n",
        )
        .to_string(),
    ];

    for src in &cases {
        let rust_prog = kreal::compile_source(src).expect("rust compile");
        let rust_bytes = encode_gec(&rust_prog).expect("rust encode");
        let kreal_bytes = kreal_compile_slice1(src);
        assert_eq!(kreal_bytes, rust_bytes, "source:\n{src}");
        assert!(decode_gec(&kreal_bytes).is_ok());
    }
}

#[test]
fn codegen_slice2_matches_rust_byte_for_byte() {
    let cases = [
        concat!(
            "x = 2\n",
            "if x == 1:\n",
            "    print 1\n",
            "elseif x == 2:\n",
            "    if true:\n",
            "        print 2\n",
            "    end\n",
            "else:\n",
            "    print 3\n",
            "end\n",
        ),
        concat!(
            "match 2:\n",
            "    1 -> print \"a\"\n",
            "    2 -> print \"b\"\n",
            "    default -> print \"d\"\n",
            "end\n",
            "match 9:\n",
            "    1 -> print 1\n",
            "end\n",
        ),
        concat!(
            "s = 0\n",
            "for each i in range(5):\n",
            "    s += i\n",
            "end\n",
            "for each j in range(1, 5):\n",
            "    if j == 2:\n",
            "        continue\n",
            "    end\n",
            "    s += j\n",
            "end\n",
            "for each v in [10, 20]:\n",
            "    print v\n",
            "end\n",
            "print s\n",
        ),
        concat!(
            "n = 0\n",
            "for each i in range(10):\n",
            "    try:\n",
            "        try:\n",
            "            if i == 2:\n",
            "                continue\n",
            "            end\n",
            "            if i == 5:\n",
            "                break\n",
            "            end\n",
            "            n += i\n",
            "        catch e2:\n",
            "            print e2\n",
            "        end\n",
            "    catch e1:\n",
            "        print e1\n",
            "    end\n",
            "end\n",
            "repeat 4 times:\n",
            "    n += 1\n",
            "    if n == 9:\n",
            "        continue\n",
            "    end\n",
            "    break\n",
            "end\n",
            "while n < 15:\n",
            "    n += 1\n",
            "    if n == 11:\n",
            "        continue\n",
            "    end\n",
            "    break\n",
            "end\n",
            "print n\n",
        ),
    ];

    for src in cases {
        let rust_prog = kreal::compile_source(src).expect("rust compile");
        let rust_bytes = encode_gec(&rust_prog).expect("rust encode");
        let kreal_bytes = kreal_compile_slice1(src);
        assert_eq!(kreal_bytes, rust_bytes, "source:\n{src}");
        assert!(decode_gec(&kreal_bytes).is_ok());
    }
}

#[test]
fn codegen_slice2_rejects_misplaced_loop_controls() {
    let driver = r#"
use sys
use sys.fs
use "./lexer.kv"
use "./parser.kv"
use "./codegen.kv"

lexed = lexer.tokenize(fs.read(sys.args()[0]))
assert lexed.error is none
parsed = parser.parse(lexed.tokens)
assert parsed.error is none
compiled = codegen.compile_program(parsed.stmts)
assert compiled.error is not none
print compiled.error
"#;

    for src in ["break\n", "continue\n"] {
        assert!(kreal::compile_source(src).is_err());
        let mut host = BufferHost::new();
        host.allow_fs = true;
        host.args = vec!["input.kv".to_string()];
        host.files.insert("input.kv".to_string(), src.to_string());
        host.modules
            .insert("lexer.kv".to_string(), LEXER.to_string());
        host.modules
            .insert("parser.kv".to_string(), PARSER.to_string());
        host.modules
            .insert("gec.kv".to_string(), GEC_WRITER.to_string());
        host.modules
            .insert("codegen.kv".to_string(), CODEGEN.to_string());
        host.modules
            .insert("foreign.kv".to_string(), FOREIGN.to_string());
        run_source(driver, &mut host).expect("negative Slice 2 check should run");
        assert!(host.output.contains("outside a loop"), "{}", host.output);
    }
}

#[test]
fn codegen_slice3_matches_rust_byte_for_byte() {
    let cases = [
        concat!(
            "when greet(name, prefix = \"hi\"):\n",
            "    const MSG = prefix\n",
            "    return MSG\n",
            "end\n",
            "when bare():\n",
            "    return\n",
            "end\n",
            "print greet(\"Kai\")\n",
            "print greet(prefix: \"yo\", name: \"Mira\")\n",
            "print \"abc\".upper()\n",
        ),
        concat!(
            "when city(user, i):\n",
            "    return user.homes[i].city.trim() otherwise user.city otherwise \"none\"\n",
            "end\n",
            "print city({}, 0) otherwise 1 + 1\n",
        ),
        concat!(
            "when nest(a):\n",
            "    count = 0\n",
            "    return when(b):\n",
            "        return when(c):\n",
            "            count += c\n",
            "            return a + b + count\n",
            "        end\n",
            "    end\n",
            "end\n",
            "print nest(1)(2)(3)\n",
        ),
        concat!(
            "g = 10\n",
            "when f(x):\n",
            "    g = 20\n",
            "    x = false or x\n",
            "    return x + g\n",
            "end\n",
            "print f(5)\n",
        ),
        concat!(
            "when outer():\n",
            "    when inner(n):\n",
            "        return n + 1\n",
            "    end\n",
            "    lam = when(z): return z end\n",
            "    return inner(lam(4))\n",
            "end\n",
            "print outer()\n",
        ),
        concat!(
            "when counter(start):\n",
            "    n = start\n",
            "    for each i in range(3):\n",
            "        n += i\n",
            "    end\n",
            "    try:\n",
            "        x = n / 1\n",
            "    catch e:\n",
            "        print e\n",
            "    end\n",
            "    return when(step = 1):\n",
            "        n += step\n",
            "        return n\n",
            "    end\n",
            "end\n",
            "c = counter(10)\n",
            "print c()\n",
            "print c(5)\n",
        ),
    ];

    for src in cases {
        let rust_prog = kreal::compile_source(src).expect("rust compile");
        let rust_bytes = encode_gec(&rust_prog).expect("rust encode");
        let kreal_bytes = kreal_compile_slice1(src);
        assert_eq!(kreal_bytes, rust_bytes, "source:\n{src}");
        assert!(decode_gec(&kreal_bytes).is_ok());
    }
}

#[test]
fn codegen_slice3_rejects_const_reassignment() {
    let driver = r#"
use sys
use sys.fs
use "./lexer.kv"
use "./parser.kv"
use "./codegen.kv"

lexed = lexer.tokenize(fs.read(sys.args()[0]))
assert lexed.error is none
parsed = parser.parse(lexed.tokens)
assert parsed.error is none
compiled = codegen.compile_program(parsed.stmts)
assert compiled.error is not none
print compiled.error
"#;

    let bad_cases = [
        (
            "when f():\n    const K = 1\n    K = 2\nend\n",
            "Cannot reassign",
        ),
        (
            "when f():\n    const K = 1\n    const K = 2\nend\n",
            "already defined",
        ),
        (
            "when f():\n    const K = 1\n    return when():\n        K = 2\n    end\nend\n",
            "Cannot reassign",
        ),
    ];
    for (src, needle) in bad_cases {
        assert!(kreal::compile_source(src).is_err());
        let mut host = BufferHost::new();
        host.allow_fs = true;
        host.args = vec!["input.kv".to_string()];
        host.files.insert("input.kv".to_string(), src.to_string());
        host.modules
            .insert("lexer.kv".to_string(), LEXER.to_string());
        host.modules
            .insert("parser.kv".to_string(), PARSER.to_string());
        host.modules
            .insert("gec.kv".to_string(), GEC_WRITER.to_string());
        host.modules
            .insert("codegen.kv".to_string(), CODEGEN.to_string());
        host.modules
            .insert("foreign.kv".to_string(), FOREIGN.to_string());
        run_source(driver, &mut host).expect("negative Slice 3 check should run");
        assert!(host.output.contains(needle), "{}", host.output);
    }
}

#[test]
fn codegen_slice4_matches_rust_on_real_programs() {
    for src in [
        include_str!("../examples/basics.kv"),
        include_str!("../examples/ticket_system.kv"),
        LEXER,
        PARSER,
        GEC_WRITER,
        CODEGEN,
    ] {
        let rust_prog = kreal::compile_source(src).expect("rust compile");
        let rust_bytes = encode_gec(&rust_prog).expect("rust encode");
        let kreal_bytes = kreal_compile_slice1(src);
        assert_eq!(kreal_bytes, rust_bytes);
        assert!(decode_gec(&kreal_bytes).is_ok());
    }
}

#[test]
fn codegen_slice4_models_imports_tests_and_modules() {
    use kreal::regcode::{BundledModule, Program};

    let src = concat!(
        "use sys.fs\n",
        "use \"./helper.kv\"\n",
        "use \"./bad-name.kv\" as bn\n",
        "model Ticket:\n",
        "    id\n",
        "    status = \"open\"\n",
        "    when get_id():\n",
        "        return self.id\n",
        "    end\n",
        "    when raw(self):\n",
        "        return true\n",
        "    end\n",
        "end\n",
        "when local_model():\n",
        "    model Boxed:\n",
        "        v = 1\n",
        "    end\n",
        "    return Boxed()\n",
        "end\n",
        "test \"smoke\":\n",
        "    assert true\n",
        "end\n",
    );
    let rust_prog = kreal::compile_source(src).expect("rust compile");
    let rust_bytes = encode_gec(&rust_prog).expect("rust encode");
    let kreal_bytes = kreal_compile_slice1(src);
    assert_eq!(kreal_bytes, rust_bytes);
    assert!(decode_gec(&kreal_bytes).is_ok());

    let mod_src = concat!(
        "x = 7\n",
        "when count(xs):\n",
        "    return len(xs)\n",
        "end\n",
    );
    let tokens = Lexer::new(mod_src).tokenize().expect("lex mod");
    let stmts = parser::parse(tokens).expect("parse mod");
    let mut rprog = Program::new();
    let (entry, exports) = kreal::kir::compile_module_into(&stmts, &mut rprog, 1).expect("mod");
    rprog.modules.push(BundledModule { entry, exports });
    let rust_mod_bytes = encode_gec(&rprog).expect("rust mod encode");

    let mod_driver = r#"
use sys
use sys.fs
use "./lexer.kv"
use "./parser.kv"
use "./codegen.kv"
use "./gec.kv"

lexed = lexer.tokenize(fs.read(sys.args()[0]))
assert lexed.error is none
parsed = parser.parse(lexed.tokens)
assert parsed.error is none
prog = codegen.new_program()
res = codegen.compile_module_into(parsed.stmts, prog, 1)
assert res.error is none
prog.modules.add({ entry: res.func_id, exports: res.exports })
encoded = gec.encode(prog)
assert encoded.error is none
fs.write_bytes("mod.gec", encoded.bytes)

bad_lex = lexer.tokenize("tmp_var = 1\nbreak\n")
assert bad_lex.error is none
bad_parse = parser.parse(bad_lex.tokens)
assert bad_parse.error is none
g_before = len(prog.global_names)
c_before = len(prog.consts)
f_before = len(prog.funcs)
t_before = len(prog.tests)
bad_res = codegen.compile_module_into(bad_parse.stmts, prog, 2)
assert bad_res.error is not none
assert len(prog.global_names) == g_before
assert len(prog.consts) == c_before
assert len(prog.funcs) == f_before
assert len(prog.tests) == t_before
"#;
    let mut host = BufferHost::new();
    host.allow_fs = true;
    host.args = vec!["mod.kv".to_string()];
    host.files.insert("mod.kv".to_string(), mod_src.to_string());
    host.modules
        .insert("lexer.kv".to_string(), LEXER.to_string());
    host.modules
        .insert("parser.kv".to_string(), PARSER.to_string());
    host.modules
        .insert("gec.kv".to_string(), GEC_WRITER.to_string());
    host.modules
        .insert("codegen.kv".to_string(), CODEGEN.to_string());
    host.modules
        .insert("foreign.kv".to_string(), FOREIGN.to_string());
    run_source(mod_driver, &mut host).expect("module compile should run");
    let kreal_mod_bytes = host.byte_files.get("mod.gec").expect("mod.gec written");
    assert_eq!(kreal_mod_bytes, &rust_mod_bytes);
    assert!(decode_gec(kreal_mod_bytes).is_ok());
}

#[test]
fn codegen_slice4_rejects_invalid_model_and_test() {
    let driver = r#"
use sys
use sys.fs
use "./lexer.kv"
use "./parser.kv"
use "./codegen.kv"

lexed = lexer.tokenize(fs.read(sys.args()[0]))
assert lexed.error is none
parsed = parser.parse(lexed.tokens)
assert parsed.error is none
compiled = codegen.compile_program(parsed.stmts)
assert compiled.error is not none
print compiled.error
"#;

    let bad_cases = [
        (
            "when o():\n    x = 1\n    model M:\n        when f(): return x end\n    end\nend\n",
            "cannot capture",
        ),
        ("when o():\n    test \"bad\":\n    end\nend\n", "top level"),
    ];
    for (src, needle) in bad_cases {
        assert!(kreal::compile_source(src).is_err());
        let mut host = BufferHost::new();
        host.allow_fs = true;
        host.args = vec!["input.kv".to_string()];
        host.files.insert("input.kv".to_string(), src.to_string());
        host.modules
            .insert("lexer.kv".to_string(), LEXER.to_string());
        host.modules
            .insert("parser.kv".to_string(), PARSER.to_string());
        host.modules
            .insert("gec.kv".to_string(), GEC_WRITER.to_string());
        host.modules
            .insert("codegen.kv".to_string(), CODEGEN.to_string());
        host.modules
            .insert("foreign.kv".to_string(), FOREIGN.to_string());
        run_source(driver, &mut host).expect("negative Slice 4 check should run");
        assert!(host.output.contains(needle), "{}", host.output);
    }
}

#[test]
fn bundler_matches_rust_and_runs_without_sources() {
    let main_src = concat!(
        "use \"./a.kv\"\n",
        "use \"./b.kv\"\n",
        "print a.total([1, 2, 3]) + b.extra()\n",
    );
    let a_src = concat!(
        "use \"./sub/c.kv\"\n",
        "when total(xs):\n",
        "    return c.double(len(xs))\n",
        "end\n",
    );
    let b_src = concat!(
        "use \"./sub/c\"\n",
        "when extra():\n",
        "    return c.double(1)\n",
        "end\n",
    );
    let c_src = "when double(n):\n    return n * 2\nend\n";

    let mut rhost = BufferHost::new();
    rhost.modules.insert("a.kv".to_string(), a_src.to_string());
    rhost.modules.insert("b.kv".to_string(), b_src.to_string());
    rhost
        .modules
        .insert("sub/c.kv".to_string(), c_src.to_string());
    let rust_prog = compile_bundle(main_src, "main.kv", &mut rhost).expect("rust bundle");
    let rust_bytes = encode_gec(&rust_prog).expect("rust encode");

    let driver = r#"
use sys.fs
use "./bundler.kv"

when read_src(path):
    try:
        return { source: fs.read(path), error: none }
    catch err:
        return { source: "", error: err }
    end
end

built = bundler.build_bytes(fs.read("main.kv"), "main.kv", read_src)
assert built.error is none
fs.write_bytes("bundle.gec", built.bytes)
"#;
    let mut khost = BufferHost::new();
    khost.allow_fs = true;
    khost
        .files
        .insert("main.kv".to_string(), main_src.to_string());
    khost.files.insert("a.kv".to_string(), a_src.to_string());
    khost.files.insert("b.kv".to_string(), b_src.to_string());
    khost
        .files
        .insert("sub/c.kv".to_string(), c_src.to_string());
    khost
        .modules
        .insert("lexer.kv".to_string(), LEXER.to_string());
    khost
        .modules
        .insert("parser.kv".to_string(), PARSER.to_string());
    khost
        .modules
        .insert("gec.kv".to_string(), GEC_WRITER.to_string());
    khost
        .modules
        .insert("codegen.kv".to_string(), CODEGEN.to_string());
    khost
        .modules
        .insert("foreign.kv".to_string(), FOREIGN.to_string());
    khost.modules.insert(
        "bundler.kv".to_string(),
        include_str!("../compiler/bundler.kv").to_string(),
    );
    run_source(driver, &mut khost).expect("K-Real bundler should run");

    let kreal_bytes = khost.byte_files.get("bundle.gec").expect("bundle written");
    assert_eq!(kreal_bytes, &rust_bytes);

    let mut clean = BufferHost::new();
    run_program_with_fuel(
        decode_gec(kreal_bytes).expect("decode"),
        &mut clean,
        None,
        None,
    )
    .expect("run bundled .gec without sources");
    assert_eq!(clean.output, "8\n");
}

#[test]
fn bundler_rejects_import_cycles() {
    let driver = r#"
use sys.fs
use "./bundler.kv"

when read_src(path):
    try:
        return { source: fs.read(path), error: none }
    catch err:
        return { source: "", error: err }
    end
end

built = bundler.build_bytes(fs.read("a.kv"), "a.kv", read_src)
assert built.error is not none
print built.error
"#;
    let mut host = BufferHost::new();
    host.allow_fs = true;
    host.files
        .insert("a.kv".to_string(), "use \"./b.kv\"\n".to_string());
    host.files
        .insert("b.kv".to_string(), "use \"./a.kv\"\n".to_string());
    host.modules
        .insert("lexer.kv".to_string(), LEXER.to_string());
    host.modules
        .insert("parser.kv".to_string(), PARSER.to_string());
    host.modules
        .insert("gec.kv".to_string(), GEC_WRITER.to_string());
    host.modules
        .insert("codegen.kv".to_string(), CODEGEN.to_string());
    host.modules
        .insert("foreign.kv".to_string(), FOREIGN.to_string());
    host.modules.insert(
        "bundler.kv".to_string(),
        include_str!("../compiler/bundler.kv").to_string(),
    );
    run_source(driver, &mut host).expect("cycle check should run");
    assert!(host.output.contains("Circular import"), "{}", host.output);
}

#[test]
fn opcode_table_matches_selfhost_and_bundler() {
    use kreal::regcode::Op;

    let mut seen = Vec::new();
    let mut first_aux = None;
    let mut max_op = None;
    for line in CODEGEN.lines() {
        let Some(rest) = line.strip_prefix("const OP_") else {
            continue;
        };
        let (name, raw) = rest.split_once(" = ").expect("const OP_ format");
        let val: u8 = raw.trim().parse().expect("opcode number");
        match name {
            "FIRST_AUX" => first_aux = Some(val),
            "MAX" => max_op = Some(val),
            _ => {
                let op = Op::from_u8(val).expect("self-host opcode must exist in Rust Op");
                let norm = format!("{op:?}").to_ascii_uppercase();
                assert_eq!(
                    name.replace('_', ""),
                    norm,
                    "OP_{name} ({val}) != Op::{op:?}"
                );
                seen.push(val);
            }
        }
    }
    assert!(!seen.is_empty());
    assert_eq!(first_aux, Some(Op::FIRST_AUX));
    let want_max = (0..=u8::MAX)
        .filter(|&b| Op::from_u8(b).is_some())
        .max()
        .expect("max op");
    assert_eq!(max_op, Some(want_max));
    assert_eq!(seen.len(), usize::from(want_max) + 1);
    for b in 0..=want_max {
        assert!(Op::from_u8(b).is_some(), "hole in opcode table at {b}");
    }
    let bundler = include_str!("../compiler/bundler.kv");
    assert!(!bundler.contains("const OP_IMPORT_FILE"));
    assert!(!bundler.contains("op >= 50"));
    assert!(bundler.contains("codegen.is_valid_op"));
    assert!(bundler.contains("codegen.OP_IMPORT_FILE"));
}

#[test]
fn example_matches_rust_ast_and_gec_bytes() {
    let cases = [
        "when double(n):\n    return n * 2\nend\nexample double(2) == 4\n",
        "example [1, 2] == [1, 2]\nexample not false\n",
        "example = 1\nprint example\n",
        "defer example 1 == 1\n",
    ];
    for src in cases {
        assert_eq!(kreal_ast(src), rust_ast(src), "source: {src:?}");
    }
    let valid = "when double(n):\n    return n * 2\nend\nexample double(2) == 4\n";
    let rust_bytes = encode_gec(&kreal::compile_source(valid).expect("rust")).expect("enc");
    assert_eq!(kreal_compile_slice1(valid), rust_bytes);
}

#[test]
fn model_method_clauses_match_rust_ast_and_gec() {
    let src = concat!(
        "model Store:\n",
        "    path\n",
        "    when load() needs {fs} fails {bad}:\n",
        "        return 1\n",
        "    end\n",
        "end\n",
    );
    assert_eq!(kreal_ast(src), rust_ast(src));
    let rust_bytes = encode_gec(&kreal::compile_source(src).expect("rust")).expect("enc");
    assert_eq!(kreal_compile_slice1(src), rust_bytes);
}
