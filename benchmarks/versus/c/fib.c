#include "check.h"
static int64_t fib(int64_t n) {
    if (n < 2) return n;
    return add(fib(sub(n, 1)), fib(sub(n, 2)));
}
int64_t solve(int64_t n) { return fib(n); }
PROGRAM(28)
