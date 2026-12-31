use std::cmp::Ordering;

use crate::arena::Arena;
use crate::error::KError;
use crate::intern::Interner;
use crate::json::{parse_json, stringify_json};
use crate::shape::ShapeTable;
use crate::value::{INLINE_TEXT_MAX, Obj, ObjId, Value, builtin_name};
use crate::{Host, MAX_FS_BYTES};

const I64_UPPER_EXCL: f64 = 9_223_372_036_854_775_808.0;
const I64_LOWER_INCL: f64 = -9_223_372_036_854_775_808.0;
const DEFAULT_SEED: u64 = 0x9e37_79b9_7f4a_7c15;

pub struct RtCtx<'a> {
    pub arena: &'a mut Arena,
    pub intern: &'a mut Interner,
    pub shapes: &'a mut ShapeTable,
    pub host: &'a mut dyn Host,
    pub rng_state: &'a mut u64,
}

pub fn call_builtin(
    id: u16,
    args: &[Value],
    ctx: &mut RtCtx<'_>,
    line: usize,
) -> Result<Value, KError> {
    match builtin_name(id) {
        "len" => {
            expect_argc("len", 1, args.len(), line)?;
            let val = args[0];
            if let Some(n) = ctx.arena.char_len(val, ctx.intern) {
                return Ok(Value::Int(n as i64));
            }
            match val {
                Value::Obj(obj) => match ctx.arena.get(obj) {
                    Some(Obj::List(l)) => Ok(Value::Int(l.len() as i64)),
                    Some(Obj::Map(m)) => Ok(Value::Int(m.len() as i64)),
                    _ => Err(KError::runtime(
                        format!("len() unsupported for {}", ctx.arena.type_name(val)),
                        line,
                    )),
                },
                other => Err(KError::runtime(
                    format!("len() unsupported for {}", ctx.arena.type_name(other)),
                    line,
                )),
            }
        }
        "type_of" => {
            expect_argc("type_of", 1, args.len(), line)?;
            let name = ctx.arena.type_name(args[0]).to_string();
            ctx.arena.alloc_text(name, line)
        }
        "text" => {
            expect_argc("text", 1, args.len(), line)?;
            match args[0] {
                Value::Int(n) => {
                    let mut buf = [0u8; 20];
                    let s = crate::value::itoa(n, &mut buf);
                    ctx.arena.alloc_text_str(s, line)
                }
                Value::Bool(b) => ctx
                    .arena
                    .alloc_text_str(if b { "true" } else { "false" }, line),
                Value::None => ctx.arena.alloc_text_str("none", line),
                other => {
                    let out = ctx.arena.display_raw(other, ctx.intern, ctx.shapes);
                    ctx.arena.alloc_text(out, line)
                }
            }
        }
        "num" => {
            expect_argc("num", 1, args.len(), line)?;
            let val = args[0];
            match val {
                Value::Int(_) | Value::Float(_) => Ok(val),
                _ => {
                    if let Some(s) = ctx.arena.str_of(val, ctx.intern) {
                        let trimmed = s.trim();
                        if let Ok(n) = trimmed.parse::<i64>() {
                            Ok(Value::Int(n))
                        } else if let Ok(f) = trimmed.parse::<f64>() {
                            Ok(Value::Float(f))
                        } else {
                            Err(KError::runtime(
                                format!("Cannot convert '{s}' to number"),
                                line,
                            ))
                        }
                    } else {
                        Err(KError::runtime(
                            format!("Cannot convert {} to number", ctx.arena.type_name(val)),
                            line,
                        ))
                    }
                }
            }
        }
        "range" => {
            let (start, end) = match args.len() {
                1 => (0, as_int(args[0], ctx.arena, "range", line)?),
                2 => (
                    as_int(args[0], ctx.arena, "range", line)?,
                    as_int(args[1], ctx.arena, "range", line)?,
                ),
                got => {
                    return Err(KError::runtime(
                        format!("range() expected 1 or 2 arguments, got {got}"),
                        line,
                    ));
                }
            };
            if end.saturating_sub(start) > 1_000_000 {
                return Err(KError::runtime(
                    "range() size limit (1,000,000) exceeded",
                    line,
                ));
            }
            let items: Vec<Value> = (start..end).map(Value::Int).collect();
            ctx.arena.alloc_list(items, line)
        }
        "input" => {
            let prompt = match args.len() {
                0 => String::new(),
                1 => ctx.arena.display_raw(args[0], ctx.intern, ctx.shapes),
                got => {
                    return Err(KError::runtime(
                        format!("input() expected 0 or 1 argument(s), got {got}"),
                        line,
                    ));
                }
            };
            let line_text = ctx
                .host
                .read_line(&prompt)
                .map_err(|e| KError::runtime(e.message, line))?;
            match line_text {
                Some(s) => ctx.arena.alloc_text(s, line),
                None => Ok(Value::None),
            }
        }
        other => Err(KError::runtime(format!("Unknown built-in '{other}'"), line)),
    }
}

