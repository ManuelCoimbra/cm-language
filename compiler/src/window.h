/* The part of the CM runtime for programs with windows: `std.window` declares these functions. It
 * follows `runtime.h`. The libraries of the system are looked for when the program runs, so nothing has
 * to be linked or installed, and a program can say that there is no screen. */

/* The names of these functions outside this file: see `CM_OURS`. */
#define cm_window_browse CM_OURS(cm_window_browse)
#define cm_window_close CM_OURS(cm_window_close)
#define cm_window_compose_at CM_OURS(cm_window_compose_at)
#define cm_window_copy CM_OURS(cm_window_copy)
#define cm_window_cursor CM_OURS(cm_window_cursor)
#define cm_window_dialog CM_OURS(cm_window_dialog)
#define cm_window_draw CM_OURS(cm_window_draw)
#define cm_window_font CM_OURS(cm_window_font)
#define cm_window_forget_texture CM_OURS(cm_window_forget_texture)
#define cm_window_icon CM_OURS(cm_window_icon)
#define cm_window_info CM_OURS(cm_window_info)
#define cm_window_move CM_OURS(cm_window_move)
#define cm_window_next CM_OURS(cm_window_next)
#define cm_window_open CM_OURS(cm_window_open)
#define cm_window_paste CM_OURS(cm_window_paste)
#define cm_window_read CM_OURS(cm_window_read)
#define cm_window_say CM_OURS(cm_window_say)
#define cm_window_scale CM_OURS(cm_window_scale)
#define cm_window_show CM_OURS(cm_window_show)
#define cm_window_smallest CM_OURS(cm_window_smallest)
#define cm_window_state CM_OURS(cm_window_state)
#define cm_window_take_text CM_OURS(cm_window_take_text)
#define cm_window_tell CM_OURS(cm_window_tell)
#define cm_window_tell_text CM_OURS(cm_window_tell_text)
#define cm_window_text CM_OURS(cm_window_text)
#define cm_window_texture CM_OURS(cm_window_texture)
#define cm_window_title CM_OURS(cm_window_title)
#define cm_window_wait CM_OURS(cm_window_wait)
#define cm_window_wake CM_OURS(cm_window_wake)

/* What happened in a window. The numbers are those of `event` in `window.cm`. */
enum { CM_EV_CLOSE = 1, CM_EV_SIZE, CM_EV_MOVE, CM_EV_BUTTON, CM_EV_WHEEL, CM_EV_KEY, CM_EV_TEXT, CM_EV_FOCUS, CM_EV_LEAVE, CM_EV_DROP, CM_EV_COMPOSE, CM_EV_TOUCH, CM_EV_ASKED };
/* `keys` has the modifiers: 1 Shift, 2 Ctrl, 4 Alt, 8 the Windows key or Command. */
typedef struct { int32_t kind, a, b, keys; float x, y; } CmWinEvent;
typedef struct { float x, y, u, v; uint32_t color; } CmVertex;
/* Triangles with one texture, only inside a rectangle, which is in pixels from the top left. */
typedef struct { int32_t x, y, w, h, first, count, texture; } CmBatch;

/* Keys that write nothing. Letters and digits are their own ASCII codes, capitals. */
enum {
    CM_KEY_ESCAPE = 256, CM_KEY_ENTER, CM_KEY_TAB, CM_KEY_BACKSPACE, CM_KEY_DELETE, CM_KEY_INSERT, CM_KEY_LEFT, CM_KEY_RIGHT,
    CM_KEY_UP, CM_KEY_DOWN, CM_KEY_HOME, CM_KEY_END, CM_KEY_PAGE_UP, CM_KEY_PAGE_DOWN, CM_KEY_SHIFT, CM_KEY_CTRL, CM_KEY_ALT,
    CM_KEY_SUPER, CM_KEY_MENU, CM_KEY_BACK, CM_KEY_BEFORE, CM_KEY_AFTER, CM_KEY_F1 = 300 /* to F24, 323 */
};

typedef struct CmWindow {
    CmWinEvent *events;
    int32_t first, count, cap;
    int32_t width, height; /* in pixels */
    float scale;
    bool open, gl, asked_full, in_front;
    struct CmReader *reader; /* see `window_reader.h` */
    bool frameless; /* the program draws the title bar */
    int32_t look; /* 1 maximized, 2 minimized, 4 the whole screen */
    int32_t smallest[2]; /* in points */
    char *text; /* of the clipboard */
    CmStr dropped[64];
    int32_t drop_first, drop_count;
    uint32_t textures[256], program, buffers[2];
    int32_t texture_sizes[256][2];
#ifdef _WIN32
    void *hwnd, *dc, *rc, *cursor;
    uint16_t high; /* the first half of a character of two */
    uint32_t style, ex_style;
    int32_t old[4];
    bool tracked;
    int32_t buttons;
    void *icons[2];
#elif defined(__APPLE__)
    void *window, *view, *context, *press; /* the last click */
    double old[4]; /* where it was before it was maximized */
    int32_t shape;
    bool composing;
    double compose[2];
#elif defined(__ANDROID__)
    void *display, *config, *context, *surface, *nowhere, *on; /* `on` is the window of the system that the surface is for */
    int32_t area[2], full[2]; /* where the part that nothing covers starts, and the size of all of it */
    int32_t buttons, draw_again, made; /* how many contexts there were */
    bool focus, told_gone;
    int64_t field; /* what the keyboard on the screen was told last */
    char *told;
    int32_t kind, at, seen, told_seen;
#else
    unsigned long id;
    void *context, *input;
    unsigned long cursor;
    int32_t shape, drop_x, drop_y;
    uint8_t down[32]; /* the keys that are down */
    int32_t buttons, edge, at[2]; /* where on the screen the last click was */
    bool mapped;
#endif
} CmWindow;

/* For programs that read the screen aloud: see `window_reader.h`. */
static bool cm_reader_on(CmWindow *w);
static void cm_reader_title(CmWindow *w, const char *title);
static void cm_reader_close(CmWindow *w);

static void cm_event(CmWindow *w, CmWinEvent e) {
    if (e.kind == CM_EV_FOCUS) w->in_front = e.a == 1;
    /* Of several moves in a row, only the last one matters. */
    if (e.kind == CM_EV_MOVE && w->count > 0) {
        CmWinEvent *last = &w->events[(w->first + w->count - 1) % w->cap];
        if (last->kind == CM_EV_MOVE) { *last = e; return; }
    }
    /* The same goes for each finger. */
    for (int32_t i = w->count; e.kind == CM_EV_TOUCH && e.b == 1 && i > 0; i--) {
        CmWinEvent *last = &w->events[(w->first + i - 1) % w->cap];
        if (last->kind != CM_EV_TOUCH || last->b != 1) break;
        if (last->a == e.a) { *last = e; return; }
    }
    if (w->count == w->cap) {
        int32_t cap = w->cap ? w->cap * 2 : 64;
        CmWinEvent *more = cm_alloc((size_t)cap * sizeof *more);
        for (int32_t i = 0; i < w->count; i++) more[i] = w->events[(w->first + i) % w->cap];
        if (w->events) cm_free(w->events);
        w->events = more;
        w->cap = cap;
        w->first = 0;
    }
    w->events[(w->first + w->count++) % w->cap] = e;
}

