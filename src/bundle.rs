//! Compiles a script and every file it imports into one program, so a built
//! `.gec` runs without the sources. The order here is part of the `.gec`
//! format: see `docs/GEC.md`.

use crate::error::KError;
use crate::kir::{compile_module_into, compile_program};
use crate::lexer::Lexer;
use crate::regcode::{BundledModule, ConstVal, Op, Program, op_of};
use crate::verify::verify_program;
use crate::{Host, parser};

const MAX_MODULES: usize = 256;

pub fn compile_bundle(source: &str, path: &str, host: &mut dyn Host) -> Result<Program, KError> {
    let tokens = Lexer::new(source).tokenize()?;
    let mut program = compile_program(&parser::parse(tokens)?)?;
    let mut bundler = Bundler {
        host,
        done: Vec::new(),
        open: vec![canonical_entry(path)],
    };
    let funcs = 0..program.funcs.len();
    bundler.link(&mut program, funcs, None)?;
    verify_program(&program)?;
    Ok(program)
}

/// The entry file's own path, in the same form imports resolve to.
fn canonical_entry(path: &str) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(full) = std::fs::canonicalize(path) {
        return full.to_string_lossy().into_owned();
    }
    path.to_string()
}

struct Bundler<'a> {
    host: &'a mut dyn Host,
    /// Canonical path of each bundled module, by module index.
    done: Vec<String>,
    /// Files currently being compiled, to report cycles.
    open: Vec<String>,
}

impl Bundler<'_> {
    /// Rewrites every file import in `funcs` to point at a bundled module.
    fn link(
        &mut self,
        program: &mut Program,
        funcs: std::ops::Range<usize>,
        from: Option<&str>,
    ) -> Result<(), KError> {
        for func in funcs {
            let mut ip = 0;
            while ip < program.funcs[func].code.len() {
                let word = program.funcs[func].code[ip];
                let Some(op) = Op::from_u8(op_of(word)) else {
                    return Err(KError::compile("Invalid opcode while bundling", 0, 0));
                };
                if op == Op::ImportFile {
                    let aux = program.funcs[func].code[ip + 1] as usize;
                    let Some(ConstVal::Text(spec)) = program.consts.get(aux).cloned() else {
                        return Err(KError::compile("Invalid import while bundling", 0, 0));
                    };
                    let line = program.funcs[func].line_at(ip);
                    let index = self.module(program, &spec, from, line)?;
                    let key = program.add_const(ConstVal::Text(format!("bundle:{index}")))?;
                    let mut code = program.funcs[func].code.to_vec();
                    code[ip + 1] = u32::from(key);
                    program.funcs[func].code = code.into();
                }
                ip += if op.has_aux() { 2 } else { 1 };
            }
        }
        Ok(())
    }

    fn module(
        &mut self,
        program: &mut Program,
        spec: &str,
        from: Option<&str>,
        line: usize,
    ) -> Result<usize, KError> {
        let (canonical, source) = self
            .host
            .read_module(from, spec)
            .map_err(|e| KError::compile(e.message, line, 1))?;
        if self.open.contains(&canonical) {
            return Err(KError::compile(
                format!("Circular import detected at '{spec}'"),
                line,
                1,
            ));
        }
        if let Some(index) = self.done.iter().position(|p| p == &canonical) {
            return Ok(index);
        }
        let index = self.done.len();
        if index >= MAX_MODULES {
            return Err(KError::compile("Too many imported modules", line, 1));
        }
        let tokens = Lexer::new(&source).tokenize()?;
        let stmts = parser::parse(tokens)?;
        let start = program.funcs.len();
        // Scope 0 is the entry script, so module scopes start at 1.
        let (entry, exports) = compile_module_into(&stmts, program, index as u32 + 1)?;
        let end = program.funcs.len();
        self.done.push(canonical.clone());
        program.modules.push(BundledModule { entry, exports });
        self.open.push(canonical.clone());
        let linked = self.link(program, start..end, Some(&canonical));
        self.open.pop();
        linked?;
        Ok(index)
    }
}
