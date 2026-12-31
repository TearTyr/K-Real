// Helpers for the C versions. K-Real and Blood stop on integer overflow and on an index outside
// a list, so these programs check the same things: plain C would skip work the others must do.
// Not checked here: call depth (K-Real checks it) and use after free.
#include <inttypes.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static inline int64_t add(int64_t a, int64_t b) {
    int64_t r;
    if (__builtin_add_overflow(a, b, &r)) __builtin_trap();
    return r;
}
static inline int64_t sub(int64_t a, int64_t b) {
    int64_t r;
    if (__builtin_sub_overflow(a, b, &r)) __builtin_trap();
    return r;
}
static inline int64_t mul(int64_t a, int64_t b) {
    int64_t r;
    if (__builtin_mul_overflow(a, b, &r)) __builtin_trap();
    return r;
}
static inline size_t in_bounds(int64_t i, int64_t len) {
    if ((uint64_t)i >= (uint64_t)len) __builtin_trap();
    return (size_t)i;
}
static inline void *need(void *p) {
    if (!p) __builtin_trap();
    return p;
}

// A growable list of integers.
typedef struct {
    int64_t *data, len, cap;
} List;
#define AT(list, i) ((list).data[in_bounds((i), (list).len)])
static inline void push(List *l, int64_t v) {
    if (l->len == l->cap) {
        l->cap = l->cap ? l->cap * 2 : 8;
        l->data = need(realloc(l->data, (size_t)l->cap * sizeof *l->data));
    }
    l->data[l->len++] = v;
}

int64_t solve(int64_t n);

// Runs solve() with the first argument, or `small` when there is none.
#define PROGRAM(small)                                          \
    int main(int argc, char **argv) {                           \
        int64_t n = argc > 1 ? strtoll(argv[1], NULL, 10) : small; \
        printf("%" PRId64 "\n", solve(n));                      \
        return 0;                                               \
    }
