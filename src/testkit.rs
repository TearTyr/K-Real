use std::collections::{HashMap, VecDeque};
use std::fmt::Write;

use crate::Host;
use crate::error::KError;

const DEFAULT_SEED: u64 = 0x9e37_79b9_7f4a_7c15;

/// Execution caps for deterministic sandboxed tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    pub max_fuel: u64,
    pub max_output_bytes: usize,
    pub max_dom_ops: usize,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            max_fuel: 1_000_000,
            max_output_bytes: 1024 * 1024,
            max_dom_ops: 4_096,
        }
    }
}

/// Deterministic in-memory `Host` with optional sandboxing and resource budgets.
pub struct OverlayHost {
    pub output: String,
    pub truncated: bool,
    pub clock_ms: f64,
    pub unix_time_ms: f64,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub allow_env: bool,
    pub inputs: VecDeque<String>,
    pub files: HashMap<String, String>,
    pub byte_files: HashMap<String, Vec<u8>>,
    pub allow_fs: bool,
    pub dom_text: HashMap<String, String>,
    pub dom_log: Vec<(String, Vec<String>)>,
    pub budget: Budget,
}

impl Default for OverlayHost {
    fn default() -> Self {
        Self::new()
    }
}

impl OverlayHost {
    pub fn new() -> Self {
        Self {
            output: String::new(),
            truncated: false,
            clock_ms: 0.0,
            unix_time_ms: 1_700_000_000_000.0,
            args: Vec::new(),
            env: HashMap::new(),
            allow_env: false,
            inputs: VecDeque::new(),
            files: HashMap::new(),
            byte_files: HashMap::new(),
            allow_fs: false,
            dom_text: HashMap::new(),
            dom_log: Vec::new(),
            budget: Budget::default(),
        }
    }

    pub fn with_budget(mut self, budget: Budget) -> Self {
        self.budget = budget;
        self
    }

    fn require_fs(&self) -> Result<(), KError> {
        if !self.allow_fs {
            return Err(KError::runtime("sys.fs disabled in OverlayHost", 0));
        }
        Ok(())
    }
}

impl Host for OverlayHost {
    fn write_out(&mut self, text: &str) {
        if self.truncated {
            return;
        }
        let room = self
            .budget
            .max_output_bytes
            .saturating_sub(self.output.len());
        if text.len() > room {
            self.output
                .push_str(&text[..floor_char_boundary(text, room)]);
            self.truncated = true;
            return;
        }
        self.output.push_str(text);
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
            return Err(KError::runtime("sys.env disabled in OverlayHost", 0));
        }
        Ok(self.env.get(key).cloned())
    }

    fn read_line(&mut self, prompt: &str) -> Result<Option<String>, KError> {
        if !prompt.is_empty() {
            self.write_out(prompt);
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
        self.byte_files.insert(path.to_string(), content.to_vec());
        Ok(())
    }

    fn fs_append(&mut self, path: &str, content: &str) -> Result<(), KError> {
        self.require_fs()?;
        self.files
            .entry(path.to_string())
            .or_default()
            .push_str(content);
        Ok(())
    }

    fn fs_exists(&self, path: &str) -> Result<bool, KError> {
        self.require_fs()?;
        Ok(self.files.contains_key(path) || self.byte_files.contains_key(path))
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
        crate::sorting::sort_names(&mut names);
        Ok(names)
    }

    fn dom_call(&mut self, op: &str, args: &[String]) -> Result<Option<String>, KError> {
        if self.dom_log.len() >= self.budget.max_dom_ops {
            return Err(KError::runtime("DOM op budget exceeded", 0));
        }
        self.dom_log.push((op.to_string(), args.to_vec()));
        match op {
            "set_text" if args.len() == 2 => {
                self.dom_text.insert(args[0].clone(), args[1].clone());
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

/// Deterministic xorshift64* PRNG with recorded replay tape.
#[derive(Debug, Clone)]
pub struct TapeRng {
    state: u64,
    pub tape: Vec<u64>,
}

impl TapeRng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 { DEFAULT_SEED } else { seed },
            tape: Vec::new(),
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        let out = x.wrapping_mul(0x2545_f491_4f6c_dd1d);
        self.tape.push(out);
        out
    }

    pub fn next_range(&mut self, upper_excl: u64) -> u64 {
        if upper_excl <= 1 {
            return 0;
        }
        self.next_u64() % upper_excl
    }
}

/// Encodes a failing property test seed and input tape into a compact replay token.
pub fn record_replay_token(seed: u64, tape: &[u64]) -> String {
    let mut out = String::new();
    let _ = write!(out, "kreal-replay:{seed:x}:{}:", tape.len());
    for (idx, &v) in tape.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let _ = write!(out, "{v:x}");
    }
    out
}

/// Decodes a token produced by `record_replay_token`.
pub fn parse_replay_token(token: &str) -> Result<(u64, Vec<u64>), KError> {
    let rest = token
        .strip_prefix("kreal-replay:")
        .ok_or_else(|| KError::io("Invalid replay token prefix"))?;
    let mut parts = rest.splitn(3, ':');
    let seed_hex = parts
        .next()
        .ok_or_else(|| KError::io("Missing seed in replay token"))?;
    let len_str = parts
        .next()
        .ok_or_else(|| KError::io("Missing length in replay token"))?;
    let vals_str = parts
        .next()
        .ok_or_else(|| KError::io("Missing values in replay token"))?;
    let seed =
        u64::from_str_radix(seed_hex, 16).map_err(|_| KError::io("Invalid hex seed in token"))?;
    let expected_len = len_str
        .parse::<usize>()
        .map_err(|_| KError::io("Invalid length in replay token"))?;
    let mut tape = Vec::with_capacity(expected_len);
    if !vals_str.is_empty() {
        for piece in vals_str.split(',') {
            let v = u64::from_str_radix(piece, 16)
                .map_err(|_| KError::io("Invalid hex tape entry in token"))?;
            tape.push(v);
        }
    }
    if tape.len() != expected_len {
        return Err(KError::io("Replay token tape length mismatch"));
    }
    Ok((seed, tape))
}

/// Encodes a replay token bound to compiler `version` and source `src_hash`.
pub fn record_bound_replay_token(version: &str, src_hash: &str, seed: u64, tape: &[u64]) -> String {
    let mut out = String::new();
    let _ = write!(
        out,
        "kreal-replay-v2:{version}:{src_hash}:{seed:x}:{}:",
        tape.len()
    );
    for (idx, &v) in tape.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let _ = write!(out, "{v:x}");
    }
    out
}

