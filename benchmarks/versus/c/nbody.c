#include "check.h"
typedef struct {
    double x, y, vx, vy, mass;
} Body;
int64_t solve(int64_t steps) {
    static const Body start[] = {
        {0.0, 0.0, 0.0, 0.0, 100.0}, {1.0, 0.5, -0.2, 0.4, 1.5}, {-1.2, 0.3, 0.1, -0.3, 2.0}};
    int64_t n = 3;
    Body *bodies = need(malloc(sizeof start));
    memcpy(bodies, start, sizeof start);
    double dt = 0.01, energy = 0.0;
    for (int64_t s = 0; s < steps; s++) {
        for (int64_t i = 0; i < n; i++) {
            for (int64_t j = i + 1; j < n; j++) {
                Body *bi = &bodies[in_bounds(i, n)], *bj = &bodies[in_bounds(j, n)];
                double dx = bi->x - bj->x, dy = bi->y - bj->y;
                double dsq = dx * dx + dy * dy + 0.01;
                double mag = dt / (dsq * sqrt(dsq));
                bi->vx -= dx * bj->mass * mag;
                bi->vy -= dy * bj->mass * mag;
                bj->vx += dx * bi->mass * mag;
                bj->vy += dy * bi->mass * mag;
            }
        }
        for (int64_t i = 0; i < n; i++) {
            bodies[i].x += dt * bodies[i].vx;
            bodies[i].y += dt * bodies[i].vy;
        }
    }
    for (int64_t i = 0; i < n; i++)
        energy += bodies[i].x + bodies[i].y + bodies[i].vx + bodies[i].vy;
    free(bodies);
    return (int64_t)floor(energy * 1000000.0);
}
PROGRAM(15000)
