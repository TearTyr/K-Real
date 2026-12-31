// pub fn not_me(a: i64) -> i64 { a }
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};

static COUNTER: AtomicI64 = AtomicI64::new(0);

pub struct Person { pub name: String, pub age: i64, pub tags: Vec<String> }

pub fn add(a: i64, b: i64) -> i64 { a + b }
pub fn half(x: f64) -> f64 { x / 2.0 }
pub fn greet(name: &str) -> String { format!("Hello, {name}!") }
pub fn total(numbers: &[f64]) -> f64 { numbers.iter().sum() }
pub fn double_all(numbers: Vec<i64>) -> Vec<i64> { numbers.iter().map(|n| 2 * n).collect() }
pub fn describe(p: &Person) -> String { format!("{} is {}", p.name, p.age) }
pub fn person(name: String, age: i64) -> Person {
    Person { name, age, tags: vec!["a".to_string(), "b".to_string()] }
}
pub fn is_even(n: i32) -> bool { n % 2 == 0 }
pub fn nothing() {}
pub fn say(text: &str) { println!("{text}"); }
pub fn count() -> i64 { COUNTER.fetch_add(1, Ordering::SeqCst) + 1 }
pub fn fail(text: String) { panic!("{text}") }
pub fn try_it(n: i64) -> Result<i64, String> { if n < 0 { Err(format!("{n} is below 0")) } else { Ok(n) } }
pub fn crash() { std::process::abort() }
pub fn find(list: &Vec<i64>, x: i64) -> Option<usize> { list.iter().position(|y| *y == x) }
pub fn lengths(words: Vec<String>) -> HashMap<String, usize> {
    words.into_iter().map(|w| (w.clone(), w.len())).collect()
}
pub fn generic<T>(x: T) -> T { x }
fn hidden<'a>(a: &'a str, _c: char) -> &'a str { a }
pub fn first<'a>(a: &'a str) -> &'a str { hidden(a, '"') }
