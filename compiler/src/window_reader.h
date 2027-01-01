/* The part of `window.h` for programs that read the screen aloud, or use a window for somebody: what is in a window, as
 * `std.window` tells it while such a program listens, and what such a program asks for. Linux has AT-SPI for this, over
 * D-Bus, and Windows has UI Automation: see `window_reader_linux.h` and `window_reader_windows.h`.
 * The memory here comes from `malloc`: on Windows other threads use it, also in a program without threads of CM. */

/* What a part is. The numbers are those of `Role` in `window.cm`. */
enum {
    CM_R_LABEL = 1, CM_R_HEADING, CM_R_BUTTON, CM_R_CHECK, CM_R_SWITCH, CM_R_RADIO, CM_R_LINK, CM_R_SLIDER, CM_R_NUMBER, CM_R_PROGRESS, CM_R_IMAGE, CM_R_GROUP,
    CM_R_EDIT, CM_R_SECRET, CM_R_MENU, CM_R_MENU_ITEM, CM_R_COMBO, CM_R_LIST, CM_R_LIST_ITEM, CM_R_TABS, CM_R_TAB, CM_R_TREE, CM_R_TREE_ITEM, CM_R_DIALOG, CM_R_STATUS,
    CM_R_COUNT
};
/* How it is: the numbers are in `window.cm` too. */
enum {
    CM_P_FOCUSABLE = 1, CM_P_FOCUSED = 2, CM_P_OFF = 4, CM_P_ON = 8, CM_P_CHOSEN = 16, CM_P_CAN_CHOOSE = 32, CM_P_OPENS = 64, CM_P_OPEN = 128, CM_P_MODAL = 256,
    CM_P_FIXED = 512, CM_P_LINES = 1024, CM_P_CLICKS = 2048, CM_P_OUT = 4096, CM_P_NUMBER = 8192, CM_P_TEXT = 16384
};
/* What a reader asks for. */
enum { CM_ASK_CLICK = 1, CM_ASK_FOCUS, CM_ASK_SHOW, CM_ASK_MENU, CM_ASK_NUMBER, CM_ASK_TEXT, CM_ASK_SELECT, CM_ASK_OPEN, CM_ASK_CLOSE };

/* `name` and `value` are where the two texts end in the one that has the texts of all parts, in that order. `at` is which one
 * of how many it is, from 1, and `level` how deep a heading or a part of a tree is. Places are in pixels of the window. */
typedef struct { int64_t id, parent; double now, low, high, step; float x, y, w, h; int32_t role, state, name, value, level, at, of, more; } CmPart;
typedef struct { int32_t start, end; float x, y, w, h; } CmPartLine;
/* A text that can be walked through. Places in it are bytes. Of the lines, only those that can be seen are known. */
typedef struct { int64_t id; char *text; int32_t size, anchor, cursor, lines; CmPartLine *line; bool same; } CmPartText;
/* A part, where it is among the others, and its texts. `up`, `first` and `next` are places in the list, or -1. */
typedef struct { CmPart p; const char *name, *value; CmPartText *text; int32_t up, first, next, last, count, place; } CmNode;
typedef struct { CmNode *nodes; int32_t count, *table; uint32_t mask; char *texts; } CmTree;
typedef struct CmReader {
    CmTree tree;
    CmPartText **told; /* those for the next tree */
    int32_t told_count, told_room, number;
    char *title;
    bool on, in_front, shown;
    int64_t focus; /* the part that the reader was told about last */
} CmReader;

static uint32_t cm_part_hash(int64_t id) { uint64_t h = (uint64_t)id * 0x9E3779B97F4A7C15u; return (uint32_t)(h >> 32); }

/* The place of a part in the list. The first one is the window itself: its number is 0. */
static int32_t cm_node_at(const CmTree *t, int64_t id) {
    if (!t->count) return -1;
    for (uint32_t h = cm_part_hash(id) & t->mask;; h = (h + 1) & t->mask) {
        int32_t i = t->table[h];
        if (i < 0 || t->nodes[i].p.id == id) return i;
    }
}
static CmNode *cm_node(const CmTree *t, int64_t id) { int32_t i = cm_node_at(t, id); return i < 0 ? NULL : &t->nodes[i]; }

static void cm_part_text_free(CmPartText *t) {
    if (!t) return;
    free(t->text);
    free(t->line);
    free(t);
}
static void cm_tree_free(CmTree *t) {
    for (int32_t i = 0; i < t->count; i++) cm_part_text_free(t->nodes[i].text);
    free(t->nodes);
    free(t->table);
    free(t->texts);
    memset(t, 0, sizeof *t);
}

