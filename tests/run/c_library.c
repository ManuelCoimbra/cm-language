/* The library of `c_library.cm`: what C libraries do with their callers. */
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* A type whose fields only this file knows. */
typedef struct Counter { int total; char *name; void (*on_change)(void *user, int total); void *user; } Counter;

int counter_open(const char *name, Counter **out) {
    if (!name) return 1;
    Counter *c = calloc(1, sizeof *c);
    c->name = malloc(strlen(name) + 1);
    strcpy(c->name, name);
    *out = c;
    return 0;
}
void counter_listen(Counter *c, void (*on_change)(void *, int), void *user) { c->on_change = on_change; c->user = user; }
void counter_add(Counter *c, int n) {
    c->total += n;
    if (c->on_change) c->on_change(c->user, c->total);
}
const char *counter_name(const Counter *c) { return c->name; }
const char *counter_error(int code) { return code ? "no name" : NULL; }
void counter_close(Counter *c) { free(c->name); free(c); }

/* Structs of every size that calling conventions treat differently. */
typedef struct { float x, y; } Vec2;
typedef struct { double x, y, z; } Vec3;
typedef struct { uint8_t r, g, b, a; } Color;
typedef struct { int64_t id; float weight; bool on; Color color; Vec2 *at; } Mixed;
typedef struct { int16_t a; } Tiny;

Vec2 vec2_add(Vec2 a, Vec2 b) { return (Vec2){ a.x + b.x, a.y + b.y }; }
Vec3 vec3_scale(Vec3 v, double by) { return (Vec3){ v.x * by, v.y * by, v.z * by }; }
Color color_invert(Color c) { return (Color){ 255 - c.r, 255 - c.g, 255 - c.b, c.a }; }
Mixed mixed_change(Mixed m, Tiny t) { m.id += t.a; m.weight /= 2; m.on = !m.on; m.color.g = 9; m.at->x = 42; return m; }
Tiny tiny_next(Tiny t) { t.a++; return t; }

/* More arguments than fit in registers, of every size. */
double all_kinds(int8_t a, uint8_t b, int16_t c, uint16_t d, int32_t e, uint32_t f, int64_t g, uint64_t h, float i, double j, bool k, const char *l) {
    return a + b + c + d + e + f + (double)g + (double)h + i + j + k + (double)strlen(l);
}
int8_t smallest(void) { return -128; }
uint8_t largest_byte(void) { return 255; }
uint64_t largest(void) { return UINT64_MAX; }
bool both(bool a, bool b) { return a && b; }

/* Arrays, and memory of the caller. */
int64_t sum(const int32_t *values, int64_t n) { int64_t t = 0; for (int64_t i = 0; i < n; i++) t += values[i]; return t; }
float longest(const Vec2 *values, int n) { float best = 0; for (int i = 0; i < n; i++) if (values[i].x > best) best = values[i].x; return best; }
void fill(uint8_t *to, int n) { for (int i = 0; i < n; i++) to[i] = (uint8_t)('a' + i % 26); }
char *made(int n) { char *p = malloc((size_t)n + 1); fill((uint8_t *)p, n); p[n] = 0; return p; }
const char *not_utf8(void) { return "caf\xe9!"; }

/* Functions of the caller. */
double fold(const double *values, int n, double (*f)(double, double)) { double r = 0; for (int i = 0; i < n; i++) r = f(r, values[i]); return r; }
Vec2 map_point(Vec2 v, Vec2 (*f)(Vec2)) { return f(v); }
void each_word(const char *text, bool (*f)(const char *word, int8_t n)) {
    char word[32];
    int8_t n = 0;
    while (*text) {
        size_t len = strcspn(text, " ");
        snprintf(word, sizeof word, "%.*s", (int)len, text);
        if (!f(word, n++)) return;
        text += len;
        while (*text == ' ') text++;
    }
}
