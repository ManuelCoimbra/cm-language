/* The part of `window.h` for macOS: Cocoa, through the functions of Objective-C. */
#ifdef __APPLE__
#include <dlfcn.h>
typedef struct { double x, y; } CmPt;
typedef struct { double x, y, w, h; } CmBox;
typedef struct { double w, h; } CmSpan;
typedef struct { unsigned long at, len; } CmRange;
typedef void *CmId;
static struct {
    CmId (*cls)(const char *);
    CmId (*sel)(const char *);
    CmId (*pair)(CmId, const char *, size_t);
    void (*join)(CmId);
    signed char (*method)(CmId, CmId, CmCodeAt, const char *);
    CmCodeAt send, send_box;
} cm_oc;
static CmId cm_app, cm_view_class, cm_frameless_class;
static CmWindow *cm_windows[64];
static void *cm_gl_library;
void cm_window_close(int64_t window);

static CmCodeAt cm_code_at(void *library, const char *name) {
    void *p = library ? dlsym(library, name) : NULL;
    CmCodeAt f;
    memcpy(&f, &p, sizeof p);
    return f;
}
static CmCodeAt cm_gl_mac(const char *name) { return cm_code_at(cm_gl_library, name); }

/* A message to an object, with the types of the result and of the arguments after the first two. */
#define CM_SEND(ret, types, to, name, ...) (((ret (*) types)cm_oc.send)((to), cm_oc.sel(name), __VA_ARGS__))
#define CM_SEND0(ret, to, name) (((ret (*)(CmId, CmId))cm_oc.send)((to), cm_oc.sel(name)))
#define CM_CLASS(name) cm_oc.cls(name)
static CmBox cm_send_box(CmId to, const char *name) { return ((CmBox (*)(CmId, CmId))cm_oc.send_box)(to, cm_oc.sel(name)); }
static void cm_send_id(CmId to, const char *name, CmId arg) { CM_SEND(void, (CmId, CmId, CmId), to, name, arg); }
static void cm_send_bool(CmId to, const char *name, signed char arg) { CM_SEND(void, (CmId, CmId, signed char), to, name, arg); }
static CmId cm_get_id(CmId to, const char *name, CmId arg) { return CM_SEND(CmId, (CmId, CmId, CmId), to, name, arg); }
static CmId cm_ns(const char *text) { return CM_SEND(CmId, (CmId, CmId, const char *), CM_CLASS("NSString"), "stringWithUTF8String:", text); }
static CmId cm_pool(void) { return CM_SEND0(CmId, CM_CLASS("NSAutoreleasePool"), "new"); }
static void cm_drain(CmId pool) { CM_SEND0(void, pool, "drain"); }

static CmWindow *cm_of_view(CmId view) {
    for (int i = 0; i < 64; i++) if (cm_windows[i] && cm_windows[i]->view == view) return cm_windows[i];
    return NULL;
}

static void cm_mac_size(CmWindow *w) {
    CmBox b = cm_send_box(w->view, "bounds");
    double scale = CM_SEND0(double, w->window, "backingScaleFactor");
    w->scale = (float)scale;
    w->width = (int32_t)(b.w * scale);
    w->height = (int32_t)(b.h * scale);
    if (w->context) CM_SEND0(void, w->context, "update");
    cm_event(w, (CmWinEvent){ .kind = CM_EV_SIZE, .a = w->width, .b = w->height });
}

static void cm_mac_style(CmWindow *w, unsigned long style) {
    CM_SEND(void, (CmId, CmId, unsigned long), w->window, "setStyleMask:", style);
    cm_send_id(w->window, "makeFirstResponder:", w->view);
    cm_mac_size(w); /* the title bar comes or goes, and the window itself keeps its size */
}
static CmBox cm_mac_free_part(CmWindow *w) {
    CmId screen = w ? CM_SEND0(CmId, w->window, "screen") : NULL;
    if (!screen) screen = CM_SEND0(CmId, CM_CLASS("NSScreen"), "mainScreen");
    return screen ? cm_send_box(screen, "visibleFrame") : (CmBox){ 0, 0, 0, 0 };
}
/* `isZoomed` and `zoom:` do not work without a frame. */
static bool cm_mac_zoomed(CmWindow *w) {
    if (!w->frameless) return CM_SEND0(signed char, w->window, "isZoomed");
    CmBox a = cm_send_box(w->window, "frame"), b = cm_mac_free_part(w);
    double d[4] = { a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h };
    for (int i = 0; i < 4; i++) if (d[i] > 1 || d[i] < -1) return false;
    return true;
}
static void cm_mac_zoom(CmWindow *w, bool large) {
    if (!w->frameless) { cm_send_id(w->window, "zoom:", NULL); return; }
    CmBox to = cm_mac_free_part(w);
    if (large) {
        CmBox now = cm_send_box(w->window, "frame");
        memcpy(w->old, &now, sizeof now);
    } else {
        if (w->old[2] <= 0) return;
        memcpy(&to, w->old, sizeof to);
    }
    CM_SEND(void, (CmId, CmId, CmBox, signed char), w->window, "setFrame:display:", to, 1);
}
static bool cm_mac_full(CmWindow *w) { return CM_SEND0(unsigned long, w->window, "styleMask") >> 14 & 1; }