/* ---- OpenGL: what version 2.1 has, and OpenGL ES 2 ---- */
#if defined(_WIN32) && !defined(_WIN64)
#define CM_GLAPI __stdcall
#else
#define CM_GLAPI
#endif
#define CM_GL_FUNCTIONS(X) \
    X(void, ActiveTexture, (uint32_t)) X(void, AttachShader, (uint32_t, uint32_t)) X(void, BindAttribLocation, (uint32_t, uint32_t, const char *)) \
    X(void, BindBuffer, (uint32_t, uint32_t)) X(void, BindTexture, (uint32_t, uint32_t)) X(void, BlendFunc, (uint32_t, uint32_t)) \
    X(void, BufferData, (uint32_t, intptr_t, const void *, uint32_t)) X(void, Clear, (uint32_t)) X(void, ClearColor, (float, float, float, float)) \
    X(void, CompileShader, (uint32_t)) X(uint32_t, CreateProgram, (void)) X(uint32_t, CreateShader, (uint32_t)) \
    X(void, DeleteTextures, (int32_t, const uint32_t *)) X(void, Disable, (uint32_t)) X(void, DrawElements, (uint32_t, int32_t, uint32_t, const void *)) \
    X(void, Enable, (uint32_t)) X(void, EnableVertexAttribArray, (uint32_t)) X(void, GenBuffers, (int32_t, uint32_t *)) \
    X(void, GenTextures, (int32_t, uint32_t *)) X(void, GetProgramiv, (uint32_t, uint32_t, int32_t *)) X(int32_t, GetUniformLocation, (uint32_t, const char *)) \
    X(void, LinkProgram, (uint32_t)) X(void, PixelStorei, (uint32_t, int32_t)) X(void, ReadPixels, (int32_t, int32_t, int32_t, int32_t, uint32_t, uint32_t, void *)) \
    X(void, Scissor, (int32_t, int32_t, int32_t, int32_t)) X(void, ShaderSource, (uint32_t, int32_t, const char *const *, const int32_t *)) \
    X(void, TexImage2D, (uint32_t, int32_t, int32_t, int32_t, int32_t, int32_t, uint32_t, uint32_t, const void *)) X(void, TexParameteri, (uint32_t, uint32_t, int32_t)) \
    X(void, TexSubImage2D, (uint32_t, int32_t, int32_t, int32_t, int32_t, int32_t, uint32_t, uint32_t, const void *)) X(void, Uniform1i, (int32_t, int32_t)) \
    X(void, Uniform2f, (int32_t, float, float)) X(void, UseProgram, (uint32_t)) \
    X(void, VertexAttribPointer, (uint32_t, int32_t, uint32_t, uint8_t, int32_t, const void *)) X(void, Viewport, (int32_t, int32_t, int32_t, int32_t))
#define CM_GL_FIELD(ret, name, args) ret (CM_GLAPI *name) args;
static struct { CM_GL_FUNCTIONS(CM_GL_FIELD) } cm_gl;

typedef void (*CmCodeAt)(void);
static bool cm_gl_find(CmCodeAt (*find)(const char *)) {
    bool all = true;
    CmCodeAt f;
#define CM_GL_LOAD(ret, name, args) f = find("gl" #name); memcpy(&cm_gl.name, &f, sizeof f); all = all && f;
    CM_GL_FUNCTIONS(CM_GL_LOAD)
    return all;
}

/* Makes what drawing needs, in the current context. */
static bool cm_gl_start(CmWindow *w) {
    static const char *const vertex =
        "attribute vec2 at; attribute vec2 uv; attribute vec4 color; uniform vec2 size; varying vec2 v_uv; varying vec4 v_color;"
        "void main() { v_uv = uv; v_color = color; gl_Position = vec4(at.x / size.x * 2.0 - 1.0, 1.0 - at.y / size.y * 2.0, 0.0, 1.0); }";
    static const char *const pixel =
        /* With less, phones miss the letters of a large texture by a part of a pixel. */
        "\n#ifdef GL_ES\n#ifdef GL_FRAGMENT_PRECISION_HIGH\nprecision highp float;\n#else\nprecision mediump float;\n#endif\n#endif\n"
        "uniform sampler2D image; varying vec2 v_uv; varying vec4 v_color;"
        "void main() { gl_FragColor = v_color * texture2D(image, v_uv); }";
    uint32_t p = cm_gl.CreateProgram(), v = cm_gl.CreateShader(0x8B31), f = cm_gl.CreateShader(0x8B30);
    cm_gl.ShaderSource(v, 1, &vertex, NULL);
    cm_gl.ShaderSource(f, 1, &pixel, NULL);
    cm_gl.CompileShader(v);
    cm_gl.CompileShader(f);
    cm_gl.AttachShader(p, v);
    cm_gl.AttachShader(p, f);
    cm_gl.BindAttribLocation(p, 0, "at");
    cm_gl.BindAttribLocation(p, 1, "uv");
    cm_gl.BindAttribLocation(p, 2, "color");
    cm_gl.LinkProgram(p);
    int32_t ok = 0;
    cm_gl.GetProgramiv(p, 0x8B82, &ok);
    if (!ok) return false;
    w->program = p;
    cm_gl.GenBuffers(2, w->buffers);
    return true;
}

static void cm_window_current(CmWindow *w);
static void cm_window_swap(CmWindow *w);
static bool cm_window_blit(CmWindow *w, const uint32_t *pixels, int32_t width, int32_t height);
#ifdef __ANDROID__
static bool cm_window_hold(CmWindow *w);
static void cm_window_place(CmWindow *w, int32_t *x, int32_t *y);
#else
static bool cm_window_hold(CmWindow *w) { cm_window_current(w); return true; }
static void cm_window_place(CmWindow *w, int32_t *x, int32_t *y) { (void)w; *x = *y = 0; }
#endif

/* Puts an image into the part of the texture `id`, from 0 to 255, that starts at (x, y). A part at (0, 0)
 * as large as the texture, or of one that has another size, makes it anew. */
void cm_window_texture(int64_t window, int32_t id, int32_t width, int32_t height, int32_t x, int32_t y, int32_t w, int32_t h, const uint32_t *pixels, bool smooth) {
    CmWindow *s = (CmWindow *)(intptr_t)window;
    if (!s->gl || id < 0 || id > 255) return;
    cm_window_current(s);
    bool made = s->textures[id] != 0;
    if (!made) cm_gl.GenTextures(1, &s->textures[id]);
    cm_gl.BindTexture(0x0DE1, s->textures[id]);
    cm_gl.PixelStorei(0x0CF5, 4);
    if (!made || s->texture_sizes[id][0] != width || s->texture_sizes[id][1] != height) {
        for (int i = 0; i < 2; i++) {
            cm_gl.TexParameteri(0x0DE1, 0x2800 + (uint32_t)i, smooth ? 0x2601 : 0x2600);
            cm_gl.TexParameteri(0x0DE1, 0x2802 + (uint32_t)i, 0x812F);
        }
        bool whole = x == 0 && y == 0 && w == width && h == height;
        cm_gl.TexImage2D(0x0DE1, 0, 0x1908, width, height, 0, 0x1908, 0x1401, whole ? pixels : NULL);
        s->texture_sizes[id][0] = width;
        s->texture_sizes[id][1] = height;
        if (whole) return;
    }
    cm_gl.TexSubImage2D(0x0DE1, 0, x, y, w, h, 0x1908, 0x1401, pixels);
}

void cm_window_forget_texture(int64_t window, int32_t id) {
    CmWindow *s = (CmWindow *)(intptr_t)window;
    if (!s->gl || id < 0 || id > 255 || !s->textures[id]) return;
    cm_window_current(s);
    cm_gl.DeleteTextures(1, &s->textures[id]);
    s->textures[id] = 0;
}

static void cm_gl_draw(CmWindow *s, const CmVertex *vertices, int64_t vertex_count, const uint32_t *indexes, int64_t index_count, const CmBatch *batches, int64_t batch_count, uint32_t clear) {
    int32_t left, below;
    cm_window_place(s, &left, &below);
    cm_gl.Viewport(left, below, s->width, s->height);
    cm_gl.Disable(0x0C11);
    cm_gl.ClearColor((float)(clear & 255) / 255.0f, (float)(clear >> 8 & 255) / 255.0f, (float)(clear >> 16 & 255) / 255.0f, 1.0f);
    cm_gl.Clear(0x4000);
    if (index_count == 0) return;
    cm_gl.Enable(0x0C11);
    cm_gl.Disable(0x0B44);
    cm_gl.Disable(0x0B71);
    cm_gl.Enable(0x0BE2);
    cm_gl.BlendFunc(1, 0x0303); /* colors have their alpha in them already */
    cm_gl.UseProgram(s->program);
    cm_gl.Uniform2f(cm_gl.GetUniformLocation(s->program, "size"), (float)s->width, (float)s->height);
    cm_gl.Uniform1i(cm_gl.GetUniformLocation(s->program, "image"), 0);
    cm_gl.ActiveTexture(0x84C0);
    cm_gl.BindBuffer(0x8892, s->buffers[0]);
    cm_gl.BufferData(0x8892, (intptr_t)(vertex_count * (int64_t)sizeof *vertices), vertices, 0x88E0);
    cm_gl.BindBuffer(0x8893, s->buffers[1]);
    cm_gl.BufferData(0x8893, (intptr_t)(index_count * 4), indexes, 0x88E0);
    for (uint32_t i = 0; i < 3; i++) cm_gl.EnableVertexAttribArray(i);
    cm_gl.VertexAttribPointer(0, 2, 0x1406, 0, sizeof *vertices, (void *)0);
    cm_gl.VertexAttribPointer(1, 2, 0x1406, 0, sizeof *vertices, (void *)8);
    cm_gl.VertexAttribPointer(2, 4, 0x1401, 1, sizeof *vertices, (void *)16);
    for (int64_t i = 0; i < batch_count; i++) {
        const CmBatch *b = &batches[i];
        if (b->w <= 0 || b->h <= 0 || b->count <= 0 || b->texture < 0 || b->texture > 255) continue;
        cm_gl.Scissor(left + b->x, below + s->height - b->y - b->h, b->w, b->h);
        cm_gl.BindTexture(0x0DE1, s->textures[b->texture]);
        cm_gl.DrawElements(0x0004, b->count, 0x1405, (const void *)(intptr_t)((int64_t)b->first * 4));
    }
}

