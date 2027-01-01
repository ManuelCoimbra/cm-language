/* The part of `window.h` for Linux: X11, which desktops with Wayland have too. */
#if !defined(_WIN32) && !defined(__APPLE__) && !defined(__ANDROID__)
#include <dlfcn.h>
#include <locale.h>
#include <poll.h>

typedef unsigned long CmXid;
typedef struct { int type; unsigned long serial; int sent; void *display; CmXid window, root, child; unsigned long time; int x, y, rx, ry; unsigned state, code; int more; } CmXInput;
typedef struct { int type; unsigned long serial; int sent; void *display; CmXid event, window; int x, y, w, h; } CmXSize;
typedef struct { int type; unsigned long serial; int sent; void *display; CmXid window, kind; int format; long data[5]; } CmXMessage;
typedef struct { int type; unsigned long serial; int sent; void *display; CmXid owner, window, selection, target, property; unsigned long time; } CmXAsk;
typedef struct { int type; unsigned long serial; int sent; void *display; CmXid window, selection, target, property; unsigned long time; } CmXAnswer;
typedef struct { int type; unsigned long serial; int sent; void *display; CmXid window, atom; unsigned long time; int state; } CmXProperty;
typedef union { int type; CmXInput in; CmXSize size; CmXMessage message; CmXAsk ask; CmXAnswer answer; CmXProperty property; long room[24]; } CmXEvent;
typedef struct { void *visual; unsigned long id; int screen, depth, kind; unsigned long masks[3]; int size, bits; } CmXVisual;
typedef struct { CmXid pixmap; unsigned long pixel; CmXid border; unsigned long border_pixel; int bits[3]; unsigned long planes, plane_pixel; int under; long events, not_events; int redirect; CmXid colormap, cursor; } CmXLook;
typedef struct { int width, height, offset, format; char *data; } CmXImage;
typedef struct { unsigned long pixel; unsigned short red, green, blue; char flags, pad; } CmXColor;
typedef struct { CmXid name; int primary, automatic, outputs, x, y, w, h, mw, mh; CmXid *all; } CmXMonitor;

#define CM_X11(X) \
    X(void *, XOpenDisplay, (const char *)) X(int, XDefaultScreen, (void *)) X(CmXid, XRootWindow, (void *, int)) X(int, XConnectionNumber, (void *)) \
    X(void *, XDefaultVisual, (void *, int)) X(int, XDefaultDepth, (void *, int)) X(CmXid, XCreateColormap, (void *, CmXid, void *, int)) \
    X(CmXid, XCreateWindow, (void *, CmXid, int, int, unsigned, unsigned, unsigned, int, unsigned, void *, unsigned long, CmXLook *)) \
    X(int, XDestroyWindow, (void *, CmXid)) X(int, XMapRaised, (void *, CmXid)) X(int, XPending, (void *)) \
    X(int, XNextEvent, (void *, CmXEvent *)) X(int, XFilterEvent, (CmXEvent *, CmXid)) X(int, XFlush, (void *)) X(int, XSync, (void *, int)) X(int, XFree, (void *)) \
    X(CmXid, XInternAtom, (void *, const char *, int)) X(int, XSetWMProtocols, (void *, CmXid, CmXid *, int)) \
    X(int, XChangeProperty, (void *, CmXid, CmXid, CmXid, int, int, const unsigned char *, int)) X(int, XDeleteProperty, (void *, CmXid, CmXid)) \
    X(int, XGetWindowProperty, (void *, CmXid, CmXid, long, long, int, CmXid, CmXid *, int *, unsigned long *, unsigned long *, unsigned char **)) \
    X(int, XStoreName, (void *, CmXid, const char *)) X(int, XSendEvent, (void *, CmXid, int, long, CmXEvent *)) X(int, XIconifyWindow, (void *, CmXid, int)) \
    X(CmXid, XCreateFontCursor, (void *, unsigned)) X(int, XDefineCursor, (void *, CmXid, CmXid)) X(int, XFreeCursor, (void *, CmXid)) \
    X(CmXid, XCreateBitmapFromData, (void *, CmXid, const char *, unsigned, unsigned)) X(CmXid, XCreatePixmapCursor, (void *, CmXid, CmXid, CmXColor *, CmXColor *, unsigned, unsigned)) \
    X(int, XConvertSelection, (void *, CmXid, CmXid, CmXid, CmXid, unsigned long)) X(int, XSetSelectionOwner, (void *, CmXid, CmXid, unsigned long)) \
    X(CmXid, XGetSelectionOwner, (void *, CmXid)) X(int, XCheckTypedWindowEvent, (void *, CmXid, int, CmXEvent *)) \
    X(unsigned long, XLookupKeysym, (CmXInput *, int)) X(int, XkbSetDetectableAutoRepeat, (void *, int, int *)) X(char *, XResourceManagerString, (void *)) \
    X(void *, XOpenIM, (void *, void *, char *, char *)) X(char *, XSetLocaleModifiers, (const char *)) X(int, Xutf8LookupString, (void *, CmXInput *, char *, int, unsigned long *, int *)) \
    X(void, XDestroyIC, (void *)) X(void, XSetICFocus, (void *)) X(void, XUnsetICFocus, (void *)) X(int, XLookupString, (CmXInput *, char *, int, unsigned long *, void *)) \
    X(int, XTranslateCoordinates, (void *, CmXid, CmXid, int, int, int *, int *, CmXid *)) X(void *, XDefaultGC, (void *, int)) \
    X(CmXImage *, XCreateImage, (void *, void *, unsigned, int, int, char *, unsigned, unsigned, int, int)) \
    X(int, XPutImage, (void *, CmXid, void *, CmXImage *, int, int, int, int, unsigned, unsigned)) X(void *, XSetErrorHandler, (int (*)(void *, void *))) \
    X(int, XUngrabPointer, (void *, unsigned long)) X(int, XDisplayWidth, (void *, int)) X(int, XDisplayHeight, (void *, int))
