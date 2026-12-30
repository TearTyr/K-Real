#![forbid(unsafe_code)]

use std::fs;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use kreal::bundle::compile_bundle;
use kreal::error::KError;
use kreal::gec::{decode_gec, encode_gec, is_gec_bytes};
use kreal::lexer::Lexer;
use kreal::token::TokenKind;
use kreal::value::Value;
use kreal::{Host, NativeHost, Session, disassemble_source};
use kreal::{dump, parser};

const VERSION: &str = env!("CARGO_PKG_VERSION");

struct RunConfig<'a> {
    path: &'a str,
    allow_fs: bool,
    allow_env: bool,
    allow_py: bool,
    fuel: Option<u64>,
    max_memory: usize,
    script_args: Vec<String>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match dispatch_exit(&args) {
        Ok(code) => code,
        Err(msg) => {
            eprint!("{msg}");
            if !msg.ends_with('\n') {
                eprintln!();
            }
            ExitCode::FAILURE
        }
    }
}

fn dispatch_exit(args: &[String]) -> Result<ExitCode, String> {
    if args.get(1).map(String::as_str) == Some("run") {
        let cfg = parse_run_args(&args[2..]).map_err(|e| e.to_string())?;
        let bytes = fs::read(cfg.path)
            .map_err(|e| format!("IoError — Could not read '{}': {e}", cfg.path))?;
        let mut host =
            NativeHost::with_entry(cfg.allow_fs, cfg.allow_env, cfg.script_args, Some(cfg.path));
        host.allow_py(cfg.allow_py);
        host.buffer_if_piped();
        let (program, source) =
            if is_gec_bytes(&bytes) || cfg.path.ends_with(".gec") || cfg.path.ends_with(".krc") {
                (decode_gec(&bytes).map_err(|e| e.to_string())?, None)
            } else {
                let src = String::from_utf8(bytes)
                    .map_err(|_| format!("IoError — '{}' is not valid UTF-8", cfg.path))?;
                let prog = kreal::compile_source(&src).map_err(|e| e.to_string())?;
                (prog, Some(src))
            };
        let entry = program.entry_func;
        let mut vm = kreal::vm::Vm::new(program);
        vm.set_fuel(cfg.fuel);
        vm.set_memory_limit(cfg.max_memory);
        vm.set_entry_path(Some(cfg.path.to_string()));
        return match vm.run_func(entry, &mut host) {
            Ok(_) => Ok(ExitCode::SUCCESS),
            Err(err) => match err.exit_code() {
                Some(code) => Ok(ExitCode::from(code as u8)),
                None => Err(vm.format_diagnostic(&err, source.as_deref())),
            },
        };
    }
    dispatch(args).map(|()| ExitCode::SUCCESS)
}

/// The formatter is `tools/fmt.kr`, built into the binary.
const FMT_SOURCE: &str = include_str!("../tools/fmt.kr");

fn run_fmt_cmd(rest: &[String]) -> Result<(), String> {
    if rest.is_empty() {
        return Err("Usage: kreal fmt [--write | --check] file.kr...".to_string());
    }
    let program = kreal::compile_source(FMT_SOURCE).map_err(|e| e.to_string())?;
    let mut host = NativeHost::configured(true, false, rest.to_vec());
    host.buffer_if_piped();
    let entry = program.entry_func;
    let mut vm = kreal::vm::Vm::new(program);
    vm.run_func(entry, &mut host)
        .map(|_| ())
        .map_err(|e| vm.format_diagnostic(&e, None))
}

