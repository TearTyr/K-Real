use crate::MAX_FS_BYTES;
use crate::arena::Arena;
use crate::error::KError;
use crate::intern::{Interner, SymId};
use crate::shape::ShapeTable;
use crate::value::{MapRepr, Obj, ObjId, Value};

const MAX_JSON_DEPTH: usize = 64;

pub fn parse_json(
    input: &str,
    arena: &mut Arena,
    intern: &mut Interner,
    shapes: &mut ShapeTable,
    line: usize,
) -> Result<Value, KError> {
    if input.len() > MAX_FS_BYTES {
        return Err(KError::runtime(
            "JSON input exceeds 16 MiB size limit",
            line,
        ));
    }
    let mut parser = JsonParser {
        chars: input.chars().collect(),
        pos: 0,
        depth: 0,
        line,
        arena,
        intern,
        shapes,
    };
    parser.skip_ws();
    let value = parser.parse_value()?;
    parser.skip_ws();
    if parser.peek().is_some() {
        return Err(KError::runtime("Unexpected trailing data in JSON", line));
    }
    Ok(value)
}

pub fn stringify_json(
    value: Value,
    arena: &Arena,
    intern: &Interner,
    shapes: &ShapeTable,
    line: usize,
) -> Result<String, KError> {
    let mut out = String::new();
    let mut active = Vec::new();
    write_json(value, arena, intern, shapes, &mut out, &mut active, 0, line)?;
    Ok(out)
}

struct JsonParser<'a> {
    chars: Vec<char>,
    pos: usize,
    depth: usize,
    line: usize,
    arena: &'a mut Arena,
    intern: &'a mut Interner,
    shapes: &'a mut ShapeTable,
}

