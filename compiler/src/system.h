/* The part of the CM runtime for programs that use the system: other programs, pipes, terminals,
 * sockets, details of files, and changes in folders. It follows `runtime.h` in programs that need it. */

/* ---- other programs ----
 * A program and its arguments are one text, each ended by a NUL; so are the changes to the
 * environment, as `NAME=value`, where an empty value takes the variable away. */
#ifdef CM_THREADS
#define cm_start_lock() cm_lock()
#define cm_start_unlock() cm_unlock()
#else
#define cm_start_lock() ((void)0)
#define cm_start_unlock() ((void)0)
#endif

static CmStr cm_read_back(FILE *f) {
    size_t cap = 4096, len = 0, n;
    char *buf = cm_alloc(cap);
    fseek(f, 0, SEEK_SET);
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
    CmStr r = cm_str_lossy(buf, len);
    cm_free(buf);
    return r;
}

/* How to start a program. Only one thread starts one at a time: until it runs, what it gets could
 * otherwise reach the program of another thread too. */
typedef struct {
    CmStr cmd, dir, env, name;
    bool own_streams; /* it has `std`; otherwise the streams of this program */
#ifdef _WIN32
    void *std[3];
    void *console; /* of a terminal */
    void *process, *job;
    uint32_t pid;
#else
    int std[3];
    bool group;
    const char *terminal; /* the file of a terminal */
    pid_t pid;
#endif
} CmStart;

#ifdef _WIN32
__declspec(dllimport) int __stdcall AssignProcessToJobObject(void *, void *);
__declspec(dllimport) void *__stdcall CreateJobObjectW(void *, const wchar_t *);
__declspec(dllimport) int __stdcall FreeEnvironmentStringsW(wchar_t *);
__declspec(dllimport) wchar_t *__stdcall GetEnvironmentStringsW(void);
__declspec(dllimport) uint32_t __stdcall ResumeThread(void *);
__declspec(dllimport) int __stdcall InitializeProcThreadAttributeList(void *, uint32_t, uint32_t, size_t *);
__declspec(dllimport) int __stdcall UpdateProcThreadAttribute(void *, uint32_t, size_t, void *, size_t, void *, size_t *);
__declspec(dllimport) void __stdcall DeleteProcThreadAttributeList(void *);
__declspec(dllimport) void *__stdcall CreateFileW(const wchar_t *, uint32_t, uint32_t, void *, uint32_t, uint32_t, void *);
__declspec(dllimport) uint32_t __stdcall GetCurrentProcessId(void);
__declspec(dllimport) uint32_t __stdcall GetTempPathW(uint32_t, wchar_t *);

/* An argument in the form that the C library of the other program takes apart. */
static void cm_quote(CmStr a) {
    bool plain = a.len > 0;
    for (int64_t i = 0; i < a.len; i++) if (strchr(" \t\n\v\"", a.ptr[i])) plain = false;
    if (plain) { cm_buf_add(a.ptr, (size_t)a.len); return; }
    cm_buf_add("\"", 1);
    for (int64_t i = 0; i < a.len; i++) {
        int64_t slashes = 0;
        while (i < a.len && a.ptr[i] == '\\') { slashes++; i++; }
        int64_t n = i == a.len ? slashes * 2 : a.ptr[i] == '"' ? slashes * 2 + 1 : slashes;
        while (n-- > 0) cm_buf_add("\\", 1);
        if (i < a.len) cm_buf_add(a.ptr + i, 1);
    }
    cm_buf_add("\"", 1);
}

static int cm_by_name(const void *a, const void *b) { return _wcsicmp(*(wchar_t *const *)a, *(wchar_t *const *)b); }
/* The environment of this program with the changes, in the form that Windows takes. */
static wchar_t *cm_environment(CmStr env) {
    wchar_t *now = GetEnvironmentStringsW();
    size_t count = 0, added = 0, size = 1;
    for (wchar_t *w = now; *w; w += wcslen(w) + 1) count++;
    for (int64_t i = 0; i < env.len; i++) if (!env.ptr[i]) added++;
    wchar_t **all = cm_alloc((count + added) * sizeof *all), **mine = cm_alloc((added + 1) * sizeof *mine);
    int64_t at = 0;
    for (size_t i = 0; i < added; i++) {
        int64_t n = (int64_t)strlen(env.ptr + at);
        mine[i] = cm_path((CmStr){ env.ptr + at, n, NULL });
        at += n + 1;
    }
    count = 0;
    for (wchar_t *w = now; *w; w += wcslen(w) + 1) {
        const wchar_t *end = wcschr(w + 1, L'=');
        bool keep = true;
        for (size_t i = 0; end && i < added; i++) keep = keep && !(mine[i] && _wcsnicmp(mine[i], w, (size_t)(end - w) + 1) == 0);
        if (keep) all[count++] = w;
    }
    for (size_t i = 0; i < added; i++) {
        bool last = mine[i] && mine[i][wcslen(mine[i]) - 1] != L'=';
        for (size_t j = i + 1; last && j < added; j++) last = !(mine[j] && _wcsnicmp(mine[j], mine[i], (size_t)(wcschr(mine[i], L'=') - mine[i]) + 1) == 0);
        if (last) all[count++] = mine[i];
    }
    qsort(all, count, sizeof *all, cm_by_name);
    for (size_t i = 0; i < count; i++) size += wcslen(all[i]) + 1;
    wchar_t *block = cm_alloc((size + 1) * sizeof *block), *p = block;
    for (size_t i = 0; i < count; i++) { wcscpy(p, all[i]); p += wcslen(p) + 1; }
    p[0] = 0;
    if (count == 0) p[1] = 0;
    for (size_t i = 0; i < added; i++) cm_free(mine[i]);
    cm_free(mine);
    cm_free(all);
    FreeEnvironmentStringsW(now);
    return block;
}

static bool cm_launch(CmStart *s) {
    for (int64_t i = 0; i < s->cmd.len;) {
        int64_t n = (int64_t)strlen(s->cmd.ptr + i);
        if (i > 0) cm_buf_add(" ", 1);
        cm_quote((CmStr){ s->cmd.ptr + i, n, NULL });
        i += n + 1;
    }
    CmStr line = cm_f___buf_take();
    wchar_t *wide = cm_path(line), *wdir = s->dir.len ? cm_path(s->dir) : NULL;
    cm_release_String(line);
    wchar_t *block = s->env.len ? cm_environment(s->env) : NULL;
    struct {
        uint32_t size; wchar_t *a, *b, *c; uint32_t d[7]; uint32_t flags; uint16_t show, e; uint8_t *f; void *std[3]; void *more;
    } start;
    memset(&start, 0, sizeof start);
    start.size = (uint32_t)(sizeof start - (s->console ? 0 : sizeof start.more));
    start.flags = 0x100; /* use `std` */
    uint32_t how = 4 | 0x400; /* it waits for its job; the environment is UTF-16 */
    if (s->own_streams) how |= 0x08000000; /* no window */
    if (s->console) {
        size_t size = 0;
        InitializeProcThreadAttributeList(NULL, 1, 0, &size);
        start.more = cm_alloc(size);
        InitializeProcThreadAttributeList(start.more, 1, 0, &size);
        UpdateProcThreadAttribute(start.more, 0, 0x20016, s->console, sizeof(void *), NULL, NULL);
        how = (how & ~0x08000000u) | 0x80000;
    }
    cm_start_lock();
    for (int i = 0; !s->console && i < 3; i++) {
        start.std[i] = s->own_streams ? s->std[i] : GetStdHandle((uint32_t)-10 - (uint32_t)i);
        SetHandleInformation(start.std[i], 1, 1); /* the program may have it */
    }
    struct { void *process, *thread; uint32_t pid, tid; } made;
    int ok = wide && (wdir || !s->dir.len) && CreateProcessW(NULL, wide, NULL, NULL, !s->console, how, block, wdir, &start, &made);
    uint32_t why = ok ? 0 : GetLastError();
    for (int i = 0; s->own_streams && !s->console && i < 3; i++) SetHandleInformation(start.std[i], 1, 0);
    cm_start_unlock();
    if (start.more) { DeleteProcThreadAttributeList(start.more); cm_free(start.more); }
    cm_path_free(wide);
    cm_path_free(wdir);
    cm_free(block);
    if (!ok) {
        return cm_io_fail("cannot run `", s->name, why == 2 || why == 3 ? "there is no such program" : why == 267 ? "there is no such folder" : "Windows refuses to start it");
    }
    s->process = made.process;
    s->pid = made.pid;
    /* What it starts itself is in the job too. */
    s->job = CreateJobObjectW(NULL, NULL);
    if (s->job && !AssignProcessToJobObject(s->job, made.process)) { CloseHandle(s->job); s->job = NULL; }
    ResumeThread(made.thread);
    CloseHandle(made.thread);
    return true;
}
/* Runs it to its end. */
static int64_t cm_start_wait(CmStart *s) {
    if (!cm_launch(s)) return -1;
    uint32_t code = 0;
    WaitForSingleObject(s->process, 0xFFFFFFFFu);
    GetExitCodeProcess(s->process, &code);
    CloseHandle(s->process);
    if (s->job) CloseHandle(s->job);
    return code;
}
#else
#include <signal.h>
#include <sys/ioctl.h>
#include <termios.h>
extern char **environ;

/* The environment of this program with the changes. The texts are not copies. */
static char **cm_environment(CmStr env, bool terminal) {
    size_t count = 0, added = 0, n = 0;
    while (environ && environ[count]) count++;
    for (int64_t i = 0; i < env.len; i++) if (!env.ptr[i]) added++;
    char **all = cm_alloc((count + added + 2) * sizeof *all);
    /* The last one with a name counts. */
    for (size_t k = 0; k < count + added; k++) {
        const char *e = NULL;
        const char *at = env.ptr;
        if (k < count) e = environ[k];
        else for (size_t i = count; i <= k; i++) { e = at; at += strlen(at) + 1; }
        size_t name = strcspn(e, "=") + 1;
        bool keep = k < count || e[name] != 0;
        for (const char *o = at; o < env.ptr + env.len; o += strlen(o) + 1) keep = keep && strncmp(o, e, name) != 0;
        if (terminal && strncmp(e, "TERM=", 5) == 0) { if (k < count) keep = false; else terminal = false; }
        if (keep) all[n++] = (char *)(uintptr_t)e;
    }
    if (terminal) all[n++] = (char *)(uintptr_t)"TERM=xterm-256color";
    all[n] = NULL;
    return all;
}

