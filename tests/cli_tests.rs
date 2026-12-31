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

#[test]
fn init_templates_and_doctor_work() {
    let base = std::env::temp_dir().join(format!("kreal-p4-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("temp dir");
    let kreal = |dir: &std::path::Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_kreal"))
            .args(args)
            .current_dir(dir)
            .output()
            .expect("run kreal")
    };

    let init_dir = base.join("existing");
    std::fs::create_dir(&init_dir).expect("init dir");
    assert!(kreal(&init_dir, &["init"]).status.success());
    assert!(init_dir.join("kreal.toml").is_file());
    assert!(init_dir.join(".gitignore").is_file());
    assert!(init_dir.join("main.kr").is_file());
    std::fs::write(init_dir.join("main.kr"), "print 42\n").expect("edit");
    assert!(kreal(&init_dir, &["init"]).status.success());
    let kept = std::fs::read_to_string(init_dir.join("main.kr")).expect("read");
    assert_eq!(kept, "print 42\n", "kreal init must not overwrite");

    assert!(
        kreal(&base, &["new", "--template", "cli", "demo_cli"])
            .status
            .success()
    );
    let cli_dir = base.join("demo_cli");
    assert!(kreal(&cli_dir, &["check", "main.kr"]).status.success());
    assert!(kreal(&cli_dir, &["test"]).status.success());
    let greet = kreal(&cli_dir, &["run", "--", "Kai"]);
    assert_eq!(String::from_utf8_lossy(&greet.stdout), "Hello, Kai!\n");

    assert!(
        kreal(&base, &["new", "--template", "lib", "demo_lib"])
            .status
            .success()
    );
    let lib_dir = base.join("demo_lib");
    assert!(kreal(&lib_dir, &["check", "lib.kr"]).status.success());
    assert!(kreal(&lib_dir, &["test"]).status.success());
    assert!(
        !kreal(&base, &["new", "--template", "bad", "demo_bad"])
            .status
            .success()
    );

    let doc = kreal(&base, &["doctor"]);
    assert!(doc.status.success());
    let doc_out = String::from_utf8_lossy(&doc.stdout);
    for needle in ["K-Real doctor", "platform:", "python3:", "git:"] {
        assert!(doc_out.contains(needle), "missing {needle}: {doc_out}");
    }

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ndjson_tool_validates_filters_selects_and_reports_stats() {
    let dir = std::env::temp_dir().join(format!("kreal-p5-ndjson-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/ndjson.kr");
    let data = dir.join("events.ndjson");
    let out_file = dir.join("errs.ndjson");
    std::fs::write(
        &data,
        "{\"level\":\"info\",\"meta\":{\"svc\":\"api\"},\"ms\":12}\n\
         {\"level\":\"error\",\"meta\":{\"svc\":\"db\"},\"ms\":90}\n\
         {\"level\":\"error\",\"meta\":{\"svc\":\"api\"},\"ms\":45}\n",
    )
    .expect("write sample");

    let kreal = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_kreal"))
            .args(args)
            .output()
            .expect("run kreal")
    };

    assert!(kreal(&["check", script]).status.success());
    assert!(kreal(&["test", script]).status.success());

    let val = kreal(&[
        "run",
        "--allow-fs",
        script,
        "--",
        "validate",
        data.to_str().expect("utf8 path"),
    ]);
    assert!(val.status.success());
    assert_eq!(
        String::from_utf8_lossy(&val.stdout),
        format!("OK: 3 records valid in {}\n", data.display())
    );

    let filt = kreal(&[
        "run",
        "--allow-fs",
        script,
        "--",
        "filter",
        data.to_str().expect("utf8 path"),
        "level=error",
        "--fields",
        "level,meta.svc",
        "--out",
        out_file.to_str().expect("utf8 path"),
    ]);
    assert!(filt.status.success());
    assert_eq!(
        std::fs::read_to_string(&out_file).expect("read filtered"),
        "{\"level\":\"error\",\"meta.svc\":\"db\"}\n{\"level\":\"error\",\"meta.svc\":\"api\"}\n"
    );

    let sel = kreal(&[
        "run",
        "--allow-fs",
        script,
        "--",
        "select",
        data.to_str().expect("utf8 path"),
        "level,meta.svc",
        "--tsv",
    ]);
    assert!(sel.status.success());
    assert_eq!(
        String::from_utf8_lossy(&sel.stdout),
        "level\tmeta.svc\ninfo\tapi\nerror\tdb\nerror\tapi\n"
    );

    let stats = kreal(&[
        "run",
        "--allow-fs",
        script,
        "--",
        "stats",
        data.to_str().expect("utf8 path"),
        "meta.svc",
        "--json",
    ]);
    assert!(stats.status.success());
    let stats_out = String::from_utf8_lossy(&stats.stdout);
    assert!(stats_out.contains("\"total\":3"), "{stats_out}");
    assert!(
        stats_out.contains("\"counts\":{\"api\":2,\"db\":1}"),
        "{stats_out}"
    );

    let bad = dir.join("bad.ndjson");
    std::fs::write(&bad, "{\"ok\":true}\n{bad\n").expect("write bad");
    let bad_run = kreal(&[
        "run",
        "--allow-fs",
        script,
        "--",
        "validate",
        bad.to_str().expect("utf8 path"),
    ]);
    assert!(!bad_run.status.success());
    assert!(
        String::from_utf8_lossy(&bad_run.stderr).contains("bad.ndjson:2:"),
        "{}",
        String::from_utf8_lossy(&bad_run.stderr)
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sys_exit_code_and_multifile_build_cache() {
    let dir = std::env::temp_dir().join(format!("kreal-ab-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");

    let exit_kr = dir.join("exit.kr");
    std::fs::write(
        &exit_kr,
        "use sys\nprint \"out\"\nsys.eprint(\"err\")\nsys.exit(42)\n",
    )
    .expect("write exit");
    let erun = Command::new(env!("CARGO_BIN_EXE_kreal"))
        .args(["run", exit_kr.to_str().expect("utf8")])
        .output()
        .expect("run exit");
    assert_eq!(erun.status.code(), Some(42));
    assert_eq!(String::from_utf8_lossy(&erun.stdout), "out\n");
    assert_eq!(String::from_utf8_lossy(&erun.stderr), "err\n");

    let helper = dir.join("helper.kr");
    let main_kr = dir.join("main.kr");
    let cache = dir.join("cache");
    let out1 = dir.join("out1.gec");
    let out2 = dir.join("out2.gec");
    let out3 = dir.join("out3.gec");
    std::fs::write(&helper, "when val():\n    return 1\nend\n").expect("write helper");
    std::fs::write(&main_kr, "use \"./helper.kr\"\nprint helper.val()\n").expect("write main");

    let run_build = |out: &std::path::Path| {
        Command::new(env!("CARGO_BIN_EXE_kreal"))
            .args([
                "build",
                "--cache",
                cache.to_str().expect("utf8"),
                main_kr.to_str().expect("utf8"),
                "-o",
                out.to_str().expect("utf8"),
            ])
            .output()
            .expect("build")
    };
    assert!(run_build(&out1).status.success());
    assert!(run_build(&out2).status.success());
    assert_eq!(
        std::fs::read(&out1).expect("read1"),
        std::fs::read(&out2).expect("read2")
    );
    let has_deps = std::fs::read_dir(&cache)
        .expect("read cache")
        .filter_map(Result::ok)
        .any(|e| e.path().extension().and_then(|x| x.to_str()) == Some("deps"));
    assert!(has_deps, "expected .deps manifest in cache");

    std::fs::write(&helper, "when val():\n    return 9\nend\n").expect("update helper");
    assert!(run_build(&out3).status.success());
    let run3 = Command::new(env!("CARGO_BIN_EXE_kreal"))
        .args(["run", out3.to_str().expect("utf8")])
        .output()
        .expect("run out3");
    assert!(run3.status.success());
    assert_eq!(String::from_utf8_lossy(&run3.stdout), "9\n");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn commands_use_the_manifest_entry() {
    let dir = std::env::temp_dir().join(format!("kreal-entry-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).expect("temp dir");
    let kreal = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_kreal"))
            .args(args)
            .current_dir(&dir)
            .output()
            .expect("run kreal");
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).expect("write");

    // Without a manifest the entry is main.kr.
    write("main.kr", "print \"main\"\n");
    assert_eq!(kreal(&["run"]).1, "main\n");

    write(
        "kreal.toml",
        "name = \"demo\"\nversion = \"0.1.0\"\nentry = \"src/app.kr\"\nedtion = \"x\"\n",
    );
    write(
        "src/app.kr",
        "use sys\n# Doubles a number.\nwhen dbl(n):\n    return n * 2\nend\nprint sys.args()\nexample dbl(2) == 4\n",
    );
    assert_eq!(kreal(&["run", "--", "a"]).1, "[\"a\"]\n");
    assert!(kreal(&["test"]).1.contains("1 passed, 0 failed"));
    assert_eq!(kreal(&["check"]).1, "OK: src/app.kr\n");
    assert!(
        kreal(&["doc"])
            .1
            .contains("### `dbl(n)`\n\nDoubles a number.")
    );
    assert_eq!(kreal(&["run", "main.kr"]).1, "main\n", "a named file wins");

    // `--changed` rewrites the output only when it differs.
    assert_eq!(kreal(&["build", "--changed"]).1, "Built src/app.gec\n");
    assert_eq!(
        kreal(&["build", "--changed"]).1,
        "Up to date: src/app.gec\n"
    );
    assert!(
        kreal(&["build", "--changed", "--json"])
            .1
            .contains("\"changed\":false,\"ok\":true")
    );
    write("src/app.kr", "print \"new\"\n");
    assert_eq!(kreal(&["build", "--changed"]).1, "Built src/app.gec\n");
    assert_eq!(kreal(&["run", "src/app.gec"]).1, "new\n");

    // `clean` removes build output and nothing else.
    write(".kreal/cache/keep.txt", "mine");
    write("other.gec", "not from this project's entry");
    let dry = kreal(&["clean", "--dry-run"]).1;
    assert!(dry.contains("Would remove src/app.gec"), "{dry}");
    assert!(dir.join("src/app.gec").exists());
    assert!(kreal(&["clean"]).0);
    assert!(!dir.join("src/app.gec").exists());
    let left: Vec<_> = std::fs::read_dir(dir.join(".kreal/cache"))
        .expect("cache dir")
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(left, ["keep.txt"]);
    assert!(dir.join("other.gec").exists() && dir.join("src/app.kr").exists());
    std::fs::remove_file(dir.join(".kreal/cache/keep.txt")).expect("remove");
    assert_eq!(kreal(&["clean"]).1, "Nothing to clean.\n");
    assert!(!dir.join(".kreal").exists());

    // `doctor` reports the project, unused keys and problems.
    let (ok, text, _) = kreal(&["doctor"]);
    assert!(ok && text.contains("[ok] project: demo 0.1.0"), "{text}");
    assert!(text.contains("line 4: 'edtion' is not used"), "{text}");
    std::fs::remove_file(dir.join("src/app.kr")).expect("remove");
    let (ok, text, _) = kreal(&["doctor", "--json"]);
    assert!(!ok && text.contains("\"name\":\"entry\",\"status\":\"error\""));
    assert!(text.trim_end().ends_with(concat!(
        "\"ok\":false,\"version\":\"",
        env!("CARGO_PKG_VERSION"),
        "\"}"
    )));

    // A broken manifest stops the command and names the line.
    write("kreal.toml", "name = \"demo\"\nentry = app.kr\n");
    let (ok, _, err) = kreal(&["run"]);
    assert!(
        !ok && err.contains("line 2:1") && err.contains("kreal.toml"),
        "{err}"
    );
    std::fs::remove_file(dir.join("kreal.toml")).expect("remove");
    assert!(!kreal(&["clean"]).0, "clean needs a manifest");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn json_mode_reports_errors_as_json() {
    let dir = std::env::temp_dir().join(format!("kreal-json-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    std::fs::write(dir.join("bad.kr"), "x = 1\nprint (\n").expect("write");
    std::fs::write(dir.join("boom.kr"), "x = 1\nraise \"boom\"\n").expect("write");
    for (cmd, file, kind) in [
        ("check", "bad.kr", "ParseError"),
        ("build", "bad.kr", "ParseError"),
        ("test", "bad.kr", "ParseError"),
        ("test", "boom.kr", "RuntimeError"),
        ("build", "none.kr", "IoError"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_kreal"))
            .args([cmd, "--json", file])
            .current_dir(&dir)
            .output()
            .expect("run kreal");
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(!out.status.success(), "{cmd} {file}");
        assert!(
            text.contains(&format!("\"kind\":\"{kind}\""))
                && text.contains("\"ok\":false")
                && text.contains(&format!("\"path\":\"{file}\"")),
            "{cmd} {file}: {text}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