pub fn call_list_method(
    list_id: ObjId,
    method: &str,
    args: &[Value],
    ctx: &mut RtCtx<'_>,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "add" => {
            expect_argc(method, 1, args.len(), line)?;
            if let Some(added) = ctx.arena.push_item(list_id, args[0]) {
                ctx.arena.charge(added);
            }
            Ok(Value::None)
        }
        "pop" => {
            expect_argc(method, 0, args.len(), line)?;
            match ctx.arena.get_mut(list_id) {
                Some(Obj::List(list)) => list
                    .pop()
                    .ok_or_else(|| KError::runtime("Cannot pop from empty list", line)),
                _ => Err(KError::runtime("Internal error: expected list", line)),
            }
        }
        "remove" => {
            expect_argc(method, 1, args.len(), line)?;
            let i = as_int(args[0], ctx.arena, method, line)?;
            let len = list_len(ctx.arena, list_id);
            let pos = resolve_index(i, len, line)?;
            match ctx.arena.get_mut(list_id) {
                Some(Obj::List(list)) => Ok(list.remove(pos)),
                _ => Err(KError::runtime("Internal error: expected list", line)),
            }
        }
        "clear" => {
            expect_argc(method, 0, args.len(), line)?;
            if let Some(Obj::List(list)) = ctx.arena.get_mut(list_id) {
                list.clear();
            }
            Ok(Value::None)
        }
        "len" => {
            expect_argc(method, 0, args.len(), line)?;
            Ok(Value::Int(list_len(ctx.arena, list_id) as i64))
        }
        "get" => {
            expect_argc(method, 1, args.len(), line)?;
            let i = as_int(args[0], ctx.arena, method, line)?;
            let len = list_len(ctx.arena, list_id);
            let pos = resolve_index(i, len, line)?;
            match ctx.arena.get(list_id) {
                Some(Obj::List(list)) => Ok(list[pos]),
                _ => Err(KError::runtime("Internal error: expected list", line)),
            }
        }
        "reverse" => {
            expect_argc(method, 0, args.len(), line)?;
            if let Some(Obj::List(list)) = ctx.arena.get_mut(list_id) {
                list.reverse();
            }
            Ok(Value::None)
        }
        "join" => {
            expect_argc(method, 1, args.len(), line)?;
            let out = {
                let sep_b = ctx.arena.bytes_of(args[0], ctx.intern).ok_or_else(|| {
                    KError::runtime(
                        format!("'join' expected text, got {}", ctx.arena.type_name(args[0])),
                        line,
                    )
                })?;
                let Some(Obj::List(items)) = ctx.arena.get(list_id) else {
                    return Err(KError::runtime("Internal error: expected list", line));
                };
                if items.is_empty() {
                    return Ok(Value::Sym(crate::intern::SymId(0)));
                }
                if sep_b.len() <= INLINE_TEXT_MAX {
                    let mut buf = [0u8; INLINE_TEXT_MAX];
                    let mut pos = 0usize;
                    let mut fits = true;
                    for (idx, &item) in items.iter().enumerate() {
                        if idx > 0 {
                            if pos + sep_b.len() > INLINE_TEXT_MAX {
                                fits = false;
                                break;
                            }
                            buf[pos..pos + sep_b.len()].copy_from_slice(sep_b);
                            pos += sep_b.len();
                        }
                        let Some(pb) = ctx.arena.bytes_of(item, ctx.intern) else {
                            fits = false;
                            break;
                        };
                        if pos + pb.len() > INLINE_TEXT_MAX {
                            fits = false;
                            break;
                        }
                        buf[pos..pos + pb.len()].copy_from_slice(pb);
                        pos += pb.len();
                    }
                    if fits {
                        return ctx.arena.alloc_inline_bytes(&buf[..pos], line);
                    }
                }
                let sep = as_text(args[0], ctx.arena, ctx.intern, "join", line)?;
                let mut cap = 0usize;
                let mut all_text = true;
                for (idx, &item) in items.iter().enumerate() {
                    if idx > 0 {
                        cap = cap.saturating_add(sep.len());
                    }
                    if let Some(piece) = ctx.arena.str_of(item, ctx.intern) {
                        cap = cap.saturating_add(piece.len());
                    } else {
                        all_text = false;
                        cap = cap.saturating_add(8);
                    }
                }
                if all_text && cap > MAX_FS_BYTES {
                    return Err(KError::runtime("join() result exceeds 16 MiB limit", line));
                }
                let mut out = String::with_capacity(cap.min(MAX_FS_BYTES));
                for (idx, &item) in items.iter().enumerate() {
                    if idx > 0 {
                        if out.len().saturating_add(sep.len()) > MAX_FS_BYTES {
                            return Err(KError::runtime(
                                "join() result exceeds 16 MiB limit",
                                line,
                            ));
                        }
                        out.push_str(sep);
                    }
                    if let Some(piece) = ctx.arena.str_of(item, ctx.intern) {
                        if out.len().saturating_add(piece.len()) > MAX_FS_BYTES {
                            return Err(KError::runtime(
                                "join() result exceeds 16 MiB limit",
                                line,
                            ));
                        }
                        out.push_str(piece);
                    } else {
                        let piece = ctx.arena.display_raw(item, ctx.intern, ctx.shapes);
                        if out.len().saturating_add(piece.len()) > MAX_FS_BYTES {
                            return Err(KError::runtime(
                                "join() result exceeds 16 MiB limit",
                                line,
                            ));
                        }
                        out.push_str(&piece);
                    }
                }
                out
            };
            ctx.arena.alloc_text(out, line)
        }
        "sort" => {
            expect_argc(method, 0, args.len(), line)?;
            let mut items = ctx.arena.take_list(list_id, line)?;
            let res = sort_values(&mut items, ctx.arena, ctx.intern, line);
            ctx.arena.put_list(list_id, items);
            res?;
            Ok(Value::None)
        }
        "slice" => {
            let len = list_len(ctx.arena, list_id);
            let (start, end) = resolve_slice_bounds(args, len, ctx.arena, "slice", line)?;
            let sliced = match ctx.arena.get(list_id) {
                Some(Obj::List(items)) => items[start..end].to_vec(),
                _ => return Err(KError::runtime("Internal error: expected list", line)),
            };
            ctx.arena.alloc_list(sliced, line)
        }
        _ => Err(KError::runtime(
            format!("list has no method '{method}'"),
            line,
        )),
    }
}

