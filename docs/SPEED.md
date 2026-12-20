# How fast CM builds, and how to make it faster

Measured with CM 0.19 on 2026-12-20: Windows 11, a Ryzen 5 5600H (6 cores, 12 threads), 14 GB of memory, clang 22. The
programs are many copies of one real module of 120 lines, each with a type of its own. A program written by people has
more kinds of code, so its times will differ. All times are for files that Windows has read before; the first reading of
8,300 files can take many seconds more, because the virus scanner looks at each.

## Today

| Lines of CM | Check | Build, optimized | Build with `--quick` | `--quick` after changing one function |
|---|---|---|---|---|
| 12,100 | 0.25 s | 8 s | 2.9 s | 1.4 s |
| 60,500 | 1.3 s | 29 s | 9 s | 3.3 s |
| 121,000 | 2.7 s | 58 s | 17 s | 6 s |
| 1,004,000 | 22 s | 12.5 min | 150 s | about 50 s |

With 0.18 the first two took 44 s and 230 s to build. The last cell is the build without the time of the C compiler, not a
measurement of its own. The optimized build of a million lines took longer for each line than the smaller ones, probably because
the processor gets hot and slows down in that time.

Where the time goes, for 1,004,000 lines, which become 300 MB of C in 1,155 parts:

| Step | Time | Processors used |
|---|---|---|
| Read and parse | 8.5 s (2 s of it reading) | 1 |
| Declarations | 1.1 s | 1 |
| Check the bodies of functions | 11.8 s | 1 |
| See what closures keep | 0.8 s | 1 |
| Make the C | 16.7 s | 1 |
| Cut it into parts | 8.3 s | 1 |
| Write the parts | 1.9 s | 1 |
| C compiler, `--quick` | 96.7 s | all |
| Linker | 3.2 s | 1 |

The compiler written in CM checks the 121,000 lines in 4.7 s, where the one in Rust needs 2.7 s.

The compiler itself used 2.9 GB of memory. One part, with the C compiler alone:

| | Time |
|---|---|
| clang with an empty file | 0.12 s |
| with only the runtime of CM and the headers of C | 0.25 s |
| with a whole part, `-O0` | 0.53 s |
| with a whole part, `-O1` | 2.3 s |
| with a whole part, `-O2` | 2.6 s |

## What this says

1. **All of CM's own work runs on one processor.** It is 50 s of a quick build of a million lines, and nearly all of the time after
   a small change.
2. **Nearly half of a quick build is spent before the program's code begins**: starting clang and reading the same headers, once for
   each part.
3. **The optimized build is the optimizer.** Less optimization (`-O1`) saves little. What helps is less C, or not compiling
   again what did not change.
4. **Nothing grows faster than the program**, except making the C a little: 1.2 s for each 100,000 lines at first, 1.7 s at a million.
5. The linker is not a problem yet.

## The plan

In this order, because each step is worth more than those after it or makes them easier. The gains are estimates.

| | Step | What gets faster | Expected |
|---|---|---|---|
| 1 | **Use all processors in CM itself** | everything | 50 s of its own work to 12–15 s |
| 2 | **Read the runtime once** | `--quick` | a quarter less for the C compiler |
| 3 | **Less C for each line** | all builds | 20–30% less for the C compiler |
| 4 | **Keep what was checked** | after a change | a million lines in under 5 s |
| 5 | **Optimize across parts** | the finished program | the last 10% of its speed |

**1. All processors.** Files can be read and parsed apart from each other. After the declarations are known, the bodies of functions
depend only on those, so modules can be checked at the same time; generic functions are collected and checked at the end. The C of
each function and the text of each part can be made at the same time too. The result must not depend on which one ends
first: numbers and errors are put in the order of the files. The compiler in CM does the same with `std.thread`, and is
a good test for it.

**2. The runtime.** A precompiled header, made once for each C compiler and kept with the parts. clang, gcc and Visual Studio each
have their own kind. If that is too fragile, the larger functions of the runtime become a part of their own, and the others get
only declarations. Starting clang itself costs 0.12 s and stays, so a build from nothing can use larger parts than one after a change.

**3. Less C.** A line of CM becomes about 290 bytes of C. First find out which kinds of code make most of it: likely copying and
releasing values, checks of arithmetic and indexes, and temporary variables that are used once. Repeating small functions in
several parts costs little. Less C also helps steps 1 and 2 and the memory.

**4. Keep what was checked.** For each file: a hash of its text, and one of what others can see of it. When only the inside of a
function changed, other files keep their C. This is the largest step and the one where mistakes hide, so it comes when
the others are done, and a build without it must give the same C, byte for byte, in the tests. With it, line numbers
count from the start of a function, so that a new line at the top of a file changes nothing after it.

**5. Across parts.** `--whole`, or the linker's own optimization where the C compiler has one, for the program that is given to others. It
makes builds slower, so it is never the default.

**Memory.** Names of types are texts that are copied often. Numbers in their place would take less memory, and probably make
checking faster too. It belongs to step 1, because threads share them more easily. It needs a measurement first.

## Not planned

- **A code generator of our own** for quick builds, as Zig and Go have. It would remove the C compiler from them, but it is one
  for each processor and system, and it has to agree with the C in every detail. Think about it again if step 4 is not enough.
- **`-O1` in place of `-O2`**: it saves 14% and the programs are slower.

## How to know

Each step is measured with the same programs before and after it, and is kept only if it gains what it costs in code. The goals:

| Lines | Check | `--quick`, from nothing | `--quick`, after a change | Optimized, from nothing |
|---|---|---|---|---|
| 121,000 | 1 s | 10 s | 1 s | 40 s |
| 1,004,000 | 8 s | 80 s | 5 s | 8 min |
