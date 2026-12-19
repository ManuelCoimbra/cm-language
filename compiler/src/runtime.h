/* CM runtime. Embedded into every generated C file by the CM compiler.
 * Requires a C11 compiler: GCC, Clang or MSVC.
 *
 * Memory (DECISIONS.md D-002, D-018): strings and array buffers are reference counted.
 * A string literal has no count (`rc == NULL`) and is never freed. */
#if defined(_MSC_VER) && !defined(_CRT_SECURE_NO_WARNINGS)
#define _CRT_SECURE_NO_WARNINGS
#endif
#define _DEFAULT_SOURCE /* glibc hides the POSIX names under -std=c11 otherwise */
#include <ctype.h>
#include <errno.h>
#include <inttypes.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#ifdef _WIN32
#include <direct.h>
#include <io.h>
#include <wchar.h>
#ifdef _MSC_VER
#pragma comment(lib, "shell32")
#if !defined(__clang__)
#include <intrin.h>
#endif
#endif
/* Declared here rather than through <windows.h>, which is large and defines many names. */
__declspec(dllimport) wchar_t *__stdcall GetCommandLineW(void);
__declspec(dllimport) wchar_t **__stdcall CommandLineToArgvW(const wchar_t *, int *);
__declspec(dllimport) int __stdcall MoveFileExW(const wchar_t *, const wchar_t *, unsigned long);
__declspec(dllimport) void __stdcall Sleep(unsigned long);
__declspec(dllimport) unsigned long __stdcall GetActiveProcessorCount(unsigned short);
#else
#include <dirent.h>
#include <time.h>
#include <unistd.h>
#endif

static void cm_f___sleep(int64_t ms) {
    if (ms <= 0) return;
#ifdef _WIN32
    for (; ms > 1000000000; ms -= 1000000000) Sleep(1000000000);
    Sleep((unsigned long)ms);
#else
    struct timespec t = { (time_t)(ms / 1000), (long)(ms % 1000) * 1000000 };
    while (nanosleep(&t, &t) != 0 && errno == EINTR) {}
#endif
}
static int64_t cm_f___cores(void) {
#ifdef _WIN32
    int64_t n = (int64_t)GetActiveProcessorCount(0xFFFF);
#else
    int64_t n = (int64_t)sysconf(_SC_NPROCESSORS_ONLN);
#endif
    return n > 0 ? n : 1;
}

/* ---- counts of references ----
 * Threads share the memory of their values: whoever wants to change a value that has other
 * references makes a copy first, so only the counts need care. They are atomic in a program that
 * uses threads (`CM_THREADS` is defined), and plain numbers in all others. What the runtime keeps
 * in variables of its own is kept for each thread (`CM_TLS`). */
#ifdef CM_THREADS
#if defined(_MSC_VER) && !defined(__clang__)
#define CM_TLS __declspec(thread)
static int64_t cm_inc(int64_t *n) { return _InterlockedIncrement64(n); }
static int64_t cm_dec(int64_t *n) { return _InterlockedDecrement64(n); }
static int64_t cm_count(int64_t *n) { return _InterlockedCompareExchange64(n, 0, 0); }
#else
#define CM_TLS _Thread_local
static int64_t cm_inc(int64_t *n) { return __atomic_add_fetch(n, 1, __ATOMIC_RELAXED); }
static int64_t cm_dec(int64_t *n) { return __atomic_sub_fetch(n, 1, __ATOMIC_ACQ_REL); }
static int64_t cm_count(int64_t *n) { return __atomic_load_n(n, __ATOMIC_ACQUIRE); }
#endif
static int64_t cm_ending = 0;
/* Only one thread ends the program; another one that wants to waits here for the end. */
static void cm_end(void) {
    if (cm_inc(&cm_ending) > 1) for (;;) cm_f___sleep(1000);
}
#ifdef _WIN32
#define cm_file_lock(f) _lock_file(f)
#define cm_file_unlock(f) _unlock_file(f)
#else
#define cm_file_lock(f) flockfile(f)
#define cm_file_unlock(f) funlockfile(f)
#endif
#else
#define CM_TLS
static int64_t cm_inc(int64_t *n) { return ++*n; }
static int64_t cm_dec(int64_t *n) { return --*n; }
static int64_t cm_count(int64_t *n) { return *n; }
static void cm_end(void) {}
#define cm_file_lock(f) ((void)0)
#define cm_file_unlock(f) ((void)0)
#endif

typedef struct { const char *ptr; int64_t len; int64_t *rc; } CmStr;

#define CM_S(lit) ((CmStr){ (lit), (int64_t)(sizeof(lit) - 1), NULL })

/* Number of elements of any array buffer pointer (NULL is the empty array). */
#define CM_ALEN(a) ((a) ? (a)->len : 0)

static int64_t cm_live = 0; /* allocations not yet freed, for CM_LEAK_CHECK */

/* `line` holds the file index in its top bits: line | (file << 24), indexing CM_FILES. */
static _Noreturn void cm_panic(int line, int col, const char *msg) {
    cm_end();
    fflush(stdout);
    fprintf(stderr, "panic: %s\n  at %s:%d:%d\n", msg, CM_FILES[line >> 24], line & 0xFFFFFF, col);
    exit(101);
}

static _Noreturn void cm_panic_str(int line, int col, CmStr msg) {
    cm_end();
    fflush(stdout);
    fputs("panic: ", stderr);
    fwrite(msg.ptr, 1, (size_t)msg.len, stderr);
    fprintf(stderr, "\n  at %s:%d:%d\n", CM_FILES[line >> 24], line & 0xFFFFFF, col);
    exit(101);
}

/* Where `unwrap` and the like were called: the prelude reports its panics there. */
static CM_TLS int cm_caller_line = 0, cm_caller_col = 0;
static void cm_called_at(int line, int col) { cm_caller_line = line; cm_caller_col = col; }

static void *cm_alloc(size_t n) {
    void *p = malloc(n ? n : 1);
    if (!p) { cm_end(); fflush(stdout); fputs("panic: out of memory\n", stderr); exit(101); }
    cm_inc(&cm_live);
    return p;
}

static void cm_free(void *p) {
    if (p) { cm_dec(&cm_live); free(p); }
}

/* Releases a box that nothing refers to any more. What it holds may release further boxes: a long
   list would nest one call per item, so past some depth they wait in a queue instead. */