pub fn call_text_method(
    s: &str,
    method: &str,
    args: &[Value],
    ctx: &mut RtCtx<'_>,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "len" => {
            expect_argc(method, 0, args.len(), line)?;
            Ok(Value::Int(s.chars().count() as i64))
        }
        "upper" => {
            expect_argc(method, 0, args.len(), line)?;
            if s.is_ascii() {
                if s.len() <= INLINE_TEXT_MAX {
                    let mut buf = [0u8; INLINE_TEXT_MAX];
                    for (dst, &b) in buf.iter_mut().zip(s.as_bytes()) {
                        *dst = b.to_ascii_uppercase();
                    }
                    return ctx.arena.alloc_inline_bytes(&buf[..s.len()], line);
                }
                return ctx.arena.alloc_text(s.to_ascii_uppercase(), line);
            }
            ctx.arena.alloc_text(s.to_uppercase(), line)
        }
        "lower" => {
            expect_argc(method, 0, args.len(), line)?;
            if s.is_ascii() {
                if s.len() <= INLINE_TEXT_MAX {
                    let mut buf = [0u8; INLINE_TEXT_MAX];
                    for (dst, &b) in buf.iter_mut().zip(s.as_bytes()) {
                        *dst = b.to_ascii_lowercase();
                    }
                    return ctx.arena.alloc_inline_bytes(&buf[..s.len()], line);
                }
                return ctx.arena.alloc_text(s.to_ascii_lowercase(), line);
            }
            ctx.arena.alloc_text(s.to_lowercase(), line)
        }
        "trim" => {
            expect_argc(method, 0, args.len(), line)?;
            ctx.arena.alloc_text_str(s.trim(), line)
        }
        "contains" => {
            expect_argc(method, 1, args.len(), line)?;
            let sub = as_text(args[0], ctx.arena, ctx.intern, method, line)?;
            Ok(Value::Bool(s.contains(sub)))
        }
        "starts_with" => {
            expect_argc(method, 1, args.len(), line)?;
            let prefix = as_text(args[0], ctx.arena, ctx.intern, method, line)?;
            Ok(Value::Bool(s.starts_with(prefix)))
        }
        "ends_with" => {
            expect_argc(method, 1, args.len(), line)?;
            let suffix = as_text(args[0], ctx.arena, ctx.intern, method, line)?;
            Ok(Value::Bool(s.ends_with(suffix)))
        }
        "split" => {
            expect_argc(method, 1, args.len(), line)?;
            if let Value::Sym(sym) = args[0] {
                let sep = ctx.intern.get(sym);
                let mut parts = Vec::with_capacity(4);
                if sep.is_empty() {
                    for (i, c) in s.char_indices() {
                        parts.push(ctx.arena.alloc_text_str(&s[i..i + c.len_utf8()], line)?);
                    }
                } else {
                    for piece in s.split(sep) {
                        parts.push(ctx.arena.alloc_text_str(piece, line)?);
                    }
                }
                return ctx.arena.alloc_list(parts, line);
            }
            let sep_ascii = as_text(args[0], ctx.arena, ctx.intern, method, line).map(|sep| {
                let b = sep.as_bytes();
                (b.len() == 1 && b[0].is_ascii()).then_some(b[0])
            })?;
            if let Some(byte) = sep_ascii {
                let mut parts = Vec::with_capacity(4);
                for piece in s.split(char::from(byte)) {
                    parts.push(ctx.arena.alloc_text_str(piece, line)?);
                }
                return ctx.arena.alloc_list(parts, line);
            }
            let ranges: Vec<(usize, usize)> = {
                let sep = as_text(args[0], ctx.arena, ctx.intern, method, line)?;
                if sep.is_empty() {
                    s.char_indices()
                        .map(|(i, c)| (i, i + c.len_utf8()))
                        .collect()
                } else {
                    let sep_len = sep.len();
                    let mut out = Vec::new();
                    let mut start = 0usize;
                    for (idx, _) in s.match_indices(sep) {
                        out.push((start, idx));
                        start = idx + sep_len;
                    }
                    out.push((start, s.len()));
                    out
                }
            };
            let mut parts = Vec::with_capacity(ranges.len());
            for (a, b) in ranges {
                parts.push(ctx.arena.alloc_text(s[a..b].to_string(), line)?);
            }
            ctx.arena.alloc_list(parts, line)
        }
        "replace" => {
            expect_argc(method, 2, args.len(), line)?;
            let from = as_text(args[0], ctx.arena, ctx.intern, method, line)?;
            let to = as_text(args[1], ctx.arena, ctx.intern, method, line)?;
            if from.is_empty() {
                return Err(KError::runtime("replace() pattern cannot be empty", line));
            }
            if from.len() == 1 && to.len() == 1 && from.is_ascii() && to.is_ascii() {
                let fb = from.as_bytes()[0];
                let tb = to.as_bytes()[0];
                if s.len() <= INLINE_TEXT_MAX {
                    let mut buf = [0u8; INLINE_TEXT_MAX];
                    for (dst, &b) in buf.iter_mut().zip(s.as_bytes()) {
                        *dst = if b == fb { tb } else { b };
                    }
                    return ctx.arena.alloc_inline_bytes(&buf[..s.len()], line);
                }
                let tch = char::from(tb);
                let mut out = String::with_capacity(s.len());
                let mut start = 0usize;
                for (idx, &b) in s.as_bytes().iter().enumerate() {
                    if b == fb {
                        out.push_str(&s[start..idx]);
                        out.push(tch);
                        start = idx + 1;
                    }
                }
                out.push_str(&s[start..]);
                return ctx.arena.alloc_text(out, line);
            }
            let grows = to.len() > from.len();
            let mut out = String::with_capacity(s.len());
            let mut rest = s;
            while let Some(idx) = rest.find(from) {
                if grows && out.len().saturating_add(idx).saturating_add(to.len()) > MAX_FS_BYTES {
                    return Err(KError::runtime(
                        "replace() result exceeds 16 MiB limit",
                        line,
                    ));
                }
                out.push_str(&rest[..idx]);
                out.push_str(to);
                rest = &rest[idx + from.len()..];
            }
            if grows && out.len().saturating_add(rest.len()) > MAX_FS_BYTES {
                return Err(KError::runtime(
                    "replace() result exceeds 16 MiB limit",
                    line,
                ));
            }
            out.push_str(rest);
            ctx.arena.alloc_text(out, line)
        }
        "slice" => {
            if s.is_ascii() {
                let (start, end) = resolve_slice_bounds(args, s.len(), ctx.arena, "slice", line)?;
                return ctx.arena.alloc_text_str(&s[start..end], line);
            }
            let count = s.chars().count();
            let (start, end) = resolve_slice_bounds(args, count, ctx.arena, "slice", line)?;
            let sliced: String = s.chars().skip(start).take(end - start).collect();
            ctx.arena.alloc_text_str(&sliced, line)
        }
        "code" => {
            expect_argc(method, 0, args.len(), line)?;
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Ok(Value::Int(i64::from(u32::from(c)))),
                _ => Err(KError::runtime("code() needs exactly one character", line)),
            }
        }
        "bytes" => {
            expect_argc(method, 0, args.len(), line)?;
            let bytes = s.bytes().map(|b| Value::Int(i64::from(b))).collect();
            ctx.arena.alloc_list(bytes, line)
        }
        _ => Err(KError::runtime(
            format!("text has no method '{method}'"),
            line,
        )),
    }
}

