# What only a person can see

Two programs show, page by page, what programs with windows can do, and say what each page should look like. Whoever looks
chooses `Right` or `Wrong`, and can write what is wrong. The programs send nothing: the last page has a report to copy.

| Program | For |
|---|---|
| `computer.cm` | Windows, macOS and Linux |
| `phone.cm` | phones and tablets with Android; on a computer it is a small window |

The answers are kept in `answers.json`, so a program can be closed in the middle. Remove that file to start again.

## On a computer

It needs Rust and a C compiler (see [the main page](../../README.md#build-the-compiler)). From the folder of the repository:

```
cd compiler
cargo build --release --locked
cd ../tools/look
../../compiler/target/release/cm doctor
../../compiler/target/release/cm run computer.cm
```

`cm doctor` says which C compiler is used. The report is in `report.txt` too.

What has been tried only with Wine, and not on real Windows, is most worth a look:

1. **Page 7, as large as the screen.** The title bar is the program's own. Real Windows may add a second one above it, or cut
   off some points at the edges. The blue line around the page has to be visible on all four sides.
2. **Page 8.** Snapping to the sides, the shadow and the round corners come from Windows, although it does not draw the frame.
3. **Page 2.** Emoji from the panel of Windows, accents of two keys, and the clipboard with other programs.
4. **Page 4.** Emoji in color. Windows has no flags, so there are letters such as DE, unless a font with flags is installed, whose
   file has `flags` or `emoji` in its name.
5. **Page 1.** Two screens with different sizes of letters.

A picture of the screen helps with everything that is wrong.

## On a phone

It needs Android 8 or newer, and on the computer the SDK of Android, which Android Studio brings. `cm doctor` says what is
missing. The phone needs "USB debugging", in its options for developers.

```
cm build --android phone.cm
adb install -r phone.apk
adb shell am start -n cm.look.phone/cm.app.CmActivity
adb logcat -s CM
```

The last line shows what the program prints. If the app ends by itself, the reason is there, or in `adb logcat -b crash`.
The report is on the last page of the app. It also says which fonts the letters and the emoji come from, since each maker of phones has others.

## What needs no person

- `cargo test --release --locked` in `compiler/` runs all test programs. On Windows it is worth doing twice, with `CM_CC` set to
  `cl` and to `gcc` or `clang`. If something fails, all of its text matters.
- `cm build ../../tests/run/window.cm -o window.exe`, and then `window.exe` with `CM_TEST_WINDOW` set to `1`, opens a real window and
  tries it. What it prints has to be the same as `tests/run/window.out`.
- `tools/android-test.sh` runs the test programs on a phone.
