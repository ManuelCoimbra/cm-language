/* The part of `window_reader.h` for Windows: UI Automation, which Narrator, NVDA, JAWS and others use. They ask for objects of
 * COM that stand for the parts of a window. Windows calls these from threads of its own, so everything here that looks at the
 * parts holds `cm_reader_lock`, and what somebody asks for goes to the window as a message. Nothing happens here until the
 * first one asks. */
#ifdef _WIN32

typedef struct { uint16_t type, a, b, c; union { int32_t n; int16_t on; double d; void *p; } is; void *more; } CmVariant;
typedef struct { double x, y, w, h; } CmUiaRect;
#define CM_UIA_CORE(X) \
    X(intptr_t, UiaReturnRawElementProvider, (void *, uintptr_t, intptr_t, void *)) X(int32_t, UiaHostProviderFromHwnd, (void *, void **)) X(int32_t, UiaRaiseAutomationEvent, (void *, int32_t)) \
    X(int32_t, UiaRaiseAutomationPropertyChangedEvent, (void *, int32_t, CmVariant, CmVariant)) X(int32_t, UiaRaiseStructureChangedEvent, (void *, int32_t, int32_t *, int32_t)) \
    X(int32_t, UiaGetReservedNotSupportedValue, (void **)) X(int, UiaClientsAreListening, (void))
#define CM_UIA_AUT(X) \
    X(wchar_t *, SysAllocStringLen, (const wchar_t *, uint32_t)) X(void, SysFreeString, (wchar_t *)) X(void *, SafeArrayCreateVector, (uint16_t, int32_t, uint32_t)) \
    X(int32_t, SafeArrayPutElement, (void *, int32_t *, void *))
static struct { CM_UIA_CORE(CM_WIN_FIELD) CM_UIA_AUT(CM_WIN_FIELD) } cm_uia;
static int32_t (__stdcall *cm_uia_notify)(void *, int32_t, int32_t, wchar_t *, wchar_t *); /* since Windows 10 of 2017 */

enum { CM_COM_OK = 0, CM_COM_NO = (int32_t)0x80004002, CM_COM_BAD = (int32_t)0x80070057, CM_COM_GONE = (int32_t)0x80040201, CM_COM_OFF = (int32_t)0x80040200, CM_COM_CANNOT = (int32_t)0x80131509 };
enum { CM_VT_INT = 3, CM_VT_FLOAT = 5, CM_VT_TEXT = 8, CM_VT_BOOL = 11, CM_VT_OBJECT = 13 };

static CmWindow *cm_uia_windows[64];

#define CM_UIA_LOAD(ret, name, args) f = cm_code_at(lib, #name); memcpy(&cm_uia.name, &f, sizeof f); all = all && f;
static bool cm_uia_found(void) {
    static int found = -1;
    if (found >= 0) return found;
    void *core = LoadLibraryW(L"uiautomationcore.dll"), *aut = LoadLibraryW(L"oleaut32.dll");
    bool all = core && aut;
    CmCodeAt f;
    if (all) {
        void *lib = core;
        CM_UIA_CORE(CM_UIA_LOAD)
        lib = aut;
        CM_UIA_AUT(CM_UIA_LOAD)
    }
    cm_optional(&cm_uia_notify, L"uiautomationcore.dll", "UiaRaiseNotificationEvent");
    found = all;
    return found;
}

/* ---- objects ---- */

/* An object has several faces, one for each interface. Each starts with the list of its functions, and knows what it is a face of. */
enum { CM_F_SIMPLE, CM_F_FRAGMENT, CM_F_ROOT, CM_F_INVOKE, CM_F_TOGGLE, CM_F_VALUE, CM_F_RANGE, CM_F_ITEM, CM_F_EXPAND, CM_F_SCROLL, CM_F_TEXT, CM_F_COUNT };
typedef struct CmObject CmObject;
typedef struct { const CmCodeAt *functions; CmObject *of; } CmFace;
struct CmObject {
    CmFace face[CM_F_COUNT]; /* a part of a text only has the first */
    volatile long count;
    int32_t window;
    int64_t id;
    int32_t start, end; /* of a part of a text, in bytes */
};
static const CmGuid cm_face_ids[CM_F_COUNT] = {
    { 0xD6DD68D1, 0x86FD, 0x4332, { 0x86, 0x66, 0x9A, 0xBE, 0xDE, 0xA2, 0xD2, 0x4C } }, { 0xF7063DA8, 0x8359, 0x439C, { 0x92, 0x97, 0xBB, 0xC5, 0x29, 0x9A, 0x7D, 0x87 } },
    { 0x620CE2A5, 0xAB8F, 0x40A9, { 0x86, 0xCB, 0xDE, 0x3C, 0x75, 0x59, 0x9B, 0x58 } }, { 0x54FCB24B, 0xE18E, 0x47A2, { 0xB4, 0xD3, 0xEC, 0xCB, 0xE7, 0x75, 0x99, 0xA2 } },
    { 0x56D00BD0, 0xC4F4, 0x433C, { 0xA8, 0x36, 0x1A, 0x52, 0xA5, 0x7E, 0x08, 0x92 } }, { 0xC7935180, 0x6FB3, 0x4201, { 0xB1, 0x74, 0x7D, 0xF7, 0x3A, 0xDB, 0xF6, 0x4A } },
    { 0x36DC7AEF, 0x33E6, 0x4691, { 0xAF, 0xE1, 0x2B, 0xE7, 0x27, 0x4B, 0x3D, 0x33 } }, { 0x2ACAD808, 0xB2D4, 0x452D, { 0xA4, 0x07, 0x91, 0xFF, 0x1A, 0xD1, 0x67, 0xB2 } },
    { 0xD847D3A5, 0xCAB0, 0x4A98, { 0x8C, 0x32, 0xEC, 0xB4, 0x5C, 0x59, 0xAD, 0x24 } }, { 0x2360C714, 0x4BF1, 0x4B26, { 0xBA, 0x65, 0x9B, 0x21, 0x31, 0x61, 0x27, 0xEB } },
    { 0x3589C92C, 0x63F3, 0x4367, { 0x99, 0xBB, 0xAD, 0xA6, 0x53, 0xB7, 0x7C, 0xF2 } }
};
static const CmGuid cm_range_id = { 0x5347AD7B, 0xC355, 0x46F8, { 0xAF, 0xF5, 0x90, 0x90, 0x33, 0x58, 0x2F, 0x63 } };
static const CmGuid cm_unknown_id = { 0, 0, 0, { 0xC0, 0, 0, 0, 0, 0, 0, 0x46 } };
/* The numbers of the patterns, in the order of the faces. */
static const int32_t cm_face_patterns[CM_F_COUNT] = { 0, 0, 0, 10000, 10015, 10002, 10003, 10010, 10005, 10017, 10014 };
static const CmCodeAt *const cm_face_functions[CM_F_COUNT];
static const CmCodeAt cm_range_functions[21];