pub fn call_map_method(
    map_id: ObjId,
    method: &str,
    args: &[Value],
    ctx: &mut RtCtx<'_>,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "len" => {
            expect_argc(method, 0, args.len(), line)?;
            let n = match ctx.arena.get(map_id) {
                Some(Obj::Map(m)) => m.len(),
                _ => 0,
            };
            Ok(Value::Int(n as i64))
        }
        "keys" => {
            expect_argc(method, 0, args.len(), line)?;
            let keys = match ctx.arena.get(map_id) {
                Some(Obj::Map(m)) => m.keys(ctx.shapes),
                _ => Vec::new(),
            };
            ctx.arena.alloc_list(keys, line)
        }
        "values" => {
            expect_argc(method, 0, args.len(), line)?;
            let vals = match ctx.arena.get(map_id) {
                Some(Obj::Map(m)) => m.values(),
                _ => Vec::new(),
            };
            ctx.arena.alloc_list(vals, line)
        }
        "has" => {
            expect_argc(method, 1, args.len(), line)?;
            let key = as_text(args[0], ctx.arena, ctx.intern, method, line)?;
            let found = ctx.intern.lookup(key).is_some_and(
                |sym| matches!(ctx.arena.get(map_id), Some(Obj::Map(m)) if m.contains_key(sym, ctx.shapes)),
            );
            Ok(Value::Bool(found))
        }
        "get" => {
            if args.is_empty() || args.len() > 2 {
                return Err(KError::runtime(
                    format!("'get' expected 1 or 2 argument(s), got {}", args.len()),
                    line,
                ));
            }
            let key = as_text(args[0], ctx.arena, ctx.intern, method, line)?;
            let fallback = args.get(1).copied().unwrap_or(Value::None);
            let found = ctx
                .intern
                .lookup(key)
                .and_then(|sym| match ctx.arena.get(map_id) {
                    Some(Obj::Map(m)) => m.get(sym, ctx.shapes),
                    _ => None,
                });
            Ok(found.unwrap_or(fallback))
        }
        "remove" => {
            expect_argc(method, 1, args.len(), line)?;
            let key = as_text(args[0], ctx.arena, ctx.intern, method, line)?;
            let Some(sym) = ctx.intern.lookup(key) else {
                return Ok(Value::None);
            };
            let removed = match ctx.arena.get_mut(map_id) {
                Some(Obj::Map(m)) => m.remove(sym, ctx.shapes),
                _ => None,
            };
            Ok(removed.unwrap_or(Value::None))
        }
        _ => Err(KError::runtime(
            format!("map has no method '{method}'"),
            line,
        )),
    }
}

pub fn call_math(
    method: &str,
    args: &[Value],
    arena: &Arena,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "abs" => {
            expect_argc("math.abs", 1, args.len(), line)?;
            match args[0] {
                Value::Int(n) => {
                    Ok(Value::Int(n.checked_abs().ok_or_else(|| {
                        KError::runtime("Integer overflow in math.abs", line)
                    })?))
                }
                Value::Float(f) => Ok(Value::Float(f.abs())),
                other => Err(KError::runtime(
                    format!("math.abs expects number, got {}", arena.type_name(other)),
                    line,
                )),
            }
        }
        "sqrt" => {
            expect_argc("math.sqrt", 1, args.len(), line)?;
            let x = as_float(args[0], arena, "math.sqrt", line)?;
            if x < 0.0 {
                return Err(KError::runtime(
                    "math.sqrt domain error: negative input",
                    line,
                ));
            }
            Ok(Value::Float(x.sqrt()))
        }
        "sin" => {
            expect_argc("math.sin", 1, args.len(), line)?;
            Ok(Value::Float(
                as_float(args[0], arena, "math.sin", line)?.sin(),
            ))
        }
        "cos" => {
            expect_argc("math.cos", 1, args.len(), line)?;
            Ok(Value::Float(
                as_float(args[0], arena, "math.cos", line)?.cos(),
            ))
        }
        "tan" => {
            expect_argc("math.tan", 1, args.len(), line)?;
            Ok(Value::Float(
                as_float(args[0], arena, "math.tan", line)?.tan(),
            ))
        }
        "log" => {
            expect_argc("math.log", 1, args.len(), line)?;
            let x = as_float(args[0], arena, "math.log", line)?;
            if x <= 0.0 {
                return Err(KError::runtime(
                    "math.log domain error: input must be positive",
                    line,
                ));
            }
            Ok(Value::Float(x.ln()))
        }
        "exp" => {
            expect_argc("math.exp", 1, args.len(), line)?;
            Ok(Value::Float(
                as_float(args[0], arena, "math.exp", line)?.exp(),
            ))
        }
        "clamp" => {
            expect_argc("math.clamp", 3, args.len(), line)?;
            let x = as_float(args[0], arena, "math.clamp", line)?;
            let lo = as_float(args[1], arena, "math.clamp", line)?;
            let hi = as_float(args[2], arena, "math.clamp", line)?;
            if lo > hi {
                return Err(KError::runtime("math.clamp requires min <= max", line));
            }
            if x < lo {
                Ok(args[1])
            } else if x > hi {
                Ok(args[2])
            } else {
                Ok(args[0])
            }
        }
        "floor" => {
            expect_argc("math.floor", 1, args.len(), line)?;
            let x = as_float(args[0], arena, "math.floor", line)?;
            checked_float_to_i64(x.floor(), "math.floor", line)
        }
        "ceil" => {
            expect_argc("math.ceil", 1, args.len(), line)?;
            let x = as_float(args[0], arena, "math.ceil", line)?;
            checked_float_to_i64(x.ceil(), "math.ceil", line)
        }
        "round" => {
            expect_argc("math.round", 1, args.len(), line)?;
            let x = as_float(args[0], arena, "math.round", line)?;
            checked_float_to_i64(x.round(), "math.round", line)
        }
        "min" => {
            expect_argc("math.min", 2, args.len(), line)?;
            let a = as_float(args[0], arena, "math.min", line)?;
            let b = as_float(args[1], arena, "math.min", line)?;
            Ok(if a <= b { args[0] } else { args[1] })
        }
        "max" => {
            expect_argc("math.max", 2, args.len(), line)?;
            let a = as_float(args[0], arena, "math.max", line)?;
            let b = as_float(args[1], arena, "math.max", line)?;
            Ok(if a >= b { args[0] } else { args[1] })
        }
        "pow" => {
            expect_argc("math.pow", 2, args.len(), line)?;
            let a = as_float(args[0], arena, "math.pow", line)?;
            let b = as_float(args[1], arena, "math.pow", line)?;
            Ok(Value::Float(a.powf(b)))
        }
        _ => Err(KError::runtime(
            format!("math has no function '{method}'"),
            line,
        )),
    }
}

