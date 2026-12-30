//! Phase 5: the K-Real applications under `apps/` are real programs, so CI runs
//! their built-in tests and drives each one end to end through the binary.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn repo(rel: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(rel)
        .to_string_lossy()
        .into_owned()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("kreal-apps-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        Scratch(dir)
    }

    fn file(&self, name: &str, body: &str) {
        std::fs::write(self.0.join(name), body).expect("write fixture");
    }

    fn app(&self, script: &str, args: &[&str], stdin: &str) -> Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_kreal"))
            .current_dir(&self.0)
            .args(["run", "--allow-fs", "--fuel", "50000000"])
            .arg(repo(script))
            .arg("--")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn kreal");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(stdin.as_bytes())
            .expect("feed stdin");
        child.wait_with_output().expect("wait for kreal")
    }

    fn ok(&self, script: &str, args: &[&str], stdin: &str) -> String {
        let out = self.app(script, args, stdin);
        assert!(
            out.status.success(),
            "{script} {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn every_app_and_library_passes_its_own_tests() {
    let files = [
        "apps/lib/cli.kr",
        "apps/lib/coll.kr",
        "apps/lib/csv.kr",
        "apps/lib/io.kr",
        "apps/lib/str.kr",
        "apps/lib/table.kr",
        "apps/lib/timefmt.kr",
        "apps/lib/ui.kr",
        "apps/textkit.kr",
        "apps/csvq.kr",
        "apps/todo.kr",
        "apps/calc.kr",
        "apps/devkit.kr",
        "apps/uidemo.kr",
        "tools/ndjson.kr",
    ];
    for file in files {
        let out = Command::new(env!("CARGO_BIN_EXE_kreal"))
            .arg("test")
            .arg(repo(file))
            .output()
            .expect("run kreal test");
        assert!(
            out.status.success(),
            "{file}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn textkit_reads_files_and_stdin() {
    let s = Scratch::new();
    s.file("in.txt", "b\na\nb\n");
    let app = "apps/textkit.kr";
    assert_eq!(s.ok(app, &["sort", "in.txt", "--unique"], ""), "a\nb\n");
    assert_eq!(s.ok(app, &["grep", "a", "-", "-n"], "x\na\n"), "2:a\n");
    s.ok(app, &["sort", "in.txt", "--out", "out.txt"], "");
    let written = std::fs::read_to_string(s.0.join("out.txt")).expect("out.txt");
    assert_eq!(written, "a\nb\nb\n");
}

#[test]
fn csvq_queries_and_fails_cleanly() {
    let s = Scratch::new();
    s.file("s.csv", "name,score\nann,9\nbo,10\n");
    let app = "apps/csvq.kr";
    let args = [
        "show", "s.csv", "--sort", "score", "--desc", "--format", "csv",
    ];
    assert_eq!(s.ok(app, &args, ""), "name,score\nbo,10\nann,9\n");
    let bad = s.app(app, &["show", "s.csv", "--where", "nope=1"], "");
    assert_eq!(bad.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad.stderr).starts_with("csvq: bad_column"));
}

#[test]
fn todo_persists_between_runs_and_has_a_repl() {
    let s = Scratch::new();
    let app = "apps/todo.kr";
    s.ok(app, &["add", "ship it", "--tag", "work"], "");
    s.ok(app, &["done", "1"], "");
    assert!(s.ok(app, &["stats"], "").contains("done: 1"));
    let session = s.ok(app, &["repl"], "add \"two words\"\nbogus\nlist\n");
    assert!(session.contains("Added #2: two words"));
    assert!(session.contains("Unknown command 'bogus'"));
    assert!(session.trim_end().ends_with("bye"));
}

#[test]
fn calc_evaluates_and_stops_at_end_of_input() {
    let s = Scratch::new();
    let app = "apps/calc.kr";
    assert_eq!(s.ok(app, &["eval", "2 + 3 * 4"], ""), "14\n");
    let session = s.ok(app, &["repl"], "r = 5\nr * 2\n");
    assert!(session.contains("calc> 5\ncalc> 10\n"), "{session}");
    assert_eq!(s.app(app, &["eval", "1 /"], "").status.code(), Some(2));
}

#[test]
fn devkit_walks_a_real_directory() {
    let s = Scratch::new();
    std::fs::create_dir_all(s.0.join("p/sub")).expect("mkdir");
    s.file("p/a.kr", "# TODO: x\n");
    s.file("p/sub/b.kr", "# TODO: x\n");
    let app = "apps/devkit.kr";
    assert!(s.ok(app, &["tree", "p"], "").contains("1 dir, 2 files"));
    assert!(s.ok(app, &["todos", "p"], "").contains("2 notes"));
    assert!(s.ok(app, &["dupes", "p"], "").contains("  =  "));
}

#[test]
fn uidemo_draws_frames_and_takes_keys() {
    let s = Scratch::new();
    let app = "apps/uidemo.kr";
    let first = s.ok(app, &["show"], "");
    assert!(first.contains("3 of 3 left to buy"), "{first}");
    let after = s.ok(app, &["play", "tab", "enter", "tab"], "");
    assert!(
        after.contains("(x) Rice") && after.contains("[>Buy<]"),
        "{after}"
    );
    let repl = s.ok(app, &["repl"], "tap 28 4\nnope\nquit\n");
    assert!(
        repl.contains("(x) Eggs") && repl.contains("Unknown key 'nope'"),
        "{repl}"
    );
    assert_eq!(s.app(app, &["bad"], "").status.code(), Some(2));
}