impl JsonParser<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.chars.get(self.pos).copied()?;
        self.pos += 1;
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.advance();
        }
    }

    fn enter(&mut self) -> Result<(), KError> {
        self.depth += 1;
        if self.depth > MAX_JSON_DEPTH {
            return Err(KError::runtime(
                format!("JSON nesting exceeds limit ({MAX_JSON_DEPTH})"),
                self.line,
            ));
        }
        Ok(())
    }

    fn expect_keyword(&mut self, word: &str, val: Value) -> Result<Value, KError> {
        for expected in word.chars() {
            if self.advance() != Some(expected) {
                return Err(KError::runtime(
                    format!("Invalid JSON token (expected '{word}')"),
                    self.line,
                ));
            }
        }
        Ok(val)
    }

    fn parse_value(&mut self) -> Result<Value, KError> {
        self.skip_ws();
        match self.peek() {
            Some('n') => self.expect_keyword("null", Value::None),
            Some('t') => self.expect_keyword("true", Value::Bool(true)),
            Some('f') => self.expect_keyword("false", Value::Bool(false)),
            Some('"') => {
                let s = self.parse_string()?;
                self.arena.alloc_text(s, self.line)
            }
            Some('[') => self.parse_array(),
            Some('{') => self.parse_object(),
            Some('-' | '0'..='9') => self.parse_number(),
            Some(c) => Err(KError::runtime(
                format!("Unexpected JSON character '{c}'"),
                self.line,
            )),
            None => Err(KError::runtime("Unexpected end of JSON input", self.line)),
        }
    }

    fn parse_string(&mut self) -> Result<String, KError> {
        self.advance();
        let mut out = String::new();
        while let Some(ch) = self.advance() {
            match ch {
                '"' => return Ok(out),
                '\\' => {
                    let esc = self.advance().ok_or_else(|| {
                        KError::runtime("Unterminated escape in JSON string", self.line)
                    })?;
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{0008}'),
                        'f' => out.push('\u{000C}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => out.push(self.parse_unicode_escape()?),
                        other => {
                            return Err(KError::runtime(
                                format!("Invalid JSON escape '\\{other}'"),
                                self.line,
                            ));
                        }
                    }
                }
                c if (c as u32) < 0x20 => {
                    return Err(KError::runtime(
                        "Unescaped control character in JSON string",
                        self.line,
                    ));
                }
                other => out.push(other),
            }
        }
        Err(KError::runtime("Unterminated JSON string", self.line))
    }

    fn parse_hex4(&mut self) -> Result<u32, KError> {
        let mut val = 0u32;
        for _ in 0..4 {
            let ch = self.advance().ok_or_else(|| {
                KError::runtime("Incomplete \\u escape in JSON string", self.line)
            })?;
            let digit = ch.to_digit(16).ok_or_else(|| {
                KError::runtime("Invalid hex digit in JSON \\u escape", self.line)
            })?;
            val = (val << 4) | digit;
        }
        Ok(val)
    }

    fn parse_unicode_escape(&mut self) -> Result<char, KError> {
        let code = self.parse_hex4()?;
        if (0xD800..=0xDBFF).contains(&code) {
            if self.advance() != Some('\\') || self.advance() != Some('u') {
                return Err(KError::runtime(
                    "Invalid Unicode surrogate in JSON",
                    self.line,
                ));
            }
            let low = self.parse_hex4()?;
            if !(0xDC00..=0xDFFF).contains(&low) {
                return Err(KError::runtime(
                    "Invalid Unicode surrogate pair in JSON",
                    self.line,
                ));
            }
            let scalar = 0x10000 + (((code - 0xD800) << 10) | (low - 0xDC00));
            return char::from_u32(scalar)
                .ok_or_else(|| KError::runtime("Invalid Unicode scalar in JSON", self.line));
        }
        if (0xDC00..=0xDFFF).contains(&code) {
            return Err(KError::runtime(
                "Invalid lone low surrogate in JSON",
                self.line,
            ));
        }
        char::from_u32(code)
            .ok_or_else(|| KError::runtime("Invalid Unicode escape in JSON", self.line))
    }

    fn parse_number(&mut self) -> Result<Value, KError> {
        let mut buf = String::new();
        let mut is_float = false;

        if self.peek() == Some('-') {
            buf.push('-');
            self.advance();
        }
        match self.peek() {
            Some('0') => {
                buf.push('0');
                self.advance();
            }
            Some('1'..='9') => {
                while let Some(c) = self.peek() {
                    if c.is_ascii_digit() {
                        buf.push(c);
                        self.advance();
                    } else {
                        break;
                    }
                }
            }
            _ => return Err(KError::runtime("Invalid JSON number", self.line)),
        }
        if self.peek() == Some('.') {
            is_float = true;
            buf.push('.');
            self.advance();
            let mut digits = 0usize;
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() {
                    buf.push(c);
                    self.advance();
                    digits += 1;
                } else {
                    break;
                }
            }
            if digits == 0 {
                return Err(KError::runtime(
                    "Invalid fraction in JSON number",
                    self.line,
                ));
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            is_float = true;
            buf.push('e');
            self.advance();
            if let Some(sign @ ('+' | '-')) = self.peek() {
                buf.push(sign);
                self.advance();
            }
            let mut digits = 0usize;
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() {
                    buf.push(c);
                    self.advance();
                    digits += 1;
                } else {
                    break;
                }
            }
            if digits == 0 {
                return Err(KError::runtime(
                    "Invalid exponent in JSON number",
                    self.line,
                ));
            }
        }

        if !is_float && let Ok(n) = buf.parse::<i64>() {
            return Ok(Value::Int(n));
        }
        let f = buf
            .parse::<f64>()
            .map_err(|_| KError::runtime(format!("Invalid JSON number '{buf}'"), self.line))?;
        if !f.is_finite() {
            return Err(KError::runtime("JSON number out of range", self.line));
        }
        Ok(Value::Float(f))
    }

    fn parse_array(&mut self) -> Result<Value, KError> {
        self.enter()?;
        self.advance();
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(']') {
            self.advance();
            self.depth -= 1;
            return self.arena.alloc_list(items, self.line);
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.advance() {
                Some(',') => continue,
                Some(']') => break,
                _ => {
                    return Err(KError::runtime(
                        "Expected ',' or ']' in JSON array",
                        self.line,
                    ));
                }
            }
        }
        self.depth -= 1;
        self.arena.alloc_list(items, self.line)
    }

    fn parse_object(&mut self) -> Result<Value, KError> {
        self.enter()?;
        self.advance();
        self.skip_ws();
        let mut map = MapRepr::new();
        if self.peek() == Some('}') {
            self.advance();
            self.depth -= 1;
            return self.arena.alloc_map(map, self.line);
        }
        loop {
            self.skip_ws();
            if self.peek() != Some('"') {
                return Err(KError::runtime(
                    "Expected string key in JSON object",
                    self.line,
                ));
            }
            let key_str = self.parse_string()?;
            let key = self.intern.intern(&key_str, self.line)?;
            self.skip_ws();
            if self.advance() != Some(':') {
                return Err(KError::runtime("Expected ':' in JSON object", self.line));
            }
            let val = self.parse_value()?;
            map.insert(key, val, self.shapes);
            self.skip_ws();
            match self.advance() {
                Some(',') => continue,
                Some('}') => break,
                _ => {
                    return Err(KError::runtime(
                        "Expected ',' or '}' in JSON object",
                        self.line,
                    ));
                }
            }
        }
        self.depth -= 1;
        self.arena.alloc_map(map, self.line)
    }
}

fn push_checked(out: &mut String, piece: &str, line: usize) -> Result<(), KError> {
    if out.len().saturating_add(piece.len()) > MAX_FS_BYTES {
        return Err(KError::runtime(
            "JSON output exceeds 16 MiB size limit",
            line,
        ));
    }
    out.push_str(piece);
    Ok(())
}

