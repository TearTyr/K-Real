//! v0.4: the compiler written in K-Real must agree with the Rust compiler.

use kreal::bundle::compile_bundle;
use kreal::gec::{decode_gec, encode_gec};
use kreal::lexer::Lexer;
use kreal::{BufferHost, dump, parser, run_program_with_fuel, run_source};

const LEXER: &str = include_str!("../compiler/lexer.kr");
const PARSER: &str = include_str!("../compiler/parser.kr");
const DRIVER: &str = include_str!("../compiler/dump_tokens.kr");
const AST_DRIVER: &str = include_str!("../compiler/dump_ast.kr");

fn rust_tokens(src: &str) -> String {
    match Lexer::new(src).tokenize() {
        Ok(tokens) => dump::tokens(&tokens),
        Err(err) => format!("{err}\n"),
    }
}

fn kreal_tokens(src: &str) -> String {
    let mut host = BufferHost::new();
    host.allow_fs = true;
    host.args = vec!["input.kr".to_string()];
    host.files.insert("input.kr".to_string(), src.to_string());
    host.modules
        .insert("lexer.kr".to_string(), LEXER.to_string());
    run_source(DRIVER, &mut host).expect("K-Real lexer should run");
    host.output
}

#[test]
fn lexers_agree_on_real_programs() {
    for src in [
        LEXER,
        DRIVER,
        include_str!("../examples/basics.kr"),
        include_str!("../examples/ticket_system.kr"),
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
    let main = "use \"./a.kr\"\nprint a.total([1, 2, 3])\nprint -9223372036854775808\n";
    let mut host = BufferHost::new();
    host.modules.insert(
        "a.kr".to_string(),
        "use \"./b.kr\"\nwhen total(xs):\n    return b.double(len(xs))\nend\n".to_string(),
    );
    host.modules.insert(
        "b.kr".to_string(),
        "when double(n):\n    return n * 2\nend\n".to_string(),
    );
    let program = compile_bundle(main, "main.kr", &mut host).expect("bundle");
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
        .insert("a.kr".to_string(), "use \"./b.kr\"\n".to_string());
    host.modules
        .insert("b.kr".to_string(), "use \"./a.kr\"\n".to_string());
    let err = compile_bundle("use \"./a.kr\"\n", "main.kr", &mut host).expect_err("cycle");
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
    let mut host = BufferHost::new();
    host.allow_fs = true;
    host.args = vec!["input.kr".to_string()];
    host.files.insert("input.kr".to_string(), src.to_string());
    host.modules
        .insert("lexer.kr".to_string(), LEXER.to_string());
    host.modules
        .insert("parser.kr".to_string(), PARSER.to_string());
    run_source(AST_DRIVER, &mut host).expect("K-Real parser should run");
    host.output
}

#[test]
fn parsers_agree_on_real_programs() {
    for src in [
        LEXER,
        PARSER,
        DRIVER,
        AST_DRIVER,
        include_str!("../examples/basics.kr"),
        include_str!("../examples/ticket_system.kr"),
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
        "use \"./a.kr\" as a\nuse sys.fs\n",
        "test \"t\":\n    assert 1 == 1, \"ok\"\nend\n",
        "1 = 2\n",
        "if true:\n",
        "print (1 +\n",
    ];
    for src in cases {
        assert_eq!(kreal_ast(src), rust_ast(src), "source: {src:?}");
    }
}