fn dispatch(args: &[String]) -> Result<(), String> {
    match args.get(1).map(String::as_str) {
        Some("test") => run_test_cmd(&args[2..]),
        Some("fmt") => run_fmt_cmd(&args[2..]),
        Some("new") => new_project(&args[2..]),
        Some("init") => init_project(&args[2..]),
        Some("doctor") => run_doctor(&args[2..]),
        Some("build") => {
            let (input, output, target, json, cache_dir) =
                parse_build_args(&args[2..]).map_err(|e| e.to_string())?;
            let src = read_file(input).map_err(|e| e.to_string())?;
            let bytes = build_bytes(input, &src, target, cache_dir)?;
            let nbytes = bytes.len();
            fs::write(&output, bytes)
                .map_err(|e| format!("IoError — Could not write '{output}': {e}"))?;
            #[cfg(unix)]
            if matches!(target, "elf-arm64" | "elf-x64") {
                use std::os::unix::fs::PermissionsExt;
                let perms = fs::Permissions::from_mode(0o755);
                fs::set_permissions(&output, perms)
                    .map_err(|e| format!("IoError — Could not chmod '{output}': {e}"))?;
            }
            if json {
                let mut out = format!("{{\"bytes\":{nbytes},\"ok\":true,\"output\":");
                kreal::json::push_json_string(&mut out, &output, 0).map_err(|e| e.to_string())?;
                println!("{out},\"target\":\"{target}\"}}");
            } else {
                println!("Built {output}");
            }
            Ok(())
        }
        Some("guide") => {
            print_guide();
            Ok(())
        }
        Some("repl") => {
            let (allow_fs, allow_env) = parse_repl_args(&args[2..]).map_err(|e| e.to_string())?;
            run_repl(allow_fs, allow_env).map_err(|e| e.to_string())
        }
        Some("check") => run_check_cmd(&args[2..]),
        Some("map") => run_map_cmd(&args[2..]),
        Some("dump") => {
            let kind = match args.get(2).map(String::as_str) {
                Some(k @ ("--tokens" | "--ast" | "--ir" | "--lir" | "--asm" | "--x64")) => k,
                _ => {
                    return Err(
                        "Usage: kreal dump --tokens|--ast|--ir|--lir|--asm|--x64 <file>"
                            .to_string(),
                    );
                }
            };
            let path = args.get(3).map(String::as_str).ok_or_else(|| {
                "Usage: kreal dump --tokens|--ast|--ir|--lir|--asm|--x64 <file>".to_string()
            })?;
            if matches!(kind, "--ir" | "--lir" | "--asm" | "--x64") {
                let bytes = fs::read(path)
                    .map_err(|e| format!("IoError — Could not read '{path}': {e}"))?;
                let program =
                    if is_gec_bytes(&bytes) || path.ends_with(".gec") || path.ends_with(".krc") {
                        decode_gec(&bytes).map_err(|e| e.to_string())?
                    } else {
                        let src = String::from_utf8(bytes)
                            .map_err(|_| format!("IoError — '{path}' is not valid UTF-8"))?;
                        kreal::compile_source(&src).map_err(|e| e.to_string())?
                    };
                if kind == "--ir" {
                    print!("{}", kreal::ssa::dump_ir(&program, true));
                } else {
                    for (idx, fc) in program.funcs.iter().enumerate() {
                        if matches!(kind, "--asm" | "--x64")
                            && (idx as u32 == program.entry_func || fc.name.starts_with('<'))
                        {
                            continue;
                        }
                        let mut ssa = kreal::ssa::lower_func(fc, &program);
                        let _ = kreal::ssa::optimize(&mut ssa);
                        kreal::ssa::verify_ssa(&ssa).map_err(|e| e.to_string())?;
                        let lir = kreal::lir::lower_to_lir(&ssa);
                        if kind == "--lir" {
                            print!("{}", kreal::lir::dump_lir(&lir));
                        } else if kreal::ssa::is_native_i64_eligible(&lir.ssa) {
                            if kind == "--asm" {
                                let mc = kreal::emit_arm64::emit_arm64_func(&lir)
                                    .map_err(|e| e.to_string())?;
                                print!("{}", kreal::emit_arm64::dump_arm64_hex(&lir.name, &mc));
                            } else {
                                let mc = kreal::emit_x64::emit_x64_func(&lir)
                                    .map_err(|e| e.to_string())?;
                                print!("{}", kreal::emit_x64::dump_x64_hex(&lir.name, &mc));
                            }
                        }
                    }
                }
                return Ok(());
            }
            let src = read_file(path).map_err(|e| e.to_string())?;
            let tokens = Lexer::new(&src).tokenize().map_err(|e| e.to_string())?;
            if kind == "--tokens" {
                print!("{}", dump::tokens(&tokens));
            } else {
                let stmts = parser::parse(tokens).map_err(|e| e.to_string())?;
                print!("{}", dump::ast(&stmts));
            }
            Ok(())
        }
        Some("explain") => run_explain_cmd(&args[2..]),
        Some("dis") => {
            let path = require_path(args, "dis").map_err(|e| e.to_string())?;
            let bytes =
                fs::read(path).map_err(|e| format!("IoError — Could not read '{path}': {e}"))?;
            if is_gec_bytes(&bytes) || path.ends_with(".gec") || path.ends_with(".krc") {
                let program = decode_gec(&bytes).map_err(|e| e.to_string())?;
                print!("{}", program.disassemble());
            } else {
                let src = String::from_utf8(bytes)
                    .map_err(|_| format!("IoError — '{path}' is not valid UTF-8"))?;
                print!("{}", disassemble_source(&src).map_err(|e| e.to_string())?);
            }
            Ok(())
        }
        Some("version") | Some("--version") | Some("-V") => {
            println!("K-Real (kreal) v{VERSION}");
            Ok(())
        }
        Some("help") | Some("--help") | Some("-h") | None => {
            print_help();
            Ok(())
        }
        Some(other) => Err(format!(
            "IoError — Unknown command '{other}'. Run 'kreal help' for usage."
        )),
    }
}

const NEW_MAIN: &str = r#"when greet(name):
    return "Hello, {name}!"
end

print greet("world")

test "greet uses the name":
    assert greet("Ada") == "Hello, Ada!"
end
"#;

const NEW_CLI: &str = r#"use sys

when format_greeting(args) needs {} fails {}:
    if len(args) == 0:
        return "Hello, world!"
    end
    return "Hello, {args[0]}!"
end

print format_greeting(sys.args())

test "cli greets default and named arg":
    assert format_greeting([]) == "Hello, world!"
    assert format_greeting(["Kai"]) == "Hello, Kai!"
end
"#;

const NEW_LIB: &str = r#"when add(a, b) needs {} fails {}:
    return a + b
end

example add(2, 3) == 5

test "add handles negatives":
    assert add(-2, 5) == 3
end
"#;

fn manifest_text(name: &str, entry: &str) -> String {
    format!("name = \"{name}\"\nversion = \"0.1.0\"\nentry = \"{entry}\"\n")
}

