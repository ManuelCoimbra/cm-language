#ifdef __ANDROID__
/* ---- Android: a program is a library in an app ----
 * `CmActivity`, a class in Java, loads it and calls `ANativeActivity_onCreate`. That starts a thread with the `main` of
 * the program, and from then on tells what the system does, on the thread of the system: the window comes and goes, the
 * keyboard covers a part of it. What both threads use is in `cm_app` and behind its lock.
 *
 * For the program the window is the part of the screen that no bar, camera or keyboard covers. The rest has the color that
 * is behind its picture. */
#include <dlfcn.h>
#include <pthread.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

typedef struct CmActivity {
    void **callbacks;
    void *vm, *env, *self; /* of Java: its machine, what the thread of the system calls it with, and the object */
    const char *files, *more_files;
    int32_t sdk;
    void *own, *assets;
    const char *obb;
} CmActivity;

/* What the keyboard on the screen did: go `to` characters on, delete some before that, write, and go `then` on. */
typedef struct CmTyped {
    struct CmTyped *next;
    int32_t change, to, remove, then, key, letter, meta; /* or a key */
    uint16_t *text;
    int32_t count;
} CmTyped;

static struct {
    pthread_mutex_t lock;
    pthread_cond_t ended;
    CmActivity *activity; /* the page that is there now, if one is */
    void *window, *queue, *looper, *vm, *newer;
    void *env, *self; /* for the thread of the program: `newer` becomes `self` when it is ready for that */
    char files[1024];
    int32_t safe[4];
    bool shown, focus, gone, done, failed, resized, turned;
    CmTyped *first, *last;
} cm_app = { .lock = PTHREAD_MUTEX_INITIALIZER, .ended = PTHREAD_COND_INITIALIZER };

/* The libraries of the system. */
#define CM_ANDROID(X) \
    X(void *, ALooper_prepare, (int)) X(int, ALooper_pollOnce, (int, int *, int *, void **)) X(void, ALooper_wake, (void *)) \
    X(void, AInputQueue_attachLooper, (void *, void *, int, void *, void *)) X(void, AInputQueue_detachLooper, (void *)) \
    X(int32_t, AInputQueue_getEvent, (void *, void **)) X(int32_t, AInputQueue_preDispatchEvent, (void *, void *)) X(void, AInputQueue_finishEvent, (void *, void *, int)) \
    X(int32_t, AInputEvent_getType, (const void *)) X(int32_t, AInputEvent_getSource, (const void *)) X(int32_t, AInputEvent_getDeviceId, (const void *)) \
    X(int32_t, AMotionEvent_getAction, (const void *)) X(size_t, AMotionEvent_getPointerCount, (const void *)) X(int32_t, AMotionEvent_getPointerId, (const void *, size_t)) \
    X(float, AMotionEvent_getX, (const void *, size_t)) X(float, AMotionEvent_getY, (const void *, size_t)) X(int32_t, AMotionEvent_getButtonState, (const void *)) \
    X(float, AMotionEvent_getAxisValue, (const void *, int32_t, size_t)) X(int32_t, AMotionEvent_getMetaState, (const void *)) X(int32_t, AMotionEvent_getFlags, (const void *)) \
    X(int32_t, AKeyEvent_getAction, (const void *)) X(int32_t, AKeyEvent_getFlags, (const void *)) X(int32_t, AKeyEvent_getKeyCode, (const void *)) \
    X(int32_t, AKeyEvent_getMetaState, (const void *)) X(int32_t, AKeyEvent_getRepeatCount, (const void *)) \
    X(void, ANativeWindow_acquire, (void *)) X(void, ANativeWindow_release, (void *)) X(int32_t, ANativeWindow_getWidth, (void *)) X(int32_t, ANativeWindow_getHeight, (void *)) \
    X(int32_t, ANativeWindow_setBuffersGeometry, (void *, int32_t, int32_t, int32_t)) X(int32_t, ANativeWindow_lock, (void *, void *, void *)) X(int32_t, ANativeWindow_unlockAndPost, (void *)) \
    X(void, ANativeActivity_finish, (CmActivity *)) X(void *, AConfiguration_new, (void)) X(void, AConfiguration_fromAssetManager, (void *, void *)) \
    X(int32_t, AConfiguration_getDensity, (void *)) X(void, AConfiguration_delete, (void *))
/* Since Android 10. */
#define CM_ANDROID_FONTS(X) \
    X(void *, AFontMatcher_create, (void)) X(void, AFontMatcher_destroy, (void *)) X(void *, AFontMatcher_match, (const void *, const char *, const uint16_t *, uint32_t, uint32_t *)) \
    X(const char *, AFont_getFontFilePath, (const void *)) X(size_t, AFont_getCollectionIndex, (const void *)) X(void, AFont_close, (void *))
#define CM_EGL(X) \
    X(void *, eglGetDisplay, (void *)) X(uint32_t, eglInitialize, (void *, int32_t *, int32_t *)) X(uint32_t, eglChooseConfig, (void *, const int32_t *, void **, int32_t, int32_t *)) \
    X(uint32_t, eglGetConfigAttrib, (void *, void *, int32_t, int32_t *)) X(void *, eglCreateContext, (void *, void *, void *, const int32_t *)) \
    X(void *, eglCreateWindowSurface, (void *, void *, void *, const int32_t *)) X(void *, eglCreatePbufferSurface, (void *, void *, const int32_t *)) \
    X(uint32_t, eglMakeCurrent, (void *, void *, void *, void *)) X(uint32_t, eglSwapBuffers, (void *, void *)) X(uint32_t, eglDestroySurface, (void *, void *)) \
    X(uint32_t, eglDestroyContext, (void *, void *)) X(int32_t, eglGetError, (void))
#define CM_ANDROID_FIELD(ret, name, args) ret (*name) args;
static struct { CM_ANDROID(CM_ANDROID_FIELD) CM_EGL(CM_ANDROID_FIELD) CM_ANDROID_FONTS(CM_ANDROID_FIELD) bool fonts; } cm_an;
static void *cm_gles;