/* The caller has the lock. */
static bool cm_launch(CmStart *s) {
    size_t count = 0;
    for (int64_t i = 0; i < s->cmd.len; i++) if (!s->cmd.ptr[i]) count++;
    const char **argv = cm_alloc((count + 1) * sizeof *argv);
    const char *at = s->cmd.ptr;
    for (size_t i = 0; i < count; i++) { argv[i] = at; at += strlen(at) + 1; }
    argv[count] = NULL;
    char *folder = s->dir.len ? cm_path(s->dir) : NULL;
    char **env = s->env.len || s->terminal ? cm_environment(s->env, s->terminal != NULL) : NULL;
    int tell[2], why = 0;
    s->pid = -1;
    if (s->dir.len && !folder) why = ENOENT;
    else if (pipe(tell) != 0) why = errno;
    else {
        fcntl(tell[0], F_SETFD, FD_CLOEXEC);
        fcntl(tell[1], F_SETFD, FD_CLOEXEC);
        pid_t pid = fork();
        if (pid == 0) {
            bool ok = true;
            signal(SIGPIPE, SIG_DFL);
            if (s->terminal) {
                int t = -1;
                ok = setsid() >= 0 && (t = open(s->terminal, O_RDWR)) >= 0;
                if (ok) ioctl(t, TIOCSCTTY, 0);
                for (int i = 0; ok && i < 3; i++) ok = dup2(t, i) >= 0;
                if (t > 2) close(t);
            } else if (s->group) setpgid(0, 0);
            if (s->own_streams && !s->terminal) {
                /* First out of the way of 0, 1 and 2, in case one of them was closed. */
                for (int i = 0; ok && i < 3; i++) ok = (s->std[i] = fcntl(s->std[i], F_DUPFD_CLOEXEC, 3)) >= 0;
                for (int i = 0; ok && i < 3; i++) ok = dup2(s->std[i], i) >= 0;
            }
            if (ok && folder) ok = chdir(folder) == 0;
            if (env) environ = env;
            if (ok) execvp(argv[0], (char *const *)argv);
            int e = errno;
            if (write(tell[1], &e, sizeof e) < 0) _exit(127);
            _exit(127);
        }
        if (pid < 0) why = errno;
        close(tell[1]);
        ssize_t n;
        while (pid > 0 && (n = read(tell[0], &why, sizeof why)) < 0 && errno == EINTR) {}
        close(tell[0]);
        if (why && pid > 0) while (waitpid(pid, NULL, 0) < 0 && errno == EINTR) {}
        s->pid = pid;
    }
    cm_path_free(folder);
    cm_free(env);
    cm_free(argv);
    return !why || cm_io_fail("cannot run `", s->name, strerror(why));
}
static int64_t cm_start_wait(CmStart *s) {
    cm_start_lock();
    bool ok = cm_launch(s);
    cm_start_unlock();
    if (!ok) return -1;
    int status = 0;
    while (waitpid(s->pid, &status, 0) < 0 && errno == EINTR) {}
    return WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
}
#endif

/* A file without a name that goes when it is closed. */
static FILE *cm_no_name(void) {
#ifdef __ANDROID__
    /* Older ones look only in a folder that apps do not have. */
    const char *folder = getenv("TMPDIR");
    char name[1024];
    if ((size_t)snprintf(name, sizeof name, "%s/cmXXXXXX", folder ? folder : "/data/local/tmp") >= sizeof name) return NULL;
    int file = mkstemp(name);
    if (file < 0) return NULL;
    unlink(name);
    fcntl(file, F_SETFD, FD_CLOEXEC);
    return fdopen(file, "w+b");
#elif defined(_WIN32)
    /* `tmpfile` of the older C library there writes into the first folder of the disk, where not everyone
     * may, and gives two threads the same name. */
    static int64_t count;
    wchar_t name[300];
    uint32_t end = GetTempPathW(261, name);
    if (end == 0 || end > 261) return NULL;
    for (int tries = 0; tries < 100; tries++) {
        uint64_t number = (uint64_t)GetCurrentProcessId() << 32 | (uint32_t)cm_next(&count);
        wchar_t *p = name + end;
        *p++ = 'c';
        *p++ = 'm';
        for (int i = 60; i >= 0; i -= 4) *p++ = L"0123456789abcdef"[number >> i & 15];
        *p = 0;
        /* To read and write, only if it is new; it is for a short time, and goes when it is closed. */
        void *h = CreateFileW(name, 0xc0000000u, 7, NULL, 1, 0x04000100u, NULL);
        if (h != (void *)-1) {
            int file = _open_osfhandle((intptr_t)h, 0);
            FILE *f = file < 0 ? NULL : _fdopen(file, "w+b");
            if (!f && file >= 0) _close(file);
            else if (!f) CloseHandle(h);
            return f;
        }
        if (GetLastError() != 80 && GetLastError() != 5) return NULL; /* it is there already, or is just going */
    }
    return NULL;
#else
    return tmpfile();
#endif
}

/* Runs a program to its end. Gives its exit code, or -1 and the reason. Its input and outputs are
 * temporary files, which cannot fill up and block as pipes do; without `capture` it has those of
 * this program. */
static int64_t cm_f___process(CmStr cmd, CmStr input, CmStr dir, CmStr env, bool capture) {
    CmStart s;
    memset(&s, 0, sizeof s);
    s.cmd = cmd;
    s.dir = dir;
    s.env = env;
    s.name = (CmStr){ cmd.ptr, (int64_t)strlen(cmd.ptr), NULL };
    s.own_streams = capture;
    FILE *files[3] = { NULL, NULL, NULL };
    fflush(stdout);
    bool ok = true;
    for (int i = 0; capture && ok && i < 3; i++) ok = (files[i] = cm_no_name()) != NULL;
    if (ok && capture && input.len) ok = fwrite(input.ptr, 1, (size_t)input.len, files[0]) == (size_t)input.len;
    if (ok && capture) ok = fflush(files[0]) == 0 && fseek(files[0], 0, SEEK_SET) == 0;
    int64_t code = -1;
    if (!ok) cm_io_fail("cannot run `", s.name, "there is no place for temporary files");
    else {
        for (int i = 0; capture && i < 3; i++) {
#ifdef _WIN32
            s.std[i] = (void *)_get_osfhandle(_fileno(files[i]));
            SetHandleInformation(s.std[i], 1, 0);
#else
            s.std[i] = fileno(files[i]);
            fcntl(s.std[i], F_SETFD, FD_CLOEXEC);
#endif
        }
        code = cm_start_wait(&s);
        if (code >= 0 && capture) {
            cm_io_set(cm_read_back(files[1]));
            cm_release_String(cm_extra);
            cm_extra = cm_read_back(files[2]);
        }
    }
    for (int i = 0; i < 3; i++) if (files[i]) fclose(files[i]);
    return code;
}

/* ---- pipes, sockets and terminals ---- */
#ifdef _WIN32
typedef struct { void *a, *b; uint32_t lo, hi; void *event; } CmOverlapped;
__declspec(dllimport) int __stdcall CancelIoEx(void *, void *);
__declspec(dllimport) int __stdcall CopyFileW(const wchar_t *, const wchar_t *, int);
__declspec(dllimport) void *__stdcall CreateEventW(void *, int, int, const wchar_t *);
__declspec(dllimport) int __stdcall CreatePipe(void **, void **, void *, uint32_t);
__declspec(dllimport) unsigned char __stdcall CreateSymbolicLinkW(const wchar_t *, const wchar_t *, uint32_t);
__declspec(dllimport) int __stdcall FindClose(void *);
__declspec(dllimport) void *__stdcall FindFirstFileW(const wchar_t *, void *);
__declspec(dllimport) uint32_t __stdcall GetFileType(void *);
__declspec(dllimport) int __stdcall GetFileInformationByHandle(void *, void *);
__declspec(dllimport) uint32_t __stdcall GetFinalPathNameByHandleW(void *, wchar_t *, uint32_t, uint32_t);
__declspec(dllimport) void *__stdcall GetModuleHandleW(const wchar_t *);
__declspec(dllimport) int __stdcall GetOverlappedResult(void *, void *, uint32_t *, int);
__declspec(dllimport) void *__stdcall GetProcAddress(void *, const char *);
__declspec(dllimport) void *__stdcall LoadLibraryW(const wchar_t *);
__declspec(dllimport) int __stdcall PeekNamedPipe(void *, void *, uint32_t, uint32_t *, uint32_t *, uint32_t *);
__declspec(dllimport) int __stdcall ReadDirectoryChangesW(void *, void *, uint32_t, int, uint32_t, uint32_t *, void *, void *);
__declspec(dllimport) int __stdcall ReadFile(void *, void *, uint32_t, uint32_t *, void *);
__declspec(dllimport) int __stdcall ResetEvent(void *);
__declspec(dllimport) int __stdcall SetFileTime(void *, const void *, const void *, const void *);
__declspec(dllimport) int __stdcall TerminateJobObject(void *, uint32_t);
__declspec(dllimport) int __stdcall TerminateProcess(void *, uint32_t);
__declspec(dllimport) int __stdcall WriteFile(void *, const void *, uint32_t, uint32_t *, void *);
#ifndef CM_THREADS
__declspec(dllimport) void *__stdcall CreateThread(void *, size_t, unsigned long(__stdcall *)(void *), void *, unsigned long, unsigned long *);
#endif
#else
#include <netdb.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <sys/socket.h>
#endif

