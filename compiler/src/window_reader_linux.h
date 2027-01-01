/* The part of `window_reader.h` for Linux: AT-SPI, which Orca and others use. A program answers questions about its parts
 * over D-Bus, and tells what is different. libdbus is on every desktop. Nothing happens here until the desktop says that
 * somebody uses a screen reader, and nothing at all without a D-Bus. */
#if !defined(_WIN32) && !defined(__APPLE__) && !defined(__ANDROID__)

typedef struct { const char *name, *message; unsigned flags; void *more; } CmBusError;
typedef struct { void *room[16]; } CmBusIter;
#define CM_DBUS(X) \
    X(void, error_init, (CmBusError *)) X(void, error_free, (CmBusError *)) X(void *, connection_open_private, (const char *, CmBusError *)) \
    X(uint32_t, bus_register, (void *, CmBusError *)) X(const char *, bus_get_unique_name, (void *)) X(void, connection_set_exit_on_disconnect, (void *, uint32_t)) \
    X(uint32_t, connection_get_unix_fd, (void *, int *)) X(uint32_t, connection_read_write, (void *, int)) X(void *, connection_pop_message, (void *)) \
    X(uint32_t, connection_send, (void *, void *, uint32_t *)) X(uint32_t, connection_has_messages_to_send, (void *)) X(uint32_t, connection_get_is_connected, (void *)) \
    X(void, connection_close, (void *)) X(void, connection_unref, (void *)) \
    X(void *, message_new_method_call, (const char *, const char *, const char *, const char *)) X(void *, message_new_method_return, (void *)) \
    X(void *, message_new_signal, (const char *, const char *, const char *)) X(void *, message_new_error, (void *, const char *, const char *)) \
    X(void, message_unref, (void *)) X(void, message_set_auto_start, (void *, uint32_t)) X(void, message_set_no_reply, (void *, uint32_t)) X(uint32_t, message_get_no_reply, (void *)) \
    X(int, message_get_type, (void *)) X(const char *, message_get_path, (void *)) X(const char *, message_get_interface, (void *)) X(const char *, message_get_member, (void *)) \
    X(uint32_t, message_get_reply_serial, (void *)) X(uint32_t, message_iter_init, (void *, CmBusIter *)) X(void, message_iter_init_append, (void *, CmBusIter *)) \
    X(uint32_t, message_iter_append_basic, (CmBusIter *, int, const void *)) X(uint32_t, message_iter_open_container, (CmBusIter *, int, const char *, CmBusIter *)) \
    X(uint32_t, message_iter_close_container, (CmBusIter *, CmBusIter *)) X(int, message_iter_get_arg_type, (CmBusIter *)) X(void, message_iter_get_basic, (CmBusIter *, void *)) \
    X(uint32_t, message_iter_next, (CmBusIter *)) X(void, message_iter_recurse, (CmBusIter *, CmBusIter *))
#define CM_DBUS_FIELD(ret, name, args) ret (*name) args;
static struct { CM_DBUS(CM_DBUS_FIELD) } cm_dbus;

/* The bus of the desktop, and the one that all readers and programs meet on. */
static struct {
    void *desktop, *bus;
    bool tried, wanted;
    int waits;
    uint32_t ask_status, ask_address, ask_embed;
    char name[256], up_name[256], up_path[256];
    int32_t id;
} cm_bus;

#define CM_AT_PATH "/org/a11y/atspi/accessible"
#define CM_AT_NULL "/org/a11y/atspi/null"

/* ---- writing and reading messages ---- */

static void cm_put_text(CmBusIter *i, const char *s) { cm_dbus.message_iter_append_basic(i, 's', &s); }
static void cm_put_int(CmBusIter *i, int32_t n) { cm_dbus.message_iter_append_basic(i, 'i', &n); }
static void cm_put_count(CmBusIter *i, uint32_t n) { cm_dbus.message_iter_append_basic(i, 'u', &n); }
static void cm_put_bool(CmBusIter *i, bool b) { uint32_t n = b; cm_dbus.message_iter_append_basic(i, 'b', &n); }
static void cm_put_float(CmBusIter *i, double d) { cm_dbus.message_iter_append_basic(i, 'd', &d); }
/* A text that goes from one byte to another. */
static void cm_put_part(CmBusIter *i, const char *s, int32_t from, int32_t to) {
    char *own = malloc((size_t)(to - from) + 1);
    if (!own) abort();
    int32_t n = 0;
    for (int32_t k = from; k < to; k++) own[n++] = s[k] ? s[k] : ' ';
    own[n] = 0;
    cm_put_text(i, own);
    free(own);
}
static void cm_put_ref(CmBusIter *i, const char *name, const char *path) {
    CmBusIter s;
    cm_dbus.message_iter_open_container(i, 'r', NULL, &s);
    cm_put_text(&s, name);
    cm_dbus.message_iter_append_basic(&s, 'o', &path);
    cm_dbus.message_iter_close_container(i, &s);
}
static void cm_bus_path(char *to, size_t room, CmWindow *w, int64_t id) {
    if (id == 0) snprintf(to, room, CM_AT_PATH "/w%d", (int)w->reader->number);
    else snprintf(to, room, CM_AT_PATH "/w%d/%" PRIu64, (int)w->reader->number, (uint64_t)id);
}
static void cm_put_node(CmBusIter *i, CmWindow *w, const CmNode *n) {
    char path[128];
    if (!n) { cm_put_ref(i, "", CM_AT_NULL); return; }
    cm_bus_path(path, sizeof path, w, n->p.id);
    cm_put_ref(i, cm_bus.name, path);
}
/* The next thing in a message, if it is of that type. */
static bool cm_get(CmBusIter *i, int type, void *to) {
    if (cm_dbus.message_iter_get_arg_type(i) != type) return false;
    cm_dbus.message_iter_get_basic(i, to);
    cm_dbus.message_iter_next(i);
    return true;
}
static int32_t cm_get_int(CmBusIter *i, int type) { int32_t n = 0; cm_get(i, type, &n); return n; }
static const char *cm_get_text(CmBusIter *i) { const char *s = ""; cm_get(i, 's', &s); return s; }
static uint32_t cm_bus_send(void *bus, void *message) {
    uint32_t serial = 0;
    cm_dbus.connection_send(bus, message, &serial);
    cm_dbus.message_unref(message);
    return serial;
}

/* ---- what the parts are for AT-SPI ---- */

