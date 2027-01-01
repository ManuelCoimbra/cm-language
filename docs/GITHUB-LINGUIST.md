# GitHub Linguist Support

This document tracks the work required for GitHub.com to recognise CM as a language in repository statistics and to highlight `.cm` source files.

## Current state

- CM source files use the `.cm` extension.
- The repository already contains a TextMate grammar at [`editors/vscode/syntaxes/cm.tmLanguage.json`](../editors/vscode/syntaxes/cm.tmLanguage.json).
- The grammar declares the `source.cm` scope and covers CM comments, strings and interpolation, numbers, attributes, declarations, keywords, constants, types, calls and operators.
- The grammar is currently registered by the VS Code extension. GitHub does not automatically load grammars from this repository.
- The grammar and language implementation are available under the repository's MIT or Apache-2.0 licensing terms.

## What GitHub needs

GitHub uses [Linguist](https://github.com/github-linguist/linguist) for language detection, repository language statistics and the selection of syntax grammars.

CM needs an upstream Linguist contribution. That contribution should:

1. Add CM to `lib/linguist/languages.yml`.
2. Register `.cm` as the source extension.
3. Set a unique language identifier and a TextMate scope of `source.cm`.
4. Add the CM TextMate grammar to Linguist's vendored grammars.
5. Set a language colour that follows CM's own visual identity.
6. Add representative CM samples and tests for language detection.
7. Pass Linguist's test suite and meet its file-usage requirements.

The existing grammar is the starting point for the upstream grammar. Review it against the current CM specification before submitting it. Keep the grammar's licence and provenance clear.

## Adoption requirement

Linguist's contribution guidance currently requires evidence of real-world use for a new file extension. The usual threshold is 2,000 indexed files across GitHub. A lower threshold can apply to extensions used once per repository. The evidence must be distributed across distinct repositories and users, rather than generated in one repository.

Do not create artificial repositories or duplicate files to reach the threshold. Track genuine projects that use CM and retain the GitHub code-search queries used to measure adoption.

Check the current [Linguist contribution guide](https://github.com/github-linguist/linguist/blob/main/CONTRIBUTING.md) and [agent implementation notes](https://github.com/github-linguist/linguist/blob/main/AGENTS.md) before opening the contribution, because requirements can change.

## Language colour

The repository language bar colour comes from the CM entry in Linguist's `languages.yml`. It is independent of the TextMate grammar.

Choose the final hexadecimal colour from CM's established branding before submitting the Linguist change. Do not copy another language's colour merely because that language is a useful technical comparison.

## What does not enable GitHub support

A repository-level `.gitattributes` rule such as:

```gitattributes
*.cm linguist-language=CM
```

cannot register a new language or provide a grammar that GitHub does not already know. It only overrides classification to a language already recognised by Linguist. Do not add this rule as a substitute for upstream support.

## Repository readiness checklist

- [x] Use the dedicated `.cm` extension.
- [x] Maintain a TextMate grammar with the `source.cm` scope.
- [x] Keep the grammar in a public, stable repository path.
- [x] Keep the grammar under a licence compatible with Linguist.
- [ ] Review grammar coverage against the current CM specification.
- [ ] Add independent public projects that use CM.
- [ ] Reach the applicable Linguist file-usage threshold.
- [ ] Prepare code-search evidence for the contribution.
- [ ] Submit the language definition and grammar to GitHub Linguist.
- [ ] Confirm that GitHub recognises CM and highlights `.cm` files after the upstream change is released.

## Useful references

- [GitHub Linguist](https://github.com/github-linguist/linguist)
- [Language definitions](https://github.com/github-linguist/linguist/blob/main/lib/linguist/languages.yml)
- [Vendored grammar index](https://github.com/github-linguist/linguist/blob/main/vendor/README.md)
- [Contribution guide](https://github.com/github-linguist/linguist/blob/main/CONTRIBUTING.md)
- [Linguist overrides](https://github.com/github-linguist/linguist/blob/main/docs/overrides.md)
