# CM 0.24 Language

**Status:** Normative for the CM 0.24 compiler
**Version:** 0.24.13
**Replaces:** [`CM-0.23-SPEC.md`](CM-0.23-SPEC.md)
**Based on:** *CM Grammar Specification* 0.1.0-draft, *CM Language Tutorial: Basics*, and
[`DECISIONS.md`](DECISIONS.md)

This document defines the subset of CM that the 0.24 compiler accepts. Everything here is
implemented and tested. Anything not described here is **not** part of CM 0.24, even if the grammar
draft reserves syntax for it. The compiler rejects such constructs with a diagnostic.

**New in 0.24:** packages: a program names code of others in `cm.toml`, and CM fetches it from Git repositories, with fixed versions and checksums (§1.3, §14).
Since 0.24.1, an import that only gives other types methods is no longer told as unused (§14).
Since 0.24.2, `find_last` and `repeat` are faster with long texts; nothing else changed.
Since 0.24.3, constants made of literals are data in the program, so large tables build fast (§4). What programs do has not changed.
Since 0.24.4, `to_lower` writes the final sigma of Greek where Unicode does, `to_float` takes only decimal numbers (no `0x1F`) and the decimal point is `.` in every locale (§9.9). Closures
that are only called are faster.
Since 0.24.5, `trim` and `words` know all white space of Unicode (§9.9), and `std.math` has more functions (§9.19).
Since 0.24.6, a keyword where only a name can be is one mistake and not many.
Since 0.24.7, a program can have several libraries of CM in it, and on Android a library called from Rust frees what a panic left (§9.13).
Since 0.24.8, every step of a calculation rounds, whatever the C compiler and the processor are (§5.2).
Since 0.24.9, `[value; count]` fills an array (§7), `chunks` cuts an array in pieces (§9.8), and `Option` has `or` (§9.4).
Since 0.24.10, a finger beside a scroll bar moves the edge of a panel if it goes that way (`std.gui`), and debug builds have the same paths from both compilers on Windows.
Since 0.24.11, programs that take values apart or put texts together are faster, and so is writing JSON. What programs do has not changed.
Since 0.24.12, a large program is built again in less time after a small change, as lines that only move are not compiled again.
Since 0.24.13, programs that read the screen aloud know what is in a window on Linux and Windows, and menus and lists open with the keyboard (§9.19). A program with `@link` is smaller, as what it does
not use of a library is left out. A `match` that lists every case of `Event` of `std.window` also needs `Asked`.
A program for 0.23 needs no changes. One with a file `cm.toml` for something else in its folder, or in one above, is now read as one with packages.

**New in 0.23:** tools for writing programs. A panic shows the calls that led to it (§12), `cm check` and `cm build` warn about what is never used, `cm build --debug` makes a
program for a debugger, and `cm fmt` writes files in the usual form (§14). A program for 0.22 needs no changes.

**New in 0.22:** `cm build --android` makes an app of a program with a window (§14), and `std.gui` does what is different on a phone or tablet: fingers,
its keyboard, its bars and the button that goes back (§9.19). A click with the right button on a text that can be changed opens a menu,
and after a click or a key a window is drawn once more, so that all of it shows what that changed (§9.19). Fonts with several weights give bold
letters (§9.19). `json.read` makes structs, lists and maps from the text directly, several times faster (§9.14).
Since 0.22.1, emoji are in color, flags too, a text from the right is at the right side of its column (§9.19), and `mix-blend-mode` in SVG has all its ways (§9.21).
A program for 0.21 needs no changes, unless it has a `from_json` that does more than make its value: `json.read` can call it twice for one text.
In 0.22.1, `Family` of `std.font` also has `Emoji`, which a `match` that lists every case needs.

**New in 0.21:** windows show Arabic, Hebrew and Hindi as they should be, can be mirrored, give a program what is typed for the
parts that it draws itself, can have a title bar of the program, and know what fingers want (§9.19). Programs read and write
pictures (§9.21), and packed bytes (§9.22). They can have any number of instances of generic types and functions (§5.7).
A program for 0.20 needs no changes, unless a `match` lists every case of `Event` of `std.window`, which now also has `Touch`,
or it writes a `Piece` of `std.gui` with all its fields instead of calling `piece`: there are two more, `italic` and `struck`.

**New in 0.20:** values with a format, like `"{price:.2}"` (§5.6), and text on several lines and with quotes in it,
`"""..."""` (§2.4). Functions for C can take and give lists, `Option` and `Result` (§9.13). Patterns find text many times
faster, and know kinds of characters, like `\p{Lu}` and `\p{Greek}` (§9.15). A panic that ends only a call of a library
frees what the call used (§9.13). 0.20.1 reads TOML 1.1 (§9.14.1). A program for 0.19 needs no changes, unless a function for C has a name like
`todo_list_item_free`, which now belongs to CM.

**New in 0.19:** for large programs: methods in other files than their type and files that import each other (§1.2, §9.1),
constants made by the running program (§4), builds in parts and `--quick` (§14), folders for headers and functions of one
system (§9.13), and more methods of arrays and text (§9.8, §9.9). A program for 0.18 needs no changes.
Since 0.19.13, C and other languages can call functions of CM by name (§9.13), and `--lib` makes libraries of them (§14).
Since 0.19.14, a program can go on after a panic in such a library (§9.13).

**New in 0.18:** programs with windows, with `std.gui`, `std.window`, `std.font`, `std.dialog` and `std.math` (§9.19), closures that change
variables around them (§9.6), and `cm build --window` (§14).

**New in 0.17:** programs that run beside this one, also in a terminal (§9.12), connections to other computers (§9.17), details
of files, paths and watching folders (§9.18), and tests with `test`, `assert` and `cm test` (§11.3). `assert` is a name
that a program cannot use for a function or variable of its own any more.

**New in 0.16:** parameters that a function can change, with `var` (§9), chained comparisons like `0 <= i < n` (§5.4),
bytes as `UInt8[]` (§9.9, §9.10, §9.12), values that close themselves (§9.16), and `change` on a `Shared` (§9.11).
Programs for 0.15 that use `bytes`, `from_bytes`, `read_bytes` or `write_bytes` need `UInt8[]` in place of `Int[]`.

**New in 0.15:** other names for types with `type` (§4.1), `defer` (§10.6), strings as they are written with `r"..."`
(§2.4), JSON (§9.14) and regular expressions (§9.15).

**New in 0.14:** files inside the program with `embed` (§11.2), `program_path` (§9.12), and a C compiler that comes
with CM and `cm doctor` (§14).

**New in 0.13:** C libraries: `@extern`, `@link`, `@repr(C)`, pointers `*T` and `std.c` (§9.13), and the type
`Float32` (§3).

**New in 0.12:** `map_err` on a `Result<Void, E>` (§9.4).

**New in 0.11:** `exit(...)` fits wherever `panic(...)` does (§11), and a constant, a function and a type of one file cannot
have the same name (§4).

**New in 0.10:** characters by their number, `\u{e9}` (§2.4), `indexed` and `zip` on arrays (§9.8), and `cm run`
keeps the programs it builds (§14).

**New in 0.9:** constants with parts (§4), assignment to several places (§7.1), `Option<Void>` (§9.4), and a
member after `?` (§9.5).

**New in 0.8:** other programs, the environment, files in parts and time (§9.12), and byte literals (§2.4).

**New in 0.7:** threads (§9.11), traits as types, trait inheritance, type parameters on trait methods and
`Self` (§9.2), sized integers and `as` (§3), default and named arguments (§9), and imports of single
names (§1.2).

**New in 0.6:** tuples (§7.1), patterns inside patterns, alternatives, ranges and fields (§10.2),
`if let` and `while let` (§10.4), patterns in `let`, `for` and closure parameters, and
`let ... else` (§10.5), variants with named fields and types that hold themselves (§8), `for` over a
`Map` or a `Set` (§10.1), and the short field form `Point { x, y }` (§6).

**New in 0.5:** closures and function types (§9.6), built-in traits (§9.7), array methods, `Map` and
`Set` (§9.8), string methods (§9.9), files and program arguments (§9.10), `Result<Void, E>` (§9.4),
more `Option` and `Result` methods (§9.4), and method chains over several lines (§2.5).

**New in 0.4:** generic functions, structs, enums and `impl` blocks, with trait bounds (§9.3), the
built-in `Option` and `Result` types (§9.4), the `?` operator (§9.5), and `panic` (§11).

**New in 0.3:** modules, `import` and `pub` (§1.2), private and `pub` fields (§6), methods and
associated functions in `impl` blocks (§9.1), traits with default methods (§9.2), `match` and `if`
as values (§10.3), the method forms `xs.push(v)`, `xs.pop()` and `x.len()` (§11), and a stricter
left-to-right evaluation order (§5.5).

**New in 0.2:** arrays `T[]` (§7), enums (§8), `match` (§10.2), `for x in array` (§10.1),
`push` and `pop` (§11), automatic memory management (§11.1).

## 1. Programs and files

A CM 0.24 program is a main source file with the extension `.cm`, encoded in UTF-8, and the files
it imports (§1.2).

A file contains, in any order:

- Imports (`import`).
- Function declarations (`fn`).
- Struct and enum declarations (`struct`, `enum`), and `impl` blocks for them (§9.1).
- Constant declarations (`const`), and other names for types (`type`, §4.1).
- Executable statements, including `let` and `var` (only in the main file, and only if it has no
  `fn main`).

### 1.1 Entry point

- **Script form.** If the file has executable statements at the top level, they run in order when
  the program starts.
- **Main form.** Otherwise the program starts by calling `fn main()`. `main` takes no parameters
  and returns `Void` or `Int`. `fn main()` and `fn main() -> Void` are equivalent. An `Int`
  result is the process exit code.
- A file with both forms is an error. A file with neither form cannot be built as a program.

```rust
print("Hello, World!")
```

```rust
fn main() -> Int {
    print("Hello, World!")
    return 0
}
```

Functions, types and top-level constants can be used before the point where they are declared.
Top-level `let` and `var` belong to the script and are not visible inside functions.

### 1.2 Modules