/* The numbers of `AtspiRole` and `AtspiStateType`, in the order of `CM_R_…`. */
static const uint8_t cm_at_roles[CM_R_COUNT] = { 23, 29, 83, 43, 7, 62, 44, 88, 51, 52, 42, 27, 99, 79, 40, 33, 35, 11, 31, 32, 38, 37, 65, 91, 16, 54 };
static const char *const cm_at_names[CM_R_COUNT] = {
    "frame", "label", "heading", "button", "check box", "toggle button", "radio button", "link", "slider", "spin button", "progress bar", "image", "grouping", "entry", "password text",
    "menu", "menu item", "combo box", "list", "list item", "page tab list", "page tab", "tree", "tree item", "dialog", "status bar"
};
enum {
    CM_AS_ACTIVE = 1, CM_AS_CHECKED = 4, CM_AS_COLLAPSED = 5, CM_AS_EDITABLE = 7, CM_AS_ENABLED = 8, CM_AS_EXPANDABLE = 9, CM_AS_EXPANDED = 10, CM_AS_FOCUSABLE = 11, CM_AS_FOCUSED = 12,
    CM_AS_MODAL = 16, CM_AS_LINES = 17, CM_AS_PRESSED = 20, CM_AS_SELECTABLE = 22, CM_AS_SELECTED = 23, CM_AS_SENSITIVE = 24, CM_AS_SHOWING = 25, CM_AS_ONE_LINE = 26, CM_AS_VISIBLE = 30,
    CM_AS_TEXT = 38, CM_AS_CHECKABLE = 41, CM_AS_READ_ONLY = 43
};
static const struct { int8_t number; const char *name; } cm_at_states[] = {
    { CM_AS_ACTIVE, "active" }, { CM_AS_CHECKED, "checked" }, { CM_AS_COLLAPSED, "collapsed" }, { CM_AS_EDITABLE, "editable" }, { CM_AS_ENABLED, "enabled" }, { CM_AS_EXPANDED, "expanded" },
    { CM_AS_PRESSED, "pressed" }, { CM_AS_SELECTED, "selected" }, { CM_AS_SENSITIVE, "sensitive" }, { CM_AS_SHOWING, "showing" }, { CM_AS_READ_ONLY, "read-only" }
};
/* Everything but where the keyboard is, which is told in an order of its own. */
static uint64_t cm_at_state(const CmWindow *w, const CmNode *n) {
#define CM_AT(on, state) ((on) ? (uint64_t)1 << (state) : 0)
    int32_t s = n->p.state, r = n->p.role;
    if (n->p.id == 0) return CM_AT(w->in_front, CM_AS_ACTIVE) | CM_AT(1, CM_AS_ENABLED) | CM_AT(1, CM_AS_SENSITIVE) | CM_AT(1, CM_AS_SHOWING) | CM_AT(1, CM_AS_VISIBLE);
    bool text = s & CM_P_TEXT, checks = r == CM_R_CHECK || r == CM_R_RADIO, on = s & CM_P_ON;
    return CM_AT(!(s & CM_P_OFF), CM_AS_ENABLED) | CM_AT(!(s & CM_P_OFF), CM_AS_SENSITIVE) | CM_AT(1, CM_AS_VISIBLE) | CM_AT(!(s & CM_P_OUT), CM_AS_SHOWING)
        | CM_AT(s & CM_P_FOCUSABLE, CM_AS_FOCUSABLE) | CM_AT(checks, CM_AS_CHECKABLE) | CM_AT(checks && on, CM_AS_CHECKED) | CM_AT(!checks && on, CM_AS_PRESSED)
        | CM_AT(s & CM_P_CAN_CHOOSE, CM_AS_SELECTABLE) | CM_AT(s & CM_P_CHOSEN, CM_AS_SELECTED) | CM_AT(s & CM_P_OPENS, CM_AS_EXPANDABLE)
        | CM_AT((s & CM_P_OPENS) && (s & CM_P_OPEN), CM_AS_EXPANDED) | CM_AT((s & CM_P_OPENS) && !(s & CM_P_OPEN), CM_AS_COLLAPSED) | CM_AT(s & CM_P_MODAL, CM_AS_MODAL)
        | CM_AT(text && (s & CM_P_LINES), CM_AS_LINES) | CM_AT(text && !(s & CM_P_LINES), CM_AS_ONE_LINE) | CM_AT(text && !(s & CM_P_FIXED), CM_AS_EDITABLE)
        | CM_AT(text && (s & CM_P_FIXED), CM_AS_READ_ONLY) | CM_AT(text, CM_AS_TEXT);
#undef CM_AT
}
static bool cm_at_focused(const CmWindow *w, const CmNode *n) { return w->in_front && (n->p.state & CM_P_FOCUSED); }
static const CmNode *cm_focus_of(const CmTree *t) {
    for (int32_t i = 1; i < t->count; i++) if (t->nodes[i].p.state & CM_P_FOCUSED) return &t->nodes[i];
    return NULL;
}

/* ---- telling what is different ---- */

static void cm_signal(CmWindow *w, int64_t id, const char *interface, const char *name, const char *detail, int32_t a, int32_t b, char sort, const void *what, int32_t size) {
    char path[128];
    cm_bus_path(path, sizeof path, w, id);
    void *m = cm_dbus.message_new_signal(path, interface, name);
    CmBusIter i, v;
    cm_dbus.message_iter_init_append(m, &i);
    cm_put_text(&i, detail);
    cm_put_int(&i, a);
    cm_put_int(&i, b);
    const char types[2] = { sort == 'r' ? 0 : sort, 0 };
    cm_dbus.message_iter_open_container(&i, 'v', sort == 'r' ? "(so)" : types, &v);
    if (sort == 'r') cm_put_node(&v, w, what); else if (sort == 's') cm_put_part(&v, what, 0, size); else if (sort == 'd') cm_put_float(&v, *(const double *)what); else cm_put_int(&v, 0);
    cm_dbus.message_iter_close_container(&i, &v);
    cm_dbus.message_iter_open_container(&i, 'a', "{sv}", &v);
    cm_dbus.message_iter_close_container(&i, &v);
    cm_bus_send(cm_bus.bus, m);
}
#define CM_AT_OBJECT "org.a11y.atspi.Event.Object"
static void cm_signal_state(CmWindow *w, int64_t id, const char *state, bool on) { cm_signal(w, id, CM_AT_OBJECT, "StateChanged", state, on, 0, 'i', NULL, 0); }

static void cm_text_changed(CmWindow *w, const CmNode *now, const CmNode *was) {
    const CmPartText *a = was->text, *b = now->text;
    int64_t id = now->p.id;
    if (a->text != b->text && (a->size != b->size || memcmp(a->text, b->text, (size_t)a->size) != 0)) {
        int32_t least = a->size < b->size ? a->size : b->size, same = 0, after = 0;
        while (same < least && a->text[same] == b->text[same]) same++;
        while (after < least - same && a->text[a->size - 1 - after] == b->text[b->size - 1 - after]) after++;
        while (same > 0 && (cm_inner_byte(a->text[same]) || cm_inner_byte(b->text[same]))) same--;
        while (after > 0 && (cm_inner_byte(a->text[a->size - after]) || cm_inner_byte(b->text[b->size - after]))) after--;
        int32_t at = cm_chars(a->text, same), gone = a->size - after - same, came = b->size - after - same;
        if (gone > 0) cm_signal(w, id, CM_AT_OBJECT, "TextChanged", "delete", at, cm_chars(a->text + same, gone), 's', a->text + same, gone);
        if (came > 0) cm_signal(w, id, CM_AT_OBJECT, "TextChanged", "insert", at, cm_chars(b->text + same, came), 's', b->text + same, came);
    }
    if (a->cursor != b->cursor) cm_signal(w, id, CM_AT_OBJECT, "TextCaretMoved", "", cm_chars(b->text, b->cursor), 0, 'i', NULL, 0);
    if ((a->cursor != a->anchor || b->cursor != b->anchor) && (a->cursor != b->cursor || a->anchor != b->anchor)) cm_signal(w, id, CM_AT_OBJECT, "TextSelectionChanged", "", 0, 0, 'i', NULL, 0);
}

/* Where the keyboard is. */
static void cm_bus_focus(CmWindow *w, const CmTree *old) {
    CmReader *r = w->reader;
    if (w->in_front != r->in_front) {
        r->in_front = w->in_front;
        if (!w->in_front && r->focus) { cm_signal_state(w, r->focus, "focused", false); r->focus = 0; }
        cm_signal(w, 0, "org.a11y.atspi.Event.Window", w->in_front ? "Activate" : "Deactivate", "", 0, 0, 's', r->title ? r->title : "", r->title ? (int32_t)strlen(r->title) : 0);
        cm_signal_state(w, 0, "active", w->in_front);
    }
    const CmNode *f = w->in_front ? cm_focus_of(&r->tree) : NULL;
    int64_t id = f ? f->p.id : 0;
    if (id == r->focus) return;
    if (r->focus && (!old || cm_node(old, r->focus)) && cm_node(&r->tree, r->focus)) cm_signal_state(w, r->focus, "focused", false);
    r->focus = id;
    if (id) cm_signal_state(w, id, "focused", true);
}

