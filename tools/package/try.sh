#!/bin/bash
# Runs the programs of `tests/run` with an installed CM: CM=<path of cm> try.sh
tests=$(cd "$(dirname "$0")/../../tests/run" && pwd)
# Some of them write files where they run.
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
cd "$temp"
export CM_CACHE=
good=0 bad=0
for f in "$tests"/*.cm; do
    want=0
    while read -r line; do
        case $line in "// exit: "*) line=${line#// exit: }; want=${line%$'\r'};; esac
    done < "$f"
    out=$("$CM" run "$f" 2>&1 < /dev/null) && code=0 || code=$?
    expected=$(< "${f%.cm}.out")
    if [ "$code" = "$want" ] && [ "${out//$'\r'/}" = "${expected//$'\r'/}" ]; then
        good=$((good + 1))
    else
        bad=$((bad + 1))
        echo "$f: exit $code"
        echo "${out:0:600}"
    fi
done
echo "$good passed, $bad failed"
[ $bad = 0 ]
