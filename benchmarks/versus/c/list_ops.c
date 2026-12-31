#include "check.h"
static int by_value(const void *a, const void *b) {
    int64_t x = *(const int64_t *)a, y = *(const int64_t *)b;
    return (x > y) - (x < y);
}
int64_t solve(int64_t n) {
    List items = {0};
    int64_t seed = 7, total = 0;
    for (int64_t k = 0; k < n; k++) {
        seed = add(mul(seed, 1103515245), 12345) % 2147483648;
        push(&items, seed % 100000);
    }
    for (int64_t i = 0; i < items.len; i++) AT(items, i) = add(AT(items, i), 1);
    qsort(items.data, (size_t)items.len, sizeof *items.data, by_value);
    for (int64_t i = 0; i < items.len; i++) total = add(total, items.data[i]);
    while (items.len > 0) total = add(total, items.data[--items.len] % 3);
    free(items.data);
    return total;
}
PROGRAM(100000)
