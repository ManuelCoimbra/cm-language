# Proposal: what windows need next

**Status:** approved by the owner on 2026-12-24, with all four choices as recommended ([D-109](DECISIONS.md#d-109-what-windows-get-next--owner)). All of it is
built, and Android had [its own plan](CM-ANDROID-PROPOSAL.md). It is step 5 of the [report about Coiman](COIMAN-READINESS.md#6-order-of-work):
right-to-left text, pictures, a title bar of its own, then Android. The [four choices](#what-the-owner-decides) are at the end. What follows is the plan as it
was approved; what was built is in the spec, for [windows](CM-0.24-SPEC.md#919-windows) and for [pictures](CM-0.24-SPEC.md#921-pictures).

`std.gui` was compared with what Coiman uses today, and small programs were tried with 0.20.1. The numbers below come from that.

## What is missing

| | Today | Coiman needs it for |
|---|---|---|
| Right-to-left text, joined letters | Wrong, see the picture | Hebrew, Arabic (three kinds), Urdu, Hindi: 6 of its 24 languages |
| A mirrored window | Not there | The first five of these |
| Text for a program's own parts | **A program cannot get what a person types**, except through the text fields of `std.gui`. The report did not have this. | Its editor and its terminal; 19 files deal with typed, copied or pasted text |
| Pictures from files | A program can show pixels, but nothing reads a file | Pictures in tabs, pages and notebooks, and the icon of the program |
| SVG | Not there | The icons of files and folders: 3,647 in the three sets that come with it |
| A title bar of its own | Not there. The program also cannot ask if the window is maximized, set an icon or a smallest size | Coiman draws its own on all systems |
| Android | `run` gives an `Err` | The app |

![The same four lines: at the left as CM 0.20.1 draws them, at the right as they should be](pictures/text-0.20.png)

At the left the words of Hebrew, Arabic and Urdu run the wrong way, Arabic letters stand alone, and signs of Hindi are in the wrong place.

## Step 1: text

**The text decides its order.** A program changes nothing: `ui.label("שמור את main.rs עכשיו")` is right by itself. The rules are those
of Unicode ([UAX #9](https://www.unicode.org/reports/tr9/)), and a paragraph goes by its first letter, as in Coiman. Code always starts at the left.

**The font decides the shapes.** Fonts say which letters join and where signs go, in tables that `std.font` does not read yet (`GSUB` and
`GPOS`). Reading them also gives `->` and `!=` as one sign in fonts for code, which Coiman has as a setting.

**The window is mirrored by the library:**

```rust
ui.right_to_left = true
```

Then rows start at the right, `panel_left` is at the right, menus open to the left, and arrows turn around. Coiman does this by hand, in 34
places of 10 files, because egui cannot. Code, and what a program draws itself, stay as they are.

**A program can have its own text parts.** For something that has the focus, it gets what was typed, pasted and composed (Japanese, for
example), and the keys in their order. The names are chosen while building.

**Small things that the count showed:** text that is cut with `…` (29 files), layers above the rest (20), opening a web page (10), text
in italics (6) and struck through (4).

The cursor moves in reading order, and clicks and what is chosen go by where the letters are drawn, as in Coiman.

*Risk:* text could get slower. Text that needs none of this keeps today's way, and the time is measured before and after.

## Step 2: pictures

```rust
import std.image

let photo = image.open("photo.jpg")?
let icon = image.svg(read_file("rust.svg")?, 32, 32)?
```

- **PNG, JPEG, GIF (also moving ones), BMP and ICO** are read, and PNG is written, by CM itself. A trial of 169 lines, still without checks for
  broken files, read two PNG files exactly as the usual C library does. It is slower: 0.12 s instead of 0.01 s for a picture of a whole
  screen, and 0.75 s instead of 0.2 s for a photo of 8 million pixels. The real one is to be faster, and will be measured.
- **SVG as icons use it**: shapes, lines, gradients and groups. 3,562 of the 3,647 icons (98%) have nothing else. 66 more cut
  parts out, repeat parts or have a style sheet, which is built too if it stays small. The last 19 need filters or text.
- **WebP, TIFF and all of SVG** (filters, text) stay with the Rust libraries that Coiman uses now, behind functions for C. They are for files that a
  person opens, and reading them takes much more code.
- **Broken files** give an `Err`, and a size that a file only claims takes no memory. This is tested with thousands of broken files, because
  pictures come from strangers.

## Step 3: a title bar of its own

```rust
gui.run("Coiman", content, frame: false, icon: icon, smallest: (640.0, 400.0))
```

Without the frame, the library makes the edges of the window resize it, and the program says which part moves it. The system does the
moving, so that a window still snaps to the side of the screen. New are also: whether the window is maximized or minimized, opening it
maximized, the size of the screen, and the name by which desktops of Linux find the icon.

## Step 4: Android

A window, touch with several fingers, the phone's keyboard, and the parts of the screen that the system keeps. The drawing is made for it
already (OpenGL ES 2). Coiman's 848 lines of Java, for the keyboard and what is outside the window, can stay.

This step gets **its own short plan after step 3**. It depends on what the first three become, it needs the tools of Android, whose
site (`dl.google.com`) the environment of these sessions does not allow yet, and only a phone can show if it works.

## How each step is tested

No GitHub runs are needed for the first three, except for macOS.

| | |
|---|---|
| Text | Against the two libraries that Coiman uses or follows, `unicode-bidi` and HarfBuzz: many thousand made-up lines and all texts of Coiman's 24 languages must give the same order, letters and places. With the free Noto fonts, DejaVu and FreeSerif. |
| Pictures | Against the usual libraries, pixel by pixel. All 3,647 icons against resvg, which Coiman uses now. |
| Title bar, Linux | On a virtual screen with a real window manager (Openbox). |
| Windows | **With Wine, here.** Tried for this plan: a CM program built for Windows opened its window and took a click. It has no fonts of Windows, and it is not Windows: before a release, a run on the real one is still needed. |
| macOS | Not possible here. It needs a GitHub run or somebody with a Mac. |
| Both compilers | As always: the same C from both, no memory lost, and the whole suite. |

Two things can only be seen on the real systems: the fonts of Windows, and those of macOS. Some of Apple's fonts have their rules in a form of its
own, so on macOS Arabic would use Arial, which has the usual one.

## What is left out

- **Screen readers.** They need a part of their own on each system. (Left out then. Linux and Windows have them now:
  [D-136](DECISIONS.md#d-136-a-window-tells-what-is-in-it--provisional).)
- **Shaders**, for the one panel that has them.
- **Wayland without XWayland.** It works today, only less nicely. (Emoji in color were left out too, and are in 0.22.1:
  [D-121](DECISIONS.md#d-121-emoji-are-drawn-by-cm-with-the-fonts-of-the-system--provisional).)
- **Other scripts of India, Thai and more**, see the first choice.

## What the owner decides

1. **Scripts.** Hebrew, Arabic with Persian and Urdu, and Devanagari (Hindi) first: all that Coiman's languages need. The other scripts of India, and those
   of Southeast Asia, each have rules of their own and come later. *Recommended.*
2. **Mirroring.** The library mirrors the whole window with one switch, instead of each program doing it by hand. *Recommended.*
3. **Pictures.** PNG, JPEG, GIF, BMP, ICO and the SVG of icons in CM itself; WebP, TIFF and all of SVG stay with the Rust libraries at first.
   *Recommended.* With only the Rust libraries this step would be shorter, but every CM program that shows a picture would need them.
4. **Android.** After the first three, with its own plan. *Recommended.*

Each step is finished, tested in both compilers and put on the development branch by itself. When it goes to `main`, and with which number,
is decided then.
