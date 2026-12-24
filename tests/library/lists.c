/* A C program that uses the library `lists.cm`. With an argument, it makes a mistake. */
#include "lists.h"
#include <stdio.h>
#include <string.h>

#define COUNT(a) ((int64_t)(sizeof(a) / sizeof((a)[0])))
#define LIST(type, a) ((type){ (a), COUNT(a), NULL })

static cm_text text(const char *s) { cm_text t = { s, (int64_t)strlen(s), 0 }; return t; }

/* Prints text that the library made, and gives it back. */
static void show(const char *what, cm_text t) {
    printf("%s: %.*s\n", what, (int)t.len, t.ptr);
    lists_text_free(t);
}

static void show_numbers(const char *what, cm_list_Int l) {
    printf("%s:", what);
    for (int64_t i = 0; i < l.len; i++) printf(" %lld", (long long)l.ptr[i]);
    printf(" (%lld)\n", (long long)l.len);
}

static void show_words(const char *what, cm_list_String l) {
    printf("%s:", what);
    for (int64_t i = 0; i < l.len; i++) printf(" [%.*s]", (int)l.ptr[i].len, l.ptr[i].ptr);
    printf("\n");
}

/* After a panic, nothing is given. */
static void after_panics(void) {
    int64_t some[] = { 3 };
    cm_text words[] = { text("one"), text("three") };
    lists_catch_panics();
    cm_option_String at = word_at(LIST(cm_list_String, words), 1);
    show("word", at.value);
    at = word_at(LIST(cm_list_String, words), 9);
    printf("no word: %d %d\n", at.some, at.value.owner == NULL);
    show("panic", lists_take_panic());
    cm_list_Int more = doubled((cm_list_Int){ some, -1, NULL });
    printf("no list: %d %lld\n", more.ptr == NULL, (long long)more.len);
    show("panic", lists_take_panic());
    lists_list_Closing_free(closings());
    show("panic", lists_take_panic());
}

