/* CM 0.2 runtime. Embedded into every generated C file by the CM compiler.
 * Requires a C11 compiler with __builtin_*_overflow (GCC or Clang). */
#include <errno.h>
#include <inttypes.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { const char *ptr; int64_t len; } CmStr;

#define CM_S(lit) ((CmStr){ (lit), (int64_t)(sizeof(lit) - 1) })

static _Noreturn void cm_panic(int line, int col, const char *msg) {
    fflush(stdout);
    fprintf(stderr, "panic: %s\n  at %s:%d:%d\n", msg, CM_FILE, line, col);
    exit(101);
}

static void *cm_alloc(size_t n) {
    /* CM 0.1 does not reclaim memory (DECISIONS.md D-002). */
    void *p = malloc(n ? n : 1);
    if (!p) { fflush(stdout); fputs("panic: out of memory\n", stderr); exit(101); }
    return p;
}

/* ---- integers ---- */

static int64_t cm_add(int64_t a, int64_t b, int l, int c) {
    int64_t r; if (__builtin_add_overflow(a, b, &r)) cm_panic(l, c, "integer overflow in `+`"); return r;
}
static int64_t cm_sub(int64_t a, int64_t b, int l, int c) {
    int64_t r; if (__builtin_sub_overflow(a, b, &r)) cm_panic(l, c, "integer overflow in `-`"); return r;
}
static int64_t cm_mul(int64_t a, int64_t b, int l, int c) {
    int64_t r; if (__builtin_mul_overflow(a, b, &r)) cm_panic(l, c, "integer overflow in `*`"); return r;
}
static int64_t cm_div(int64_t a, int64_t b, int l, int c) {
    if (b == 0) cm_panic(l, c, "division by zero");
    if (a == INT64_MIN && b == -1) cm_panic(l, c, "integer overflow in `/`");
    return a / b;
}
static int64_t cm_rem(int64_t a, int64_t b, int l, int c) {
    if (b == 0) cm_panic(l, c, "remainder by zero");
    if (a == INT64_MIN && b == -1) return 0;
    return a % b;
}
static int64_t cm_neg(int64_t a, int l, int c) {
    if (a == INT64_MIN) cm_panic(l, c, "integer overflow in `-`");
    return -a;
}
static int64_t cm_shl(int64_t a, int64_t b, int l, int c) {
    if (b < 0 || b > 63) cm_panic(l, c, "shift amount out of range 0..=63");
    return (int64_t)((uint64_t)a << b);
}
static int64_t cm_shr(int64_t a, int64_t b, int l, int c) {
    if (b < 0 || b > 63) cm_panic(l, c, "shift amount out of range 0..=63");
    return a < 0 ? ~(~a >> b) : a >> b;
}

/* ---- strings ---- */

static CmStr cm_concat(CmStr a, CmStr b) {
    char *p = cm_alloc((size_t)(a.len + b.len + 1));
    memcpy(p, a.ptr, (size_t)a.len);
    memcpy(p + a.len, b.ptr, (size_t)b.len);
    p[a.len + b.len] = 0;
    return (CmStr){ p, a.len + b.len };
}
static bool cm_str_eq(CmStr a, CmStr b) {
    return a.len == b.len && memcmp(a.ptr, b.ptr, (size_t)a.len) == 0;
}
static int cm_str_cmp(CmStr a, CmStr b) {
    int64_t n = a.len < b.len ? a.len : b.len;
    int r = memcmp(a.ptr, b.ptr, (size_t)n);
    if (r != 0) return r;
    return a.len < b.len ? -1 : (a.len > b.len ? 1 : 0);
}
static CmStr cm_str_from_buf(const char *buf) {
    size_t n = strlen(buf);
    char *p = cm_alloc(n + 1);
    memcpy(p, buf, n + 1);
    return (CmStr){ p, (int64_t)n };
}
static char *cm_cstr(CmStr s) {
    char *p = cm_alloc((size_t)s.len + 1);
    memcpy(p, s.ptr, (size_t)s.len);
    p[s.len] = 0;
    return p;
}

/* ---- formatting ---- */

static CmStr cm_fmt_int(int64_t v) {
    char buf[32];
    snprintf(buf, sizeof buf, "%" PRId64, v);
    return cm_str_from_buf(buf);
}
static CmStr cm_fmt_bool(bool v) { return v ? CM_S("true") : CM_S("false"); }