/* Shows a picture made of triangles. */
void cm_window_draw(int64_t window, const CmVertex *vertices, int64_t vertex_count, const uint32_t *indexes, int64_t index_count, const CmBatch *batches, int64_t batch_count, uint32_t clear) {
    CmWindow *s = (CmWindow *)(intptr_t)window;
    if (!s->open || !s->gl || !cm_window_hold(s)) return;
    cm_gl_draw(s, vertices, vertex_count, indexes, index_count, batches, batch_count, clear);
    cm_window_swap(s);
}

/* The same picture, read back as colors from the top left, and not shown. */
void cm_window_read(int64_t window, const CmVertex *vertices, int64_t vertex_count, const uint32_t *indexes, int64_t index_count, const CmBatch *batches, int64_t batch_count, uint32_t clear, uint32_t *out) {
    CmWindow *s = (CmWindow *)(intptr_t)window;
    if (!s->open || !s->gl) return;
    cm_window_current(s);
    cm_gl_draw(s, vertices, vertex_count, indexes, index_count, batches, batch_count, clear);
    int32_t left, below;
    cm_window_place(s, &left, &below);
    cm_gl.PixelStorei(0x0D05, 4);
    for (int32_t y = 0; y < s->height; y++) cm_gl.ReadPixels(left, below + s->height - 1 - y, s->width, 1, 0x1908, 0x1401, out + (int64_t)y * s->width);
}

/* Shows a picture made of colors, for a window without OpenGL. */
bool cm_window_show(int64_t window, const uint32_t *pixels, int32_t width, int32_t height) {
    CmWindow *s = (CmWindow *)(intptr_t)window;
    return s->open && cm_window_blit(s, pixels, width, height);
}

bool cm_window_next(int64_t window, CmWinEvent *out) {
    CmWindow *s = (CmWindow *)(intptr_t)window;
    if (s->count == 0) return false;
    *out = s->events[s->first];
    s->first = (s->first + 1) % s->cap;
    s->count--;
    return true;
}

static int32_t cm_window_look(CmWindow *w);
static void cm_window_screen(CmWindow *w, int32_t *size);
/* 0 the width, 1 the height, 2 whether it has OpenGL, 3 whether it is open, 4 how it looks, 5 and 6 the size of its screen,
 * 7 how often the hardware forgot the textures, 8 whether a program listens that reads the screen aloud. */
int32_t cm_window_info(int64_t window, int32_t what) {
    CmWindow *s = (CmWindow *)(intptr_t)window;
    if (what == 4) return cm_window_look(s);
    if (what == 8) return cm_reader_on(s);
    if (what == 5 || what == 6) {
        int32_t size[2] = { 0, 0 };
        cm_window_screen(s, size);
        return size[what - 5];
    }
#ifdef __ANDROID__
    if (what == 7) return s->made - 1;
#else
    if (what == 7) return 0;
#endif
    return what == 0 ? s->width : what == 1 ? s->height : what == 2 ? s->gl : s->open;
}
float cm_window_scale(int64_t window) { return ((CmWindow *)(intptr_t)window)->scale; }

/* The text of the next event that has one, or of the clipboard after `cm_window_paste`; CM copies it. */
const char *cm_window_text(int64_t window) {
    static char *now;
    CmWindow *s = (CmWindow *)(intptr_t)window;
    if (s->drop_count == 0) return s->text ? s->text : "";
    CmStr path = s->dropped[s->drop_first];
    s->drop_first = (s->drop_first + 1) % 64;
    s->drop_count--;
    if (now) cm_free(now);
    now = cm_cstr(path);
    cm_release_String(path);
    return now;
}
/* An event that has a text: a path, or what is being composed. */
static void cm_window_texted(CmWindow *w, int32_t kind, CmStr text, float x, float y) {
    if (w->drop_count == 64) { cm_release_String(text); return; }
    w->dropped[(w->drop_first + w->drop_count++) % 64] = text;
    cm_event(w, (CmWinEvent){ .kind = kind, .x = x, .y = y });
}

static void cm_window_release(CmWindow *w) {
    cm_reader_close(w);
    while (w->drop_count > 0) cm_window_text((int64_t)(intptr_t)w);
    if (w->events) cm_free(w->events);
    if (w->text) cm_free(w->text);
    cm_free(w);
}

/* The edge of a window without a frame at a place: 1 left, 2 right, 4 top, 8 bottom, and their sums for the corners. */
static int32_t cm_window_edge(const CmWindow *w, float x, float y) {
    if (!w->frameless || w->look & 5) return 0;
    float wide = 5 * w->scale, corner = 16 * w->scale, right = (float)w->width - x, bottom = (float)w->height - y;
    if (x >= wide && y >= wide && right > wide && bottom > wide) return 0;
    return (x < corner ? 1 : right <= corner ? 2 : 0) | (y < corner ? 4 : bottom <= corner ? 8 : 0);
}

/* A picture in the middle of a square of this size, with colors that are not weaker where they let through: how systems want icons. */
static void cm_icon(const uint32_t *pixels, int32_t width, int32_t height, int32_t size, uint32_t *to) {
    int64_t all = width > height ? width : height, left = (all - width) / 2, top = (all - height) / 2;
    for (int64_t y = 0; y < size; y++) {
        for (int64_t x = 0; x < size; x++) {
            int64_t x1 = x * all / size, x2 = (x + 1) * all / size, y1 = y * all / size, y2 = (y + 1) * all / size;
            if (x2 == x1) x2++;
            if (y2 == y1) y2++;
            uint64_t sum[4] = { 0 }, count = (uint64_t)((x2 - x1) * (y2 - y1));
            for (int64_t v = y1 - top; v < y2 - top; v++) {
                for (int64_t u = x1 - left; u < x2 - left; u++) {
                    if (u < 0 || v < 0 || u >= width || v >= height) continue;
                    uint32_t c = pixels[v * width + u];
                    for (int i = 0; i < 4; i++) sum[i] += c >> 8 * i & 255;
                }
            }
            uint32_t color[3] = { 0 };
            for (int i = 0; i < 3 && sum[3]; i++) {
                uint64_t c = (sum[i] * 255 + sum[3] / 2) / sum[3];
                color[i] = c > 255 ? 255 : (uint32_t)c;
            }
            to[y * size + x] = (uint32_t)((sum[3] + count / 2) / count) << 24 | color[0] << 16 | color[1] << 8 | color[2];
        }
    }
}

#ifdef _WIN32
/* ---- Windows ---- */
typedef struct { int32_t left, top, right, bottom; } CmRect;
typedef struct { int32_t x, y; } CmPoint;
typedef struct { void *hwnd; uint32_t message; uintptr_t w; intptr_t l; uint32_t time; CmPoint at; uint32_t extra; } CmMsg;
typedef intptr_t (__stdcall *CmWndProc)(void *, uint32_t, uintptr_t, intptr_t);
typedef struct { uint32_t size, style; CmWndProc proc; int32_t a, b; void *instance, *icon, *cursor, *brush; const wchar_t *menu, *name; void *small_icon; } CmWndClass;
typedef struct { uint16_t size, version; uint32_t flags; uint8_t type, bits, a[6], alpha, b[7], depth, stencil, c[3]; uint32_t d[3]; } CmPixelFormat;
typedef struct { uint32_t size, flags; void *hwnd; uint32_t time; } CmTrack;
typedef struct { uint32_t size; CmRect monitor, work; uint32_t flags; } CmMonitor;
typedef struct { uint32_t style; CmPoint at; CmRect area; } CmComposition;
typedef struct { uint32_t size; void *hwnd; uint32_t message, edge; CmRect at; intptr_t more; } CmTaskbar;
typedef struct { uint32_t size; int32_t w, h; uint16_t planes, bits; uint32_t compression, image; int32_t dx, dy; uint32_t used, important; uint32_t colors[3]; } CmBitmap;

