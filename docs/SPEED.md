# How fast CM builds, and how to make it faster

Measured on 2026-12-20: Windows 11, a Ryzen 5 5600H (6 cores, 12 threads), 14 GB of memory, clang 22. The programs are many
copies of one real module of 120 lines, each with a type of its own. A program written by people has more kinds of code, so
its times will differ. All times are for files that Windows has read before; the first reading of 8,300 files can take
many seconds more, because the virus scanner looks at each.

## Large programs: CM 0.19.1

Measured again on 2026-12-25, on another computer: see the next part.

| Lines of CM | Check | Build, optimized | Build with `--quick` | `--quick` after changing one function |
|---|---|---|---|---|
| 12,100 | 0.1 s | 8 s | 2.1 s | 1.1 s |
| 60,500 | 0.5 s | 28 s | 7.2 s | 1.8 s |
| 121,000 | 1.0 s | 55 s | 14.5 s | 2.7 s |
| 1,004,000 | 8.5 s | 12.5 min (0.19.0) | 117 s | 16 s |

Before:

| Lines of CM | Optimized, 0.18 | Check, 0.19.0 | `--quick`, 0.19.0 | After a change, 0.19.0 |
|---|---|---|---|---|
| 12,100 | 44 s | 0.4 s | 2.9 s | 1.4 s |
| 60,500 | 230 s | 2.0 s | about 9 s | 3.3 s |
| 121,000 | not tried | 4.0 s | 17 s | 5.8 s |
| 1,004,000 | not tried | about 40 s | 150 s | about 50 s |

The compiler uses 2.9 GB of memory for a million lines, and 0.4 GB for 121,000. The optimized build of a million lines took
longer for each line than the smaller ones, probably because the processor gets hot and slows down in that time.

## Large programs with many generic types: after CM 0.20.1

Measured on 2026-12-25: Linux, 4 processors of a rented computer (Xeon, 2.6 GHz), 15 GB of memory, clang 18. The module of these programs is another one than above, also
of about 120 lines. It has maps, `Option`, `Result`, tuples and closures with types of its own, so each copy adds about 20 generic instances, as code
written by people does.

| Lines of CM | Check | Build with `--quick` | `--quick` after changing one function | Build, optimized |
|---|---|---|---|---|
| 11,800 | 0.1 s | 4 s | 0.8 s | 22 to 27 s |
| 59,000 | 0.6 s | 20 s | 2.0 s | not measured |
| 118,000 | 1.2 s | 42 s | 3.3 s | not measured |

