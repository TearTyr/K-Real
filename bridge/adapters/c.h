// What the calls into a C file use of c.c. No headers: they could meet the file's own.
typedef struct kv_val kv_val;
typedef __SIZE_TYPE__ kv_size;
typedef struct { const char *name; void (*call)(const kv_val *); kv_size least, most; } kv_function;
struct kv_val { int kind; long long i; double d; char *s; kv_size n; kv_val *items; };
int kv_serve(const kv_function *);
void *kv_held(const kv_val *, const char *name, const char *type);
int kv_is_held(const kv_val *);
const kv_val *kv_field(const kv_val *, const char *key, const char *name);
void kv_puts(const char *);
void kv_put_text(const char *);
void kv_put_held(const void *, const char *type);
void kv_same(kv_size, kv_size, const char *, const char *);
char *kv_text(const kv_val *, const char *name);
void *kv_items(const kv_val *, const char *name, kv_size *n, kv_size size, void (*load)(void *, const kv_val *, const char *));
void kv_store_items(const void *, kv_size n, kv_size size, void (*store)(const void *));
void kv_load_letters(char *, kv_size, const kv_val *, const char *name);
void kv_store_letters(const char *, kv_size);
void kv_load_array(void *, const void *, kv_size have, kv_size want, kv_size size, const char *name);
#define KV_EACH(X) X(schar) X(uchar) X(short) X(ushort) X(int) X(uint) X(long) X(ulong) X(llong) X(ullong) \
    X(float) X(double) X(ldouble) X(bool) X(char) X(text) X(unknown)
#define KV_TELL(id) void kv_load_##id(void *, const kv_val *, const char *name); void kv_store_##id(const void *); \
    void *kv_items_##id(const kv_val *, const char *name, kv_size *n); void kv_store_items_##id(const void *, kv_size n);
KV_EACH(KV_TELL)
// The right one for the type that x points to; KV_MORE_* has the structs of the file.
#define KV_PICK(what, x) signed char: kv_##what##_schar, unsigned char: kv_##what##_uchar, short: kv_##what##_short, \
    unsigned short: kv_##what##_ushort, int: kv_##what##_int, unsigned: kv_##what##_uint, long: kv_##what##_long, \
    unsigned long: kv_##what##_ulong, long long: kv_##what##_llong, unsigned long long: kv_##what##_ullong, \
    float: kv_##what##_float, double: kv_##what##_double, long double: kv_##what##_ldouble, _Bool: kv_##what##_bool, \
    char: kv_##what##_char, char *: kv_##what##_text, const char *: kv_##what##_text, default: kv_##what##_unknown
#define KV_LOAD(x, v, name) _Generic((x), KV_MORE_LOAD KV_PICK(load, x))((void *)&(x), v, name)
#define KV_STORE(x) _Generic((x), KV_MORE_STORE KV_PICK(store, x))((const void *)&(x))
#define KV_ITEMS(p, v, name, n) _Generic(*(p), KV_MORE_ITEMS KV_PICK(items, x))(v, name, n)
#define KV_STORE_ITEMS(p, n) _Generic(*(p), KV_MORE_STORE_ITEMS KV_PICK(store_items, x))((const void *)(p), n)