/* Sockets. On Windows their functions are in a library that only programs with sockets load. */
#ifdef _WIN32
typedef struct { uint32_t n; uint64_t s[1]; } CmSockets;
typedef struct CmAddress { int flags, family, type, protocol; size_t len; char *name; void *addr; struct CmAddress *next; } CmAddress;
static struct {
    int(__stdcall *start)(uint16_t, void *);
    int(__stdcall *getaddrinfo)(const char *, const char *, const void *, CmAddress **);
    void(__stdcall *freeaddrinfo)(CmAddress *);
    int(__stdcall *getnameinfo)(const void *, int, char *, uint32_t, char *, uint32_t, int);
    uint64_t(__stdcall *socket)(int, int, int, void *, uint32_t, uint32_t);
    int(__stdcall *connect)(uint64_t, const void *, int);
    int(__stdcall *bind)(uint64_t, const void *, int);
    int(__stdcall *listen)(uint64_t, int);
    uint64_t(__stdcall *accept)(uint64_t, void *, int *);
    int(__stdcall *send)(uint64_t, const char *, int, int);
    int(__stdcall *recv)(uint64_t, char *, int, int);
    int(__stdcall *shutdown)(uint64_t, int);
    int(__stdcall *closesocket)(uint64_t);
    int(__stdcall *ioctl)(uint64_t, long, unsigned long *);
    int(__stdcall *setsockopt)(uint64_t, int, int, const char *, int);
    int(__stdcall *getsockopt)(uint64_t, int, int, char *, int *);
    int(__stdcall *select)(int, CmSockets *, CmSockets *, CmSockets *, const void *);
    int(__stdcall *getsockname)(uint64_t, void *, int *);
    int(__stdcall *getpeername)(uint64_t, void *, int *);
    int(__stdcall *error)(void);
} cm_ws;
static bool cm_net_ready(void) {
    static const char *const names[] = { "WSAStartup", "getaddrinfo", "freeaddrinfo", "getnameinfo", "WSASocketW", "connect", "bind", "listen",
        "accept", "send", "recv", "shutdown", "closesocket", "ioctlsocket", "setsockopt", "getsockopt", "select", "getsockname", "getpeername",
        "WSAGetLastError" };
    static bool ready = false;
    cm_start_lock();
    if (!ready) {
        void *lib = LoadLibraryW(L"ws2_32.dll");
        void *found[20];
        static uint64_t about[64];
        ready = lib != NULL;
        for (int i = 0; ready && i < 20; i++) ready = (found[i] = GetProcAddress(lib, names[i])) != NULL;
        if (ready) { memcpy(&cm_ws, found, sizeof cm_ws); ready = cm_ws.start(0x202, about) == 0; }
    }
    cm_start_unlock();
    return ready;
}
static void cm_socket_set(intptr_t s) {
    unsigned long on = 1;
    int yes = 1;
    cm_ws.ioctl((uint64_t)s, (long)0x8004667E, &on); /* it never waits by itself */
    cm_ws.setsockopt((uint64_t)s, 6, 1, (const char *)&yes, sizeof yes); /* what is written leaves at once */
    SetHandleInformation((void *)s, 1, 0);
}
static void cm_socket_close(intptr_t s) { cm_ws.closesocket((uint64_t)s); }
/* Whether the socket can be read or written within `ms`, or has failed. */
static bool cm_socket_wait(intptr_t s, bool write, int64_t ms) {
    CmSockets a = { 1, { (uint64_t)s } }, b = a;
    struct { long s, us; } t = { (long)(ms / 1000), (long)(ms % 1000) * 1000 };
    return cm_ws.select(0, write ? NULL : &a, write ? &a : NULL, &b, &t) != 0;
}
static int cm_socket_error(void) { return cm_ws.error(); }
static bool cm_socket_later(int e) { return e == 10035 || e == 10004; }
static const char *cm_socket_why(int e) {
    switch (e) {
        case 10013: return "Windows does not allow it";
        case 10048: return "Address already in use";
        case 10049: return "this computer does not have that address";
        case 10050: case 10051: case 10065: return "the network or the computer cannot be reached";
        case 10053: case 10054: return "Connection reset by peer";
        case 10060: return "it took too long";
        case 10061: return "Connection refused";
        default: return "Windows reports a failure of the network";
    }
}
#define cm_net_getaddrinfo cm_ws.getaddrinfo
#define cm_net_freeaddrinfo cm_ws.freeaddrinfo
#define CM_ADDR(a) (a)->addr
#define CM_ADDRLEN(a) (int)(a)->len
#define CM_ADDR_NEXT(a) (a)->next
#else
typedef struct addrinfo CmAddress;
static bool cm_net_ready(void) { return true; }
static void cm_no_wait(int fd) { fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK); }
static void cm_socket_set(intptr_t s) {
    int yes = 1;
    cm_no_wait((int)s);
    fcntl((int)s, F_SETFD, FD_CLOEXEC);
    setsockopt((int)s, IPPROTO_TCP, TCP_NODELAY, &yes, sizeof yes);
}
static void cm_socket_close(intptr_t s) { close((int)s); }
static bool cm_socket_wait(intptr_t s, bool write, int64_t ms) {
    struct pollfd p = { (int)s, write ? POLLOUT : POLLIN, 0 };
    return poll(&p, 1, (int)ms) > 0;
}
static int cm_socket_error(void) { return errno; }
static bool cm_socket_later(int e) { return e == EAGAIN || e == EWOULDBLOCK || e == EINTR || e == EINPROGRESS; }
static const char *cm_socket_why(int e) { return e == ETIMEDOUT ? "it took too long" : strerror(e); }
#define cm_net_getaddrinfo getaddrinfo
#define cm_net_freeaddrinfo freeaddrinfo
#define CM_ADDR(a) (a)->ai_addr
#define CM_ADDRLEN(a) (a)->ai_addrlen
#define CM_ADDR_NEXT(a) (a)->ai_next
#endif

/* What a `Reader` and a `Writer` can share: a socket is open until both are closed. */
enum { CM_PIPE = 1, CM_SOCKET, CM_STDIN };
typedef struct { int64_t rc; intptr_t h; int kind; } CmLink;
static CmLink *cm_link_new(intptr_t h, int kind) {
    CmLink *l = cm_alloc(sizeof *l);
    l->rc = 1;
    l->h = h;
    l->kind = kind;
    return l;
}
static void cm_link_free(CmLink *l) {
    if (cm_dec(&l->rc) > 0) return;
    if (l->kind == CM_SOCKET) cm_socket_close(l->h);
#ifdef _WIN32
    else if (l->kind == CM_PIPE) CloseHandle((void *)l->h);
#else
    else if (l->kind == CM_PIPE) close((int)l->h);
#endif
    cm_free(l);
}

/* A running program, a connection or a listener is the environment of the function that does
 * everything with it. `parts` are its streams until `__sys_part` takes them. */
typedef struct { CmEnv env; CmFn parts[3]; } CmHolder;
typedef struct {
    CmHolder is;
    bool failed;
    int64_t busy, code; /* below 0 while it runs */
#ifdef _WIN32
    void *process, *job, *console;
    int64_t console_closed;
    uint32_t pid;
#else
    pid_t pid;
#endif
    CmLink *screen; /* of a terminal, to change its size */
} CmProcess;

/* One direction of a pipe or a socket, with the functions of a file in parts. */
typedef struct {
    CmEnv env;
    CmLink *link; /* NULL: there is never anything to read */
    bool writes;
    int64_t busy, closed;
    char *buf;
    size_t at, len;
    CmStr name;
    CmProcess *terminal; /* on Windows */
} CmStream;

#define CM_CHUNK 65536
CM_STATE(CM_TLS const char *cm_why, = "")

#ifdef _WIN32
typedef int(__stdcall *CmMakeConsole)(uint32_t, void *, void *, uint32_t, void **);
typedef int(__stdcall *CmSizeConsole)(void *, uint32_t);
typedef void(__stdcall *CmCloseConsole)(void *);
static void *cm_console_function(const char *name) { return GetProcAddress(GetModuleHandleW(L"kernel32.dll"), name); }
static unsigned long __stdcall cm_console_close(void *console) {
    CmCloseConsole f;
    void *p = cm_console_function("ClosePseudoConsole");
    memcpy(&f, &p, sizeof f);
    f(console);
    return 0;
}
/* A terminal stays open after its program ends. What is still in it comes out when it closes,
 * which waits for a reader: so another thread does it. */
static void cm_terminal_ended(CmProcess *p) {
    if (cm_count(&p->console_closed) > 0 || WaitForSingleObject(p->process, 0) != 0) return;
    if (cm_next(&p->console_closed) > 1) return;
    void *h = CreateThread(NULL, 0, cm_console_close, p->console, 0, NULL);
    if (h) CloseHandle(h); else cm_console_close(p->console);
}
static bool cm_stream_ready(CmStream *s, bool write, int64_t ms) {
    void *h = (void *)s->link->h;
    if (s->link->kind == CM_SOCKET) return cm_socket_wait(s->link->h, write, ms);
    if (write) return true;
    uint32_t type = s->link->kind == CM_STDIN ? GetFileType(h) : 3;
    if (type == 2) return WaitForSingleObject(h, (uint32_t)ms) == 0; /* the keyboard */
    if (type != 3) return true;
    int64_t end = cm_f___time(true) + ms * 1000000;
    for (;;) {
        uint32_t there = 0;
        if (!PeekNamedPipe(h, NULL, 0, NULL, &there, NULL) || there > 0) return true;
        if (s->terminal) cm_terminal_ended(s->terminal);
        if (cm_f___time(true) >= end || cm_count(&s->closed) > 0) return false;
        Sleep(1);
    }
}
#else
static bool cm_stream_ready(CmStream *s, bool write, int64_t ms) { return cm_socket_wait(s->link->h, write, ms); }
#endif

/* Reads what there is into the empty buffer, and waits for something. Gives how much it is, 0 at the
 * end and -1 after a failure, with the reason in `cm_why`. */
