#!/usr/bin/env python3
"""Makes the tables for `\\p{...}` at the end of `compiler/src/std/regex.cm`.

    python3 tools/character-kinds.py <regex-syntax>/src/unicode_tables

The data is that of the crate `regex-syntax` of Rust, so that a pattern means the same in both. The rows are explained at
`CATEGORIES` in `regex.cm`. With a version of the crate for another Unicode, `DIGITS`, `SPACES`, `WORDS` and `CASES` have
to change too.
"""
import re
import sys

WIDTH = 118


def tables(folder, name):
    text = open(f"{folder}/{name}.rs").read()
    char = r"'(?:\\u\{([0-9a-f]+)\}|(\\?.))'"
    simple = {"\\'": "'", "\\\\": "\\", "\\t": "\t", "\\n": "\n", "\\r": "\r", "\\0": "\0"}
    number = lambda code, sign: int(code, 16) if code else ord(simple.get(sign, sign))
    out = {}
    names = dict(re.findall(r'\("(\w+)", (\w+)\)', text))
    for constant, rows in re.findall(r"pub const (\w+): &'static \[\(char, char\)\] =\s*&\[(.*?)\];", text, re.S):
        out[constant] = [(number(a, b), number(c, d)) for a, b, c, d in re.findall(rf"\({char}, {char}\)", rows)]
    return {name: out[constant] for name, constant in names.items() if constant in out}


def aliases(folder, prop):
    """The names that Rust accepts, by the canonical one."""
    text = open(f"{folder}/property_values.rs").read()
    part = re.search(rf'"{prop}",\s*&\[(.*?)\n        \]', text, re.S)
    part = part[1] if part else re.search(rf'\("{prop}", &\[(.*?)\]\)', text, re.S)[1]
    out = {}
    for name, canonical in re.findall(r'\("(\w+)",\s*"(\w+)"\)', part):
        out.setdefault(canonical, []).append(name)
    return out


def number(n):
    last, n, high = chr(48 + n % 43), n // 43, ""
    while n:
        high, n = chr(97 + n % 26) + high, n // 26
    return high + last


def row(names, ranges):
    out, at = f" {' '.join(names)} |", 0
    for lo, hi in ranges:
        out += number(lo - at) + number(hi - lo + 1)
        at = hi + 1
    return "\n".join(out[i : i + WIDTH] for i in range(0, len(out), WIDTH))


def constant(name, rows):
    print(f'const {name} = """\n' + "\n".join(rows) + '\n"""\n')


def main():
    folder = sys.argv[1]
    kinds, names = tables(folder, "general_category"), aliases(folder, "General_Category")
    groups = {
        "Letter": "lu,ll,lt,lm,lo", "Cased_Letter": "lu,ll,lt", "Mark": "mn,mc,me", "Number": "nd,nl,no",
        "Punctuation": "pc,pd,ps,pe,pi,pf,po", "Symbol": "sm,sc,sk,so", "Separator": "zs,zl,zp", "Other": "cc,cf,co,cn",
    }
    rows = []
    for name in sorted(names):
        if name in groups:
            rows.append(f" {' '.join(names[name])} +{groups[name]}")
        elif name != "Surrogate":  # no text has one
            rows.append(row(names[name], kinds[name]))
    rows += [" assigned -cn", row(["any"], [(0, 0x10FFFF)]), row(["ascii"], [(0, 0x7F)])]
    constant("CATEGORIES", rows)

    kinds = tables(folder, "property_bool")
    constant("PROPERTIES", [
        " alphabetic alpha +l,nl,oalpha",
        " uppercase upper +lu,oupper",
        " lowercase lower +ll,olower",
        row(["otheralphabetic", "oalpha"], kinds["Other_Alphabetic"]),
        row(["otheruppercase", "oupper"], kinds["Other_Uppercase"]),
        row(["otherlowercase", "olower"], kinds["Other_Lowercase"]),
        row(["whitespace", "wspace", "space"], kinds["White_Space"]),
        row(["emoji"], kinds["Emoji"]),
        row(["emojipresentation", "epres"], kinds["Emoji_Presentation"]),
        row(["extendedpictographic", "extpict"], kinds["Extended_Pictographic"]),
    ])

    kinds, names = tables(folder, "script"), aliases(folder, "Script")
    constant("SCRIPTS", [row(names[name], kinds[name]) for name in sorted(kinds)])


if __name__ == "__main__":
    main()
