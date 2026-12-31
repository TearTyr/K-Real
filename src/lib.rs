#![forbid(unsafe_code)]

pub mod arena;
pub mod ast;
pub mod bundle;
pub mod cache;
pub mod dump;
pub mod emit_arm64;
pub mod emit_elf64;
pub mod emit_x64;
pub mod error;
pub mod fasthash;
pub mod fuse;
pub mod gec;
pub mod intern;
pub mod json;
pub mod kir;
pub mod lexer;
pub mod lint;
pub mod lir;
pub mod mutate;
pub mod needs;
pub mod ownership;
pub mod parser;
pub mod project;
pub mod provide;
#[cfg(not(target_arch = "wasm32"))]
mod pybridge;
pub mod regcode;
pub mod shape;
pub mod sorting;
pub mod ssa;
pub mod stdlib;
pub mod store;
pub mod testkit;
pub mod token;
pub mod value;
pub mod verify;
pub mod vm;
pub mod wasm_emit;

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;

pub use crate::arena::GcStats;
use crate::error::KError;
use crate::lexer::Lexer;
use crate::regcode::Program;
use crate::value::Value;
use crate::verify::verify_program;
pub use crate::vm::TestReport;
use crate::vm::Vm;

/// Hard cap for single-file reads/writes, JSON, and text expansions (16 MiB).
pub const MAX_FS_BYTES: usize = 16 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_INPUT_BYTES: u64 = 64 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_DIR_ENTRIES: usize = 10_000;

/// Platform bridge so K-Real runs cleanly on native OS, tests, and WebAssembly.
pub trait Host {
    fn write_out(&mut self, text: &str);
    fn write_err(&mut self, text: &str) {
        self.write_out(text);
    }
    fn elapsed_ms(&self) -> f64;

    fn time_ms(&self) -> f64 {
        self.elapsed_ms()
    }

    fn monotonic_ms(&self) -> f64 {
        self.elapsed_ms()
    }

    fn cli_args(&self) -> Vec<String> {
        Vec::new()
    }

    fn env_get(&self, _key: &str) -> Result<Option<String>, KError> {
        Err(KError::runtime("sys.env is not supported on this host", 0))
    }

    fn read_line(&mut self, _prompt: &str) -> Result<Option<String>, KError> {
        Err(KError::runtime("input() is not supported on this host", 0))
    }

    fn read_stdin_line(&mut self) -> Result<Option<String>, KError> {
        Err(KError::runtime(
            "sys.read_line is not supported on this host",
            0,
        ))
    }

    /// Sends one request line to Python and returns its reply line.
    fn py_call(&mut self, _request: &str) -> Result<String, KError> {
        Err(KError::runtime("py is not supported on this host", 0))
    }

    fn fs_read(&mut self, _path: &str) -> Result<String, KError> {
        Err(KError::runtime("sys.fs is not supported on this host", 0))
    }

    fn fs_write(&mut self, _path: &str, _content: &str) -> Result<(), KError> {
        Err(KError::runtime("sys.fs is not supported on this host", 0))
    }

    fn fs_read_bytes(&mut self, _path: &str) -> Result<Vec<u8>, KError> {
        Err(KError::runtime("sys.fs is not supported on this host", 0))
    }

    fn fs_write_bytes(&mut self, _path: &str, _content: &[u8]) -> Result<(), KError> {
        Err(KError::runtime("sys.fs is not supported on this host", 0))
    }

    fn fs_append(&mut self, _path: &str, _content: &str) -> Result<(), KError> {
        Err(KError::runtime("sys.fs is not supported on this host", 0))
    }

    fn fs_exists(&self, _path: &str) -> Result<bool, KError> {
        Err(KError::runtime("sys.fs is not supported on this host", 0))
    }

    fn fs_list_dir(&self, _path: &str) -> Result<Vec<String>, KError> {
        Err(KError::runtime("sys.fs is not supported on this host", 0))
    }