static int64_t cm_stream_fill(CmStream *s) {
    s->at = s->len = 0;
    if (!s->link) return 0;
    if (!s->buf) s->buf = cm_alloc(CM_CHUNK);
    for (;;) {
        if (cm_count(&s->closed) > 0) { cm_why = "it is closed"; return -1; }
        int64_t n;
#ifdef _WIN32
        if (s->link->kind == CM_SOCKET) {
            if (!cm_stream_ready(s, false, 100)) continue;
            n = cm_ws.recv((uint64_t)s->link->h, s->buf, CM_CHUNK, 0);
        } else {
            if (s->terminal && !cm_stream_ready(s, false, 100)) continue;
            uint32_t got = 0;
            if (ReadFile((void *)s->link->h, s->buf, CM_CHUNK, &got, NULL)) {
                if (got == 0 && s->link->kind == CM_PIPE) continue;
                if (s->link->kind == CM_STDIN && got > 0 && s->buf[0] == 26 && GetFileType((void *)s->link->h) == 2) got = 0; /* Ctrl+Z */
                s->len = got;
                return got;
            }
            uint32_t e = GetLastError();
            if (e == 995) continue; /* `close` stopped it */
            if (e == 109 || e == 38 || e == 232 || e == 233 || (e == 6 && s->link->kind == CM_STDIN)) return 0;
            cm_why = "Windows cannot read it";
            return -1;
        }
#else
        if (!cm_stream_ready(s, false, 100)) continue;
        n = s->link->kind == CM_SOCKET ? recv((int)s->link->h, s->buf, CM_CHUNK, 0) : read((int)s->link->h, s->buf, CM_CHUNK);
        if (n < 0 && errno == EIO && s->link->kind == CM_PIPE) return 0; /* a terminal whose program ended */
#endif
        if (n >= 0) { s->len = (size_t)n; return n; }
        int e = cm_socket_error();
        if (cm_socket_later(e)) continue;
        cm_why = cm_socket_why(e);
        return -1;
    }
}

#ifndef MSG_NOSIGNAL
#define MSG_NOSIGNAL 0
#endif
static bool cm_stream_write(CmStream *s, const char *p, size_t len) {
    while (len > 0) {
        if (cm_count(&s->closed) > 0) { cm_why = "it is closed"; return false; }
        size_t part = len < 1 << 20 ? len : 1 << 20;
        int64_t n;
#ifdef _WIN32
        if (s->link->kind == CM_PIPE) {
            uint32_t put = 0;
            if (!WriteFile((void *)s->link->h, p, (uint32_t)part, &put, NULL)) {
                uint32_t e = GetLastError();
                if (e == 995) continue;
                cm_why = e == 109 || e == 232 || e == 233 ? "nobody reads it any more" : "Windows cannot write it";
                return false;
            }
            n = put;
        } else n = cm_ws.send((uint64_t)s->link->h, p, (int)part, 0);
#else
        n = s->link->kind == CM_SOCKET ? send((int)s->link->h, p, part, MSG_NOSIGNAL) : write((int)s->link->h, p, part);
        if (n < 0 && (errno == EPIPE || errno == EIO)) { cm_why = "nobody reads it any more"; return false; }
#endif
        if (n < 0) {
            int e = cm_socket_error();
            if (!cm_socket_later(e)) { cm_why = cm_socket_why(e); return false; }
            cm_stream_ready(s, true, 100);
            continue;
        }
        p += n;
        len -= (size_t)n;
    }
    return true;
}

static void cm_stream_end(CmStream *s) {
    if (s->link) {
        if (s->link->kind == CM_SOCKET) {
#ifdef _WIN32
            cm_ws.shutdown((uint64_t)s->link->h, s->writes);
#else
            shutdown((int)s->link->h, s->writes ? SHUT_WR : SHUT_RD);
#endif
        }
        cm_link_free(s->link);
    }
    s->link = NULL;
}

/* What `op` means is in `std/io.cm`. */
static int64_t cm_stream_do(CmEnv *e, int64_t op, CmStr text) {
    CmStream *s = (CmStream *)e;
    if (op == 5) return 0;
    if (op == 4 && cm_count(&s->closed) == 0 && !(s->link && s->link->kind == CM_STDIN)) cm_next(&s->closed);
    /* Threads that use the same stream take turns, but closing it stops who waits. */
    while (cm_next(&s->busy) > 1) {
        cm_dec(&s->busy);
#ifdef _WIN32
        if (op == 4 && cm_count(&s->closed) > 0 && s->link && s->link->kind == CM_PIPE) CancelIoEx((void *)s->link->h, NULL);
#endif
        cm_f___sleep(1);
    }
    int64_t r = 0;
    bool failed = false;
    if (op == 4) {
        if (cm_count(&s->closed) > 0) cm_stream_end(s);
    } else if (cm_count(&s->closed) > 0) {
        failed = true;
        cm_why = "it is closed";
    } else if (op == 8) {
        int64_t ms = 0, end;
        cm_parse_int(text, &ms);
        end = cm_f___time(true) / 1000000 + ms;
        r = s->at < s->len || !s->link ? 0 : 1;
        while (r == 1) {
            int64_t left = end - cm_f___time(true) / 1000000;
            if (cm_stream_ready(s, false, left < 0 ? 0 : left < 100 ? left : 100)) r = 0;
            else if (left <= 0 || cm_count(&s->closed) > 0) break;
        }
    } else if (op == 2) {
        failed = !cm_stream_write(s, text.ptr, (size_t)text.len);
    } else if (op == 7) {
        failed = true;
        cm_why = "it has no positions";
    } else if (op <= 1 || op == 6) {
        size_t want = op < 0 ? (size_t)-op : 0, have = 0;
        bool line = false;
        while (!line) {
            if (s->at == s->len) {
                if (op == 6 && have > 0) break;
                int64_t n = cm_stream_fill(s);
                if (n < 0) { failed = true; break; }
                if (n == 0) { if (op == 0 && have == 0) r = 1; break; }
            }
            size_t n = s->len - s->at;
            if (op < 0 && n > want - have) n = want - have;
            const char *end = op == 0 ? memchr(s->buf + s->at, '\n', n) : NULL;
            if (end) { n = (size_t)(end - (s->buf + s->at)); line = true; }
            cm_buf_add(s->buf + s->at, n);
            s->at += n + (line ? 1 : 0);
            have += n;
            if (op < 0 && have == want) break;
        }
        if (line && cm_buf_len > 0 && cm_buf[cm_buf_len - 1] == '\r') cm_buf_len--;
        CmStr got = cm_f___buf_take();
        if (!failed && (op == 0 || op == 1) && !cm_valid_utf8((const unsigned char *)got.ptr, got.len)) { failed = true; cm_why = "it is not UTF-8 text"; }
        if (failed) cm_release_String(got); else cm_io_set(got);
    }
    if (failed) { cm_io_fail(s->writes ? "cannot write `" : "cannot read `", s->name, cm_why); r = 2; }
    cm_dec(&s->busy);
    return r;
}
static void cm_stream_drop(CmEnv *e) {
    CmStream *s = (CmStream *)e;
    cm_stream_end(s);
    cm_free(s->buf);
    cm_release_String(s->name);
    if (s->terminal) cm_release_Fn((CmFn){ NULL, &s->terminal->is.env });
}
static CmFn cm_stream_new(CmLink *link, bool writes, CmStr name) {
    CmStream *s = cm_alloc(sizeof *s);
    memset(s, 0, sizeof *s);
    s->env = (CmEnv){ 1, cm_stream_drop };
    s->link = link;
    s->writes = writes;
    s->name = cm_str_from_buf(name.ptr, (size_t)name.len);
    return (CmFn){ (CmCode)cm_stream_do, &s->env };
}

/* The input of this program: one for all who read it, because it keeps what it has read ahead. */
CM_STATE(CmLink cm_stdin_link, = { 1 << 30, 0, CM_STDIN })
CM_STATE(char cm_stdin_buf[CM_CHUNK],)
CM_STATE(CmStream cm_stdin, = { { 1 << 30, cm_stream_drop }, &cm_stdin_link, false, 0, 0, cm_stdin_buf, 0, 0, { "standard input", 14, NULL }, NULL })
static CmFn cm_stdin_stream(void) {
#ifdef _WIN32
    cm_stdin_link.h = (intptr_t)GetStdHandle((uint32_t)-10);
#endif
    cm_inc(&cm_stdin.env.rc);
    return (CmFn){ (CmCode)cm_stream_do, &cm_stdin.env };
}

static void cm_holder_drop(CmHolder *h) {
    for (int i = 0; i < 3; i++) if (h->parts[i].env) cm_release_Fn(h->parts[i]);
}
static CmFn cm_f___sys_part(CmFn f, int64_t i) {
    CmHolder *h = (CmHolder *)f.env;
    CmFn r = h->parts[i];
    h->parts[i] = (CmFn){ NULL, NULL };
    return r.env ? r : cm_stream_new(NULL, false, CM_S(""));
}

/* ---- programs that run meanwhile ---- */
#ifndef _WIN32
/* Programs that nobody waits for. Their last traces stay until this program asks for them. */
CM_STATE(pid_t *cm_left, = NULL)
CM_STATE(size_t cm_left_len, = 0)
CM_STATE(size_t cm_left_cap, = 0)
static void cm_leave(pid_t pid) {
    cm_start_lock();
    size_t n = 0;
    for (size_t i = 0; i < cm_left_len; i++) if (waitpid(cm_left[i], NULL, WNOHANG) == 0) cm_left[n++] = cm_left[i];
    cm_left_len = n;
    if (pid > 0 && waitpid(pid, NULL, WNOHANG) == 0) {
        if (n == cm_left_cap) {
            size_t cap = n * 2 + 8;
            pid_t *p = realloc(cm_left, cap * sizeof *p);
            if (p) { cm_left = p; cm_left_cap = cap; }
        }
        if (n < cm_left_cap) cm_left[cm_left_len++] = pid;
    }
    cm_start_unlock();
}
#endif