#if defined(_MSC_VER) && !defined(__clang__)
static long cm_more(volatile long *n) { return _InterlockedIncrement(n); }
static long cm_less(volatile long *n) { return _InterlockedDecrement(n); }
#else
static long cm_more(volatile long *n) { return __atomic_add_fetch(n, 1, __ATOMIC_ACQ_REL); }
static long cm_less(volatile long *n) { return __atomic_sub_fetch(n, 1, __ATOMIC_ACQ_REL); }
#endif

static CmObject *cm_object(int32_t window, int64_t id) {
    CmObject *o = calloc(1, sizeof *o);
    if (!o) abort();
    for (int i = 0; i < CM_F_COUNT; i++) o->face[i] = (CmFace){ cm_face_functions[i], o };
    o->count = 1;
    o->window = window;
    o->id = id;
    return o;
}
static CmObject *cm_range(int32_t window, int64_t id, int32_t start, int32_t end) {
    CmObject *o = cm_object(window, id);
    o->face[0].functions = cm_range_functions;
    o->start = start;
    o->end = end;
    return o;
}
static uint32_t __stdcall cm_com_keep(CmFace *f) { return (uint32_t)cm_more(&f->of->count); }
static uint32_t __stdcall cm_com_drop(CmFace *f) {
    long n = cm_less(&f->of->count);
    if (n == 0) free(f->of);
    return (uint32_t)n;
}

/* The window and the part that an object stands for, with the lock held, or nothing if they are gone. The lock is then free. */
static CmWindow *cm_uia_window(int32_t number) {
    for (int i = 0; i < 64; i++) if (cm_uia_windows[i] && cm_uia_windows[i]->reader->number == number) return cm_uia_windows[i];
    return NULL;
}
static CmNode *cm_uia_node(const CmObject *o, CmWindow **w) {
    cm_reader_hold();
    *w = cm_uia_window(o->window);
    CmNode *n = *w ? cm_node(&(*w)->reader->tree, o->id) : NULL;
    if (!n) cm_reader_let_go();
    return n;
}

/* What a part can do. */
static bool cm_uia_can(const CmNode *n, int face) {
    int32_t s = n->p.state, r = n->p.role;
    bool toggles = r == CM_R_CHECK || r == CM_R_SWITCH || (r == CM_R_BUTTON && (s & CM_P_ON)), chooses = (s & CM_P_CAN_CHOOSE) || r == CM_R_RADIO;
    switch (face) {
    case CM_F_ROOT: return n->p.id == 0;
    case CM_F_INVOKE: return (s & CM_P_CLICKS) && !toggles && r != CM_R_RADIO && !(s & CM_P_OPENS);
    case CM_F_TOGGLE: return toggles;
    case CM_F_VALUE: return (s & CM_P_TEXT) || (r == CM_R_COMBO && n->value[0]) || (r == CM_R_NUMBER && n->value[0]);
    case CM_F_RANGE: return s & CM_P_NUMBER;
    case CM_F_ITEM: return chooses;
    case CM_F_EXPAND: return s & CM_P_OPENS;
    case CM_F_SCROLL: return n->p.id != 0;
    case CM_F_TEXT: return s & CM_P_TEXT;
    }
    return true;
}
static int32_t __stdcall cm_com_ask(CmFace *f, const CmGuid *id, void **out) {
    CmObject *o = f->of;
    *out = NULL;
    bool range = o->face[0].functions == cm_range_functions;
    int face = memcmp(id, &cm_unknown_id, sizeof *id) == 0 || (range && memcmp(id, &cm_range_id, sizeof *id) == 0) ? 0 : -1;
    for (int i = 0; !range && face < 0 && i < CM_F_COUNT; i++) if (memcmp(id, &cm_face_ids[i], sizeof *id) == 0) face = i;
    if (face < 0) return CM_COM_NO;
    if (face > CM_F_FRAGMENT) {
        CmWindow *w;
        CmNode *n = cm_uia_node(o, &w);
        bool can = n && cm_uia_can(n, face);
        if (n) cm_reader_let_go();
        if (!can) return CM_COM_NO;
    }
    cm_more(&o->count);
    *out = &o->face[face];
    return CM_COM_OK;
}
#define CM_COM_START (CmCodeAt)cm_com_ask, (CmCodeAt)cm_com_keep, (CmCodeAt)cm_com_drop

/* ---- texts ---- */

static wchar_t *cm_bstr(const char *s, int32_t size) {
    wchar_t *own = malloc(((size_t)size + 1) * sizeof *own);
    if (!own) abort();
    uint32_t n = 0;
    for (int32_t i = 0; i < size;) {
        const unsigned char *p = (const unsigned char *)s + i;
        int32_t k = p[0] < 0x80 ? 1 : p[0] < 0xE0 ? 2 : p[0] < 0xF0 ? 3 : 4;
        uint32_t c = k == 1 ? p[0] : i + k > size ? 0xFFFD : k == 2 ? (p[0] & 31u) << 6 | (p[1] & 63u) : k == 3 ? (p[0] & 15u) << 12 | (p[1] & 63u) << 6 | (p[2] & 63u)
            : (p[0] & 7u) << 18 | (p[1] & 63u) << 12 | (p[2] & 63u) << 6 | (p[3] & 63u);
        i += k;
        if (c >= 0x10000) { own[n++] = (wchar_t)(0xD800 + ((c - 0x10000) >> 10)); own[n++] = (wchar_t)(0xDC00 + ((c - 0x10000) & 1023)); } else own[n++] = (wchar_t)c;
    }
    wchar_t *b = cm_uia.SysAllocStringLen(own, n);
    free(own);
    return b;
}
static char *cm_from_wide(const wchar_t *w) {
    size_t size = 0;
    while (w && w[size]) size++;
    char *s = malloc(size * 3 + 1), *to = s;
    if (!s) abort();
    for (size_t i = 0; i < size; i++) {
        uint32_t c = w[i];
        if (c >= 0xD800 && c < 0xDC00 && i + 1 < size && w[i + 1] >= 0xDC00 && w[i + 1] < 0xE000) c = 0x10000 + ((c - 0xD800) << 10) + (w[++i] - 0xDC00u);
        else if (c >= 0xD800 && c < 0xE000) c = 0xFFFD;
        if (c < 0x80) *to++ = (char)c;
        else if (c < 0x800) { *to++ = (char)(0xC0 | c >> 6); *to++ = (char)(0x80 | (c & 63)); }
        else if (c < 0x10000) { *to++ = (char)(0xE0 | c >> 12); *to++ = (char)(0x80 | (c >> 6 & 63)); *to++ = (char)(0x80 | (c & 63)); }
        else { *to++ = (char)(0xF0 | c >> 18); *to++ = (char)(0x80 | (c >> 12 & 63)); *to++ = (char)(0x80 | (c >> 6 & 63)); *to++ = (char)(0x80 | (c & 63)); }
    }
    *to = 0;
    return s;
}
static CmVariant cm_var_int(int32_t n) { CmVariant v = { .type = CM_VT_INT }; v.is.n = n; return v; }
static CmVariant cm_var_bool(bool on) { CmVariant v = { .type = CM_VT_BOOL }; v.is.on = on ? -1 : 0; return v; }
static CmVariant cm_var_float(double d) { CmVariant v = { .type = CM_VT_FLOAT }; v.is.d = d; return v; }
static CmVariant cm_var_text(const char *s) { CmVariant v = { .type = CM_VT_TEXT }; v.is.p = cm_bstr(s, (int32_t)strlen(s)); return v; }