/* ---- what the view answers ---- */
static signed char cm_v_yes(CmId self, CmId s) { (void)self; (void)s; return 1; }
static signed char cm_v_close(CmId self, CmId s, CmId sender) {
    CmWindow *w = cm_of_view(self);
    (void)s; (void)sender;
    if (w) cm_event(w, (CmWinEvent){ .kind = CM_EV_CLOSE });
    return 0;
}
static void cm_v_sized(CmId self, CmId s, CmId note) { CmWindow *w = cm_of_view(self); (void)s; (void)note; if (w) cm_mac_size(w); }
static void cm_v_not_full(CmId self, CmId s, CmId note) { CmWindow *w = cm_of_view(self); (void)s; (void)note; if (w && w->frameless) cm_mac_style(w, 12ul); }
static void cm_v_key(CmId self, CmId s, CmId note) {
    CmWindow *w = cm_of_view(self);
    (void)s; (void)note;
    if (w) cm_event(w, (CmWinEvent){ .kind = CM_EV_FOCUS, .a = CM_SEND0(signed char, w->window, "isKeyWindow") != 0 });
}
static void cm_v_draw(CmId self, CmId s, CmBox box) {
    CmWindow *w = cm_of_view(self);
    (void)s; (void)box;
    if (w) cm_event(w, (CmWinEvent){ .kind = CM_EV_SIZE, .a = w->width, .b = w->height });
}
static const char *cm_mac_text(CmId text) {
    if (CM_SEND(signed char, (CmId, CmId, CmId), text, "isKindOfClass:", CM_CLASS("NSAttributedString"))) text = CM_SEND0(CmId, text, "string");
    const char *t = CM_SEND0(const char *, text, "UTF8String");
    return t ? t : "";
}
static void cm_mac_compose(CmWindow *w, const char *text) {
    if (!*text && !w->composing) return;
    w->composing = *text != 0;
    cm_window_texted(w, CM_EV_COMPOSE, cm_str_lossy(text, strlen(text)), 0, 0);
}
static void cm_v_insert(CmId self, CmId s, CmId text, CmRange range) {
    CmWindow *w = cm_of_view(self);
    (void)s; (void)range;
    if (!w) return;
    cm_mac_compose(w, "");
    for (const uint8_t *t = (const uint8_t *)cm_mac_text(text); *t;) {
        uint32_t c = *t++;
        int more = c < 0xC0 ? 0 : c < 0xE0 ? 1 : c < 0xF0 ? 2 : 3;
        if (more) c &= 0x3Fu >> more;
        while (more-- > 0 && *t) c = c << 6 | (*t++ & 63u);
        /* Arrows and the like have numbers of their own. */
        if (c >= 32 && c != 127 && !(c >= 0xF700 && c < 0xF900)) cm_event(w, (CmWinEvent){ .kind = CM_EV_TEXT, .a = (int32_t)c });
    }
}
static void cm_v_mark(CmId self, CmId s, CmId text, CmRange selected, CmRange range) {
    CmWindow *w = cm_of_view(self);
    (void)s; (void)selected; (void)range;
    if (w) cm_mac_compose(w, cm_mac_text(text));
}
static void cm_v_unmark(CmId self, CmId s) { CmWindow *w = cm_of_view(self); (void)s; if (w) cm_mac_compose(w, ""); }
static signed char cm_v_marked(CmId self, CmId s) { CmWindow *w = cm_of_view(self); (void)s; return w && w->composing; }
static CmRange cm_v_marked_range(CmId self, CmId s) { return cm_v_marked(self, s) ? (CmRange){ 0, 1 } : (CmRange){ 0x7FFFFFFFFFFFFFFFul, 0 }; }
static CmRange cm_v_selected(CmId self, CmId s) { (void)self; (void)s; return (CmRange){ 0, 0 }; }
static CmId cm_v_attributes(CmId self, CmId s) { (void)self; (void)s; return CM_SEND0(CmId, CM_CLASS("NSArray"), "array"); }
static CmId cm_v_part(CmId self, CmId s, CmRange r, CmRange *actual) { (void)self; (void)s; (void)r; (void)actual; return NULL; }
static unsigned long cm_v_index(CmId self, CmId s, CmPt at) { (void)self; (void)s; (void)at; return 0; }
static CmBox cm_v_place(CmId self, CmId s, CmRange r, CmRange *actual) {
    CmWindow *w = cm_of_view(self);
    (void)s; (void)r; (void)actual;
    if (!w) return (CmBox){ 0, 0, 0, 0 };
    CmBox frame = cm_send_box(w->window, "frame");
    return (CmBox){ frame.x + w->compose[0] / w->scale, frame.y + (w->height - w->compose[1]) / w->scale - 20, 1, 20 };
}
static void cm_v_command(CmId self, CmId s, CmId command) { (void)self; (void)s; (void)command; }
static unsigned long cm_v_drag(CmId self, CmId s, CmId info) { (void)self; (void)s; (void)info; return 1; }
static signed char cm_v_drop(CmId self, CmId s, CmId info) {
    CmWindow *w = cm_of_view(self);
    (void)s;
    if (!w) return 0;
    CmPt at = CM_SEND0(CmPt, info, "draggingLocation");
    CmId files = cm_get_id(CM_SEND0(CmId, info, "draggingPasteboard"), "propertyListForType:", cm_ns("NSFilenamesPboardType"));
    unsigned long n = files ? CM_SEND0(unsigned long, files, "count") : 0;
    for (unsigned long i = 0; i < n; i++) {
        const char *path = CM_SEND0(const char *, CM_SEND(CmId, (CmId, CmId, unsigned long), files, "objectAtIndex:", i), "UTF8String");
        cm_window_texted(w, CM_EV_DROP, cm_str_lossy(path, strlen(path)), (float)at.x * w->scale, (float)w->height - (float)at.y * w->scale);
    }
    return n > 0;
}