#define CM_GLX(X) \
    X(CmXVisual *, glXChooseVisual, (void *, int, int *)) X(void *, glXCreateContext, (void *, CmXVisual *, void *, int)) X(void, glXDestroyContext, (void *, void *)) \
    X(int, glXMakeCurrent, (void *, CmXid, void *)) X(void, glXSwapBuffers, (void *, CmXid)) X(CmCodeAt, glXGetProcAddressARB, (const unsigned char *))
#define CM_X_FIELD(ret, name, args) ret (*name) args;
static struct { CM_X11(CM_X_FIELD) CM_GLX(CM_X_FIELD) void *(*XCreateIC)(void *, ...); } cm_x;
static void *cm_display, *cm_xim;
static int cm_screen, cm_wake_pipe[2] = { -1, -1 };
static bool cm_has_glx;
static CmXMonitor *(*cm_x_monitors)(void *, CmXid, int, int *); /* of Xrandr, if it is there */
static CmWindow *cm_windows[64];
static char *cm_copied; /* what this program gave to the clipboard */
static CmXid cm_hidden_cursor;

enum {
    CM_A_PROTOCOLS, CM_A_DELETE, CM_A_PING, CM_A_NAME, CM_A_UTF8, CM_A_CLIPBOARD, CM_A_TARGETS, CM_A_CM, CM_A_INCR, CM_A_STATE, CM_A_FULL, CM_A_HIGH, CM_A_WIDE,
    CM_A_ACTIVE, CM_A_DND, CM_A_POSITION, CM_A_STATUS, CM_A_DROP, CM_A_FINISHED, CM_A_DND_TEXT, CM_A_COPY, CM_A_URIS, CM_A_THEME,
    CM_A_HIDDEN, CM_A_MOVE, CM_A_ICON, CM_A_FRAME, CM_A_COUNT
};
static CmXid cm_atoms[CM_A_COUNT];
static const char *const cm_atom_names[CM_A_COUNT] = {
    "WM_PROTOCOLS", "WM_DELETE_WINDOW", "_NET_WM_PING", "_NET_WM_NAME", "UTF8_STRING", "CLIPBOARD", "TARGETS", "CM_SELECTION", "INCR", "_NET_WM_STATE", "_NET_WM_STATE_FULLSCREEN",
    "_NET_WM_STATE_MAXIMIZED_VERT", "_NET_WM_STATE_MAXIMIZED_HORZ", "_NET_ACTIVE_WINDOW", "XdndAware", "XdndPosition", "XdndStatus", "XdndDrop", "XdndFinished",
    "XdndSelection", "XdndActionCopy", "text/uri-list", "_GTK_THEME_VARIANT",
    "_NET_WM_STATE_HIDDEN", "_NET_WM_MOVERESIZE", "_NET_WM_ICON", "_MOTIF_WM_HINTS"
};

/* Windows of other programs go away at any time, and Xlib would end this one for it. */
static int cm_x_error(void *display, void *error) { (void)display; (void)error; return 0; }

static CmCodeAt cm_code_at(void *library, const char *name) {
    void *p = library ? dlsym(library, name) : NULL;
    CmCodeAt f;
    memcpy(&f, &p, sizeof p);
    return f;
}
static CmCodeAt cm_gl_linux(const char *name) { return cm_x.glXGetProcAddressARB((const unsigned char *)name); }

static bool cm_x_found(void) {
    static int found = -1;
    if (found >= 0) return found;
    found = 0;
    void *lib = dlopen("libX11.so.6", RTLD_NOW | RTLD_GLOBAL);
    if (!lib) return false;
    bool all = true;
    CmCodeAt f;
#define CM_X_LOAD(ret, name, args) f = cm_code_at(lib, #name); memcpy(&cm_x.name, &f, sizeof f); all = all && f;
    CM_X11(CM_X_LOAD)
    f = cm_code_at(lib, "XCreateIC");
    memcpy(&cm_x.XCreateIC, &f, sizeof f);
    if (!all || !f || !(cm_display = cm_x.XOpenDisplay(NULL))) return false;
    lib = dlopen("libGL.so.1", RTLD_NOW | RTLD_GLOBAL);
    CM_GLX(CM_X_LOAD)
    cm_has_glx = all;
    f = cm_code_at(dlopen("libXrandr.so.2", RTLD_NOW), "XRRGetMonitors");
    memcpy(&cm_x_monitors, &f, sizeof f);
    cm_screen = cm_x.XDefaultScreen(cm_display);
    cm_x.XSetErrorHandler(cm_x_error);
    cm_x.XkbSetDetectableAutoRepeat(cm_display, 1, NULL);
    for (int i = 0; i < CM_A_COUNT; i++) cm_atoms[i] = cm_x.XInternAtom(cm_display, cm_atom_names[i], 0);
    /* Only what a character is changes; numbers keep their form. */
    setlocale(LC_CTYPE, "");
    cm_x.XSetLocaleModifiers("");
    cm_xim = cm_x.XOpenIM(cm_display, NULL, NULL, NULL);
    if (pipe(cm_wake_pipe) == 0) {
        for (int i = 0; i < 2; i++) {
            fcntl(cm_wake_pipe[i], F_SETFL, O_NONBLOCK);
            fcntl(cm_wake_pipe[i], F_SETFD, FD_CLOEXEC);
        }
    }
    static const char none[1] = { 0 };
    CmXColor black;
    memset(&black, 0, sizeof black);
    CmXid dot = cm_x.XCreateBitmapFromData(cm_display, cm_x.XRootWindow(cm_display, cm_screen), none, 1, 1);
    cm_hidden_cursor = cm_x.XCreatePixmapCursor(cm_display, dot, dot, &black, &black, 0, 0);
    return found = 1;
}

