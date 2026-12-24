# Proposal for CM 0.20: numbers with a format, and text on several lines

**Status:** approved by the owner on 2026-12-24, with all three choices, and built for 0.20.0 ([D-102](DECISIONS.md#d-102-formats-are-those-of-rust--owner),
[D-103](DECISIONS.md#d-103-three-quotes-for-text-on-several-lines--owner)). The rules are in the [specification](CM-0.20-SPEC.md). It covers COIMAN-CM-REQ-005 and 006 of the
[register](coiman-integration/REQUIREMENTS.md#needed-later), the first two steps of 0.20.0.

Everything here is an error in CM 0.19.17, so no program changes its meaning.

## 1. Numbers with a format

After the value in `{...}`, a `:` and how to write it:

```rust
let price = 3.14159
print("{price:.2}")          // 3.14
print("{price:8.2}|")        //     3.14|
print("{7:03}")              // 007
print("{255:x} {255:04X}")   // ff 00FF
print("{"ab":6}|{"ab":>6}|") // ab    |    ab|
```

| Written | Means | For |
|---|---|---|
| `.2` | Two digits after the point, rounded | `Float`, `Float32` |
| `8` | At least 8 characters: spaces before a number, and after anything else | Everything that `{...}` takes |
| `<8`, `>8`, `^8` | The same, with the value on the left, on the right or in the middle | Everything that `{...}` takes |
| `03` | At least 3 characters, with zeros after the sign | Numbers |
| `x`, `X` | Hexadecimal, in small or capital letters | Whole numbers |

They are written in this order: side, `0`, width, digits, `x`. A width or a number of digits can also be a value, in braces of its own:

```rust
print("{price:.{digits}}")
print("{name:<{width}} {price:>8.2}")
```

- **These are the forms of Rust**, so a line of Coiman can be moved as it is. Its files have about 200 uses of `.N`, 110 of `0N`, 85
  of hexadecimal and 30 of a width. Only a value in braces is written differently: Rust has `.digits$`.
- **Rounding is that of Rust and C.** It uses the exact value of the number: `0.25` with one digit is `0.2`, and `2.5` with none is
  `2`. A small negative number keeps its sign: `-0.04` with one digit is `-0.0`.
- **A width counts characters**, as `char_count()` does, and never cuts. A character that a terminal shows twice as wide still counts
  as one.
- **A negative number in hexadecimal** shows the bits of its type: `-1` as an `Int` is `ffffffffffffffff`.
- **`NaN` and `inf`** are written as without a format, and never get zeros.
- **Mistakes are errors when compiling**: digits for an `Int`, `x` for a `Float`, zeros for text. A width or number of digits that is a
  value and below 0 or above 1,000 is a panic; written as a number it is an error.
- `Printable` stays as it is: a type gives its text, and the width is for that text.

Left out, because Coiman hardly uses them: a sign for positive numbers, other characters than spaces and zeros, `0x` before the
number, binary, exponents, and cutting text. All can come later without a change to these.

`{x:?}`, which Coiman has about 600 times and mostly in tests and logs, is a different question: how CM shows any value to a programmer. It needs
its own proposal.

## 2. Text on several lines

Three quotes start and end it:

```rust
let page = """
    <h1>{title}</h1>
      <a href="{link}">More</a>
    """
```

is the same as `"<h1>{title}</h1>\n  <a href=\"{link}\">More</a>"`.

- **The text starts on the line after the first `"""`**, which has nothing after it, and ends before the line of the last one. So there is no line end at the end;
  who wants one leaves a line empty.
- **The spaces before the last `"""` are taken away from every line.** The text can be indented like the code around it. A line with
  less than that is an error that says so. Lines with only spaces count as empty.
- **`"` needs no `\`.** Escapes and `{...}` work as in other strings, also with a format.
- **A line end is always `\n`**, also in a file with the line ends of Windows.
- **It can be on one line too**: `"""say "hi""""` is `say "hi"`. With more than three quotes at the end, the last three end it.

### As it is written

With `r` before it, `\` and `{` are only themselves, as in `r"..."`:

```rust
let link = Regex.new(r"""href="([^"]*)"""")?
let config = r"""
    { "name": "cm", "path": "C:\new" }
    """
```

This is for JSON, patterns and code, which are full of `"`, `{` and `\`. Coiman has about 320 such texts, 110 of them on several lines.

- **Why not `r#"..."#`, as in Rust:** it would be a second way to do the same, and it keeps the indentation of the code in the text. About 110 texts
  of Coiman have to be written a little differently for it.
- **What it cannot have** is `"""` inside a raw text. Two of Coiman's 320 have it. They can use `"""` with `\"`, or two texts and a `+`.
- **A `"` that is not closed** is still an error on its own line: only `"""` goes on. A missing `"""` is an error at its start.

## What changes in the tools

- Both compilers, the language server, and the colours in the VS Code extension.
- `std.gui` has `fixed(value, digits)`, which rounds halves away from zero and has no `-0.0`. It stays, because programs use it.
- The broken programs of the test suite get these forms, because half-written text is what an editor sees most.

## What was decided

1. The formats of Rust, with `{...}` for a width or digits that are a value. *Yes.*
2. Rounding and `-0.0` as Rust and C have them. *Yes*, so that a port shows the same. The other way is nicer to read: `0.0`.
3. `"""` with the indentation taken away, and `r"""` for text as it is written. *Yes*, in place of `r#"..."#`.