/* A tree from the parts. Those that come twice, or whose parent is not there before them, are children of the window or left out. */
static CmTree cm_tree_new(const CmPart *parts, int32_t count, const char *texts, int32_t size) {
    CmTree t = { 0 };
    uint32_t room = 16;
    while (room < (uint32_t)(count + 1) * 2) room *= 2;
    t.mask = room - 1;
    t.table = malloc(room * sizeof *t.table);
    t.nodes = calloc((size_t)count + 1, sizeof *t.nodes);
    t.texts = malloc((size_t)size + (size_t)count * 2 + 2);
    if (!t.table || !t.nodes || !t.texts) abort();
    for (uint32_t i = 0; i < room; i++) t.table[i] = -1;
    char *to = t.texts;
    *to++ = 0;
    int32_t from = 0;
    for (int32_t i = -1; i < count; i++) {
        CmNode *n = &t.nodes[t.count];
        n->up = n->first = n->next = n->last = -1;
        n->name = n->value = t.texts;
        if (i >= 0) {
            n->p = parts[i];
            int32_t name = from, value = parts[i].name, end = parts[i].value;
            from = end;
            if (n->p.id == 0 || cm_node_at(&t, n->p.id) >= 0) continue;
            n->name = to;
            memcpy(to, texts + name, (size_t)(value - name));
            to += value - name;
            *to++ = 0;
            n->value = to;
            memcpy(to, texts + value, (size_t)(end - value));
            to += end - value;
            *to++ = 0;
            int32_t up = cm_node_at(&t, n->p.parent);
            if (up < 0) up = 0;
            n->p.parent = t.nodes[up].p.id;
            CmNode *u = &t.nodes[up];
            n->up = up;
            n->place = u->count++;
            if (u->last < 0) u->first = t.count; else t.nodes[u->last].next = t.count;
            u->last = t.count;
        }
        uint32_t h = cm_part_hash(n->p.id) & t.mask;
        while (t.table[h] >= 0) h = (h + 1) & t.mask;
        t.table[h] = t.count++;
    }
    return t;
}
static CmNode *cm_child(const CmTree *t, const CmNode *n, int32_t place) {
    int32_t i = n->first;
    for (; i >= 0 && place > 0; place--) i = t->nodes[i].next;
    return i < 0 || place < 0 ? NULL : &t->nodes[i];
}

/* ---- places in a text ---- */