fn dir_project_name(root: &std::path::Path) -> String {
    root.file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("kreal-app")
        .replace('"', "")
}

/// `kreal new [--template app|cli|lib] <dir>`: create a runnable starter project.
fn new_project(rest: &[String]) -> Result<(), String> {
    let usage = "Usage: kreal new [--template app|cli|lib] <dir>";
    let mut template = "app";
    let mut dir: Option<&str> = None;
    let mut iter = rest.iter();
    while let Some(arg) = iter.next() {
        if arg == "--template" {
            let t = iter.next().ok_or_else(|| usage.to_string())?;
            match t.as_str() {
                "app" | "cli" | "lib" => template = t.as_str(),
                other => {
                    return Err(format!(
                        "IoError — Unknown template '{other}'. Expected app, cli, or lib."
                    ));
                }
            }
        } else if !arg.starts_with('-') && dir.is_none() {
            dir = Some(arg.as_str());
        } else {
            return Err(usage.to_string());
        }
    }
    let dir = dir.ok_or_else(|| usage.to_string())?;
    let (entry, content) = match template {
        "cli" => ("main.kr", NEW_CLI),
        "lib" => ("lib.kr", NEW_LIB),
        _ => ("main.kr", NEW_MAIN),
    };
    let fail = |e: std::io::Error| format!("IoError — Could not create '{dir}': {e}");
    let root = std::path::Path::new(dir);
    // `create_dir` refuses an existing path, so nothing is ever overwritten.
    fs::create_dir(root).map_err(fail)?;
    let name = dir_project_name(root);
    fs::write(root.join(entry), content).map_err(fail)?;
    fs::write(root.join("kreal.toml"), manifest_text(&name, entry)).map_err(fail)?;
    fs::write(root.join(".gitignore"), "*.gec\n*.wasm\n").map_err(fail)?;
    if entry == "lib.kr" {
        println!("Created {dir} ({template}). Next: cd {dir}, then kreal test lib.kr");
    } else {
        println!("Created {dir} ({template}). Next: cd {dir}, then kreal run or kreal test");
    }
    Ok(())
}

/// `kreal init`: add `kreal.toml`, `.gitignore`, and `main.kr` if missing (never overwrites).
fn init_project(rest: &[String]) -> Result<(), String> {
    if !rest.is_empty() {
        return Err("Usage: kreal init".to_string());
    }
    let cwd = std::env::current_dir()
        .map_err(|e| format!("IoError — Could not determine current directory: {e}"))?;
    let name = dir_project_name(&cwd);
    let fail = |path: &str, e: std::io::Error| format!("IoError — Could not write '{path}': {e}");
    let mut created = Vec::new();
    let files: [(&str, String); 3] = [
        ("kreal.toml", manifest_text(&name, "main.kr")),
        (".gitignore", "*.gec\n*.wasm\n".to_string()),
        ("main.kr", NEW_MAIN.to_string()),
    ];
    for (file, body) in files {
        if !std::path::Path::new(file).exists() {
            fs::write(file, body).map_err(|e| fail(file, e))?;
            created.push(file);
        }
    }
    if created.is_empty() {
        println!("Project already initialized (nothing overwritten).");
    } else {
        println!("Initialized: {}", created.join(", "));
    }
    Ok(())
}

fn find_on_path(tool: &str) -> Option<std::path::PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(tool);
        if cand.is_file() {
            return Some(cand);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{tool}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

/// `kreal doctor`: inspect local K-Real, Termux, project, and optional ecosystem tools.
fn run_doctor(rest: &[String]) -> Result<(), String> {
    if !rest.is_empty() {
        return Err("Usage: kreal doctor".to_string());
    }
    println!("K-Real doctor v{VERSION}");
    println!(
        "  [ok] platform: {}-{}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let is_termux = std::env::var_os("TERMUX_VERSION").is_some()
        || std::env::var("PREFIX").is_ok_and(|p| p.contains("/com.termux/"));
    if is_termux {
        println!("  [ok] environment: Termux");
    } else {
        println!("  [info] environment: standard");
    }
    if let Ok(exe) = std::env::current_exe() {
        println!("  [ok] binary: {}", exe.display());
    }
    let tmp_ok = std::env::temp_dir().is_dir();
    println!(
        "  [{}] temp dir: {}",
        if tmp_ok { "ok" } else { "missing" },
        std::env::temp_dir().display()
    );
    let has_manifest = std::path::Path::new("kreal.toml").exists();
    let has_main = std::path::Path::new("main.kr").exists();
    println!(
        "  [info] project: kreal.toml={} main.kr={}",
        if has_manifest { "yes" } else { "no" },
        if has_main { "yes" } else { "no" }
    );
    for tool in [
        "git",
        "python3",
        "pip3",
        "cargo",
        "node",
        "ffmpeg",
        "kreal-jit",
    ] {
        match find_on_path(tool) {
            Some(path) => println!("  [ok] {tool}: {}", path.display()),
            None => println!("  [missing] {tool}: not found on PATH"),
        }
    }
    Ok(())
}

fn number_after(iter: &mut std::slice::Iter<'_, String>, flag: &str) -> Result<u64, KError> {
    let raw = iter
        .next()
        .ok_or_else(|| KError::io(format!("Missing numeric value after '{flag}'")))?;
    raw.parse::<u64>()
        .map_err(|_| KError::io(format!("Invalid {flag} value '{raw}'")))
}

fn parse_run_args(rest: &[String]) -> Result<RunConfig<'_>, KError> {
    let mut path: Option<&str> = None;
    let mut allow_fs = false;
    let mut allow_env = false;
    let mut allow_py = false;
    let mut fuel: Option<u64> = None;
    let mut max_memory = kreal::arena::DEFAULT_MEMORY_LIMIT;
    let mut script_args = Vec::new();
    let mut iter = rest.iter();

    while let Some(arg) = iter.next() {
        if arg == "--" {
            script_args.extend(iter.cloned());
            break;
        } else if arg == "--allow-fs" {
            allow_fs = true;
        } else if arg == "--allow-env" {
            allow_env = true;
        } else if arg == "--allow-py" {
            allow_py = true;
        } else if arg == "--fuel" {
            fuel = Some(number_after(&mut iter, "--fuel")?);
        } else if arg == "--max-memory" {
            let mb = number_after(&mut iter, "--max-memory")?;
            max_memory = usize::try_from(mb.saturating_mul(1 << 20)).unwrap_or(usize::MAX);
        } else if path.is_none() {
            path = Some(arg.as_str());
        } else {
            return Err(KError::io(format!("Unexpected argument '{arg}'")));
        }
    }
    // With no file, `run` and `test` use the project's entry point.
    let path = path.unwrap_or("main.kr");
    Ok(RunConfig {
        path,
        allow_fs,
        allow_env,
        allow_py,
        fuel,
        max_memory,
        script_args,
    })
}

type BuildArgs<'a> = (&'a str, String, &'a str, bool, Option<&'a str>);