/* Shortest text that reads back as the same double; always has a `.` or exponent. */
static CmStr cm_fmt_float(double x) {
    char buf[64], out[400];
    if (isnan(x)) return CM_S("NaN");
    if (isinf(x)) return x > 0 ? CM_S("inf") : CM_S("-inf");
    if (x == 0) return signbit(x) ? CM_S("-0.0") : CM_S("0.0");
    int p;
    for (p = 1; p <= 17; p++) {
        snprintf(buf, sizeof buf, "%.*e", p - 1, x);
        if (strtod(buf, NULL) == x) break;
    }
    if (p > 17) p = 17;
    char *e = strchr(buf, 'e');
    int exp10 = e ? atoi(e + 1) : 0;
    if (exp10 >= -5 && exp10 < 17) {
        int decimals = p - 1 - exp10;
        if (decimals < 0) decimals = 0;
        snprintf(out, sizeof out, "%.*f", decimals, x);
        if (!strchr(out, '.')) strcat(out, ".0");
    } else {
        *e = 0; /* mantissa in buf */
        snprintf(out, sizeof out, "%se%d", buf, exp10);
    }
    return cm_str_from_buf(out);
}

/* ---- conversions ---- */

static int64_t cm_int_from_float(double x, int l, int c) {
    if (isnan(x) || x >= 9223372036854775808.0 || x < -9223372036854775808.0)
        cm_panic(l, c, "Float value out of range for `Int`");
    return (int64_t)x;
}
static void cm_bad_parse(CmStr s, const char *type, int l, int c) {
    char msg[200];
    int n = s.len > 60 ? 60 : (int)s.len;
    snprintf(msg, sizeof msg, "cannot convert \"%.*s%s\" to `%s`", n, s.ptr, s.len > 60 ? "..." : "", type);
    cm_panic(l, c, msg);
}
static int64_t cm_int_from_str(CmStr s, int l, int c) {
    char *z = cm_cstr(s), *end;
    errno = 0;
    long long v = strtoll(z, &end, 10);
    if (s.len == 0 || *end != 0 || errno == ERANGE || z[0] == ' ' || z[0] == '\t' || z[0] == '\n')
        cm_bad_parse(s, "Int", l, c);
    free(z);
    return (int64_t)v;
}
static double cm_float_from_str(CmStr s, int l, int c) {
    char *z = cm_cstr(s), *end;
    double v = strtod(z, &end);
    if (s.len == 0 || *end != 0 || z[0] == ' ' || z[0] == '\t' || z[0] == '\n')
        cm_bad_parse(s, "Float", l, c);
    free(z);
    return v;
}

static _Noreturn void cm_index_panic(int64_t i, int64_t len, int l, int c) {
    char msg[120];
    snprintf(msg, sizeof msg, "index %" PRId64 " is out of bounds for an array of length %" PRId64, i, len);
    cm_panic(l, c, msg);
}

/* ---- built-in functions ---- */

static void cm_print_str(CmStr s) { fwrite(s.ptr, 1, (size_t)s.len, stdout); fputc('\n', stdout); }
static void cm_print_int(int64_t v) { printf("%" PRId64 "\n", v); }
static void cm_print_float(double v) { cm_print_str(cm_fmt_float(v)); }
static void cm_print_bool(bool v) { puts(v ? "true" : "false"); }

static CmStr cm_input(CmStr prompt) {
    fwrite(prompt.ptr, 1, (size_t)prompt.len, stdout);
    fflush(stdout);
    size_t cap = 64, len = 0;
    char *buf = cm_alloc(cap);
    int ch;
    while ((ch = getchar()) != EOF && ch != '\n') {
        if (len + 1 >= cap) {
            char *nb = cm_alloc(cap * 2);
            memcpy(nb, buf, len);
            free(buf);
            buf = nb;
            cap *= 2;
        }
        buf[len++] = (char)ch;
    }
    if (len > 0 && buf[len - 1] == '\r') len--;
    buf[len] = 0;
    return (CmStr){ buf, (int64_t)len };
}

static _Noreturn void cm_exit(int64_t code) {
    fflush(stdout);
    exit((int)code);
}