static bool cm_inner_byte(char c) { return ((unsigned char)c & 0xC0) == 0x80; }
static int32_t cm_chars(const char *s, int32_t size) { int32_t n = 0; for (int32_t i = 0; i < size; i++) n += !cm_inner_byte(s[i]); return n; }
/* The byte where the character with that number starts. */
static int32_t cm_char_byte(const char *s, int32_t size, int32_t n) {
    int32_t i = 0;
    for (; i < size && n > 0; n--) { i++; while (i < size && cm_inner_byte(s[i])) i++; }
    return i;
}
static int32_t cm_after(const CmPartText *t, int32_t i) { if (i < t->size) i++; while (i < t->size && cm_inner_byte(t->text[i])) i++; return i; }
static int32_t cm_before(const CmPartText *t, int32_t i) { if (i > 0) i--; while (i > 0 && cm_inner_byte(t->text[i])) i--; return i; }
/* 0 a space, 1 the end of a line, 2 a letter or digit, 3 a sign. */
static int32_t cm_sort_of(char c) {
    unsigned char u = (unsigned char)c;
    if (c == '\n') return 1;
    if (c == ' ' || c == '\t' || c == '\r') return 0;
    return u >= 128 || c == '_' || (c >= '0' && c <= '9') || (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ? 2 : 3;
}
static bool cm_word_start(const CmPartText *t, int32_t i) {
    if (i <= 0 || i >= t->size) return true;
    int32_t a = cm_sort_of(t->text[i - 1]), b = cm_sort_of(t->text[i]);
    return !cm_inner_byte(t->text[i]) && (b == 1 || a == 1 || (b != 0 && a != b));
}
enum { CM_BY_CHARACTER, CM_BY_WORD, CM_BY_LINE, CM_BY_PARAGRAPH, CM_BY_ALL };
/* Whether the part of that size starts at a place. A line that is broken at an edge starts where the window shows it. */
static bool cm_starts(const CmPartText *t, int32_t i, int32_t by) {
    if (i <= 0 || i >= t->size) return true;
    if (by == CM_BY_CHARACTER) return !cm_inner_byte(t->text[i]);
    if (by == CM_BY_WORD) return cm_word_start(t, i);
    if (by == CM_BY_ALL) return false;
    if (t->text[i - 1] == '\n') return true;
    for (int32_t k = 0; by == CM_BY_LINE && k < t->lines; k++) if (t->line[k].start == i) return true;
    return false;
}
/* The part around a place, with the space or the end of the line after it. */
static void cm_around(const CmPartText *t, int32_t at, int32_t by, int32_t *start, int32_t *end) {
    if (at < 0) at = 0;
    if (at > t->size) at = t->size;
    *start = by == CM_BY_ALL ? 0 : at;
    /* At the end of the text it is what ends there. */
    if (*start == t->size && at > 0 && by != CM_BY_CHARACTER && t->text[at - 1] != '\n') *start = cm_before(t, at);
    while (!cm_starts(t, *start, by)) *start = cm_before(t, *start);
    *end = at;
    if (at < t->size) do *end = cm_after(t, *end); while (*end < t->size && !cm_starts(t, *end, by));
}
/* Where a character is. What is out of sight has no place. */
static bool cm_char_box(const CmPartText *t, int32_t at, float *box) {
    for (int32_t k = 0; k < t->lines; k++) {
        const CmPartLine *l = &t->line[k];
        if (at < l->start || at > l->end) continue;
        int32_t all = cm_chars(t->text + l->start, l->end - l->start), before = cm_chars(t->text + l->start, at - l->start);
        float wide = all ? l->w / (float)all : 0;
        box[0] = l->x + wide * (float)before;
        box[1] = l->y;
        box[2] = at == l->end || wide < 1 ? 1 : wide;
        box[3] = l->h;
        return true;
    }
    return false;
}
/* All of what is between two places that can be seen. */
static bool cm_range_box(const CmPartText *t, const CmPartLine *l, int32_t from, int32_t to, float *box) {
    int32_t a = from > l->start ? from : l->start, b = to < l->end ? to : l->end;
    float end[4];
    if (a > b || !cm_char_box(t, a, box) || !cm_char_box(t, b, end)) return false;
    box[2] = end[0] > box[0] ? end[0] - box[0] : 1;
    return true;
}
/* The nearest place in the text. */
static int32_t cm_byte_there(const CmPartText *t, float x, float y) {
    const CmPartLine *best = NULL;
    for (int32_t k = 0; k < t->lines; k++) if (!best || y >= t->line[k].y) best = &t->line[k];
    if (!best) return 0;
    int32_t all = cm_chars(t->text + best->start, best->end - best->start);
    float wide = all ? best->w / (float)all : 1;
    int32_t n = wide > 0 ? (int32_t)((x - best->x) / wide) : 0;
    return best->start + cm_char_byte(t->text + best->start, best->end - best->start, n < 0 ? 0 : n > all ? all : n);
}

/* ---- what the program tells ---- */

static void cm_reader_changed(CmWindow *w, const CmTree *old);
static void cm_reader_said(CmWindow *w, const char *text, bool urgent);
static void cm_reader_gone(CmWindow *w);
#ifdef _WIN32
#ifndef CM_THREADS
typedef struct { void *p; } CmLock;
__declspec(dllimport) void __stdcall AcquireSRWLockExclusive(CmLock *);
__declspec(dllimport) void __stdcall ReleaseSRWLockExclusive(CmLock *);
#endif
static CmLock cm_reader_lock;
static void cm_reader_hold(void) { AcquireSRWLockExclusive(&cm_reader_lock); }
static void cm_reader_let_go(void) { ReleaseSRWLockExclusive(&cm_reader_lock); }
#else
static void cm_reader_hold(void) {}
static void cm_reader_let_go(void) {}
#endif

static CmReader *cm_reader_of(CmWindow *w) {
    static int32_t numbers;
    if (!w->reader) {
        w->reader = calloc(1, sizeof *w->reader);
        if (!w->reader) abort();
        w->reader->number = ++numbers;
        w->reader->tree = cm_tree_new(NULL, 0, "", 0);
    }
    return w->reader;
}
static bool cm_reader_on(CmWindow *w) { return w->reader && w->reader->on; }

/* A text that somebody can walk through, before the parts. A `size` below 0 means that it is still the same. */
void cm_window_tell_text(int64_t window, int64_t id, const char *text, int64_t size, int32_t anchor, int32_t cursor, const CmPartLine *lines, int64_t count) {
    CmReader *r = cm_reader_of((CmWindow *)(intptr_t)window);
    CmPartText *t = calloc(1, sizeof *t);
    if (!t) abort();
    t->id = id;
    t->same = size < 0;
    t->size = (int32_t)(size < 0 ? 0 : size);
    t->text = t->same ? NULL : malloc((size_t)size + 1);
    if (t->text) { memcpy(t->text, text, (size_t)size); t->text[size] = 0; }
    t->anchor = anchor;
    t->cursor = cursor;
    t->lines = (int32_t)count;
    t->line = malloc(((size_t)count + 1) * sizeof *t->line);
    if ((!t->same && !t->text) || !t->line) abort();
    if (count) memcpy(t->line, lines, (size_t)count * sizeof *t->line);
    if (r->told_count == r->told_room) {
        r->told_room = r->told_room * 2 + 8;
        r->told = realloc(r->told, (size_t)r->told_room * sizeof *r->told);
        if (!r->told) abort();
    }
    r->told[r->told_count++] = t;
}

/* All parts of the window, each after the one that it is in. */
void cm_window_tell(int64_t window, const CmPart *parts, int64_t count, const char *texts, int64_t size) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    CmReader *r = cm_reader_of(w);
    CmTree fresh = cm_tree_new(parts, (int32_t)count, texts, (int32_t)size);
    cm_reader_hold();
    CmTree old = r->tree;
    for (int32_t i = 0; i < r->told_count; i++) {
        CmPartText *t = r->told[i];
        CmNode *n = cm_node(&fresh, t->id), *was = cm_node(&old, t->id);
        if (!n || n->text || (t->same && (!was || !was->text))) { cm_part_text_free(t); continue; }
        if (t->same) {
            /* The old one is still needed to find out what is different. */
            t->size = was->text->size;
            t->text = was->text->text;
        }
        if (t->cursor > t->size) t->cursor = t->size;
        if (t->anchor > t->size) t->anchor = t->size;
        n->text = t;
    }
    r->told_count = 0;
    r->tree = fresh;
    cm_reader_let_go();
    cm_reader_changed(w, &old);
    for (int32_t i = 0; i < old.count; i++) {
        CmNode *now = old.nodes[i].text ? cm_node(&r->tree, old.nodes[i].p.id) : NULL;
        if (now && now->text && now->text->text == old.nodes[i].text->text) old.nodes[i].text->text = NULL;
    }
    cm_tree_free(&old);
}

