/* Found through `include`. C11, for MSVC too. */
_Static_assert(sizeof(int) >= 4, "an int has 32 bits");
static inline int twice_of(int n) { return n * 2; }