static void cm_reader_changed(CmWindow *w, const CmTree *old) {
    CmReader *r = w->reader;
    const CmTree *now = &r->tree;
    if (!r->on || !cm_bus.bus) return;
    if (!r->shown) {
        /* The window is there for readers once it has something to tell. */
        r->shown = true;
        void *m = cm_dbus.message_new_signal(CM_AT_PATH "/root", CM_AT_OBJECT, "ChildrenChanged");
        CmBusIter i, v;
        cm_dbus.message_iter_init_append(m, &i);
        cm_put_text(&i, "add");
        cm_put_int(&i, 0);
        cm_put_int(&i, 0);
        cm_dbus.message_iter_open_container(&i, 'v', "(so)", &v);
        cm_put_node(&v, w, &now->nodes[0]);
        cm_dbus.message_iter_close_container(&i, &v);
        cm_dbus.message_iter_open_container(&i, 'a', "{sv}", &v);
        cm_dbus.message_iter_close_container(&i, &v);
        cm_bus_send(cm_bus.bus, m);
        cm_signal(w, 0, "org.a11y.atspi.Event.Window", "Create", "", 0, 0, 's', r->title ? r->title : "", r->title ? (int32_t)strlen(r->title) : 0);
        r->in_front = false;
        cm_bus_focus(w, old);
        return;
    }
    for (int32_t i = old->count - 1; i > 0; i--) {
        const CmNode *n = &old->nodes[i];
        if (cm_node_at(now, n->p.id) >= 0) continue;
        if (cm_node_at(now, n->p.parent) >= 0) cm_signal(w, n->p.parent, CM_AT_OBJECT, "ChildrenChanged", "remove", n->place, 0, 'r', n, 0);
        if (n->p.id == r->focus) r->focus = 0;
    }
    for (int32_t i = 1; i < now->count; i++) {
        const CmNode *n = &now->nodes[i], *was = cm_node(old, n->p.id);
        /* What is in something new comes with it. */
        if (!was) { if (cm_node_at(old, n->p.parent) >= 0) cm_signal(w, n->p.parent, CM_AT_OBJECT, "ChildrenChanged", "add", n->place, 0, 'r', n, 0); continue; }
        if (strcmp(n->name, was->name) != 0) cm_signal(w, n->p.id, CM_AT_OBJECT, "PropertyChange", "accessible-name", 0, 0, 's', n->name, (int32_t)strlen(n->name));
        if ((n->p.state & CM_P_NUMBER) && n->p.now != was->p.now) cm_signal(w, n->p.id, CM_AT_OBJECT, "PropertyChange", "accessible-value", 0, 0, 'd', &n->p.now, 0);
        uint64_t a = cm_at_state(w, was), b = cm_at_state(w, n);
        for (size_t k = 0; a != b && k < sizeof cm_at_states / sizeof *cm_at_states; k++) {
            uint64_t bit = (uint64_t)1 << cm_at_states[k].number;
            if ((a ^ b) & bit) cm_signal_state(w, n->p.id, cm_at_states[k].name, (b & bit) != 0);
        }
    }
    cm_bus_focus(w, old);
    for (int32_t i = 1; i < now->count; i++) {
        const CmNode *n = &now->nodes[i], *was = n->text ? cm_node(old, n->p.id) : NULL;
        if (was && was->text) cm_text_changed(w, n, was);
        /* What is chosen in a list that is closed again. */
        was = n->p.role == CM_R_COMBO ? cm_node(old, n->p.id) : NULL;
        if (!was || strcmp(was->value, n->value) == 0) continue;
        int32_t a = (int32_t)strlen(was->value), b = (int32_t)strlen(n->value);
        cm_signal(w, n->p.id, CM_AT_OBJECT, "TextChanged", "delete", 0, cm_chars(was->value, a), 's', was->value, a);
        cm_signal(w, n->p.id, CM_AT_OBJECT, "TextChanged", "insert", 0, cm_chars(n->value, b), 's', n->value, b);
    }
}
static void cm_reader_said(CmWindow *w, const char *text, bool urgent) {
    if (cm_bus.bus) cm_signal(w, 0, CM_AT_OBJECT, "Announcement", "", urgent ? 2 : 1, 0, 's', text, (int32_t)strlen(text));
}

static void cm_reader_gone(CmWindow *w) {
    if (!cm_bus.bus || !w->reader->shown) return;
    cm_signal(w, 0, "org.a11y.atspi.Event.Window", "Destroy", "", 0, 0, 's', "", 0);
    cm_signal_state(w, 0, "defunct", true);
    cm_dbus.connection_read_write(cm_bus.bus, 0);
}

/* ---- answering questions ---- */

/* What a path means: the program itself, or a part of a window. */
typedef struct { bool program; CmWindow *w; const CmNode *n; } CmBusAt;
static CmBusAt cm_bus_at(const char *path) {
    CmBusAt at = { 0 };
    size_t head = sizeof CM_AT_PATH;
    if (!path || strncmp(path, CM_AT_PATH "/", head) != 0) return at;
    if (strcmp(path + head, "root") == 0) { at.program = true; return at; }
    int number = 0;
    uint64_t id = 0;
    if (sscanf(path + head, "w%d/%" SCNu64, &number, &id) < 1) return at;
    for (int i = 0; i < 64; i++) {
        CmWindow *w = cm_windows[i];
        if (!w || !w->reader || w->reader->number != number) continue;
        at.n = cm_node(&w->reader->tree, (int64_t)id);
        at.w = at.n ? w : NULL;
    }
    return at;
}
static int32_t cm_bus_windows(int32_t place, CmWindow **out) {
    int32_t n = 0;
    for (int i = 0; i < 64; i++) if (cm_windows[i] && cm_windows[i]->reader && cm_windows[i]->reader->shown) { if (n == place && out) *out = cm_windows[i]; n++; }
    return n;
}
/* Where a window is on the screen, or nothing for the two kinds of places that are not on the screen. */
static void cm_bus_corner(const CmBusAt *at, uint32_t kind, float *x, float *y) {
    int sx = 0, sy = 0;
    CmXid child;
    if (kind == 0) cm_x.XTranslateCoordinates(cm_display, at->w->id, cm_x.XRootWindow(cm_display, cm_screen), 0, 0, &sx, &sy, &child);
    const CmNode *up = kind == 2 && at->n->up > 0 ? &at->w->reader->tree.nodes[at->n->up] : NULL;
    *x = (float)sx - (up ? up->p.x : 0);
    *y = (float)sy - (up ? up->p.y : 0);
}
static void cm_bus_box(const CmBusAt *at, float *box) {
    const CmPart *p = &at->n->p;
    box[0] = p->id ? p->x : 0;
    box[1] = p->id ? p->y : 0;
    box[2] = p->id ? p->w : (float)at->w->width;
    box[3] = p->id ? p->h : (float)at->w->height;
}
/* The innermost part at a place in the window. Later ones are above earlier ones. */
static const CmNode *cm_node_there(const CmWindow *w, float x, float y) {
    const CmTree *t = &w->reader->tree;
    const CmNode *best = NULL;
    for (int32_t i = 1; i < t->count; i++) {
        const CmPart *p = &t->nodes[i].p;
        if (!(p->state & CM_P_OUT) && x >= p->x && y >= p->y && x < p->x + p->w && y < p->y + p->h) best = &t->nodes[i];
    }
    return best;
}

