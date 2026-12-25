# Proposal: windows on Android

**Status:** built, with the recommended choices, after the owner said yes on 2026-12-25. It is step 4 of the [plan for windows](CM-WINDOWS-PROPOSAL.md). It was tried in an emulator with Android 9, 14 and 17, and on a phone with Android 17.
What follows is the plan as it was. Two things became different, and the [decisions](DECISIONS.md) D-118 and D-119 say why: the window is the part that nothing covers, so there is no `ui.safe()`,
and signing an app needs Java, though not its compiler. The spec has the rest in §9.19 and §14.

CM programs without a window run on Android, and are tested there by hand, on a tablet with Android 16 and a phone with Android 13. `gui.run` gives an `Err` there.
This plan is about what is missing, and what of it can be tested without a phone.

## What there is

- **Drawing.** `std.gui` draws with OpenGL ES 2 already, and all of its text and pictures are made by CM. Nothing of that changes.
- **Coiman's app.** It shows what a real program needs. It is a `NativeActivity`, 500 lines of Rust and 848 of Java around the editor, a changed
  `winit` for keys and mice, and a script that packs the app. The Java does two things: the text of the keyboard (`TypingView`, 241 lines), and what only Java
  can ask of Android (files of other apps, work in the background).

## What is missing

| | |
|---|---|
| The window | It comes and goes while the program runs: when another app is in front, Android takes the surface away with everything that was in it. |
| The edges | The bars of the system, the camera and the keyboard cover parts of the window. |
| Text | Keyboards change words that were typed already, and tell that only to a view in Java. |
| The app | An APK with a manifest, an icon and a signature. A program is a library in it. |

## The steps

**1. Touch in `std.gui` (built).** Nothing changes for a program: a tap is a click, a finger that moves scrolls and lets go with a swing, a finger that stays
is the right button, and texts have handles to choose with. For what a program draws itself, like a map, there are `ui.drags`, `ui.pinch` and
`ui.touches`, and `ui.is_touch` says whether fingers are used. The spec's §9.19 describes it, and D-116 in the [decisions](DECISIONS.md) says why it is so.

**2. The window.** `std.window` gets a part for Android, as it has one for each other system: the surface, the size, the density, keys, mice and pens, the
clipboard, and the button to go back, which comes as `Escape`. When the surface comes back, the library gives the hardware its pictures again.

```rust
gui.run("Notes", |var ui| {
    let safe = ui.safe()   // without the bars, the camera and the keyboard; all of the window on a computer
    ui.in_rect(safe, |var ui| { ... })
}).unwrap()
```

The panels of `std.gui` keep to this part by themselves. `ui.safe()` is for programs that place things themselves.

**3. Text.** A view in Java of about 250 lines, made after that of Coiman's app. It is compiled once and is in CM as bytes, so that nobody
needs Java to build an app.

**4. The app.** `cm build --android notes.cm` makes `notes.apk`. The name, the icon and the permissions are in a file beside the program. CM calls the tools of
Android for it, as it calls a C compiler now, and `cm doctor` says which are missing. A program that brings its own Java and manifest, as Coiman does, takes
only the library: `cm build --android --lib`.

## How it is tested

| | |
|---|---|
| Touch | Here, without a window (`tests/run/gui_touch.cm`), and with thousands of fingers at random. How it feels, only a phone can show. |
| The part in C | Here it can only be compiled, with the tools of Android. An emulator would need a kind of processor access that this environment does not have. |
| Everything else | **On a phone.** The owner gets an APK that says on its screen what to try, and shows what the program saw. It would take several rounds. |

It needs `dl.google.com`, from which the tools of Android come, and which the environment of these sessions does not allow yet: the NDK, the packing tools and one
file with the interfaces of Android, about 1 GB.

## What is left out at first

- **Choosing files** of other apps (`std.dialog`). It needs more Java, and Coiman has its own.
- **Work in the background.** Also Coiman's own.
- **Screen readers**, as on the other systems.
- **32-bit devices.** Coiman's app is for ARM64 only, too.
- **Google Play.** It asks for a bundle with a key of the store. The APK is for installing by hand, as Coiman's.

## What the owner decides

1. **Whether to go on now.** The next step is the window, and from there on every try needs a phone and somebody who holds it. *Recommended*, if there is time for some
   rounds of trying. Otherwise the port of Coiman can begin on computers, and Android waits.
2. **Who makes the app.** `cm build --android` makes a whole APK. *Recommended*, because otherwise each program needs a script like Coiman's, of 111 lines.
   With only `--lib` this plan would be shorter by step 4, and would be enough for Coiman.
3. **The view for text** comes with CM. *Recommended.* Without it, keyboards write only plain letters, without accents, suggestions or other alphabets.
4. **Downloading the tools**: `dl.google.com` is allowed for these sessions. Needed for all that is left.