static int64_t cm_process_do(CmEnv *e, int64_t op, int64_t n) {
    CmProcess *p = (CmProcess *)e;
    if (op == 0) return p->failed ? 2 : 0;
    if (op == 1) return (int64_t)p->pid;
    if (op == 2) {
#ifdef _WIN32
        uint32_t code = 0;
        if (n > 4000000000) n = 4000000000; /* 46 days */
        if (WaitForSingleObject(p->process, n < 0 ? 0xFFFFFFFFu : (uint32_t)n) != 0) return -1;
        GetExitCodeProcess(p->process, &code);
        return code;
#else
        int64_t end = cm_f___time(true) + (n < 0 ? 0 : n > 4000000000 ? 4000000000 : n) * 1000000, pause = 1;
        for (;;) {
            while (cm_next(&p->busy) > 1) { cm_dec(&p->busy); cm_f___sleep(1); }
            int status = 0;
            if (p->code < 0 && waitpid(p->pid, &status, WNOHANG) > 0) p->code = WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
            int64_t code = p->code;
            cm_dec(&p->busy);
            int64_t now = cm_f___time(true);
            if (code >= 0 || (n >= 0 && now >= end)) return code;
            int64_t left = (end - now) / 1000000 + 1;
            cm_f___sleep(n >= 0 && left < pause ? left : pause);
            if (pause < 10) pause++;
        }
#endif
    }
    if (op == 3) {
#ifdef _WIN32
        if (WaitForSingleObject(p->process, 0) == 0) return 0;
        if (!p->job || !TerminateJobObject(p->job, 137)) TerminateProcess(p->process, 137);
#else
        while (cm_next(&p->busy) > 1) { cm_dec(&p->busy); cm_f___sleep(1); }
        if (p->code < 0 && kill(-p->pid, SIGKILL) != 0) kill(p->pid, SIGKILL);
        cm_dec(&p->busy);
#endif
        return 0;
    }
    if (!p->screen) return 2;
    uint32_t columns = (uint32_t)(n >> 16), rows = (uint32_t)(n & 0xFFFF);
#ifdef _WIN32
    CmSizeConsole f;
    void *at = cm_console_function("ResizePseudoConsole");
    memcpy(&f, &at, sizeof f);
    if (cm_count(&p->console_closed) == 0) f(p->console, columns | rows << 16);
#else
    struct winsize size = { (unsigned short)rows, (unsigned short)columns, 0, 0 };
    ioctl((int)p->screen->h, TIOCSWINSZ, &size);
#endif
    return 0;
}
static void cm_process_drop(CmEnv *e) {
    CmProcess *p = (CmProcess *)e;
    cm_holder_drop(&p->is);
    if (p->screen) cm_link_free(p->screen);
#ifdef _WIN32
    if (p->console && cm_count(&p->console_closed) == 0) cm_console_close(p->console);
    if (p->process) CloseHandle(p->process);
    if (p->job) CloseHandle(p->job);
#else
    if (!p->failed && p->code < 0) cm_leave(p->pid);
#endif
}

/* Starts a program with pipes, or in a terminal if it has `columns`. */
static CmFn cm_f___sys_start(CmStr cmd, CmStr dir, CmStr env, int64_t columns, int64_t rows) {
    CmProcess *p = cm_alloc(sizeof *p);
    memset(p, 0, sizeof *p);
    p->is.env = (CmEnv){ 1, cm_process_drop };
    p->code = -1;
    CmStart s;
    memset(&s, 0, sizeof s);
    s.cmd = cmd;
    s.dir = dir;
    s.env = env;
    s.name = (CmStr){ cmd.ptr, (int64_t)strlen(cmd.ptr), NULL };
    s.own_streams = true;
    fflush(stdout);
    bool ok = true;
#ifdef _WIN32
    void *ours[3] = { NULL, NULL, NULL };
    for (int i = 0; ok && i < (columns ? 2 : 3); i++) ok = CreatePipe(i ? &ours[i] : &s.std[i], i ? &s.std[i] : &ours[i], NULL, CM_CHUNK) != 0;
    if (!ok) cm_io_fail("cannot run `", s.name, "there are too many open pipes");
    if (ok && columns) {
        void *at = cm_console_function("CreatePseudoConsole");
        CmMakeConsole f;
        memcpy(&f, &at, sizeof f);
        ok = at && f((uint32_t)columns | (uint32_t)rows << 16, s.std[0], s.std[1], 0, &p->console) == 0;
        if (!ok) { p->console = NULL; cm_io_fail("cannot run `", s.name, "this version of Windows has no terminals for programs"); }
        s.console = p->console;
    }
    ok = ok && cm_launch(&s);
    for (int i = 0; i < 3; i++) if (s.std[i]) CloseHandle(s.std[i]);
    p->process = s.process;
    p->job = s.job;
    p->pid = s.pid;
    intptr_t h[3] = { (intptr_t)ours[0], (intptr_t)ours[1], (intptr_t)ours[2] };
    const intptr_t none = 0;
#else
    signal(SIGPIPE, SIG_IGN); /* a write to a program that ended is an error, and not the end of this one */
    cm_leave(0);
    intptr_t h[3] = { -1, -1, -1 };
    const intptr_t none = -1;
    s.group = true;
    for (int i = 0; i < 3; i++) s.std[i] = -1;
    cm_start_lock();
    if (columns) {
        int m = posix_openpt(O_RDWR | O_NOCTTY);
        ok = m >= 0 && grantpt(m) == 0 && unlockpt(m) == 0 && (s.terminal = ptsname(m)) != NULL;
        if (ok) {
            struct winsize size = { (unsigned short)rows, (unsigned short)columns, 0, 0 };
            fcntl(m, F_SETFD, FD_CLOEXEC);
            ioctl(m, TIOCSWINSZ, &size);
            h[0] = fcntl(m, F_DUPFD_CLOEXEC, 3);
        }
        h[1] = m;
    } else {
        for (int i = 0; ok && i < 3; i++) {
            int ends[2];
            ok = pipe(ends) == 0;
            if (!ok) break;
            h[i] = ends[i == 0];
            s.std[i] = ends[i != 0];
            fcntl(ends[0], F_SETFD, FD_CLOEXEC);
            fcntl(ends[1], F_SETFD, FD_CLOEXEC);
        }
    }
    if (!ok) cm_io_fail("cannot run `", s.name, strerror(errno));
    ok = ok && cm_launch(&s);
    cm_start_unlock();
    for (int i = 0; i < 3; i++) if (s.std[i] >= 0) close(s.std[i]);
    for (int i = 0; i < 3; i++) if (h[i] >= 0) cm_no_wait((int)h[i]);
    p->pid = s.pid;
#endif
    p->failed = !ok;
    for (int i = 0; i < 3; i++) {
        if (h[i] == none) continue;
        CmLink *link = cm_link_new(h[i], CM_PIPE);
        if (columns && i == 1) { cm_inc(&link->rc); p->screen = link; }
        p->is.parts[i] = cm_stream_new(link, i == 0, s.name);
#ifdef _WIN32
        if (columns && i == 1 && ok) { cm_inc(&p->is.env.rc); ((CmStream *)p->is.parts[i].env)->terminal = p; }
#endif
    }
    return (CmFn){ (CmCode)cm_process_do, &p->is.env };
}

/* ---- connections ---- */
typedef struct { CmHolder is; bool failed; CmLink *link; int64_t busy, closed; } CmSocket;

/* The address of one end, as the text, and its port. */
static int64_t cm_socket_name(intptr_t h, bool peer) {
    union { uint64_t align[32]; unsigned char b[256]; } a;
    char host[256] = "", port[32] = "";
#ifdef _WIN32
    int len = sizeof a;
    if ((peer ? cm_ws.getpeername : cm_ws.getsockname)((uint64_t)h, &a, &len) == 0) cm_ws.getnameinfo(&a, len, host, sizeof host, port, sizeof port, 2 | 8);
#else
    socklen_t len = sizeof a;
    if ((peer ? getpeername : getsockname)((int)h, (struct sockaddr *)&a, &len) == 0)
        getnameinfo((struct sockaddr *)&a, len, host, sizeof host, port, sizeof port, NI_NUMERICHOST | NI_NUMERICSERV);
#endif
    cm_io_set(cm_str_from_buf(host, strlen(host)));
    return strtol(port, NULL, 10);
}

/* 0 tells whether it worked, 1 gives the address, 3 closes a listener, 4 waits for a connection. */
static int64_t cm_socket_do(CmEnv *e, int64_t op, int64_t n) {
    CmSocket *s = (CmSocket *)e;
    if (op == 0) return s->failed ? 2 : 0;
    if (op == 3 && cm_count(&s->closed) == 0) cm_next(&s->closed);
    while (cm_next(&s->busy) > 1) { cm_dec(&s->busy); cm_f___sleep(1); }
    int64_t r = 0;
    if (op == 3) {
        if (s->link) cm_link_free(s->link);
        s->link = NULL;
    } else if (!s->link) {
        cm_io_set(CM_S(""));
    } else if (op == 1) {
        r = cm_socket_name(s->link->h, n != 0);
    } else {
        int64_t end = cm_f___time(true) / 1000000 + n;
        r = 1;
        while (r == 1 && cm_count(&s->closed) == 0) {
            int64_t left = end - cm_f___time(true) / 1000000;
            if (cm_socket_wait(s->link->h, false, left < 0 ? 0 : left < 100 ? left : 100)) r = 0;
            else if (left <= 0) break;
        }
    }
    cm_dec(&s->busy);
    return r;
}
static void cm_socket_drop(CmEnv *e) {
    CmSocket *s = (CmSocket *)e;
    cm_holder_drop(&s->is);
    if (s->link) cm_link_free(s->link);
}
static CmSocket *cm_socket_new(void) {
    CmSocket *s = cm_alloc(sizeof *s);
    memset(s, 0, sizeof *s);
    s->is.env = (CmEnv){ 1, cm_socket_drop };
    return s;
}
static void cm_socket_parts(CmSocket *s, intptr_t h, CmStr name) {
    CmLink *link = cm_link_new(h, CM_SOCKET);
    link->rc = 2;
    s->is.parts[0] = cm_stream_new(link, false, name);
    s->is.parts[1] = cm_stream_new(link, true, name);
}

