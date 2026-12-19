#!/bin/bash
# Runs the test programs on an Android phone (64-bit ARM, Android 7 or later) connected with USB
# debugging. Needs the Android SDK with its NDK and platform tools.
#
#   cargo build --manifest-path compiler/Cargo.toml
#   tools/android-test.sh          # every program in tests/run, tests/panic and examples
#   tools/android-test.sh FILE...  # only these programs
#
# CM makes the C code here, the NDK compiles it, and the phone runs it in a folder of
# /data/local/tmp that is removed at the end.
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
cm=${CM:-$root/compiler/target/debug/cm}
sdk=${ANDROID_HOME:-${LOCALAPPDATA:-$HOME}/Android/Sdk}
[ -d "$sdk" ] || sdk=$HOME/Library/Android/sdk
ndk=${ANDROID_NDK_HOME:-$(ls -d "$sdk"/ndk/*/ 2>/dev/null | sort -V | tail -1)}
clang=$(ls "$ndk"/toolchains/llvm/prebuilt/*/bin/clang "$ndk"/toolchains/llvm/prebuilt/*/bin/clang.exe 2>/dev/null | head -1)
adb=$(command -v adb || ls "$sdk"/platform-tools/adb "$sdk"/platform-tools/adb.exe 2>/dev/null | head -1)
[ -n "$clang" ] || { echo "no NDK found; set ANDROID_NDK_HOME"; exit 2; }
[ -n "$adb" ] || { echo "no adb found; install the SDK platform tools"; exit 2; }
export MSYS_NO_PATHCONV=1 # Git Bash would change the paths on the phone
"$adb" get-state >/dev/null 2>&1 || { echo "no phone connected with USB debugging"; exit 2; }

files=("$@")
[ $# -gt 0 ] || files=("$root"/tests/run/*.cm "$root"/tests/panic/*.cm "$root"/examples/*.cm)
native() { if command -v cygpath >/dev/null; then cygpath -m "$1"; else echo "$1"; fi; }
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
mkdir "$out/bin"

build() {
    f=$1 n=$(basename "$(dirname "$f")")-$(basename "$f" .cm)
    "$cm" emit-c "$(native "$f")" -o "$(native "$out")/$n.c" >/dev/null || { echo "$n: CM cannot compile it" | tee -a "$out/failed"; return; }
    "$clang" --target=aarch64-linux-android24 -std=c11 -O2 -w -o "$(native "$out")/bin/$n" "$(native "$out")/$n.c" -lm \
        || echo "$n: the C compiler failed" | tee -a "$out/failed"
    [ -f "${f%.cm}.out" ] && tr -d '\r' < "${f%.cm}.out" > "$out/bin/$n.want"
}
export -f build native
export cm clang out
printf '%s\0' "${files[@]}" | xargs -0 -P "${JOBS:-4}" -I{} bash -c 'build "$1"' _ {}

cat > "$out/bin/all.sh" <<'EOF'
cd "$(dirname "$0")" || exit 1
ok=0 bad=0
for f in *; do
    case $f in *.want|all.sh) continue;; esac
    chmod 755 "$f"; mkdir w; cd w
    CM_LEAK_CHECK=1 ../"$f" >../.o 2>../.e </dev/null; c=$?
    cd ..; rm -rf w; r=
    case $f in
        panic-*) [ $c = 101 ] || r="exit code $c";;
        *) grep -q 'exit: 0$' .e || r="exit code $c, $(tail -n 1 .e)"
           [ ! -f "$f.want" ] || cmp -s .o "$f.want" || r="$r different output";;
    esac
    if [ -z "$r" ]; then ok=$((ok+1)); else bad=$((bad+1)); echo "$f: $r"; fi
done
echo "$ok passed, $bad failed on Android $(getprop ro.build.version.release) ($(getprop ro.product.cpu.abi))"
[ $bad = 0 ] && [ $ok -gt 0 ]
EOF
there=/data/local/tmp/cm-tests-$$
"$adb" push "$(native "$out")/bin" "$there" >/dev/null
"$adb" shell sh "$there/all.sh"
code=$?
"$adb" shell rm -rf "$there"
[ ! -f "$out/failed" ] && exit $code
exit 1
