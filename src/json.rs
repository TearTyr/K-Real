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
        src: input,
        bytes: input.as_bytes(),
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

enum JsonStr {
    Borrowed(usize, usize),
    Owned(String),
}

struct JsonParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
    line: usize,
    arena: &'a mut Arena,
    intern: &'a mut Interner,
    shapes: &'a mut ShapeTable,
}

impl JsonParser<'_> {
    #[inline]
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    #[inline]
    fn advance(&mut self) -> Option<u8> {
        let b = self.bytes.get(self.pos).copied()?;
        self.pos += 1;
        Some(b)
    }

    #[inline]
    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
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
        let want = word.as_bytes();
        let end = self.pos.saturating_add(want.len());
        if self.bytes.get(self.pos..end) != Some(want) {
            return Err(KError::runtime(
                format!("Invalid JSON token (expected '{word}')"),
                self.line,
            ));
        }
        self.pos = end;
        Ok(val)
    }

    fn parse_value(&mut self) -> Result<Value, KError> {
        self.skip_ws();
        match self.peek() {
            Some(b'n') => self.expect_keyword("null", Value::None),
            Some(b't') => self.expect_keyword("true", Value::Bool(true)),
            Some(b'f') => self.expect_keyword("false", Value::Bool(false)),
            Some(b'"') => match self.parse_string()? {
                JsonStr::Borrowed(a, b) => self.arena.alloc_text_str(&self.src[a..b], self.line),
                JsonStr::Owned(s) => self.arena.alloc_text_str(&s, self.line),
            },
            Some(b'[') => self.parse_array(),
            Some(b'{') => self.parse_object(),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(_) => {
                let c = self.src[self.pos..].chars().next().unwrap_or('?');
                Err(KError::runtime(
                    format!("Unexpected JSON character '{c}'"),
                    self.line,
                ))
            }
            None => Err(KError::runtime("Unexpected end of JSON input", self.line)),
        }
    }

    fn parse_string(&mut self) -> Result<JsonStr, KError> {
        self.pos += 1;
        let start = self.pos;
        let mut seg_start = start;
        let mut owned: Option<String> = None;

        while let Some(&b) = self.bytes.get(self.pos) {
            match b {
                b'"' => {
                    let end = self.pos;
                    self.pos += 1;
                    return Ok(match owned {
                        None => JsonStr::Borrowed(start, end),
                        Some(mut out) => {
                            if end > seg_start {
                                out.push_str(&self.src[seg_start..end]);
                            }
                            JsonStr::Owned(out)
                        }
                    });
                }
                b'\\' => {
                    let esc_pos = self.pos;
                    self.pos += 1;
                    let esc = self.advance().ok_or_else(|| {
                        KError::runtime("Unterminated escape in JSON string", self.line)
                    })?;
                    let out = owned.get_or_insert_with(String::new);
                    if esc_pos > seg_start {
                        out.push_str(&self.src[seg_start..esc_pos]);
                    }
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let ch = self.parse_unicode_escape()?;
                            if let Some(buf) = owned.as_mut() {
                                buf.push(ch);
                            }
                        }
                        _ => {
                            let c = self.src[self.pos.saturating_sub(1)..]
                                .chars()
                                .next()
                                .unwrap_or('?');
                            return Err(KError::runtime(
                                format!("Invalid JSON escape '\\{c}'"),
                                self.line,
                            ));
                        }
                    }
                    seg_start = self.pos;
                }
                0x00..=0x1f => {
                    return Err(KError::runtime(
                        "Unescaped control character in JSON string",
                        self.line,
                    ));
                }
                _ => self.pos += 1,
            }
        }
        Err(KError::runtime("Unterminated JSON string", self.line))
    }

    fn parse_hex4(&mut self) -> Result<u32, KError> {
        let mut val = 0u32;
        for _ in 0..4 {
            let b = self.advance().ok_or_else(|| {
                KError::runtime("Incomplete \\u escape in JSON string", self.line)
            })?;
            let digit = char::from(b).to_digit(16).ok_or_else(|| {
                KError::runtime("Invalid hex digit in JSON \\u escape", self.line)
            })?;
            val = (val << 4) | digit;
        }
        Ok(val)
    }

    fn parse_unicode_escape(&mut self) -> Result<char, KError> {
        let code = self.parse_hex4()?;
        if (0xD800..=0xDBFF).contains(&code) {
            if self.advance() != Some(b'\\') || self.advance() != Some(b'u') {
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
        let start = self.pos;
        let mut is_float = false;

        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    self.pos += 1;
                }
            }
            _ => return Err(KError::runtime("Invalid JSON number", self.line)),
        }
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            let fstart = self.pos;
            while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                self.pos += 1;
            }
            if self.pos == fstart {
                return Err(KError::runtime(
                    "Invalid fraction in JSON number",
                    self.line,
                ));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let estart = self.pos;
            while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                self.pos += 1;
            }
            if self.pos == estart {
                return Err(KError::runtime(
                    "Invalid exponent in JSON number",
                    self.line,
                ));
            }
        }

        let slice = &self.src[start..self.pos];
        if !is_float && let Ok(n) = slice.parse::<i64>() {
            return Ok(Value::Int(n));
        }
        let f = slice
            .parse::<f64>()
            .map_err(|_| KError::runtime(format!("Invalid JSON number '{slice}'"), self.line))?;
        if !f.is_finite() {
            return Err(KError::runtime("JSON number out of range", self.line));
        }
        Ok(Value::Float(f))
    }

    fn parse_array(&mut self) -> Result<Value, KError> {
        self.enter()?;
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            self.depth -= 1;
            return self.arena.alloc_list(items, self.line);
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.advance() {
                Some(b',') => continue,
                Some(b']') => break,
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
        self.pos += 1;
        self.skip_ws();
        let mut map = MapRepr::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.depth -= 1;
            return self.arena.alloc_map(map, self.line);
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(KError::runtime(
                    "Expected string key in JSON object",
                    self.line,
                ));
            }
            let key = match self.parse_string()? {
                JsonStr::Borrowed(a, b) => self.intern.intern(&self.src[a..b], self.line)?,
                JsonStr::Owned(s) => self.intern.intern(&s, self.line)?,
            };
            self.skip_ws();
            if self.advance() != Some(b':') {
                return Err(KError::runtime("Expected ':' in JSON object", self.line));
            }
            let val = self.parse_value()?;
            map.insert(key, val, self.shapes);
            self.skip_ws();
            match self.advance() {
                Some(b',') => continue,
                Some(b'}') => break,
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

#[inline(always)]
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
        Value::Int(n) => push_checked(out, crate::value::itoa(n, &mut [0; 20]), line),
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
            Some(Obj::Text(_) | Obj::InlineText(_) | Obj::Grown { .. }) => {
                push_json_string(out, arena.text(id).unwrap_or(""), line)
            }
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
