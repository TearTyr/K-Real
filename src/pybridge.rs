//! Python bridge: one `python3` child per host, one JSON line each way.
//! The core stays dependency-free and a Python crash cannot take the VM down.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

/// Longest reply accepted from Python.
const MAX_REPLY: u64 = 16 * 1024 * 1024;

const SERVER: &str = include_str!("pybridge.py");

pub struct PyBridge {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl PyBridge {
    /// Starts `$KREAL_PYTHON`, or `python3`, or `python`.
    pub fn start() -> Result<Self, String> {
        let chosen = std::env::var("KREAL_PYTHON").ok();
        let names: Vec<&str> = match &chosen {
            Some(p) => vec![p.as_str()],
            None => vec!["python3", "python"],
        };
        for name in names {
            let spawned = Command::new(name)
                .args(["-u", "-c", SERVER])
                .env("PYTHONIOENCODING", "utf-8")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn();
            let Ok(mut child) = spawned else { continue };
            let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
                return Err("Could not open pipes to Python".to_string());
            };
            return Ok(Self {
                child,
                stdin: Some(stdin),
                stdout: BufReader::new(stdout),
            });
        }
        Err("Python was not found (set KREAL_PYTHON)".to_string())
    }

    /// Sends `[name, args, kwargs]` as one line and reads one reply line.
    pub fn request(&mut self, line: &str) -> Result<String, String> {
        let lost = || "The Python process stopped".to_string();
        let stdin = self.stdin.as_mut().ok_or_else(lost)?;
        writeln!(stdin, "{line}")
            .and_then(|()| stdin.flush())
            .map_err(|_| lost())?;
        let mut reply = String::new();
        (&mut self.stdout)
            .take(MAX_REPLY)
            .read_line(&mut reply)
            .map_err(|_| lost())?;
        if !reply.ends_with('\n') {
            // Truncated or gone: the stream can no longer be trusted.
            self.stdin = None;
            return Err(if reply.is_empty() {
                lost()
            } else {
                "Python reply is too large".to_string()
            });
        }
        Ok(reply)
    }
}

impl Drop for PyBridge {
    fn drop(&mut self) {
        self.stdin = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
