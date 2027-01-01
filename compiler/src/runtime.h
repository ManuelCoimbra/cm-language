/* CM runtime. Embedded into every generated C file by the CM compiler.
 * Requires a C11 compiler: GCC, Clang or MSVC.
 *
 * Memory (DECISIONS.md D-002, D-018): strings and array buffers are reference counted.
 * A string literal has no count (`rc == NULL`) and is never freed. */

/* The name outside this file of a function that the program calls by name (`@extern`), so that it cannot be static. In a library
 * it starts with the name of the library, because a program may have several of them. The compiler defines that. */
#ifndef CM_OURS
#define CM_OURS(name) name
#endif

/* `a * b + c` rounds twice, as written. Many processors have one step for it that rounds once, so a program would have other
 * last digits there. Clang takes that step unless told not to, also for numbers that it knows already. GCC does so
 * only without `-std=c11` (or with `-ffp-contract=fast`), and has no pragma for it. */
#if defined(_MSC_VER) && !defined(__clang__)
#pragma fp_contract(off)
#elif defined(__clang__)
#pragma STDC FP_CONTRACT OFF
#endif

#define cm_uni_kind CM_OURS(cm_uni_kind)
#define cm_time_local_name CM_OURS(cm_time_local_name)
#define cm_time_offset CM_OURS(cm_time_offset)

/* A variable of the runtime and how it starts. A big program is compiled in parts, which share them:
 * the first has them (`CM_PART` is 0), and the others declare them. */
#if !defined(CM_PART)
#define CM_STATE(variable, ...) static variable __VA_ARGS__;
#elif CM_PART == 0
#define CM_STATE(variable, ...) variable __VA_ARGS__;
#else
#define CM_STATE(variable, ...) CM_SHARED variable;
#endif
/* A variable of another part. It is in this program, not in a library, so it needs no detour. */
#if defined(_MSC_VER) && !defined(__clang__)
#define CM_SHARED extern
#else
#define CM_SHARED extern __attribute__((visibility("hidden")))
#endif

#if defined(_MSC_VER) && !defined(_CRT_SECURE_NO_WARNINGS)
#define _CRT_SECURE_NO_WARNINGS
#endif
#define _GNU_SOURCE /* glibc hides the POSIX names under -std=c11 otherwise */
#include <ctype.h>
#include <errno.h>
#include <float.h>
#include <inttypes.h>
#include <locale.h>
#include <math.h>
#include <stdbool.h>
#include <stdarg.h>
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
__declspec(dllimport) int __stdcall CloseHandle(void *);
__declspec(dllimport) int __stdcall CreateProcessW(const wchar_t *, wchar_t *, void *, void *, int, uint32_t, void *, const wchar_t *, void *, void *);
__declspec(dllimport) int __stdcall GetExitCodeProcess(void *, uint32_t *);
__declspec(dllimport) uint32_t __stdcall GetLastError(void);
__declspec(dllimport) uint32_t __stdcall GetModuleFileNameW(void *, wchar_t *, uint32_t);
__declspec(dllimport) void *__stdcall GetStdHandle(uint32_t);
__declspec(dllimport) void __stdcall GetSystemTimeAsFileTime(uint32_t *);
__declspec(dllimport) int __stdcall QueryPerformanceCounter(int64_t *);
__declspec(dllimport) int __stdcall QueryPerformanceFrequency(int64_t *);
__declspec(dllimport) int __stdcall SetHandleInformation(void *, uint32_t, uint32_t);
__declspec(dllimport) uint32_t __stdcall WaitForSingleObject(void *, uint32_t);
__declspec(dllimport) void *__stdcall GetProcAddress(void *, const char *);
__declspec(dllimport) void *__stdcall LoadLibraryW(const wchar_t *);
#else
#include <dirent.h>
#include <fcntl.h>
#include <sys/wait.h>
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
 * in variables of its own is kept for each thread (`CM_TLS`).
 * `cm_next` is for a number that says who may use something else, or that it is ready: a thread that
 * sees the new number also sees what was written before it. `cm_inc` does not promise that. */
