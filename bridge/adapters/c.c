// The part of a worker for a C file that is the same for every file (see
// bridge/bridge.kv). It is a unit of its own, so that its names and headers do not
// meet those of the file. c.h tells the calls what is here.
#include <errno.h>
#include <setjmp.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

enum { KV_NONE, KV_BOOL, KV_INT, KV_FLOAT, KV_TEXT, KV_LIST, KV_MAP };
static const char *const kv_kinds[] = {"none", "a bool", "an int", "a float", "a text", "a list", "a map"};

typedef struct kv_val {
    int kind;
    long long i;           // bool, int
    double d;              // float
    char *s;               // text
    size_t n;              // bytes of a text, items of a list or map
    struct kv_val *items;  // of a list; of a map: key, value, key, value
} kv_val;

// --- memory for one call ---

typedef struct kv_block { struct kv_block *next; size_t used, size; } kv_block;
static kv_block *kv_blocks;
static jmp_buf kv_back;
static char kv_why[600];
static const char *kv_file;

void kv_wrong(const char *name, const char *wanted, const kv_val *v);
void *kv_held(const kv_val *v, const char *name, const char *type);
void *kv_items(const kv_val *v, const char *name, size_t *n, size_t size, void (*load)(void *, const kv_val *, const char *));
void kv_store_items(const void *from, size_t n, size_t size, void (*store)(const void *));
char *kv_text(const kv_val *v, const char *name);
static char kv_letter(const kv_val *v, const char *name);
void kv_puts(const char *t);
void kv_put_text(const char *t);
static void kv_put_int(long long i);
static void kv_put_uint(unsigned long long i);
static void kv_put_float(double d);
static void kv_put_letters(const char *t, size_t n);

void kv_fail(const char *text) {
    snprintf(kv_why, sizeof kv_why, "%s", text);
    longjmp(kv_back, 1);
}

static void *kv_room(size_t n) {
    n = (n + 15) & ~(size_t)15;
    if (!kv_blocks || kv_blocks->size - kv_blocks->used < n) {
        size_t size = n > 65536 ? n : 65536;
        kv_block *b = malloc(sizeof(kv_block) + 16 + size);
        if (!b) kv_fail("not enough memory");
        b->next = kv_blocks;
        b->used = 0;
        b->size = size;
        kv_blocks = b;
    }
    char *p = (char *)kv_blocks + ((sizeof(kv_block) + 15) & ~(size_t)15) + kv_blocks->used;
    kv_blocks->used += n;
    return p;
}

static void kv_forget(void) {
    while (kv_blocks && (kv_blocks->next || kv_blocks->size > 1048576)) {
        kv_block *b = kv_blocks;
        kv_blocks = b->next;
        free(b);
    }
    if (kv_blocks) kv_blocks->used = 0;
}

// --- reading JSON ---

static const char *kv_at;

static unsigned kv_hex(void) {
    unsigned code = 0;
    for (int i = 0; i < 4; i++) {
        char c = *kv_at++;
        code = code * 16 + (c <= '9' ? c - '0' : (c | 32) - 'a' + 10);
    }
    return code;
}

static kv_val kv_read_text(void) {
    const char *from = ++kv_at;
    while (*kv_at != '"') kv_at += *kv_at == '\\' ? 2 : 1;
    char *out = kv_room(kv_at - from + 1), *to = out;
    const char *stop = kv_at;
    kv_at = from;
    while (kv_at < stop) {
        char c = *kv_at++;
        if (c != '\\') {
            *to++ = c;
            continue;
        }
        c = *kv_at++;
        if (c == 'u') {
            unsigned code = kv_hex();
            if (code >= 0xD800 && code < 0xDC00) {
                kv_at += 2;
                code = 0x10000 + ((code - 0xD800) << 10) + kv_hex() - 0xDC00;
            }
            if (code < 0x80) *to++ = code;
            else if (code < 0x800) { *to++ = 0xC0 | code >> 6; *to++ = 0x80 | (code & 63); }
            else if (code < 0x10000) { *to++ = 0xE0 | code >> 12; *to++ = 0x80 | (code >> 6 & 63); *to++ = 0x80 | (code & 63); }
            else { *to++ = 0xF0 | code >> 18; *to++ = 0x80 | (code >> 12 & 63); *to++ = 0x80 | (code >> 6 & 63); *to++ = 0x80 | (code & 63); }
        } else {
            *to++ = c == 'n' ? '\n' : c == 't' ? '\t' : c == 'r' ? '\r' : c == 'b' ? '\b' : c == 'f' ? '\f' : c;
        }
    }
    *to = 0;
    kv_at = stop + 1;
    return (kv_val){.kind = KV_TEXT, .s = out, .n = to - out};
}

