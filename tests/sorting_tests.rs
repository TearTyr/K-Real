//! The shared merge sort must agree with the standard library's stable sort.

use kreal::sorting::{merge_sort, sort_by};

fn numbers(len: usize, spread: u64, seed: u64) -> Vec<(u64, usize)> {
    let mut x = seed;
    (0..len)
        .map(|i| {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            ((x >> 33) % spread, i)
        })
        .collect()
}

#[test]
fn merge_sort_matches_std_and_is_stable() {
    // Lengths around the 12-item run size and its doublings.
    for len in [0, 1, 2, 11, 12, 13, 24, 25, 36, 47, 48, 49, 100, 1000] {
        for spread in [1, 3, 1_000_000] {
            let mut got = numbers(len, spread, len as u64 + spread);
            let mut want = got.clone();
            merge_sort(&mut got, |a, b| a.0 < b.0);
            want.sort_by_key(|p| p.0);
            assert_eq!(got, want, "len {len}, spread {spread}");
        }
    }
}

#[test]
fn sort_by_moves_owned_items() {
    let mut got: Vec<String> = numbers(200, 50, 9)
        .into_iter()
        .map(|p| p.0.to_string())
        .collect();
    let mut want = got.clone();
    sort_by(&mut got, |a, b| a < b);
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn list_sort_orders_numbers_and_text() {
    let source = r#"
a = [1.0, 1, 0.0, -0.0, -2.5, 1, 1.0]
a.sort()
print a
b = [2.5, -1.5, 0.0, -100.25]
b.sort()
print b
c = ["pre-b", "pre-a", "pre-", "pre-aaaaaaaab", "pre-aaaaaaaa", "pre-é"]
c.sort()
print c
"#;
    let mut host = kreal::BufferHost::new();
    kreal::run_source(source, &mut host).expect("run");
    assert_eq!(
        host.output,
        "[-2.5, 0.0, -0.0, 1.0, 1, 1, 1.0]\n[-100.25, -1.5, 0.0, 2.5]\n\
         [\"pre-\", \"pre-a\", \"pre-aaaaaaaa\", \"pre-aaaaaaaab\", \"pre-b\", \"pre-é\"]\n"
    );
}