#ifdef CM_THREADS
#if defined(_MSC_VER) && !defined(__clang__)
#define CM_TLS __declspec(thread)
static int64_t cm_inc(int64_t *n) { return _InterlockedIncrement64(n); }
static int64_t cm_next(int64_t *n) { return _InterlockedIncrement64(n); }
static int64_t cm_dec(int64_t *n) { return _InterlockedDecrement64(n); }
static int64_t cm_count(int64_t *n) { return _InterlockedCompareExchange64(n, 0, 0); }
#else
#define CM_TLS _Thread_local
static int64_t cm_inc(int64_t *n) { return __atomic_add_fetch(n, 1, __ATOMIC_RELAXED); }
static int64_t cm_next(int64_t *n) { return __atomic_add_fetch(n, 1, __ATOMIC_ACQ_REL); }
static int64_t cm_dec(int64_t *n) { return __atomic_sub_fetch(n, 1, __ATOMIC_ACQ_REL); }
static int64_t cm_count(int64_t *n) { return __atomic_load_n(n, __ATOMIC_ACQUIRE); }
#endif
CM_STATE(int64_t cm_ending, = 0)
/* Only one thread ends the program; another one that wants to waits here for the end. */
static void cm_end(void) {
    if (cm_next(&cm_ending) > 1) for (;;) cm_f___sleep(1000);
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
static int64_t cm_next(int64_t *n) { return ++*n; }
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


#ifdef CM_LIBRARY
/* ---- what a function lets go of when a panic goes back over it ----
 * A panic can go back to the call from outside a library (`cm_catch`), over functions that have values. GCC and Clang note
 * beside the code what each of them has where, so it costs nothing until there is a panic. They need `-fexceptions` for
 * it. With another compiler that memory stays in use. */
typedef struct { void *at; bool on; } CmKeep;
#if defined(__EXCEPTIONS) && defined(__GNUC__) && !defined(_WIN32) && (defined(__x86_64__) || defined(__aarch64__))
#define CM_UNWINDS
#define CM_KEEPS(lose, v, now) __attribute__((cleanup(lose))) CmKeep keep_##v = { (void *)&v, now }
/* From here on the function has the value in `v`, until `CM_GONE`. `lose` lets go of it. */
#define CM_KEEP(lose, v) CM_KEEPS(lose, v, true)
/* The same for a variable without a value yet: it has one from `CM_HOLD` on. */
#define CM_SPOT(lose, v) CM_KEEPS(lose, v, false)
#define CM_HOLD(v) keep_##v.on = true
#define CM_GONE(v) keep_##v.on = false
/* A panic never goes back over this function, nor over those that only call such ones: they need nothing for it. */
#define CM_CALM __attribute__((nothrow))
/* The start of the functions that let go of a value. Clang seldom puts a function into code that seldom runs, but only
 * there it sees that most of these have nothing to do. */
#define CM_LOSE static inline __attribute__((always_inline)) void
#else
#define CM_CALM
#define CM_LOSE static void
#define CM_KEEP(lose, v) ((void)0)
#define CM_SPOT(lose, v) ((void)0)
#define CM_HOLD(v) ((void)0)
#define CM_GONE(v) ((void)0)
#endif
/* A function that stays one of its own: a panic goes back over whole functions. */
#if defined(_MSC_VER) && !defined(__clang__)
#define CM_APART __declspec(noinline)
#else
#define CM_APART __attribute__((noinline))
#endif
#else
#define CM_APART
#define CM_CALM
#endif

/* Where something is in the program: `line` has the line in its low 24 bits and above them 7 bits of the index of the
 * file in CM_FILES; `col` has the column in its low 16 bits and above them the rest of the index. */
#ifdef CM_PART
/* The functions of the program that have places, in a file with CM_FILES. The last one has no file. */
typedef struct { uint32_t id; int line, file; } CmOrigin;
extern const CmOrigin CM_ORIGINS[];
#endif
static const char *cm_place_file(int *line, int *col) {
    int file = -1;
#ifdef CM_PART
    /* In a program of several files, `line` is mostly below zero. Then it has 17 bits of the number of a function, and how
     * far the line is from the first place in that, in 14 bits with 8192 added. `col` has the other bits of the number above
     * the column. So lines that move in the program change CM_ORIGINS, and not the C of every function after them. */
    if (*line < 0) {
        uint32_t id = ((uint32_t)*line >> 14 & 0x1FFFF) | (uint32_t)*col >> 16 << 17;
        const CmOrigin *s = CM_ORIGINS;
        while (s->file >= 0 && s->id != id) s++;
        *line = s->line + (*line & 0x3FFF) - 8192;
        file = s->file;
    }
#endif
    if (file < 0) {
        file = (*line >> 24) | (*col >> 16 << 7);
        *line &= 0xFFFFFF;
    }
    *col &= 0xFFFF;
    return CM_FILES[file];
}

static void cm_place_name(int line, int col) {
    const char *file = cm_place_file(&line, &col);
    fprintf(stderr, "%s:%d:%d\n", file, line, col);
}

#ifdef CM_CALLS
/* The functions of the program that this thread is in, for a panic. Each has its frame in a variable of its own, with the
 * place of the call that it is making. A constant is made where it is first used, so what was before it is not shown. */
typedef struct CmFrame CmFrame;
struct CmFrame { CmFrame *up; const char *name; int line, col; bool first; };
CM_STATE(CM_TLS CmFrame *cm_frames, = NULL)
#define CM_ENTER(name, first) CmFrame cm_here = { cm_frames, name, 0, 0, first }; cm_frames = &cm_here;
#define CM_CALLS_AT(l, c) cm_here.line = l; cm_here.col = c;
#define CM_LEAVE cm_frames = cm_here.up;

static void cm_calls(void) {
    enum { START = 12, END = 4 };
    int n = 0, i = 0;
    for (CmFrame *f = cm_frames; f; f = f->first ? NULL : f->up) n++;
    for (CmFrame *f = cm_frames; f; f = f->first ? NULL : f->up, i++) {
        if (n > START + END + 1 && i >= START && i < n - END) {
            if (i == START) fprintf(stderr, "  ... %d more calls\n", n - START - END);
            continue;
        }
        CmFrame *up = f->first ? NULL : f->up;
        if (!f->name) continue;
        fprintf(stderr, "  in %s", f->name);
        if (up && up->line) {
            fputs(", called at ", stderr);
            cm_place_name(up->line, up->col);
        } else {
            fputc('\n', stderr);
        }
    }
}
#else
#define cm_calls() ((void)0)
#endif

static void cm_place(int line, int col) {
    fputs("\n  at ", stderr);
    cm_place_name(line, col);
    cm_calls();
}

#ifdef CM_LIBRARY
/* Goes back to the call from outside that this thread is in, if the program around the library asked for that. Then it
 * releases `msg` if that is `mine`. */
static void cm_catch(int line, int col, CmStr msg, bool mine);
#else
#define cm_catch(line, col, msg, mine) ((void)0)
#endif

static _Noreturn void cm_panic(int line, int col, const char *msg) {
    cm_catch(line, col, ((CmStr){ msg, (int64_t)strlen(msg), NULL }), false);
    cm_end();
    fflush(stdout);
    fprintf(stderr, "panic: %s", msg);
    cm_place(line, col);
    exit(101);
}

static _Noreturn void cm_panic_str(int line, int col, CmStr msg) {
    cm_catch(line, col, msg, false);
    cm_end();
    fflush(stdout);
    fputs("panic: ", stderr);
    fwrite(msg.ptr, 1, (size_t)msg.len, stderr);
    cm_place(line, col);
    exit(101);
}

#ifdef CM_LIBRARY
static void cm_release_String(CmStr s);
/* The panic has `msg` then, and the `n` texts whose addresses follow, which `msg` was made from. So the function that
 * calls this has nothing to let go of for it. That keeps a small function with a check so small that the C compiler still puts
 * it where it is called. */
static CM_APART _Noreturn void cm_panic_own(int line, int col, const CmStr *msg, int n, ...) {
    va_list texts;
    va_start(texts, n);
    for (int i = 0; i < n; i++) cm_release_String(*va_arg(texts, CmStr *));
    va_end(texts);
    cm_catch(line, col, *msg, true);
    cm_panic_str(line, col, *msg);
}
#endif

/* Where `unwrap` and the like were called: the prelude reports its panics there. */
CM_STATE(CM_TLS int cm_caller_line, = 0)
CM_STATE(CM_TLS int cm_caller_col, = 0)
static void cm_called_at(int line, int col) { cm_caller_line = line; cm_caller_col = col; }

/* ---- C functions that the program declares ----
 * Each has a name of our own here that stands for its real one, because a header above may declare
 * the same function with other types. */
#define CM_TEXT_OF(x) #x
#define CM_TEXT(x) CM_TEXT_OF(x)
#ifdef _MSC_VER
#define CM_EXTERN(symbol, name, ...) __pragma(comment(linker, "/alternatename:" #name "=" symbol)) extern __VA_ARGS__;
#else
#define CM_EXTERN(symbol, name, ...) extern __VA_ARGS__ __asm__(CM_TEXT(__USER_LABEL_PREFIX__) symbol);
#endif

/* ---- functions of the program for C ----
 * They too have a name of our own here and another one outside. */
#ifdef _WIN32
#define CM_EXPORTED __declspec(dllexport)
#else
#define CM_EXPORTED __attribute__((visibility("default"), used))
#endif
#ifdef _MSC_VER
#define CM_NAMED(symbol) /* a macro of the program gives the name */
#else
#define CM_NAMED(symbol) __asm__(CM_TEXT(__USER_LABEL_PREFIX__) symbol)
#endif

/* The place of element `i` of what the pointer `at` points to. */
static void *cm_ptr(uint64_t at, int64_t i, size_t size, int l, int c) {
    if (at == 0) cm_panic(l, c, "this pointer is null");
    return (void *)(uintptr_t)(at + (uint64_t)i * size);
}

/* ---- memory ----
 * The C libraries of Windows and Android are slow with small pieces of memory, and most of a program's
 * are. So there they come from lists of free pieces, one for each size. A piece has its size number in the 8 bytes
 * before it, or 0 if it comes from the C library. Free small pieces are kept for later ones.
 *
 * In a program with threads, each has lists of its own. What a thread frees may come from another one,
 * so a full list (`CM_BATCH` pieces) goes to a list of lists that all share, where threads that need
 * pieces find it. Nothing here waits for anything else, or calls back. */
#if defined(__has_feature) && !defined(CM_FREE_LISTS) /* which is for tests of the lists with a sanitizer */
#if __has_feature(address_sanitizer) || __has_feature(thread_sanitizer) || __has_feature(memory_sanitizer)
#define CM_PLAIN_MEMORY
#endif
#endif
#if defined(__has_feature)
#if __has_feature(address_sanitizer)
#define CM_ASAN
#endif
#endif
#if defined(CM_ASAN) || defined(__SANITIZE_ADDRESS__)
#define CM_ASAN
void __asan_handle_no_return(void);
#endif
#if !defined(CM_FREE_LISTS) && ((!defined(_WIN32) && !defined(__ANDROID__)) || defined(__SANITIZE_ADDRESS__) || defined(__SANITIZE_THREAD__))
#define CM_PLAIN_MEMORY
#endif
/* How many bytes of a block of the C library a program can use: what it asked for, or a little more. 0 where nothing
 * tells. */
#if defined(_WIN32)
#include <malloc.h>
#define CM_USABLE(p) _msize(p)
#elif defined(__APPLE__)
#include <malloc/malloc.h>
#define CM_USABLE(p) malloc_size(p)
#elif defined(__linux__)
#include <malloc.h>
#define CM_USABLE(p) malloc_usable_size(p)
#else
#define CM_USABLE(p) ((void)(p), (size_t)0)
#endif
#ifdef CM_THREADS
#ifdef _WIN32
typedef struct { void *p; } CmLock;
#define CM_LOCK_START { NULL }
__declspec(dllimport) void __stdcall AcquireSRWLockExclusive(CmLock *);
__declspec(dllimport) void __stdcall ReleaseSRWLockExclusive(CmLock *);
static void cm_lock_take(CmLock *l) { AcquireSRWLockExclusive(l); }
static void cm_lock_leave(CmLock *l) { ReleaseSRWLockExclusive(l); }
#else
#include <pthread.h>
typedef pthread_mutex_t CmLock;
#define CM_LOCK_START PTHREAD_MUTEX_INITIALIZER
static void cm_lock_take(CmLock *l) { pthread_mutex_lock(l); }
static void cm_lock_leave(CmLock *l) { pthread_mutex_unlock(l); }
#endif
CM_STATE(CmLock cm_memory_lock, = CM_LOCK_START)
#endif

static CM_CALM _Noreturn void cm_no_memory(void) {
    cm_end();
    fflush(stdout);
    fputs("panic: out of memory\n", stderr);
    exit(101);
}

CM_STATE(int64_t cm_live, = 0) /* allocations not yet freed, by threads that have ended */
#ifdef CM_PLAIN_MEMORY
CM_STATE(CM_TLS int64_t cm_live_here, = 0) /* allocations less those freed, by this thread */

static void *cm_alloc(size_t n) {
    void *p = malloc(n ? n : 1);
    if (!p) cm_no_memory();
    cm_live_here++;
    return p;
}

static void cm_free(void *p) {
    if (p) { cm_live_here--; free(p); }
}
static int64_t cm_live_now(void) { return cm_live + cm_live_here; }
/* The bytes that fit in what `cm_alloc` gave. */
static size_t cm_room(void *p) { return CM_USABLE(p); }
#ifdef CM_THREADS
static void cm_memory_end(void) {
    cm_lock_take(&cm_memory_lock);
    cm_live += cm_live_here;
    cm_lock_leave(&cm_memory_lock);
    cm_live_here = 0;
}
#endif
#else
/* More sizes are not faster, and a program that goes from one size to another keeps more memory. */
#define CM_SIZES 17 /* piece `i` has 16 * i - 8 bytes, at an address that 16 divides */
#define CM_BATCH 32
/* A copy at each use would make programs larger, and not faster. */
#if defined(_MSC_VER) && !defined(__clang__)
#define CM_ONCE __declspec(noinline)
#else
#define CM_ONCE __attribute__((noinline))
#endif
/* A free piece. The first one of a batch also knows how many there are, and the next batch. */
typedef struct CmPiece CmPiece;
struct CmPiece { CmPiece *next, *batches; int64_t count; };
typedef struct {
    CmPiece *free[CM_SIZES];
#ifdef CM_THREADS
    CmPiece *full[CM_SIZES]; /* one more batch, so that a thread at the limit does not share each time */
    int64_t count[CM_SIZES];
#endif
    int64_t live;
} CmMemory;
CM_STATE(CM_TLS CmMemory cm_memory,)
CM_STATE(char *cm_fresh, = NULL) /* memory that no piece was made of yet */
CM_STATE(size_t cm_fresh_left, = 0)

#ifdef CM_THREADS
CM_STATE(CmPiece *cm_batches[CM_SIZES],)
static void cm_batch_share(size_t i, CmPiece *p, int64_t count) {
    p->count = count;
    cm_lock_take(&cm_memory_lock);
    p->batches = cm_batches[i];
    cm_batches[i] = p;
    cm_lock_leave(&cm_memory_lock);
}
/* At the end of a thread. */
static void cm_memory_end(void) {
    for (size_t i = 0; i < CM_SIZES; i++) {
        if (cm_memory.free[i]) cm_batch_share(i, cm_memory.free[i], cm_memory.count[i]);
        if (cm_memory.full[i]) cm_batch_share(i, cm_memory.full[i], CM_BATCH);
    }
    cm_lock_take(&cm_memory_lock);
    cm_live += cm_memory.live;
    cm_lock_leave(&cm_memory_lock);
    memset(&cm_memory, 0, sizeof cm_memory);
}
#endif

/* A batch of new pieces. */
static CmPiece *cm_pieces_new(size_t i) {
    size_t size = 16 * i;
    if (cm_fresh_left < size * CM_BATCH) {
        /* The last piece ends 8 bytes after its 16 * i, because of the number before the first one. */
        cm_fresh = malloc(262144 + 8);
        if (!cm_fresh) return NULL;
        cm_fresh_left = 262144;
    }
    char *at = cm_fresh;
    cm_fresh += size * CM_BATCH;
    cm_fresh_left -= size * CM_BATCH;
    for (int k = 0; k < CM_BATCH; k++, at += size) {
        ((uint64_t *)(void *)at)[1] = i;
        ((CmPiece *)(void *)(at + 16))->next = k + 1 < CM_BATCH ? (CmPiece *)(void *)(at + size + 16) : NULL;
    }
    return (CmPiece *)(void *)(cm_fresh - size * CM_BATCH + 16);
}
/* Finds pieces of a size that this thread has none of, and takes one. */
static void *cm_alloc_more(size_t i) {
    CmPiece *p;
#ifdef CM_THREADS
    int64_t count = CM_BATCH;
    p = cm_memory.full[i];
    cm_memory.full[i] = NULL;
    if (!p) {
        cm_lock_take(&cm_memory_lock);
        p = cm_batches[i];
        if (p) {
            cm_batches[i] = p->batches;
            count = p->count;
        } else {
            p = cm_pieces_new(i);
        }
        cm_lock_leave(&cm_memory_lock);
    }
    cm_memory.count[i] = count - 1;
#else
    p = cm_pieces_new(i);
#endif
    if (!p) cm_no_memory();
    cm_memory.free[i] = p->next;
    return p;
}
static void *cm_alloc_large(size_t n) {
    if (n > SIZE_MAX - 16) cm_no_memory();
    uint64_t *p = malloc(n + 16);
    if (!p) cm_no_memory();
    p[1] = 0;
    return p + 2;
}

static CM_ONCE void *cm_alloc(size_t n) {
    cm_memory.live++;
    if (n > 16 * (CM_SIZES - 1) - 8) return cm_alloc_large(n);
    size_t i = n <= 24 ? 2 : (n + 23) / 16;
    CmPiece *p = cm_memory.free[i];
    if (!p) return cm_alloc_more(i);
    cm_memory.free[i] = p->next;
#ifdef CM_THREADS
    cm_memory.count[i]--;
#endif
    return p;
}

static CM_ONCE void cm_free(void *at) {
    if (!at) return;
    cm_memory.live--;
    CmPiece *p = at;
    size_t i = (size_t)((uint64_t *)at)[-1];
    if (i == 0) { free((uint64_t *)at - 2); return; }
#ifdef CM_THREADS
    if (cm_memory.count[i] == CM_BATCH) {
        if (cm_memory.full[i]) cm_batch_share(i, cm_memory.full[i], CM_BATCH);
        cm_memory.full[i] = cm_memory.free[i];
        cm_memory.free[i] = NULL;
        cm_memory.count[i] = 0;
    }
    cm_memory.count[i]++;
#endif
    p->next = cm_memory.free[i];
    cm_memory.free[i] = p;
}
static int64_t cm_live_now(void) { return cm_live + cm_memory.live; }
/* The bytes that fit in what `cm_alloc` gave. */
static size_t cm_room(void *p) {
    size_t i = (size_t)((uint64_t *)p)[-1];
    if (i != 0) return 16 * i - 8;
    size_t all = CM_USABLE((uint64_t *)p - 2);
    return all > 16 ? all - 16 : 0;
}
#endif

/* Releases a box that nothing refers to any more. What it holds may release further boxes: a long
   list would nest one call per item, so past some depth they wait in a queue instead. */
typedef struct { void *p; void (*drop)(void *); } CmDrop;
CM_STATE(CM_TLS CmDrop *cm_drops, = NULL)
CM_STATE(CM_TLS size_t cm_drops_len, = 0)
CM_STATE(CM_TLS size_t cm_drops_cap, = 0)
CM_STATE(CM_TLS int cm_drop_depth, = 0)
static CM_CALM void cm_box_drop(void *p, void (*drop)(void *)) {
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
    if (e && *e) fprintf(stderr, "cm: live allocations at exit: %" PRId64 "\n", cm_live_now());
}

/* Moves one item of an array from one place to another, and those between by one place. Each item stays in the array
 * once, so no count of references changes. */
static void cm_move(void *items, size_t size, int64_t from, int64_t to) {
    if (from == to) return;
    char small[128], *at = items, *x = size <= sizeof small ? small : cm_alloc(size);
    memcpy(x, at + (size_t)from * size, size);
    if (from < to) memmove(at + (size_t)from * size, at + (size_t)(from + 1) * size, (size_t)(to - from) * size);
    else memmove(at + (size_t)(to + 1) * size, at + (size_t)to * size, (size_t)(from - to) * size);
    memcpy(at + (size_t)to * size, x, size);
    if (x != small) cm_free(x);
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
#ifdef CM_LIBRARY
CM_LOSE cm_lose_String(CmKeep *k) { if (k->on) cm_release_String(*(CmStr *)k->at); }
CM_LOSE cm_lose_copy(CmKeep *k) { if (k->on) cm_free(*(char **)k->at); }
#endif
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
/* `*s +=` all the parts. A text that nobody else has grows in its place when there is room behind it. Otherwise it moves to a
 * block with room for more, so that a loop which adds to a text does not copy it each time. Not a part of the function
 * that calls it: the C compiler would see the size that was asked for, and take the rest of the block for a mistake. */
#if defined(_MSC_VER) && !defined(__clang__)
__declspec(noinline)
#else
__attribute__((noinline))
#endif
static void cm_append_n(CmStr *s, int64_t n, const CmStr *parts) {
    int64_t len = s->len;
    for (int64_t i = 0; i < n; i++) len += parts[i].len;
    if (len == s->len) return;
    bool here = s->rc && s->ptr == (char *)(s->rc + 1) && cm_count(s->rc) == 1 && cm_room(s->rc) >= sizeof(int64_t) + (size_t)len + 1;
    CmStr r = *s;
    char *p = here ? (char *)(s->rc + 1) : NULL;
    if (!here) {
        r = cm_str_new(len + len / 2, &p);
        memcpy(p, s->ptr, (size_t)s->len);
    }
    /* A part can be the text itself: what it has does not change, and its block goes last. */
    char *to = p + s->len;
    for (int64_t i = 0; i < n; i++) {
        memcpy(to, parts[i].ptr, (size_t)parts[i].len);
        to += parts[i].len;
    }
    *to = 0;
    r.len = len;
    if (!here) cm_release_String(*s);
    *s = r;
}
#if defined(_MSC_VER) && !defined(__clang__)
__declspec(noinline)
#else
__attribute__((noinline))
#endif
static void cm_append(CmStr *s, CmStr more) {
    int64_t len = s->len + more.len;
    if (s->rc && s->ptr == (char *)(s->rc + 1) && cm_count(s->rc) == 1 && cm_room(s->rc) >= sizeof(int64_t) + (size_t)len + 1) {
        char *p = (char *)(s->rc + 1);
        if (more.len == 1) p[s->len] = *more.ptr; else memcpy(p + s->len, more.ptr, (size_t)more.len);
        p[len] = 0;
        s->len = len;
        return;
    }
    cm_append_n(s, 1, &more);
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
    if (n) memcpy(p, buf, n); /* no bytes may have no address, which `memcpy` does not take */
    return r;
}
static char *cm_cstr(CmStr s) {
    char *p = cm_alloc((size_t)s.len + 1);
    memcpy(p, s.ptr, (size_t)s.len);
    p[s.len] = 0;
    return p;
}

/* ---- formatting ---- */

/* The digits of `v` before `end`. Gives where they start. */
static char *cm_digits(char *end, uint64_t v) {
    do *--end = (char)('0' + v % 10); while (v /= 10);
    return end;
}
/* The text of a number in `b`, for what copies it at once: it has no count, and ends with `b`. */
#define CM_INT_ROOM 24
#define CM_FLOAT_ROOM 64
static CmStr cm_in_int(char *b, int64_t v) {
    char *end = b + CM_INT_ROOM, *p = cm_digits(end, v < 0 ? 0 - (uint64_t)v : (uint64_t)v);
    if (v < 0) *--p = '-';
    return (CmStr){ p, end - p, NULL };
}
static CmStr cm_in_uint(char *b, uint64_t v) {
    char *end = b + CM_INT_ROOM, *p = cm_digits(end, v);
    return (CmStr){ p, end - p, NULL };
}
static CmStr cm_fmt_int(int64_t v) {
    char b[CM_INT_ROOM];
    CmStr s = cm_in_int(b, v);
    return cm_str_from_buf(s.ptr, (size_t)s.len);
}
static CmStr cm_fmt_uint(uint64_t v) {
    char b[CM_INT_ROOM];
    CmStr s = cm_in_uint(b, v);
    return cm_str_from_buf(s.ptr, (size_t)s.len);
}
static CmStr cm_fmt_bool(bool v) { return v ? CM_S("true") : CM_S("false"); }

/* 10 to the power of -348, -340 and so on up to 340: the first 64 bits of each. */
static const uint64_t cm_tens[87] = {
    0xfa8fd5a0081c0288, 0xbaaee17fa23ebf76, 0x8b16fb203055ac76, 0xcf42894a5dce35ea, 0x9a6bb0aa55653b2d,
    0xe61acf033d1a45df, 0xab70fe17c79ac6ca, 0xff77b1fcbebcdc4f, 0xbe5691ef416bd60c, 0x8dd01fad907ffc3c,
    0xd3515c2831559a83, 0x9d71ac8fada6c9b5, 0xea9c227723ee8bcb, 0xaecc49914078536d, 0x823c12795db6ce57,
    0xc21094364dfb5637, 0x9096ea6f3848984f, 0xd77485cb25823ac7, 0xa086cfcd97bf97f4, 0xef340a98172aace5,
    0xb23867fb2a35b28e, 0x84c8d4dfd2c63f3b, 0xc5dd44271ad3cdba, 0x936b9fcebb25c996, 0xdbac6c247d62a584,
    0xa3ab66580d5fdaf6, 0xf3e2f893dec3f126, 0xb5b5ada8aaff80b8, 0x87625f056c7c4a8b, 0xc9bcff6034c13053,
    0x964e858c91ba2655, 0xdff9772470297ebd, 0xa6dfbd9fb8e5b88f, 0xf8a95fcf88747d94, 0xb94470938fa89bcf,
    0x8a08f0f8bf0f156b, 0xcdb02555653131b6, 0x993fe2c6d07b7fac, 0xe45c10c42a2b3b06, 0xaa242499697392d3,
    0xfd87b5f28300ca0e, 0xbce5086492111aeb, 0x8cbccc096f5088cc, 0xd1b71758e219652c, 0x9c40000000000000,
    0xe8d4a51000000000, 0xad78ebc5ac620000, 0x813f3978f8940984, 0xc097ce7bc90715b3, 0x8f7e32ce7bea5c70,
    0xd5d238a4abe98068, 0x9f4f2726179a2245, 0xed63a231d4c4fb27, 0xb0de65388cc8ada8, 0x83c7088e1aab65db,
    0xc45d1df942711d9a, 0x924d692ca61be758, 0xda01ee641a708dea, 0xa26da3999aef774a, 0xf209787bb47d6b85,
    0xb454e4a179dd1877, 0x865b86925b9bc5c2, 0xc83553c5c8965d3d, 0x952ab45cfa97a0b3, 0xde469fbd99a05fe3,
    0xa59bc234db398c25, 0xf6c69a72a3989f5c, 0xb7dcbf5354e9bece, 0x88fcf317f22241e2, 0xcc20ce9bd35c78a5,
    0x98165af37b2153df, 0xe2a0b5dc971f303a, 0xa8d9d1535ce3b396, 0xfb9b7cd9a4a7443c, 0xbb764c4ca7a44410,
    0x8bab8eefb6409c1a, 0xd01fef10a657842c, 0x9b10a4e5e9913129, 0xe7109bfba19c0c9d, 0xac2820d9623bf429,
    0x80444b5e7aa7cf85, 0xbf21e44003acdd2d, 0x8e679c2f5e44ff8f, 0xd433179d9c8cb841, 0x9e19db92b4e31ba9,
    0xeb96bf6ebadf77d9, 0xaf87023b9bf0ee6b,
};
/* The first 64 bits of a product, rounded. */
static uint64_t cm_high_product(uint64_t a, uint64_t b) {
    uint64_t m = 0xffffffff, ah = a >> 32, al = a & m, bh = b >> 32, bl = b & m;
    uint64_t middle = (al * bl >> 32) + (ah * bl & m) + (al * bh & m) + ((uint64_t)1 << 31);
    return ah * bh + (ah * bl >> 32) + (al * bh >> 32) + (middle >> 32);
}
/* The fewest digits that read back as `f * 2^e`, and the closest of those: Grisu3, by Florian Loitsch ("Printing
 * Floating-Point Numbers Quickly and Accurately with Integers", 2010). It calculates with 64 bits and knows how wrong
 * that can be: where it cannot tell, about once in 200, it gives 0. Not for powers of two, whose neighbors have
 * different distances. The digits stand for a whole number times 10 to the power of `*ten`. */
static int cm_fmt_quick(char *digits, int *ten, uint64_t f, int e) {
    /* The number and the middles between it and its neighbors, with 64 bits. */
    uint64_t high = 2 * f + 1, low = 2 * f - 1;
    f *= 2;
    e--;
    while (!(high >> 63)) { high <<= 1; low <<= 1; f <<= 1; e--; }
    /* Times a power of ten, so that the exponent is between -60 and -32. */
    int k = (int)ceil((-61 - e) * 0.30102999566398114), i = (347 + k) / 8 + 1;
    k = 8 * i - 348;
    f = cm_high_product(f, cm_tens[i]);
    high = cm_high_product(high, cm_tens[i]) + 1;
    low = cm_high_product(low, cm_tens[i]) - 1;
    /* The powers have the exponent (k * 217706 >> 16) - 63; `>>` of a negative number is not the same everywhere. */
    int shift = -(e + (k * 217706 + (1 << 28)) / 65536 - 4096 - 63 + 64);
    uint64_t one = (uint64_t)1 << shift, whole = high >> shift, part = high & (one - 1);
    uint64_t range = high - low, to = high - f, unit = 1, rest, place, by = 1;
    int n = 0, left = 1;
    while (whole / by >= 10) { by *= 10; left++; }
    for (;;) {
        if (left > 0) {
            digits[n++] = (char)('0' + whole / by);
            whole %= by;
            rest = (whole << shift) + part;
            place = by << shift;
            by /= 10;
        } else {
            part *= 10; unit *= 10; range *= 10;
            digits[n++] = (char)('0' + (part >> shift));
            part &= one - 1;
            rest = part;
            place = one;
        }
        left--;
        if (rest < range) break;
    }
    *ten = left - k;
    /* As close to the number as this many digits come, whichever way the errors go. */
    uint64_t near = to * unit - unit, far = to * unit + unit;
    while (rest < near && range - rest >= place && (rest + place < near || near - rest >= rest + place - near)) {
        digits[n - 1]--;
        rest += place;
    }
    if (rest < far && range - rest >= place && (rest + place < far || far - rest > rest + place - far)) return 0;
    return 2 * unit <= rest && rest <= range - 4 * unit ? n : 0;
}
/* The C library writes and reads the decimal point of the program's locale, which a program around a library may have set. Here
 * `text` gets a `.` for it. */
static void cm_fmt_point(char *text) {
    const char *point = localeconv()->decimal_point;
    if (point[0] == '.' || !point[0]) return;
    char *at = strstr(text, point);
    if (!at) return;
    size_t n = strlen(point);
    *at = '.';
    memmove(at + 1, at + n, strlen(at + n) + 1);
}
/* Writes `x` with `p` digits. Whether that reads back as the same number, or with `single` as the same `float`. */
static bool cm_fmt_reads(char *buf, size_t size, int p, double x, bool single) {
    snprintf(buf, size, "%.*e", p - 1, x);
    return single ? strtof(buf, NULL) == (float)x : strtod(buf, NULL) == x;
}
/* The fewest digits that read back as `x`, which is more than 0. They stand for a whole number times 10 to the power
 * of `*ten`. */
static int cm_fmt_few(char *digits, int *ten, double x, bool single) {
    uint64_t f;
    int e;
    if (single) {
        float y = (float)x;
        uint32_t bits;
        memcpy(&bits, &y, sizeof bits);
        f = bits & 0x7fffff;
        e = (int)(bits >> 23);
        if (e) f |= 0x800000; else e = 1;
        e -= 150;
    } else {
        memcpy(&f, &x, sizeof f);
        e = (int)(f >> 52);
        f &= 0xfffffffffffff;
        if (e) f |= 0x10000000000000; else e = 1;
        e -= 1075;
    }
    if (f & (f - 1)) {
        int n = cm_fmt_quick(digits, ten, f, e);
        if (n) return n;
    }
    char buf[64];
    int p = 1, most = single ? 9 : 17;
    while (p < most && !cm_fmt_reads(buf, sizeof buf, p, x, single)) p++;
    if (p == most) cm_fmt_reads(buf, sizeof buf, p, x, single);
    cm_fmt_point(buf);
    digits[0] = buf[0];
    memcpy(digits + 1, buf + 2, (size_t)p - 1);
    *ten = atoi(strchr(buf, 'e') + 1) - (p - 1);
    return p;
}

/* Shortest text that reads back as the same number; always has a `.` or exponent. */
static CmStr cm_in_any(char *out, double x, bool single) {
    if (isnan(x)) return CM_S("NaN");
    if (isinf(x)) return x > 0 ? CM_S("inf") : CM_S("-inf");
    if (x == 0) return signbit(x) ? CM_S("-0.0") : CM_S("0.0");
    char digits[32], *o = out;
    int ten, n = cm_fmt_few(digits, &ten, fabs(x), single), first = ten + n - 1;
    if (x < 0) *o++ = '-';
    if (first < -5 || first >= 17) {
        *o++ = digits[0];
        if (n > 1) *o++ = '.';
        for (int i = 1; i < n; i++) *o++ = digits[i];
        o += snprintf(o, 16, "e%d", first);
    } else if (ten < 0) {
        for (int i = first < 0 ? first : 0; i < n; i++) {
            *o++ = i < 0 ? '0' : digits[i];
            if (i == first) *o++ = '.';
        }
    } else {
        for (int i = 0; i < n; i++) *o++ = digits[i];
        for (int i = 0; i < ten; i++) *o++ = '0';
        /* A larger whole number is shown as it is, not with zeros for the digits that it does not need. */
        if (fabs(x) >= 9007199254740992.0) {
            if (single) {
                *o = 0;
                x = strtod(out, NULL);
            }
            o = out + snprintf(out, CM_FLOAT_ROOM, "%.0f", x);
        }
        *o++ = '.';
        *o++ = '0';
    }
    return (CmStr){ out, o - out, NULL };
}
static CmStr cm_in_float(char *b, double x) { return cm_in_any(b, x, false); }
static CmStr cm_in_float32(char *b, float x) { return cm_in_any(b, x, true); }
static CmStr cm_fmt_any(double x, bool single) {
    char b[CM_FLOAT_ROOM];
    CmStr s = cm_in_any(b, x, single);
    return s.ptr == b ? cm_str_from_buf(b, (size_t)s.len) : s;
}
static CmStr cm_fmt_float(double x) { return cm_fmt_any(x, false); }
static CmStr cm_fmt_float32(float x) { return cm_fmt_any(x, true); }

/* ---- values with a format: `"{x:>8.2}"` ---- */

/* The lowest two bits are the side of the value: 0 if none is given, 1 left, 2 right, 3 middle. */
#define CM_FORM_ZEROS 4
#define CM_FORM_HEX 8
#define CM_FORM_CAPITALS 16
#define CM_FORM_DIGITS 32
#define CM_FORM_MOST 1000 /* the widest value and the most digits */

/* `n` bytes of text that take `shown` places, and are on `side` if nothing else is asked. The
   first `sign` bytes stay before the zeros. */
static CmStr cm_format_pad(const char *text, size_t n, size_t shown, size_t sign, int side, int64_t form, int64_t width) {
    size_t more = (size_t)width > shown ? (size_t)width - shown : 0;
    if (!more) return cm_str_from_buf(text, n);
    if (form & 3) side = (int)(form & 3);
    char *p;
    CmStr r = cm_str_new((int64_t)(n + more), &p);
    if (form & CM_FORM_ZEROS) {
        memcpy(p, text, sign);
        memset(p + sign, '0', more);
        memcpy(p + sign + more, text + sign, n - sign);
        return r;
    }
    size_t before = side == 1 ? 0 : side == 2 ? more : more / 2;
    memset(p, ' ', before);
    if (n) memcpy(p + before, text, n);
    memset(p + before + n, ' ', more - before);
    return r;
}
static void cm_format_check(int64_t width, int64_t digits, int l, int c) {
    char msg[120];
    bool wide = width < 0 || width > CM_FORM_MOST;
    if (!wide && digits >= 0 && digits <= CM_FORM_MOST) return;
    snprintf(msg, sizeof msg, "a value cannot be written with a %s of %" PRId64 " (0 to %d)", wide ? "width" : "number of digits",
             wide ? width : digits, CM_FORM_MOST);
    cm_panic(l, c, msg);
}
static CmStr cm_format_text(CmStr s, int64_t form, int64_t width, int64_t digits, int l, int c) {
    cm_format_check(width, digits, l, c);
    size_t shown = 0;
    for (int64_t i = 0; i < s.len; i++) shown += ((unsigned char)s.ptr[i] & 0xC0) != 0x80;
    return cm_format_pad(s.ptr, (size_t)s.len, shown, 0, 1, form, width);
}
static CmStr cm_format_int(int64_t v, int64_t form, int64_t width, int64_t digits, int l, int c) {
    char buf[32];
    cm_format_check(width, digits, l, c);
    size_t n = (size_t)snprintf(buf, sizeof buf, "%" PRId64, v);
    return cm_format_pad(buf, n, n, v < 0, 2, form, width);
}
static CmStr cm_format_uint(uint64_t v, int64_t form, int64_t width, int64_t digits, int l, int c) {
    char buf[32];
    cm_format_check(width, digits, l, c);
    size_t n = (size_t)(form & CM_FORM_HEX ? snprintf(buf, sizeof buf, "%" PRIx64, v)
        : form & CM_FORM_CAPITALS ? snprintf(buf, sizeof buf, "%" PRIX64, v)
        : snprintf(buf, sizeof buf, "%" PRIu64, v));
    return cm_format_pad(buf, n, n, 0, 2, form, width);
}
/* `plain` is the text without a format, which is used if no digits are given. */
static CmStr cm_format_number(double v, CmStr plain, int64_t form, int64_t width, int64_t digits) {
    char buf[CM_FORM_MOST + 320]; /* the largest number has 309 digits before the point */
    const char *text = plain.ptr;
    size_t n = (size_t)plain.len;
    if (!isfinite(v)) form &= ~(int64_t)CM_FORM_ZEROS;
    else if (form & CM_FORM_DIGITS) {
        snprintf(buf, sizeof buf, "%.*f", (int)digits, v);
        cm_fmt_point(buf);
        n = strlen(buf);
        text = buf;
    }
    CmStr r = cm_format_pad(text, n, n, n && text[0] == '-', 2, form, width);
    cm_release_String(plain);
    return r;
}
static CmStr cm_format_float(double v, int64_t form, int64_t width, int64_t digits, int l, int c) {
    cm_format_check(width, digits, l, c);
    return cm_format_number(v, form & CM_FORM_DIGITS && isfinite(v) ? CM_S("") : cm_fmt_float(v), form, width, digits);
}
static CmStr cm_format_float32(float v, int64_t form, int64_t width, int64_t digits, int l, int c) {
    cm_format_check(width, digits, l, c);
    return cm_format_number(v, form & CM_FORM_DIGITS && isfinite(v) ? CM_S("") : cm_fmt_float32(v), form, width, digits);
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
    int64_t i = s.len > 0 && (s.ptr[0] == '-' || s.ptr[0] == '+');
    bool minus = i && s.ptr[0] == '-';
    uint64_t v = 0, most = (uint64_t)INT64_MAX + minus;
    *out = 0;
    if (i == s.len) return false;
    for (; i < s.len; i++) {
        unsigned digit = (unsigned)(unsigned char)s.ptr[i] - '0';
        if (digit > 9 || v > (most - digit) / 10) return false;
        v = v * 10 + digit;
    }
    *out = (int64_t)(minus ? 0 - v : v);
    return true;
}
static bool cm_parse_word(CmStr s, int64_t i, const char *word) {
    int64_t n = (int64_t)strlen(word);
    if (s.len - i != n) return false;
    for (int64_t k = 0; k < n; k++) if ((s.ptr[i + k] | 32) != word[k]) return false;
    return true;
}
static bool cm_parse_float(CmStr s, double *out) {
    static const double tens[] = { 1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
        1e17, 1e18, 1e19, 1e20, 1e21, 1e22 };
    int64_t i = s.len > 0 && (s.ptr[0] == '-' || s.ptr[0] == '+'), digits = 0, point = -1;
    bool minus = i && s.ptr[0] == '-';
    uint64_t v = 0;
    *out = 0;
    for (; i < s.len; i++) {
        unsigned digit = (unsigned)(unsigned char)s.ptr[i] - '0';
        if (digit <= 9) {
            if (v <= UINT64_C(1) << 53) v = v * 10 + digit;
            digits++;
        } else if (s.ptr[i] == '.' && point < 0) point = i;
        else break;
    }
    if (!digits) {
        if (point >= 0) return false;
        bool none = cm_parse_word(s, i, "nan");
        if (!none && !cm_parse_word(s, i, "inf") && !cm_parse_word(s, i, "infinity")) return false;
        *out = none ? NAN : minus ? -INFINITY : INFINITY;
        return true;
    }
    int64_t places = point < 0 ? 0 : i - point - 1;
    if (i == s.len) {
        /* Both numbers are exact, so what comes out is the nearest one. */
        if (FLT_EVAL_METHOD == 0 && v <= UINT64_C(1) << 53 && places <= 22) {
            double x = (double)v / tens[places];
            *out = minus ? -x : x;
            return true;
        }
    } else {
        if ((s.ptr[i++] | 32) != 'e') return false;
        if (i < s.len && (s.ptr[i] == '-' || s.ptr[i] == '+')) i++;
        if (i == s.len) return false;
        for (; i < s.len; i++) if ((unsigned)(unsigned char)s.ptr[i] - '0' > 9) return false;
    }
    const char *dot = point < 0 ? "" : localeconv()->decimal_point;
    size_t n = strlen(dot), before = (size_t)(point < 0 ? s.len : point), after = point < 0 ? 0 : (size_t)(s.len - point - 1);
    char few[64], *z = before + n + after < sizeof few ? few : cm_alloc(before + n + after + 1);
    memcpy(z, s.ptr, before);
    memcpy(z + before, dot, n);
    if (after) memcpy(z + before + n, s.ptr + point + 1, after);
    z[before + n + after] = 0;
    *out = strtod(z, NULL);
    if (z != few) cm_free(z);
    return true;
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
    cm_release_String(v);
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

/* A closure that is only called while the function around it runs has its environment there, not in memory of its own.
 * This is added to its count. */
#define CM_HERE ((int64_t)1 << 62)
typedef struct CmEnv { int64_t rc; void (*drop)(struct CmEnv *); } CmEnv;
typedef void (*CmCode)(void);
typedef struct { CmCode code; CmEnv *env; } CmFn;

/* ---- arrays ----
 * The bodies of functions for one type of array, which only the programs that need them have. The names of what they
 * use are given, so that they are in the text of the program: see `parts.rs`. */

/* Room for `more` items behind those of `*p`. */
#define CM_ARRAY_RESERVE(A, p, more, unique, alloc) \
    unique(p); \
    int64_t len = CM_ALEN(*p), cap = *p ? (*p)->cap : 0; \
    if (more <= cap - len) return; \
    A a = alloc(len + more > 2 * cap ? len + more : 2 * cap); \
    if (*p) { \
        memcpy(a->data, (*p)->data, (size_t)len * sizeof *a->data); \
        a->len = len; \
        cm_free(*p); \
    } \
    *p = a;

/* Sorts the `n` items at `x`, those that are equal in the order that they had, and puts them at `y` if `in_y`. `part`
 * is the function itself: one half after the other, so that what is compared stays in the processor's cache. */
#define CM_ARRAY_SORT_PART(T, x, y, n, in_y, f, part) \
    bool (*before)(CmEnv *, T, T) = (bool (*)(CmEnv *, T, T))f.code; \
    if (n <= 8) { \
        for (int64_t i = 1; i < n; i++) { \
            T item = x[i]; \
            int64_t j = i; \
            for (; j > 0 && before(f.env, item, x[j - 1]); j--) x[j] = x[j - 1]; \
            x[j] = item; \
        } \
        if (in_y) memcpy(y, x, (size_t)n * sizeof(T)); \
        return; \
    } \
    int64_t half = n / 2, i = 0, j = half, k = 0; \
    part(x, y, half, !in_y, f); \
    part(x + half, y + half, n - half, !in_y, f); \
    T *from = in_y ? x : y, *to = in_y ? y : x; \
    if (before(f.env, from[half], from[half - 1])) { \
        while (i < half && j < n) { \
            if (before(f.env, from[j], from[i])) to[k++] = from[j++]; else to[k++] = from[i++]; \
        } \
    } \
    memcpy(to + k, from + i, (size_t)(half - i) * sizeof(T)); \
    memcpy(to + k + (half - i), from + j, (size_t)(n - j) * sizeof(T));

/* Sorts `*p`. It stays as it is until the end, so nothing is lost when `f` panics; `*room` is what the items are
 * sorted in. */
#define CM_ARRAY_SORT(T, p, room, f, unique, alloc, part) \
    int64_t n = CM_ALEN(*p); \
    if (n < 2) return; \
    *room = alloc(2 * n); \
    T *x = (*room)->data; \
    memcpy(x, (*p)->data, (size_t)n * sizeof(T)); \
    part(x, x + n, n, false, f); \
    unique(p); \
    memcpy((*p)->data, x, (size_t)n * sizeof(T));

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
    if (!f.env) return;
    int64_t left = cm_dec(&f.env->rc);
    if (left == 0) cm_box_drop(f.env, cm_free_env);
    else if (left == CM_HERE) f.env->drop(f.env);
}

#ifdef CM_LIBRARY
CM_LOSE cm_lose_Fn(CmKeep *k) { if (k->on) cm_release_Fn(*(CmFn *)k->at); }
#endif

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
#ifdef CM_LIBRARY
CM_LOSE cm_lose_Dyn(CmKeep *k) { if (k->on) cm_release_Dyn(*(CmDyn *)k->at); }
#endif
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
CM_STATE(CM_TLS int cm_hash_level, = 0)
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
CM_STATE(CM_TLS CmLater *cm_later, = NULL)
CM_STATE(CM_TLS size_t cm_later_len, = 0)
CM_STATE(CM_TLS size_t cm_later_cap, = 0)
CM_STATE(CM_TLS int cm_deep_level, = 0)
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
static void cm_print_float32(float v) { CmStr s = cm_fmt_float32(v); cm_print_str(s); cm_release_String(s); }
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
static inline int64_t cm_f___str_char_len(CmStr s, int64_t i) {
    unsigned char b = (unsigned char)s.ptr[i];
    int64_t n = b < 0xC0 ? 1 : b < 0xE0 ? 2 : b < 0xF0 ? 3 : 4;
    if (i + n > s.len) return 1;
    for (int64_t k = 1; k < n; k++) if (((unsigned char)s.ptr[i + k] & 0xC0) != 0x80) return 1;
    return n;
}
/* Tables of Unicode 17.0.0, made from the data of Rust's `char`. */
static const uint32_t cm_uni_letter[1522] = {
    0x41,0x5A, 0x61,0x7A, 0xAA,0xAA, 0xB5,0xB5, 0xBA,0xBA, 0xC0,0xD6, 0xD8,0xF6, 0xF8,0x2C1,
    0x2C6,0x2D1, 0x2E0,0x2E4, 0x2EC,0x2EC, 0x2EE,0x2EE, 0x345,0x345, 0x363,0x374, 0x376,0x377, 0x37A,0x37D,
    0x37F,0x37F, 0x386,0x386, 0x388,0x38A, 0x38C,0x38C, 0x38E,0x3A1, 0x3A3,0x3F5, 0x3F7,0x481, 0x48A,0x52F,
    0x531,0x556, 0x559,0x559, 0x560,0x588, 0x5B0,0x5BD, 0x5BF,0x5BF, 0x5C1,0x5C2, 0x5C4,0x5C5, 0x5C7,0x5C7,
    0x5D0,0x5EA, 0x5EF,0x5F2, 0x610,0x61A, 0x620,0x657, 0x659,0x65F, 0x66E,0x6D3, 0x6D5,0x6DC, 0x6E1,0x6E8,
    0x6ED,0x6EF, 0x6FA,0x6FC, 0x6FF,0x6FF, 0x710,0x73F, 0x74D,0x7B1, 0x7CA,0x7EA, 0x7F4,0x7F5, 0x7FA,0x7FA,
    0x800,0x817, 0x81A,0x82C, 0x840,0x858, 0x860,0x86A, 0x870,0x887, 0x889,0x88F, 0x897,0x897, 0x8A0,0x8C9,
    0x8D4,0x8DF, 0x8E3,0x8E9, 0x8F0,0x93B, 0x93D,0x94C, 0x94E,0x950, 0x955,0x963, 0x971,0x983, 0x985,0x98C,
    0x98F,0x990, 0x993,0x9A8, 0x9AA,0x9B0, 0x9B2,0x9B2, 0x9B6,0x9B9, 0x9BD,0x9C4, 0x9C7,0x9C8, 0x9CB,0x9CC,
    0x9CE,0x9CE, 0x9D7,0x9D7, 0x9DC,0x9DD, 0x9DF,0x9E3, 0x9F0,0x9F1, 0x9FC,0x9FC, 0xA01,0xA03, 0xA05,0xA0A,
    0xA0F,0xA10, 0xA13,0xA28, 0xA2A,0xA30, 0xA32,0xA33, 0xA35,0xA36, 0xA38,0xA39, 0xA3E,0xA42, 0xA47,0xA48,
    0xA4B,0xA4C, 0xA51,0xA51, 0xA59,0xA5C, 0xA5E,0xA5E, 0xA70,0xA75, 0xA81,0xA83, 0xA85,0xA8D, 0xA8F,0xA91,
    0xA93,0xAA8, 0xAAA,0xAB0, 0xAB2,0xAB3, 0xAB5,0xAB9, 0xABD,0xAC5, 0xAC7,0xAC9, 0xACB,0xACC, 0xAD0,0xAD0,
    0xAE0,0xAE3, 0xAF9,0xAFC, 0xB01,0xB03, 0xB05,0xB0C, 0xB0F,0xB10, 0xB13,0xB28, 0xB2A,0xB30, 0xB32,0xB33,
    0xB35,0xB39, 0xB3D,0xB44, 0xB47,0xB48, 0xB4B,0xB4C, 0xB56,0xB57, 0xB5C,0xB5D, 0xB5F,0xB63, 0xB71,0xB71,
    0xB82,0xB83, 0xB85,0xB8A, 0xB8E,0xB90, 0xB92,0xB95, 0xB99,0xB9A, 0xB9C,0xB9C, 0xB9E,0xB9F, 0xBA3,0xBA4,
    0xBA8,0xBAA, 0xBAE,0xBB9, 0xBBE,0xBC2, 0xBC6,0xBC8, 0xBCA,0xBCC, 0xBD0,0xBD0, 0xBD7,0xBD7, 0xC00,0xC0C,
    0xC0E,0xC10, 0xC12,0xC28, 0xC2A,0xC39, 0xC3D,0xC44, 0xC46,0xC48, 0xC4A,0xC4C, 0xC55,0xC56, 0xC58,0xC5A,
    0xC5C,0xC5D, 0xC60,0xC63, 0xC80,0xC83, 0xC85,0xC8C, 0xC8E,0xC90, 0xC92,0xCA8, 0xCAA,0xCB3, 0xCB5,0xCB9,
    0xCBD,0xCC4, 0xCC6,0xCC8, 0xCCA,0xCCC, 0xCD5,0xCD6, 0xCDC,0xCDE, 0xCE0,0xCE3, 0xCF1,0xCF3, 0xD00,0xD0C,
    0xD0E,0xD10, 0xD12,0xD3A, 0xD3D,0xD44, 0xD46,0xD48, 0xD4A,0xD4C, 0xD4E,0xD4E, 0xD54,0xD57, 0xD5F,0xD63,
    0xD7A,0xD7F, 0xD81,0xD83, 0xD85,0xD96, 0xD9A,0xDB1, 0xDB3,0xDBB, 0xDBD,0xDBD, 0xDC0,0xDC6, 0xDCF,0xDD4,
    0xDD6,0xDD6, 0xDD8,0xDDF, 0xDF2,0xDF3, 0xE01,0xE3A, 0xE40,0xE46, 0xE4D,0xE4D, 0xE81,0xE82, 0xE84,0xE84,
    0xE86,0xE8A, 0xE8C,0xEA3, 0xEA5,0xEA5, 0xEA7,0xEB9, 0xEBB,0xEBD, 0xEC0,0xEC4, 0xEC6,0xEC6, 0xECD,0xECD,
    0xEDC,0xEDF, 0xF00,0xF00, 0xF40,0xF47, 0xF49,0xF6C, 0xF71,0xF83, 0xF88,0xF97, 0xF99,0xFBC, 0x1000,0x1036,
    0x1038,0x1038, 0x103B,0x103F, 0x1050,0x108F, 0x109A,0x109D, 0x10A0,0x10C5, 0x10C7,0x10C7, 0x10CD,0x10CD, 0x10D0,0x10FA,
    0x10FC,0x1248, 0x124A,0x124D, 0x1250,0x1256, 0x1258,0x1258, 0x125A,0x125D, 0x1260,0x1288, 0x128A,0x128D, 0x1290,0x12B0,
    0x12B2,0x12B5, 0x12B8,0x12BE, 0x12C0,0x12C0, 0x12C2,0x12C5, 0x12C8,0x12D6, 0x12D8,0x1310, 0x1312,0x1315, 0x1318,0x135A,
    0x1380,0x138F, 0x13A0,0x13F5, 0x13F8,0x13FD, 0x1401,0x166C, 0x166F,0x167F, 0x1681,0x169A, 0x16A0,0x16EA, 0x16EE,0x16F8,
    0x1700,0x1713, 0x171F,0x1733, 0x1740,0x1753, 0x1760,0x176C, 0x176E,0x1770, 0x1772,0x1773, 0x1780,0x17B3, 0x17B6,0x17C8,
    0x17D7,0x17D7, 0x17DC,0x17DC, 0x1820,0x1878, 0x1880,0x18AA, 0x18B0,0x18F5, 0x1900,0x191E, 0x1920,0x192B, 0x1930,0x1938,
    0x1950,0x196D, 0x1970,0x1974, 0x1980,0x19AB, 0x19B0,0x19C9, 0x1A00,0x1A1B, 0x1A20,0x1A5E, 0x1A61,0x1A74, 0x1AA7,0x1AA7,
    0x1ABF,0x1AC0, 0x1ACC,0x1ACE, 0x1B00,0x1B33, 0x1B35,0x1B43, 0x1B45,0x1B4C, 0x1B80,0x1BA9, 0x1BAC,0x1BAF, 0x1BBA,0x1BE5,
    0x1BE7,0x1BF1, 0x1C00,0x1C36, 0x1C4D,0x1C4F, 0x1C5A,0x1C7D, 0x1C80,0x1C8A, 0x1C90,0x1CBA, 0x1CBD,0x1CBF, 0x1CE9,0x1CEC,
    0x1CEE,0x1CF3, 0x1CF5,0x1CF6, 0x1CFA,0x1CFA, 0x1D00,0x1DBF, 0x1DD3,0x1DF4, 0x1E00,0x1F15, 0x1F18,0x1F1D, 0x1F20,0x1F45,
    0x1F48,0x1F4D, 0x1F50,0x1F57, 0x1F59,0x1F59, 0x1F5B,0x1F5B, 0x1F5D,0x1F5D, 0x1F5F,0x1F7D, 0x1F80,0x1FB4, 0x1FB6,0x1FBC,
    0x1FBE,0x1FBE, 0x1FC2,0x1FC4, 0x1FC6,0x1FCC, 0x1FD0,0x1FD3, 0x1FD6,0x1FDB, 0x1FE0,0x1FEC, 0x1FF2,0x1FF4, 0x1FF6,0x1FFC,
    0x2071,0x2071, 0x207F,0x207F, 0x2090,0x209C, 0x2102,0x2102, 0x2107,0x2107, 0x210A,0x2113, 0x2115,0x2115, 0x2119,0x211D,
    0x2124,0x2124, 0x2126,0x2126, 0x2128,0x2128, 0x212A,0x212D, 0x212F,0x2139, 0x213C,0x213F, 0x2145,0x2149, 0x214E,0x214E,
    0x2160,0x2188, 0x24B6,0x24E9, 0x2C00,0x2CE4, 0x2CEB,0x2CEE, 0x2CF2,0x2CF3, 0x2D00,0x2D25, 0x2D27,0x2D27, 0x2D2D,0x2D2D,
    0x2D30,0x2D67, 0x2D6F,0x2D6F, 0x2D80,0x2D96, 0x2DA0,0x2DA6, 0x2DA8,0x2DAE, 0x2DB0,0x2DB6, 0x2DB8,0x2DBE, 0x2DC0,0x2DC6,
    0x2DC8,0x2DCE, 0x2DD0,0x2DD6, 0x2DD8,0x2DDE, 0x2DE0,0x2DFF, 0x2E2F,0x2E2F, 0x3005,0x3007, 0x3021,0x3029, 0x3031,0x3035,
    0x3038,0x303C, 0x3041,0x3096, 0x309D,0x309F, 0x30A1,0x30FA, 0x30FC,0x30FF, 0x3105,0x312F, 0x3131,0x318E, 0x31A0,0x31BF,
    0x31F0,0x31FF, 0x3400,0x4DBF, 0x4E00,0xA48C, 0xA4D0,0xA4FD, 0xA500,0xA60C, 0xA610,0xA61F, 0xA62A,0xA62B, 0xA640,0xA66E,
    0xA674,0xA67B, 0xA67F,0xA6EF, 0xA717,0xA71F, 0xA722,0xA788, 0xA78B,0xA7DC, 0xA7F1,0xA805, 0xA807,0xA827, 0xA840,0xA873,
    0xA880,0xA8C3, 0xA8C5,0xA8C5, 0xA8F2,0xA8F7, 0xA8FB,0xA8FB, 0xA8FD,0xA8FF, 0xA90A,0xA92A, 0xA930,0xA952, 0xA960,0xA97C,
    0xA980,0xA9B2, 0xA9B4,0xA9BF, 0xA9CF,0xA9CF, 0xA9E0,0xA9EF, 0xA9FA,0xA9FE, 0xAA00,0xAA36, 0xAA40,0xAA4D, 0xAA60,0xAA76,
    0xAA7A,0xAABE, 0xAAC0,0xAAC0, 0xAAC2,0xAAC2, 0xAADB,0xAADD, 0xAAE0,0xAAEF, 0xAAF2,0xAAF5, 0xAB01,0xAB06, 0xAB09,0xAB0E,
    0xAB11,0xAB16, 0xAB20,0xAB26, 0xAB28,0xAB2E, 0xAB30,0xAB5A, 0xAB5C,0xAB69, 0xAB70,0xABEA, 0xAC00,0xD7A3, 0xD7B0,0xD7C6,
    0xD7CB,0xD7FB, 0xF900,0xFA6D, 0xFA70,0xFAD9, 0xFB00,0xFB06, 0xFB13,0xFB17, 0xFB1D,0xFB28, 0xFB2A,0xFB36, 0xFB38,0xFB3C,
    0xFB3E,0xFB3E, 0xFB40,0xFB41, 0xFB43,0xFB44, 0xFB46,0xFBB1, 0xFBD3,0xFD3D, 0xFD50,0xFD8F, 0xFD92,0xFDC7, 0xFDF0,0xFDFB,
    0xFE70,0xFE74, 0xFE76,0xFEFC, 0xFF21,0xFF3A, 0xFF41,0xFF5A, 0xFF66,0xFFBE, 0xFFC2,0xFFC7, 0xFFCA,0xFFCF, 0xFFD2,0xFFD7,
    0xFFDA,0xFFDC, 0x10000,0x1000B, 0x1000D,0x10026, 0x10028,0x1003A, 0x1003C,0x1003D, 0x1003F,0x1004D, 0x10050,0x1005D, 0x10080,0x100FA,
    0x10140,0x10174, 0x10280,0x1029C, 0x102A0,0x102D0, 0x10300,0x1031F, 0x1032D,0x1034A, 0x10350,0x1037A, 0x10380,0x1039D, 0x103A0,0x103C3,
    0x103C8,0x103CF, 0x103D1,0x103D5, 0x10400,0x1049D, 0x104B0,0x104D3, 0x104D8,0x104FB, 0x10500,0x10527, 0x10530,0x10563, 0x10570,0x1057A,
    0x1057C,0x1058A, 0x1058C,0x10592, 0x10594,0x10595, 0x10597,0x105A1, 0x105A3,0x105B1, 0x105B3,0x105B9, 0x105BB,0x105BC, 0x105C0,0x105F3,
    0x10600,0x10736, 0x10740,0x10755, 0x10760,0x10767, 0x10780,0x10785, 0x10787,0x107B0, 0x107B2,0x107BA, 0x10800,0x10805, 0x10808,0x10808,
    0x1080A,0x10835, 0x10837,0x10838, 0x1083C,0x1083C, 0x1083F,0x10855, 0x10860,0x10876, 0x10880,0x1089E, 0x108E0,0x108F2, 0x108F4,0x108F5,
    0x10900,0x10915, 0x10920,0x10939, 0x10940,0x10959, 0x10980,0x109B7, 0x109BE,0x109BF, 0x10A00,0x10A03, 0x10A05,0x10A06, 0x10A0C,0x10A13,
    0x10A15,0x10A17, 0x10A19,0x10A35, 0x10A60,0x10A7C, 0x10A80,0x10A9C, 0x10AC0,0x10AC7, 0x10AC9,0x10AE4, 0x10B00,0x10B35, 0x10B40,0x10B55,
    0x10B60,0x10B72, 0x10B80,0x10B91, 0x10C00,0x10C48, 0x10C80,0x10CB2, 0x10CC0,0x10CF2, 0x10D00,0x10D27, 0x10D4A,0x10D65, 0x10D69,0x10D69,
    0x10D6F,0x10D85, 0x10E80,0x10EA9, 0x10EAB,0x10EAC, 0x10EB0,0x10EB1, 0x10EC2,0x10EC7, 0x10EFA,0x10EFC, 0x10F00,0x10F1C, 0x10F27,0x10F27,
    0x10F30,0x10F45, 0x10F70,0x10F81, 0x10FB0,0x10FC4, 0x10FE0,0x10FF6, 0x11000,0x11045, 0x11071,0x11075, 0x11080,0x110B8, 0x110C2,0x110C2,
    0x110D0,0x110E8, 0x11100,0x11132, 0x11144,0x11147, 0x11150,0x11172, 0x11176,0x11176, 0x11180,0x111BF, 0x111C1,0x111C4, 0x111CE,0x111CF,
    0x111DA,0x111DA, 0x111DC,0x111DC, 0x11200,0x11211, 0x11213,0x11234, 0x11237,0x11237, 0x1123E,0x11241, 0x11280,0x11286, 0x11288,0x11288,
    0x1128A,0x1128D, 0x1128F,0x1129D, 0x1129F,0x112A8, 0x112B0,0x112E8, 0x11300,0x11303, 0x11305,0x1130C, 0x1130F,0x11310, 0x11313,0x11328,
    0x1132A,0x11330, 0x11332,0x11333, 0x11335,0x11339, 0x1133D,0x11344, 0x11347,0x11348, 0x1134B,0x1134C, 0x11350,0x11350, 0x11357,0x11357,
    0x1135D,0x11363, 0x11380,0x11389, 0x1138B,0x1138B, 0x1138E,0x1138E, 0x11390,0x113B5, 0x113B7,0x113C0, 0x113C2,0x113C2, 0x113C5,0x113C5,
    0x113C7,0x113CA, 0x113CC,0x113CD, 0x113D1,0x113D1, 0x113D3,0x113D3, 0x11400,0x11441, 0x11443,0x11445, 0x11447,0x1144A, 0x1145F,0x11461,
    0x11480,0x114C1, 0x114C4,0x114C5, 0x114C7,0x114C7, 0x11580,0x115B5, 0x115B8,0x115BE, 0x115D8,0x115DD, 0x11600,0x1163E, 0x11640,0x11640,
    0x11644,0x11644, 0x11680,0x116B5, 0x116B8,0x116B8, 0x11700,0x1171A, 0x1171D,0x1172A, 0x11740,0x11746, 0x11800,0x11838, 0x118A0,0x118DF,
    0x118FF,0x11906, 0x11909,0x11909, 0x1190C,0x11913, 0x11915,0x11916, 0x11918,0x11935, 0x11937,0x11938, 0x1193B,0x1193C, 0x1193F,0x11942,
    0x119A0,0x119A7, 0x119AA,0x119D7, 0x119DA,0x119DF, 0x119E1,0x119E1, 0x119E3,0x119E4, 0x11A00,0x11A32, 0x11A35,0x11A3E, 0x11A50,0x11A97,
    0x11A9D,0x11A9D, 0x11AB0,0x11AF8, 0x11B60,0x11B67, 0x11BC0,0x11BE0, 0x11C00,0x11C08, 0x11C0A,0x11C36, 0x11C38,0x11C3E, 0x11C40,0x11C40,
    0x11C72,0x11C8F, 0x11C92,0x11CA7, 0x11CA9,0x11CB6, 0x11D00,0x11D06, 0x11D08,0x11D09, 0x11D0B,0x11D36, 0x11D3A,0x11D3A, 0x11D3C,0x11D3D,
    0x11D3F,0x11D41, 0x11D43,0x11D43, 0x11D46,0x11D47, 0x11D60,0x11D65, 0x11D67,0x11D68, 0x11D6A,0x11D8E, 0x11D90,0x11D91, 0x11D93,0x11D96,
    0x11D98,0x11D98, 0x11DB0,0x11DDB, 0x11EE0,0x11EF6, 0x11F00,0x11F10, 0x11F12,0x11F3A, 0x11F3E,0x11F40, 0x11FB0,0x11FB0, 0x12000,0x12399,
    0x12400,0x1246E, 0x12480,0x12543, 0x12F90,0x12FF0, 0x13000,0x1342F, 0x13441,0x13446, 0x13460,0x143FA, 0x14400,0x14646, 0x16100,0x1612E,
    0x16800,0x16A38, 0x16A40,0x16A5E, 0x16A70,0x16ABE, 0x16AD0,0x16AED, 0x16B00,0x16B2F, 0x16B40,0x16B43, 0x16B63,0x16B77, 0x16B7D,0x16B8F,
    0x16D40,0x16D6C, 0x16E40,0x16E7F, 0x16EA0,0x16EB8, 0x16EBB,0x16ED3, 0x16F00,0x16F4A, 0x16F4F,0x16F87, 0x16F8F,0x16F9F, 0x16FE0,0x16FE1,
    0x16FE3,0x16FE3, 0x16FF0,0x16FF6, 0x17000,0x18CD5, 0x18CFF,0x18D1E, 0x18D80,0x18DF2, 0x1AFF0,0x1AFF3, 0x1AFF5,0x1AFFB, 0x1AFFD,0x1AFFE,
    0x1B000,0x1B122, 0x1B132,0x1B132, 0x1B150,0x1B152, 0x1B155,0x1B155, 0x1B164,0x1B167, 0x1B170,0x1B2FB, 0x1BC00,0x1BC6A, 0x1BC70,0x1BC7C,
    0x1BC80,0x1BC88, 0x1BC90,0x1BC99, 0x1BC9E,0x1BC9E, 0x1D400,0x1D454, 0x1D456,0x1D49C, 0x1D49E,0x1D49F, 0x1D4A2,0x1D4A2, 0x1D4A5,0x1D4A6,
    0x1D4A9,0x1D4AC, 0x1D4AE,0x1D4B9, 0x1D4BB,0x1D4BB, 0x1D4BD,0x1D4C3, 0x1D4C5,0x1D505, 0x1D507,0x1D50A, 0x1D50D,0x1D514, 0x1D516,0x1D51C,
    0x1D51E,0x1D539, 0x1D53B,0x1D53E, 0x1D540,0x1D544, 0x1D546,0x1D546, 0x1D54A,0x1D550, 0x1D552,0x1D6A5, 0x1D6A8,0x1D6C0, 0x1D6C2,0x1D6DA,
    0x1D6DC,0x1D6FA, 0x1D6FC,0x1D714, 0x1D716,0x1D734, 0x1D736,0x1D74E, 0x1D750,0x1D76E, 0x1D770,0x1D788, 0x1D78A,0x1D7A8, 0x1D7AA,0x1D7C2,
    0x1D7C4,0x1D7CB, 0x1DF00,0x1DF1E, 0x1DF25,0x1DF2A, 0x1E000,0x1E006, 0x1E008,0x1E018, 0x1E01B,0x1E021, 0x1E023,0x1E024, 0x1E026,0x1E02A,
    0x1E030,0x1E06D, 0x1E08F,0x1E08F, 0x1E100,0x1E12C, 0x1E137,0x1E13D, 0x1E14E,0x1E14E, 0x1E290,0x1E2AD, 0x1E2C0,0x1E2EB, 0x1E4D0,0x1E4EB,
    0x1E5D0,0x1E5ED, 0x1E5F0,0x1E5F0, 0x1E6C0,0x1E6DE, 0x1E6E0,0x1E6F5, 0x1E6FE,0x1E6FF, 0x1E7E0,0x1E7E6, 0x1E7E8,0x1E7EB, 0x1E7ED,0x1E7EE,
    0x1E7F0,0x1E7FE, 0x1E800,0x1E8C4, 0x1E900,0x1E943, 0x1E947,0x1E947, 0x1E94B,0x1E94B, 0x1EE00,0x1EE03, 0x1EE05,0x1EE1F, 0x1EE21,0x1EE22,
    0x1EE24,0x1EE24, 0x1EE27,0x1EE27, 0x1EE29,0x1EE32, 0x1EE34,0x1EE37, 0x1EE39,0x1EE39, 0x1EE3B,0x1EE3B, 0x1EE42,0x1EE42, 0x1EE47,0x1EE47,
    0x1EE49,0x1EE49, 0x1EE4B,0x1EE4B, 0x1EE4D,0x1EE4F, 0x1EE51,0x1EE52, 0x1EE54,0x1EE54, 0x1EE57,0x1EE57, 0x1EE59,0x1EE59, 0x1EE5B,0x1EE5B,
    0x1EE5D,0x1EE5D, 0x1EE5F,0x1EE5F, 0x1EE61,0x1EE62, 0x1EE64,0x1EE64, 0x1EE67,0x1EE6A, 0x1EE6C,0x1EE72, 0x1EE74,0x1EE77, 0x1EE79,0x1EE7C,
    0x1EE7E,0x1EE7E, 0x1EE80,0x1EE89, 0x1EE8B,0x1EE9B, 0x1EEA1,0x1EEA3, 0x1EEA5,0x1EEA9, 0x1EEAB,0x1EEBB, 0x1F130,0x1F149, 0x1F150,0x1F169,
    0x1F170,0x1F189, 0x20000,0x2A6DF, 0x2A700,0x2B81D, 0x2B820,0x2CEAD, 0x2CEB0,0x2EBE0, 0x2EBF0,0x2EE5D, 0x2F800,0x2FA1D, 0x30000,0x3134A,
    0x31350,0x33479,
};
static const uint32_t cm_uni_number[292] = {
    0x30,0x39, 0xB2,0xB3, 0xB9,0xB9, 0xBC,0xBE, 0x660,0x669, 0x6F0,0x6F9, 0x7C0,0x7C9, 0x966,0x96F,
    0x9E6,0x9EF, 0x9F4,0x9F9, 0xA66,0xA6F, 0xAE6,0xAEF, 0xB66,0xB6F, 0xB72,0xB77, 0xBE6,0xBF2, 0xC66,0xC6F,
    0xC78,0xC7E, 0xCE6,0xCEF, 0xD58,0xD5E, 0xD66,0xD78, 0xDE6,0xDEF, 0xE50,0xE59, 0xED0,0xED9, 0xF20,0xF33,
    0x1040,0x1049, 0x1090,0x1099, 0x1369,0x137C, 0x16EE,0x16F0, 0x17E0,0x17E9, 0x17F0,0x17F9, 0x1810,0x1819, 0x1946,0x194F,
    0x19D0,0x19DA, 0x1A80,0x1A89, 0x1A90,0x1A99, 0x1B50,0x1B59, 0x1BB0,0x1BB9, 0x1C40,0x1C49, 0x1C50,0x1C59, 0x2070,0x2070,
    0x2074,0x2079, 0x2080,0x2089, 0x2150,0x2182, 0x2185,0x2189, 0x2460,0x249B, 0x24EA,0x24FF, 0x2776,0x2793, 0x2CFD,0x2CFD,
    0x3007,0x3007, 0x3021,0x3029, 0x3038,0x303A, 0x3192,0x3195, 0x3220,0x3229, 0x3248,0x324F, 0x3251,0x325F, 0x3280,0x3289,
    0x32B1,0x32BF, 0xA620,0xA629, 0xA6E6,0xA6EF, 0xA830,0xA835, 0xA8D0,0xA8D9, 0xA900,0xA909, 0xA9D0,0xA9D9, 0xA9F0,0xA9F9,
    0xAA50,0xAA59, 0xABF0,0xABF9, 0xFF10,0xFF19, 0x10107,0x10133, 0x10140,0x10178, 0x1018A,0x1018B, 0x102E1,0x102FB, 0x10320,0x10323,
    0x10341,0x10341, 0x1034A,0x1034A, 0x103D1,0x103D5, 0x104A0,0x104A9, 0x10858,0x1085F, 0x10879,0x1087F, 0x108A7,0x108AF, 0x108FB,0x108FF,
    0x10916,0x1091B, 0x109BC,0x109BD, 0x109C0,0x109CF, 0x109D2,0x109FF, 0x10A40,0x10A48, 0x10A7D,0x10A7E, 0x10A9D,0x10A9F, 0x10AEB,0x10AEF,
    0x10B58,0x10B5F, 0x10B78,0x10B7F, 0x10BA9,0x10BAF, 0x10CFA,0x10CFF, 0x10D30,0x10D39, 0x10D40,0x10D49, 0x10E60,0x10E7E, 0x10F1D,0x10F26,
    0x10F51,0x10F54, 0x10FC5,0x10FCB, 0x11052,0x1106F, 0x110F0,0x110F9, 0x11136,0x1113F, 0x111D0,0x111D9, 0x111E1,0x111F4, 0x112F0,0x112F9,
    0x11450,0x11459, 0x114D0,0x114D9, 0x11650,0x11659, 0x116C0,0x116C9, 0x116D0,0x116E3, 0x11730,0x1173B, 0x118E0,0x118F2, 0x11950,0x11959,
    0x11BF0,0x11BF9, 0x11C50,0x11C6C, 0x11D50,0x11D59, 0x11DA0,0x11DA9, 0x11DE0,0x11DE9, 0x11F50,0x11F59, 0x11FC0,0x11FD4, 0x12400,0x1246E,
    0x16130,0x16139, 0x16A60,0x16A69, 0x16AC0,0x16AC9, 0x16B50,0x16B59, 0x16B5B,0x16B61, 0x16D70,0x16D79, 0x16E80,0x16E96, 0x16FF4,0x16FF6,
    0x1CCF0,0x1CCF9, 0x1D2C0,0x1D2D3, 0x1D2E0,0x1D2F3, 0x1D360,0x1D378, 0x1D7CE,0x1D7FF, 0x1E140,0x1E149, 0x1E2F0,0x1E2F9, 0x1E4F0,0x1E4F9,
    0x1E5F1,0x1E5FA, 0x1E8C7,0x1E8CF, 0x1E950,0x1E959, 0x1EC71,0x1ECAB, 0x1ECAD,0x1ECAF, 0x1ECB1,0x1ECB4, 0x1ED01,0x1ED2D, 0x1ED2F,0x1ED3D,
    0x1F100,0x1F10C, 0x1FBF0,0x1FBF9,
};
static const uint32_t cm_uni_space[20] = {
    0x9,0xD, 0x20,0x20, 0x85,0x85, 0xA0,0xA0, 0x1680,0x1680, 0x2000,0x200A, 0x2028,0x2029, 0x202F,0x202F,
    0x205F,0x205F, 0x3000,0x3000,
};
static const uint32_t cm_uni_upper_set[1320] = {
    0x41,0x5A, 0xC0,0xD6, 0xD8,0xDE, 0x100,0x100, 0x102,0x102, 0x104,0x104, 0x106,0x106, 0x108,0x108,
    0x10A,0x10A, 0x10C,0x10C, 0x10E,0x10E, 0x110,0x110, 0x112,0x112, 0x114,0x114, 0x116,0x116, 0x118,0x118,
    0x11A,0x11A, 0x11C,0x11C, 0x11E,0x11E, 0x120,0x120, 0x122,0x122, 0x124,0x124, 0x126,0x126, 0x128,0x128,
    0x12A,0x12A, 0x12C,0x12C, 0x12E,0x12E, 0x130,0x130, 0x132,0x132, 0x134,0x134, 0x136,0x136, 0x139,0x139,
    0x13B,0x13B, 0x13D,0x13D, 0x13F,0x13F, 0x141,0x141, 0x143,0x143, 0x145,0x145, 0x147,0x147, 0x14A,0x14A,
    0x14C,0x14C, 0x14E,0x14E, 0x150,0x150, 0x152,0x152, 0x154,0x154, 0x156,0x156, 0x158,0x158, 0x15A,0x15A,
    0x15C,0x15C, 0x15E,0x15E, 0x160,0x160, 0x162,0x162, 0x164,0x164, 0x166,0x166, 0x168,0x168, 0x16A,0x16A,
    0x16C,0x16C, 0x16E,0x16E, 0x170,0x170, 0x172,0x172, 0x174,0x174, 0x176,0x176, 0x178,0x179, 0x17B,0x17B,
    0x17D,0x17D, 0x181,0x182, 0x184,0x184, 0x186,0x187, 0x189,0x18B, 0x18E,0x191, 0x193,0x194, 0x196,0x198,
    0x19C,0x19D, 0x19F,0x1A0, 0x1A2,0x1A2, 0x1A4,0x1A4, 0x1A6,0x1A7, 0x1A9,0x1A9, 0x1AC,0x1AC, 0x1AE,0x1AF,
    0x1B1,0x1B3, 0x1B5,0x1B5, 0x1B7,0x1B8, 0x1BC,0x1BC, 0x1C4,0x1C4, 0x1C7,0x1C7, 0x1CA,0x1CA, 0x1CD,0x1CD,
    0x1CF,0x1CF, 0x1D1,0x1D1, 0x1D3,0x1D3, 0x1D5,0x1D5, 0x1D7,0x1D7, 0x1D9,0x1D9, 0x1DB,0x1DB, 0x1DE,0x1DE,
    0x1E0,0x1E0, 0x1E2,0x1E2, 0x1E4,0x1E4, 0x1E6,0x1E6, 0x1E8,0x1E8, 0x1EA,0x1EA, 0x1EC,0x1EC, 0x1EE,0x1EE,
    0x1F1,0x1F1, 0x1F4,0x1F4, 0x1F6,0x1F8, 0x1FA,0x1FA, 0x1FC,0x1FC, 0x1FE,0x1FE, 0x200,0x200, 0x202,0x202,
    0x204,0x204, 0x206,0x206, 0x208,0x208, 0x20A,0x20A, 0x20C,0x20C, 0x20E,0x20E, 0x210,0x210, 0x212,0x212,
    0x214,0x214, 0x216,0x216, 0x218,0x218, 0x21A,0x21A, 0x21C,0x21C, 0x21E,0x21E, 0x220,0x220, 0x222,0x222,
    0x224,0x224, 0x226,0x226, 0x228,0x228, 0x22A,0x22A, 0x22C,0x22C, 0x22E,0x22E, 0x230,0x230, 0x232,0x232,
    0x23A,0x23B, 0x23D,0x23E, 0x241,0x241, 0x243,0x246, 0x248,0x248, 0x24A,0x24A, 0x24C,0x24C, 0x24E,0x24E,
    0x370,0x370, 0x372,0x372, 0x376,0x376, 0x37F,0x37F, 0x386,0x386, 0x388,0x38A, 0x38C,0x38C, 0x38E,0x38F,
    0x391,0x3A1, 0x3A3,0x3AB, 0x3CF,0x3CF, 0x3D2,0x3D4, 0x3D8,0x3D8, 0x3DA,0x3DA, 0x3DC,0x3DC, 0x3DE,0x3DE,
    0x3E0,0x3E0, 0x3E2,0x3E2, 0x3E4,0x3E4, 0x3E6,0x3E6, 0x3E8,0x3E8, 0x3EA,0x3EA, 0x3EC,0x3EC, 0x3EE,0x3EE,
    0x3F4,0x3F4, 0x3F7,0x3F7, 0x3F9,0x3FA, 0x3FD,0x42F, 0x460,0x460, 0x462,0x462, 0x464,0x464, 0x466,0x466,
    0x468,0x468, 0x46A,0x46A, 0x46C,0x46C, 0x46E,0x46E, 0x470,0x470, 0x472,0x472, 0x474,0x474, 0x476,0x476,
    0x478,0x478, 0x47A,0x47A, 0x47C,0x47C, 0x47E,0x47E, 0x480,0x480, 0x48A,0x48A, 0x48C,0x48C, 0x48E,0x48E,
    0x490,0x490, 0x492,0x492, 0x494,0x494, 0x496,0x496, 0x498,0x498, 0x49A,0x49A, 0x49C,0x49C, 0x49E,0x49E,
    0x4A0,0x4A0, 0x4A2,0x4A2, 0x4A4,0x4A4, 0x4A6,0x4A6, 0x4A8,0x4A8, 0x4AA,0x4AA, 0x4AC,0x4AC, 0x4AE,0x4AE,
    0x4B0,0x4B0, 0x4B2,0x4B2, 0x4B4,0x4B4, 0x4B6,0x4B6, 0x4B8,0x4B8, 0x4BA,0x4BA, 0x4BC,0x4BC, 0x4BE,0x4BE,
    0x4C0,0x4C1, 0x4C3,0x4C3, 0x4C5,0x4C5, 0x4C7,0x4C7, 0x4C9,0x4C9, 0x4CB,0x4CB, 0x4CD,0x4CD, 0x4D0,0x4D0,
    0x4D2,0x4D2, 0x4D4,0x4D4, 0x4D6,0x4D6, 0x4D8,0x4D8, 0x4DA,0x4DA, 0x4DC,0x4DC, 0x4DE,0x4DE, 0x4E0,0x4E0,
    0x4E2,0x4E2, 0x4E4,0x4E4, 0x4E6,0x4E6, 0x4E8,0x4E8, 0x4EA,0x4EA, 0x4EC,0x4EC, 0x4EE,0x4EE, 0x4F0,0x4F0,
    0x4F2,0x4F2, 0x4F4,0x4F4, 0x4F6,0x4F6, 0x4F8,0x4F8, 0x4FA,0x4FA, 0x4FC,0x4FC, 0x4FE,0x4FE, 0x500,0x500,
    0x502,0x502, 0x504,0x504, 0x506,0x506, 0x508,0x508, 0x50A,0x50A, 0x50C,0x50C, 0x50E,0x50E, 0x510,0x510,
    0x512,0x512, 0x514,0x514, 0x516,0x516, 0x518,0x518, 0x51A,0x51A, 0x51C,0x51C, 0x51E,0x51E, 0x520,0x520,
    0x522,0x522, 0x524,0x524, 0x526,0x526, 0x528,0x528, 0x52A,0x52A, 0x52C,0x52C, 0x52E,0x52E, 0x531,0x556,
    0x10A0,0x10C5, 0x10C7,0x10C7, 0x10CD,0x10CD, 0x13A0,0x13F5, 0x1C89,0x1C89, 0x1C90,0x1CBA, 0x1CBD,0x1CBF, 0x1E00,0x1E00,
    0x1E02,0x1E02, 0x1E04,0x1E04, 0x1E06,0x1E06, 0x1E08,0x1E08, 0x1E0A,0x1E0A, 0x1E0C,0x1E0C, 0x1E0E,0x1E0E, 0x1E10,0x1E10,
    0x1E12,0x1E12, 0x1E14,0x1E14, 0x1E16,0x1E16, 0x1E18,0x1E18, 0x1E1A,0x1E1A, 0x1E1C,0x1E1C, 0x1E1E,0x1E1E, 0x1E20,0x1E20,
    0x1E22,0x1E22, 0x1E24,0x1E24, 0x1E26,0x1E26, 0x1E28,0x1E28, 0x1E2A,0x1E2A, 0x1E2C,0x1E2C, 0x1E2E,0x1E2E, 0x1E30,0x1E30,
    0x1E32,0x1E32, 0x1E34,0x1E34, 0x1E36,0x1E36, 0x1E38,0x1E38, 0x1E3A,0x1E3A, 0x1E3C,0x1E3C, 0x1E3E,0x1E3E, 0x1E40,0x1E40,
    0x1E42,0x1E42, 0x1E44,0x1E44, 0x1E46,0x1E46, 0x1E48,0x1E48, 0x1E4A,0x1E4A, 0x1E4C,0x1E4C, 0x1E4E,0x1E4E, 0x1E50,0x1E50,
    0x1E52,0x1E52, 0x1E54,0x1E54, 0x1E56,0x1E56, 0x1E58,0x1E58, 0x1E5A,0x1E5A, 0x1E5C,0x1E5C, 0x1E5E,0x1E5E, 0x1E60,0x1E60,
    0x1E62,0x1E62, 0x1E64,0x1E64, 0x1E66,0x1E66, 0x1E68,0x1E68, 0x1E6A,0x1E6A, 0x1E6C,0x1E6C, 0x1E6E,0x1E6E, 0x1E70,0x1E70,
    0x1E72,0x1E72, 0x1E74,0x1E74, 0x1E76,0x1E76, 0x1E78,0x1E78, 0x1E7A,0x1E7A, 0x1E7C,0x1E7C, 0x1E7E,0x1E7E, 0x1E80,0x1E80,
    0x1E82,0x1E82, 0x1E84,0x1E84, 0x1E86,0x1E86, 0x1E88,0x1E88, 0x1E8A,0x1E8A, 0x1E8C,0x1E8C, 0x1E8E,0x1E8E, 0x1E90,0x1E90,
    0x1E92,0x1E92, 0x1E94,0x1E94, 0x1E9E,0x1E9E, 0x1EA0,0x1EA0, 0x1EA2,0x1EA2, 0x1EA4,0x1EA4, 0x1EA6,0x1EA6, 0x1EA8,0x1EA8,
    0x1EAA,0x1EAA, 0x1EAC,0x1EAC, 0x1EAE,0x1EAE, 0x1EB0,0x1EB0, 0x1EB2,0x1EB2, 0x1EB4,0x1EB4, 0x1EB6,0x1EB6, 0x1EB8,0x1EB8,
    0x1EBA,0x1EBA, 0x1EBC,0x1EBC, 0x1EBE,0x1EBE, 0x1EC0,0x1EC0, 0x1EC2,0x1EC2, 0x1EC4,0x1EC4, 0x1EC6,0x1EC6, 0x1EC8,0x1EC8,
    0x1ECA,0x1ECA, 0x1ECC,0x1ECC, 0x1ECE,0x1ECE, 0x1ED0,0x1ED0, 0x1ED2,0x1ED2, 0x1ED4,0x1ED4, 0x1ED6,0x1ED6, 0x1ED8,0x1ED8,
    0x1EDA,0x1EDA, 0x1EDC,0x1EDC, 0x1EDE,0x1EDE, 0x1EE0,0x1EE0, 0x1EE2,0x1EE2, 0x1EE4,0x1EE4, 0x1EE6,0x1EE6, 0x1EE8,0x1EE8,
    0x1EEA,0x1EEA, 0x1EEC,0x1EEC, 0x1EEE,0x1EEE, 0x1EF0,0x1EF0, 0x1EF2,0x1EF2, 0x1EF4,0x1EF4, 0x1EF6,0x1EF6, 0x1EF8,0x1EF8,
    0x1EFA,0x1EFA, 0x1EFC,0x1EFC, 0x1EFE,0x1EFE, 0x1F08,0x1F0F, 0x1F18,0x1F1D, 0x1F28,0x1F2F, 0x1F38,0x1F3F, 0x1F48,0x1F4D,
    0x1F59,0x1F59, 0x1F5B,0x1F5B, 0x1F5D,0x1F5D, 0x1F5F,0x1F5F, 0x1F68,0x1F6F, 0x1FB8,0x1FBB, 0x1FC8,0x1FCB, 0x1FD8,0x1FDB,
    0x1FE8,0x1FEC, 0x1FF8,0x1FFB, 0x2102,0x2102, 0x2107,0x2107, 0x210B,0x210D, 0x2110,0x2112, 0x2115,0x2115, 0x2119,0x211D,
    0x2124,0x2124, 0x2126,0x2126, 0x2128,0x2128, 0x212A,0x212D, 0x2130,0x2133, 0x213E,0x213F, 0x2145,0x2145, 0x2160,0x216F,
    0x2183,0x2183, 0x24B6,0x24CF, 0x2C00,0x2C2F, 0x2C60,0x2C60, 0x2C62,0x2C64, 0x2C67,0x2C67, 0x2C69,0x2C69, 0x2C6B,0x2C6B,
    0x2C6D,0x2C70, 0x2C72,0x2C72, 0x2C75,0x2C75, 0x2C7E,0x2C80, 0x2C82,0x2C82, 0x2C84,0x2C84, 0x2C86,0x2C86, 0x2C88,0x2C88,
    0x2C8A,0x2C8A, 0x2C8C,0x2C8C, 0x2C8E,0x2C8E, 0x2C90,0x2C90, 0x2C92,0x2C92, 0x2C94,0x2C94, 0x2C96,0x2C96, 0x2C98,0x2C98,
    0x2C9A,0x2C9A, 0x2C9C,0x2C9C, 0x2C9E,0x2C9E, 0x2CA0,0x2CA0, 0x2CA2,0x2CA2, 0x2CA4,0x2CA4, 0x2CA6,0x2CA6, 0x2CA8,0x2CA8,
    0x2CAA,0x2CAA, 0x2CAC,0x2CAC, 0x2CAE,0x2CAE, 0x2CB0,0x2CB0, 0x2CB2,0x2CB2, 0x2CB4,0x2CB4, 0x2CB6,0x2CB6, 0x2CB8,0x2CB8,
    0x2CBA,0x2CBA, 0x2CBC,0x2CBC, 0x2CBE,0x2CBE, 0x2CC0,0x2CC0, 0x2CC2,0x2CC2, 0x2CC4,0x2CC4, 0x2CC6,0x2CC6, 0x2CC8,0x2CC8,
    0x2CCA,0x2CCA, 0x2CCC,0x2CCC, 0x2CCE,0x2CCE, 0x2CD0,0x2CD0, 0x2CD2,0x2CD2, 0x2CD4,0x2CD4, 0x2CD6,0x2CD6, 0x2CD8,0x2CD8,
    0x2CDA,0x2CDA, 0x2CDC,0x2CDC, 0x2CDE,0x2CDE, 0x2CE0,0x2CE0, 0x2CE2,0x2CE2, 0x2CEB,0x2CEB, 0x2CED,0x2CED, 0x2CF2,0x2CF2,
    0xA640,0xA640, 0xA642,0xA642, 0xA644,0xA644, 0xA646,0xA646, 0xA648,0xA648, 0xA64A,0xA64A, 0xA64C,0xA64C, 0xA64E,0xA64E,
    0xA650,0xA650, 0xA652,0xA652, 0xA654,0xA654, 0xA656,0xA656, 0xA658,0xA658, 0xA65A,0xA65A, 0xA65C,0xA65C, 0xA65E,0xA65E,
    0xA660,0xA660, 0xA662,0xA662, 0xA664,0xA664, 0xA666,0xA666, 0xA668,0xA668, 0xA66A,0xA66A, 0xA66C,0xA66C, 0xA680,0xA680,
    0xA682,0xA682, 0xA684,0xA684, 0xA686,0xA686, 0xA688,0xA688, 0xA68A,0xA68A, 0xA68C,0xA68C, 0xA68E,0xA68E, 0xA690,0xA690,
    0xA692,0xA692, 0xA694,0xA694, 0xA696,0xA696, 0xA698,0xA698, 0xA69A,0xA69A, 0xA722,0xA722, 0xA724,0xA724, 0xA726,0xA726,
    0xA728,0xA728, 0xA72A,0xA72A, 0xA72C,0xA72C, 0xA72E,0xA72E, 0xA732,0xA732, 0xA734,0xA734, 0xA736,0xA736, 0xA738,0xA738,
    0xA73A,0xA73A, 0xA73C,0xA73C, 0xA73E,0xA73E, 0xA740,0xA740, 0xA742,0xA742, 0xA744,0xA744, 0xA746,0xA746, 0xA748,0xA748,
    0xA74A,0xA74A, 0xA74C,0xA74C, 0xA74E,0xA74E, 0xA750,0xA750, 0xA752,0xA752, 0xA754,0xA754, 0xA756,0xA756, 0xA758,0xA758,
    0xA75A,0xA75A, 0xA75C,0xA75C, 0xA75E,0xA75E, 0xA760,0xA760, 0xA762,0xA762, 0xA764,0xA764, 0xA766,0xA766, 0xA768,0xA768,
    0xA76A,0xA76A, 0xA76C,0xA76C, 0xA76E,0xA76E, 0xA779,0xA779, 0xA77B,0xA77B, 0xA77D,0xA77E, 0xA780,0xA780, 0xA782,0xA782,
    0xA784,0xA784, 0xA786,0xA786, 0xA78B,0xA78B, 0xA78D,0xA78D, 0xA790,0xA790, 0xA792,0xA792, 0xA796,0xA796, 0xA798,0xA798,
    0xA79A,0xA79A, 0xA79C,0xA79C, 0xA79E,0xA79E, 0xA7A0,0xA7A0, 0xA7A2,0xA7A2, 0xA7A4,0xA7A4, 0xA7A6,0xA7A6, 0xA7A8,0xA7A8,
    0xA7AA,0xA7AE, 0xA7B0,0xA7B4, 0xA7B6,0xA7B6, 0xA7B8,0xA7B8, 0xA7BA,0xA7BA, 0xA7BC,0xA7BC, 0xA7BE,0xA7BE, 0xA7C0,0xA7C0,
    0xA7C2,0xA7C2, 0xA7C4,0xA7C7, 0xA7C9,0xA7C9, 0xA7CB,0xA7CC, 0xA7CE,0xA7CE, 0xA7D0,0xA7D0, 0xA7D2,0xA7D2, 0xA7D4,0xA7D4,
    0xA7D6,0xA7D6, 0xA7D8,0xA7D8, 0xA7DA,0xA7DA, 0xA7DC,0xA7DC, 0xA7F5,0xA7F5, 0xFF21,0xFF3A, 0x10400,0x10427, 0x104B0,0x104D3,
    0x10570,0x1057A, 0x1057C,0x1058A, 0x1058C,0x10592, 0x10594,0x10595, 0x10C80,0x10CB2, 0x10D50,0x10D65, 0x118A0,0x118BF, 0x16E40,0x16E5F,
    0x16EA0,0x16EB8, 0x1D400,0x1D419, 0x1D434,0x1D44D, 0x1D468,0x1D481, 0x1D49C,0x1D49C, 0x1D49E,0x1D49F, 0x1D4A2,0x1D4A2, 0x1D4A5,0x1D4A6,
    0x1D4A9,0x1D4AC, 0x1D4AE,0x1D4B5, 0x1D4D0,0x1D4E9, 0x1D504,0x1D505, 0x1D507,0x1D50A, 0x1D50D,0x1D514, 0x1D516,0x1D51C, 0x1D538,0x1D539,
    0x1D53B,0x1D53E, 0x1D540,0x1D544, 0x1D546,0x1D546, 0x1D54A,0x1D550, 0x1D56C,0x1D585, 0x1D5A0,0x1D5B9, 0x1D5D4,0x1D5ED, 0x1D608,0x1D621,
    0x1D63C,0x1D655, 0x1D670,0x1D689, 0x1D6A8,0x1D6C0, 0x1D6E2,0x1D6FA, 0x1D71C,0x1D734, 0x1D756,0x1D76E, 0x1D790,0x1D7A8, 0x1D7CA,0x1D7CA,
    0x1E900,0x1E921, 0x1F130,0x1F149, 0x1F150,0x1F169, 0x1F170,0x1F189,
};
static const uint32_t cm_uni_lower_set[1354] = {
    0x61,0x7A, 0xAA,0xAA, 0xB5,0xB5, 0xBA,0xBA, 0xDF,0xF6, 0xF8,0xFF, 0x101,0x101, 0x103,0x103,
    0x105,0x105, 0x107,0x107, 0x109,0x109, 0x10B,0x10B, 0x10D,0x10D, 0x10F,0x10F, 0x111,0x111, 0x113,0x113,
    0x115,0x115, 0x117,0x117, 0x119,0x119, 0x11B,0x11B, 0x11D,0x11D, 0x11F,0x11F, 0x121,0x121, 0x123,0x123,
    0x125,0x125, 0x127,0x127, 0x129,0x129, 0x12B,0x12B, 0x12D,0x12D, 0x12F,0x12F, 0x131,0x131, 0x133,0x133,
    0x135,0x135, 0x137,0x138, 0x13A,0x13A, 0x13C,0x13C, 0x13E,0x13E, 0x140,0x140, 0x142,0x142, 0x144,0x144,
    0x146,0x146, 0x148,0x149, 0x14B,0x14B, 0x14D,0x14D, 0x14F,0x14F, 0x151,0x151, 0x153,0x153, 0x155,0x155,
    0x157,0x157, 0x159,0x159, 0x15B,0x15B, 0x15D,0x15D, 0x15F,0x15F, 0x161,0x161, 0x163,0x163, 0x165,0x165,
    0x167,0x167, 0x169,0x169, 0x16B,0x16B, 0x16D,0x16D, 0x16F,0x16F, 0x171,0x171, 0x173,0x173, 0x175,0x175,
    0x177,0x177, 0x17A,0x17A, 0x17C,0x17C, 0x17E,0x180, 0x183,0x183, 0x185,0x185, 0x188,0x188, 0x18C,0x18D,
    0x192,0x192, 0x195,0x195, 0x199,0x19B, 0x19E,0x19E, 0x1A1,0x1A1, 0x1A3,0x1A3, 0x1A5,0x1A5, 0x1A8,0x1A8,
    0x1AA,0x1AB, 0x1AD,0x1AD, 0x1B0,0x1B0, 0x1B4,0x1B4, 0x1B6,0x1B6, 0x1B9,0x1BA, 0x1BD,0x1BF, 0x1C6,0x1C6,
    0x1C9,0x1C9, 0x1CC,0x1CC, 0x1CE,0x1CE, 0x1D0,0x1D0, 0x1D2,0x1D2, 0x1D4,0x1D4, 0x1D6,0x1D6, 0x1D8,0x1D8,
    0x1DA,0x1DA, 0x1DC,0x1DD, 0x1DF,0x1DF, 0x1E1,0x1E1, 0x1E3,0x1E3, 0x1E5,0x1E5, 0x1E7,0x1E7, 0x1E9,0x1E9,
    0x1EB,0x1EB, 0x1ED,0x1ED, 0x1EF,0x1F0, 0x1F3,0x1F3, 0x1F5,0x1F5, 0x1F9,0x1F9, 0x1FB,0x1FB, 0x1FD,0x1FD,
    0x1FF,0x1FF, 0x201,0x201, 0x203,0x203, 0x205,0x205, 0x207,0x207, 0x209,0x209, 0x20B,0x20B, 0x20D,0x20D,
    0x20F,0x20F, 0x211,0x211, 0x213,0x213, 0x215,0x215, 0x217,0x217, 0x219,0x219, 0x21B,0x21B, 0x21D,0x21D,
    0x21F,0x21F, 0x221,0x221, 0x223,0x223, 0x225,0x225, 0x227,0x227, 0x229,0x229, 0x22B,0x22B, 0x22D,0x22D,
    0x22F,0x22F, 0x231,0x231, 0x233,0x239, 0x23C,0x23C, 0x23F,0x240, 0x242,0x242, 0x247,0x247, 0x249,0x249,
    0x24B,0x24B, 0x24D,0x24D, 0x24F,0x293, 0x296,0x2B8, 0x2C0,0x2C1, 0x2E0,0x2E4, 0x345,0x345, 0x371,0x371,
    0x373,0x373, 0x377,0x377, 0x37A,0x37D, 0x390,0x390, 0x3AC,0x3CE, 0x3D0,0x3D1, 0x3D5,0x3D7, 0x3D9,0x3D9,
    0x3DB,0x3DB, 0x3DD,0x3DD, 0x3DF,0x3DF, 0x3E1,0x3E1, 0x3E3,0x3E3, 0x3E5,0x3E5, 0x3E7,0x3E7, 0x3E9,0x3E9,
    0x3EB,0x3EB, 0x3ED,0x3ED, 0x3EF,0x3F3, 0x3F5,0x3F5, 0x3F8,0x3F8, 0x3FB,0x3FC, 0x430,0x45F, 0x461,0x461,
    0x463,0x463, 0x465,0x465, 0x467,0x467, 0x469,0x469, 0x46B,0x46B, 0x46D,0x46D, 0x46F,0x46F, 0x471,0x471,
    0x473,0x473, 0x475,0x475, 0x477,0x477, 0x479,0x479, 0x47B,0x47B, 0x47D,0x47D, 0x47F,0x47F, 0x481,0x481,
    0x48B,0x48B, 0x48D,0x48D, 0x48F,0x48F, 0x491,0x491, 0x493,0x493, 0x495,0x495, 0x497,0x497, 0x499,0x499,
    0x49B,0x49B, 0x49D,0x49D, 0x49F,0x49F, 0x4A1,0x4A1, 0x4A3,0x4A3, 0x4A5,0x4A5, 0x4A7,0x4A7, 0x4A9,0x4A9,
    0x4AB,0x4AB, 0x4AD,0x4AD, 0x4AF,0x4AF, 0x4B1,0x4B1, 0x4B3,0x4B3, 0x4B5,0x4B5, 0x4B7,0x4B7, 0x4B9,0x4B9,
    0x4BB,0x4BB, 0x4BD,0x4BD, 0x4BF,0x4BF, 0x4C2,0x4C2, 0x4C4,0x4C4, 0x4C6,0x4C6, 0x4C8,0x4C8, 0x4CA,0x4CA,
    0x4CC,0x4CC, 0x4CE,0x4CF, 0x4D1,0x4D1, 0x4D3,0x4D3, 0x4D5,0x4D5, 0x4D7,0x4D7, 0x4D9,0x4D9, 0x4DB,0x4DB,
    0x4DD,0x4DD, 0x4DF,0x4DF, 0x4E1,0x4E1, 0x4E3,0x4E3, 0x4E5,0x4E5, 0x4E7,0x4E7, 0x4E9,0x4E9, 0x4EB,0x4EB,
    0x4ED,0x4ED, 0x4EF,0x4EF, 0x4F1,0x4F1, 0x4F3,0x4F3, 0x4F5,0x4F5, 0x4F7,0x4F7, 0x4F9,0x4F9, 0x4FB,0x4FB,
    0x4FD,0x4FD, 0x4FF,0x4FF, 0x501,0x501, 0x503,0x503, 0x505,0x505, 0x507,0x507, 0x509,0x509, 0x50B,0x50B,
    0x50D,0x50D, 0x50F,0x50F, 0x511,0x511, 0x513,0x513, 0x515,0x515, 0x517,0x517, 0x519,0x519, 0x51B,0x51B,
    0x51D,0x51D, 0x51F,0x51F, 0x521,0x521, 0x523,0x523, 0x525,0x525, 0x527,0x527, 0x529,0x529, 0x52B,0x52B,
    0x52D,0x52D, 0x52F,0x52F, 0x560,0x588, 0x10D0,0x10FA, 0x10FC,0x10FF, 0x13F8,0x13FD, 0x1C80,0x1C88, 0x1C8A,0x1C8A,
    0x1D00,0x1DBF, 0x1E01,0x1E01, 0x1E03,0x1E03, 0x1E05,0x1E05, 0x1E07,0x1E07, 0x1E09,0x1E09, 0x1E0B,0x1E0B, 0x1E0D,0x1E0D,
    0x1E0F,0x1E0F, 0x1E11,0x1E11, 0x1E13,0x1E13, 0x1E15,0x1E15, 0x1E17,0x1E17, 0x1E19,0x1E19, 0x1E1B,0x1E1B, 0x1E1D,0x1E1D,
    0x1E1F,0x1E1F, 0x1E21,0x1E21, 0x1E23,0x1E23, 0x1E25,0x1E25, 0x1E27,0x1E27, 0x1E29,0x1E29, 0x1E2B,0x1E2B, 0x1E2D,0x1E2D,
    0x1E2F,0x1E2F, 0x1E31,0x1E31, 0x1E33,0x1E33, 0x1E35,0x1E35, 0x1E37,0x1E37, 0x1E39,0x1E39, 0x1E3B,0x1E3B, 0x1E3D,0x1E3D,
    0x1E3F,0x1E3F, 0x1E41,0x1E41, 0x1E43,0x1E43, 0x1E45,0x1E45, 0x1E47,0x1E47, 0x1E49,0x1E49, 0x1E4B,0x1E4B, 0x1E4D,0x1E4D,
    0x1E4F,0x1E4F, 0x1E51,0x1E51, 0x1E53,0x1E53, 0x1E55,0x1E55, 0x1E57,0x1E57, 0x1E59,0x1E59, 0x1E5B,0x1E5B, 0x1E5D,0x1E5D,
    0x1E5F,0x1E5F, 0x1E61,0x1E61, 0x1E63,0x1E63, 0x1E65,0x1E65, 0x1E67,0x1E67, 0x1E69,0x1E69, 0x1E6B,0x1E6B, 0x1E6D,0x1E6D,
    0x1E6F,0x1E6F, 0x1E71,0x1E71, 0x1E73,0x1E73, 0x1E75,0x1E75, 0x1E77,0x1E77, 0x1E79,0x1E79, 0x1E7B,0x1E7B, 0x1E7D,0x1E7D,
    0x1E7F,0x1E7F, 0x1E81,0x1E81, 0x1E83,0x1E83, 0x1E85,0x1E85, 0x1E87,0x1E87, 0x1E89,0x1E89, 0x1E8B,0x1E8B, 0x1E8D,0x1E8D,
    0x1E8F,0x1E8F, 0x1E91,0x1E91, 0x1E93,0x1E93, 0x1E95,0x1E9D, 0x1E9F,0x1E9F, 0x1EA1,0x1EA1, 0x1EA3,0x1EA3, 0x1EA5,0x1EA5,
    0x1EA7,0x1EA7, 0x1EA9,0x1EA9, 0x1EAB,0x1EAB, 0x1EAD,0x1EAD, 0x1EAF,0x1EAF, 0x1EB1,0x1EB1, 0x1EB3,0x1EB3, 0x1EB5,0x1EB5,
    0x1EB7,0x1EB7, 0x1EB9,0x1EB9, 0x1EBB,0x1EBB, 0x1EBD,0x1EBD, 0x1EBF,0x1EBF, 0x1EC1,0x1EC1, 0x1EC3,0x1EC3, 0x1EC5,0x1EC5,
    0x1EC7,0x1EC7, 0x1EC9,0x1EC9, 0x1ECB,0x1ECB, 0x1ECD,0x1ECD, 0x1ECF,0x1ECF, 0x1ED1,0x1ED1, 0x1ED3,0x1ED3, 0x1ED5,0x1ED5,
    0x1ED7,0x1ED7, 0x1ED9,0x1ED9, 0x1EDB,0x1EDB, 0x1EDD,0x1EDD, 0x1EDF,0x1EDF, 0x1EE1,0x1EE1, 0x1EE3,0x1EE3, 0x1EE5,0x1EE5,
    0x1EE7,0x1EE7, 0x1EE9,0x1EE9, 0x1EEB,0x1EEB, 0x1EED,0x1EED, 0x1EEF,0x1EEF, 0x1EF1,0x1EF1, 0x1EF3,0x1EF3, 0x1EF5,0x1EF5,
    0x1EF7,0x1EF7, 0x1EF9,0x1EF9, 0x1EFB,0x1EFB, 0x1EFD,0x1EFD, 0x1EFF,0x1F07, 0x1F10,0x1F15, 0x1F20,0x1F27, 0x1F30,0x1F37,
    0x1F40,0x1F45, 0x1F50,0x1F57, 0x1F60,0x1F67, 0x1F70,0x1F7D, 0x1F80,0x1F87, 0x1F90,0x1F97, 0x1FA0,0x1FA7, 0x1FB0,0x1FB4,
    0x1FB6,0x1FB7, 0x1FBE,0x1FBE, 0x1FC2,0x1FC4, 0x1FC6,0x1FC7, 0x1FD0,0x1FD3, 0x1FD6,0x1FD7, 0x1FE0,0x1FE7, 0x1FF2,0x1FF4,
    0x1FF6,0x1FF7, 0x2071,0x2071, 0x207F,0x207F, 0x2090,0x209C, 0x210A,0x210A, 0x210E,0x210F, 0x2113,0x2113, 0x212F,0x212F,
    0x2134,0x2134, 0x2139,0x2139, 0x213C,0x213D, 0x2146,0x2149, 0x214E,0x214E, 0x2170,0x217F, 0x2184,0x2184, 0x24D0,0x24E9,
    0x2C30,0x2C5F, 0x2C61,0x2C61, 0x2C65,0x2C66, 0x2C68,0x2C68, 0x2C6A,0x2C6A, 0x2C6C,0x2C6C, 0x2C71,0x2C71, 0x2C73,0x2C74,
    0x2C76,0x2C7D, 0x2C81,0x2C81, 0x2C83,0x2C83, 0x2C85,0x2C85, 0x2C87,0x2C87, 0x2C89,0x2C89, 0x2C8B,0x2C8B, 0x2C8D,0x2C8D,
    0x2C8F,0x2C8F, 0x2C91,0x2C91, 0x2C93,0x2C93, 0x2C95,0x2C95, 0x2C97,0x2C97, 0x2C99,0x2C99, 0x2C9B,0x2C9B, 0x2C9D,0x2C9D,
    0x2C9F,0x2C9F, 0x2CA1,0x2CA1, 0x2CA3,0x2CA3, 0x2CA5,0x2CA5, 0x2CA7,0x2CA7, 0x2CA9,0x2CA9, 0x2CAB,0x2CAB, 0x2CAD,0x2CAD,
    0x2CAF,0x2CAF, 0x2CB1,0x2CB1, 0x2CB3,0x2CB3, 0x2CB5,0x2CB5, 0x2CB7,0x2CB7, 0x2CB9,0x2CB9, 0x2CBB,0x2CBB, 0x2CBD,0x2CBD,
    0x2CBF,0x2CBF, 0x2CC1,0x2CC1, 0x2CC3,0x2CC3, 0x2CC5,0x2CC5, 0x2CC7,0x2CC7, 0x2CC9,0x2CC9, 0x2CCB,0x2CCB, 0x2CCD,0x2CCD,
    0x2CCF,0x2CCF, 0x2CD1,0x2CD1, 0x2CD3,0x2CD3, 0x2CD5,0x2CD5, 0x2CD7,0x2CD7, 0x2CD9,0x2CD9, 0x2CDB,0x2CDB, 0x2CDD,0x2CDD,
    0x2CDF,0x2CDF, 0x2CE1,0x2CE1, 0x2CE3,0x2CE4, 0x2CEC,0x2CEC, 0x2CEE,0x2CEE, 0x2CF3,0x2CF3, 0x2D00,0x2D25, 0x2D27,0x2D27,
    0x2D2D,0x2D2D, 0xA641,0xA641, 0xA643,0xA643, 0xA645,0xA645, 0xA647,0xA647, 0xA649,0xA649, 0xA64B,0xA64B, 0xA64D,0xA64D,
    0xA64F,0xA64F, 0xA651,0xA651, 0xA653,0xA653, 0xA655,0xA655, 0xA657,0xA657, 0xA659,0xA659, 0xA65B,0xA65B, 0xA65D,0xA65D,
    0xA65F,0xA65F, 0xA661,0xA661, 0xA663,0xA663, 0xA665,0xA665, 0xA667,0xA667, 0xA669,0xA669, 0xA66B,0xA66B, 0xA66D,0xA66D,
    0xA681,0xA681, 0xA683,0xA683, 0xA685,0xA685, 0xA687,0xA687, 0xA689,0xA689, 0xA68B,0xA68B, 0xA68D,0xA68D, 0xA68F,0xA68F,
    0xA691,0xA691, 0xA693,0xA693, 0xA695,0xA695, 0xA697,0xA697, 0xA699,0xA699, 0xA69B,0xA69D, 0xA723,0xA723, 0xA725,0xA725,
    0xA727,0xA727, 0xA729,0xA729, 0xA72B,0xA72B, 0xA72D,0xA72D, 0xA72F,0xA731, 0xA733,0xA733, 0xA735,0xA735, 0xA737,0xA737,
    0xA739,0xA739, 0xA73B,0xA73B, 0xA73D,0xA73D, 0xA73F,0xA73F, 0xA741,0xA741, 0xA743,0xA743, 0xA745,0xA745, 0xA747,0xA747,
    0xA749,0xA749, 0xA74B,0xA74B, 0xA74D,0xA74D, 0xA74F,0xA74F, 0xA751,0xA751, 0xA753,0xA753, 0xA755,0xA755, 0xA757,0xA757,
    0xA759,0xA759, 0xA75B,0xA75B, 0xA75D,0xA75D, 0xA75F,0xA75F, 0xA761,0xA761, 0xA763,0xA763, 0xA765,0xA765, 0xA767,0xA767,
    0xA769,0xA769, 0xA76B,0xA76B, 0xA76D,0xA76D, 0xA76F,0xA778, 0xA77A,0xA77A, 0xA77C,0xA77C, 0xA77F,0xA77F, 0xA781,0xA781,
    0xA783,0xA783, 0xA785,0xA785, 0xA787,0xA787, 0xA78C,0xA78C, 0xA78E,0xA78E, 0xA791,0xA791, 0xA793,0xA795, 0xA797,0xA797,
    0xA799,0xA799, 0xA79B,0xA79B, 0xA79D,0xA79D, 0xA79F,0xA79F, 0xA7A1,0xA7A1, 0xA7A3,0xA7A3, 0xA7A5,0xA7A5, 0xA7A7,0xA7A7,
    0xA7A9,0xA7A9, 0xA7AF,0xA7AF, 0xA7B5,0xA7B5, 0xA7B7,0xA7B7, 0xA7B9,0xA7B9, 0xA7BB,0xA7BB, 0xA7BD,0xA7BD, 0xA7BF,0xA7BF,
    0xA7C1,0xA7C1, 0xA7C3,0xA7C3, 0xA7C8,0xA7C8, 0xA7CA,0xA7CA, 0xA7CD,0xA7CD, 0xA7CF,0xA7CF, 0xA7D1,0xA7D1, 0xA7D3,0xA7D3,
    0xA7D5,0xA7D5, 0xA7D7,0xA7D7, 0xA7D9,0xA7D9, 0xA7DB,0xA7DB, 0xA7F1,0xA7F4, 0xA7F6,0xA7F6, 0xA7F8,0xA7FA, 0xAB30,0xAB5A,
    0xAB5C,0xAB69, 0xAB70,0xABBF, 0xFB00,0xFB06, 0xFB13,0xFB17, 0xFF41,0xFF5A, 0x10428,0x1044F, 0x104D8,0x104FB, 0x10597,0x105A1,
    0x105A3,0x105B1, 0x105B3,0x105B9, 0x105BB,0x105BC, 0x10780,0x10780, 0x10783,0x10785, 0x10787,0x107B0, 0x107B2,0x107BA, 0x10CC0,0x10CF2,
    0x10D70,0x10D85, 0x118C0,0x118DF, 0x16E60,0x16E7F, 0x16EBB,0x16ED3, 0x1D41A,0x1D433, 0x1D44E,0x1D454, 0x1D456,0x1D467, 0x1D482,0x1D49B,
    0x1D4B6,0x1D4B9, 0x1D4BB,0x1D4BB, 0x1D4BD,0x1D4C3, 0x1D4C5,0x1D4CF, 0x1D4EA,0x1D503, 0x1D51E,0x1D537, 0x1D552,0x1D56B, 0x1D586,0x1D59F,
    0x1D5BA,0x1D5D3, 0x1D5EE,0x1D607, 0x1D622,0x1D63B, 0x1D656,0x1D66F, 0x1D68A,0x1D6A5, 0x1D6C2,0x1D6DA, 0x1D6DC,0x1D6E1, 0x1D6FC,0x1D714,
    0x1D716,0x1D71B, 0x1D736,0x1D74E, 0x1D750,0x1D755, 0x1D770,0x1D788, 0x1D78A,0x1D78F, 0x1D7AA,0x1D7C2, 0x1D7C4,0x1D7C9, 0x1D7CB,0x1D7CB,
    0x1DF00,0x1DF09, 0x1DF0B,0x1DF1E, 0x1DF25,0x1DF2A, 0x1E030,0x1E06D, 0x1E922,0x1E943,
};
static const int32_t cm_uni_to_upper[594] = {
    0x61,65562,-32, 0xB5,65537,743, 0xE0,65559,-32, 0xF8,65543,-32, 0xFF,65537,121, 0x101,131096,-1,
    0x131,65537,-232, 0x133,131075,-1, 0x13A,131080,-1, 0x14B,131095,-1, 0x17A,131075,-1, 0x17F,65537,-300,
    0x180,65537,195, 0x183,131074,-1, 0x188,65537,-1, 0x18C,65537,-1, 0x192,65537,-1, 0x195,65537,97,
    0x199,65537,-1, 0x19A,65537,163, 0x19B,65537,42561, 0x19E,65537,130, 0x1A1,131075,-1, 0x1A8,65537,-1,
    0x1AD,65537,-1, 0x1B0,65537,-1, 0x1B4,131074,-1, 0x1B9,65537,-1, 0x1BD,65537,-1, 0x1BF,65537,56,
    0x1C5,65537,-1, 0x1C6,65537,-2, 0x1C8,65537,-1, 0x1C9,65537,-2, 0x1CB,65537,-1, 0x1CC,65537,-2,
    0x1CE,131080,-1, 0x1DD,65537,-79, 0x1DF,131081,-1, 0x1F2,65537,-1, 0x1F3,65537,-2, 0x1F5,65537,-1,
    0x1F9,131092,-1, 0x223,131081,-1, 0x23C,65537,-1, 0x23F,65538,10815, 0x242,65537,-1, 0x247,131077,-1,
    0x250,65537,10783, 0x251,65537,10780, 0x252,65537,10782, 0x253,65537,-210, 0x254,65537,-206, 0x256,65538,-205,
    0x259,65537,-202, 0x25B,65537,-203, 0x25C,65537,42319, 0x260,65537,-205, 0x261,65537,42315, 0x263,65537,-207,
    0x264,65537,42343, 0x265,65537,42280, 0x266,65537,42308, 0x268,65537,-209, 0x269,65537,-211, 0x26A,65537,42308,
    0x26B,65537,10743, 0x26C,65537,42305, 0x26F,65537,-211, 0x271,65537,10749, 0x272,65537,-213, 0x275,65537,-214,
    0x27D,65537,10727, 0x280,65537,-218, 0x282,65537,42307, 0x283,65537,-218, 0x287,65537,42282, 0x288,65537,-218,
    0x289,65537,-69, 0x28A,65538,-217, 0x28C,65537,-71, 0x292,65537,-219, 0x29D,65537,42261, 0x29E,65537,42258,
    0x345,65537,84, 0x371,131074,-1, 0x377,65537,-1, 0x37B,65539,130, 0x3AC,65537,-38, 0x3AD,65539,-37,
    0x3B1,65553,-32, 0x3C2,65537,-31, 0x3C3,65545,-32, 0x3CC,65537,-64, 0x3CD,65538,-63, 0x3D0,65537,-62,
    0x3D1,65537,-57, 0x3D5,65537,-47, 0x3D6,65537,-54, 0x3D7,65537,-8, 0x3D9,131084,-1, 0x3F0,65537,-86,
    0x3F1,65537,-80, 0x3F2,65537,7, 0x3F3,65537,-116, 0x3F5,65537,-96, 0x3F8,65537,-1, 0x3FB,65537,-1,
    0x430,65568,-32, 0x450,65552,-80, 0x461,131089,-1, 0x48B,131099,-1, 0x4C2,131079,-1, 0x4CF,65537,-15,
    0x4D1,131120,-1, 0x561,65574,-48, 0x10D0,65579,3008, 0x10FD,65539,3008, 0x13F8,65542,-8, 0x1C80,65537,-6254,
    0x1C81,65537,-6253, 0x1C82,65537,-6244, 0x1C83,65538,-6242, 0x1C85,65537,-6243, 0x1C86,65537,-6236, 0x1C87,65537,-6181,
    0x1C88,65537,35266, 0x1C8A,65537,-1, 0x1D79,65537,35332, 0x1D7D,65537,3814, 0x1D8E,65537,35384, 0x1E01,131147,-1,
    0x1E9B,65537,-59, 0x1EA1,131120,-1, 0x1F00,65544,8, 0x1F10,65542,8, 0x1F20,65544,8, 0x1F30,65544,8,
    0x1F40,65542,8, 0x1F51,131076,8, 0x1F60,65544,8, 0x1F70,65538,74, 0x1F72,65540,86, 0x1F76,65538,100,
    0x1F78,65538,128, 0x1F7A,65538,112, 0x1F7C,65538,126, 0x1FB0,65538,8, 0x1FBE,65537,-7205, 0x1FD0,65538,8,
    0x1FE0,65538,8, 0x1FE5,65537,7, 0x214E,65537,-28, 0x2170,65552,-16, 0x2184,65537,-1, 0x24D0,65562,-26,
    0x2C30,65584,-48, 0x2C61,65537,-1, 0x2C65,65537,-10795, 0x2C66,65537,-10792, 0x2C68,131075,-1, 0x2C73,65537,-1,
    0x2C76,65537,-1, 0x2C81,131122,-1, 0x2CEC,131074,-1, 0x2CF3,65537,-1, 0x2D00,65574,-7264, 0x2D27,65537,-7264,
    0x2D2D,65537,-7264, 0xA641,131095,-1, 0xA681,131086,-1, 0xA723,131079,-1, 0xA733,131103,-1, 0xA77A,131074,-1,
    0xA77F,131077,-1, 0xA78C,65537,-1, 0xA791,131074,-1, 0xA794,65537,48, 0xA797,131082,-1, 0xA7B5,131080,-1,
    0xA7C8,131074,-1, 0xA7CD,131080,-1, 0xA7F6,65537,-1, 0xAB53,65537,-928, 0xAB70,65616,-38864, 0xFF41,65562,-32,
    0x10428,65576,-40, 0x104D8,65572,-40, 0x10597,65547,-39, 0x105A3,65551,-39, 0x105B3,65543,-39, 0x105BB,65538,-39,
    0x10CC0,65587,-64, 0x10D70,65558,-32, 0x118C0,65568,-32, 0x16E60,65568,-32, 0x16EBB,65561,-27, 0x1E922,65570,-34,
};
static const uint32_t cm_uni_to_upper_more[408] = {
    0xDF,0x53,0x53,0x0,
    0x149,0x2BC,0x4E,0x0,
    0x1F0,0x4A,0x30C,0x0,
    0x390,0x399,0x308,0x301,
    0x3B0,0x3A5,0x308,0x301,
    0x587,0x535,0x552,0x0,
    0x1E96,0x48,0x331,0x0,
    0x1E97,0x54,0x308,0x0,
    0x1E98,0x57,0x30A,0x0,
    0x1E99,0x59,0x30A,0x0,
    0x1E9A,0x41,0x2BE,0x0,
    0x1F50,0x3A5,0x313,0x0,
    0x1F52,0x3A5,0x313,0x300,
    0x1F54,0x3A5,0x313,0x301,
    0x1F56,0x3A5,0x313,0x342,
    0x1F80,0x1F08,0x399,0x0,
    0x1F81,0x1F09,0x399,0x0,
    0x1F82,0x1F0A,0x399,0x0,
    0x1F83,0x1F0B,0x399,0x0,
    0x1F84,0x1F0C,0x399,0x0,
    0x1F85,0x1F0D,0x399,0x0,
    0x1F86,0x1F0E,0x399,0x0,
    0x1F87,0x1F0F,0x399,0x0,
    0x1F88,0x1F08,0x399,0x0,
    0x1F89,0x1F09,0x399,0x0,
    0x1F8A,0x1F0A,0x399,0x0,
    0x1F8B,0x1F0B,0x399,0x0,
    0x1F8C,0x1F0C,0x399,0x0,
    0x1F8D,0x1F0D,0x399,0x0,
    0x1F8E,0x1F0E,0x399,0x0,
    0x1F8F,0x1F0F,0x399,0x0,
    0x1F90,0x1F28,0x399,0x0,
    0x1F91,0x1F29,0x399,0x0,
    0x1F92,0x1F2A,0x399,0x0,
    0x1F93,0x1F2B,0x399,0x0,
    0x1F94,0x1F2C,0x399,0x0,
    0x1F95,0x1F2D,0x399,0x0,
    0x1F96,0x1F2E,0x399,0x0,
    0x1F97,0x1F2F,0x399,0x0,
    0x1F98,0x1F28,0x399,0x0,
    0x1F99,0x1F29,0x399,0x0,
    0x1F9A,0x1F2A,0x399,0x0,
    0x1F9B,0x1F2B,0x399,0x0,
    0x1F9C,0x1F2C,0x399,0x0,
    0x1F9D,0x1F2D,0x399,0x0,
    0x1F9E,0x1F2E,0x399,0x0,
    0x1F9F,0x1F2F,0x399,0x0,
    0x1FA0,0x1F68,0x399,0x0,
    0x1FA1,0x1F69,0x399,0x0,
    0x1FA2,0x1F6A,0x399,0x0,
    0x1FA3,0x1F6B,0x399,0x0,
    0x1FA4,0x1F6C,0x399,0x0,
    0x1FA5,0x1F6D,0x399,0x0,
    0x1FA6,0x1F6E,0x399,0x0,
    0x1FA7,0x1F6F,0x399,0x0,
    0x1FA8,0x1F68,0x399,0x0,
    0x1FA9,0x1F69,0x399,0x0,
    0x1FAA,0x1F6A,0x399,0x0,
    0x1FAB,0x1F6B,0x399,0x0,
    0x1FAC,0x1F6C,0x399,0x0,
    0x1FAD,0x1F6D,0x399,0x0,
    0x1FAE,0x1F6E,0x399,0x0,
    0x1FAF,0x1F6F,0x399,0x0,
    0x1FB2,0x1FBA,0x399,0x0,
    0x1FB3,0x391,0x399,0x0,
    0x1FB4,0x386,0x399,0x0,
    0x1FB6,0x391,0x342,0x0,
    0x1FB7,0x391,0x342,0x399,
    0x1FBC,0x391,0x399,0x0,
    0x1FC2,0x1FCA,0x399,0x0,
    0x1FC3,0x397,0x399,0x0,
    0x1FC4,0x389,0x399,0x0,
    0x1FC6,0x397,0x342,0x0,
    0x1FC7,0x397,0x342,0x399,
    0x1FCC,0x397,0x399,0x0,
    0x1FD2,0x399,0x308,0x300,
    0x1FD3,0x399,0x308,0x301,
    0x1FD6,0x399,0x342,0x0,
    0x1FD7,0x399,0x308,0x342,
    0x1FE2,0x3A5,0x308,0x300,
    0x1FE3,0x3A5,0x308,0x301,
    0x1FE4,0x3A1,0x313,0x0,
    0x1FE6,0x3A5,0x342,0x0,
    0x1FE7,0x3A5,0x308,0x342,
    0x1FF2,0x1FFA,0x399,0x0,
    0x1FF3,0x3A9,0x399,0x0,
    0x1FF4,0x38F,0x399,0x0,
    0x1FF6,0x3A9,0x342,0x0,
    0x1FF7,0x3A9,0x342,0x399,
    0x1FFC,0x3A9,0x399,0x0,
    0xFB00,0x46,0x46,0x0,
    0xFB01,0x46,0x49,0x0,
    0xFB02,0x46,0x4C,0x0,
    0xFB03,0x46,0x46,0x49,
    0xFB04,0x46,0x46,0x4C,
    0xFB05,0x53,0x54,0x0,
    0xFB06,0x53,0x54,0x0,
    0xFB13,0x544,0x546,0x0,
    0xFB14,0x544,0x535,0x0,
    0xFB15,0x544,0x53B,0x0,
    0xFB16,0x54E,0x546,0x0,
    0xFB17,0x544,0x53D,0x0,
};
static const int32_t cm_uni_to_lower[555] = {
    0x41,65562,32, 0xC0,65559,32, 0xD8,65543,32, 0x100,131096,1, 0x132,131075,1, 0x139,131080,1,
    0x14A,131095,1, 0x178,65537,-121, 0x179,131075,1, 0x181,65537,210, 0x182,131074,1, 0x186,65537,206,
    0x187,65537,1, 0x189,65538,205, 0x18B,65537,1, 0x18E,65537,79, 0x18F,65537,202, 0x190,65537,203,
    0x191,65537,1, 0x193,65537,205, 0x194,65537,207, 0x196,65537,211, 0x197,65537,209, 0x198,65537,1,
    0x19C,65537,211, 0x19D,65537,213, 0x19F,65537,214, 0x1A0,131075,1, 0x1A6,65537,218, 0x1A7,65537,1,
    0x1A9,65537,218, 0x1AC,65537,1, 0x1AE,65537,218, 0x1AF,65537,1, 0x1B1,65538,217, 0x1B3,131074,1,
    0x1B7,65537,219, 0x1B8,65537,1, 0x1BC,65537,1, 0x1C4,65537,2, 0x1C5,65537,1, 0x1C7,65537,2,
    0x1C8,65537,1, 0x1CA,65537,2, 0x1CB,131081,1, 0x1DE,131081,1, 0x1F1,65537,2, 0x1F2,131074,1,
    0x1F6,65537,-97, 0x1F7,65537,-56, 0x1F8,131092,1, 0x220,65537,-130, 0x222,131081,1, 0x23A,65537,10795,
    0x23B,65537,1, 0x23D,65537,-163, 0x23E,65537,10792, 0x241,65537,1, 0x243,65537,-195, 0x244,65537,69,
    0x245,65537,71, 0x246,131077,1, 0x370,131074,1, 0x376,65537,1, 0x37F,65537,116, 0x386,65537,38,
    0x388,65539,37, 0x38C,65537,64, 0x38E,65538,63, 0x391,65553,32, 0x3A3,65545,32, 0x3CF,65537,8,
    0x3D8,131084,1, 0x3F4,65537,-60, 0x3F7,65537,1, 0x3F9,65537,-7, 0x3FA,65537,1, 0x3FD,65539,-130,
    0x400,65552,80, 0x410,65568,32, 0x460,131089,1, 0x48A,131099,1, 0x4C0,65537,15, 0x4C1,131079,1,
    0x4D0,131120,1, 0x531,65574,48, 0x10A0,65574,7264, 0x10C7,65537,7264, 0x10CD,65537,7264, 0x13A0,65616,38864,
    0x13F0,65542,8, 0x1C89,65537,1, 0x1C90,65579,-3008, 0x1CBD,65539,-3008, 0x1E00,131147,1, 0x1E9E,65537,-7615,
    0x1EA0,131120,1, 0x1F08,65544,-8, 0x1F18,65542,-8, 0x1F28,65544,-8, 0x1F38,65544,-8, 0x1F48,65542,-8,
    0x1F59,131076,-8, 0x1F68,65544,-8, 0x1F88,65544,-8, 0x1F98,65544,-8, 0x1FA8,65544,-8, 0x1FB8,65538,-8,
    0x1FBA,65538,-74, 0x1FBC,65537,-9, 0x1FC8,65540,-86, 0x1FCC,65537,-9, 0x1FD8,65538,-8, 0x1FDA,65538,-100,
    0x1FE8,65538,-8, 0x1FEA,65538,-112, 0x1FEC,65537,-7, 0x1FF8,65538,-128, 0x1FFA,65538,-126, 0x1FFC,65537,-9,
    0x2126,65537,-7517, 0x212A,65537,-8383, 0x212B,65537,-8262, 0x2132,65537,28, 0x2160,65552,16, 0x2183,65537,1,
    0x24B6,65562,26, 0x2C00,65584,48, 0x2C60,65537,1, 0x2C62,65537,-10743, 0x2C63,65537,-3814, 0x2C64,65537,-10727,
    0x2C67,131075,1, 0x2C6D,65537,-10780, 0x2C6E,65537,-10749, 0x2C6F,65537,-10783, 0x2C70,65537,-10782, 0x2C72,65537,1,
    0x2C75,65537,1, 0x2C7E,65538,-10815, 0x2C80,131122,1, 0x2CEB,131074,1, 0x2CF2,65537,1, 0xA640,131095,1,
    0xA680,131086,1, 0xA722,131079,1, 0xA732,131103,1, 0xA779,131074,1, 0xA77D,65537,-35332, 0xA77E,131077,1,
    0xA78B,65537,1, 0xA78D,65537,-42280, 0xA790,131074,1, 0xA796,131082,1, 0xA7AA,65537,-42308, 0xA7AB,65537,-42319,
    0xA7AC,65537,-42315, 0xA7AD,65537,-42305, 0xA7AE,65537,-42308, 0xA7B0,65537,-42258, 0xA7B1,65537,-42282, 0xA7B2,65537,-42261,
    0xA7B3,65537,928, 0xA7B4,131080,1, 0xA7C4,65537,-48, 0xA7C5,65537,-42307, 0xA7C6,65537,-35384, 0xA7C7,131074,1,
    0xA7CB,65537,-42343, 0xA7CC,131080,1, 0xA7DC,65537,-42561, 0xA7F5,65537,1, 0xFF21,65562,32, 0x10400,65576,40,
    0x104B0,65572,40, 0x10570,65547,39, 0x1057C,65551,39, 0x1058C,65543,39, 0x10594,65538,39, 0x10C80,65587,64,
    0x10D50,65558,32, 0x118A0,65568,32, 0x16E40,65568,32, 0x16EA0,65561,27, 0x1E900,65570,34,
};
static const uint32_t cm_uni_to_lower_more[4] = {
    0x130,0x69,0x307,0x0,
};
static bool cm_uni_in(const uint32_t *t, int64_t n, uint32_t c) {
    int64_t lo = 0, hi = n / 2;
    while (lo < hi) {
        int64_t mid = (lo + hi) / 2;
        if (c < t[mid * 2]) hi = mid;
        else if (c > t[mid * 2 + 1]) lo = mid + 1;
        else return true;
    }
    return false;
}
#define CM_UNI_IN(t, c) cm_uni_in(t, (int64_t)(sizeof t / sizeof t[0]), c)
/* What the character `c` is: 1 a letter, 2 a number, 4 white space, 8 upper case, 16 lower case. */
int32_t cm_uni_kind(int32_t c);
/* Functions that a program calls by name have one home: the first part of a program in parts. */
#if !defined(CM_PART) || CM_PART == 0
int32_t cm_uni_kind(int32_t c) {
    uint32_t u = (uint32_t)c;
    if (u < 0x80) {
        return (u >= 'a' && u <= 'z') ? 17 : (u >= 'A' && u <= 'Z') ? 9 : (u >= '0' && u <= '9') ? 2
             : (u == ' ' || (u >= 9 && u <= 13)) ? 4 : 0;
    }
    return (CM_UNI_IN(cm_uni_letter, u) ? 1 : 0) | (CM_UNI_IN(cm_uni_number, u) ? 2 : 0) | (CM_UNI_IN(cm_uni_space, u) ? 4 : 0)
         | (CM_UNI_IN(cm_uni_upper_set, u) ? 8 : 0) | (CM_UNI_IN(cm_uni_lower_set, u) ? 16 : 0);
}
#endif
/* The characters that `c` becomes in the other case, into `out`; how many there are. */
static int cm_uni_case(const int32_t *runs, int64_t n, const uint32_t *more, int64_t m, uint32_t c, uint32_t out[3]) {
    for (int64_t i = 0; i < m; i += 4) {
        if (more[i] == c) {
            int k = 0;
            while (k < 3 && more[i + 1 + k]) { out[k] = more[i + 1 + k]; k++; }
            return k;
        }
    }
    int64_t lo = 0, hi = n / 3;
    while (lo < hi) { /* the last run that starts at `c` or before */
        int64_t mid = (lo + hi) / 2;
        if ((uint32_t)runs[mid * 3] <= c) lo = mid + 1; else hi = mid;
    }
    out[0] = c;
    if (lo > 0) {
        const int32_t *r = runs + (lo - 1) * 3;
        uint32_t start = (uint32_t)r[0], count = (uint32_t)r[1] & 0xFFFF, stride = (uint32_t)r[1] >> 16;
        if (c < start + count * stride && (c - start) % stride == 0) out[0] = (uint32_t)((int64_t)c + r[2]);
    }
    return 1;
}
/* What a word can have between its letters, like an apostrophe or an accent (Case_Ignorable). */
static const uint32_t cm_uni_ignorable[928] = {
    0x27,0x27, 0x2E,0x2E, 0x3A,0x3A, 0x5E,0x5E, 0x60,0x60, 0xA8,0xA8, 0xAD,0xAD, 0xAF,0xAF,
    0xB4,0xB4, 0xB7,0xB8, 0x2B0,0x36F, 0x374,0x375, 0x37A,0x37A, 0x384,0x385, 0x387,0x387, 0x483,0x489,
    0x559,0x559, 0x55F,0x55F, 0x591,0x5BD, 0x5BF,0x5BF, 0x5C1,0x5C2, 0x5C4,0x5C5, 0x5C7,0x5C7, 0x5F4,0x5F4,
    0x600,0x605, 0x610,0x61A, 0x61C,0x61C, 0x640,0x640, 0x64B,0x65F, 0x670,0x670, 0x6D6,0x6DD, 0x6DF,0x6E8,
    0x6EA,0x6ED, 0x70F,0x70F, 0x711,0x711, 0x730,0x74A, 0x7A6,0x7B0, 0x7EB,0x7F5, 0x7FA,0x7FA, 0x7FD,0x7FD,
    0x816,0x82D, 0x859,0x85B, 0x888,0x888, 0x890,0x891, 0x897,0x89F, 0x8C9,0x902, 0x93A,0x93A, 0x93C,0x93C,
    0x941,0x948, 0x94D,0x94D, 0x951,0x957, 0x962,0x963, 0x971,0x971, 0x981,0x981, 0x9BC,0x9BC, 0x9C1,0x9C4,
    0x9CD,0x9CD, 0x9E2,0x9E3, 0x9FE,0x9FE, 0xA01,0xA02, 0xA3C,0xA3C, 0xA41,0xA42, 0xA47,0xA48, 0xA4B,0xA4D,
    0xA51,0xA51, 0xA70,0xA71, 0xA75,0xA75, 0xA81,0xA82, 0xABC,0xABC, 0xAC1,0xAC5, 0xAC7,0xAC8, 0xACD,0xACD,
    0xAE2,0xAE3, 0xAFA,0xAFF, 0xB01,0xB01, 0xB3C,0xB3C, 0xB3F,0xB3F, 0xB41,0xB44, 0xB4D,0xB4D, 0xB55,0xB56,
    0xB62,0xB63, 0xB82,0xB82, 0xBC0,0xBC0, 0xBCD,0xBCD, 0xC00,0xC00, 0xC04,0xC04, 0xC3C,0xC3C, 0xC3E,0xC40,
    0xC46,0xC48, 0xC4A,0xC4D, 0xC55,0xC56, 0xC62,0xC63, 0xC81,0xC81, 0xCBC,0xCBC, 0xCBF,0xCBF, 0xCC6,0xCC6,
    0xCCC,0xCCD, 0xCE2,0xCE3, 0xD00,0xD01, 0xD3B,0xD3C, 0xD41,0xD44, 0xD4D,0xD4D, 0xD62,0xD63, 0xD81,0xD81,
    0xDCA,0xDCA, 0xDD2,0xDD4, 0xDD6,0xDD6, 0xE31,0xE31, 0xE34,0xE3A, 0xE46,0xE4E, 0xEB1,0xEB1, 0xEB4,0xEBC,
    0xEC6,0xEC6, 0xEC8,0xECE, 0xF18,0xF19, 0xF35,0xF35, 0xF37,0xF37, 0xF39,0xF39, 0xF71,0xF7E, 0xF80,0xF84,
    0xF86,0xF87, 0xF8D,0xF97, 0xF99,0xFBC, 0xFC6,0xFC6, 0x102D,0x1030, 0x1032,0x1037, 0x1039,0x103A, 0x103D,0x103E,
    0x1058,0x1059, 0x105E,0x1060, 0x1071,0x1074, 0x1082,0x1082, 0x1085,0x1086, 0x108D,0x108D, 0x109D,0x109D, 0x10FC,0x10FC,
    0x135D,0x135F, 0x1712,0x1714, 0x1732,0x1733, 0x1752,0x1753, 0x1772,0x1773, 0x17B4,0x17B5, 0x17B7,0x17BD, 0x17C6,0x17C6,
    0x17C9,0x17D3, 0x17D7,0x17D7, 0x17DD,0x17DD, 0x180B,0x180F, 0x1843,0x1843, 0x1885,0x1886, 0x18A9,0x18A9, 0x1920,0x1922,
    0x1927,0x1928, 0x1932,0x1932, 0x1939,0x193B, 0x1A17,0x1A18, 0x1A1B,0x1A1B, 0x1A56,0x1A56, 0x1A58,0x1A5E, 0x1A60,0x1A60,
    0x1A62,0x1A62, 0x1A65,0x1A6C, 0x1A73,0x1A7C, 0x1A7F,0x1A7F, 0x1AA7,0x1AA7, 0x1AB0,0x1ADD, 0x1AE0,0x1AEB, 0x1B00,0x1B03,
    0x1B34,0x1B34, 0x1B36,0x1B3A, 0x1B3C,0x1B3C, 0x1B42,0x1B42, 0x1B6B,0x1B73, 0x1B80,0x1B81, 0x1BA2,0x1BA5, 0x1BA8,0x1BA9,
    0x1BAB,0x1BAD, 0x1BE6,0x1BE6, 0x1BE8,0x1BE9, 0x1BED,0x1BED, 0x1BEF,0x1BF1, 0x1C2C,0x1C33, 0x1C36,0x1C37, 0x1C78,0x1C7D,
    0x1CD0,0x1CD2, 0x1CD4,0x1CE0, 0x1CE2,0x1CE8, 0x1CED,0x1CED, 0x1CF4,0x1CF4, 0x1CF8,0x1CF9, 0x1D2C,0x1D6A, 0x1D78,0x1D78,
    0x1D9B,0x1DFF, 0x1FBD,0x1FBD, 0x1FBF,0x1FC1, 0x1FCD,0x1FCF, 0x1FDD,0x1FDF, 0x1FED,0x1FEF, 0x1FFD,0x1FFE, 0x200B,0x200F,
    0x2018,0x2019, 0x2024,0x2024, 0x2027,0x2027, 0x202A,0x202E, 0x2060,0x2064, 0x2066,0x206F, 0x2071,0x2071, 0x207F,0x207F,
    0x2090,0x209C, 0x20D0,0x20F0, 0x2C7C,0x2C7D, 0x2CEF,0x2CF1, 0x2D6F,0x2D6F, 0x2D7F,0x2D7F, 0x2DE0,0x2DFF, 0x2E2F,0x2E2F,
    0x3005,0x3005, 0x302A,0x302D, 0x3031,0x3035, 0x303B,0x303B, 0x3099,0x309E, 0x30FC,0x30FE, 0xA015,0xA015, 0xA4F8,0xA4FD,
    0xA60C,0xA60C, 0xA66F,0xA672, 0xA674,0xA67D, 0xA67F,0xA67F, 0xA69C,0xA69F, 0xA6F0,0xA6F1, 0xA700,0xA721, 0xA770,0xA770,
    0xA788,0xA78A, 0xA7F1,0xA7F4, 0xA7F8,0xA7F9, 0xA802,0xA802, 0xA806,0xA806, 0xA80B,0xA80B, 0xA825,0xA826, 0xA82C,0xA82C,
    0xA8C4,0xA8C5, 0xA8E0,0xA8F1, 0xA8FF,0xA8FF, 0xA926,0xA92D, 0xA947,0xA951, 0xA980,0xA982, 0xA9B3,0xA9B3, 0xA9B6,0xA9B9,
    0xA9BC,0xA9BD, 0xA9CF,0xA9CF, 0xA9E5,0xA9E6, 0xAA29,0xAA2E, 0xAA31,0xAA32, 0xAA35,0xAA36, 0xAA43,0xAA43, 0xAA4C,0xAA4C,
    0xAA70,0xAA70, 0xAA7C,0xAA7C, 0xAAB0,0xAAB0, 0xAAB2,0xAAB4, 0xAAB7,0xAAB8, 0xAABE,0xAABF, 0xAAC1,0xAAC1, 0xAADD,0xAADD,
    0xAAEC,0xAAED, 0xAAF3,0xAAF4, 0xAAF6,0xAAF6, 0xAB5B,0xAB5F, 0xAB69,0xAB6B, 0xABE5,0xABE5, 0xABE8,0xABE8, 0xABED,0xABED,
    0xFB1E,0xFB1E, 0xFBB2,0xFBC2, 0xFE00,0xFE0F, 0xFE13,0xFE13, 0xFE20,0xFE2F, 0xFE52,0xFE52, 0xFE55,0xFE55, 0xFEFF,0xFEFF,
    0xFF07,0xFF07, 0xFF0E,0xFF0E, 0xFF1A,0xFF1A, 0xFF3E,0xFF3E, 0xFF40,0xFF40, 0xFF70,0xFF70, 0xFF9E,0xFF9F, 0xFFE3,0xFFE3,
    0xFFF9,0xFFFB, 0x101FD,0x101FD, 0x102E0,0x102E0, 0x10376,0x1037A, 0x10780,0x10785, 0x10787,0x107B0, 0x107B2,0x107BA, 0x10A01,0x10A03,
    0x10A05,0x10A06, 0x10A0C,0x10A0F, 0x10A38,0x10A3A, 0x10A3F,0x10A3F, 0x10AE5,0x10AE6, 0x10D24,0x10D27, 0x10D4E,0x10D4E, 0x10D69,0x10D6D,
    0x10D6F,0x10D6F, 0x10EAB,0x10EAC, 0x10EC5,0x10EC5, 0x10EFA,0x10EFF, 0x10F46,0x10F50, 0x10F82,0x10F85, 0x11001,0x11001, 0x11038,0x11046,
    0x11070,0x11070, 0x11073,0x11074, 0x1107F,0x11081, 0x110B3,0x110B6, 0x110B9,0x110BA, 0x110BD,0x110BD, 0x110C2,0x110C2, 0x110CD,0x110CD,
    0x11100,0x11102, 0x11127,0x1112B, 0x1112D,0x11134, 0x11173,0x11173, 0x11180,0x11181, 0x111B6,0x111BE, 0x111C9,0x111CC, 0x111CF,0x111CF,
    0x1122F,0x11231, 0x11234,0x11234, 0x11236,0x11237, 0x1123E,0x1123E, 0x11241,0x11241, 0x112DF,0x112DF, 0x112E3,0x112EA, 0x11300,0x11301,
    0x1133B,0x1133C, 0x11340,0x11340, 0x11366,0x1136C, 0x11370,0x11374, 0x113BB,0x113C0, 0x113CE,0x113CE, 0x113D0,0x113D0, 0x113D2,0x113D2,
    0x113E1,0x113E2, 0x11438,0x1143F, 0x11442,0x11444, 0x11446,0x11446, 0x1145E,0x1145E, 0x114B3,0x114B8, 0x114BA,0x114BA, 0x114BF,0x114C0,
    0x114C2,0x114C3, 0x115B2,0x115B5, 0x115BC,0x115BD, 0x115BF,0x115C0, 0x115DC,0x115DD, 0x11633,0x1163A, 0x1163D,0x1163D, 0x1163F,0x11640,
    0x116AB,0x116AB, 0x116AD,0x116AD, 0x116B0,0x116B5, 0x116B7,0x116B7, 0x1171D,0x1171D, 0x1171F,0x1171F, 0x11722,0x11725, 0x11727,0x1172B,
    0x1182F,0x11837, 0x11839,0x1183A, 0x1193B,0x1193C, 0x1193E,0x1193E, 0x11943,0x11943, 0x119D4,0x119D7, 0x119DA,0x119DB, 0x119E0,0x119E0,
    0x11A01,0x11A0A, 0x11A33,0x11A38, 0x11A3B,0x11A3E, 0x11A47,0x11A47, 0x11A51,0x11A56, 0x11A59,0x11A5B, 0x11A8A,0x11A96, 0x11A98,0x11A99,
    0x11B60,0x11B60, 0x11B62,0x11B64, 0x11B66,0x11B66, 0x11C30,0x11C36, 0x11C38,0x11C3D, 0x11C3F,0x11C3F, 0x11C92,0x11CA7, 0x11CAA,0x11CB0,
    0x11CB2,0x11CB3, 0x11CB5,0x11CB6, 0x11D31,0x11D36, 0x11D3A,0x11D3A, 0x11D3C,0x11D3D, 0x11D3F,0x11D45, 0x11D47,0x11D47, 0x11D90,0x11D91,
    0x11D95,0x11D95, 0x11D97,0x11D97, 0x11DD9,0x11DD9, 0x11EF3,0x11EF4, 0x11F00,0x11F01, 0x11F36,0x11F3A, 0x11F40,0x11F40, 0x11F42,0x11F42,
    0x11F5A,0x11F5A, 0x13430,0x13440, 0x13447,0x13455, 0x1611E,0x16129, 0x1612D,0x1612F, 0x16AF0,0x16AF4, 0x16B30,0x16B36, 0x16B40,0x16B43,
    0x16D40,0x16D42, 0x16D6B,0x16D6C, 0x16F4F,0x16F4F, 0x16F8F,0x16F9F, 0x16FE0,0x16FE1, 0x16FE3,0x16FE4, 0x16FF2,0x16FF3, 0x1AFF0,0x1AFF3,
    0x1AFF5,0x1AFFB, 0x1AFFD,0x1AFFE, 0x1BC9D,0x1BC9E, 0x1BCA0,0x1BCA3, 0x1CF00,0x1CF2D, 0x1CF30,0x1CF46, 0x1D167,0x1D169, 0x1D173,0x1D182,
    0x1D185,0x1D18B, 0x1D1AA,0x1D1AD, 0x1D242,0x1D244, 0x1DA00,0x1DA36, 0x1DA3B,0x1DA6C, 0x1DA75,0x1DA75, 0x1DA84,0x1DA84, 0x1DA9B,0x1DA9F,
    0x1DAA1,0x1DAAF, 0x1E000,0x1E006, 0x1E008,0x1E018, 0x1E01B,0x1E021, 0x1E023,0x1E024, 0x1E026,0x1E02A, 0x1E030,0x1E06D, 0x1E08F,0x1E08F,
    0x1E130,0x1E13D, 0x1E2AE,0x1E2AE, 0x1E2EC,0x1E2EF, 0x1E4EB,0x1E4EF, 0x1E5EE,0x1E5EF, 0x1E6E3,0x1E6E3, 0x1E6E6,0x1E6E6, 0x1E6EE,0x1E6EF,
    0x1E6F5,0x1E6F5, 0x1E6FF,0x1E6FF, 0x1E8D0,0x1E8D6, 0x1E944,0x1E94B, 0x1F3FB,0x1F3FF, 0xE0001,0xE0001, 0xE0020,0xE007F, 0xE0100,0xE01EF,
};
/* The character at `i`. A byte that is not part of a whole one is its own value. */
static uint32_t cm_uni_at(CmStr s, int64_t i) {
    int64_t k = cm_f___str_char_len(s, i);
    uint32_t c = (unsigned char)s.ptr[i];
    if (k > 1) c &= k == 2 ? 0x1F : k == 3 ? 0x0F : 0x07;
    for (int64_t j = 1; j < k; j++) c = c << 6 | ((unsigned char)s.ptr[i + j] & 0x3F);
    return c;
}
/* Whether a letter with an upper or a lower case comes next to the character at `i`, before it or after it. */
static bool cm_uni_beside(CmStr s, int64_t i, bool before) {
    for (;;) {
        if (before) {
            if (i == 0) return false;
            int64_t end = i--;
            while (i > 0 && end - i < 4 && ((unsigned char)s.ptr[i] & 0xC0) == 0x80) i--;
            if (i + cm_f___str_char_len(s, i) != end) return false;
        } else {
            i += cm_f___str_char_len(s, i);
            if (i >= s.len) return false;
        }
        uint32_t c = cm_uni_at(s, i);
        if (CM_UNI_IN(cm_uni_ignorable, c)) continue;
        /* The others are the capitals like U+01C5, of two letters. */
        return (cm_uni_kind((int32_t)c) & 24) || c == 0x1C5 || c == 0x1C8 || c == 0x1CB || c == 0x1F2 || (c >= 0x1F88 && c < 0x1FB0 && (c & 8))
            || c == 0x1FBC || c == 0x1FCC || c == 0x1FFC;
    }
}
static CmStr cm_str_case(CmStr s, bool upper) {
    bool ascii = true;
    for (int64_t i = 0; i < s.len && ascii; i++) ascii = (unsigned char)s.ptr[i] < 0x80;
    char *p;
    if (ascii) {
        CmStr r = cm_str_new(s.len, &p);
        for (int64_t i = 0; i < s.len; i++) {
            char b = s.ptr[i];
            p[i] = upper ? (b >= 'a' && b <= 'z' ? (char)(b - 32) : b) : (b >= 'A' && b <= 'Z' ? (char)(b + 32) : b);
        }
        return r;
    }
    /* A character grows to 3 at most, each of 4 bytes at most. */
    char *buf = cm_alloc((size_t)s.len * 3 + 4);
    int64_t n = 0;
    for (int64_t i = 0; i < s.len;) {
        int64_t k = cm_f___str_char_len(s, i);
        unsigned char b = (unsigned char)s.ptr[i];
        if (b < 0x80 || (k == 1)) { /* ASCII, or a byte that is not a whole character */
            buf[n++] = (char)(b < 0x80 ? (upper ? (b >= 'a' && b <= 'z' ? b - 32 : b) : (b >= 'A' && b <= 'Z' ? b + 32 : b)) : b);
            i++;
            continue;
        }
        uint32_t c = cm_uni_at(s, i);
        uint32_t out[3];
        int m;
        if (upper) {
            m = cm_uni_case(cm_uni_to_upper, sizeof cm_uni_to_upper / sizeof cm_uni_to_upper[0], cm_uni_to_upper_more,
                            sizeof cm_uni_to_upper_more / sizeof cm_uni_to_upper_more[0], c, out);
        } else if (c == 0x3A3) { /* a capital sigma at the end of a word becomes the final sigma */
            out[0] = cm_uni_beside(s, i, true) && !cm_uni_beside(s, i, false) ? 0x3C2 : 0x3C3;
            m = 1;
        } else {
            m = cm_uni_case(cm_uni_to_lower, sizeof cm_uni_to_lower / sizeof cm_uni_to_lower[0], cm_uni_to_lower_more,
                            sizeof cm_uni_to_lower_more / sizeof cm_uni_to_lower_more[0], c, out);
        }
        for (int t = 0; t < m; t++) {
            uint32_t d = out[t];
            if (d < 0x80) buf[n++] = (char)d;
            else if (d < 0x800) { buf[n++] = (char)(0xC0 | d >> 6); buf[n++] = (char)(0x80 | (d & 0x3F)); }
            else if (d < 0x10000) { buf[n++] = (char)(0xE0 | d >> 12); buf[n++] = (char)(0x80 | (d >> 6 & 0x3F)); buf[n++] = (char)(0x80 | (d & 0x3F)); }
            else { buf[n++] = (char)(0xF0 | d >> 18); buf[n++] = (char)(0x80 | (d >> 12 & 0x3F)); buf[n++] = (char)(0x80 | (d >> 6 & 0x3F)); buf[n++] = (char)(0x80 | (d & 0x3F)); }
        }
        i += k;
    }
    CmStr r = cm_str_new(n, &p);
    memcpy(p, buf, (size_t)n);
    cm_free(buf);
    return r;
}
static CmStr cm_f___str_upper(CmStr s) { return cm_str_case(s, true); }
static CmStr cm_f___str_lower(CmStr s) { return cm_str_case(s, false); }
static bool cm_f___str_is_int(CmStr s) { int64_t v; return cm_parse_int(s, &v); }
static bool cm_f___str_is_float(CmStr s) { double v; return cm_parse_float(s, &v); }

static bool cm_valid_utf8(const unsigned char *p, int64_t len) {
    for (int64_t i = 0; i < len;) {
        /* Most texts have long parts without other letters: eight bytes at a time. Where there is one, more of
           them are likely near. */
        uint64_t eight = ~(uint64_t)0;
        if (i + 8 <= len) memcpy(&eight, p + i, 8);
        if (!(eight & 0x8080808080808080u)) { i += 8; continue; }
        int64_t end = len - i > 32 ? i + 32 : len;
        while (i < end) {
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
    if (f) SetHandleInformation((void *)_get_osfhandle(_fileno(f)), 1, 0); /* other programs do not get it */
#else
    FILE *f = fopen(p, mode);
    if (f) fcntl(fileno(f), F_SETFD, FD_CLOEXEC);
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
CM_STATE(CM_TLS char *cm_buf, = NULL)
CM_STATE(CM_TLS size_t cm_buf_len, = 0)
CM_STATE(CM_TLS size_t cm_buf_cap, = 0)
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

/* What a failed `assert` shows of its values: of long ones only the start. */
CM_STATE(CM_TLS int cm_show_depth, = 0)
static bool cm_show_full(void) { return cm_buf_len > 2000; }
static void cm_show(const char *p) { if (!cm_show_full()) cm_buf_add(p, strlen(p)); }
static bool cm_show_in(void) {
    if (++cm_show_depth < 100) return !cm_show_full();
    cm_show("...");
    return false;
}
/* Before the item `i` of several. Tells whether there is no room for it. */
static bool cm_show_next(int64_t i) {
    if (cm_show_full()) { cm_buf_add("...", 3); return true; }
    if (i > 0) cm_show(", ");
    return false;
}
static void cm_show_text(CmStr s) {
    if (!cm_show_full()) cm_buf_add(s.ptr, (size_t)s.len);
    cm_release_String(s);
}
static void cm_show_str(CmStr s) {
    static const char hex[] = "0123456789abcdef";
    if (cm_show_full()) return;
    cm_buf_add("\"", 1);
    for (int64_t i = 0; i < s.len; i++) {
        unsigned char c = (unsigned char)s.ptr[i];
        if (cm_buf_len > 3000 && (c & 0xC0) != 0x80) { cm_buf_add("...", 3); break; }
        if (c == '\n') cm_buf_add("\\n", 2);
        else if (c == '\t') cm_buf_add("\\t", 2);
        else if (c == '\r') cm_buf_add("\\r", 2);
        else if (c == '"' || c == '\\') { char e[2] = { '\\', (char)c }; cm_buf_add(e, 2); }
        else if (c < 32) { char e[6] = { '\\', 'u', '{', hex[c >> 4], hex[c & 15], '}' }; cm_buf_add(e, 6); }
        else cm_buf_add(s.ptr + i, 1);
    }
    cm_buf_add("\"", 1);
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
CM_STATE(CM_TLS CmStr cm_io, = { "", 0, NULL })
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
    /* The size that the system tells, and one more to see that it ends there. It may be wrong: the file can grow,
       and some files say 0. */
#ifdef _WIN32
    struct _stat64 st;
    bool sized = _fstat64(_fileno(f), &st) == 0;
#else
    struct stat st;
    bool sized = fstat(fileno(f), &st) == 0;
#endif
    if (sized && (st.st_mode & S_IFMT) == S_IFREG && st.st_size >= 4096 && st.st_size < 1 << 30) cap = (size_t)st.st_size + 1;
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

CM_STATE(int cm_argc, = 0)
#ifdef _WIN32
CM_STATE(wchar_t **cm_argv, = NULL) /* from Windows itself: `main` gets them in the system code page */
static void cm_args_init(int argc, char **argv) {
    (void)argc; (void)argv;
    cm_argv = CommandLineToArgvW(GetCommandLineW(), &cm_argc);
    /* Files and other programs get the bytes as they are, like on other systems: the C library would put
     * a `\r` before each `\n`. A console stays as it is, where Ctrl+Z ends the input. */
    FILE *all[] = { stdin, stdout, stderr };
    for (int i = 0; i < 3; i++) {
        int f = _fileno(all[i]);
        if (f >= 0 && !_isatty(f)) _setmode(f, 0x8000 /* _O_BINARY */);
    }
}
static CmStr cm_f___arg(int64_t i) { cm_buf_add_wide(cm_argv[i + 1]); return cm_f___buf_take(); }
#else
CM_STATE(char **cm_argv, = NULL)
static void cm_args_init(int argc, char **argv) { cm_argc = argc; cm_argv = argv; }
static CmStr cm_f___arg(int64_t i) { return cm_str_from_buf(cm_argv[i + 1], strlen(cm_argv[i + 1])); }
#endif
static int64_t cm_f___arg_count(void) { return cm_argc > 1 ? cm_argc - 1 : 0; }

static _Noreturn void cm_exit(int64_t code) {
    cm_end();
    fflush(stdout);
    exit((int)code);
}

/* ---- files in parts ----
 * An open file is the environment of the function that does everything with it. What `op` means is
 * in `std/io.cm`. */
typedef struct {
    CmEnv env;
    FILE *f;
    bool own; /* closes at the end; the standard streams do not */
    int64_t busy;
    CmStr path;
} CmFile;

static int64_t cm_file_do(CmEnv *e, int64_t op, CmStr text) {
    CmFile *c = (CmFile *)e;
    /* Threads that use the same file take turns, also when one of them closes it. */
    while (cm_next(&c->busy) > 1) { cm_dec(&c->busy); cm_f___sleep(1); }
    int64_t r = 0;
    const char *what = op <= 1 || op == 6 ? "cannot read `" : "cannot write `";
    if (op == 5) {
        r = c->f ? 0 : 2; /* `cm_f___file` has set the reason */
    } else if (!c->f) {
        if (op != 4) { cm_io_fail(what, c->path, "it is closed"); r = 2; }
    } else if (op < 0) {
        size_t want = (size_t)-op, cap = want < 65536 ? want : 65536, len = 0, n;
        char *buf = cm_alloc(cap);
        errno = 0;
        while ((n = fread(buf + len, 1, cap - len, c->f)) > 0) {
            len += n;
            if (len == want) break;
            if (len == cap) {
                cap = want / 2 < cap ? want : cap * 2;
                char *nb = cm_alloc(cap);
                memcpy(nb, buf, len);
                cm_free(buf);
                buf = nb;
            }
        }
        if (ferror(c->f)) { cm_io_fail(what, c->path, strerror(errno ? errno : EIO)); clearerr(c->f); r = 2; }
        else cm_io_set(cm_str_from_buf(buf, len));
        cm_free(buf);
    } else if (op == 6) {
        char *buf = cm_alloc(65536);
        errno = 0;
        size_t n = fread(buf, 1, 65536, c->f);
        if (ferror(c->f)) { cm_io_fail("cannot read `", c->path, strerror(errno ? errno : EIO)); clearerr(c->f); r = 2; }
        else cm_io_set(cm_str_from_buf(buf, n));
        cm_free(buf);
    } else if (op == 7) {
        int64_t to = 0;
        cm_parse_int(text, &to);
#ifdef _WIN32
        bool ok = _fseeki64(c->f, to, SEEK_SET) == 0;
#else
        bool ok = fseeko(c->f, (off_t)to, SEEK_SET) == 0;
#endif
        if (!ok) { cm_io_fail("cannot go to another place in `", c->path, strerror(errno)); r = 2; }
    } else if (op == 8) {
        r = 0; /* a file never waits */
    } else if (op == 9) {
#ifdef _WIN32
        bool ok = fflush(c->f) == 0 && _commit(_fileno(c->f)) == 0;
#else
        bool ok = fflush(c->f) == 0 && fsync(fileno(c->f)) == 0;
#endif
        if (!ok) { cm_io_fail("cannot write `", c->path, strerror(errno)); r = 2; }
    } else if (op <= 1) {
        size_t cap = 256, len = 0;
        char *buf = cm_alloc(cap);
        int ch = EOF;
        errno = 0;
        cm_file_lock(c->f);
        while ((ch = getc(c->f)) != EOF && !(op == 0 && ch == '\n')) {
            if (len == cap) {
                char *nb = cm_alloc(cap * 2);
                memcpy(nb, buf, len);
                cm_free(buf);
                buf = nb;
                cap *= 2;
            }
            buf[len++] = (char)ch;
        }
        int failed = ferror(c->f) ? (errno ? errno : EIO) : 0;
        if (failed) clearerr(c->f);
        cm_file_unlock(c->f);
        if (op == 0 && ch == EOF && len == 0) r = 1;
        if (op == 0 && ch == '\n' && len > 0 && buf[len - 1] == '\r') len--;
        if (failed) { cm_io_fail(what, c->path, strerror(failed)); r = 2; }
        else if (!cm_valid_utf8((unsigned char *)buf, (int64_t)len)) { cm_io_fail(what, c->path, "it is not UTF-8 text"); r = 2; }
        else cm_io_set(cm_str_from_buf(buf, len));
        cm_free(buf);
    } else {
        bool ok = true;
        errno = 0;
        if (op == 2) ok = fwrite(text.ptr, 1, (size_t)text.len, c->f) == (size_t)text.len;
        else if (op == 3 || !c->own) ok = fflush(c->f) == 0;
        else { ok = fclose(c->f) == 0; c->f = NULL; }
        if (!ok) { cm_io_fail(what, c->path, strerror(errno ? errno : EIO)); r = 2; }
    }
    cm_dec(&c->busy);
    return r;
}
static void cm_file_drop(CmEnv *e) {
    CmFile *c = (CmFile *)e;
    if (c->f && c->own) fclose(c->f);
    cm_release_String(c->path);
}
#ifdef CM_SYSTEM
static CmFn cm_stdin_stream(void); /* in `system.h` */
static CmFn cm_f___file(CmStr path, int64_t kind) {
    if (kind == 3) return cm_stdin_stream();
    CmFile *c = cm_alloc(sizeof *c);
    c->env = (CmEnv){ 1, cm_file_drop };
    c->busy = 0;
    c->own = kind < 3;
    c->path = kind < 3 ? cm_retain_String(path) : kind == 4 ? CM_S("standard output") : CM_S("standard error");
    c->f = kind == 4 ? stdout : kind == 5 ? stderr : cm_open(path, kind == 0 ? "rb" : kind == 1 ? "wb" : "ab");
    if (!c->f) cm_io_fail(kind == 0 ? "cannot read `" : "cannot write `", path, strerror(errno));
    return (CmFn){ (CmCode)cm_file_do, &c->env };
}
#endif

/* ---- values that must be closed ----
 * The environment of the function of a `Resource` (see `std/resource.cm`). */
typedef struct { CmEnv env; CmFn close; int64_t closed; } CmResource;

/* Runs code of the program, also while something that holds the resource is being released. What
 * that code releases must not wait in the queue of that release. */
static CM_APART bool cm_resource_close(CmResource *r) {
    if (cm_next(&r->closed) > 1) { cm_dec(&r->closed); return false; }
    CmDrop *drops = cm_drops;
    size_t len = cm_drops_len, cap = cm_drops_cap;
    int depth = cm_drop_depth;
    cm_drops = NULL;
    cm_drops_len = cm_drops_cap = 0;
    cm_drop_depth = 0;
    ((void (*)(CmEnv *))r->close.code)(r->close.env);
    cm_drops = drops;
    cm_drops_len = len;
    cm_drops_cap = cap;
    cm_drop_depth = depth;
    return true;
}
static bool cm_resource_do(CmEnv *e, int64_t op) {
    CmResource *r = (CmResource *)e;
    return op == 0 ? cm_resource_close(r) : cm_count(&r->closed) > 0;
}
#ifdef CM_LIBRARY
static void cm_close_released(CmResource *r);
#else
#define cm_close_released(r) cm_resource_close(r)
#endif
static void cm_resource_drop(CmEnv *e) {
    CmResource *r = (CmResource *)e;
    cm_close_released(r);
    cm_release_Fn(r->close);
}
static CmFn cm_f___resource(CmFn close) {
    CmResource *r = cm_alloc(sizeof *r);
    r->env = (CmEnv){ 1, cm_resource_drop };
    r->close = cm_retain_Fn(close);
    r->closed = 0;
    return (CmFn){ (CmCode)cm_resource_do, &r->env };
}

/* ---- the system ---- */
CM_STATE(CM_TLS CmStr cm_extra, = { "", 0, NULL })
static CmStr cm_f___io_extra(void) { CmStr r = cm_extra; cm_extra = CM_S(""); return r; }

/* Text from outside, with U+FFFD for what is not UTF-8. */
static CmStr cm_str_lossy(const char *p, size_t len) {
    if (cm_valid_utf8((const unsigned char *)p, (int64_t)len)) return cm_str_from_buf(p, len);
    for (size_t i = 0; i < len;) {
        unsigned char c = (unsigned char)p[i];
        size_t n = c < 0x80 ? 1 : c >= 0xF0 ? 4 : c >= 0xE0 ? 3 : 2;
        if (i + n <= len && cm_valid_utf8((const unsigned char *)p + i, (int64_t)n)) { cm_buf_add(p + i, n); i += n; }
        else { cm_buf_add("\xEF\xBF\xBD", 3); i++; }
    }
    return cm_f___buf_take();
}

/* Text for a C function: it ends with a zero and has no other one. `copy` is what to free later. */
static const char *cm_text_to_c(CmStr s, char **copy) {
    *copy = NULL;
    if (memchr(s.ptr, 0, (size_t)s.len))
        cm_panic(cm_caller_line, cm_caller_col, "text for a C function cannot have a zero character in it");
    if (s.ptr[s.len] == 0) return s.ptr;
    *copy = cm_cstr(s);
    return *copy;
}
static CmStr cm_text_from_c(const char *p, const char *what) {
    if (!p) {
        char msg[300];
        snprintf(msg, sizeof msg, "%.200s gave no text (a null pointer)", what);
        cm_panic(cm_caller_line, cm_caller_col, msg);
    }
    return cm_str_lossy(p, strlen(p));
}
/* Text that C gives to a function of the program. Its memory is C's, so it is copied. */
static CmStr cm_text_in(CmStr s, int line, int col) {
    if (s.len < 0 || (!s.ptr && s.len > 0)) cm_panic(line, col, "C gave text that is not valid");
    return s.len == 0 ? CM_S("") : cm_str_lossy(s.ptr, (size_t)s.len);
}
/* The same for a list. */
static void cm_check_list(const void *ptr, int64_t len, int line, int col) {
    if (len < 0 || (!ptr && len > 0)) cm_panic(line, col, "C gave a list that is not valid");
}
static CmStr cm_f___text_at(uint64_t at) { const char *p = (const char *)(uintptr_t)at; return cm_str_lossy(p, strlen(p)); }

static CmStr cm_f___os(void) {
#if defined(_WIN32)
    return CM_S("windows");
#elif defined(__ANDROID__)
    return CM_S("android");
#elif defined(__linux__)
    return CM_S("linux");
#elif defined(__APPLE__)
    return CM_S("macos");
#else
    return CM_S("other");
#endif
}

static bool cm_f___env(CmStr name) {
    CmPathChar *n = name.len ? cm_path(name) : NULL;
    if (!n) return false;
#ifdef _WIN32
    const wchar_t *v = _wgetenv(n);
    if (v) { cm_buf_add_wide(v); cm_io_set(cm_f___buf_take()); }
#else
    const char *v = getenv(n);
    if (v) cm_io_set(cm_str_lossy(v, strlen(v)));
#endif
    cm_path_free(n);
    return v != NULL;
}

static bool cm_f___current_dir(void) {
#ifdef _WIN32
    wchar_t *d = _wgetcwd(NULL, 0);
    if (d) { cm_buf_add_wide(d); cm_io_set(cm_f___buf_take()); }
#else
    char *d = getcwd(NULL, 0);
    if (d) cm_io_set(cm_str_lossy(d, strlen(d)));
#endif
    if (!d) return cm_io_fail("cannot find the folder `", CM_S("."), strerror(errno));
    free(d);
    return true;
}

#ifdef __APPLE__
int _NSGetExecutablePath(char *path, uint32_t *size);
#endif
/* Where the program that is running is. */
static bool cm_f___program_path(void) {
#ifdef _WIN32
    static wchar_t d[32768];
    if (GetModuleFileNameW(NULL, d, 32768)) { cm_buf_add_wide(d); cm_io_set(cm_f___buf_take()); return true; }
#else
    char *d = NULL;
#ifdef __APPLE__
    static char p[4096];
    uint32_t size = sizeof p;
    if (_NSGetExecutablePath(p, &size) == 0) d = realpath(p, NULL);
#else
    d = realpath("/proc/self/exe", NULL);
#endif
    if (d) { cm_io_set(cm_str_lossy(d, strlen(d))); free(d); return true; }
#endif
    cm_io_set(CM_S("cannot find out where this program is"));
    return false;
}

static int64_t cm_f___time(bool steady) {
#ifdef _WIN32
    if (steady) {
        int64_t n = 0, f = 1;
        QueryPerformanceCounter(&n);
        QueryPerformanceFrequency(&f);
        return n / f * 1000000000 + n % f * 1000000000 / f;
    }
    uint32_t t[2]; /* tenths of microseconds since 1601 */
    GetSystemTimeAsFileTime(t);
    return ((int64_t)((uint64_t)t[1] << 32 | t[0]) - 116444736000000000) * 100;
#else
    struct timespec t;
    clock_gettime(steady ? CLOCK_MONOTONIC : CLOCK_REALTIME, &t);
    return (int64_t)t.tv_sec * 1000000000 + t.tv_nsec;
#endif
}


/* ---- time zones ----
 * The name of the zone that the system is set to, "" if it cannot be known. On Windows the zones come from
 * ICU, which the system has had since Windows 10 1903: the offset of zone `name` at `ms`, in seconds. */
#if !defined(CM_PART) || CM_PART == 0
#ifdef _WIN32
typedef void *(*CmIcuOpen)(const uint16_t *, int32_t, const char *, int32_t, int32_t *);
static struct {
    int ready;
    int32_t (*default_zone)(uint16_t *, int32_t, int32_t *);
    int32_t (*canonical)(const uint16_t *, int32_t, uint16_t *, int32_t, int8_t *, int32_t *);
    CmIcuOpen open;
    void (*set_millis)(void *, double, int32_t *);
    int32_t (*get)(void *, int32_t, int32_t *);
    void (*close)(void *);
} cm_icu;
static bool cm_icu_load(void) {
    if (!cm_icu.ready) {
        void *lib = LoadLibraryW(L"icu.dll");
        if (!lib) lib = LoadLibraryW(L"icuin.dll");
        cm_icu.ready = 2;
        if (lib) {
            *(void **)&cm_icu.default_zone = GetProcAddress(lib, "ucal_getDefaultTimeZone");
            *(void **)&cm_icu.canonical = GetProcAddress(lib, "ucal_getCanonicalTimeZoneID");
            *(void **)&cm_icu.open = GetProcAddress(lib, "ucal_open");
            *(void **)&cm_icu.set_millis = GetProcAddress(lib, "ucal_setMillis");
            *(void **)&cm_icu.get = GetProcAddress(lib, "ucal_get");
            *(void **)&cm_icu.close = GetProcAddress(lib, "ucal_close");
            if (cm_icu.default_zone && cm_icu.canonical && cm_icu.open && cm_icu.set_millis && cm_icu.get && cm_icu.close) cm_icu.ready = 1;
        }
    }
    return cm_icu.ready == 1;
}
#elif defined(__ANDROID__)
#include <sys/system_properties.h>
#endif
const char *cm_time_local_name(void) {
    static char name[128];
    name[0] = 0;
#ifdef _WIN32
    uint16_t w[128];
    int32_t status = 0;
    if (!cm_icu_load()) return name;
    int32_t n = cm_icu.default_zone(w, 127, &status);
    if (status > 0 || n <= 0 || n > 127) return name;
    for (int32_t i = 0; i < n; i++) name[i] = w[i] < 128 ? (char)w[i] : '?';
    name[n] = 0;
#elif defined(__ANDROID__)
    if (__system_property_get("persist.sys.timezone", name) <= 0) name[0] = 0;
#else
    char link[256];
    ssize_t n = readlink("/etc/localtime", link, sizeof link - 1);
    if (n > 0) {
        link[n] = 0;
        const char *at = strstr(link, "zoneinfo/");
        if (at && strlen(at + 9) < sizeof name) strcpy(name, at + 9);
    }
    if (!name[0]) {
        FILE *f = fopen("/etc/timezone", "r");
        if (f) {
            if (fgets(name, sizeof name, f)) name[strcspn(name, " \r\n")] = 0;
            else name[0] = 0;
            fclose(f);
        }
    }
#endif
    return name;
}
int64_t cm_time_offset(const char *name, int64_t ms) {
#ifdef _WIN32
    uint16_t w[128], canonical[128];
    size_t n = strlen(name);
    if (n == 0 || n > 127 || !cm_icu_load()) return -1000000000;
    for (size_t i = 0; i < n; i++) w[i] = (unsigned char)name[i];
    int32_t status = 0;
    int8_t system = 0;
    cm_icu.canonical(w, (int32_t)n, canonical, 127, &system, &status);
    if (status > 0 || !system) return -1000000000;
    void *cal = cm_icu.open(w, (int32_t)n, "en_US", 1, &status);
    if (status > 0 || !cal) return -1000000000;
    cm_icu.set_millis(cal, (double)ms, &status);
    int64_t offset = (int64_t)cm_icu.get(cal, 15, &status) + cm_icu.get(cal, 16, &status); /* UCAL_ZONE_OFFSET, UCAL_DST_OFFSET */
    cm_icu.close(cal);
    return status > 0 ? -1000000000 : offset / 1000;
#else
    (void)name; (void)ms;
    return -1000000000;
#endif
}
#endif

/* ---- what waits to be used again ----
 * A pattern keeps what its searches worked out (`std/regex.cm`): a search takes it out, changes it, and puts it back.
 * No thread waits for another. One that finds nothing makes its own, and one that finds no room lets its own go. */
#ifdef CM_THREADS
#if defined(_MSC_VER) && !defined(__clang__)
static void *cm_spare_take(void **p) { return _InterlockedExchangePointer(p, NULL); }
static bool cm_spare_leave(void **p, void *v) { return _InterlockedCompareExchangePointer(p, v, NULL) == NULL; }
#else
static void *cm_spare_take(void **p) {
    return __atomic_load_n(p, __ATOMIC_RELAXED) ? __atomic_exchange_n(p, NULL, __ATOMIC_ACQ_REL) : NULL;
}
static bool cm_spare_leave(void **p, void *v) {
    void *none = NULL;
    return __atomic_compare_exchange_n(p, &none, v, false, __ATOMIC_ACQ_REL, __ATOMIC_RELAXED);
}
#endif
#else
static void *cm_spare_take(void **p) {
    void *v = *p;
    *p = NULL;
    return v;
}
static bool cm_spare_leave(void **p, void *v) {
    if (*p) return false;
    *p = v;
    return true;
}
#endif
#define CM_SPARES 8
typedef struct {
    CmEnv env;
    void (*drop)(void *);
    void *items[CM_SPARES];
} CmSpares;
static void cm_spares_drop(CmEnv *e) {
    CmSpares *s = (CmSpares *)e;
    for (int i = 0; i < CM_SPARES; i++) if (s->items[i]) s->drop(s->items[i]);
}
static CmFn cm_spares_new(CmCode op, void (*drop)(void *)) {
    CmSpares *s = cm_alloc(sizeof *s);
    s->env = (CmEnv){ 1, cm_spares_drop };
    s->drop = drop;
    for (int i = 0; i < CM_SPARES; i++) s->items[i] = NULL;
    return (CmFn){ op, &s->env };
}
/* Takes one out for an empty array, or else puts it in, and gives it back if there is no room. */
static void *cm_spares_do(CmEnv *e, void *v) {
    CmSpares *s = (CmSpares *)e;
    for (int i = 0; i < CM_SPARES; i++) {
        if (v) {
            if (cm_spare_leave(&s->items[i], v)) return NULL;
        } else {
            void *r = cm_spare_take(&s->items[i]);
            if (r) return r;
        }
    }
    return v;
}

/* ---- threads ----
 * One lock guards every task and channel; a thread that cannot go on waits for the condition of
 * the thing it needs. Counting the waiting threads tells when no thread can go on. */
/* A constant that is made when it is first used: 0, 1 while a thread makes it, then 2. */
typedef struct CmMade CmMade;
struct CmMade {
    int64_t state;
    const char *who;
#ifdef CM_LIBRARY
    CmMade *outer; /* what the same thread began before this one */
#endif
};

#ifdef CM_THREADS
CM_STATE(CmLock cm_lock_all, = CM_LOCK_START)
static void cm_lock(void) { cm_lock_take(&cm_lock_all); }
static void cm_unlock(void) { cm_lock_leave(&cm_lock_all); }
#ifdef _WIN32
typedef struct { void *p; } CmCond;
__declspec(dllimport) int __stdcall SleepConditionVariableSRW(CmCond *, CmLock *, unsigned long, unsigned long);
__declspec(dllimport) void __stdcall WakeAllConditionVariable(CmCond *);
__declspec(dllimport) void *__stdcall CreateThread(void *, size_t, unsigned long(__stdcall *)(void *), void *, unsigned long, unsigned long *);
#define CM_COND_START { NULL }
#define cm_cond_init(c) ((c)->p = NULL)
#define cm_cond_free(c) ((void)(c))
#define cm_cond_wait(c) SleepConditionVariableSRW(c, &cm_lock_all, 0xFFFFFFFFul, 0)
#define cm_cond_wake(c) WakeAllConditionVariable(c)
#else
typedef pthread_cond_t CmCond;
#define CM_COND_START PTHREAD_COND_INITIALIZER
#define cm_cond_init(c) pthread_cond_init(c, NULL)
#define cm_cond_free(c) pthread_cond_destroy(c)
#define cm_cond_wait(c) pthread_cond_wait(c, &cm_lock_all)
#define cm_cond_wake(c) pthread_cond_broadcast(c)
#endif

/* Something that threads wait for: how many do, and how often they were woken. */
typedef struct { CmCond cond; int64_t waiting, wakes; } CmEvent;
CM_STATE(int64_t cm_running, = 0) /* threads besides the main one */
CM_STATE(int64_t cm_waiting, = 0) /* threads that wait, the main one included */
CM_STATE(CmEvent cm_all_done,)

static void cm_check_stuck(void) {
#ifdef CM_LIBRARY
    return; /* the threads of the program around it are not known */
#endif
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
    cm_release_String(cm_f___io_extra());
    cm_memory_end();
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
CM_STATE(CmEvent cm_const_made, = { CM_COND_START, 0, 0 })
CM_STATE(CM_TLS char cm_this_thread,)
#ifdef CM_LIBRARY
CM_STATE(CM_TLS CmMade *cm_making, = NULL) /* the constants that this thread makes now */
#endif
/* Whether a constant is made already. If not, the caller makes it now, and calls `cm_made_now`. Other
 * threads that need it wait for that. */
static bool cm_made(CmMade *m, int line, int col) {
    if (cm_count(&m->state) == 2) return true;
    cm_lock();
    while (m->state == 1 && m->who != &cm_this_thread) cm_event_wait(&cm_const_made);
    int64_t state = m->state;
    if (state == 0) {
        cm_next(&m->state); /* the first line reads it without the lock */
        m->who = &cm_this_thread;
#ifdef CM_LIBRARY
        m->outer = cm_making;
        cm_making = m;
#endif
    }
    cm_unlock();
    if (state == 1) cm_panic(line, col, "this constant needs its own value");
    return state == 2;
}
static void cm_made_now(CmMade *m) {
    cm_lock();
#ifdef CM_LIBRARY
    cm_making = m->outer;
#endif
    cm_next(&m->state);
    cm_event_wake(&cm_const_made);
    cm_unlock();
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
    cm_cond_init(&cm_all_done.cond); /* nobody uses it before this; all zeros is not valid on macOS */
    while (cm_running > 0) cm_event_wait(&cm_all_done);
    cm_unlock();
    fflush(stdout);
}

/* A channel is the environment of the function that does everything with it. The values are arrays
 * of one item each, in a circular buffer. */
typedef struct CmChannel CmChannel;
struct CmChannel {
    CmEnv env;
    void (*drop)(void *);
    void **items;
    int64_t first, len, cap, limit;
    bool closed;
    CmEvent changed;
#ifdef CM_LIBRARY
    CmChannel *outer; /* the shared value that the same thread took before this one */
#endif
};
#ifdef CM_LIBRARY
CM_STATE(CM_TLS CmChannel *cm_taken, = NULL) /* the shared values that this thread has now */
#endif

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
#ifdef CM_LIBRARY
    if (op == 5) cm_taken = c->outer;
#endif
    if (op == 0 || op == 5) {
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
        while (op != 3 && c->len == 0 && !c->closed) cm_event_wait(&c->changed);
        if (c->len > 0) {
            r = c->items[c->first];
            c->first = (c->first + 1) % c->cap;
            c->len--;
            cm_event_wake(&c->changed);
#ifdef CM_LIBRARY
            if (op == 4) {
                c->outer = cm_taken;
                cm_taken = c;
            }
#endif
        }
    }
    cm_unlock();
    return r;
}

/* ---- calls from outside a library ----
 * A panic ends the program, unless the program around the library called `..._catch_panics`. Then it goes back to the
 * call that came from outside, which gives a zero. The functions in between let go of what they have (see `CM_KEEP`). */
#ifdef CM_LIBRARY
#include <setjmp.h>
#ifdef CM_UNWINDS
#include <unwind.h>
/* What the C compiler names as the function that lets go of the values of one that a panic goes back over. It is part of the
 * compiler's own library, which programs in Rust are linked without, on Android and with musl. So there is one here, for when no other is there. */
#if (defined(CM_OWN_PERSONALITY) || (defined(__linux__) && !defined(__GLIBC__))) && (!defined(CM_PART) || CM_PART == 0)
/* A number of the table that the C compiler wrote for a function, in the way that `as` says. `good` ends as false if it is
 * written in another way, one that C compilers have no use for here. */
static uintptr_t cm_table_number(const uint8_t **at, uint8_t as, bool *good) {
    const uint8_t *start = *at;
    uintptr_t n = 0;
    int size = 0;
    switch (as & 15) {
    case 1: { /* 7 bits in each byte */
        int shift = 0;
        uint8_t b;
        do {
            b = *(*at)++;
            if (shift < 64) n |= (uintptr_t)(b & 127) << shift;
            shift += 7;
        } while (b & 128);
        break;
    }
    case 2: case 10: size = 2; break;
    case 3: case 11: size = 4; break;
    case 0: case 4: case 12: size = 8; break;
    default: *good = false;
    }
    if (size) {
        memcpy(&n, start, (size_t)size); /* both processors have the low byte first */
        if ((as & 8) && size < 8 && (n >> (size * 8 - 1))) n |= ~(uintptr_t)0 << (size * 8);
        *at += size;
    }
    if ((as & 0x70) == 0x10) {
        if (n) n += (uintptr_t)start;
    } else if (as & 0x70) {
        *good = false;
    }
    if (as & 0x80) *good = false;
    return n;
}
__attribute__((weak, visibility("hidden"))) _Unwind_Reason_Code __gcc_personality_v0(int version, _Unwind_Action does,
        _Unwind_Exception_Class kind, struct _Unwind_Exception *thrown, struct _Unwind_Context *at) {
    (void)kind;
    if (version != 1 || !(does & _UA_CLEANUP_PHASE)) return _URC_CONTINUE_UNWIND;
    const uint8_t *table = (const uint8_t *)(uintptr_t)_Unwind_GetLanguageSpecificData(at);
    if (!table) return _URC_CONTINUE_UNWIND;
    bool good = true;
    uintptr_t function = _Unwind_GetRegionStart(at), place = _Unwind_GetIP(at) - 1 - function, pads = function;
    uint8_t as = *table++;
    if (as != 0xFF) pads = cm_table_number(&table, as, &good);
    as = *table++;
    if (as != 0xFF) cm_table_number(&table, 1, &good); /* where the types of exceptions are, which C has none of */
    as = *table++;
    uintptr_t len = cm_table_number(&table, 1, &good);
    const uint8_t *end = table + len;
    while (good && table < end) {
        uintptr_t start = cm_table_number(&table, as, &good), size = cm_table_number(&table, as, &good);
        uintptr_t pad = cm_table_number(&table, as, &good);
        cm_table_number(&table, 1, &good);
        if (!good || !pad || place < start || place - start >= size) continue;
        _Unwind_SetGR(at, __builtin_eh_return_data_regno(0), (uintptr_t)thrown);
        _Unwind_SetGR(at, __builtin_eh_return_data_regno(1), 0);
        _Unwind_SetIP(at, pads + pad);
        return _URC_INSTALL_CONTEXT;
    }
    return _URC_CONTINUE_UNWIND;
}
#endif
#endif
#ifdef _WIN32
#define CM_SETJMP(at) setjmp(at)
#define CM_LONGJMP(at) longjmp(at, 1)
#else /* without the signal mask, which costs a call of the system on some */
#define CM_SETJMP(at) _setjmp(at)
#define CM_LONGJMP(at) _longjmp(at, 1)
#endif
typedef struct CmCall CmCall;
struct CmCall {
    CmCall *outer;
    CmMade *making;
    CmChannel *taken;
    size_t buf_len;
    bool late;
    volatile bool began; /* the function itself, so it may have changed what it was given */
    jmp_buf back;
#ifdef CM_UNWINDS
    void *frame; /* of the function that has this */
    struct _Unwind_Exception thrown;
#endif
};
CM_STATE(int64_t cm_catching, = 0)
CM_STATE(CM_TLS CmCall *cm_call, = NULL) /* where a panic of this thread goes back to */
CM_STATE(CM_TLS CmStr cm_panicked, = { "", 0, NULL }) /* the first one that nobody asked for yet */
CM_STATE(CM_TLS bool cm_late, = false) /* there was one while a value was released */

/* Whether a panic can come back to this call. `cm_call_end` must follow. What can panic is in another function than
 * the call itself, because only whole functions let go of what they have. */
#ifdef CM_UNWINDS
#define CM_CALL_START(c) ((c)->frame = __builtin_frame_address(0), cm_call_start(c))
#else
#define CM_CALL_START(c) cm_call_start(c)
#endif
static void cm_call_from_here(CmCall *c) {
    c->making = cm_making;
    c->taken = cm_taken;
    c->buf_len = cm_buf_len;
    cm_call = c;
}
static bool cm_call_start(CmCall *c) {
    c->outer = cm_call;
    c->late = cm_late;
    c->began = false;
    cm_call = NULL;
    cm_late = false;
    if (cm_count(&cm_catching) == 0) return false;
    /* C that was called while a value is released or compared: that work cannot be left half done. */
    if (cm_drop_depth || cm_deep_level || cm_hash_level || cm_show_depth) return false;
    cm_call_from_here(c);
    return true;
}
static void cm_call_end(CmCall *c) {
    cm_call = c->outer;
    cm_late = c->late;
}

static _Noreturn void cm_call_failed(CmCall *c) {
    cm_call_end(c);
    CM_LONGJMP(c->back);
}
#ifdef CM_UNWINDS
/* Called for each function that a panic goes back over, before that one lets go of what it has. The function that has
 * `c` has nothing else, so it does not matter whether this already ends at it or at the one that called it. The one that
 * called it is of another program, and must not notice. */
static _Unwind_Reason_Code cm_unwound(int version, _Unwind_Action does, _Unwind_Exception_Class kind, struct _Unwind_Exception *thrown,
                                      struct _Unwind_Context *at, void *call) {
    CmCall *c = call;
    (void)version; (void)kind; (void)thrown;
    if ((does & _UA_END_OF_STACK) || (uintptr_t)_Unwind_GetCFA(at) >= (uintptr_t)c->frame) cm_call_failed(c);
    return _URC_NO_REASON;
}
#endif

static void cm_catch(int line, int col, CmStr msg, bool mine) {
    CmCall *c = cm_call;
    if (!c) return;
    if (cm_panicked.len == 0) {
        const char *file = cm_place_file(&line, &col);
        size_t len = (size_t)msg.len, cap = len + strlen(file) + 40;
        char *text = cm_alloc(cap);
        memcpy(text, msg.ptr, len);
        len += (size_t)snprintf(text + len, cap - len, "\n  at %s:%d:%d", file, line, col);
        cm_panicked = cm_str_from_buf(text, len);
        cm_free(text);
    }
    if (mine) cm_release_String(msg);
    if (cm_buf_len > c->buf_len) cm_buf_len = c->buf_len;
    /* The code of the program never panics while it releases or compares something: see `cm_close_released`. */
    cm_lock();
    /* The next thread that needs such a constant makes it again. */
    for (; cm_making != c->making; cm_making = cm_making->outer) cm_dec(&cm_making->state);
    cm_event_wake(&cm_const_made);
    /* Nobody gets a shared value that may be half changed, and nobody waits for it. */
    for (; cm_taken != c->taken; cm_taken = cm_taken->outer) {
        cm_taken->closed = true;
        cm_event_wake(&cm_taken->changed);
    }
    cm_unlock();
#ifdef CM_UNWINDS
    memset(&c->thrown, 0, sizeof c->thrown);
#ifdef CM_ASAN
    /* It does not know that the functions in between end here, and would take what unwinds over them for a mistake. */
    __asan_handle_no_return();
#endif
    _Unwind_ForcedUnwind(&c->thrown, cm_unwound, c); /* comes back only if it cannot go on */
#endif
    cm_call_failed(c);
}

/* Closes what a resource has while something that has the resource is released. That is never left half done: a panic
 * ends only the closing, and the call from outside fails when it is at its end. */
static CM_APART void cm_close_released(CmResource *r) {
    if (!cm_call) { cm_resource_close(r); return; }
    CmCall c;
#ifdef CM_UNWINDS
    c.frame = __builtin_frame_address(0);
#endif
    c.outer = cm_call;
    c.late = cm_late;
    cm_call_from_here(&c);
    /* `cm_resource_close` puts these aside, and a panic goes back over it. */
    CmDrop *drops = cm_drops;
    size_t len = cm_drops_len, cap = cm_drops_cap;
    int depth = cm_drop_depth;
    if (CM_SETJMP(c.back) != 0) {
        cm_drops = drops;
        cm_drops_len = len;
        cm_drops_cap = cap;
        cm_drop_depth = depth;
        cm_late = true;
        return;
    }
    cm_resource_close(r);
    cm_call_end(&c);
}
/* At the end of a call from outside, when it has let go of everything but its result. */
static void cm_call_late(void) {
    if (cm_late) cm_panic(0, 0, "a value could not be closed");
}
static CmStr cm_take_panic(void) { CmStr s = cm_panicked; cm_panicked = CM_S(""); return s; }

/* C has a pointer to a value that only the library knows the inside of. After the value there is a number: 1 when a
 * panic may have left the value half changed. */
#define CM_HANDLE_SIZE(type) ((sizeof(type) + 7) / 8 * 8 + 8)
#define CM_BROKEN(type, a) (*(int64_t *)((char *)(a) + CM_HANDLE_SIZE(type) - 8))
#endif
#else
static bool cm_made(CmMade *m, int line, int col) {
    if (m->state == 2) return true;
    if (m->state == 1) cm_panic(line, col, "this constant needs its own value");
    m->state = 1;
    return false;
}
static void cm_made_now(CmMade *m) { m->state = 2; }
static void cm_tasks_end(void) {}
#endif