    fn fs_is_dir(&self, _path: &str) -> Result<bool, KError> {
        Err(KError::runtime("sys.fs is not supported on this host", 0))
    }

    fn fs_size(&self, _path: &str) -> Result<u64, KError> {
        Err(KError::runtime("sys.fs is not supported on this host", 0))
    }

    fn fs_mkdir(&mut self, _path: &str) -> Result<(), KError> {
        Err(KError::runtime("sys.fs is not supported on this host", 0))
    }

    /// Lets whoever may read the file also run it. Nothing to do on systems without such a mark.
    fn fs_make_runnable(&mut self, _path: &str) -> Result<(), KError> {
        Err(KError::runtime("sys.fs is not supported on this host", 0))
    }

    fn fs_remove(&mut self, _path: &str) -> Result<(), KError> {
        Err(KError::runtime("sys.fs is not supported on this host", 0))
    }

    fn read_module(
        &mut self,
        _from_path: Option<&str>,
        _spec: &str,
    ) -> Result<(String, String), KError> {
        Err(KError::runtime(
            "Multi-file imports are not supported on this host",
            0,
        ))
    }

    fn dom_call(&mut self, _op: &str, _args: &[String]) -> Result<Option<String>, KError> {
        Err(KError::runtime("web.dom is not supported on this host", 0))
    }
}

/// Native stdout host with gated filesystem, env access, and safe relative `.kv` imports.
pub struct NativeHost {
    #[cfg(not(target_arch = "wasm32"))]
    start: std::time::Instant,
    allow_fs: bool,
    allow_env: bool,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    allow_py: bool,
    #[cfg(not(target_arch = "wasm32"))]
    python: Option<pybridge::PyBridge>,
    args: Vec<String>,
    buffered: Option<std::io::BufWriter<std::io::Stdout>>,
    #[cfg(not(target_arch = "wasm32"))]
    base_dir: std::path::PathBuf,
}

impl Default for NativeHost {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeHost {
    pub fn new() -> Self {
        Self::configured(false, false, Vec::new())
    }

    pub fn with_fs(allow_fs: bool) -> Self {
        Self::configured(allow_fs, false, Vec::new())
    }

    pub fn configured(allow_fs: bool, allow_env: bool, args: Vec<String>) -> Self {
        Self::with_entry(allow_fs, allow_env, args, None)
    }

