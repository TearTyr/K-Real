//! Growable text must never change a value somebody else holds, and removing
//! map keys must keep order. Both are also checked for quadratic behaviour.

use std::time::{Duration, Instant};

fn run(source: &str) -> String {
    let mut host = kreal::BufferHost::new();
    kreal::run_source(source, &mut host).expect("run");
    host.output
}

#[test]
fn appending_never_changes_an_older_copy() {
    let out = run(r#"
base = ""
for each i in range(300): base += "x" end
a = base + "1"
b = base + "2"
c = a + "3"
d = a + "4"
keep = c
c += "5"
c += "6"
print [a.slice(299), b.slice(299), keep.slice(299), c.slice(299), d.slice(299)]
print [len(base), len(a), len(c), a == b, a + "3" == keep, keep in [c, keep]]
m = {}
m[c] = 1
print [m.has(c), m.has(keep), c.starts_with(keep), c.replace("x", "")]
"#);
    assert_eq!(
        out,
        "[\"x1\", \"x2\", \"x13\", \"x1356\", \"x14\"]\n\
         [300, 301, 304, false, true, true]\n[true, false, true, \"1356\"]\n"
    );
}

#[test]
fn text_methods_accept_views_of_the_same_buffer() {
    let out = run(r#"
use json
s = "é"
for each i in range(200): s += "ab" end
t = s
s += "cd"
print [s.contains(t), t.contains(s), s.replace(t, "-"), s.split(t), len(s), len(t)]
j = "["
for each i in range(200): j += "1," end
k = j + "2]"
print [len(json.parse(k)), json.stringify(k).ends_with("2]\"")]
"#);
    assert_eq!(
        out,
        "[true, false, \"-cd\", [\"\", \"cd\"], 403, 401]\n[201, true]\n"
    );
}

#[test]
fn looping_over_text_yields_whole_characters() {
    let out = run("n = []\nfor each c in \"aé😀a\": n.add(c) end\nprint [n, n[0] == n[3]]\n");
    assert_eq!(out, "[[\"a\", \"é\", \"😀\", \"a\"], true]\n");
}

#[test]
fn removed_keys_leave_the_rest_in_order() {
    let out = run(r#"
m = {}
for each i in range(500): m["k{i}"] = i end
for each i in range(500):
    if i % 7 != 0: assert m.remove("k{i}") == i end
end
m["k1"] = "back"
want = []
for each i in range(500):
    if i % 7 == 0: want.add(i) end
end
want.add("back")
assert m.values() == want
assert len(m) == len(want) and len(m.keys()) == len(want)
assert m.get("k7") == 7 and m.get("k8") is none and not m.has("k9")
copy = {}
for each k in m: copy[k] = m[k] end
assert copy == m
for each k in m.keys(): m.remove(k) end
print [len(m), m, m.remove("k7")]
"#);
    assert_eq!(out, "[0, {}, none]\n");
}

#[test]
fn building_text_and_emptying_maps_is_not_quadratic() {
    // Quadratic versions of these take minutes even in a release build.
    let start = Instant::now();
    let out = run(r#"
s = ""
for each i in range(300000): s = s + "0123456789" end
m = {}
for each i in range(100000): m[text(i)] = i end
for each i in range(100000): m.remove(text(i)) end
print [len(s), len(m)]
"#);
    assert_eq!(out, "[3000000, 0]\n");
    assert!(start.elapsed() < Duration::from_secs(60));
}
