# CM Design Decisions

**Status:** Living record
**Started:** 2026-12-18

This file records decisions that settle questions left open in the design drafts. It complements
the *CM Technical Decision Register* (DEC-001 … DEC-038) found in the design conversations.

Each entry says who decided it:

- **Owner** — decided by the language owner. Final unless the owner changes it.
- **Provisional** — chosen during implementation to unblock CM 0.1. Open to review; the owner may
  overturn any of these, and the spec and compiler must then follow.

## D-000 Source of truth for design documents — Owner

The ~511 specification documents produced in the design conversations
(`docs_cm/conversas/`) are the most recent drafts and take precedence over the earlier
`CM_Language_Documentation_Draft.zip` (VISION, LANGUAGE-SPEC, ROADMAP). Where the two disagree,
the newer documents win, and this file wins over both.

The files in `docs_cm/documentos/` (README, IDE Feature Specification, ROADMAP, PRIVACY) describe
Coiman IDE, not CM.

## D-001 `const`, `let` and `var` — Owner

| Keyword | Meaning |
|---|---|
| `const` | A compile-time constant. Its initializer must be evaluable by the compiler. |
| `let` | An immutable binding. It cannot be reassigned after initialization. |
| `var` | A mutable binding. It can be reassigned. |

`let mut` (proposed in *CM Variables and Constants*) is **not** used.

Immutability applies to the binding. For struct values held by a `let`, fields cannot be assigned
either (structs are values in CM 0.1).

## D-002 Default memory model — Owner

Ordinary code uses **automatic memory management** (garbage collection or reference counting).
Ownership, borrowing, manual allocation and pointers are **opt-in** facilities for advanced code.

This overrides *CM Memory Model Specification*, which proposed explicit ownership by default and
optional GC. The concrete collector (tracing GC, RC with cycle collection, or a mix) is still open
(DEC-012).

*Status in CM 0.1:* the 0.1 runtime does not reclaim heap memory (only strings use the heap). This is
a known limitation, not a design choice.

## D-003 Typing default — Owner

CM is **statically typed with type inference**. Code without annotations is still fully
type-checked at compile time; the compiler infers local types. This gives native speed (no runtime
type checks on ordinary values) and catches type errors before the program runs.

Dynamic values, if added later (DEC-006), are an explicit opt-in type, never the default.

*Provisional detail:* function parameters must be annotated; local bindings may be inferred;
a function without `-> Type` returns `Void`.

## D-004 Top-level statements — Owner

A program may consist of statements at the top level of a file, without `fn main()`
(DEC-024 accepted requirement). `fn main()` remains available for structured programs.

*Provisional detail (0.1):*

- A file either has top-level executable statements **or** a `fn main()`, not both.
- Top-level `let`/`var` belong to the script body; functions cannot see them. Top-level `const`
  is visible everywhere.
- `fn main()` takes no parameters and returns `Void` or `Int` (the exit code).
- **Owner:** `fn main()` and `fn main() -> Void` are the same; writing `-> Void` is optional.
  This holds for every function: omitting the result type means `Void`.

## D-005 Type names are capitalized — Owner

Built-in types use capitalized names: `Int`, `Float`, `Bool`, `String`, `Void`, and sized forms
such as `Int32`, `UInt8`, `Float32` when they are added. Lowercase forms (`int`, `i32`) are not
used.

*Provisional detail (0.1):* `Int` is a signed 64-bit integer, `Float` is a 64-bit IEEE 754 float.
Sized integer and float types are deferred.

## D-006 Next step — Owner delegated, chosen: build the first milestone

The owner left the next step to the implementer. Chosen: deliver the ROADMAP's first milestone —
compile one CM program from source to a native executable, with useful diagnostics — on a small,
documented subset (see `CM-0.1-SPEC.md`).

## D-007 Compiler implementation language — Provisional

The compiler is written in **Rust**: memory-safe, fast, good for compilers, and already the
language of Coiman. This is the bootstrap compiler; self-hosting was a later goal,
and is done since 0.12 (D-049).

## D-008 Backend for 0.1 — Provisional

CM 0.1 compiles to **portable C11**, then calls a system C compiler (`clang`, `gcc` or `cc`, or the
one in `CM_CC`) to produce a native executable.