static bool cm_mac_found(void) {
    static int found = -1;
    if (found >= 0) return found;
    found = 0;
    void *objc = dlopen("/usr/lib/libobjc.A.dylib", RTLD_NOW);
    if (!objc || !dlopen("/System/Library/Frameworks/Cocoa.framework/Cocoa", RTLD_NOW)) return false;
    cm_gl_library = dlopen("/System/Library/Frameworks/OpenGL.framework/OpenGL", RTLD_NOW);
    CmCodeAt f[] = { cm_code_at(objc, "objc_getClass"), cm_code_at(objc, "sel_registerName"), cm_code_at(objc, "objc_allocateClassPair"), cm_code_at(objc, "objc_registerClassPair"),
        cm_code_at(objc, "class_addMethod"), cm_code_at(objc, "objc_msgSend") };
    for (int i = 0; i < 6; i++) if (!f[i]) return false;
    memcpy(&cm_oc.cls, &f[0], sizeof f[0]);
    memcpy(&cm_oc.sel, &f[1], sizeof f[0]);
    memcpy(&cm_oc.pair, &f[2], sizeof f[0]);
    memcpy(&cm_oc.join, &f[3], sizeof f[0]);
    memcpy(&cm_oc.method, &f[4], sizeof f[0]);
    cm_oc.send = f[5];
#ifdef __x86_64__
    cm_oc.send_box = cm_code_at(objc, "objc_msgSend_stret");
#else
    cm_oc.send_box = f[5];
#endif
    /* Without a screen, as over a network, making the application would end the program. */
    void *screen = dlopen("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics", RTLD_NOW);
    CmCodeAt session = cm_code_at(screen, "CGSessionCopyCurrentDictionary");
    if (session && !((void *(*)(void))session)()) return false;
    cm_app = CM_SEND0(CmId, CM_CLASS("NSApplication"), "sharedApplication");
    CM_SEND(signed char, (CmId, CmId, long), cm_app, "setActivationPolicy:", 0l);
    CM_SEND0(void, cm_app, "finishLaunching");
    CmId c = cm_oc.pair(CM_CLASS("NSView"), "CmView", 0);
#define CM_M(name, code, types) cm_oc.method(c, cm_oc.sel(name), (CmCodeAt)code, types);
#define CM_T_RANGE "{_NSRange=QQ}"
#define CM_T_BOX "{CGRect={CGPoint=dd}{CGSize=dd}}"
    CM_M("acceptsFirstResponder", cm_v_yes, "c@:")
    CM_M("isOpaque", cm_v_yes, "c@:")
    CM_M("windowShouldClose:", cm_v_close, "c@:@")
    CM_M("windowDidResize:", cm_v_sized, "v@:@")
    CM_M("windowDidChangeBackingProperties:", cm_v_sized, "v@:@")
    CM_M("windowDidExitFullScreen:", cm_v_not_full, "v@:@")
    CM_M("windowDidBecomeKey:", cm_v_key, "v@:@")
    CM_M("windowDidResignKey:", cm_v_key, "v@:@")
    CM_M("drawRect:", cm_v_draw, "v@:" CM_T_BOX)
    CM_M("insertText:replacementRange:", cm_v_insert, "v@:@" CM_T_RANGE)
    CM_M("setMarkedText:selectedRange:replacementRange:", cm_v_mark, "v@:@" CM_T_RANGE CM_T_RANGE)
    CM_M("unmarkText", cm_v_unmark, "v@:")
    CM_M("hasMarkedText", cm_v_marked, "c@:")
    CM_M("markedRange", cm_v_marked_range, CM_T_RANGE "@:")
    CM_M("selectedRange", cm_v_selected, CM_T_RANGE "@:")
    CM_M("validAttributesForMarkedText", cm_v_attributes, "@@:")
    CM_M("attributedSubstringForProposedRange:actualRange:", cm_v_part, "@@:" CM_T_RANGE "^" CM_T_RANGE)
    CM_M("characterIndexForPoint:", cm_v_index, "Q@:{CGPoint=dd}")
    CM_M("firstRectForCharacterRange:actualRange:", cm_v_place, CM_T_BOX "@:" CM_T_RANGE "^" CM_T_RANGE)
    CM_M("doCommandBySelector:", cm_v_command, "v@::")
    CM_M("draggingEntered:", cm_v_drag, "Q@:@")
    CM_M("draggingUpdated:", cm_v_drag, "Q@:@")
    CM_M("performDragOperation:", cm_v_drop, "c@:@")
    CmCodeAt protocol = cm_code_at(objc, "objc_getProtocol"), add = cm_code_at(objc, "class_addProtocol");
    if (protocol && add) ((signed char (*)(CmId, CmId))add)(c, ((CmId (*)(const char *))protocol)("NSTextInputClient"));
    cm_oc.join(c);
    cm_view_class = c;
    /* A window without a frame gets keys only if its class says so. */
    c = cm_oc.pair(CM_CLASS("NSWindow"), "CmFrameless", 0);
    CM_M("canBecomeKeyWindow", cm_v_yes, "c@:")
    CM_M("canBecomeMainWindow", cm_v_yes, "c@:")
    cm_oc.join(c);
    cm_frameless_class = c;
    return found = 1;
}

