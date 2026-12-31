#include "check.h"
static int64_t run(int64_t n) {
    int64_t acc = 0;
    for (int64_t i = 0; i < n; i++) {
        if (i % 3 == 0) acc = add(acc, i);
        else acc = sub(acc, 1);
    }
    return acc;
}
// The size is how many times to run the million-step loop, as in the scaled K-Real program.
int64_t solve(int64_t rounds) {
    int64_t total = 0;
    for (int64_t r = 0; r < rounds; r++) total = add(total, run(1000000));
    return total;
}
PROGRAM(1)
