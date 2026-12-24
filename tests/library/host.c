/* A C program that uses the library `shapes.cm`. With an argument, it makes a mistake. */
#include "shapes.h"
#include <pthread.h>
#include <stdio.h>
#include <string.h>

static cm_text text(const char *s) { cm_text t = { s, (int64_t)strlen(s), 0 }; return t; }

/* Prints text that the library made, and gives it back. */
static void show(const char *what, cm_text t) {
    printf("%s: %.*s\n", what, (int)t.len, t.ptr);
    shapes_text_free(t);
}

static void *work(void *arg) {
    (void)arg;
    Counter *c = counter_new();
    for (int i = 0; i < 1000; i++) {
        counter_add(c, text("x"), 1);
        shapes_text_free(counter_names(c));
        shapes_text_free(number_name(i % 4));
    }
    Counter_free(c);
    return NULL;
}

int main(int argc, char **argv) {
    if (argc > 1) {
        Counter *c = counter_new();
        if (argv[1][0] == 'p') half(3);
        if (argv[1][0] == 'n') counter_names(NULL);
        if (argv[1][0] == 's') counter_merge(c, c);
        return 0;
    }
    show("a constant", number_name(1));
    show("not one", number_name(7));
    Counter *a = counter_new(), *b = counter_new();
    printf("%lld\n", (long long)counter_add(a, text("first"), 2));
    printf("%lld\n", (long long)counter_add(a, text("caf\xc3\xa9 \xff!"), 1));
    counter_add(b, text(""), 0);
    cm_text nothing = { NULL, 0, NULL };
    counter_add(b, nothing, 0);
    counter_merge(b, a);
    show("a", counter_names(a));
    show("b", counter_names(b));
    Counter_free(a);
    Counter_free(b);
    Counter_free(NULL);
    Point p = { 1.5, 2.5f, 7 };
    p = moved(p, 0.5);
    printf("%g %g %d\n", p.x, p.y, p.int_);
    int32_t numbers[] = { 1, 2, 4 };
    bool even = true;
    printf("%lld", (long long)sum(numbers, 3, &even));
    printf(" %s\n", even ? "even" : "odd");
    Shape *s = shape_named(text("square"));
    show("shape", shape_text(s));
    Shape_free(s);
    pthread_t threads[4];
    for (int i = 0; i < 4; i++) pthread_create(&threads[i], NULL, work, NULL);
    for (int i = 0; i < 4; i++) pthread_join(threads[i], NULL);
    printf("half: %lld\n", (long long)half(8));
    return 0;
}
