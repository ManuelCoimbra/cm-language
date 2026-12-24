/* C that calls functions of the program by name. */
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>

typedef struct { const char *ptr; int64_t len; void *owner; } cm_text;
typedef struct Basket Basket;

typedef struct { const int64_t *ptr; int64_t len; void *owner; } cm_list_Int;
typedef struct { const double *ptr; int64_t len; void *owner; } cm_list_Float;
typedef struct { bool some; cm_list_Float value; } cm_option_list_Float;
typedef struct { Basket *const *ptr; int64_t len; void *owner; } cm_list_Basket;
typedef struct { bool ok; cm_list_Basket value; cm_text error; } cm_result_list_Basket_String;

int64_t tripled(int64_t n);
cm_option_list_Float halves(cm_list_Int all);
cm_result_list_Basket_String basket_parts(const Basket *basket);
void c_exports_list_Float_free(cm_list_Float list);
void c_exports_list_Basket_free(cm_list_Basket list);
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

/* Each step adds another digit. */
int64_t lists(void) {
    int64_t numbers[] = { 3, 4, 5 }, sum = 0;
    cm_option_list_Float half = halves((cm_list_Int){ numbers, 3, NULL });
    for (int64_t i = 0; i < half.value.len; i++) sum += (int64_t)(half.value.ptr[i] * 2);
    c_exports_list_Float_free(half.value);
    half = halves((cm_list_Int){ NULL, 0, NULL });
    sum = sum * 10 + half.some;
    c_exports_list_Float_free(half.value);

    Basket *b = basket_new();
    cm_result_list_Basket_String parts = basket_parts(b);
    sum = sum * 100 + parts.error.len;
    c_exports_text_free(parts.error);
    c_exports_list_Basket_free(parts.value);
    basket_put(b, (cm_text){ "pear", 4, NULL });
    parts = basket_parts(b);
    cm_text last = basket_text(parts.value.ptr[1]);
    sum = sum * 10 + last.len;
    c_exports_text_free(last);
    c_exports_list_Basket_free(parts.value);
    c_exports_text_free(parts.error);
    Basket_free(b);
    return sum;
}
