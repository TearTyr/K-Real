//! One small stable sort shared by everything that sorts.
//!
//! The standard library compiles 5-20 KB of code for every element type and
//! comparator it sorts. Most of our lists are short and cold, so they share
//! `merge_sort` instead.

/// Runs up to this long are insertion sorted before merging.
const RUN: usize = 12;

/// Stable merge sort. `less(a, b)` is true when `a` belongs before `b`.
pub fn merge_sort<T: Copy>(items: &mut [T], mut less: impl FnMut(T, T) -> bool) {
    for run in items.chunks_mut(RUN) {
        for i in 1..run.len() {
            let item = run[i];
            let mut at = i;
            while at > 0 && less(item, run[at - 1]) {
                run[at] = run[at - 1];
                at -= 1;
            }
            run[at] = item;
        }
    }
    let n = items.len();
    let mut width = RUN;
    let mut left: Vec<T> = Vec::new();
    while width < n {
        for pair in items.chunks_mut(width * 2) {
            // A lone run, or two already in order, needs no work.
            if pair.len() <= width || !less(pair[width], pair[width - 1]) {
                continue;
            }
            left.clear();
            left.extend_from_slice(&pair[..width]);
            let (mut i, mut j, mut out) = (0, width, 0);
            while i < left.len() {
                if j < pair.len() && less(pair[j], left[i]) {
                    pair[out] = pair[j];
                    j += 1;
                } else {
                    pair[out] = left[i];
                    i += 1;
                }
                out += 1;
            }
        }
        width *= 2;
    }
}

/// Stable order of `0..len`. Not generic, so it is compiled once.
fn order(len: usize, less: &mut dyn FnMut(usize, usize) -> bool) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..len).collect();
    merge_sort(&mut idx, less);
    idx
}

/// Stable sort for short lists of any type.
pub fn sort_by<T>(items: &mut Vec<T>, mut less: impl FnMut(&T, &T) -> bool) {
    let idx = order(items.len(), &mut |a, b| less(&items[a], &items[b]));
    let mut slots: Vec<Option<T>> = items.drain(..).map(Some).collect();
    items.extend(idx.into_iter().filter_map(|i| slots[i].take()));
}

/// Sorts text in place.
pub fn sort_names(names: &mut Vec<String>) {
    sort_by(names, |a, b| a < b);
}