Every file is a module (decision [D-019](DECISIONS.md#d-019-modules-are-files--provisional)).

```rust
// file: geometry.cm
pub struct Point {
    x: Float
    y: Float
}

pub fn distance2(a: Point, b: Point) -> Float {
    let dx = a.x - b.x
    let dy = a.y - b.y
    dx * dx + dy * dy
}

fn helper() -> Int { 1 }        // private: only geometry.cm can use it
```

```rust
// file: main.cm
import geometry
import shapes.circle as circle

let p = geometry.Point { x: 3.0, y: 4.0 }
print(geometry.distance2(p, p))
```

- `import a.b.c` loads the file `a/b/c.cm`, relative to the folder of the **main** file. Its module
  name is `a.b.c`. The compiler finds every imported file by itself; only the main file is given
  on the command line. There is no `module` declaration: the path is the name.
- An import binds an **alias**: the last part of the path (`c` above), or the name after `as`.
  Items of the module are reached through the alias: `alias.function(...)`, `alias.Type`,
  `alias.Type { ... }`, `alias.Enum.Variant`, `alias.CONSTANT`, also in types
  (`var p: geometry.Point`) and patterns (`shapes.Shape.Dot(p) => ...`).
- Only items marked **`pub`** can be used from another file: `pub fn`, `pub struct`, `pub enum`,
  `pub const`, `pub trait`, and `pub fn` inside an `impl` block. All variants of a `pub` enum are
  visible; a struct's fields are private unless marked `pub` (§6). Using a private item from
  another file is an error.
- `import a.b.{Point, distance as dist}` takes single items into the file, under their own names or the ones
  given with `as`. They are then used without an alias: `Point { ... }`, `dist(p, q)`. It gives no alias
  for the module; import the module as well to have both. A name taken this way cannot also be declared
  in the file.
- Modules whose path starts with `std` belong to the language: `import std.thread` (§9.11, §9.12). A file of the
  program cannot replace them.
- Two imports in one file cannot use the same alias. A local `let`, `var` or parameter with the
  name of an alias hides the alias.
- A module is loaded once, however many files import it. Files can import each other, also in a circle and also the main
  file: they only declare things, so there is no order to get wrong (decision
  [D-083](DECISIONS.md#d-083-a-program-is-one-set-of-files--provisional)).
- The methods of a type can be in any file of the program (§9.1).
- Imported files only declare things: top-level statements are allowed only in the main file.
- Imports are not transitive: a file sees only the modules it imports itself.

### 1.3 Packages

A package is a folder with code for other programs (decision [D-126](DECISIONS.md#d-126-packages-stay-with-their-authors--provisional)). What a program uses is in the file `cm.toml` in its folder
or in one above:

```toml
[package]                 # only in a package
name = "charts"
version = "1.2.0"
cm = "0.24"               # the oldest CM that it works with; can be left out
license = "MIT"           # can be left out

[packages]
shapes = { git = "https://github.com/ana/shapes", version = "1.1.0" }
colors = { path = "../colors" }
```

- `import charts` loads the file `charts.cm` of the package, which has the name of the package, and `import charts.axes` its `axes.cm`. Everything else is as for other modules.
- The name before the `=` is the one for imports. It can be another one than that of the package.
- In a package, imports start at its own folder, and it sees only the packages that its own `cm.toml` names. Packages can use each other. `import charts` works in its own files too, and in programs that are in folders of it,
  such as its examples.
- A package and a file or folder of the program with the same name are an error.
- `git` is the address of a repository: `https://`, `ssh://`, `git@…:` or `file://`. A version is a tag with a `v` before it, such as `v1.1.0`. `path` is a folder, from that of the `cm.toml`, and only a program or a package that is
  itself in a folder can use it. Each package takes one line. Other keys of `[package]`, and other sections, are left to other tools.
- If several ask for a package, the program gets the highest of the versions that are asked for, and never a newer one. Two versions with another first number are an error.
- CM fetches with `git` what is not on the computer yet. After that it needs no network. Files and folders whose names start with a dot, `cm.lock`, the folders `tests` and `examples` of the package, links and other repositories inside
  are not taken.
- `cm.lock` says which commit each version was, and has the SHA-256 of its files. CM writes it. Code that does not fit it is an error.
- Nothing of a package runs when it is added or built. It can embed (§11.2) only its own files. When the program runs, it can do all that the program can.

The commands are in §14.

## 2. Lexical structure

### 2.1 Comments

```rust
// line comment
/// documentation comment (treated as a comment in 0.24)
/* block comment, not nested */
```

### 2.2 Identifiers

`[A-Za-z_][A-Za-z0-9_]*`. Case-sensitive. `_` alone is reserved.

### 2.3 Keywords

Reserved in 0.24 (some are reserved for future use):

```text
let var const fn return if else match for in while loop break continue
struct class enum trait interface impl type module import pub this self
async await try catch finally throw defer unsafe macro comptime
true false null is as mut
```

### 2.4 Literals

| Kind | Examples |
|---|---|
| Integer | `42`, `1_000_000`, `0xFF`, `0b1010`, `0o755` |
| Byte | `b'a'`, `b'\n'`, `b'\''` |
| Float | `3.14`, `1.0e-9`, `2E10` |
| Boolean | `true`, `false` |
| String | `"text"`, `"Hello, {name}"`, `r"\d{3}"`, `"""say "hi" to them"""` |

A byte literal is an integer: the value of one ASCII character. It is written where bytes are compared, as in
`match text.byte_at(i) { b'0'..=b'9' => ... }`, and takes the integer type of its place like any other
integer literal. Its escapes are `\n`, `\t`, `\r`, `\0`, `\\`, `\'` and `\"`.

A float needs a digit on both sides of `.` (`1.` and `.5` are not floats).

String escapes: `\n`, `\t`, `\r`, `\0`, `\\`, `\"`, `\{`, `\}`, and `\u{e9}` for the character with that
hexadecimal number, of 1 to 6 digits. A `{` starts an interpolated
expression, closed by the matching `}` (§5.6).

In a raw string, `r"..."`, every character is only itself: `\` and `{` too (decision
[D-070](DECISIONS.md#d-070-raw-strings--provisional)). It ends at the next `"`; text that has a `"` needs `r"""`. It is for text
with many `\`, like a path of Windows or a regular expression: `r"C:\new"` is `"C:\\new"`.

**Three quotes** start text that can go over several lines and have `"` in it (decision
[D-103](DECISIONS.md#d-103-three-quotes-for-text-on-several-lines--owner)):

```rust
let page = """
    <h1>{title}</h1>
      <a href="{link}">More</a>
    """
```

is the same as `"<h1>{title}</h1>\n  <a href=\"{link}\">More</a>"`.

- The text starts on the line after the first `"""`, which has nothing after it, and ends before the line that starts with
  `"""`. The line end before that line is not a part of the text. More code can follow the last `"""`.
- The spaces and tabs before the last `"""` are taken away from every line. A line that does not start with them is an
  error, unless it has nothing but spaces: such a line is empty.
- Escapes and `{expr}` work as in other strings, and an expression is on one line. `"""` inside the text needs a `\`: `\"""`.
- A line end is `\n`, also in a file with the line ends of Windows.
- It can be on one line: `"""say "hi""""` is `say "hi"`. With more than three quotes at the end, the last three end it.
- With `r` before it, `\` and `{` are only themselves, as in `r"..."`. Such text cannot have `"""`.

### 2.5 Statement termination

Semicolons are optional, and they have two uses (owner decision, see
[D-009](DECISIONS.md#d-009-statement-terminators--owner-semicolons-provisional-newline-rules)):

- **Optional ending.** A `;` at the end of a statement is allowed but never required.
- **Separator.** `;` puts several statements on one line: `let a = 1; let b = 2; print(a + b)`.

Empty statements (`;;`) are ignored.

A statement ends at `;`, or at a newline under the rules of
[D-009](DECISIONS.md#d-009-statement-terminators--owner-semicolons-provisional-newline-rules): a newline ends a statement when the
line's last token is an identifier, a literal (including `true` and `false`), `)`, `]`, `}`, `return`,
`break`, `continue`, `self`, `?`, or a `>` or `>>` that closes type arguments,
and the newline is not inside `( )` or `[ ]`. After `>` or `>>` as an operator, the expression
continues on the next line.

A line that starts with `.` continues the line before it, so a chain of calls can be written one
call per line:

```rust
let names = users
    .filter(|u| u.age >= 18)
    .map(|u| u.name)
    .join(", ")
```

So does a line that starts with `&&`, `||`, `==`, `!=`, `<=`, `>=`, `*`, `/` or `%`, which no statement starts with
(decision [D-097](DECISIONS.md#d-097-a-line-that-starts-with-an-operator-continues--provisional)):

```rust
let grown = age >= 18
    && name.len() > 0
```

`-`, `+`, `<`, `>` and `|` can start a statement (`-x`, a closure), so a line that starts with one of them is a statement
of its own.

## 3. Types

| Type | Meaning |
|---|---|
| `Int` | Signed 64-bit integer. |
| `Int8`, `Int16`, `Int32` | Signed integers of that many bits. `Int64` is another name of `Int`. |
| `UInt8`, `UInt16`, `UInt32`, `UInt64` | Unsigned integers of that many bits. |
| `Float` | 64-bit IEEE 754 floating point. `Float64` is another name of it. |
| `Float32` | 32-bit floating point, for data that has it and for C libraries. |
| `Bool` | `true` or `false`. |
| `String` | Immutable UTF-8 text. |
| `Void` | No value. Only as a function result, as the value of a `Result` (§9.4), and as the result of a `Task` (§9.11). |
| *StructName* | A user-defined struct (§6); `alias.StructName` for one from another module (§1.2). |
| *EnumName* | A user-defined enum (§8); `alias.EnumName` for one from another module. |
| *TraitName* | A value of any type that implements the trait (§9.2). |
| `T[]` | A growable array of `T` (§7). |
| `(A, B)` | A tuple: two or more values of any types (§7.1). |
| `Name<A, B>` | A generic struct or enum with its type arguments (§9.3). |
| `Option<T>`, `Result<T, E>` | A value that may be missing, and the result of something that can fail (§9.4). |
| `fn(A, B) -> R` | A function value (§9.6). Without `-> R` it returns nothing. |
| `Map<K, V>`, `Set<T>` | Collections looked up by key (§9.8). |
| `*T` | A pointer, for C libraries (§9.13). `*T[]` is an array of pointers. |

A type can be written in parentheses: `(fn(Int) -> Int)[]` is an array of functions, while
`fn(Int) -> Int[]` is a function that returns an array.

There are no implicit conversions. Explicit conversions:

| Call | Accepts | Result |
|---|---|---|
| `Int(x)` | any integer type (panics if out of range), `Float` (truncates toward zero; panics if out of range or NaN), `String` (parses; panics if invalid) | `Int` |
| `UInt8(x)` and the other sized integers | the same as `Int(x)` | that type |
| `Float(x)` | any integer type, `Float`, `Float32`, `String` (parses; panics if invalid) | `Float` |
| `Float32(x)` | the same as `Float(x)`; rounds to the nearest value that it has | `Float32` |
| `String(x)` | any integer type, `Float`, `Bool`, `String`, a `Printable` type (§9.7) | `String` |

`x as UInt8` is another way to write `UInt8(x)`, for the number types and `String`. It checks the range
like the call does. `as` binds tighter than the binary operators: `a + b as Float` is `a + (b as Float)`.

**Sized integers** (decision [D-043](DECISIONS.md#d-043-sized-integers-never-mix-by-themselves--provisional)) work like `Int`, each in its
own range: overflow panics, and `-x` is refused for the unsigned ones.

```rust
let red: UInt8 = 200                    // a literal takes the type its place asks for
let sum = Int(red) + 100                // two integer types do not mix: convert one
let hash = (UInt32(7) ^ 99).wrapping_mul(16777619)
```

- A literal next to a sized integer has its type: `red + 1` is a `UInt8`. One that does not fit is an error.
- `wrapping_add`, `wrapping_sub` and `wrapping_mul`, on every integer type, wrap around instead of panicking.
- They can be keys, constants, patterns and the ends of a range. Both ends have one type.
- An index and the length of an array are `Int`.

**`Float32`** does what `Float` does, and the two do not mix by themselves either. A literal takes the type
that its place asks for: `let half: Float32 = 0.5`, `x * 2.0`. It prints with the fewest digits that give the
same `Float32` back. `Int(x)` and the sized integers take it like `Float`.

## 4. Declarations

```rust
const MAX: Int = 100        // compile-time constant
let name = "CM"             // immutable binding, type inferred
let age: Int = 20           // immutable binding, annotated
var count = 0               // mutable binding
count = count + 1
```

- `let` and `var` require an initializer. If an annotation is given, the initializer must have
  that type.
- A `const` made of literals, other constants, and the operators of §5 is calculated by the compiler. Overflow or division
  by zero in it is a compile error.
- A constant can also be an array, a struct, a tuple or an enum value whose parts are constant
  (decision [D-050](DECISIONS.md#d-050-constants-with-parts-are-made-once--provisional)):
  `const PRICES = [("tea", 2), ("cake", 3)]`. It is there once, when the program starts: one with only literals and such constants in it is
  data in the program and needs no code (decision [D-127](DECISIONS.md#d-127-a-table-of-literals-is-data--provisional)), so also a table
  with thousands of rows builds fast. It cannot be a pattern.
- Any other value is **made by the running program, once, when the constant is first used** (decision
  [D-084](DECISIONS.md#d-084-a-constant-can-be-made-by-the-running-program--provisional)): `const DATE = Regex.new(r"\d+").unwrap()`,
  `const TITLE = "version {VERSION}"`. If several threads need it at the same time, one makes it and the others wait. One that
  nothing uses is never made. It cannot be a pattern. A panic in it is reported where it is made.
- State that belongs to a file is such a constant with a `Shared` (§9.11) in it: `const NEXT = thread.Shared.new(0)`, and then
  `NEXT.update(|n| n + 1)`. The constant is always the same shared value; what is in it changes.
- The order of constants does not matter, also across files. One whose value needs itself is an error, or a panic if that
  is only seen while the program runs. A `const` inside a function cannot use the variables around it.
- `let` and `var` can also take a value apart with a pattern: `let (a, b) = pair` (§10.5).
- Declaring a name twice in the same scope is an error. An inner block may shadow an outer name.
- The constants, functions, types and traits of one file share their names: `const area` and
  `fn area()` cannot both be declared.
- Assigning to a `let`, a `const`, a parameter, or a field of one of them is an error.
- `pub` before a top-level `const` makes it visible to other modules (§1.2). `pub let` and
  `pub var` are not allowed.

### 4.1 Other names for types

`type` gives a type another name (decision [D-068](DECISIONS.md#d-068-type-gives-another-name--provisional)):

```rust
type Id = Int
type Pair<T> = (T, T)
type Handler = fn(Id) -> Result<String, Problem>
pub type Table<V> = Map<String, V>

let id: Id = 2
let ends: Pair<Int> = (id, 5)
var ages: Table<Int> = Table.new()
```

- Both names mean the same type, so an `Id` fits wherever an `Int` does. Error messages show the type itself.
- It can have type parameters, without bounds. It can name a trait too, where a trait can be a type (§9.2).
- Another name for a struct or an enum also works where values are made and taken apart: `Place { x: 1, y: 2 }`,
  `Trouble.Missing(3)`, and for associated functions, `Table.new()`. There it stands for the struct or enum alone: the
  type arguments come from the values, as always.
- It is declared at the top level of a file, can be `pub`, and shares its names with the other items. An `impl` block is
  written for the type itself.
- It cannot refer to itself. Up to 100 of them can stand for each other in a row, and the type of one can have up to 200
  parts.

## 5. Expressions

### 5.1 Precedence

From lowest to highest. All binary operators are left-associative, except comparisons, which do
form chains (§5.4).

| Level | Operators |
|---|---|
| 1 | `\|\|` |
| 2 | `&&` |
| 3 | `==` `!=` `<` `<=` `>` `>=` |
| 4 | `&` `\|` `^` `<<` `>>` |
| 5 | `+` `-` |
| 6 | `*` `/` `%` |
| 7 | `x as T` (§3) |
| 8 | unary `-` `!` `~` |
| 9 | call `f(x)`, method call `x.m()`, field `p.x` or `t.0`, index `a[i]`, `e?` (§9.5) |

### 5.2 Arithmetic

`+ - * / %` take two operands of one integer type, or two `Float`s. `+` also joins two `String`s.
Integer division truncates toward zero; `%` has the sign of the left operand.
Integer overflow, division or remainder by zero panics. `Float` follows IEEE 754 (`1.0 / 0.0` is
infinity). Each step rounds by itself: `a * b + c` is not made one step that rounds once, though many processors have one. So
calculations have the same result to the last digit on every computer. Functions of `std.math` like `sin` and `pow` are those of the
system, whose last digit may be another one.

### 5.3 Bitwise

`& | ^ << >> ~` take integers of one type. `>>` keeps the sign of a signed integer. A shift by a
negative amount, or by as many bits as the type has or more, panics.

### 5.4 Comparison and logic

`==` and `!=` compare two values of the same type `Int`, `Float`, `Bool` or `String` (strings
compare by content), enums without payloads (§8), types of the program with `impl Equal` (§9.7), and
arrays, tuples, `Option`s and `Result`s of any of these. `< <= > >=` compare `Int`, `Float` or `String`
(byte order), types with `impl Ordered`, and tuples of any of these. `&& || !` take
`Bool`; `&&` and `||` short-circuit.

**Chains.** `a < b < c` means `a < b && b < c`, with `b` evaluated once (decision
[D-073](DECISIONS.md#d-073-comparisons-form-chains--owner)). What follows a comparison that is false is not
evaluated. A chain can have any length and goes one way: all its operators are among `<` and `<=`, or among `>` and
`>=`, or all are `==`. Others, like `a < b > c` or `a != b != c`, are errors.

```rust
if 0 <= i < items.len() { print(items[i]) }
```

### 5.5 Evaluation order

Left to right, for operands and arguments (decision
[D-013](DECISIONS.md#d-013-evaluation-order--provisional)). An operand is read before any later
operand runs: in `ys[1] + ys.pop()` the left side is the element before `pop` removes anything,
and in `c.count + c.bump_and_get()` it is the count before the method changes `c`.

One exception: the places that a call can change are found after its other arguments are evaluated. These are the
receiver of a `var self` method (§9.1) and the arguments with `var` (§9). In `xs[i].add(v)`, `v` is evaluated first, then
`xs[i]`.

### 5.6 String interpolation

Inside a string literal, `{expr}` evaluates `expr` and inserts its text. `expr` must have type
`Int`, `Float`, `Bool` or `String`, or a type that is `Printable` (§9.7), or a tuple of these (§7.1).

```rust
let zoom = 1.25
print("Zoom: {zoom}")           // Zoom: 1.25
```

`Float` values are written in the shortest form that reads back as the same value, and always
contain a `.` or exponent (`2.0`, not `2`).

**A format** after the value, `{expr:format}`, says how to write it (decision
[D-102](DECISIONS.md#d-102-formats-are-those-of-rust--owner)):

```rust
let price = 3.14159
print("{price:.2}")          // 3.14
print("{price:8.2}|")        //     3.14|
print("{7:03}")              // 007
print("{255:x} {255:04X}")   // ff 00FF
print("{"ab":6}|{"ab":>6}|") // ab    |    ab|
```

| Format | Means | For |
|---|---|---|
| `.2` | Two digits after the point, rounded | `Float`, `Float32` |
| `8` | At least 8 characters: spaces before a number, and after anything else | Every value that `{...}` takes |
| `<8`, `>8`, `^8` | The same, with the value on the left, on the right or in the middle | Every value that `{...}` takes |
| `03` | At least 3 characters, with zeros after the sign | Numbers |
| `x`, `X` | Hexadecimal, in small or capital letters | Whole numbers |

- They are written in this order: side, `0`, width, digits, `x`. A side and `0` need a width. With `0`, a side changes nothing.
- A width or a number of digits can be an `Int` in braces: `{price:{width}.{digits}}`. The value is evaluated first, then the
  width, then the digits. Both go from 0 to 1,000: another number is an error, and another value is a panic.
- Rounding uses the exact value of the number, and what is exactly in the middle goes to the even digit: `0.25` with one digit is
  `0.2`, and `2.5` with none is `2`. A negative number keeps its sign: `-0.04` with one digit is `-0.0`.
- A width counts characters, as `char_count()` does (§9.9), and never cuts.
- A negative number in hexadecimal shows the bits of its type: `-1` as an `Int8` is `ff`.
- `NaN` and `inf` are written as without a format, and get spaces where a number gets zeros.
- A format that does not fit the type is an error, also in a generic function: `{x:.2}` where `x: T` is.
- The format starts at the last `:` that is not in brackets or in a string.

### 5.7 Limits of nesting

Code can be nested 100 levels deep, counted from the start of a declaration or of a statement outside functions:

- one level for an expression in brackets or in a string, an operator before a value such as `-`, a type or a
  pattern inside another, and each `[]` of an array type;
- two for a block, a `match`, and an `else if` with a `let` in it or before it;
- three for the body of a `for`.

One expression can have about 250 operators, calls, fields and indexes one after another, as in `a + b + c`. Code
beyond these limits is an error (decision [D-065](DECISIONS.md#d-065-nesting-has-a-limit--provisional)). Long lists
of statements, values, arms or `else if` have no limit.

The types that a generic type or function is used with can have 32 levels; `Int[][]` has two. A program can have as many instances of generic
types and functions as it needs. But more than 2,000 for types with over 6 levels are an error, because then one makes others without end.

## 6. Structs

```rust
struct Point {
    x: Float
    y: Float
}

var p = Point { x: 1.0, y: 2.0 }
p.x = 3.0
print(p.x)
```

- Fields are separated by newlines or commas.
- A struct literal names every field exactly once, in any order. `Point { x, y }` is short for
  `Point { x: x, y: y }`. It may leave out fields that have a default value.
- **Default values** (decision [D-088](DECISIONS.md#d-088-fields-can-have-default-values--provisional)):

  ```rust
  struct Config {
      name: String
      tabs: Int = 4
      rules: String[] = []
  }

  let c = Config { name: "main" }       // tabs is 4, and there are no rules
  ```

  A default is made again for each literal that needs it, after the values that are given, in the order of the struct. It can
  use what the struct's file can use, but not the other fields. If all fields have one, `Config {}` is enough. In a
  generic struct, the type arguments come from the fields that are given or from the expected type.
- Structs are values: assignment and argument passing copy them.
- A struct may not contain itself through structs and tuples only, since such a value could never
  end. It may through an enum or an array: `struct Node { value: Int, next: Option<Node> }` (§8).
- Struct literals are not allowed directly in an `if`, `while` or `for` header; wrap them in
  parentheses.
- Structs can be compared with `==` when the program asks for it: `impl Equal for Point {}` (§9.7).
- **Field visibility** (decision [D-021](DECISIONS.md#d-021-visibility-is-pub-or-private-to-the-file--provisional)):
  a field is private to the struct's module unless declared `pub name: Type`. Another module
  cannot read or assign a private field, and cannot write a struct literal for a struct with any
  private field: it must use a function of the type (`Account.new(...)`). Inside the struct's
  own module every field is visible.

  ```rust
  pub struct Account {
      pub owner: String
      balance: Int                 // only this file can see it
  }
  ```
- Methods are added to a struct with an `impl` block (§9.1), not inside the struct.

## 7. Arrays

`T[]` is a growable array of `T`. Arrays are **values**, like every other CM 0.24 type (decision
[D-014](DECISIONS.md#d-014-arrays-are-values--provisional)).

```rust
var nums = [3, 1, 4]            // Int[]
let names: String[] = []        // an empty array needs its type from context
push(nums, 1)                   // append; also written nums.push(1)
nums[0] = 10                    // replace an element
print(nums[1])                  // read an element
print(len(nums))                // number of elements
let last = pop(nums)            // remove and return the last element

var grid: Int[][] = []          // arrays can hold any type, including arrays and structs
```

- An array literal's elements must all have the first element's type. An empty literal `[]`
  takes its type from an annotation, a parameter, a field, a `return` or `push`.
- `[value; count]` is an array of `count` elements that are all `value` (decision
  [D-132](DECISIONS.md#d-132-value-count-fills-an-array--provisional)): `var seen: Bool[] = [false; 256]`. The value is made once, and then the
  count, which is an `Int`. Changing one element does not change the others: `[[0; 3]; 2]` is two rows of their own. A negative count panics. As a constant, such
  an array is made when it is first used (§4).
- Indexes are `Int`, counted from 0. An index outside `0..len` panics.
- `push`, `pop`, element assignment and field assignment inside arrays need a `var` (or a part of
  one).
- **Value semantics:** storing an array somewhere new — a `let`/`var`, an assignment, a struct
  field, an array element, an enum value, a `return` — copies it when it was read from existing
  storage. Changing the copy never changes the original:

  ```rust
  var a = [1, 2, 3]
  var b = a
  b[0] = 100
  print(a[0])                   // 1
  ```

  Copies are cheap: an array is shared until one of its copies changes, and only then is it
  duplicated (copy-on-write). Arguments are passed without copying.
- A struct or enum may contain arrays of its own type (`struct Node { children: Node[] }`).
- `==` compares two arrays element by element, when their elements can be compared.
- Arrays have many more methods (`map`, `filter`, `sort`, `slice`...): see §9.8.

## 7.1 Tuples

A tuple groups two or more values of any types, without declaring a struct (decision
[D-034](DECISIONS.md#d-034-tuples-are-structs-without-names--provisional)).

```rust
fn min_max(a: Int, b: Int) -> (Int, Int) {
    if a < b { (a, b) } else { (b, a) }
}

let r = min_max(7, 3)
print(r.0)                      // 3
let (low, high) = r             // takes it apart (§10.5)

var entry = ("clicks", 0)
entry.1 += 1
print(entry)                    // (clicks, 1)
```

- The type is written `(Int, String)` and the value `(1, "one")`. There is no tuple of one value or
  of none: `(x)` is `x` in parentheses.
- `.0`, `.1`... read the values, counted from 0. They can be assigned when the tuple is in a `var`.
- `(a, b) = (b, a)` assigns to several places at once (decision
  [D-051](DECISIONS.md#d-051-a-b--b-a--provisional)). The whole value is made first; then the places are
  assigned from left to right. A place is a variable, a field or an element, `_` for a value that is
  not needed, or another group in parentheses. Only `=` can do this, not `+=`.
- Tuples are values, like structs.
- A tuple does what all its values do (§9.7): `==` compares them in order, `<` is decided by the first
  that differs, and a tuple of keys is a key (`Map<(Int, Int), String>`). `print`, `String(t)` and
  `"{t}"` write `(a, b)`.
- A tuple cannot have methods or fields with names; declare a struct for that.

## 8. Enums

An enum is a value that is one of several variants. A variant may carry values.

```rust
enum Shape {
    Circle(Float)
    Rect { w: Float, h: Float }
    Empty
}

enum Color { Red, Green, Blue }

let s = Shape.Rect { w: 3.0, h: 4.0 }
let r = Shape.Circle(1.0)
let c = Color.Green
```

- Variants are separated by newlines or commas.
- A value is written `Enum.Variant`, or `Enum.Variant(values)` when the variant carries values.
- The values of a variant can have **names**: `Rect { w: Float, h: Float }`. Such a variant is written
  `Enum.Variant { field: value }`, with every field once, in any order. Its fields are read with a
  pattern (§10.2).
- Enums are inspected with `match` (§10.2) or `if let` (§10.4).
- `==` and `!=` compare enums whose variants carry no values (`c == Color.Green`). Enums with
  payloads need `impl Equal` (§9.7), or `match`.
- An enum may hold values of its own type, directly or through other types (decision
  [D-037](DECISIONS.md#d-037-recursive-types-need-no-box--provisional)). No marker is needed; the compiler
  keeps such values in memory of their own:

  ```rust
  enum Expr {
      Num(Int)
      Add(Expr, Expr)
      Neg { of: Expr }
  }

  struct Node { value: Int, next: Option<Node> }
  ```

  They are values like any other: a copy never sees a change made to the original. Copying one is
  cheap, since copies share the parts.

## 9. Functions

```rust
fn add(a: Int, b: Int) -> Int {
    return a + b
}

fn square(x: Int) -> Int => x * x

fn greet(name: String) {
    print("Hello, {name}")
}
```

- Parameters need type annotations and are immutable. A parameter can be a pattern that always matches
  (§10.5): `fn length((x, y): (Float, Float)) -> Float`.
- **`var` parameters.** A function can change what a parameter declared with `var` is given (decision
  [D-074](DECISIONS.md#d-074-var-parameters-change-the-callers-value--provisional)). The call says so too:

  ```rust
  fn damage(var player: Player, amount: Int) {
      player.health -= amount
  }

  var hero = Player { name: "Ana", health: 10 }
  damage(var hero, 3)                      // hero.health is 7
  ```

  - The argument must be a place that can change, as for a `var self` method: a `var`, a field or an element of one, what a
    pointer leads to, or another `var` parameter. Its type must be exactly the type of the parameter.
  - Two places that one call can change, with the receiver of a `var self` method among them, must be apart:
    `swap(var p.x, var p.y)` is allowed, and `swap(var p, var p.x)` is an error. Two elements of one array count as the
    same place; `xs.swap(i, j)` exchanges them.
  - An argument without `var` is a copy, also of the same variable: in `merge(var xs, xs)`, the second does not change.
  - It cannot have a default value or be a pattern, and a C function cannot have one (§9.13).
  - Methods, trait methods, generic functions and closures (§9.6) can have them.
- **Default values.** `times: Int = 1` gives the parameter a value for calls that leave it out. Every parameter that a call
  leaves out must have one.
- **Named arguments.** `greet("Ana", times: 2)` names an argument, which lets a call skip the ones before it.
  Named arguments come after the others, in the order in which the function declares them (decision
  [D-044](DECISIONS.md#d-044-arguments-can-have-defaults-and-names--provisional)).
- A default value is made again for each call that needs it, after the given arguments before it. It can
  use what the function's file can use, but not the other parameters.
- Functions, methods and associated functions can have both. The methods of traits have names but no
  defaults; closures and function values have neither.
- Without `-> Type` a function returns `Void`; writing `-> Void` explicitly means the same.
- A function with a result type must return a value on every path. In a block body, a final
  expression statement is the result (`fn f() -> Int { 42 }`).
- Functions are declared at the top level only. Recursion is allowed.
- Names of built-in functions (§11) cannot be reused for user functions.

## 9.1 Methods

Methods and associated functions are declared in an `impl` block for a struct or enum (decision
[D-020](DECISIONS.md#d-020-methods-live-in-impl-blocks--provisional)).

```rust
struct Counter {
    name: String
    count: Int
}

impl Counter {
    fn new(name: String) -> Counter {       // associated function: no `self`
        Counter { name: name, count: 0 }
    }

    fn describe(self) -> String {          // method: reads `self`
        "{self.name} = {self.count}"
    }

    fn bump(var self) {                    // method: may change `self`
        self.count += 1
    }
}

var c = Counter.new("clicks")
c.bump()
print(c.describe())                        // clicks = 1
```

- An `impl` block names a struct or enum of the program, in the same file or in another: `impl shapes.Circle`, or
  `impl Circle` after `import shapes.{Circle}`. A type may have several `impl` blocks, in several files, including trait
  implementations (§9.2) and generic ones (§9.3). What is not `pub` in its own file cannot be used in the others. A type
  of `std` cannot be given methods.
- A method exists in the whole program once a file that declares it is part of the program, whoever imports that file. Two methods
  of one type cannot have the same name.
- A **method** has `self` or `var self` as its first parameter, with no type: `self` has the type of
  the `impl` block. It is called as `value.method(args)`.
  - `self` is immutable, like a parameter.
  - `var self` lets the method change the value it was called on. The call needs a value that can
    change: a `var`, or a field or element path rooted in one (`counters[1].bump()`), or `self` in
    another `var self` method. The change is visible to the caller after the call.
- An **associated function** has no `self`. It is called on the type: `Counter.new("x")`, or
  `alias.Type.function()` for a type from another module.
- On an enum, `Enum.Name(...)` means the variant when the enum has a variant called `Name`; a method
  or associated function cannot have the name of a variant.
- Methods follow value semantics: calling a `var self` method on a copy never changes the original.
- A method is visible to other modules only when it is marked `pub` and its type is `pub`.
- `self` outside a method is an error.

## 9.2 Traits

A trait names a set of methods that several types can provide (decision
[D-023](DECISIONS.md#d-023-traits-with-default-methods--provisional)).

```rust
trait Shape {
    fn area(self) -> Float                 // required: every implementation gives it
    fn name(self) -> String

    fn summary(self) -> String {           // default: used unless an implementation overrides it
        "{self.name()} with area {self.area()}"
    }
}

struct Square { side: Float }

impl Shape for Square {
    fn area(self) -> Float { self.side * self.side }
    fn name(self) -> String { "square" }
}

print(Square { side: 2.0 }.summary())      // square with area 4.0
```

- A method with a body is a **default**.
- A function of a trait without `self` is called on the type (decision
  [D-089](DECISIONS.md#d-089-traits-can-have-functions-without-self--provisional)): `trait Blank { fn blank() -> Self }` gives
  `Point.blank()`, and `T.blank()` in code with `T: Blank`. A value whose type is the trait does not have it.
- `impl Trait for Type` must give every required method, with exactly the trait's parameter and
  result types and the same `self` / `var self`. It may override defaults. It may not add methods
  the trait does not declare; those go in a plain `impl Type` block.
- The trait may come from another module (`impl shapes.Shape for Square`).
- The file that declares a trait can implement it for any type, also for the built-in ones: `impl<T: Show> Show for T[]`,
  `impl<T: Show> Show for Option<T>`, and the same for `Result`, `Map`, `Set` and the types of `std`. An `impl` for arrays
  is for all of them, and `impl<A: Show, B: Show> Show for (A, B)` is for all tuples of two values. Other files cannot do this for the built-in types.
- `Int`, `Float`, `Bool` and `String` can implement the program's traits too, once each and in any file:
  `impl Show for Int { ... }`. They cannot get methods outside a trait.
- A default method may only use the trait's own methods on `self`; it cannot read fields,
  because it is written for every type that implements the trait.
- A type has one namespace for methods: two traits (or a trait and a plain `impl`) cannot give a
  type two methods with the same name.
- Methods of a `pub` trait's implementations are visible wherever the type is.
- Trait methods are called like any method: `value.method()`. Traits are also used as
  bounds on generic code (§9.3).
- `Self` in a trait is the type that implements it: `fn same(self, other: Self) -> Bool`. In an `impl` block it is
  the block's type.
- A method can have type parameters: `fn fold<R>(self, start: R) -> R`. An implementation has as many, with
  the same bounds; their names may differ.
- `trait Pet: Named + Equal` asks for other traits: a type with `impl Pet` must have them too, and code that
  knows a `Pet` can use their methods.

**A trait as a type** (decision [D-041](DECISIONS.md#d-041-a-trait-is-also-a-type--provisional)). Where a type is written, `Shape` means a value of any type
that implements `Shape`:

```rust
let shapes: Shape[] = [Square { side: 2.0 }, Circle { radius: 1.0 }]
for s in shapes { print(s.summary()) }     // each value runs its own method
```

- A value becomes a `Shape` where one is expected: in an annotation, an argument, a result, a field or an
  array. A `Square[]` does not become a `Shape[]`; use `map`.
- It is a value like any other. A copy is independent, also after a `var self` method changes it.
- Only the trait's methods can be called, and those of the traits it asks for. Methods with type parameters,
  or with `Self` besides `self`, need to know the type, so they cannot be called on a `Shape`.
- A `Shape` can be given to generic code with the bound `T: Shape`, unless the trait has methods of that kind.
- There is no way back from a `Shape` to the type it was made from. Use an enum when the types are known.
- Of the built-in traits, only `Printable` can be a type.

## 9.3 Generics

Functions, structs, enums and `impl` blocks can have type parameters (decision
[D-025](DECISIONS.md#d-025-generics-are-compiled-per-type--provisional)).

```rust
trait Show { fn show(self) -> String }

struct Pair<A, B> { first: A, second: B }

impl<A, B> Pair<A, B> {
    fn new(a: A, b: B) -> Pair<A, B> { Pair { first: a, second: b } }
    fn swap(self) -> Pair<B, A> { Pair { first: self.second, second: self.first } }
}

fn largest<T: Show>(items: T[]) -> String {     // T must implement Show
    var best = ""
    for x in items {
        if x.show().len() > best.len() { best = x.show() }
    }
    best
}

let p = Pair.new(1, "one")                      // Pair<Int, String>
print(p.swap().first)                           // one
```

- Type parameters follow the name: `fn f<T>`, `struct S<T>`, `enum E<T, U>`. An `impl` block for a
  generic type declares them itself and passes them all, in order: `impl<T> S<T>`. It is always
  for every type argument; `impl S<Int>` is an error. A method may add parameters of its own.
- In a type, a generic name needs its arguments: `S<Int>`, `S<S<String>>`, `S<Int>[]`.
- **Type arguments are inferred, never written, in expressions.** They come from the arguments or
  field values, then from the type the context expects (an annotation, a parameter, a result):

  ```rust
  let a = Pair { first: 1, second: 2.5 }        // Pair<Int, Float>
  let none: Option<Int> = None                  // from the annotation
  ```

  If a parameter cannot be inferred, it is an error; add an annotation.
- **Bounds.** `T: Trait` requires the type argument to implement `Trait`; `T: A + B` requires
  both. Bounds are allowed on functions, methods and `impl` blocks, not on structs or enums.
- A generic body is checked once, for every `T`. On a value of type `T` it can only use the
  methods of `T`'s bounds; it can also store it, pass it, return it and put it in arrays. `==`, `<`
  and `print` work on a `T` only with the built-in traits of §9.7 as bounds.
- A generic type implements a trait for all its type arguments, or for those that have the traits its `impl`
  asks for (decision [D-038](DECISIONS.md#d-038-generic-types-implement-traits-under-conditions--provisional)):

  ```rust
  impl<T: Show> Show for Box<T> {               // Box<Int> is Show when Int is
      fn show(self) -> String { "box of {self.value.show()}" }
  }
  impl<T: Equal> Equal for Box<T> {}            // the built-in traits work the same way
  ```

- Arrays, tuples, `Option`, `Result`, `Map` and `Set` have the built-in traits (§9.7), and those whose own file
  implements them (§9.2).
- A generic definition that keeps making new types (`f<T>` calling `f<T[]>`) is an error.

## 9.4 `Option` and `Result`

Two generic enums are built in, in a **prelude** that every file sees without an import (decision
[D-026](DECISIONS.md#d-026-option-and-result-are-a-prelude-written-in-cm--provisional)):

```rust
enum Option<T> { Some(T), None }                // a value that may be missing
enum Result<T, E> { Ok(T), Err(E) }             // a value, or an error
```

```rust
fn find(names: String[], name: String) -> Option<Int> {
    for i in 0..names.len() {
        if names[i] == name { return Some(i) }
    }
    None
}

match find(["ana", "rui"], "rui") {
    Some(i) => print("found at {i}")
    None => print("not found")
}
```

- `Some(x)`, `None`, `Ok(x)` and `Err(e)` are written without the enum name; `Option.Some(x)` also
  works. A function or variable of the program with one of these names hides the short form.
- `Option` and `Result` cannot be redefined in the main file, and methods cannot be added to them.

| `Option<T>` method | Meaning |
|---|---|
| `is_some()`, `is_none()` | Whether there is a value. |
| `unwrap()` | The value; panics if there is none. |
| `expect(message)` | The value; panics with `message` if there is none. |
| `unwrap_or(default)` | The value, or `default`. |
| `unwrap_or_else(f)` | The value, or `f()`, which runs only if needed. |
| `or(other)` | This `Option` if it has a value, or else `other`: `short.or(long)`. |
| `map(f)` | `Some(f(value))`, or `None`. |
| `and_then(f)` | `f(value)`, which gives an `Option`, or `None`. |
| `ok_or(error)` | `Ok(value)`, or `Err(error)` if there is none. |

| `Result<T, E>` method | Meaning |
|---|---|
| `is_ok()`, `is_err()` | Whether it is a value or an error. |
| `unwrap()`, `expect(message)` | The value; panics if it is an error. |
| `unwrap_err()` | The error; panics if it is a value. |
| `unwrap_or(default)` | The value, or `default`. |
| `unwrap_or_else(f)` | The value, or `f(error)`. |
| `map(f)`, `map_err(f)` | The same result with its value, or its error, changed by `f`. |
| `and_then(f)` | `f(value)`, which gives a `Result`, or the error. |
| `ok()`, `err()` | The value, or the error, as an `Option`. |

`unwrap_or`, `or` and `ok_or` always evaluate their argument. A panic in a method of the prelude reports the
place where the method was called.

**`Result<Void, E>`** is the result of something that can fail but gives no value (decision
[D-031](DECISIONS.md#d-031-resultvoid-e-for-actions-that-can-fail--provisional)):

```rust
fn save(path: String, text: String) -> Result<Void, String> {
    if text.is_empty() { return Err("nothing to save") }
    write_file(path, text)?             // `?` gives no value, so it stands alone
    Ok()                                // success, without a value
}

match save("notes.txt", "hello") {
    Ok(_) => print("saved")
    Err(e) => print(e)
}
```

Its value cannot be used: `unwrap()` and `expect(message)` only check for an error, and the methods
that take or give the value (`map`, `and_then`, `unwrap_or`, `unwrap_or_else`, `ok`) are errors. `map_err` only changes the error.

**`Option<Void>`** is the same without an error: `Some()` for success and `None` for a stop. It is useful
where the failure was already reported, so that only `?` is needed to pass it on. Of its methods it has
`is_some`, `is_none`, `unwrap` and `expect`.

`Void` is not allowed as any other type argument, except in the `Task<Void>` of a thread (§9.11).

## 9.5 The `?` operator

`e?` takes the value out of an `Option` or a `Result`, or leaves the function early (decision
[D-027](DECISIONS.md#d-027--is-an-early-return--provisional)):

```rust
fn divide(a: Int, b: Int) -> Result<Int, String> {
    if b == 0 { return Err("division by zero") }
    Ok(a / b)
}

fn average(total: Int, count: Int) -> Result<String, String> {
    let n = divide(total, count)?               // on Err(e), returns Err(e)
    Ok("average {n}")
}
```

- In a function that returns `Option<...>`, `e` must be an `Option`: `None` returns `None`.
- In a function that returns `Result<..., E>`, `e` must be a `Result` with the same error type `E`:
  `Err(x)` returns `Err(x)`. There is no automatic conversion between error types, or between
  `Option` and `Result`; use `ok_or` and `ok`.
- What follows applies to the value: `user()?.name`, `rows()?[0]`.
- In a closure, `?` leaves the closure, which must have a written result type (§9.6).
- Anywhere else, including the top level of a script, `?` is an error.

## 9.6 Closures and function values

A function is a value: it can be stored, passed and returned (decision
[D-028](DECISIONS.md#d-028-closures-copy-what-they-capture--provisional)).

```rust
fn apply(f: fn(Int) -> Int, x: Int) -> Int { f(x) }
fn double(x: Int) -> Int { x * 2 }

print(apply(double, 21))                // a named function
print(apply(|x| x + 1, 41))             // a closure

fn make_adder(n: Int) -> fn(Int) -> Int {
    |x| x + n                           // captures `n`
}
print(make_adder(10)(5))                // 15
```

- **Closure syntax.** `|a, b| expression`, or `|a, b| { ... }` with a block, whose value is its last
  line. `|| expression` has no parameters. Types may be written: `|a: Int| -> String { ... }`; a
  written result type needs a block.
- **Types.** A parameter without a type takes it from the function type expected there. If there is
  none (`let f = |x| x + 1`), writing the type is required. The result type comes from the body.
- **Changing variables.** A closure can change the variables around it if all that happens to the closure is that it
  is called while they exist: it is given directly to a function that only calls it, or it has a name from `let` and is
  only called or given to such functions. The change is seen outside at once, and the closure sees the changes of
  others (decision [D-079](DECISIONS.md#d-079-closures-change-variables-when-nothing-keeps-them--provisional)).

  ```rust
  var total = 0
  [1, 2, 3].for_each(|n| total += n)
  let add = |n: Int| total += n
  add(10)
  print(total)                          // 16
  ```

  A function **keeps** what it is given if it does anything else with it: stores or returns it, puts it into an array,
  or gives it to a function that keeps it. A method of a trait, a function value and a C function are taken to keep
  it, since another one may be behind them. So are threads. A closure that may be kept has its own copy of what it
  uses, and changing that is an error:

  ```rust
  thread.spawn(|| total += 1)           // error: `spawn` may keep the function that it gets
  ```

- **Two ways to one variable.** A call that gets a place with `var`, or has a `var self`, cannot also get a closure
  that changes the same place, or a part of it.
- **Captures are copies** otherwise: a closure copies the variables it uses at the moment it is made, and later
  changes to a variable that no closure changes do not reach it:

  ```rust
  var base = 100
  let f = |x: Int| x + base
  base = 0
  print(f(1))                           // 101
  ```

- `return` leaves the closure, not the function around it.
- A parameter can be a pattern that always matches: `|(name, age)| age > 18` (§10.5).
- A closure that must return nothing may be a call (`|x| print(x)`), an assignment (`|x| total += x`), or a block.
- **`var` parameters.** `fn(var Player, Int)` is the type of a function that can change its first argument, and
  `|var p, n| p.health -= n` is a closure of it.
- **Named functions as values:** `name`, `module.name`, `Type.function` and `Type.method`. A method's
  first parameter is its `self`, with `var` for a `var self` method. Generic functions and built-in functions cannot
  be used as values; wrap them in a closure (`|x| print(x)`).
- **Calls.** Any expression of a function type can be called: `handlers[0](x)`, `make_adder(1)(2)`. A
  struct field that holds a function is called as `button.on_click(x)`, unless the type has a method
  with that name.
- A closure cannot call itself by name. Use a function.
- Function values cannot be compared or printed.

## 9.7 Built-in traits

Five traits describe what the language itself can do with a value (decision
[D-029](DECISIONS.md#d-029-built-in-traits-cover-the-operators--provisional)). They are used as bounds,
and a program gives the first four to its own types with `impl`.

| Trait | Allows | Types |
|---|---|---|
| `Equal` | `==`, `!=` | the number types, `Bool`, `String`, enums without payloads |
| `Ordered` | `<`, `<=`, `>`, `>=`, and `Equal` | the number types, `String` |
| `Key` | Being a key of a `Map` or a member of a `Set`, and `Equal` | the integer types, `Bool`, `String`, enums without payloads |
| `Printable` | `print`, `"{x}"`, `String(x)` | the number types, `Bool`, `String` |
| `Native` | Being given to a C library (§9.13) | numbers, `Bool`, pointers, structs with `@repr(C)` |

```rust
fn largest<T: Ordered>(a: T, b: T) -> T { if a > b { a } else { b } }
```

`Float` and `Float32` are not `Key`, because NaN is not equal to itself. Arrays, `Option` and `Result` are `Equal` or
`Key` when what they hold is. A tuple has each of the first four traits that all its values have.

**For the program's own types**, `impl Equal`, `impl Ordered` and `impl Key` have an empty block, and the
compiler does the rest:

```rust
struct Point { x: Int, y: Int }
impl Key for Point {}                   // also gives `==`
impl Ordered for Point {}
impl Printable for Point {
    fn to_string(self) -> String { "({self.x}, {self.y})" }
}

let a = Point { x: 1, y: 2 }
print(a)                                // (1, 2)
print(a == Point { x: 1, y: 2 })        // true
print(a < Point { x: 1, y: 3 })         // true: `x` is equal, so `y` decides
var names: Map<Point, String> = Map.new()
```

- `==` compares every field. `<` compares the fields in the order they are declared: the first one
  that differs decides.
- For an enum, `==` compares the variant and its values. `<` puts the variant declared first before the
  others, and compares the values of equal variants.
- Every field, or value of a variant, must have the trait too; otherwise the `impl` is an error.
- `Ordered` and `Key` include `Equal`.
- `Printable` needs one method, `to_string(self) -> String`, used by `print`, `"{x}"`, `String(x)` and `join`.
- As with any trait, the `impl` is in the file of the type, and the type cannot be generic.

## 9.8 Collections

Array methods. `f`, `test` and `before` are functions (§9.6).

| Method | Meaning |
|---|---|
| `is_empty()` | Whether there are no elements. |
| `first()`, `last()`, `get(i)` | The element as an `Option`; `None` if there is none. |
| `map(f)` | A new array with `f(x)` for each element. |
| `filter(test)` | A new array with the elements for which `test(x)` is `true`. |
| `filter_map(f)` | What `f(x)` gives for each element, without the `None`s: `["1", "x"].filter_map(|s| s.to_int())` is `[1]`. |
| `flat_map(f)` | The elements of all the arrays that `f(x)` gives, one after the other. |
| `take_while(test)` | The elements before the first one for which `test(x)` is `false`. |
| `fold(initial, f)` | Combines all elements: `f(f(initial, x0), x1)`... |
| `for_each(f)` | Calls `f(x)` for each element. |
| `any(test)`, `all(test)` | Whether some, or every, element passes. Stops as soon as it is known. |
| `find(test)`, `position(test)` | The first element that passes, or its index, as an `Option`. |
| `slice(start, end)` | A new array with the elements from `start` up to, not including, `end`. Panics if out of range. |
| `chunks(size)` | Pieces of `size` elements, one after the other. The last one can be shorter: `[1, 2, 3].chunks(2)` is `[[1, 2], [3]]`. Panics if `size` is less than 1. |
| `reversed()` | A new array in the opposite order. |
| `indexed()` | Each element with its index, as tuples: `for (i, x) in items.indexed() { ... }`. |
| `zip(other)` | The elements of two arrays in pairs, up to the end of the shorter one. |
| `contains(x)`, `index_of(x)` | Needs `T: Equal`. |
| `min()`, `max()` | The smallest or largest element, as an `Option`. Needs `T: Ordered`. |
| `join(separator)` | The elements as one `String`. Needs `T: Printable`. |

These change the array, so they need a `var`:

| Method | Meaning |
|---|---|
| `extend(other)` | Appends every element of `other`. |
| `insert(i, x)` | Puts `x` at index `i`, moving the rest. `i` may be `len()`. |
| `remove(i)` | Removes the element at `i` and returns it. |
| `swap(i, j)`, `clear()` | Exchanges two elements; removes all. |
| `retain(test)` | Keeps only the elements for which `test(x)` is `true`. |
| `truncate(n)` | Keeps only the first `n` elements, if there are more. |
| `dedup()` | Keeps only the first of elements that are equal and next to each other. Needs `T: Equal`. |
| `sort()` | Smallest first. Needs `T: Ordered`. |
| `sort_by(before)` | `before(a, b)` is whether `a` must come before `b`: `users.sort_by(|a, b| a.age < b.age)`. |
| `sort_by_key(f)` | Smallest `f(x)` first: `users.sort_by_key(|u| u.name)`. `f` is called once for each element. |

Sorting is stable: equal elements keep their order.

**`Map<K, V>`** holds one value for each key. `K` must be a `Key` (§9.7). Keys keep the order in which
they were first inserted (decision [D-030](DECISIONS.md#d-030-map-and-set-keep-insertion-order--provisional)).

```rust
var count: Map<String, Int> = Map.new()
for word in "a b a".split(" ") {
    count.update(word, 0, |n| n + 1)
}
for word in count.keys() {
    print("{word}: {count.get_or(word, 0)}")      // a: 2, then b: 1
}
```

| Method | Meaning |
|---|---|
| `Map.new()` | An empty map. Its type comes from the context. |
| `Map.from(entries: (K, V)[])` | A map with these keys and values. The last value counts if a key is there twice. |
| `len()`, `is_empty()`, `contains(key)` | |
| `get(key)` | The value, as an `Option`. |
| `get_or(key, default)` | The value, or `default`. |
| `insert(key, value)` | Adds the value, or replaces the one the key had. |
| `update(key, initial, f)` | Replaces the value with `f(value)`; a missing key gets `f(initial)`. |
| `remove(key)` | Removes the key and returns its value, as an `Option`. |
| `clear()` | Removes everything. |
| `keys()`, `values()` | Arrays, in insertion order. |
| `entries()` | The keys with their values, as an array of tuples `(K, V)`. |
| `for_each(f)` | Calls `f(key, value)` for each entry. |

**`Set<T>`** holds each value once: `Set.new()`, `Set.from(array)`, `len()`, `is_empty()`,
`contains(x)`, `insert(x)` and `remove(x)` (both return whether the set changed), `clear()`, and
`items()` (an array, in insertion order).

Maps and sets are values, like arrays: a copy is independent. To loop over one, write
`for (key, value) in map` or `for item in set` (§10.1).

## 9.9 String methods

Positions and lengths are in bytes (decision
[D-032](DECISIONS.md#d-032-string-positions-are-bytes--provisional)); the methods with `char` in the name count characters, which are Unicode code points (decision
[D-094](DECISIONS.md#d-094-text-knows-the-letters-of-all-alphabets--provisional)). No method changes the string.

| Method | Meaning |
|---|---|
| `len()`, `is_empty()` | Length in bytes. |
| `contains(s)`, `starts_with(s)`, `ends_with(s)` | |
| `find(s)`, `find_last(s)` | The position of the first or the last `s`, as an `Option`. |
| `slice(start, end)` | The text between two positions. Panics if out of range, or if it would cut a character in two. |
| `byte_at(i)` | The byte at `i`, as an `Int` from 0 to 255. |
| `chars()` | The characters (Unicode code points), as a `String[]`: `for c in text.chars()`. |
| `char_count()` | How many characters. `"Olá".len()` is 4, `"Olá".char_count()` is 3. |
| `char_at(i)`, `slice_chars(start, end)` | A character, or the text between two places, counted in characters. They take as long as the text before them. Panic if out of range. |
| `code()`, `codes()` | The number (code point) of the first character, or of each as an `Int[]`. `String.from_code(n)` is the opposite. |
| `is_letter()`, `is_digit()`, `is_whitespace()`, `is_upper()`, `is_lower()` | Whether every character is one, in any script: `"Ελλάδα".is_letter()`, `"٣".is_digit()`. False for empty text. `is_digit` takes all the numbers of Unicode, like `char::is_numeric` of Rust. |
| `bytes()` | A copy of the bytes, as a `UInt8[]`, which uses one byte of memory for each. `String.from_bytes(bytes)` is the opposite: an `Option`, `None` if they are not UTF-8. |
| `trim()`, `trim_start()`, `trim_end()` | Without the white space around it: spaces, tabs, line ends and the spaces of Unicode. |
| `trim(s)`, `trim_start(s)`, `trim_end(s)` | Without every `s` around it: `"//a//".trim("/")` is `"a"`. |
| `split(separator)` | The parts between separators. An empty separator splits into characters. |
| `split_once(separator)` | What is before and after the first separator, as an `Option` of a tuple. |
| `words()` | The parts between white space, however much is between them. |
| `lines()` | The lines, without their `\n` or `\r\n`. A final line end does not add an empty line. |
| `replace(from, to)` | Replaces every `from`. An empty `from` replaces nothing. |
| `repeat(n)` | The text `n` times. |
| `strip_prefix(s)`, `strip_suffix(s)` | The rest of the text, or `None` if it does not start or end with `s`. |
| `to_upper()`, `to_lower()` | The letters of every alphabet, by the full rules of Unicode: `"straße".to_upper()` is `"STRASSE"`, and a `Σ` at the end of a word becomes `ς`. Rules of one language, such as the dotted `İ` of Turkish, are not used. |
| `to_int()`, `to_float()` | The number, or `None` if the text is not one. |

A `Float` is written with digits, which can have a `.` before, between or behind them, and `e` with a whole number after that, or as `inf`, `infinity` or `NaN` in
upper or lower case. All can have a `-` or `+` first. The decimal point is `.` also in a program whose locale has another one.

`Int(s)` and `Float(s)` panic on invalid text; `to_int` and `to_float` are for text that may be wrong.

## 9.10 Files and arguments

| Function | Meaning |
|---|---|
| `read_file(path) -> Result<String, String>` | The whole file. It must be UTF-8 text. |
| `write_file(path, text) -> Result<Void, String>` | Creates the file, or replaces its content. |
| `append_file(path, text) -> Result<Void, String>` | Adds to the end; creates the file if needed. |
| `read_bytes(path) -> Result<UInt8[], String>` | The whole file, as bytes. For files that are not text. |
| `write_bytes(path, bytes) -> Result<Void, String>` | Creates the file, or replaces its content. |
| `file_exists(path) -> Bool` | Whether there is a file there. A folder is not a file. |
| `remove_file(path) -> Result<Void, String>` | Deletes a file. |
| `rename_file(from, to) -> Result<Void, String>` | Renames or moves a file or folder. Replaces a file already called `to`. |
| `is_dir(path) -> Bool` | Whether there is a folder there. |
| `list_dir(path) -> Result<String[], String>` | The names in a folder, sorted, without the folder's path. |
| `create_dir(path) -> Result<Void, String>` | Creates a folder and those it is in. It may already exist. |
| `remove_dir(path) -> Result<Void, String>` | Deletes an empty folder. |
| `args() -> String[]` | The program's arguments, without the program's name. |

```rust
match read_file("config.txt") {
    Ok(text) => print(text.lines().len())
    Err(e) => print(e)                  // cannot read `config.txt`: No such file or directory
}
```

- Text is read and written as it is: line ends are not converted.
- Paths and arguments are UTF-8 on every system, and paths are relative to the current folder. `/`
  separates folders on every system; Windows also accepts `\`.
- `cm run file.cm -- a b` passes the arguments `a` and `b`.
- These read or write a file whole; `std.io` does it in parts (§9.12).

## 9.11 Threads

`import std.thread` runs work at the same time (decision
[D-042](DECISIONS.md#d-042-threads-share-nothing-by-accident--provisional)).

```rust
import std.thread

let sum = thread.spawn(|| slow_sum(1, 1000))    // starts at once
let other = slow_sum(1000, 2000)                // meanwhile, here
print(sum.join() + other)                       // waits for the result

let lengths = thread.map(files, |f| read_file(f).unwrap_or("").len())
```

| Function | Meaning |
|---|---|
| `thread.spawn(f: fn() -> T) -> Task<T>` | Runs `f` in a new thread. `T` may be `Void`. |
| `task.join() -> T` | Waits until it is done and gives its result. It can be called again, from any thread. |
| `thread.map(items, f) -> R[]` | `f` of every item, in order, with as many threads as the machine can run at once. |
| `thread.cores() -> Int`, `thread.sleep(milliseconds)` | How many that is; waiting. |

**Threads cannot change each other's variables.** The closure of a thread has copies of what it uses (§9.6), and values
are independent of their copies, so there are no data races in a CM program. Threads exchange values through
two types. A copy of either is the same channel or the same shared value, which makes them, with
`Resource` (§9.16), the only types in CM that are not plain values:

| `Channel<T>` | A queue: each value is received once |
|---|---|
| `thread.Channel.new()`, `.with_limit(n)` | A new one. With a limit, `send` waits while it holds `n` values. |
| `send(x) -> Bool` | False if the channel is closed. |
| `receive() -> Option<T>` | Waits for a value. `None` once the channel is closed and empty. |
| `try_receive() -> Option<T>` | `None` if there is no value now. |
| `close()` | Nothing more can be sent; what was sent can still be received. |

| `Shared<T>` | One value for several threads |
|---|---|
| `thread.Shared.new(x)` | A new one. |
| `get() -> T`, `set(x)` | Reads or replaces it. |
| `change(f: fn(var T))` | Lets `f` change it in its place, while other threads wait: `log.change(\|var l\| l.push("x"))`. |
| `update(f: fn(T) -> T) -> T` | Replaces it with `f` of it, while other threads wait; gives the new value. |

```rust
let jobs: thread.Channel<Int> = thread.Channel.new()
let done = thread.Shared.new(0)
for i in 0..4 {
    thread.spawn(|| {
        while let Some(job) = jobs.receive() { done.update(|n| n + job) }
    })
}
for i in 1..=100 { jobs.send(i) }
jobs.close()
```

- The program ends when all its threads have, or at once with `exit` or a panic in any of them.
- If every thread waits for another one, the program stops with the panic `deadlock`.
- `get` then `set` is two steps, between which another thread can act; `update` is one. The function given to
  `update` must not use the same shared value: it would wait for itself.
- A line from `print` is written whole. The order of lines from different threads is not fixed.
- A channel or shared value that holds itself, through a closure for example, is never freed.

## 9.12 The system

These modules reach what is outside the program (decision
[D-047](DECISIONS.md#d-047-the-system-is-in-modules-of-std--provisional)). What can fail returns a `Result` with a
message.

**`import std.process`** runs other programs.

```rust
import std.process

let out = process.run("git", ["log", "-1"], dir: "project")?
if out.ok() { print(out.stdout.trim()) } else { print(out.stderr) }
```

| Function | Meaning |
|---|---|
| `run(program, args = [], input = "", dir = "", env = []) -> Result<Output, String>` | Runs it to its end. It reads `input`, in the folder `dir`. |
| `status(program, args = [], dir = "", env = []) -> Result<Int, String>` | The same with the input and outputs of this program; gives the exit code. |
| `start(program, args = [], dir = "", env = []) -> Result<Process, String>` | Starts it and does not wait. |
| `start_in_terminal(program, args = [], dir = "", env = [], columns = 80, rows = 24) -> Result<Process, String>` | The same, in a terminal of its own. |

- `Output` has `code`, `stdout`, `stderr`, and `ok()`, which is whether `code` is 0. Output that is not UTF-8
  has `U+FFFD` in the wrong places.
- `env` is a `(String, String)[]` of variables that the program gets besides those of this one. An empty value takes
  a variable away.
- It is an error if the program cannot be started, not if it fails.
- The arguments reach the program as they are: no shell looks at them. A batch file on Windows does have one,
  so arguments with characters that are orders there are refused.
- The program is looked for as the system does. On Windows that includes the current folder.

A `Process` is a program that runs while this one goes on (decision
[D-077](DECISIONS.md#d-077-what-is-open-is-a-reader-and-a-writer--provisional)). Its `stdin` is a `Writer`, and its `stdout` and
`stderr` are `Reader`s:

```rust
let server = process.start("language-server", ["--stdio"])?
server.stdin.write_line("hello")?
server.stdin.flush()?
print(server.stdout.read_line()?.unwrap_or("it ended"))
server.stdin.close()?                   // for many programs, the sign to end
print(server.wait())
```

| Method | Meaning |
|---|---|
| `wait() -> Int` | Waits for its end and gives its exit code. |
| `exit_code(within = 0) -> Option<Int>` | Its exit code, or `None` if it still runs after that many milliseconds. |
| `kill()` | Ends it now, with what it started. Its exit code is then 137. |
| `id() -> Int` | The number that the system has for it. |
| `resize(columns, rows)` | The new size of its terminal. |

- A program that writes waits until somebody reads, once about 64 KB wait. To read both outputs of a program that
  writes much, read each in its own thread.
- It goes on when nothing in this program uses the value any more, but its pipes are then closed.
- With `start_in_terminal` a program behaves as if somebody sat before it. `stdout` has what the terminal would show,
  with the signs that move the cursor and change colors, and `stderr` has nothing. What is written to `stdin` is typed:
  `\r` is the Enter key, and `\u{3}` is Ctrl+C.

**`import std.io`** reads and writes in parts.

| Function | Meaning |
|---|---|
| `open(path) -> Result<Reader, String>` | Opens a file to read. |
| `create(path)`, `append(path) -> Result<Writer, String>` | Opens a file to write: a new one, or at its end. |
| `stdin() -> Reader`, `stdout()`, `stderr() -> Writer` | The streams of the program. |
| `write(text)` | Like `print`, without the line ending. |
| `print_error(text)` | Like `print`, to the error output. |

Files and other programs get exactly the bytes that are written, on all systems. Only a Windows console gets a `\r` before each `\n`.

| Method | Meaning |
|---|---|
| `reader.read_line() -> Result<Option<String>, String>` | The next line without its ending; `None` at the end. |
| `reader.read_all() -> Result<String, String>` | All that is left. |
| `reader.read_bytes(count) -> Result<UInt8[], String>` | The next `count` bytes, which need not be text. Fewer if the file ends before, and none at the end. |
| `reader.read_some() -> Result<UInt8[], String>` | The bytes that are there now. It waits for the first one, and gives none at the end. |
| `reader.wait(milliseconds) -> Bool` | Waits that long at most. Whether there is something to read, or the end. |
| `writer.write(text)`, `writer.write_line(text) -> Result<Void, String>` | Writes. It may wait in memory. |
| `writer.flush() -> Result<Void, String>` | Writes out what waits. |
| `writer.sync() -> Result<Void, String>` | The same, and returns when the disk has it. |
| `reader.seek(position)`, `writer.seek(position) -> Result<Void, String>` | Goes on from this byte of a file. |
| `reader.close()`, `writer.close() -> Result<Void, String>` | Closes the file. |

```rust
let file = io.open("big.log")?
while let Some(line) = file.read_line()? {
    if line.contains("error") { print(line) }
}
```

A copy of a `Reader` or `Writer` is the same file. It closes by itself when nothing uses it any more; call
`close` on a `Writer` to learn whether the last part could be written.

**`import std.env`**: `get(name) -> Option<String>` is an environment variable, `current_dir() ->
Result<String, String>` the folder that relative paths start from, and `os() -> String` is `windows`, `linux`,
`macos`, `android` or `other`. `program_path() -> Result<String, String>` is where the program that is running is, with
its name.

**`import std.time`**: `now() -> Int` is the milliseconds since 1970 in UTC, `ticks() -> Int` a clock in
nanoseconds that never goes back, and `measure(work: fn()) -> Float` how many milliseconds `work` takes.

## 9.13 C libraries

CM can call functions written in C, which is how it uses the libraries of an operating system and most others
(decision [D-060](DECISIONS.md#d-060-c-functions-are-declared-in-cm--provisional)). `@extern("C")` declares such a
function, without a body:

```rust
@extern("C")
fn strlen(text: String) -> UInt64

@extern("C", symbol: "abs")             // its name in C, when CM calls it something else
fn size_of_number(n: Int32) -> Int32

print(strlen("four"))                   // 4
```

The compiler cannot see the C code, so **the declaration must be right**: a wrong type or number of parameters can
make the program crash or go on with wrong values. This is the only part of CM with that risk. A module that keeps
its `@extern` functions private and offers functions of its own limits it to one file; `examples/c/sqlite.cm` shows how.

**Linking.** `@link`, above the `@extern` of any one function, names what has the code. It can be repeated.

| Written | Means |
|---|---|
| `@link("sqlite3")` | The library of that name, without `lib` and without an ending. |
| `@link("Cocoa.framework")` | A framework of macOS. |
| `@link("native/shapes.c")` | A C file, compiled with the program. Its path starts at the folder of the CM file. |
| `@link("native/shapes.c", include: "native/include")` | The same, with a folder where it finds its headers. `include` can be repeated. |
| `@link("native/shapes.lib")` | Another file for the linker: `.o`, `.obj`, `.a`, `.lib`, `.so`, `.dylib`, `.dll`. |
| `@link("GL", on: "linux")` | Only on that system: `windows`, `linux`, `macos` or `android`. `on` can be repeated. |

C files are compiled with `-O2`, and as C11 or what their compiler does by default. They are compiled again when they or
the headers they include change, not those of the C compiler.

**Functions of one system.** `@extern("C", on: "windows")` declares a function that only this system has; `on` can be
repeated. Everywhere else the program can be built without it, and calling it is a panic, so ask `env.os()` first.

What the program does not use of a library is left out of it, as far as the library is made of parts that can be.

The C library itself needs no `@link`. `-L <folder>` says where else to look for libraries (§14).

**Types.** A parameter, a result or a field has the type that corresponds to the one in C:

| C | CM |
|---|---|
| `int8_t` … `int64_t`, `uint8_t` … `uint64_t` | `Int8` … `Int64`, `UInt8` … `UInt64` |
| `int`, `unsigned`, an `enum` | `Int32`, `UInt32`, `Int32` |
| `long` | `Int32` on Windows, `Int` on 64-bit Linux, macOS and Android |
| `size_t` | `UInt64` |
| `float`, `double`, `bool` | `Float32`, `Float`, `Bool` |
| `const char *` | `String`, or `Option<String>` if it can be null |
| `T *`, `void *` | `*T`, `*Void` |
| `const T *` with several values | `T[]`, as a parameter |
| `void f(int)` as a parameter | `fn(Int32)` |
| `...` | `...`, after at least one parameter |

- Text given to C ends with a zero and is valid only during the call. Text with a zero character in it panics. Text
  from C is copied; bytes that are not UTF-8 become `U+FFFD`. A null result panics for `String` and is `None` for
  `Option<String>`. CM does not free the text that C returns: if the library asks for that, declare the result as
  `*UInt8`, and use `text` and `free` of `std.c`.
- An array is given as a pointer to its values, which C may only read, and only during the call. An empty one can be
  a null pointer.
- A function for C to call is the name of a function, or a closure that uses no variables from outside it. C can
  call it as long as the program runs, also from another thread.
- After `...` come numbers, `Bool`, text, pointers and C structs.

**Structs.** `@repr(C)` lays a struct out like the same struct in C. All its fields must have a type of the table,
but not text, arrays or functions. `@extern("C") struct` is a type whose fields only the library knows; only
pointers to it exist:

```rust
@repr(C)
struct Point { x: Float32, y: Float32 }

@extern("C")
struct sqlite3

@link("sqlite3")
@extern("C")
fn sqlite3_open(path: String, out: **sqlite3) -> Int32
```

**Pointers.** `*T` is the address of a `T`. It can be null, nothing keeps what it points to alive, and using one
after the memory is freed is not detected. `*T` is another way to write `Pointer<T>`.

| Method or form | Meaning |
|---|---|
| `p[i]`, `p[i] = v`, `p[0].x = 1.0` | The value `i` places further. A null pointer panics; nothing else is checked. |
| `p.offset(n)` | A pointer `n` places further, or back if `n` is negative. |
| `p.read(count)`, `p.write(values)` | An array with the first `count` values; puts an array there. |
| `p.size()` | The bytes that one value takes. |
| `p.cast()` | The same address as a pointer to another type, which its place tells. |
| `p.is_null()`, `p == q` | Pointers are equal if their addresses are. They can be keys. |

**`import std.c`** has memory for C to use. CM does not free it by itself:

| Function | Meaning |
|---|---|
| `alloc(count = 1) -> *T` | Memory for `count` values, all zero. |
| `free(p)` | Frees it. Also frees what C's `malloc` gave. A null pointer is allowed. |
| `null_pointer() -> *T` | The null pointer. |
| `text(p) -> String` | The text at a `*UInt8`, up to its zero. |
| `copy_text(s) -> *UInt8`, `copy_array(values) -> *T` | A copy that lives until `free`. |

```rust
import std.c

@extern("C")
fn qsort(items: *Void, count: UInt64, size: UInt64, compare: fn(*Int32, *Int32) -> Int32)

let values: Int32[] = [3, 1, 2]
let memory = c.copy_array(values)
qsort(memory.cast(), 3, UInt64(memory.size()), |a, b| a[0] - b[0])
print(memory.read(3).map(|v| String(v)).join(" "))     // 1 2 3
c.free(memory)
```

**`Native`** is the built-in trait (§9.7) of the types that C has too: numbers, `Bool`, pointers and structs with
`@repr(C)`. It is for bounds, such as `fn fill<T: Native>(to: *T, value: T)`; an `impl` cannot give it.

A C function can be a function value, except one that takes functions or `...`.

**Functions for C.** `@export("C")` before a function lets C call it by its name, and with C every language that can call
C, like Rust (decision [D-100](DECISIONS.md#d-100-c-can-call-functions-of-cm-by-name--provisional)). It can stand in any file of the
program, and CM can still call the function:

```rust
pub struct Notes { lines: String[] }

@export("C")
fn notes_new() -> Notes { Notes { lines: [] } }

@export("C")
fn notes_add(var notes: Notes, line: String) { notes.lines.push(line) }

@export("C", symbol: "notes_text")      // its name in C, when CM calls it something else
fn all_of(notes: Notes) -> String { notes.lines.join("\n") }
```

`cm build --lib notes.cm` makes a shared library, and the header `notes.h` for it (§14):

```c
Notes *notes_new(void);
void notes_add(Notes *notes, cm_text line);
cm_text notes_text(const Notes *notes);
void Notes_free(Notes *value);
void notes_text_free(cm_text text);
void notes_catch_panics(void);
cm_text notes_take_panic(void);
```

| CM | C |
|---|---|
| Numbers, `Bool`, `*T` and structs with `@repr(C)` | The type of the table above |
| `String` | `cm_text`: a pointer and a length in bytes, without a zero at the end |
| Any other struct or enum of the program, without type parameters | A pointer to a type that only has a name in C |
| A `var` parameter, but not of text, a pointer or what follows | A pointer to what the function changes |
| `Int[]`, and a list of anything else in this table | `cm_list_Int`: a pointer to the items and their number, `ptr` and `len` |
| `Option<Int>` | `cm_option_Int`: `some` and `value` |
| `Result<Int, String>` | `cm_result_Int_String`: `ok`, `value` and `error` |

- Text given to CM is copied, and bytes that are not UTF-8 become `U+FFFD`. A `NULL` with the length 0 is empty text.
- What a function gives belongs to C. Text goes back to `<file>_text_free`, with the name of the main file, and a pointer to a
  struct or an enum to its own `<Type>_free`, once each. Those functions are made by the compiler.
- Lists, `Option` and `Result` can hold each other: `Option<String[]>` is a `cm_option_list_String`. The header has these types. In
  a `Result<Void, E>` or an `Option<Void>` there is no `value`. Tuples, maps, sets and functions stay errors, also in a list.
- A list given to CM is copied, with what is in it. C makes one with its own array, and `NULL` for `owner`. `NULL` with the length 0
  is an empty list.
- A list that C gets goes back whole, once, to `<file>_list_<item>_free`, which also frees what is in it: text and structs in a
  list have no `_free` of their own. Numbers and text in a list are not copied for C.
- Of an `Option` or a `Result`, C frees what is inside: text, a pointer or a list, each with its own function. What is not there
  is zero, and freeing that does nothing.
- C may call from any thread, but not use one value from two threads at the same time. A constant is made once.
- A null pointer in place of a struct or an enum is a panic, and so is the same pointer for two parameters if the
  function changes one of them. A pointer that was freed is not detected.
- **A panic ends the whole program**, also one in another language around the library, unless that program called
  `<file>_catch_panics` (below).
- The names in C must differ from each other, from the words of C and C++, and from what CM uses there: `main`, what
  starts with `cm_`, what ends with `_text_free`, `_catch_panics` or `_take_panic`, and what has `_list_` in it and ends with `_free`.
- A program can have several libraries of CM in it, if their main files have different names: every name that a library has for others starts
  with that of its main file, or is one that the library chose. Each has its own constants, and `<file>_catch_panics` counts only for its own.

For example, this function and what C does with it:

```rust
@export("C")
fn notes_find(notes: Notes, words: String[]) -> Result<Int[], String> {
    if words.is_empty() { return Err("no words") }
    var found: Int[] = []
    for (i, line) in notes.lines.indexed() { if words.any(|w| line.contains(w)) { found.push(i) } }
    Ok(found)
}
```

```c
cm_text words[] = { { "milk", 4, NULL }, { "bread", 5, NULL } };
cm_result_list_Int_String r = notes_find(notes, (cm_list_String){ words, 2, NULL });
for (int64_t i = 0; i < r.value.len; i++) printf("line %d\n", (int)r.value.ptr[i]);
if (!r.ok) printf("%.*s\n", (int)r.error.len, r.error.ptr);
notes_list_Int_free(r.value);
notes_text_free(r.error);
```

**Panics in a library** (decision [D-101](DECISIONS.md#d-101-a-program-can-go-on-after-a-panic-in-a-library-of-cm--provisional)).
After `notes_catch_panics()`, once and for all threads, a panic ends only the call from C that it happened in:

- The call gives zeros: 0, `false`, `NULL`, empty text, an empty list, and an `Option` or a `Result` with nothing in it. `notes_take_panic()` then gives the message and the place, and forgets
  them. It is empty if there was no panic in this thread since it was last asked. Of several it gives the first. Ask after each call.
- A struct or an enum that the function was changing may be half changed. Every later call with it panics too, except its
  `<Type>_free`. One that was only read stays good, and so does another copy of the value, which a function like
  `fn notes_copy(notes: Notes) -> Notes { notes }` gives.
- The same goes for a `Shared` (§9.11) that was being changed, in all its copies: using it is a panic. A constant that was being
  made is made again when it is needed.
- What else the call changed through a pointer stays as it is.
- The memory that the call used is freed, and each `Resource` (§9.16) that nobody else has is closed. The code of `defer` does not
  run. This needs GCC or Clang with the option `-fexceptions`, for x64 or ARM64, and not Windows. `cm build --lib` asks for it. Whoever
  compiles the C of `cm emit-c --lib` adds the option, also for a program in Rust, on Android too. Otherwise that memory stays in use and what was open stays open; all else is the same.
- A panic while the call lets go of a `Resource` ends only the closing. The call still lets go of all the rest and then fails.
- A thread that waits for something from the call, like a value in a channel, goes on waiting.
- It is a way to save work after a mistake, not a way to report errors: `Result` is for those.
- These still end the program: a panic in a thread that CM started, or in a function that CM gave to C (§9.13) as long as C calls it;
  a call from C that was called while CM releases or compares a value; no memory left; and a stack that is full.

## 9.14 JSON

`import std.json` reads and writes JSON (decision
[D-071](DECISIONS.md#d-071-json-is-an-enum--provisional)).

```rust
import std.json
import std.json.{Json}

let config = json.parse(read_file("config.json")?)?
let name = config.get("name").and_then(|n| n.as_text()).unwrap_or("nobody")

let reply = json.object([("ok", Json.Bool(true)), ("ids", Json.List([Json.Int(1), Json.Int(2)]))])
print(reply)                    // {"ok":true,"ids":[1,2]}
write_file("reply.json", reply.pretty())?
```

```rust
enum Json { Null, Bool(Bool), Int(Int), Large(UInt64), Float(Float), Text(String), List(Json[]), Object(Map<String, Json>) }
```

| Function | Meaning |
|---|---|
| `json.parse(text, comments = false) -> Result<Json, String>` | Reads a value. The error says where: `line 2, column 4: expected ...`. |
| `json.object(entries: (String, Json)[]) -> Json` | An object with these names and values. |
| `json.quote(text) -> String` | The text in quotes, with its escapes. |

| Method | Meaning |
|---|---|
| `get(name)`, `at(index) -> Option<Json>` | A value of an object or of a list. `None` too when it is something else. |
| `as_text()`, `as_int()`, `as_float()`, `as_bool()`, `as_list()`, `as_object()` | An `Option` with what is inside. `as_float` takes any number. |
| `is_null() -> Bool` | Whether it is `null`. |
| `pretty(indent = 2) -> String` | On several lines. `String(value)` is on one. |
| `same_as(other) -> Bool` | Whether both are the same value. The order of names does not matter, and `1` is the same as `1.0`. |

- A number without a fraction or an exponent is an `Int` if it fits in one, or a `Large` up to 18446744073709551615. Any other
  is a `Float`, and one that is too large for that is an error.
- Objects keep the order of their names. When a name is there twice, the last value counts.
- With `comments: true`, `//` and `/* */` comments and a comma after the last value are allowed, as in the settings of
  some editors.
- Lists and objects can be 200 levels deep.
- JSON has no infinity and no NaN: they are written as `null`.

**Values of the program** (decision [D-090](DECISIONS.md#d-090-the-compiler-writes-data-for-structs-and-enums--provisional)). A type with the trait
`json.Data` can be read and written. For a struct or an enum, an empty `impl` in its file is enough:

```rust
import std.json
import std.json.{Data}

enum Theme { @name("light") Light, @name("dark") Dark }
impl Data for Theme {}

struct Config {
    name: String
    tabs: Int = 4
    @name("color-theme") theme: Theme = Theme.Dark
    last: Option<String>
}
impl Data for Config {}

fn load(path: String) -> Result<Config, String> {
    json.read(read_file(path)?)
}
```

```rust
trait Data {
    fn to_json(self) -> Json
    fn from_json(value: Json) -> Result<Self, String>
}
```

| Function | Meaning |
|---|---|
| `json.read(text, comments = false) -> Result<T, String>` | The text as a value of the type that is expected. |
| `value.to_json() -> Json` | The value as JSON; `.pretty()` or `String(...)` gives the text. |

- Numbers, `Bool`, `String`, `Json`, arrays, tuples of up to 8 values, `Option`, `Map` and `Set` have the trait if what
  they hold has it. A tuple is a list. Functions and pointers do not have it.
- **Structs** are objects. A field that is missing has its default value, or is `None` if it is an `Option`; without either
  it is an error. Names that the struct does not have are ignored. `None` is not written, except for a
  field with a default value, where it is `null`.
- **Enums.** A variant without values is its name, `"Dark"`, and can be read from `{"Dark": null}` too. Others are an object with one name: `{"Circle": 1.5}`,
  `{"Line": [1, 2]}`, or `{"Rect": {"width": 3, "height": 4}}` if the values have names.
- **Attributes** (decision [D-092](DECISIONS.md#d-092-attributes-say-how-a-type-is-in-json--provisional)) say how a type is in JSON:

  | Attribute | Before | Meaning |
  |---|---|---|
  | `@name("font-size")` | a field or a variant | Its name. |
  | `@names("kebab-case")` | a struct or an enum | How the names of all its fields or variants are written: `lowercase`, `UPPERCASE`, `snake_case`, `kebab-case`, `camelCase`, `PascalCase` or `SCREAMING_SNAKE_CASE`. `@name` goes before it. |
  | `@tag("kind")` | an enum | A variant is an object with its name at `kind`, beside its values: `{"kind": "Rect", "width": 3}`. A variant with one value without a name needs one that is an object. |
  | `@flatten` | a field | What it holds is beside the other fields, and it gets all names that the struct does not have. It is a map, or a struct or an enum that is an object. |
  | `@skip` | a field | It is not written or read. It needs a default value. |
  | `@strict` | a struct | A name that the struct does not have is an error. |

- A `Map` is an object, with numbers as keys written as text. With other keys it is a list of `[key, value]`.
- A whole number above what fits in an `Int` is `Json.Large`. A `Float32` has the digits that it has as text: `12.1`.
- A field of type `Json` that is missing is `Json.Null`.
- An error says where it is: `editor: tabs: expected a whole number, found a text`.
- A generic type asks for what it holds: `impl<T: Data> Data for Page<T> {}`.
- For a file that looks different, write both functions in the `impl` block. `json.read` can call `from_json` before it has seen the rest of
  the text, and again when the text has an error, so it should only make its value.

### 9.14.1 TOML

`import std.toml` reads and writes TOML 1.1, with the same values (decision
[D-091](DECISIONS.md#d-091-toml-has-the-values-of-json--provisional)).

| Function | Meaning |
|---|---|
| `toml.parse(text) -> Result<Json, String>` | A table is an object, and a date or a time is its text. |
| `toml.read(text) -> Result<T, String>` | The text as a value of the type that is expected, which has the trait `json.Data`. |
| `toml.write(value) -> Result<String, String>` | A struct, a map or a `Json` object as TOML. It is an error if it has a `null`, which TOML cannot say. |

- Numbers are as in JSON, but a whole number above 18446744073709551615 is an error. TOML has infinity and NaN.
- A name that is there twice is an error. Lists and tables between braces can be 200 levels deep.
- What `toml.write` gives is TOML 1.0 too, so older programs can read it. The values of a table come before the tables in it.

## 9.15 Regular expressions

`import std.regex` finds text by a pattern (decision
[D-072](DECISIONS.md#d-072-regular-expressions-take-linear-time--provisional)).

```rust
import std.regex.{Regex}

let date = Regex.new(r"(?<year>\d{4})-(?<month>\d\d)")?
if let Some(m) = date.find("due 2026-12") {
    print("{m} at {m.start}, month {m.named("month").unwrap()}")      // 2026-12 at 4, month 12
}
print(date.replace("2026-12 and 2027-01", "$month/$year"))            // 12/2026 and 01/2027
```

| Function or method | Meaning |
|---|---|
| `Regex.new(pattern) -> Result<Regex, String>` | Reads a pattern. The error says what is wrong and in which column. |
| `matches(text) -> Bool` | Whether it matches anywhere in the text. |
| `find(text) -> Option<Match>` | The first match. |
| `find_all(text) -> Match[]` | Every match, from left to right, without overlaps. |
| `replace(text, with) -> String` | Replaces every match. In `with`, `$1` and `$name` are groups, `$0` is the match, `${name}` keeps a name apart from what follows, and `$$` is a `$`. |
| `replace_by(text, f: fn(Match) -> String) -> String` | Replaces every match with what `f` makes of it. |
| `split(text) -> String[]` | What is between the matches. |
| `regex.escape(text) -> String` | A pattern that finds exactly this text. |

A `Match` has `start`, `end` (bytes of the text), `text`, `groups: Option<String>[]` with the whole match at 0, and
`named(name) -> Option<String>`.

| Pattern | Matches |
|---|---|
| `.` | Any character but a line break. |
| `[a-z_]`, `[^a-z]` | One of these characters; any but these. |
| `\d`, `\w`, `\s` | A digit; a letter with its marks, digit or `_`; a space, tab or line break. Those of all alphabets, so `\d` also matches `٣`. `\D`, `\W`, `\S` are all others. |
| `\p{Lu}`, `\pL`, `\P{Lu}` | A character of this kind, see below; one letter needs no braces; any character but these. |
| `^`, `$`, `\A`, `\z` | The start and the end of the text. |
| `\b`, `\B` | The edge of a word made of `\w`; anywhere else. |
| `a*`, `a+`, `a?`, `a{3}`, `a{2,}`, `a{2,5}` | Repeated, as often as possible. With another `?` after it, as little as possible. |
| `ab`, `a\|b` | One after the other; one of them, and the first is preferred. |
| `(a)`, `(?<name>a)`, `(?:a)` | A group; one with a name; one that is not kept. |
| `(?i)`, `(?m)`, `(?s)` | For the rest of the group: small letters and capitals are the same, in all alphabets; `^` and `$` also match at line breaks; `.` matches them too. `(?i:a)` is for `a` alone, and `(?-i)` turns it off. |
| `(?R)` | For the rest of the group: `\r\n`, and `\r` alone, are line breaks as `\n` is. `(?mR)b$` finds the `b` in `"ab\r\n"`, and `.` does not match `\r`. |
| `(?-u)` | For the rest of the group: `\d`, `\w`, `\s`, `\b` and `(?i)` know only ASCII. |
| `\n`, `\t`, `\r`, `\f`, `\v`, `\0`, `\x41`, `\u00e9`, `\u{1f600}` | That character. A `\` before any other sign is the sign: `\.` |

- A pattern works on characters, not on bytes. What is a letter, and which letters are the same without case, is from
  Unicode 16 (decision [D-098](DECISIONS.md#d-098-patterns-know-the-letters-of-all-alphabets--owner)). Case is compared
  letter by letter: `(?i)ß` finds `ẞ` but not `SS`.
- The kinds of `\p{…}` have the names that Unicode gives them (decision
  [D-107](DECISIONS.md#d-107-patterns-know-kinds-of-characters--provisional)). Capitals, spaces, `_` and `-` in a name make no
  difference. They can be inside `[...]`, and `(?i)\p{Lu}` also matches the small letters. They cannot be used after `(?-u)`.
  - What a character is: `L` letters, with `Lu` capital, `Ll` small, `Lt`, `Lm`, `Lo` and `LC`; `M` marks on letters, with `Mn`, `Mc`,
    `Me`; `N` numbers, with `Nd` digits, `Nl`, `No`; `P` punctuation, with `Pc`, `Pd`, `Ps`, `Pe`, `Pi`, `Pf`, `Po`; `S` signs, with
    `Sm` of mathematics, `Sc` of money, `Sk`, `So`; `Z` spaces, with `Zs`, `Zl`, `Zp`; `C` all others, with `Cc`, `Cf`, `Co`, `Cn`. The long names
    work too, like `Uppercase_Letter`, and so does `gc=Lu`.
  - Its alphabet: `Latin`, `Greek`, `Cyrillic`, `Han`, `Arabic` and all others of Unicode, also as `Script=Greek` or `sc=Grek`. What
    several alphabets use is `Common`, and marks that take the alphabet of their letter are `Inherited`.
  - `Alphabetic`, `Uppercase`, `Lowercase`, `White_Space`, `Emoji`, `Emoji_Presentation`, `Extended_Pictographic`, `Any`, `ASCII`, `Assigned`.
    `Emoji` has the digits too, because some emoji start with one; `Emoji_Presentation` has those that are a picture by themselves.
- What other languages read in another way is an error, not a guess (decision
  [D-099](DECISIONS.md#d-099-a-pattern-that-could-mean-two-things-is-an-error--owner)): `\<` and `\>`, and inside `[...]` a
  `[`, `&&`, `--` or `~~`. For the signs, write `<`, `>`, `\[`, and `&\&`.
- `Int(text)` takes only ASCII digits. Use `(?-u)\d` or `[0-9]` to find numbers for it.
- A search takes time in proportion to the text and to the pattern, never more, so patterns and texts from
  strangers are safe. For this reason a pattern cannot look ahead or behind, or refer to what a group matched.
- A `Regex` remembers what its searches have worked out (decision
  [D-105](DECISIONS.md#d-105-patterns-remember-what-their-searches-worked-out--owner)), so make it once and use it for all texts,
  for example as a constant. Several tasks can search with the same one at the same time, and none waits for another. What
  it remembers takes a few megabytes at most for each task.
- What a group inside a loop matched last counts. A part that matches nothing is not repeated.
- Numbers in `{}` go up to 1000, groups can be 100 levels deep, and a pattern that becomes too large is an error.

## 9.16 Values that close themselves

`import std.resource.{Resource}`. Some values have to be closed when nothing uses them any more: what a C library opened,
a temporary file, a setting to put back. A `Resource` holds such a value and the function that closes it (decision
[D-076](DECISIONS.md#d-076-resource-closes-what-it-holds--provisional)).

```rust
let db = Resource.new(open_database("notes.db"), |d| close_database(d))
run(db.get(), "delete from drafts")
```

| Function | Meaning |
|---|---|
| `Resource.new(value, close)` | A resource. `close` is a `fn(T)`, which gets the value. |
| `r.get() -> T` | The value. Panics if the resource is closed. |
| `r.close() -> Bool` | Closes it now, and tells whether it was still open. |
| `r.is_closed() -> Bool` | |

- Copies are the same resource: closing one closes all. `close` runs once, when the last copy goes away: at the end of the
  block of a variable, when a variable or a field gets another value, or when what it is in goes away.
- It can be a field of a struct, an element of an array, or used by a closure or a thread. The last copy may go away in
  another thread, and `close` runs there.
- The variables of a block go away after its `defer`s ran (§10.6), from the last declared to the first.
- `close` does not run when the program ends with `exit` or a panic, nor always after a panic in a library (§9.13).
- A value taken out with `get` can still be there after the resource is closed. For something that only C knows, like a
  pointer, keep the `Resource` and not the value.

## 9.17 Connections

`import std.net` connects to other computers, or to other programs of this one, with TCP (decision
[D-077](DECISIONS.md#d-077-what-is-open-is-a-reader-and-a-writer--provisional)):

```rust
import std.net
import std.thread

let door = net.listen("127.0.0.1", 0)?          // 0: any port that is free
let answering = thread.spawn(|| {
    let caller = door.accept().unwrap()
    let name = caller.input.read_line().unwrap().unwrap_or("")
    caller.output.write("hello, {name}\n").unwrap()
    caller.output.flush().unwrap()
})
let c = net.connect("127.0.0.1", door.port())?
c.output.write_line("CM")?
c.output.flush()?
print(c.input.read_line()?.unwrap_or(""))       // hello, CM
answering.join()
```

| Function or method | Meaning |
|---|---|
| `connect(host, port, within = 0) -> Result<Connection, String>` | Connects to a name or an address. With `within`, it fails after that many milliseconds. |
| `listen(host, port) -> Result<Listener, String>` | Waits for others at a port. `127.0.0.1` is only for programs of this computer, `0.0.0.0` for all that reach it. |
| `listener.accept() -> Result<Connection, String>` | Waits for somebody to connect. |
| `listener.wait(milliseconds) -> Bool` | Waits that long at most. Whether `accept` would not have to wait. |
| `listener.port() -> Int`, `listener.close()` | Its port; a thread that waits in `accept` gets an error. |

A `Connection` has `input: Reader`, `output: Writer`, `address: String`, which is who is at the other end, and `close()`.
Closing `output` says that nothing more comes, and `input` can still be read. What is written is not encrypted.

## 9.18 Files, folders and paths

`import std.files` has what is not needed every day (§9.10 has the rest). Times are milliseconds since the start of 1970,
as in `std.time`.

| Function | Meaning |
|---|---|
| `info(path, follow = true) -> Result<Info, String>` | `Info` has `is_file`, `is_dir`, `is_link`, `size`, `modified`, `read_only` and `executable`. For a link, it is about what it leads to, unless `follow` is false. |
| `set_modified(path, when)`, `set_read_only(path, read_only)`, `set_executable(path, executable)` | Changes it. `set_executable` does nothing on Windows. |
| `copy(from, to)` | Copies a file. One that is already called `to` is replaced. |
| `link(target, path)` | Makes `path` a link to `target`, which is relative to the folder of `path`. Windows may ask for a right that only some users have. |
| `real_path(path) -> Result<String, String>` | The whole path of something that exists, without links, `.` and `..`. |
| `walk(folder) -> Result<String[], String>` | Every file in a folder and those inside it. It does not go through links. |
| `remove_all(path)` | Removes a file, or a folder **with everything in it**. Of a link, only the link. On Windows it waits up to a quarter of a second for what is still in use. |
| `temp_dir() -> String`, `new_temp_dir(start = "cm") -> Result<String, String>` | The folder of the system for files of a while; a new folder in it. |
| `watch(folder) -> Result<Watcher, String>` | Starts to watch a folder with all that is in it. |

Those without a result here give a `Result<Void, String>`.

```rust
import std.files

let watcher = files.watch("project")?
loop {
    for path in watcher.changes() { print("changed: {path}") }
}
```

`changes(within = -1) -> String[]` waits for changes and gives the paths of what may have changed, come or gone, each
once. For a folder, anything in it may have. With `within` it waits that many milliseconds at most, and gives none if
nothing changed. `close()` ends a `changes` that waits in another thread, with none.

On Linux each folder needs a watch of its own, so `watch` takes longer for a large folder: about half a second for 100,000 in it, more
if the disk has to be read. A program with a window calls it in another thread (§9.11), so that the window does not wait. Linux also
limits how many watches a user can have; with too many folders `watch` gives an error.

`import std.path` works with the text of paths, and does not look at the disk. On Windows `\` separates names as `/` does.

| Function | Example |
|---|---|
| `join(folder, name)` | `join("a", "b")` is `a/b`. A `name` that is absolute is the result itself. |
| `name(path)`, `stem(path)`, `extension(path)` | `c.tar.gz`, `c.tar` and `gz` of `a/c.tar.gz`. |
| `parent(path) -> Option<String>` | `a/b` of `a/b/c`. `None` for a root and for a single name. |
| `with_extension(path, extension)` | `a/b.o` of `a/b.c` with `o`. |
| `parts(path) -> String[]`, `is_absolute(path)` | `["a", "b"]` of `a/b`. |
| `normal(path)` | `a/c` of `a/./b/../c`. |
| `relative(path, from) -> Option<String>` | `../b` of `a/b` from `a/d`. `None` if only the disk could tell. |

## 9.19 Windows

`import std.gui` makes programs with a window. `run` opens it and calls a function each time that something happens;
the function says what is in the window:

```rust
import std.gui
import std.gui.{Ui}

var count = 0
gui.run("Counter", |var ui| {
    ui.heading("Counter")
    ui.horizontal(|var ui| {
        if ui.button("Add").clicked { count += 1 }
        ui.label("{count} times")
    })
}).unwrap()
```

`run(title, content, width, height, theme, zoom, ...) -> Result<Void, String>` ends when the window is closed. The function is
called when a person does something, when something in the window moves, and when the program asks for it, and not
otherwise: a window that nobody touches needs no time. It can be called twice for one picture, when a size was not known
yet; what a person did is only seen the first time. `content` uses and changes the variables around it (§9.6).

Sizes are `Float`s in points, which are pixels times `ui.scale`. Colors are made with `rgb(red, green, blue)` and
`rgba(red, green, blue, alpha)`, from 0 to 255; `fade` and `mix` change them. A color of 0 means "that of the theme".

**Things in a window.** All give a `Response`:

| Method of `Ui` | Meaning |
|---|---|
| `label(text, color, size, strong, code, wrap, italic, struck, cut)` | Text. With `cut` it is one line that ends with `…` where there is no more room. Also `heading`, `strong`, `weak`, `small`, `code` and `error`. |
| `texts(pieces, size)` | Text of several looks, made with `piece(text, color, strong, code, underline, back, italic, struck)`. |
| `button(text, small, fill, color, frame, chosen, image, shortcut, width)` | A button. |
| `link(text, address)`, `selectable(chosen, text)` | Text that can be clicked, and a line of a list. With an `address` the link opens that page in the browser. |
| `checkbox(text, var on)`, `toggle(text, var on)`, `radio(text, chosen)` | Switches, and one of several choices. |
| `slider(var value, low, high, text, step, width, digits)` | A number, with a knob. |
| `number(var value, speed, low, high, digits, after)` | A number that changes when it is dragged, or is typed after a double click. |
| `edit(var text, hint, width, secret, code)` | One line of text that can be changed. |
| `edit_lines(var text, hint, width, rows)` | Several lines. |
| `edit_code(var text, colors, width, rows, numbers)` | Code. `colors` gives `Colored { start, end, color }` for parts of the text, in order. Without `rows` it takes all the room. |
| `combo(name, shown, content, width)` | A button with a list. `choose(name, var chosen, options)` is one of several texts, and gives whether it changed. |
| `progress(part, text, width)`, `spinner(size)` | How much is done, and that something is done. |
| `image(image, width, height)` | An image that `add_image(width, height, pixels)` gave a number. |
| `area(width, height)` | Room for the program to draw in. |

A `Rect` has `x`, `y`, `w` and `h`, and `right()`, `bottom()`, `center()`, `contains(x, y)`, `common(other)` for the part that both have, and
`shrink(by)` and `shrink_by(x, y)` for the same with that much less on each side.

`Response` has `rect`, `hovered`, `clicked`, `double_clicked`, `triple_clicked`, `menu_clicked` (the right button),
`middle_clicked`, `pressed`, `held`, `dragged` with `drag_x` and `drag_y`, `drag_started`, `drag_stopped`, `focused`,
`lost_focus` and `changed`. A click on what has the focus already is no `lost_focus`.

**Where they are.** They go below each other, and in these functions as it says. Each gets a function with a `Ui`:

| Method | Meaning |
|---|---|
| `horizontal`, `wrapped`, `from_right` | Beside each other; with more rows if needed; from the right edge. |
| `vertical`, `centered`, `stretched`, `indented` | Below each other; in the middle; as wide as the room; a bit to the right. |
| `from_left` | Below each other, and from the left also in a mirrored window. |
| `columns(count, content)` | Columns of the same width. The function also gets the number of the column. |
| `grid(name, content, striped)` | Rows whose parts are below each other. `end_row()` ends a row. |
| `panel_top`, `panel_bottom`, `panel_left`, `panel_right` `(name, content, size, resizable, margin)` | Take a part of the window at an edge. |
| `panel_center(content, margin, fill)` | What is left. It comes after the other panels. |
| `scroll(name, content, height, sideways, stick)` | More than there is room for. With `stick` it stays at the end. |
| `rows(name, count, height, content)` | Many rows of one height, of which only the visible ones are made. The function also gets the number of the row. |
| `framed`, `group`, `collapsing(title, content, open)` | With something behind it; with a line around it; shown after a click on the title. |
| `menu_bar`, `menu(text, content)`, `context_menu(response, content)` | Menus. A `menu` in a menu opens beside it. |
| `window(title, content, x, y, width)`, `window_with_close(title, var open, …)` | A window in the window. |
| `modal(title, content, width)` | A question: nothing else can be used until it is not shown any more. |
| `tooltip(response, text)`, `tooltip_with(response, content)` | Shown when the pointer rests on something. |
| `above(name, x, y, content, width, on_top)` | Something at a place above the rest, such as a message in a corner. Menus and questions cover it, unless it is `on_top`. Its `Response` says how large it is. |
| `enabled(on, content)` | With `false` nothing in it can be used. |
| `in_rect(rect, content)`, `clipped(rect, content)` | In exactly this part of the window. |
| `space(size)`, `separator()`, `available()` | Room, a line, and the part that is left. |

**What has to have a name.** What the window remembers, such as where a list was scrolled to, belongs to the name of
the thing and those that it is in, or to its place among the others. In a list whose parts come and go,
`named(name, content)` gives each a name of its own.

**Drawing.** `paint_rect`, `paint_circle`, `paint_line`, `paint_lines`, `paint_shape` (a shape that bends only outward),
`paint_text` and `paint_image` draw anywhere in the window, in the order of the calls. `measure` gives the size of a text.
`is_visible(rect)` says whether anything of a part can be seen, so that a program need not draw the rest. `set_image(image, width, height, pixels)`
changes an image that `add_image` gave, and `remove_image(image)` lets go of it; there can be 254 at a time. Pictures from files are in §9.21.
`interact(rect, name)` gives a `Response` for a part of the window. `animate(name, on, seconds)` goes from 0 to 1 and back.
`shortened(text, room, size, strong, code, italic)` is the start of a text that fits, with `…` if that is not all of it.

**Languages.** Text finds its own order: in `ui.label("שמור את main.rs עכשיו")` the Hebrew words go from the right to the left, and the name of
the file does not. The rules are those of Unicode ([UAX #9](https://www.unicode.org/reports/tr9/)). A paragraph starts at the side of its first letter, and code
always at the left. So a text in Hebrew or Arabic is at the right side of the column that it is in. That is the page, or a frame, which stays as
wide as what is in it. In a row, one thing comes after the other as always. Letters join and signs go where the font says. In a text that can be changed, the cursor goes in the order of
reading: in a paragraph from the right, the key to the left goes on. A click and what is chosen go by where the letters are drawn.

**Emoji.** They are pictures in color, from the fonts of the system. What several characters stand for is one picture, like a flag, a family, a key
or a hand with a tone of skin, if the font has it. The cursor passes it in one step, and Backspace takes all of it. `☎` is a letter like others,
with the color of the text, and a picture with U+FE0F after it; `😀` with U+FE0E is a letter. Makers of phones have emoji of their own, so
on Android CM asks the system which font it takes (since version 10; before that it reads the system's list). It also asks for characters that none
of the usual fonts has. On other systems CM takes the font of the system and then all fonts with `emoji` or `flags` in the name of the file. Windows comes
without flags, and shows letters such as DE instead. There an installed font with flags, like
[BabelStone Flags](https://www.babelstone.co.uk/Fonts/Flags.html), is enough to see them. A program can also bring its own font:
`ui.use_fonts(Family.Emoji, [("faces.ttf", 0)])`.

`ui.right_to_left = true` mirrors the window, for languages that are read from the right: rows start there, `panel_left` is at the right and
`from_right` begins at the left, menus open to the left, and arrows turn around. Code stays as it is, and so does all that a program places
itself: the `Rect`s that it gets and gives are the real places. `from_left(content)` is for the output of other programs and the like.
With `ui.ligatures = true` signs of code like `->` and `!=` are drawn as one, if the font for code has that.

**Text in parts that the program draws itself.** `typed(response, tab)` gives such a part, like an editor or a terminal, what somebody types. A
click gives it the focus. The answer has `focused`, `composing` (what an input method has not finished, as for Japanese) and `events` in their order:

```rust
import std.gui
import std.gui.{Ui, rect}

var text = ""
var cursor = 0
gui.run("Typed", |var ui| {
    let part = ui.area(300.0, 24.0)
    let typed = ui.typed(part)
    for e in typed.events {
        match e {
            Text(t) | Pasted(t) => {
                text = text.slice(0, cursor) + t + text.slice(cursor, len(text))
                cursor += len(t)
            }
            Key(name, _) => {
                if name == "Left" { cursor = gui.place_before(text, cursor) }
                if name == "Right" { cursor = gui.next_place(text, cursor) }
            }
        }
    }
    ui.paint_text(part.rect.x, part.rect.y, text)
    if typed.focused { ui.paint_rect(rect(part.rect.x + ui.x_of(text, cursor), part.rect.y, 1.5, 20.0), ui.theme.strong) }
}).unwrap()
```

The keys that write also come as `Key`, before their text, and `Pasted` comes after the key that pastes. With `tab: true` the key Tab goes to the
part and not to the next one. `compose_at(rect)` tells the system where the cursor is, for the list of an input method.

| For one line of text | |
|---|---|
| `x_of(text, byte, size, strong, code)` | Where a byte is, from the left of the line. |
| `byte_at(text, x, size, strong, code)` | The byte at a place, for clicks. |
| `parts_of(text, start, end, size, strong, code)` | Where the bytes from `start` to `end` are: the left and right edges of each part, to draw what is chosen. |
| `paint_colored(x, y, text, colors, color, size, strong, code)` | Writes it with `Colored` parts. |
| `gui.next_place(text, byte)`, `gui.place_before(text, byte)` | Where the cursor can stand next: not between a letter and its marks. |

`gui.open_page(address) -> Result<Void, String>` opens an address with `https:`, `http:` or `mailto:` in the browser, and nothing else.

**The window itself.** `run` has more parameters, which can be left out:

| | |
|---|---|
| `icon: Image` | The picture of the program, a square of 128 or 256 pixels (§9.21). `ui.set_icon(image)` changes it. |
| `smallest: (Float, Float)` | Nobody can make the window smaller than this, in points. |
| `maximized: Bool` | It opens as large as the screen. `width` and `height` are its size afterwards. |
| `name: String` | On Linux, desktops look for a file `NAME.desktop`, which has the icon and the name for their menus. It is the name of the program file if it is left out. |
| `frame: Bool` | With `false`, the window has no title bar, and the program draws one. |

Without a frame, the edges still change the size of the window, and `move_window(response)` makes a part of it a title bar: it moves the window, and a double
click makes the window as large as the screen, or as it was. The system does the moving, so the window goes to the side of the screen as others do.

```rust
import std.gui
import std.window.{State}

gui.run("Notes", |var ui| {
    ui.panel_top("title bar", |var ui| {
        let bar = ui.area(ui.available().w, 30.0)
        ui.move_window(bar)
        ui.in_rect(bar.rect, |var ui| ui.horizontal(|var ui| {
            ui.label("Notes")
            ui.from_right(|var ui| {
                if ui.button("\u{d7}").clicked { ui.quit() }
                if ui.button("\u{25a1}").clicked { ui.set_state(if ui.is_maximized() { State.Restored } else { State.Maximized }) }
                if ui.button("\u{2013}").clicked { ui.set_state(State.Minimized) }
            })
        }))
    }, margin: 0.0)
    ui.panel_center(|var ui| ui.label("Text"))
}, frame: false, smallest: (320.0, 200.0)).unwrap()
```

`is_maximized()`, `is_minimized()` and `is_full_screen()` say how the window is now, also when the system or a key of the desktop changed it, and
`screen()` is the size of the screen that it is on, in points. A window is never opened larger than the screen.

**Keys and the rest.** `shortcut("Ctrl+Shift+P")` says whether this was typed; `Ctrl` is the Command key on macOS.
`key(name)`, `modifiers()`, `pointer()`, `pointer_down()`, `is_typing()`, `dropped()` (files), `copy(text)`, `clipboard()`,
`set_title`, `set_state`, `set_cursor`, `focus(response)`, `selection(response)` and `select(response, from, to)` for
texts, `scroll_to(rect)`, `carry(response, what)`, `carrying()` and `drop_on(rect)` to move things with the pointer, `has_menu()` and `close_menu()` for the menus that are open, `again(after)` to be
called again, `quit()`, and `closing` with `keep_open()` to ask before the window closes. After a click, a key or the like the function
is called once more by itself, so that what it draws before a button also shows what the button changed.
`theme` has all colors and sizes; `dark_theme()` and `light_theme()` make the two that there are. `zoom` makes everything
larger. The fonts are those of the system, or the files that `use_fonts(family, files)` names, the best first, each with its place in the
file; the family is `Text`, `Bold`, `Code` or `Emoji`.

A click with the right button on a text that can be changed opens a menu for Cut, Copy, Paste and Select all, unless the program gives the text a
`context_menu`. `ui.edit_menu` has these four words, for programs in other languages.

**Fingers.** A program does nothing for them. What a finger wants is clear only after a moment, and until then nothing happens:

| What a finger does | What it means |
|---|---|
| It taps. | A click. Two taps soon after each other are a double click. |
| It moves by more than 8 points. | It scrolls what is under it. When it lets go, that goes on and gets slower until it stops. A finger that touches what still moves only stops it, and one beside it taps as always. In things like a slider or the edge of a panel it moves those. |
| It stays for half a second. | A click with the right button. In a text it chooses the word, which it can then make longer, and the click comes when it lets go. What `carry` moves goes along if the finger moves now. |
| It taps in a text, or chooses one. | Round handles below the text move the cursor and the ends of what is chosen. |
| Two fingers move. | They scroll, and `pinch()` says how much larger they make something. |

A pen does what a finger does. A palm that Android notices does nothing.

| Method | Meaning |
|---|---|
| `drags(response, sideways, up_down)` | A finger that starts on this `area` drags it in these directions, and does not scroll what is around it. Without it a finger drags only where nothing scrolls. A mouse always drags. |
| `pinch()` | How much larger two fingers, or Ctrl and the wheel, make something in this step; `1.0` is no change. It happens at `pointer()`. In a program that calls it, the wheel with Ctrl does not scroll. |
| `touches()` | All fingers on the window, each a `Touch { finger, x, y }`, for a program that needs more than this. |
| `is_touch()` | Whether the last one who used the window was a finger. Then a program can make things larger, and show what else is only there when the pointer is above. |

```rust
import std.gui

var size = 100.0
gui.run("Map", |var ui| {
    let map = ui.area(ui.available().w, 300.0)
    ui.drags(map)
    size *= ui.pinch()
    ui.paint_circle(map.rect.center().0, map.rect.center().1, size, ui.theme.accent)
}).unwrap()
```

Windows, Linux and macOS still tell programs of a finger as if it were a mouse. On Android the fingers are real.

**Phones and tablets.** `cm build --android` makes an app of a program with a window (§14). The program is the same as on a computer, and the library does what is
different there (decision [D-118](DECISIONS.md#d-118-on-android-the-window-is-what-nothing-covers--provisional)):

- The window is the part of the screen that no bar, camera or keyboard covers. It has the size that it has: `width`, `height`, `frame`, `smallest`, `maximized` and
  `icon` of `run` say nothing there. When the keyboard comes or the phone is turned, it changes its size, and a text that is being written stays in sight.
  `set_state(State.FullScreen)` takes the bars away.
- Letters, buttons and gaps of the two themes are larger, for fingers. A row made with `wrapped` puts a `group` or `framed` part into the next row if it does not fit.
- The keyboard of the phone suggests and corrects words in `edit` and `edit_lines`, not in `edit_code`, and it does not remember what is written with `secret`.
  A finger that stays on a text that can be changed opens its menu above the line, where it covers nothing that was chosen. Without room there it comes below.
- The button that goes back is the key `Escape`. It closes menus, and a program that asks for `key("Escape")` or `shortcut("Escape")` gets it. If nobody asks, it leaves
  the app, which goes on behind the others. (`std.window` calls this key `Back`.)
- An app that is behind the others is not drawn and needs no time. Android can end it there at any moment without asking, so a program keeps what matters in a file as soon as it changes.
- The current folder and `HOME` are the folder of the app, which other apps do not see. It goes when somebody uninstalls the app.
- What the program prints is in the log of Android, which `adb logcat -s CM` shows. A panic is shown on the screen.

A part that draws its text itself (`typed`) gets single letters from the keyboard of a phone. With `typed_in(line, cursor, code)`, called after `typed`, it says which line the
cursor is in, and at which byte. Then the keyboard finishes and corrects words too. The keys `Before` and `After`, which it can press for that, move the cursor by one character. If it wants something gone, it marks that with Shift and `Before`, and then
comes one `Backspace`: so exactly that is gone, however many characters `Backspace` takes otherwise.

Only the thread that called `run` uses the window. Another one gives its results through a channel or a `Shared` (§9.11)
and calls `gui.wake()`.

**For those who cannot see the window.** On Linux and Windows, programs that read the screen aloud (Orca, Narrator, NVDA) find out what is in a window and can
use it (decision [D-136](DECISIONS.md#d-136-a-window-tells-what-is-in-it--provisional)). Everything of `std.gui` says what it is by itself, and everything can be reached with the keyboard: Tab goes on, Enter, Space or the right arrow opens a
menu or a list, the arrows, Home and End go through it, Enter takes one, and Escape closes it. A program helps in a few places:

- A field is called like the `label` right before it, and something with a `tooltip` but no text like the tooltip. `describe(response, role, name)` gives another name, as for a button
  that only has a picture. It also says what something is that the program draws itself in an `area`, with `value`, `on`, `chosen`, `open`, `level`, `place` and `count` if they fit. The roles are those of `std.window.Role`.
- `describe_text(response, name, text, anchor, cursor, lines)` is for a text that the program draws itself. `lines` has the lines in sight, each with its first byte, its end and its place.
- `asked(response)` gives what somebody wants from such a part, as `Ask.Select(from, to)`. A click comes as `clicked`.
- `grouped(Role.List, name, |var ui| …)` holds parts together. `say(text)` reads a message aloud, as for how something went, and `urgent: true` does not let it wait.
- `ui.close_name` is what the button is called that closes a window in the window.

Nothing of it takes time if nobody listens. `ui.reads` says whether somebody does.

**Tests.** `Ui.new(width, height, scale)` has no window. `frame(events, content)` gives it what a person does, and
`pixels()` is what it shows. The events are those of `std.window`, such as `Event.Button { button, down, x, y }`, or
`Event.Touch { finger, how, x, y }` for a finger, where `how` is `Finger.Down`, `Moved`, `Up`, or `Lost` if the system took it for itself.
With `ui.reads = true`, `ui.parts` has what a program that reads the screen would get, and `Event.Asked { part, what }` is what it asks for.

**Choosing files.** On computers, `import std.dialog` shows the windows of the system for it: `open(title, folder, types)` and
`save(title, folder, name, types)` and `choose_folder(title, folder)` give a `Result<Option<String>, String>` with the
path, or `None` if the person chose nothing, and `open_several(title, folder, types)` gives all paths. `types` has names
and ends of files: `[("Pictures", ["png", "jpg"])]`. They wait until the person is done. On Linux they need `zenity` or
`kdialog`, which most desktops have. On Android they give an `Err`.

**The parts below.** `std.gui` is made of modules that can be used alone:

- `std.window`: `Window.open(title, width, height, shown, software, frame, name)`, `events(wait)`, the clipboard, the cursor, `follow()` for a title bar, `compose_at(x, y)`
  for the place of what is typed with an input method, and pictures made of triangles: `draw(picture)` with the graphics hardware (OpenGL 2 or newer), or `render(...)` in the
  program itself and `show(...)`. `take_text(field, line, cursor, writing, one_line, again)` is for the keyboard of a phone. A `Picture` has `Vertex`es and `Batch`es of them, and its textures come from `set_texture` and go with `forget_texture`. `has_gpu()` says whether there is such hardware; `std.gui` works with both.
  `tell(parts, before)` says what is in the window for programs that read the screen, if `has_reader()`, and `say(text, urgent)` reads something aloud.
- `std.font`: `Font.open(path, index)` and `Font.parse(bytes, index)` read TrueType and OpenType files, with `letter`,
  `advance`, `kerning`, `outline` and `draw`. `with_weight(700)` gives the bold letters of a file with several weights, and leaves other fonts as they
  are. `variant(character, chooser)` is the letter for a character whose form another one chooses, as in some Japanese names, or 0. `has_table(name)` and
  `table(name)` are for what CM does not read. `system_fonts(family)` lists files of the system. `window.font_for(text)` is the one that Android takes for a text.
- `std.emoji`: `paint(font, letter, size, color)` gives a letter in color as `Painted { left, top, image }`, or `None` if the font has it in one color.
  `has_color(font)` says whether it has any others. The fonts can have pictures (`CBDT` and `sbix`) or shapes with colors (`COLR`, both versions).
- `std.bidi`: `order(text, direction)` finds the order of a paragraph, given as the numbers of its characters. `Order` has `right` (whether it
  starts at the right), `levels`, and `line(start, end)` for the levels of one line of it; `visual(levels)` lists what is drawn from the left to
  the right, and `mirrored(character)` is `)` for `(`. `is_needed(character)` says whether a text with it needs any of this.
- `std.shape`: `Shaper.new(font).shape(text, start, end, script, right, joins)` gives the letters of a font for a part of a text with one script
  and one direction, as `Placed { letter, from, advance, dx, dy }` from the left to the right. `script_of(character)`, `is_mark(character)`, `belongs(before, character)` and
  `is_needed(character)` tell about characters. `end_of(text, start)` is where the next thing for a reader begins: after a letter with its marks, a
  flag or a whole emoji. `is_emoji(text, start, end)` says whether what is between them is a picture in color, and `is_flag(character)` is for the letters of which two are a flag.
- `std.math`: `PI`, `E`, `floor`, `ceil`, `round`, `trunc`, `sqrt`, `cbrt`, `hypot`, `pow`, `exp`, `log`, `log2`, `log10`, `sin`, `cos`, `tan`, `asin`, `acos`,
  `atan`, `atan2`, `abs`, `copysign`, `is_nan` and `is_finite` for `Float`, and `min`, `max` and `clamp` for all that can be compared.

**Limits.** Windows work on Windows, Linux (X11, also through XWayland), macOS, and Android from version 8 on with 64 bits. On Android there is one window at a time. The scripts whose letters are put together are Arabic (also for Persian and Urdu), Hebrew, Devanagari (Hindi, Marathi, Nepali), Latin, Greek and
Cyrillic. Other scripts of India and of Southeast Asia are shown letter by letter, which is not how they should be. Fonts whose rules
have only the form of Apple do not join their letters. Of the fonts for emoji, those that have only SVG files in them are not read, and on macOS some emoji of several characters are shown as several pictures.
On Android 8 and 9, letters that are in none of the usual fonts are empty boxes. On macOS and Android, programs that read the screen aloud see nothing. On macOS the content changes size when the
person lets go of the edge of the window.

## 9.20 Dates, times and zones

`import std.time` (decision [D-095](DECISIONS.md#d-095-time-zones-come-from-the-system--provisional)). A moment is
an `Int` of milliseconds since the start of 1970 in UTC, as `time.now()` gives it. A `DateTime` is a moment as it is read in
a zone.

```rust
import std.time

let now = time.local_now()                      // in the zone of the system
print(now.format("%a %Y-%m-%d %H:%M"))          // Sun 2026-12-20 09:05
let tokyo = time.zone("Asia/Tokyo")?            // an IANA name
print(now.in_zone(tokyo))                       // 2026-12-20T18:05:07.123+09:00, ISO 8601
let meeting = tokyo.date(2027, 1, 15, 10, 30)   // the clocks of Tokyo show this
let d = time.parse_iso("2026-12-20T10:30:00+01:00")?
print(meeting.since(d))                         // 640h0m0s
print(time.hours(1).plus(time.minutes(30)))     // 1h30m0s
```

- **Zones.** `time.zone(name)` gives a `Result<Zone, String>`, `time.local()` the zone of the system (`TZ` if it is
  set; UTC if it cannot be known), `time.utc()` UTC, and `time.fixed(seconds)` an offset that never changes. A `Zone`
  has `name`, `offset_at(millis)`, `now()`, `at(millis)` and `date(year, month, day, hour, minute, second, nano)`; the
  parts after `day` can be left out. `time.local_now()` and `time.utc_now()` are the moment now in two of them.
- **Where the rules come from.** The files of the IANA database on Linux and macOS (`/usr/share/zoneinfo`) and Android
  (its `tzdata` file), with the rule after their last change, so dates far ahead work too; the folder of `TZDIR` first if
  it is set. On Windows, the ICU of the system (Windows 10 1903 and later), or `TZDIR`. The program carries no data,
  and it gets the changes that the system gets.
- **The hour that the clocks skip or repeat.** `date` reads a time that is skipped with the offset before, so it falls
  after the change (`02:30` becomes `03:30`); a time that comes twice is the first one.
- **`DateTime`** has the fields `year`, `month`, `day`, `hour`, `minute`, `second`, `nano`, `offset` (seconds ahead of
  UTC) and `zone`, and the methods `millis()`, `unix()`, `in_zone(z)`, `to_utc()`, `to_local()`, `add(duration)`,
  `add_days(n)` and `add_months(n)` (the same time of day on the calendar), `since(other)`, `is_before`, `is_after`,
  `same_moment`, `weekday()` (1 for Monday to 7), `day_of_year()`, `start_of_day()`, `iso()` and `format(pattern)`. It prints
  as `iso()`.
- **`format`** takes the patterns of `strftime`: `%Y %y %m %d %e %H %I %p %M %S %f %3f %6f %j %u %a %A %b %B %z %:z %Z %s
  %F %T %R %%`, and `%-d` and the like without zeros. The names of days and months are English.
- **`time.parse_iso(text, zone)`** reads ISO 8601 and RFC 3339: a date, a time with `T` or a space, a fraction of a
  second, `Z` or an offset, and the forms without `-` and `:`. Text without an offset is read in `zone`, UTC if it is
  left out.
- **`Duration`** is exact to the nanosecond: `time.nanos`, `micros`, `millis`, `seconds`, `seconds_f`, `minutes`, `hours`
  and `days` make one, and it has `total_millis()`, `total_seconds()`,
  `total_minutes()`, `total_hours()` and `total_days()` for the whole ones in it, `as_seconds()`, `plus`, `minus`, `times`, `<`, and prints
  like `1h2m3.5s` or `250ms`.
- `time.is_leap(year)` and `time.month_days(year, month)` are there for the calendar, which is the Gregorian one for all years.
- `time.now()`, `time.ticks()` and `time.measure(work)` are as before: milliseconds of the clock, nanoseconds that never
  go back, and how long a function takes.

## 9.21 Pictures

`import std.image` reads pictures from files (decision [D-113](DECISIONS.md#d-113-pictures-are-read-by-cm-itself--provisional)): PNG, JPEG, GIF, BMP
and ICO, and icons in SVG. It writes PNG.

```rust
import std.image

let photo = image.open("photo.jpg")?
let small = image.resized(photo, 320, 240)
image.save("small.png", small)?
let icon = image.svg(read_file("rust.svg")?, 32, 32)?
print("{photo.width} x {photo.height}, {icon.pixels.len()}")
```

An `Image` has `width`, `height` and `pixels: UInt32[]`, row by row from the top, as `window.rgba` makes them: red is the lowest 8 bits, then green, blue
and how much the pixel covers, and the colors are already weaker by that. So `ui.add_image(i.width, i.height, i.pixels)` puts one into a window.

| | |
|---|---|
| `open(path, most)`, `read(bytes, most) -> Result<Image, String>` | The picture. Of a moving one it is the first, and of an icon the largest. `most` is how many pixels it can have, 134 million if it is left out. |
| `frames(bytes, most) -> Result<Frame[], String>` | All pictures of a GIF that moves, each with `image` and `milliseconds`. Other files give one. |
| `size_of(bytes) -> Result<(Int, Int), String>` | The width and the height, without reading the rest. |
| `kind_of(bytes) -> Option<Kind>` | `Png`, `Jpeg`, `Gif`, `Bmp` or `Ico`, by the first bytes. |
| `svg(text, width, height) -> Result<Image, String>` | An icon, drawn in this size. It keeps its shape and is in the middle. |
| `resized(image, width, height, quality) -> Image` | In another size. `quality` is `Smooth` if it is left out, `Sharp` for icons and text, or `Nearest`. |
| `png(image) -> UInt8[]`, `save(path, image) -> Result<Void, String>` | As a PNG file. |

- **What it reads.** All kinds of PNG; JPEG with 8 bits in one round or in several, in gray, color and for printing, turned as the camera wrote it; GIF; BMP
  with all its numbers of bits, also packed; ICO and CUR. Not read are WebP, TIFF, AVIF, and JPEG with 12 bits or with another code than Huffman's. Color profiles
  are ignored.
- **Broken files** give an `Err`. A JPEG and a moving GIF that end too early give what is there. A size that a file only claims takes no memory.
- **SVG.** `std.svg` draws shapes, lines with ends, corners and dashes, colors, gradients, groups, `clipPath`, `mask`, `use`, `symbol`, simple style sheets and
  `mix-blend-mode` with all its ways. It leaves out text, filters, patterns, markers, pictures inside, and what moves; `svg.left_out(text)` lists what a file has of
  these. `svg.size_of(text)` is the size that the file says.

## 9.22 Packed bytes

`import std.deflate` makes bytes smaller and brings them back, as in zip and gzip files, PNG pictures and pages from the web.

```rust
import std.deflate
import std.deflate.{Form}

let packed = deflate.deflate("again and again and again".bytes(), Form.Gzip)
print(String.from_bytes(deflate.inflate(packed, Form.Gzip)?).unwrap_or("?"))
```

- `deflate(bytes, form, effort) -> UInt8[]`: `form` is what is around the bytes, `Zlib` if it is left out, `Gzip`, or nothing with `Raw`. `effort` is from
  1 (quick) to 9 (small), and 6 if it is left out.
- `inflate(bytes, form, most) -> Result<UInt8[], String>`: it is an error if there would be more than `most` bytes, which is a gigabyte if it is left out. A
  small file can become very large, so a program that knows how much it wants should say it.
- `crc32(bytes, before)` and `adler32(bytes)` are the sums by which such files are checked.

## 10. Statements

```rust
if x > 0 {
    print("positive")
} else if x < 0 {
    print("negative")
} else {
    print("zero")
}

while n > 0 { n = n - 1 }

loop {
    if done() { break }
}

for i in 0..10 { }          // 0 to 9
for i in 1..=10 { }         // 1 to 10
for name in names { }       // each element of an array
```

- Conditions must be `Bool`. Parentheses are not required.
- `for` iterates over an `Int` range, an array, a `Map` or a `Set` (§10.1). The loop variable is immutable. Range bounds
  are evaluated once; an array is iterated as it was when the loop started (changing it inside
  the loop does not affect the iteration).
- `break` and `continue` apply to the innermost loop, or to the one with the label they name. They cannot
  leave a closure. A label is a name before a loop (decision
  [D-039](DECISIONS.md#d-039-loops-can-have-labels--provisional)):

  ```rust
  rows: for row in grid {
      for cell in row {
          if cell < 0 { continue rows }
          if cell == wanted { break rows }
      }
  }
  ```

  A loop cannot have the label of a loop around it. Labels are apart from variables, so both may use a name.
- Assignment forms: `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, `>>=`.
  The target is a `var` binding, or a field or element path rooted in one (`grid[i][j] = 0`).
- An expression statement must be a call; other expressions as statements are errors (except as
  the final result of a function body).

### 10.1 Loops over arrays and collections

```rust
for (name, age) in ages { print("{name}: {age}") }     // a Map: its keys with their values
for word in seen { print(word) }                       // a Set
for (x, y) in points { print(x + y) }                  // an array of tuples
```

- A `Map<K, V>` gives its entries as tuples `(K, V)`, and a `Set<T>` its items, in insertion order.
  `map.entries()` gives the same entries as an array.
- The loop variable can be a pattern that always matches (§10.5).

### 10.2 `match`

```rust
match shape {
    Circle(r) => print("circle {r}")
    Rect(w, h) if w == h => print("square")
    Rect(w, _) => print("rectangle {w} wide")
    Empty => {
        print("nothing")
    }
}

match n {
    0 => print("zero")
    -1 => print("minus one")
    x if x > 100 => print("big: {x}")
    _ => print("other")
}
```

- `match` is a statement, or a value (§10.3). It can match `Int`, `Float`, `String`, `Bool`, enum, struct,
  tuple and array values.
- Each arm is `pattern [if guard] => body`. A guard is a condition, which may take more values apart with
  `let` (§10.4): `name if let Some(age) = find(name) && age > 17 => ...`. The body is a block or a single statement. Arms are
  separated by newlines or commas.
- Patterns:

  | Pattern | Matches |
  |---|---|
  | `_` | anything |
  | `name` | anything, and binds it to `name` (immutable) |
  | `42`, `-1`, `2.5`, `"text"`, `true` | that value |
  | `LIMIT`, `config.LIMIT` | the value of that constant |
  | `Variant`, `Enum.Variant` | that variant (without values) |
  | `1..=9`, `0..10`, `..=0`, `10..` | an integer in that range; the ends are integer literals or constants |
  | `Variant(p, q)` | that variant, when its values match the patterns inside |
  | `Variant { w, h: p, .. }` | that variant with named fields: `w` binds the field `w`, and `h: p` matches the field `h` with `p` |
  | `Point { x, y: p, .. }` | a struct, by its fields in the same way |
  | `(p, q)` | a tuple, when its values match |
  | `[]`, `[p, q]` | an array of exactly that many elements that match |
  | `[p, ..]`, `[.., p]`, `[p, .., q]` | an array of at least that many, by its first and last elements |
  | `[p, ..rest]` | the same, and binds the elements in between to `rest`, an array |
  | `name @ p` | what `p` matches, and binds the whole value to `name` |
  | `p \| q` | what either pattern matches |

  Patterns can be nested to any depth: `Some((0, name))`, `Add(Num(0), e) | Add(e, Num(0))`.
- A bare name that is a variant of the matched enum matches that variant, and one that is a constant
  matches its value; any other bare name is a binding.
- `name @ p | q` is `(name @ p) | q`; write `name @ (p | q)` to name what either matches.
- `..rest` takes the same short time for any length: it shares the elements of the matched array until one of the
  two changes. The whole array stays in memory as long as `rest` does.
- A pattern with fields names all of them, or ends with `..` to leave some out.
- The alternatives of `p | q` bind the same names with the same types. The first one that matches
  gives the values.
- The arms are tried in order; the first matching arm whose guard is `true` runs.
- A `match` must be **exhaustive**: every possible value must match an arm without a guard. The error
  shows a value that none does, such as ``missing `Some(None)` ``. `Float` values and `String`s can only be
  covered by `_` or a name. Array patterns cover an array type when every length is covered, as `[]` and
  `[first, ..]` do.
- An arm that can never run, because earlier arms without a guard match everything it matches, is
  an error.
- `break` and `continue` in an arm apply to the enclosing loop.

### 10.3 `if` and `match` as values

`if` and `match` can be used where a value is expected (decision
[D-024](DECISIONS.md#d-024-blocks-have-values--provisional)):

```rust
let parity = if n % 2 == 0 { "even" } else { "odd" }

let word = match n {
    0 => "none"
    1 => "one"
    x if x < 0 => return "invalid"          // an arm may leave instead of giving a value
    _ => {
        let many = "many"
        "{many} ({n})"                       // a block's value is its last line
    }
}

fn area(s: Shape) -> Float {
    match s {                               // a function's last `match` or `if` is its result
        Circle(r) => 3.14 * r * r
        Square(w) => w * w
    }
}
```

- The value of a branch is its last line, which must be an expression. A branch may instead end
  with `return`, `break`, `continue` or `panic(...)`; then it gives no value.
- Every branch must give a value of the same type. An `if` used as a value needs an `else`.
- A `match` used as a value must be exhaustive, like any `match`.
- At the end of a function with a result type, a trailing `if` or `match` whose branches end in
  values is the function's result.

### 10.4 `if let` and `while let`

They run a block when a value matches a pattern, with the names it binds (decision
[D-035](DECISIONS.md#d-035-one-set-of-patterns-everywhere--provisional)):

```rust
if let Some(user) = find_user(id) {
    print(user.name)
} else {
    print("nobody")
}

while let Some(node) = current {
    total += node.value
    current = node.next
}

if let Some(n) = text.to_int() && n > 0 { print(n) }   // more conditions after `&&`

if a != b && let Some(x) = find(a) && let Some(y) = find(b) { print(x + y) }
```

- `if let` and `else if let` can be mixed with plain conditions in a chain. With an `else`, the
  chain can be used as a value (§10.3).
- Conditions and `let`s are joined with `&&`, in any order, and tried from left to right. Each can use the
  names before it. `||` between them needs parentheses, and those cannot hold a `let`.
- `while let` evaluates the value again before every round, and ends when it does not match.
- A pattern that always matches is an error, unless a condition follows: use a plain `let`.
- The names are immutable and exist only in the block (and in the conditions after `&&`).

### 10.5 Patterns in `let`, `for` and parameters

```rust
let (name, age) = person
let Point { x, .. } = p
var (count, log) = (0, "")                          // each name is a `var`
for (i, word) in pairs { print("{i} {word}") }
let names = pairs.map(|(_, word)| word)
fn add((a, b): (Int, Int)) -> Int => a + b
```

- Such a pattern must match every value of its type.
- `let ... else` takes one that may not match. The `else` block must leave, with `return`, `break`,
  `continue` or `panic(...)`; after it, the names are usable in the rest of the block:

  ```rust
  fn port(text: String) -> Result<Int, String> {
      let Some(n) = text.to_int() else {
          return Err("not a number: {text}")
      }
      Ok(n)
  }
  ```

- `const` takes only a name, and so do the parameters of a trait method without a body.

### 10.6 `defer`

`defer` says what to do when the block around it ends, whichever way it ends (decision
[D-069](DECISIONS.md#d-069-defer-runs-at-the-end-of-its-block--provisional)):

```rust
fn size_in_c(text: String) -> Result<Int, String> {
    let p = c.copy_text(text)
    defer c.free(p)                 // also when the next line leaves the function
    let n = measure(p)?
    Ok(n * 2)
}
```

- After `defer` comes one statement, or a block for several.
- It runs at the end of its block, after `return`, `break`, `continue` or `?` too. In a loop that is the end of each
  round. At the top level of a script it is the end of the program.
- Several run in reverse order: the last one first. One that was not reached does not run.
- It sees variables as they are when it runs, not as they were at the `defer`.
- The result of the block or of the `return` is ready before it runs, so it cannot change that.
- Nothing inside may leave it: no `return`, no `?`, and no `break` or `continue` for a loop around it.
- A `panic`, a runtime error and `exit` end the program without it. It does not run either when a panic ends a call of a library (§9.13).

Memory, files and everything else of CM is released without `defer` (§11.1). It is for what CM does not know about, like
memory from C.

## 11. Built-in functions

| Function | Meaning |
|---|---|
| `print(x)` | Writes `x` and a newline to standard output. `x`: an integer, `Float`, `Bool`, `String`, a `Printable` type (§9.7), or a tuple of these. |
| `input(prompt: String) -> String` | Writes `prompt`, reads one line from standard input (without the newline). At end of input returns `""`. |
| `len(x) -> Int` | Length of a `String` in bytes, or number of elements of an array. Also `x.len()`. |
| `push(list, value)` | Appends `value` to the array `list` (a `var` or part of one). Also `list.push(value)`. |
| `pop(list) -> T` | Removes and returns the last element of `list`; panics if it is empty. Also `list.pop()`. |
| `exit(code: Int)` | Ends the program with `code`. It never returns, as `panic`. |
| `assert(condition: Bool)`, `assert(condition, message: String)` | Panics if the condition does not hold (§11.3). |
| `panic(message: String)` | Stops the program with a runtime error (§12). It never returns, so it can end a function or a branch that must give a value, but it is not a value itself. |
| `Int`, `UInt8` and the other number types, `String` | Conversions (§3). |

## 11.1 Memory

Memory is managed automatically by reference counting (decision
[D-018](DECISIONS.md#d-018-memory-is-reference-counted--provisional)). A value is freed as soon as
nothing uses it any more; there is no garbage-collector pause. Running a program with the
environment variable `CM_LEAK_CHECK=1` prints the number of allocations still live at exit.

Recursive values of any depth are freed, compared with `==` or `<`, and used as keys without deep recursion
(decision [D-040](DECISIONS.md#d-040-deep-values-do-not-use-up-the-stack--provisional)). A function of the
program that calls itself for each level still uses the stack.

In a program that uses threads the counts are atomic. Other programs do not pay for that.

## 11.2 Files inside the program

`embed("file")` is the text of a file, read when the program is compiled (decision
[D-066](DECISIONS.md#d-066-embed-is-a-text-literal-in-another-file--provisional)). The program then needs the file no more:

```rust
const HELP = embed("help.txt")          // next to this CM file

print(HELP)
```

It is the same as a `String` literal with that text, so it can be a constant, a part of one, or a pattern. In the file,
`{` and `\` mean nothing special, and every byte is kept, also the ends of its lines. The name must be a literal
without `{...}`. Its path starts at the folder of the CM file. The file must be UTF-8.

`embed` is built in: a program cannot have a function or a variable of its own that is called with this name.

## 11.3 Tests

A `test` says what a part of the program must do. It stands at the top level of a file, also next to the functions that it
is about, and `cm test` runs it (decision [D-078](DECISIONS.md#d-078-tests-are-part-of-the-language--provisional)):

```rust
fn half(n: Int) -> Int { n / 2 }

test "half of an odd number" {
    assert(half(7) == 3)
}

test "no half of nothing" panics "division by zero" {
    print(half(1) / half(0))
}
```

- The body is that of a function without parameters. The test passes when it comes to its end.
- With `panics` it passes when it panics instead. A text after it must be in the message of the panic.
- The name is a literal without `{...}`. Two tests can have the same one.
- A test can use all that its file can, also what is not `pub`. `test` and `panics` are not reserved: they can still
  be names.
- `run`, `build` and `check` look for errors in tests, and leave them out of the program.

`assert(condition)` panics if the condition does not hold. If the condition is a comparison of two values, the message
shows both. The second argument is a text for the message, and is only evaluated when it is needed. `assert` is also for
programs: it is never left out.

```text
panic: assertion failed: after the first step
  left:  [1, 2]
  right: [1, 2, 3]
  at list.cm:10:5
```

Values are shown as they would be written, with the names of fields, and only the start of long ones.

`cm test` gets files and folders. It runs the tests of each file and of the modules that it imports; a folder stands for
the files directly in it that have tests. The statements at the top level of a file do not run. With words after `--`, only
the tests run that have one of them in the name.

```text
$ cm test shapes.cm
FAILED shapes.cm: area of a circle
  panic: assertion failed
    left:  3
    right: 4
    at shapes.cm:7:5
      assert(area(1) == 4)

shapes.cm: 12 passed, 1 failed
```

Several tests run at the same time, each in a copy of the program that others may have run in before. So a test that
panics or ends the program does not stop the others, but two tests should not write to the same file. A test has no input to read. What a test writes is
shown only if it fails. The exit code is 1 if a test fails or a file has errors.

## 12. Runtime errors

A panic writes `panic: <message>` and the source location (file, line, column; the file may be an
imported module) to standard error and ends the program
with exit code 101. In a library it can end only the call (§9.13). Causes: integer overflow, division by zero, invalid shift, failed conversion, array index out
of bounds, `pop` from an empty array, a deadlock (§9.11), a call of `panic`, an `assert` that does not hold (§11.3), `unwrap`, `expect` or `unwrap_err` on the
wrong variant (§9.4), and array and string methods given a position out of range (§9.8, §9.9), a null pointer, and text that
C cannot take or did not give (§9.13).

Below the location are the calls that led there, the last one first (decision [D-123](DECISIONS.md#d-123-a-panic-shows-the-calls-that-led-to-it--provisional)):

```text
panic: index 7 is out of bounds for an array of length 1
  at list.cm:3:24
  in third, called at list.cm:7:12
  in Report.lines, called at list.cm:12:5
  in main
```

`run`, `test`, `--quick` and `--debug` do that. A program from a plain `cm build` shows only the location, because knowing the calls costs up to a tenth of
its speed. With more than 17 calls, the ones in the middle are only counted. A thread starts its own list, and calls through C are not in it.

## 13. Not in CM 0.24

Reserved or drafted, but rejected by the 0.24 compiler: classes, generic traits, associated types,
wildcard imports (`import a.*`), `module` declarations, re-exports (`pub import`), written type arguments in calls (`f<Int>(x)`), default type
arguments, bounds on structs and enums, map and set literals, fixed-size arrays, `T?` types
and `null`, loops as values, string indexing, kept closures that change what they capture, exceptions,
`async`/`await`, macros, `comptime`, `unsafe`, `Char`, `++`/`--`.

For the system (§9.12, §9.17): connections with UDP, with sockets that are files, and with encryption.

For windows (§9.19): programs that read the screen on macOS and Android, and on Android other apps' files and work in the background. For pictures (§9.21): WebP, TIFF, and the text and filters of SVG.

For C libraries (§9.13): variables of a C library such as `errno`, functions that C returns, arrays inside structs, unions,
closures with variables as functions for C, and tuples, maps, sets and functions in functions that C calls by name.

## 14. Toolchain

```text
cm run <file.cm> [-- args…]     build and run
cm build <file.cm> [-o out]     build a native executable, or an app with --android
cm check <file.cm>              check only, no output file
cm test <file.cm>... [-- words] run the tests in the files (§11.3)
cm fmt <file.cm>...             write the files in the usual form
cm add <address>[@1.2.0]        use a package (§1.3)
cm remove <name>...             use it no more
cm update [<name>...]           go to newer versions of packages
cm packages [--copy]            the packages that the program uses
cm emit-c <file.cm> [-o out.c]  write the generated C
cm lsp                          errors, names, uses, completion and renames for editors
cm doctor                       check that CM can build programs here
cm version                      the version of CM
```

`run`, `build` and `check` need only the main file: the files it imports are found automatically (§1.2).

`cm lsp` speaks the Language Server Protocol with an editor (decisions
[D-087](DECISIONS.md#d-087-the-language-server-is-a-command-of-the-compiler--provisional) and
[D-093](DECISIONS.md#d-093-the-language-server-shows-what-a-name-is-and-where-it-is-declared--provisional) and
[D-096](DECISIONS.md#d-096-the-language-server-completes-renames-and-finds-uses--provisional)). It tells the
editor about errors while a program is written, in all files of the program, also before they are saved. With the pointer
on a name, it shows what the name is: the type of a local (`let total: Int`), or the declaration of a function, a type,
a field, a variant, a trait, a constant or a module, with the comments right above it. It also tells where that is declared.
Inside a generic function, a value shows the type parameter, `T`. What is never used is told apart from errors, so that an editor can show it paler, and
`Format document` does what `cm fmt` does.

Where the cursor is, it offers what can be written: after `value.` the fields and methods of its type, after `Type.` the
variants and the functions of the type, after `module.` what the module makes public, and elsewhere the locals in scope,
the items of the module and of the prelude, what is imported, the built-in functions and types, `Some`, `None`, `Ok` and
`Err`, and the keywords. Where a type is written, it offers types, traits, modules and type parameters; in a pattern, the
variants of the type that is matched; in `Point { }`, the fields that are not given yet; in a call, the parameters that can
still be named (`times:`); in `import`, modules and what they make public; after `@`, the attributes. The line can be
unfinished: `if tot`, `f(a, tot` and `print("{tot` are checked with what they still need, such as `{ }` or `)`. Nothing is
offered in comments, in the text of a string, and for the name of something new (`let tot`). It lists where a name is used, in all files of the program. It shows the type of each
name declared without one, such as `let total = 0`, after the name. It renames a name in all files of the program: a
method of a trait is renamed with the methods that implement it, a parameter with the calls that name it (`pad(times: 3)`),
and `Point { x }` becomes `Point { x: y }` when the local is renamed. A name that `import … as name` gives is renamed in its
file only. It refuses a rename that would make an error or change what another name stands for, a module (which is named
after its file), `main`, a function that has the same name in C, and the names that come with the language. A field or a
variant of a type with JSON or TOML has the same name in that text: after a rename, `@name("old")` keeps the old one there.

**Warnings.** `check` and `build` tell what a program without errors has and never uses (decision
[D-124](DECISIONS.md#d-124-what-is-never-used-is-a-warning--provisional)): variables, imports, constants, functions, methods and types without `pub`, and code after a
`return`, `break`, `continue` or a call that never comes back. A function that only calls itself is not used. Not told are parameters, methods of a trait, functions with
`@export`, everything that is `pub`, and names that start with `_`. An import that nothing
names counts as used if its file gives types of other files methods or a trait that the program uses: without it, they are gone.
A warning does not change the exit code.

**`cm fmt`** writes files, or all `.cm` files of a folder and the folders in it, in the usual form (decision [D-125](DECISIONS.md#d-125-cm-fmt-changes-only-the-space-between-tokens--provisional)):
four spaces for each level, one space around operators and after commas, none inside `( )` and `[ ]`, one inside `{ }`, and at most one empty line. A line that goes on with the one
before it is one level deeper. Where lines end stays as written, and so do comments, and texts with everything in them. Files and folders whose names start with a dot are left out of a folder, and a file with errors
stays as it is. There is nothing to set. `cm fmt --check` changes nothing: it lists the files that would change, and ends with 1 if there are any.

**Packages** (§1.3). These commands work on the `cm.toml` of the folder where they run, or of one above, and write its `cm.lock`.

- `cm add` takes the newest version of a repository, the one after `@`, or a folder. `--as <name>` gives the package another name in this program. It tells what comes with it, and what the package can do: read or write files, use the
  network, start programs, read the environment, and whether it has C, which can do anything. That is read from its files, and a package cannot hide it without C. `cm add` with the version that is there already takes the code that the tag has now.
- `cm update` goes to the newest version with the same first number, and tells what the new one can do besides. A newer first number is only mentioned.
- `cm packages` lists all packages of the program, also those that others use, with version, address, license and what they can do.
- `cm packages --copy` puts them into the folder `packages` beside the `cm.toml`. They are taken from there, so the program can be built without a network. Changes in them are an error. `cm fmt` and `cm test` leave them out of a folder.

`cm lsp` fetches nothing and does not write `cm.lock`: opening a folder should not run anything. What is in a package is shown, completed and found, but not renamed.

`cm run` keeps the program it built, in a folder of the user, and uses it again while the program, its imports and
the compiler are the same (decision [D-053](DECISIONS.md#d-053-cm-run-keeps-what-it-builds--provisional)). `CM_CACHE`
names another folder; when it is empty, nothing is kept. Fetched packages are in the same folder, in `packages`.

**Large programs are built in parts**, as many at the same time as the computer has processors, and a part that did not change
is not compiled again (decision [D-085](DECISIONS.md#d-085-large-programs-are-built-in-parts--provisional)). The parts are kept in
the same folder as programs, for 30 days after their last use. A large program is one with more than about 400 KB of C, or
1,500 lines of CM. It runs up to about 10% slower than from one file, because functions of one part are not built into another unless
they are small.

Option `--quick` of `build`, `run` and `test` leaves out the optimization. The build takes a quarter of the time or less, and the
program runs several times slower. It is for trying changes.

Option `--debug` of the same commands is like `--quick`, and also tells a debugger such as `gdb`, `lldb` or that of Visual Studio which line of which `.cm` file runs. It can stop at those lines, go on by single lines
and show the calls. A variable `total` is called `v12_total` there, with a number that tells apart variables with the same name, and values look as they do in C. On Windows there is a file `.pdb` next to the program, and on macOS a folder
`.dSYM`.

Option `-L <folder>` says where to look for the libraries of `@link` (§9.13), besides where the C compiler looks; it
can be repeated. `cm run` also lets the program find its shared libraries there. Programs linked with files are linked
every time.

Option `--window` of `cm build` makes a program for Windows that opens no console, which a program with windows does not
need (§9.19). Elsewhere it changes nothing. Without it, a console that Windows opened only for the program closes when the
first window opens.

Option `--lib` makes a library of the functions with `@export("C")` (§9.13) and not a program. The main file has no statements that
run, and its `main`, if it has one, is not used. `cm build --lib notes.cm` makes `libnotes.so`, `libnotes.dylib` or `notes.dll`, from
which only those functions can be seen, and `notes.h` next to it. `cm emit-c --lib notes.cm` writes `notes.c` and `notes.h`, for a
program that compiles the library into itself: a Rust program does that with the crate `cc`. If it catches panics, it compiles that C with
`-fexceptions` (§9.13). With GCC it adds `-std=c11` or `-ffp-contract=off`, or else numbers may round in another way (§5.2). `cm check --lib` only checks it.

**Option `--android`** of `cm build` makes an app for Android: `cm build --android notes.cm` writes `notes.apk`, which can be copied to a phone and
installed there, or from a computer with `adb install -r notes.apk` (decision [D-119](DECISIONS.md#d-119-cm-packs-an-app-itself--provisional)). The program needs a window (§9.19). What an app is besides its program can
be in a file next to it, `notes.android.json`. All of it can be left out:

```json
{
    "name": "Notes",
    "id": "org.example.notes",
    "version": "1.2.0",
    "icon": "notes.png",
    "background": "#204060",
    "permissions": ["INTERNET"],
    "abis": ["arm64-v8a"]
}
```

| | Meaning | Without it |
|---|---|---|
| `name` | What stands below the icon. | The name of the file: `notes` |
| `id` | What tells apps apart. Two apps with one `id` cannot be on a phone, so an app for others should have its own. | `cm.app.notes` |
| `version` | Up to three numbers. A phone takes no older version in place of a newer one. | `1.0` |
| `icon` | A square PNG picture, best of 432 pixels or more. The phone cuts it to its own shape, often a circle. | The icon of Android |
| `background` | The color behind an icon that has parts to see through. | White |
| `permissions` | What the app may do. A program that uses `std.net` needs `INTERNET`. Those that a person has to agree to while the app runs, like the camera, are not given by this alone. | None |
| `abis` | The kinds of processors: `arm64-v8a` for phones and tablets, `x86_64` for the emulator on a computer. The library is in the app once for each. | `arm64-v8a` |

It needs the Android SDK with an NDK, build tools and a platform from Android 14 on, and Java. Android Studio brings all of them. CM looks where that puts them, or
where `ANDROID_HOME`, `ANDROID_NDK_HOME` and `JAVA_HOME` say. `cm doctor` says what is missing.

An app is signed, and a phone takes a new version only with the key of the old one. The key is the one that Android's own tools use for trying out, `.android/debug.keystore` in
the folder of the user, and CM makes it if there is none. Whoever loses it has to uninstall the app before the next version can be installed. To give an app to a store, sign it again with a key for that.

With `-o libnotes.so` only the library of the app is made, for an app that is put together in another way: `System.loadLibrary` loads it, and it works with the classes
`cm.app.CmActivity` and `cm.app.CmTyping`, which are in the repository of CM. `--android --lib` makes a library of the functions with `@export("C")` for Android. `run` and
`test` do not take `--android`. With `check` and `emit-c` it only chooses what `@link` takes (§9.13).

Option `--message-format=json` prints diagnostics as one JSON object per line, with `error` or `warning` as `severity`.
`CM_CC` selects the C compiler; otherwise it is the one that came with CM (`cc/bin/clang` in the folder of the program
`cm`), or the first that works of `clang`, `gcc`, `cc` and, on Windows, the newest Visual Studio. `cm doctor` says
which one it is, builds a program with it, and says how to get one if there is none, and whether apps for Android can be built. `CM_CC=cl` asks for Visual Studio.

Exit codes: `0` success, `1` compile errors, `2` usage or toolchain error; `cm run` returns the
program's own exit code.
