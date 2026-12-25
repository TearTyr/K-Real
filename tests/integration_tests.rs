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
