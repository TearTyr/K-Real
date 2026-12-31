#include "check.h"
int64_t solve(int64_t n) {
    double total = 0.0;
    for (int64_t i = 1; i < n; i++) {
        double x = (double)i * 0.001;
        total += sqrt(x * x + 1.0) - x;
    }
    return (int64_t)floor(total * 1000.0);
}
PROGRAM(300000)
