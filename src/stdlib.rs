use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

use crate::error::KError;
use crate::json::{parse_json, stringify_json};
use crate::value::{OrderedMap, Value};
use crate::{Host, MAX_FS_BYTES};

const I64_UPPER_EXCL: f64 = 9_223_372_036_854_775_808.0; // 2^63
const I64_LOWER_INCL: f64 = -9_223_372_036_854_775_808.0; // -2^63
const DEFAULT_SEED: u64 = 0x9e37_79b9_7f4a_7c15;

pub fn call_builtin(
    name: &str,
    args: &[Value],
    host: &mut dyn Host,
    line: usize,
) -> Result<Value, KError> {
    match name {
        "len" => {
            expect_argc("len", 1, args.len(), line)?;
            match &args[0] {
                Value::List(l) => Ok(Value::Int(l.borrow().len() as i64)),
                Value::Text(s) => Ok(Value::Int(s.chars().count() as i64)),
                Value::Map(m) => Ok(Value::Int(m.borrow().len() as i64)),
                other => Err(KError::runtime(
                    format!("len() unsupported for {}", other.type_name()),
                    line,
                )),
            }
        }
        "type_of" => {
            expect_argc("type_of", 1, args.len(), line)?;
            Ok(Value::Text(args[0].type_name().to_string()))
        }
        "text" => {
            expect_argc("text", 1, args.len(), line)?;
            Ok(Value::Text(args[0].display_raw()))
        }
        "num" => {
            expect_argc("num", 1, args.len(), line)?;
            match &args[0] {
                Value::Int(n) => Ok(Value::Int(*n)),
                Value::Float(f) => Ok(Value::Float(*f)),
                Value::Text(s) => {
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
                }
                other => Err(KError::runtime(
                    format!("Cannot convert {} to number", other.type_name()),
                    line,
                )),
            }
        }
        "range" => {
            let (start, end) = match args.len() {
                1 => (0, as_int(&args[0], "range", line)?),
                2 => (
                    as_int(&args[0], "range", line)?,
                    as_int(&args[1], "range", line)?,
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
            Ok(Value::List(Rc::new(RefCell::new(items))))
        }
        "input" => {
            let prompt = match args.len() {
                0 => String::new(),
                1 => args[0].display_raw(),
                got => {
                    return Err(KError::runtime(
                        format!("input() expected 0 or 1 argument(s), got {got}"),
                        line,
                    ));
                }
            };
            let line_text = host
                .read_line(&prompt)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(Value::Text(line_text))
        }
        _ => Err(KError::runtime(format!("Unknown built-in '{name}'"), line)),
    }
}

pub fn call_list_method(
    list: Rc<RefCell<Vec<Value>>>,
    method: &str,
    args: Vec<Value>,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "add" => {
            expect_argc(method, 1, args.len(), line)?;
            list.borrow_mut().push(args[0].clone());
            Ok(Value::None)
        }
        "pop" => {
            expect_argc(method, 0, args.len(), line)?;
            list.borrow_mut()
                .pop()
                .ok_or_else(|| KError::runtime("Cannot pop from empty list", line))
        }
        "remove" => {
            expect_argc(method, 1, args.len(), line)?;
            let i = as_int(&args[0], method, line)?;
            let mut b = list.borrow_mut();
            let pos = resolve_index(i, b.len(), line)?;
            Ok(b.remove(pos))
        }
        "clear" => {
            expect_argc(method, 0, args.len(), line)?;
            list.borrow_mut().clear();
            Ok(Value::None)
        }
        "len" => {
            expect_argc(method, 0, args.len(), line)?;
            Ok(Value::Int(list.borrow().len() as i64))
        }
        "get" => {
            expect_argc(method, 1, args.len(), line)?;
            let i = as_int(&args[0], method, line)?;
            let b = list.borrow();
            let pos = resolve_index(i, b.len(), line)?;
            Ok(b[pos].clone())
        }
        "reverse" => {
            expect_argc(method, 0, args.len(), line)?;
            list.borrow_mut().reverse();
            Ok(Value::None)
        }
        "join" => {
            expect_argc(method, 1, args.len(), line)?;
            let sep = as_text(&args[0], "join", line)?;
            let b = list.borrow();
            let mut out = String::new();
            for (idx, item) in b.iter().enumerate() {
                if idx > 0 {
                    if out.len().saturating_add(sep.len()) > MAX_FS_BYTES {
                        return Err(KError::runtime("join() result exceeds 16 MiB limit", line));
                    }
                    out.push_str(sep);
                }
                let piece = item.display_raw();
                if out.len().saturating_add(piece.len()) > MAX_FS_BYTES {
                    return Err(KError::runtime("join() result exceeds 16 MiB limit", line));
                }
                out.push_str(&piece);
            }
            Ok(Value::Text(out))
        }
        "sort" => {
            expect_argc(method, 0, args.len(), line)?;
            let mut b = list.borrow_mut();
            sort_values(&mut b, line)?;
            Ok(Value::None)
        }
        "slice" => {
            let b = list.borrow();
            let (start, end) = resolve_slice_bounds(&args, b.len(), "slice", line)?;
            let sliced = b[start..end].to_vec();
            Ok(Value::List(Rc::new(RefCell::new(sliced))))
        }
        _ => Err(KError::runtime(
            format!("list has no method '{method}'"),
            line,
        )),
    }
}

pub fn call_text_method(
    s: String,
    method: &str,
    args: Vec<Value>,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "len" => {
            expect_argc(method, 0, args.len(), line)?;
            Ok(Value::Int(s.chars().count() as i64))
        }
        "upper" => {
            expect_argc(method, 0, args.len(), line)?;
            Ok(Value::Text(s.to_uppercase()))
        }
        "lower" => {
            expect_argc(method, 0, args.len(), line)?;
            Ok(Value::Text(s.to_lowercase()))
        }
        "trim" => {
            expect_argc(method, 0, args.len(), line)?;
            Ok(Value::Text(s.trim().to_string()))
        }
        "contains" => {
            expect_argc(method, 1, args.len(), line)?;
            let sub = as_text(&args[0], method, line)?;
            Ok(Value::Bool(s.contains(sub)))
        }
        "starts_with" => {
            expect_argc(method, 1, args.len(), line)?;
            let prefix = as_text(&args[0], method, line)?;
            Ok(Value::Bool(s.starts_with(prefix)))
        }
        "ends_with" => {
            expect_argc(method, 1, args.len(), line)?;
            let suffix = as_text(&args[0], method, line)?;
            Ok(Value::Bool(s.ends_with(suffix)))
        }
        "split" => {
            expect_argc(method, 1, args.len(), line)?;
            let sep = as_text(&args[0], method, line)?;
            let parts: Vec<Value> = if sep.is_empty() {
                s.chars().map(|c| Value::Text(c.to_string())).collect()
            } else {
                s.split(sep).map(|p| Value::Text(p.to_string())).collect()
            };
            Ok(Value::List(Rc::new(RefCell::new(parts))))
        }
        "replace" => {
            expect_argc(method, 2, args.len(), line)?;
            let from = as_text(&args[0], method, line)?;
            let to = as_text(&args[1], method, line)?;
            if from.is_empty() {
                return Err(KError::runtime("replace() pattern cannot be empty", line));
            }
            let count = s.matches(from).count();
            let extra = to.len().saturating_sub(from.len());
            if s.len().saturating_add(count.saturating_mul(extra)) > MAX_FS_BYTES {
                return Err(KError::runtime(
                    "replace() result exceeds 16 MiB limit",
                    line,
                ));
            }
            Ok(Value::Text(s.replace(from, to)))
        }
        "slice" => {
            let chars: Vec<char> = s.chars().collect();
            let (start, end) = resolve_slice_bounds(&args, chars.len(), "slice", line)?;
            let sliced: String = chars[start..end].iter().collect();
            Ok(Value::Text(sliced))
        }
        _ => Err(KError::runtime(
            format!("text has no method '{method}'"),
            line,
        )),
    }
}