/* What somebody asks for, as a message to the window: this can be another thread than that of the window. */
#define CM_UIA_MESSAGE 0x8043
static int32_t cm_uia_want(const CmObject *o, int32_t what, const char *more) {
    CmWindow *w;
    CmNode *n = cm_uia_node(o, &w);
    if (!n) return CM_COM_GONE;
    void *hwnd = w->hwnd;
    bool off = (n->p.state & CM_P_OFF) && what != CM_ASK_SHOW;
    cm_reader_let_go();
    if (off) return CM_COM_OFF;
    size_t size = strlen(more) + 64;
    char *s = malloc(size);
    if (!s) abort();
    snprintf(s, size, "%d %" PRId64 " %s", (int)what, o->id, more);
    if (!cm_win.PostMessageW(hwnd, CM_UIA_MESSAGE, 0, (intptr_t)s)) free(s);
    return CM_COM_OK;
}
static int32_t cm_uia_want_range(const CmObject *o, int32_t from, int32_t to) { char s[64]; snprintf(s, sizeof s, "%d %d", (int)from, (int)to); return cm_uia_want(o, CM_ASK_SELECT, s); }

/* ---- IRawElementProviderSimple, …Fragment and …FragmentRoot ---- */

/* The numbers of the control types, in the order of `CM_R_…`. */
static const uint16_t cm_uia_types[CM_R_COUNT] = {
    0, 50020, 50020, 50000, 50002, 50000, 50013, 50005, 50015, 50016, 50012, 50006, 50026, 50004, 50004, 50009, 50011, 50003, 50008, 50007, 50018, 50019, 50023, 50024, 50032, 50017
};