static float cm_x_scale(void) {
    const char *all = cm_x.XResourceManagerString(cm_display), *at = all ? strstr(all, "Xft.dpi:") : NULL;
    int dpi = at ? atoi(at + 8) : 96;
    return dpi >= 48 && dpi <= 960 ? (float)dpi / 96.0f : 1.0f;
}

static void cm_window_current(CmWindow *w) { cm_x.glXMakeCurrent(cm_display, w->id, w->context); }
static void cm_window_swap(CmWindow *w) { cm_x.glXSwapBuffers(cm_display, w->id); }
static bool cm_window_blit(CmWindow *w, const uint32_t *pixels, int32_t width, int32_t height) {
    uint32_t *all = cm_alloc((size_t)w->width * (size_t)w->height * 4);
    for (int32_t y = 0; y < w->height; y++) {
        const uint32_t *row = pixels + (int64_t)y * height / w->height * width;
        for (int32_t x = 0; x < w->width; x++) {
            uint32_t c = row[(int64_t)x * width / w->width];
            all[(int64_t)y * w->width + x] = (c & 0xFF00FF00u) | (c & 255) << 16 | (c >> 16 & 255);
        }
    }
    CmXImage *image = cm_x.XCreateImage(cm_display, cm_x.XDefaultVisual(cm_display, cm_screen), (unsigned)cm_x.XDefaultDepth(cm_display, cm_screen), 2, 0, (char *)all,
        (unsigned)w->width, (unsigned)w->height, 32, 0);
    if (image) {
        cm_x.XPutImage(cm_display, w->id, cm_x.XDefaultGC(cm_display, cm_screen), image, 0, 0, 0, 0, (unsigned)w->width, (unsigned)w->height);
        image->data = NULL;
        cm_x.XFree(image);
        cm_x.XFlush(cm_display);
    }
    cm_free(all);
    return image != NULL;
}

void cm_window_title(int64_t window, const char *title) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    cm_reader_title(w, title);
    cm_x.XStoreName(cm_display, w->id, title);
    cm_x.XChangeProperty(cm_display, w->id, cm_atoms[CM_A_NAME], cm_atoms[CM_A_UTF8], 8, 0, (const unsigned char *)title, (int)strlen(title));
}

/* The size of the screen that the middle of a window is on, or of the first one. All screens together are one for X11. */
static void cm_window_screen(CmWindow *w, int32_t *size) {
    CmXid root = cm_x.XRootWindow(cm_display, cm_screen), child;
    size[0] = cm_x.XDisplayWidth(cm_display, cm_screen);
    size[1] = cm_x.XDisplayHeight(cm_display, cm_screen);
    int count = 0, x = 0, y = 0;
    CmXMonitor *all = cm_x_monitors ? cm_x_monitors(cm_display, root, 1, &count) : NULL;
    if (w) cm_x.XTranslateCoordinates(cm_display, w->id, root, w->width / 2, w->height / 2, &x, &y, &child);
    for (int i = 0, best = 0; i < count; i++) {
        bool in = w && x >= all[i].x && y >= all[i].y && x < all[i].x + all[i].w && y < all[i].y + all[i].h;
        int fits = in ? 3 : all[i].primary ? 2 : 1;
        if (fits <= best) continue;
        best = fits;
        size[0] = all[i].w;
        size[1] = all[i].h;
    }
    if (all) cm_x.XFree(all);
}

static int32_t cm_window_look(CmWindow *w) { return w->look; }

/* What the window manager says about it. */
static void cm_x_look(CmWindow *w) {
    CmXid type = 0;
    int format = 0;
    unsigned long count = 0, more = 0;
    unsigned char *data = NULL;
    int32_t look = 0;
    cm_x.XGetWindowProperty(cm_display, w->id, cm_atoms[CM_A_STATE], 0, 64, 0, 4, &type, &format, &count, &more, &data);
    for (unsigned long i = 0; data && format == 32 && i < count; i++) {
        CmXid a;
        memcpy(&a, data + i * sizeof a, sizeof a);
        look |= a == cm_atoms[CM_A_HIGH] ? 1 : a == cm_atoms[CM_A_WIDE] ? 8 : a == cm_atoms[CM_A_HIDDEN] ? 2 : a == cm_atoms[CM_A_FULL] ? 4 : 0;
    }
    if (data) cm_x.XFree(data);
    look = (look & 6) | ((look & 9) == 9);
    if (look == w->look) return;
    w->look = look;
    cm_event(w, (CmWinEvent){ .kind = CM_EV_SIZE, .a = w->width, .b = w->height });
}