/* Connects to `host`, or with `listens` waits there for others. `ms` is how long it may take, or 0. */
static CmFn cm_f___sys_socket(CmStr host, int64_t port, bool listens, int64_t ms) {
    CmSocket *s = cm_socket_new();
    const char *what = listens ? "cannot listen at `" : "cannot connect to `";
    char number[24];
    snprintf(number, sizeof number, "%" PRId64, port);
    const CmStr all[] = { host, CM_S(":"), { number, (int64_t)strlen(number), NULL } };
    CmStr name = cm_concat_n(3, all);
    const char *why = NULL;
    intptr_t h = -1;
    CmAddress want, *found = NULL;
    memset(&want, 0, sizeof want);
#ifdef _WIN32
    want.type = 1;
    want.flags = listens ? 1 : 0;
#else
    signal(SIGPIPE, SIG_IGN);
    want.ai_socktype = SOCK_STREAM;
    want.ai_flags = listens ? AI_PASSIVE : 0;
#endif
    char *chost = memchr(host.ptr, 0, (size_t)host.len) ? NULL : cm_cstr(host);
    if (!cm_net_ready()) why = "this system has no network";
    else if (!chost || !host.len || cm_net_getaddrinfo(chost, number, (void *)&want, &found) != 0) why = "there is no computer with that name";
    cm_free(chost);
    int64_t end = cm_f___time(true) / 1000000 + ms;
    for (CmAddress *a = why ? NULL : found; a && h < 0; a = CM_ADDR_NEXT(a)) {
        int e = 0, yes = 1;
#ifdef _WIN32
        h = (intptr_t)cm_ws.socket(a->family, 1, 0, NULL, 0, 1 | 0x80);
#else
        cm_start_lock();
        h = socket(a->ai_family, SOCK_STREAM, 0);
        if (h >= 0) fcntl((int)h, F_SETFD, FD_CLOEXEC);
        cm_start_unlock();
#endif
        if (h < 0) { why = cm_socket_why(cm_socket_error()); continue; }
        cm_socket_set(h);
        if (listens) {
#ifdef _WIN32
            cm_ws.setsockopt((uint64_t)h, 0xFFFF, ~4, (const char *)&yes, sizeof yes); /* nobody else may have the port */
            if (cm_ws.bind((uint64_t)h, CM_ADDR(a), CM_ADDRLEN(a)) != 0 || cm_ws.listen((uint64_t)h, 128) != 0) e = cm_socket_error();
#else
            setsockopt((int)h, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof yes); /* also just after another program had it */
            if (bind((int)h, CM_ADDR(a), CM_ADDRLEN(a)) != 0 || listen((int)h, 128) != 0) e = cm_socket_error();
#endif
        } else {
#ifdef _WIN32
            if (cm_ws.connect((uint64_t)h, CM_ADDR(a), CM_ADDRLEN(a)) != 0) e = cm_socket_error();
#else
            if (connect((int)h, CM_ADDR(a), CM_ADDRLEN(a)) != 0) e = cm_socket_error();
#endif
            while (cm_socket_later(e)) {
                int64_t left = ms > 0 ? end - cm_f___time(true) / 1000000 : 1000;
                if (left <= 0) { e = -1; break; }
                if (!cm_socket_wait(h, true, left < 1000 ? left : 1000)) continue;
#ifdef _WIN32
                int size = sizeof e;
                cm_ws.getsockopt((uint64_t)h, 0xFFFF, 0x1007, (char *)&e, &size);
#else
                socklen_t size = sizeof e;
                getsockopt((int)h, SOL_SOCKET, SO_ERROR, &e, &size);
#endif
                break;
            }
        }
        if (e) { why = e == -1 ? "it took too long" : cm_socket_why(e); cm_socket_close(h); h = -1; }
    }
    if (found) cm_net_freeaddrinfo(found);
    if (h < 0) { s->failed = true; cm_io_fail(what, name, why ? why : "there is no computer with that name"); }
    else if (listens) s->link = cm_link_new(h, CM_SOCKET);
    else cm_socket_parts(s, h, name);
    cm_release_String(name);
    return (CmFn){ (CmCode)cm_socket_do, &s->is.env };
}

/* The next connection to a listener. The address of the other end is the text. */
static CmFn cm_f___sys_accept(CmFn f) {
    CmSocket *l = (CmSocket *)f.env, *s = cm_socket_new();
    while (cm_next(&l->busy) > 1) { cm_dec(&l->busy); cm_f___sleep(1); }
    intptr_t h = -1;
    int e = 0;
    while (h < 0 && !e && l->link && cm_count(&l->closed) == 0) {
        if (!cm_socket_wait(l->link->h, false, 100)) continue;
        cm_start_lock();
#ifdef _WIN32
        h = (intptr_t)cm_ws.accept((uint64_t)l->link->h, NULL, NULL);
#else
        h = accept((int)l->link->h, NULL, NULL);
#endif
        if (h < 0) e = cm_socket_error(); else cm_socket_set(h);
        cm_start_unlock();
        /* Whoever it was may have gone again. */
        if (cm_socket_later(e)) e = 0;
#ifndef _WIN32
        if (e == ECONNABORTED) e = 0;
#endif
    }
    cm_dec(&l->busy);
    if (h < 0) {
        s->failed = true;
        const char *why = e ? cm_socket_why(e) : "the listener is closed";
        cm_io_set(cm_concat(CM_S("cannot accept a connection: "), (CmStr){ why, (int64_t)strlen(why), NULL }));
    } else {
        cm_socket_name(h, true);
        cm_socket_parts(s, h, cm_io);
    }
    return (CmFn){ (CmCode)cm_socket_do, &s->is.env };
}

/* ---- more about files ---- */
static CmStr cm_no_end(CmStr path) {
    while (path.len > 1 && cm_f___io_separator(path.ptr[path.len - 1]) && path.ptr[path.len - 2] != ':') path.len--;
    return path;
}
/* `cm_path` without the separators at the end. */
static CmPathChar *cm_path_to(CmStr path) {
    CmStr p = cm_no_end(path);
    if (p.len == path.len) return cm_path(path);
    CmStr copy = cm_str_from_buf(p.ptr, (size_t)p.len);
    CmPathChar *r = cm_path(copy);
    int e = errno;
    cm_release_String(copy);
    errno = e;
    return r;
}

/* Sets the text to: 1 for a file, 2 for a folder, 3 for a link and 4 for others; the size; when it
 * changed, in milliseconds; whether it is read-only; whether it can be run. */
static bool cm_f___sys_info(CmStr path, bool follow) {
    CmPathChar *p = cm_path_to(path);
    int kind = 4, locked = 0, runs = 0;
    int64_t size = 0, when = 0;
    const char *why = p ? NULL : strerror(ENOENT);
#ifdef _WIN32
    void *h = p ? CreateFileW(p, 0, 7, NULL, 3, 0x02000000 | (follow ? 0 : 0x00200000), NULL) : (void *)-1;
    uint32_t d[13], found[148];
    if (p && h == (void *)-1) why = strerror(GetLastError() == 5 ? EACCES : ENOENT);
    else if (p && GetFileInformationByHandle(h, d)) {
        kind = d[0] & 0x10 ? 2 : 1;
        size = kind == 1 ? (int64_t)((uint64_t)d[8] << 32 | d[9]) : 0;
        when = ((int64_t)((uint64_t)d[6] << 32 | d[5]) - 116444736000000000) / 10000;
        locked = kind == 1 && (d[0] & 1);
        if (!follow && d[0] & 0x400) {
            void *f = FindFirstFileW(p, found);
            if (f != (void *)-1) { if (found[9] == 0xA000000C || found[9] == 0xA0000003) kind = 3; FindClose(f); }
        }
    }
    if (h != (void *)-1) CloseHandle(h);
#else
    struct stat st;
    if (p && (follow ? stat(p, &st) : lstat(p, &st)) != 0) why = strerror(errno);
    else if (p) {
        kind = S_ISREG(st.st_mode) ? 1 : S_ISDIR(st.st_mode) ? 2 : S_ISLNK(st.st_mode) ? 3 : 4;
        size = kind == 1 ? (int64_t)st.st_size : 0;
#ifdef __APPLE__
        when = (int64_t)st.st_mtimespec.tv_sec * 1000 + st.st_mtimespec.tv_nsec / 1000000;
#else
        when = (int64_t)st.st_mtim.tv_sec * 1000 + st.st_mtim.tv_nsec / 1000000;
#endif
        locked = kind == 1 && !(st.st_mode & 0222);
        runs = kind == 1 && (st.st_mode & 0111);
    }
#endif
    cm_path_free(p);
    if (why) return cm_io_fail("cannot find `", path, why);
    char all[96];
    snprintf(all, sizeof all, "%d %" PRId64 " %" PRId64 " %d %d", kind, size, when, locked, runs != 0);
    cm_io_set(cm_str_from_buf(all, strlen(all)));
    return true;
}

/* 0 sets when it changed, 1 whether it is read-only, 2 whether it can be run. */
static bool cm_f___sys_change(CmStr path, int64_t what, int64_t value) {
    CmPathChar *p = cm_path_to(path);
    bool ok = p != NULL;
#ifdef _WIN32
    if (ok && what == 0) {
        void *h = CreateFileW(p, 0x100, 7, NULL, 3, 0x02000000, NULL);
        uint64_t t = (uint64_t)value * 10000 + 116444736000000000;
        uint32_t f[2] = { (uint32_t)t, (uint32_t)(t >> 32) };
        ok = h != (void *)-1 && SetFileTime(h, NULL, NULL, f);
        if (h != (void *)-1) CloseHandle(h);
    } else if (ok) {
        struct _stat64 st;
        ok = _wstat64(p, &st) == 0;
        if (ok && what == 1) ok = _wchmod(p, value ? _S_IREAD : _S_IREAD | _S_IWRITE) == 0;
    }
    if (p && !ok) errno = cm_path_kind(path) ? EACCES : ENOENT;
#else
    struct stat st;
    if (ok && what == 0) {
        struct timespec t[2] = { { 0, UTIME_OMIT }, { (time_t)(value / 1000), (long)(value % 1000) * 1000000 } };
        if (t[1].tv_nsec < 0) { t[1].tv_sec--; t[1].tv_nsec += 1000000000; }
        ok = utimensat(AT_FDCWD, p, t, 0) == 0;
    } else if (ok) {
        ok = stat(p, &st) == 0;
        mode_t m = ok ? st.st_mode & 07777 : 0;
        if (what == 1) m = value ? m & ~(mode_t)0222 : m | 0200;
        else m = value ? m | (m & 0444) >> 2 : m & ~(mode_t)0111;
        ok = ok && chmod(p, m) == 0;
    }
#endif
    cm_path_free(p);
    return ok || cm_io_fail("cannot change `", path, strerror(errno));
}