/* A message that is read at once. */
void cm_window_say(int64_t window, const char *text, bool urgent) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    if (cm_reader_on(w)) cm_reader_said(w, text, urgent);
}

static void cm_reader_title(CmWindow *w, const char *title) {
    CmReader *r = cm_reader_of(w);
    char *own = malloc(strlen(title) + 1);
    if (!own) abort();
    strcpy(own, title);
    cm_reader_hold();
    free(r->title);
    r->title = own;
    cm_reader_let_go();
}
static void cm_reader_close(CmWindow *w) {
    CmReader *r = w->reader;
    if (!r) return;
    cm_reader_gone(w);
    cm_reader_hold();
    w->reader = NULL;
    cm_reader_let_go();
    for (int32_t i = 0; i < r->told_count; i++) cm_part_text_free(r->told[i]);
    free(r->told);
    cm_tree_free(&r->tree);
    free(r->title);
    free(r);
}

#ifndef _WIN32
/* What a reader asks for goes to the program as an event with a text: what, which part, and what for. */
static void cm_reader_ask(CmWindow *w, int32_t what, int64_t id, const char *more) {
    char head[64];
    int n = snprintf(head, sizeof head, "%d %" PRId64 " ", (int)what, id);
    CmStr a = cm_str_from_buf(head, (size_t)n), b = cm_str_from_buf(more, strlen(more)), both = cm_concat(a, b);
    cm_release_String(a);
    cm_release_String(b);
    cm_window_texted(w, CM_EV_ASKED, both, 0, 0);
}
#endif

#if !defined(_WIN32) && (defined(__APPLE__) || defined(__ANDROID__))
/* These systems have their own ways, which are not built yet. */
static void cm_reader_changed(CmWindow *w, const CmTree *old) { (void)w; (void)old; }
static void cm_reader_gone(CmWindow *w) { (void)w; }
static void cm_reader_said(CmWindow *w, const char *text, bool urgent) { (void)w; (void)text; (void)urgent; (void)cm_reader_ask; (void)cm_child; (void)cm_around; (void)cm_range_box; (void)cm_byte_there; }
#endif