#define CM_USER32(X) \
    X(uint16_t, RegisterClassExW, (const CmWndClass *)) \
    X(void *, CreateWindowExW, (uint32_t, const wchar_t *, const wchar_t *, uint32_t, int, int, int, int, void *, void *, void *, void *)) \
    X(int, DestroyWindow, (void *)) X(intptr_t, DefWindowProcW, (void *, uint32_t, uintptr_t, intptr_t)) X(int, ShowWindow, (void *, int)) \
    X(int, PeekMessageW, (CmMsg *, void *, uint32_t, uint32_t, uint32_t)) X(int, TranslateMessage, (const CmMsg *)) X(intptr_t, DispatchMessageW, (const CmMsg *)) \
    X(uint32_t, MsgWaitForMultipleObjectsEx, (uint32_t, void *const *, uint32_t, uint32_t, uint32_t)) X(int, PostMessageW, (void *, uint32_t, uintptr_t, intptr_t)) \
    X(intptr_t, SetWindowLongPtrW, (void *, int, intptr_t)) X(intptr_t, GetWindowLongPtrW, (void *, int)) X(int, GetClientRect, (void *, CmRect *)) \
    X(int, GetWindowRect, (void *, CmRect *)) X(int, SetWindowPos, (void *, void *, int, int, int, int, uint32_t)) X(int, SetWindowTextW, (void *, const wchar_t *)) \
    X(void *, GetDC, (void *)) X(int, ReleaseDC, (void *, void *)) X(int, ValidateRect, (void *, const CmRect *)) X(int16_t, GetKeyState, (int)) \
    X(void *, SetCapture, (void *)) X(int, ReleaseCapture, (void)) X(int, ScreenToClient, (void *, CmPoint *)) X(int, TrackMouseEvent, (CmTrack *)) \
    X(void *, LoadCursorW, (void *, const wchar_t *)) X(void *, SetCursor, (void *)) X(void *, LoadIconW, (void *, const wchar_t *)) \
    X(uintptr_t, SetTimer, (void *, uintptr_t, uint32_t, void *)) X(int, KillTimer, (void *, uintptr_t)) X(int, AdjustWindowRectEx, (CmRect *, uint32_t, int, uint32_t)) \
    X(int, OpenClipboard, (void *)) X(int, CloseClipboard, (void)) X(int, EmptyClipboard, (void)) X(void *, GetClipboardData, (uint32_t)) X(void *, SetClipboardData, (uint32_t, void *)) \
    X(void *, MonitorFromWindow, (void *, uint32_t)) X(int, GetMonitorInfoW, (void *, CmMonitor *)) X(int, IsZoomed, (void *)) X(int, SetForegroundWindow, (void *)) \
    X(void *, CreateIconFromResourceEx, (const void *, uint32_t, int, uint32_t, int, int, uint32_t)) X(int, DestroyIcon, (void *)) X(intptr_t, SendMessageW, (void *, uint32_t, uintptr_t, intptr_t)) \
    X(int, IsIconic, (void *)) X(void *, MonitorFromRect, (const CmRect *, uint32_t)) X(int, GetCursorPos, (CmPoint *))
#define CM_GDI32(X) \
    X(int, ChoosePixelFormat, (void *, const CmPixelFormat *)) X(int, SetPixelFormat, (void *, int, const CmPixelFormat *)) X(int, SwapBuffers, (void *)) \
    X(int, StretchDIBits, (void *, int, int, int, int, int, int, int, int, const void *, const CmBitmap *, uint32_t, uint32_t))
#define CM_OPENGL32(X) \
    X(void *, wglCreateContext, (void *)) X(int, wglDeleteContext, (void *)) X(int, wglMakeCurrent, (void *, void *)) X(CmCodeAt, wglGetProcAddress, (const char *))
#define CM_WIN_FIELD(ret, name, args) ret (__stdcall *name) args;
static struct { CM_USER32(CM_WIN_FIELD) CM_GDI32(CM_WIN_FIELD) CM_OPENGL32(CM_WIN_FIELD) } cm_win;

__declspec(dllimport) void *__stdcall LoadLibraryW(const wchar_t *);
__declspec(dllimport) void *__stdcall GetProcAddress(void *, const char *);
__declspec(dllimport) void *__stdcall GetModuleHandleW(const wchar_t *);
__declspec(dllimport) uint32_t __stdcall GetConsoleProcessList(uint32_t *, uint32_t);
__declspec(dllimport) int __stdcall FreeConsole(void);
__declspec(dllimport) uint32_t __stdcall GetCurrentThreadId(void);
__declspec(dllimport) void *__stdcall ConvertThreadToFiber(void *);
__declspec(dllimport) void *__stdcall CreateFiber(size_t, void (__stdcall *)(void *), void *);
__declspec(dllimport) void __stdcall SwitchToFiber(void *);
__declspec(dllimport) void *__stdcall GlobalAlloc(uint32_t, size_t);
__declspec(dllimport) void *__stdcall GlobalLock(void *);
__declspec(dllimport) int __stdcall GlobalUnlock(void *);
__declspec(dllimport) void *__stdcall GlobalFree(void *);

/* Functions that not every Windows has. */
static int (__stdcall *cm_dpi_aware)(void *);
static uint32_t (__stdcall *cm_dpi_of)(void *);
static int (__stdcall *cm_adjust_dpi)(CmRect *, uint32_t, int, uint32_t, uint32_t);
static int32_t (__stdcall *cm_dwm_set)(void *, uint32_t, const void *, uint32_t);
static int32_t (__stdcall *cm_dwm_extend)(void *, const int32_t *);
static uintptr_t (__stdcall *cm_taskbar)(uint32_t, CmTaskbar *);
static void *(__stdcall *cm_ime_open)(void *);
static int (__stdcall *cm_ime_close)(void *, void *);
static int (__stdcall *cm_ime_place)(void *, const CmComposition *);
static void (__stdcall *cm_drop_accept)(void *, int);
static uint32_t (__stdcall *cm_drop_file)(void *, uint32_t, wchar_t *, uint32_t);
static int (__stdcall *cm_drop_point)(void *, CmPoint *);
static void (__stdcall *cm_drop_end)(void *);
static void *cm_opengl32;
static int (__stdcall *cm_wake_thread)(uint32_t, uint32_t, uintptr_t, intptr_t);
static volatile uint32_t cm_window_thread;

static CmCodeAt cm_code_at(void *library, const char *name) {
    void *p = GetProcAddress(library, name);
    CmCodeAt f;
    memcpy(&f, &p, sizeof p);
    return f;
}

/* UTF-16 as a text of CM. */
static CmStr cm_str_wide(const wchar_t *w) {
    cm_buf_add_wide(w);
    return cm_f___buf_take();
}

static CmCodeAt cm_gl_windows(const char *name) {
    CmCodeAt f = cm_win.wglGetProcAddress(name);
    /* Some drivers give small numbers for what they do not have. */
    return (intptr_t)f > 3 || (intptr_t)f < -1 ? f : cm_code_at(cm_opengl32, name);
}

static void cm_optional(void *to, const wchar_t *library, const char *name) {
    void *lib = LoadLibraryW(library);
    CmCodeAt f = lib ? cm_code_at(lib, name) : NULL;
    memcpy(to, &f, sizeof f);
}

static bool cm_windows_found(void) {
    static int found = -1;
    if (found >= 0) return found;
    void *user = LoadLibraryW(L"user32.dll"), *gdi = LoadLibraryW(L"gdi32.dll");
    cm_opengl32 = LoadLibraryW(L"opengl32.dll");
    bool all = user && gdi;
    CmCodeAt f;
#define CM_WIN_LOAD(ret, name, args) f = cm_code_at(lib, #name); memcpy(&cm_win.name, &f, sizeof f); all = all && f;
    if (all) {
        void *lib = user;
        CM_USER32(CM_WIN_LOAD)
        lib = gdi;
        CM_GDI32(CM_WIN_LOAD)
    }
    if (all && cm_opengl32) {
        bool needed = all;
        void *lib = cm_opengl32;
        CM_OPENGL32(CM_WIN_LOAD)
        if (!all) cm_opengl32 = NULL;
        all = needed;
    }
    cm_optional(&cm_wake_thread, L"user32.dll", "PostThreadMessageW");
    cm_optional(&cm_dpi_aware, L"user32.dll", "SetProcessDpiAwarenessContext");
    cm_optional(&cm_dpi_of, L"user32.dll", "GetDpiForWindow");
    cm_optional(&cm_adjust_dpi, L"user32.dll", "AdjustWindowRectExForDpi");
    cm_optional(&cm_dwm_set, L"dwmapi.dll", "DwmSetWindowAttribute");
    cm_optional(&cm_dwm_extend, L"dwmapi.dll", "DwmExtendFrameIntoClientArea");
    cm_optional(&cm_taskbar, L"shell32.dll", "SHAppBarMessage");
    cm_optional(&cm_ime_open, L"imm32.dll", "ImmGetContext");
    cm_optional(&cm_ime_close, L"imm32.dll", "ImmReleaseContext");
    cm_optional(&cm_ime_place, L"imm32.dll", "ImmSetCompositionWindow");
    cm_optional(&cm_drop_accept, L"shell32.dll", "DragAcceptFiles");
    cm_optional(&cm_drop_file, L"shell32.dll", "DragQueryFileW");
    cm_optional(&cm_drop_point, L"shell32.dll", "DragQueryPoint");
    cm_optional(&cm_drop_end, L"shell32.dll", "DragFinish");
    found = all;
    return all;
}