int64_t cm_window_open(const char *title, int32_t width, int32_t height, bool shown, bool software, bool frame, const char *name) {
    if (!cm_x_found()) return 0;
    int at = 0;
    while (at < 64 && cm_windows[at]) at++;
    if (at == 64) return 0;
    CmWindow *w = cm_alloc(sizeof *w);
    memset(w, 0, sizeof *w);
    w->scale = cm_x_scale();
    w->width = (int32_t)((float)width * w->scale);
    w->height = (int32_t)((float)height * w->scale);
    w->frameless = !frame;
    int32_t screen[2];
    cm_window_screen(NULL, screen);
    if (w->width > screen[0]) w->width = screen[0];
    if (w->height > screen[1]) w->height = screen[1];
    int want[] = { 4, 5, 8, 8, 9, 8, 10, 8, 0 }; /* colors, two pictures, 8 bits each */
    CmXVisual *visual = cm_has_glx && !software ? cm_x.glXChooseVisual(cm_display, cm_screen, want) : NULL;
    void *look = visual ? visual->visual : cm_x.XDefaultVisual(cm_display, cm_screen);
    CmXid root = cm_x.XRootWindow(cm_display, cm_screen);
    CmXLook how;
    memset(&how, 0, sizeof how);
    how.colormap = cm_x.XCreateColormap(cm_display, root, look, 0);
    how.events = 1 | 2 | 4 | 8 | 1 << 4 | 1 << 5 | 1 << 6 | 1 << 15 | 1 << 17 | 1 << 21 | 1 << 22;
    w->id = cm_x.XCreateWindow(cm_display, root, 0, 0, (unsigned)w->width, (unsigned)w->height, 0,
        visual ? visual->depth : cm_x.XDefaultDepth(cm_display, cm_screen), 1, look, 1 << 3 | 1 << 11 | 1 << 13, &how);
    w->open = true;
    cm_windows[at] = w;
    cm_x.XSetWMProtocols(cm_display, w->id, &cm_atoms[CM_A_DELETE], 2);
    CmXid version = 5;
    cm_x.XChangeProperty(cm_display, w->id, cm_atoms[CM_A_DND], 4, 32, 0, (const unsigned char *)&version, 1);
    cm_window_title((int64_t)(intptr_t)w, title);
    if (!frame) {
        const long hints[5] = { 2, 0, 0, 0, 0 };
        cm_x.XChangeProperty(cm_display, w->id, cm_atoms[CM_A_FRAME], cm_atoms[CM_A_FRAME], 32, 0, (const unsigned char *)hints, 5);
    }
    /* Desktops look for a file `NAME.desktop`, which has the icon. */
    char names[2 * 256], path[4096];
    if (!name[0]) {
        long n = (long)readlink("/proc/self/exe", path, sizeof path - 1);
        path[n > 0 ? n : 0] = 0;
        name = strrchr(path, '/') ? strrchr(path, '/') + 1 : path;
    }
    int n = snprintf(names, 256, "%s", name);
    n = n > 255 ? 255 : n;
    memcpy(names + n + 1, names, (size_t)n + 1);
    cm_x.XChangeProperty(cm_display, w->id, 67, 31, 8, 0, (const unsigned char *)names, 2 * n + 2);
    if (cm_xim) w->input = cm_x.XCreateIC(cm_xim, "inputStyle", (long)(8 | 0x400), "clientWindow", w->id, "focusWindow", w->id, (char *)NULL);
    if (visual) {
        w->context = cm_x.glXCreateContext(cm_display, visual, NULL, 1);
        if (w->context) {
            cm_window_current(w);
            w->gl = cm_gl_find(cm_gl_linux) && cm_gl_start(w);
            void (*interval)(void *, CmXid, int);
            CmCodeAt f = cm_gl_linux("glXSwapIntervalEXT");
            memcpy(&interval, &f, sizeof f);
            if (f && w->gl) interval(cm_display, w->id, 1);
        }
        cm_x.XFree(visual);
    }
    if (shown) cm_x.XMapRaised(cm_display, w->id);
    w->mapped = shown;
    cm_x.XFlush(cm_display);
    cm_event(w, (CmWinEvent){ .kind = CM_EV_SIZE, .a = w->width, .b = w->height });
    return (int64_t)(intptr_t)w;
}

void cm_window_close(int64_t window) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    for (int i = 0; i < 64; i++) if (cm_windows[i] == w) cm_windows[i] = NULL;
    if (w->context) {
        cm_x.glXMakeCurrent(cm_display, 0, NULL);
        cm_x.glXDestroyContext(cm_display, w->context);
    }
    if (w->input) cm_x.XDestroyIC(w->input);
    if (w->cursor) cm_x.XFreeCursor(cm_display, w->cursor);
    cm_x.XDestroyWindow(cm_display, w->id);
    cm_x.XSync(cm_display, 0);
    cm_window_release(w);
}