pub fn call_map_method(
    map: Rc<RefCell<OrderedMap>>,
    method: &str,
    args: Vec<Value>,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "len" => {
            expect_argc(method, 0, args.len(), line)?;
            Ok(Value::Int(map.borrow().len() as i64))
        }
        "keys" => {
            expect_argc(method, 0, args.len(), line)?;
            Ok(Value::List(Rc::new(RefCell::new(map.borrow().keys()))))
        }
        "values" => {
            expect_argc(method, 0, args.len(), line)?;
            Ok(Value::List(Rc::new(RefCell::new(map.borrow().values()))))
        }
        "has" => {
            expect_argc(method, 1, args.len(), line)?;
            let k = as_text(&args[0], method, line)?;
            Ok(Value::Bool(map.borrow().contains_key(k)))
        }
        "get" => {
            if args.is_empty() || args.len() > 2 {
                return Err(KError::runtime(
                    format!("'get' expected 1 or 2 argument(s), got {}", args.len()),
                    line,
                ));
            }
            let k = as_text(&args[0], method, line)?;
            let fallback = args.get(1).cloned().unwrap_or(Value::None);
            Ok(map.borrow().get(k).cloned().unwrap_or(fallback))
        }
        "remove" => {
            expect_argc(method, 1, args.len(), line)?;
            let k = as_text(&args[0], method, line)?;
            Ok(map.borrow_mut().remove(k).unwrap_or(Value::None))
        }
        _ => Err(KError::runtime(
            format!("map has no method '{method}'"),
            line,
        )),
    }
}