typedef struct { void *p; void (*drop)(void *); } CmDrop;
static CM_TLS CmDrop *cm_drops = NULL;
static CM_TLS size_t cm_drops_len = 0, cm_drops_cap = 0;
static CM_TLS int cm_drop_depth = 0;
static void cm_box_drop(void *p, void (*drop)(void *)) {
    if (cm_drop_depth >= 100) {
        if (cm_drops_len == cm_drops_cap) {
            size_t cap = cm_drops_cap ? cm_drops_cap * 2 : 64;
            CmDrop *d = realloc(cm_drops, cap * sizeof *d);
            if (!d) { fputs("out of memory\n", stderr); exit(101); }
            cm_drops = d;
            cm_drops_cap = cap;
        }
        cm_drops[cm_drops_len].p = p;
        cm_drops[cm_drops_len++].drop = drop;
        return;
    }
    cm_drop_depth++;
    drop(p);
    while (cm_drop_depth == 1 && cm_drops_len > 0) {
        CmDrop d = cm_drops[--cm_drops_len];
        d.drop(d.p);
    }
    if (--cm_drop_depth == 0) {
        free(cm_drops);
        cm_drops = NULL;
        cm_drops_cap = 0;
    }
}
static void cm_leak_report(void) {
    const char *e = getenv("CM_LEAK_CHECK");
    if (e && *e) fprintf(stderr, "cm: live allocations at exit: %" PRId64 "\n", cm_live);
}

/* ---- integers ---- */

/* These give the result in `r`, and say whether it did not fit. */
#if defined(_MSC_VER) && !defined(__clang__)
static bool cm_add_over(int64_t a, int64_t b, int64_t *r) {
    *r = (int64_t)((uint64_t)a + (uint64_t)b);
    return ((a ^ *r) & (b ^ *r)) < 0;
}
static bool cm_sub_over(int64_t a, int64_t b, int64_t *r) {
    *r = (int64_t)((uint64_t)a - (uint64_t)b);
    return ((a ^ b) & (a ^ *r)) < 0;
}
static bool cm_mul_over(int64_t a, int64_t b, int64_t *r) {
    *r = (int64_t)((uint64_t)a * (uint64_t)b);
    return __mulh(a, b) != (*r >> 63);
}
#else
#define cm_add_over __builtin_add_overflow
#define cm_sub_over __builtin_sub_overflow
#define cm_mul_over __builtin_mul_overflow
#endif