static int32_t __stdcall cm_uia_options(CmFace *f, int32_t *out) { (void)f; *out = 1; return CM_COM_OK; }
static int32_t __stdcall cm_uia_pattern(CmFace *f, int32_t id, void **out) {
    *out = NULL;
    for (int i = CM_F_INVOKE; i < CM_F_COUNT; i++) if (cm_face_patterns[i] == id) cm_com_ask(f, &cm_face_ids[i], out);
    return CM_COM_OK;
}
static CmVariant cm_uia_value_of(const CmWindow *w, const CmNode *n, int32_t id) {
    const CmPart *p = &n->p;
    CmVariant none = { 0 };
    char number[32];
    if (p->id == 0) {
        /* The rest comes from the window itself. */
        if (id == 30024) return cm_var_text("CM");
        if (id == 30016 || id == 30017) return cm_var_bool(true);
        return none;
    }
    switch (id) {
    case 30003: return cm_var_int(p->role == CM_R_EDIT && (p->state & CM_P_LINES) ? 50030 : cm_uia_types[p->role]);
    case 30005: return cm_var_text(n->name);
    case 30008: return cm_var_bool(w->in_front && (p->state & CM_P_FOCUSED));
    case 30009: return cm_var_bool(p->state & CM_P_FOCUSABLE);
    case 30010: return cm_var_bool(!(p->state & CM_P_OFF));
    case 30011: snprintf(number, sizeof number, "%" PRId64, p->id); return cm_var_text(number);
    case 30016: case 30017: return cm_var_bool(true);
    case 30019: return cm_var_bool(p->role == CM_R_SECRET);
    case 30022: return cm_var_bool(p->state & CM_P_OUT);
    case 30024: return cm_var_text("CM");
    case 30152: return p->of > 0 ? cm_var_int(p->at) : none;
    case 30153: return p->of > 0 ? cm_var_int(p->of) : none;
    case 30154: return p->role == CM_R_TREE_ITEM && p->level > 0 ? cm_var_int(p->level) : none;
    case 30173: return p->role == CM_R_HEADING ? cm_var_int(80050 + (p->level < 1 ? 1 : p->level > 9 ? 9 : p->level)) : none;
    case 30174: return cm_var_bool(p->role == CM_R_DIALOG);
    /* What the patterns say too. */
    case 30045: return p->state & CM_P_TEXT ? cm_var_text(n->text ? n->text->text : "") : n->value[0] ? cm_var_text(n->value) : none;
    case 30047: return p->state & CM_P_NUMBER ? cm_var_float(p->now) : none;
    case 30070: return p->state & CM_P_OPENS ? cm_var_int((p->state & CM_P_OPEN) != 0) : none;
    case 30079: return cm_uia_can(n, CM_F_ITEM) ? cm_var_bool(p->state & (p->role == CM_R_RADIO ? CM_P_ON : CM_P_CHOSEN)) : none;
    case 30086: return cm_uia_can(n, CM_F_TOGGLE) ? cm_var_int((p->state & CM_P_ON) != 0) : none;
    }
    return none;
}
static int32_t __stdcall cm_uia_property(CmFace *f, int32_t id, CmVariant *out) {
    CmWindow *w;
    memset(out, 0, sizeof *out);
    CmNode *n = cm_uia_node(f->of, &w);
    if (!n) return CM_COM_GONE;
    *out = cm_uia_value_of(w, n, id);
    cm_reader_let_go();
    return CM_COM_OK;
}
static int32_t __stdcall cm_uia_host(CmFace *f, void **out) {
    CmWindow *w;
    *out = NULL;
    CmNode *n = cm_uia_node(f->of, &w);
    if (!n) return CM_COM_GONE;
    void *hwnd = w->hwnd;
    cm_reader_let_go();
    return f->of->id ? CM_COM_OK : cm_uia.UiaHostProviderFromHwnd(hwnd, out);
}
static int32_t __stdcall cm_uia_go(CmFace *f, int32_t way, void **out) {
    CmWindow *w;
    *out = NULL;
    CmNode *n = cm_uia_node(f->of, &w);
    if (!n) return CM_COM_GONE;
    const CmTree *t = &w->reader->tree;
    int32_t to = -1;
    if (way == 0) to = n->up;
    if (way == 1) to = n->next;
    if (way == 2 && n->up >= 0) for (int32_t i = t->nodes[n->up].first; i >= 0 && &t->nodes[i] != n; i = t->nodes[i].next) to = i;
    if (way == 3) to = n->first;
    if (way == 4) to = n->last;
    int64_t id = to < 0 ? 0 : t->nodes[to].p.id;
    cm_reader_let_go();
    if (to >= 0) *out = &cm_object(f->of->window, id)->face[CM_F_FRAGMENT];
    return CM_COM_OK;
}
static int32_t __stdcall cm_uia_number(CmFace *f, void **out) {
    *out = NULL;
    /* The window has the number of Windows. */
    if (f->of->id == 0) return CM_COM_OK;
    int32_t all[3] = { 3, (int32_t)(f->of->id & 0xFFFFFFFF), (int32_t)(f->of->id >> 32) };
    void *a = cm_uia.SafeArrayCreateVector(CM_VT_INT, 0, 3);
    for (int32_t i = 0; i < 3; i++) cm_uia.SafeArrayPutElement(a, &i, &all[i]);
    *out = a;
    return CM_COM_OK;
}
/* Where the window starts on the screen. */
static CmPoint cm_uia_corner(void *hwnd) { CmPoint p = { 0, 0 }; cm_win.ScreenToClient(hwnd, &p); return (CmPoint){ -p.x, -p.y }; }
static int32_t __stdcall cm_uia_box(CmFace *f, CmUiaRect *out) {
    CmWindow *w;
    memset(out, 0, sizeof *out);
    CmNode *n = cm_uia_node(f->of, &w);
    if (!n) return CM_COM_GONE;
    CmPart p = n->p;
    void *hwnd = w->hwnd;
    cm_reader_let_go();
    if (p.id == 0) return CM_COM_OK;
    CmPoint at = cm_uia_corner(hwnd);
    *out = (CmUiaRect){ (double)p.x + at.x, (double)p.y + at.y, p.w, p.h };
    return CM_COM_OK;
}
static int32_t __stdcall cm_uia_roots(CmFace *f, void **out) { (void)f; *out = NULL; return CM_COM_OK; }
static int32_t __stdcall cm_uia_focus(CmFace *f) { return f->of->id ? cm_uia_want(f->of, CM_ASK_FOCUS, "") : CM_COM_OK; }
static int32_t __stdcall cm_uia_root(CmFace *f, void **out) { *out = &cm_object(f->of->window, 0)->face[CM_F_ROOT]; return CM_COM_OK; }
static int32_t __stdcall cm_uia_there(CmFace *f, double x, double y, void **out) {
    CmWindow *w;
    *out = NULL;
    if (!cm_uia_node(f->of, &w)) return CM_COM_GONE;
    void *hwnd = w->hwnd;
    cm_reader_let_go();
    CmPoint at = cm_uia_corner(hwnd);
    float px = (float)(x - at.x), py = (float)(y - at.y);
    if (!cm_uia_node(f->of, &w)) return CM_COM_GONE;
    int64_t id = 0;
    const CmTree *t = &w->reader->tree;
    for (int32_t i = 1; i < t->count; i++) {
        const CmPart *p = &t->nodes[i].p;
        if (!(p->state & CM_P_OUT) && px >= p->x && py >= p->y && px < p->x + p->w && py < p->y + p->h) id = p->id;
    }
    cm_reader_let_go();
    *out = &cm_object(f->of->window, id)->face[CM_F_FRAGMENT];
    return CM_COM_OK;
}
static int32_t __stdcall cm_uia_get_focus(CmFace *f, void **out) {
    CmWindow *w;
    *out = NULL;
    if (!cm_uia_node(f->of, &w)) return CM_COM_GONE;
    int64_t id = 0;
    for (int32_t i = 1; i < w->reader->tree.count; i++) if (w->reader->tree.nodes[i].p.state & CM_P_FOCUSED) id = w->reader->tree.nodes[i].p.id;
    cm_reader_let_go();
    if (id) *out = &cm_object(f->of->window, id)->face[CM_F_FRAGMENT];
    return CM_COM_OK;
}

/* ---- patterns ---- */

