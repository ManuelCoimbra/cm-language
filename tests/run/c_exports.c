/* C that calls functions of the program by name. */
#include <stdint.h>

typedef struct { const char *ptr; int64_t len; void *owner; } cm_text;
typedef struct Basket Basket;

int64_t tripled(int64_t n);
cm_text basket_text(const Basket *basket);
Basket *basket_new(void);
void basket_put(Basket *basket, cm_text thing);
void Basket_free(Basket *basket);
void c_exports_text_free(cm_text text);

int64_t from_c(int64_t n) { return tripled(n) + 1; }

int64_t fill(void) {
    Basket *b = basket_new();
    cm_text pear = { "pear tree", 4, 0 };
    basket_put(b, pear);
    basket_put(b, pear);
    cm_text all = basket_text(b);
    int64_t len = all.len;
    c_exports_text_free(all);
    Basket_free(b);
    return len;
}
