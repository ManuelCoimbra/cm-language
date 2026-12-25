# Learn CM

This guide is for people who are new to CM, and it does not assume much programming either. It goes from installing
CM to a small program that reads a file. Every example here is run by the tests of the compiler, so what it
says under "prints" is what you will see.

The exact rules of the language are in the [specification](CM-0.24-SPEC.md).

## 1. Install CM

Unpack the package for your system and run its installer:

| System | Run |
|---|---|
| Windows | `install.cmd` (double-click it, or run it in a terminal) |
| Linux, macOS | `sh install.sh` |

It copies CM to a folder of your own, so it needs no administrator. Then open a **new** terminal and ask CM whether
everything works:

```
cm doctor
```

CM turns your program into C and lets a C compiler do the rest. The Windows package has one in it. On Linux and macOS
CM uses the one of the system; if there is none, `cm doctor` says how to get it.

For colours, errors as you type, and what each name is in Visual Studio Code, see [its extension](../editors/vscode/README.md).

## 2. Your first program

Make a file called `hello.cm` with one line:

```rust
print("Hello, World!")
```

Run it:

```
cm run hello.cm
```

It prints

```text
Hello, World!
```

`cm run` builds the program and starts it. The first time takes a second or more; after that it starts at once, until
you change the file. To get a program that you can give to someone else, use `cm build hello.cm`. It makes
`hello.exe` on Windows and `hello` elsewhere, and that program needs no CM.

A line that starts with `//` is a comment: CM skips it.

## 3. Names for values

`let` gives a value a name. `var` does too, but its value can change later:

```rust
let name = "Ana"
var age = 29
age += 1
print("{name} is {age}")
print("Next year: {age + 1}")
```

```text
Ana is 30
Next year: 31
```

After a `:` comes how to write the value: `.2` is two digits after the point, `03` at least three characters with zeros, and `8` at
least eight characters with spaces. Text over several lines stands between `"""`:

```rust
let price = 4.5
print("""
    "Tea"   {price:8.2} €
    "Cake"  {12.349:8.2} €
    Table {7:03}
    """)
```

```text
"Tea"       4.50 €
"Cake"     12.35 €
Table 007
```

Inside a text, `{...}` puts in any value. Use `let` unless the value has to change: then nobody, you included, changes it
by mistake.

The basic types are

| Type | Values |
|---|---|
| `Int` | whole numbers: `42`, `-7`, `1_000_000` |
| `Float` | numbers with a point: `3.14`, `2.0` |
| `Bool` | `true` and `false` |
| `String` | text: `"hello"` |

CM finds out the type by itself. You can also write it, as in `let age: Int = 29`. Types do not mix silently; you say
when to convert:

```rust
let people = 4
let price = 50.0
print(price / Float(people))
print(7 / 2)
print(7 % 2)
print(7.0 / 2.0)
print(Int("12") + 1)
```

```text
12.5
3
1
3.5
13
```

With `Int`, `/` drops what is after the point, and `%` is what is left over.

## 4. Decisions

```rust
let temperature = 31

if temperature > 30 {
    print("hot")
} else if temperature > 15 {
    print("nice")
} else {
    print("cold")
}

let advice = if temperature > 30 { "drink water" } else { "enjoy" }
print(advice)
```

```text
hot
drink water
```

Compare with `==`, `!=`, `<`, `<=`, `>` and `>=`. Join conditions with `&&` (and) and `||` (or), and turn one around with
`!` (not). `15 < temperature <= 30` asks both at once.

`match` picks by value. `_` is everything else:

```rust
let day = 6
let kind = match day {
    1..=5 => "work"
    6 | 7 => "weekend"
    _ => "not a day"
}
print(kind)
```

```text
weekend
```

## 5. Doing things again

```rust
for i in 1..=3 {
    print("round {i}")
}

var money = 100
var years = 0
while money < 200 {
    money += money / 10
    years += 1
}
print("{years} years")
```

