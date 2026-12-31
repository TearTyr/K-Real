//! `test "…" provide {fs, clock}:` — run one test against stand-in services.
//!
//! `fs` is an empty in-memory filesystem that lasts for that test only, and
//! `clock` is stopped. Everything else still goes to the real host.

use std::collections::{BTreeMap, BTreeSet};

use crate::Host;
use crate::error::KError;

pub const FS: u8 = 1;
pub const CLOCK: u8 = 2;

const STOPPED_UNIX_MS: f64 = 1_700_000_000_000.0;
const MAX_BYTES: usize = 16 * 1024 * 1024;

pub(crate) fn mask(names: &[String]) -> u8 {
    names.iter().fold(0, |m, n| match n.as_str() {
        "fs" => m | FS,
        "clock" => m | CLOCK,
        _ => m,
    })
}

pub(crate) struct Provided<'a> {
    real: &'a mut dyn Host,
    mask: u8,
    files: BTreeMap<String, Vec<u8>>,
    dirs: BTreeSet<String>,
    used: usize,
}

impl<'a> Provided<'a> {
    pub(crate) fn new(real: &'a mut dyn Host, mask: u8) -> Self {
        Self {
            real,
            mask,
            files: BTreeMap::new(),
            dirs: BTreeSet::new(),
            used: 0,
        }
    }

    fn fake(&self, cap: u8) -> bool {
        self.mask & cap != 0
    }

    /// Stores `content`, keeping the whole filesystem within `MAX_BYTES`.
    fn put(&mut self, path: &str, content: Vec<u8>) -> Result<(), KError> {
        let old = self.files.get(path).map_or(0, Vec::len);
        let used = self.used.saturating_sub(old).saturating_add(content.len());
        if used > MAX_BYTES {
            return Err(KError::runtime("In-memory filesystem exceeds 16 MiB", 0));
        }
        self.used = used;
        self.files.insert(clean(path).to_string(), content);
        Ok(())
    }

    fn get(&self, path: &str) -> Result<Vec<u8>, KError> {
        self.files
            .get(clean(path))
            .cloned()
            .ok_or_else(|| KError::runtime(format!("Cannot open '{path}': not found"), 0))
    }
}

fn clean(path: &str) -> &str {
    path.strip_prefix("./").unwrap_or(path)
}