pub fn call_math(method: &str, args: &[Value], line: usize) -> Result<Value, KError> {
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
                ref other => Err(KError::runtime(
                    format!("math.abs expects number, got {}", other.type_name()),
                    line,
                )),
            }
        }
        "sqrt" => {
            expect_argc("math.sqrt", 1, args.len(), line)?;
            let x = as_float(&args[0], "math.sqrt", line)?;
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
            Ok(Value::Float(as_float(&args[0], "math.sin", line)?.sin()))
        }
        "cos" => {
            expect_argc("math.cos", 1, args.len(), line)?;
            Ok(Value::Float(as_float(&args[0], "math.cos", line)?.cos()))
        }
        "tan" => {
            expect_argc("math.tan", 1, args.len(), line)?;
            Ok(Value::Float(as_float(&args[0], "math.tan", line)?.tan()))
        }
        "log" => {
            expect_argc("math.log", 1, args.len(), line)?;
            let x = as_float(&args[0], "math.log", line)?;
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
            Ok(Value::Float(as_float(&args[0], "math.exp", line)?.exp()))
        }
        "clamp" => {
            expect_argc("math.clamp", 3, args.len(), line)?;
            let x = as_float(&args[0], "math.clamp", line)?;
            let lo = as_float(&args[1], "math.clamp", line)?;
            let hi = as_float(&args[2], "math.clamp", line)?;
            if lo > hi {
                return Err(KError::runtime("math.clamp requires min <= max", line));
            }
            if x < lo {
                Ok(args[1].clone())
            } else if x > hi {
                Ok(args[2].clone())
            } else {
                Ok(args[0].clone())
            }
        }
        "floor" => {
            expect_argc("math.floor", 1, args.len(), line)?;
            let x = as_float(&args[0], "math.floor", line)?;
            checked_float_to_i64(x.floor(), "math.floor", line)
        }
        "ceil" => {
            expect_argc("math.ceil", 1, args.len(), line)?;
            let x = as_float(&args[0], "math.ceil", line)?;
            checked_float_to_i64(x.ceil(), "math.ceil", line)
        }
        "round" => {
            expect_argc("math.round", 1, args.len(), line)?;
            let x = as_float(&args[0], "math.round", line)?;
            checked_float_to_i64(x.round(), "math.round", line)
        }
        "min" => {
            expect_argc("math.min", 2, args.len(), line)?;
            let a = as_float(&args[0], "math.min", line)?;
            let b = as_float(&args[1], "math.min", line)?;
            Ok(if a <= b {
                args[0].clone()
            } else {
                args[1].clone()
            })
        }
        "max" => {
            expect_argc("math.max", 2, args.len(), line)?;
            let a = as_float(&args[0], "math.max", line)?;
            let b = as_float(&args[1], "math.max", line)?;
            Ok(if a >= b {
                args[0].clone()
            } else {
                args[1].clone()
            })
        }
        "pow" => {
            expect_argc("math.pow", 2, args.len(), line)?;
            let a = as_float(&args[0], "math.pow", line)?;
            let b = as_float(&args[1], "math.pow", line)?;
            Ok(Value::Float(a.powf(b)))
        }
        _ => Err(KError::runtime(
            format!("math has no function '{method}'"),
            line,
        )),
    }
}

