#![forbid(unsafe_code)]

use std::fs;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use kreal::error::KError;
use kreal::lexer::Lexer;
use kreal::token::TokenKind;
use kreal::value::Value;
use kreal::{NativeHost, Session, check_source, disassemble_source, run_source};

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
            let (path, allow_fs, allow_env, script_args) = parse_run_args(&args[2..])?;
            let src = read_file(path)?;
            let mut host = NativeHost::configured(allow_fs, allow_env, script_args);
            let _ = run_source(&src, &mut host)?;
            Ok(())
        }
        Some("repl") => {
            let (allow_fs, allow_env) = parse_repl_args(&args[2..])?;
            run_repl(allow_fs, allow_env)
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

fn parse_run_args(rest: &[String]) -> Result<(&str, bool, bool, Vec<String>), KError> {
    let mut path: Option<&str> = None;
    let mut allow_fs = false;
    let mut allow_env = false;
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
        } else if path.is_none() {
            path = Some(arg.as_str());
        } else {
            return Err(KError::io(format!("Unexpected argument '{arg}'")));
        }
    }
    let path = path.ok_or_else(|| {
        KError::io("Missing file path for 'kreal run [--allow-fs] [--allow-env] <file.kr>'")
    })?;
    Ok((path, allow_fs, allow_env, script_args))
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
            Err(err) => eprintln!("{err}"),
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
            | TokenKind::Try => depth += 1,
            TokenKind::End => depth -= 1,
            _ => {}
        }
    }
    depth > 0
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
    println!("  kreal repl [--allow-fs] [--allow-env]");
    println!("  kreal run [--allow-fs] [--allow-env] <file.kr> [-- args...]");
    println!("  kreal check <file.kr>");
    println!("  kreal dis <file.kr>");
    println!("  kreal version");
    println!("  kreal help");
}