pub fn call_json(
    method: &str,
    args: &[Value],
    ctx: &mut RtCtx<'_>,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "parse" => {
            expect_argc("json.parse", 1, args.len(), line)?;
            match args[0] {
                Value::Sym(sym) => {
                    let raw = ctx
                        .intern
                        .shared(sym)
                        .unwrap_or_else(|| std::rc::Rc::from(""));
                    parse_json(&raw, ctx.arena, ctx.intern, ctx.shapes, line)
                }
                Value::Obj(id) => match ctx.arena.get(id) {
                    Some(Obj::InlineText(it)) => {
                        let copy = *it;
                        parse_json(copy.as_str(), ctx.arena, ctx.intern, ctx.shapes, line)
                    }
                    Some(Obj::Text(_) | Obj::Grown { .. }) => {
                        let (buf, len) = ctx.arena.text_buffer(id).unwrap_or((id, 0));
                        let raw = ctx.arena.take_text(buf).unwrap_or_default();
                        let text = &raw[..len];
                        let res = parse_json(text, ctx.arena, ctx.intern, ctx.shapes, line);
                        ctx.arena.put_text(buf, raw);
                        res
                    }
                    _ => Err(KError::runtime(
                        format!(
                            "'json.parse' expected text, got {}",
                            ctx.arena.type_name(args[0])
                        ),
                        line,
                    )),
                },
                other => Err(KError::runtime(
                    format!(
                        "'json.parse' expected text, got {}",
                        ctx.arena.type_name(other)
                    ),
                    line,
                )),
            }
        }
        "stringify" => {
            expect_argc("json.stringify", 1, args.len(), line)?;
            let encoded = stringify_json(args[0], ctx.arena, ctx.intern, ctx.shapes, line)?;
            ctx.arena.alloc_text(encoded, line)
        }
        _ => Err(KError::runtime(
            format!("json has no function '{method}'"),
            line,
        )),
    }
}

pub fn call_sys(
    method: &str,
    args: &[Value],
    ctx: &mut RtCtx<'_>,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "args" => {
            expect_argc("sys.args", 0, args.len(), line)?;
            let raw_args = ctx.host.cli_args();
            let mut list = Vec::with_capacity(raw_args.len());
            for a in raw_args {
                list.push(ctx.arena.alloc_text(a, line)?);
            }
            ctx.arena.alloc_list(list, line)
        }
        "env" => {
            expect_argc("sys.env", 1, args.len(), line)?;
            let key = as_text(args[0], ctx.arena, ctx.intern, "sys.env", line)?;
            if key.is_empty() {
                return Err(KError::runtime("sys.env key cannot be empty", line));
            }
            let val = ctx
                .host
                .env_get(key)
                .map_err(|e| KError::runtime(e.message, line))?;
            match val {
                Some(s) => ctx.arena.alloc_text(s, line),
                None => Ok(Value::None),
            }
        }
        "time_ms" => {
            expect_argc("sys.time_ms", 0, args.len(), line)?;
            Ok(Value::Float(ctx.host.time_ms()))
        }
        "monotonic_ms" => {
            expect_argc("sys.monotonic_ms", 0, args.len(), line)?;
            Ok(Value::Float(ctx.host.monotonic_ms()))
        }
        "eprint" => {
            expect_argc("sys.eprint", 1, args.len(), line)?;
            let mut text = ctx.arena.display_raw(args[0], ctx.intern, ctx.shapes);
            text.push('\n');
            ctx.host.write_err(&text);
            Ok(Value::None)
        }
        "write" => {
            expect_argc("sys.write", 1, args.len(), line)?;
            let text = ctx.arena.display_raw(args[0], ctx.intern, ctx.shapes);
            ctx.host.write_out(&text);
            Ok(Value::None)
        }
        "read_line" => {
            expect_argc("sys.read_line", 0, args.len(), line)?;
            match ctx
                .host
                .read_stdin_line()
                .map_err(|e| KError::runtime(e.message, line))?
            {
                Some(s) => ctx.arena.alloc_text(s, line),
                None => Ok(Value::None),
            }
        }
        "exit" => {
            let code = match args.len() {
                0 => 0,
                1 => {
                    let n = as_int(args[0], ctx.arena, "sys.exit", line)?;
                    i32::try_from(n)
                        .ok()
                        .filter(|&c| (0..=255).contains(&c))
                        .ok_or_else(|| {
                            KError::runtime("sys.exit code must be between 0 and 255", line)
                        })?
                }
                got => {
                    return Err(KError::runtime(
                        format!("sys.exit expected 0 or 1 argument(s), got {got}"),
                        line,
                    ));
                }
            };
            Err(KError::exit(code, line))
        }
        _ => Err(KError::runtime(
            format!("sys has no function '{method}'"),
            line,
        )),
    }
}

/// `use bit`: integer bit operations plus the conversions a binary writer needs.
pub fn call_bit(
    method: &str,
    args: &[Value],
    ctx: &mut RtCtx<'_>,
    line: usize,
) -> Result<Value, KError> {
    let want = match method {
        "band" | "bor" | "bxor" | "shl" | "shr" => 2,
        "bnot" | "chr" | "float_bits" | "float_from_bits" => 1,
        _ => {
            return Err(KError::runtime(
                format!("bit has no function '{method}'"),
                line,
            ));
        }
    };
    expect_argc(method, want, args.len(), line)?;
    if method == "float_bits" {
        let f = as_float(args[0], ctx.arena, method, line)?;
        return Ok(Value::Int(f.to_bits() as i64));
    }
    let a = as_int(args[0], ctx.arena, method, line)?;
    if method == "bnot" {
        return Ok(Value::Int(!a));
    }
    if method == "float_from_bits" {
        return Ok(Value::Float(f64::from_bits(a as u64)));
    }
    if method == "chr" {
        let c = u32::try_from(a)
            .ok()
            .and_then(char::from_u32)
            .ok_or_else(|| KError::runtime(format!("chr(): {a} is not a character"), line))?;
        return ctx.arena.alloc_text(c.to_string(), line);
    }
    let b = as_int(args[1], ctx.arena, method, line)?;
    let shift = || {
        u32::try_from(b)
            .ok()
            .filter(|&n| n < 64)
            .ok_or_else(|| KError::runtime("Shift amount must be 0 to 63", line))
    };
    Ok(Value::Int(match method {
        "band" => a & b,
        "bor" => a | b,
        "bxor" => a ^ b,
        // Bits shifted past the top are dropped; `shr` fills with zeros.
        "shl" => ((a as u64) << shift()?) as i64,
        _ => ((a as u64) >> shift()?) as i64,
    }))
}

pub fn call_random(
    method: &str,
    args: &[Value],
    ctx: &mut RtCtx<'_>,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "seed" => {
            expect_argc("random.seed", 1, args.len(), line)?;
            let n = as_int(args[0], ctx.arena, "random.seed", line)?;
            *ctx.rng_state = if n == 0 { DEFAULT_SEED } else { n as u64 };
            Ok(Value::None)
        }
        "float" => {
            expect_argc("random.float", 0, args.len(), line)?;
            let bits = next_u64(ctx.rng_state) >> 11;
            Ok(Value::Float((bits as f64) * (1.0 / ((1u64 << 53) as f64))))
        }
        "int" => {
            expect_argc("random.int", 2, args.len(), line)?;
            let lo = as_int(args[0], ctx.arena, "random.int", line)?;
            let hi = as_int(args[1], ctx.arena, "random.int", line)?;
            if lo > hi {
                return Err(KError::runtime("random.int requires min <= max", line));
            }
            let span = (i128::from(hi) - i128::from(lo)) as u128 + 1;
            let raw = u128::from(next_u64(ctx.rng_state)) % span;
            let val = i128::from(lo) + raw as i128;
            Ok(Value::Int(val as i64))
        }
        _ => Err(KError::runtime(
            format!("random has no function '{method}'"),
            line,
        )),
    }
}