static int32_t cm_keys_now(void) {
    return (cm_win.GetKeyState(0x10) < 0) | (cm_win.GetKeyState(0x11) < 0) << 1 | (cm_win.GetKeyState(0x12) < 0) << 2
        | (cm_win.GetKeyState(0x5B) < 0 || cm_win.GetKeyState(0x5C) < 0) << 3;
}

static int32_t cm_key_of(uintptr_t vk) {
    if ((vk >= '0' && vk <= '9') || (vk >= 'A' && vk <= 'Z')) return (int32_t)vk;
    if (vk >= 0x70 && vk <= 0x87) return CM_KEY_F1 + (int32_t)vk - 0x70;
    if (vk >= 0x60 && vk <= 0x69) return '0' + (int32_t)vk - 0x60;
    switch (vk) {
    case 0x1B: return CM_KEY_ESCAPE; case 0x0D: return CM_KEY_ENTER; case 0x09: return CM_KEY_TAB; case 0x08: return CM_KEY_BACKSPACE;
    case 0x2E: return CM_KEY_DELETE; case 0x2D: return CM_KEY_INSERT; case 0x25: return CM_KEY_LEFT; case 0x27: return CM_KEY_RIGHT;
    case 0x26: return CM_KEY_UP; case 0x28: return CM_KEY_DOWN; case 0x24: return CM_KEY_HOME; case 0x23: return CM_KEY_END;
    case 0x21: return CM_KEY_PAGE_UP; case 0x22: return CM_KEY_PAGE_DOWN; case 0x10: return CM_KEY_SHIFT; case 0x11: return CM_KEY_CTRL;
    case 0x12: return CM_KEY_ALT; case 0x5B: case 0x5C: return CM_KEY_SUPER; case 0x5D: return CM_KEY_MENU; case 0x20: return ' ';
    case 0xBB: case 0x6B: return '+'; case 0xBD: case 0x6D: return '-'; case 0xBC: return ','; case 0xBE: case 0x6E: return '.';
    case 0x6A: return '*'; case 0x6F: return '/'; case 0xBF: return '/'; case 0xBA: return ';'; case 0xDE: return '\'';
    case 0xDB: return '['; case 0xDD: return ']'; case 0xDC: return '\\'; case 0xC0: return '`';
    }
    return 0;
}

/* Moving and resizing a window keeps Windows busy until the button is up. So what reads its messages is
 * in a fiber of its own, which goes back to the program in between. */
static void *cm_fiber_main, *cm_fiber_events;
static bool cm_in_events, cm_sizing;
static void cm_back_to_program(void) { if (cm_in_events) { cm_in_events = false; SwitchToFiber(cm_fiber_main); } }
static void __stdcall cm_read_events(void *unused) {
    (void)unused;
    for (;;) {
        CmMsg m;
        while (cm_win.PeekMessageW(&m, NULL, 0, 0, 1)) {
            cm_win.TranslateMessage(&m);
            cm_win.DispatchMessageW(&m);
        }
        cm_back_to_program();
    }
}

static void cm_size_now(CmWindow *w) {
    CmRect r;
    cm_win.GetClientRect(w->hwnd, &r);
    if (r.right <= 0 || r.bottom <= 0 || cm_win.IsIconic(w->hwnd)) return;
    uint32_t dpi = cm_dpi_of ? cm_dpi_of(w->hwnd) : 96;
    w->width = r.right;
    w->height = r.bottom;
    w->scale = (float)dpi / 96.0f;
    cm_event(w, (CmWinEvent){ .kind = CM_EV_SIZE, .a = r.right, .b = r.bottom });
}

/* The outside of a window that has room for this many points inside. */
static CmRect cm_outside(const CmWindow *w, int32_t width, int32_t height, uint32_t dpi) {
    CmRect r = { 0, 0, (int32_t)((int64_t)width * dpi / 96), (int32_t)((int64_t)height * dpi / 96) };
    if (w->frameless) return r;
    if (cm_adjust_dpi) cm_adjust_dpi(&r, w->style, 0, 0, dpi);
    else cm_win.AdjustWindowRectEx(&r, w->style, 0, 0);
    return r;
}

/* Windows wants a maximized window larger than the screen, since its frame is then outside. One without a frame
 * takes the part of the screen that is free, and leaves two pixels where the taskbar hides. */
static void cm_free_part(CmRect *r) {
    CmMonitor m = { .size = sizeof m };
    if (!cm_win.GetMonitorInfoW(cm_win.MonitorFromRect(r, 2), &m)) return;
    *r = m.work;
    for (uint32_t edge = 0; cm_taskbar && edge < 4; edge++) {
        CmTaskbar bar = { .size = sizeof bar, .edge = edge, .at = m.monitor };
        if (!cm_taskbar(11, &bar)) continue;
        if (edge == 0) r->left += 2;
        if (edge == 1) r->top += 2;
        if (edge == 2) r->right -= 2;
        if (edge == 3) r->bottom -= 2;
    }
}

/* For programs that read the screen: see `window_reader_windows.h`. */
static bool cm_reader_message(CmWindow *w, uint32_t m, uintptr_t wp, intptr_t lp, intptr_t *answer);