static kv_val kv_read(void) {
    char c = *kv_at;
    if (c == '"') return kv_read_text();
    if (c == '[' || c == '{') {
        char stop = c == '[' ? ']' : '}';
        size_t n = 0, size = 8;
        kv_val *items = kv_room(size * sizeof *items);
        kv_at++;
        while (*kv_at != stop) {
            if (*kv_at == ',' || *kv_at == ':') kv_at++;
            if (n == size) {
                kv_val *more = kv_room(2 * size * sizeof *items);
                memcpy(more, items, n * sizeof *items);
                items = more;
                size *= 2;
            }
            items[n++] = kv_read();
        }
        kv_at++;
        if (stop == '}') return (kv_val){.kind = KV_MAP, .items = items, .n = n / 2};
        return (kv_val){.kind = KV_LIST, .items = items, .n = n};
    }
    if (c == 't') { kv_at += 4; return (kv_val){.kind = KV_BOOL, .i = 1}; }
    if (c == 'f') { kv_at += 5; return (kv_val){.kind = KV_BOOL}; }
    if (c == 'n') { kv_at += 4; return (kv_val){.kind = KV_NONE}; }
    const char *p = kv_at + (c == '-');
    while (*p >= '0' && *p <= '9') p++;
    char *end;
    if (*p == '.' || *p == 'e' || *p == 'E') {
        double d = strtod(kv_at, &end);
        kv_at = end;
        return (kv_val){.kind = KV_FLOAT, .d = d};
    }
    long long i = strtoll(kv_at, &end, 10);
    kv_at = end;
    return (kv_val){.kind = KV_INT, .i = i};
}

// --- arguments ---

void kv_wrong(const char *name, const char *wanted, const kv_val *v) {
    char text[300];
    snprintf(text, sizeof text, "%s must be %s, not %s", name, wanted, kv_kinds[v->kind]);
    kv_fail(text);
}

static long long kv_whole(const kv_val *v, const char *name) {
    if (v->kind == KV_FLOAT && v->d >= -9e18 && v->d <= 9e18 && (double)(long long)v->d == v->d) return (long long)v->d;
    if (v->kind != KV_INT) kv_wrong(name, "an int", v);
    return v->i;
}

static void kv_small(const char *name, long long i, const char *type) {
    char text[300];
    snprintf(text, sizeof text, "%s is %lld, which does not fit into %s", name, i, type);
    kv_fail(text);
}

static double kv_real(const kv_val *v, const char *name) {
    if (v->kind == KV_FLOAT) return v->d;
    if (v->kind != KV_INT) kv_wrong(name, "a number", v);
    double d = (double)v->i;
    if (d >= 9223372036854775807.0 || (long long)d != v->i) kv_fail("a whole number is too large to be a float");
    return d;
}

// For each kind of number: read one, read a list of them, write one, write a list.
#define KV_KIND(id, T, READ, WRITE)                                                        \
    void kv_load_##id(void *to, const kv_val *v, const char *name) { READ }                 \
    void kv_store_##id(const void *from) { T x = *(T const *)from; WRITE; }                 \
    void *kv_items_##id(const kv_val *v, const char *name, size_t *n) {                     \
        return kv_items(v, name, n, sizeof(T), kv_load_##id);                               \
    }                                                                                       \
    void kv_store_items_##id(const void *from, size_t n) {                                  \
        kv_store_items(from, n, sizeof(T), kv_store_##id);                                  \
    }