static int32_t __stdcall cm_uia_click(CmFace *f) { return cm_uia_want(f->of, CM_ASK_CLICK, ""); }
static int32_t __stdcall cm_uia_show(CmFace *f) { return cm_uia_want(f->of, CM_ASK_SHOW, ""); }
static int32_t __stdcall cm_uia_cannot(CmFace *f) { (void)f; return CM_COM_CANNOT; }
/* One number of a part, from its properties. */
static int32_t cm_uia_get(CmFace *f, int32_t id, CmVariant *v) { return cm_uia_property(f, id, v); }
static int32_t __stdcall cm_uia_toggled(CmFace *f, int32_t *out) { CmVariant v; int32_t r = cm_uia_get(f, 30086, &v); *out = v.is.n; return r; }
static int32_t __stdcall cm_uia_is_chosen(CmFace *f, int32_t *out) { CmVariant v; int32_t r = cm_uia_get(f, 30079, &v); *out = v.is.on != 0; return r; }
static int32_t __stdcall cm_uia_chosen_in(CmFace *f, void **out) {
    void *up = NULL;
    int32_t r = cm_uia_go(f, 0, &up);
    *out = up ? &((CmFace *)up)->of->face[CM_F_SIMPLE] : NULL;
    return r;
}
static int32_t __stdcall cm_uia_is_open(CmFace *f, int32_t *out) { CmVariant v; int32_t r = cm_uia_get(f, 30070, &v); *out = v.is.n; return r; }
static int32_t cm_uia_turn(CmFace *f, int32_t open) {
    int32_t now = 0, r = cm_uia_is_open(f, &now);
    return r || now == open ? r : cm_uia_want(f->of, open ? CM_ASK_OPEN : CM_ASK_CLOSE, "");
}
static int32_t __stdcall cm_uia_open(CmFace *f) { return cm_uia_turn(f, 1); }
static int32_t __stdcall cm_uia_close(CmFace *f) { return cm_uia_turn(f, 0); }
static int32_t __stdcall cm_uia_set_value(CmFace *f, const wchar_t *text) {
    char *s = cm_from_wide(text);
    CmWindow *w;
    CmNode *n = cm_uia_node(f->of, &w);
    bool number = n && !(n->p.state & CM_P_TEXT) && (n->p.state & CM_P_NUMBER), can = n && (number || ((n->p.state & CM_P_TEXT) && !(n->p.state & CM_P_FIXED)));
    if (n) cm_reader_let_go();
    int32_t r = can ? cm_uia_want(f->of, number ? CM_ASK_NUMBER : CM_ASK_TEXT, s) : n ? CM_COM_CANNOT : CM_COM_GONE;
    free(s);
    return r;
}
static int32_t __stdcall cm_uia_value(CmFace *f, wchar_t **out) {
    CmVariant v;
    int32_t r = cm_uia_get(f, 30045, &v);
    *out = v.type == CM_VT_TEXT ? v.is.p : NULL;
    return r;
}
static int32_t __stdcall cm_uia_fixed(CmFace *f, int32_t *out) {
    CmWindow *w;
    *out = 0;
    CmNode *n = cm_uia_node(f->of, &w);
    if (!n) return CM_COM_GONE;
    *out = (n->p.state & CM_P_TEXT) ? (n->p.state & CM_P_FIXED) != 0 : n->p.role != CM_R_SLIDER && n->p.role != CM_R_NUMBER;
    cm_reader_let_go();
    return CM_COM_OK;
}
static int32_t __stdcall cm_uia_set_number(CmFace *f, double d) { char s[64]; snprintf(s, sizeof s, "%.17g", d); return cm_uia_want(f->of, CM_ASK_NUMBER, s); }
static int32_t cm_uia_numbers(CmFace *f, int which, double *out) {
    CmWindow *w;
    *out = 0;
    CmNode *n = cm_uia_node(f->of, &w);
    if (!n) return CM_COM_GONE;
    *out = which == 0 ? n->p.now : which == 1 ? n->p.low : which == 2 ? n->p.high : which == 3 ? n->p.step : n->p.step * 10;
    cm_reader_let_go();
    return CM_COM_OK;
}
static int32_t __stdcall cm_uia_now(CmFace *f, double *out) { return cm_uia_numbers(f, 0, out); }
static int32_t __stdcall cm_uia_low(CmFace *f, double *out) { return cm_uia_numbers(f, 1, out); }
static int32_t __stdcall cm_uia_high(CmFace *f, double *out) { return cm_uia_numbers(f, 2, out); }
static int32_t __stdcall cm_uia_step(CmFace *f, double *out) { return cm_uia_numbers(f, 3, out); }
static int32_t __stdcall cm_uia_big_step(CmFace *f, double *out) { return cm_uia_numbers(f, 4, out); }

/* ---- texts that can be walked through ---- */

static void *cm_one_object(CmObject *o) {
    void *a = cm_uia.SafeArrayCreateVector(CM_VT_OBJECT, 0, o ? 1 : 0);
    int32_t i = 0;
    if (!o) return a;
    cm_uia.SafeArrayPutElement(a, &i, &o->face[0]);
    cm_com_drop(&o->face[0]);
    return a;
}
static int32_t __stdcall cm_uia_selection(CmFace *f, void **out) {
    CmWindow *w;
    *out = NULL;
    CmNode *n = cm_uia_node(f->of, &w);
    if (!n) return CM_COM_GONE;
    int32_t a = n->text ? n->text->anchor : 0, b = n->text ? n->text->cursor : 0;
    cm_reader_let_go();
    *out = cm_one_object(cm_range(f->of->window, f->of->id, a < b ? a : b, a < b ? b : a));
    return CM_COM_OK;
}
static int32_t __stdcall cm_uia_visible(CmFace *f, void **out) {
    CmWindow *w;
    *out = NULL;
    CmNode *n = cm_uia_node(f->of, &w);
    if (!n) return CM_COM_GONE;
    const CmPartText *t = n->text;
    int32_t a = t && t->lines ? t->line[0].start : 0, b = t && t->lines ? t->line[t->lines - 1].end : 0;
    cm_reader_let_go();
    *out = cm_one_object(cm_range(f->of->window, f->of->id, a, b));
    return CM_COM_OK;
}
static int32_t __stdcall cm_uia_of_child(CmFace *f, void *child, void **out) { (void)f; (void)child; *out = NULL; return CM_COM_BAD; }
static int32_t __stdcall cm_uia_at_point(CmFace *f, double x, double y, void **out) {
    CmWindow *w;
    *out = NULL;
    if (!cm_uia_node(f->of, &w)) return CM_COM_GONE;
    void *hwnd = w->hwnd;
    cm_reader_let_go();
    CmPoint at = cm_uia_corner(hwnd);
    CmNode *n = cm_uia_node(f->of, &w);
    if (!n) return CM_COM_GONE;
    int32_t i = n->text ? cm_byte_there(n->text, (float)(x - at.x), (float)(y - at.y)) : 0;
    cm_reader_let_go();
    *out = cm_range(f->of->window, f->of->id, i, i);
    return CM_COM_OK;
}
static int32_t __stdcall cm_uia_all(CmFace *f, void **out) { *out = cm_range(f->of->window, f->of->id, 0, 0x7FFFFFFF); return CM_COM_OK; }
static int32_t __stdcall cm_uia_selections(CmFace *f, int32_t *out) { (void)f; *out = 1; return CM_COM_OK; }

