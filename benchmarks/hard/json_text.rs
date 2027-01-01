use std::collections::BTreeMap;

fn written(n: i64) -> String {
    let (mut parts, mut seed) = (Vec::new(), 42i64);
    for i in 0..n {
        seed = (seed * 3877 + 29573) % 139968;
        let a = seed % 1000;
        let half = if a % 2 == 0 { format!("-{}", a) } else { format!("{}.5", a) };
        parts.push(format!(
            "{{\"id\": {}, \"name\": \"user {}\", \"old\": {}, \"scores\": [{}, {}, null], \"at\": {{\"x\": {}, \"y\": {{}}}}}}",
            i, seed, a % 3 == 0, a, half, a
        ));
    }
    format!("[{}]", parts.join(",\n "))
}

enum Value { None, Bool(bool), Number(f64), Text(String), List(Vec<Value>), Map(BTreeMap<String, Value>) }

struct Reader<'a> { text: &'a str, bytes: &'a [u8], at: usize }

impl Reader<'_> {
    fn skip(&mut self) -> u8 {
        while self.bytes[self.at] <= 32 { self.at += 1; }
        self.bytes[self.at]
    }

    fn string(&mut self) -> String {
        self.at += 1;
        let start = self.at;
        while self.bytes[self.at] != 34 { self.at += 1; }
        self.at += 1;
        self.text[start..self.at - 1].to_string()
    }

    fn word(&mut self, letters: usize, result: Value) -> Value {
        self.at += letters;
        result
    }

    fn number(&mut self) -> Value {
        let start = self.at;
        while matches!(self.bytes[self.at], 45 | 46 | 48..=57) { self.at += 1; }
        Value::Number(self.text[start..self.at].parse().unwrap())
    }

    fn value(&mut self) -> Value {
        match self.skip() {
            34 => Value::Text(self.string()),
            91 => self.list(),
            123 => self.map(),
            116 => self.word(4, Value::Bool(true)),
            102 => self.word(5, Value::Bool(false)),
            110 => self.word(4, Value::None),
            _ => self.number(),
        }
    }

    fn list(&mut self) -> Value {
        let mut out = Vec::new();
        self.at += 1;
        if self.skip() == 93 {
            self.at += 1;
            return Value::List(out);
        }
        loop {
            out.push(self.value());
            let b = self.skip();
            self.at += 1;
            if b == 93 { return Value::List(out); }
        }
    }

    fn map(&mut self) -> Value {
        let mut out = BTreeMap::new();
        self.at += 1;
        if self.skip() == 125 {
            self.at += 1;
            return Value::Map(out);
        }
        loop {
            self.skip();
            let name = self.string();
            self.skip();
            self.at += 1;
            let v = self.value();
            out.insert(name, v);
            let b = self.skip();
            self.at += 1;
            if b == 125 { return Value::Map(out); }
        }
    }
}

fn total(v: &Value) -> f64 {
    match v {
        Value::None => 1.0,
        Value::Bool(b) => if *b { 2.0 } else { 3.0 },
        Value::Number(n) => *n,
        Value::Text(t) => t.len() as f64,
        Value::List(xs) => 1.0 + xs.iter().map(total).sum::<f64>(),
        Value::Map(m) => 1.0 + m.iter().map(|(name, x)| name.len() as f64 + total(x)).sum::<f64>(),
    }
}

fn main() {
    let all = written(std::env::args().nth(1).map_or(100, |a| a.parse().unwrap())) + "\n";
    let found = Reader { text: &all, bytes: all.as_bytes(), at: 0 }.value();
    let many = if let Value::List(xs) = &found { xs.len() } else { 0 };
    println!("{} {} {}", all.len(), many, (total(&found) * 2.0).floor());
}