static bool cm_android_found(void) {
    static int found = -1;
    if (found >= 0) return found;
    void *android = dlopen("libandroid.so", RTLD_NOW), *egl = dlopen("libEGL.so", RTLD_NOW), *lib = android;
    cm_gles = dlopen("libGLESv2.so", RTLD_NOW);
    bool all = lib != NULL;
    void *f;
#define CM_ANDROID_LOAD(ret, name, args) f = lib ? dlsym(lib, #name) : NULL; memcpy(&cm_an.name, &f, sizeof f); all = all && f;
    CM_ANDROID(CM_ANDROID_LOAD)
    lib = egl;
    CM_EGL(CM_ANDROID_LOAD)
    found = all;
    lib = android;
    all = lib != NULL;
    CM_ANDROID_FONTS(CM_ANDROID_LOAD)
    cm_an.fonts = all;
    return found;
}
static CmCodeAt cm_gl_android(const char *name) {
    void *at = cm_gles ? dlsym(cm_gles, name) : NULL;
    CmCodeAt f;
    memcpy(&f, &at, sizeof f);
    return f;
}

/* ---- the functions of `CmActivity` ---- */
typedef union { uint8_t z; int32_t i; int64_t j; void *l; } CmJava;
/* A function of Java's tables by its place, which is a part of what JNI promises. */
#define CM_JNI(env, at, ret, args) ((ret (*) args)(*(void ***)(env))[at])

static void cm_java_calm(void *env) { if (CM_JNI(env, 228, uint8_t, (void *))(env)) { CM_JNI(env, 16, void, (void *))(env); CM_JNI(env, 17, void, (void *))(env); } }
static void *cm_java_method(void *env, void *object, const char *name, const char *kind) {
    void *class = CM_JNI(env, 31, void *, (void *, void *))(env, object);
    void *method = CM_JNI(env, 33, void *, (void *, void *, const char *, const char *))(env, class, name, kind);
    cm_java_calm(env);
    CM_JNI(env, 23, void, (void *, void *))(env, class);
    return method;
}
static void cm_java_do(const char *name, const char *kind, const CmJava *values) {
    void *env = cm_app.env, *method = env ? cm_java_method(env, cm_app.self, name, kind) : NULL;
    if (!method) return;
    CM_JNI(env, 63, void, (void *, void *, void *, const CmJava *))(env, cm_app.self, method, values);
    cm_java_calm(env);
}
static int32_t cm_java_ask(const char *name, const char *kind, const CmJava *values) {
    void *env = cm_app.env, *method = env ? cm_java_method(env, cm_app.self, name, kind) : NULL;
    if (!method) return 0;
    int32_t answer = CM_JNI(env, 51, int32_t, (void *, void *, void *, const CmJava *))(env, cm_app.self, method, values);
    cm_java_calm(env);
    return answer;
}
static void cm_java_drop(void *object) { if (object) CM_JNI(cm_app.env, 23, void, (void *, void *))(cm_app.env, object); }

/* A text as Java has it, with two bytes for a character and two of those for one above U+FFFF. `at`, a place in the text,
 * becomes one in that. */
static uint16_t *cm_java_units(const char *text, int32_t *at, size_t *length) {
    size_t n = strlen(text), count = 0;
    uint16_t *all = cm_alloc((n + 1) * sizeof *all);
    int32_t place = -1;
    for (size_t i = 0; i < n;) {
        if (at && place < 0 && (int64_t)i >= *at) place = (int32_t)count;
        uint32_t c = (uint8_t)text[i++];
        int more = c < 0xC0 ? 0 : c < 0xE0 ? 1 : c < 0xF0 ? 2 : 3;
        if (more) c &= 0x3Fu >> more;
        for (; more > 0 && i < n; more--) c = c << 6 | ((uint8_t)text[i++] & 63u);
        if (c < 0x10000) all[count++] = (uint16_t)c;
        else {
            all[count++] = (uint16_t)(0xD800 + ((c - 0x10000) >> 10));
            all[count++] = (uint16_t)(0xDC00 + (c & 0x3FF));
        }
    }
    if (at) *at = place < 0 ? (int32_t)count : place;
    *length = count;
    return all;
}
static void *cm_java_text(const char *text, int32_t *at) {
    size_t count;
    uint16_t *all = cm_java_units(text, at, &count);
    void *made = CM_JNI(cm_app.env, 163, void *, (void *, const uint16_t *, int32_t))(cm_app.env, all, (int32_t)count);
    cm_java_calm(cm_app.env);
    cm_free(all);
    return made;
}
/* The other way. Half a character is `?`. */
static size_t cm_java_bytes(const uint16_t *from, int32_t count, char *to) {
    size_t n = 0;
    for (int32_t i = 0; i < count; i++) {
        uint32_t c = from[i];
        if (c >= 0xD800 && c < 0xDC00 && i + 1 < count && from[i + 1] >= 0xDC00 && from[i + 1] < 0xE000) c = 0x10000 + ((c - 0xD800) << 10) + (from[++i] - 0xDC00u);
        else if (c >= 0xD800 && c < 0xE000) c = '?';
        if (c < 0x80) to[n++] = (char)c;
        else {
            if (c < 0x800) to[n++] = (char)(0xC0 | c >> 6);
            else {
                if (c < 0x10000) to[n++] = (char)(0xE0 | c >> 12);
                else {
                    to[n++] = (char)(0xF0 | c >> 18);
                    to[n++] = (char)(0x80 | (c >> 12 & 63));
                }
                to[n++] = (char)(0x80 | (c >> 6 & 63));
            }
            to[n++] = (char)(0x80 | (c & 63));
        }
    }
    to[n] = 0;
    return n;
}

/* ---- on the thread of the system ---- */
static void cm_app_wake(void) { if (cm_app.looper) cm_an.ALooper_wake(cm_app.looper); }
#define CM_APP(does) do { pthread_mutex_lock(&cm_app.lock); does; cm_app_wake(); pthread_mutex_unlock(&cm_app.lock); } while (0)

