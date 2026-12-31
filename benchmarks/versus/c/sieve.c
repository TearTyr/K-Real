#include "check.h"
int64_t solve(int64_t limit) {
    bool *flags = need(malloc((size_t)limit));
    memset(flags, true, (size_t)limit);
    flags[in_bounds(0, limit)] = false;
    flags[in_bounds(1, limit)] = false;
    int64_t count = 0, p = 2;
    while (p < limit) {
        if (flags[in_bounds(p, limit)]) {
            count = add(count, 1);
            int64_t m = mul(p, p);
            while (m < limit) {
                flags[in_bounds(m, limit)] = false;
                m = add(m, p);
            }
        }
        p = add(p, 1);
    }
    free(flags);
    return count;
}
PROGRAM(50000)
