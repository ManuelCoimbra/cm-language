# When CM panics inside another program

**Status:** The owner approved way 1 on 2026-12-24, and it is in both compilers since CM 0.19.14
([D-101](../DECISIONS.md#d-101-a-program-can-go-on-after-a-panic-in-a-library-of-cm--provisional)). The rules are in §9.13 of the
specification. The numbers under "What was tried" are from before, with C that was changed by hand.

A panic in a function with `@export("C")` ends the whole program around it
([D-100](../DECISIONS.md#d-100-c-can-call-functions-of-cm-by-name--provisional)). In an editor that loses what was not saved. The
question is how the call can fail and the program go on.

## What was built

The same measurement with the finished compiler (medians of five runs, taken in turns):

| | Type a letter | 50 lines to show | A call that does nothing |
|---|---|---|---|
| CM 0.19.13 | 44 µs | 117 µs | 2.7 ns |
| 0.19.14, panics end the program | 44 µs | 124 µs | 3.9 ns |
| 0.19.14, panics are caught | 43 µs | 119 µs | 9.1 ns |

The text buffer was made to panic at more than 2,000 places, one by one, in edits, undo and reading, with the address and undefined
behaviour sanitizers. Each time the broken value was refused and could be freed, and the values that were only read were still right. Only
Linux x64 was tested.

Two things came up that the proposal did not have. A function that CM gave to C ends the program when it panics: C between the two calls
cannot be jumped over. And a `Shared` that was being changed is broken like the value, or its other users would wait for ever.

## What was tried

The C that CM makes from the text buffer of Coiman (`experiments/cm-buffer` there) was changed by hand and measured with 100,000
lines, `clang -O2`, Linux x64. Medians of five runs; the machine was not quiet, so differences below 10% mean nothing.

| Way | Type a letter | 50 lines to show | A call that does nothing |
|---|---|---|---|
| As it is: the program ends | 43 µs | 117 µs | 2.8 ns |
| 1. Jump back to the call (`setjmp`) | 44 µs | 123 µs | 5.5 ns |
| 2. The same, and put the old value back | 77 µs | 127 µs | 5.1 ns |
| 3. The same as 1, with a list of all memory (three runs, one thread) | 46 µs | 174 µs | 5.8 ns |

What a caught panic leaves:

- **Memory stays in use**: what the functions in between had is not freed. 128 bytes for a line that does not exist, a thousand times
  in a row. A panic in the middle of big work leaves more. The address sanitizer found no wrong use of memory.
- **A value can be half changed.** A function that adds two lines and then counts them failed at the second: the value had three
  lines and the count two. It is safe to use, but wrong.
- Way 2 gave back the value from before the call. It keeps a copy during the call, so the first change to each array in
  it copies that array. The buffer took 1.8 times as long. A value with one array of a million items would copy it in each call.
- Way 3 costs time everywhere and still cannot free by itself: something else may hold what the call made.

## What was not tried

| Way | Why not |
|---|---|
| 4. Free everything on the way out, as Rust does | Needs a cleanup for each value in the C of every function, in both compilers, and Visual Studio's C compiler has no way to write it in C. It alone leaves no memory behind |
| 5. Ask after each call whether it failed | Works with every C compiler, but every call in every program that uses it gets slower and bigger |
| 6. CM in a program of its own | Safe also for wrong memory in C. The search pilot runs so. Too slow for what is asked many times for each frame |
| 7. Only tell the other program before the end | Simple, but the program still ends. It could save first |

## The proposal

**Way 1, and the value cannot be used after it.**

- The other program asks for it once. Without that a panic ends the program as today, so nobody goes on after one by accident.
- A call that panics returns zero or null. A function of the library says that it failed, with the message and the place.
- A struct or an enum that the function was changing is marked. Each later call with it fails too, except the one that frees it.
  One that was only read stays good.
- A program that must not lose the value keeps a copy, which is a function of the library that gives the value back. Until the next change it costs
  almost nothing, and that change costs as much as in way 2. So a program pays when it wants to and not in every call. Coiman
  could do it when typing pauses.
- Specification and header say that a caught panic is a mistake to repair, not a way to report errors, and that it leaves memory behind.

These still end the program: a panic in a thread that CM started, no memory left, a deadlock, and a stack that is full.

Solved while building it: a constant that panics while it is made must be possible to make again, no lock may be held at the
jump, and a function that C calls back must not be jumped over.

If the memory left behind turns out to matter, way 4 can replace way 1 later, and nothing changes for the other program.