/* The text of a part of a text, with the lock held. The text can be another one than when the part was made. */
static CmPartText *cm_range_text(CmObject *o, CmWindow **w) {
    CmNode *n = cm_uia_node(o, w);
    if (!n) return NULL;
    CmPartText *t = n->text;
    if (!t) { cm_reader_let_go(); return NULL; }
    if (o->end > t->size) o->end = t->size;
    if (o->start > o->end) o->start = o->end;
    while (o->start > 0 && o->start < t->size && cm_inner_byte(t->text[o->start])) o->start--;
    while (o->end < t->size && cm_inner_byte(t->text[o->end])) o->end++;
    return t;
}
#define CM_RANGE CmWindow *w; CmObject *o = f->of; CmPartText *t = cm_range_text(o, &w); if (!t) return CM_COM_GONE
static int32_t cm_uia_unit(int32_t unit) { return unit == 0 ? CM_BY_CHARACTER : unit == 2 ? CM_BY_WORD : unit == 3 ? CM_BY_LINE : unit == 4 ? CM_BY_PARAGRAPH : CM_BY_ALL; }

static int32_t __stdcall cm_range_copy(CmFace *f, void **out) { *out = cm_range(f->of->window, f->of->id, f->of->start, f->of->end); return CM_COM_OK; }
static int32_t __stdcall cm_range_same(CmFace *f, CmFace *other, int32_t *out) {
    const CmObject *a = f->of, *b = other->of;
    *out = a->window == b->window && a->id == b->id && a->start == b->start && a->end == b->end;
    return CM_COM_OK;
}
static int32_t __stdcall cm_range_compare(CmFace *f, int32_t end, CmFace *other, int32_t other_end, int32_t *out) {
    CM_RANGE;
    if (other->of->end > t->size) other->of->end = t->size;
    cm_reader_let_go();
    *out = (end ? o->end : o->start) - (other_end ? other->of->end : other->of->start);
    return CM_COM_OK;
}
static int32_t __stdcall cm_range_expand(CmFace *f, int32_t unit) {
    CM_RANGE;
    cm_around(t, o->start, cm_uia_unit(unit), &o->start, &o->end);
    cm_reader_let_go();
    return CM_COM_OK;
}
static int32_t __stdcall cm_range_find_look(CmFace *f, int32_t id, CmVariant v, int back, void **out) { (void)f; (void)id; (void)v; (void)back; *out = NULL; return CM_COM_OK; }
static char cm_small(char c, int ignore) { return ignore && c >= 'A' && c <= 'Z' ? (char)(c + 32) : c; }
static int32_t __stdcall cm_range_find(CmFace *f, const wchar_t *text, int back, int ignore, void **out) {
    *out = NULL;
    CM_RANGE;
    char *s = cm_from_wide(text);
    int32_t size = (int32_t)strlen(s), found = -1;
    for (int32_t i = o->start; size > 0 && i + size <= o->end && (back || found < 0); i++) {
        int32_t k = 0;
        while (k < size && cm_small(t->text[i + k], ignore) == cm_small(s[k], ignore)) k++;
        if (k == size) found = i;
    }
    cm_reader_let_go();
    free(s);
    if (found >= 0) *out = cm_range(o->window, o->id, found, found + size);
    return CM_COM_OK;
}
static int32_t __stdcall cm_range_look(CmFace *f, int32_t id, CmVariant *out) {
    memset(out, 0, sizeof *out);
    CM_RANGE;
    (void)t;
    bool fixed = (cm_node(&w->reader->tree, o->id)->p.state & CM_P_FIXED) != 0;
    cm_reader_let_go();
    if (id == 40015) { *out = cm_var_bool(fixed); return CM_COM_OK; }
    out->type = CM_VT_OBJECT;
    return cm_uia.UiaGetReservedNotSupportedValue(&out->is.p);
}
static int32_t __stdcall cm_range_boxes(CmFace *f, void **out) {
    *out = NULL;
    CM_RANGE;
    void *hwnd = w->hwnd;
    int32_t n = 0;
    double *all = malloc(((size_t)t->lines * 4 + 1) * sizeof *all);
    if (!all) abort();
    for (int32_t k = 0; k < t->lines && o->start < o->end; k++) {
        float box[4];
        /* The end of a line belongs to what comes after it. */
        if (o->end == t->line[k].start || !cm_range_box(t, &t->line[k], o->start, o->end, box)) continue;
        for (int i = 0; i < 4; i++) all[n++] = box[i];
    }
    cm_reader_let_go();
    CmPoint at = cm_uia_corner(hwnd);
    void *a = cm_uia.SafeArrayCreateVector(CM_VT_FLOAT, 0, (uint32_t)n);
    for (int32_t i = 0; i < n; i++) {
        double d = all[i] + (i % 4 == 0 ? at.x : i % 4 == 1 ? at.y : 0);
        cm_uia.SafeArrayPutElement(a, &i, &d);
    }
    free(all);
    *out = a;
    return CM_COM_OK;
}
static int32_t __stdcall cm_range_in(CmFace *f, void **out) { *out = &cm_object(f->of->window, f->of->id)->face[CM_F_SIMPLE]; return CM_COM_OK; }
static int32_t __stdcall cm_range_words(CmFace *f, int32_t most, wchar_t **out) {
    *out = NULL;
    CM_RANGE;
    wchar_t *all = cm_bstr(t->text + o->start, o->end - o->start);
    cm_reader_let_go();
    uint32_t size = 0;
    while (most >= 0 && all && size < (uint32_t)most && all[size]) size++;
    if (most >= 0 && all && all[size]) {
        *out = cm_uia.SysAllocStringLen(all, size);
        cm_uia.SysFreeString(all);
    } else *out = all;
    return CM_COM_OK;
}
/* One unit on or back from a place. */
static int32_t cm_unit_on(const CmPartText *t, int32_t i, int32_t by) { if (i < t->size) do i = cm_after(t, i); while (!cm_starts(t, i, by)); return i; }
static int32_t cm_unit_back(const CmPartText *t, int32_t i, int32_t by) { if (i > 0) do i = cm_before(t, i); while (!cm_starts(t, i, by)); return i; }
static int32_t __stdcall cm_range_move(CmFace *f, int32_t unit, int32_t count, int32_t *out) {
    *out = 0;
    CM_RANGE;
    int32_t by = cm_uia_unit(unit), i = o->start, end;
    bool empty = o->start == o->end, last_line = (by == CM_BY_LINE || by == CM_BY_PARAGRAPH) && t->size > 0 && t->text[t->size - 1] == '\n';
    if (!empty) cm_around(t, i, by, &i, &end);
    for (; count > 0; count--) {
        int32_t to = cm_unit_on(t, i, by);
        /* Something is not moved behind the last of its kind. */
        if (to == i || (to == t->size && !empty && !last_line)) break;
        i = to;
        ++*out;
    }
    for (; count < 0 && i > 0; count++) { i = cm_unit_back(t, i, by); --*out; }
    o->start = o->end = i;
    if (!empty) cm_around(t, i, by, &o->start, &o->end);
    cm_reader_let_go();
    return CM_COM_OK;
}
static int32_t __stdcall cm_range_move_end(CmFace *f, int32_t end, int32_t unit, int32_t count, int32_t *out) {
    *out = 0;
    CM_RANGE;
    int32_t by = cm_uia_unit(unit), i = end ? o->end : o->start;
    for (; count > 0 && i < t->size; count--) { i = cm_unit_on(t, i, by); ++*out; }
    for (; count < 0 && i > 0; count++) { i = cm_unit_back(t, i, by); --*out; }
    if (end) { o->end = i; if (o->start > i) o->start = i; } else { o->start = i; if (o->end < i) o->end = i; }
    cm_reader_let_go();
    return CM_COM_OK;
}
static int32_t __stdcall cm_range_move_to(CmFace *f, int32_t end, CmFace *other, int32_t other_end) {
    int32_t i = other_end ? other->of->end : other->of->start;
    CmObject *o = f->of;
    if (end) { o->end = i; if (o->start > i) o->start = i; } else { o->start = i; if (o->end < i) o->end = i; }
    return CM_COM_OK;
}
static int32_t __stdcall cm_range_select(CmFace *f) {
    CM_RANGE;
    (void)t;
    cm_reader_let_go();
    return cm_uia_want_range(o, o->start, o->end);
}
static int32_t __stdcall cm_range_show(CmFace *f, int top) { (void)top; return cm_uia_want(f->of, CM_ASK_SHOW, ""); }
static int32_t __stdcall cm_range_parts(CmFace *f, void **out) { (void)f; *out = cm_one_object(NULL); return CM_COM_OK; }