static void cm_window_current(CmWindow *w) { CM_SEND0(void, w->context, "makeCurrentContext"); }
static void cm_window_swap(CmWindow *w) { CM_SEND0(void, w->context, "flushBuffer"); }
static bool cm_window_blit(CmWindow *w, const uint32_t *pixels, int32_t width, int32_t height) {
    float x = (float)w->width, y = (float)w->height;
    CmVertex v[4] = { { 0, 0, 0, 0, ~0u }, { x, 0, 1, 0, ~0u }, { x, y, 1, 1, ~0u }, { 0, y, 0, 1, ~0u } };
    static const uint32_t order[6] = { 0, 1, 2, 0, 2, 3 };
    CmBatch b = { 0, 0, w->width, w->height, 0, 6, 255 };
    w->gl = true;
    cm_window_texture((int64_t)(intptr_t)w, 255, width, height, 0, 0, width, height, pixels, false);
    cm_window_draw((int64_t)(intptr_t)w, v, 4, order, 6, &b, 1, 0);
    w->gl = false;
    return true;
}

static int32_t cm_window_look(CmWindow *w) {
    CmId pool = cm_pool();
    bool full = cm_mac_full(w);
    w->look = (!full && cm_mac_zoomed(w)) | (CM_SEND0(signed char, w->window, "isMiniaturized") != 0) << 1 | full << 2;
    cm_drain(pool);
    return w->look;
}
static void cm_window_screen(CmWindow *w, int32_t *size) {
    CmId pool = cm_pool(), screen = CM_SEND0(CmId, w->window, "screen");
    if (!screen) screen = CM_SEND0(CmId, CM_CLASS("NSScreen"), "mainScreen");
    if (screen) {
        CmBox b = cm_send_box(screen, "frame");
        size[0] = (int32_t)(b.w * w->scale);
        size[1] = (int32_t)(b.h * w->scale);
    }
    cm_drain(pool);
}