```text
round 1
round 2
round 3
8 years
```

`1..=3` includes the 3, and `1..3` stops before it. `break` leaves a loop, and `continue` goes on with its next round.

## 6. Lists

An array holds many values of one type. The first one is number 0:

```rust
var fruits = ["apple", "pear"]
fruits.push("fig")
print(fruits[0])
print(fruits.len())

for fruit in fruits {
    print("- {fruit}")
}

let lengths = fruits.map(|f| f.len())
print(lengths.join(", "))
print(fruits.filter(|f| f.len() > 3).join(", "))
```

```text
apple
3
- apple
- pear
- fig
5, 4, 3
apple, pear
```

`|f| f.len()` is a small function without a name: it takes `f` and gives its length.

Asking for a value that is not there stops the program and says where it happened. It never gives you garbage.

## 7. Functions

```rust
fn area(width: Float, height: Float) -> Float {
    width * height
}

fn greet(name: String, greeting: String = "Hello") {
    print("{greeting}, {name}!")
}

print(area(3.0, 2.5))
greet("Ana")
greet("Rui", greeting: "Good morning")
```

```text
7.5
Hello, Ana!
Good morning, Rui!
```

The types of the parameters are always written. After `->` is the type of the result, which is the last value of the
function. `return` gives it earlier.

A function gets copies, so it does not change what the caller has. Where it should, say so with `var`, in the function and
in the call:

```rust
fn add_bonus(var points: Int, bonus: Int) {
    points += bonus
}

var score = 10
add_bonus(var score, 5)
print(score)
```

```text
15
```

## 8. Your own types

A `struct` puts values together, and `impl` gives it functions of its own, called methods:

```rust
struct Account {
    owner: String
    balance: Int
}

impl Account {
    fn deposit(var self, amount: Int) {
        self.balance += amount
    }

    fn describe(self) -> String {
        "{self.owner} has {self.balance}"
    }
}

var account = Account { owner: "Ana", balance: 10 }
account.deposit(5)
print(account.describe())
```

```text
Ana has 15
```

A method that changes the value says `var self`. Giving a struct or an array to another name makes a copy, so changing
one never changes the other:

```rust
var first = [1, 2]
var second = first
second.push(3)
print("{first.len()} {second.len()}")
```

```text
2 3
```

A field can have a default value, for those who leave it out:

```rust
struct Window {
    title: String
    width: Int = 800
    tabs: String[] = []
}

let window = Window { title: "CM" }
print("{window.title} {window.width} {window.tabs.len()}")
```

```text
CM 800 0
```

An `enum` is one of several things, each with its own values:

```rust
enum Shape {
    Circle(Float)
    Rectangle { width: Float, height: Float }
}

fn area(shape: Shape) -> Float {
    match shape {
        Circle(radius) => 3.14 * radius * radius
        Rectangle { width, height } => width * height
    }
}

print(area(Shape.Circle(1.0)))
print(area(Shape.Rectangle { width: 2.0, height: 3.0 }))
```

```text
3.14
6.0
```

If you add a shape later and forget it in `area`, the program does not build until you say what to do with it.

## 9. When there may be no value

CM has no `null`. A value that may be missing is an `Option`: either `Some(value)` or `None`. You have to look before you
use it:

```rust
var ages: Map<String, Int> = Map.new()
ages.insert("Ana", 30)
ages.insert("Rui", 25)

if let Some(age) = ages.get("Ana") {
    print("Ana is {age}")
}
print(ages.get("Eva").unwrap_or(0))
```

```text
Ana is 30
0
```

A `Map` finds values by a key, here a name.

Something that can fail gives a `Result`: `Ok(value)`, or `Err(reason)`:

```rust
fn half(n: Int) -> Result<Int, String> {
    if n % 2 != 0 { return Err("{n} is odd") }
    Ok(n / 2)
}

fn quarter(n: Int) -> Result<Int, String> {
    let h = half(n)?
    half(h)
}

for n in [12, 6] {
    match quarter(n) {
        Ok(q) => print("a quarter of {n} is {q}")
        Err(why) => print("no: {why}")
    }
}
```