fn parse_build_args(rest: &[String]) -> Result<BuildArgs<'_>, KError> {
    let mut input: Option<&str> = None;
    let mut output: Option<String> = None;
    let mut target = "gec";
    let mut json = false;
    let mut cache_dir: Option<&str> = None;
    let mut iter = rest.iter();
    while let Some(arg) = iter.next() {
        if arg == "-o" {
            let out = iter
                .next()
                .ok_or_else(|| KError::io("Missing output path after '-o'"))?;
            output = Some(out.clone());
        } else if arg == "--json" {
            json = true;
        } else if arg == "--cache" {
            let dir = iter
                .next()
                .ok_or_else(|| KError::io("Missing directory after '--cache'"))?;
            cache_dir = Some(dir.as_str());
        } else if arg == "--target" {
            let t = iter
                .next()
                .ok_or_else(|| KError::io("Missing target after '--target'"))?;
            match t.as_str() {
                "gec" | "wasm" | "elf-arm64" | "elf-x64" => target = t.as_str(),
                other => return Err(KError::io(format!("Unsupported build target '{other}'"))),
            }
        } else if input.is_none() {
            input = Some(arg.as_str());
        } else {
            return Err(KError::io(format!("Unexpected argument '{arg}'")));
        }
    }
    let input = input.ok_or_else(|| KError::io("Missing file path for 'kreal build <file.kr>'"))?;
    let ext = match target {
        "wasm" => "wasm",
        "elf-arm64" | "elf-x64" => "elf",
        _ => "gec",
    };
    let out_path = output.unwrap_or_else(|| match input.strip_suffix(".kr") {
        Some(stem) => format!("{stem}.{ext}"),
        None => format!("{input}.{ext}"),
    });
    Ok((input, out_path, target, json, cache_dir))
}

struct RecordingHost {
    inner: NativeHost,
    deps: Vec<(String, String)>,
}

impl Host for RecordingHost {
    fn write_out(&mut self, text: &str) {
        self.inner.write_out(text);
    }

    fn elapsed_ms(&self) -> f64 {
        self.inner.elapsed_ms()
    }

    fn read_module(
        &mut self,
        from_path: Option<&str>,
        spec: &str,
    ) -> Result<(String, String), KError> {
        let (canonical, source) = self.inner.read_module(from_path, spec)?;
        let hash = kreal::store::sha256_hex(source.as_bytes());
        if !self.deps.iter().any(|(p, _)| p == &canonical) {
            self.deps.push((canonical.clone(), hash));
        }
        Ok((canonical, source))
    }
}

fn combined_bundle_hash(entry_hash: &str, deps: &[(String, String)]) -> String {
    let mut sorted = deps.to_vec();
    kreal::sorting::sort_by(&mut sorted, |a, b| a < b);
    let mut buf = format!("{entry_hash}\n");
    for (path, hash) in sorted {
        buf.push_str(&hash);
        buf.push('\t');
        buf.push_str(&path);
        buf.push('\n');
    }
    kreal::store::sha256_hex(buf.as_bytes())
}

