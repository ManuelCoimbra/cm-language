# CM for Visual Studio Code

Syntax highlighting for the CM language (`.cm` files): comments (`//`, `///`, `/* */`), strings
with escapes and `{expr}` interpolation, number literals, declaration and control-flow keywords,
types, function names, `Enum.Variant`, and operators such as `=>`, `..` and `..=`.

The extension contains only a TextMate grammar (`syntaxes/cm.tmLanguage.json`) and a language
configuration (`language-configuration.json`). It has no code and no build step.

## Install locally

Pick one way, then restart VS Code (or run **Developer: Reload Window**).

**Symlink** (edits to the grammar show up after a reload). In PowerShell, run as administrator or
with Developer Mode on:

```powershell
New-Item -ItemType SymbolicLink -Path "$HOME\.vscode\extensions\cm-language" -Target "$PWD\editors\vscode"
```

On Linux or macOS:

```sh
ln -s "$PWD/editors/vscode" ~/.vscode/extensions/cm-language
```

**Copy** the folder instead:

```powershell
Copy-Item -Recurse editors\vscode "$HOME\.vscode\extensions\cm-language"
```

**Package** it as a `.vsix` with [`vsce`](https://github.com/microsoft/vscode-vsce):

```powershell
cd editors\vscode
npx @vscode/vsce package
code --install-extension cm-language-0.3.0.vsix
```

`vsce` asks for confirmation because the extension has no `LICENSE` file and no `repository` field.

Run all commands from the repository root, except the `vsce` ones.