pub fn call_json(method: &str, args: &[Value], line: usize) -> Result<Value, KError> {
    match method {
        "parse" => {
            expect_argc("json.parse", 1, args.len(), line)?;
            let raw = as_text(&args[0], "json.parse", line)?;
            parse_json(raw, line)
        }
        "stringify" => {
            expect_argc("json.stringify", 1, args.len(), line)?;
            Ok(Value::Text(stringify_json(&args[0], line)?))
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
    host: &mut dyn Host,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "args" => {
            expect_argc("sys.args", 0, args.len(), line)?;
            let list = host.cli_args().into_iter().map(Value::Text).collect();
            Ok(Value::List(Rc::new(RefCell::new(list))))
        }
        "env" => {
            expect_argc("sys.env", 1, args.len(), line)?;
            let key = as_text(&args[0], "sys.env", line)?;
            if key.is_empty() {
                return Err(KError::runtime("sys.env key cannot be empty", line));
            }
            let val = host
                .env_get(key)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(val.map_or(Value::None, Value::Text))
        }
        "time_ms" => {
            expect_argc("sys.time_ms", 0, args.len(), line)?;
            Ok(Value::Float(host.time_ms()))
        }
        _ => Err(KError::runtime(
            format!("sys has no function '{method}'"),
            line,
        )),
    }
}

pub fn call_random(
    method: &str,
    args: &[Value],
    rng_state: &mut u64,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "seed" => {
            expect_argc("random.seed", 1, args.len(), line)?;
            let n = as_int(&args[0], "random.seed", line)?;
            *rng_state = if n == 0 { DEFAULT_SEED } else { n as u64 };
            Ok(Value::None)
        }
        "float" => {
            expect_argc("random.float", 0, args.len(), line)?;
            let bits = next_u64(rng_state) >> 11;
            Ok(Value::Float((bits as f64) * (1.0 / ((1u64 << 53) as f64))))
        }
        "int" => {
            expect_argc("random.int", 2, args.len(), line)?;
            let lo = as_int(&args[0], "random.int", line)?;
            let hi = as_int(&args[1], "random.int", line)?;
            if lo > hi {
                return Err(KError::runtime("random.int requires min <= max", line));
            }
            let span = (i128::from(hi) - i128::from(lo)) as u128 + 1;
            let raw = u128::from(next_u64(rng_state)) % span;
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
    host: &mut dyn Host,
    line: usize,
) -> Result<Value, KError> {
    match method {
        "read" => {
            expect_argc("fs.read", 1, args.len(), line)?;
            let path = non_empty_path(&args[0], "fs.read", line)?;
            let data = host
                .fs_read(path)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(Value::Text(data))
        }
        "write" => {
            expect_argc("fs.write", 2, args.len(), line)?;
            let path = non_empty_path(&args[0], "fs.write", line)?;
            let content = as_text(&args[1], "fs.write", line)?;
            host.fs_write(path, content)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(Value::None)
        }
        "append" => {
            expect_argc("fs.append", 2, args.len(), line)?;
            let path = non_empty_path(&args[0], "fs.append", line)?;
            let content = as_text(&args[1], "fs.append", line)?;
            host.fs_append(path, content)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(Value::None)
        }
        "exists" => {
            expect_argc("fs.exists", 1, args.len(), line)?;
            let path = non_empty_path(&args[0], "fs.exists", line)?;
            let exists = host
                .fs_exists(path)
                .map_err(|e| KError::runtime(e.message, line))?;
            Ok(Value::Bool(exists))
        }
        "list_dir" => {
            expect_argc("fs.list_dir", 1, args.len(), line)?;
            let path = non_empty_path(&args[0], "fs.list_dir", line)?;
            let entries = host
                .fs_list_dir(path)
                .map_err(|e| KError::runtime(e.message, line))?;
            let list = entries.into_iter().map(Value::Text).collect();
            Ok(Value::List(Rc::new(RefCell::new(list))))
        }
        _ => Err(KError::runtime(
            format!("fs has no function '{method}'"),
            line,
        )),
    }
}

pub fn call_dom(
    method: &str,
    args: &[Value],
    host: &mut dyn Host,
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
    let str_args: Vec<String> = args.iter().map(Value::display_raw).collect();
    let result = host
        .dom_call(method, &str_args)
        .map_err(|e| KError::runtime(e.message, line))?;
    Ok(result.map_or(Value::None, Value::Text))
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

pub fn as_int(val: &Value, ctx: &str, line: usize) -> Result<i64, KError> {
    match val {
        Value::Int(n) => Ok(*n),
        other => Err(KError::runtime(
            format!("'{ctx}' expected int, got {}", other.type_name()),
            line,
        )),
    }
}

pub fn as_float(val: &Value, ctx: &str, line: usize) -> Result<f64, KError> {
    match val {
        Value::Int(n) => Ok(*n as f64),
        Value::Float(f) => Ok(*f),
        other => Err(KError::runtime(
            format!("'{ctx}' expected number, got {}", other.type_name()),
            line,
        )),
    }
}

fn as_text<'a>(val: &'a Value, ctx: &str, line: usize) -> Result<&'a str, KError> {
    match val {
        Value::Text(s) => Ok(s.as_str()),
        other => Err(KError::runtime(
            format!("'{ctx}' expected text, got {}", other.type_name()),
            line,
        )),
    }
}

fn non_empty_path<'a>(val: &'a Value, ctx: &str, line: usize) -> Result<&'a str, KError> {
    let path = as_text(val, ctx, line)?;
    if path.is_empty() {
        return Err(KError::runtime(
            format!("'{ctx}' path cannot be empty"),
            line,
        ));
    }
    Ok(path)
}