fn load_cached_bundle(dir: &str, entry_hash: &str) -> Option<Vec<u8>> {
    let single_path = format!("{dir}/{entry_hash}.krs");
    if let Ok(raw) = fs::read(&single_path)
        && let Ok(entry) = kreal::cache::decode_entry(&raw, entry_hash, VERSION)
        && let Ok(prog) = decode_gec(&entry.gec_bytes)
        && prog.modules.is_empty()
    {
        return Some(entry.gec_bytes);
    }
    let deps_text = fs::read_to_string(format!("{dir}/{entry_hash}.deps")).ok()?;
    let mut lines = deps_text.lines();
    let want_key = lines.next()?;
    let mut deps = Vec::new();
    for line in lines {
        let (want_hash, path) = line.split_once('\t')?;
        let raw = fs::read(path).ok()?;
        let got_hash = kreal::store::sha256_hex(&raw);
        if got_hash != want_hash {
            return None;
        }
        deps.push((path.to_string(), got_hash));
    }
    if combined_bundle_hash(entry_hash, &deps) != want_key {
        return None;
    }
    let raw = fs::read(format!("{dir}/{want_key}.krs")).ok()?;
    let entry = kreal::cache::decode_entry(&raw, want_key, VERSION).ok()?;
    decode_gec(&entry.gec_bytes).ok()?;
    Some(entry.gec_bytes)
}

fn build_bytes(
    input: &str,
    src: &str,
    target: &str,
    cache_dir: Option<&str>,
) -> Result<Vec<u8>, String> {
    let src_hash =
        (target == "gec" && cache_dir.is_some()).then(|| kreal::store::sha256_hex(src.as_bytes()));
    if let (Some(dir), Some(hash)) = (cache_dir, src_hash.as_deref())
        && let Some(cached) = load_cached_bundle(dir, hash)
    {
        return Ok(cached);
    }
    let mut recorder = RecordingHost {
        inner: NativeHost::with_entry(false, false, Vec::new(), Some(input)),
        deps: Vec::new(),
    };
    let program = compile_bundle(src, input, &mut recorder).map_err(|e| e.to_string())?;
    let bytes = match target {
        "wasm" => kreal::wasm_emit::emit_wasm_program(&program).map_err(|e| e.to_string())?,
        "elf-arm64" | "elf-x64" => emit_elf_target(&program, target)?,
        _ => encode_gec(&program).map_err(|e| e.to_string())?,
    };
    if let (Some(dir), Some(hash)) = (cache_dir, src_hash)
        && let Ok(summary) = kreal::store::analyze_source(src)
    {
        let key = if recorder.deps.is_empty() {
            hash.clone()
        } else {
            combined_bundle_hash(&hash, &recorder.deps)
        };
        let entry = kreal::cache::StoreEntry {
            compiler_version: VERSION.to_string(),
            source_hash: key.clone(),
            iface_hash: summary.iface_hash,
            body_hash: summary.body_hash,
            caps: summary.caps.0,
            gec_bytes: bytes.clone(),
        };
        if let Ok(encoded) = kreal::cache::encode_entry(&entry) {
            let _ = fs::create_dir_all(dir);
            let _ = fs::write(format!("{dir}/{key}.krs"), encoded);
            if !recorder.deps.is_empty() {
                let mut sorted = recorder.deps;
                kreal::sorting::sort_by(&mut sorted, |a, b| a < b);
                let mut deps_buf = format!("{key}\n");
                for (path, dhash) in sorted {
                    deps_buf.push_str(&dhash);
                    deps_buf.push('\t');
                    deps_buf.push_str(&path);
                    deps_buf.push('\n');
                }
                let _ = fs::write(format!("{dir}/{hash}.deps"), deps_buf);
            }
        }
    }
    Ok(bytes)
}

fn parse_repl_args(rest: &[String]) -> Result<(bool, bool), KError> {
    let mut allow_fs = false;
    let mut allow_env = false;
    for arg in rest {
        if arg == "--allow-fs" {
            allow_fs = true;
        } else if arg == "--allow-env" {
            allow_env = true;
        } else {
            return Err(KError::io(format!("Unexpected argument '{arg}'")));
        }
    }
    Ok((allow_fs, allow_env))
}

fn run_repl(allow_fs: bool, allow_env: bool) -> Result<(), KError> {
    println!("K-Real v{VERSION} REPL — type ':help' for commands, ':quit' to exit.");
    if allow_fs {
        println!("Note: sys.fs file access is enabled (--allow-fs).");
    }
    if allow_env {
        println!("Note: sys.env access is enabled (--allow-env).");
    }
    let stdin = io::stdin();
    let mut session = Session::new();
    let mut host = NativeHost::configured(allow_fs, allow_env, Vec::new());
    let mut buf = String::new();
    let mut line_buf = String::new();

    loop {
        let prompt = if buf.is_empty() { "kr> " } else { "... " };
        print!("{prompt}");
        let _ = io::stdout().flush();

        line_buf.clear();
        let n = stdin
            .lock()
            .read_line(&mut line_buf)
            .map_err(|e| KError::io(format!("REPL read error: {e}")))?;
        if n == 0 {
            break;
        }
        let trimmed = line_buf.trim();
        if buf.is_empty() {
            match trimmed {
                ":quit" | ":exit" => break,
                ":help" => {
                    println!("REPL commands: :help, :vars, :reset, :quit");
                    continue;
                }
                ":vars" => {
                    let vars = session.user_vars();
                    if vars.is_empty() {
                        println!("(no variables defined)");
                    } else {
                        for (name, val) in vars {
                            println!("  {name} = {val}");
                        }
                    }
                    continue;
                }
                ":reset" => {
                    session.reset();
                    println!("Session reset.");
                    continue;
                }
                "" => continue,
                _ => {}
            }
        }

        buf.push_str(&line_buf);
        if needs_more_lines(&buf) {
            continue;
        }
        match session.eval_source(&buf, &mut host) {
            Ok(Value::None) => {}
            Ok(val) => println!("=> {}", session.format_value(val)),
            Err(err) => eprint!("{}", session.format_diagnostic(&err, Some(&buf))),
        }
        buf.clear();
    }
    Ok(())
}