/* A page that a newer one took over from has no say any more. */
#define CM_PAGE(does) CM_APP(if (a == cm_app.activity) { does; })
static void cm_on_start(CmActivity *a) { CM_PAGE(cm_app.shown = true); }
static void cm_on_stop(CmActivity *a) { CM_PAGE(cm_app.shown = false); }
static void *cm_on_save(CmActivity *a, size_t *size) { (void)a; *size = 0; return NULL; }
static void cm_on_focus(CmActivity *a, int has) { CM_PAGE(cm_app.focus = has != 0); }
static void cm_on_window(CmActivity *a, void *window) { CM_PAGE(cm_app.window = window; cm_app.resized = true); }
static void cm_on_resized(CmActivity *a, void *window) { (void)window; CM_PAGE(cm_app.resized = true); }
/* The thread of the program has the lock while it draws, so from here on nothing is drawn there. */
static void cm_on_window_gone(CmActivity *a, void *window) { (void)a; CM_APP(if (cm_app.window == window) cm_app.window = NULL); }
static void cm_on_queue(CmActivity *a, void *queue) { CM_PAGE(cm_app.queue = queue; if (cm_app.looper) cm_an.AInputQueue_attachLooper(queue, cm_app.looper, 1, NULL, NULL)); }
static void cm_on_queue_gone(CmActivity *a, void *queue) { (void)a; CM_APP(cm_an.AInputQueue_detachLooper(queue); if (cm_app.queue == queue) cm_app.queue = NULL); }
static void cm_on_safe(CmActivity *a, const int32_t *rect) { CM_PAGE(memcpy(cm_app.safe, rect, sizeof cm_app.safe); cm_app.resized = true); }
static void cm_on_turned(CmActivity *a) { CM_PAGE(cm_app.turned = true); }

/* Android takes the page away. If somebody closed the app, the program can still save something, but the system does not wait
 * long. The process ends, as that of a program does on a computer: another start gets a new one. Else, as after a change of
 * the system's colors or when memory is short, the program goes on without a page until there is another. */
static void cm_on_destroy(CmActivity *a) {
    void *method = cm_java_method(a->env, a->self, "isFinishing", "()Z");
    bool closed = !method || CM_JNI(a->env, 39, uint8_t, (void *, void *, void *, const CmJava *))(a->env, a->self, method, NULL);
    pthread_mutex_lock(&cm_app.lock);
    if (a != cm_app.activity) { pthread_mutex_unlock(&cm_app.lock); return; }
    if (cm_app.failed) _exit(0);
    if (!closed) {
        cm_app.activity = NULL;
        cm_app.window = NULL;
        cm_app.shown = cm_app.focus = false;
        cm_app_wake();
        pthread_mutex_unlock(&cm_app.lock);
        return;
    }
    struct timespec until;
    clock_gettime(CLOCK_REALTIME, &until);
    until.tv_sec += 2;
    cm_app.gone = true;
    cm_app_wake();
    while (!cm_app.done && pthread_cond_timedwait(&cm_app.ended, &cm_app.lock, &until) == 0) {}
    usleep(20000);
    _exit(0);
}

static void cm_app_typed(CmTyped *t) {
    CM_APP(if (cm_app.last) cm_app.last->next = t; else cm_app.first = t; cm_app.last = t);
}
/* What the class `CmActivity` calls. */
__attribute__((visibility("default"))) void Java_cm_app_CmActivity_typed(void *env, void *class, int32_t change, int32_t to, int32_t remove, void *text, int32_t then) {
    (void)class;
    int32_t n = CM_JNI(env, 164, int32_t, (void *, void *))(env, text);
    CmTyped *t = calloc(1, sizeof *t);
    if (!t) return;
    t->change = change;
    t->to = to;
    t->remove = remove;
    t->then = then;
    t->text = malloc(((size_t)n + 1) * sizeof *t->text);
    if (t->text) {
        CM_JNI(env, 220, void, (void *, void *, int32_t, int32_t, uint16_t *))(env, text, 0, n, t->text);
        t->count = n;
    }
    cm_app_typed(t);
}
__attribute__((visibility("default"))) void Java_cm_app_CmActivity_pressed(void *env, void *class, int32_t key, int32_t letter, int32_t meta) {
    (void)env; (void)class;
    CmTyped *t = calloc(1, sizeof *t);
    if (!t) return;
    t->key = key;
    t->letter = letter;
    t->meta = meta;
    cm_app_typed(t);
}

/* Nobody sees what an app prints, but Android keeps it in its log: `adb logcat -s CM`. Why the program panicked is kept here
 * too. */
static int cm_log_pipe;
static char cm_log_panic[2048];
static void cm_log_line(const char *line) {
    size_t n = strlen(cm_log_panic);
    if (strncmp(line, "panic: ", 7) == 0 || strncmp(line, "out of memory", 13) == 0) n = 0;
    else if (n == 0) return;
    snprintf(cm_log_panic + n, sizeof cm_log_panic - n, n ? "\n%s" : "%s", line);
}
static void *cm_log_lines(void *none) {
    int (*write_log)(int, const char *, const char *) = NULL;
    void *lib = dlopen("liblog.so", RTLD_NOW), *f = lib ? dlsym(lib, "__android_log_write") : NULL;
    memcpy(&write_log, &f, sizeof f);
    char line[1024];
    size_t n = 0;
    ssize_t got;
    while ((got = read(cm_log_pipe, line + n, sizeof line - 1 - n)) > 0) {
        n += (size_t)got;
        for (;;) {
            char *end = memchr(line, '\n', n);
            if (!end && n < sizeof line - 1) break;
            size_t used = end ? (size_t)(end - line) : n;
            char after = line[used];
            line[used] = 0;
            if (write_log) write_log(4, "CM", line);
            cm_log_line(line);
            line[used] = after;
            if (end) used++;
            memmove(line, line + used, n -= used);
        }
    }
    return none;
}
static void cm_log_start(void) {
    int ends[2];
    pthread_t thread;
    if (pipe(ends) != 0) return;
    cm_log_pipe = ends[0];
    dup2(ends[1], 1);
    dup2(ends[1], 2);
    close(ends[1]);
    setvbuf(stdout, NULL, _IOLBF, 0);
    if (pthread_create(&thread, NULL, cm_log_lines, NULL) == 0) pthread_detach(thread);
}
/* From here on the functions of `CmActivity` are those of the page that is there now. The lock is held. */
static bool cm_app_newer(void) {
    if (!cm_app.newer) return false;
    void *env = NULL;
    if (cm_app.self && CM_JNI(cm_app.vm, 4, int32_t, (void *, void **, void *))(cm_app.vm, &env, NULL) == 0) CM_JNI(env, 22, void, (void *, void *))(env, cm_app.self);
    cm_app.self = cm_app.newer;
    cm_app.newer = NULL;
    return true;
}
/* The program ends the process, with `exit` or because it panicked. The log needs a moment for what was printed last. A person
 * sees why it panicked, instead of a window that is gone. Nothing else is to run after that, since the threads of the system
 * go on. */