```text
a quarter of 12 is 3
no: 3 is odd
```

The `?` takes the value out of an `Ok`. With an `Err`, it leaves the function with that error.

## 10. Files

```rust
write_file("notes.txt", "buy milk\ncall Rui\nbuy bread\n").unwrap()

match read_file("notes.txt") {
    Ok(text) => {
        let to_buy = text.lines().filter(|line| line.starts_with("buy"))
        print("{to_buy.len()} things to buy")
    }
    Err(why) => print(why)
}
remove_file("notes.txt").unwrap()
```

```text
2 things to buy
```

`unwrap()` says "this must work": if it does not, the program stops with the reason.

## 11. Several files

A bigger program is easier to read in parts. Put this in `money.cm`:

```rust
// money.cm
pub fn euros(cents: Int) -> String {
    "{cents / 100}.{cents % 100:02} €"
}
```

and use it from another file in the same folder:

```rust
import money

print(money.euros(1205))
```

```text
12.05 €
```

Only what says `pub` can be used from outside its file. Run the main file; CM finds the others. Files can import each
other, and the methods of a type can be in several files.

When a program grows, `cm build --quick` makes it in a fraction of the time. It then runs slower, so use it while you try
changes and leave it out for the program that you give to others.

Code of others comes in as a package, which is a Git repository with a version. `cm add https://github.com/ana/charts` fetches
it, writes it into the file `cm.toml` of your program, and says what it can do, such as reading files. Then `import charts`
works like for a file of your own. Add only what you trust: when your program runs, a package can do all that your program can.
`cm update` goes to newer versions, and nothing else does.

## 12. Ready-made parts

CM comes with modules for common work. `std.json` reads and writes JSON, the format of most web services and settings:

```rust
import std.json

let text = r"[1, 2.5, true]"
let list = json.parse(text).unwrap()
for value in list.as_list().unwrap() {
    print(value)
}
print(json.object([("total", list.at(0).unwrap())]))
```

```text
1
2.5
true
{"total":1}
```

A struct or an enum can be read and written as a whole. An empty `impl Data` asks the compiler to write how, and fields
with a default value can be missing in the text:

```rust
import std.json
import std.json.{Data}

struct Player {
    name: String
    level: Int = 1
    items: String[] = []
}
impl Data for Player {}

let read: Result<Player, String> = json.read("\{\"name\": \"Ana\", \"items\": [\"key\"]\}")
match read {
    Ok(player) => print("{player.name} {player.level} {player.to_json()}")
    Err(why) => print(why)
}
```

```text
Ana 1 {"name":"Ana","level":1,"items":["key"]}
```

`std.toml` does the same for TOML: `toml.read(text)` and `toml.write(player)`.