static int32_t cm_key_of(unsigned long sym) {
    if (sym >= 'a' && sym <= 'z') return (int32_t)sym - 32;
    if (sym >= 32 && sym < 127) return (int32_t)sym;
    if (sym >= 0xFFBE && sym <= 0xFFD5) return CM_KEY_F1 + (int32_t)(sym - 0xFFBE);
    if (sym >= 0xFFB0 && sym <= 0xFFB9) return '0' + (int32_t)(sym - 0xFFB0);
    switch (sym) {
    case 0xFF1B: return CM_KEY_ESCAPE; case 0xFF0D: case 0xFF8D: return CM_KEY_ENTER; case 0xFF09: case 0xFE20: return CM_KEY_TAB; case 0xFF08: return CM_KEY_BACKSPACE;
    case 0xFFFF: case 0xFF9F: return CM_KEY_DELETE; case 0xFF63: case 0xFF9E: return CM_KEY_INSERT; case 0xFF51: case 0xFF96: return CM_KEY_LEFT; case 0xFF53: case 0xFF98: return CM_KEY_RIGHT;
    case 0xFF52: case 0xFF97: return CM_KEY_UP; case 0xFF54: case 0xFF99: return CM_KEY_DOWN; case 0xFF50: case 0xFF95: return CM_KEY_HOME; case 0xFF57: case 0xFF9C: return CM_KEY_END;
    case 0xFF55: case 0xFF9A: return CM_KEY_PAGE_UP; case 0xFF56: case 0xFF9B: return CM_KEY_PAGE_DOWN; case 0xFFE1: case 0xFFE2: return CM_KEY_SHIFT;
    case 0xFFE3: case 0xFFE4: return CM_KEY_CTRL; case 0xFFE9: case 0xFFEA: return CM_KEY_ALT; case 0xFFEB: case 0xFFEC: return CM_KEY_SUPER; case 0xFF67: return CM_KEY_MENU;
    case 0xFFAB: return '+'; case 0xFFAD: return '-'; case 0xFFAA: return '*'; case 0xFFAF: return '/'; case 0xFFAE: return '.';
    }
    return 0;
}

static void cm_x_message(CmXid to, CmXid kind, long a, long b, long c, long d, long e, bool root) {
    CmXEvent m;
    memset(&m, 0, sizeof m);
    m.message = (CmXMessage){ .type = 33, .display = cm_display, .window = to, .kind = kind, .format = 32, .data = { a, b, c, d, e } };
    if (root) cm_x.XSendEvent(cm_display, cm_x.XRootWindow(cm_display, cm_screen), 0, 1 << 19 | 1 << 20, &m);
    else cm_x.XSendEvent(cm_display, to, 0, 0, &m);
}

/* What is in the property that a selection was put into, and whether it comes in parts. */
static char *cm_x_property(CmXid window, bool *parts, size_t *size) {
    CmXid type = 0;
    int format = 0;
    unsigned long count = 0, more = 0;
    unsigned char *data = NULL;
    cm_x.XGetWindowProperty(cm_display, window, cm_atoms[CM_A_CM], 0, 0x1FFFFFFF, 1, 0, &type, &format, &count, &more, &data);
    *parts = type == cm_atoms[CM_A_INCR];
    *size = format == 8 ? count : 0;
    char *copy = cm_alloc(*size + 1);
    if (data && *size) memcpy(copy, data, *size);
    copy[*size] = 0;
    if (data) cm_x.XFree(data);
    return copy;
}

static bool cm_x_await(CmXid window, int type, CmXEvent *e) {
    for (int i = 0; i < 400; i++) {
        if (cm_x.XCheckTypedWindowEvent(cm_display, window, type, e)) return true;
        struct pollfd p = { cm_x.XConnectionNumber(cm_display), POLLIN, 0 };
        poll(&p, 1, 5);
    }
    return false;
}

/* The text of a selection, or NULL. */
static char *cm_x_selection(CmWindow *w, CmXid selection, CmXid target, unsigned long time) {
    CmXEvent e;
    cm_x.XDeleteProperty(cm_display, w->id, cm_atoms[CM_A_CM]);
    cm_x.XConvertSelection(cm_display, selection, target, cm_atoms[CM_A_CM], w->id, time);
    if (!cm_x_await(w->id, 31, &e) || e.answer.property == 0) return NULL;
    while (cm_x.XCheckTypedWindowEvent(cm_display, w->id, 28, &e)) {}
    bool parts;
    size_t size, total = 0;
    char *text = cm_x_property(w->id, &parts, &size);
    cm_x_look(w); /* what it says could be among the events that are gone now */
    if (!parts) return text;
    text[0] = 0;
    for (;;) {
        do { if (!cm_x_await(w->id, 28, &e)) return text; } while (e.property.atom != cm_atoms[CM_A_CM] || e.property.state != 0);
        bool ignored;
        char *next = cm_x_property(w->id, &ignored, &size);
        if (size == 0) { cm_free(next); return text; }
        char *both = cm_alloc(total + size + 1);
        memcpy(both, text, total);
        memcpy(both + total, next, size + 1);
        total += size;
        cm_free(text);
        cm_free(next);
        text = both;
    }
}

static int cm_hex(char c) { return c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : c >= 'A' && c <= 'F' ? c - 'A' + 10 : -1; }
/* Each `file://` line is the address of a file. */
static void cm_x_dropped(CmWindow *w, char *uris) {
    char *rest = NULL;
    for (char *line = strtok_r(uris, "\r\n", &rest); line; line = strtok_r(NULL, "\r\n", &rest)) {
        if (strncmp(line, "file://", 7) != 0) continue;
        char *from = strchr(line + 7, '/'), *to = line;
        if (!from) continue;
        while (*from) {
            if (*from == '%' && cm_hex(from[1]) >= 0 && cm_hex(from[2]) >= 0) { *to++ = (char)(cm_hex(from[1]) << 4 | cm_hex(from[2])); from += 3; }
            else *to++ = *from++;
        }
        cm_window_texted(w, CM_EV_DROP, cm_str_lossy(line, (size_t)(to - line)), (float)w->drop_x, (float)w->drop_y);
    }
}