/* The text of a part that can be walked through. A list that opens, and the like, has what it shows. */
static bool cm_bus_text(const CmNode *n, CmPartText *t) {
    if (n->text) { *t = *n->text; return true; }
    if (!n->value[0]) return false;
    memset(t, 0, sizeof *t);
    t->text = (char *)n->value;
    t->size = (int32_t)strlen(n->value);
    return true;
}
static bool cm_bus_has(const CmBusAt *at, const char *what) {
    if (strcmp(what, "Accessible") == 0) return true;
    if (at->program) return strcmp(what, "Application") == 0;
    if (strcmp(what, "Component") == 0) return true;
    const CmPart *p = &at->n->p;
    CmPartText t;
    if (strcmp(what, "Action") == 0) return p->state & CM_P_CLICKS;
    if (strcmp(what, "Value") == 0) return p->state & CM_P_NUMBER;
    if (strcmp(what, "Text") == 0) return p->id && cm_bus_text(at->n, &t);
    if (strcmp(what, "EditableText") == 0) return (p->state & CM_P_TEXT) && !(p->state & CM_P_FIXED);
    return false;
}
#define CM_AT_PLACE(at, n) (at)->w, (n) < 0 ? NULL : &(at)->w->reader->tree.nodes[n]

/* One property, as a variant if there is an `it`. */
static bool cm_bus_property(const CmBusAt *at, const char *interface, const char *name, CmBusIter *it) {
    CmBusIter v;
#define CM_PUT(type, call) { cm_dbus.message_iter_open_container(it, 'v', type, &v); call; cm_dbus.message_iter_close_container(it, &v); return true; }
    const CmNode *n = at->n;
    const char *title = at->w && at->w->reader->title ? at->w->reader->title : "";
    if (strcmp(interface, "Accessible") == 0) {
        if (strcmp(name, "Name") == 0) {
            if (!at->program) CM_PUT("s", cm_put_text(&v, n->p.id ? n->name : title))
            char path[4096];
            long size = (long)readlink("/proc/self/exe", path, sizeof path - 1);
            path[size > 0 ? size : 0] = 0;
            CM_PUT("s", cm_put_text(&v, strrchr(path, '/') ? strrchr(path, '/') + 1 : path))
        }
        if (strcmp(name, "Description") == 0 || strcmp(name, "HelpText") == 0) CM_PUT("s", cm_put_text(&v, ""))
        if (strcmp(name, "Locale") == 0) CM_PUT("s", cm_put_text(&v, ""))
        if (strcmp(name, "AccessibleId") == 0) {
            char id[32] = "";
            if (n) snprintf(id, sizeof id, "%" PRIu64, (uint64_t)n->p.id);
            CM_PUT("s", cm_put_text(&v, id))
        }
        if (strcmp(name, "ChildCount") == 0) CM_PUT("i", cm_put_int(&v, at->program ? cm_bus_windows(-1, NULL) : n->count))
        if (strcmp(name, "Parent") == 0) {
            if (at->program) CM_PUT("(so)", cm_put_ref(&v, cm_bus.up_name, cm_bus.up_path[0] ? cm_bus.up_path : CM_AT_NULL))
            if (n->up < 0) CM_PUT("(so)", cm_put_ref(&v, cm_bus.name, CM_AT_PATH "/root"))
            CM_PUT("(so)", cm_put_node(&v, CM_AT_PLACE(at, n->up)))
        }
    }
    if (strcmp(interface, "Application") == 0) {
        if (strcmp(name, "ToolkitName") == 0) CM_PUT("s", cm_put_text(&v, "CM"))
        if (strcmp(name, "Version") == 0 || strcmp(name, "ToolkitVersion") == 0) CM_PUT("s", cm_put_text(&v, ""))
        if (strcmp(name, "AtspiVersion") == 0) CM_PUT("s", cm_put_text(&v, "2.1"))
        if (strcmp(name, "InterfaceVersion") == 0) CM_PUT("u", cm_put_count(&v, 1))
        if (strcmp(name, "Id") == 0) CM_PUT("i", cm_put_int(&v, cm_bus.id))
    }
    if (strcmp(interface, "Action") == 0 && strcmp(name, "NActions") == 0) CM_PUT("i", cm_put_int(&v, 1))
    if (strcmp(interface, "Component") == 0 || strcmp(interface, "Action") == 0 || strcmp(interface, "EditableText") == 0) {
        if (strcmp(name, "version") == 0) CM_PUT("u", cm_put_count(&v, 1))
    }
    if (strcmp(interface, "Value") == 0) {
        if (strcmp(name, "MinimumValue") == 0) CM_PUT("d", cm_put_float(&v, n->p.low))
        if (strcmp(name, "MaximumValue") == 0) CM_PUT("d", cm_put_float(&v, n->p.high))
        if (strcmp(name, "MinimumIncrement") == 0) CM_PUT("d", cm_put_float(&v, n->p.step))
        if (strcmp(name, "CurrentValue") == 0) CM_PUT("d", cm_put_float(&v, n->p.now))
        if (strcmp(name, "Text") == 0) CM_PUT("s", cm_put_text(&v, n->value))
    }
    CmPartText t;
    if (strcmp(interface, "Text") == 0 && cm_bus_text(n, &t)) {
        if (strcmp(name, "CharacterCount") == 0) CM_PUT("i", cm_put_int(&v, cm_chars(t.text, t.size)))
        if (strcmp(name, "CaretOffset") == 0) CM_PUT("i", cm_put_int(&v, cm_chars(t.text, t.cursor)))
    }
    return false;
#undef CM_PUT
}

static void cm_bus_ask_number(const CmBusAt *at, double d) { char s[64]; snprintf(s, sizeof s, "%.17g", d); cm_reader_ask(at->w, CM_ASK_NUMBER, at->n->p.id, s); }
static void cm_bus_ask_range(const CmBusAt *at, int32_t from, int32_t to) { char s[64]; snprintf(s, sizeof s, "%d %d", (int)from, (int)to); cm_reader_ask(at->w, CM_ASK_SELECT, at->n->p.id, s); }

/* Puts a text in the place of a part of the one that is there. */
static void cm_bus_replace(const CmBusAt *at, const CmPartText *t, int32_t from, int32_t to, const char *more) {
    size_t size = strlen(more);
    char *all = malloc((size_t)t->size + size + 1);
    if (!all) abort();
    memcpy(all, t->text, (size_t)from);
    memcpy(all + from, more, size);
    memcpy(all + (size_t)from + size, t->text + to, (size_t)(t->size - to) + 1);
    cm_reader_ask(at->w, CM_ASK_TEXT, at->n->p.id, all);
    free(all);
}

/* The part of a text around, before or after a place. The numbers for how large it is are those of `AtspiTextBoundaryType`, or
 * of `AtspiTextGranularity` with `new_way`. */
static void cm_bus_part(CmBusIter *out, const CmPartText *t, int32_t offset, int32_t size, bool new_way, int32_t where) {
    static const uint8_t old_sizes[7] = { CM_BY_CHARACTER, CM_BY_WORD, CM_BY_WORD, CM_BY_PARAGRAPH, CM_BY_PARAGRAPH, CM_BY_LINE, CM_BY_LINE };
    static const uint8_t new_sizes[5] = { CM_BY_CHARACTER, CM_BY_WORD, CM_BY_PARAGRAPH, CM_BY_LINE, CM_BY_PARAGRAPH };
    int32_t by = new_way ? new_sizes[size >= 0 && size < 5 ? size : 0] : old_sizes[size >= 0 && size < 7 ? size : 0], from, to;
    cm_around(t, cm_char_byte(t->text, t->size, offset), by, &from, &to);
    if (where < 0) { if (from > 0) cm_around(t, cm_before(t, from), by, &from, &to); else to = from; }
    if (where > 0) { if (to < t->size) cm_around(t, to, by, &from, &to); else from = to; }
    cm_put_part(out, t->text, from, to);
    int32_t start = cm_chars(t->text, from);
    cm_put_int(out, start);
    cm_put_int(out, start + cm_chars(t->text + from, to - from));
}