static intptr_t __stdcall cm_window_proc(void *hwnd, uint32_t m, uintptr_t wp, intptr_t lp) {
    CmWindow *w = (CmWindow *)cm_win.GetWindowLongPtrW(hwnd, -21);
    if (!w) return cm_win.DefWindowProcW(hwnd, m, wp, lp);
    float x = (float)(int16_t)(lp & 0xFFFF), y = (float)(int16_t)(lp >> 16 & 0xFFFF);
    intptr_t answer = 0;
    if (cm_reader_message(w, m, wp, lp, &answer)) return answer;
    switch (m) {
    case 0x0010: cm_event(w, (CmWinEvent){ .kind = CM_EV_CLOSE }); return 0;
    case 0x0005: cm_size_now(w); if (cm_sizing) cm_back_to_program(); return 0;
    case 0x000F: cm_win.ValidateRect(hwnd, NULL); cm_event(w, (CmWinEvent){ .kind = CM_EV_SIZE, .a = w->width, .b = w->height }); return 0;
    case 0x0014: return 1; /* the program paints all of it */
    case 0x0024: if (w->smallest[0] > 0) {
        /* the fourth of its five points is how small it can be */
        CmRect r = cm_outside(w, w->smallest[0], w->smallest[1], cm_dpi_of ? cm_dpi_of(hwnd) : 96);
        ((CmPoint *)lp)[3] = (CmPoint){ r.right - r.left, r.bottom - r.top };
        return 0;
    } break;
    /* Without a frame, all of the window is for the program. Windows still knows a frame, so that the window has a shadow
     * and goes to the side of the screen, but must not draw it. */
    case 0x0083: if (w->frameless && wp) {
        if (cm_win.IsZoomed(hwnd) && !w->asked_full) cm_free_part((CmRect *)lp);
        return 0;
    } break;
    case 0x0085: case 0x00AE: case 0x00AF: if (w->frameless) return 0; break;
    case 0x0086: if (w->frameless) return cm_win.DefWindowProcW(hwnd, m, wp, -1); break;
    case 0x0084: if (w->frameless) {
        static const uint8_t of[] = { 1, 10, 11, 0, 12, 13, 14, 0, 15, 16, 17 };
        CmPoint at = { (int32_t)x, (int32_t)y };
        cm_win.ScreenToClient(hwnd, &at);
        cm_window_look(w);
        return of[cm_window_edge(w, (float)at.x, (float)at.y)];
    } break;
    case 0x0231: cm_sizing = true; cm_win.SetTimer(hwnd, 1, 8, NULL); return 0;
    case 0x0232: cm_sizing = false; cm_win.KillTimer(hwnd, 1); return 0;
    case 0x0113: if (cm_sizing) cm_back_to_program(); return 0;
    case 0x02E0: {
        const CmRect *r = (const CmRect *)lp;
        cm_win.SetWindowPos(hwnd, NULL, r->left, r->top, r->right - r->left, r->bottom - r->top, 0x14);
        cm_size_now(w);
        return 0;
    }
    case 0x0007: case 0x0008: cm_event(w, (CmWinEvent){ .kind = CM_EV_FOCUS, .a = m == 0x0007 }); return 0;
    case 0x0200:
        if (!w->tracked) {
            CmTrack t = { sizeof t, 2, hwnd, 0 };
            w->tracked = cm_win.TrackMouseEvent(&t) != 0;
        }
        cm_event(w, (CmWinEvent){ .kind = CM_EV_MOVE, .keys = cm_keys_now(), .x = x, .y = y });
        return 0;
    case 0x02A3: w->tracked = false; cm_event(w, (CmWinEvent){ .kind = CM_EV_LEAVE }); return 0;
    case 0x0201: case 0x0202: case 0x0203: case 0x0204: case 0x0205: case 0x0206: case 0x0207: case 0x0208: case 0x0209: case 0x020B: case 0x020C: case 0x020D: {
        int32_t button = m <= 0x0203 ? 0 : m <= 0x0206 ? 1 : m <= 0x0209 ? 2 : (wp >> 16 & 0xFFFF) == 1 ? 3 : 4;
        bool down = m != 0x0202 && m != 0x0205 && m != 0x0208 && m != 0x020C;
        if (down && w->buttons == 0) cm_win.SetCapture(hwnd);
        w->buttons = down ? w->buttons | 1 << button : w->buttons & ~(1 << button);
        if (w->buttons == 0) cm_win.ReleaseCapture();
        cm_event(w, (CmWinEvent){ .kind = CM_EV_BUTTON, .a = button, .b = down, .keys = cm_keys_now(), .x = x, .y = y });
        return m >= 0x020B;
    }
    case 0x020A: case 0x020E: {
        CmPoint at = { (int16_t)(lp & 0xFFFF), (int16_t)(lp >> 16 & 0xFFFF) };
        (void)at;
        float d = (float)(int16_t)(wp >> 16 & 0xFFFF) / 120.0f;
        cm_event(w, (CmWinEvent){ .kind = CM_EV_WHEEL, .keys = cm_keys_now(), .x = m == 0x020E ? -d : 0, .y = m == 0x020A ? d : 0 });
        return 0;
    }
    case 0x0100: case 0x0101: case 0x0104: case 0x0105: {
        int32_t key = cm_key_of(wp);
        if (key) cm_event(w, (CmWinEvent){ .kind = CM_EV_KEY, .a = key, .b = m == 0x0100 || m == 0x0104 ? ((lp >> 30 & 1) ? 2 : 1) : 0, .keys = cm_keys_now() });
        /* Alt alone, or with a letter, would open the menu that the window does not have. */
        if (m == 0x0104 && wp == 0x73) break;
        return 0;
    }
    case 0x0112: if ((wp & 0xFFF0) == 0xF100) return 0; break;
    case 0x0102: {
        uint32_t c = (uint32_t)wp;
        if (c >= 0xD800 && c < 0xDC00) { w->high = (uint16_t)c; return 0; }
        if (c >= 0xDC00 && c < 0xE000) {
            if (!w->high) return 0;
            c = 0x10000 + ((uint32_t)(w->high - 0xD800) << 10) + (c - 0xDC00);
        }
        w->high = 0;
        if (c >= 32 && c != 127) cm_event(w, (CmWinEvent){ .kind = CM_EV_TEXT, .a = (int32_t)c, .keys = cm_keys_now() });
        return 0;
    }
    case 0x0020: if ((lp & 0xFFFF) == 1) { cm_win.SetCursor(w->cursor); return 1; } break;
    case 0x0233: {
        void *drop = (void *)wp;
        CmPoint at = { 0, 0 };
        cm_drop_point(drop, &at);
        uint32_t n = cm_drop_file(drop, 0xFFFFFFFF, NULL, 0);
        for (uint32_t i = 0; i < n; i++) {
            uint32_t size = cm_drop_file(drop, i, NULL, 0) + 1;
            wchar_t *name = cm_alloc(size * sizeof *name);
            cm_drop_file(drop, i, name, size);
            cm_window_texted(w, CM_EV_DROP, cm_str_wide(name), (float)at.x, (float)at.y);
            cm_free(name);
        }
        cm_drop_end(drop);
        return 0;
    }
    }
    return cm_win.DefWindowProcW(hwnd, m, wp, lp);
}

static void cm_window_current(CmWindow *w) { cm_win.wglMakeCurrent(w->dc, w->rc); }
static void cm_window_swap(CmWindow *w) { cm_win.SwapBuffers(w->dc); }
static bool cm_window_blit(CmWindow *w, const uint32_t *pixels, int32_t width, int32_t height) {
    CmBitmap b = { .size = 40, .w = width, .h = -height, .planes = 1, .bits = 32, .compression = 3, .colors = { 0xFF, 0xFF00, 0xFF0000 } };
    return cm_win.StretchDIBits(w->dc, 0, 0, w->width, w->height, 0, 0, width, height, pixels, &b, 0, 0x00CC0020) != 0;
}

static int32_t cm_window_look(CmWindow *w) {
    return w->look = (cm_win.IsZoomed(w->hwnd) != 0) | (cm_win.IsIconic(w->hwnd) != 0) << 1 | w->asked_full << 2;
}
static void cm_window_screen(CmWindow *w, int32_t *size) {
    CmMonitor m = { .size = sizeof m };
    if (!cm_win.GetMonitorInfoW(cm_win.MonitorFromWindow(w->hwnd, 2), &m)) return;
    size[0] = m.monitor.right - m.monitor.left;
    size[1] = m.monitor.bottom - m.monitor.top;
}

int64_t cm_window_open(const char *title, int32_t width, int32_t height, bool shown, bool software, bool frame, const char *name) {
    (void)name;
    static bool registered;
    if (!cm_windows_found()) return 0;
    void *instance = GetModuleHandleW(NULL);
    if (!registered) {
        /* A console that Windows opened only for this program is in the way. */
        uint32_t others[2];
        if (GetConsoleProcessList(others, 2) == 1) FreeConsole();
        if (cm_dpi_aware) cm_dpi_aware((void *)(intptr_t)-4);
        CmWndClass c = { .size = sizeof c, .style = 0x23, .proc = cm_window_proc, .instance = instance, .icon = cm_win.LoadIconW(NULL, (const wchar_t *)32512), .name = L"CM window" };
        if (!cm_win.RegisterClassExW(&c)) return 0;
        registered = true;
        cm_window_thread = GetCurrentThreadId();
        cm_fiber_main = ConvertThreadToFiber(NULL);
        cm_fiber_events = CreateFiber(1 << 20, cm_read_events, NULL);
    }
    CmWindow *w = cm_alloc(sizeof *w);
    memset(w, 0, sizeof *w);
    w->style = 0x00CF0000;
    w->frameless = !frame;
    wchar_t *wide = cm_path((CmStr){ title, (int64_t)strlen(title), NULL });
    w->hwnd = cm_win.CreateWindowExW(0, L"CM window", wide, w->style, (int)0x80000000, (int)0x80000000, 100, 100, NULL, NULL, instance, NULL);
    cm_free(wide);
    if (!w->hwnd) { cm_window_release(w); return 0; }
    w->open = true;
    w->cursor = cm_win.LoadCursorW(NULL, (const wchar_t *)32512);
    uint32_t dpi = cm_dpi_of ? cm_dpi_of(w->hwnd) : 96;
    if (!frame) {
        cm_win.SetWindowLongPtrW(w->hwnd, -21, (intptr_t)w);
        const int32_t shadow[4] = { 0, 0, 1, 0 }, round = 2;
        if (cm_dwm_extend) cm_dwm_extend(w->hwnd, shadow);
        if (cm_dwm_set) cm_dwm_set(w->hwnd, 33, &round, sizeof round); /* the corners of Windows 11 */
    }
    CmRect r = cm_outside(w, width, height, dpi);
    CmMonitor screen = { .size = sizeof screen };
    cm_win.GetMonitorInfoW(cm_win.MonitorFromWindow(w->hwnd, 2), &screen);
    int32_t ow = r.right - r.left, oh = r.bottom - r.top, sw = screen.work.right - screen.work.left, sh = screen.work.bottom - screen.work.top;
    if (ow > sw) ow = sw;
    if (oh > sh) oh = sh;
    cm_win.SetWindowPos(w->hwnd, NULL, screen.work.left + (sw - ow) / 2, screen.work.top + (sh - oh) / 2, ow, oh, frame ? 0x14 : 0x34);
    w->dc = cm_win.GetDC(w->hwnd);
    if (cm_opengl32 && !software) {
        CmPixelFormat f = { .size = sizeof f, .version = 1, .flags = 0x25, .bits = 32, .alpha = 8 };
        int format = cm_win.ChoosePixelFormat(w->dc, &f);
        if (format && cm_win.SetPixelFormat(w->dc, format, &f) && (w->rc = cm_win.wglCreateContext(w->dc)) != NULL) {
            cm_window_current(w);
            w->gl = cm_gl_find(cm_gl_windows) && cm_gl_start(w);
            int (__stdcall *interval)(int);
            CmCodeAt at = cm_win.wglGetProcAddress("wglSwapIntervalEXT");
            memcpy(&interval, &at, sizeof at);
            if (at) interval(1);
        }
    }
    cm_win.SetWindowLongPtrW(w->hwnd, -21, (intptr_t)w);
    if (cm_drop_accept) cm_drop_accept(w->hwnd, 1);
    cm_size_now(w);
    if (shown) cm_win.ShowWindow(w->hwnd, 5);
    return (int64_t)(intptr_t)w;
}