int main(int argc, char **argv) {
    int64_t some[] = { 3, 5, 8, 13 };
    cm_text words[] = { text("one"), text("three"), text(""), text("caf\xc3\xa9") };
    cm_list_Int none = { NULL, 0, NULL };
    cm_list_String no_words = { NULL, 0, NULL };
    if (argc > 1 && argv[1][0] == 'c') {
        after_panics();
        return 0;
    }
    if (argc > 1) {
        cm_list_Int bad = { NULL, 2, NULL };
        cm_list_Int negative = { some, -1, NULL };
        cm_text hole[] = { text("a"), { NULL, 3, NULL } };
        Token *missing[] = { NULL };
        if (argv[1][0] == 'l') doubled(bad);
        if (argv[1][0] == 'n') doubled(negative);
        if (argv[1][0] == 't') joined(LIST(cm_list_String, hole), text(" "));
        if (argv[1][0] == 'h') token_texts(LIST(cm_list_Token, missing));
        if (argv[1][0] == 'e') was_good((cm_result_Void_String){ false, { NULL, 1, NULL } });
        return 0;
    }

    /* Lists of numbers, of text and of structs with the layout of C. */
    cm_list_Int twice = doubled(LIST(cm_list_Int, some));
    show_numbers("twice", twice);
    cm_list_Int more = doubled(twice);
    show_numbers("twice again", more);
    lists_list_Int_free(twice);
    lists_list_Int_free(more);
    cm_list_Int still = doubled(none);
    printf("none: %d %lld %d\n", still.ptr == NULL, (long long)still.len, still.owner == NULL);
    lists_list_Int_free(still);
    cm_list_UInt8 bytes = bytes_of(text("abc"));
    printf("bytes: %d %d %d (%lld)\n", bytes.ptr[0], bytes.ptr[1], bytes.ptr[2], (long long)bytes.len);
    lists_list_UInt8_free(bytes);
    show("joined", joined(LIST(cm_list_String, words), text("+")));
    show("nothing", joined(no_words, text("+")));
    cm_list_String parts = split(text("a,b\xff,,c"), text(","));
    show_words("split", parts);
    show("joined again", joined(parts, text("/")));
    lists_list_String_free(parts);
    Spot spots[] = { { 1, 0.5 }, { 7, 2.25 } };
    cm_list_Spot next = moved(LIST(cm_list_Spot, spots), 1.5);
    printf("moved: %d %g %d %g\n", next.ptr[0].line, next.ptr[0].column, next.ptr[1].line, next.ptr[1].column);
    lists_list_Spot_free(next);

    /* `Option` and `Result`. */
    cm_option_Int even = first_even(LIST(cm_list_Int, some)), no = first_even(none);
    printf("even: %d %lld, %d %lld\n", even.some, (long long)even.value, no.some, (long long)no.value);
    printf("or zero: %lld %lld\n", (long long)or_zero(even), (long long)or_zero((cm_option_Int){ false, 9 }));
    cm_option_String longest_one = longest(LIST(cm_list_String, words));
    show("longest", longest_one.value);
    longest_one = longest(no_words);
    printf("longest of none: %d %d %lld\n", longest_one.some, longest_one.value.ptr == NULL, (long long)longest_one.value.len);
    lists_text_free(longest_one.value);
    cm_result_Int_String good = number(text("42")), wrong = number(text("4x"));
    printf("number: %d %lld, %d %lld\n", good.ok, (long long)good.value, wrong.ok, (long long)wrong.value);
    lists_text_free(good.error);
    show("error", wrong.error);
    cm_result_Void_String fine = check(text("x")), empty = check(text(""));
    show("fine", was_good(fine));
    show("empty", was_good(empty));
    lists_text_free(fine.error);
    lists_text_free(empty.error);

    /* What only CM knows. */
    cm_list_Token all = tokens(text("let x be"));
    show("second", token_text(all.ptr[1]));
    cm_list_String texts = token_texts(all);
    show_words("tokens", texts);
    lists_list_String_free(texts);
    printf("changed: %lld\n", (long long)token_move(all.ptr[2], all));
    printf("changed: %lld\n", (long long)token_move(all.ptr[2], all));
    cm_result_Token_Failure be = token_named(all, text("be"));
    lists_list_Token_free(all);
    show("found", token_text(be.value));
    Token *mine = token(text("mine"), 1);
    Token *both[] = { be.value, mine };
    all = (cm_list_Token){ both, 2, NULL };
    cm_result_Token_Failure lost = token_named(all, text("no")), unnamed = token_named(all, text(""));
    printf("lost: %d %d %d\n", lost.ok, lost.value == NULL, be.error == NULL);
    show("why", failure_text(lost.error));
    show("why", failure_text(unnamed.error));
    Token_free(lost.value);
    Failure_free(lost.error);
    Failure_free(unnamed.error);
    Token_free(be.value);
    Failure_free(be.error);
    Token_free(mine);
    lists_list_Token_free((cm_list_Token){ NULL, 0, NULL });

    /* A struct that holds itself. */
    cm_option_Chain start = chain(LIST(cm_list_String, words));
    show("chain", chain_text(start));
    cm_option_Chain rest = chain_next(start.value);
    Chain_free(start.value);
    show("rest", chain_text(rest));
    Chain_free(rest.value);
    rest = chain(no_words);
    show("no chain", chain_text(rest));
    Chain_free(rest.value);

    /* One in another. */
    cm_list_list_Int rows = table(2, 3);
    show_numbers("first row", rows.ptr[0]);
    show_numbers("second row", rows.ptr[1]);
    printf("total: %lld\n", (long long)total(rows));
    lists_list_list_Int_free(rows);
    cm_text digits[] = { text("4"), text("5") };
    cm_result_list_Int_String read = numbers(LIST(cm_list_String, digits)), unread = numbers(LIST(cm_list_String, words));
    show_numbers("read", read.value);
    lists_list_Int_free(read.value);
    lists_text_free(read.error);
    lists_list_Int_free(unread.value);
    show("unread", unread.error);
    cm_option_list_String deep[] = { { true, LIST(cm_list_String, words) }, { false }, { true, no_words } };
    cm_result_list_option_list_String_option_Float half = halves(LIST(cm_list_option_list_String, deep));
    printf("halves: %d %lld %d %d %d\n", half.ok, (long long)half.value.len, half.value.ptr[0].some, half.value.ptr[1].some, half.value.ptr[2].some);
    show_words("half", half.value.ptr[0].value);
    lists_list_option_list_String_free(half.value);
    half = halves((cm_list_option_list_String){ NULL, 0, NULL });
    printf("no halves: %d %d %g\n", half.ok, half.error.some, half.error.value);
    int32_t one = 1, two = 2;
    int32_t *places[] = { &one, &two };
    cm_list_pointer_Int32 back = addresses(LIST(cm_list_pointer_Int32, places));
    printf("pointers: %d %d\n", *back.ptr[0], *back.ptr[1]);
    lists_list_pointer_Int32_free(back);
    return 0;
}
