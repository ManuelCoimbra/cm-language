#!/usr/bin/env python3
"""Makes the tables of characters at the end of `compiler/src/std/shape.cm`.

    python3 tools/character-shapes.py <rustybuzz> <unicode-ccc> <regex-syntax> <emoji-data.txt>

The first arguments are the folders of these three crates of Rust, whose data is that of Unicode 16. The first is HarfBuzz in
Rust. The last is a file of Unicode, https://www.unicode.org/Public/UCD/latest/ucd/emoji/emoji-data.txt, here of version 18:
new emoji come each year, and phones have them soon.
"""
import importlib.util
import os
import re
import sys


def tool(name):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), os.path.join(os.path.dirname(__file__), name + ".py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


base36, constant = tool("character-order").base36, tool("character-order").constant

U = r"'\\u\{([0-9A-Fa-f]+)\}'"


def marks(ccc, syntax):
    """A letter for the kind of each mark, and its class."""
    of = {}
    general = tool("character-kinds").tables(f"{syntax}/src/unicode_tables", "general_category")
    for name, letter in [("Nonspacing_Mark", "N"), ("Spacing_Mark", "S"), ("Enclosing_Mark", "E"), ("Format", "F")]:
        for a, b in general[name]:
            of.update((c, [letter, 0]) for c in range(a, b + 1))
    text = open(f"{ccc}/src/lib.rs").read()
    names = {k: int(v) for k, v in re.findall(r"^    (\w+) = (\d+),", text, re.M)}
    for a, b, name in re.findall(r"0x([0-9A-F]+)(?:\.\.=0x([0-9A-F]+))? => (\w+),", text):
        for c in range(int(a, 16), int(b or a, 16) + 1):
            of.setdefault(c, ["N", 0])[1] = names[name]
    out, last, chars = "", 0, sorted(of)
    i = 0
    while i < len(chars):
        n = i
        while n + 1 < len(chars) and chars[n + 1] == chars[n] + 1 and of[chars[n + 1]] == of[chars[i]]:
            n += 1
        letter, number = of[chars[i]]
        out += base36(chars[i] - last) + letter + (base36(n - i + 1) if n > i else "") + (f".{base36(number)}" if number else "") + " "
        last, i = chars[n], n + 1
    constant("MARKS", out.strip())


def parts(crate, ccc):
    """What each character is made of, without the ideographs that are only there twice."""
    # Two marks are not made one again.
    marks = {int(a, 16) for a in re.findall(r"0x([0-9A-F]+)(?:\.\.=0x[0-9A-F]+)? =>", open(f"{ccc}/src/lib.rs").read())}
    marks |= {c for a, b in re.findall(r"0x([0-9A-F]+)\.\.=0x([0-9A-F]+) =>", open(f"{ccc}/src/lib.rs").read()) for c in range(int(a, 16), int(b, 16) + 1)}
    text = open(f"{crate}/src/hb/unicode_norm.rs").read()
    split, joined = text.split("pub const COMPOSITION_TABLE")
    joined = {int(c, 16) for c in re.findall(rf"\(\w+, {U}\)", joined)}
    assert len(joined) > 900, len(joined)
    out, last = "", 0
    for c, a, b in re.findall(rf"\({U}, {U}, (?:None|Some\({U}\))\)", split):
        c, a = int(c, 16), int(a, 16)
        if 0xF900 <= c <= 0xFAFF or c >= 0x2F800:
            continue
        # The two parts have a sign between them that says whether they are made one again.
        out += f"{base36(c - last)}={base36(a)}" + (("+" if c in joined and a not in marks else "-") + base36(int(b, 16)) if b else "") + " "
        last = c
    constant("PARTS", out.strip())


def runs(letters):
    return "".join(m[0][0] + (base36(len(m[0])) if len(m[0]) > 1 else "") for m in re.finditer(r"(.)\1*", letters))


def joining(crate):
    """How Arabic letters join, from U+0600 on."""
    text = open(f"{crate}/src/hb/ot_shaper_arabic_table.rs").read()
    table = text.split("JOINING_TABLE")[1].split("];")[0].split("[", 1)[1].split("[", 1)[1]
    letters = re.findall(r"\b(A|DR|D|L|R|T|U|X)\b,", re.sub(r"/\*.*?\*/", "", table))
    # Letters that only Syriac has are left out.
    constant("JOINING", runs("".join({"A": "X", "DR": "X"}.get(l, l) for l in letters[: 0x8E3 - 0x600])))


def syllables(crate):
    """What each character of Devanagari is in a syllable."""
    text = open(f"{crate}/src/hb/ot_shaper_indic_table.rs").read()
    names = {"V": "V", "C": "C", "R": "R", "N": "N", "H": "H", "SM": "S", "A": "A", "S": "Y", "GB": "P", "DC": "O", "X": "X", "ZWNJ": "Z", "ZWJ": "J"}
    of = {0xA0: "P", 0x25CC: "O"}
    for start, row in re.findall(r"/\* ([0-9A-F]{4}) \*/(.*)", text):
        for n, (kind, place) in enumerate(re.findall(r"\(_OT_(\w+), ?_POS_(\w+)\)", row)):
            c = int(start, 16) + n
            if kind == "M" and 0x900 <= c < 0x980 or c == 0xA8FF:
                of[c] = {"AS": "M", "LM": "L"}[place]
            elif kind in names:
                of[c] = names[kind]
    out = ""
    for a, b in [(0x28, 0x40), (0xA0, 0xD8), (0x900, 0x980), (0x1CD0, 0x1D00), (0x200C, 0x2028), (0x2070, 0x2088), (0x25CC, 0x25CD), (0x25F8, 0x2600), (0xA8E0, 0xA900)]:
        out += f"{base36(a)}:{runs(''.join(of.get(c, 'X') for c in range(a, b)))} "
    constant("SYLLABLES", out.strip())


def pictures(crate):
    """The characters that can be one emoji together."""
    text = open(f"{crate}/src/hb/unicode.rs").read().split("fn is_emoji_extended_pictographic(self) -> bool {")[1].split("_ =>")[0]
    out, last = "", 0
    for a, b in re.findall(r"0x([0-9A-F]+)(?:\.\.=0x([0-9A-F]+))? => true", text):
        a, b = int(a, 16), int(b or a, 16)
        out += f"{base36(a - last)}+{base36(b - a)} "
        last = b
    constant("PICTURES", out.strip())


def emoji(path):
    """The characters that are a picture in color if nothing says otherwise."""
    ranges = []
    for a, b in re.findall(r"^([0-9A-F]+)(?:\.\.([0-9A-F]+))?\s*; Emoji_Presentation\b", open(path, encoding="utf-8").read(), re.M):
        a, b = int(a, 16), int(b or a, 16)
        # Those of each year have a line of their own.
        if ranges and ranges[-1][1] == a - 1:
            ranges[-1][1] = b
        else:
            ranges.append([a, b])
    out, last = "", 0
    for a, b in ranges:
        out += f"{base36(a - last)}+{base36(b - a)} "
        last = b
    constant("EMOJI", out.strip())


marks(sys.argv[2], sys.argv[3])
parts(sys.argv[1], sys.argv[2])
pictures(sys.argv[1])
emoji(sys.argv[4])
joining(sys.argv[1])
syllables(sys.argv[1])
