use std::cell::RefCell;
use std::collections::HashMap;

use kreal::error::KError;
use kreal::json::push_json_string;
use kreal::{Host, Session};

const MAX_SRC_BYTES: usize = 1024 * 1024;
const MAX_OUT_BYTES: usize = 1024 * 1024;
const MAX_DOM_OPS: usize = 4_096;

thread_local! {
    static LAST_OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static WEB_HOST: RefCell<WebHost> = RefCell::new(WebHost::new(0.0));
}

struct WebHost {
    output: String,
    truncated: bool,
    now_ms: f64,
    dom_text: HashMap<String, String>,
    dom_ops: Vec<(String, Vec<String>)>,
}

impl WebHost {
    fn new(now_ms: f64) -> Self {
        Self {
            output: String::new(),
            truncated: false,
            now_ms,
            dom_text: HashMap::new(),
            dom_ops: Vec::new(),
        }
    }

    fn reset_turn(&mut self, now_ms: f64) {
        self.output.clear();
        self.truncated = false;
        self.dom_ops.clear();
        self.now_ms = now_ms;
    }
}

impl Host for WebHost {
    fn write_out(&mut self, text: &str) {
        if self.truncated {
            return;
        }
        if self.output.len().saturating_add(text.len()) > MAX_OUT_BYTES {
            self.output.push_str("\n[output truncated at 1 MiB]\n");
            self.truncated = true;
            return;
        }
        self.output.push_str(text);
    }

    fn elapsed_ms(&self) -> f64 {
        self.now_ms
    }

    fn dom_call(&mut self, op: &str, args: &[String]) -> Result<Option<String>, KError> {
        if self.dom_ops.len() >= MAX_DOM_OPS {
            return Err(KError::runtime(
                format!("DOM operation limit ({MAX_DOM_OPS}) exceeded"),
                0,
            ));
        }
        self.dom_ops.push((op.to_string(), args.to_vec()));
        match op {
            "set_text" => {
                if args.len() == 2 {
                    self.dom_text.insert(args[0].clone(), args[1].clone());
                }
                Ok(None)
            }
            "create" => {
                if args.len() == 4 && !args[2].is_empty() {
                    self.dom_text.insert(args[2].clone(), args[3].clone());
                }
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

fn store_json(ok: bool, output: &str, error: Option<&str>, dom_ops: &[(String, Vec<String>)]) {
    let mut json = String::from("{\"ok\":");
    json.push_str(if ok { "true" } else { "false" });
    json.push_str(",\"output\":");
    let _ = push_json_string(&mut json, output, 0);
    json.push_str(",\"error\":");
    match error {
        Some(err) => {
            let _ = push_json_string(&mut json, err, 0);
        }
        None => json.push_str("null"),
    }
    json.push_str(",\"dom_ops\":[");
    for (idx, (op, args)) in dom_ops.iter().enumerate() {
        if idx > 0 {
            json.push(',');
        }
        json.push('[');
        let _ = push_json_string(&mut json, op, 0);
        json.push_str(",[");
        for (aidx, arg) in args.iter().enumerate() {
            if aidx > 0 {
                json.push(',');
            }
            let _ = push_json_string(&mut json, arg, 0);
        }
        json.push_str("]]");
    }
    json.push_str("]}");

    LAST_OUTPUT.with(|slot| {
        let mut buf = slot.borrow_mut();
        buf.clear();
        buf.extend_from_slice(json.as_bytes());
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn kr_alloc(len: usize) -> *mut u8 {
    if len == 0 || len > MAX_SRC_BYTES {
        return std::ptr::null_mut();
    }
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
#[unsafe(no_mangle)]
pub extern "C" fn kr_dealloc(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    // SAFETY: Caller must pass a pointer and capacity returned by `kr_alloc`.
    unsafe {
        drop(Vec::from_raw_parts(ptr, 0, len));
    }
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
#[unsafe(no_mangle)]
pub extern "C" fn kr_eval(ptr: *const u8, len: usize, now_ms: f64) -> i32 {
    if ptr.is_null() || len == 0 {
        store_json(false, "", Some("Empty source input"), &[]);
        return 0;
    }
    if len > MAX_SRC_BYTES {
        store_json(false, "", Some("Source exceeds 1 MiB browser limit"), &[]);
        return 0;
    }
    // SAFETY: Caller guarantees `ptr..ptr+len` is valid for reads during this call.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let Ok(src) = std::str::from_utf8(bytes) else {
        store_json(false, "", Some("Source is not valid UTF-8"), &[]);
        return 0;
    };
    let mut session = Session::new();
    let mut host = WebHost::new(now_ms);
    let status = match session.eval_source(src, &mut host) {
        Ok(_) => {
            store_json(true, &host.output, None, &host.dom_ops);
            1
        }
        Err(err) => {
            let msg = session.format_diagnostic(&err, Some(src));
            store_json(false, &host.output, Some(&msg), &host.dom_ops);
            0
        }
    };
    SESSION.with(|slot| *slot.borrow_mut() = Some(session));
    WEB_HOST.with(|slot| *slot.borrow_mut() = host);
    status
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
#[unsafe(no_mangle)]
pub extern "C" fn kr_trigger(ptr: *const u8, len: usize, now_ms: f64) -> i32 {
    if ptr.is_null() || len == 0 || len > 4096 {
        store_json(false, "", Some("Invalid event target id"), &[]);
        return 0;
    }
    // SAFETY: Caller guarantees `ptr..ptr+len` is valid UTF-8 id slice.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let Ok(id) = std::str::from_utf8(bytes) else {
        store_json(false, "", Some("Event target id is not valid UTF-8"), &[]);
        return 0;
    };
    let Some(mut session) = SESSION.with(|slot| slot.borrow_mut().take()) else {
        store_json(false, "", Some("No active K-Real session"), &[]);
        return 0;
    };
    let status = WEB_HOST.with(|hslot| {
        let mut host = hslot.borrow_mut();
        host.reset_turn(now_ms);
        match session.trigger_dom_event(id, &mut *host) {
            Ok(_) => {
                store_json(true, &host.output, None, &host.dom_ops);
                1
            }
            Err(err) => {
                let msg = session.format_diagnostic(&err, None);
                store_json(false, &host.output, Some(&msg), &host.dom_ops);
                0
            }
        }
    });
    SESSION.with(|slot| *slot.borrow_mut() = Some(session));
    status
}

#[unsafe(no_mangle)]
pub extern "C" fn kr_out_ptr() -> *const u8 {
    LAST_OUTPUT.with(|slot| slot.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn kr_out_len() -> usize {
    LAST_OUTPUT.with(|slot| slot.borrow().len())
}