static void cm_app_exit(void) {
    fflush(stdout);
    usleep(100000);
    void *vm = cm_app.vm;
    bool mine = pthread_mutex_trylock(&cm_app.lock) == 0; /* it may have panicked with the lock */
    cm_app.failed = true;
    cm_app_newer();
    if (mine) pthread_mutex_unlock(&cm_app.lock);
    if (cm_log_panic[0] && !cm_app.gone && CM_JNI(vm, 4, int32_t, (void *, void **, void *))(vm, &cm_app.env, NULL) == 0) {
        void *text = cm_java_text(cm_log_panic, NULL);
        cm_java_do("stopped", "(Ljava/lang/String;)V", (CmJava[]){ { .l = text } });
    }
    _exit(0);
}

int main(int count, char **values);
static void *cm_app_main(void *none) {
    char *values[] = { "app", NULL }, folder[1100];
    CM_JNI(cm_app.vm, 4, int32_t, (void *, void **, void *))(cm_app.vm, &cm_app.env, NULL);
    /* The files of the app are its home, where it also starts, and Android gives it no other. */
    if (cm_app.files[0]) {
        mkdir(cm_app.files, 0700);
        setenv("HOME", cm_app.files, 1);
        snprintf(folder, sizeof folder, "%s/tmp", cm_app.files);
        mkdir(folder, 0700);
        setenv("TMPDIR", folder, 1);
        if (chdir(cm_app.files) != 0) {}
    }
    atexit(cm_app_exit);
    main(1, values);
    fflush(stdout);
    pthread_mutex_lock(&cm_app.lock);
    cm_app.done = true;
    if (!cm_app.gone) {
        if (!cm_app.activity) _exit(0);
        cm_an.ANativeActivity_finish(cm_app.activity);
    }
    pthread_cond_broadcast(&cm_app.ended);
    pthread_mutex_unlock(&cm_app.lock);
    CM_JNI(cm_app.vm, 5, int32_t, (void *))(cm_app.vm);
    return none;
}

/* Android made a page: for the first time, or again for a program that goes on. */
__attribute__((visibility("default"))) void ANativeActivity_onCreate(CmActivity *activity, void *saved, size_t size) {
    (void)saved; (void)size;
    static void *const callbacks[16] = {
        (void *)cm_on_start, NULL, (void *)cm_on_save, NULL, (void *)cm_on_stop, (void *)cm_on_destroy, (void *)cm_on_focus, (void *)cm_on_window, (void *)cm_on_resized,
        (void *)cm_on_resized, (void *)cm_on_window_gone, (void *)cm_on_queue, (void *)cm_on_queue_gone, (void *)cm_on_safe, (void *)cm_on_turned, NULL
    };
    memcpy(activity->callbacks, callbacks, sizeof callbacks);
    pthread_mutex_lock(&cm_app.lock);
    bool first = !cm_app.vm;
    cm_app.vm = activity->vm;
    cm_app.activity = activity;
    if (cm_app.newer) CM_JNI(activity->env, 22, void, (void *, void *))(activity->env, cm_app.newer);
    cm_app.newer = CM_JNI(activity->env, 21, void *, (void *, void *))(activity->env, activity->self);
    cm_app.window = NULL;
    cm_app.turned = true;
    if (first) {
        cm_app_newer();
        if (activity->files) snprintf(cm_app.files, sizeof cm_app.files, "%s", activity->files);
    }
    cm_app_wake();
    pthread_mutex_unlock(&cm_app.lock);
    if (!first) return;
    cm_log_start();
    pthread_attr_t how;
    pthread_t thread;
    pthread_attr_init(&how);
    pthread_attr_setstacksize(&how, 8 << 20);
    pthread_attr_setdetachstate(&how, PTHREAD_CREATE_DETACHED);
    if (!cm_android_found() || pthread_create(&thread, &how, cm_app_main, NULL) != 0) _exit(1);
    pthread_attr_destroy(&how);
}

/* ---- on the thread of the program ---- */
static CmWindow *cm_only; /* there is one screen */

static void *cm_egl_config(void *display, int32_t version) {
    const int32_t want[] = { 0x3040, version == 3 ? 0x40 : 4, 0x3033, 5, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3038 };
    void *all[128];
    int32_t count = 0;
    if (!cm_an.eglChooseConfig(display, want, all, 128, &count)) return NULL;
    /* Those with more than 8 bits for a color come first, but are slower and not every phone shows them. */
    for (int32_t i = 0; i < count; i++) {
        int32_t bits[4] = { 0 };
        for (int k = 0; k < 4; k++) cm_an.eglGetConfigAttrib(display, all[i], 0x3021 + k, &bits[k]); /* alpha, blue, green, red */
        if (bits[1] == 8 && bits[2] == 8 && bits[3] == 8 && (bits[0] == 8 || bits[0] == 0)) return all[i];
    }
    return count > 0 ? all[0] : NULL;
}

