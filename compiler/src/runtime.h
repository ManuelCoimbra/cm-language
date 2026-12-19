/* CM runtime. Embedded into every generated C file by the CM compiler.
 * Requires a C11 compiler with __builtin_*_overflow (GCC or Clang).
 *
 * Memory (DECISIONS.md D-002, D-018): strings and array buffers are reference counted.
 * A string literal has no count (`rc == NULL`) and is never freed. */
#include <ctype.h>
#include <errno.h>
#include <inttypes.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { const char *ptr; int64_t len; int64_t *rc; } CmStr;

#define CM_S(lit) ((CmStr){ (lit), (int64_t)(sizeof(lit) - 1), NULL })

/* Number of elements of any array buffer pointer (NULL is the empty array). */
#define CM_ALEN(a) ((a) ? (a)->len : 0)

static int64_t cm_live = 0; /* allocations not yet freed, for CM_LEAK_CHECK */

/* `line` holds the file index in its top bits: line | (file << 24), indexing CM_FILES. */
static _Noreturn void cm_panic(int line, int col, const char *msg) {
    fflush(stdout);
    fprintf(stderr, "panic: %s\n  at %s:%d:%d\n", msg, CM_FILES[line >> 24], line & 0xFFFFFF, col);
    exit(101);
}

static _Noreturn void cm_panic_str(int line, int col, CmStr msg) {
    fflush(stdout);
    fputs("panic: ", stderr);
    fwrite(msg.ptr, 1, (size_t)msg.len, stderr);
    fprintf(stderr, "\n  at %s:%d:%d\n", CM_FILES[line >> 24], line & 0xFFFFFF, col);
    exit(101);
}

/* Where `unwrap` and the like were called: the prelude reports its panics there. */
static int cm_caller_line = 0, cm_caller_col = 0;
static void cm_called_at(int line, int col) { cm_caller_line = line; cm_caller_col = col; }

static void *cm_alloc(size_t n) {
    void *p = malloc(n ? n : 1);
    if (!p) { fflush(stdout); fputs("panic: out of memory\n", stderr); exit(101); }
    cm_live++;
    return p;
}

static void cm_free(void *p) {
    if (p) { cm_live--; free(p); }
}

static void cm_leak_report(void) {
    const char *e = getenv("CM_LEAK_CHECK");
    if (e && *e) fprintf(stderr, "cm: live allocations at exit: %" PRId64 "\n", cm_live);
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
    if (s.rc) (*s.rc)++;
    return s;
}
static void cm_release_String(CmStr s) {
    if (s.rc && --(*s.rc) == 0) cm_free(s.rc);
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

/* ---- function values ----
 * A function value is its code and an environment holding copies of the variables a closure
 * uses. A plain function has no environment (NULL). `code` is cast to its real type to call it;
 * that type takes the environment first. */

typedef struct CmEnv { int64_t rc; void (*drop)(struct CmEnv *); } CmEnv;
typedef void (*CmCode)(void);
typedef struct { CmCode code; CmEnv *env; } CmFn;

static CmFn cm_retain_Fn(CmFn f) {
    if (f.env) f.env->rc++;
    return f;
}
static void cm_release_Fn(CmFn f) {
    if (f.env && --f.env->rc == 0) { f.env->drop(f.env); cm_free(f.env); }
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

static _Noreturn void cm_index_panic(int64_t i, int64_t len, int l, int c) {
    char msg[120];
    snprintf(msg, sizeof msg, "index %" PRId64 " is out of bounds for an array of length %" PRId64, i, len);
    cm_panic(l, c, msg);
}

/* ---- built-in functions ---- */

static void cm_print_str(CmStr s) { fwrite(s.ptr, 1, (size_t)s.len, stdout); fputc('\n', stdout); }
static void cm_print_int(int64_t v) { printf("%" PRId64 "\n", v); }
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

/* Opens a file by its UTF-8 path. NULL with `errno` set if it cannot. */
static FILE *cm_open(CmStr path, const char *mode) {
    if (path.len == 0 || memchr(path.ptr, 0, (size_t)path.len)) { errno = ENOENT; return NULL; }
#ifdef _WIN32
    /* Windows takes UTF-16 paths; `fopen` would read the bytes in the system code page. */
    if (!cm_valid_utf8((const unsigned char *)path.ptr, path.len)) { errno = ENOENT; return NULL; }
    wchar_t *w = cm_alloc(((size_t)path.len + 1) * sizeof(wchar_t)), wmode[4] = { 0 };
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
    for (int i = 0; mode[i]; i++) wmode[i] = (wchar_t)mode[i];
    FILE *f = _wfopen(w, wmode);
    cm_free(w);
#else
    char *z = cm_cstr(path);
    FILE *f = fopen(z, mode);
    cm_free(z);
#endif
    return f;
}

/* Text read by the last `__io_read`, or why the last file operation failed. */
static CmStr cm_io = { "", 0, NULL };
static void cm_io_set(CmStr s) { cm_release_String(cm_io); cm_io = s; }
static CmStr cm_f___io_text(void) { CmStr r = cm_io; cm_io = CM_S(""); return r; }
static bool cm_io_fail(const char *what, CmStr path, const char *why) {
    const CmStr parts[] = { { what, (int64_t)strlen(what), NULL }, path, CM_S("`: "), { why, (int64_t)strlen(why), NULL } };
    cm_io_set(cm_concat_n(4, parts));
    return false;
}
static bool cm_f___io_read(CmStr path) {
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
    bool text = cm_valid_utf8((unsigned char *)buf, (int64_t)len);
    if (!failed && text) cm_io_set(cm_str_from_buf(buf, len));
    cm_free(buf);
    if (failed) return cm_io_fail("cannot read `", path, strerror(failed));
    return text || cm_io_fail("cannot read `", path, "it is not UTF-8 text");
}
static bool cm_f___io_write(CmStr path, CmStr text, bool append) {
    FILE *f = cm_open(path, append ? "ab" : "wb");
    if (!f) return cm_io_fail("cannot write `", path, strerror(errno));
    bool ok = fwrite(text.ptr, 1, (size_t)text.len, f) == (size_t)text.len;
    int e = errno;
    if (fclose(f) != 0 && ok) { ok = false; e = errno; }
    return ok || cm_io_fail("cannot write `", path, strerror(e));
}
static bool cm_f___io_exists(CmStr path) {
    FILE *f = cm_open(path, "rb");
    if (f) fclose(f);
    return f != NULL;
}

static int cm_argc = 0;
static char **cm_argv = NULL;
static int64_t cm_f___arg_count(void) { return cm_argc > 1 ? cm_argc - 1 : 0; }
static CmStr cm_f___arg(int64_t i) { return cm_str_from_buf(cm_argv[i + 1], strlen(cm_argv[i + 1])); }

static _Noreturn void cm_exit(int64_t code) {
    fflush(stdout);
    exit((int)code);
}
