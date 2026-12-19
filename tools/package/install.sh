#!/bin/sh
# Installs CM for this user, without `sudo`. `sh install.sh --remove` takes it away again.
set -eu
target=${CM_HOME:-"$HOME/.cm"}
source=$(cd "$(dirname "$0")" && pwd)
line="export PATH=\"$target/bin:\$PATH\" # CM"

# The files that the shells of Linux and macOS read when they start.
profiles="$HOME/.profile $HOME/.bash_profile $HOME/.bashrc $HOME/.zshrc"
case ${SHELL:-} in */zsh) main="$HOME/.zshrc";; */bash) main="$HOME/.bashrc";; *) main="$HOME/.profile";; esac
# The terminal of macOS starts zsh, whatever the shell of this script.
[ "$(uname)" != Darwin ] || main="$HOME/.zshrc"

if [ -e "$target" ] && [ ! -x "$target/bin/cm" ]; then
    echo "The folder $target exists and is not CM's. Nothing was changed."
    exit 1
fi
case ${1:-} in
    --remove)
        rm -rf "$target"
        for f in $profiles; do
            if [ -f "$f" ] && grep -qF "$line" "$f"; then
                grep -vF "$line" "$f" > "$f.cm-new" || true
                cat "$f.cm-new" > "$f" # keeps its owner and permissions, and links
                rm "$f.cm-new"
            fi
        done
        echo "CM is removed."
        exit 0;;
    "") ;;
    *) echo "unknown option $1 (there is only --remove)"; exit 2;;
esac
if [ "$source" = "$target" ]; then
    echo "Run the installer from the unpacked package, not from $target."
    exit 1
fi
echo "Installing CM in $target ..."
rm -rf "$target"
mkdir -p "$target"
cp -R "$source/." "$target/"
for f in $profiles; do
    # Files that are there already, and the one of the shell in use.
    if [ -f "$f" ] || [ "$f" = "$main" ]; then
        grep -qF "$line" "$f" 2>/dev/null || printf '\n%s\n' "$line" >> "$f"
    fi
done
"$target/bin/cm" doctor || {
    code=$?
    echo "CM is installed, but it needs the C compiler above before it can build programs."
    exit $code
}
echo
echo "Open a new terminal and try: cm doctor"
echo "The guide is $target/docs/GUIDE.md"