static void cm_put_empty(CmBusIter *out, const char *type) {
    CmBusIter a;
    cm_dbus.message_iter_open_container(out, 'a', type, &a);
    cm_dbus.message_iter_close_container(out, &a);
}
static void cm_put_pair(CmBusIter *list, const char *key, const char *value) {
    CmBusIter e;
    cm_dbus.message_iter_open_container(list, 'e', NULL, &e);
    cm_put_text(&e, key);
    cm_put_text(&e, value);
    cm_dbus.message_iter_close_container(list, &e);
}
static void cm_put_box(CmBusIter *out, const float *box, float x, float y) {
    cm_put_int(out, (int32_t)(box[0] + x));
    cm_put_int(out, (int32_t)(box[1] + y));
    cm_put_int(out, (int32_t)box[2]);
    cm_put_int(out, (int32_t)box[3]);
}

#define CM_IS(name) (strcmp(member, name) == 0)
static bool cm_bus_accessible(const CmBusAt *at, const char *member, CmBusIter *in, CmBusIter *out) {
    CmBusIter a;
    CmWindow *w = NULL;
    const CmNode *n = at->n;
    if (CM_IS("GetChildAtIndex")) {
        int32_t i = cm_get_int(in, 'i');
        if (at->program) { cm_bus_windows(i, &w); cm_put_node(out, w, w ? &w->reader->tree.nodes[0] : NULL); } else cm_put_node(out, at->w, cm_child(&at->w->reader->tree, n, i));
    } else if (CM_IS("GetChildren")) {
        cm_dbus.message_iter_open_container(out, 'a', "(so)", &a);
        int32_t count = at->program ? cm_bus_windows(-1, NULL) : 0;
        for (int32_t i = 0; i < count; i++) { cm_bus_windows(i, &w); cm_put_node(&a, w, &w->reader->tree.nodes[0]); }
        for (int32_t i = n ? n->first : -1; i >= 0; i = at->w->reader->tree.nodes[i].next) cm_put_node(&a, CM_AT_PLACE(at, i));
        cm_dbus.message_iter_close_container(out, &a);
    } else if (CM_IS("GetIndexInParent")) {
        int32_t place = at->program ? -1 : n->place;
        for (int32_t i = 0, c = cm_bus_windows(-1, NULL); n && n->p.id == 0 && i < c; i++) { cm_bus_windows(i, &w); if (w == at->w) place = i; }
        cm_put_int(out, place);
    } else if (CM_IS("GetRelationSet")) cm_put_empty(out, "(ua(so))");
    else if (CM_IS("GetRole")) {
        /* A text of several lines is another thing than a field. */
        cm_put_count(out, at->program ? 75 : n->p.role == CM_R_EDIT && (n->p.state & CM_P_LINES) ? 61 : cm_at_roles[n->p.role]);
    } else if (CM_IS("GetRoleName") || CM_IS("GetLocalizedRoleName")) cm_put_text(out, at->program ? "application" : n->p.role == CM_R_EDIT && (n->p.state & CM_P_LINES) ? "text" : cm_at_names[n->p.role]);
    else if (CM_IS("GetState")) {
        uint64_t s = at->program ? 0 : cm_at_state(at->w, n) | (cm_at_focused(at->w, n) ? (uint64_t)1 << CM_AS_FOCUSED : 0);
        cm_dbus.message_iter_open_container(out, 'a', "u", &a);
        cm_put_count(&a, (uint32_t)s);
        cm_put_count(&a, (uint32_t)(s >> 32));
        cm_dbus.message_iter_close_container(out, &a);
    } else if (CM_IS("GetAttributes")) {
        char number[16];
        cm_dbus.message_iter_open_container(out, 'a', "{ss}", &a);
        cm_put_pair(&a, "toolkit", "CM");
        if (n && n->p.level > 0) { snprintf(number, sizeof number, "%d", (int)n->p.level); cm_put_pair(&a, "level", number); }
        if (n && n->p.of > 0) {
            snprintf(number, sizeof number, "%d", (int)n->p.at);
            cm_put_pair(&a, "posinset", number);
            snprintf(number, sizeof number, "%d", (int)n->p.of);
            cm_put_pair(&a, "setsize", number);
        }
        cm_dbus.message_iter_close_container(out, &a);
    } else if (CM_IS("GetApplication")) cm_put_ref(out, cm_bus.name, CM_AT_PATH "/root");
    else if (CM_IS("GetInterfaces")) {
        static const char *const all[] = { "Accessible", "Application", "Component", "Action", "Value", "Text", "EditableText" };
        cm_dbus.message_iter_open_container(out, 'a', "s", &a);
        for (size_t i = 0; i < sizeof all / sizeof *all; i++) {
            char name[64];
            snprintf(name, sizeof name, "org.a11y.atspi.%s", all[i]);
            if (cm_bus_has(at, all[i])) cm_put_text(&a, name);
        }
        cm_dbus.message_iter_close_container(out, &a);
    } else return false;
    return true;
}
static bool cm_bus_component(const CmBusAt *at, const char *member, CmBusIter *in, CmBusIter *out) {
    float box[4], x, y;
    cm_bus_box(at, box);
    if (CM_IS("GetExtents") || CM_IS("GetPosition")) {
        cm_bus_corner(at, (uint32_t)cm_get_int(in, 'u'), &x, &y);
        if (CM_IS("GetPosition")) { cm_put_int(out, (int32_t)(box[0] + x)); cm_put_int(out, (int32_t)(box[1] + y)); return true; }
        CmBusIter s;
        cm_dbus.message_iter_open_container(out, 'r', NULL, &s);
        cm_put_box(&s, box, x, y);
        cm_dbus.message_iter_close_container(out, &s);
    } else if (CM_IS("GetSize")) { cm_put_int(out, (int32_t)box[2]); cm_put_int(out, (int32_t)box[3]); }
    else if (CM_IS("Contains") || CM_IS("GetAccessibleAtPoint")) {
        float px = (float)cm_get_int(in, 'i'), py = (float)cm_get_int(in, 'i');
        cm_bus_corner(at, (uint32_t)cm_get_int(in, 'u'), &x, &y);
        px -= x;
        py -= y;
        bool inside = px >= box[0] && py >= box[1] && px < box[0] + box[2] && py < box[1] + box[3];
        if (CM_IS("Contains")) { cm_put_bool(out, inside); return true; }
        const CmNode *there = inside ? cm_node_there(at->w, px, py) : NULL;
        /* Only what is in this part counts, and the part itself if nothing is. */
        for (const CmNode *u = there; at->n->p.id != 0 && u != at->n; u = &at->w->reader->tree.nodes[u->up]) if (!u || u->up < 0) { there = NULL; break; }
        cm_put_node(out, at->w, there ? there : inside ? at->n : NULL);
    } else if (CM_IS("GetLayer")) cm_put_count(out, at->n->p.id ? 3 : 7);
    else if (CM_IS("GetMDIZOrder")) { int16_t z = 0; cm_dbus.message_iter_append_basic(out, 'n', &z); }
    else if (CM_IS("GetAlpha")) cm_put_float(out, 1);
    else if (CM_IS("GrabFocus")) {
        bool can = at->n->p.state & CM_P_FOCUSABLE;
        if (can) cm_reader_ask(at->w, CM_ASK_FOCUS, at->n->p.id, "");
        cm_put_bool(out, can);
    } else if (CM_IS("ScrollTo") || CM_IS("ScrollToPoint")) { cm_reader_ask(at->w, CM_ASK_SHOW, at->n->p.id, ""); cm_put_bool(out, true); }
    else return false;
    return true;
}
static bool cm_bus_action(const CmBusAt *at, const char *member, CmBusIter *in, CmBusIter *out) {
    int32_t r = at->n->p.role;
    const char *name = r == CM_R_CHECK || r == CM_R_SWITCH ? "toggle" : r == CM_R_LINK ? "jump" : at->n->p.state & CM_P_OPENS ? "expand or contract" : "click";
    if (CM_IS("GetName") || CM_IS("GetLocalizedName")) cm_put_text(out, name);
    else if (CM_IS("GetDescription") || CM_IS("GetKeyBinding")) cm_put_text(out, "");
    else if (CM_IS("GetActions")) {
        CmBusIter a, s;
        cm_dbus.message_iter_open_container(out, 'a', "(sss)", &a);
        cm_dbus.message_iter_open_container(&a, 'r', NULL, &s);
        cm_put_text(&s, name);
        cm_put_text(&s, "");
        cm_put_text(&s, "");
        cm_dbus.message_iter_close_container(&a, &s);
        cm_dbus.message_iter_close_container(out, &a);
    } else if (CM_IS("DoAction")) {
        bool can = cm_get_int(in, 'i') == 0 && !(at->n->p.state & CM_P_OFF);
        if (can) cm_reader_ask(at->w, CM_ASK_CLICK, at->n->p.id, "");
        cm_put_bool(out, can);
    } else return false;
    return true;
}
static bool cm_bus_words(const CmBusAt *at, const char *member, CmBusIter *in, CmBusIter *out) {
    CmPartText t;
    if (!cm_bus_text(at->n, &t)) return false;
    int32_t all = cm_chars(t.text, t.size), low = t.anchor < t.cursor ? t.anchor : t.cursor, high = t.anchor < t.cursor ? t.cursor : t.anchor;
    float box[4] = { -1, -1, 0, 0 }, x, y;
    if (CM_IS("GetText")) {
        int32_t from = cm_get_int(in, 'i'), to = cm_get_int(in, 'i');
        if (to < 0 || to > all) to = all;
        if (from < 0) from = 0;
        int32_t a = cm_char_byte(t.text, t.size, from), b = cm_char_byte(t.text, t.size, to);
        cm_put_part(out, t.text, a, b < a ? a : b);
    } else if (CM_IS("GetStringAtOffset") || CM_IS("GetTextAtOffset") || CM_IS("GetTextBeforeOffset") || CM_IS("GetTextAfterOffset")) {
        int32_t offset = cm_get_int(in, 'i'), size = cm_get_int(in, 'u');
        cm_bus_part(out, &t, offset, size, CM_IS("GetStringAtOffset"), CM_IS("GetTextBeforeOffset") ? -1 : CM_IS("GetTextAfterOffset") ? 1 : 0);
    } else if (CM_IS("GetCharacterAtOffset")) {
        int32_t i = cm_char_byte(t.text, t.size, cm_get_int(in, 'i')), c = 0;
        if (i < t.size) {
            const unsigned char *p = (const unsigned char *)t.text + i;
            c = p[0] < 0x80 ? p[0] : p[0] < 0xE0 ? (p[0] & 31) << 6 | (p[1] & 63) : p[0] < 0xF0 ? (p[0] & 15) << 12 | (p[1] & 63) << 6 | (p[2] & 63)
                : (p[0] & 7) << 18 | (p[1] & 63) << 12 | (p[2] & 63) << 6 | (p[3] & 63);
        }
        cm_put_int(out, c);
    } else if (CM_IS("SetCaretOffset")) {
        int32_t i = cm_char_byte(t.text, t.size, cm_get_int(in, 'i'));
        bool can = at->n->text != NULL;
        if (can) cm_bus_ask_range(at, i, i);
        cm_put_bool(out, can);
    } else if (CM_IS("GetNSelections")) cm_put_int(out, low < high);
    else if (CM_IS("GetSelection")) { cm_put_int(out, cm_chars(t.text, low)); cm_put_int(out, cm_chars(t.text, high)); }
    else if (CM_IS("SetSelection") || CM_IS("AddSelection")) {
        if (CM_IS("SetSelection")) cm_get_int(in, 'i');
        int32_t from = cm_char_byte(t.text, t.size, cm_get_int(in, 'i')), to = cm_char_byte(t.text, t.size, cm_get_int(in, 'i'));
        bool can = at->n->text != NULL;
        if (can) cm_bus_ask_range(at, from, to);
        cm_put_bool(out, can);
    } else if (CM_IS("RemoveSelection")) {
        bool can = low < high && at->n->text != NULL;
        if (can) cm_bus_ask_range(at, t.cursor, t.cursor);
        cm_put_bool(out, can);
    } else if (CM_IS("GetCharacterExtents")) {
        int32_t i = cm_char_byte(t.text, t.size, cm_get_int(in, 'i'));
        cm_bus_corner(at, (uint32_t)cm_get_int(in, 'u'), &x, &y);
        bool seen = cm_char_box(&t, i, box);
        cm_put_box(out, box, seen ? x : 0, seen ? y : 0);
    } else if (CM_IS("GetRangeExtents")) {
        int32_t from = cm_char_byte(t.text, t.size, cm_get_int(in, 'i')), to = cm_char_byte(t.text, t.size, cm_get_int(in, 'i'));
        cm_bus_corner(at, (uint32_t)cm_get_int(in, 'u'), &x, &y);
        bool seen = false;
        for (int32_t k = 0; k < t.lines; k++) {
            float one[4];
            if (!cm_range_box(&t, &t.line[k], from, to, one)) continue;
            if (!seen) memcpy(box, one, sizeof box);
            float right = box[0] + box[2] > one[0] + one[2] ? box[0] + box[2] : one[0] + one[2];
            box[0] = box[0] < one[0] ? box[0] : one[0];
            box[2] = right - box[0];
            box[3] = one[1] + one[3] - box[1];
            seen = true;
        }
        cm_put_box(out, box, seen ? x : 0, seen ? y : 0);
    } else if (CM_IS("GetOffsetAtPoint")) {
        float px = (float)cm_get_int(in, 'i'), py = (float)cm_get_int(in, 'i');
        cm_bus_corner(at, (uint32_t)cm_get_int(in, 'u'), &x, &y);
        cm_put_int(out, t.lines ? cm_chars(t.text, cm_byte_there(&t, px - x, py - y)) : -1);
    } else if (CM_IS("GetAttributes") || CM_IS("GetAttributeRun")) { cm_put_empty(out, "{ss}"); cm_put_int(out, 0); cm_put_int(out, all); }
    else if (CM_IS("GetDefaultAttributes") || CM_IS("GetDefaultAttributeSet")) cm_put_empty(out, "{ss}");
    else if (CM_IS("GetAttributeValue")) cm_put_text(out, "");
    else if (CM_IS("ScrollSubstringTo") || CM_IS("ScrollSubstringToPoint")) { cm_reader_ask(at->w, CM_ASK_SHOW, at->n->p.id, ""); cm_put_bool(out, true); }
    else return false;
    return true;
}
static bool cm_bus_edits(const CmBusAt *at, const char *member, CmBusIter *in, CmBusIter *out) {
    const CmPartText *t = at->n->text;
    if (!t) return false;
    if (CM_IS("SetTextContents")) cm_reader_ask(at->w, CM_ASK_TEXT, at->n->p.id, cm_get_text(in));
    else if (CM_IS("InsertText")) {
        int32_t i = cm_char_byte(t->text, t->size, cm_get_int(in, 'i'));
        cm_bus_replace(at, t, i, i, cm_get_text(in));
    } else if (CM_IS("DeleteText")) {
        int32_t from = cm_char_byte(t->text, t->size, cm_get_int(in, 'i')), to = cm_char_byte(t->text, t->size, cm_get_int(in, 'i'));
        cm_bus_replace(at, t, from, to < from ? from : to, "");
    } else return false;
    cm_put_bool(out, true);
    return true;
}