fn needs_more_lines(source: &str) -> bool {
    let Ok(tokens) = Lexer::new(source).tokenize() else {
        return false;
    };
    let mut depth: isize = 0;
    for tok in tokens {
        match tok.kind {
            TokenKind::If
            | TokenKind::Match
            | TokenKind::For
            | TokenKind::Repeat
            | TokenKind::While
            | TokenKind::When
            | TokenKind::Model
            | TokenKind::Test
            | TokenKind::Try => depth += 1,
            TokenKind::End => depth -= 1,
            _ => {}
        }
    }
    depth > 0
}

fn parse_check_args(rest: &[String]) -> Result<(&str, bool), KError> {
    let mut path: Option<&str> = None;
    let mut json = false;
    for arg in rest {
        if arg == "--json" {
            json = true;
        } else if !arg.starts_with('-') && path.is_none() {
            path = Some(arg.as_str());
        } else {
            return Err(KError::io(format!("Unexpected argument '{arg}'")));
        }
    }
    let path =
        path.ok_or_else(|| KError::io("Missing file path for 'kreal check [--json] <file.kr>'"))?;
    Ok((path, json))
}

fn run_check_cmd(rest: &[String]) -> Result<(), String> {
    let (path, json) = parse_check_args(rest).map_err(|e| e.to_string())?;
    let res = (|| -> Result<(kreal::store::ModuleSummary, Vec<kreal::lint::Finding>), KError> {
        let src = read_file(path)?;
        let tokens = Lexer::new(&src).tokenize()?;
        let stmts = parser::parse(tokens)?;
        let program = kreal::kir::compile_program(&stmts)?;
        kreal::verify::verify_program(&program)?;
        kreal::needs::check(&stmts)?;
        let lint = kreal::lint::check(&stmts);
        if let Some(err) = lint.errors.first() {
            return Err(KError::compile(
                format!("{} ({})", err.message, err.code),
                err.line,
                1,
            ));
        }
        Ok((kreal::store::analyze_stmts(&src, &stmts), lint.warnings))
    })();
    match res {
        Ok((summary, warnings)) => {
            if json {
                let mut out =
                    kreal::store::summary_json(&summary, Some(path)).map_err(|e| e.to_string())?;
                let wjson = kreal::lint::warnings_json(&warnings).map_err(|e| e.to_string())?;
                if out.ends_with('}') {
                    out.pop();
                    out.push_str(&format!(",\"warnings\":{wjson}}}"));
                }
                println!("{out}");
            } else {
                for w in &warnings {
                    eprintln!("warning at line {}: {} — {}", w.line, w.code, w.message);
                }
                println!("OK: {path}");
            }
            Ok(())
        }
        Err(err) => {
            if json && let Ok(out) = kreal::store::error_json(&err, Some(path)) {
                println!("{out}");
                return Err(String::new());
            }
            Err(err.to_string())
        }
    }
}

fn run_test_cmd(rest: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut mutate = false;
    let mut forward = Vec::with_capacity(rest.len());
    for arg in rest {
        if arg == "--json" {
            json = true;
        } else if arg == "--mutate" {
            mutate = true;
        } else {
            forward.push(arg.clone());
        }
    }
    let cfg = parse_run_args(&forward).map_err(|e| e.to_string())?;
    let src = read_file(cfg.path).map_err(|e| e.to_string())?;
    let mut host =
        NativeHost::with_entry(cfg.allow_fs, cfg.allow_env, cfg.script_args, Some(cfg.path));
    host.allow_py(cfg.allow_py);
    let tokens = Lexer::new(&src).tokenize().map_err(|e| e.to_string())?;
    let stmts = parser::parse(tokens).map_err(|e| e.to_string())?;
    let program = kreal::kir::compile_program(&stmts).map_err(|e| e.to_string())?;
    kreal::verify::verify_program(&program).map_err(|e| e.to_string())?;
    let mut vm = kreal::vm::Vm::new(program);
    vm.set_fuel(cfg.fuel);
    vm.set_memory_limit(cfg.max_memory);
    vm.set_entry_path(Some(cfg.path.to_string()));
    let report = vm
        .run_tests(&mut host)
        .map_err(|e| vm.format_diagnostic(&e, Some(&src)))?;
    if mutate && report.failed.is_empty() {
        if report.passed == 0 {
            return Err("No tests found for --mutate".to_string());
        }
        let fuel = cfg.fuel.unwrap_or(kreal::mutate::DEFAULT_MUTATE_FUEL);
        let mrep = kreal::mutate::run_mutations(&stmts, fuel);
        if json {
            let out = kreal::mutate::report_json(&mrep).map_err(|e| e.to_string())?;
            println!("{out}");
        } else {
            for m in &mrep.survived {
                eprintln!("SURVIVED line {}: {} -> {}", m.line, m.from, m.to);
            }
            println!(
                "{}/{} killed, {} survived",
                mrep.killed,
                mrep.total(),
                mrep.survived.len()
            );
        }
        if !mrep.survived.is_empty() {
            return Err(String::new());
        }
        return Ok(());
    }
    if json {
        let mut out = String::from("{\"failed\":[");
        for (idx, (name, err)) in report.failed.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('[');
            kreal::json::push_json_string(&mut out, name, 0).map_err(|e| e.to_string())?;
            out.push(',');
            kreal::json::push_json_string(&mut out, err, 0).map_err(|e| e.to_string())?;
            out.push(']');
        }
        let ok = report.failed.is_empty();
        println!("{out}],\"ok\":{ok},\"passed\":{}}}", report.passed);
    } else {
        for (name, err) in &report.failed {
            eprintln!("FAIL {name}: {err}");
        }
        println!("{} passed, {} failed", report.passed, report.failed.len());
    }
    if !report.failed.is_empty() {
        return Err(String::new());
    }
    Ok(())
}