fn next_u64(state: &mut u64) -> u64 {
    let mut x = *state;
    if x == 0 {
        x = DEFAULT_SEED;
    }
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    x.wrapping_mul(0x2545_f491_4f6c_dd1d)
}

pub fn call_fs(
    method: &str,
    args: &[Value],
    ctx: &mut RtCtx<'_>,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "read" => {
            expect_argc("fs.read", 1, args.len(), line)?;
            let path = non_empty_path(args[0], ctx.arena, ctx.intern, "fs.read", line)?;
            let data = ctx
                .host
                .fs_read(path)
                .map_err(|e| KError::runtime(e.message, line))?;
            ctx.arena.alloc_text(data, line)
        }
        "read_bytes" => {
            expect_argc("fs.read_bytes", 1, args.len(), line)?;
            let path = non_empty_path(args[0], ctx.arena, ctx.intern, "fs.read_bytes", line)?;
            let data = ctx
                .host
                .fs_read_bytes(path)
                .map_err(|e| KError::runtime(e.message, line))?;
            let list = data.iter().map(|&b| Value::Int(i64::from(b))).collect();
            ctx.arena.alloc_list(list, line)
        }
        "write_bytes" => {
            expect_argc("fs.write_bytes", 2, args.len(), line)?;
            let path = non_empty_path(args[0], ctx.arena, ctx.intern, "fs.write_bytes", line)?;
            let items = match args[1] {
                Value::Obj(id) => match ctx.arena.get(id) {
                    Some(Obj::List(items)) => Some(items),
                    _ => None,
                },
                _ => None,
            };
            let data: Option<Vec<u8>> = items.and_then(|items| {
                items
                    .iter()
                    .map(|v| match v {
                        Value::Int(n) => u8::try_from(*n).ok(),
                        _ => None,
                    })
                    .collect()
            });
            let data = data.ok_or_else(|| {
                KError::runtime("fs.write_bytes needs a list of ints from 0 to 255", line)
            })?;
            ctx.host
                .fs_write_bytes(path, &data)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(Value::None)
        }
        "write" => {
            expect_argc("fs.write", 2, args.len(), line)?;
            let path = non_empty_path(args[0], ctx.arena, ctx.intern, "fs.write", line)?;
            let content = as_text(args[1], ctx.arena, ctx.intern, "fs.write", line)?;
            ctx.host
                .fs_write(path, content)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(Value::None)
        }
        "append" => {
            expect_argc("fs.append", 2, args.len(), line)?;
            let path = non_empty_path(args[0], ctx.arena, ctx.intern, "fs.append", line)?;
            let content = as_text(args[1], ctx.arena, ctx.intern, "fs.append", line)?;
            ctx.host
                .fs_append(path, content)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(Value::None)
        }
        "exists" => {
            expect_argc("fs.exists", 1, args.len(), line)?;
            let path = non_empty_path(args[0], ctx.arena, ctx.intern, "fs.exists", line)?;
            let exists = ctx
                .host
                .fs_exists(path)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(Value::Bool(exists))
        }
        "list_dir" => {
            expect_argc("fs.list_dir", 1, args.len(), line)?;
            let path = non_empty_path(args[0], ctx.arena, ctx.intern, "fs.list_dir", line)?;
            let entries = ctx
                .host
                .fs_list_dir(path)
                .map_err(|e| KError::runtime(e.message, line))?;
            let mut list = Vec::with_capacity(entries.len());
            for entry in entries {
                list.push(ctx.arena.alloc_text(entry, line)?);
            }
            ctx.arena.alloc_list(list, line)
        }
        "read_lines" => {
            expect_argc("fs.read_lines", 1, args.len(), line)?;
            let path = non_empty_path(args[0], ctx.arena, ctx.intern, "fs.read_lines", line)?;
            let raw = ctx
                .host
                .fs_read(path)
                .map_err(|e| KError::runtime(e.message, line))?;
            let mut out = Vec::new();
            for l in raw.lines() {
                out.push(ctx.arena.alloc_text_str(l, line)?);
            }
            ctx.arena.alloc_list(out, line)
        }
        "is_dir" => {
            expect_argc("fs.is_dir", 1, args.len(), line)?;
            let path = non_empty_path(args[0], ctx.arena, ctx.intern, "fs.is_dir", line)?;
            let is_dir = ctx
                .host
                .fs_is_dir(path)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(Value::Bool(is_dir))
        }
        "size" => {
            expect_argc("fs.size", 1, args.len(), line)?;
            let path = non_empty_path(args[0], ctx.arena, ctx.intern, "fs.size", line)?;
            let sz = ctx
                .host
                .fs_size(path)
                .map_err(|e| KError::runtime(e.message, line))?;
            let sz_i64 = i64::try_from(sz)
                .map_err(|_| KError::runtime("File size exceeds int range", line))?;
            Ok(Value::Int(sz_i64))
        }
        "make_runnable" => {
            expect_argc("fs.make_runnable", 1, args.len(), line)?;
            let path = non_empty_path(args[0], ctx.arena, ctx.intern, "fs.make_runnable", line)?;
            ctx.host
                .fs_make_runnable(path)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(Value::None)
        }
        "mkdir" => {
            expect_argc("fs.mkdir", 1, args.len(), line)?;
            let path = non_empty_path(args[0], ctx.arena, ctx.intern, "fs.mkdir", line)?;
            ctx.host
                .fs_mkdir(path)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(Value::None)
        }
        "remove" => {
            expect_argc("fs.remove", 1, args.len(), line)?;
            let path = non_empty_path(args[0], ctx.arena, ctx.intern, "fs.remove", line)?;
            ctx.host
                .fs_remove(path)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(Value::None)
        }
        _ => Err(KError::runtime(
            format!("fs has no function '{method}'"),
            line,
        )),
    }
}

