#![forbid(unsafe_code)]

use std::fs;
use std::process::ExitCode;

use kreal::{NativeHost, check_source, disassemble_source, error::KError, run_source};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if let Err(err) = dispatch(&args) {
        eprintln!("{err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn dispatch(args: &[String]) -> Result<(), KError> {
    match args.get(1).map(String::as_str) {
        Some("run") => {
            let path = require_path(args, "run")?;
            let src = read_file(path)?;
            let mut host = NativeHost::new();
            let _ = run_source(&src, &mut host)?;
            Ok(())
        }
        Some("check") => {
            let path = require_path(args, "check")?;
            let src = read_file(path)?;
            check_source(&src)?;
            println!("OK: {path}");
            Ok(())
        }
        Some("dis") => {
            let path = require_path(args, "dis")?;
            let src = read_file(path)?;
            print!("{}", disassemble_source(&src)?);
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
        Some(other) => Err(KError::io(format!(
            "Unknown command '{other}'. Run 'kreal help' for usage."
        ))),
    }
}

fn require_path<'a>(args: &'a [String], cmd: &str) -> Result<&'a str, KError> {
    args.get(2)
        .map(String::as_str)
        .ok_or_else(|| KError::io(format!("Missing file path for 'kreal {cmd} <file.kr>'")))
}

fn read_file(path: &str) -> Result<String, KError> {
    fs::read_to_string(path).map_err(|e| KError::io(format!("Could not read '{path}': {e}")))
}

fn print_help() {
    println!("K-Real (kreal) v{VERSION} — \"How you say it is how you code it.\"");
    println!();
    println!("Usage:");
    println!("  kreal run <file.kr>     Execute a K-Real script");
    println!("  kreal check <file.kr>   Validate syntax and bytecode without running");
    println!("  kreal dis <file.kr>     Disassemble compiled bytecode");
    println!("  kreal version           Show K-Real version");
    println!("  kreal help              Show this message");
}
