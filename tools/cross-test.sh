#!/bin/bash
# Runs the test programs for Windows or for ARM64 on a Linux computer, without either of them.
#
#   cargo build --manifest-path compiler/Cargo.toml
#   tools/cross-test.sh windows    # with Wine and MinGW: packages wine64 and gcc-mingw-w64-x86-64
#   tools/cross-test.sh arm64      # with QEMU: qemu-user, qemu-user-binfmt and gcc-aarch64-linux-gnu
#   tools/cross-test.sh windows FILE...
#
# CM makes the C code, the other compiler builds it, and the output, the exit code and the check for lost
# memory have to be as on Linux. It does not replace a test on the real systems.
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
cm=${CM:-$root/compiler/target/debug/cm}
kind=${1:-}
case $kind in
    windows) cc="x86_64-w64-mingw32-gcc" run="wine" libs="-Wl,--stack,8388608 -lws2_32 -lbcrypt";;
    arm64) cc="aarch64-linux-gnu-gcc" run="qemu-aarch64 -L /usr/aarch64-linux-gnu" libs="-lm -ldl -lpthread";;
    *) sed -n '4,7s/^#   //p' "$0"; exit 2;;
esac
shift
[ $kind = windows ] || [ "$(uname -m)" = aarch64 ] || [ -e /proc/sys/fs/binfmt_misc/qemu-aarch64 ] ||
    echo "This computer does not start programs for ARM64 by itself (package qemu-user-binfmt), so tests that start others will fail."
for tool in "$cm" "$cc" "${run%% *}"; do command -v "$tool" >/dev/null || { echo "$tool is missing"; exit 2; }; done
files=()
for f in "$@"; do files+=("$(realpath "$f")"); done
[ $# -gt 0 ] || files=("$root"/tests/run/*.cm "$root"/tests/panic/*.cm)
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
export root cm kind cc run libs out
export CM_LEAK_CHECK=1 QEMU_LD_PREFIX=/usr/aarch64-linux-gnu
# Names with letters like é need a locale that has them, and Wine wants a folder of its own.
export LC_ALL=C.UTF-8 WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml=" WINEPREFIX=${WINEPREFIX:-$HOME/.cache/cm-wine}
mkdir -p "$(dirname "$WINEPREFIX")"
unset TMPDIR TEMP TMP
[ "$kind" = arm64 ] || wineboot -i >/dev/null 2>&1

# What Wine does not have, so that a failure of these says nothing about Windows.
lacks() {
    [ "$kind" = windows ] || return 1
    case $1 in
        run-files) echo "links, and watching folders in folders";;
        run-processes) echo "programs in a terminal";;
        run-system) echo "the programs sort and findstr as on Windows";;
        run-time_zones) echo "the library ICU";;
        *) return 1;;
    esac
}

try() {
    f=$1 dir=$(dirname "$1") n=$(basename "$(dirname "$1")")-$(basename "$1" .cm) wrong=
    mkdir -p "$out/$n"
    "$cm" emit-c "$f" -o "$out/$n.c" >/dev/null 2>&1 || { echo "BAD $n: CM cannot compile it"; return; }
    # The C files of `@link`, which are next to the program.
    linked=(); for i in $(sed -n 's/^@link(.*include: "\([^"]*\)".*/\1/p' "$f"); do linked+=("-I$dir/$i"); done
    for l in $(sed -n '2s|^/\* Links with: \(.*\) \*/.*|\1|p' "$out/$n.c" | tr ',' ' '); do case $l in *.c) linked+=("$dir/$l");; esac; done
    $cc -std=c11 -O1 -w -o "$out/$n.exe" "$out/$n.c" ${linked[@]+"${linked[@]}"} $libs 2>/dev/null || { echo "BAD $n: the C compiler failed"; return; }
    cd "$out/$n" || return
    timeout 120 $run "$out/$n.exe" >"$out/$n.o" 2>"$out/$n.e" </dev/null; code=$?
    # A wrong use of memory in the program ends with another code and a report. This is Wine itself, about once in 700 times.
    if [ "$kind" = windows ] && [ $code = 139 ]; then
        echo "WINE $n: Wine crashed, so it runs again"
        timeout 120 $run "$out/$n.exe" >"$out/$n.o" 2>"$out/$n.e" </dev/null; code=$?
    fi
    if [[ $n == panic-* ]]; then
        [ $code = 101 ] || wrong=" exit code $code"
        while IFS= read -r want; do grep -qF -- "$want" "$out/$n.e" || wrong="$wrong; no panic '$want'"; done < <(sed -n 's/^ *\/\/ panic: *//p' "$f" | tr -d '\r')
    else
        want=$(sed -n 's/^ *\/\/ exit: *//p' "$f" | tr -d '\r' | head -1)
        [ $code = "${want:-0}" ] || wrong=" exit code $code, $(tail -n 2 "$out/$n.e" | tr -d '\r' | tr '\n' ' ')"
        [ "${want:-0}" != 0 ] || grep -q 'exit: 0' "$out/$n.e" || wrong="$wrong; lost memory"
        [ ! -f "${f%.cm}.out" ] || cmp -s <(tr -d '\r' <"$out/$n.o") <(tr -d '\r' <"${f%.cm}.out") || wrong="$wrong; different output"
    fi
    if [ -z "$wrong" ]; then echo "ok $n"; elif why=$(lacks "$n"); then echo "WINE $n: it lacks $why"; else echo "BAD $n:$wrong"; fi
}
export -f try lacks
printf '%s\0' "${files[@]}" | xargs -0 -P "${JOBS:-4}" -I{} bash -c 'ulimit -n 1024; try "$1"' _ {} >"$out/all" 2>/dev/null
grep -v '^ok' "$out/all" | sort
echo "$(grep -c '^ok' "$out/all") of ${#files[@]} programs passed"
! grep -q '^BAD' "$out/all"
