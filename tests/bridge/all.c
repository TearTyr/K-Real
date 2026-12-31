// int not_me(int a) { return a; }
/* int nor_me(int a) { return a; } */
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define SQUARE(x) \
  ((x) * (x))

typedef struct { const char *name; int age; } Person;
struct Box { double value; };

static int counter = 0;
static int hidden(int a) { return a; }

long long add(long long a, long long b) { return a + b; }
double half(double x) { return x / 2; }

char *greet(const char *name) {
    char *out = malloc(strlen(name) + 9);
    sprintf(out, "Hello, %s!", name);
    return out;
}

double total(const double *numbers, int count) {
    double sum = 0;
    for (int i = 0; i < count; i++) sum += numbers[i];
    return sum;
}

void double_all(int64_t *numbers, size_t n) {
    for (size_t i = 0; i < n; i++) numbers[i] *= 2;
}

const char *describe(Person p) {
    static char out[100];
    snprintf(out, sizeof out, "%s is %d", p.name, p.age);
    return out;
}

Person person(const char *name, int age) {
    Person p = {name, age};
    return p;
}

bool is_even(int n) { return n % 2 == 0; }
void nothing(void) {}
void say(const char *text) { printf("%s\n", text); }
int count(void) { return ++counter + hidden(0); }
void crash(void) { *(volatile int *)0 = 1; }

struct Box *box(double value) {
    struct Box *b = malloc(sizeof *b);
    b->value = value;
    return b;
}
double unbox(struct Box *b) { return b->value; }
uint8_t small(uint8_t x) { return x; }
uint64_t big(void) { return UINT64_MAX; }
double nan_(void) { return NAN; }