static int64_t cm_add(int64_t a, int64_t b, int l, int c) {
    int64_t r; if (cm_add_over(a, b, &r)) cm_panic(l, c, "integer overflow in `+`"); return r;
}
static int64_t cm_sub(int64_t a, int64_t b, int l, int c) {
    int64_t r; if (cm_sub_over(a, b, &r)) cm_panic(l, c, "integer overflow in `-`"); return r;
}
static int64_t cm_mul(int64_t a, int64_t b, int l, int c) {
    int64_t r; if (cm_mul_over(a, b, &r)) cm_panic(l, c, "integer overflow in `*`"); return r;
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

static double cm_fdiv(double a, double b) { return a / b; }

/* ---- strings ---- */

/* A new string with room for `len` bytes (plus a terminating zero) and a count of 1. */
static CmStr cm_str_new(int64_t len, char **data) {
    int64_t *block = cm_alloc(sizeof(int64_t) + (size_t)len + 1);
    block[0] = 1;
    char *p = (char *)(block + 1);
    p[len] = 0;
    *data = p;
    return (CmStr){ p, len, block };
}
static CmStr cm_retain_String(CmStr s) {
    if (s.rc) cm_inc(s.rc);
    return s;
}
static void cm_release_String(CmStr s) {
    if (s.rc && cm_dec(s.rc) == 0) cm_free(s.rc);
}
static CmStr cm_concat(CmStr a, CmStr b) {
    char *p;
    CmStr r = cm_str_new(a.len + b.len, &p);
    memcpy(p, a.ptr, (size_t)a.len);
    memcpy(p + a.len, b.ptr, (size_t)b.len);
    return r;
}
static CmStr cm_concat_n(int64_t n, const CmStr *parts) {
    int64_t len = 0;
    for (int64_t i = 0; i < n; i++) len += parts[i].len;
    char *p;
    CmStr r = cm_str_new(len, &p);
    for (int64_t i = 0; i < n; i++) {
        memcpy(p, parts[i].ptr, (size_t)parts[i].len);
        p += parts[i].len;
    }
    return r;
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
static CmStr cm_str_from_buf(const char *buf, size_t n) {
    char *p;
    CmStr r = cm_str_new((int64_t)n, &p);
    memcpy(p, buf, n);
    return r;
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
    int n = snprintf(buf, sizeof buf, "%" PRId64, v);
    return cm_str_from_buf(buf, (size_t)n);
}
static CmStr cm_fmt_uint(uint64_t v) {
    char buf[32];
    int n = snprintf(buf, sizeof buf, "%" PRIu64, v);
    return cm_str_from_buf(buf, (size_t)n);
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
    return cm_str_from_buf(out, strlen(out));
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
/* Whole-text number parsing: false if `s` is not exactly one number. */
static bool cm_parse_int(CmStr s, int64_t *out) {
    char *z = cm_cstr(s), *end;
    errno = 0;
    long long v = strtoll(z, &end, 10);
    bool ok = s.len > 0 && end == z + s.len && errno != ERANGE && !isspace((unsigned char)z[0]);
    cm_free(z);
    *out = (int64_t)v;
    return ok;
}
static bool cm_parse_float(CmStr s, double *out) {
    char *z = cm_cstr(s), *end;
    *out = strtod(z, &end);
    bool ok = s.len > 0 && end == z + s.len && !isspace((unsigned char)z[0]);
    cm_free(z);
    return ok;
}
static int64_t cm_int_from_str(CmStr s, int l, int c) {
    int64_t v;
    if (!cm_parse_int(s, &v)) cm_bad_parse(s, "Int", l, c);
    return v;
}
static double cm_float_from_str(CmStr s, int l, int c) {
    double v;
    if (!cm_parse_float(s, &v)) cm_bad_parse(s, "Float", l, c);
    return v;
}

/* ---- integers of other sizes ----
 * The smaller ones are computed in 64 bits and then checked. `CM_SIZED` is defined for the programs
 * that use these types. */
#ifdef CM_SIZED
static void cm_n_overflow(const char *op, const char *type, int l, int c) {
    char msg[80];
    snprintf(msg, sizeof msg, "integer overflow in `%s` of `%s`", op, type);
    cm_panic(l, c, msg);
}
static void cm_n_unfit(CmStr v, const char *type, int l, int c) {
    char msg[120];
    snprintf(msg, sizeof msg, "%.*s does not fit in `%s`", (int)v.len, v.ptr, type);
    cm_panic(l, c, msg);
}
static void cm_n_bad_float(const char *type, int l, int c) {
    char msg[80];
    snprintf(msg, sizeof msg, "Float value out of range for `%s`", type);
    cm_panic(l, c, msg);
}
static void cm_n_bad_shift(int bits, int l, int c) {
    char msg[80];
    snprintf(msg, sizeof msg, "shift amount out of range 0..=%d", bits - 1);
    cm_panic(l, c, msg);
}
#define CM_WRAPPING(T, N) \
static T cm_n_wadd_##N(T a, T b) { return (T)((uint64_t)a + (uint64_t)b); } \
static T cm_n_wsub_##N(T a, T b) { return (T)((uint64_t)a - (uint64_t)b); } \
static T cm_n_wmul_##N(T a, T b) { return (T)((uint64_t)a * (uint64_t)b); }
#define CM_SMALL(T, N, BITS, MIN, MAX) \
static T cm_n_fit_##N(bool over, int64_t v, const char *op, int l, int c) { \
    if (over || v < (MIN) || v > (MAX)) cm_n_overflow(op, #N, l, c); \
    return (T)v; \
} \
static T cm_n_add_##N(T a, T b, int l, int c) { return cm_n_fit_##N(false, (int64_t)a + b, "+", l, c); } \
static T cm_n_sub_##N(T a, T b, int l, int c) { return cm_n_fit_##N(false, (int64_t)a - b, "-", l, c); } \
static T cm_n_mul_##N(T a, T b, int l, int c) { \
    int64_t r; \
    bool over = cm_mul_over((int64_t)a, (int64_t)b, &r); \
    return cm_n_fit_##N(over, r, "*", l, c); \
} \
static T cm_n_div_##N(T a, T b, int l, int c) { \
    if (b == 0) cm_panic(l, c, "division by zero"); \
    return cm_n_fit_##N(false, (int64_t)a / b, "/", l, c); \
} \
static T cm_n_rem_##N(T a, T b, int l, int c) { \
    if (b == 0) cm_panic(l, c, "remainder by zero"); \
    return (T)((int64_t)a % b); \
} \
static T cm_n_neg_##N(T a, int l, int c) { return cm_n_fit_##N(false, -(int64_t)a, "-", l, c); } \
static T cm_n_shl_##N(T a, int64_t b, int l, int c) { \
    if (b < 0 || b >= BITS) cm_n_bad_shift(BITS, l, c); \
    return (T)((uint64_t)a << b); \
} \
static T cm_n_shr_##N(T a, int64_t b, int l, int c) { \
    if (b < 0 || b >= BITS) cm_n_bad_shift(BITS, l, c); \
    int64_t v = (int64_t)a; \
    return (T)(v < 0 ? ~(~v >> b) : v >> b); \
} \
static T cm_n_of_int_##N(int64_t v, int l, int c) { \
    if (v < (MIN) || v > (MAX)) cm_n_unfit(cm_fmt_int(v), #N, l, c); \
    return (T)v; \
} \
static T cm_n_of_uint_##N(uint64_t v, int l, int c) { \
    if (v > (uint64_t)(MAX)) cm_n_unfit(cm_fmt_uint(v), #N, l, c); \
    return (T)v; \
} \
static T cm_n_of_float_##N(double v, int l, int c) { \
    if (!(v > (double)(MIN) - 1 && v < (double)(MAX) + 1)) cm_n_bad_float(#N, l, c); \
    return (T)v; \
} \
static T cm_n_of_str_##N(CmStr s, int l, int c) { \
    int64_t v; \
    if (!cm_parse_int(s, &v)) cm_bad_parse(s, #N, l, c); \
    return cm_n_of_int_##N(v, l, c); \
} \
CM_WRAPPING(T, N)
CM_SMALL(int8_t, Int8, 8, INT8_MIN, INT8_MAX)
CM_SMALL(int16_t, Int16, 16, INT16_MIN, INT16_MAX)
CM_SMALL(int32_t, Int32, 32, INT32_MIN, INT32_MAX)
CM_SMALL(uint8_t, UInt8, 8, 0, UINT8_MAX)
CM_SMALL(uint16_t, UInt16, 16, 0, UINT16_MAX)
CM_SMALL(uint32_t, UInt32, 32, 0, (int64_t)UINT32_MAX)
CM_WRAPPING(uint64_t, UInt64)
CM_WRAPPING(int64_t, Int)
static uint64_t cm_n_add_UInt64(uint64_t a, uint64_t b, int l, int c) {
    if (a + b < a) cm_n_overflow("+", "UInt64", l, c);
    return a + b;
}
static uint64_t cm_n_sub_UInt64(uint64_t a, uint64_t b, int l, int c) {
    if (a < b) cm_n_overflow("-", "UInt64", l, c);
    return a - b;
}
static uint64_t cm_n_mul_UInt64(uint64_t a, uint64_t b, int l, int c) {
    if (a && b > UINT64_MAX / a) cm_n_overflow("*", "UInt64", l, c);
    return a * b;
}
static uint64_t cm_n_div_UInt64(uint64_t a, uint64_t b, int l, int c) {
    if (b == 0) cm_panic(l, c, "division by zero");
    return a / b;
}
static uint64_t cm_n_rem_UInt64(uint64_t a, uint64_t b, int l, int c) {
    if (b == 0) cm_panic(l, c, "remainder by zero");
    return a % b;
}
static uint64_t cm_n_shl_UInt64(uint64_t a, int64_t b, int l, int c) {
    if (b < 0 || b > 63) cm_n_bad_shift(64, l, c);
    return a << b;
}
static uint64_t cm_n_shr_UInt64(uint64_t a, int64_t b, int l, int c) {
    if (b < 0 || b > 63) cm_n_bad_shift(64, l, c);
    return a >> b;
}
static uint64_t cm_n_of_int_UInt64(int64_t v, int l, int c) {
    if (v < 0) cm_n_unfit(cm_fmt_int(v), "UInt64", l, c);
    return (uint64_t)v;
}
static int64_t cm_n_of_uint_Int(uint64_t v, int l, int c) {
    if (v > INT64_MAX) cm_n_unfit(cm_fmt_uint(v), "Int", l, c);
    return (int64_t)v;
}
static uint64_t cm_n_of_float_UInt64(double v, int l, int c) {
    if (!(v > -1.0 && v < 18446744073709551616.0)) cm_n_bad_float("UInt64", l, c);
    return (uint64_t)v;
}
static uint64_t cm_n_of_str_UInt64(CmStr s, int l, int c) {
    char *z = cm_cstr(s), *end;
    errno = 0;
    unsigned long long v = strtoull(z, &end, 10);
    bool ok = s.len > 0 && end == z + s.len && errno != ERANGE && isdigit((unsigned char)z[z[0] == '+']);
    cm_free(z);
    if (!ok) cm_bad_parse(s, "UInt64", l, c);
    return v;
}
#endif