/* Copies a file, with whether it can be run. One already called `to` is replaced. */
static bool cm_f___sys_copy(CmStr from, CmStr to) {
    CmPathChar *p = cm_path(from), *q = p ? cm_path(to) : NULL;
    const char *why = p && q ? NULL : strerror(ENOENT);
#ifdef _WIN32
    if (!why && !CopyFileW(p, q, 0)) why = strerror(cm_path_kind(from) == 0 ? ENOENT : EACCES);
#else
    int a = why ? -1 : open(p, O_RDONLY | O_CLOEXEC), b = -1;
    struct stat st, old;
    if (!why && (a < 0 || fstat(a, &st) != 0)) why = strerror(errno);
    else if (!why && S_ISDIR(st.st_mode)) why = strerror(EACCES);
    else if (!why && stat(q, &old) == 0 && old.st_dev == st.st_dev && old.st_ino == st.st_ino) why = strerror(EACCES);
    else if (!why && (b = open(q, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, st.st_mode & 0777)) < 0) why = strerror(errno);
    char *buf = cm_alloc(CM_CHUNK);
    ssize_t n;
    while (!why && (n = read(a, buf, CM_CHUNK)) != 0) {
        if (n < 0 && errno == EINTR) continue;
        if (n < 0) why = strerror(errno);
        for (ssize_t at = 0; !why && at < n;) {
            ssize_t k = write(b, buf + at, (size_t)(n - at));
            if (k < 0 && errno != EINTR) why = strerror(errno);
            if (k > 0) at += k;
        }
    }
    cm_free(buf);
    if (!why && fchmod(b, st.st_mode & 0777) != 0 && errno != EPERM) why = strerror(errno);
    if (a >= 0) close(a);
    if (b >= 0 && close(b) != 0 && !why) why = strerror(errno);
#endif
    cm_path_free(p);
    cm_path_free(q);
    return !why || cm_io_fail("cannot copy `", from, why);
}

/* Makes `path` a link to `target`. */
static bool cm_f___sys_link(CmStr target, CmStr path, bool folder) {
    CmPathChar *p = cm_path(target), *q = p ? cm_path(path) : NULL;
    bool ok = p && q;
    const char *why = NULL;
#ifdef _WIN32
    for (wchar_t *w = p; w && *w; w++) if (*w == '/') *w = '\\';
    if (ok && !CreateSymbolicLinkW(q, p, (folder ? 1 : 0) | 2)) {
        ok = false;
        why = GetLastError() == 1314 ? "Windows needs its developer mode for links" : strerror(EACCES);
    }
#else
    (void)folder;
    ok = ok && symlink(p, q) == 0;
#endif
    if (!ok && !why) why = strerror(errno);
    cm_path_free(p);
    cm_path_free(q);
    return ok || cm_io_fail("cannot create `", path, why);
}

/* The whole path of something that exists, without links. */
static bool cm_f___sys_real(CmStr path) {
    CmPathChar *p = cm_path_to(path);
#ifdef _WIN32
    void *h = p ? CreateFileW(p, 0, 7, NULL, 3, 0x02000000, NULL) : (void *)-1;
    wchar_t *d = cm_alloc(32768 * sizeof *d);
    uint32_t n = h == (void *)-1 ? 0 : GetFinalPathNameByHandleW(h, d, 32768, 0);
    if (h != (void *)-1) CloseHandle(h);
    bool ok = n > 0 && n < 32768;
    if (ok) {
        bool server = wcsncmp(d, L"\\\\?\\UNC\\", 8) == 0;
        if (server) d[6] = '\\';
        cm_buf_add_wide(d + (server ? 6 : wcsncmp(d, L"\\\\?\\", 4) == 0 ? 4 : 0));
        cm_io_set(cm_f___buf_take());
    } else errno = cm_path_kind(path) ? EACCES : ENOENT;
    cm_free(d);
#else
    char *d = p ? realpath(p, NULL) : NULL;
    bool ok = d != NULL;
    if (ok) cm_io_set(cm_str_lossy(d, strlen(d)));
    free(d);
#endif
    cm_path_free(p);
    return ok || cm_io_fail("cannot find `", path, strerror(errno));
}

/* ---- changes in a folder ---- */
#if defined(__linux__)
#include <sys/inotify.h>
#elif defined(__APPLE__)
#include <dlfcn.h>
#include <pthread.h>
#endif
typedef struct {
    CmEnv env;
    CmStr root;
    bool failed, gone;
    int64_t busy, closed;
#if defined(_WIN32)
    void *h;
    CmOverlapped over;
    uint32_t *buf;
#elif defined(__linux__)
    int fd;
    /* In the order of `wd`. One that is gone has no path until they are packed. */
    struct { int wd; char *path; } *dirs;
    size_t len, cap, gaps;
#elif defined(__APPLE__)
    void *stream, *queue;
    char *real;
    pthread_mutex_t lock;
    char *got;
    size_t got_len, got_cap;
#endif
} CmWatch;
static void cm_changed(const char *p, size_t n) { cm_buf_add(p, n); cm_buf_add("", 1); }