int64_t cm_window_open(const char *title, int32_t width, int32_t height, bool shown, bool software, bool frame, const char *name) {
    (void)name; (void)cm_window_edge; /* the system finds the edges */
    if (!cm_mac_found()) return 0;
    int at = 0;
    while (at < 64 && cm_windows[at]) at++;
    if (at == 64) return 0;
    CmId pool = cm_pool();
    CmWindow *w = cm_alloc(sizeof *w);
    memset(w, 0, sizeof *w);
    CmBox box = { 0, 0, width, height }, room = cm_mac_free_part(NULL);
    if (room.w > 0 && box.w > room.w) box.w = room.w;
    if (room.h > 0 && box.h > room.h) box.h = room.h;
    w->frameless = !frame;
    w->window = CM_SEND(CmId, (CmId, CmId, CmBox, unsigned long, unsigned long, signed char), CM_SEND0(CmId, frame ? CM_CLASS("NSWindow") : cm_frameless_class, "alloc"),
        "initWithContentRect:styleMask:backing:defer:", box, frame ? 15ul : 12ul, 2ul, 0);
    if (!frame) cm_send_bool(w->window, "setHasShadow:", 1);
    w->view = CM_SEND(CmId, (CmId, CmId, CmBox), CM_SEND0(CmId, cm_view_class, "alloc"), "initWithFrame:", box);
    cm_windows[at] = w;
    w->open = true;
    cm_send_bool(w->window, "setReleasedWhenClosed:", 0);
    cm_send_bool(w->view, "setWantsBestResolutionOpenGLSurface:", 1);
    cm_send_id(w->window, "setContentView:", w->view);
    cm_send_id(w->window, "setDelegate:", w->view);
    cm_send_id(w->window, "makeFirstResponder:", w->view);
    cm_send_bool(w->window, "setAcceptsMouseMovedEvents:", 1);
    CM_SEND(void, (CmId, CmId, unsigned long), w->window, "setCollectionBehavior:", 128ul);
    cm_send_id(w->window, "setTitle:", cm_ns(title));
    CM_SEND0(void, w->window, "center");
    cm_send_id(w->view, "registerForDraggedTypes:", cm_get_id(CM_CLASS("NSArray"), "arrayWithObject:", cm_ns("NSFilenamesPboardType")));
    static const uint32_t want[] = { 5, 8, 24, 11, 8, 0 }; /* two pictures, colors, alpha */
    CmId format = cm_gl_library ? CM_SEND(CmId, (CmId, CmId, const uint32_t *), CM_SEND0(CmId, CM_CLASS("NSOpenGLPixelFormat"), "alloc"), "initWithAttributes:", want) : NULL;
    if (format) {
        w->context = CM_SEND(CmId, (CmId, CmId, CmId, CmId), CM_SEND0(CmId, CM_CLASS("NSOpenGLContext"), "alloc"), "initWithFormat:shareContext:", format, NULL);
        CM_SEND0(void, format, "release");
    }
    if (shown) {
        cm_send_id(w->window, "makeKeyAndOrderFront:", NULL);
        cm_send_bool(cm_app, "activateIgnoringOtherApps:", 1);
    }
    if (w->context) {
        cm_send_id(w->context, "setView:", w->view);
        cm_window_current(w);
        int32_t one = 1;
        CM_SEND(void, (CmId, CmId, const int32_t *, long), w->context, "setValues:forParameter:", &one, 222l);
        w->gl = cm_gl_find(cm_gl_mac) && cm_gl_start(w);
    }
    bool able = w->gl;
    w->gl = able && !software;
    cm_mac_size(w);
    cm_drain(pool);
    if (!able) {
        cm_window_close((int64_t)(intptr_t)w);
        return 0;
    }
    return (int64_t)(intptr_t)w;
}

void cm_window_close(int64_t window) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    for (int i = 0; i < 64; i++) if (cm_windows[i] == w) cm_windows[i] = NULL;
    CmId pool = cm_pool();
    if (w->context) {
        CM_SEND0(void, CM_CLASS("NSOpenGLContext"), "clearCurrentContext");
        CM_SEND0(void, w->context, "clearDrawable");
        CM_SEND0(void, w->context, "release");
    }
    cm_send_id(w->window, "setDelegate:", NULL);
    CM_SEND0(void, w->window, "close");
    CM_SEND0(void, w->view, "release");
    CM_SEND0(void, w->window, "release");
    if (w->press) CM_SEND0(void, w->press, "release");
    cm_drain(pool);
    cm_window_release(w);
}