static const CmCodeAt cm_simple_functions[] = { CM_COM_START, (CmCodeAt)cm_uia_options, (CmCodeAt)cm_uia_pattern, (CmCodeAt)cm_uia_property, (CmCodeAt)cm_uia_host };
static const CmCodeAt cm_fragment_functions[] = {
    CM_COM_START, (CmCodeAt)cm_uia_go, (CmCodeAt)cm_uia_number, (CmCodeAt)cm_uia_box, (CmCodeAt)cm_uia_roots, (CmCodeAt)cm_uia_focus, (CmCodeAt)cm_uia_root
};
static const CmCodeAt cm_root_functions[] = { CM_COM_START, (CmCodeAt)cm_uia_there, (CmCodeAt)cm_uia_get_focus };
static const CmCodeAt cm_invoke_functions[] = { CM_COM_START, (CmCodeAt)cm_uia_click };
static const CmCodeAt cm_toggle_functions[] = { CM_COM_START, (CmCodeAt)cm_uia_click, (CmCodeAt)cm_uia_toggled };
static const CmCodeAt cm_value_functions[] = { CM_COM_START, (CmCodeAt)cm_uia_set_value, (CmCodeAt)cm_uia_value, (CmCodeAt)cm_uia_fixed };
static const CmCodeAt cm_number_functions[] = {
    CM_COM_START, (CmCodeAt)cm_uia_set_number, (CmCodeAt)cm_uia_now, (CmCodeAt)cm_uia_fixed, (CmCodeAt)cm_uia_high, (CmCodeAt)cm_uia_low, (CmCodeAt)cm_uia_big_step, (CmCodeAt)cm_uia_step
};
static const CmCodeAt cm_item_functions[] = {
    CM_COM_START, (CmCodeAt)cm_uia_click, (CmCodeAt)cm_uia_cannot, (CmCodeAt)cm_uia_cannot, (CmCodeAt)cm_uia_is_chosen, (CmCodeAt)cm_uia_chosen_in
};
static const CmCodeAt cm_expand_functions[] = { CM_COM_START, (CmCodeAt)cm_uia_open, (CmCodeAt)cm_uia_close, (CmCodeAt)cm_uia_is_open };
static const CmCodeAt cm_scroll_functions[] = { CM_COM_START, (CmCodeAt)cm_uia_show };
static const CmCodeAt cm_text_functions[] = {
    CM_COM_START, (CmCodeAt)cm_uia_selection, (CmCodeAt)cm_uia_visible, (CmCodeAt)cm_uia_of_child, (CmCodeAt)cm_uia_at_point, (CmCodeAt)cm_uia_all, (CmCodeAt)cm_uia_selections
};
static const CmCodeAt *const cm_face_functions[CM_F_COUNT] = {
    cm_simple_functions, cm_fragment_functions, cm_root_functions, cm_invoke_functions, cm_toggle_functions, cm_value_functions, cm_number_functions, cm_item_functions, cm_expand_functions,
    cm_scroll_functions, cm_text_functions
};
static const CmCodeAt cm_range_functions[21] = {
    CM_COM_START, (CmCodeAt)cm_range_copy, (CmCodeAt)cm_range_same, (CmCodeAt)cm_range_compare, (CmCodeAt)cm_range_expand, (CmCodeAt)cm_range_find_look, (CmCodeAt)cm_range_find,
    (CmCodeAt)cm_range_look, (CmCodeAt)cm_range_boxes, (CmCodeAt)cm_range_in, (CmCodeAt)cm_range_words, (CmCodeAt)cm_range_move, (CmCodeAt)cm_range_move_end, (CmCodeAt)cm_range_move_to,
    (CmCodeAt)cm_range_select, (CmCodeAt)cm_uia_cannot, (CmCodeAt)cm_uia_cannot, (CmCodeAt)cm_range_show, (CmCodeAt)cm_range_parts
};

/* ---- telling what is different ---- */

