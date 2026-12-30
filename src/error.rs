use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Lex,
    Parse,
    Compile,
    Runtime,
    Io,
    Exit,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Lex => "LexError",
            Self::Parse => "ParseError",
            Self::Compile => "CompileError",
            Self::Runtime => "RuntimeError",
            Self::Io => "IoError",
            Self::Exit => "Exit",
        };
        write!(f, "{label}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KError {
    pub kind: ErrorKind,
    pub message: String,
    pub line: usize,
    pub col: usize,
}

// Marked cold so error text is built out of line, away from the code that runs.
impl KError {
    #[cold]
    #[inline(never)]
    pub fn lex(message: impl Into<String>, line: usize, col: usize) -> Self {
        Self {
            kind: ErrorKind::Lex,
            message: message.into(),
            line,
            col,
        }
    }

    #[cold]
    #[inline(never)]
    pub fn parse(message: impl Into<String>, line: usize, col: usize) -> Self {
        Self {
            kind: ErrorKind::Parse,
            message: message.into(),
            line,
            col,
        }
    }

    #[cold]
    #[inline(never)]
    pub fn compile(message: impl Into<String>, line: usize, col: usize) -> Self {
        Self {
            kind: ErrorKind::Compile,
            message: message.into(),
            line,
            col,
        }
    }

    #[cold]
    #[inline(never)]
    pub fn runtime(message: impl Into<String>, line: usize) -> Self {
        Self {
            kind: ErrorKind::Runtime,
            message: message.into(),
            line,
            col: 1,
        }
    }

    #[cold]
    #[inline(never)]
    pub fn io(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Io,
            message: message.into(),
            line: 0,
            col: 0,
        }
    }

    pub fn exit(code: i32, line: usize) -> Self {
        Self {
            kind: ErrorKind::Exit,
            message: code.to_string(),
            line,
            col: 0,
        }
    }

    pub fn exit_code(&self) -> Option<i32> {
        (self.kind == ErrorKind::Exit)
            .then(|| self.message.parse::<i32>().ok())
            .flatten()
    }
}

impl fmt::Display for KError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line > 0 {
            write!(
                f,
                "{} at line {}:{} — {}",
                self.kind, self.line, self.col, self.message
            )
        } else {
            write!(f, "{} — {}", self.kind, self.message)
        }
    }
}

impl std::error::Error for KError {}