    pub fn with_entry(
        allow_fs: bool,
        allow_env: bool,
        args: Vec<String>,
        entry_path: Option<&str>,
    ) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let base_dir = entry_path
            .and_then(|p| std::path::Path::new(p).parent())
            .filter(|p| !p.as_os_str().is_empty())
            .map_or_else(|| std::path::PathBuf::from("."), std::path::PathBuf::from);
        #[cfg(target_arch = "wasm32")]
        let _ = entry_path;
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            start: std::time::Instant::now(),
            allow_fs,
            allow_env,
            allow_py: false,
            #[cfg(not(target_arch = "wasm32"))]
            python: None,
            args,
            buffered: None,
            #[cfg(not(target_arch = "wasm32"))]
            base_dir,
        }
    }

    /// Lets scripts run Python. Python is not sandboxed by K-Real.
    pub fn allow_py(&mut self, allow: bool) {
        self.allow_py = allow;
    }

    /// Batch output when stdout is a pipe or file. Terminals stay line by line.
    /// Buffered text is flushed before `input()` and when the host is dropped.
    pub fn buffer_if_piped(&mut self) {
        use std::io::IsTerminal;
        if !std::io::stdout().is_terminal() {
            self.buffered = Some(std::io::BufWriter::with_capacity(
                64 * 1024,
                std::io::stdout(),
            ));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn require_fs(&self) -> Result<(), KError> {
        if !self.allow_fs {
            return Err(KError::runtime(
                "File access disabled — pass --allow-fs to enable sys.fs",
                0,
            ));
        }
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    fn require_fs(&self) -> Result<(), KError> {
        let _ = self.allow_fs;
        Err(KError::runtime("sys.fs is not supported on WebAssembly", 0))
    }
}

impl Host for NativeHost {
    fn write_out(&mut self, text: &str) {
        if let Some(buf) = &mut self.buffered {
            let _ = buf.write_all(text.as_bytes());
            return;
        }
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(text.as_bytes());
    }

    fn write_err(&mut self, text: &str) {
        if let Some(buf) = &mut self.buffered {
            let _ = buf.flush();
        }
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(text.as_bytes());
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

    fn time_ms(&self) -> f64 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0.0, |d| d.as_secs_f64() * 1000.0)
        }
        #[cfg(target_arch = "wasm32")]
        {
            0.0
        }
    }

    fn cli_args(&self) -> Vec<String> {
        self.args.clone()
    }

    fn env_get(&self, key: &str) -> Result<Option<String>, KError> {
        if !self.allow_env {
            return Err(KError::runtime(
                "Environment access disabled — pass --allow-env to enable sys.env",
                0,
            ));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            match std::env::var(key) {
                Ok(val) => Ok(Some(val)),
                Err(std::env::VarError::NotPresent) => Ok(None),
                Err(std::env::VarError::NotUnicode(_)) => Err(KError::runtime(
                    format!("Environment variable '{key}' is not valid UTF-8"),
                    0,
                )),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = key;
            Err(KError::runtime(
                "sys.env is not supported on WebAssembly",
                0,
            ))
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn py_call(&mut self, request: &str) -> Result<String, KError> {
        if !self.allow_py {
            return Err(KError::runtime(
                "Python access disabled — pass --allow-py to enable py",
                0,
            ));
        }
        if let Some(buf) = &mut self.buffered {
            let _ = std::io::Write::flush(buf);
        }
        let bridge = match &mut self.python {
            Some(bridge) => bridge,
            slot => slot.insert(pybridge::PyBridge::start().map_err(|e| KError::runtime(e, 0))?),
        };
        bridge.request(request).map_err(|e| KError::runtime(e, 0))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn read_line(&mut self, prompt: &str) -> Result<Option<String>, KError> {
        if let Some(buf) = &mut self.buffered {
            let _ = std::io::Write::flush(buf);
        }
        if !prompt.is_empty() {
            self.write_out(prompt);
            let _ = std::io::Write::flush(&mut std::io::stdout());
        }
        self.read_stdin_line()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn read_stdin_line(&mut self) -> Result<Option<String>, KError> {
        use std::io::{BufRead, Read};
        if let Some(buf) = &mut self.buffered {
            let _ = buf.flush();
        }
        let stdin = std::io::stdin();
        let mut buf = String::new();
        let read = stdin
            .lock()
            .take(MAX_INPUT_BYTES)
            .read_line(&mut buf)
            .map_err(|e| KError::runtime(format!("Failed to read stdin: {e}"), 0))?;
        if read == 0 {
            return Ok(None);
        }
        while buf.ends_with('\n') || buf.ends_with('\r') {
            buf.pop();
        }
        Ok(Some(buf))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fs_read(&mut self, path: &str) -> Result<String, KError> {
        String::from_utf8(self.fs_read_bytes(path)?)
            .map_err(|_| KError::runtime(format!("File '{path}' is not valid UTF-8 text"), 0))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fs_write_bytes(&mut self, path: &str, content: &[u8]) -> Result<(), KError> {
        self.require_fs()?;
        if content.len() > MAX_FS_BYTES {
            return Err(KError::runtime("Write payload exceeds 16 MiB limit", 0));
        }
        std::fs::write(path, content)
            .map_err(|e| KError::runtime(format!("Cannot write '{path}': {e}"), 0))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fs_read_bytes(&mut self, path: &str) -> Result<Vec<u8>, KError> {
        use std::io::Read;
        self.require_fs()?;
        let file = std::fs::File::open(path)
            .map_err(|e| KError::runtime(format!("Cannot open '{path}': {e}"), 0))?;
        let meta = file
            .metadata()
            .map_err(|e| KError::runtime(format!("Cannot stat '{path}': {e}"), 0))?;
        if meta.len() > MAX_FS_BYTES as u64 {
            return Err(KError::runtime(
                format!("File '{path}' exceeds 16 MiB read limit"),
                0,
            ));
        }
        let mut bytes = Vec::new();
        file.take((MAX_FS_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| KError::runtime(format!("Cannot read '{path}': {e}"), 0))?;
        if bytes.len() > MAX_FS_BYTES {
            return Err(KError::runtime(
                format!("File '{path}' exceeds 16 MiB read limit"),
                0,
            ));
        }
        Ok(bytes)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fs_write(&mut self, path: &str, content: &str) -> Result<(), KError> {
        self.require_fs()?;
        if content.len() > MAX_FS_BYTES {
            return Err(KError::runtime("Write payload exceeds 16 MiB limit", 0));
        }
        std::fs::write(path, content)
            .map_err(|e| KError::runtime(format!("Cannot write '{path}': {e}"), 0))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fs_append(&mut self, path: &str, content: &str) -> Result<(), KError> {
        self.require_fs()?;
        if content.len() > MAX_FS_BYTES {
            return Err(KError::runtime("Append payload exceeds 16 MiB limit", 0));
        }
        let existing = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if existing.saturating_add(content.len() as u64) > MAX_FS_BYTES as u64 {
            return Err(KError::runtime(
                format!("Appending to '{path}' exceeds 16 MiB limit"),
                0,
            ));
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| KError::runtime(format!("Cannot open '{path}' for append: {e}"), 0))?;
        file.write_all(content.as_bytes())
            .map_err(|e| KError::runtime(format!("Cannot append to '{path}': {e}"), 0))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fs_exists(&self, path: &str) -> Result<bool, KError> {
        self.require_fs()?;
        Ok(std::path::Path::new(path).exists())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fs_list_dir(&self, path: &str) -> Result<Vec<String>, KError> {
        self.require_fs()?;
        let entries = std::fs::read_dir(path)
            .map_err(|e| KError::runtime(format!("Cannot list directory '{path}': {e}"), 0))?;
        let mut names = Vec::new();
        for entry in entries {
            if names.len() >= MAX_DIR_ENTRIES {
                return Err(KError::runtime(
                    format!("Directory '{path}' exceeds {MAX_DIR_ENTRIES} entry limit"),
                    0,
                ));
            }
            let entry =
                entry.map_err(|e| KError::runtime(format!("Directory read error: {e}"), 0))?;
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
        sorting::sort_names(&mut names);
        Ok(names)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fs_is_dir(&self, path: &str) -> Result<bool, KError> {
        self.require_fs()?;
        Ok(std::path::Path::new(path).is_dir())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fs_size(&self, path: &str) -> Result<u64, KError> {
        self.require_fs()?;
        std::fs::metadata(path)
            .map(|m| m.len())
            .map_err(|e| KError::runtime(format!("Cannot stat '{path}': {e}"), 0))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fs_mkdir(&mut self, path: &str) -> Result<(), KError> {
        self.require_fs()?;
        std::fs::create_dir_all(path)
            .map_err(|e| KError::runtime(format!("Cannot create directory '{path}': {e}"), 0))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fs_make_runnable(&mut self, path: &str) -> Result<(), KError> {
        self.require_fs()?;
        let done = std::fs::metadata(path).and_then(|_meta| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mut allow = _meta.permissions();
                allow.set_mode(allow.mode() | (allow.mode() & 0o444) >> 2);
                std::fs::set_permissions(path, allow)?;
            }
            Ok(())
        });
        done.map_err(|e| KError::runtime(format!("Cannot make runnable '{path}': {e}"), 0))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fs_remove(&mut self, path: &str) -> Result<(), KError> {
        self.require_fs()?;
        let p = std::path::Path::new(path);
        if p.is_dir() {
            std::fs::remove_dir(p)
                .map_err(|e| KError::runtime(format!("Cannot remove directory '{path}': {e}"), 0))
        } else {
            std::fs::remove_file(p)
                .map_err(|e| KError::runtime(format!("Cannot remove '{path}': {e}"), 0))
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn read_module(
        &mut self,
        from_path: Option<&str>,
        spec: &str,
    ) -> Result<(String, String), KError> {
        use std::io::Read;
        if spec.is_empty() {
            return Err(KError::runtime("Import path cannot be empty", 0));
        }
        let rel = if source_stem(spec).len() < spec.len() {
            spec.to_string()
        } else {
            format!("{spec}.kv")
        };
        let parent = from_path
            .and_then(|p| std::path::Path::new(p).parent())
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(&self.base_dir);
        let target = parent
            .join(&rel)
            .canonicalize()
            .map_err(|e| KError::runtime(format!("Cannot import '{spec}': {e}"), 0))?;
        let root = self
            .base_dir
            .canonicalize()
            .unwrap_or_else(|_| self.base_dir.clone());
        if !self.allow_fs && !target.starts_with(&root) {
            return Err(KError::runtime(
                format!("Import '{spec}' escapes project directory (pass --allow-fs)"),
                0,
            ));
        }
        let file = std::fs::File::open(&target)
            .map_err(|e| KError::runtime(format!("Cannot open module '{spec}': {e}"), 0))?;
        let mut bytes = Vec::new();
        file.take((MAX_FS_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| KError::runtime(format!("Cannot read module '{spec}': {e}"), 0))?;
        if bytes.len() > MAX_FS_BYTES {
            return Err(KError::runtime("Imported module exceeds 16 MiB limit", 0));
        }
        let text = String::from_utf8(bytes)
            .map_err(|_| KError::runtime(format!("Module '{spec}' is not valid UTF-8"), 0))?;
        Ok((target.to_string_lossy().into_owned(), text))
    }

    #[cfg(target_arch = "wasm32")]
    fn fs_read(&mut self, _path: &str) -> Result<String, KError> {
        self.require_fs()?;
        Ok(String::new())
    }
}

/// Deterministic in-memory host used by tests and embedders (never touches disk).
pub struct BufferHost {
    pub output: String,
    pub stderr: String,
    pub clock_ms: f64,
    pub unix_time_ms: f64,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub allow_env: bool,
    pub inputs: VecDeque<String>,
    pub files: HashMap<String, String>,
    pub byte_files: HashMap<String, Vec<u8>>,
    pub dirs: HashSet<String>,
    pub modules: HashMap<String, String>,
    pub allow_fs: bool,
    pub dom_text: HashMap<String, String>,
    pub dom_log: Vec<(String, Vec<String>)>,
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
            stderr: String::new(),
            clock_ms: 0.0,
            unix_time_ms: 1_700_000_000_000.0,
            args: Vec::new(),
            env: HashMap::new(),
            allow_env: true,
            inputs: VecDeque::new(),
            files: HashMap::new(),
            byte_files: HashMap::new(),
            dirs: HashSet::new(),
            modules: HashMap::new(),
            allow_fs: true,
            dom_text: HashMap::new(),
            dom_log: Vec::new(),
        }
    }

    fn require_fs(&self) -> Result<(), KError> {
        if !self.allow_fs {
            return Err(KError::runtime(
                "File access disabled — pass --allow-fs to enable sys.fs",
                0,
            ));
        }
        Ok(())
    }
}

impl Host for BufferHost {
    fn write_out(&mut self, text: &str) {
        self.output.push_str(text);
    }

    fn write_err(&mut self, text: &str) {
        self.stderr.push_str(text);
    }

    fn elapsed_ms(&self) -> f64 {
        self.clock_ms
    }

    fn time_ms(&self) -> f64 {
        self.unix_time_ms
    }

    fn cli_args(&self) -> Vec<String> {
        self.args.clone()
    }

    fn env_get(&self, key: &str) -> Result<Option<String>, KError> {
        if !self.allow_env {
            return Err(KError::runtime(
                "Environment access disabled — pass --allow-env to enable sys.env",
                0,
            ));
        }
        Ok(self.env.get(key).cloned())
    }

    fn read_line(&mut self, prompt: &str) -> Result<Option<String>, KError> {
        if !prompt.is_empty() {
            self.output.push_str(prompt);
        }
        Ok(self.inputs.pop_front())
    }

    fn read_stdin_line(&mut self) -> Result<Option<String>, KError> {
        Ok(self.inputs.pop_front())
    }

    fn fs_read(&mut self, path: &str) -> Result<String, KError> {
        self.require_fs()?;
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| KError::runtime(format!("Cannot open '{path}': not found"), 0))
    }

    fn fs_write(&mut self, path: &str, content: &str) -> Result<(), KError> {
        self.require_fs()?;
        if content.len() > MAX_FS_BYTES {
            return Err(KError::runtime("Write payload exceeds 16 MiB limit", 0));
        }
        self.files.insert(path.to_string(), content.to_string());
        Ok(())
    }

    fn fs_read_bytes(&mut self, path: &str) -> Result<Vec<u8>, KError> {
        self.require_fs()?;
        self.byte_files
            .get(path)
            .cloned()
            .ok_or_else(|| KError::runtime(format!("Cannot open '{path}': not found"), 0))
    }

    fn fs_write_bytes(&mut self, path: &str, content: &[u8]) -> Result<(), KError> {
        self.require_fs()?;
        if content.len() > MAX_FS_BYTES {
            return Err(KError::runtime("Write payload exceeds 16 MiB limit", 0));
        }
        self.byte_files.insert(path.to_string(), content.to_vec());
        Ok(())
    }

    fn fs_append(&mut self, path: &str, content: &str) -> Result<(), KError> {
        self.require_fs()?;
        let current = self.files.entry(path.to_string()).or_default();
        if current.len().saturating_add(content.len()) > MAX_FS_BYTES {
            return Err(KError::runtime("Append exceeds 16 MiB limit", 0));
        }
        current.push_str(content);
        Ok(())
    }

    fn fs_exists(&self, path: &str) -> Result<bool, KError> {
        self.require_fs()?;
        Ok(self.files.contains_key(path)
            || self.byte_files.contains_key(path)
            || self.dirs.contains(path)
            || self.fs_is_dir(path)?)
    }

    fn fs_is_dir(&self, path: &str) -> Result<bool, KError> {
        self.require_fs()?;
        let clean = path.trim_end_matches('/');
        if clean.is_empty() || clean == "." || self.dirs.contains(clean) {
            return Ok(true);
        }
        let prefix = format!("{clean}/");
        Ok(self.files.keys().any(|k| k.starts_with(&prefix))
            || self.byte_files.keys().any(|k| k.starts_with(&prefix))
            || self.dirs.iter().any(|k| k.starts_with(&prefix)))
    }

    fn fs_size(&self, path: &str) -> Result<u64, KError> {
        self.require_fs()?;
        if let Some(s) = self.files.get(path) {
            return Ok(s.len() as u64);
        }
        if let Some(b) = self.byte_files.get(path) {
            return Ok(b.len() as u64);
        }
        Err(KError::runtime(
            format!("Cannot stat '{path}': not found"),
            0,
        ))
    }

    fn fs_mkdir(&mut self, path: &str) -> Result<(), KError> {
        self.require_fs()?;
        let clean = path.trim_end_matches('/');
        if !clean.is_empty() && clean != "." {
            self.dirs.insert(clean.to_string());
        }
        Ok(())
    }

    fn fs_make_runnable(&mut self, path: &str) -> Result<(), KError> {
        if self.fs_exists(path)? {
            return Ok(());
        }
        Err(KError::runtime(
            format!("Cannot make runnable '{path}': not found"),
            0,
        ))
    }

    fn fs_remove(&mut self, path: &str) -> Result<(), KError> {
        self.require_fs()?;
        if self.files.remove(path).is_some() || self.byte_files.remove(path).is_some() {
            return Ok(());
        }
        let clean = path.trim_end_matches('/');
        let prefix = format!("{clean}/");
        if self.files.keys().any(|k| k.starts_with(&prefix))
            || self.byte_files.keys().any(|k| k.starts_with(&prefix))
            || self.dirs.iter().any(|k| k.starts_with(&prefix))
        {
            return Err(KError::runtime(
                format!("Cannot remove directory '{path}': not empty"),
                0,
            ));
        }
        if self.dirs.remove(clean) {
            return Ok(());
        }
        Err(KError::runtime(
            format!("Cannot remove '{path}': not found"),
            0,
        ))
    }

    fn fs_list_dir(&self, path: &str) -> Result<Vec<String>, KError> {
        self.require_fs()?;
        let prefix = if path == "." || path.is_empty() {
            ""
        } else {
            path.trim_end_matches('/')
        };
        let mut names: Vec<String> = self
            .files
            .keys()
            .filter(|k| {
                prefix.is_empty()
                    || k.as_str() == prefix
                    || k.strip_prefix(prefix)
                        .is_some_and(|rest| rest.starts_with('/'))
            })
            .cloned()
            .collect();
        sorting::sort_names(&mut names);
        Ok(names)
    }

    fn read_module(
        &mut self,
        from_path: Option<&str>,
        spec: &str,
    ) -> Result<(String, String), KError> {
        let key = resolve_virtual_module_path(from_path, spec);
        let src =
            self.modules.get(&key).cloned().ok_or_else(|| {
                KError::runtime(format!("Cannot open module '{spec}' ({key})"), 0)
            })?;
        Ok((key, src))
    }

    fn dom_call(&mut self, op: &str, args: &[String]) -> Result<Option<String>, KError> {
        self.dom_log.push((op.to_string(), args.to_vec()));
        match op {
            "set_text" => {
                if args.len() == 2 {
                    self.dom_text.insert(args[0].clone(), args[1].clone());
                }
                Ok(None)
            }
            "create" => {
                if args.len() == 4 && !args[2].is_empty() {
                    self.dom_text.insert(args[2].clone(), args[3].clone());
                }
                Ok(None)
            }
            "get_text" => Ok(Some(
                args.first()
                    .and_then(|id| self.dom_text.get(id))
                    .cloned()
                    .unwrap_or_default(),
            )),
            "clear" => {
                if let Some(id) = args.first() {
                    self.dom_text.remove(id);
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}

fn resolve_virtual_module_path(from_path: Option<&str>, spec: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if let Some(base) = from_path
        && let Some((dir, _)) = base.rsplit_once('/')
    {
        for seg in dir.split('/') {
            if !seg.is_empty() && seg != "." {
                parts.push(seg);
            }
        }
    }
    for seg in spec.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    let mut joined = parts.join("/");
    if source_stem(&joined).len() == joined.len() {
        joined.push_str(".kv");
    }
    joined
}

/// A file name without `.kv`, or `.kr` as files were called before release 0.6.0.
pub fn source_stem(name: &str) -> &str {
    name.strip_suffix(".kv")
        .or_else(|| name.strip_suffix(".kr"))
        .unwrap_or(name)
}

/// Persistent interactive session used by `kreal repl`, web playground, and embedders.
pub struct Session {
    vm: Vm,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Self {
            vm: Vm::new(Program::new()),
        }
    }

    pub fn eval_source(&mut self, source: &str, host: &mut dyn Host) -> Result<Value, KError> {
        let tokens = Lexer::new(source).tokenize()?;
        let stmts = parser::parse(tokens)?;
        let func_id = kir::compile_into(&stmts, self.vm.program_mut(), true)?;
        verify_program(self.vm.program_mut())?;
        self.vm.run_func(func_id, host)
    }

    pub fn trigger_dom_event(&mut self, id: &str, host: &mut dyn Host) -> Result<bool, KError> {
        self.vm.trigger_dom_event(id, host)
    }

    pub fn format_value(&self, val: Value) -> String {
        self.vm.format_value(val)
    }

    pub fn format_diagnostic(&self, err: &KError, source: Option<&str>) -> String {
        self.vm.format_diagnostic(err, source)
    }

    pub fn gc_stats(&self) -> GcStats {
        self.vm.gc_stats()
    }

    pub fn reset(&mut self) {
        self.vm = Vm::new(Program::new());
    }

    pub fn user_vars(&self) -> Vec<(String, String)> {
        self.vm.user_vars()
    }
}

pub fn compile_source(source: &str) -> Result<Program, KError> {
    let tokens = Lexer::new(source).tokenize()?;
    let stmts = parser::parse(tokens)?;
    let program = kir::compile_program(&stmts)?;
    verify_program(&program)?;
    Ok(program)
}

pub fn check_source(source: &str) -> Result<(), KError> {
    let _ = compile_source(source)?;
    Ok(())
}

pub fn disassemble_source(source: &str) -> Result<String, KError> {
    Ok(compile_source(source)?.disassemble())
}

pub fn run_source(source: &str, host: &mut dyn Host) -> Result<Value, KError> {
    let (val, _) = run_source_with_stats(source, host)?;
    Ok(val)
}

pub fn run_source_with_stats(
    source: &str,
    host: &mut dyn Host,
) -> Result<(Value, GcStats), KError> {
    let program = compile_source(source)?;
    let entry = program.entry_func;
    let mut vm = Vm::new(program);
    let val = vm.run_func(entry, host)?;
    Ok((val, vm.gc_stats()))
}

pub fn run_source_with_fuel(
    source: &str,
    host: &mut dyn Host,
    fuel: Option<u64>,
) -> Result<Value, String> {
    let program = compile_source(source).map_err(|e| e.to_string())?;
    let entry = program.entry_func;
    let mut vm = Vm::new(program);
    vm.set_fuel(fuel);
    vm.run_func(entry, host)
        .map_err(|e| vm.format_diagnostic(&e, Some(source)))
}

pub fn run_file_source(
    source: &str,
    host: &mut dyn Host,
    fuel: Option<u64>,
    entry_path: Option<&str>,
) -> Result<Value, String> {
    let program = compile_source(source).map_err(|e| e.to_string())?;
    let entry = program.entry_func;
    let mut vm = Vm::new(program);
    vm.set_fuel(fuel);
    vm.set_entry_path(entry_path.map(ToString::to_string));
    vm.run_func(entry, host)
        .map_err(|e| vm.format_diagnostic(&e, Some(source)))
}

pub fn run_program_with_fuel(
    program: Program,
    host: &mut dyn Host,
    fuel: Option<u64>,
    source: Option<&str>,
) -> Result<Value, String> {
    verify_program(&program).map_err(|e| e.to_string())?;
    let entry = program.entry_func;
    let mut vm = Vm::new(program);
    vm.set_fuel(fuel);
    vm.run_func(entry, host)
        .map_err(|e| vm.format_diagnostic(&e, source))
}

pub fn run_tests_source(
    source: &str,
    host: &mut dyn Host,
    entry_path: Option<&str>,
) -> Result<TestReport, String> {
    let program = compile_source(source).map_err(|e| e.to_string())?;
    let mut vm = Vm::new(program);
    vm.set_entry_path(entry_path.map(ToString::to_string));
    vm.run_tests(host)
        .map_err(|e| vm.format_diagnostic(&e, Some(source)))
}