/* A context, with a surface of one pixel for the time without a window: the pictures of the program stay with it. */
static bool cm_egl_start(CmWindow *w) {
    w->display = cm_an.eglGetDisplay(NULL);
    if (!w->display || !cm_an.eglInitialize(w->display, NULL, NULL)) return false;
    /* Version 3 can surely have more than 65,536 corners; with 2 it is an extension that nearly all have. */
    for (int32_t version = 3; version >= 2 && !w->context; version--) {
        const int32_t as[] = { 0x3098, version, 0x3038 }, one[] = { 0x3057, 1, 0x3056, 1, 0x3038 };
        w->config = cm_egl_config(w->display, version);
        if (!w->config) continue;
        w->context = cm_an.eglCreateContext(w->display, w->config, NULL, as);
        if (w->context && !w->nowhere) w->nowhere = cm_an.eglCreatePbufferSurface(w->display, w->config, one);
    }
    if (!w->context || !cm_an.eglMakeCurrent(w->display, w->nowhere, w->nowhere, w->context)) return false;
    w->made++;
    return cm_gl_find(cm_gl_android) && cm_gl_start(w);
}

static void cm_surface_drop(CmWindow *w) {
    if (w->surface) {
        cm_an.eglMakeCurrent(w->display, w->nowhere, w->nowhere, w->context);
        cm_an.eglDestroySurface(w->display, w->surface);
        w->surface = NULL;
    }
    if (w->on) cm_an.ANativeWindow_release(w->on);
    w->on = NULL;
}

/* The surface for the window that the system shows now. The lock is held. */
static void cm_surface(CmWindow *w) {
    if (w->on != cm_app.window) {
        cm_surface_drop(w);
        if (cm_app.window) {
            cm_an.ANativeWindow_acquire(cm_app.window);
            w->on = cm_app.window;
            int32_t format = 0;
            if (cm_an.eglGetConfigAttrib(w->display, w->config, 0x302E, &format)) cm_an.ANativeWindow_setBuffersGeometry(w->on, 0, 0, format);
            w->surface = cm_an.eglCreateWindowSurface(w->display, w->config, w->on, NULL);
            if (!w->surface) cm_surface_drop(w); /* the next picture tries again */
        }
    }
    void *at = w->surface ? w->surface : w->nowhere;
    if (cm_an.eglMakeCurrent(w->display, at, at, w->context)) return;
    if (cm_an.eglGetError() != 0x300E) return;
    /* The hardware forgot everything, which some do after a long sleep. The program gives its pictures again: see `cm_window_info`. */
    cm_surface_drop(w);
    cm_an.eglDestroyContext(w->display, w->context);
    w->context = NULL;
    memset(w->textures, 0, sizeof w->textures);
    w->gl = cm_egl_start(w);
    cm_event(w, (CmWinEvent){ .kind = CM_EV_SIZE, .a = w->width, .b = w->height });
}

static void cm_window_current(CmWindow *w) {
    pthread_mutex_lock(&cm_app.lock);
    cm_surface(w);
    pthread_mutex_unlock(&cm_app.lock);
}
/* Before a picture is drawn: whether somebody sees it. Then the system waits with taking the window away until `cm_window_swap`. */
static bool cm_window_hold(CmWindow *w) {
    pthread_mutex_lock(&cm_app.lock);
    cm_surface(w);
    if (w->surface && w->gl) return true;
    pthread_mutex_unlock(&cm_app.lock);
    return false;
}
static void cm_window_swap(CmWindow *w) {
    if (!cm_an.eglSwapBuffers(w->display, w->surface) && cm_an.eglGetError() != 0x300E) cm_surface_drop(w); /* it is made again */
    /* The first picture after a change can still have the size from before. */
    if (w->draw_again > 0) {
        w->draw_again--;
        cm_event(w, (CmWinEvent){ .kind = CM_EV_SIZE, .a = w->width, .b = w->height });
    }
    pthread_mutex_unlock(&cm_app.lock);
}
static void cm_window_place(CmWindow *w, int32_t *x, int32_t *y) {
    *x = w->area[0];
    *y = w->full[1] - w->area[1] - w->height;
}

typedef struct { int32_t width, height, stride, format; void *bits; uint32_t more[6]; } CmPixels;
static bool cm_window_blit(CmWindow *w, const uint32_t *pixels, int32_t width, int32_t height) {
    CmPixels to;
    pthread_mutex_lock(&cm_app.lock);
    void *window = cm_app.window;
    bool has = window && cm_an.ANativeWindow_setBuffersGeometry(window, 0, 0, 1) == 0 && cm_an.ANativeWindow_lock(window, &to, NULL) == 0;
    if (has) {
        for (int32_t y = 0; y < to.height; y++) {
            int64_t v = y - w->area[1];
            for (int32_t x = 0; x < to.width; x++) {
                int64_t u = x - w->area[0];
                bool in = u >= 0 && v >= 0 && u < w->width && v < w->height;
                ((uint32_t *)to.bits)[(int64_t)y * to.stride + x] = in ? pixels[v * height / w->height * width + u * width / w->width] : pixels[0];
            }
        }
        cm_an.ANativeWindow_unlockAndPost(window);
    }
    pthread_mutex_unlock(&cm_app.lock);
    return has;
}

static int32_t cm_android_key(int32_t key) {
    if (key >= 7 && key <= 16) return '0' + key - 7;
    if (key >= 29 && key <= 54) return 'A' + key - 29;
    if (key >= 131 && key <= 142) return CM_KEY_F1 + key - 131;
    if (key >= 144 && key <= 153) return '0' + key - 144;
    switch (key) {
    case 4: return CM_KEY_BACK; case 111: return CM_KEY_ESCAPE; case 66: case 160: case 23: return CM_KEY_ENTER; case 61: return CM_KEY_TAB; case 67: return CM_KEY_BACKSPACE;
    case 112: return CM_KEY_DELETE; case 124: return CM_KEY_INSERT; case 21: return CM_KEY_LEFT; case 22: return CM_KEY_RIGHT; case 19: return CM_KEY_UP; case 20: return CM_KEY_DOWN;
    case 122: return CM_KEY_HOME; case 123: return CM_KEY_END; case 92: return CM_KEY_PAGE_UP; case 93: return CM_KEY_PAGE_DOWN; case 59: case 60: return CM_KEY_SHIFT;
    case 113: case 114: return CM_KEY_CTRL; case 57: case 58: return CM_KEY_ALT; case 117: case 118: return CM_KEY_SUPER; case 82: return CM_KEY_MENU; case 62: return ' ';
    case 55: case 159: return ','; case 56: case 158: return '.'; case 68: return '`'; case 69: case 156: return '-'; case 70: case 161: return '='; case 71: return '['; case 72: return ']';
    case 73: return '\\'; case 74: return ';'; case 75: return '\''; case 76: case 154: return '/'; case 77: return '@'; case 81: case 157: return '+'; case 17: case 155: return '*';
    case 18: return '#'; case 162: return '('; case 163: return ')';
    }
    return 0;
}
static int32_t cm_android_keys(int32_t meta) { return (meta & 1) | (meta >> 12 & 1) << 1 | (meta >> 1 & 1) << 2 | (meta >> 16 & 1) << 3; }