static void cm_x_give(CmXAsk *a) {
    CmXEvent e;
    memset(&e, 0, sizeof e);
    e.answer = (CmXAnswer){ .type = 31, .display = cm_display, .window = a->window, .selection = a->selection, .target = a->target, .property = 0, .time = a->time };
    CmXid property = a->property ? a->property : a->target;
    if (cm_copied && a->target == cm_atoms[CM_A_TARGETS]) {
        CmXid all[2] = { cm_atoms[CM_A_TARGETS], cm_atoms[CM_A_UTF8] };
        cm_x.XChangeProperty(cm_display, a->window, property, 4, 32, 0, (const unsigned char *)all, 2);
        e.answer.property = property;
    } else if (cm_copied && (a->target == cm_atoms[CM_A_UTF8] || a->target == 31)) {
        cm_x.XChangeProperty(cm_display, a->window, property, a->target, 8, 0, (const unsigned char *)cm_copied, (int)strlen(cm_copied));
        e.answer.property = property;
    }
    cm_x.XSendEvent(cm_display, a->window, 0, 0, &e);
}

static void cm_x_key(CmWindow *w, CmXInput *in, int32_t keys) {
    bool down = in->type == 2, again = w->down[in->code >> 3 & 31] >> (in->code & 7) & 1;
    int32_t key = cm_key_of(cm_x.XLookupKeysym(in, 0));
    /* The keys of the digit block write digits only with Num Lock. */
    if (in->state & 16) {
        unsigned long other = cm_x.XLookupKeysym(in, 1);
        if (other >= 0xFFAA && other <= 0xFFB9) key = cm_key_of(other);
    }
    if (down) w->down[in->code >> 3 & 31] |= (uint8_t)(1 << (in->code & 7));
    else w->down[in->code >> 3 & 31] &= (uint8_t)~(1 << (in->code & 7));
    if (key) cm_event(w, (CmWinEvent){ .kind = CM_EV_KEY, .a = key, .b = down ? (again ? 2 : 1) : 0, .keys = keys });
    /* With Alt a letter is an order. The other Alt, which writes more letters, is not this bit. */
    if (!down || in->state & 8) return;
    char text[256];
    int status = 0;
    unsigned long sym;
    int n = w->input ? cm_x.Xutf8LookupString(w->input, in, text, sizeof text, &sym, &status) : cm_x.XLookupString(in, text, sizeof text, &sym, NULL);
    if (n > (int)sizeof text) return;
    for (int i = 0; i < n;) {
        uint32_t c = (uint8_t)text[i++];
        int more = !w->input || c < 0xC0 ? 0 : c < 0xE0 ? 1 : c < 0xF0 ? 2 : 3;
        if (more) c &= 0x3Fu >> more;
        for (; more > 0 && i < n; more--) c = c << 6 | ((uint8_t)text[i++] & 63u);
        if (c >= 32 && c != 127) cm_event(w, (CmWinEvent){ .kind = CM_EV_TEXT, .a = (int32_t)c, .keys = keys });
    }
}

static void cm_x_cursor(CmWindow *w) {
    static const uint8_t of[] = { 68, 152, 60, 108, 116, 14, 12, 52, 0, 150 };
    int32_t e = w->edge, which = !e ? w->shape : e < 3 ? 3 : e == 4 || e == 8 ? 4 : e == 5 || e == 10 ? 5 : 6;
    CmXid c = which < 10 ? cm_x.XCreateFontCursor(cm_display, of[which]) : 0;
    cm_x.XDefineCursor(cm_display, w->id, c ? c : cm_hidden_cursor);
    if (w->cursor) cm_x.XFreeCursor(cm_display, w->cursor);
    w->cursor = c;
    cm_x.XFlush(cm_display);
}

/* From now on the window manager follows the pointer, until the button is up. */
static void cm_x_follow(CmWindow *w, long how) {
    cm_x.XUngrabPointer(cm_display, 0);
    cm_x_message(w->id, cm_atoms[CM_A_MOVE], w->at[0], w->at[1], how, 1, 1, true);
    cm_x.XFlush(cm_display);
    w->buttons = 0;
}