/// `use path`: pure cross-platform path helpers (no host access).
pub fn call_path(
    method: &str,
    args: &[Value],
    ctx: &mut RtCtx<'_>,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "normalize" => {
            expect_argc("path.normalize", 1, args.len(), line)?;
            let raw = as_text(args[0], ctx.arena, ctx.intern, "path.normalize", line)?;
            let out = normalize_path_str(raw);
            ctx.arena.alloc_text(out, line)
        }
        "join" => {
            expect_argc("path.join", 2, args.len(), line)?;
            let a = as_text(args[0], ctx.arena, ctx.intern, "path.join", line)?;
            let b = as_text(args[1], ctx.arena, ctx.intern, "path.join", line)?;
            let out = if a.is_empty() || b.starts_with(['/', '\\']) {
                normalize_path_str(b)
            } else {
                normalize_path_str(&format!("{a}/{b}"))
            };
            ctx.arena.alloc_text(out, line)
        }
        "dirname" => {
            expect_argc("path.dirname", 1, args.len(), line)?;
            let raw = as_text(args[0], ctx.arena, ctx.intern, "path.dirname", line)?;
            let norm = raw.replace('\\', "/");
            let trimmed = if norm == "/" {
                "/"
            } else {
                norm.trim_end_matches('/')
            };
            let dir = match trimmed.rsplit_once('/') {
                Some(("", _)) => "/",
                Some((parent, _)) => parent,
                None => "",
            };
            ctx.arena.alloc_text_str(dir, line)
        }
        "basename" => {
            expect_argc("path.basename", 1, args.len(), line)?;
            let raw = as_text(args[0], ctx.arena, ctx.intern, "path.basename", line)?;
            let norm = raw.replace('\\', "/");
            let trimmed = if norm == "/" {
                "/"
            } else {
                norm.trim_end_matches('/')
            };
            let base = trimmed.rsplit_once('/').map_or(trimmed, |(_, name)| name);
            ctx.arena.alloc_text_str(base, line)
        }
        "ext" => {
            expect_argc("path.ext", 1, args.len(), line)?;
            let raw = as_text(args[0], ctx.arena, ctx.intern, "path.ext", line)?;
            let norm = raw.replace('\\', "/");
            let trimmed = norm.trim_end_matches('/');
            let base = trimmed.rsplit_once('/').map_or(trimmed, |(_, name)| name);
            let ext = match base.rsplit_once('.') {
                Some(("", _)) | None => "",
                Some((_, e)) => e,
            };
            ctx.arena.alloc_text_str(ext, line)
        }
        _ => Err(KError::runtime(
            format!("path has no function '{method}'"),
            line,
        )),
    }
}

fn normalize_path_str(raw: &str) -> String {
    let norm = raw.replace('\\', "/");
    let is_abs = norm.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in norm.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|&s| s != "..") {
                    parts.pop();
                } else if !is_abs {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return if is_abs { "/" } else { "." }.to_string();
    }
    let joined = parts.join("/");
    if is_abs { format!("/{joined}") } else { joined }
}

/// `use py`: `call`, `method`, `get`, `release` and `timeout` run in `pybridge.py`.
/// Values cross as JSON; anything else stays in Python behind a handle map.
pub fn call_py(
    method: &str,
    args: &[Value],
    ctx: &mut RtCtx<'_>,
    line: usize,
) -> Result<Value, KError> {
    if !matches!(method, "call" | "method" | "get" | "release" | "timeout") {
        return Err(KError::runtime(
            format!("py has no function '{method}'"),
            line,
        ));
    }
    let mut request = format!("[\"{method}\"");
    for &arg in args {
        let encoded = call_json("stringify", &[arg], ctx, line)?;
        request.push(',');
        request.push_str(as_text(encoded, ctx.arena, ctx.intern, "py", line)?);
    }
    request.push(']');
    let reply = ctx
        .host
        .py_call(&request)
        .map_err(|e| KError::runtime(e.message, line))?;
    let reply = ctx.arena.alloc_text(reply, line)?;
    let parsed = call_json("parse", &[reply], ctx, line)?;
    let entry = match parsed {
        Value::Obj(id) => match ctx.arena.get(id) {
            Some(Obj::Map(map)) => {
                let read = |key| ctx.intern.lookup(key).and_then(|s| map.get(s, ctx.shapes));
                (read("ok"), read("err"))
            }
            _ => (None, None),
        },
        _ => (None, None),
    };
    match entry {
        (_, Some(message)) => {
            let message = ctx.arena.display_raw(message, ctx.intern, ctx.shapes);
            Err(KError::runtime(format!("python: {message}"), line))
        }
        (Some(value), None) => Ok(value),
        _ => Err(KError::runtime("python: unreadable reply", line)),
    }
}

pub fn call_dom(
    method: &str,
    args: &[Value],
    ctx: &mut RtCtx<'_>,
    line: usize,
) -> Result<Value, KError> {
    let expected = match method {
        "set_text" => 2,
        "get_text" => 1,
        "create" => 4,
        "set_style" => 3,
        "clear" => 1,
        "alert" => 1,
        _ => {
            return Err(KError::runtime(
                format!("dom has no function '{method}'"),
                line,
            ));
        }
    };
    expect_argc(&format!("dom.{method}"), expected, args.len(), line)?;
    let str_args: Vec<String> = args
        .iter()
        .map(|&v| ctx.arena.display_raw(v, ctx.intern, ctx.shapes))
        .collect();
    let result = ctx
        .host
        .dom_call(method, &str_args)
        .map_err(|e| KError::runtime(e.message, line))?;
    match result {
        Some(s) => ctx.arena.alloc_text(s, line),
        None => Ok(Value::None),
    }
}

pub fn resolve_index(i: i64, len: usize, line: usize) -> Result<usize, KError> {
    let resolved = if i < 0 {
        (len as i64).checked_add(i)
    } else {
        Some(i)
    };
    match resolved {
        Some(pos) if pos >= 0 && (pos as usize) < len => Ok(pos as usize),
        _ => Err(KError::runtime(
            format!("Index {i} out of bounds for length {len}"),
            line,
        )),
    }
}

pub fn as_int(val: Value, arena: &Arena, ctx: &str, line: usize) -> Result<i64, KError> {
    match val {
        Value::Int(n) => Ok(n),
        other => Err(KError::runtime(
            format!("'{ctx}' expected int, got {}", arena.type_name(other)),
            line,
        )),
    }
}

pub fn as_float(val: Value, arena: &Arena, ctx: &str, line: usize) -> Result<f64, KError> {
    match val {
        Value::Int(n) => Ok(n as f64),
        Value::Float(f) => Ok(f),
        other => Err(KError::runtime(
            format!("'{ctx}' expected number, got {}", arena.type_name(other)),
            line,
        )),
    }
}

