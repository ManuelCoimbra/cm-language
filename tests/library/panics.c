/* A C program that goes on after panics in the library `panics.cm`. With an argument, it makes a mistake that still ends
 * it. With `CM_FUSE` a panic was put into each function of the library: this makes it happen at every place, one by one. */
#include "panics.h"
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static cm_text text(const char *s) { cm_text t = { s, (int64_t)strlen(s), 0 }; return t; }

static void show(const char *what, cm_text t) {
    printf("%s: %.*s\n", what, (int)t.len, t.ptr);
    panics_text_free(t);
}

/* Whether the last call panicked, and with what: only the line of the message, not the place. */
static bool failed(const char *what) {
    cm_text t = panics_take_panic();
    if (t.len == 0) return false;
    const char *end = memchr(t.ptr, '\n', (size_t)t.len);
    if (what) printf("%s: %.*s%s\n", what, (int)(end - t.ptr), t.ptr, strstr(end, "\n  at ") == end ? "" : " (nowhere)");
    panics_text_free(t);
    return true;
}

int64_t call_back(int64_t (*f)(int64_t), int64_t n) { return f(n) + 1; }

static int64_t open_now = 0;
void opened(int64_t change) { __atomic_add_fetch(&open_now, change, __ATOMIC_RELAXED); }

static void *work(void *arg) {
    int64_t n = 0;
    for (int i = 0; i < 500; i++) {
        Notes *a = notes_new();
        notes_add(a, text(i % 2 ? "bad" : "good"));
        n += failed(NULL);
        n += late_value() == 0;
        failed(NULL);
        Notes_free(a);
    }
    *(int64_t *)arg = n;
    return NULL;
}

#ifdef CM_FUSE
extern _Thread_local long cm_fuse;
/* Panics at the first place, then at the second, until the call ends without one. */
static void everywhere(void) {
    long places = 0;
    for (int which = 0; which < 10; which++) {
        for (long at = 1;; at++) {
            Notes *a = notes_new(), *made = NULL;
            notes_add(a, text("first"));
            Notes *old = notes_copy(a);
            cm_fuse = at;
            if (which == 0) notes_add(a, text("second"));
            if (which == 1) panics_text_free(notes_text(a));
            if (which == 2) panics_text_free(notes_line(a, 1));
            if (which == 3) made = notes_copy(a);
            if (which == 4) notes_share(a, text("second"));
            Notes *both[] = { a, old };
            if (which == 5) panics_list_String_free(notes_texts((cm_list_Notes){ both, 2, NULL }));
            if (which == 6) panics_list_Notes_free(notes_parts(a, (cm_option_String){ true, text("some") }).value);
            if (which == 7) Notes_free(notes_parts(a, (cm_option_String){ true, text("a long one") }).error.value);
            if (which == 8) panics_text_free(job_run(3));
            if (which == 9) panics_text_free(job_close(false));
            cm_fuse = 0;
            bool stop = !failed(NULL);
            if (which > 0) { /* it was only read */
                cm_text t = notes_line(a, 1);
                if (failed(NULL) || t.len == 0) { puts("a value that was only read is broken"); exit(1); }
                panics_text_free(t);
            } else {
                notes_add(a, text("third"));
                if (failed(NULL) == stop) { puts("a value that is half changed can be used"); exit(1); }
            }
            Notes_free(a);
            Notes_free(made);
            cm_text t = notes_line(old, 1); /* it shares its parts with the broken one */
            if (failed(NULL) || t.len == 0) { puts("the copy is broken"); exit(1); }
            panics_text_free(t);
            Notes_free(old);
            if (failed(NULL)) { puts("a value cannot be freed"); exit(1); }
            if (stop || (which == 9 && at > 20)) break; /* closing always fails there */
            places++;
        }
    }
    printf("panics at %s places\n", places > 100 ? "many" : "few");
}
#endif

int main(int argc, char **argv) {
    if (argc > 1 && argv[1][0] == 'w') half_here(3); /* nobody asked for it */
    panics_catch_panics();
    if (argc > 1) half_by_c(3);
    printf("%lld\n", (long long)half_here(3));
    failed("half");
    printf("%lld %lld\n", (long long)half_here(4), (long long)half_by_c(4));
    failed("not here");

    printf("late %lld\n", (long long)late_value());
    failed("late");
    printf("late %lld\n", (long long)late_value());

    Notes *a = notes_new();
    show("new", notes_text(a));
    Notes *copy = notes_copy(a);
    notes_add(a, text("three"));
    show("added", notes_text(a));
    show("nothing", notes_line(a, 99));
    failed("line");
    show("still good", notes_line(a, 0));
    notes_add(a, text("bad"));
    show("nothing", notes_text(a)); /* the first message stays until somebody asks */
    failed("add");
    show("nothing", notes_text(a));
    failed("text");
    if (!notes_copy(a)) failed("copy");
    Notes *both[] = { copy, a };
    if (notes_texts((cm_list_Notes){ both, 2, NULL }).ptr == NULL) failed("texts");
    cm_list_String texts = notes_texts((cm_list_Notes){ both, 1, NULL });
    printf("%d of them\n", (int)texts.len);
    panics_list_String_free(texts);
    cm_result_list_Notes_option_Notes parts = notes_parts(copy, (cm_option_String){ true, text("bad") });
    printf("%d %d %d\n", parts.ok, parts.value.ptr == NULL, parts.error.some);
    failed("parts");
    parts = notes_parts(copy, (cm_option_String){ false });
    printf("%d %d %d\n", parts.ok, (int)parts.value.len, parts.error.some);
    panics_list_Notes_free(parts.value);
    Notes_free(a);
    /* The shared value was changed before that panic, and it is the same in both. */
    show("the copy", notes_text(copy));
    failed("the copy");
    show("its lines", notes_line(copy, 1));
    Notes_free(copy);

    a = notes_new();
    notes_share(a, text("bad"));
    failed("share");
    notes_share(a, text("good"));
    failed("again");
    Notes_free(a);
    notes_line(NULL, 1);
    failed("null");

    Closing *c = closing_new();
    Closing_free(c);
    failed("close");

    show("job", job_run(3));
    printf("%d open\n", (int)open_now); /* 100 is from the code of `defer` */
    open_now = 0;
    show("nothing", job_run(5));
    printf("%d open\n", (int)open_now);
    failed("job");
    show("nothing", job_close(false));
    failed("its end");
    show("nothing", job_close(true));
    failed("both");
    printf("%d open\n", (int)open_now);

    pthread_t threads[4];
    int64_t counts[4];
    for (int i = 0; i < 4; i++) pthread_create(&threads[i], NULL, work, &counts[i]);
    for (int i = 0; i < 4; i++) pthread_join(threads[i], NULL);
    printf("%d %d %d %d\n", (int)counts[0], (int)counts[1], (int)counts[2], (int)counts[3]);
#ifdef CM_FUSE
    everywhere();
#endif
    return 0;
}
