# CM 0.1 Core Language

**Status:** Superseded by [`CM-0.2-SPEC.md`](CM-0.2-SPEC.md); kept as the record of CM 0.1
**Version:** 0.1.0
**Based on:** *CM Grammar Specification* 0.1.0-draft, *CM Language Tutorial: Basics*, and
[`DECISIONS.md`](DECISIONS.md)

This document defines the small subset of CM that the 0.1 compiler accepts. Everything here is
implemented and tested. Anything not described here is **not** part of CM 0.1, even if the grammar
draft reserves syntax for it. The compiler rejects such constructs with a diagnostic.

## 1. Programs and files

A CM 0.1 program is one source file with the extension `.cm`, encoded in UTF-8.

A file contains, in any order:

- Function declarations (`fn`).
- Struct declarations (`struct`).
- Constant declarations (`const`).
- Executable statements, including `let` and `var` (only if the file has no `fn main`).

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

Functions, structs and top-level constants can be used before the point where they are declared.
Top-level `let` and `var` belong to the script and are not visible inside functions.

## 2. Lexical structure

### 2.1 Comments

```rust
// line comment
/// documentation comment (treated as a comment in 0.1)
/* block comment, not nested */
```

### 2.2 Identifiers

`[A-Za-z_][A-Za-z0-9_]*`. Case-sensitive. `_` alone is reserved.

### 2.3 Keywords

Reserved in 0.1 (some are reserved for future use):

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
| Float | `3.14`, `1.0e-9`, `2E10` |
| Boolean | `true`, `false` |
| String | `"text"`, `"Hello, {name}"` |

A float needs a digit on both sides of `.` (`1.` and `.5` are not floats).

String escapes: `\n`, `\t`, `\r`, `\0`, `\\`, `\"`, `\{`, `\}`. A `{` starts an interpolated
expression, closed by the matching `}` (§5.6).

### 2.5 Statement termination

