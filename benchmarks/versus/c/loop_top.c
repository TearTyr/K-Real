#include "check.h"
int64_t solve(int64_t n) {
    int64_t i = 0, acc = 0;
    while (i < n) {
        acc = add(acc, i % 7);
        i = add(i, 1);
    }
    return acc;
}
PROGRAM(500000)
