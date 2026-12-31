use crate::ast::{
    AssignTarget, BinOp, CallArg, Expr, ExprKind, MatchArm, ModelField, ModelMethod, Param, Stmt,
    StmtKind, TemplateExpr, UnaryOp, UseTarget,
};
use crate::error::KError;
use crate::lexer::Lexer;
use crate::token::{TemplatePart, Token, TokenKind};

/// Maximum nesting of blocks, brackets and unary chains. Keeps recursion bounded.
const MAX_NESTING: usize = 64;
/// Maximum operators, calls, indexes and field reads in one statement. Keeps the AST shallow.
const MAX_OPS: usize = 500;

pub fn parse(tokens: Vec<Token>) -> Result<Vec<Stmt>, KError> {
    let mut parser = Parser::new(tokens);
    parser.parse_block_until(&[])
}

/// `+ - * %` and negation over integer literals, checked like the VM.
fn fold_int(e: &Expr) -> Option<i64> {
    match &e.kind {
        ExprKind::Int(v) => Some(*v),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            expr,
        } => fold_int(expr)?.checked_neg(),
        ExprKind::Binary { op, left, right } => {
            let (a, b) = (fold_int(left)?, fold_int(right)?);
            match op {
                BinOp::Add => a.checked_add(b),
                BinOp::Sub => a.checked_sub(b),
                BinOp::Mul => a.checked_mul(b),
                BinOp::Mod => a.checked_rem(b),
                _ => None,
            }
        }
        _ => None,
    }
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
    ops: usize,
    /// Set while parsing the statements of a `defer`.
    in_cleanup: bool,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            depth: 0,
            ops: 0,
            in_cleanup: false,
        }
    }

    fn enter(&mut self) -> Result<(), KError> {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            let tok = self.current();
            return Err(KError::parse(
                format!("Code is nested too deeply (limit {MAX_NESTING})"),
                tok.line,
                tok.col,
            ));
        }
        Ok(())
    }

    fn count_op(&mut self) -> Result<(), KError> {
        self.ops += 1;
        if self.ops > MAX_OPS {
            let tok = self.current();
            return Err(KError::parse(
                format!("Expression is too long (limit {MAX_OPS} operations)"),
                tok.line,
                tok.col,
            ));
        }
        Ok(())
    }

    fn current(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| &self.tokens[self.tokens.len() - 1])
    }

    fn peek(&self, offset: usize) -> &Token {
        self.tokens
            .get(self.pos + offset)
            .unwrap_or_else(|| &self.tokens[self.tokens.len() - 1])
    }

    fn is_eof(&self) -> bool {
        self.current().kind == TokenKind::Eof
    }

    #[inline(never)]
    fn advance(&mut self) -> Token {
        let tok = self.current().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn skip_newlines(&mut self) {
        while self.current().kind == TokenKind::Newline {
            self.advance();
        }
    }

    fn skip_separators(&mut self) {
        while matches!(
            self.current().kind,
            TokenKind::Newline | TokenKind::Semicolon
        ) {
            self.advance();
        }
    }

    fn expect(&mut self, expected: TokenKind, label: &str) -> Result<Token, KError> {
        if self.current().kind == expected {
            Ok(self.advance())
        } else {
            let tok = self.current();
            Err(KError::parse(
                format!("Expected {label}, found {:?}", tok.kind),
                tok.line,
                tok.col,
            ))
        }
    }

    fn expect_ident(&mut self, label: &str) -> Result<(String, usize, usize), KError> {
        match self.current().kind.clone() {
            TokenKind::Ident(name) => {
                let tok = self.advance();
                Ok((name, tok.line, tok.col))
            }
            _ => {
                let tok = self.current();
                Err(KError::parse(
                    format!("Expected {label}, found {:?}", tok.kind),
                    tok.line,
                    tok.col,
                ))
            }
        }
    }

    fn consume_stmt_end(&mut self) -> Result<(), KError> {
        match self.current().kind {
            TokenKind::Newline | TokenKind::Semicolon => {
                self.advance();
                Ok(())
            }
            TokenKind::Eof
            | TokenKind::End
            | TokenKind::Else
            | TokenKind::ElseIf
            | TokenKind::Catch => Ok(()),
            _ => {
                let tok = self.current();
                Err(KError::parse(
                    format!("Expected end of line, found {:?}", tok.kind),
                    tok.line,
                    tok.col,
                ))
            }
        }
    }

    fn parse_block_until(&mut self, stops: &[TokenKind]) -> Result<Vec<Stmt>, KError> {
        let mut stmts = Vec::new();
        self.skip_separators();
        while !self.is_eof() && !stops.contains(&self.current().kind) {
            if self.at_defer() {
                stmts.push(self.parse_defer(stops)?);
                break;
            }
            stmts.push(self.parse_stmt()?);
            self.skip_separators();
        }
        Ok(stmts)
    }

    fn peek_kind(&self, ahead: usize) -> Option<&TokenKind> {
        self.tokens.get(self.pos + ahead).map(|t| &t.kind)
    }

    /// `defer` is not reserved: it starts a statement only before `:` and a
    /// new line, or before another statement's first word.
    fn at_defer(&self) -> bool {
        if !matches!(&self.current().kind, TokenKind::Ident(n) if n == "defer") {
            return false;
        }
        match self.peek_kind(1) {
            Some(TokenKind::Colon) => matches!(self.peek_kind(2), Some(TokenKind::Newline)),
            Some(TokenKind::Ident(_) | TokenKind::Print | TokenKind::Show) => true,
            _ => false,
        }
    }

    /// Parses the cleanup, then the rest of the enclosing block as its body.
    fn parse_defer(&mut self, stops: &[TokenKind]) -> Result<Stmt, KError> {
        let line = self.current().line;
        if self.in_cleanup {
            return Err(self.not_in_cleanup());
        }
        self.enter()?;
        self.advance();
        self.in_cleanup = true;
        let cleanup = if self.current().kind == TokenKind::Colon {
            self.advance();
            let block = self.parse_block_until(&[TokenKind::End])?;
            self.expect(TokenKind::End, "'end'")?;
            self.consume_stmt_end()?;
            block
        } else {
            vec![self.parse_stmt()?]
        };
        self.in_cleanup = false;
        let body = self.parse_block_until(stops)?;
        self.depth -= 1;
        Ok(Stmt {
            kind: StmtKind::Defer { cleanup, body },
            line,
        })
    }

    fn not_in_cleanup(&self) -> KError {
        let tok = self.current();
        KError::parse("Not allowed inside 'defer'", tok.line, tok.col)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, KError> {
        self.enter()?;
        self.ops = 0;
        let stmt = self.parse_stmt_inner();
        self.depth -= 1;
        stmt
    }

    fn parse_stmt_inner(&mut self) -> Result<Stmt, KError> {
        let line = self.current().line;
        if self.in_cleanup
            && matches!(
                self.current().kind,
                TokenKind::Return
                    | TokenKind::Break
                    | TokenKind::Continue
                    | TokenKind::Model
                    | TokenKind::Const
                    | TokenKind::Use
                    | TokenKind::Test
            )
        {
            return Err(self.not_in_cleanup());
        }
        if matches!(&self.current().kind, TokenKind::Ident(n) if n == "raise")
            && matches!(
                self.peek_kind(1),
                Some(TokenKind::Ident(_) | TokenKind::Text(_) | TokenKind::Template(_))
            )
        {
            self.advance();
            let value = self.parse_expr()?;
            self.consume_stmt_end()?;
            return Ok(Stmt {
                kind: StmtKind::Raise(value),
                line,
            });
        }
        // `example double(2) == 4`: desugars to a `test` block with one `assert`.
        if matches!(&self.current().kind, TokenKind::Ident(n) if n == "example")
            && matches!(
                self.peek_kind(1),
                Some(
                    TokenKind::Ident(_)
                        | TokenKind::Int(_)
                        | TokenKind::Float(_)
                        | TokenKind::Text(_)
                        | TokenKind::Template(_)
                        | TokenKind::True
                        | TokenKind::False
                        | TokenKind::None
                        | TokenKind::LBracket
                        | TokenKind::LBrace
                        | TokenKind::Not
                )
            )
        {
            if self.in_cleanup {
                return Err(self.not_in_cleanup());
            }
            self.advance();
            let condition = self.parse_expr()?;
            self.consume_stmt_end()?;
            return Ok(Stmt {
                kind: StmtKind::Test {
                    name: format!("example line {line}"),
                    provide: Vec::new(),
                    body: vec![Stmt {
                        kind: StmtKind::Assert {
                            condition,
                            message: None,
                        },
                        line,
                    }],
                },
                line,
            });
        }
        match self.current().kind {
            TokenKind::Const => self.parse_const(line),
            TokenKind::Print => {
                self.advance();
                let expr = self.parse_expr()?;
                self.consume_stmt_end()?;
                Ok(Stmt {
                    kind: StmtKind::Print(expr),
                    line,
                })
            }
            TokenKind::Show => {
                self.advance();
                let expr = self.parse_expr()?;
                self.consume_stmt_end()?;
                Ok(Stmt {
                    kind: StmtKind::Show(expr),
                    line,
                })
            }
            TokenKind::Assert => self.parse_assert(line),
            TokenKind::Use => self.parse_use(line),
            TokenKind::Test => self.parse_test(line),
            TokenKind::Return => self.parse_return(line),
            TokenKind::Break => {
                self.advance();
                self.consume_stmt_end()?;
                Ok(Stmt {
                    kind: StmtKind::Break,
                    line,
                })
            }
            TokenKind::Continue => {
                self.advance();
                self.consume_stmt_end()?;
                Ok(Stmt {
                    kind: StmtKind::Continue,
                    line,
                })
            }
            TokenKind::If => self.parse_if(line),
            TokenKind::Match => self.parse_match(line),
            TokenKind::For => self.parse_for_each(line),
            TokenKind::Repeat => self.parse_repeat(line),
            TokenKind::While => self.parse_while(line),
            TokenKind::When if self.peek(1).kind == TokenKind::LParen => {
                self.parse_expr_or_assign(line)
            }
            TokenKind::When => self.parse_function(line),
            TokenKind::Model => self.parse_model(line),
            TokenKind::Try => self.parse_try(line),
            _ => self.parse_expr_or_assign(line),
        }
    }

    fn parse_const(&mut self, line: usize) -> Result<Stmt, KError> {
        self.advance();
        let (name, _, _) = self.expect_ident("constant name")?;
        self.expect(TokenKind::Eq, "'='")?;
        let value = self.parse_expr()?;
        self.consume_stmt_end()?;
        Ok(Stmt {
            kind: StmtKind::Const { name, value },
            line,
        })
    }

    fn parse_assert(&mut self, line: usize) -> Result<Stmt, KError> {
        self.advance();
        let condition = self.parse_expr()?;
        let message = if self.current().kind == TokenKind::Comma {
            self.advance();
            Some(self.parse_expr()?)
        } else {
            None
        };
        self.consume_stmt_end()?;
        Ok(Stmt {
            kind: StmtKind::Assert { condition, message },
            line,
        })
    }

    fn parse_use(&mut self, line: usize) -> Result<Stmt, KError> {
        self.advance();
        if let TokenKind::Text(path) = self.current().kind.clone() {
            self.advance();
            let alias = if matches!(&self.current().kind, TokenKind::Ident(s) if s == "as") {
                self.advance();
                let (name, _, _) = self.expect_ident("module alias")?;
                Some(name)
            } else {
                None
            };
            self.consume_stmt_end()?;
            return Ok(Stmt {
                kind: StmtKind::Use(UseTarget::File { path, alias }),
                line,
            });
        }
        let (first, _, _) = self.expect_ident("module name")?;
        let mut path = vec![first];
        while self.current().kind == TokenKind::Dot {
            self.advance();
            let (seg, _, _) = self.expect_ident("module segment")?;
            path.push(seg);
        }
        self.consume_stmt_end()?;
        Ok(Stmt {
            kind: StmtKind::Use(UseTarget::Module(path)),
            line,
        })
    }

    fn parse_test(&mut self, line: usize) -> Result<Stmt, KError> {
        self.advance();
        let name = match self.current().kind.clone() {
            TokenKind::Text(s) => {
                self.advance();
                s
            }
            _ => {
                let tok = self.current();
                return Err(KError::parse(
                    "Expected test description string",
                    tok.line,
                    tok.col,
                ));
            }
        };
        let tok = self.current();
        let (at_line, at_col) = (tok.line, tok.col);
        let provide = self.parse_caps("provide")?.unwrap_or_default();
        if provide.iter().any(|c| c != "fs" && c != "clock") {
            return Err(KError::parse(
                "'provide' supports only fs and clock",
                at_line,
                at_col,
            ));
        }
        self.expect(TokenKind::Colon, "':'")?;
        let body = self.parse_block_until(&[TokenKind::End])?;
        self.expect(TokenKind::End, "'end'")?;
        self.consume_stmt_end()?;
        Ok(Stmt {
            kind: StmtKind::Test {
                name,
                provide,
                body,
            },
            line,
        })
    }

    fn parse_return(&mut self, line: usize) -> Result<Stmt, KError> {
        self.advance();
        let value = if matches!(
            self.current().kind,
            TokenKind::Newline
                | TokenKind::Semicolon
                | TokenKind::Eof
                | TokenKind::End
                | TokenKind::Else
                | TokenKind::ElseIf
                | TokenKind::Catch
        ) {
            None
        } else {
            Some(self.parse_expr()?)
        };
        self.consume_stmt_end()?;
        Ok(Stmt {
            kind: StmtKind::Return(value),
            line,
        })
    }

    fn parse_if(&mut self, line: usize) -> Result<Stmt, KError> {
        self.advance();
        let mut branches = Vec::new();
        let cond = self.parse_expr()?;
        self.expect(TokenKind::Colon, "':'")?;
        let body = self.parse_block_until(&[TokenKind::ElseIf, TokenKind::Else, TokenKind::End])?;
        branches.push((cond, body));

        while self.current().kind == TokenKind::ElseIf {
            self.advance();
            self.ops = 0;
            let elif_cond = self.parse_expr()?;
            self.expect(TokenKind::Colon, "':'")?;
            let elif_body =
                self.parse_block_until(&[TokenKind::ElseIf, TokenKind::Else, TokenKind::End])?;
            branches.push((elif_cond, elif_body));
        }

        let else_body = if self.current().kind == TokenKind::Else {
            self.advance();
            self.expect(TokenKind::Colon, "':'")?;
            Some(self.parse_block_until(&[TokenKind::End])?)
        } else {
            None
        };

        self.expect(TokenKind::End, "'end'")?;
        self.consume_stmt_end()?;
        Ok(Stmt {
            kind: StmtKind::If {
                branches,
                else_body,
            },
            line,
        })
    }

    fn parse_match(&mut self, line: usize) -> Result<Stmt, KError> {
        self.advance();
        let subject = self.parse_expr()?;
        self.expect(TokenKind::Colon, "':'")?;
        self.skip_separators();

        let mut arms = Vec::new();
        let mut default_body = None;

        while !self.is_eof() && self.current().kind != TokenKind::End {
            if self.current().kind == TokenKind::Default {
                self.advance();
                self.expect(TokenKind::Arrow, "'->'")?;
                let body = self.parse_stmt()?;
                default_body = Some(Box::new(body));
            } else {
                self.ops = 0;
                let pattern = self.parse_expr()?;
                self.expect(TokenKind::Arrow, "'->'")?;
                let body = self.parse_stmt()?;
                arms.push(MatchArm { pattern, body });
            }
            self.skip_separators();
        }

        self.expect(TokenKind::End, "'end'")?;
        self.consume_stmt_end()?;
        Ok(Stmt {
            kind: StmtKind::Match {
                subject,
                arms,
                default_body,
            },
            line,
        })
    }

    fn parse_for_each(&mut self, line: usize) -> Result<Stmt, KError> {
        self.advance();
        self.expect(TokenKind::Each, "'each'")?;
        let (var_name, _, _) = self.expect_ident("loop variable name")?;
        self.expect(TokenKind::In, "'in'")?;
        let iterable = self.parse_expr()?;
        self.expect(TokenKind::Colon, "':'")?;
        let body = self.parse_block_until(&[TokenKind::End])?;
        self.expect(TokenKind::End, "'end'")?;
        self.consume_stmt_end()?;
        Ok(Stmt {
            kind: StmtKind::ForEach {
                var_name,
                iterable,
                body,
            },
            line,
        })
    }

    fn parse_repeat(&mut self, line: usize) -> Result<Stmt, KError> {
        self.advance();
        let count = self.parse_expr()?;
        self.expect(TokenKind::Times, "'times'")?;
        self.expect(TokenKind::Colon, "':'")?;
        let body = self.parse_block_until(&[TokenKind::End])?;
        self.expect(TokenKind::End, "'end'")?;
        self.consume_stmt_end()?;
        Ok(Stmt {
            kind: StmtKind::Repeat { count, body },
            line,
        })
    }

    fn parse_while(&mut self, line: usize) -> Result<Stmt, KError> {
        self.advance();
        let condition = self.parse_expr()?;
        self.expect(TokenKind::Colon, "':'")?;
        let body = self.parse_block_until(&[TokenKind::End])?;
        self.expect(TokenKind::End, "'end'")?;
        self.consume_stmt_end()?;
        Ok(Stmt {
            kind: StmtKind::While { condition, body },
            line,
        })
    }

    fn parse_params(&mut self) -> Result<Vec<Param>, KError> {
        self.expect(TokenKind::LParen, "'('")?;
        self.skip_newlines();
        let mut params = Vec::new();
        while self.current().kind != TokenKind::RParen {
            let (param_name, _, _) = self.expect_ident("parameter name")?;
            let default = if self.current().kind == TokenKind::Eq {
                self.advance();
                self.ops = 0;
                Some(self.parse_expr()?)
            } else {
                None
            };
            params.push(Param {
                name: param_name,
                default,
            });
            self.skip_newlines();
            if self.current().kind == TokenKind::Comma {
                self.advance();
                self.skip_newlines();
            } else {
                break;
            }
        }
        self.expect(TokenKind::RParen, "')'")?;
        Ok(params)
    }

    /// `word {a, b}` before the colon: `needs`, `fails` or `provide`.
    fn parse_caps(&mut self, word: &str) -> Result<Option<Vec<String>>, KError> {
        if !matches!(&self.current().kind, TokenKind::Ident(n) if n == word) {
            return Ok(None);
        }
        self.advance();
        self.expect(TokenKind::LBrace, "'{'")?;
        self.skip_newlines();
        let mut caps = Vec::new();
        while self.current().kind != TokenKind::RBrace {
            caps.push(self.expect_ident("capability name")?.0);
            self.skip_newlines();
            if self.current().kind != TokenKind::Comma {
                break;
            }
            self.advance();
            self.skip_newlines();
        }
        self.expect(TokenKind::RBrace, "'}'")?;
        Ok(Some(caps))
    }

    fn parse_function(&mut self, line: usize) -> Result<Stmt, KError> {
        self.advance();
        let (name, _, _) = self.expect_ident("function name")?;
        let params = self.parse_params()?;
        let needs = self.parse_caps("needs")?;
        let fails = self.parse_caps("fails")?;
        self.expect(TokenKind::Colon, "':'")?;
        let body = self.parse_block_until(&[TokenKind::End])?;
        self.expect(TokenKind::End, "'end'")?;
        self.consume_stmt_end()?;
        Ok(Stmt {
            kind: StmtKind::Function {
                name,
                params,
                needs,
                fails,
                body,
            },
            line,
        })
    }

    fn parse_model(&mut self, line: usize) -> Result<Stmt, KError> {
        self.advance();
        let (name, _, _) = self.expect_ident("model name")?;
        self.expect(TokenKind::Colon, "':'")?;
        self.skip_separators();

        let mut fields = Vec::new();
        let mut methods = Vec::new();
        while !self.is_eof() && self.current().kind != TokenKind::End {
            if self.current().kind == TokenKind::When {
                let mline = self.advance().line;
                let (mname, _, _) = self.expect_ident("method name")?;
                let params = self.parse_params()?;
                let needs = self.parse_caps("needs")?;
                let fails = self.parse_caps("fails")?;
                self.expect(TokenKind::Colon, "':'")?;
                let body = self.parse_block_until(&[TokenKind::End])?;
                self.expect(TokenKind::End, "'end'")?;
                methods.push(ModelMethod {
                    name: mname,
                    params,
                    needs,
                    fails,
                    body,
                    line: mline,
                });
            } else {
                let (field_name, _, _) = self.expect_ident("field name")?;
                let default = if self.current().kind == TokenKind::Eq {
                    self.advance();
                    self.ops = 0;
                    Some(self.parse_expr()?)
                } else {
                    None
                };
                fields.push(ModelField {
                    name: field_name,
                    default,
                });
            }
            self.skip_separators();
        }

        self.expect(TokenKind::End, "'end'")?;
        self.consume_stmt_end()?;
        Ok(Stmt {
            kind: StmtKind::Model {
                name,
                fields,
                methods,
            },
            line,
        })
    }

    fn parse_try(&mut self, line: usize) -> Result<Stmt, KError> {
        self.advance();
        self.expect(TokenKind::Colon, "':'")?;
        let try_body = self.parse_block_until(&[TokenKind::Catch])?;
        self.expect(TokenKind::Catch, "'catch'")?;
        let (err_name, _, _) = self.expect_ident("error variable name")?;
        self.expect(TokenKind::Colon, "':'")?;
        let catch_body = self.parse_block_until(&[TokenKind::End])?;
        self.expect(TokenKind::End, "'end'")?;
        self.consume_stmt_end()?;
        Ok(Stmt {
            kind: StmtKind::TryCatch {
                try_body,
                err_name,
                catch_body,
            },
            line,
        })
    }

    fn parse_expr_or_assign(&mut self, line: usize) -> Result<Stmt, KError> {
        let lhs = self.parse_expr()?;
        let assign_op = match self.current().kind {
            TokenKind::Eq => Some(None),
            TokenKind::PlusEq => Some(Some(BinOp::Add)),
            TokenKind::MinusEq => Some(Some(BinOp::Sub)),
            TokenKind::StarEq => Some(Some(BinOp::Mul)),
            TokenKind::SlashEq => Some(Some(BinOp::Div)),
            _ => None,
        };

        if let Some(op) = assign_op {
            let tok = self.advance();
            let target = match lhs.kind {
                ExprKind::Var(name) => AssignTarget::Var(name),
                ExprKind::Field { object, name } => AssignTarget::Field {
                    object: *object,
                    name,
                },
                ExprKind::Index { object, index } => AssignTarget::Index {
                    object: *object,
                    index: *index,
                },
                _ => {
                    return Err(KError::parse(
                        "Invalid assignment target",
                        tok.line,
                        tok.col,
                    ));
                }
            };
            let value = self.parse_expr()?;
            self.consume_stmt_end()?;
            Ok(Stmt {
                kind: StmtKind::Assign { target, op, value },
                line,
            })
        } else {
            self.consume_stmt_end()?;
            Ok(Stmt {
                kind: StmtKind::Expr(lhs),
                line,
            })
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, KError> {
        self.enter()?;
        let expr = self.parse_or();
        self.depth -= 1;
        expr
    }

    /// `name otherwise "guest"`: binds tighter than a comparison. The word is not
    /// reserved, so it can still name things.
    fn parse_otherwise(&mut self) -> Result<Expr, KError> {
        let expr = self.parse_add()?;
        if !matches!(&self.current().kind, TokenKind::Ident(n) if n == "otherwise") {
            return Ok(expr);
        }
        self.enter()?;
        self.count_op()?;
        let line = self.advance().line;
        let right = self.parse_otherwise()?;
        self.depth -= 1;
        Ok(binary(BinOp::Otherwise, expr, right, line))
    }

    fn parse_or(&mut self) -> Result<Expr, KError> {
        let mut expr = self.parse_and()?;
        while self.current().kind == TokenKind::Or {
            self.count_op()?;
            let line = self.advance().line;
            let right = self.parse_and()?;
            expr = binary(BinOp::Or, expr, right, line);
        }
        Ok(expr)
    }

    fn parse_and(&mut self) -> Result<Expr, KError> {
        let mut expr = self.parse_not()?;
        while self.current().kind == TokenKind::And {
            self.count_op()?;
            let line = self.advance().line;
            let right = self.parse_not()?;
            expr = binary(BinOp::And, expr, right, line);
        }
        Ok(expr)
    }

    fn parse_not(&mut self) -> Result<Expr, KError> {
        if self.current().kind == TokenKind::Not {
            let line = self.advance().line;
            self.enter()?;
            let inner = self.parse_not();
            self.depth -= 1;
            return Ok(unary(UnaryOp::Not, inner?, line));
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<Expr, KError> {
        let mut expr = self.parse_otherwise()?;
        loop {
            let line = self.current().line;
            let op = match self.current().kind {
                TokenKind::EqEq => BinOp::Eq,
                TokenKind::NotEq => BinOp::NotEq,
                TokenKind::Lt => BinOp::Lt,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::LtEq => BinOp::LtEq,
                TokenKind::GtEq => BinOp::GtEq,
                TokenKind::In => BinOp::In,
                TokenKind::Is => {
                    self.count_op()?;
                    self.advance();
                    let negated = if self.current().kind == TokenKind::Not {
                        self.advance();
                        true
                    } else {
                        false
                    };
                    self.expect(TokenKind::None, "'none'")?;
                    let op = if negated {
                        UnaryOp::IsNotNone
                    } else {
                        UnaryOp::IsNone
                    };
                    expr = unary(op, expr, line);
                    continue;
                }
                _ => break,
            };
            self.count_op()?;
            self.advance();
            let right = self.parse_otherwise()?;
            expr = binary(op, expr, right, line);
        }
        Ok(expr)
    }

    fn parse_add(&mut self) -> Result<Expr, KError> {
        let mut expr = self.parse_mul()?;
        loop {
            let op = match self.current().kind {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            self.count_op()?;
            let line = self.advance().line;
            let right = self.parse_mul()?;
            expr = binary(op, expr, right, line);
        }
        Ok(expr)
    }

    fn parse_mul(&mut self) -> Result<Expr, KError> {
        let mut expr = self.parse_unary()?;
        loop {
            let op = match self.current().kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                TokenKind::Percent => BinOp::Mod,
                _ => break,
            };
            self.count_op()?;
            let line = self.advance().line;
            let right = self.parse_unary()?;
            expr = binary(op, expr, right, line);
        }
        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<Expr, KError> {
        if self.current().kind == TokenKind::Minus {
            let line = self.advance().line;
            // `-9223372036854775808` is a literal. With `^` after it, the
            // minus would apply to the power, so that stays an overflow error.
            if self.current().kind == TokenKind::IntMin && self.peek(1).kind != TokenKind::Caret {
                self.advance();
                return Ok(Expr {
                    kind: ExprKind::Int(i64::MIN),
                    line,
                });
            }
            self.enter()?;
            let inner = self.parse_unary();
            self.depth -= 1;
            return Ok(unary(UnaryOp::Neg, inner?, line));
        }
        self.parse_power()
    }

    fn parse_power(&mut self) -> Result<Expr, KError> {
        let base = self.parse_postfix()?;
        if self.current().kind == TokenKind::Caret {
            let line = self.advance().line;
            self.enter()?;
            let exp = self.parse_unary();
            self.depth -= 1;
            return Ok(binary(BinOp::Pow, base, exp?, line));
        }
        Ok(base)
    }

    fn parse_postfix(&mut self) -> Result<Expr, KError> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.current().kind {
                TokenKind::Dot => {
                    self.count_op()?;
                    let line = self.advance().line;
                    let (name, _, _) = self.expect_ident("field or method name")?;
                    if self.current().kind == TokenKind::LParen {
                        self.advance();
                        let args = self.parse_plain_args()?;
                        expr = Expr {
                            kind: ExprKind::MethodCall {
                                object: Box::new(expr),
                                method: name,
                                args,
                            },
                            line,
                        };
                    } else {
                        expr = Expr {
                            kind: ExprKind::Field {
                                object: Box::new(expr),
                                name,
                            },
                            line,
                        };
                    }
                }
                TokenKind::LParen => {
                    self.count_op()?;
                    let line = self.advance().line;
                    let args = self.parse_call_args()?;
                    expr = Expr {
                        kind: ExprKind::Call {
                            callee: Box::new(expr),
                            args,
                        },
                        line,
                    };
                }
                TokenKind::LBracket => {
                    self.count_op()?;
                    let line = self.advance().line;
                    self.skip_newlines();
                    let index = self.parse_expr()?;
                    self.skip_newlines();
                    self.expect(TokenKind::RBracket, "']'")?;
                    expr = Expr {
                        kind: ExprKind::Index {
                            object: Box::new(expr),
                            index: Box::new(index),
                        },
                        line,
                    };
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_plain_args(&mut self) -> Result<Vec<Expr>, KError> {
        self.skip_newlines();
        let mut args = Vec::new();
        while self.current().kind != TokenKind::RParen {
            args.push(self.parse_expr()?);
            self.skip_newlines();
            if self.current().kind == TokenKind::Comma {
                self.advance();
                self.skip_newlines();
            } else {
                break;
            }
        }
        self.expect(TokenKind::RParen, "')'")?;
        Ok(args)
    }

    fn parse_call_args(&mut self) -> Result<Vec<CallArg>, KError> {
        self.skip_newlines();
        let mut args = Vec::new();
        while self.current().kind != TokenKind::RParen {
            let named = if matches!(self.current().kind, TokenKind::Ident(_))
                && self.peek(1).kind == TokenKind::Colon
            {
                let (name, _, _) = self.expect_ident("argument name")?;
                self.advance();
                Some(name)
            } else {
                None
            };
            let value = self.parse_expr()?;
            args.push(CallArg { name: named, value });
            self.skip_newlines();
            if self.current().kind == TokenKind::Comma {
                self.advance();
                self.skip_newlines();
            } else {
                break;
            }
        }
        self.expect(TokenKind::RParen, "')'")?;
        Ok(args)
    }

    fn parse_template(&mut self, parts: Vec<TemplatePart>) -> Result<Vec<TemplateExpr>, KError> {
        let mut out = Vec::with_capacity(parts.len());
        for part in parts {
            match part {
                TemplatePart::Literal(s) => out.push(TemplateExpr::Literal(s)),
                TemplatePart::Expr { source, line, col } => {
                    let tokens = Lexer::new_at(&source, line, col).tokenize()?;
                    let mut inner = Parser::new(tokens);
                    inner.depth = self.depth;
                    inner.ops = self.ops;
                    inner.skip_newlines();
                    let expr = inner.parse_expr()?;
                    inner.skip_newlines();
                    if !inner.is_eof() {
                        let tok = inner.current();
                        return Err(KError::parse(
                            "Unexpected token inside string interpolation",
                            tok.line,
                            tok.col,
                        ));
                    }
                    self.ops = inner.ops;
                    out.push(TemplateExpr::Expr(expr));
                }
            }
        }
        Ok(out)
    }

    fn parse_lambda(&mut self, line: usize) -> Result<Expr, KError> {
        self.advance();
        let params = self.parse_params()?;
        self.expect(TokenKind::Colon, "':'")?;
        let body = self.parse_block_until(&[TokenKind::End])?;
        self.expect(TokenKind::End, "'end'")?;
        Ok(Expr {
            kind: ExprKind::Lambda { params, body },
            line,
        })
    }

    fn parse_primary(&mut self) -> Result<Expr, KError> {
        let tok = self.current().clone();
        let line = tok.line;
        let kind = match tok.kind {
            TokenKind::Int(v) => ExprKind::Int(v),
            TokenKind::IntMin => {
                return Err(KError::lex(
                    "Integer overflow in literal '9223372036854775808'",
                    tok.line,
                    tok.col,
                ));
            }
            TokenKind::Float(v) => ExprKind::Float(v),
            TokenKind::Text(s) => ExprKind::Text(s),
            TokenKind::True => ExprKind::Bool(true),
            TokenKind::False => ExprKind::Bool(false),
            TokenKind::None => ExprKind::None,
            // `comptime 60 * 60`: whole-number arithmetic done by the compiler.
            TokenKind::Ident(name)
                if name == "comptime" && matches!(self.peek_kind(1), Some(TokenKind::Int(_))) =>
            {
                self.advance();
                let inner = self.parse_expr()?;
                let value = fold_int(&inner).ok_or_else(|| {
                    KError::parse(
                        "'comptime' needs whole-number arithmetic that does not overflow",
                        tok.line,
                        tok.col,
                    )
                })?;
                return Ok(Expr {
                    kind: ExprKind::Int(value),
                    line,
                });
            }
            TokenKind::Ident(name) => ExprKind::Var(name),
            TokenKind::When => return self.parse_lambda(line),
            TokenKind::Template(parts) => {
                self.advance();
                let kind = ExprKind::Template(self.parse_template(parts)?);
                return Ok(Expr { kind, line });
            }
            TokenKind::LParen => {
                self.advance();
                self.skip_newlines();
                let inner = self.parse_expr()?;
                self.skip_newlines();
                self.expect(TokenKind::RParen, "')'")?;
                return Ok(inner);
            }
            TokenKind::LBracket => return self.parse_list(line),
            TokenKind::LBrace => return self.parse_map(line),
            other => {
                return Err(KError::parse(
                    format!("Expected expression, found {other:?}"),
                    tok.line,
                    tok.col,
                ));
            }
        };
        self.advance();
        Ok(Expr { kind, line })
    }

    fn parse_list(&mut self, line: usize) -> Result<Expr, KError> {
        self.advance();
        self.skip_newlines();
        let mut items = Vec::new();
        while self.current().kind != TokenKind::RBracket {
            items.push(self.parse_expr()?);
            self.skip_newlines();
            if self.current().kind == TokenKind::Comma {
                self.advance();
                self.skip_newlines();
            } else {
                break;
            }
        }
        self.expect(TokenKind::RBracket, "']'")?;
        Ok(Expr {
            kind: ExprKind::List(items),
            line,
        })
    }

    fn parse_map(&mut self, line: usize) -> Result<Expr, KError> {
        self.advance();
        self.skip_newlines();
        let mut entries = Vec::new();
        while self.current().kind != TokenKind::RBrace {
            let key = match self.current().kind.clone() {
                TokenKind::Ident(k) | TokenKind::Text(k) => {
                    self.advance();
                    k
                }
                _ => {
                    let cur = self.current();
                    return Err(KError::parse(
                        "Expected map key (identifier or text)",
                        cur.line,
                        cur.col,
                    ));
                }
            };
            self.expect(TokenKind::Colon, "':'")?;
            self.skip_newlines();
            let val = self.parse_expr()?;
            entries.push((key, val));
            self.skip_newlines();
            if self.current().kind == TokenKind::Comma {
                self.advance();
                self.skip_newlines();
            } else {
                break;
            }
        }
        self.expect(TokenKind::RBrace, "'}'")?;
        Ok(Expr {
            kind: ExprKind::Map(entries),
            line,
        })
    }
}

fn binary(op: BinOp, left: Expr, right: Expr, line: usize) -> Expr {
    Expr {
        kind: ExprKind::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        line,
    }
}

fn unary(op: UnaryOp, expr: Expr, line: usize) -> Expr {
    Expr {
        kind: ExprKind::Unary {
            op,
            expr: Box::new(expr),
        },
        line,
    }
}
