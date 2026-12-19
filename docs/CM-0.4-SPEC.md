# CM 0.4 Language

**Status:** Normative for the CM 0.4 compiler
**Version:** 0.4.0
**Replaces:** [`CM-0.3-SPEC.md`](CM-0.3-SPEC.md)
**Based on:** *CM Grammar Specification* 0.1.0-draft, *CM Language Tutorial: Basics*, and
[`DECISIONS.md`](DECISIONS.md)

This document defines the subset of CM that the 0.4 compiler accepts. Everything here is
implemented and tested. Anything not described here is **not** part of CM 0.4, even if the grammar
draft reserves syntax for it. The compiler rejects such constructs with a diagnostic.

**New in 0.4:** generic functions, structs, enums and `impl` blocks, with trait bounds (§9.3), the
built-in `Option` and `Result` types (§9.4), the `?` operator (§9.5), and `panic` (§11).

**New in 0.3:** modules, `import` and `pub` (§1.2), private and `pub` fields (§6), methods and
associated functions in `impl` blocks (§9.1), traits with default methods (§9.2), `match` and `if`
as values (§10.3), the method forms `xs.push(v)`, `xs.pop()` and `x.len()` (§11), and a stricter
left-to-right evaluation order (§5.5).

**New in 0.2:** arrays `T[]` (§7), enums (§8), `match` (§10.2), `for x in array` (§10.1),
`push` and `pop` (§11), automatic memory management (§11.1).

## 1. Programs and files

A CM 0.4 program is a main source file with the extension `.cm`, encoded in UTF-8, and the files
it imports (§1.2).

A file contains, in any order:

- Imports (`import`).
- Function declarations (`fn`).
- Struct and enum declarations (`struct`, `enum`), and `impl` blocks for them (§9.1).
- Constant declarations (`const`).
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
- Two imports in one file cannot use the same alias. A local `let`, `var` or parameter with the
  name of an alias hides the alias.
- A module is loaded once, however many files import it. **Circular imports are an error**; move
  what the modules share into a third module.
- Imported files only declare things: top-level statements are allowed only in the main file.
- Imports are not transitive: a file sees only the modules it imports itself.

## 2. Lexical structure

### 2.1 Comments

```rust
// line comment
/// documentation comment (treated as a comment in 0.4)
/* block comment, not nested */
```

### 2.2 Identifiers

`[A-Za-z_][A-Za-z0-9_]*`. Case-sensitive. `_` alone is reserved.

### 2.3 Keywords

Reserved in 0.4 (some are reserved for future use):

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

## 3. Types

| Type | Meaning |
|---|---|
| `Int` | Signed 64-bit integer. |
| `Float` | 64-bit IEEE 754 floating point. |
| `Bool` | `true` or `false`. |
| `String` | Immutable UTF-8 text. |
| `Void` | No value. Only as a function result. |
| *StructName* | A user-defined struct (§6); `alias.StructName` for one from another module (§1.2). |
| *EnumName* | A user-defined enum (§8); `alias.EnumName` for one from another module. |
| `T[]` | A growable array of `T` (§7). |
| `Name<A, B>` | A generic struct or enum with its type arguments (§9.3). |
| `Option<T>`, `Result<T, E>` | A value that may be missing, and the result of something that can fail (§9.4). |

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
- `pub` before a top-level `const` makes it visible to other modules (§1.2). `pub let` and
  `pub var` are not allowed.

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
| 8 | call `f(x)`, method call `x.m()`, field `p.x`, index `a[i]`, `e?` (§9.5) |

### 5.2 Arithmetic

`+ - * / %` take two `Int` or two `Float` operands. `+` also joins two `String`s.
`Int` division truncates toward zero; `%` has the sign of the left operand.
Integer overflow, division or remainder by zero panics. `Float` follows IEEE 754 (`1.0 / 0.0` is
infinity).

### 5.3 Bitwise

`& | ^ << >> ~` take `Int`. `>>` is arithmetic. A shift amount outside `0..=63` panics.

### 5.4 Comparison and logic