Why: it reaches native code on Windows, Linux, macOS and Android (via the NDK's clang) with the
least work, and lets the front end (parser, checker, diagnostics) mature first. It does not settle
DEC-019/DEC-020: an IR with a Cranelift or LLVM backend can replace it once benchmarks justify it.
The front end does not depend on C.

## D-009 Statement terminators — Owner (semicolons), provisional (newline rules)

**Owner:** semicolons are optional, and they do two things: a programmer may end a statement
with `;` if they like, and `;` separates several statements written on one line
(`let a = 1; let b = 2; print(a + b)`).

*Provisional detail:* a newline ends a statement when the last token on the line can end an
expression (an identifier, a literal, `)`, `]`, `}`, `return`, `break`, `continue`, `true`,
`false`), unless the newline is inside `( )` or `[ ]`. Consequences:

- A line ending in a binary operator (`+`, `&&`, `,` …) continues on the next line.
- A line starting with a binary operator does **not** continue the previous line.
- `else` may start a new line after `}`.
- `{` may start a new line after a function signature or a condition.

## D-010 Logical operators — Provisional

`&&`, `||` and `!` (from the Grammar Specification). The `and`/`or` words used in the Basics
tutorial are not keywords.

## D-011 Strings and conversions — Provisional

- No implicit conversions between types, including number-to-string. `"Version: " + 0.12` is a
  type error.
- String interpolation `"Version: {version}"` converts `Int`, `Float`, `Bool` and `String` values.
  `\{` writes a literal brace.
- Explicit conversions use the type name as a function: `Int(x)`, `Float(x)`, `String(x)`.

## D-012 Arithmetic safety — Provisional

Integer overflow, division by zero and out-of-range shifts **stop the program with a panic** (exit
code 101) in every build profile. Wrapping arithmetic, if needed, will be explicit functions.
Constant expressions that overflow are compile errors.

## D-013 Evaluation order — Provisional

Operands and call arguments are evaluated left to right. `&&` and `||` short-circuit.

*CM 0.3:* an operand is read before a later operand runs, even when the later one changes it
(`ys[1] + ys.pop()`, `c.n + c.bump()`): the compiler copies the earlier value into a temporary
first. The one exception is a `var self` call, whose arguments are evaluated before the
receiver's place is found, because finding the place can make an array buffer unique and an
argument could reallocate it.

## D-014 Arrays are values — Provisional

`T[]` arrays have value semantics, like structs: assigning or storing an array gives an
independent copy. This keeps CM's "no shared mutable state by default" story simple for
beginners and makes reference cycles impossible, so reference counting is complete without a cycle collector.

*Implementation:* storing an array shares its buffer and adds a reference (O(1)). A shared buffer
is copied only when one of its owners changes it (copy-on-write, D-018).

## D-015 Enum syntax and `match` — Provisional

- Values are written `Enum.Variant(...)`; patterns may use the bare `Variant(...)`, resolved
  against the matched enum. A bare name that is not a variant is a binding.
- `match` must be exhaustive. Since CM 0.3 it can also be used as a value (D-024).
- Enum values with payloads cannot be compared with `==`.

## D-016 `push`, `pop` and `len` are functions — Provisional

Array operations are built-in functions: `push(list, x)`, `pop(list)`, `len(list)`. Since CM
0.3 they can also be written as methods, `list.push(x)`, `list.pop()`, `list.len()` and
`text.len()`; the function forms stay valid.

## D-017 Scope of CM 0.2 — Owner delegated

The owner left 0.2's scope to the implementer. Chosen: arrays, enums with payloads, `match`, and
`for` over arrays — the features that let CM programs model real data. Planned for 0.3: memory reclamation (done, D-018), then modules spanning
multiple files and `import` (done, D-019, D-021), then methods (done, D-020, D-022).

## D-018 Memory is reference counted — Provisional

Implements D-002 (automatic memory by default). Strings and array buffers carry a reference
count; the compiler inserts the retains and releases, and a value is freed when its last owner
goes away: at the end of its scope, on `break`, `continue` or `return`, or when it is
overwritten. String literals are never counted or freed.

- No cycle collector is needed: all CM 0.2 data are values (D-014), so references cannot form
  cycles.
- Arrays are copy-on-write: a shared buffer is cloned just before a change.
- Freeing is deterministic, with no pauses, which fits CM's performance goal.
- A program run with the environment variable `CM_LEAK_CHECK=1` reports the allocations still
  live when it ends; the test suite requires 0 for every program.
- When the opt-in ownership and manual memory features arrive, they will sit on top of this
  default.

## D-019 Modules are files — Provisional

Every `.cm` file is a module. `import a.b` loads `a/b.cm` relative to the main file's folder, and
the module's name is its path; there is no `module` declaration. The drafts left the file mapping
open; deriving the name from the path means a module cannot be found under a name that does not
match its file, and it needs no build file.

- An import binds an alias: the last path part, or the name after `as`. Items are always reached
  through the alias (`geometry.Point`). Wildcard and selective imports are deferred: qualified names
  keep it obvious where a name comes from, and they avoid name clashes between modules.
- Circular imports were an error until 0.18. Since 0.19 files can import each other: D-083.
- Only the main file may have top-level statements. An imported file has no point at which its
  statements would run.
- A module is compiled once however many files import it. Imports are not transitive.

## D-020 Methods live in `impl` blocks — Provisional

Following the drafts, methods are declared in `impl Type { ... }` blocks, not inside `struct`
bodies, so data and behaviour stay separate and enums get methods the same way as structs.

- A method takes `self` (read only) or `var self` (may change the caller's value) as its first
  parameter, without a type. The drafts used `self`; `var self` reuses CM's existing `let`/`var`
  distinction instead of adding a new keyword such as `mut`.
- A function in an `impl` block without `self` is an associated function, called on the type
  (`Counter.new()`).
- An `impl` block must be in the file that declares the type, so a type's methods are found in one
  module and two modules cannot add methods with the same name to one type.
- On an enum, a variant and a method cannot share a name.

## D-021 Visibility is `pub` or private to the file — Provisional

Items are private to their file unless marked `pub` (`pub fn`, `pub struct`, `pub enum`,
`pub const`, `pub trait`, `pub fn` in an `impl`). This is the drafts' default.

Fields follow the same rule: a field is private to its module unless declared `pub`. A struct with a
private field cannot be built with a literal outside its module; its associated functions (`new`)
are the constructors. All variants of a `pub` enum are visible, since a value must be one of them.

## D-022 `var self` is passed by reference — Provisional

A `var self` method receives the address of the caller's value, so changes are visible after the
call without copying the value in and out. To keep value semantics (D-014) safe:

- The receiver must be a `var`, or a field or element path rooted in one, or `self` in another
  `var self` method — the same rule as assignment.
- Counted arguments of a `var self` call are owned by the call until the statement ends, so the
  method cannot free a value it was also given (`p.rename(p.name)`).
- Arrays reached through `self` stay copy-on-write (D-018): a buffer shared with another value is
  copied before the method changes it, so a copy of the receiver never sees the change.

## D-023 Traits with default methods — Provisional

Traits follow the drafts' syntax: `trait Name { fn m(self) -> T }` and `impl Name for Type`.

- Trait methods take `self` or `var self`. A method with a body is a default.
- An implementation must match the trait's signatures exactly and may not add other methods, so
  reading the trait tells you everything an implementation offers through it.
- A default method is checked once, with `self` of an abstract type `Self` that has only the
  trait's methods. It is then compiled separately for each type that uses it, so calls stay
  direct (no virtual dispatch). This is the same model generic code will use.
- Methods share one namespace per type (`Type.method`): two traits cannot give one type methods
  with the same name. This avoids a disambiguation syntax for now.
- The `impl` lives in the type's file (as in D-020); the trait may come from another module.
- Trait objects (a trait used as a type, with dynamic dispatch), generic traits, trait
  inheritance, associated types and the `Self` type are deferred.

## D-024 Blocks have values — Provisional

The rule D-015 waited for: the value of a block is its last line, when that line is an
expression. With it, `if` (with an `else`) and `match` can be used as values, and a function's
trailing `if`/`match` is its result, like a trailing expression (spec §9).

- A branch that ends in `return`, `break` or `continue` needs no value.
- All branches must have the same type; there is no implicit conversion between branches.
- Loops are not values.

## D-025 Generics are compiled per type — Provisional

A generic function or type is compiled once for each set of type arguments it is used with
(*monomorphization*), as Rust and C++ do. Calls stay direct and values keep their own layout, which
fits CM's performance goal; the cost is more generated code.

- A generic body is checked **once**, with its type parameters abstract: it may only use what the
  trait bounds promise. Errors are reported in the generic code, not at each use, and code that
  is never called is checked too.
- Type arguments are inferred, from the arguments first and then from the expected type. Writing
  them in a call (`f<Int>(x)`) is deferred, because `f < Int > (x)` also reads as comparisons.
- Bounds belong to the code that needs them (functions and `impl` blocks), not to structs and
  enums, so a type can hold any `T` and only the operations are restricted.
- A trait cannot be implemented for a generic type yet, nor for a built-in type. Both need rules
  for which module may write such an `impl`. D-038 has them for generic types, and D-092 uses them for tuples.
- Growing types are stopped by limits: 2000 instances, 32 levels of nesting.

## D-026 `Option` and `Result` are a prelude written in CM — Provisional

They are ordinary generic enums in `compiler/src/prelude.cm`, compiled into every program, not special
cases in the compiler. CM has no `null`: a value that may be missing has type `Option<T>`.

- Every file sees the prelude without an import. Only the four variants `Some`, `None`, `Ok` and
  `Err` can be written without their enum, as in the drafts; other enums keep `Enum.Variant`.
- The program's own names win over the short forms, and never change how the prelude itself
  works.
- A panic in `unwrap`, `expect` or `unwrap_err` reports the caller's position, since a position
  inside the prelude would not help.

## D-027 `?` is an early return — Provisional

`e?` means the `match` that gives the value or returns the `None` / `Err(e)`. The compiler rewrites it
to that `match`, so it has no rules of its own.

- The function's result type decides which of the two it works on. Error types must be equal:
  converting errors automatically needs a conversion trait, which CM does not have yet.
- It is an error at the top level of a script, which has nothing to return to.
- `panic` is for bugs and `Result` for failures a caller can handle; there are no exceptions.

## D-028 Closures copy what they capture — Provisional

`|x| x + n` is a closure, and `fn(Int) -> Int` is the type of every function value. A closure copies
the variables it uses when it is made, and cannot assign to them.

- This is the same rule as everywhere else in CM: values are copied (D-014), and copies are cheap
  because memory is counted and shared (D-018). There is no borrowing to explain, a closure can
  always outlive the function that made it, and reference cycles stay impossible.
- The cost is that a closure cannot add to an outer variable. Assigning to a captured variable is an
  error with an explanation, not a silent change to the copy. `fold`, `map` and `for` loops cover
  the usual cases. Shared changeable state needs an explicit type, which is a later decision.
- Parameter types come from the context or are written. They are not guessed from the body, so an
  error is reported where the mistake is.
- `?` in a closure needs a written result type, because the error type cannot be inferred from it.
- Every function value is a code pointer and a counted environment. A call through one is an
  indirect call; direct calls are as before.

## D-029 Built-in traits cover the operators — Provisional

`Equal`, `Ordered`, `Key` and `Printable` let generic code use `==`, `<`, map keys and `"{x}"`. The
compiler knows which types have them.

- Without them, generic code could not compare anything, and `Map`, `sort` and `contains` could not
  be written in CM.
- A program's type opts in with an empty `impl Equal for T {}`. The comparison, order or hash always goes
  through all the fields, so `==`, `<` and map keys can never disagree with each other, and reading
  `a == b` never means running unknown code. The cost is that a type cannot ignore a field.
- It is written rather than automatic, because adding a field to a type should not silently change
  what its users may do with it.
- `Printable` is the exception: only the program knows how a value should read, so it has a method,
  `to_string`.
- Enums without payloads keep `==` without an `impl`, as since 0.2.
- `Float` is not a `Key`: NaN is not equal to itself, so it could be inserted and never found.

## D-030 `Map` and `Set` keep insertion order — Provisional

Both are hash tables written in CM, in the prelude. Looping over the keys gives the order in which
they were first inserted.

- The order is the same in every run and on every system, so output and tests are reproducible.
- Hashing is not randomized, so a program that uses keys chosen by an attacker can be slowed down.
  This must be reviewed before CM is used for servers.
- `get` returns an `Option` rather than panicking, since a missing key is a normal case.
- Prelude functions are compiled into a program only when it uses them, so the library can grow
  without making small programs bigger.

## D-031 `Result<Void, E>` for actions that can fail — Provisional

An action such as writing a file can fail but has nothing to return. Its type is
`Result<Void, E>`, and success is written `Ok()`.

- `Void` is allowed only there. It is not a value: nothing can be stored or passed with that type, so
  the methods that use the value are errors.
- The alternative, a unit value `()`, adds a type and a literal that beginners would meet only here.

## D-032 String positions are bytes — Provisional

`len`, `find`, `slice` and `byte_at` count bytes, as `len` did since 0.1.

- They are fast (no scan from the start), and `find` gives positions that `slice` accepts.
- `slice` panics rather than produce invalid UTF-8, so a `String` is always valid text.
- `s[i]` stays an error, because a reader would expect a character. `chars()` gives the characters.
- `slice`, `trim` and `split` share the original text instead of copying it, which also keeps the
  whole original in memory while a part of it is in use.

## D-033 File functions are built in and return `Result` — Provisional

`read_file`, `write_file`, `append_file`, `read_bytes`, `write_bytes` and the folder functions work on whole
files. A failure is an `Err` with a message that names the file, never a panic.

- They are plain names for now. When CM has a standard library with modules they may move there.
- Errors are `String` until there is an error type that can be converted by `?` (D-027).
- Only UTF-8 text is accepted by `read_file`, so a `String` is always valid. Binary data is an `Int[]` from
  `read_bytes`: simple, but 8 times larger in memory. It becomes compact when CM has sized integers.
- Functions behave the same on every system where the systems differ: `rename_file` replaces a file on
  Windows too, `list_dir` is sorted, and Windows paths and arguments are read as UTF-16, not in the
  system code page.

## D-034 Tuples are structs without names — Provisional

`(Int, String)` is a type and `(1, "one")` a value of it. Functions can return several values, and
`for (key, value) in map` has something to give.

- Inside the compiler a tuple is a struct with the fields `0`, `1`..., so copies, memory, comparison and
  type parameters work for it without special rules.
- Tuples get `==`, `<`, being a key and printing from their values, without an `impl`. A struct has to ask
  for them (D-029) because its author may add a field later; a tuple's type already says everything
  that is in it.
- There is no tuple of one value, because `(x)` is an expression in parentheses, and no empty tuple, because
  `Void` covers it (D-031).

## D-035 One set of patterns everywhere — Provisional

`match`, `if let`, `while let`, `let`, `for` and parameters take the same patterns, nested to any
depth.

- `if let` and `while let` are the forms of Rust and Swift. They are short for a `match` with two arms, and
  the compiler treats them so.
- Conditions and further `let`s join with `&&`, also in the guards of `match`. `||` is refused next to `let`, since the names would have no values when the
  other side is the true one.
- `let ... else` keeps the normal path unindented. Its `else` must leave, so after it the names
  always have values.
- The compiler works out which values no arm matches, and shows one. It also refuses arms that can never
  run and conditions that always hold, because those are mistakes far more often than intentions.
- `p | q` needs the same names on both sides, and `1..=9` and `0..10` mean what they mean in `for`.
- A name in a pattern that is a constant stands for its value, as a variant name stands for the variant.
  Both are capitalized by convention, so they do not look like new names.
- `..rest` shares the elements of the array it comes from, and copies them only if one of the two changes.
  It is still a value of its own. Taking a list apart this way, step by step, takes time in proportion to
  its length.

## D-036 Variants can name their values — Provisional

`Rect { w: Float, h: Float }` next to `Circle(Float)`. Names document a variant with several values of
one type, where the order is easy to get wrong.

- A variant is built and matched in the form it was declared with, so there is one way to write each.
- The fields are evaluated in the order they are written, as in a struct literal (D-013).

## D-037 Recursive types need no box — Provisional

`enum Expr { Add(Expr, Expr) }` and `struct Node { next: Option<Node> }` are written as they are. The
compiler finds the values of an enum that can hold the same enum again, and keeps each in a
counted block of memory of its own.

- Rust asks for `Box` there. CM does not, because memory is automatic by default and the marker says
  nothing about the program.
- Only those values pay for it: `Option<Int>` and other types that do not hold themselves are stored in place.
- A struct that holds itself through structs and tuples only is still an error: such a value could never be
  made.
- A long list is freed with a queue past some depth, so it cannot exhaust the stack.

## D-038 Generic types implement traits under conditions — Provisional

`impl<T: Show> Show for Box<T>` makes `Box<Int>` a `Show` when `Int` is one. The bounds of the `impl` are the
conditions, and the compiler checks them wherever a `Box` is used as a `Show`.

- The methods are checked once with those bounds, like any generic code (D-025).
- There is one `impl` of a trait for a generic type, for all its arguments. Separate ones for `Box<Int>` and
  `Box<String>` would need rules for which applies.
- The built-in types can implement the program's traits, because generic code with a bound is of little use
  if `Int` and `String` can never meet it.

## D-039 Loops can have labels — Provisional

`outer: for ...` with `break outer` and `continue outer`, the form the design documents draft. Without labels,
leaving two loops takes a flag or a function of its own.

- A label names only a loop, and only from inside it, so it is not a `goto`.
- Two loops inside each other cannot share a label, since the inner one would hide the outer by accident.

## D-040 Deep values do not use up the stack — Provisional

A list of a million nodes can be compared, used as a key and freed like a short one.

- Comparisons past 100 levels wait in a list on the heap, and are done in the order that plain recursion
  would have. The result is the same, including which difference decides `<`.
- A hash leaves out what is deeper than 500 levels. Equal values leave out the same parts, so they keep
  equal hashes; values that differ only below that are told apart by `==`.
- Values that are not recursive pay nothing for this.

## D-041 A trait is also a type — Provisional

Where a type is written, `Shape` is any value whose type implements the trait `Shape`. The design documents
draft this form; Rust writes `dyn Shape` there and also asks for a box or a reference.

- It is a value with copies that do not affect each other, as all values in CM.
- The value is kept in a counted block of memory next to a table of its methods. Generic code with a bound
  has no such cost, so it stays the form to prefer when one type at a time is enough.
- A value becomes one only where the trait is expected, never by inference. The type of an array literal
  does not depend on what its elements have in common.
- The type cannot be asked for later. An `enum` with `match` does that, and the compiler checks that no
  case is forgotten.

## D-042 Threads share nothing by accident — Provisional

`std.thread` has threads whose closures have copies of what they use. The only things that two threads can
both change are a `Channel` and a `Shared`, and their methods are safe to call at the same time.

- The closures of CM already copied what they capture (D-028), so the rule needs no types like Rust's
  `Send` and `Sync`, and no new syntax.
- Copies are cheap: they share memory until one changes. That needs atomic counts, which a program gets only
  if it uses threads.
- A task is a thread of the operating system. `async`/`await` in the drafts is a separate subject.
- Dropping a task does not stop its thread, and the program waits for its threads at the end, so no work is
  lost in silence.
- All threads waiting for each other is an error that the program can notice, so it ends with a panic
  instead of hanging.

## D-043 Sized integers never mix by themselves — Provisional

`Int8` to `Int32` and `UInt8` to `UInt64` sit next to `Int`, with the same checks for overflow.

- An operation on two integer types is an error. Every rule for mixing them, like those of C, gives
  surprises near the ends of a range.
- Literals take the type of their place, so the rule costs little.
- `as` checks the range, unlike in Rust and C. Cutting bits off takes `&` first, and wrapping around has
  methods of its own, so both are visible in the code.

## D-044 Arguments can have defaults and names — Provisional

`fn greet(name: String, prefix: String = "Hello")`, as in the tutorial draft, with calls like
`greet("Ana", prefix: "Hi")`.

- Named arguments keep the order of the declaration, so reading a call from left to right is still the
  order in which it runs (D-013).
- A default is made anew for each call. One array shared by all calls, as in Python, would be a trap.
- The methods of a trait have no defaults, since the trait and the implementation could disagree.

## D-045 Single names can be imported — Provisional

`import geometry.{Point, distance as dist}`, the form of the design documents. The names are used as if the
file declared them. Importing everything with `*` stays out: a reader could not tell where a name is from, and a
new function in one file could break another.

## D-046 Any C11 compiler will do — Provisional

The generated C compiles with GCC, Clang and Visual Studio, and runs on Windows, Linux, macOS and Android.
Where a compiler lacks something, such as arithmetic that reports overflow in Visual Studio, the runtime has
its own version.

## D-047 The system is in modules of `std` — Provisional

`std.process`, `std.io`, `std.env` and `std.time` are imported by programs that need them. What nearly every
script uses (`print`, `input`, `read_file`, `args`) stays available without an import.

- Programs are run with a list of arguments, never a line for a shell. Joining text into such a line is how
  commands get injected.
- `process.run` gives the output when the program ends. Running one in the background, and talking to it
  meanwhile, is left for later.
- An open file closes when nothing uses it, because memory is counted (D-018), so there is nothing to forget.
- A copy of an open file is the same file. Like channels (D-042), it stands for something outside the program.

## D-048 `b'a'` is a number — Provisional

Text is made of bytes for a program that takes it apart, and `97` says less than `b'a'`. The form is Rust's.
It is an integer literal, not a type, so plain `'a'` stays free for the `Char` of the design documents.

## D-049 The compiler moves to CM piece by piece — Provisional

`selfhost/` is the CM compiler written in CM. Each part is compared with the one in Rust on every CM file of the
repository and on broken copies of them, before the next one starts. All parts are done
since 0.12, and the compiler in CM makes the same C from its own source as the one in Rust. The one in Rust stays the one
to use, because it is faster and keeps the programs that `cm run` builds. Both change together.

## D-050 Constants with parts are made once — Provisional

`const WORDS = ["a", "b"]` needs no new idea: its parts are constants, so it is one. It is made when the program
starts and every use reads the same value, so a table in a function costs nothing per call. A function still
cannot read a top-level `let`: only what never changes is visible everywhere.

Since 0.19 a constant can also be made by the running program: D-084.

## D-051 `(a, b) = (b, a)` — Provisional

It mirrors `let (a, b) = ...`. The value is complete before the first place changes, so a swap works as it reads.

## D-052 `?.` is `?` and then `.` — Provisional

The drafts reserved `?.` for optional chaining over `null`. CM has no `null`, so `f()?.name` can only mean the
early return of D-027 followed by a member, and is read that way.

## D-053 `cm run` keeps what it builds — Provisional

Most of the time of `cm run` went to the C compiler, also for a program that had not changed. The executable is
now kept, with the generated C as its key. That text has the whole program in it, with its imports and the
runtime, so an old program cannot run by mistake, and there are no file times to compare. Files are still read
and checked every time, so errors always show.

The programs are in a folder of the user (`%LOCALAPPDATA%\cm\run`, `~/Library/Caches/cm/run` or
`~/.cache/cm/run`), not in the shared temporary folder, where someone else could leave a program to be run. The
64 used last are kept. `CM_CACHE` names another folder; when it is empty, nothing is kept.

## D-054 Characters by their number — Provisional

`\u{e9}` is the character with that hexadecimal number, as in Rust and JavaScript. It is for characters that
cannot be seen or typed, such as the mark that some editors put at the start of a file. A number that is not a
character is an error when compiling.

## D-055 A loop with an index goes over pairs — Provisional

`for (i, x) in items.indexed()` uses what loops already do with tuples, so it needs no syntax of its own. `zip`
does the same for two arrays, and stops at the end of the shorter one.

## D-056 One name, one thing in a file — Provisional

A constant and a function of one file could have the same name, and which one a program got depended on how it
was used. Now the second one is an error, as it was already for two types or two functions.

## D-057 `exit` never returns, and the checker knows — Provisional

`exit(1)` was a call without a value, with a special case for the end of a function. It now has the same type as
`panic(...)`: it fits where any value does, as in `match n { 1 => 10, _ => exit(1) }`, and is still not a value
itself.

## D-058 The compiler in CM is told where its library is — Provisional

The prelude, the modules of `std` and the C runtime are files that the Rust compiler has inside it. CM has no way
to put a file in a program, so the compiler in CM takes their folder as an argument: `cm2 build compiler/src main.cm`.
A single program to download will need one or the other (since 0.14 it has them inside: D-066).

## D-059 Patterns on unknown types are not judged — Provisional

After an error in a type, nobody can tell what a pattern for it matches. Such patterns no longer take part in the
search for missing cases and for arms that can never run, so one mistake is reported once.

## D-060 C functions are declared in CM — Provisional

The drafts have `extern` functions without saying much more. `@extern("C")` before a function without a body says
what it is and leaves the rest of the declaration as in any other function. There is no tool that reads C headers:
the program declares what it uses, and the compiler cannot check it against the library.

Only types that C has too can be given to C. A struct must say `@repr(C)`, so that the layout of the others can
change. Text and arrays are lent for the call, because they are what most libraries ask for; everything else that
outlives a call goes through a pointer and `std.c`, where the program frees it.

Calls have no `unsafe` block. Nearly every use would need one, and the places to look at are already marked by
`@extern`.

## D-061 Attributes are few and known — Provisional

`@extern`, `@link` and `@repr` are the only attributes. An unknown one is an error: ignoring it could hide that a
program asks for something this compiler does not do.

## D-062 A pointer is a type of the library — Provisional

`*T` is a short way to write `Pointer<T>`, a struct of the prelude with an address. So it has methods, comparison and
generics like any other type, and only `p[i]` is new. Whether a variable is `let` or `var` is about the pointer;
what it points to can always be changed.

A null pointer panics, as a missing value does elsewhere. Other wrong addresses cannot be recognized.

## D-063 `Float32` beside `Float` — Provisional

Graphics and audio libraries use 32-bit floats everywhere, also inside structs, so converting at the call is not
enough. Results of every operation are rounded to 32 bits, so they are the same with every C compiler.

## D-064 Only functions without captures can be given to C — Provisional

A function in C is one address, with no room for what a closure captured. Keeping the captures in a hidden place would
be wrong as soon as two such closures are in use. C libraries solve this with a pointer that they pass on, and a CM
program can do the same.

## D-065 Nesting has a limit — Provisional

The compilers call themselves for each level of nested code, so a program with a thousand brackets inside each other
ended them without a message. No stack is big enough for every program, and Visual Studio has a limit of its own (128
blocks), so nesting has a limit in the language. It is the same in both compilers and for every C compiler, and far
from what people write. After this error nothing else is reported, because the rest would be about closing brackets.

Programs now have a stack of 8 MB on Windows with every C compiler, as on Linux and macOS. With Clang and GCC it was 1
or 2 MB.

## D-066 `embed` is a text literal in another file — Provisional

`embed("file")` is replaced by the text of the file before anything else looks at the program. So it works wherever a
literal does and needs no rules of its own. Only text for now: a file of bytes would need constants that are arrays of
millions of values, which the compiler keeps one by one.

This settles what D-058 left open: the compiler in CM has its library inside, and takes the same commands as `cm`.

## D-067 The package for Windows has a C compiler — Provisional

CM needs a C compiler, and Windows has none. The package brings Clang from LLVM-MinGW, whose licence allows it, without
its parts for C++ and for other processors. CM uses it before any other compiler, so that a program is built
in the same way on every computer; `CM_CC` still chooses another. Linux and macOS have their own way to install a C
compiler, with the headers that fit the system, so `cm doctor` points to that.

The installers need no administrator: CM goes to a folder of the user, and that folder to the user's `PATH`.

## D-068 `type` gives another name — Provisional

`type Id = Int` is a second name for a type and not a new type, as in Rust and TypeScript. A type that does not mix with
`Int` is a struct with one field. In expressions, another name for a generic type stands for the generic type, because
CM never has type arguments written there: with `type Crate = Box<String>`, `Crate { value: 1 }` is a `Box<Int>`.

## D-069 `defer` runs at the end of its block — Provisional

As in Zig and Swift, and not at the end of the function as in Go. A `defer` in a loop then frees what each round made,
and needs no list while the program runs: the compiler writes its code at every way out of the block.

It may not leave the block, because the block is already being left, perhaps with a value. It does not run after a
`panic`: that ends the program where it is, and the system takes back what the program had.

## D-070 Raw strings — Provisional

Regular expressions are full of `\` and `{`, which mean something in a CM string too. `r"..."` is the form of Rust and
Python. There is no form with a `"` inside yet; a pattern can write it as `\x22`. D-103 added one.

## D-071 JSON is an enum — Provisional

A value of JSON is one of seven things, and that is what an enum is for: `match` works on it, and the methods cover the
usual cases. Reading straight into structs would need code that is made from a type, which CM does not have. Whole
numbers are kept apart from others, so that large identifiers do not lose digits.

## D-072 Regular expressions take linear time — Provisional

Most libraries try one way to match after the other, and some short patterns then take years for a short text. This one
follows all ways at once, like those of Go and Rust. It costs the two features that cannot be done so: looking
ahead and behind, and references to groups. Both `std.json` and `std.regex` are written in CM, so the compiler in CM has
them without more work.

## D-073 Comparisons form chains — Owner

`0 <= i < n` is how ranges are written in mathematics, and Python reads it so too. Until 0.15 it was an error. A chain
means its comparisons joined with `&&`, and what is in the middle is evaluated once. Chains that change direction
(`a < b > c`) stay errors, as does `!=` in a chain: `a != b != c` looks as if all three were different, and would not
check `a` against `c`.

## D-074 `var` parameters change the caller's value — Provisional

A function that changes a part of a large value had to return the whole. With `var` it changes it in its place, as a
`var self` method already did. The call has the word too (`damage(var hero, 3)`), as in Swift and C#, so that a reader sees
at the call what can change. It is not a reference that can be kept: it cannot be stored, returned or captured, so it
needs no rules about how long it lives. One call cannot get the same place twice; a function can then rely on its
parameters being apart.

## D-075 Bytes are `UInt8[]` — Provisional

`bytes()` and `read_bytes` gave an `Int[]`, with 8 bytes of memory for each byte, because CM had no sized integers when they
were made. An array of `UInt8` was already compact, so no new type is needed. Programs that did arithmetic with these
bytes write `Int(b)` now. `byte_at` still gives an `Int`, since it is mostly compared and calculated with.

## D-076 `Resource` closes what it holds — Provisional

Memory is released by itself, but a window, a database or a lock of a C library is not. `defer` closes at the end of a
block and does not help with what is kept in a struct. Destructors for every type would give copies of plain values a
meaning that they do not have in CM. So there is one type for it, in the library, whose copies are the same resource, and
the language has no new syntax.

## D-077 What is open is a `Reader` and a `Writer` — Provisional

Another program that runs, a terminal and a connection have the same two ends that a file has, so they use the types of
`std.io` and need no new methods. There is no `async`: one thread per thing that is open is simple to read, `wait` and
`within` limit how long it takes, and closing from another thread ends what waits. A program can start other programs in
a terminal because an editor needs it, and every system does it so differently that a program could not do it itself.

Connections are TCP only. Encryption needs a large C library or one of each system, and waits until a program needs it.

## D-078 Tests are part of the language — Provisional

As in Zig, a test is written next to what it is about, sees what is not `pub`, and has a sentence as its name. A test that
is a function with an attribute, as in Rust, would need attributes that CM has only for C.

`cm test` makes a main file that gives the tests to `std.testing`, a module in CM. Each test could stop the whole program,
because a panic cannot be caught, so they run in copies of the program. One copy runs many tests, since starting a program
takes longer than most tests do.

`assert` is built in and not a function, because it has to know both sides of a comparison to show them. There is no
`assert_equal`: one word is enough. It shows values of every type, without `Printable`, because a test that fails is the
place where one wants to see them. The form is not for programs to read, and may change.

## D-079 Closures change variables when nothing keeps them — Provisional

A closure that only copies is safe but makes code for screens clumsy: what is inside a window, a row or a list is a
closure, and nearly all of it changes something outside. Languages solve this in three ways. References that the
program writes need lifetimes, and CM has none. Variables that move to the heap, as in Swift and JavaScript, change
under other threads and outlive what they belong to. CM takes the third way: the compiler looks at the whole program
and sees which functions keep what they are given. A closure that nobody keeps uses the variables themselves, which
costs nothing; any other has copies, as before.

There is no new syntax, and no word like `escaping`, because the error appears where the closure changes something, and
names the function that may keep it. Closures that change nothing mean what they always meant.

A call that could change one place in two ways is an error, as with two `var` arguments, so a function never sees a
place change that it has for itself.

## D-080 Windows are described again for each picture — Provisional

There are two ways to make programs with windows. One builds a tree of objects and keeps it in step with the data,
with signals, bindings or a language of its own. The other calls a function for each picture, which shows the data as it
is. CM takes the second, as egui and Dear ImGui do: it needs no new syntax, nothing can be out of step, and code reads
from top to bottom. It costs a call for each picture, but pictures are only made when something happens.

What a function shows first has to be known before its size is, so a picture with unknown sizes is made twice and the
person never sees the first. What is to be remembered has a number made from names and places.

## D-081 The library draws everything itself — Provisional

Buttons of the system look at home, but there are four systems, each with other limits, and an editor needs its own
text in any case. `std.gui` makes triangles, and the hardware or the program itself fills them, with the same result.
So tests can look at pixels without a screen.

Only what needs the system is in C: the window, what a person does, the clipboard and OpenGL. All of it is found while
the program runs, so a program needs no libraries to be built, and one without windows has none of it. OpenGL 2 is old,
but every computer has it. Fonts are those of the system, read by a module in CM, because a font in each program would
be large, and the systems' own ways to draw text are all different.

## D-082 A program says if it is for windows — Provisional

Windows decides from the file whether a program gets a console. The compiler could choose for all that import
`std.gui`, but then `print` would go nowhere, also while a person develops the program. So it is an option of `cm build`.

## D-083 A program is one set of files — Provisional

Until 0.18 the methods of a type had to be in its own file, and files could not import each other. Both kept small programs
tidy and made large ones worse: a type that a whole program is about would need one enormous file, and files that belong
together would need a third one only for what they share. Neither rule prevented mistakes, because files only declare things
and the compiler sees all of them before it checks any.

So an `impl` may be for a type of any file of the program. What is private stays private to its file, so methods elsewhere only
see what is `pub`. A type of `std` cannot be given methods: a program would stop compiling when `std` gets one of the same
name.

## D-084 A constant can be made by the running program — Provisional

Programs need values that exist once and are made by code: compiled patterns, tables, caches, counters. Other languages have
`static`, `lazy`, or variables that every function can change. CM has one word for what never changes, and a `const` that the
compiler cannot calculate is still that. It is made at its first use and not when the program starts, so that there is no
order between files, and what is not used costs nothing. A counter is a constant `Shared`, so that everything several
threads can change is visible in its type.

The compiler chooses by itself which constants it calculates. Errors such as overflow are found by the compiler in the
first kind and by the program in the second.

## D-085 Large programs are built in parts — Provisional

The C compiler takes most of the time of a build, and it can only use one processor for one file. The generated C is cut into
parts after it is made, by its text: the first step of the compiler stays simple, `cm emit-c` still gives one file, and a part
depends on nothing but what it contains.

A part repeats small functions and types, and declares the rest. The C compiler can then still build small functions into
others, which is most of what one file gives. Where a part ends is decided by the hash of a function's name, so that a new
function changes one part and not all that follow. Numbers in names are given anew in each part for the same reason.

Optimizing across parts when linking would give back the last 10% of speed, but not every linker can do it.

## D-086 The runtime keeps small free memory on Windows and Android — Provisional

The C libraries of Windows and Android need several times longer for a small piece of memory than those of other systems, and CM programs use
many. So there the runtime has lists of free pieces, by size, for each thread. Pieces that one thread makes and another frees go
back through lists that all share, in batches, so memory does not pile up in the thread that frees.

- Memory for C (`std.c`) is still that of the C library: `c.free` has to free what `malloc` gave.
- Small pieces are not given back to the system before the program ends. Only pieces up to 248 bytes are kept: with larger ones the
  worst case doubles, and nothing gets faster.
- With AddressSanitizer or ThreadSanitizer the C library gives all memory, so that they see each piece. `-DCM_FREE_LISTS` turns the
  lists on there too, to test the lists themselves.

## D-087 The language server is a command of the compiler — Provisional

`cm lsp` is in the compiler and not a program of its own: an editor then shows the same errors as `cm check`, and whoever has CM has
it. It checks the whole program again after each change, because that takes 0.1 s for 12,000 lines; keeping what was checked can come when
programs are so large that it is felt.

An open file may be a part of a program, whose imports count from the folder of the main file. The server looks for a file that
imports it, in its folder and those above, instead of asking for a file with settings.

The extension for VS Code speaks the protocol itself. The usual library for that would need packages and a build step.

## D-088 Fields can have default values — Provisional

`tabs: Int = 4` in a struct, and literals leave the field out. Coiman's source has 259
handwritten and about 1,965 derived `Default` implementations, and 984 literals that end in `..Default::default()` or similar.

- It works like the defaults of parameters (D-044): made anew for each literal, seeing only what the struct's file sees.
- There is no `Default` trait and no `..` that fills in the rest. `Config {}` gives all defaults, and a changed copy is
  `var c = other` and then `c.tabs = 8`, since structs are values.
- A field without a default has to be given, so a new field still shows every place that must think about it.
- A struct with a private field can still only be made in its own file, even if that field has a default. Otherwise a
  default written for convenience would open the type to all.

## D-089 Traits can have functions without `self` — Provisional

`trait Blank { fn blank() -> Self }`, called as `T.blank()`.

- Reading a value needs it: there is no value yet whose method could be called.
- The file of a trait can implement it for `Option<T>`, `T[]` and the other built-in types. Only that file, so two files can
  never give one type the same trait in two ways.
- `e?` passes on the type that is expected, so `let c: Config = json.read(text)?` needs no other annotation.

## D-090 The compiler writes `Data` for structs and enums — Provisional

`impl Data for Config {}` is empty, like `impl Equal for Config {}`, and gives `to_json` and `from_json`.

- The form of the result is that of most Rust programs (`serde`), so the settings files of Coiman can be read as they are.
- Of the options of `serde`, the 122 types of Coiman use `default` most, 167 times, and field defaults (D-088) say the
  same. The others are attributes (D-092).
- The functions are written as CM text and then checked like any others, so they have no rules of their own.
- There is one trait for both directions. A type that can only be written is too rare for a second name.

## D-091 TOML has the values of JSON — Provisional

`std.toml` gives a `Json`, so one `impl Data` is enough for both formats.

- Dates and times are texts, since `Json` has no others.
- `toml.write` gives a `Result`: `null` cannot be written, and leaving it out could change what is read back.
- It reads TOML 1.1, which every text of 1.0 is too: tables between braces on several lines and with a comma at the end, `\e` and `\x41` in
  texts, and times without seconds. What it writes is 1.0, so older programs can read it.
- Whole numbers up to 18446744073709551615 are read and written, as `Json.Large`. TOML asks for no more than an `Int`, but lets a program
  take more, and the `toml` of Rust, which Coiman uses, does.
- Checked against that crate: 45,000 random texts, and 40,000 values of 79 types of Coiman written by each and read by both. The only text
  that Rust alone reads has the end of a line between a name and its `=`, which TOML does not allow.

## D-092 Attributes say how a type is in JSON — Provisional

`@names`, `@tag` and `@strict` before a type, and `@name`, `@flatten` and `@skip` before a field.

- These are the options of `serde` that Coiman uses more than once, and `flatten`. `other` and `untagged` are there once
  each: such a type has its two functions written by hand.
- Tuples have the trait too, for 2 to 8 values. `impl<A: Data, B: Data> Data for (A, B)` is ordinary code in `std.json`,
  so any trait can do it in its own file.
- Checked against `serde`: 113 types of Coiman, made into CM by a script, with 300 random values each. Both read and wrote
  the same, except that a field of type `Json` may be missing in CM. 42 plugin manifests and 28 languages of Coiman, as they
  are, gave the same too.
- `Json.Large` came from that: Coiman keeps hashes of 64 bits as numbers, and half of them do not fit in an `Int`.

## D-093 The language server shows what a name is and where it is declared — Provisional

`cm lsp` answers `hover` and `definition`. The checker keeps where each name is used and what it stands for, only when the
server asks, so a build does not pay for it. On the whole CM compiler, the first answer after a change, which checks the
program, takes as long as `cm check`; the next ones take 2 ms.

- What a name shows is written from the program's text: the declaration up to its body, and the comments above it. So a
  generic function shows its type parameters and bounds as written, and nothing needs a printer of declarations.
- A local shows its type, which the checker knows also where nobody wrote it.
- When there are several things at one place, the first that the checker finds counts. Generic code comes before its
  instances, so a value shows `T` and not `Int`, and what is written comes before what the checker writes in.
- Both compilers give the same answer for each of 50,592 names in the tests and examples.
- What comes with the language, such as `std.json`, is not a file, so it has no place to go to. Its declarations still show.

## D-094 Text knows the letters of all alphabets — Provisional

Positions stay in bytes (D-032), and the methods with `char` in the name count code points: `char_count`, `char_at`,
`slice_chars`, with `code`, `codes` and `String.from_code`. `to_upper` and `to_lower` follow all of Unicode, and
`is_letter`, `is_digit`, `is_whitespace`, `is_upper` and `is_lower` know every script.

- There is no type for one character: a character is a `String` of one, as `chars()` gave already. One type less, and
  `c.is_letter()` reads the same.
- The tables come from the data of Rust's `char` (Unicode 17), as ranges and runs in `runtime.h`, about 45 KB of C. The
  case of a whole string is one call to C; the kinds of characters are found by a search in the tables.
- `is_digit` takes all numbers, as `char::is_numeric` of Rust, which Coiman uses; Rust has no test for decimal digits alone.
- Case uses the rules of Unicode that need no language: `ß` becomes `SS`, and `Σ` becomes `ς` at the end of a word. The
  rules of Turkish and Lithuanian are left out, as Rust does.
- `trim`, `words` and `split` still take only the spaces of ASCII, so their positions stay simple. (Since [D-129](#d-129-trim-and-words-know-all-white-space--provisional), all of them.)
- Not now: graphemes, so `👋🏽` is two characters, as in Rust. Names in the program in all alphabets: the lexers and the
  names of C would need to change in both compilers; it is a proposal for the owner.

## D-095 Time zones come from the system — Provisional

`std.time` has `Zone`, `DateTime` and `Duration`. The rules of the zones are read from the system when they are needed: the
IANA files on Linux, macOS and Android, ICU on Windows.

- Carrying the IANA data would add hundreds of KB to every program that uses zones and would grow old. The systems
  update theirs.
- Coiman uses `chrono` for the local date, `format` with `%a %b %-d %Y-%m-%d %H:%M`, days of the calendar and durations,
  and has no named zones. `std.time` covers that and adds named zones and ISO 8601.
- A `DateTime` is the fields of the clock with the offset, as `chrono::DateTime<FixedOffset>` with its zone, so the
  fields can be read with no methods. Seconds and nanoseconds are kept apart, so all years work, also before 1677.
- The files of the database end with a rule of the POSIX `TZ` form, which goes on for the years after the last change.
  The two ways were checked against each other: the test of zones gives the same with ICU and with the files of MSYS2.
- The names of days and months are English. Names in the language of the system need the data of each system (ICU,
  `nl_langinfo`); that is for later.

## D-096 The language server completes, renames and finds uses — Provisional

`cm lsp` answers `completion`, `references`, `prepareRename`, `rename` and `inlayHint`, from what the checker keeps for
D-093.

- To know what can be written where nothing is written yet, the server writes a placeholder name at the cursor in a copy
  of the text, checks the copy, and the checker lists what it would accept there. So completion knows what the checker
  knows, the type of `value` in `value.` too, and needs no second resolver. It costs one check, as an answer after a change
  does.
- While a line is written it is hardly ever a whole statement, and the parser would leave it out. So the server also writes
  what the line still needs into the copy: the closing brackets that the lines after do not have, the `{ }` after `if tot`,
  a value for `let a: In`. This knows brackets and keywords, not the grammar, and is a guess; the text as it is, is checked
  too when the guess offers nothing. A parser that recovers inside every expression would need no guess, but would have to
  give the same tree and messages in both compilers.
- A rename changes every use of the name in all files of the program, with the methods that implement the same method of
  a trait. The server then checks the program as it would be. It refuses the rename if that makes a new error, or if the
  new name would stand for a different number of things than the old one, which is how a rename shows that it changed
  what another name means. So the check is the one that the compiler makes, and no rule of scope is written twice.
- Modules are named after their files, so they are not renamed; neither are the names that come with the language.
- A type is shown after each name declared without one. Generic code is checked for each type that it is used with; when
  those disagree, no type is shown.
- While writing this, the main program could use private parts of the prelude, because both are in the module `""`.
  They are private to the prelude now.
- Both compilers give the same answers at 3,737 places for completion and at 357 places for references, renames and
  types.

## D-097 A line that starts with an operator continues — Provisional

A newline after `)` ends a statement (D-009), so a condition split before `&&` was two statements, and the second was an
error. A line that starts with `&&`, `||`, `==`, `!=`, `<=`, `>=`, `*`, `/` or `%` now continues the line before it, as a
line that starts with `.` does. No statement starts with these. `-`, `+`, `<`, `>` and `|` are left out: `-x` and closures
start statements, and a line that starts with `<` or `>` is rare enough that the rule stays short.

## D-098 Patterns know the letters of all alphabets — Owner

`\w`, `\d`, `\s`, `\b` and `(?i)` of `std.regex` knew only ASCII, while `is_letter` and `to_lower` know all alphabets
(D-094). So a search for the whole word `caf` found the start of `café`. They now follow Unicode, and `(?-u)` asks for ASCII.
`(?R)` takes `\r\n` as one line break. The need came from the search of Coiman
([COIMAN-CM-REQ-001 to 003](coiman-integration/REQUIREMENTS.md#7-register)).

- The rules and the names of the options are those of the crate `regex` of Rust, so a pattern means the same in both. Both
  gave the same matches and groups for 20,000 random patterns and texts, and the same for each character of Unicode with
  each class.
- This changes what some patterns match. Unicode is what D-094 already chose for text, and a default that is wrong for
  most languages would have to be turned on in nearly every search. The risk is `\d`: `Int("٣")` panics.
- `is_letter` could not be used for `\w`: a mark that goes on a letter is part of a word, but is not a letter.
- The tables are 1,095 rows in the module. Only programs that import `std.regex` have them.
- `\r\n` is an option and not the default, because `.` and `$` with `\n` alone is what other languages do.
- `\p{…}` came later, with D-107.

## D-099 A pattern that could mean two things is an error — Owner

The comparison of CM with Coiman's search found patterns that `std.regex` and the crate `regex` both took, and read
differently. `[a-z&&[^b]]` is "a letter but `b`" in one, and a set of signs with a `]` after it in the other. `\<` is the start
of a word in one, and `<` in the other. A person who copies a pattern would get other matches and no error.

- `\<` and `\>`, and inside `[...]` a `[`, `&&`, `--` or `~~`, are errors that say what to write instead. They do not get the
  meaning that they have in Rust: no program has needed it yet.
- `(?i)*`, `(?)` and `(?i-)` are errors too. They were taken and did nothing.
- A program that wrote `\<` for `<`, or `[[]` for `[`, has to change. That is a break in a version 0.19.x, which D-098 also was.
  Nothing in this repository used them.
- `[\w-.]` stays: it is three things in one set wherever it is taken at all.

## D-100 C can call functions of CM by name — Provisional

A part of a program in another language could not be written in CM: C could only call functions that CM had given it, so CM had
to have the main program. `@export("C")` gives a function a name that C can call, and `--lib` makes a library of such functions
with a C header. The need came from the text buffer of Coiman, a Rust program
([COIMAN-CM-REQ-011](coiman-integration/REQUIREMENTS.md#needed-by-the-text-buffer-pilot)).

- A struct or an enum of the program is a pointer in C, to memory of its own, with a function that frees it. C does not see
  the fields, so they can change without a change in C. The function gets the value itself: it does not know who calls it.
- Text has a length and not a zero at its end, so text with a zero in it arrives whole, and other languages need no copy to
  give it. CM does copy it, because nothing says how long C keeps it.
- Text that C gets is not copied. Each library frees its own (`notes_text_free`), because two libraries do not have the same memory
  on Windows, and because two of them can be compiled into one program.
- A panic ends the program, as everywhere in CM. D-101 changed this for programs that ask.
- Such a program counts references for several threads, because CM cannot know from which threads C calls.
- Arrays, `Option` and `Result` were errors at first. D-104 changed this.
- Nothing changes for programs without `@export`.

## D-101 A program can go on after a panic in a library of CM — Provisional

A panic in a library (D-100) ended the program around it: an editor lost what was not saved. Now a program can ask that it ends
only the call ([COIMAN-CM-REQ-012](coiman-integration/REQUIREMENTS.md#needed-by-the-text-buffer-pilot)). The ways to do it, and what
they cost, are in [PANICS.md](coiman-integration/PANICS.md).

- It goes back with `longjmp`, which every C compiler has. It costs some nanoseconds for each call from outside, and nothing inside
  CM. A program that is no library has none of it.
- What the functions in between had is not freed. Freeing it needs a cleanup for each value in every function, which D-018 left out.
  That can come later without a change for the program around the library. D-106 did it.
- The program has to ask, because one that does not look for the message would go on with zeros as if they were results.
- A value that was being changed can only be freed. It is safe for memory, but its parts may not fit each other. Putting
  the old value back would copy it for each call: 1.8 times the time to type a letter. Who needs that keeps a copy.
- A `Shared` that was being changed is broken in the same way. Otherwise its other users would wait for ever.
- It does not go back over C that called a function of CM, because that C may have something to put in order. Such a panic ends the program.

## D-102 Formats are those of Rust — Owner

`"{price:.2}"` writes two digits, `"{n:03}"` zeros and `"{name:>8}"` a width (the examples and what they were chosen over are in the
[proposal](CM-0.20-PROPOSAL.md)). The need came from Coiman, which has about 430 of them
([COIMAN-CM-REQ-005](coiman-integration/REQUIREMENTS.md#needed-later)).

- They mean what they mean in Rust, so that code can be moved as it is. The exceptions: a width that is a value is `{width}` and not
  `width$`, `NaN` and `inf` never get zeros, and what Rust ignores or uses to cut text (digits for an `Int` or text) is an error.
- Rounding and `-0.0` are those of Rust and C, so that both programs show the same. `0.0` would be nicer to read.
- The compiler makes a call of the format, as it does of `assert`, and C does the work. It checks the kinds, so a mistake is found
  before the program runs.
- A width has a limit, 1,000, because a wrong value would otherwise fill the memory.
- Every such format was an error before, so no program changes its meaning.

## D-103 Three quotes for text on several lines — Owner

`"""` starts text that goes over several lines and can have `"` in it; `r"""` the same as it is written. It is the form of Swift,
Java and C#. The need came from Coiman, which has about 320 texts of the kind
([COIMAN-CM-REQ-006](coiman-integration/REQUIREMENTS.md#needed-later)).

- The indentation of the last line is taken away, so the text can stand where the code stands. `r#"..."#` of Rust keeps it, and
  is a second way to do the same.
- The last `"""` is at the start of a line. So a text ends where one can see it, and a forgotten one is found: the error is at the
  start of the text and not where the file ends.
- An expression in it stays on one line, as in other strings.
- A `"` that is not closed is still an error on its own line.

## D-104 Lists, `Option` and `Result` in functions for C — Owner

Functions for C (D-100) can take and give lists, `Option` and `Result`, also inside each other. Before, a library needed a struct
and several functions for each: one for the length, one for an item, one for the error.

- They are small structs that C gets as values, not pointers: `cm_list_Int` with `ptr` and `len`, `cm_option_Int` with `some` and
  `value`, `cm_result_Int_String` with `ok`, `value` and `error`. So a program can look at the result without another call.
- The names are made of those of the types, and each type has a guard in the header, so that two libraries with the same one fit in
  one program. Two types that would get one name are an error.
- A part that is not there is zero and can be freed. So one way to free fits both results, and also what a panic gives (D-101).
- A list has one function that frees it with all that is in it, because C would otherwise need a loop for each list of text.
- What C gives is copied, as text is. Lists of numbers and text that C gets are not: C reads the memory of CM, which keeps them
  as they are, because a list in CM is copied before it is changed while somebody else has it.
- A list cannot be a `var` parameter: CM would have to give back memory that belongs to C. The new list is a result instead.
- Tuples, maps, sets and functions are errors still. A struct with functions that read it does the same.

## D-105 Patterns remember what their searches worked out — Owner

Following all ways to match at once (D-072) costs a little work for each way at each character. Rust remembers which ways lead
to which, so that most characters cost one look into a table. `std.regex` does the same since 0.20.

- One table finds where the first match ends, and a second one, for the pattern read backwards, where it starts. What the groups
  matched is looked for only within the match, and only when somebody asks for groups.
- Characters that no part of the pattern tells apart share a column, so all of Unicode needs only a few.
- A table is made while the text is read. When it has no room left, it starts again. If that happens too often to be of use, the
  pattern goes back to following all ways at once for a while. So the time stays in proportion to the text.
- Making the tables takes about as long as reading 1000 characters without them, so a pattern starts with them only after that.
- A `Regex` cannot be changed by its searches, and several tasks may use it. So each search takes the tables out and puts
  them back, and one that finds none makes its own. A lock would let tasks wait for each other.

## D-106 A panic in a library frees what the call used — Provisional

Since D-101 a program goes on after a panic in a library, but what the functions in between had stayed in use for ever. An editor
that runs for days would lose a little with each. Now the call lets go of it on the way out. The numbers are in
[PANICS.md](coiman-integration/PANICS.md).

- Each function tells the C compiler which of its values to release if a panic goes back over it (`__attribute__((cleanup))`), and a
  panic goes back function by function (`_Unwind_ForcedUnwind`). GCC and Clang have both, so CM needs no library for it.
- Only libraries have this. A program ends at a panic, and its C has none of it.
- It works for x64 and ARM64, not on Windows, and only with `-fexceptions`, which `cm build --lib` adds. Everywhere else a library does what
  it did before: it goes back at once, and the memory stays in use. So the C of `cm emit-c --lib` still works with every compiler.
- A `Resource` is closed, because that is a release like any other. The code of `defer` does not run: it may use what the panic left
  half changed.
- A panic while a value is released ends only the closing of that one `Resource`. Everything else is still released, and then the
  call fails. Ending the release there would lose the rest.
- `panic` in a library takes over its text and the texts that it was made from. When the calling function still had to let go of them, the
  C compiler no longer put small functions like `byte_at` where they were called, and typing took three times as long.
- C that called a function of CM is still not gone over. A panic in such a function ends the program, as D-101 says.

## D-107 Patterns know kinds of characters — Provisional

`\p{Lu}` is a capital letter of any alphabet and `\p{Greek}` a character of the Greek one. This was the last thing that a person could type
into the search of Coiman and that CM did not know (COIMAN-CM-REQ-004).

- The names and the characters are those of the crate `regex` of Rust, with Unicode 16 like the rest of `std.regex` (D-098). Both gave
  the same matches in a text of all characters for each name, also with `\P`, `(?i)` and inside `[...]`, and for 12,000 random patterns.
- It knows all categories, all alphabets, and the ten other kinds in §9.15. Rust has 55 more, like `Radical` and
  `Grapheme_Extend`. They are for programs that process text and not for a search, and would more than double the tables. A name that
  CM does not know is an error, so they can be added.
- Rust also has `sc:Greek`, `sc!=Greek`, `scx=Greek` and `age=3.0`. These are errors too; `\P{Greek}` is the second one.
- The tables are text and not rows of numbers: 18 KB in the module, and nothing to do for a program that does not use `\p`. As rows they
  would be more than 80 KB. `tools/character-kinds.py` makes them.
- A program with `std.regex` is 42 KB larger. A pattern with `\p` takes up to half a millisecond to make, and then searches as fast as others.
- After `(?-u)` it is an error, as in Rust: a pattern that knows only ASCII cannot ask for all alphabets.

## D-108 A small map has no index — Provisional

A `Map` or a `Set` with up to 8 entries looks at each of its keys. With more it makes the index that it always had.

- Most maps are small: the fields of an object in JSON, the attributes of a thing. For them, making the index took longer than all that it
  saved. A map of 5 texts is made and read 2.6 times as fast, one of 12 about 1.2 times, and large ones as before.
- The order of the entries and what a program can see stay the same. A key is still compared with `==` only, so a type with its own keys
  needs nothing new.

## D-109 What windows get next — Owner

Decided on 2026-12-24 with the [plan](CM-WINDOWS-PROPOSAL.md): text from the right, then pictures, a title bar of its own, and Android.

- Scripts: Hebrew, Arabic with Persian and Urdu, and Devanagari first. Others come later.
- One switch, `ui.right_to_left`, mirrors the whole window.
- PNG, JPEG, GIF, BMP, ICO and the SVG of icons are read by CM itself. WebP, TIFF and all of SVG stay with the Rust libraries at first.
- Android comes after the first three, with its own plan.

## D-110 Text finds its order and its letters by itself — Provisional

`std.gui` shows a text as Unicode and the font say, and a program changes nothing for it.

- The order (`std.bidi`) is that of UAX #9. 447,720 made-up lines were compared with the crate `unicode-bidi`; 16 differ, and in these FriBidi agrees
  with CM. The letters (`std.shape`) are those of HarfBuzz: of 105,000 texts in 21 pairs of font and script 3 differ, and in these
  HarfBuzz 15 differs from its own port to Rust.
- Text that needs none of this goes the old way: one letter after the other, looked at once. The time for it was measured before and after: between
  0 and 4% more for text and code, and 10% for `texts`.
- A paragraph is put together once and kept as long as it is shown. Lines of code are measured by a guess until they are seen, so that a large file
  still opens at once.
- The cursor stands at the start of the next character, whichever side that is. It does not show both places where two directions meet.
- A broken font cannot make it stop or take long: 24,000 damaged fonts were tried.
- Signs like `->` in code are one only with `ui.ligatures`, and never where the code runs from the right, since they would be other signs there.

## D-111 A mirrored window keeps real places — Provisional

`ui.right_to_left` changes where the library puts things, and not what a place means. `x` still grows to the right in every `Rect` that a program
gets or gives, so what it draws itself is as it was, and a program that puts something beside a button finds the button there.

- The other way was to mirror all that is drawn. Then each program would have to turn its own drawing back: code, pictures, charts.
- A `Rect` for `in_rect` and `above` is a real place, and what is in it starts at its right.
- `from_left` is for the output of other programs, which is read from the left in any language.

## D-112 What is typed comes in one list — Provisional

`ui.typed(response)` gives a part of the program keys, texts and what is pasted in one list, in the order in which they came. Two lists, as inside
`std.gui`, lose whether a person typed `a` before or after the arrow key when both came in one picture.

- A key that writes comes as a key and then as its text, so that a terminal can use the keys and an editor the texts.
- `gui.open_page` takes only addresses with `https:`, `http:` and `mailto:`. The system would start a program for others.

## D-113 Pictures are read by CM itself — Provisional

`std.image` reads PNG, JPEG, GIF, BMP and ICO and writes PNG, `std.svg` draws icons, and `std.deflate` packs and unpacks. All are written in CM.

- **They were compared pixel by pixel.** 1,793 pictures of all kinds are the same as PIL reads them, except for 16-bit BMP, where PIL rounds down
  and CM to the nearest, and one kind of BMP whose clear parts PIL ignores. JPEG uses the arithmetic of libjpeg, so a photo looks the same in all programs. 60
  moving GIFs are the same as ImageMagick shows them.
- **All 3,647 icons of Coiman were drawn** in 32 x 32, by CM, by resvg and by Chromium. The mean difference to a drawing eight times as large by Chromium is 0.50 of 255 for
  CM and 1.18 for resvg, because CM counts exactly how much of a pixel is covered. 16 icons have a filter, 3 a text and 1 mixes by hue, which CM leaves out. In
  about 15 icons whose gradients refer to others, CM and Chromium agree and resvg does not.
- **It is slower than the libraries**, which use the parallel instructions of the processor: a picture of a whole screen takes 65 ms and not 16, a photo
  of 8 million pixels 0.42 s and not 0.2 as PNG, and 0.35 s and not 0.07 as JPEG. An icon takes 0.2 ms.
- **Pictures come from strangers.** More than 800,000 damaged pictures and 700,000 damaged SVG files were tried, with the check sums put right again. None made it stop. An SVG
  has a budget of work, because a small one can repeat its parts without end.
- `Image` is the type that `std.window` had. So `std.image` imports the windows, and not the other way: a program with a window need not look at 3,500 lines
  that it does not use, and a program without one is hardly larger for it.
- A JPEG that ends too early gives what is there, with gray for the rest, since that is what people know from slow pages. A PNG gives an `Err`.
- The size that a picture can have is a parameter and not a constant, because a list of small pictures and a viewer need different ones.

## D-114 The check for a shared array is made in place — Provisional

Each change of an array looks whether another variable has the same one ([D-018](#d-018-memory-is-reference-counted--provisional)). This look is three instructions long, but it was a
function of its own in the C, and the C compiler called it each time. Now it is `static inline`, and only the copying is a function.

- Loops that fill arrays take 20 to 25% less time: reading a photo went from 0.50 to 0.38 s, and from 0.57 to 0.45 s as PNG. Windows are drawn about 5%
  faster.
- The C compiler takes as long as before. A program with a window is as large as before, and the one that was used to measure pictures 10% larger.

## D-115 A window without a frame is still one of the system — Provisional

With `frame: false` the program draws the title bar, as Coiman does. The system goes on doing the rest: it moves the window, changes its size, and
puts it to the side of the screen.

- `ui.move_window(response)` only says which part is the title bar. The library could have moved the window itself, by the places of the pointer. Then
  it would not go to the side of the screen, and on Linux it would lag behind.
- The edges belong to `std.window` and not to the program: 5 points wide, and 16 at the corners. There the program sees no pointer, so that nothing
  below looks as if it could be clicked.
- On Windows the window keeps the style of one with a frame, and says that the frame has no room (`WM_NCCALCSIZE`). So it has its shadow, its
  corners and its keys. On Linux it asks for no frame with `_MOTIF_WM_HINTS`, which window managers know. On macOS it has a class of its own, because
  one without a frame would get no keys, and it does what `winit` does, which Coiman uses now.
- Whether a window is maximized comes from the system, since a key of the desktop can change it. Without a window, in tests, it is what the program asked for.
- A window is never opened larger than the screen. On Windows it was like that already.
- `name` is only for Linux. Windows and macOS find the icon in the program.
- It was tried with Openbox, and with Wine, both as a window of Openbox and in a desktop that Wine manages itself, with thousands of clicks at random. Nobody has seen it on
  Windows, macOS, GNOME or KDE yet.

## D-116 A finger waits, and then it is a mouse — Provisional

`std.gui` knew only a pointer with buttons. Now it also takes fingers, for Android, and programs do not have to change for it.

- What a finger does is told to buttons, menus and texts as what a mouse does, one step in each picture. So there is one way through the library, and a program
  that draws something itself gets clicks and drags from fingers too.
- A finger that touches is no click yet. It would open menus and move the cursor on the way to scrolling. After a tenth of a second what is under it only looks as if the pointer were above it.
- Whether a finger scrolls or drags depends on the thing and on the direction: a slider in a list goes to the side with it, and up and down the list scrolls. A program
  says it for its own parts with `drags`. The library cannot see whether a program looks at `dragged`.
- Of lists in lists the innermost scrolls that has more in the direction of the finger, and the outer one when the inner is at its end. This is decided once, when the finger starts to move.
- The numbers are those that Coiman uses with fingers: 8 points, half a second, and after a second a twentieth of the speed.
- Thin things, like the edge of a panel, can be held from up to 14 points beside them. This does not hold for taps, which would miss what is next to them.
- The bars at the edge do not jump to a finger as to a click, since fingers scroll there too. They have to be held at the knob.
- `Event` has one more variant. A `match` on it without `_` has to name it.
- With a mouse one thing changed, which was a mistake: a click on a text that has the focus already said `lost_focus`.

## D-117 Only deep types can be without end — Provisional

A generic function or type can make instances of itself without end, like `f<T>` that calls `f<T[]>`. Since 0.4 a program could have 2,000 instances, and one more was that error. But a
large program has that many without anything wrong: every `Option<Item>`, `Map<String, Item>` and tuple is one. A program of 59,000 lines was refused. Nobody had
noticed, because the large programs that were measured before had few generic types of their own.

- What goes on without end gets deeper, since a program has only so many types to begin with. So only instances for types with more than 6 levels
  are counted, and 2,000 of those are too many. The others have no limit.
- The limits for one type stay: 32 levels, and a name of 4,000 characters.
- `Map<String, Result<Option<(Int, Item[])>, Error>>` has 5 levels. Deeper ones are rare in programs that people write.
- An endless one is still found in a tenth of a second, also when it grows in several ways at once.

## D-118 On Android the window is what nothing covers — Provisional

A screen has bars at its edges, a camera in it, and a keyboard that comes and goes. The [plan](CM-ANDROID-PROPOSAL.md) had a function `ui.safe()` for the part without
them. Now that part is the window itself, and programs have nothing to ask for.

- A program for computers is right on a phone without a change. With `ui.safe()` everyone who forgets it would have buttons under the clock.
- What is behind the window at the edges has the color of the program, so nobody sees a border.
- The way back has a name of its own in `std.window`: `Back`. `std.gui` gives it to programs as `Escape`, as the plan said, and leaves the app if nobody used it, which the real key `Escape` must not do.
- Android ends the page of an app for many reasons, such as another language or theme of the system, and starts a new one. The program goes on without noticing. Otherwise each program would have to save and load all
  that is in its window.
- A window that is behind other apps waits without end. A timer of the program, like a cursor that blinks, would need the battery for something that nobody sees.
- Keyboards of phones change words that are there already, and tell that only to a view in Java. So there is one, of a single pixel. It knows the line around the cursor, and what the keyboard does to it comes to the
  program as keys and text. So what a program does with typing works with both kinds of keyboards.
- The four words of the menu for texts are in `ui.edit_menu`, since CM has no translations of its own.

## D-119 CM packs an app itself — Provisional

`cm build --android` calls the `clang` of the NDK, `aapt2` for the manifest and `apksigner`, and writes the package between them.

- A package is a ZIP. Nothing in it has to be packed smaller, so writing one takes 40 lines. It needs no `zip`, which Windows does not have, and no `zipalign`: the libraries start at 16 KB, as new phones want.
- The Java classes are in CM as Android runs them, in base64, since both compilers can have a text in them. `tools/android-classes.sh` makes them, and a test says when that was forgotten.
- The plan promised that nobody needs Java. Nobody needs its compiler, but `apksigner` runs with Java. To sign without it, CM would need RSA and certificates of its own, twice. Android Studio brings a Java, which is found.
- What is in the settings has a file of its own and is not in the program, since a program does not need it anywhere else. It is JSON, which the compiler in Rust reads already.
  A name that is not known is an error, so that a typing mistake is not found on the phone.
- The key is the one that the tools of Android use for trying out. So an app from CM and one from Android Studio can take each other's place. A key for stores is not CM's matter yet.
- A program without a window would only close at once, so it is an error. One that uses the network without the permission gets a note, since the error on the phone does not say why.
- `--lib` keeps its meaning: a library of functions for C. The library of an app alone comes with `-o name.so`.

## D-120 Fonts with all weights in one file — Provisional

Since Android 12 there is no file with the bold letters of Roboto, and Ubuntu and Fedora do the same with their fonts. Since Android 15 the letters of Chinese,
Japanese and Korean are in `CFF2`, which CM did not read.

- `with_weight(700)` gives the same font with other letters. It reads `fvar`, `avar`, `gvar`, `HVAR` and what changes in `CFF2`. `std.gui` asks for 700 and 400,
  so a program does nothing for it. Other axes, such as the width, stay where the file has them.
- The alternative was to make bold letters by drawing normal ones thicker. That needs less code and looks worse, and `CFF2` would still be missing.
- The letters are those of fontTools. In the font of Android 17 for Chinese, Japanese and Korean all 65,535 differ by less than a hundredth of a unit, of which a
  letter has 1,000. In 49 other files with several weights they differ by no more than fontTools rounds, except the width of one
  letter for which two tables of its font say different things. There CM takes the table that Android takes.
- The space between two letters is that of the normal weight. Fonts change it by a few units, and nobody sees that in a window.
- Android has its own list of fonts, with Roboto first. A maker of phones may add others, and the text would change with them.

## D-121 Emoji are drawn by CM, with the fonts of the system — Provisional

On the first real phone every emoji was an empty box. Fonts for emoji do not have the outlines that CM read: some have a picture of each letter, and others shapes
with colors and gradients.

- `std.emoji` reads all three kinds that phones and computers have: `CBDT`, `sbix` and `COLR` with both versions. So it does not matter which kind a maker of phones
  chose. Google itself used pictures until Android 12, has [shapes since Android 13](https://developer.android.com/about/versions/13/features), and
  [allows both again for Android 17](https://source.android.com/docs/core/fonts/emoji).
- The alternative was to ask each system to draw them. That would be one way in Java, one for Windows, one for macOS and none for Linux, each with other results,
  and only one of them could be tried here.
- Makers such as Samsung and Xiaomi have emoji of their own, under names that they can change. So CM has no such name in it: on Android it asks which font the system takes
  for a text (`AFontMatcher`, since version 10), and before that it reads the system's list, which marks fonts for emoji with `und-Zsye`. The same question finds letters of scripts that none of the usual fonts has.
- On other systems it goes by the names of files: first the font of the system, and then all with `emoji` or `flags` in their name. Nobody has to know what the font of a flag is
  called, and Windows, which has no flags, shows them when such a font is installed.
- The font that makes one picture of all characters is better than one before it that shows them side by side. So flags can be in a file of their own, as in new phones.
- What the pictures should look like was not guessed. All letters of the fonts of Android 14, 15 and 17 and of Noto Color Emoji were compared with
  Chromium, which draws with Skia as Android does, and also a font made for this with every kind of paint. The letters for 8,433 texts with emoji are those of HarfBuzz, in seven fonts.
- A font can have 215 megabytes, like the one of Android 17. The pictures stay in the file until one is needed, so such a font opens in milliseconds.
- Backspace takes a whole emoji, because nobody sees what it is made of. Of a letter with marks it takes only the last mark, as before. What a keyboard on the screen asks for is done exactly, since it has its own rule.

## D-122 A text from the right is at the right side of its column — Provisional

On the same phone Hebrew and Arabic were in the right order and at the left side, where nobody who reads them looks.

- A text knows its side from its first letter, as before. New is that this counts for where it is in its column, not only for the lines in it. In a mirrored window all texts start at the right anyway.
- A frame is as wide as what is in it, and it does not become wider for this: a text from the right is at the right side of the widest thing there. That width is
  known only at the end, so the window is drawn once more when it changed, as for other sizes that only the end tells.
- In a row nothing changes. Things there come one after the other, and the program says in which order.

## D-123 A panic shows the calls that led to it — Provisional

`at list.cm:3:24` says where a program stopped, and in a function that is called from everywhere that does not help much.

- The program keeps the list of calls itself: each function has a small record on the stack with its name and the place of the call that is running. The alternative, reading the stack of the
  system, needs other code and other files on each system, does not know where calls were made after the C compiler optimized, and was not there for some of the systems of CM.
- That costs 7 to 8 % in the compiler written in CM, which calls a lot, and nothing that can be measured in loops. So `cm run`, `cm test`, `--quick` and `--debug` have it, and
  `cm build` does not: there the speed counts, and Rust and C show no calls either unless they are asked.
- For debuggers, `#line` in the C names the place in the `.cm` file. The debuggers of all systems know that, so CM writes no format for them. They see the C
  behind it: names have numbers, and a text is a struct.

## D-124 What is never used is a warning — Provisional

- The compiler already knows every use of every name, for the editor. What is declared and has no use is found in that list, so there is no second analysis that could disagree.
- It is not an error, as in Go: while a program is written, half of it is not used yet. It is told only when there are no errors, since what is missing may be what would use it.
- `cm run` and `cm test` say nothing, because their output belongs to the program.
- Parameters are not told. A function given to another one has to take what it gets, and a rule with exceptions for that is worse than none.
- There is no way to turn off one warning besides the name with `_`, and no list of kinds of warnings.

## D-125 `cm fmt` changes only the space between tokens — Provisional

- There are two kinds of such programs. Those like the one for Rust print a program again from its syntax tree and decide where lines end. Those like the one for Go keep the lines. CM does the second: how long a line may be is
  a matter of taste that would change nearly every file of this repository, and a comment can never get lost.
- After writing, the new text is read again and has to have the same tokens. If it does not, the file stays. So a mistake in `cm fmt` cannot change a program.
- The form is the one that the code here had already. Of the 25 files of the library one changed, and of the 28 of the compiler one line.
- It has no options. `x<y` and `Map<Int>` look alike in tokens, so the parser tells which is which, and that is all it is asked.

## D-126 Packages stay with their authors — Provisional

The owner chose on 2026-12-25 among the ways in the [plan](CM-PACKAGES-PROPOSAL.md): any Git repository, everybody may publish by a tag, and C is allowed and told.

- The address is the name, so there is no list where somebody can take a name that looks like another one. `cm add` also works for private repositories, since `git` does the fetching with the logins that are there.
- CM asks `git` for the files and writes them itself. `git checkout` could change the ends of lines, follow links and run filters that the settings of the computer name. Only `https`, `ssh` and files are allowed, also when a server sends it on.
- Versions are fixed: the highest that somebody asks for, as in Go. No other version comes without `cm add` or `cm update`. All versions that were looked at are in `cm.lock`, since each could have asked for something else.
- A checksum counts the names, lengths and contents of the files. It is looked at in each command, which takes less than a millisecond for a small package, and not in an editor, which checks the program at each letter.
- What a package can do is read from its imports of `std`, from the functions for files that need no import, and from `@extern` and `@link`. That is a hint for people and not a wall: a program with C can do anything.
- An editor does not fetch. It would be enough to open a folder of a stranger to let `git` and `ssh` run with an address from it.
- Names of modules have to be the only ones in the program. The second package with the name `util` is `util_2` inside, which only a panic or the generated C shows.
- Parts that the plan had otherwise: a package that is not there is an error in an editor instead of being fetched, and `cm add` says how many files there are after the names.

## D-127 A table of literals is data — Provisional

Emmet, written in CM for Coiman, took the C compiler 5 seconds, half of them for its tables of names: [D-050](#d-050-constants-with-parts-are-made-once--provisional) made them with
one statement for each text and each row, in one function. How long C compilers need for such a function grows faster than the function.

- A constant with only literals, and constants that are such data themselves, is written as initialized variables of C. Its arrays have the same form as others, with one reference more than anybody
  lets go of. So the rest of the program needs no other case: whoever changes a copy gets an array of its own, as always.
- Everything else is made when the program starts, as before: values in boxes, those of a trait, and anything calculated, like `1 + 2` in a list. A table is data as a whole or not at all.
- The variables are not `const` in C, because their references are counted.

## D-128 A closure that is only called needs no memory of its own — Provisional

Stack traces and `dbg!`, written in CM for Coiman, have small closures in functions that run for each token. Making one took memory each time, which was a third of the whole time.

- [D-079](#d-079-closures-change-variables-when-nothing-keeps-them--provisional) already finds which closures nobody can keep, for the whole program. Their copies of variables are now in the function that makes them.
- They are used like others, with a count, so functions that get one need not know. The count starts at a number that no other reaches, which tells the last user to let go of the copies and not of the memory.
- A closure that is stored, returned or given to a thread has memory as before.

## D-129 `trim` and `words` know all white space — Provisional

Three of the ports for Coiman had a `trim` of their own, because CM's left the spaces of Unicode where Rust takes them away. `is_whitespace` knew them already ([D-094](#d-094-text-knows-the-letters-of-all-alphabets--provisional)), so one text had two kinds of white space.

- Only the four bytes that such a space can start with are looked up in the tables, so other text takes as long as before.
- `to_int`, `to_float` and the formats that `std` reads, like JSON, keep to the spaces of ASCII, as their rules say.

## D-130 Libraries of CM can live together — Provisional

Coiman uses its first component in CM. Two things about libraries came up there, both in how they are linked.

- Three functions of the runtime had the same name in every library, and 26 more in those with windows, since the library of CM calls them by name. So a program could have only one library
  of CM. In a library their names start with that of its main file now, like `<file>_text_free`. A macro in the C does that, so programs have the names they had.
- A shared runtime for all libraries would save some 100 KB for each, but they would all need the same version of CM. Now each can have its own.
- To free what a call used after a panic (D-106), the C compiler names a function that finds the code for it, and that function is not there when Rust links a program
  for Android or with musl. The C of a library has its own there. It is weak, so another one with that name is no conflict.
- With glibc and on macOS the one of the system is used, as before. The tests run both on Linux.

## D-131 Every step of a calculation rounds — Provisional

Colors in Coiman's CSS had other last digits on ARM than on a PC. The C compiler had made one step of `a * b + c`, which rounds once and not twice.

- C allows that, and compilers differ. Clang does it for ARM, and on every computer for numbers that it knows while it compiles. GCC does it only without `-std=c11`. So `0.1 * 10.0 - 1.0`
  could be `0.0` or `5.551115123125783e-17`, depending on the C compiler, the processor, and whether the numbers were known.
- The C of CM starts with a line that forbids it, for Clang and MSVC. It stands in the runtime, so it is also there for whoever compiles the C of `cm emit-c`. GCC knows no such line: `cm build` gives it
  `-std=c11`, and the spec says what others have to add.
- A program that multiplies and adds a lot could be faster with the one step. It would need a function for it, like `mul_add` in Rust, which nobody asked for yet.
- Sines, powers and the like still come from the system, so their last digit can differ between systems.

## D-132 `[value; count]` fills an array — Provisional

The parts of Coiman in CM needed tables of 128 or 256 places, pieces of an array, and the first of two `Option`s. Each was a loop or a `match` of its own.

- `[value; count]` is written as in Rust. There the count has to be known when the program is built, and `vec![value; count]` is for others. Arrays of CM grow, so one way is enough:
  the count can be any `Int`.
- The compiler makes a call of it, to a function of the prelude. The type that is expected reaches the value, as in a list of elements: `let bytes: UInt8[] = [0; n]`.
- The value is made once. Arrays are values ([D-014](#d-014-arrays-are-values--provisional)), so the elements do not depend on each other.
- A constant like `const ZEROS = [0; 256]` is made when it is first used and not data in the program ([D-127](#d-127-a-table-of-literals-is-data--provisional)): a short line could
  make the program very large.
- `chunks` gives arrays that share memory with the whole one until one of them changes, so nothing is copied.
- `or` takes an `Option` and not a function. If finding the other one takes long, `match` does it only when needed.

## D-133 What something else has is not counted — Provisional

Writing JSON spent a third of its time on counting who has a value, and on memory for texts that were thrown away at once.

- A parameter without `var` belongs to the caller until the function ends, and the names of a pattern or of a `for` belong to a local of the compiler. A `match` or a `let` on those, or on
  their fields, and a call that gets them while it changes something else, no longer count them up and down.
- A name of a `let` of one's own is still counted there, since its value can move on when it is used for the last time.
- The text of a number in `"{n}"` is on the stack, as it is copied into the whole text at once. `text += "{a}{b}"` and `text += String(n)` add to the text and do not make another one first.
- Nothing of this changes what a program does. `tests/run/lent_values.cm` throws values away while they are looked at.

## D-134 Lines that move are not compiled again — Provisional

A large program is built in parts, and a part that did not change is used again ([D-085](#d-085-large-programs-are-built-in-parts--provisional)). But one more line in a big file changed
the C of every function after it, as a panic says where it was, and so nearly all parts. In the compiler written in CM that took 3 seconds with `--quick`, and now less than one.

- In a part, a place is the number of its function and how far its line is from the first place in that. A file of its own has the lines where the functions start, and is compiled at once.
- The number of a function comes from its name, and that of a closure from the function that it is in. So both stay when others come and go.
- It costs a running program nothing: what the compiler writes is still two numbers, and only a panic looks into the table.
- The C of `cm emit-c` and of small programs has the lines themselves, as there is only one file.
- `--debug` still compiles again what moves, as a debugger wants the real lines.

## D-135 What is not used of a library is left out — Provisional

A program with a library in it had all files of the library from which it used anything. An editor with a library in Rust was 113 MB that way, and is 28 MB without what nothing calls.

- The linker is asked for it (`--gc-sections`, and `-dead_strip` on macOS) when a program links anything with `@link`. The linker of Microsoft does it by itself.
- Programs without `@link` are linked as before: the C compiler leaves out what they do not use already.
- It is done with `--quick` and `--debug` too, as it takes little time and a smaller file is written faster.

## D-136 A window tells what is in it — Provisional

Somebody who cannot see a window uses a program that reads it aloud. It got nothing from a window of CM, as that is one picture.

- Each picture of `std.gui` comes with a list of its parts if somebody listens: what each is, its name, its place, and what it shows. The list is made by the same calls that draw, so it cannot
  say something else than what is there. Without a listener it is not made.
- On Linux it goes through AT-SPI, which is D-Bus, and on Windows through UI Automation. Both are in CM and are looked up when they are needed, so a program needs no other library and still starts where they are missing.
- On Linux a window answers questions while it waits for events. On Windows they come on threads of the system, so the list has a lock. In both, what somebody asks for becomes an event, `Event.Asked`, and the
  program handles it in the next picture like a click.
- What is told is what is different from the picture before: where the keyboard is, a value, a text, what is open.
- Menus and lists that open were only for the mouse and a finger. The keyboard opens them now and goes through them, for everybody. A question (`modal`) takes the keyboard only if somebody listens, and gives it back.
- What is behind a question is not called disabled, as it would be read for each part. The question says that it has to be answered first.
- A label before a field is its name. That is a guess, but it is how nearly all windows are written, and `describe` corrects it.
- macOS and Android have their own ways for this, which are not built yet.
- It was tried with Orca on Linux. On Windows the functions were called through the interfaces of Microsoft in Wine, but not yet with Narrator or NVDA on a real Windows.
- A `match` that lists every case of `Event` of `std.window` needs `Asked` too.
