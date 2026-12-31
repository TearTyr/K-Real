#include "check.h"
static void sort(List *items, int64_t lo, int64_t hi) {
    if (lo >= hi) return;
    int64_t pivot = AT(*items, hi), i = lo, j = lo, tmp;
    while (j < hi) {
        if (AT(*items, j) <= pivot) {
            tmp = AT(*items, i);
            AT(*items, i) = AT(*items, j);
            AT(*items, j) = tmp;
            i = add(i, 1);
        }
        j = add(j, 1);
    }
    tmp = AT(*items, i);
    AT(*items, i) = AT(*items, hi);
    AT(*items, hi) = tmp;
    sort(items, lo, sub(i, 1));
    sort(items, add(i, 1), hi);
}
int64_t solve(int64_t n) {
    List items = {0};
    int64_t seed = 42;
    for (int64_t k = 0; k < n; k++) {
        seed = add(mul(seed, 1103515245), 12345) % 2147483648;
        push(&items, seed % 100000);
    }
    sort(&items, 0, sub(items.len, 1));
    int64_t out = add(add(AT(items, 0), AT(items, n / 2)), AT(items, n - 1));
    free(items.data);
    return out;
}
PROGRAM(8000)