fn as_text<'a>(
    val: Value,
    arena: &'a Arena,
    intern: &'a Interner,
    ctx: &str,
    line: usize,
) -> Result<&'a str, KError> {
    arena.str_of(val, intern).ok_or_else(|| {
        KError::runtime(
            format!("'{ctx}' expected text, got {}", arena.type_name(val)),
            line,
        )
    })
}

fn non_empty_path<'a>(
    val: Value,
    arena: &'a Arena,
    intern: &'a Interner,
    ctx: &str,
    line: usize,
) -> Result<&'a str, KError> {
    let path = as_text(val, arena, intern, ctx, line)?;
    if path.is_empty() {
        return Err(KError::runtime(
            format!("'{ctx}' path cannot be empty"),
            line,
        ));
    }
    Ok(path)
}

fn list_len(arena: &Arena, id: ObjId) -> usize {
    match arena.get(id) {
        Some(Obj::List(items)) => items.len(),
        _ => 0,
    }
}

pub fn expect_argc(name: &str, expected: usize, got: usize, line: usize) -> Result<(), KError> {
    if expected != got {
        return Err(KError::runtime(
            format!("'{name}' expected {expected} argument(s), got {got}"),
            line,
        ));
    }
    Ok(())
}

fn checked_float_to_i64(val: f64, ctx: &str, line: usize) -> Result<Value, KError> {
    if !val.is_finite() || !(I64_LOWER_INCL..I64_UPPER_EXCL).contains(&val) {
        return Err(KError::runtime(
            format!("{ctx} result is out of int range"),
            line,
        ));
    }
    Ok(Value::Int(val as i64))
}

pub(crate) fn resolve_slice_bounds(
    args: &[Value],
    len: usize,
    arena: &Arena,
    ctx: &str,
    line: usize,
) -> Result<(usize, usize), KError> {
    if args.is_empty() || args.len() > 2 {
        return Err(KError::runtime(
            format!("'{ctx}' expected 1 or 2 argument(s), got {}", args.len()),
            line,
        ));
    }
    let len_i = len as i64;
    let clamp = |raw: i64| -> usize {
        let shifted = if raw < 0 {
            len_i.saturating_add(raw)
        } else {
            raw
        };
        shifted.clamp(0, len_i) as usize
    };
    let start = clamp(as_int(args[0], arena, ctx, line)?);
    let end = if args.len() == 2 {
        clamp(as_int(args[1], arena, ctx, line)?)
    } else {
        len
    };
    Ok((start, end.max(start)))
}

fn sort_values(
    items: &mut [Value],
    arena: &Arena,
    intern: &Interner,
    line: usize,
) -> Result<(), KError> {
    if items.len() <= 1 {
        return Ok(());
    }
    let all_num = items
        .iter()
        .all(|v| matches!(v, Value::Int(_) | Value::Float(_)));
    let all_text = items.iter().all(|v| arena.str_of(*v, intern).is_some());

    if all_num {
        if items
            .iter()
            .any(|v| matches!(v, Value::Float(f) if f.is_nan()))
        {
            return Err(KError::runtime("Cannot sort list containing NaN", line));
        }
        // Equal keys mean equal values, so these lists can use the faster
        // unstable sort. Mixed lists stay stable (`1` and `1.0` differ), and so
        // do lists with `-0.0`, which equals `0.0` but prints differently.
        let ints = items.iter().all(|v| matches!(v, Value::Int(_)));
        let floats = items
            .iter()
            .all(|v| matches!(v, Value::Float(f) if f.to_bits() != (-0.0_f64).to_bits()));
        if ints || floats {
            items.sort_unstable_by_key(|v| match v {
                Value::Int(i) => *i,
                Value::Float(f) => float_sort_key(*f),
                _ => 0,
            });
            return Ok(());
        }
    }
    if all_num {
        crate::sorting::merge_sort(items, |a, b| cmp_numbers_exact(a, b) == Ordering::Less);
        Ok(())
    } else if all_text {
        // Eight bytes, taken after the prefix every item shares, settle most
        // comparisons without a lookup.
        let text = |v| arena.str_of(v, intern).unwrap_or("");
        let first = text(items[0]).as_bytes();
        let shared = items.iter().fold(first.len(), |n, &v| {
            let same = first[..n].iter().zip(text(v).as_bytes());
            same.take_while(|(a, b)| a == b).count()
        });
        let mut keyed: Vec<(u64, Value)> = items
            .iter()
            .map(|&v| (text_key(text(v), shared), v))
            .collect();
        crate::sorting::merge_sort(&mut keyed, |a, b| {
            a.0 < b.0 || (a.0 == b.0 && text(a.1) < text(b.1))
        });
        for (slot, (_, v)) in items.iter_mut().zip(keyed) {
            *slot = v;
        }
        Ok(())
    } else {
        Err(KError::runtime(
            "sort() requires all numbers or all text",
            line,
        ))
    }
}

/// Eight bytes from `skip` on, as a number that orders the same way the text does.
fn text_key(s: &str, skip: usize) -> u64 {
    let mut head = [0u8; 8];
    for (slot, &b) in head.iter_mut().zip(s.as_bytes().iter().skip(skip)) {
        *slot = b;
    }
    u64::from_be_bytes(head)
}

/// Orders non-NaN floats like `f64::total_cmp`.
fn float_sort_key(f: f64) -> i64 {
    let bits = f.to_bits() as i64;
    bits ^ (((bits >> 63) as u64) >> 1) as i64
}

fn cmp_numbers_exact(a: Value, b: Value) -> Ordering {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => x.cmp(&y),
        (Value::Float(x), Value::Float(y)) => {
            if x == 0.0 && y == 0.0 {
                Ordering::Equal
            } else {
                x.total_cmp(&y)
            }
        }
        (Value::Int(x), Value::Float(y)) => cmp_int_float(x, y),
        (Value::Float(x), Value::Int(y)) => cmp_int_float(y, x).reverse(),
        _ => Ordering::Equal,
    }
}

fn cmp_int_float(i: i64, f: f64) -> Ordering {
    if f < I64_LOWER_INCL {
        return Ordering::Greater;
    }
    if f >= I64_UPPER_EXCL {
        return Ordering::Less;
    }
    let trunc = f.trunc() as i64;
    match i.cmp(&trunc) {
        Ordering::Equal => {
            let frac = f.fract();
            if frac == 0.0 {
                Ordering::Equal
            } else if frac > 0.0 {
                Ordering::Less
            } else {
                Ordering::Greater
            }
        }
        ord => ord,
    }
}