Until 0.20.1 the two larger ones were not possible: a program could have 2,000 generic instances, and more were taken for a type that grows without end
([D-117](DECISIONS.md#d-117-only-deep-types-can-be-without-end--provisional)). With that limit gone, two things took much longer in large programs, and are repaired: each step
into another module copied the list of what it imports, and each array type was looked for in a list. Checking 118,000 lines took 5.7 s with them, and 1.8 s
without. The rest came from generic functions, which were copied with their code for each use.

In an editor, with `cm lsp`, from the change to the answer:

| Lines of CM | An error appears | What can be written after a dot | Renaming a function | Memory |
|---|---|---|---|---|
| 11,800 | 0.2 s | 0.1 s | 0.2 s | 54 MB |
| 59,000 | 0.7 to 1.0 s | 0.6 s | 0.9 s | 240 MB |
| 118,000 | 1.8 to 2.2 s | 1.3 s | 1.9 s | 460 MB |

What a name is appears in 1 to 3 ms, if nothing changed since the last check. What can be written took up to three times as long before, because the program was checked
twice for it. The whole program is checked after each change, on one processor; from about 50,000 lines on that can be felt. Checking only what a change can
reach would be the next step, and a large one.

Optimized builds of the smallest one take longer than with 0.19.1: about 15% with 0.20.1, and 25% now. The times vary by 10%, so these are from five rounds in turns.
The reason is code for each type of map and array, which this program has 400 of: small maps are searched faster since 0.20.1, and adding to an array and
changing it need no call since the step for pictures. For a program with fewer types it is a good trade. CM's own compiler as it was in 0.19.1, 15,000 lines:

| Built with | Optimized build | Making the C of itself |
|---|---|---|
| 0.19.1 | 14.1 s | 0.59 s |
| 0.20.1 | 14.6 s | 0.53 s |
| now | 14.6 s | 0.52 s |

In a window program, `std.gui` alone needs about 6 s for the first build, and it was 4.5 s before text from the right, pictures and fingers. Later builds do not make it again.

## What was done

| Version | Step | What it gained |
|---|---|---|
| 0.19.0 | Build in parts, at the same time, and keep those that did not change | a build of 60,500 lines from 230 s to 29 s |
| 0.19.1 | `check` makes no C that nobody reads | a third of its time |
| 0.19.1 | Small pieces of memory do not come from the allocator of Windows; a faster hash for maps; no comparing with every symbol for each one | to make the C of 121,000 lines, from 4.1 s to 2.3 s |
| 0.19.1 | Files are read, parsed and cut into parts on all processors | to 1.8 s |
| 0.19.1 | The C is made on all processors, and memory is not given back piece by piece at the end | to 1.3 s |
| after 0.20.1 | Lists of imports and generic functions are shared, and array types are found in a set | checking 118,000 lines of another program, from 5.7 s to 1.2 s |

The C is the same, byte for byte, as before and as that of the compiler in CM, which still does everything on one processor.

## Programs themselves

Since 0.19.2 on Windows, and 0.19.3 on Android, the runtime keeps free small pieces of memory (up to 248 bytes) in lists of its own,
because the C libraries there are slow with them. Measured with clang; with gcc the gain is the same.

| Program | 0.19.1 | 0.19.2 |
|---|---|---|
| Makes and reads trees, 10 million nodes | 1.72 s | 0.64 s |
| Splits 1.2 million lines into words and counts them | 1.01 s | 0.66 s |
| Makes 300,000 texts and splits them in each of 8 threads | 0.73 s | 0.20 s |
| One thread makes a million arrays, another one reads them | 1.56 s | 0.68 s |
| The compiler in CM checks itself | 0.67 s | 0.63 s |

On Android, before and after, best of 4:

| Program | Galaxy Tab S9 FE, Android 16 | 2201116SG, Android 13 |
|---|---|---|
| Trees | 1.62 s → 0.40 s | 1.40 s → 0.44 s |
| Words | 0.96 s → 0.59 s | 0.89 s → 0.73 s |
| 8 threads | 1.82 s → 0.24 s | 0.46 s → 0.32 s |
| From one thread to another | 1.11 s → 0.73 s | 0.90 s → 0.77 s |

The price: free small pieces stay with the program, for later ones of the same size. In the worst case tried, a program that makes
120,000 pieces of one size, frees them, and goes on to the next size, 20 times, it held 132 MB where it had held 38 MB. Programs that
use about the same sizes all the time need no more than before. Threads also no longer share the number of living pieces
that `CM_LEAK_CHECK` shows, on all systems.

Other systems keep the memory of their C library.

**With gcc.** `cm build` takes clang when it is there, but the C of a library is often compiled with gcc, as Rust projects do on Linux. gcc 13
makes a call of the small helpers that read one byte or one item of an array, each time, where clang 18 puts them in place. Since 0.19.15
they have the word `inline`, and builds in parts repeat them in each part. The text buffer of Coiman, called from C, 100,000 lines,
medians of 7 runs taken in turns:

| | gcc before | gcc now | clang, before and now |
|---|---|---|---|
| Open | 17.7 ms | 9.5 ms | 10 ms |
| 50 lines to show | 268 µs | 145 µs | 115 µs |
| Type a letter | 74 µs | 66 µs | 42 µs |

The compiler in CM is 3% faster with gcc and 0.5% bigger; with clang it has the same size. `inline` on every function gained less than on
these few, and so did `-O3`.

**`Array.insert` and `Array.remove`** move the other items in one go since 0.19.15. Before, each item was moved alone, with its references
counted up and down, which costs most in a program with threads or a library. Same measurement, medians of 7 runs in turns; the
buffer takes the oldest of 1,000 undo steps out for each letter:

| | Before | Now |
|---|---|---|
| Type a letter, clang | 42 µs | 12 µs |
| Type a letter, gcc | 64 µs | 14 µs |
| 20,000 of each in the middle or at the start of 1,000 numbers | 73 ms | 3 ms |
| The same with texts | 141 ms | 9 ms |

They still take longer the longer the array is.

**Found while running Coiman's extensions from CM**, faster since 0.21.0; clang, best of several runs in turns with 0.20.1:

| | 0.20.1 | Now |
|---|---|---|
| `for (i, x) in items.indexed()`, for each of 10,000 numbers | 6.6 ns | 0.7 ns |
| The same with texts | 17 ns | 1.2 ns |
| `pointer.write(bytes)`, `copy_array`, 1 MB | 19 ms | 0.07 ms |
| `pointer.read(n)`, 1 MB | 2.7 ms | 0.07 ms |
| `read_file`, 1 MB | 1.3 ms | 0.5 ms |
| Whether 1 MB of bytes is UTF-8 text, all ASCII | 0.37 ms | 0.12 ms |
| The same, a letter with an accent in every ten | 0.65 ms | 0.73 ms |

A loop over `indexed()` made an array of all pairs first; now it makes each pair when its turn comes. Memory of C is copied in one go,
and files are read into a buffer that has their size. The compiler in CM is 3% faster by it, and 1% smaller.

**Common steps next to the same in Rust**, since 0.21.0: 36 small programs in both languages, and what stood out was made faster.
clang, one processor at 2.6 GHz, nanoseconds for each item, best of several runs:

| | 0.20.1 | Now | Rust |
|---|---|---|---|
| `text += part`, in a text that grows to 100,000 parts | 2,583 | 12 | 0.7 |
| `for c in text.chars()` | 38 | 0.9 | 0.6 |
| A decimal as text, `"{x}"` | 3,865 | 237 | 133 |
| `text.to_int()` | 99 | 17 | 5 |
| Sort 100,000 numbers | 146 | 48 | 18 |
| Sort 100,000 texts | 837 | 560 | 222 |
| `sort_by_key` with 100,000 items | 1,032 | 230 | 118 |
| `array.extend(other)` | 9 | 3.8 | 0.3 |
| `texts.join(" ")` | 73 | 26 | 3.9 |

- `text += part` copied the whole text each time, so a long one took ever longer. Now it writes behind the text while there is room
  and nobody else has the text, and makes room for half as much again when there is not.
- A loop over `chars()` made an array of all characters first.
- A decimal was written with more and more digits until it read back as the same number. Now the digits are calculated with whole
  numbers (Grisu3), and the old way is left for the few that this cannot tell, about one in 200. 54 million numbers gave the same
  text as before.
- `sort_by` moves the items without counting their references, and sorts one half completely before the other, which keeps what it
  compares in the processor's cache. Items that are equal still keep their order.
- `extend`, `map`, `zip`, `indexed` and `join` make room for all items at once.

And 1 MB of JSON, 10,000 objects, nanoseconds for each byte, next to `serde_json`:

| | 0.20.1 | 0.21.0 | 0.22.0 | Rust |
|---|---|---|---|---|
| Text to a tree | 14 | 14 | 10 | 10 |
| Text to structs | 25 | 22 | 6.2 | 4.0 |
| A tree to text | 41 | 12 | 12 | 1.8 |
| The same on several lines | 57 | 15 | 15 | 2.8 |

The writer adds to one text, instead of collecting its parts. Structs, enums, lists and maps are read from the text directly, as in Rust, and not
through a tree first. When something is not as usual (a mistake, a name that is there twice, a name with escapes) the text is read again
through the tree, so what comes out and what an error says are the same as before. Texts with thousands of damaged parts and 3.6 million
numbers gave the same as 0.21.0. Enums with `@tag` and structs with `@flatten` are still read through a tree of their own part.

### Tables of constants, after CM 0.24.2

Building a program with one table of rows like `("word7", 49, ["a7", "b"])`, in seconds, and the size of the program. The tables are data
now ([D-127](DECISIONS.md#d-127-a-table-of-literals-is-data--provisional)).

| Rows | | 0.24.2 | Now |
|---|---|---|---|
| 1,000 | `cm build --quick` | 0.5 | 0.2 |
| | `cm build` | 5.3 | 0.2 |
| | size | 366 KB | 34 KB |
| 10,000 | `cm build --quick` | 21 | 0.8 |
| | `cm build` | not done after 250 | 0.9 |

The C of Emmet, 530 lines with eight tables, takes `clang -O2` 1.9 s instead of 4.9 s.

## What was tried and left out

The first four were measured with a real part of 280 KB before it was written:

| Idea | Result |
|---|---|
| A precompiled header for the runtime | 0.09 s of the 0.5 s of a part without optimization, which is 5–9% of a quick build. Each C compiler has its own kind, so it is not worth it. |
| Shorter C: no `(void)` lines, fewer copies of temporary variables, no calculations in positions | 7% without optimization and 2% with it |
| `-O1` in place of `-O2` | 6–13% less time; the compiler in CM ran as fast. Programs that calculate much need `-O2`. |
| Less inlining, `-Os` | up to 19% less time to build, and programs that are 10–20% slower |
| Lists of free memory for pieces up to 504 bytes | as fast as 248, and twice the memory in the worst case. With 120 it is up to 20% slower. |

The optimized build is the optimizer's work on the program itself. The way to make it shorter is not to do it again.

## Where the time goes now

For 121,000 lines after one change, about 1.3 s of the 2.7 s are the compiler's own work before the parts, and half of that is
checking the bodies of functions, on one processor. The C compiler needs about 0.5 s for the one part, and the linker
0.6 s. In a quick build from nothing, the C compiler needs most of the time, and half of that is starting and reading
headers, once for each part.

## The plan

| | Step | What gets faster | Expected |
|---|---|---|---|
| 1 | **Check bodies of functions on all processors** | everything after a change | a million lines after a change from 16 s to about 12 s |
| 2 | **Keep what was checked** | after a change | a million lines in under 5 s |
| 3 | **Optimize across parts** | the finished program | the last 10% of its speed |

**1.** After the declarations are known, the bodies of functions depend only on those. Generic functions, types that are made while
checking, and errors have to come out in the same order as now.

**2.** For each file: a hash of its text, and one of what others can see of it. When only the inside of a function changed,
other files keep their C. This is the step where mistakes hide, so a build without it must give the same C in the tests.
With it, places in the program have to count from something that does not move when another file gets a line or the
program gets a file.

**3.** `--whole`, or the linker's own optimization where the C compiler has one, for the program that is given to others. It makes
builds slower, so it is never the default.

A code generator of our own for quick builds, as Zig and Go have, would remove the C compiler from them. But it is one for each
processor and system, and it has to agree with the C in every detail. Think about it again if step 2 is not enough.

Each step is measured with the same programs before and after it, and is kept only if it gains what it costs in code.
