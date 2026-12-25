#![forbid(unsafe_code)]

pub mod ast;
pub mod bytecode;
pub mod error;
pub mod lexer;
pub mod parser;
pub mod token;
pub mod value;
pub mod vm;

use std::io::Write;

use crate::bytecode::CompiledProgram;
use crate::error::KError;
use crate::lexer::Lexer;
use crate::value::Value;
use crate::vm::Vm;

/// Platform bridge so K-Real runs cleanly on native OS, tests, and WebAssembly.
pub trait Host {
    fn write_out(&mut self, text: &str);
    fn elapsed_ms(&self) -> f64;
}

/// Native stdout host with monotonic elapsed timing (falls back to 0.0 on bare WASM).
pub struct NativeHost {
    #[cfg(not(target_arch = "wasm32"))]
    start: std::time::Instant,
}

impl Default for NativeHost {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeHost {
    pub fn new() -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            start: std::time::Instant::now(),
        }
    }
}

impl Host for NativeHost {
    fn write_out(&mut self, text: &str) {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(text.as_bytes());
    }

    fn elapsed_ms(&self) -> f64 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.start.elapsed().as_secs_f64() * 1000.0
        }
        #[cfg(target_arch = "wasm32")]
        {
            0.0
        }
    }
}

/// Deterministic in-memory host used by tests and embedders.
pub struct BufferHost {
    pub output: String,
    pub clock_ms: f64,
}

impl Default for BufferHost {
    fn default() -> Self {
        Self::new()
    }
}

impl BufferHost {
    pub fn new() -> Self {
        Self {
            output: String::new(),
            clock_ms: 0.0,
        }
    }
}

impl Host for BufferHost {
    fn write_out(&mut self, text: &str) {
        self.output.push_str(text);
    }

    fn elapsed_ms(&self) -> f64 {
        self.clock_ms
    }
}

pub fn compile_source(source: &str) -> Result<CompiledProgram, KError> {
    let mut lex = Lexer::new(source);
    let tokens = lex.tokenize()?;
    let stmts = parser::parse(tokens)?;
    bytecode::compile(&stmts)
}

pub fn check_source(source: &str) -> Result<(), KError> {
    let _ = compile_source(source)?;
    Ok(())
}

pub fn disassemble_source(source: &str) -> Result<String, KError> {
    Ok(compile_source(source)?.disassemble())
}

pub fn run_source(source: &str, host: &mut dyn Host) -> Result<Value, KError> {
    let program = compile_source(source)?;
    let mut vm = Vm::new(program, host);
    vm.run()
}