/* ---- function values ----
 * A function value is its code and an environment holding copies of the variables a closure
 * uses. A plain function has no environment (NULL). `code` is cast to its real type to call it;
 * that type takes the environment first. */

typedef struct CmEnv { int64_t rc; void (*drop)(struct CmEnv *); } CmEnv;
typedef void (*CmCode)(void);
typedef struct { CmCode code; CmEnv *env; } CmFn;

static CmFn cm_retain_Fn(CmFn f) {
    if (f.env) cm_inc(&f.env->rc);
    return f;
}
static void cm_free_env(void *p) {
    CmEnv *e = p;
    e->drop(e);
    cm_free(e);
}
static void cm_release_Fn(CmFn f) {
    if (f.env && cm_dec(&f.env->rc) == 0) cm_box_drop(f.env, cm_free_env);
}

/* ---- values of a trait's type ----
 * A counted box: the table of functions for the type of the value, then the value itself. The table
 * of each trait starts with a `CmVt`, and its methods follow. */

typedef struct CmObj CmObj;
typedef CmObj *CmDyn;
typedef struct { void (*drop)(void *); CmDyn (*copy)(CmDyn); } CmVt;
struct CmObj { int64_t rc; const CmVt *vt; };

static CmDyn cm_retain_Dyn(CmDyn o) { cm_inc(&o->rc); return o; }
static void cm_release_Dyn(CmDyn o) {
    if (cm_dec(&o->rc) == 0) cm_box_drop(o, o->vt->drop);
}
/* Before a method changes the value: nobody else may see the change. */
static void cm_unique_Dyn(CmDyn *p) {
    if (cm_count(&(*p)->rc) == 1) return;
    CmDyn n = (*p)->vt->copy(*p);
    cm_release_Dyn(*p);
    *p = n;
}

/* ---- hashing, for Map keys: never negative ---- */

static int64_t cm_hash_int(int64_t v) {
    uint64_t x = (uint64_t)v * UINT64_C(0x9E3779B97F4A7C15);
    x ^= x >> 32;
    return (int64_t)(x & INT64_MAX);
}
static int64_t cm_hash_str(CmStr s) {
    uint64_t h = UINT64_C(0xCBF29CE484222325);
    for (int64_t i = 0; i < s.len; i++) h = (h ^ (unsigned char)s.ptr[i]) * UINT64_C(0x100000001B3);
    return cm_hash_int((int64_t)h);
}

/* How deep the hash of a value has gone. What is deeper than this is left out: equal values leave out
   the same parts, so their hashes stay equal. */
static CM_TLS int cm_hash_level = 0;
static bool cm_hash_in(void) { return cm_hash_level++ < 500; }
static int64_t cm_hash_out(int64_t h) { cm_hash_level--; return h; }

static int64_t cm_hash_mix(int64_t h, int64_t x) { return cm_hash_int((int64_t)((uint64_t)h * 31 + (uint64_t)x)); }

/* ---- comparing whole values ---- */

/* Compares two parts of values that may hold further ones, like the rest of a list: 0 when they are
   equal. Past some depth a comparison waits in `cm_later` and counts as equal for now. The outermost
   call then does those that wait, in the order that plain recursion would have had, until one
   differs. An entry without a function is a result found after the entries above it were put off. */
typedef int (*CmDeepFn)(const void *, const void *);
typedef struct { const void *a, *b; CmDeepFn fn; int result; } CmLater;
static CM_TLS CmLater *cm_later = NULL;
static CM_TLS size_t cm_later_len = 0, cm_later_cap = 0;
static CM_TLS int cm_deep_level = 0;
static void cm_put_off(const void *a, const void *b, CmDeepFn fn, int result) {
    if (cm_later_len == cm_later_cap) {
        size_t cap = cm_later_cap ? cm_later_cap * 2 : 64;
        CmLater *n = realloc(cm_later, cap * sizeof *n);
        if (!n) { fputs("out of memory\n", stderr); exit(101); }
        cm_later = n;
        cm_later_cap = cap;
    }
    cm_later[cm_later_len++] = (CmLater){ a, b, fn, result };
}
static int cm_deep(const void *a, const void *b, CmDeepFn fn) {
    if (cm_deep_level >= 100) { cm_put_off(a, b, fn, 0); return 0; }
    cm_deep_level++;
    int r = fn(a, b);
    if (cm_deep_level > 1 || cm_later_len == 0) { cm_deep_level--; return r; }
    size_t from = 0;
    for (;;) {
        /* What the last comparison put off comes before its result; the last entry is done first. */
        if (r) cm_put_off(NULL, NULL, NULL, r);
        for (size_t i = from, j = cm_later_len; i + 1 < j; i++) {
            CmLater t = cm_later[i];
            cm_later[i] = cm_later[--j];
            cm_later[j] = t;
        }
        r = 0;
        if (cm_later_len == 0) break;
        CmLater t = cm_later[--cm_later_len];
        if (!t.fn) { r = t.result; break; }
        from = cm_later_len;
        r = t.fn(t.a, t.b);
    }
    free(cm_later);
    cm_later = NULL;
    cm_later_len = cm_later_cap = 0;
    cm_deep_level--;
    return r;
}