pub fn push_json_string(out: &mut String, s: &str, line: usize) -> Result<(), KError> {
    push_checked(out, "\"", line)?;
    let bytes = s.as_bytes();
    let mut start = 0usize;
    for (idx, &b) in bytes.iter().enumerate() {
        let esc = match b {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            0x08 => "\\b",
            0x0c => "\\f",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            0x00..=0x1f => {
                if idx > start {
                    push_checked(out, &s[start..idx], line)?;
                }
                let hex = format!("\\u{b:04x}");
                push_checked(out, &hex, line)?;
                start = idx + 1;
                continue;
            }
            _ => continue,
        };
        if idx > start {
            push_checked(out, &s[start..idx], line)?;
        }
        push_checked(out, esc, line)?;
        start = idx + 1;
    }
    if start < bytes.len() {
        push_checked(out, &s[start..], line)?;
    }
    push_checked(out, "\"", line)
}

#[allow(clippy::too_many_arguments)]
fn write_json(
    value: Value,
    arena: &Arena,
    intern: &Interner,
    shapes: &ShapeTable,
    out: &mut String,
    active: &mut Vec<ObjId>,
    depth: usize,
    line: usize,
) -> Result<(), KError> {
    if depth > MAX_JSON_DEPTH {
        return Err(KError::runtime(
            format!("JSON nesting exceeds limit ({MAX_JSON_DEPTH})"),
            line,
        ));
    }
    match value {
        Value::None => push_checked(out, "null", line),
        Value::Bool(b) => push_checked(out, if b { "true" } else { "false" }, line),
        Value::Int(n) => push_checked(out, crate::vm::itoa(n, &mut [0; 20]), line),
        Value::Float(f) => {
            if !f.is_finite() {
                return Err(KError::runtime(
                    "Cannot serialize NaN or Infinity to JSON",
                    line,
                ));
            }
            push_checked(out, &f.to_string(), line)
        }
        Value::Sym(sym) => push_json_string(out, intern.get(sym), line),
        Value::Obj(id) => match arena.get(id) {
            Some(Obj::Text(s)) => push_json_string(out, s, line),
            Some(Obj::InlineText(it)) => push_json_string(out, it.as_str(), line),
            Some(Obj::List(list)) => {
                if active.contains(&id) {
                    return Err(KError::runtime(
                        "Cannot serialize circular list to JSON",
                        line,
                    ));
                }
                active.push(id);
                push_checked(out, "[", line)?;
                for (idx, &item) in list.iter().enumerate() {
                    if idx > 0 {
                        push_checked(out, ",", line)?;
                    }
                    write_json(item, arena, intern, shapes, out, active, depth + 1, line)?;
                }
                active.pop();
                push_checked(out, "]", line)
            }
            Some(Obj::Map(map)) => {
                if active.contains(&id) {
                    return Err(KError::runtime(
                        "Cannot serialize circular map to JSON",
                        line,
                    ));
                }
                active.push(id);
                let entries = map.entries_vec(shapes);
                write_entries(
                    &entries,
                    arena,
                    intern,
                    shapes,
                    out,
                    active,
                    depth + 1,
                    line,
                )?;
                active.pop();
                Ok(())
            }
            Some(Obj::Instance(inst)) => {
                if active.contains(&id) {
                    return Err(KError::runtime(
                        "Cannot serialize circular instance to JSON",
                        line,
                    ));
                }
                let Some(def) = arena.model_def(inst.model_id) else {
                    return Err(KError::runtime("Invalid model instance", line));
                };
                let pairs: Vec<(SymId, Value)> = def
                    .fields
                    .iter()
                    .zip(inst.fields.iter())
                    .map(|(&(k, _), &v)| (k, v))
                    .collect();
                active.push(id);
                write_entries(&pairs, arena, intern, shapes, out, active, depth + 1, line)?;
                active.pop();
                Ok(())
            }
            Some(Obj::Model(_)) | Some(Obj::Closure { .. }) | Some(Obj::Upvalue(_)) => {
                Err(KError::runtime(
                    format!("Cannot serialize {} to JSON", arena.type_name(value)),
                    line,
                ))
            }
            None => push_checked(out, "null", line),
        },
        other => Err(KError::runtime(
            format!("Cannot serialize {} to JSON", arena.type_name(other)),
            line,
        )),
    }
}

#[allow(clippy::too_many_arguments)]
fn write_entries(
    entries: &[(SymId, Value)],
    arena: &Arena,
    intern: &Interner,
    shapes: &ShapeTable,
    out: &mut String,
    active: &mut Vec<ObjId>,
    depth: usize,
    line: usize,
) -> Result<(), KError> {
    push_checked(out, "{", line)?;
    for (idx, &(k, v)) in entries.iter().enumerate() {
        if idx > 0 {
            push_checked(out, ",", line)?;
        }
        push_json_string(out, intern.get(k), line)?;
        push_checked(out, ":", line)?;
        write_json(v, arena, intern, shapes, out, active, depth, line)?;
    }
    push_checked(out, "}", line)
}