static void cm_android_press(CmWindow *w, int32_t key, int32_t times, int32_t keys) {
    for (int32_t i = 0; i < times; i++) {
        cm_event(w, (CmWinEvent){ .kind = CM_EV_KEY, .a = key, .b = 1, .keys = keys });
        cm_event(w, (CmWinEvent){ .kind = CM_EV_KEY, .a = key, .keys = keys });
    }
}
static void cm_android_write(CmWindow *w, uint32_t c, int32_t keys) {
    if (c == '\n') cm_android_press(w, CM_KEY_ENTER, 1, keys);
    else if (c == '\t') cm_android_press(w, CM_KEY_TAB, 1, keys);
    else if (c >= 32 && c != 127) cm_event(w, (CmWinEvent){ .kind = CM_EV_TEXT, .a = (int32_t)c, .keys = keys });
}
/* What the keyboard on the screen did becomes the keys that do the same. */
static void cm_android_typed(CmWindow *w, const CmTyped *t) {
    int32_t keys = cm_android_keys(t->meta);
    if (t->key) {
        int32_t key = cm_android_key(t->key);
        if (key) cm_event(w, (CmWinEvent){ .kind = CM_EV_KEY, .a = key, .b = 1, .keys = keys });
        if (t->letter > 0 && key != CM_KEY_ENTER && key != CM_KEY_TAB) cm_android_write(w, (uint32_t)t->letter, keys);
        if (key) cm_event(w, (CmWinEvent){ .kind = CM_EV_KEY, .a = key, .keys = keys });
        return;
    }
    w->seen = t->change;
    cm_android_press(w, t->to < 0 ? CM_KEY_BEFORE : CM_KEY_AFTER, t->to < 0 ? -t->to : t->to, 0);
    /* Backspace takes a whole emoji, and the keyboard may want only a part of it, so the program marks the characters before. What did not
     * say what is around its cursor gets the key once for each. */
    bool mark = t->remove > 0 && (w->kind & ~16) != 2;
    if (mark) cm_android_press(w, CM_KEY_BEFORE, t->remove, 1);
    cm_android_press(w, CM_KEY_BACKSPACE, mark ? 1 : t->remove, 0);
    for (int32_t i = 0; i < t->count; i++) {
        uint32_t c = t->text[i];
        if (c >= 0xD800 && c < 0xDC00 && i + 1 < t->count) c = 0x10000 + ((c - 0xD800) << 10) + (t->text[++i] & 0x3FFu);
        cm_android_write(w, c, 0);
    }
    cm_android_press(w, t->then < 0 ? CM_KEY_BEFORE : CM_KEY_AFTER, t->then < 0 ? -t->then : t->then, 0);
}

static bool cm_android_motion(CmWindow *w, const void *e) {
    int32_t action = cm_an.AMotionEvent_getAction(e), at = action >> 8 & 255, keys = cm_android_keys(cm_an.AMotionEvent_getMetaState(e));
    float left = (float)w->area[0], top = (float)w->area[1];
    action &= 255;
    /* The pens of Samsung have numbers of their own while their button is held. */
    if (action >= 211 && action <= 214) action -= 211;
    if (cm_an.AInputEvent_getSource(e) & 0x2000) {
        /* A mouse, or a touchpad that moves the pointer. */
        float x = cm_an.AMotionEvent_getX(e, 0) - left, y = cm_an.AMotionEvent_getY(e, 0) - top;
        int32_t now = action == 3 ? 0 : cm_an.AMotionEvent_getButtonState(e);
        if (action == 0 && now == 0) now = 1; /* a tap on a touchpad */
        if (action == 1 && cm_an.AMotionEvent_getButtonState(e) == 0) now = 0;
        if (action == 2 && now == 0 && w->buttons) now = w->buttons;
        if (action == 10 && !now) {
            cm_event(w, (CmWinEvent){ .kind = CM_EV_LEAVE });
            return true;
        }
        cm_event(w, (CmWinEvent){ .kind = CM_EV_MOVE, .keys = keys, .x = x, .y = y });
        for (int32_t i = 0; i < 5; i++) {
            if ((now ^ w->buttons) >> i & 1) cm_event(w, (CmWinEvent){ .kind = CM_EV_BUTTON, .a = i, .b = now >> i & 1, .keys = keys, .x = x, .y = y });
        }
        w->buttons = now;
        if (action == 8) cm_event(w, (CmWinEvent){ .kind = CM_EV_WHEEL, .keys = keys, .x = cm_an.AMotionEvent_getAxisValue(e, 10, 0), .y = cm_an.AMotionEvent_getAxisValue(e, 9, 0) });
        return true;
    }
    if (!(cm_an.AInputEvent_getSource(e) & 2)) return false;
    /* Down, up, moved and lost, for one finger or for all of them. */
    int32_t how = action == 0 || action == 5 ? 0 : action == 2 ? 1 : action == 1 || action == 6 ? 2 : action == 3 ? 3 : -1;
    if (how < 0) return false;
    /* A palm on the screen, which was no finger after all. */
    if (how == 2 && cm_an.AMotionEvent_getFlags(e) & 0x20) how = 3;
    int32_t count = (int32_t)cm_an.AMotionEvent_getPointerCount(e);
    for (int32_t i = 0; i < count; i++) {
        if (action != 2 && action != 3 && i != at) continue;
        size_t n = (size_t)i;
        cm_event(w, (CmWinEvent){ .kind = CM_EV_TOUCH, .a = cm_an.AMotionEvent_getPointerId(e, n), .b = how, .keys = keys, .x = cm_an.AMotionEvent_getX(e, n) - left, .y = cm_an.AMotionEvent_getY(e, n) - top });
    }
    return true;
}

