//! `input()` at end of input, `sys.write`, `kreal fmt` and `use py`.

use std::io::Write;
use std::process::{Command, Output, Stdio};

struct Script(std::path::PathBuf);

impl Script {
    fn new(name: &str, source: &str) -> Self {
        let file = format!("kreal-bridge-{}-{name}.kv", std::process::id());
        let path = std::env::temp_dir().join(file);
        std::fs::write(&path, source).expect("write script");
        Script(path)
    }

    fn kreal(&self, args: &[&str], stdin: &str) -> Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_kreal"))
            .args(args)
            .arg(&self.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn kreal");
        // A program that stops early closes the pipe, which is fine here.
        let _ = child
            .stdin
            .take()
            .expect("stdin")
            .write_all(stdin.as_bytes());
        child.wait_with_output().expect("wait")
    }

    fn ok(&self, args: &[&str], stdin: &str) -> String {
        let out = self.kreal(args, stdin);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{err}");
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n")
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn has_python() -> bool {
    ["python3", "python"].iter().any(|p| {
        Command::new(p)
            .arg("-V")
            .output()
            .is_ok_and(|o| o.status.success())
    })
}

#[test]
fn input_returns_none_at_end_and_write_adds_no_newline() {
    let s = Script::new(
        "eof",
        "use sys\nsys.write(\"a\")\nsys.write(\"b\\n\")\nprint [input(), input(), input()]\n",
    );
    assert_eq!(s.ok(&["run"], "x\n\n"), "ab\n[\"x\", \"\", none]\n");
}

#[test]
fn fmt_checks_then_writes() {
    let s = Script::new("fmt", "when f():\nreturn 1\nend\n");
    assert!(!s.kreal(&["fmt", "--check"], "").status.success());
    s.ok(&["fmt", "--write"], "");
    s.ok(&["fmt", "--check"], "");
    let got = std::fs::read_to_string(&s.0).expect("read");
    assert_eq!(got, "when f():\n    return 1\nend\n");
}

#[test]
fn py_needs_permission() {
    let s = Script::new("deny", "use py\nprint py.call(\"math.pi\")\n");
    let out = s.kreal(&["run"], "");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--allow-py"));
}

#[test]
fn py_calls_values_errors_and_keywords() {
    if !has_python() {
        return;
    }
    let s = Script::new(
        "py",
        r#"use py
print py.call("math.floor", [2.5])
print py.call("sorted", [[1, 3, 2]], {reverse: true})
print py.call("print", ["noise"])
print py.call("str", ["a\nb"])
try:
    py.call("int", ["x"])
catch err:
    print err.contains("python: ValueError")
end
print py.call("len", [[1]])
"#,
    );
    let out = s.ok(&["run", "--allow-py"], "");
    assert_eq!(out, "2\n[3, 2, 1]\nnone\na\nb\ntrue\n1\n");
}

#[test]
fn py_objects_stay_in_python_behind_handles() {
    if !has_python() {
        return;
    }
    let s = Script::new(
        "handles",
        r#"use py
d = py.call("datetime.date", [2026, 12, 31])
print [d.type, py.method(d, "isoformat"), py.get(d, "year")]
first = py.method(d, "replace", [], {day: 1})
print py.call("str", [py.call("operator.sub", [d, first])])
print py.call("str", [py.call("pow", [2, 100])])
py.release(d)
try:
    py.get(d, "year")
catch err:
    print err.contains("released")
end
"#,
    );
    assert_eq!(
        s.ok(&["run", "--allow-py"], ""),
        "[\"date\", \"2026-12-31\", 2026]\n30 days, 0:00:00\n\
         1267650600228229401496703205376\ntrue\n"
    );
}

#[test]
fn python_cannot_disturb_the_protocol() {
    if !has_python() {
        return;
    }
    // `input` must see an empty stdin, not the bridge's own requests.
    let s = Script::new(
        "stdio",
        r#"use py
try:
    py.call("input")
catch err:
    print err.contains("EOFError")
end
py.call("os.system", ["echo noise"])
print py.call("len", ["still fine"])
"#,
    );
    assert_eq!(s.ok(&["run", "--allow-py"], ""), "true\n10\n");
}

#[test]
fn a_dead_python_is_an_error_not_a_hang() {
    if !has_python() {
        return;
    }
    let s = Script::new(
        "dead",
        r#"use py
for each i in range(2):
    try:
        py.call("os._exit", [3])
    catch err:
        print err.contains("Python process stopped")
    end
end
"#,
    );
    assert_eq!(s.ok(&["run", "--allow-py"], ""), "true\ntrue\n");
}

#[test]
fn a_timeout_stops_a_stuck_call() {
    if !has_python() {
        return;
    }
    let s = Script::new(
        "timeout",
        r#"use py
py.timeout(0.5)
print py.call("abs", [-2])
try:
    py.call("time.sleep", [60])
catch err:
    print err.contains("Python process stopped")
end
"#,
    );
    let start = std::time::Instant::now();
    assert_eq!(s.ok(&["run", "--allow-py"], ""), "2\ntrue\n");
    assert!(start.elapsed().as_secs() < 30);
}

#[test]
fn needs_functions_must_declare_py() {
    let body = "    py.call(\"math.pi\")\nend\n";
    let bad = Script::new("cap", &format!("use py\nwhen f() needs {{io}}:\n{body}"));
    assert!(!bad.kreal(&["check"], "").status.success());
    let good = Script::new("cap2", &format!("use py\nwhen f() needs {{py}}:\n{body}"));
    good.ok(&["check"], "");
}