static void cm_bus_answer(void *m) {
    const char *interface = cm_dbus.message_get_interface(m), *member = cm_dbus.message_get_member(m);
    CmBusAt at = cm_bus_at(cm_dbus.message_get_path(m));
    void *reply = cm_dbus.message_new_method_return(m);
    CmBusIter in, out, a, e;
    cm_dbus.message_iter_init(m, &in);
    cm_dbus.message_iter_init_append(reply, &out);
    if (!interface) interface = "";
    if (!member) member = "";
    const char *last = strncmp(interface, "org.a11y.atspi.", 15) == 0 ? interface + 15 : interface;
    bool done = false, there = at.program || at.n;
    if (strcmp(interface, "org.freedesktop.DBus.Peer") == 0) done = CM_IS("Ping");
    /* A list of all parts at once is only for speed. An empty one is an answer too. */
    else if (strcmp(last, "Cache") == 0 && CM_IS("GetItems")) { cm_put_empty(&out, "((so)(so)(so)iiassusau)"); done = true; }
    else if (there && strcmp(interface, "org.freedesktop.DBus.Properties") == 0) {
        const char *of = cm_get_text(&in);
        last = strncmp(of, "org.a11y.atspi.", 15) == 0 ? of + 15 : of;
        bool has = cm_bus_has(&at, last);
        if (CM_IS("Get")) done = has && cm_bus_property(&at, last, cm_get_text(&in), &out);
        else if (CM_IS("Set") && has) {
            const char *name = cm_get_text(&in);
            CmBusIter v;
            if (cm_dbus.message_iter_get_arg_type(&in) == 'v') {
                cm_dbus.message_iter_recurse(&in, &v);
                double d = 0;
                if (strcmp(name, "CurrentValue") == 0 && cm_get(&v, 'd', &d)) { cm_bus_ask_number(&at, d); done = true; }
                if (strcmp(name, "Id") == 0) { cm_bus.id = cm_get_int(&v, 'i'); done = true; }
            }
        } else if (CM_IS("GetAll")) {
            static const char *const names[] = {
                "Name", "Description", "HelpText", "Locale", "AccessibleId", "ChildCount", "Parent", "ToolkitName", "Version", "ToolkitVersion", "AtspiVersion", "Id", "NActions",
                "MinimumValue", "MaximumValue", "MinimumIncrement", "CurrentValue", "Text", "CharacterCount", "CaretOffset"
            };
            cm_dbus.message_iter_open_container(&out, 'a', "{sv}", &a);
            for (size_t i = 0; has && i < sizeof names / sizeof *names; i++) {
                /* Whether it has one is only known by asking, so a message that is thrown away is asked first. */
                void *nowhere = cm_dbus.message_new_method_return(m);
                CmBusIter n;
                cm_dbus.message_iter_init_append(nowhere, &n);
                bool known = cm_bus_property(&at, last, names[i], &n);
                cm_dbus.message_unref(nowhere);
                if (!known) continue;
                cm_dbus.message_iter_open_container(&a, 'e', NULL, &e);
                cm_put_text(&e, names[i]);
                cm_bus_property(&at, last, names[i], &e);
                cm_dbus.message_iter_close_container(&a, &e);
            }
            cm_dbus.message_iter_close_container(&out, &a);
            done = true;
        }
    } else if (there && cm_bus_has(&at, last)) {
        if (strcmp(last, "Accessible") == 0) done = cm_bus_accessible(&at, member, &in, &out);
        else if (strcmp(last, "Application") == 0 && CM_IS("GetLocale")) { cm_put_text(&out, ""); done = true; }
        else if (strcmp(last, "Component") == 0) done = cm_bus_component(&at, member, &in, &out);
        else if (strcmp(last, "Action") == 0) done = cm_bus_action(&at, member, &in, &out);
        else if (strcmp(last, "Text") == 0) done = cm_bus_words(&at, member, &in, &out);
        else if (strcmp(last, "EditableText") == 0) done = cm_bus_edits(&at, member, &in, &out);
    }
    if (!done) {
        cm_dbus.message_unref(reply);
        reply = cm_dbus.message_new_error(m, there ? "org.freedesktop.DBus.Error.UnknownMethod" : "org.freedesktop.DBus.Error.UnknownObject", "a CM program does not have this");
    }
    if (cm_dbus.message_get_no_reply(m)) cm_dbus.message_unref(reply); else cm_bus_send(cm_bus.bus, reply);
}