fn expect_argc(name: &str, expected: usize, got: usize, line: usize) -> Result<(), KError> {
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

fn resolve_slice_bounds(
    args: &[Value],
    len: usize,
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
    let start = clamp(as_int(&args[0], ctx, line)?);
    let end = if args.len() == 2 {
        clamp(as_int(&args[1], ctx, line)?)
    } else {
        len
    };
    Ok((start, end.max(start)))
}

fn sort_values(items: &mut [Value], line: usize) -> Result<(), KError> {
    if items.len() <= 1 {
        return Ok(());
    }
    let all_num = items
        .iter()
        .all(|v| matches!(v, Value::Int(_) | Value::Float(_)));
    let all_text = items.iter().all(|v| matches!(v, Value::Text(_)));

    if all_num {
        if items
            .iter()
            .any(|v| matches!(v, Value::Float(f) if f.is_nan()))
        {
            return Err(KError::runtime("Cannot sort list containing NaN", line));
        }
        items.sort_by(cmp_numbers_exact);
        Ok(())
    } else if all_text {
        items.sort_by(|a, b| match (a, b) {
            (Value::Text(x), Value::Text(y)) => x.cmp(y),
            _ => Ordering::Equal,
        });
        Ok(())
    } else {
        Err(KError::runtime(
            "sort() requires all numbers or all text",
            line,
        ))
    }
}

fn cmp_numbers_exact(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => x.cmp(y),
        (Value::Float(x), Value::Float(y)) => {
            if *x == 0.0 && *y == 0.0 {
                Ordering::Equal
            } else {
                x.total_cmp(y)
            }
        }
        (Value::Int(x), Value::Float(y)) => cmp_int_float(*x, *y),
        (Value::Float(x), Value::Int(y)) => cmp_int_float(*y, *x).reverse(),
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
