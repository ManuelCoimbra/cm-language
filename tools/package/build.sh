#!/bin/bash
# Makes the package of CM for this system: build.sh <cm> <folder> [<llvm-mingw>]
#
# <cm> is the program to pack and <folder> the new folder for the package. On Windows <llvm-mingw> is the unpacked
# LLVM-MinGW, whose parts for C programs on this kind of processor go into the package.
set -euo pipefail
cm=$1 out=$2 llvm=${3:-}
root=$(cd "$(dirname "$0")/../.." && pwd)
[ ! -e "$out" ] || { echo "$out exists already"; exit 1; }
mkdir -p "$out/docs" "$out/editors"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/compiler/Cargo.toml" | head -1)
short=${version%.*}
cp "$root/docs/GUIDE.md" "$root/docs/CM-$short-SPEC.md" "$root/docs/DECISIONS.md" "$out/docs/"
cp -R "$root/examples" "$out/"
cp -R "$root/editors/vscode" "$out/editors/"
case $cm in
    *.exe)
        cp "$cm" "$out/cm.exe"
        cp "$root/tools/package/install.cmd" "$root/tools/package/install.ps1" "$out/";;
    *)
        mkdir "$out/bin"
        cp "$cm" "$out/bin/cm"
        chmod +x "$out/bin/cm"
        cp "$root/tools/package/install.sh" "$out/";;
esac
[ -n "$llvm" ] || exit 0

# The compiler, its linker, the headers, and the libraries of Windows.
mkdir -p "$out/cc/bin" "$out/cc/lib"
cp "$llvm"/LICENSE* "$out/cc/"
cp "$llvm"/bin/clang.exe "$llvm"/bin/ld.lld.exe "$llvm"/bin/*.dll "$out/cc/bin/"
for f in "$llvm"/bin/clang-[0-9]*.exe "$llvm"/bin/*.cfg; do [ ! -e "$f" ] || cp "$f" "$out/cc/bin/"; done
cp -R "$llvm/lib/clang" "$out/cc/lib/"
cp -R "$llvm/x86_64-w64-mingw32" "$out/cc/"
# `include` of the target can be a copy of a folder that all targets share.
[ ! -d "$llvm/include" ] || cp -R "$llvm/include" "$out/cc/"
# What is for C++, for other processors and for looking for mistakes.
rm -rf "$out"/cc/include/c++ "$out"/cc/x86_64-w64-mingw32/{include/c++,share,bin}
find "$out/cc/lib/clang" -type f \( -name '*.a' -o -name '*.lib' -o -name '*.dll' \) ! -name '*builtins-x86_64*' -delete
rm -f "$out"/cc/bin/{liblldb*,libpython*,libomp*,aarch64-*,arm64ec-*,armv7-*,i686-*}
# The compiler itself needs the `libc++.dll` in `bin`.
find "$out/cc/lib" "$out/cc/x86_64-w64-mingw32" -type f \( -name 'libc++*' -o -name '*asan*' \) -delete
# A part that is missing would make CM take another compiler without a word.
"$out/cc/bin/clang.exe" --version