/* ---- finding the others ---- */

static void *cm_bus_open(const char *address) {
    CmBusError e;
    cm_dbus.error_init(&e);
    void *c = cm_dbus.connection_open_private(address, &e);
    cm_dbus.error_free(&e);
    if (!c) return NULL;
    /* Without this, the end of the bus would be that of the program. */
    cm_dbus.connection_set_exit_on_disconnect(c, 0);
    cm_dbus.error_init(&e);
    if (cm_dbus.bus_register(c, &e)) return c;
    cm_dbus.error_free(&e);
    cm_dbus.connection_close(c);
    cm_dbus.connection_unref(c);
    return NULL;
}
static void cm_bus_close(void **c) {
    if (!*c) return;
    cm_dbus.connection_close(*c);
    cm_dbus.connection_unref(*c);
    *c = NULL;
}
static void cm_bus_listen(const char *rule) {
    void *m = cm_dbus.message_new_method_call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "AddMatch");
    CmBusIter i;
    cm_dbus.message_iter_init_append(m, &i);
    cm_put_text(&i, rule);
    cm_dbus.message_set_no_reply(m, 1);
    cm_bus_send(cm_bus.desktop, m);
}
/* Whether somebody uses a reader. This does not start the service that knows it. */
static void cm_bus_ask_status(void) {
    void *m = cm_dbus.message_new_method_call("org.a11y.Bus", "/org/a11y/bus", "org.freedesktop.DBus.Properties", "GetAll");
    CmBusIter i;
    cm_dbus.message_iter_init_append(m, &i);
    cm_put_text(&i, "org.a11y.Status");
    cm_dbus.message_set_auto_start(m, 0);
    cm_bus.ask_status = cm_bus_send(cm_bus.desktop, m);
}
static void cm_bus_start(void) {
    cm_bus.tried = true;
    const char *own = getenv("DBUS_SESSION_BUS_ADDRESS"), *run = getenv("XDG_RUNTIME_DIR"), *no = getenv("NO_AT_BRIDGE");
    if (no && strcmp(no, "1") == 0) return;
    char address[4096] = "";
    struct stat st;
    /* libdbus would start a bus if there is none. */
    if (own && own[0]) snprintf(address, sizeof address, "%s", own);
    else if (run && run[0]) {
        snprintf(address, sizeof address, "%s/bus", run);
        if (stat(address, &st) != 0) return;
        snprintf(address, sizeof address, "unix:path=%s/bus", run);
    } else return;
    void *lib = dlopen("libdbus-1.so.3", RTLD_NOW);
    if (!lib) return;
    bool all = true;
    CmCodeAt f;
#define CM_DBUS_LOAD(ret, name, args) f = cm_code_at(lib, "dbus_" #name); memcpy(&cm_dbus.name, &f, sizeof f); all = all && f;
    CM_DBUS(CM_DBUS_LOAD)
    if (!all || !(cm_bus.desktop = cm_bus_open(address))) return;
    cm_bus_listen("type='signal',sender='org.a11y.Bus',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',path='/org/a11y/bus'");
    cm_bus_listen("type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.a11y.Bus'");
    cm_bus_ask_status();
}

