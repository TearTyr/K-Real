// C has no map, so this has a small one: open addressing, FNV-1a, keys kept in insertion order.
#include "check.h"
typedef struct {
    char *key;
    uint64_t hash;
    int64_t value;
} Entry;
typedef struct {
    Entry *entries;
    int32_t *slots; // index into entries, or -1
    int64_t len, slot_count;
} Map;
static uint64_t hash_of(const char *s) {
    uint64_t h = 14695981039346656037u;
    for (; *s; s++) h = (h ^ (unsigned char)*s) * 1099511628211u;
    return h;
}
static int32_t *find(const Map *m, const char *key, uint64_t h) {
    for (uint64_t i = h & (uint64_t)(m->slot_count - 1);; i = (i + 1) & (uint64_t)(m->slot_count - 1)) {
        int32_t at = m->slots[i];
        if (at < 0 || (m->entries[at].hash == h && strcmp(m->entries[at].key, key) == 0))
            return &m->slots[i];
    }
}
static void resize(Map *m, int64_t slot_count) {
    m->slot_count = slot_count;
    m->slots = need(realloc(m->slots, (size_t)slot_count * sizeof *m->slots));
    memset(m->slots, 0xff, (size_t)slot_count * sizeof *m->slots);
    m->entries = need(realloc(m->entries, (size_t)slot_count / 2 * sizeof *m->entries));
    for (int64_t i = 0; i < m->len; i++)
        *find(m, m->entries[i].key, m->entries[i].hash) = (int32_t)i;
}
static bool has(const Map *m, const char *key) { return *find(m, key, hash_of(key)) >= 0; }
static int64_t get(const Map *m, const char *key, int64_t otherwise) {
    int32_t at = *find(m, key, hash_of(key));
    return at < 0 ? otherwise : m->entries[at].value;
}
static void set(Map *m, const char *key, int64_t value) {
    uint64_t h = hash_of(key);
    int32_t *slot = find(m, key, h);
    if (*slot < 0) {
        if (m->len == m->slot_count / 2) {
            resize(m, m->slot_count * 2);
            slot = find(m, key, h);
        }
        *slot = (int32_t)m->len;
        m->entries[m->len++] = (Entry){need(strdup(key)), h, 0};
    }
    m->entries[*slot].value = value;
}
int64_t solve(int64_t n) {
    Map counts = {0};
    resize(&counts, 16);
    for (int64_t i = 0; i < n; i++) {
        char key[24];
        snprintf(key, sizeof key, "k%" PRId64, i % 500);
        set(&counts, key, add(get(&counts, key, 0), 1));
    }
    int64_t total = 0;
    for (int64_t i = 0; i < counts.len; i++) {
        const char *key = counts.entries[i].key;
        if (has(&counts, key)) total = add(total, get(&counts, key, 0));
    }
    total = add(total, counts.len);
    for (int64_t i = 0; i < counts.len; i++) free(counts.entries[i].key);
    free(counts.entries);
    free(counts.slots);
    return total;
}
PROGRAM(200000)