static int cm_sign(int v) { return (v > 0) - (v < 0); }
/* 2 when either is NaN: neither less, equal nor greater. */
static int cm_cmp_float(double a, double b) { return a < b ? -1 : a > b ? 1 : a == b ? 0 : 2; }

static _Noreturn void cm_index_panic(int64_t i, int64_t len, int l, int c) {
    char msg[120];
    snprintf(msg, sizeof msg, "index %" PRId64 " is out of bounds for an array of length %" PRId64, i, len);
    cm_panic(l, c, msg);
}

/* ---- built-in functions ---- */

static void cm_print_str(CmStr s) {
    cm_file_lock(stdout);
    fwrite(s.ptr, 1, (size_t)s.len, stdout);
    fputc('\n', stdout);
    cm_file_unlock(stdout);
}
static void cm_print_int(int64_t v) { printf("%" PRId64 "\n", v); }
static void cm_print_uint(uint64_t v) { printf("%" PRIu64 "\n", v); }
static void cm_print_float(double v) { CmStr s = cm_fmt_float(v); cm_print_str(s); cm_release_String(s); }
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
            cm_free(buf);
            buf = nb;
            cap *= 2;
        }
        buf[len++] = (char)ch;
    }
    if (len > 0 && buf[len - 1] == '\r') len--;
    CmStr r = cm_str_from_buf(buf, len);
    cm_free(buf);
    return r;
}

/* ---- used by the prelude (see `intrinsics` in check.rs) ----
 * The prelude checks that positions are in range before it calls these. */

/* A part of a string shares its bytes: no copy. */
static CmStr cm_f___str_slice(CmStr s, int64_t from, int64_t to) {
    CmStr r = { s.ptr + from, to - from, s.rc };
    return cm_retain_String(r);
}
/* Whether `i` is where a UTF-8 character starts, or the end. */
static bool cm_f___str_boundary(CmStr s, int64_t i) {
    return i == s.len || (i >= 0 && i < s.len && ((unsigned char)s.ptr[i] & 0xC0) != 0x80);
}
static int64_t cm_f___str_find(CmStr s, CmStr sub, int64_t from) {
    if (sub.len == 0) return from <= s.len ? from : -1;
    for (int64_t i = from; i + sub.len <= s.len; i++) {
        const char *p = memchr(s.ptr + i, sub.ptr[0], (size_t)(s.len - sub.len - i + 1));
        if (!p) return -1;
        i = p - s.ptr;
        if (memcmp(p, sub.ptr, (size_t)sub.len) == 0) return i;
    }
    return -1;
}
static int64_t cm_f___str_byte(CmStr s, int64_t i) { return (unsigned char)s.ptr[i]; }
/* Bytes in the character at `i`; 1 for a byte that does not start a whole character. */
static int64_t cm_f___str_char_len(CmStr s, int64_t i) {
    unsigned char b = (unsigned char)s.ptr[i];
    int64_t n = b < 0xC0 ? 1 : b < 0xE0 ? 2 : b < 0xF0 ? 3 : 4;
    if (i + n > s.len) return 1;
    for (int64_t k = 1; k < n; k++) if (((unsigned char)s.ptr[i + k] & 0xC0) != 0x80) return 1;
    return n;
}
static CmStr cm_f___str_upper(CmStr s) {
    char *p;
    CmStr r = cm_str_new(s.len, &p);
    for (int64_t i = 0; i < s.len; i++) p[i] = s.ptr[i] >= 'a' && s.ptr[i] <= 'z' ? (char)(s.ptr[i] - 32) : s.ptr[i];
    return r;
}
static CmStr cm_f___str_lower(CmStr s) {
    char *p;
    CmStr r = cm_str_new(s.len, &p);
    for (int64_t i = 0; i < s.len; i++) p[i] = s.ptr[i] >= 'A' && s.ptr[i] <= 'Z' ? (char)(s.ptr[i] + 32) : s.ptr[i];
    return r;
}
static bool cm_f___str_is_int(CmStr s) { int64_t v; return cm_parse_int(s, &v); }
static bool cm_f___str_is_float(CmStr s) { double v; return cm_parse_float(s, &v); }

static bool cm_valid_utf8(const unsigned char *p, int64_t len) {
    for (int64_t i = 0; i < len;) {
        unsigned char b = p[i];
        int n;
        uint32_t c, min;
        if (b < 0x80) { i++; continue; }
        if (b >= 0xC2 && b < 0xE0) { n = 1; c = b & 0x1F; min = 0x80; }
        else if (b >= 0xE0 && b < 0xF0) { n = 2; c = b & 0x0F; min = 0x800; }
        else if (b >= 0xF0 && b < 0xF5) { n = 3; c = b & 0x07; min = 0x10000; }
        else return false;
        if (i + n >= len) return false;
        for (int k = 1; k <= n; k++) {
            if ((p[i + k] & 0xC0) != 0x80) return false;
            c = c << 6 | (p[i + k] & 0x3F);
        }
        if (c < min || c > 0x10FFFF || (c >= 0xD800 && c < 0xE000)) return false;
        i += n + 1;
    }
    return true;
}

static bool cm_f___str_valid(CmStr s) { return cm_valid_utf8((const unsigned char *)s.ptr, s.len); }

/* A path as the system takes it: UTF-16 on Windows, where the plain functions would read the
 * bytes in the system code page. NULL with `errno` set if it cannot be a path. */
#ifdef _WIN32
typedef wchar_t CmPathChar;
#else
typedef char CmPathChar;
#endif
static CmPathChar *cm_path(CmStr path) {
    if (path.len == 0 || memchr(path.ptr, 0, (size_t)path.len)) { errno = ENOENT; return NULL; }
#ifdef _WIN32
    if (!cm_f___str_valid(path)) { errno = ENOENT; return NULL; }
    wchar_t *w = cm_alloc(((size_t)path.len + 1) * sizeof(wchar_t));
    int64_t n = 0;
    for (int64_t i = 0; i < path.len;) {
        int64_t k = cm_f___str_char_len(path, i);
        unsigned char b = (unsigned char)path.ptr[i];
        uint32_t c = k == 1 ? b : b & (0xFFu >> (k + 1));
        for (int64_t j = 1; j < k; j++) c = c << 6 | ((unsigned char)path.ptr[i + j] & 0x3F);
        if (c >= 0x10000) {
            w[n++] = (wchar_t)(0xD7C0 + (c >> 10));
            w[n++] = (wchar_t)(0xDC00 | (c & 0x3FF));
        } else w[n++] = (wchar_t)c;
        i += k;
    }
    w[n] = 0;
    return w;
#else
    return cm_cstr(path);
#endif
}

