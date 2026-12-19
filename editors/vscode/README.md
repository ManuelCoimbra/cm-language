# CM for Visual Studio Code

Syntax highlighting for the CM language (`.cm` files): comments (`//`, `///`, `/* */`), strings
with escapes and `{expr}` interpolation, number literals, declaration and control-flow keywords,
types, function names, `Enum.Variant`, and operators such as `=>`, `..` and `..=`.

It also highlights CM inside Markdown code blocks fenced with ` ```cm ` or `~~~cm`, in the editor.
The Markdown preview uses its own highlighter, so it does not color CM.

The extension contains only TextMate grammars (`syntaxes/cm.tmLanguage.json`, and
`syntaxes/cm.markdown-codeblock.tmLanguage.json` for Markdown) and a language configuration
(`language-configuration.json`). It has no code and no build step.

## Install locally

Pick one way, then restart VS Code (or run **Developer: Reload Window**).

**Link** the folder (edits to the grammar show up after a reload). On Windows a directory junction
needs no administrator rights:

```powershell
New-Item -ItemType Junction -Path "$HOME\.vscode\extensions\cm-language.cm-language-0.18.0" -Target "$PWD\editors\vscode"
```

On Linux or macOS:

```sh
ln -s "$PWD/editors/vscode" ~/.vscode/extensions/cm-language.cm-language-0.18.0
```

If `code --list-extensions` does not show `cm-language.cm-language` after a restart, VS Code has not
picked up the folder. Add an entry for it to `~/.vscode/extensions/extensions.json`, or use the
`vsce` package below.

**Copy** the folder instead:

```powershell
Copy-Item -Recurse editors\vscode "$HOME\.vscode\extensions\cm-language.cm-language-0.18.0"
```

**Package** it as a `.vsix` with [`vsce`](https://github.com/microsoft/vscode-vsce):

```powershell
cd editors\vscode
npx @vscode/vsce package
code --install-extension cm-language-0.18.0.vsix
```

`vsce` asks for confirmation because the extension has no `LICENSE` file and no `repository` field.

Run all commands from the repository root, except the `vsce` ones.