static void cm_x_event(CmXEvent *e) {
    CmWindow *w = NULL;
    if (e->type == 30) { cm_x_give(&e->ask); return; }
    for (int i = 0; i < 64; i++) if (cm_windows[i] && cm_windows[i]->id == e->in.window) w = cm_windows[i];
    if (!w) return;
    int32_t keys = (int32_t)((e->in.state & 1) | (e->in.state >> 2 & 1) << 1 | (e->in.state >> 3 & 1) << 2 | (e->in.state >> 6 & 1) << 3);
    float x = (float)e->in.x, y = (float)e->in.y;
    if (e->type == 4) { w->at[0] = e->in.rx; w->at[1] = e->in.ry; }
    switch (e->type) {
    case 2: case 3: cm_x_key(w, &e->in, keys); break;
    case 4: case 5: {
        unsigned b = e->in.code;
        if (b >= 4 && b <= 7) {
            if (e->type == 4) cm_event(w, (CmWinEvent){ .kind = CM_EV_WHEEL, .keys = keys, .x = b == 6 ? -1.0f : b == 7 ? 1.0f : 0, .y = b == 4 ? 1.0f : b == 5 ? -1.0f : 0 });
            break;
        }
        int32_t button = b == 1 ? 0 : b == 3 ? 1 : b == 2 ? 2 : (int32_t)b - 5, edge = w->buttons ? 0 : cm_window_edge(w, x, y);
        if (e->type == 4 && button == 0 && edge) {
            static const uint8_t how[] = { 0, 7, 3, 0, 1, 0, 2, 0, 5, 6, 4 };
            cm_x_follow(w, how[edge]);
            break;
        }
        if (button > 4) break;
        w->buttons = e->type == 4 ? w->buttons | 1 << button : w->buttons & ~(1 << button);
        cm_event(w, (CmWinEvent){ .kind = CM_EV_BUTTON, .a = button, .b = e->type == 4, .keys = keys, .x = x, .y = y });
        break;
    }
    case 6: {
        /* At the edge of a window without a frame, the pointer is on the edge and not on what the program shows. */
        int32_t edge = w->buttons ? 0 : cm_window_edge(w, x, y);
        if (edge != w->edge) {
            if (!w->edge) cm_event(w, (CmWinEvent){ .kind = CM_EV_LEAVE });
            w->edge = edge;
            cm_x_cursor(w);
        }
        if (!edge) cm_event(w, (CmWinEvent){ .kind = CM_EV_MOVE, .keys = keys, .x = x, .y = y });
        break;
    }
    case 8: cm_event(w, (CmWinEvent){ .kind = CM_EV_LEAVE }); break;
    case 9: case 10:
        if (w->input) (e->type == 9 ? cm_x.XSetICFocus : cm_x.XUnsetICFocus)(w->input);
        memset(w->down, 0, sizeof w->down);
        cm_event(w, (CmWinEvent){ .kind = CM_EV_FOCUS, .a = e->type == 9 });
        break;
    case 12: cm_event(w, (CmWinEvent){ .kind = CM_EV_SIZE, .a = w->width, .b = w->height }); break;
    case 22:
        if (e->size.w != w->width || e->size.h != w->height) {
            w->width = e->size.w;
            w->height = e->size.h;
            cm_event(w, (CmWinEvent){ .kind = CM_EV_SIZE, .a = w->width, .b = w->height });
        }
        break;
    case 28: if (e->property.atom == cm_atoms[CM_A_STATE]) cm_x_look(w); break;
    case 33: {
        CmXMessage *m = &e->message;
        if (m->kind == cm_atoms[CM_A_PROTOCOLS]) {
            if ((CmXid)m->data[0] == cm_atoms[CM_A_DELETE]) cm_event(w, (CmWinEvent){ .kind = CM_EV_CLOSE });
            else if ((CmXid)m->data[0] == cm_atoms[CM_A_PING]) {
                m->window = cm_x.XRootWindow(cm_display, cm_screen);
                cm_x.XSendEvent(cm_display, m->window, 0, 1 << 19 | 1 << 20, e);
            }
        } else if (m->kind == cm_atoms[CM_A_POSITION]) {
            CmXid child;
            cm_x.XTranslateCoordinates(cm_display, cm_x.XRootWindow(cm_display, cm_screen), w->id, (int)(m->data[2] >> 16 & 0xFFFF), (int)(m->data[2] & 0xFFFF), &w->drop_x, &w->drop_y, &child);
            cm_x_message((CmXid)m->data[0], cm_atoms[CM_A_STATUS], (long)w->id, 1, 0, 0, (long)cm_atoms[CM_A_COPY], false);
        } else if (m->kind == cm_atoms[CM_A_DROP]) {
            CmXid from = (CmXid)m->data[0];
            char *uris = cm_x_selection(w, cm_atoms[CM_A_DND_TEXT], cm_atoms[CM_A_URIS], (unsigned long)m->data[2]);
            if (uris) { cm_x_dropped(w, uris); cm_free(uris); }
            cm_x_message(from, cm_atoms[CM_A_FINISHED], (long)w->id, uris != NULL, (long)cm_atoms[CM_A_COPY], 0, 0, false);
        }
        break;
    }
    }
}

static int64_t cm_milliseconds(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (int64_t)t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

/* For programs that read the screen: see `window_reader_linux.h`. */
static bool cm_bus_serve(void);
static int cm_bus_polls(struct pollfd *p);

/* Reads what happened. Waits that many milliseconds for something if there is nothing, or forever below 0. */
void cm_window_wait(int64_t window, int32_t ms) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    int64_t end = ms >= 0 ? cm_milliseconds() + ms : 0;
    while (true) {
        struct pollfd p[4] = { { cm_x.XConnectionNumber(cm_display), POLLIN, 0 }, { cm_wake_pipe[0], POLLIN, 0 } };
        /* What a program that reads the screen asks is answered here, without a new picture for each question. */
        bool asked = cm_bus_serve();
        int count = 2 + cm_bus_polls(p + 2);
        if (w->count != 0 || cm_x.XPending(cm_display) != 0) break;
        int64_t left = ms >= 0 ? end - cm_milliseconds() : 0;
        if (ms >= 0 && left <= 0 && (!asked || left < -8)) break;
        /* Another question often follows the answer at once. */
        int ready = poll(p, (nfds_t)count, ms < 0 ? -1 : left > 0 ? (int)left : 2);
        if (ready == 0 && ms >= 0 && left <= 0) break;
        if (ready < 0 || p[0].revents || p[1].revents) break;
    }
    char used[64];
    while (read(cm_wake_pipe[0], used, sizeof used) > 0) {}
    while (cm_x.XPending(cm_display) > 0) {
        CmXEvent e;
        cm_x.XNextEvent(cm_display, &e);
        if (!cm_x.XFilterEvent(&e, 0)) cm_x_event(&e);
    }
    cm_x.XFlush(cm_display);
}