/* Frees `p` and keeps `errno`, which says why the operation before failed. */
static void cm_path_free(CmPathChar *p) { int e = errno; cm_free(p); errno = e; }

static FILE *cm_open(CmStr path, const char *mode) {
    CmPathChar *p = cm_path(path);
    if (!p) return NULL;
#ifdef _WIN32
    wchar_t wmode[4] = { 0 };
    for (int i = 0; mode[i]; i++) wmode[i] = (wchar_t)mode[i];
    FILE *f = _wfopen(p, wmode);
#else
    FILE *f = fopen(p, mode);
#endif
    cm_path_free(p);
    return f;
}

static bool cm_f___io_separator(int64_t byte) {
#ifdef _WIN32
    if (byte == 92) return true; /* a backslash */
#endif
    return byte == '/';
}

/* 0: nothing there; 1: a file; 2: a folder. */
static int cm_path_kind(CmStr path) {
    /* Windows does not find `folder/`, with the separator at the end. */
    while (path.len > 1 && cm_f___io_separator(path.ptr[path.len - 1]) && path.ptr[path.len - 2] != ':') path.len--;
    CmPathChar *p = cm_path(path);
    if (!p) return 0;
#ifdef _WIN32
    struct _stat64 st;
    int r = _wstat64(p, &st);
#else
    struct stat st;
    int r = stat(p, &st);
#endif
    cm_path_free(p);
    return r != 0 ? 0 : (st.st_mode & S_IFMT) == S_IFDIR ? 2 : 1;
}

/* Bytes being collected by the prelude, or by `cm_f___io_list`. */
static CM_TLS char *cm_buf = NULL;
static CM_TLS size_t cm_buf_len = 0, cm_buf_cap = 0;
static void cm_buf_add(const char *p, size_t n) {
    if (cm_buf_len + n > cm_buf_cap) {
        size_t cap = (cm_buf_len + n) * 2 + 64;
        char *nb = cm_alloc(cap);
        if (cm_buf_len) memcpy(nb, cm_buf, cm_buf_len);
        cm_free(cm_buf);
        cm_buf = nb;
        cm_buf_cap = cap;
    }
    if (n) memcpy(cm_buf + cm_buf_len, p, n);
    cm_buf_len += n;
}
static void cm_f___buf_push(int64_t byte) { char c = (char)(unsigned char)byte; cm_buf_add(&c, 1); }
static CmStr cm_f___buf_take(void) {
    CmStr s = cm_buf_len ? cm_str_from_buf(cm_buf, cm_buf_len) : CM_S("");
    cm_free(cm_buf);
    cm_buf = NULL;
    cm_buf_len = cm_buf_cap = 0;
    return s;
}
#ifdef _WIN32
static void cm_buf_add_wide(const wchar_t *w) {
    for (; *w; w++) {
        uint32_t c = *w;
        if (c >= 0xD800 && c < 0xDC00 && w[1] >= 0xDC00 && w[1] < 0xE000) c = 0x10000 + ((c - 0xD800) << 10) + (*++w - 0xDC00);
        else if (c >= 0xD800 && c < 0xE000) c = 0xFFFD; /* half of a pair is not text */
        char u[4];
        size_t n = 0;
        if (c < 0x80) u[n++] = (char)c;
        else if (c < 0x800) u[n++] = (char)(0xC0 | c >> 6);
        else if (c < 0x10000) { u[n++] = (char)(0xE0 | c >> 12); u[n++] = (char)(0x80 | (c >> 6 & 0x3F)); }
        else { u[n++] = (char)(0xF0 | c >> 18); u[n++] = (char)(0x80 | (c >> 12 & 0x3F)); u[n++] = (char)(0x80 | (c >> 6 & 0x3F)); }
        if (c >= 0x80) u[n++] = (char)(0x80 | (c & 0x3F));
        cm_buf_add(u, n);
    }
}
#endif

/* Text read by the last `__io_read`, or why the last file operation failed. */
static CM_TLS CmStr cm_io = { "", 0, NULL };
static void cm_io_set(CmStr s) { cm_release_String(cm_io); cm_io = s; }
static CmStr cm_f___io_text(void) { CmStr r = cm_io; cm_io = CM_S(""); return r; }
static bool cm_io_fail(const char *what, CmStr path, const char *why) {
    const CmStr parts[] = { { what, (int64_t)strlen(what), NULL }, path, CM_S("`: "), { why, (int64_t)strlen(why), NULL } };
    cm_io_set(cm_concat_n(4, parts));
    return false;
}
static bool cm_read(CmStr path, bool as_text) {
    FILE *f = cm_open(path, "rb");
    if (!f) return cm_io_fail("cannot read `", path, strerror(errno));
    size_t cap = 4096, len = 0, n;
    char *buf = cm_alloc(cap);
    while ((n = fread(buf + len, 1, cap - len, f)) > 0) {
        len += n;
        if (len == cap) {
            char *nb = cm_alloc(cap * 2);
            memcpy(nb, buf, len);
            cm_free(buf);
            buf = nb;
            cap *= 2;
        }
    }
    int failed = ferror(f) ? errno : 0;
    fclose(f);
    bool text = !as_text || cm_valid_utf8((unsigned char *)buf, (int64_t)len);
    if (!failed && text) cm_io_set(cm_str_from_buf(buf, len));
    cm_free(buf);
    if (failed) return cm_io_fail("cannot read `", path, strerror(failed));
    return text || cm_io_fail("cannot read `", path, "it is not UTF-8 text");
}
static bool cm_f___io_read(CmStr path) { return cm_read(path, true); }
static bool cm_f___io_read_raw(CmStr path) { return cm_read(path, false); }
static bool cm_f___io_write(CmStr path, CmStr text, bool append) {
    FILE *f = cm_open(path, append ? "ab" : "wb");
    if (!f) return cm_io_fail("cannot write `", path, strerror(errno));
    bool ok = fwrite(text.ptr, 1, (size_t)text.len, f) == (size_t)text.len;
    int e = errno;
    if (fclose(f) != 0 && ok) { ok = false; e = errno; }
    return ok || cm_io_fail("cannot write `", path, strerror(e));
}
static bool cm_f___io_exists(CmStr path) { return cm_path_kind(path) == 1; }
static bool cm_f___io_is_dir(CmStr path) { return cm_path_kind(path) == 2; }

