#include "check.h"
typedef struct {
    int64_t x, speed, hits;
} Particle;
static void step(Particle *p, int64_t limit) {
    p->x = add(p->x, p->speed);
    if (p->x > limit) {
        p->x = sub(p->x, limit);
        p->hits = add(p->hits, 1);
    }
}
int64_t solve(int64_t rounds) {
    enum { COUNT = 500 };
    Particle *group = need(malloc(COUNT * sizeof *group));
    for (int64_t i = 0; i < COUNT; i++) group[i] = (Particle){i, i % 13 + 1, 0};
    for (int64_t r = 0; r < rounds; r++)
        for (int64_t i = 0; i < COUNT; i++) step(&group[i], 1000);
    int64_t total = 0;
    for (int64_t i = 0; i < COUNT; i++) total = add(total, add(group[i].x, group[i].hits));
    free(group);
    return total;
}
PROGRAM(400)