`==` and `!=` compare two values of the same type `Int`, `Float`, `Bool` or `String` (strings
compare by content), and enums without payloads (§8). `< <= > >=` compare `Int`, `Float` or `String` (byte order). `&& || !` take
`Bool`; `&&` and `||` short-circuit.

### 5.5 Evaluation order

Left to right, for operands and arguments (decision
[D-013](DECISIONS.md#d-013-evaluation-order--provisional)). An operand is read before any later
operand runs: in `ys[1] + ys.pop()` the left side is the element before `pop` removes anything,
and in `c.count + c.bump_and_get()` it is the count before the method changes `c`.

One exception: in a call of a `var self` method (§9.1), the arguments are evaluated before the
receiver's place is found. In `xs[i].add(v)`, `v` is evaluated first, then `xs[i]`.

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
- Structs cannot be compared with `==` in 0.4.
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

`T[]` is a growable array of `T`. Arrays are **values**, like every other CM 0.4 type (decision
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
- Arrays cannot be compared with `==` in 0.4.

## 8. Enums

An enum is a value that is one of several variants. A variant may carry values.

```rust
enum Shape {
    Circle(Float)
    Rect(Float, Float)
    Empty
}

enum Color { Red, Green, Blue }

let s = Shape.Rect(3.0, 4.0)
let c = Color.Green
```

- Variants are separated by newlines or commas.
- A value is written `Enum.Variant`, or `Enum.Variant(values)` when the variant carries values.
- Enums are inspected with `match` (§10.2).
- `==` and `!=` compare enums whose variants carry no values (`c == Color.Green`). Enums with
  payloads must use `match`.
- An enum may not contain itself directly (`enum List { Cons(Int, List) }` is an error); hold
  the recursive part in an array.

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

- Parameters need type annotations and are immutable.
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

- An `impl` block names a struct or enum declared **in the same file**. A type may have several
  `impl` blocks, including trait implementations (§9.2) and generic ones (§9.3).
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

- Every trait method takes `self` or `var self`. A method with a body is a **default**.
- `impl Trait for Type` must give every required method, with exactly the trait's parameter and
  result types and the same `self` / `var self`. It may override defaults. It may not add methods
  the trait does not declare; those go in a plain `impl Type` block.
- The `impl` must be in the file that declares the type. The trait may come from another module
  (`impl shapes.Shape for Square`).
- A default method may only use the trait's own methods on `self`; it cannot read fields,
  because it is written for every type that implements the trait.
- A type has one namespace for methods: two traits (or a trait and a plain `impl`) cannot give a
  type two methods with the same name.
- Methods of a `pub` trait's implementations are visible wherever the type is.
- Trait methods are called like any method: `value.method()`. Traits are also used as
  bounds on generic code (§9.3). Using traits as types (trait objects) is not in 0.4.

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
  methods of `T`'s bounds; it can also store it, pass it, return it and put it in arrays. `print`,
  `==`, `+` and the like do not work on a `T`.
- Only structs and enums declared in the program can implement traits, so `Int`, `String` and the
  other built-in types satisfy no bound yet.
- A trait cannot be implemented for a generic type, and trait methods cannot have type parameters.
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
| `ok_or(error)` | `Ok(value)`, or `Err(error)` if there is none. |

| `Result<T, E>` method | Meaning |
|---|---|
| `is_ok()`, `is_err()` | Whether it is a value or an error. |
| `unwrap()`, `expect(message)` | The value; panics if it is an error. |
| `unwrap_err()` | The error; panics if it is a value. |
| `unwrap_or(default)` | The value, or `default`. |
| `ok()`, `err()` | The value, or the error, as an `Option`. |

`unwrap_or` and `ok_or` always evaluate their argument. A panic in one of these methods reports the
place where the method was called.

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
- Anywhere else, including the top level of a script, `?` is an error.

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
- `for` iterates over an `Int` range or an array. The loop variable is immutable. Range bounds
  are evaluated once; an array is iterated as it was when the loop started (changing it inside
  the loop does not affect the iteration).
- `break` and `continue` apply to the innermost loop.
- Assignment forms: `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=`, `>>=`.
  The target is a `var` binding, or a field or element path rooted in one (`grid[i][j] = 0`).
- An expression statement must be a call; other expressions as statements are errors (except as
  the final result of a function body).

### 10.1 Loops over arrays

See §7 and the rules above.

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

- `match` is a statement, or a value (§10.3). It can match `Int`, `String`, `Bool` and enum values.
- Each arm is `pattern [if guard] => body`. The body is a block or a single statement. Arms are
  separated by newlines or commas.
- Patterns:

  | Pattern | Matches |
  |---|---|
  | `_` | anything |
  | `name` | anything, and binds it to `name` (immutable) |
  | `42`, `-1`, `"text"`, `true` | that value |
  | `Variant`, `Enum.Variant` | that variant (without values) |
  | `Variant(a, _)` | that variant, binding its values; each position is a name or `_` |

  A bare name that is a variant of the matched enum matches that variant; any other bare name is
  a binding. Nested patterns are not supported in 0.4.
- The arms are tried in order; the first matching arm whose guard is `true` runs.
- A `match` must be **exhaustive**: an enum needs every variant covered by an arm without a guard,
  a `Bool` needs `true` and `false`, and other types need a `_` or binding arm. An arm after a
  catch-all arm is an error, since it can never run.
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

## 11. Built-in functions

| Function | Meaning |
|---|---|
| `print(x)` | Writes `x` and a newline to standard output. `x`: `Int`, `Float`, `Bool`, `String`. |
| `input(prompt: String) -> String` | Writes `prompt`, reads one line from standard input (without the newline). At end of input returns `""`. |
| `len(x) -> Int` | Length of a `String` in bytes, or number of elements of an array. Also `x.len()`. |
| `push(list, value)` | Appends `value` to the array `list` (a `var` or part of one). Also `list.push(value)`. |
| `pop(list) -> T` | Removes and returns the last element of `list`; panics if it is empty. Also `list.pop()`. |
| `exit(code: Int)` | Ends the program with `code`. |
| `panic(message: String)` | Stops the program with a runtime error (§12). It never returns, so it can end a function or a branch that must give a value, but it is not a value itself. |
| `Int`, `Float`, `String` | Conversions (§3). |

## 11.1 Memory

Memory is managed automatically by reference counting (decision
[D-018](DECISIONS.md#d-018-memory-is-reference-counted--provisional)). A value is freed as soon as
nothing uses it any more; there is no garbage-collector pause. Running a program with the
environment variable `CM_LEAK_CHECK=1` prints the number of allocations still live at exit.

## 12. Runtime errors

A panic writes `panic: <message>` and the source location (file, line, column; the file may be an
imported module) to standard error and ends the program
with exit code 101. Causes: integer overflow, division by zero, invalid shift, failed conversion, array index out
of bounds, `pop` from an empty array, a call of `panic`, and `unwrap`, `expect` or `unwrap_err` on the
wrong variant (§9.4).

## 13. Not in CM 0.4

Reserved or drafted, but rejected by the 0.4 compiler: classes, trait objects, generic traits,
trait inheritance, associated types, the `Self` type, wildcard and selective imports (`import a.*`, `import { x } from a`), `module`
declarations, re-exports (`pub import`), traits implemented for built-in or generic types, written
type arguments in calls (`f<Int>(x)`), default type arguments, bounds on structs and enums, maps and other collections, fixed-size arrays, `T?` types
and `null`, loops as values, nested patterns, string indexing, closures and function values, default and named arguments, exceptions,
`async`/`await`, macros, `comptime`, `defer`, `unsafe` and pointers, attributes, sized numeric
types, `Char`, `++`/`--`.

## 14. Toolchain

```text
cm run <file.cm> [-- args…]     build to a temporary executable and run it
cm build <file.cm> [-o out]     build a native executable
cm check <file.cm>              check only, no output file
cm emit-c <file.cm> [-o out.c]  write the generated C
```

Give only the main file: the files it imports are found automatically (§1.2).

Option `--message-format=json` prints diagnostics as one JSON object per line.
`CM_CC` selects the C compiler; otherwise `clang`, `gcc` and `cc` are tried in that order.

Exit codes: `0` success, `1` compile errors, `2` usage or toolchain error; `cm run` returns the
program's own exit code.