static void cm_bus_turn(bool on) {
    for (int i = 0; i < 64; i++) {
        CmWindow *w = cm_windows[i];
        if (!w || cm_reader_of(w)->on == on) continue;
        w->reader->on = on;
        /* The next picture comes with what is in it. */
        if (on) cm_event(w, (CmWinEvent){ .kind = CM_EV_SIZE, .a = w->width, .b = w->height });
    }
}
/* From a list of what the desktop knows: whether any reader is used. What is not in the list stays as it is. */
static void cm_bus_status(CmBusIter *list) {
    static bool enabled, reads;
    CmBusIter a, e, v;
    if (cm_dbus.message_iter_get_arg_type(list) != 'a') return;
    for (cm_dbus.message_iter_recurse(list, &a); cm_dbus.message_iter_get_arg_type(&a) == 'e'; cm_dbus.message_iter_next(&a)) {
        uint32_t on = 0;
        cm_dbus.message_iter_recurse(&a, &e);
        const char *name = cm_get_text(&e);
        if (cm_dbus.message_iter_get_arg_type(&e) != 'v') continue;
        cm_dbus.message_iter_recurse(&e, &v);
        if (!cm_get(&v, 'b', &on)) continue;
        if (strcmp(name, "IsEnabled") == 0) enabled = on;
        if (strcmp(name, "ScreenReaderEnabled") == 0) reads = on;
    }
    cm_bus.wanted = enabled || reads;
    if (!cm_bus.wanted) { cm_bus_turn(false); return; }
    if (cm_bus.bus) { cm_bus_turn(true); return; }
    if (cm_bus.ask_address) return;
    cm_bus.ask_address = cm_bus_send(cm_bus.desktop, cm_dbus.message_new_method_call("org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus", "GetAddress"));
}
static void cm_bus_desktop_says(void *m) {
    CmBusIter i;
    int type = cm_dbus.message_get_type(m);
    uint32_t to = cm_dbus.message_get_reply_serial(m);
    bool some = cm_dbus.message_iter_init(m, &i);
    if (type == 4) {
        const char *member = cm_dbus.message_get_member(m);
        if (member && CM_IS("PropertiesChanged") && some && strcmp(cm_get_text(&i), "org.a11y.Status") == 0) cm_bus_status(&i);
        if (member && CM_IS("NameOwnerChanged")) {
            const char *name = some ? cm_get_text(&i) : "", *before = cm_get_text(&i), *now = cm_get_text(&i);
            (void)before;
            if (strcmp(name, "org.a11y.Bus") == 0 && now[0]) cm_bus_ask_status();
        }
    } else if (to != 0 && to == cm_bus.ask_status) { if (type == 2 && some) cm_bus_status(&i); }
    else if (to != 0 && to == cm_bus.ask_address) {
        cm_bus.ask_address = 0;
        const char *address = type == 2 && some ? cm_get_text(&i) : "";
        if (!address[0] || !(cm_bus.bus = cm_bus_open(address))) return;
        snprintf(cm_bus.name, sizeof cm_bus.name, "%s", cm_dbus.bus_get_unique_name(cm_bus.bus));
        void *hello = cm_dbus.message_new_method_call("org.a11y.atspi.Registry", CM_AT_PATH "/root", "org.a11y.atspi.Socket", "Embed");
        CmBusIter out;
        cm_dbus.message_iter_init_append(hello, &out);
        cm_put_ref(&out, cm_bus.name, CM_AT_PATH "/root");
        cm_bus.ask_embed = cm_bus_send(cm_bus.bus, hello);
    }
}
static void cm_bus_readers_say(void *m) {
    int type = cm_dbus.message_get_type(m);
    uint32_t to = cm_dbus.message_get_reply_serial(m);
    if (type == 1) cm_bus_answer(m);
    else if (to != 0 && to == cm_bus.ask_embed) {
        CmBusIter i, s;
        const char *path = "";
        cm_bus.ask_embed = 0;
        if (type == 2 && cm_dbus.message_iter_init(m, &i) && cm_dbus.message_iter_get_arg_type(&i) == 'r') {
            cm_dbus.message_iter_recurse(&i, &s);
            snprintf(cm_bus.up_name, sizeof cm_bus.up_name, "%s", cm_get_text(&s));
            cm_get(&s, 'o', &path);
            snprintf(cm_bus.up_path, sizeof cm_bus.up_path, "%s", path);
        }
        cm_bus_turn(cm_bus.wanted);
    }
}

/* Answers what has come, and tells whether there was something. */
static bool cm_bus_serve(void) {
    /* The first picture does not wait for this. */
    if (!cm_bus.tried && ++cm_bus.waits > 2) cm_bus_start();
    if (!cm_bus.desktop && !cm_bus.bus) return false;
    bool some = false;
    void *m;
    if (cm_bus.desktop) {
        cm_dbus.connection_read_write(cm_bus.desktop, 0);
        while ((m = cm_dbus.connection_pop_message(cm_bus.desktop))) { cm_bus_desktop_says(m); cm_dbus.message_unref(m); }
        if (!cm_dbus.connection_get_is_connected(cm_bus.desktop)) cm_bus_close(&cm_bus.desktop);
    }
    if (cm_bus.bus) {
        for (int i = 0; i < 64; i++) {
            CmWindow *w = cm_windows[i];
            /* A window that was opened later. */
            if (w && cm_bus.wanted && !cm_bus.ask_embed && !cm_reader_on(w)) cm_bus_turn(true);
            if (w && w->reader && w->reader->on && w->reader->shown && w->reader->in_front != w->in_front) cm_bus_focus(w, NULL);
        }
        cm_dbus.connection_read_write(cm_bus.bus, 0);
        while ((m = cm_dbus.connection_pop_message(cm_bus.bus))) { cm_bus_readers_say(m); cm_dbus.message_unref(m); some = true; }
        cm_dbus.connection_read_write(cm_bus.bus, 0);
        if (!cm_dbus.connection_get_is_connected(cm_bus.bus)) {
            cm_bus_close(&cm_bus.bus);
            cm_bus_turn(false);
            for (int i = 0; i < 64; i++) if (cm_windows[i] && cm_windows[i]->reader) cm_windows[i]->reader->shown = false;
        }
    }
    return some;
}
/* What to wait for, besides the window. */
static int cm_bus_polls(struct pollfd *p) {
    void *const both[2] = { cm_bus.desktop, cm_bus.bus };
    int n = 0;
    for (int i = 0; i < 2; i++) {
        int fd;
        if (!both[i] || !cm_dbus.connection_get_unix_fd(both[i], &fd)) continue;
        p[n++] = (struct pollfd){ fd, (short)(POLLIN | (cm_dbus.connection_has_messages_to_send(both[i]) ? POLLOUT : 0)), 0 };
    }
    return n;
}
#undef CM_IS
#endif
