//! Heap limits, byte-driven collection, and equality on shared or deep data.

use kreal::vm::Vm;
use kreal::{BufferHost, compile_source};

fn run(source: &str, limit_mb: usize) -> (Result<(), String>, String, kreal::GcStats) {
    let program = compile_source(source).expect("compile");
    let entry = program.entry_func;
    let mut vm = Vm::new(program);
    vm.set_memory_limit(limit_mb << 20);
    let mut host = BufferHost::new();
    let result = vm.run_func(entry, &mut host);
    let result = result.map(|_| ()).map_err(|e| e.to_string());
    (result, host.output, vm.gc_stats())
}

#[test]
fn runaway_programs_stop_with_an_error() {
    for body in [
        "s = \"abcdefgh\"\nwhile true: s = s + s end\n",
        "l = []\nwhile true: l.add(1) end\n",
        "l = []\nwhile true: l.add([1]) end\n",
        "l = []\nwhile true: l.add(range(100000)) end\n",
        "m = {}\ni = 0\nwhile true:\n    m[\"key{i}\"] = i\n    i += 1\nend\n",
        "l = []\nwhile true: l.add(\"a text that is too long to be stored inline {len(l)}\") end\n",
    ] {
        let (result, _, _) = run(body, 16);
        let err = result.expect_err(body);
        assert!(err.contains("Memory limit (16 MB)"), "{body}: {err}");
        assert!(!err.contains("line 0"), "{body}: {err}");
    }
}

#[test]
fn a_program_can_recover_from_the_limit() {
    let src = r#"
caught = 0
for each round in range(5):
    l = []
    try:
        while true: l.add("a text that is too long to be stored inline {len(l)}") end
    catch e:
        caught += 1
    end
end
print caught
"#;
    let (result, out, _) = run(src, 16);
    result.expect("every round recovers");
    assert_eq!(out, "5\n");
}

#[test]
fn big_garbage_is_collected_long_before_the_object_count_would() {
    // 300 MB of short-lived text under a 48 MB limit, using few objects.
    let src = r#"
s = "x"
for each i in range(20): s = s + s end
n = 0
for each i in range(300):
    t = s + "y"
    n += len(t)
end
print n
"#;
    let (result, out, stats) = run(src, 48);
    result.expect("garbage must not count against the limit");
    assert_eq!(out, "314573100\n");
    assert!(stats.collections >= 5, "{stats:?}");
}

#[test]
fn equality_is_exact_and_fast_on_deep_and_shared_data() {
    let src = r#"
when deep(n, last):
    l = [last]
    for each i in range(n): l = [l] end
    return l
end
when shared(n, last):
    l = [last]
    for each i in range(n): l = [l, l] end
    return l
end
print [deep(5000, 1) == deep(5000, 1), deep(5000, 1) == deep(5000, 2)]
print [shared(60, 1) == shared(60, 1), shared(60, 1) == shared(60, 2)]
print deep(5000, 1) == deep(4999, 1)
a = {k: 1}
a.next = a
b = {k: 1}
b.next = {k: 1, next: b}
print a == b
"#;
    let (result, out, _) = run(src, 64);
    result.expect("equality");
    assert_eq!(out, "[true, false]\n[true, false]\nfalse\ntrue\n");
}
