use std::process::Command;

#[test]
fn new_project_runs_and_tests_without_naming_a_file() {
    let base = std::env::temp_dir().join(format!("kreal-new-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir(&base).expect("temp dir");
    let kreal = |dir: &std::path::Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_kreal"))
            .args(args)
            .current_dir(dir)
            .output()
            .expect("run kreal")
    };

    assert!(kreal(&base, &["new", "demo"]).status.success());
    let project = base.join("demo");
    let run = kreal(&project, &["run"]);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "Hello, world!\n");
    assert!(kreal(&project, &["test"]).status.success());

    std::fs::write(project.join("main.kr"), "print 1\n").expect("edit");
    assert!(!kreal(&base, &["new", "demo"]).status.success());
    let kept = std::fs::read_to_string(project.join("main.kr")).expect("read");
    assert_eq!(kept, "print 1\n", "an existing project is left alone");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn fmt_reindents_without_touching_strings() {
    let dir = std::env::temp_dir().join(format!("kreal-fmt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join("a.kr");
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/fmt.kr");
    let fmt = |flag: &str| {
        Command::new(env!("CARGO_BIN_EXE_kreal"))
            .args(["run", "--allow-fs", script, "--", flag])
            .arg(&file)
            .output()
            .expect("run fmt")
    };

    let messy = "when f(xs):  \r\n  text = \"keep  \n   this end {len(\"}\")}  \"\r\nxs.each(when(x):\nif x: print x end # end (\nend)\n      return [\ntext,\n]\nend\n\n\n";
    let tidy = "when f(xs):\n    text = \"keep  \n   this end {len(\"}\")}  \"\n    xs.each(when(x):\n        if x: print x end # end (\n    end)\n    return [\n        text,\n    ]\nend\n";
    std::fs::write(&file, messy).expect("write");
    assert!(!fmt("--check").status.success());
    assert!(fmt("--write").status.success());
    assert_eq!(std::fs::read_to_string(&file).expect("read"), tidy);
    assert!(fmt("--check").status.success(), "formatting is stable");

    let broken = "if true:\n  print 1\n";
    std::fs::write(&file, broken).expect("write");
    assert!(!fmt("--write").status.success());
    assert_eq!(std::fs::read_to_string(&file).expect("read"), broken);

    let _ = std::fs::remove_dir_all(&dir);
}