/* A key of a keyboard that is plugged in, or a button of the device. Those for the volume and the like stay with the system. */
static bool cm_android_input(CmWindow *w, const void *e) {
    if (cm_an.AInputEvent_getType(e) == 2) return cm_android_motion(w, e);
    int32_t code = cm_an.AKeyEvent_getKeyCode(e), meta = cm_an.AKeyEvent_getMetaState(e), action = cm_an.AKeyEvent_getAction(e);
    int32_t key = cm_android_key(code), keys = cm_android_keys(meta);
    if (key == CM_KEY_BACK) {
        /* It counts when it is let go, unless the system took it for something else. */
        if (action == 1 && !(cm_an.AKeyEvent_getFlags(e) & 0x20)) cm_android_press(w, key, 1, keys);
        return true;
    }
    if (code >= 29 && code <= 54) {
        int32_t plain = cm_java_ask("plain", "(II)I", (CmJava[]){ { .i = cm_an.AInputEvent_getDeviceId(e) }, { .i = code } });
        if (plain >= 'A' && plain <= 'Z') key = plain;
    }
    int32_t letter = 0;
    if (action == 0) letter = cm_java_ask("letter", "(III)I", (CmJava[]){ { .i = cm_an.AInputEvent_getDeviceId(e) }, { .i = code }, { .i = meta } });
    if (!key && letter <= 0) return false;
    if (key && action < 2) cm_event(w, (CmWinEvent){ .kind = CM_EV_KEY, .a = key, .b = action == 1 ? 0 : cm_an.AKeyEvent_getRepeatCount(e) > 0 ? 2 : 1, .keys = keys });
    if (letter > 0 && key != CM_KEY_ENTER && key != CM_KEY_TAB) cm_android_write(w, (uint32_t)letter, keys);
    return true;
}

/* Tells the program what is new about its window. The lock is held. */
static void cm_android_news(CmWindow *w) {
    if (cm_app_newer()) w->field = 0; /* it does not know yet what takes text */
    if (cm_app.turned && cm_app.activity) {
        cm_app.turned = false;
        void *c = cm_an.AConfiguration_new();
        cm_an.AConfiguration_fromAssetManager(c, cm_app.activity->assets);
        int32_t density = cm_an.AConfiguration_getDensity(c);
        cm_an.AConfiguration_delete(c);
        w->scale = density >= 60 && density <= 2000 ? (float)density / 160.0f : 1.0f;
        cm_app.resized = true;
    }
    int32_t look = (w->look & 4) | (cm_app.shown ? 0 : 2);
    if (look != w->look) {
        w->look = look;
        cm_app.resized = true;
    }
    if (cm_app.resized && cm_app.window) {
        const int32_t *s = cm_app.safe;
        int32_t wide = w->full[0] = cm_an.ANativeWindow_getWidth(cm_app.window), high = w->full[1] = cm_an.ANativeWindow_getHeight(cm_app.window);
        bool all = s[2] <= s[0] || s[3] <= s[1] || s[0] >= wide || s[1] >= high; /* nothing is known */
        w->area[0] = all || s[0] < 0 ? 0 : s[0];
        w->area[1] = all || s[1] < 0 ? 0 : s[1];
        w->width = (all || s[2] > wide ? wide : s[2]) - w->area[0];
        w->height = (all || s[3] > high ? high : s[3]) - w->area[1];
        w->draw_again = 2;
    }
    if (cm_app.resized) cm_event(w, (CmWinEvent){ .kind = CM_EV_SIZE, .a = w->width, .b = w->height });
    cm_app.resized = false;
    if (cm_app.focus != w->focus) {
        w->focus = cm_app.focus;
        cm_event(w, (CmWinEvent){ .kind = CM_EV_FOCUS, .a = w->focus });
    }
    if (cm_app.gone && !w->told_gone) {
        w->told_gone = true;
        cm_event(w, (CmWinEvent){ .kind = CM_EV_CLOSE });
    }
}

void cm_window_wait(int64_t window, int32_t ms) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    pthread_mutex_lock(&cm_app.lock);
    cm_android_news(w);
    /* While nobody sees the window, a program that moves something does not have to be fast. */
    if (!cm_app.window && !cm_app.gone && ms >= 0 && ms < 500) ms = 500;
    pthread_mutex_unlock(&cm_app.lock);
    fflush(stdout);
    cm_an.ALooper_pollOnce(w->count ? 0 : ms, NULL, NULL, NULL);
    pthread_mutex_lock(&cm_app.lock);
    void *e = NULL;
    while (cm_app.queue && cm_an.AInputQueue_getEvent(cm_app.queue, &e) >= 0) {
        if (cm_an.AInputQueue_preDispatchEvent(cm_app.queue, e)) continue; /* the keyboard on the screen has it first */
        cm_an.AInputQueue_finishEvent(cm_app.queue, e, cm_android_input(w, e));
    }
    CmTyped *t = cm_app.first;
    cm_app.first = cm_app.last = NULL;
    cm_android_news(w);
    pthread_mutex_unlock(&cm_app.lock);
    while (t) {
        CmTyped *next = t->next;
        cm_android_typed(w, t);
        free(t->text);
        free(t);
        t = next;
    }
}

int64_t cm_window_open(const char *title, int32_t width, int32_t height, bool shown, bool software, bool frame, const char *name) {
    (void)title; (void)width; (void)height; (void)shown; (void)frame; (void)name;
    (void)cm_window_texted; (void)cm_window_edge; (void)cm_icon;
    if (!cm_app.vm || cm_only || !cm_android_found()) return 0;
    CmWindow *w = cm_alloc(sizeof *w);
    memset(w, 0, sizeof *w);
    w->open = true;
    w->scale = 1.0f;
    pthread_mutex_lock(&cm_app.lock);
    cm_app.looper = cm_an.ALooper_prepare(1);
    if (cm_app.queue) cm_an.AInputQueue_attachLooper(cm_app.queue, cm_app.looper, 1, NULL, NULL);
    /* The window comes a moment after the start. */
    while (!cm_app.window && !cm_app.gone) {
        pthread_mutex_unlock(&cm_app.lock);
        cm_an.ALooper_pollOnce(1000, NULL, NULL, NULL);
        pthread_mutex_lock(&cm_app.lock);
    }
    cm_app.resized = true;
    cm_android_news(w);
    pthread_mutex_unlock(&cm_app.lock);
    w->gl = !software && cm_egl_start(w);
    cm_only = w;
    return (int64_t)(intptr_t)w;
}

