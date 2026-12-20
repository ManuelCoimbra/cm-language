# How fast CM builds, and how to make it faster

Measured on 2026-12-20: Windows 11, a Ryzen 5 5600H (6 cores, 12 threads), 14 GB of memory, clang 22. The programs are many
copies of one real module of 120 lines, each with a type of its own. A program written by people has more kinds of code, so
its times will differ. All times are for files that Windows has read before; the first reading of 8,300 files can take
many seconds more, because the virus scanner looks at each.

## Today: CM 0.19.1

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

## What was done

| Version | Step | What it gained |
|---|---|---|
| 0.19.0 | Build in parts, at the same time, and keep those that did not change | a build of 60,500 lines from 230 s to 29 s |
| 0.19.1 | `check` makes no C that nobody reads | a third of its time |
| 0.19.1 | Small pieces of memory do not come from the allocator of Windows; a faster hash for maps; no comparing with every symbol for each one | to make the C of 121,000 lines, from 4.1 s to 2.3 s |
| 0.19.1 | Files are read, parsed and cut into parts on all processors | to 1.8 s |
| 0.19.1 | The C is made on all processors, and memory is not given back piece by piece at the end | to 1.3 s |

The C is the same, byte for byte, as before and as that of the compiler in CM, which still does everything on one processor.

## What was tried and left out

Each was measured with a real part of 280 KB before it was written:

| Idea | Result |
|---|---|
| A precompiled header for the runtime | 0.09 s of the 0.5 s of a part without optimization, which is 5–9% of a quick build. Each C compiler has its own kind, so it is not worth it. |
| Shorter C: no `(void)` lines, fewer copies of temporary variables, no calculations in positions | 7% without optimization and 2% with it |
| `-O1` in place of `-O2` | 6–13% less time; the compiler in CM ran as fast. Programs that calculate much need `-O2`. |
| Less inlining, `-Os` | up to 19% less time to build, and programs that are 10–20% slower |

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
| 3 | **Faster memory in programs themselves** | CM programs on Windows, and with them the compiler in CM | not known; the same step gave the Rust compiler about a quarter |
| 4 | **Optimize across parts** | the finished program | the last 10% of its speed |

**1.** After the declarations are known, the bodies of functions depend only on those. Generic functions, types that are made while
checking, and errors have to come out in the same order as now.

**2.** For each file: a hash of its text, and one of what others can see of it. When only the inside of a function changed,
other files keep their C. This is the step where mistakes hide, so a build without it must give the same C in the tests.
With it, places in the program have to count from something that does not move when another file gets a line or the
program gets a file.

**3.** The runtime asks the C library for each piece of memory. A list of free pieces for each thread and size would avoid most of
that. The runtime does not know the size of what it frees, so it needs a way to find it.

**4.** `--whole`, or the linker's own optimization where the C compiler has one, for the program that is given to others. It makes
builds slower, so it is never the default.

A code generator of our own for quick builds, as Zig and Go have, would remove the C compiler from them. But it is one for each
processor and system, and it has to agree with the C in every detail. Think about it again if step 2 is not enough.

Each step is measured with the same programs before and after it, and is kept only if it gains what it costs in code.