/* Ends a wait, from any thread. */
void cm_window_wake(void) { if (cm_wake_pipe[1] >= 0 && write(cm_wake_pipe[1], "", 1) < 0) {} }

void cm_window_cursor(int64_t window, int32_t which) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    if (which == w->shape || which < 0 || which > 10) return;
    w->shape = which;
    if (!w->edge) cm_x_cursor(w);
}

void cm_window_move(int64_t window) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    if (!(w->buttons & 1)) return;
    cm_x_follow(w, 8);
    cm_event(w, (CmWinEvent){ .kind = CM_EV_BUTTON, .a = 0, .b = 0, .x = -1, .y = -1 });
}

void cm_window_smallest(int64_t window, int32_t width, int32_t height) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    long hints[18] = { 1 << 4 };
    hints[5] = (long)((float)width * w->scale);
    hints[6] = (long)((float)height * w->scale);
    cm_x.XChangeProperty(cm_display, w->id, 40, 41, 32, 0, (const unsigned char *)hints, 18);
}

/* In all sizes that desktops ask for, up to that of the picture. */
void cm_window_icon(int64_t window, int32_t width, int32_t height, const uint32_t *pixels) {
    static const int32_t sizes[] = { 16, 24, 32, 48, 64, 128 };
    int32_t own = width > height ? width : height, count = 0;
    long *all = cm_alloc((2 * 7 + 5 * 128 * 128) * sizeof *all);
    uint32_t *one = cm_alloc(128 * 128 * sizeof *one);
    for (int i = 0; i < 6; i++) {
        int32_t size = sizes[i];
        if (size > own) {
            if (i > 0 && sizes[i - 1] == own) break;
            size = own;
        }
        cm_icon(pixels, width, height, size, one);
        all[count++] = size;
        all[count++] = size;
        for (int32_t k = 0; k < size * size; k++) all[count++] = (long)one[k];
        if (size == own) break;
    }
    cm_x.XChangeProperty(cm_display, ((CmWindow *)(intptr_t)window)->id, cm_atoms[CM_A_ICON], 6, 32, 0, (const unsigned char *)all, count);
    cm_x.XFlush(cm_display);
    cm_free(all);
    cm_free(one);
}

void cm_window_state(int64_t window, int32_t what) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    /* One that was opened without being shown is shown now, at once as it is to be. */
    if (!w->mapped && (what == 1 || what == 3)) {
        CmXid as[2] = { cm_atoms[what == 1 ? CM_A_HIGH : CM_A_FULL], cm_atoms[CM_A_WIDE] };
        cm_x.XChangeProperty(cm_display, w->id, cm_atoms[CM_A_STATE], 4, 32, 0, (const unsigned char *)as, what == 1 ? 2 : 1);
    }
    if (what == 1 || what == 2 || what == 3 || what == 5) {
        cm_x.XMapRaised(cm_display, w->id);
        w->mapped = true;
    }
    if (what == 0) cm_x.XIconifyWindow(cm_display, w->id, cm_screen);
    if (what == 1 || what == 2) cm_x_message(w->id, cm_atoms[CM_A_STATE], what == 1, (long)cm_atoms[CM_A_HIGH], (long)cm_atoms[CM_A_WIDE], 1, 0, true);
    if (what == 3 || what == 4) cm_x_message(w->id, cm_atoms[CM_A_STATE], what == 3, (long)cm_atoms[CM_A_FULL], 0, 1, 0, true);
    if (what == 5 || what == 2) cm_x_message(w->id, cm_atoms[CM_A_ACTIVE], 1, 0, 0, 0, 0, true);
    if (what >= 6) {
        const char *name = what == 6 ? "dark" : "light";
        cm_x.XChangeProperty(cm_display, w->id, cm_atoms[CM_A_THEME], cm_atoms[CM_A_UTF8], 8, 0, (const unsigned char *)name, (int)strlen(name));
    }
    cm_x.XFlush(cm_display);
}

/* The input methods of X11 show what is being composed in a window of their own. */
void cm_window_compose_at(int64_t window, int32_t x, int32_t y) { (void)window; (void)x; (void)y; }

void cm_window_copy(int64_t window, const char *text) {
    if (cm_copied) cm_free(cm_copied);
    cm_copied = cm_alloc(strlen(text) + 1);
    strcpy(cm_copied, text);
    cm_x.XSetSelectionOwner(cm_display, cm_atoms[CM_A_CLIPBOARD], ((CmWindow *)(intptr_t)window)->id, 0);
    cm_x.XFlush(cm_display);
}

void cm_window_paste(int64_t window) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    if (w->text) cm_free(w->text);
    w->text = NULL;
    CmXid owner = cm_x.XGetSelectionOwner(cm_display, cm_atoms[CM_A_CLIPBOARD]);
    bool ours = false;
    for (int i = 0; i < 64; i++) ours = ours || (owner && cm_windows[i] && cm_windows[i]->id == owner);
    if (ours && cm_copied) {
        w->text = cm_alloc(strlen(cm_copied) + 1);
        strcpy(w->text, cm_copied);
    } else if (owner) {
        w->text = cm_x_selection(w, cm_atoms[CM_A_CLIPBOARD], cm_atoms[CM_A_UTF8], 0);
    }
}
#endif
