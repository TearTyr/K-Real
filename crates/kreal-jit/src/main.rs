//! `kreal-jit FILE.kr`: run a program with integer functions compiled to
//! native code. Everything else runs in the normal VM.

#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn run(path: &str) -> Result<(), String> {
    let source = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let program = kreal::compile_source(&source).map_err(|e| e.to_string())?;
    let entry = program.entry_func;
    let native = kreal_jit::native::Native::new(&program);
    let mut vm = kreal::vm::Vm::new(program);
    vm.set_entry_path(Some(path.to_string()));
    vm.set_native(Box::new(native));
    vm.run_func(entry, &mut kreal::NativeHost::new())
        .map(|_| ())
        .map_err(|e| vm.format_diagnostic(&e, Some(&source)))
}

#[cfg(not(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
fn run(_path: &str) -> Result<(), String> {
    Err("kreal-jit needs Linux or Android on x86-64 or ARM64".to_string())
}

fn main() -> std::process::ExitCode {
    let mut args = std::env::args().skip(1);
    let (Some(path), None) = (args.next(), args.next()) else {
        eprintln!("usage: kreal-jit FILE.kr");
        return std::process::ExitCode::from(2);
    };
    match run(&path) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{}", message.trim_end_matches('\n'));
            std::process::ExitCode::FAILURE
        }
    }
}
