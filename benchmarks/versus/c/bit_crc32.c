#include "check.h"
int64_t solve(int64_t n) {
    List table = {0};
    for (int64_t k = 0; k < 256; k++) {
        int64_t c = k;
        for (int b = 0; b < 8; b++) c = (c & 1) == 1 ? (c >> 1) ^ 3988292384 : c >> 1;
        push(&table, c);
    }
    int64_t c = 4294967295;
    for (int64_t i = 0; i < n; i++) {
        int64_t idx = (c ^ (i % 256)) & 255;
        c = AT(table, idx) ^ (c >> 8);
    }
    free(table.data);
    return ~c & 4294967295;
}
PROGRAM(120000)