In a text with `r` before it, `\` and `{` mean nothing special. That helps with `std.regex`, which finds text by a
pattern:

```rust
import std.regex.{Regex}

let time = Regex.new(r"(\d+):(\d\d)").unwrap()
for m in time.find_all("from 9:30 to 17:05") {
    print("{m} starts at {m.start}")
}
print(time.replace("at 9:30", "$1h$2"))
```

```text
9:30 starts at 5
17:05 starts at 13
at 9h30
```

`\d` is a digit, `+` is "one or more", and what is in `(...)` can be used again as `$1` and `$2`.

There are also `std.time`, `std.env`, `std.io`, `std.process` for other programs, `std.thread`, `std.files`, `std.path`,
`std.net` for connections, `std.image` for pictures, `std.emoji` for letters in color, `std.deflate` for packed bytes, and `std.resource` for values that have to be closed.

### Windows

`std.gui` makes programs with a window. You give it a function that says what is in the window, and it calls the
function each time that something happens:

```rust
import std.gui

var count = 0
var name = ""
gui.run("Counter", |var ui| {
    ui.heading("Counter")
    ui.edit(var name, hint: "Your name")
    if ui.button("Add").clicked { count += 1 }
    ui.label("{name} pressed {count} times")
}).unwrap()
```

There is nothing to connect: `ui.button` draws the button and says whether it was clicked, and `ui.edit` changes the
variable itself. `ui.horizontal(|var ui| { ... })` puts things beside each other, and `ui.panel_left`, `ui.menu_bar`,
`ui.scroll` and others divide the window. `examples/gui/editor.cm` is a small editor made with it. `cm build --window`
makes a program for Windows that opens no console.

`cm build --android counter.cm` makes an app for phones and tablets of the same program: `counter.apk`. It needs the tools of Android, which come with Android Studio, and
`cm doctor` says if some are missing. The name and the icon can be in `counter.android.json`. The [specification](CM-0.24-SPEC.md) has more in §14, and §9.19 says what is different on a phone.


## 13. A whole program

This counts the words of a text and shows the most common ones:

```rust
fn count(text: String) -> Map<String, Int> {
    var words: Map<String, Int> = Map.new()
    for word in text.to_lower().split(" ") {
        words.insert(word, words.get(word).unwrap_or(0) + 1)
    }
    words
}

var found: (String, Int)[] = []
for (word, times) in count("the cat and the dog and the bird") {
    found.push((word, times))
}
found.sort_by(|a, b| a.1 > b.1)

for (word, times) in found.slice(0, 2) {
    print("{word}: {times}")
}
```

```text
the: 3
and: 2
```

`examples/words.cm` does it for files that you name: `cm run examples/words.cm -- a.txt`.

## 14. Tests

A test says what a part of the program must do, and CM tells you when that is no longer so:

```rust
fn initials(name: String) -> String {
    name.split(" ").map(|word| word.slice(0, 1)).join("")
}

test "initials of a name" {
    assert(initials("Ada Lovelace") == "AL")
    assert(initials("Plato") == "P")
}

print(initials("Grace Hopper"))
```

```text
GH
```

Tests do not run with the program. `cm test` runs them, and not the program:

```
$ cm test names.cm
names.cm: 1 passed
```

Two spaces between the names are a mistake that this program does not expect. Write a test for it first:

```
test "more than one space" {
    assert(initials("Ada  Lovelace") == "AL")
}
```

It fails, and shows what came:

```
FAILED names.cm: more than one space
  panic: slice 0..1 is out of range for a string of length 0
    at names.cm:2:37
      name.split(" ").map(|word| word.slice(0, 1)).join("")
```

With `.filter(|word| word != "")` after the `split`, both tests pass. `cm test .` runs the tests of all files in a folder.

## 15. When something is wrong

CM checks the whole program before it runs, and shows the place and often the way out. This program

```rust
// wrong.cm
let total = 10
total += 5
print(total)
```

gives

```
wrong.cm:3:1: error: cannot assign to `total`: `total` was declared with `let`
  |
3 | total += 5
  | ^^^^^
  = note: declare it with `var total` to allow changes
1 error found
```

Read the first error first: the others may come from it. `cm check file.cm` only looks for errors, which is faster than
running. When there are none, it warns about what the program has and never uses, which is often a name with a typing mistake.

Some mistakes show only while the program runs. Then it says where, and which calls led there, the last one first:

```
panic: index 3 is out of bounds for an array of length 3
  at marks.cm:2:5
  in last, called at marks.cm:7:11
  in main
```

`cm fmt file.cm` puts the lines and spaces of a file in order. The program stays the same.

## 16. Where to go next

- [`examples/`](../examples) has more programs, and `examples/tour.cm` shows most of the language.
- The [specification](CM-0.24-SPEC.md) has every method of strings, arrays, maps and files, and what this
  guide leaves out: traits, generics, threads, other programs and C libraries.