A statement ends at `;`, or at a newline under the rules of
[D-009](DECISIONS.md#d-009-statement-terminators--owner-semicolons-provisional-newline-rules): a newline ends a statement when the
line's last token is an identifier, a literal, `)`, `]`, `}`, `return`, `break` or `continue`,
and the newline is not inside `( )` or `[ ]`.

## 3. Types

| Type | Meaning |
|---|---|
| `Int` | Signed 64-bit integer. |
| `Float` | 64-bit IEEE 754 floating point. |
| `Bool` | `true` or `false`. |
| `String` | Immutable UTF-8 text. |
| `Void` | No value. Only as a function result. |
| *StructName* | A user-defined struct (§6). |

There are no implicit conversions. Explicit conversions:

| Call | Accepts | Result |
|---|---|---|
| `Int(x)` | `Int`, `Float` (truncates toward zero; panics if out of range or NaN), `String` (parses; panics if invalid) | `Int` |
| `Float(x)` | `Int`, `Float`, `String` (parses; panics if invalid) | `Float` |
| `String(x)` | `Int`, `Float`, `Bool`, `String` | `String` |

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
- `const` initializers may use literals, other constants, and the operators of §5. They are
  evaluated by the compiler. Overflow or division by zero in a constant is a compile error.
- Declaring a name twice in the same scope is an error. An inner block may shadow an outer name.
- Assigning to a `let`, a `const`, a parameter, or a field of one of them is an error.

## 5. Expressions

### 5.1 Precedence

From lowest to highest. All binary operators are left-associative, except comparisons, which do
not chain (`a < b < c` is an error).

| Level | Operators |
|---|---|
| 1 | `\|\|` |
| 2 | `&&` |
| 3 | `==` `!=` `<` `<=` `>` `>=` |
| 4 | `&` `\|` `^` `<<` `>>` |
| 5 | `+` `-` |
| 6 | `*` `/` `%` |
| 7 | unary `-` `!` `~` |
| 8 | call `f(x)`, field `p.x` |

### 5.2 Arithmetic

`+ - * / %` take two `Int` or two `Float` operands. `+` also joins two `String`s.
`Int` division truncates toward zero; `%` has the sign of the left operand.
Integer overflow, division or remainder by zero panics. `Float` follows IEEE 754 (`1.0 / 0.0` is
infinity).

### 5.3 Bitwise

`& | ^ << >> ~` take `Int`. `>>` is arithmetic. A shift amount outside `0..=63` panics.

### 5.4 Comparison and logic

`==` and `!=` compare two values of the same type `Int`, `Float`, `Bool` or `String` (strings
compare by content). `< <= > >=` compare `Int`, `Float` or `String` (byte order). `&& || !` take
`Bool`; `&&` and `||` short-circuit.

### 5.5 Evaluation order

Left to right, for operands and arguments.

### 5.6 String interpolation

Inside a string literal, `{expr}` evaluates `expr` and inserts its text. `expr` must have type
`Int`, `Float`, `Bool` or `String`.

```rust
let version = 0.12
print("Version: {version}")     // Version: 0.12
```

`Float` values are written in the shortest form that reads back as the same value, and always
contain a `.` or exponent (`2.0`, not `2`).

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
- A struct literal names every field exactly once, in any order.
- Structs are values: assignment and argument passing copy them.
- A struct may not contain itself, directly or indirectly.
- Struct literals are not allowed directly in an `if`, `while` or `for` header; wrap them in
  parentheses.
- Structs cannot be compared with `==` in 0.1.

## 7. Functions

```rust
fn add(a: Int, b: Int) -> Int {
    return a + b
}

fn square(x: Int) -> Int => x * x

fn greet(name: String) {
    print("Hello, {name}")
}
```

- Parameters need type annotations and are immutable.
- Without `-> Type` a function returns `Void`; writing `-> Void` explicitly means the same.
- A function with a result type must return a value on every path. In a block body, a final
  expression statement is the result (`fn f() -> Int { 42 }`).
- Functions are declared at the top level only. Recursion is allowed.
- Names of built-in functions (§9) cannot be reused for user functions.

## 8. Statements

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
```

- Conditions must be `Bool`. Parentheses are not required.
- `for` iterates over an `Int` range. The loop variable is an immutable `Int`. The bounds are
  evaluated once.
- `break` and `continue` apply to the innermost loop.
- Assignment forms: `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, `>>=`.
  The target is a `var` binding or a field path rooted in one.
- An expression statement must be a call; other expressions as statements are errors (except as
  the final result of a function body).

## 9. Built-in functions

| Function | Meaning |
|---|---|
| `print(x)` | Writes `x` and a newline to standard output. `x`: `Int`, `Float`, `Bool`, `String`. |
| `input(prompt: String) -> String` | Writes `prompt`, reads one line from standard input (without the newline). At end of input returns `""`. |
| `len(s: String) -> Int` | Length in bytes. |
| `exit(code: Int)` | Ends the program with `code`. |
| `Int`, `Float`, `String` | Conversions (§3). |

## 10. Runtime errors

A panic writes `panic: <message>` and the source location to standard error and ends the program
with exit code 101. Causes: integer overflow, division by zero, invalid shift, failed conversion.

## 11. Not in CM 0.1

Reserved or drafted, but rejected by the 0.1 compiler: modules and `import`, classes, enums,
traits/interfaces, `impl`, generics, arrays and collections, optional types and `null`, `match`,
closures and function values, default and named arguments, exceptions, `Result`/`Option`,
`async`/`await`, macros, `comptime`, `defer`, `unsafe` and pointers, attributes, sized numeric
types, `Char`, `++`/`--`.

## 12. Toolchain

```text
cm run <file.cm> [-- args…]     build to a temporary executable and run it
cm build <file.cm> [-o out]     build a native executable
cm check <file.cm>              check only, no output file
cm emit-c <file.cm> [-o out.c]  write the generated C
```

Option `--message-format=json` prints diagnostics as one JSON object per line.
`CM_CC` selects the C compiler; otherwise `clang`, `gcc` and `cc` are tried in that order.

Exit codes: `0` success, `1` compile errors, `2` usage or toolchain error; `cm run` returns the
program's own exit code.