fn run_map_cmd(rest: &[String]) -> Result<(), String> {
    if rest.first().map(String::as_str) == Some("--diff") {
        let (Some(old_p), Some(new_p)) = (rest.get(1), rest.get(2)) else {
            return Err("Usage: kreal map --diff <old.kr> <new.kr>".to_string());
        };
        if rest.len() != 3 {
            return Err("Usage: kreal map --diff <old.kr> <new.kr>".to_string());
        }
        let old_src = read_file(old_p).map_err(|e| e.to_string())?;
        let new_src = read_file(new_p).map_err(|e| e.to_string())?;
        let old_toks = Lexer::new(&old_src).tokenize().map_err(|e| e.to_string())?;
        let new_toks = Lexer::new(&new_src).tokenize().map_err(|e| e.to_string())?;
        let old_stmts = parser::parse(old_toks).map_err(|e| e.to_string())?;
        let new_stmts = parser::parse(new_toks).map_err(|e| e.to_string())?;
        let old_sum = kreal::store::analyze_stmts(&old_src, &old_stmts);
        let new_sum = kreal::store::analyze_stmts(&new_src, &new_stmts);
        let (diff, widened) = kreal::needs::diff_caps(&old_stmts, &old_sum, &new_stmts, &new_sum);
        if !diff.is_empty() {
            print!("{diff}");
        }
        if widened {
            return Err("Capability surface widened".to_string());
        }
        return Ok(());
    }
    let (flag, path) = match (
        rest.first().map(String::as_str),
        rest.get(1).map(String::as_str),
    ) {
        (Some(f @ ("--sig" | "--own" | "--caps")), Some(p)) if rest.len() == 2 => (f, p),
        _ => {
            return Err(
                "Usage: kreal map --sig|--own|--caps <file.kr> | --diff <old.kr> <new.kr>"
                    .to_string(),
            );
        }
    };
    let src = read_file(path).map_err(|e| e.to_string())?;
    if flag == "--own" {
        let tokens = Lexer::new(&src).tokenize().map_err(|e| e.to_string())?;
        let stmts = parser::parse(tokens).map_err(|e| e.to_string())?;
        let report = kreal::ownership::analyze_ownership(&stmts);
        print!("{}", kreal::ownership::format_ownership(&report));
        return Ok(());
    }
    let summary = kreal::store::analyze_source(&src).map_err(|e| e.to_string())?;
    if flag == "--caps" {
        let tokens = Lexer::new(&src).tokenize().map_err(|e| e.to_string())?;
        let stmts = parser::parse(tokens).map_err(|e| e.to_string())?;
        print!("{}", kreal::needs::report(&stmts, &summary));
        return Ok(());
    }
    for sym in &summary.symbols {
        let caps = sym.caps.names();
        let cap_suffix = if caps.is_empty() {
            String::new()
        } else {
            format!(" [{}]", caps.join(","))
        };
        if sym.params.is_empty() && matches!(sym.kind, "const" | "test") {
            println!("{} {}{cap_suffix}", sym.kind, sym.name);
        } else {
            println!(
                "{} {}({}){cap_suffix}",
                sym.kind,
                sym.name,
                sym.params.join(", ")
            );
        }
    }
    Ok(())
}

fn run_explain_cmd(rest: &[String]) -> Result<(), String> {
    const ENTRIES: [(&str, &str); 13] = [
        (
            "use-before-set",
            "A local may be read before assignment. Assign on every path.",
        ),
        (
            "dead-code",
            "Code after return/raise/break/continue never runs. Remove it.",
        ),
        (
            "unused-import",
            "A top-level 'use' binding is never read. Remove or prefix with '_'.",
        ),
        (
            "defer-raise",
            "An uncaught 'raise' inside 'defer' masks the error in flight.",
        ),
        (
            "empty-test",
            "A 'test' block has no 'assert' or call. Add an assertion.",
        ),
        (
            "needs",
            "Declare host reach on top-level fns: when f() needs {fs}: ... end",
        ),
        (
            "fails",
            "Declare raised tags: when f() fails {bad}: raise \"bad: msg\" end",
        ),
        (
            "provide",
            "Use in-memory services in tests: test \"t\" provide {fs, clock}: ... end",
        ),
        (
            "comptime",
            "Use + - * % on integer literals only (no overflow, no % 0, no names).",
        ),
        (
            "defer",
            "Cleanup cannot use return, break, continue, defer, const, use, model, test.",
        ),
        (
            "overflow",
            "Integer math is checked 64-bit signed. Use float or smaller values.",
        ),
        (
            "fuel",
            "Execution hit --fuel N. Fix the loop or raise the fuel budget.",
        ),
        (
            "example",
            "Top-level test sugar: example f(2) == 4 (runs under kreal test).",
        ),
    ];
    let Some(code) = rest.first().map(String::as_str) else {
        for (k, msg) in ENTRIES {
            println!("{k:15} {msg}");
        }
        return Ok(());
    };
    if rest.len() != 1 {
        return Err("Usage: kreal explain [code]".to_string());
    }
    match ENTRIES.iter().find(|(k, _)| *k == code) {
        Some((k, msg)) => {
            println!("{k}: {msg}");
            Ok(())
        }
        None => Err(format!(
            "Unknown code '{code}'. Run 'kreal explain' to list codes."
        )),
    }
}

