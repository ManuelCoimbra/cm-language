#!/bin/sh
# Makes compiler/src/android/classes.txt: the Java classes of an app (compiler/src/android/*.java) as Android
# runs them, in base64. They are in CM, so that nobody needs a Java compiler to build an app. Run it after
# every change of the Java files; the tests say when it was forgotten.
#
# Needs Java, and the Android SDK (ANDROID_HOME) with a platform and build tools.
set -e
cd "$(dirname "$0")/../compiler/src/android"
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
tools=$(ls -d "$sdk"/build-tools/*/ | sort -V | tail -1)
platform=$(ls "$sdk"/platforms/*/android.jar | sort -V | tail -1)
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
javac -nowarn -Xlint:-options --release 8 -cp "$platform" -d "$temp/classes" CmActivity.java CmTyping.java
java -cp "$tools/lib/d8.jar" com.android.tools.r8.D8 --release --min-api 26 --lib "$platform" --output "$temp" $(find "$temp/classes" -name '*.class')
{
    # What they are made from, for the tests.
    echo "cksum $(cat CmActivity.java CmTyping.java | cksum)"
    base64 < "$temp/classes.dex" | tr -d '\n' | fold -w 120
    echo
} > "$temp/classes.txt"
mv "$temp/classes.txt" classes.txt
ls -l classes.txt