static int32_t cm_key_of(uint32_t code, CmId event) {
    static const struct { uint8_t code; int16_t key; } special[] = {
        { 53, CM_KEY_ESCAPE }, { 36, CM_KEY_ENTER }, { 76, CM_KEY_ENTER }, { 48, CM_KEY_TAB }, { 51, CM_KEY_BACKSPACE }, { 117, CM_KEY_DELETE }, { 114, CM_KEY_INSERT }, { 123, CM_KEY_LEFT },
        { 124, CM_KEY_RIGHT }, { 126, CM_KEY_UP }, { 125, CM_KEY_DOWN }, { 115, CM_KEY_HOME }, { 119, CM_KEY_END }, { 116, CM_KEY_PAGE_UP }, { 121, CM_KEY_PAGE_DOWN }, { 110, CM_KEY_MENU },
        { 122, CM_KEY_F1 }, { 120, CM_KEY_F1 + 1 }, { 99, CM_KEY_F1 + 2 }, { 118, CM_KEY_F1 + 3 }, { 96, CM_KEY_F1 + 4 }, { 97, CM_KEY_F1 + 5 }, { 98, CM_KEY_F1 + 6 }, { 100, CM_KEY_F1 + 7 },
        { 101, CM_KEY_F1 + 8 }, { 109, CM_KEY_F1 + 9 }, { 103, CM_KEY_F1 + 10 }, { 111, CM_KEY_F1 + 11 },
    };
    for (size_t i = 0; i < sizeof special / sizeof *special; i++) if (special[i].code == code) return special[i].key;
    const char *t = CM_SEND0(const char *, CM_SEND0(CmId, event, "charactersIgnoringModifiers"), "UTF8String");
    if (!t || !t[0] || t[1]) return 0;
    if (t[0] >= 'a' && t[0] <= 'z') return t[0] - 32;
    return t[0] >= 32 && t[0] < 127 ? t[0] : 0;
}

static void cm_mac_cursor(CmWindow *w) {
    static const char *const of[] = { "arrowCursor", "IBeamCursor", "pointingHandCursor", "resizeLeftRightCursor", "resizeUpDownCursor", "crosshairCursor", "crosshairCursor",
        "openHandCursor", "operationNotAllowedCursor", "arrowCursor" };
    static bool hidden;
    if ((w->shape == 10) != hidden) {
        hidden = !hidden;
        CM_SEND0(void, CM_CLASS("NSCursor"), hidden ? "hide" : "unhide");
    }
    if (w->shape < 10) CM_SEND0(void, CM_SEND0(CmId, CM_CLASS("NSCursor"), of[w->shape]), "set");
}

static CmId cm_mac_next(unsigned long kinds, CmId until, signed char take) {
    return CM_SEND(CmId, (CmId, CmId, unsigned long, CmId, CmId, signed char), cm_app, "nextEventMatchingMask:untilDate:inMode:dequeue:", kinds, until, cm_ns("kCFRunLoopDefaultMode"), take);
}

