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
    assert!(kreal(&lib_dir, &["test", "lib.kr"]).status.success());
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