/// Decodes a bound replay token, rejecting stale versions or mismatched source hashes.
pub fn parse_bound_replay_token(
    token: &str,
    expected_version: &str,
    expected_src_hash: &str,
) -> Result<(u64, Vec<u64>), KError> {
    let rest = token
        .strip_prefix("kreal-replay-v2:")
        .ok_or_else(|| KError::io("Invalid bound replay token prefix"))?;
    let mut parts = rest.splitn(3, ':');
    let version = parts
        .next()
        .ok_or_else(|| KError::io("Missing version in replay token"))?;
    let src_hash = parts
        .next()
        .ok_or_else(|| KError::io("Missing source hash in replay token"))?;
    let tail = parts
        .next()
        .ok_or_else(|| KError::io("Missing tape payload in replay token"))?;
    if version != expected_version {
        return Err(KError::io("Stale replay token compiler version"));
    }
    if src_hash != expected_src_hash {
        return Err(KError::io("Replay token source hash mismatch"));
    }
    parse_replay_token(&format!("kreal-replay:{tail}"))
}

/// Delta-minimization (`ddmin`) shrinker returning a minimal subsequence where `fails` holds.
pub fn shrink_tape<F>(tape: &[u64], mut fails: F) -> Vec<u64>
where
    F: FnMut(&[u64]) -> bool,
{
    let mut cur = tape.to_vec();
    if cur.is_empty() {
        return cur;
    }
    let mut chunk = (cur.len() / 2).max(1);
    while !cur.is_empty() {
        let mut i = 0usize;
        let mut shrunk = false;
        while i < cur.len() {
            let end = (i + chunk).min(cur.len());
            let mut candidate = Vec::with_capacity(cur.len() - (end - i));
            candidate.extend_from_slice(&cur[..i]);
            candidate.extend_from_slice(&cur[end..]);
            if fails(&candidate) {
                cur = candidate;
                shrunk = true;
            } else {
                i = end;
            }
        }
        if !shrunk {
            if chunk == 1 {
                break;
            }
            chunk = (chunk / 2).max(1);
        }
    }
    cur
}

fn floor_char_boundary(s: &str, max_bytes: usize) -> usize {
    let mut end = max_bytes.min(s.len());
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    end
}
