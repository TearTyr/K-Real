use crate::error::KError;
use crate::token::{TemplatePart, Token, TokenKind, keyword_kind};

pub struct Lexer {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    col: usize,
}

impl Lexer {
    pub fn new(source: &str) -> Self {
        Self::new_at(source, 1, 1)
    }

    pub fn new_at(source: &str, line: usize, col: usize) -> Self {
        Self {
            chars: source.chars().collect(),
            pos: 0,
            line,
            col,
        }
    }

    pub fn tokenize(&mut self) -> Result<Vec<Token>, KError> {
        let mut tokens = Vec::new();
        while let Some(ch) = self.peek() {
            let line = self.line;
            let col = self.col;
            match ch {
                ' ' | '\t' | '\r' => {
                    self.advance();
                }
                '#' => {
                    while let Some(c) = self.peek() {
                        if c == '\n' {
                            break;
                        }
                        self.advance();
                    }
                }
                '\n' => {
                    self.advance();
                    if tokens
                        .last()
                        .is_some_and(|t: &Token| t.kind != TokenKind::Newline)
                    {
                        tokens.push(Token {
                            kind: TokenKind::Newline,
                            line,
                            col,
                        });
                    }
                }
                '"' => tokens.push(self.lex_string()?),
                '0'..='9' => tokens.push(self.lex_number()?),
                c if c.is_ascii_alphabetic() || c == '_' => tokens.push(self.lex_ident()),
                '+' => tokens.push(self.lex_pair('=', TokenKind::PlusEq, TokenKind::Plus)),
                '-' => {
                    self.advance();
                    let kind = if self.match_char('=') {
                        TokenKind::MinusEq
                    } else if self.match_char('>') {
                        TokenKind::Arrow
                    } else {
                        TokenKind::Minus
                    };
                    tokens.push(Token { kind, line, col });
                }
                '*' => tokens.push(self.lex_pair('=', TokenKind::StarEq, TokenKind::Star)),
                '/' => tokens.push(self.lex_pair('=', TokenKind::SlashEq, TokenKind::Slash)),
                '%' => tokens.push(self.single(TokenKind::Percent)),
                '^' => tokens.push(self.single(TokenKind::Caret)),
                '=' => tokens.push(self.lex_pair('=', TokenKind::EqEq, TokenKind::Eq)),
                '!' => {
                    self.advance();
                    if self.match_char('=') {
                        tokens.push(Token {
                            kind: TokenKind::NotEq,
                            line,
                            col,
                        });
                    } else {
                        return Err(KError::lex("Unexpected '!'; use 'not' or '!='", line, col));
                    }
                }
                '<' => tokens.push(self.lex_pair('=', TokenKind::LtEq, TokenKind::Lt)),
                '>' => tokens.push(self.lex_pair('=', TokenKind::GtEq, TokenKind::Gt)),
                '(' => tokens.push(self.single(TokenKind::LParen)),
                ')' => tokens.push(self.single(TokenKind::RParen)),
                '[' => tokens.push(self.single(TokenKind::LBracket)),
                ']' => tokens.push(self.single(TokenKind::RBracket)),
                '{' => tokens.push(self.single(TokenKind::LBrace)),
                '}' => tokens.push(self.single(TokenKind::RBrace)),
                ',' => tokens.push(self.single(TokenKind::Comma)),
                ':' => tokens.push(self.single(TokenKind::Colon)),
                '.' => tokens.push(self.single(TokenKind::Dot)),
                ';' => tokens.push(self.single(TokenKind::Semicolon)),
                other => {
                    return Err(KError::lex(
                        format!("Unexpected character '{other}'"),
                        line,
                        col,
                    ));
                }
            }
        }
        tokens.push(Token {
            kind: TokenKind::Eof,
            line: self.line,
            col: self.col,
        });
        Ok(tokens)
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_next(&self) -> Option<char> {
        self.chars.get(self.pos + 1).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.chars.get(self.pos).copied()?;
        self.pos += 1;
        if ch == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    fn match_char(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn single(&mut self, kind: TokenKind) -> Token {
        let line = self.line;
        let col = self.col;
        self.advance();
        Token { kind, line, col }
    }

    fn lex_pair(&mut self, next: char, pair_kind: TokenKind, single_kind: TokenKind) -> Token {
        let line = self.line;
        let col = self.col;
        self.advance();
        let kind = if self.match_char(next) {
            pair_kind
        } else {
            single_kind
        };
        Token { kind, line, col }
    }

    fn lex_ident(&mut self) -> Token {
        let line = self.line;
        let col = self.col;
        let mut text = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                text.push(ch);
                self.advance();
            } else {
                break;
            }
        }
        let kind = keyword_kind(&text).unwrap_or(TokenKind::Ident(text));
        Token { kind, line, col }
    }

    fn lex_number(&mut self) -> Result<Token, KError> {
        let line = self.line;
        let col = self.col;
        let mut text = String::new();
        let mut is_float = false;

        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() {
                text.push(ch);
                self.advance();
            } else if ch == '_' {
                self.advance();
            } else {
                break;
            }
        }

        if self.peek() == Some('.') && self.peek_next().is_some_and(|c| c.is_ascii_digit()) {
            is_float = true;
            text.push('.');
            self.advance();
            while let Some(ch) = self.peek() {
                if ch.is_ascii_digit() {
                    text.push(ch);
                    self.advance();
                } else if ch == '_' {
                    self.advance();
                } else {
                    break;
                }
            }
        }

        if is_float {
            let val = text
                .parse::<f64>()
                .map_err(|_| KError::lex(format!("Invalid float '{text}'"), line, col))?;
            Ok(Token {
                kind: TokenKind::Float(val),
                line,
                col,
            })
        } else if text == "9223372036854775808" {
            Ok(Token {
                kind: TokenKind::IntMin,
                line,
                col,
            })
        } else {
            let val = text.parse::<i64>().map_err(|_| {
                KError::lex(format!("Integer overflow in literal '{text}'"), line, col)
            })?;
            Ok(Token {
                kind: TokenKind::Int(val),
                line,
                col,
            })
        }
    }

