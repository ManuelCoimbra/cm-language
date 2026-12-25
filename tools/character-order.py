#!/usr/bin/env python3
"""Makes the tables of characters at the end of `compiler/src/std/bidi.cm`.

    python3 tools/character-order.py <unicode-bidi> <unicode-bidi-mirroring>

The arguments are the folders of these two crates of Rust, whose data is that of Unicode 16. Coiman uses the first, so text
has the same order in both.
"""
import re
import sys

WIDTH = 118
KINDS = "L R AL EN ES ET AN CS NSM BN B S WS ON LRE LRO RLE RLO PDF LRI RLI FSI PDI".split()
CHAR = r"'\\u\{([0-9a-fA-F]+)\}'"


def base36(n):
    assert n >= 0, n
    out = ""
    while True:
        n, digit = divmod(n, 36)
        out = "0123456789abcdefghijklmnopqrstuvwxyz"[digit] + out
        if n == 0:
            return out


def distance(gap, other):
    return f"{base36(gap)}{'+' if other >= 0 else '-'}{base36(abs(other))}"


def constant(name, text):
    lines = "\n".join(text[i : i + WIDTH] for i in range(0, len(text), WIDTH))
    print(f'const {name} = """\n{lines}\n"""\n')


def main():
    text = re.sub(r"\s+", " ", open(f"{sys.argv[1]}/src/char_data/tables.rs").read())
    classes, pairs = text.split("bidi_pairs_table")
    of = ["L"] * 0x110000
    for a, b, kind in re.findall(rf"\({CHAR}, {CHAR}, (\w+)\)", classes):
        for c in range(int(a, 16), int(b, 16) + 1):
            of[c] = kind
    runs, at = "", 0
    while at < len(of):
        end = at
        while end < len(of) and of[end] == of[at]:
            end += 1
        runs += chr(65 + KINDS.index(of[at])) + base36(end - at)
        at = end
    constant("KINDS", runs)
    # A bracket, and how far the one that closes it is. `=` comes before what is the same as another one.
    out, last = "", 0
    for a, b, same in re.findall(rf"\({CHAR}, {CHAR}, (?:None|Some\({CHAR}\))\)", pairs):
        a, b = int(a, 16), int(b, 16)
        out += distance(a - last, b - a) + (f"={base36(int(same, 16))}" if same else "") + " "
        last = a
    constant("BRACKETS", out.strip())
    mirror = open(f"{sys.argv[2]}/src/lib.rs").read()
    found = sorted({(int(a, 16), int(b, 16)) for a, b in re.findall(rf"\({CHAR}, {CHAR}\)", mirror)})
    every = sorted(set(found) | {(b, a) for a, b in found})
    out, last = "", 0
    for a, b in every:
        out += distance(a - last, b - a) + " "
        last = a
    constant("MIRRORED", out.strip())


if __name__ == "__main__":
    main()