/* These call others, so the lock is free. */
static void cm_uia_event(int32_t window, int64_t id, int32_t event) {
    CmObject *o = cm_object(window, id);
    cm_uia.UiaRaiseAutomationEvent(&o->face[0], event);
    cm_com_drop(&o->face[0]);
}
static void cm_uia_differs(CmWindow *w, const CmNode *was, const CmNode *now, int32_t property) {
    CmVariant a = cm_uia_value_of(w, was, property), b = cm_uia_value_of(w, now, property);
    CmObject *o = cm_object(w->reader->number, now->p.id);
    cm_uia.UiaRaiseAutomationPropertyChangedEvent(&o->face[0], property, a, b);
    if (a.type == CM_VT_TEXT) cm_uia.SysFreeString(a.is.p);
    if (b.type == CM_VT_TEXT) cm_uia.SysFreeString(b.is.p);
    cm_com_drop(&o->face[0]);
}
static void cm_uia_other_children(int32_t window, int64_t id) {
    CmObject *o = cm_object(window, id);
    cm_uia.UiaRaiseStructureChangedEvent(&o->face[0], 2, NULL, 0);
    cm_com_drop(&o->face[0]);
}
static void cm_uia_where(CmWindow *w) {
    CmReader *r = w->reader;
    int64_t id = 0;
    for (int32_t i = 1; w->in_front && i < r->tree.count; i++) if (r->tree.nodes[i].p.state & CM_P_FOCUSED) id = r->tree.nodes[i].p.id;
    if (id == r->focus) return;
    r->focus = id;
    if (id) cm_uia_event(r->number, id, 20005);
}
static void cm_reader_changed(CmWindow *w, const CmTree *old) {
    CmReader *r = w->reader;
    const CmTree *now = &r->tree;
    if (!r->on || !cm_uia.UiaClientsAreListening()) return;
    if (!r->shown) {
        r->shown = true;
        cm_uia_other_children(r->number, 0);
        cm_uia_where(w);
        return;
    }
    /* Which parts have other children. Each is told once. */
    for (int32_t i = 0; i < now->count; i++) {
        const CmNode *n = &now->nodes[i], *was = cm_node(old, n->p.id);
        if (!was) continue;
        bool same = n->count == was->count;
        for (int32_t a = n->first, b = was->first; same && a >= 0; a = now->nodes[a].next, b = old->nodes[b].next) same = now->nodes[a].p.id == old->nodes[b].p.id;
        if (!same) cm_uia_other_children(r->number, n->p.id);
    }
    for (int32_t i = 1; i < now->count; i++) {
        const CmNode *n = &now->nodes[i], *was = cm_node(old, n->p.id);
        if (!was) {
            if (n->p.role == CM_R_MENU) cm_uia_event(r->number, n->p.id, 20003);
            if (n->p.role == CM_R_DIALOG) cm_uia_event(r->number, n->p.id, 20016);
            continue;
        }
        int32_t other = n->p.state ^ was->p.state;
        if (strcmp(n->name, was->name) != 0) cm_uia_differs(w, was, n, 30005);
        if (strcmp(n->value, was->value) != 0 && cm_uia_can(n, CM_F_VALUE)) cm_uia_differs(w, was, n, 30045);
        if ((n->p.state & CM_P_NUMBER) && n->p.now != was->p.now) cm_uia_differs(w, was, n, 30047);
        if (other & CM_P_OFF) cm_uia_differs(w, was, n, 30010);
        if ((other & CM_P_OPEN) && (n->p.state & CM_P_OPENS)) cm_uia_differs(w, was, n, 30070);
        if ((other & CM_P_ON) && cm_uia_can(n, CM_F_TOGGLE)) cm_uia_differs(w, was, n, 30086);
        if (cm_uia_can(n, CM_F_ITEM) && (other & (n->p.role == CM_R_RADIO ? CM_P_ON : CM_P_CHOSEN))) {
            cm_uia_differs(w, was, n, 30079);
            if (n->p.state & (n->p.role == CM_R_RADIO ? CM_P_ON : CM_P_CHOSEN)) cm_uia_event(r->number, n->p.id, 20012);
        }
    }
    for (int32_t i = old->count - 1; i > 0; i--) if (old->nodes[i].p.role == CM_R_MENU && cm_node_at(now, old->nodes[i].p.id) < 0) { cm_uia_event(r->number, 0, 20007); break; }
    cm_uia_where(w);
    for (int32_t i = 1; i < now->count; i++) {
        const CmNode *n = &now->nodes[i], *was = n->text ? cm_node(old, n->p.id) : NULL;
        if (!was || !was->text) continue;
        const CmPartText *a = was->text, *b = n->text;
        if (a->text != b->text && (a->size != b->size || memcmp(a->text, b->text, (size_t)a->size) != 0)) {
            cm_uia_event(r->number, n->p.id, 20015);
            if (b->size < 4000) cm_uia_differs(w, was, n, 30045);
        }
        if (a->cursor != b->cursor || a->anchor != b->anchor) cm_uia_event(r->number, n->p.id, 20014);
    }
}
static void cm_reader_said(CmWindow *w, const char *text, bool urgent) {
    if (!cm_uia_notify) return;
    CmObject *o = cm_object(w->reader->number, 0);
    wchar_t *s = cm_bstr(text, (int32_t)strlen(text)), *id = cm_bstr("say", 3);
    cm_uia_notify(&o->face[0], 4, urgent ? 1 : 2, s, id);
    cm_uia.SysFreeString(s);
    cm_uia.SysFreeString(id);
    cm_com_drop(&o->face[0]);
}

/* The two messages that are for readers. */
static bool cm_reader_message(CmWindow *w, uint32_t m, uintptr_t wp, intptr_t lp, intptr_t *answer) {
    if (m == CM_UIA_MESSAGE) {
        char *s = (char *)lp;
        cm_window_texted(w, CM_EV_ASKED, cm_str_from_buf(s, strlen(s)), 0, 0);
        free(s);
        return true;
    }
    if (m == 0x0008 || m == 0x0007) { if (cm_reader_on(w)) { w->in_front = m == 0x0007; cm_uia_where(w); } return false; }
    /* Another number means the way before UI Automation, which Windows itself answers. */
    if (m != 0x003D || (int32_t)lp != -25 || !cm_uia_found()) return false;
    CmReader *r = cm_reader_of(w);
    if (!r->on) {
        cm_reader_hold();
        for (int i = 0; i < 64; i++) if (!cm_uia_windows[i]) { cm_uia_windows[i] = w; break; }
        cm_reader_let_go();
        r->on = true;
        /* The next picture comes with what is in it. */
        cm_event(w, (CmWinEvent){ .kind = CM_EV_SIZE, .a = w->width, .b = w->height });
    }
    CmObject *o = cm_object(r->number, 0);
    *answer = cm_uia.UiaReturnRawElementProvider(w->hwnd, wp, lp, &o->face[0]);
    cm_com_drop(&o->face[0]);
    return true;
}
static void cm_reader_gone(CmWindow *w) {
    /* Windows forgets what it had of this window. */
    if (w->reader->on) cm_uia.UiaReturnRawElementProvider(w->hwnd, 0, 0, NULL);
    cm_reader_hold();
    for (int i = 0; i < 64; i++) if (cm_uia_windows[i] == w) cm_uia_windows[i] = NULL;
    cm_reader_let_go();
}
#endif