static void cm_mac_event(CmId e) {
    unsigned long type = CM_SEND0(unsigned long, e, "type"), flags = CM_SEND0(unsigned long, e, "modifierFlags");
    CmId window = CM_SEND0(CmId, e, "window");
    CmWindow *w = NULL;
    for (int i = 0; i < 64; i++) if (cm_windows[i] && cm_windows[i]->window == window) w = cm_windows[i];
    int32_t keys = (int32_t)((flags >> 17 & 1) | (flags >> 18 & 1) << 1 | (flags >> 19 & 1) << 2 | (flags >> 20 & 1) << 3);
    if (w && (type == 10 || type == 11)) {
        int32_t key = cm_key_of(CM_SEND0(unsigned short, e, "keyCode"), e);
        bool again = type == 10 && CM_SEND0(signed char, e, "isARepeat");
        if (key && !w->composing) cm_event(w, (CmWinEvent){ .kind = CM_EV_KEY, .a = key, .b = type == 10 ? (again ? 2 : 1) : 0, .keys = keys });
        if (type == 10 && !(flags >> 20 & 1)) cm_send_id(w->view, "interpretKeyEvents:", cm_get_id(CM_CLASS("NSArray"), "arrayWithObject:", e));
        return;
    }
    bool mouse = (type >= 1 && type <= 7) || (type >= 25 && type <= 27) || type == 22;
    if (!w || !mouse) { cm_send_id(cm_app, "sendEvent:", e); return; }
    CmPt at = CM_SEND0(CmPt, e, "locationInWindow");
    float x = (float)at.x * w->scale, y = (float)w->height - (float)at.y * w->scale;
    bool inside = x >= 0 && y >= 0 && x < (float)w->width && y < (float)w->height;
    bool down = type == 1 || type == 3 || type == 25, up = type == 2 || type == 4 || type == 26;
    int32_t button = type == 1 || type == 2 ? 0 : type == 3 || type == 4 ? 1 : 2;
    if (type == 25 || type == 26) {
        long n = CM_SEND0(long, e, "buttonNumber");
        button = n >= 2 && n <= 4 ? (int32_t)n : 2;
    }
    if (type == 22) {
        double dx = CM_SEND0(double, e, "scrollingDeltaX"), dy = CM_SEND0(double, e, "scrollingDeltaY");
        double step = CM_SEND0(signed char, e, "hasPreciseScrollingDeltas") ? 40.0 : 1.0;
        cm_event(w, (CmWinEvent){ .kind = CM_EV_WHEEL, .keys = keys, .x = (float)(-dx / step), .y = (float)(dy / step) });
        return;
    }
    if (type == 1) {
        if (w->press) CM_SEND0(void, w->press, "release");
        w->press = CM_SEND0(CmId, e, "retain");
    }
    if (!down && !up) cm_event(w, (CmWinEvent){ .kind = inside || type != 5 ? CM_EV_MOVE : CM_EV_LEAVE, .keys = keys, .x = x, .y = y });
    if (up || (down && inside)) cm_event(w, (CmWinEvent){ .kind = CM_EV_BUTTON, .a = button, .b = down, .keys = keys, .x = x, .y = y });
    cm_send_id(cm_app, "sendEvent:", e);
    /* Changing the size of a window takes the end of the click away. */
    if (type == 1 && inside && !(CM_SEND0(unsigned long, CM_CLASS("NSEvent"), "pressedMouseButtons") & 1) && !cm_mac_next(4ul, NULL, 0))
        cm_event(w, (CmWinEvent){ .kind = CM_EV_BUTTON, .a = 0, .b = 0, .keys = keys, .x = x, .y = y });
    if (inside) cm_mac_cursor(w);
}

/* Reads what happened. Waits that many milliseconds for something if there is nothing, or forever below 0. */
void cm_window_wait(int64_t window, int32_t ms) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    CmId pool = cm_pool(), until = NULL;
    if (w->count == 0 && ms < 0) until = CM_SEND0(CmId, CM_CLASS("NSDate"), "distantFuture");
    if (w->count == 0 && ms > 0) until = CM_SEND(CmId, (CmId, CmId, double), CM_CLASS("NSDate"), "dateWithTimeIntervalSinceNow:", ms / 1000.0);
    for (CmId e; (e = cm_mac_next(~0ul, until, 1)) != NULL; until = NULL) cm_mac_event(e);
    cm_drain(pool);
}

/* Ends a wait, from any thread. */
void cm_window_wake(void) {
    if (!cm_app) return;
    CmId pool = cm_pool();
    CmPt at = { 0, 0 };
    CmId e = CM_SEND(CmId, (CmId, CmId, unsigned long, CmPt, unsigned long, double, long, CmId, short, long, long), CM_CLASS("NSEvent"),
        "otherEventWithType:location:modifierFlags:timestamp:windowNumber:context:subtype:data1:data2:", 15ul, at, 0ul, 0.0, 0l, NULL, 0, 0l, 0l);
    CM_SEND(void, (CmId, CmId, CmId, signed char), cm_app, "postEvent:atStart:", e, 0);
    cm_drain(pool);
}

void cm_window_title(int64_t window, const char *title) {
    CmId pool = cm_pool();
    cm_send_id(((CmWindow *)(intptr_t)window)->window, "setTitle:", cm_ns(title));
    cm_drain(pool);
}

void cm_window_cursor(int64_t window, int32_t which) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    if (which == w->shape || which < 0 || which > 10) return;
    w->shape = which;
    cm_mac_cursor(w);
}