void cm_window_close(int64_t window) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    pthread_mutex_lock(&cm_app.lock);
    if (cm_app.queue) cm_an.AInputQueue_detachLooper(cm_app.queue);
    cm_app.looper = NULL;
    pthread_mutex_unlock(&cm_app.lock);
    cm_surface_drop(w);
    if (w->context) {
        cm_an.eglMakeCurrent(w->display, NULL, NULL, NULL);
        if (w->nowhere) cm_an.eglDestroySurface(w->display, w->nowhere);
        cm_an.eglDestroyContext(w->display, w->context);
    }
    if (w->told) cm_free(w->told);
    cm_only = NULL;
    cm_window_release(w);
}

void cm_window_wake(void) {
    pthread_mutex_lock(&cm_app.lock);
    cm_app_wake();
    pthread_mutex_unlock(&cm_app.lock);
}

static int32_t cm_window_look(CmWindow *w) { return w->look; }
static void cm_window_screen(CmWindow *w, int32_t *size) { size[0] = w->full[0]; size[1] = w->full[1]; }

void cm_window_state(int64_t window, int32_t what) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    if (what == 0) cm_java_do("behind", "()V", NULL);
    if (what == 3 || what == 4) {
        w->look = (w->look & 2) | (what == 3 ? 4 : 0);
        cm_java_do("full", "(Z)V", (CmJava[]){ { .z = what == 3 } });
    }
    if (what >= 6) cm_java_do("bars", "(Z)V", (CmJava[]){ { .z = what == 6 } });
}

/* What takes text now: see `CmActivity.type`. */
void cm_window_take_text(int64_t window, int64_t field, int32_t kind, const char *line, int32_t cursor, bool again) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    if (!again && field == w->field && (field == 0 || (kind == w->kind && cursor == w->at && w->seen == w->told_seen && w->told && strcmp(line, w->told) == 0))) return;
    w->field = field;
    w->kind = kind;
    w->at = cursor;
    w->told_seen = w->seen;
    if (w->told) cm_free(w->told);
    w->told = cm_alloc(strlen(line) + 1);
    strcpy(w->told, line);
    if (!cm_app.env) return;
    void *text = kind == 2 ? NULL : cm_java_text(line, &cursor);
    cm_java_do("type", "(JILjava/lang/String;IIZ)V", (CmJava[]){ { .j = field }, { .i = kind }, { .l = text }, { .i = cursor }, { .i = w->seen }, { .z = again } });
    cm_java_drop(text);
}

void cm_window_copy(int64_t window, const char *text) {
    (void)window;
    if (!cm_app.env) return;
    void *made = cm_java_text(text, NULL);
    cm_java_do("copy", "(Ljava/lang/String;)V", (CmJava[]){ { .l = made } });
    cm_java_drop(made);
}

void cm_window_paste(int64_t window) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    void *env = cm_app.env, *method = env ? cm_java_method(env, cm_app.self, "paste", "()Ljava/lang/String;") : NULL;
    if (w->text) cm_free(w->text);
    w->text = NULL;
    if (!method) return;
    void *text = CM_JNI(env, 36, void *, (void *, void *, void *, const CmJava *))(env, cm_app.self, method, NULL);
    cm_java_calm(env);
    if (!text) return;
    int32_t n = CM_JNI(env, 164, int32_t, (void *, void *))(env, text);
    uint16_t *all = cm_alloc(((size_t)n + 1) * sizeof *all);
    CM_JNI(env, 220, void, (void *, void *, int32_t, int32_t, uint16_t *))(env, text, 0, n, all);
    w->text = cm_alloc((size_t)n * 3 + 1);
    cm_java_bytes(all, n, w->text);
    cm_free(all);
    cm_java_drop(text);
}

/* Shows a page in the browser. Whether there is one. */
bool cm_window_browse(const char *address) {
    if (!cm_app.env) return false;
    void *text = cm_java_text(address, NULL);
    int32_t shown = cm_java_ask("browse", "(Ljava/lang/String;)I", (CmJava[]){ { .l = text } });
    cm_java_drop(text);
    return shown != 0;
}

/* The font that the system uses for a text: its place in its file, a space and the file. Nothing before Android 10. */
const char *cm_window_font(const char *text) {
    static char found[1100];
    found[0] = 0;
    if (!cm_android_found() || !cm_an.fonts || !text[0]) return found;
    size_t count;
    uint32_t run = 0;
    uint16_t *all = cm_java_units(text, NULL, &count);
    void *matcher = cm_an.AFontMatcher_create(), *font = cm_an.AFontMatcher_match(matcher, "sans-serif", all, (uint32_t)count, &run);
    const char *path = font ? cm_an.AFont_getFontFilePath(font) : NULL;
    if (path && path[0]) snprintf(found, sizeof found, "%d %s", (int)cm_an.AFont_getCollectionIndex(font), path);
    if (font) cm_an.AFont_close(font);
    cm_an.AFontMatcher_destroy(matcher);
    cm_free(all);
    return found;
}

void cm_window_smallest(int64_t window, int32_t width, int32_t height) { (void)window; (void)width; (void)height; }
void cm_window_icon(int64_t window, int32_t width, int32_t height, const uint32_t *pixels) { (void)window; (void)width; (void)height; (void)pixels; }
void cm_window_move(int64_t window) { (void)window; }
void cm_window_title(int64_t window, const char *title) { (void)window; (void)title; }
void cm_window_cursor(int64_t window, int32_t which) { (void)window; (void)which; }
void cm_window_compose_at(int64_t window, int32_t x, int32_t y) { (void)window; (void)x; (void)y; }
#endif