static bool cm_f___io_make_dir(CmStr path) {
    CmPathChar *p = cm_path(path);
#ifdef _WIN32
    bool ok = p && _wmkdir(p) == 0;
#else
    bool ok = p && mkdir(p, 0777) == 0;
#endif
    cm_path_free(p);
    return ok || cm_io_fail("cannot create `", path, strerror(errno));
}

static bool cm_f___io_remove(CmStr path, bool dir) {
    CmPathChar *p = cm_path(path);
#ifdef _WIN32
    bool ok = p && (dir ? _wrmdir(p) : _wunlink(p)) == 0;
#else
    bool ok = p && (dir ? rmdir(p) : unlink(p)) == 0;
#endif
    cm_path_free(p);
    return ok || cm_io_fail("cannot remove `", path, strerror(errno));
}

/* Replaces `to` if it is a file, on every system. */
static bool cm_f___io_rename(CmStr from, CmStr to) {
    CmPathChar *p = cm_path(from), *q = p ? cm_path(to) : NULL;
#ifdef _WIN32
    bool ok = p && q && MoveFileExW(p, q, 1 | 2) != 0; /* replace existing, copy to another drive */
    if (p && q && !ok) errno = cm_path_kind(from) == 0 || cm_path_kind(to) == 0 ? ENOENT : EACCES;
#else
    bool ok = p && q && rename(p, q) == 0;
#endif
    cm_path_free(p);
    cm_path_free(q);
    return ok || cm_io_fail("cannot rename `", from, strerror(errno));
}

/* The names in a folder, each ended by a NUL, as the text of the last operation. */
static bool cm_f___io_list(CmStr path) {
#ifdef _WIN32
    CmStr all = cm_concat(path, CM_S("/*"));
    wchar_t *p = path.len ? cm_path(all) : NULL;
    cm_release_String(all);
    if (!p) return cm_io_fail("cannot list `", path, strerror(ENOENT));
    struct _wfinddata64_t d;
    intptr_t h = _wfindfirst64(p, &d);
    cm_path_free(p);
    if (h == -1) return cm_io_fail("cannot list `", path, strerror(errno));
    do {
        if (wcscmp(d.name, L".") == 0 || wcscmp(d.name, L"..") == 0) continue;
        cm_buf_add_wide(d.name);
        cm_buf_add("", 1);
    } while (_wfindnext64(h, &d) == 0);
    _findclose(h);
#else
    char *p = cm_path(path);
    DIR *d = p ? opendir(p) : NULL;
    cm_path_free(p);
    if (!d) return cm_io_fail("cannot list `", path, strerror(errno));
    struct dirent *e;
    while ((e = readdir(d))) {
        if (strcmp(e->d_name, ".") == 0 || strcmp(e->d_name, "..") == 0) continue;
        /* A name that is not UTF-8 cannot be a `String`. */
        if (cm_valid_utf8((unsigned char *)e->d_name, (int64_t)strlen(e->d_name))) cm_buf_add(e->d_name, strlen(e->d_name) + 1);
    }
    closedir(d);
#endif
    cm_io_set(cm_f___buf_take());
    return true;
}

static int cm_argc = 0;
#ifdef _WIN32
static wchar_t **cm_argv = NULL; /* from Windows itself: `main` gets them in the system code page */
static void cm_args_init(int argc, char **argv) {
    (void)argc; (void)argv;
    cm_argv = CommandLineToArgvW(GetCommandLineW(), &cm_argc);
}
static CmStr cm_f___arg(int64_t i) { cm_buf_add_wide(cm_argv[i + 1]); return cm_f___buf_take(); }
#else
static char **cm_argv = NULL;
static void cm_args_init(int argc, char **argv) { cm_argc = argc; cm_argv = argv; }
static CmStr cm_f___arg(int64_t i) { return cm_str_from_buf(cm_argv[i + 1], strlen(cm_argv[i + 1])); }
#endif
static int64_t cm_f___arg_count(void) { return cm_argc > 1 ? cm_argc - 1 : 0; }

static _Noreturn void cm_exit(int64_t code) {
    cm_end();
    fflush(stdout);
    exit((int)code);
}

/* ---- threads ----
 * One lock guards every task and channel; a thread that cannot go on waits for the condition of
 * the thing it needs. Counting the waiting threads tells when no thread can go on. */
#ifdef CM_THREADS
#ifdef _WIN32
typedef struct { void *p; } CmLock;
typedef struct { void *p; } CmCond;
__declspec(dllimport) void __stdcall AcquireSRWLockExclusive(CmLock *);
__declspec(dllimport) void __stdcall ReleaseSRWLockExclusive(CmLock *);
__declspec(dllimport) int __stdcall SleepConditionVariableSRW(CmCond *, CmLock *, unsigned long, unsigned long);
__declspec(dllimport) void __stdcall WakeAllConditionVariable(CmCond *);
__declspec(dllimport) void *__stdcall CreateThread(void *, size_t, unsigned long(__stdcall *)(void *), void *, unsigned long, unsigned long *);
__declspec(dllimport) int __stdcall CloseHandle(void *);
static CmLock cm_lock_all = { NULL };
static void cm_lock(void) { AcquireSRWLockExclusive(&cm_lock_all); }
static void cm_unlock(void) { ReleaseSRWLockExclusive(&cm_lock_all); }
#define cm_cond_init(c) ((c)->p = NULL)
#define cm_cond_free(c) ((void)(c))
#define cm_cond_wait(c) SleepConditionVariableSRW(c, &cm_lock_all, 0xFFFFFFFFul, 0)
#define cm_cond_wake(c) WakeAllConditionVariable(c)
#else
#include <pthread.h>
typedef pthread_cond_t CmCond;
static pthread_mutex_t cm_lock_all = PTHREAD_MUTEX_INITIALIZER;
static void cm_lock(void) { pthread_mutex_lock(&cm_lock_all); }
static void cm_unlock(void) { pthread_mutex_unlock(&cm_lock_all); }
#define cm_cond_init(c) pthread_cond_init(c, NULL)
#define cm_cond_free(c) pthread_cond_destroy(c)
#define cm_cond_wait(c) pthread_cond_wait(c, &cm_lock_all)
#define cm_cond_wake(c) pthread_cond_broadcast(c)
#endif