void cm_window_close(int64_t window) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    cm_win.SetWindowLongPtrW(w->hwnd, -21, 0);
    cm_reader_close(w);
    if (w->rc) {
        cm_win.wglMakeCurrent(NULL, NULL);
        cm_win.wglDeleteContext(w->rc);
    }
    cm_win.ReleaseDC(w->hwnd, w->dc);
    cm_win.DestroyWindow(w->hwnd);
    for (int i = 0; i < 2; i++) if (w->icons[i]) cm_win.DestroyIcon(w->icons[i]);
    cm_window_release(w);
}

/* Reads what happened. Waits that many milliseconds for something if there is nothing, or forever below 0. */
void cm_window_wait(int64_t window, int32_t ms) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    if (w->count == 0 && ms != 0 && !cm_sizing) cm_win.MsgWaitForMultipleObjectsEx(0, NULL, (uint32_t)ms, 0x1CFF, 4);
    cm_in_events = true;
    SwitchToFiber(cm_fiber_events);
}

/* Ends a wait, from any thread. */
void cm_window_wake(void) { if (cm_window_thread) cm_wake_thread(cm_window_thread, 0x0400, 0, 0); }

void cm_window_title(int64_t window, const char *title) {
    cm_reader_title((CmWindow *)(intptr_t)window, title);
    wchar_t *name = cm_path((CmStr){ title, (int64_t)strlen(title), NULL });
    cm_win.SetWindowTextW(((CmWindow *)(intptr_t)window)->hwnd, name);
    cm_free(name);
}

/* 0 arrow, 1 text, 2 hand, 3 to the sides, 4 up and down, 5 and 6 the diagonals, 7 move, 8 not allowed, 9 wait, 10 none. */
void cm_window_cursor(int64_t window, int32_t which) {
    static const int32_t of[] = { 32512, 32513, 32649, 32644, 32645, 32642, 32643, 32646, 32648, 32514 };
    CmWindow *w = (CmWindow *)(intptr_t)window;
    void *c = which >= 0 && which < 10 ? cm_win.LoadCursorW(NULL, (const wchar_t *)(intptr_t)of[which]) : NULL;
    if (c == w->cursor) return;
    w->cursor = c;
    if (w->tracked) cm_win.SetCursor(c);
}

/* 0 minimizes it, 1 maximizes, 2 the size from before, 3 the whole screen, 4 no longer, 5 in front, 6 a dark frame, 7 a light one. */
void cm_window_state(int64_t window, int32_t what) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    if (what <= 2) cm_win.ShowWindow(w->hwnd, what == 0 ? 6 : what == 1 ? 3 : 9);
    if (what == 3 && !w->asked_full) {
        CmMonitor m = { .size = sizeof m };
        CmRect r;
        cm_win.GetWindowRect(w->hwnd, &r);
        memcpy(w->old, &r, sizeof r);
        cm_win.GetMonitorInfoW(cm_win.MonitorFromWindow(w->hwnd, 2), &m);
        w->asked_full = true;
        cm_win.SetWindowLongPtrW(w->hwnd, -16, (intptr_t)(0x90000000u));
        cm_win.SetWindowPos(w->hwnd, NULL, m.monitor.left, m.monitor.top, m.monitor.right - m.monitor.left, m.monitor.bottom - m.monitor.top, 0x24);
    }
    if (what == 4 && w->asked_full) {
        w->asked_full = false;
        cm_win.SetWindowLongPtrW(w->hwnd, -16, (intptr_t)(w->style | 0x10000000u));
        cm_win.SetWindowPos(w->hwnd, NULL, w->old[0], w->old[1], w->old[2] - w->old[0], w->old[3] - w->old[1], 0x24);
    }
    if (what == 5) cm_win.SetForegroundWindow(w->hwnd);
    if (what >= 6 && cm_dwm_set) {
        int32_t dark = what == 6;
        cm_dwm_set(w->hwnd, 20, &dark, sizeof dark);
    }
}

void cm_window_move(int64_t window) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    if (!(w->buttons & 1)) return;
    CmPoint at = { 0, 0 };
    cm_win.GetCursorPos(&at);
    w->buttons = 0;
    cm_win.ReleaseCapture();
    cm_event(w, (CmWinEvent){ .kind = CM_EV_BUTTON, .a = 0, .b = 0, .x = -1, .y = -1 });
    /* as if the title bar was clicked */
    cm_win.PostMessageW(w->hwnd, 0x00A1, 2, (intptr_t)((uint32_t)(at.x & 0xFFFF) | (uint32_t)(at.y & 0xFFFF) << 16));
}

void cm_window_smallest(int64_t window, int32_t width, int32_t height) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    w->smallest[0] = width;
    w->smallest[1] = height;
}

/* A small one for the title bar and a large one for the taskbar, each as in a file of icons. */
void cm_window_icon(int64_t window, int32_t width, int32_t height, const uint32_t *pixels) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    for (int i = 0; i < 2; i++) {
        int32_t size = (int32_t)((i ? 32.0f : 16.0f) * w->scale), mask = (size + 31) / 32 * 4 * size;
        size_t bytes = 40 + (size_t)size * (size_t)size * 4 + (size_t)mask;
        uint32_t *all = cm_alloc(bytes), *one = cm_alloc((size_t)size * (size_t)size * 4);
        memset(all, 0, bytes);
        all[0] = 40;
        all[1] = (uint32_t)size;
        all[2] = (uint32_t)size * 2;
        all[3] = 1 | 32u << 16;
        cm_icon(pixels, width, height, size, one);
        for (int32_t y = 0; y < size; y++) memcpy(all + 10 + (size_t)(size - 1 - y) * (size_t)size, one + (size_t)y * (size_t)size, (size_t)size * 4);
        void *icon = cm_win.CreateIconFromResourceEx(all, (uint32_t)bytes, 1, 0x00030000, size, size, 0);
        cm_free(all);
        cm_free(one);
        if (!icon) continue;
        cm_win.SendMessageW(w->hwnd, 0x0080, (uintptr_t)i, (intptr_t)icon);
        if (w->icons[i]) cm_win.DestroyIcon(w->icons[i]);
        w->icons[i] = icon;
    }
}

/* Where the text that is being composed belongs: its left and top in pixels. */
void cm_window_compose_at(int64_t window, int32_t x, int32_t y) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    void *c = cm_ime_open && cm_ime_close && cm_ime_place ? cm_ime_open(w->hwnd) : NULL;
    if (!c) return;
    CmComposition at = { .style = 2, .at = { x, y } };
    cm_ime_place(c, &at);
    cm_ime_close(w->hwnd, c);
}

