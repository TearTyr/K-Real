use kreal::cache::{StoreEntry, decode_entry, encode_entry};
use kreal::gec::{decode_gec, encode_gec};
use kreal::lexer::Lexer;
use kreal::ownership::{OwnershipClass, analyze_ownership};
use kreal::parser;
use kreal::regcode::{FuncCode, Op, Program, abc};
use kreal::testkit::{TapeRng, parse_bound_replay_token, record_bound_replay_token};
use kreal::verify::verify_program;

#[test]
fn bound_replay_token_roundtrip_and_rejects_mismatch() {
    let mut rng = TapeRng::new(99);
    let _ = rng.next_u64();
    let _ = rng.next_range(17);
    let tok = record_bound_replay_token("0.4.0", "deadbeef", 99, &rng.tape);
    let (seed, tape) = parse_bound_replay_token(&tok, "0.4.0", "deadbeef").expect("valid token");
    assert_eq!((seed, tape), (99, rng.tape));

    assert!(parse_bound_replay_token(&tok, "0.5.0", "deadbeef").is_err());
    assert!(parse_bound_replay_token(&tok, "0.4.0", "cafebabe").is_err());
    assert!(parse_bound_replay_token("kreal-replay:1:0:", "0.4.0", "deadbeef").is_err());
    assert!(
        parse_bound_replay_token("kreal-replay-v2:0.4.0:deadbeef:1:2:aa", "0.4.0", "deadbeef")
            .is_err()
    );
}

#[test]
fn raise_and_enter_range_verification_and_gec_roundtrip() {
    let src = "try:\n    raise \"bad\"\ncatch e:\n    print e\nend\n";
    let prog = kreal::compile_source(src).expect("compile raise");
    let bytes = encode_gec(&prog).expect("encode raise");
    let decoded = decode_gec(&bytes).expect("decode raise");
    verify_program(&decoded).expect("verify decoded raise");

    let mut bad_raise = Program::new();
    bad_raise.funcs.push(FuncCode {
        name: "bad_raise".to_string(),
        params: Vec::new(),
        max_regs: 1,
        ic_count: 0,
        upvalues: Vec::new(),
        code: vec![abc(Op::Raise, 5, 0, 0)].into(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });
    assert!(verify_program(&bad_raise).is_err());

    let mut bad_range = Program::new();
    bad_range.funcs.push(FuncCode {
        name: "bad_range".to_string(),
        params: Vec::new(),
        max_regs: 2,
        ic_count: 0,
        upvalues: Vec::new(),
        code: vec![abc(Op::EnterRange, 0, 2, 0), 0].into(),
        spans: Vec::new(),
        call_metas: Vec::new(),
        model_metas: Vec::new(),
    });
    assert!(verify_program(&bad_range).is_err());
}

#[test]
fn cache_rejects_bad_magic_truncated_and_trailing_bytes() {
    let entry = StoreEntry {
        compiler_version: "0.4.0".to_string(),
        source_hash: "h1".to_string(),
        iface_hash: "i1".to_string(),
        body_hash: "b1".to_string(),
        caps: 1,
        gec_bytes: vec![1, 2, 3],
    };
    let ok = encode_entry(&entry).expect("encode");
    assert_eq!(decode_entry(&ok, "h1", "0.4.0").expect("decode"), entry);

    let mut bad_magic = ok.clone();
    bad_magic[0] = b'X';
    assert!(decode_entry(&bad_magic, "h1", "0.4.0").is_err());

    assert!(decode_entry(&ok[..8], "h1", "0.4.0").is_err());

    let mut trailing = ok;
    trailing.push(0);
    assert!(decode_entry(&trailing, "h1", "0.4.0").is_err());
}

#[test]
fn ownership_tracks_field_index_list_and_closure_escapes() {
    let src = r#"
when f(box, xs):
    a = 1
    b = 2
    c = 3
    d = 4
    box.v = a
    xs[0] = b
    bag = [c]
    print len(bag)
    local = d + 1
    return local
end
"#;
    let stmts = parser::parse(Lexer::new(src).tokenize().expect("lex")).expect("parse");
    let rep = analyze_ownership(&stmts);
    let vars = &rep[0].vars;
    let cls = |n: &str| vars.iter().find(|v| v.name == n).expect(n).class;
    assert_eq!(cls("a"), OwnershipClass::Escaping);
    assert_eq!(cls("b"), OwnershipClass::Escaping);
    assert_eq!(cls("c"), OwnershipClass::Escaping);
    assert_eq!(cls("d"), OwnershipClass::StackLocal);
    assert_eq!(cls("bag"), OwnershipClass::Borrowed);
    assert_eq!(cls("local"), OwnershipClass::Escaping);
}
