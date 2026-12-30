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