void cm_window_copy(int64_t window, const char *text) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    wchar_t *wide = cm_path((CmStr){ text, (int64_t)strlen(text), NULL });
    size_t size = (wcslen(wide) + 1) * sizeof *wide;
    if (cm_win.OpenClipboard(w->hwnd)) {
        void *m = GlobalAlloc(2, size);
        if (m) {
            memcpy(GlobalLock(m), wide, size);
            GlobalUnlock(m);
            cm_win.EmptyClipboard();
            if (!cm_win.SetClipboardData(13, m)) GlobalFree(m);
        }
        cm_win.CloseClipboard();
    }
    cm_free(wide);
}

/* The text of the clipboard, for `cm_window_text`. */
void cm_window_paste(int64_t window) {
    CmWindow *w = (CmWindow *)(intptr_t)window;
    if (w->text) cm_free(w->text);
    w->text = NULL;
    if (!cm_win.OpenClipboard(w->hwnd)) return;
    void *m = cm_win.GetClipboardData(13);
    const wchar_t *wide = m ? GlobalLock(m) : NULL;
    if (wide) {
        CmStr s = cm_str_wide(wide);
        w->text = cm_alloc((size_t)s.len + 1);
        memcpy(w->text, s.ptr, (size_t)s.len);
        w->text[s.len] = 0;
        cm_release_String(s);
        GlobalUnlock(m);
    }
    cm_win.CloseClipboard();
}
/* ---- the dialogs of Windows for files ----
 * They are objects of COM, which are used here by the places of their functions, so that no header of
 * Windows is needed. `types` is made of names and patterns: "Pictures|*.png;*.jpg|". Gives the paths,
 * each with a new line after it. */
typedef struct { uint32_t a; uint16_t b, c; uint8_t d[8]; } CmGuid;
typedef struct { const wchar_t *name, *pattern; } CmFileType;
#define CM_COM(object, place, args) ((int32_t (__stdcall *) args)(*(void ***)(object))[place])

static CmStr cm_com_path(void *item) {
    wchar_t *path = NULL;
    static void (__stdcall *release)(void *);
    cm_optional(&release, L"ole32.dll", "CoTaskMemFree");
    if (CM_COM(item, 5, (void *, uint32_t, wchar_t **))(item, 0x80058000u, &path) < 0 || !path) return (CmStr){ "", 0, NULL };
    cm_buf_add_wide(path);
    release(path);
    CmStr s = cm_f___buf_take();
    return s;
}

const char *cm_window_dialog(int32_t kind, const char *title, const char *folder, const char *name, const char *types) {
    static const CmGuid open_class = { 0xDC1C5A9C, 0xE88A, 0x4DDE, { 0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7 } };
    static const CmGuid open_kind = { 0xD57C7288, 0xD4AD, 0x4768, { 0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60 } };
    static const CmGuid save_class = { 0xC0B4E2F3, 0xBA21, 0x4773, { 0x8D, 0xBA, 0x33, 0x5E, 0xC9, 0x46, 0xEB, 0x8B } };
    static const CmGuid save_kind = { 0x84BCCD23, 0x5FDE, 0x4CDB, { 0xAE, 0xA4, 0xAF, 0x64, 0xB8, 0x3D, 0x78, 0xAB } };
    static const CmGuid item_kind = { 0x43826D1E, 0xE718, 0x42EE, { 0xBC, 0x55, 0xA1, 0xE2, 0x61, 0xC3, 0x7B, 0xFE } };
    static CM_TLS char *answer;
    int32_t (__stdcall *start)(void *, uint32_t);
    void (__stdcall *stop)(void);
    int32_t (__stdcall *create)(const CmGuid *, void *, uint32_t, const CmGuid *, void **);
    int32_t (__stdcall *item_of)(const wchar_t *, void *, const CmGuid *, void **);
    void *(__stdcall *front)(void);
    int32_t (__stdcall *full)(const wchar_t *, uint32_t, wchar_t *, wchar_t **);
    cm_optional(&start, L"ole32.dll", "CoInitializeEx");
    cm_optional(&stop, L"ole32.dll", "CoUninitialize");
    cm_optional(&create, L"ole32.dll", "CoCreateInstance");
    cm_optional(&item_of, L"shell32.dll", "SHCreateItemFromParsingName");
    cm_optional(&front, L"user32.dll", "GetActiveWindow");
    cm_optional(&full, L"kernel32.dll", "GetFullPathNameW");
    free(answer);
    answer = NULL;
    if (!start || !stop || !create || !item_of || !front || !full) return "";
    bool started = start(NULL, 2) >= 0;
    void *dialog = NULL;
    size_t size = 0;
    bool save = kind == 3;
    if (create(save ? &save_class : &open_class, NULL, 1, save ? &save_kind : &open_kind, &dialog) >= 0 && dialog) {
        uint32_t options = 0;
        CM_COM(dialog, 10, (void *, uint32_t *))(dialog, &options);
        CM_COM(dialog, 9, (void *, uint32_t))(dialog, options | 0x40 | (kind == 1 ? 0x200 : 0) | (kind == 2 ? 0x20 : 0));
        wchar_t *texts[4];
        const char *from[] = { title, folder, name, types };
        for (int i = 0; i < 4; i++) texts[i] = cm_path((CmStr){ from[i], (int64_t)strlen(from[i]), NULL });
        CM_COM(dialog, 17, (void *, const wchar_t *))(dialog, texts[0]);
        if (folder[0]) {
            wchar_t whole[1024];
            void *item = NULL;
            uint32_t n = (uint32_t)full(texts[1], 1024, whole, NULL);
            if (n > 0 && n < 1024 && item_of(whole, NULL, &item_kind, &item) >= 0 && item) {
                CM_COM(dialog, 12, (void *, void *))(dialog, item);
                CM_COM(item, 2, (void *))(item);
            }
        }
        if (name[0]) CM_COM(dialog, 15, (void *, const wchar_t *))(dialog, texts[2]);
        CmFileType list[32];
        uint32_t count = 0;
        wchar_t *at = texts[3];
        while (kind != 2 && *at && count < 32) {
            wchar_t *middle = wcschr(at, L'|'), *end = middle ? wcschr(middle + 1, L'|') : NULL;
            if (!end) break;
            *middle = *end = 0;
            list[count++] = (CmFileType){ at, middle + 1 };
            at = end + 1;
        }
        if (count) {
            CM_COM(dialog, 4, (void *, uint32_t, const CmFileType *))(dialog, count, list);
            /* A name without an end gets that of the kind that is chosen. */
            if (save) CM_COM(dialog, 22, (void *, const wchar_t *))(dialog, L"");
        }
        if (CM_COM(dialog, 3, (void *, void *))(dialog, front()) >= 0) {
            void *items = NULL;
            uint32_t found = 1;
            if (!save) {
                if (CM_COM(dialog, 27, (void *, void **))(dialog, &items) < 0 || !items) found = 0;
                else CM_COM(items, 7, (void *, uint32_t *))(items, &found);
            }
            for (uint32_t i = 0; i < found; i++) {
                void *item = NULL;
                if (save) CM_COM(dialog, 20, (void *, void **))(dialog, &item);
                else CM_COM(items, 8, (void *, uint32_t, void **))(items, i, &item);
                if (!item) continue;
                CmStr path = cm_com_path(item);
                char *more = realloc(answer, size + (size_t)path.len + 2);
                if (more) {
                    answer = more;
                    memcpy(answer + size, path.ptr, (size_t)path.len);
                    size += (size_t)path.len;
                    answer[size++] = '\n';
                    answer[size] = 0;
                }
                cm_release_String(path);
                CM_COM(item, 2, (void *))(item);
            }
            if (items) CM_COM(items, 2, (void *))(items);
        }
        for (int i = 0; i < 4; i++) cm_free(texts[i]);
        CM_COM(dialog, 2, (void *))(dialog);
    }
    if (started) stop();
    return answer ? answer : "";
}

#endif

#ifndef __ANDROID__
/* Only Android has these: a keyboard that has to be told what takes text, an own way to show a page, and fonts that each maker chooses. */
void cm_window_take_text(int64_t window, int64_t field, int32_t kind, const char *line, int32_t cursor, bool again) {
    (void)window; (void)field; (void)kind; (void)line; (void)cursor; (void)again;
}
bool cm_window_browse(const char *address) { (void)address; return false; }
/* The other systems are not asked which font they use for a text. */
const char *cm_window_font(const char *text) { (void)text; return ""; }
#endif

#ifndef _WIN32
/* The other systems have programs for this: see `std.dialog`. */
const char *cm_window_dialog(int32_t kind, const char *title, const char *folder, const char *name, const char *types) {
    (void)kind; (void)title; (void)folder; (void)name; (void)types;
    return "";
}
#endif
