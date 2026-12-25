# CM for Visual Studio Code

**Errors as you type**, in all files of the program, also before they are saved. The extension starts `cm lsp` (CM 0.19.3 or
later) for that.

**What a name is**, with the pointer on it: the type of a variable, or the declaration of a function, a type, a field or a
module, with the comments above it. **Go to Definition** (F12, or Ctrl+click) opens where it is declared. Both need CM
0.19.7 or later.

**Completion** offers the fields and methods after `value.`, the variants after `Type.`, what a module makes public after
`module.`, the variants in a pattern, the fields in `Point { }`, the parameters that a call can name, and the names in scope
elsewhere, also while the line is unfinished. **Find All References** (Shift+F12) lists where a name is used, **Rename
Symbol** (F2) renames it in all files and refuses a name that would make an error or change what another name means, and
the types of names declared without one show after them. These need CM 0.19.8 or later and VS Code 1.65 or later.

It looks for `cm` in `PATH` and where `cargo install` puts it; the setting `cm.path` names another one. After
a new `cm` is installed, the server starts again by itself. **CM: Restart Language Server** does it by hand, and the output
channel "CM" says what went wrong.

When you open a module, the server looks for the file that imports it, in its folder and those above in the workspace, and
checks that whole program. A file that nothing imports is a program of its own.

**Colors**: syntax highlighting for the CM language (`.cm` files): comments (`//`, `///`, `/* */`), strings
with escapes and `{expr}` interpolation, number literals, declaration and control-flow keywords,
types, function names, `Enum.Variant`, and operators such as `=>`, `..` and `..=`.

It also highlights CM inside Markdown code blocks fenced with ` ```cm ` or `~~~cm`, in the editor.
The Markdown preview uses its own highlighter, so it does not color CM.

The extension contains the client of the language server (`extension.js`), TextMate grammars (`syntaxes/cm.tmLanguage.json`, and
`syntaxes/cm.markdown-codeblock.tmLanguage.json` for Markdown) and a language configuration
(`language-configuration.json`). It needs no packages and no build step.

## Install locally

Pick one way, then restart VS Code (or run **Developer: Reload Window**).

**Link** the folder (edits to the grammar show up after a reload). On Windows a directory junction
needs no administrator rights:

```powershell
New-Item -ItemType Junction -Path "$HOME\.vscode\extensions\cm-language.cm-language-0.19.8" -Target "$PWD\editors\vscode"
```

On Linux or macOS:

```sh
ln -s "$PWD/editors/vscode" ~/.vscode/extensions/cm-language.cm-language-0.19.8
```

If `code --list-extensions` does not show `cm-language.cm-language` after a restart, VS Code has not
picked up the folder. Add an entry for it to `~/.vscode/extensions/extensions.json`, or use the
`vsce` package below.

**Copy** the folder instead:

```powershell
Copy-Item -Recurse editors\vscode "$HOME\.vscode\extensions\cm-language.cm-language-0.19.8"
```

**Package** it as a `.vsix` with [`vsce`](https://github.com/microsoft/vscode-vsce):

```powershell
cd editors\vscode
npx @vscode/vsce package
code --install-extension cm-language-0.19.8.vsix
```

`vsce` asks for confirmation because the extension has no `LICENSE` file and no `repository` field.

Run all commands from the repository root, except the `vsce` ones.