// The items of a list, one after the other. What this file gave before goes back as it is.
void *kv_items(const kv_val *v, const char *name, size_t *n, size_t size, void (*load)(void *, const kv_val *, const char *)) {
    *n = 0;
    if (v->kind == KV_NONE) return NULL;
    if (v->kind == KV_MAP && v->n && !strcmp(v->items[0].s, "__held__")) return kv_held(v, name, NULL);
    if (v->kind != KV_LIST) kv_wrong(name, "a list", v);
    char *out = kv_room(v->n * size + 1);
    char who[200];
    for (size_t i = 0; i < v->n; i++) {
        snprintf(who, sizeof who, "%s[%zu]", name, i);
        load(out + i * size, &v->items[i], who);
    }
    *n = v->n;
    return out;
}

void kv_store_items(const void *from, size_t n, size_t size, void (*store)(const void *)) {
    kv_puts("[");
    for (size_t i = 0; i < n; i++) {
        if (i) kv_puts(",");
        store((const char *)from + i * size);
    }
    kv_puts("]");
}

#define KV_WHOLE(id, T)                                                                     \
    KV_KIND(id, T, long long i = kv_whole(v, name); if ((long long)(T)i != i || ((T)-1 > 0 && i < 0)) kv_small(name, i, #T); *(T *)to = (T)i;, \
            if ((T)-1 > 0) kv_put_uint((unsigned long long)x); else kv_put_int((long long)x))
#define KV_REAL(id, T) KV_KIND(id, T, *(T *)to = (T)kv_real(v, name);, kv_put_float((double)x))

KV_WHOLE(schar, signed char)
KV_WHOLE(uchar, unsigned char)
KV_WHOLE(short, short)
KV_WHOLE(ushort, unsigned short)
KV_WHOLE(int, int)
KV_WHOLE(uint, unsigned)
KV_WHOLE(long, long)
KV_WHOLE(ulong, unsigned long)
KV_WHOLE(llong, long long)
KV_WHOLE(ullong, unsigned long long)
KV_REAL(float, float)
KV_REAL(double, double)
KV_REAL(ldouble, long double)
KV_KIND(bool, _Bool, if (v->kind != KV_BOOL) kv_wrong(name, "a bool", v); *(_Bool *)to = v->i != 0;, kv_puts(x ? "true" : "false"))
KV_KIND(char, char, *(char *)to = kv_letter(v, name);, kv_put_letters(&x, 1))
KV_KIND(text, const char *, *(const char **)to = kv_text(v, name);, kv_put_text(x))

void kv_load_unknown(void *to, const kv_val *v, const char *name) {
    (void)to; (void)v;
    char text[300];
    snprintf(text, sizeof text, "%s has a type that Kravo has nothing for", name);
    kv_fail(text);
}
void kv_store_unknown(const void *from) { (void)from; kv_fail("it gives back a type that Kravo has nothing for"); }
void *kv_items_unknown(const kv_val *v, const char *name, size_t *n) {
    *n = 0;
    return kv_held(v, name, NULL);
}
void kv_store_items_unknown(const void *from, size_t n) { (void)from; (void)n; kv_puts("null"); }

char *kv_text(const kv_val *v, const char *name) {
    if (v->kind == KV_NONE) return NULL;
    if (v->kind == KV_MAP && v->n && !strcmp(v->items[0].s, "__held__")) return kv_held(v, name, NULL);
    if (v->kind != KV_TEXT) kv_wrong(name, "a text", v);
    if (memchr(v->s, 0, v->n)) kv_fail("a text with a 0 character in it cannot be given to C");
    return v->s;
}

static char kv_letter(const kv_val *v, const char *name) {
    if (v->kind == KV_INT) {
        if (v->i < -128 || v->i > 255) kv_small(name, v->i, "char");
        return (char)v->i;
    }
    if (v->kind != KV_TEXT || v->n != 1) kv_wrong(name, "one letter", v);
    return v->s[0];
}

const kv_val *kv_field(const kv_val *v, const char *key, const char *name) {
    if (v->kind != KV_MAP) kv_wrong(name, "a map", v);
    for (size_t i = 0; i < v->n; i++)
        if (!strcmp(v->items[2 * i].s, key)) return &v->items[2 * i + 1];
    char text[300];
    snprintf(text, sizeof text, "%s has no '%s'", name, key);
    kv_fail(text);
    return NULL;
}

int kv_is_held(const kv_val *v) { return v->kind == KV_NONE || (v->kind == KV_MAP && v->n && !strcmp(v->items[0].s, "__held__")); }

// Something that lives here: Kravo only has its address and type. NULL as a type takes any.
void *kv_held(const kv_val *v, const char *name, const char *type) {
    if (v->kind == KV_NONE) return NULL;
    if (v->kind != KV_MAP || !v->n || strcmp(v->items[0].s, "__held__")) kv_wrong(name, "something this file gave before", v);
    const kv_val *t = kv_field(v, "type", name);
    if (type && strcmp(t->s, type) && strcmp(type, "void*")) {
        char text[300];
        snprintf(text, sizeof text, "%s must be a %s, not a %s", name, type, t->s);
        kv_fail(text);
    }
    return (void *)(intptr_t)kv_field(v, "__held__", name)->i;
}

// A text into an array of characters.
void kv_load_letters(char *to, size_t size, const kv_val *v, const char *name) {
    if (v->kind != KV_TEXT) kv_wrong(name, "a text", v);
    if (v->n >= size) {
        char text[300];
        snprintf(text, sizeof text, "%s has %zu bytes, but there is room for %zu", name, v->n, size - 1);
        kv_fail(text);
    }
    memset(to, 0, size);
    memcpy(to, v->s, v->n);
}
void kv_store_letters(const char *from, size_t size) {
    const char *stop = memchr(from, 0, size);
    kv_put_letters(from, stop ? (size_t)(stop - from) : size);
}

// A list into an array of fixed size.
void kv_load_array(void *to, const void *from, size_t have, size_t want, size_t size, const char *name) {
    if (have != want) {
        char text[300];
        snprintf(text, sizeof text, "%s must have %zu items, not %zu", name, want, have);
        kv_fail(text);
    }
    memcpy(to, from, want * size);
}

void kv_same(size_t a, size_t b, const char *one, const char *two) {
    if (a == b) return;
    char text[300];
    snprintf(text, sizeof text, "%s and %s must have the same number of items, not %zu and %zu", one, two, a, b);
    kv_fail(text);
}

// --- writing JSON ---

static char *kv_out;
static size_t kv_used, kv_size;

static void kv_put(const char *p, size_t n) {
    if (kv_used + n > kv_size) {
        size_t size = 2 * (kv_used + n) + 4096;
        char *more = realloc(kv_out, size);
        if (!more) kv_fail("not enough memory");
        kv_out = more;
        kv_size = size;
    }
    memcpy(kv_out + kv_used, p, n);
    kv_used += n;
}

void kv_puts(const char *t) { kv_put(t, strlen(t)); }

static void kv_put_int(long long i) {
    char t[32];
    kv_put(t, snprintf(t, sizeof t, "%lld", i));
}

static void kv_put_uint(unsigned long long i) {
    if (i > 9223372036854775807ull) {
        char text[100];
        snprintf(text, sizeof text, "%llu is too large for Kravo", i);
        kv_fail(text);
    }
    kv_put_int((long long)i);
}

static void kv_put_float(double d) {
    char t[40];
    if (d - d != 0) kv_fail(d != d ? "nan cannot be sent to Kravo" : "infinity cannot be sent to Kravo");
    snprintf(t, sizeof t, "%.15g", d);
    if (strtod(t, NULL) != d) snprintf(t, sizeof t, "%.17g", d);
    if (!strpbrk(t, ".e")) strcat(t, ".0");
    kv_puts(t);
}

static void kv_put_letters(const char *t, size_t n) {
    kv_put("\"", 1);
    size_t from = 0;
    for (size_t i = 0; i < n; i++) {
        unsigned char c = t[i];
        if (c >= 32 && c != '"' && c != '\\') continue;
        char code[8];
        kv_put(t + from, i - from);
        if (c == '"' || c == '\\') { code[0] = '\\'; code[1] = c; code[2] = 0; }
        else snprintf(code, sizeof code, "\\u%04x", c);
        kv_puts(code);
        from = i + 1;
    }
    kv_put(t + from, n - from);
    kv_put("\"", 1);
}

void kv_put_text(const char *t) {
    if (t) kv_put_letters(t, strlen(t));
    else kv_puts("null");
}

void kv_put_held(const void *p, const char *type) {
    if (!p) {
        kv_puts("null");
        return;
    }
    kv_puts("{\"__held__\":");
    kv_put_int((intptr_t)p);
    kv_puts(",\"type\":");
    kv_put_text(type);
    kv_put("}", 1);
}

// --- the worker ---

typedef struct { const char *name; void (*call)(const kv_val *args); size_t least, most; } kv_function;

static void kv_count(size_t n, size_t least, size_t most, const char *name) {
    if (n >= least && n <= most) return;
    char text[300];
    if (least == most) snprintf(text, sizeof text, "%s needs %zu arguments, not %zu", name, least, n);
    else snprintf(text, sizeof text, "%s needs %zu to %zu arguments, not %zu", name, least, most, n);
    kv_fail(text);
}

// Answers the question in kv_at.
static void kv_answer(const kv_function *functions) {
    kv_used = 0;
    if (setjmp(kv_back)) {
        kv_used = 0;
        kv_puts("{\"err\":");
        kv_put_text(kv_why);
        kv_puts(",\"at\":");
        kv_put_text(kv_file);
        kv_puts("}\n");
        return;
    }
    kv_val question = kv_read();
    const kv_function *f = functions;
    while (f->name && strcmp(f->name, question.items[0].s)) f++;
    if (!f->name) {
        snprintf(kv_why, sizeof kv_why, "there is no function '%s'", question.items[0].s);
        longjmp(kv_back, 1);
    }
    kv_count(question.n - 1, f->least, f->most, f->name);
    kv_puts("[");
    f->call(question.items + 1);
    kv_puts("]\n");
}

int kv_serve(const kv_function *functions) {
    size_t size = 1 << 16, used = 0, done = 0;
    char *line = malloc(size);
    int first = 1;
    while (line) {
        char *end = memchr(line + done, '\n', used - done);
        if (!end) {
            memmove(line, line + done, used - done);
            used -= done;
            done = 0;
        }
        while (!end) {
            if (used == size) {
                line = realloc(line, size *= 2);
                if (!line) return 1;
            }
            ssize_t n = read(3, line + used, size - used);
            if (n < 0 && errno == EINTR) continue;
            if (n <= 0) {
                fflush(NULL);
                return 0;
            }
            end = memchr(line + used, '\n', n);
            used += n;
        }
        *end = 0;
        if (first) {
            first = 0;
            char *name = malloc(end - (line + done) + 1);
            if (!name) return 1;
            strcpy(name, line + done);
            kv_file = name;
            done = end + 1 - line;
            continue;
        }
        kv_at = line + done;
        done = end + 1 - line;
        kv_answer(functions);
        fflush(stdout);
        for (size_t at = 0; at < kv_used;) {
            ssize_t n = write(4, kv_out + at, kv_used - at);
            if (n < 0 && errno != EINTR) return 0;
            if (n > 0) at += n;
        }
        kv_forget();
    }
    return 1;
}