void cm_window_state(int64_t window, int32_t what) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    CmId pool = cm_pool();
    bool full = cm_mac_full(w), zoomed = !full && cm_mac_zoomed(w);
    if (what == 0) cm_send_id(w->window, "miniaturize:", NULL);
    if (what == 2 && CM_SEND0(signed char, w->window, "isMiniaturized")) cm_send_id(w->window, "deminiaturize:", NULL);
    else if ((what == 1 && !zoomed) || (what == 2 && zoomed)) cm_mac_zoom(w, what == 1);
    if ((what == 3 && !full) || (what == 4 && full)) {
        /* Only windows with a frame can have the whole screen. Afterwards it goes again: `cm_v_not_full`. */
        if (w->frameless && !full) cm_mac_style(w, 15ul);
        cm_send_id(w->window, "toggleFullScreen:", NULL);
    }
    /* One that was opened without being shown is shown now. */
    bool hidden = !CM_SEND0(signed char, w->window, "isVisible") && !CM_SEND0(signed char, w->window, "isMiniaturized");
    if (what == 5 || (hidden && what >= 1 && what <= 3)) {
        cm_send_id(w->window, "makeKeyAndOrderFront:", NULL);
        cm_send_bool(cm_app, "activateIgnoringOtherApps:", 1);
    }
    if (what >= 6) cm_send_id(w->window, "setAppearance:", cm_get_id(CM_CLASS("NSAppearance"), "appearanceNamed:", cm_ns(what == 6 ? "NSAppearanceNameDarkAqua" : "NSAppearanceNameAqua")));
    cm_drain(pool);
}

void cm_window_move(int64_t window) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    if (!w->press || !(CM_SEND0(unsigned long, CM_CLASS("NSEvent"), "pressedMouseButtons") & 1)) return;
    CmId pool = cm_pool();
    cm_event(w, (CmWinEvent){ .kind = CM_EV_BUTTON, .a = 0, .b = 0, .x = -1, .y = -1 });
    cm_send_id(w->window, "performWindowDragWithEvent:", w->press);
    cm_drain(pool);
}

void cm_window_smallest(int64_t window, int32_t width, int32_t height) {
    CmSpan size = { width, height };
    CM_SEND(void, (CmId, CmId, CmSpan), ((CmWindow *)(intptr_t)window)->window, "setContentMinSize:", size);
}

/* The picture of the program in the Dock. */
void cm_window_icon(int64_t window, int32_t width, int32_t height, const uint32_t *pixels) {
    (void)window; (void)cm_icon; /* the system makes the sizes */
    CmId pool = cm_pool();
    CmId bits = CM_SEND(CmId, (CmId, CmId, void *, long, long, long, long, signed char, signed char, CmId, long, long), CM_SEND0(CmId, CM_CLASS("NSBitmapImageRep"), "alloc"),
        "initWithBitmapDataPlanes:pixelsWide:pixelsHigh:bitsPerSample:samplesPerPixel:hasAlpha:isPlanar:colorSpaceName:bytesPerRow:bitsPerPixel:",
        NULL, (long)width, (long)height, 8l, 4l, 1, 0, cm_ns("NSDeviceRGBColorSpace"), (long)width * 4, 32l);
    void *data = bits ? CM_SEND0(void *, bits, "bitmapData") : NULL;
    if (data) {
        memcpy(data, pixels, (size_t)width * (size_t)height * 4);
        CmSpan size = { width, height };
        CmId image = CM_SEND(CmId, (CmId, CmId, CmSpan), CM_SEND0(CmId, CM_CLASS("NSImage"), "alloc"), "initWithSize:", size);
        cm_send_id(image, "addRepresentation:", bits);
        cm_send_id(cm_app, "setApplicationIconImage:", image);
        CM_SEND0(void, image, "release");
    }
    if (bits) CM_SEND0(void, bits, "release");
    cm_drain(pool);
}

void cm_window_compose_at(int64_t window, int32_t x, int32_t y) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    w->compose[0] = x;
    w->compose[1] = y;
}

void cm_window_copy(int64_t window, const char *text) {
    (void)window;
    CmId pool = cm_pool(), board = CM_SEND0(CmId, CM_CLASS("NSPasteboard"), "generalPasteboard");
    CM_SEND0(long, board, "clearContents");
    CM_SEND(signed char, (CmId, CmId, CmId, CmId), board, "setString:forType:", cm_ns(text), cm_ns("public.utf8-plain-text"));
    cm_drain(pool);
}

void cm_window_paste(int64_t window) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    if (w->text) cm_free(w->text);
    w->text = NULL;
    CmId pool = cm_pool();
    CmId text = cm_get_id(CM_SEND0(CmId, CM_CLASS("NSPasteboard"), "generalPasteboard"), "stringForType:", cm_ns("public.utf8-plain-text"));
    const char *t = text ? CM_SEND0(const char *, text, "UTF8String") : NULL;
    if (t) {
        w->text = cm_alloc(strlen(t) + 1);
        strcpy(w->text, t);
    }
    cm_drain(pool);
}
#endif
