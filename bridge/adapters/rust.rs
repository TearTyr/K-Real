// The part of a worker for a Rust file that is the same for every file (see
// bridge/bridge.kv). The compiler puts the calls behind it (bridge/calls.kv).
mod kv {
    use std::any::Any;
    use std::cell::{Cell, RefCell};
    use std::collections::*;
    use std::fmt::{Debug, Display};
    use std::hash::Hash;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::ops::{Deref, DerefMut};
    use std::os::fd::FromRawFd;
    use std::panic::{catch_unwind, set_hook, AssertUnwindSafe};

    pub struct Error(pub String);
    pub type Result<T> = std::result::Result<T, Error>;

    pub enum Value { None, Bool(bool), Int(i64), Float(f64), Text(String), List(Vec<Value>), Map(Vec<(String, Value)>) }

    impl Value {
        fn kind(&self) -> &'static str {
            match self {
                Value::None => "none", Value::Bool(_) => "a bool", Value::Int(_) => "an int", Value::Float(_) => "a float",
                Value::Text(_) => "a text", Value::List(_) => "a list", Value::Map(_) => "a map",
            }
        }
        fn get(&self, key: &str) -> Option<&Value> {
            match self { Value::Map(m) => m.iter().find(|f| f.0 == key).map(|f| &f.1), _ => None }
        }
    }

    fn wrong<T>(name: &str, wanted: &str, v: &Value) -> Result<T> { Err(Error(format!("{name} must be {wanted}, not {}", v.kind()))) }

    // --- reading JSON ---

    struct Reader<'a> { text: &'a [u8], at: usize }

    impl Reader<'_> {
        fn hex(&mut self) -> u32 {
            let t = std::str::from_utf8(&self.text[self.at..self.at + 4]).unwrap_or("0");
            self.at += 4;
            u32::from_str_radix(t, 16).unwrap_or(0xFFFD)
        }
        fn string(&mut self) -> String {
            let mut out = Vec::new();
            self.at += 1;
            loop {
                let from = self.at;
                while !matches!(self.text[self.at], b'"' | b'\\') { self.at += 1; }
                out.extend_from_slice(&self.text[from..self.at]);
                self.at += 2;
                if self.text[self.at - 2] == b'"' {
                    self.at -= 1;
                    return String::from_utf8(out).unwrap_or_default();
                }
                let c = match self.text[self.at - 1] {
                    b'n' => '\n', b't' => '\t', b'r' => '\r', b'b' => '\u{8}', b'f' => '\u{c}',
                    b'u' => {
                        let mut u = self.hex();
                        if (0xD800..0xDC00).contains(&u) {
                            self.at += 2;
                            u = 0x10000 + ((u - 0xD800) << 10) + self.hex().wrapping_sub(0xDC00);
                        }
                        char::from_u32(u).unwrap_or('\u{fffd}')
                    }
                    other => other as char,
                };
                out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
            }
        }
        fn read(&mut self) -> Value {
            match self.text[self.at] {
                b'"' => Value::Text(self.string()),
                b'[' => {
                    let mut out = Vec::new();
                    self.at += 1;
                    while self.text[self.at] != b']' {
                        if self.text[self.at] == b',' { self.at += 1; }
                        out.push(self.read());
                    }
                    self.at += 1;
                    Value::List(out)
                }
                b'{' => {
                    let mut out = Vec::new();
                    self.at += 1;
                    while self.text[self.at] != b'}' {
                        if self.text[self.at] == b',' { self.at += 1; }
                        let key = self.string();
                        self.at += 1;
                        out.push((key, self.read()));
                    }
                    self.at += 1;
                    Value::Map(out)
                }
                b't' => { self.at += 4; Value::Bool(true) }
                b'f' => { self.at += 5; Value::Bool(false) }
                b'n' => { self.at += 4; Value::None }
                _ => {
                    let from = self.at;
                    while self.at < self.text.len() && !matches!(self.text[self.at], b',' | b']' | b'}') { self.at += 1; }
                    let t = std::str::from_utf8(&self.text[from..self.at]).unwrap_or("0");
                    match t.parse() { Ok(i) => Value::Int(i), _ => Value::Float(t.parse().unwrap_or(0.0)) }
                }
            }
        }
    }

    // --- from Kravo ---

    pub trait Take: Sized {
        fn take(v: &Value, name: &str) -> Result<Self>;
        fn missing(key: &str, name: &str) -> Result<Self> { Err(Error(format!("{name} has no '{key}'"))) }
    }

    pub fn field<T: Take>(v: &Value, key: &str, name: &str) -> Result<T> {
        if !matches!(v, Value::Map(_)) { return wrong(name, "a map", v); }
        match v.get(key) { Some(x) => T::take(x, key), None => T::missing(key, name) }
    }

    pub fn text(v: &Value, name: &str) -> Result<String> {
        match v { Value::Text(t) => Ok(t.clone()), _ => wrong(name, "a text", v) }
    }

    macro_rules! whole { ($($t:ty)*) => { $(
        impl Take for $t {
            fn take(v: &Value, name: &str) -> Result<Self> {
                let i = match v {
                    Value::Int(i) => *i,
                    Value::Float(d) if d.fract() == 0.0 && d.abs() < 9e18 => *d as i64,
                    _ => return wrong(name, "an int", v),
                };
                Self::try_from(i).map_err(|_| Error(format!("{name} is {i}, which does not fit into {}", stringify!($t))))
            }
        }
        impl Give for $t {
            fn give(&self, o: &mut String) -> Result<()> {
                let i = i64::try_from(*self).map_err(|_| Error(format!("{self} is too large for Kravo")))?;
                o.push_str(&i.to_string());
                Ok(())
            }
        }
    )* } }
    whole!(i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize);

    macro_rules! real { ($($t:ty)*) => { $(
        impl Take for $t {
            fn take(v: &Value, name: &str) -> Result<Self> {
                match v { Value::Float(d) => Ok(*d as $t), Value::Int(i) => Ok(*i as $t), _ => wrong(name, "a number", v) }
            }
        }
        impl Give for $t {
            fn give(&self, o: &mut String) -> Result<()> {
                if !self.is_finite() { return Err(Error(format!("{self} cannot be sent to Kravo"))); }
                o.push_str(&format!("{:?}", *self as f64));
                Ok(())
            }
        }
    )* } }
    real!(f32 f64);

    impl Take for bool { fn take(v: &Value, name: &str) -> Result<Self> { match v { Value::Bool(b) => Ok(*b), _ => wrong(name, "a bool", v) } } }
    impl Take for String { fn take(v: &Value, name: &str) -> Result<Self> { text(v, name) } }
    impl Take for char {
        fn take(v: &Value, name: &str) -> Result<Self> {
            if let Value::Text(t) = v {
                let mut all = t.chars();
                if let (Some(c), None) = (all.next(), all.next()) { return Ok(c); }
            }
            wrong(name, "one letter", v)
        }
    }
    impl Take for () { fn take(_: &Value, _: &str) -> Result<Self> { Ok(()) } }
    impl<T: Take> Take for Option<T> {
        fn take(v: &Value, name: &str) -> Result<Self> { if let Value::None = v { Ok(None) } else { T::take(v, name).map(Some) } }
        fn missing(_: &str, _: &str) -> Result<Self> { Ok(None) }
    }
    impl<T: Take> Take for Box<T> { fn take(v: &Value, name: &str) -> Result<Self> { T::take(v, name).map(Box::new) } }

    fn items<T: Take>(v: &Value, name: &str) -> Result<Vec<T>> {
        let Value::List(l) = v else { return wrong(name, "a list", v) };
        l.iter().enumerate().map(|(i, x)| T::take(x, &format!("{name}[{i}]"))).collect()
    }
    fn fields<T: Take>(v: &Value, name: &str) -> Result<Vec<(String, T)>> {
        let Value::Map(m) = v else { return wrong(name, "a map", v) };
        m.iter().map(|(k, x)| Ok((k.clone(), T::take(x, &format!("{name}.{k}"))?))).collect()
    }
    impl<T: Take> Take for Vec<T> { fn take(v: &Value, name: &str) -> Result<Self> { items(v, name) } }
    impl<T: Take> Take for VecDeque<T> { fn take(v: &Value, name: &str) -> Result<Self> { Ok(items(v, name)?.into()) } }
    impl<T: Take + Eq + Hash> Take for HashSet<T> { fn take(v: &Value, name: &str) -> Result<Self> { Ok(items(v, name)?.into_iter().collect()) } }
    impl<T: Take + Ord> Take for BTreeSet<T> { fn take(v: &Value, name: &str) -> Result<Self> { Ok(items(v, name)?.into_iter().collect()) } }
    impl<T: Take, const N: usize> Take for [T; N] {
        fn take(v: &Value, name: &str) -> Result<Self> {
            let l: Vec<T> = items(v, name)?;
            let n = l.len();
            l.try_into().map_err(|_| Error(format!("{name} must have {N} items, not {n}")))
        }
    }
    impl<T: Take> Take for HashMap<String, T> { fn take(v: &Value, name: &str) -> Result<Self> { Ok(fields(v, name)?.into_iter().collect()) } }
    impl<T: Take> Take for BTreeMap<String, T> { fn take(v: &Value, name: &str) -> Result<Self> { Ok(fields(v, name)?.into_iter().collect()) } }

    // --- to Kravo ---

    pub trait Give { fn give(&self, o: &mut String) -> Result<()>; }

    pub fn quote(t: &str, o: &mut String) {
        o.push('"');
        for c in t.chars() {
            match c {
                '"' => o.push_str("\\\""),
                '\\' => o.push_str("\\\\"),
                c if (c as u32) < 32 => o.push_str(&format!("\\u{:04x}", c as u32)),
                c => o.push(c),
            }
        }
        o.push('"');
    }

    impl Give for () { fn give(&self, o: &mut String) -> Result<()> { o.push_str("null"); Ok(()) } }
    impl Give for bool { fn give(&self, o: &mut String) -> Result<()> { o.push_str(if *self { "true" } else { "false" }); Ok(()) } }
    impl Give for str { fn give(&self, o: &mut String) -> Result<()> { quote(self, o); Ok(()) } }
    impl Give for String { fn give(&self, o: &mut String) -> Result<()> { quote(self, o); Ok(()) } }
    impl Give for char { fn give(&self, o: &mut String) -> Result<()> { quote(self.encode_utf8(&mut [0; 4]), o); Ok(()) } }
    impl<T: Give + ?Sized> Give for &T { fn give(&self, o: &mut String) -> Result<()> { (**self).give(o) } }
    impl<T: Give + ?Sized> Give for Box<T> { fn give(&self, o: &mut String) -> Result<()> { (**self).give(o) } }
    impl<T: Give> Give for Option<T> {
        fn give(&self, o: &mut String) -> Result<()> { match self { Some(x) => x.give(o), None => ().give(o) } }
    }
    fn list<'a, T: Give + 'a>(all: impl Iterator<Item = &'a T>, o: &mut String) -> Result<()> {
        o.push('[');
        for (i, x) in all.enumerate() { if i > 0 { o.push(','); } x.give(o)?; }
        o.push(']');
        Ok(())
    }
    impl<T: Give> Give for [T] { fn give(&self, o: &mut String) -> Result<()> { list(self.iter(), o) } }
    impl<T: Give, const N: usize> Give for [T; N] { fn give(&self, o: &mut String) -> Result<()> { list(self.iter(), o) } }
    impl<T: Give> Give for Vec<T> { fn give(&self, o: &mut String) -> Result<()> { list(self.iter(), o) } }
    impl<T: Give> Give for VecDeque<T> { fn give(&self, o: &mut String) -> Result<()> { list(self.iter(), o) } }
    impl<T: Give> Give for HashSet<T> { fn give(&self, o: &mut String) -> Result<()> { list(self.iter(), o) } }
    impl<T: Give> Give for BTreeSet<T> { fn give(&self, o: &mut String) -> Result<()> { list(self.iter(), o) } }
    fn map<'a, K: Display + 'a, T: Give + 'a>(all: impl Iterator<Item = (&'a K, &'a T)>, o: &mut String) -> Result<()> {
        o.push('{');
        for (i, (k, x)) in all.enumerate() { if i > 0 { o.push(','); } quote(&k.to_string(), o); o.push(':'); x.give(o)?; }
        o.push('}');
        Ok(())
    }
    // A HashMap has no order of its own: sorted, so that every run gives the same.
    impl<K: Display + Ord, T: Give> Give for HashMap<K, T> {
        fn give(&self, o: &mut String) -> Result<()> {
            let mut all: Vec<_> = self.iter().collect();
            all.sort_by(|a, b| a.0.cmp(b.0));
            map(all.into_iter(), o)
        }
    }
    impl<K: Display, T: Give> Give for BTreeMap<K, T> { fn give(&self, o: &mut String) -> Result<()> { map(self.iter(), o) } }
    macro_rules! tuple { ($($t:ident $i:tt)*) => {
        impl<$($t: Give),*> Give for ($($t,)*) {
            fn give(&self, o: &mut String) -> Result<()> { o.push('['); $( if $i > 0 { o.push(','); } self.$i.give(o)?; )* o.push(']'); Ok(()) }
        }
        impl<$($t: Take),*> Take for ($($t,)*) {
            fn take(v: &Value, name: &str) -> Result<Self> {
                let n = [$($i),*].len();
                match v {
                    Value::List(l) if l.len() == n => Ok(($($t::take(&l[$i], &format!("{name}[{}]", $i))?,)*)),
                    _ => wrong(name, &format!("a list of {n}"), v),
                }
            }
        }
    } }
    tuple!(A 0);
    tuple!(A 0 B 1);
    tuple!(A 0 B 1 C 2);
    tuple!(A 0 B 1 C 2 D 3);
    tuple!(A 0 B 1 C 2 D 3 E 4);

    // --- things that stay here ---

    thread_local! { static HELD: RefCell<Vec<Option<Box<dyn Any>>>> = const { RefCell::new(Vec::new()) }; }

    pub trait Keep { const NAME: &'static str; }

    fn keep<T: Keep + 'static>(x: T, o: &mut String) {
        let n = HELD.with(|h| { h.borrow_mut().push(Some(Box::new(x))); h.borrow().len() });
        o.push_str(&format!("{{\"__held__\":{n},\"type\":"));
        quote(T::NAME, o);
        o.push('}');
    }

    fn out_of_held<T: 'static>(v: &Value, name: &str, kind: &str) -> Result<(usize, Box<T>)> {
        let (Some(Value::Int(n)), Some(Value::Text(t))) = (v.get("__held__"), v.get("type")) else {
            return wrong(name, "something this file gave before", v);
        };
        if t != kind { return Err(Error(format!("{name} must be a {kind}, not a {t}"))); }
        let n = *n as usize - 1;
        let Some(x) = HELD.with(|h| h.borrow_mut().get_mut(n).and_then(|x| x.take())) else {
            return Err(Error(format!("{name} was given away before, to a function that keeps it")));
        };
        x.downcast().map(|x| (n, x)).map_err(|_| Error(format!("{name} must be a {kind}")))
    }

    pub fn take_held<T: 'static>(v: &Value, name: &str, kind: &str) -> Result<T> { out_of_held(v, name, kind).map(|x| *x.1) }

    // Lent for one call.
    pub struct Lent<T: 'static>(usize, Option<Box<T>>);
    pub fn borrow<T: 'static>(v: &Value, name: &str, kind: &str) -> Result<Lent<T>> { out_of_held(v, name, kind).map(|x| Lent(x.0, Some(x.1))) }
    impl<T> Deref for Lent<T> { type Target = T; fn deref(&self) -> &T { self.1.as_ref().unwrap() } }
    impl<T> DerefMut for Lent<T> { fn deref_mut(&mut self) -> &mut T { self.1.as_mut().unwrap() } }
    impl<T: 'static> Drop for Lent<T> {
        fn drop(&mut self) { let x = self.1.take(); HELD.with(|h| h.borrow_mut()[self.0] = x.map(|x| x as Box<dyn Any>)); }
    }

    // What a function gives back: a copy where there is a way to write it, else it is kept.
    pub struct Out<T>(pub Cell<Option<T>>);
    pub trait ByValue { fn out(&self, o: &mut String) -> Result<()>; }
    impl<T: Give> ByValue for &&Out<T> { fn out(&self, o: &mut String) -> Result<()> { self.0.take().unwrap().give(o) } }
    pub trait ByMany { fn out(&self, o: &mut String) -> Result<()>; }
    impl<T: Keep + 'static> ByMany for &Out<Option<T>> {
        fn out(&self, o: &mut String) -> Result<()> { match self.0.take().unwrap() { Some(x) => { keep(x, o); Ok(()) } None => ().give(o) } }
    }
    impl<T: Keep + 'static> ByMany for &Out<Vec<T>> {
        fn out(&self, o: &mut String) -> Result<()> {
            o.push('[');
            for (i, x) in self.0.take().unwrap().into_iter().enumerate() { if i > 0 { o.push(','); } keep(x, o); }
            o.push(']');
            Ok(())
        }
    }
    pub trait ByKeep { fn out(&self, o: &mut String) -> Result<()>; }
    impl<T: Keep + 'static> ByKeep for Out<T> { fn out(&self, o: &mut String) -> Result<()> { keep(self.0.take().unwrap(), o); Ok(()) } }

    // The text of an error: as it wants to be shown, else as the debugger shows it.
    pub struct Why<T>(pub T);
    pub trait ByDisplay { fn why(&self) -> String; }
    impl<T: Display> ByDisplay for &Why<T> { fn why(&self) -> String { self.0.to_string() } }
    pub trait ByDebug { fn why(&self) -> String; }
    impl<T: Debug> ByDebug for Why<T> { fn why(&self) -> String { format!("{:?}", self.0) } }

    // --- the worker ---

    thread_local! { static PLACE: RefCell<String> = const { RefCell::new(String::new()) }; }

    pub fn serve(functions: &[(&str, fn(&[Value], &mut String) -> Result<()>, usize)]) {
        let mut asked = BufReader::with_capacity(1 << 16, unsafe { std::fs::File::from_raw_fd(3) });
        let mut answers = unsafe { std::fs::File::from_raw_fd(4) };
        let mut line = String::new();
        if asked.read_line(&mut line).unwrap_or(0) == 0 { return; }
        let file = line.trim_end().to_string();
        let shown = file.clone();
        set_hook(Box::new(move |info| {
            let place = info.location().map(|l| {
                let name = l.file().rsplit('/').next().unwrap_or("");
                if name == shown { format!("{name}:{}", l.line()) } else { format!("{}:{}", l.file(), l.line()) }
            });
            PLACE.with(|p| *p.borrow_mut() = place.unwrap_or_else(|| shown.clone()));
        }));
        loop {
            line.clear();
            match asked.read_line(&mut line) { Ok(n) if n > 0 => {} _ => return }
            let mut out = String::from("[");
            let done = catch_unwind(AssertUnwindSafe(|| {
                let Value::List(question) = (Reader { text: line.as_bytes(), at: 0 }).read() else { return Ok(()) };
                let Value::Text(name) = &question[0] else { return Ok(()) };
                let Some(f) = functions.iter().find(|f| f.0 == name) else { return Err(Error(format!("there is no function '{name}'"))) };
                if question.len() - 1 != f.2 { return Err(Error(format!("{name} needs {} arguments, not {}", f.2, question.len() - 1))); }
                f.1(&question[1..], &mut out)
            }));
            let failed = match done {
                Ok(Ok(())) => None,
                Ok(Err(e)) => Some((e.0, file.clone())),
                Err(p) => {
                    let why = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|t| t.to_string()));
                    Some((why.unwrap_or_else(|| "it panicked".to_string()), PLACE.with(|p| p.borrow().clone())))
                }
            };
            match failed {
                None => out.push_str("]\n"),
                Some((why, at)) => {
                    out = String::from("{\"err\":");
                    quote(&why, &mut out);
                    out.push_str(",\"at\":");
                    quote(&at, &mut out);
                    out.push_str("}\n");
                }
            }
            let _ = std::io::stdout().flush();
            if answers.write_all(out.as_bytes()).is_err() { return; }
        }
    }
}