impl Host for Provided<'_> {
    fn write_out(&mut self, text: &str) {
        self.real.write_out(text);
    }

    fn write_err(&mut self, text: &str) {
        self.real.write_err(text);
    }

    fn elapsed_ms(&self) -> f64 {
        if self.fake(CLOCK) {
            0.0
        } else {
            self.real.elapsed_ms()
        }
    }

    fn time_ms(&self) -> f64 {
        if self.fake(CLOCK) {
            STOPPED_UNIX_MS
        } else {
            self.real.time_ms()
        }
    }

    fn cli_args(&self) -> Vec<String> {
        self.real.cli_args()
    }

    fn env_get(&self, key: &str) -> Result<Option<String>, KError> {
        self.real.env_get(key)
    }

    fn py_call(&mut self, request: &str) -> Result<String, KError> {
        self.real.py_call(request)
    }

    fn read_line(&mut self, prompt: &str) -> Result<Option<String>, KError> {
        self.real.read_line(prompt)
    }

    fn read_stdin_line(&mut self) -> Result<Option<String>, KError> {
        self.real.read_stdin_line()
    }

    fn fs_read(&mut self, path: &str) -> Result<String, KError> {
        if !self.fake(FS) {
            return self.real.fs_read(path);
        }
        String::from_utf8(self.get(path)?)
            .map_err(|_| KError::runtime(format!("File '{path}' is not valid UTF-8 text"), 0))
    }

    fn fs_write(&mut self, path: &str, content: &str) -> Result<(), KError> {
        if !self.fake(FS) {
            return self.real.fs_write(path, content);
        }
        self.put(path, content.as_bytes().to_vec())
    }

    fn fs_read_bytes(&mut self, path: &str) -> Result<Vec<u8>, KError> {
        if !self.fake(FS) {
            return self.real.fs_read_bytes(path);
        }
        self.get(path)
    }

    fn fs_write_bytes(&mut self, path: &str, content: &[u8]) -> Result<(), KError> {
        if !self.fake(FS) {
            return self.real.fs_write_bytes(path, content);
        }
        self.put(path, content.to_vec())
    }

    fn fs_append(&mut self, path: &str, content: &str) -> Result<(), KError> {
        if !self.fake(FS) {
            return self.real.fs_append(path, content);
        }
        let mut bytes = self.files.get(clean(path)).cloned().unwrap_or_default();
        bytes.extend_from_slice(content.as_bytes());
        self.put(clean(path), bytes)
    }

    fn fs_exists(&self, path: &str) -> Result<bool, KError> {
        if !self.fake(FS) {
            return self.real.fs_exists(path);
        }
        let path = clean(path).trim_end_matches('/');
        let dir = format!("{path}/");
        Ok(path == "."
            || path.is_empty()
            || self.files.contains_key(path)
            || self.dirs.contains(path)
            || self.files.keys().any(|k| k.starts_with(&dir))
            || self.dirs.iter().any(|k| k.starts_with(&dir)))
    }

    fn fs_is_dir(&self, path: &str) -> Result<bool, KError> {
        if !self.fake(FS) {
            return self.real.fs_is_dir(path);
        }
        let path = clean(path).trim_end_matches('/');
        if path == "." || path.is_empty() || self.dirs.contains(path) {
            return Ok(true);
        }
        let dir = format!("{path}/");
        Ok(self.files.keys().any(|k| k.starts_with(&dir))
            || self.dirs.iter().any(|k| k.starts_with(&dir)))
    }

    fn fs_size(&self, path: &str) -> Result<u64, KError> {
        if !self.fake(FS) {
            return self.real.fs_size(path);
        }
        let path = clean(path);
        self.files
            .get(path)
            .map(|b| b.len() as u64)
            .ok_or_else(|| KError::runtime(format!("Cannot stat '{path}': not found"), 0))
    }

    fn fs_make_runnable(&mut self, path: &str) -> Result<(), KError> {
        if !self.fake(FS) {
            return self.real.fs_make_runnable(path);
        }
        self.get(path).map(|_| ())
    }

    fn fs_mkdir(&mut self, path: &str) -> Result<(), KError> {
        if !self.fake(FS) {
            return self.real.fs_mkdir(path);
        }
        let path = clean(path).trim_end_matches('/');
        if !path.is_empty() && path != "." {
            self.dirs.insert(path.to_string());
        }
        Ok(())
    }

    fn fs_remove(&mut self, path: &str) -> Result<(), KError> {
        if !self.fake(FS) {
            return self.real.fs_remove(path);
        }
        let path = clean(path).trim_end_matches('/');
        if let Some(old) = self.files.remove(path) {
            self.used = self.used.saturating_sub(old.len());
            return Ok(());
        }
        let dir = format!("{path}/");
        if self.files.keys().any(|k| k.starts_with(&dir))
            || self.dirs.iter().any(|k| k.starts_with(&dir))
        {
            return Err(KError::runtime(
                format!("Cannot remove directory '{path}': not empty"),
                0,
            ));
        }
        if self.dirs.remove(path) {
            return Ok(());
        }
        Err(KError::runtime(
            format!("Cannot remove '{path}': not found"),
            0,
        ))
    }

    fn fs_list_dir(&self, path: &str) -> Result<Vec<String>, KError> {
        if !self.fake(FS) {
            return self.real.fs_list_dir(path);
        }
        let dir = clean(path).trim_end_matches('/');
        let prefix = if dir == "." || dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        let mut names: Vec<String> = self
            .files
            .keys()
            .filter_map(|k| k.strip_prefix(&prefix))
            .map(|rest| rest.split('/').next().unwrap_or(rest).to_string())
            .collect();
        if names.is_empty() && !prefix.is_empty() {
            return Err(KError::runtime(
                format!("Cannot list directory '{path}': not found"),
                0,
            ));
        }
        crate::sorting::sort_names(&mut names);
        names.dedup();
        Ok(names)
    }

    fn read_module(
        &mut self,
        from_path: Option<&str>,
        spec: &str,
    ) -> Result<(String, String), KError> {
        self.real.read_module(from_path, spec)
    }

    fn dom_call(&mut self, op: &str, args: &[String]) -> Result<Option<String>, KError> {
        self.real.dom_call(op, args)
    }
}