fn require_path<'a>(args: &'a [String], cmd: &str) -> Result<&'a str, KError> {
    args.get(2)
        .map(String::as_str)
        .ok_or_else(|| KError::io(format!("Missing file path for 'kreal {cmd} <file>'")))
}

fn read_file(path: &str) -> Result<String, KError> {
    fs::read_to_string(path).map_err(|e| KError::io(format!("Could not read '{path}': {e}")))
}

fn emit_elf_target(program: &kreal::regcode::Program, target: &str) -> Result<Vec<u8>, String> {
    let fc = program
        .funcs
        .iter()
        .find(|f| f.name == "main")
        .or_else(|| {
            program.funcs.iter().enumerate().find_map(|(idx, f)| {
                (idx as u32 != program.entry_func
                    && !f.name.starts_with('<')
                    && f.params.is_empty())
                .then_some(f)
            })
        })
        .ok_or_else(|| "No zero-arg pure i64 'main' function found for ELF target".to_string())?;
    let mut ssa = kreal::ssa::lower_func(fc, program);
    let _ = kreal::ssa::optimize(&mut ssa);
    kreal::ssa::verify_ssa(&ssa).map_err(|e| e.to_string())?;
    let lir = kreal::lir::lower_to_lir(&ssa);
    let (arch, mc) = if target == "elf-arm64" {
        (
            kreal::emit_elf64::ElfArch::Arm64,
            kreal::emit_arm64::emit_arm64_func(&lir).map_err(|e| e.to_string())?,
        )
    } else {
        (
            kreal::emit_elf64::ElfArch::X86_64,
            kreal::emit_x64::emit_x64_func(&lir).map_err(|e| e.to_string())?,
        )
    };
    kreal::emit_elf64::wrap_elf64_exit(arch, &mc).map_err(|e| e.to_string())
}

fn print_guide() {
    println!("K-Real (kreal) v{VERSION} — Quick Reference");
    println!("Syntax:  # comment | blocks end with 'end' | strict types (5 + \"hi\" errors)");
    println!("Values:  int float text bool none list map model fn module");
    println!("Output:  print expr (raw/fast) | show expr (diagnostic)");
    println!("Funcs:   when f(a, b = 1): return a + b end | lambdas: when(x): ... end");
    println!("Flow:    if/elseif/else/end | match v: p -> s default -> s end | try/catch/end");
    println!("Loops:   for each x in xs: | repeat n times: | while cond: | break | continue");
    println!("Models:  model M: field; status = \"open\"; when m(): self.field end end");
    println!("Stdlib:  math bit json sys sys.fs(--allow-fs) random web.dom");
    println!("Builtins: len type_of text num range input");
    println!("Limits:  nest 64 | ops 500 | call 10000 | sync 40 | range 1M | io 16 MiB");
    println!("CLI:     new(--template) init doctor run test(--json|--mutate)");
    println!("         build(--target|--cache|--json) check(--json)");
    println!("         map(--sig|--own|--caps|--diff) explain dis repl");
    println!("         dump(--tokens|--ast|--ir|--lir|--asm|--x64) version help guide");
}

fn print_help() {
    println!("K-Real (kreal) v{VERSION} — \"How you say it is how you code it.\"");
    println!();
    println!("Usage:");
    println!("  kreal new [--template app|cli|lib] <dir>");
    println!("  kreal init");
    println!("  kreal doctor");
    println!("  kreal repl [--allow-fs] [--allow-env]");
    println!(
        "  kreal run [--allow-fs] [--allow-env] [--allow-py] [--fuel N] [--max-memory MB] [file.kr|.gec|.krc] [-- args...]"
    );
    println!(
        "  kreal test [--allow-fs] [--allow-env] [--allow-py] [--fuel N] [--max-memory MB] [--json] [--mutate] [file.kr]"
    );
    println!("  kreal fmt [--write | --check] <file.kr>...");
    println!(
        "  kreal build [--target gec|wasm|elf-arm64|elf-x64] [--cache dir] [--json] <file> [-o out]"
    );
    println!("  kreal check [--json] <file.kr>");
    println!("  kreal map --sig|--own|--caps <file> | --diff <old.kr> <new.kr>");
    println!("  kreal dump --tokens|--ast|--ir|--lir|--asm|--x64 <file>");
    println!("  kreal explain [code]");
    println!("  kreal dis <file.kr|.gec|.krc>");
    println!("  kreal version");
    println!("  kreal guide");
    println!("  kreal help");
}