#if defined(_WIN32)
static bool cm_watch_ask(CmWatch *w) {
    uint32_t n;
    ResetEvent(w->over.event);
    /* names of files and folders, attributes, sizes, and when they were written */
    return ReadDirectoryChangesW(w->h, w->buf, CM_CHUNK, 1, 0x1 | 0x2 | 0x4 | 0x8 | 0x10, &n, &w->over, NULL) != 0;
}
static bool cm_watch_open(CmWatch *w) {
    CmPathChar *p = cm_path_kind(w->root) == 2 ? cm_path(w->root) : NULL;
    w->h = p ? CreateFileW(p, 1, 7, NULL, 3, 0x42000000, NULL) : (void *)-1;
    cm_path_free(p);
    if (w->h == (void *)-1) return cm_io_fail("cannot watch `", w->root, p ? strerror(EACCES) : "there is no such folder");
    w->over.event = CreateEventW(NULL, 1, 0, NULL);
    w->buf = cm_alloc(CM_CHUNK);
    return cm_watch_ask(w) || cm_io_fail("cannot watch `", w->root, "Windows cannot watch it");
}
static void cm_watch_close(CmWatch *w) {
    uint32_t n;
    if (w->h && w->h != (void *)-1) {
        if (!w->gone && !w->failed) { CancelIoEx(w->h, &w->over); GetOverlappedResult(w->h, &w->over, &n, 1); }
        CloseHandle(w->h);
    }
    if (w->over.event) CloseHandle(w->over.event);
    cm_free(w->buf);
    w->h = w->over.event = NULL;
    w->buf = NULL;
}
static bool cm_watch_look(CmWatch *w, int64_t ms) {
    uint32_t n = 0;
    if (WaitForSingleObject(w->over.event, (uint32_t)ms) != 0) return false;
    bool ok = GetOverlappedResult(w->h, &w->over, &n, 0) != 0;
    if (!ok || n == 0) cm_changed(w->root.ptr, (size_t)w->root.len); /* too many to tell, or the folder is gone */
    for (uint32_t at = 0; ok && n > 0;) {
        uint32_t *r = (uint32_t *)((char *)w->buf + at), letters = r[2] / 2;
        wchar_t *name = cm_alloc((letters + 1) * sizeof *name);
        memcpy(name, r + 3, letters * sizeof *name);
        name[letters] = 0;
        for (wchar_t *c = name; *c; c++) if (*c == '\\') *c = '/';
        cm_buf_add(w->root.ptr, (size_t)w->root.len);
        cm_buf_add("/", 1);
        cm_buf_add_wide(name);
        cm_buf_add("", 1);
        cm_free(name);
        if (!r[0]) break;
        at += r[0];
    }
    if (!ok || !cm_watch_ask(w)) w->gone = true;
    return true;
}
#elif defined(__linux__)
/* The place of the first folder with `wd` or more. There can be a hundred thousand. */
static size_t cm_watch_find(const CmWatch *w, int wd) {
    size_t from = 0, to = w->len;
    while (from < to) {
        size_t at = from + (to - from) / 2;
        if (w->dirs[at].wd < wd) from = at + 1; else to = at;
    }
    return from;
}
static void cm_watch_pack(CmWatch *w) {
    size_t k = 0;
    for (size_t i = 0; i < w->len; i++) if (w->dirs[i].path) w->dirs[k++] = w->dirs[i];
    w->len = k;
    w->gaps = 0;
}
/* A folder and those in it, each with a watch of its own. */
static bool cm_watch_add(CmWatch *w, const char *path) {
    int wd = inotify_add_watch(w->fd, path, IN_CREATE | IN_DELETE | IN_MODIFY | IN_ATTRIB | IN_MOVED_FROM | IN_MOVED_TO | IN_DELETE_SELF | IN_MOVE_SELF | IN_ONLYDIR);
    if (wd < 0) return false;
    size_t i = cm_watch_find(w, wd), n = strlen(path);
    if (i == w->len || w->dirs[i].wd != wd) {
        if (w->len == w->cap) {
            size_t cap = w->cap * 2 + 8;
            void *d = cm_alloc(cap * sizeof *w->dirs);
            if (w->len) memcpy(d, w->dirs, w->len * sizeof *w->dirs);
            cm_free(w->dirs);
            w->dirs = d;
            w->cap = cap;
        }
        memmove(w->dirs + i + 1, w->dirs + i, (w->len - i) * sizeof *w->dirs);
        w->len++;
        w->dirs[i].wd = wd;
    } else if (w->dirs[i].path) cm_free(w->dirs[i].path); else w->gaps--;
    w->dirs[i].path = cm_alloc(n + 1);
    memcpy(w->dirs[i].path, path, n + 1);
    DIR *d = opendir(path);
    bool ok = true;
    struct dirent *e;
    while (d && (e = readdir(d))) {
        struct stat st;
        if (strcmp(e->d_name, ".") == 0 || strcmp(e->d_name, "..") == 0 || (e->d_type != DT_DIR && e->d_type != DT_UNKNOWN)) continue;
        char *sub = cm_alloc(n + strlen(e->d_name) + 2);
        sprintf(sub, "%s/%s", path, e->d_name);
        if (lstat(sub, &st) == 0 && S_ISDIR(st.st_mode) && !cm_watch_add(w, sub) && errno == ENOSPC) ok = false;
        cm_free(sub);
    }
    if (d) closedir(d);
    if (!ok) errno = ENOSPC;
    return ok;
}
static void cm_watch_forget(CmWatch *w, const char *path) {
    size_t n = strlen(path);
    for (size_t i = 0; i < w->len; i++) {
        char *p = w->dirs[i].path;
        if (!p || strncmp(p, path, n) != 0 || (p[n] != 0 && p[n] != '/')) continue;
        inotify_rm_watch(w->fd, w->dirs[i].wd);
        cm_free(p);
        w->dirs[i].path = NULL;
    }
    cm_watch_pack(w);
}
static bool cm_watch_open(CmWatch *w) {
    char *p = cm_path_kind(w->root) == 2 ? cm_path(w->root) : NULL;
    w->fd = inotify_init1(IN_NONBLOCK | IN_CLOEXEC);
    bool ok = p && w->fd >= 0 && cm_watch_add(w, p);
    const char *why = !p ? "there is no such folder" : !ok && errno == ENOSPC ? "Linux does not allow so many watches; see /proc/sys/fs/inotify/max_user_watches" : strerror(errno);
    cm_path_free(p);
    return ok || cm_io_fail("cannot watch `", w->root, why);
}
static void cm_watch_close(CmWatch *w) {
    if (w->fd >= 0) close(w->fd);
    w->fd = -1;
    cm_watch_pack(w);
    for (size_t i = 0; i < w->len; i++) cm_free(w->dirs[i].path);
    cm_free(w->dirs);
    w->dirs = NULL;
    w->len = w->cap = 0;
}
static bool cm_watch_look(CmWatch *w, int64_t ms) {
    union { struct inotify_event e; char b[16384]; } u;
    if (!cm_socket_wait(w->fd, false, ms)) return false;
    ssize_t n = read(w->fd, u.b, sizeof u.b);
    bool any = false;
    for (ssize_t at = 0; at < n;) {
        struct inotify_event *e = (struct inotify_event *)(u.b + at);
        at += (ssize_t)sizeof *e + e->len;
        if (e->mask & IN_Q_OVERFLOW) {
            char *p = cm_cstr(w->root);
            cm_watch_add(w, p);
            cm_free(p);
            cm_changed(w->root.ptr, (size_t)w->root.len);
            any = true;
            continue;
        }
        size_t i = cm_watch_find(w, e->wd);
        if (i == w->len || w->dirs[i].wd != e->wd || !w->dirs[i].path) continue;
        const char *dir = w->dirs[i].path;
        if (e->mask & (IN_DELETE_SELF | IN_MOVE_SELF | IN_IGNORED)) {
            if ((int64_t)strlen(dir) == w->root.len) { cm_changed(dir, strlen(dir)); w->gone = any = true; }
            if (e->mask & IN_IGNORED) {
                cm_free(w->dirs[i].path);
                w->dirs[i].path = NULL;
                if (++w->gaps * 2 > w->len) cm_watch_pack(w);
            }
            continue;
        }
        char *path = cm_alloc(strlen(dir) + e->len + 2);
        if (e->len) sprintf(path, "%s/%s", dir, e->name); else strcpy(path, dir);
        if (e->mask & IN_ISDIR && e->mask & IN_MOVED_FROM) cm_watch_forget(w, path);
        if (e->mask & IN_ISDIR && e->mask & (IN_CREATE | IN_MOVED_TO)) cm_watch_add(w, path);
        if (cm_valid_utf8((unsigned char *)path, (int64_t)strlen(path))) { cm_changed(path, strlen(path)); any = true; }
        cm_free(path);
    }
    return any;
}
#elif defined(__APPLE__)
extern void *dispatch_queue_create(const char *, void *);
extern void dispatch_release(void *);
extern void dispatch_sync_f(void *, void *, void (*)(void *));
static struct {
    void *(*text)(void *, const char *, uint32_t);
    void *(*array)(void *, const void **, long, const void *);
    void (*release)(void *);
    void *(*create)(void *, void (*)(void *, void *, size_t, void *, const uint32_t *, const uint64_t *), void *, void *, uint64_t, double, uint32_t);
    void (*queue)(void *, void *);
    unsigned char (*start)(void *);
    void (*stop)(void *);
    void (*invalidate)(void *);
    void (*free)(void *);
} cm_events;
static void cm_watch_event(void *stream, void *info, size_t n, void *paths, const uint32_t *flags, const uint64_t *ids) {
    CmWatch *w = info;
    (void)stream; (void)flags; (void)ids;
    pthread_mutex_lock(&w->lock);
    for (size_t i = 0; i < n; i++) {
        const char *p = ((const char **)paths)[i];
        size_t len = strlen(p) + 1;
        if (w->got_len + len > w->got_cap) {
            size_t cap = (w->got_len + len) * 2;
            char *d = realloc(w->got, cap);
            if (!d) continue;
            w->got = d;
            w->got_cap = cap;
        }
        memcpy(w->got + w->got_len, p, len);
        w->got_len += len;
    }
    pthread_mutex_unlock(&w->lock);
}
static void cm_nothing(void *p) { (void)p; }
static bool cm_watch_open(CmWatch *w) {
    static const char *const names[] = { "CFStringCreateWithCString", "CFArrayCreate", "CFRelease", "FSEventStreamCreate", "FSEventStreamSetDispatchQueue",
        "FSEventStreamStart", "FSEventStreamStop", "FSEventStreamInvalidate", "FSEventStreamRelease" };
    char *p = cm_path_kind(w->root) == 2 ? cm_path(w->root) : NULL;
    if (!p) return cm_io_fail("cannot watch `", w->root, "there is no such folder");
    pthread_mutex_init(&w->lock, NULL);
    w->real = realpath(p, NULL);
    cm_path_free(p);
    void *lib = dlopen("/System/Library/Frameworks/CoreServices.framework/CoreServices", RTLD_LAZY), *found[9];
    bool ok = lib && w->real;
    for (int i = 0; ok && i < 9; i++) ok = (found[i] = dlsym(lib, names[i])) != NULL;
    if (ok) {
        memcpy(&cm_events, found, sizeof cm_events);
        const void *text = cm_events.text(NULL, w->real, 0x08000100);
        void *all = cm_events.array(NULL, &text, 1, NULL);
        struct { long version; void *info, *retain, *release, *describe; } about = { 0, w, NULL, NULL, NULL };
        /* from now on, after 50 ms, for each file, also when the folder itself goes */
        w->stream = cm_events.create(NULL, cm_watch_event, &about, all, UINT64_MAX, 0.05, 0x2 | 0x4 | 0x10);
        w->queue = dispatch_queue_create("cm.watch", NULL);
        cm_events.queue(w->stream, w->queue);
        ok = cm_events.start(w->stream);
        cm_events.release(all);
        cm_events.release((void *)(uintptr_t)text);
    }
    return ok || cm_io_fail("cannot watch `", w->root, "macOS cannot watch it");
}
static void cm_watch_close(CmWatch *w) {
    if (w->stream) {
        cm_events.stop(w->stream);
        cm_events.invalidate(w->stream);
        dispatch_sync_f(w->queue, NULL, cm_nothing); /* after this nobody calls `cm_watch_event` */
        cm_events.free(w->stream);
        dispatch_release(w->queue);
        pthread_mutex_destroy(&w->lock);
    }
    free(w->real);
    free(w->got);
    w->stream = NULL;
    w->real = w->got = NULL;
}
static bool cm_watch_look(CmWatch *w, int64_t ms) {
    bool any = false;
    for (int64_t t = 0;; t += 10) {
        pthread_mutex_lock(&w->lock);
        size_t n = strlen(w->real);
        for (size_t at = 0; at < w->got_len; at += strlen(w->got + at) + 1) {
            const char *p = w->got + at;
            /* The path as the program wrote it. */
            if (strncmp(p, w->real, n) == 0 && (p[n] == '/' || !p[n])) { cm_buf_add(w->root.ptr, (size_t)w->root.len); p += n; }
            cm_changed(p, strlen(p));
            any = true;
        }
        w->got_len = 0;
        pthread_mutex_unlock(&w->lock);
        if (any || t >= ms) return any;
        cm_f___sleep(10);
    }
}
#else
static bool cm_watch_open(CmWatch *w) { return cm_io_fail("cannot watch `", w->root, "this system has no way to do it"); }
static void cm_watch_close(CmWatch *w) { (void)w; }
static bool cm_watch_look(CmWatch *w, int64_t ms) { (void)w; cm_f___sleep(ms); return false; }
#endif

/* 0 tells whether it worked, 3 closes it, and 1 waits up to `ms`, or forever below 0. The text then has
 * the paths that changed, each ended by a NUL. */
static int64_t cm_watch_do(CmEnv *e, int64_t op, int64_t ms) {
    CmWatch *w = (CmWatch *)e;
    if (op == 0) return w->failed ? 2 : 0;
    if (op == 3 && cm_count(&w->closed) == 0) cm_next(&w->closed);
    while (cm_next(&w->busy) > 1) { cm_dec(&w->busy); cm_f___sleep(1); }
    int64_t r = 0, end = cm_f___time(true) / 1000000 + ms;
    if (op == 3) {
        if (cm_count(&w->closed) == 1) { cm_watch_close(w); cm_next(&w->closed); }
    } else {
        while (r == 0 && cm_count(&w->closed) == 0 && !(w->gone && ms < 0)) {
            int64_t left = end - cm_f___time(true) / 1000000;
            if (ms >= 0 && left < 0) left = 0;
            int64_t part = ms < 0 || left > 100 ? 100 : left;
            if (w->gone) cm_f___sleep(part); else if (cm_watch_look(w, part)) r = 1;
            if (ms >= 0 && left <= 0) break;
        }
        cm_io_set(cm_f___buf_take());
    }
    cm_dec(&w->busy);
    return r;
}
static void cm_watch_drop(CmEnv *e) {
    CmWatch *w = (CmWatch *)e;
    if (cm_count(&w->closed) < 2) cm_watch_close(w);
    cm_release_String(w->root);
}
static CmFn cm_f___sys_watch(CmStr path) {
    CmWatch *w = cm_alloc(sizeof *w);
    memset(w, 0, sizeof *w);
    w->env = (CmEnv){ 1, cm_watch_drop };
    CmStr root = cm_no_end(path);
    w->root = cm_str_from_buf(root.ptr, (size_t)root.len);
#ifdef __linux__
    w->fd = -1;
#endif
    w->failed = !cm_watch_open(w);
    return (CmFn){ (CmCode)cm_watch_do, &w->env };
}