    fn lex_string(&mut self) -> Result<Token, KError> {
        let start_line = self.line;
        let start_col = self.col;
        self.advance(); // opening '"'

        let mut parts: Vec<TemplatePart> = Vec::new();
        let mut buf = String::new();
        let mut has_interp = false;

        while let Some(ch) = self.advance() {
            match ch {
                '"' => {
                    if !has_interp {
                        return Ok(Token {
                            kind: TokenKind::Text(buf),
                            line: start_line,
                            col: start_col,
                        });
                    }
                    if !buf.is_empty() {
                        parts.push(TemplatePart::Literal(buf));
                    }
                    return Ok(Token {
                        kind: TokenKind::Template(parts),
                        line: start_line,
                        col: start_col,
                    });
                }
                '\\' => {
                    let esc = self.advance().ok_or_else(|| {
                        KError::lex("Unterminated escape sequence", self.line, self.col)
                    })?;
                    match esc {
                        'n' => buf.push('\n'),
                        'r' => buf.push('\r'),
                        't' => buf.push('\t'),
                        '\\' => buf.push('\\'),
                        '"' => buf.push('"'),
                        '{' => buf.push('{'),
                        '}' => buf.push('}'),
                        other => {
                            return Err(KError::lex(
                                format!("Unknown escape '\\{other}'"),
                                self.line,
                                self.col,
                            ));
                        }
                    }
                }
                '{' => {
                    has_interp = true;
                    if !buf.is_empty() {
                        parts.push(TemplatePart::Literal(std::mem::take(&mut buf)));
                    }
                    let expr_line = self.line;
                    let expr_col = self.col;
                    let mut expr_src = String::new();
                    let mut depth = 1usize;
                    let mut in_inner_str = false;
                    let mut closed = false;

                    while let Some(c) = self.advance() {
                        if in_inner_str {
                            expr_src.push(c);
                            if c == '\\' {
                                if let Some(esc) = self.advance() {
                                    expr_src.push(esc);
                                }
                            } else if c == '"' {
                                in_inner_str = false;
                            }
                        } else if c == '"' {
                            in_inner_str = true;
                            expr_src.push(c);
                        } else if c == '{' {
                            depth += 1;
                            expr_src.push(c);
                        } else if c == '}' {
                            depth -= 1;
                            if depth == 0 {
                                closed = true;
                                break;
                            }
                            expr_src.push(c);
                        } else {
                            expr_src.push(c);
                        }
                    }

                    if !closed {
                        return Err(KError::lex(
                            "Unterminated '{...}' string interpolation",
                            expr_line,
                            expr_col,
                        ));
                    }
                    if expr_src.trim().is_empty() {
                        return Err(KError::lex("Empty '{}' interpolation", expr_line, expr_col));
                    }
                    parts.push(TemplatePart::Expr {
                        source: expr_src,
                        line: expr_line,
                        col: expr_col,
                    });
                }
                other => buf.push(other),
            }
        }

        Err(KError::lex(
            "Unterminated text literal",
            start_line,
            start_col,
        ))
    }
}