/* Something that threads wait for: how many do, and how often they were woken. */
typedef struct { CmCond cond; int64_t waiting, wakes; } CmEvent;
static int64_t cm_running = 0; /* threads besides the main one */
static int64_t cm_waiting = 0; /* threads that wait, the main one included */
static CmEvent cm_all_done;

static void cm_check_stuck(void) {
    if (cm_waiting > 0 && cm_waiting == cm_running + 1) {
        cm_end();
        fflush(stdout);
        fputs("panic: deadlock: every thread waits for another one\n", stderr);
        exit(101);
    }
}
/* The caller has the lock, and looks again at what it needs after this. */
static void cm_event_wait(CmEvent *e) {
    int64_t seen = e->wakes;
    e->waiting++;
    cm_waiting++;
    cm_check_stuck();
    while (e->wakes == seen) cm_cond_wait(&e->cond);
}
static void cm_event_wake(CmEvent *e) {
    if (e->waiting == 0) return;
    cm_waiting -= e->waiting;
    e->waiting = 0;
    e->wakes++;
    cm_cond_wake(&e->cond);
}

/* A task is the environment of the function that waits for its result, which follows it. */
typedef struct CmTask CmTask;
struct CmTask {
    CmEnv env;
    CmFn work;
    void (*run)(CmTask *);
    CmEvent ended;
    bool done;
};

static void cm_task_main(CmTask *t) {
    t->run(t);
    cm_release_Fn(t->work);
    cm_lock();
    t->done = true;
    cm_event_wake(&t->ended);
    cm_unlock();
    cm_release_Fn((CmFn){ NULL, &t->env });
    cm_io_set(CM_S(""));
    cm_lock();
    if (--cm_running == 0) cm_event_wake(&cm_all_done);
    cm_check_stuck();
    cm_unlock();
}
#ifdef _WIN32
static unsigned long __stdcall cm_task_start(void *p) { cm_task_main(p); return 0; }
#else
static void *cm_task_start(void *p) { cm_task_main(p); return NULL; }
#endif
static CmFn cm_task_spawn(size_t size, CmFn work, void (*run)(CmTask *), void (*drop)(CmEnv *), CmCode get) {
    CmTask *t = cm_alloc(size);
    t->env.rc = 2; /* the thread's and the caller's */
    t->env.drop = drop;
    t->work = work;
    t->run = run;
    t->done = false;
    t->ended.waiting = t->ended.wakes = 0;
    cm_cond_init(&t->ended.cond);
    cm_lock();
    cm_running++;
    cm_unlock();
    /* As much stack as the main thread has. */
#ifdef _WIN32
    void *h = CreateThread(NULL, 8388608, cm_task_start, t, 0x10000 /* the size is what to reserve */, NULL);
    bool ok = h != NULL;
    if (ok) CloseHandle(h);
#else
    pthread_t id;
    pthread_attr_t a;
    pthread_attr_init(&a);
    pthread_attr_setstacksize(&a, 8388608);
    pthread_attr_setdetachstate(&a, PTHREAD_CREATE_DETACHED);
    bool ok = pthread_create(&id, &a, cm_task_start, t) == 0;
    pthread_attr_destroy(&a);
#endif
    if (!ok) {
        cm_end();
        fflush(stdout);
        fputs("panic: cannot start another thread\n", stderr);
        exit(101);
    }
    return (CmFn){ get, &t->env };
}
static void cm_task_wait(CmTask *t) {
    cm_lock();
    while (!t->done) cm_event_wait(&t->ended);
    cm_unlock();
}
/* At the end of the program. */
static void cm_tasks_end(void) {
    fflush(stdout);
    cm_lock();
    while (cm_running > 0) cm_event_wait(&cm_all_done);
    cm_unlock();
    fflush(stdout);
}

/* A channel is the environment of the function that does everything with it. The values are arrays
 * of one item each, in a circular buffer. */
typedef struct {
    CmEnv env;
    void (*drop)(void *);
    void **items;
    int64_t first, len, cap, limit;
    bool closed;
    CmEvent changed;
} CmChannel;

static void cm_channel_drop(CmEnv *e) {
    CmChannel *c = (CmChannel *)e;
    for (int64_t i = 0; i < c->len; i++) c->drop(c->items[(c->first + i) % c->cap]);
    cm_free(c->items);
    cm_cond_free(&c->changed.cond);
}
static CmFn cm_channel_new(int64_t limit, CmCode op, void (*drop)(void *)) {
    CmChannel *c = cm_alloc(sizeof *c);
    c->env = (CmEnv){ 1, cm_channel_drop };
    c->drop = drop;
    c->items = NULL;
    c->first = c->len = c->cap = 0;
    c->limit = limit;
    c->closed = false;
    c->changed.waiting = c->changed.wakes = 0;
    cm_cond_init(&c->changed.cond);
    return (CmFn){ op, &c->env };
}
/* What `op` means is in `std/thread.cm`. Takes `v`, and gives an array. */
static void *cm_channel_do(CmEnv *e, void *v, int64_t op) {
    CmChannel *c = (CmChannel *)e;
    void *r = NULL;
    cm_lock();
    if (op == 0) {
        while (!c->closed && c->limit > 0 && c->len >= c->limit) cm_event_wait(&c->changed);
        if (c->closed) {
            r = v;
        } else {
            if (c->len == c->cap) {
                int64_t cap = c->cap ? c->cap * 2 : 8;
                void **items = cm_alloc((size_t)cap * sizeof *items);
                for (int64_t i = 0; i < c->len; i++) items[i] = c->items[(c->first + i) % c->cap];
                cm_free(c->items);
                c->items = items;
                c->first = 0;
                c->cap = cap;
            }
            c->items[(c->first + c->len++) % c->cap] = v;
            cm_event_wake(&c->changed);
        }
    } else if (op == 2) {
        c->closed = true;
        cm_event_wake(&c->changed);
    } else {
        while (op == 1 && c->len == 0 && !c->closed) cm_event_wait(&c->changed);
        if (c->len > 0) {
            r = c->items[c->first];
            c->first = (c->first + 1) % c->cap;
            c->len--;
            cm_event_wake(&c->changed);
        }
    }
    cm_unlock();
    return r;
}
#else
static void cm_tasks_end(void) {}
#endif
