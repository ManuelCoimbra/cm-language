# Proposal: packages

**Status:** approved by the owner on 2026-12-25, with the recommended choices. Steps 1 to 3 are in CM 0.24.0, in both compilers
([D-126](DECISIONS.md#d-126-packages-stay-with-their-authors--provisional), [spec](CM-0.24-SPEC.md) §1.3 and §14). Step 4 waits for the first package of somebody else.

A CM program can use files of its own folder and the library that comes with CM. Code of others has to be copied by hand, and nobody knows afterwards which version it
was. This plan lets a program name what it uses:

```
$ cm add https://github.com/ana/charts
added charts 1.2.0 (12 files; it reads or writes files)
```

```rust
import charts
import charts.axes.{Axis}

print(charts.bar([3, 1, 2]))
```

## What a package is

A folder with `.cm` files and a file `cm.toml`. The same file is in a program that uses packages:

```toml
[package]                 # only in a package
name = "charts"
version = "1.2.0"
cm = "0.24"               # the oldest CM that it works with
license = "MIT"

[packages]                # what this program or package uses
charts = { git = "https://github.com/ana/charts", version = "1.2.0" }
shapes = { path = "../shapes" }
```

`import charts` loads `charts.cm` of the package, and `import charts.axes` its `axes.cm`. Inside the package, imports start at its own folder, and it sees only the packages that it
names itself. A package and a file of the program with the same name are an error, so that neither can take the other's place unnoticed. Programs without `cm.toml` stay as they are.

## The commands

| | |
|---|---|
| `cm add <address>` | Takes the newest version, or `<address>@1.2.0`, and writes it into `cm.toml`. |
| `cm remove <name>` | Takes it out. |
| `cm update [name]` | Goes to newer versions, and says from which to which. Nothing else ever does that. |
| `cm packages` | Lists what the program uses, also through others: version, license, and whether it reads files, uses the network, starts programs or has C. |
| `cm packages --copy` | Puts all of them into the folder `packages` of the program, for building without a network and for keeping them in its repository. |

`cm run`, `cm build`, `cm check` and `cm test` fetch what is missing the first time. After that they need no network. `cm lsp` only tells that it is missing, so that
opening a folder runs nothing.

## Fixed versions and checksums

- `cm.toml` has exact versions. `cm.lock` beside it has, for every package, also those that others use, the commit and a SHA-256 of its files. Both files belong in the repository of the program.
- A version is a tag of Git, `v1.2.0`. A tag can be moved to other code later. Then the checksum is wrong, and CM stops with an error that says so instead of building it.
- The checksum is made from the names and contents of the files, and not from an archive of a website, whose bytes the website may pack in another way one day.
- If two packages need `shapes` 1.1.0 and 1.3.0, the program gets 1.3.0: the smallest that is enough for both. A newer 1.4.0 is not taken by itself. That is how
  [Go does it](https://go.dev/ref/mod#minimal-version-selection), and a build today and in a year uses the same code. It is also a short piece of code, where other ways need a solver.
- 1.x and 2.x of one package in one program are an error at first, which names who needs which.

## Safety

What happened to others shaped this part:

- In September 2025 a worm went through npm. It ran by itself in a [script at installation](https://unit42.paloaltonetworks.com/npm-supply-chain-attack/), stole passwords, and
  published itself with them in more packages.
- In the same month two [packages for Rust](https://blog.rust-lang.org/2025/09/24/crates.io-malicious-crates-fasterlog-and-asyncprintln/) with names almost like a well-known one looked for keys of
  crypto wallets. They did it when the program ran, not when it was built.

So for CM:

1. **A package cannot run anything when it is added or built.** There are no scripts for it. A package that needs a C library names it with `@link`, as programs do now.
2. **The address is the name.** `cm add charts` does not exist, so nobody can wait for a typing mistake behind a name like `chart`.
3. **CM says what a package can do** when it is added, and when an update can do more than before: `it now also uses the network`. It knows that from the imports of `std`. For a package with C it can only say
   that there is C.
4. **Nothing changes by itself.** A bad version reaches only those who run `cm update` while it is there.

What this does not do: it does not make a package harmless. Whoever adds one runs its code, with all that the program may do. Go's
[checksum database](https://go.dev/ref/mod#checksum-database) also tells whether everybody else got the same files, and other tools wait some days before they take a new version. Both need a server that
keeps a list. The dates in Git are written by the author, so they are no help for that.

## Where they are stored

**With their authors, in any Git repository.** CM asks the `git` on the computer to fetch them. That gives encrypted connections, private repositories and logins without new code, which matters because
CM has no HTTPS of its own yet. On the computer, each version is once in a folder of the user, next to what `cm run` keeps, and is not changed there.

| | Costs | Good | Bad |
|---|---|---|---|
| **A. Git repositories** | Nothing | No server, no accounts, no passwords that somebody could steal from CM | No search. If an author deletes the repository, only copies are left. |
| **B. A, and a list** in a repository of CM | Some minutes for each new package | Short names and a search. Somebody looks at each new entry. | Somebody has to do that. |
| **C. A website** like crates.io | A server, every month, and someone who answers when something is bad | Nothing can disappear, and new versions can wait some days | Far too much for a language with one user |

A can become B, and B can become C, without changing a program: the address stays valid.

## Who may publish

With A, everybody: a version is published when its author pushes the tag. `cm publish` checks before that: the tests pass, the version is new, `cm.toml` is complete, and no public function is gone
or different without a new first number. It then makes the tag, and the author pushes it. Nobody asks CM for permission, and CM keeps no list of who may do what.

With B, the owner of the list decides what gets in, by merging.

## The steps

| | | About |
|---|---|---|
| 1 | `cm.toml`, packages with `path`, imports from them, in both compilers and for editors | 350 lines each |
| 2 | `git`, `cm.lock`, checksums, `cm add`, `remove` and `update` | 500 lines each |
| 3 | `cm packages`, what a package can do, `--copy` | 200 lines each |
| 4 | `cm publish` | 250 lines each |

Each step is of use by itself. Step 1 is enough for sharing code between programs on one computer, such as the parts of Coiman that are in CM.

It is tested without a network: Git can fetch from a folder. The tests cover moved tags, deleted versions, changed files on the computer, circles of packages, names that only differ in capital letters, links that lead out of
the package, and a stop in the middle of fetching.

## What is left out at first

- Two first numbers of one package in one program.
- Parts of a package that can be switched on, as `features` in Rust.
- Ready-built packages. CM builds all from source, and keeps the parts that did not change.
- More than one program in one repository with a common `cm.lock`.

## What the owner decides

1. **Where packages are.** *Recommended:* A, Git repositories, and B once there are about ten packages.
2. **Who may publish.** *Recommended:* everybody, with a tag in their own repository. The list of B, when it comes, is the owner's.
3. **C in packages.** *Recommended:* yes, and `cm add` says it. Without C there would be no packages for SQLite and the like. With it, such a package can do anything, which CM cannot see.
4. **How much now.** *Recommended:* steps 1 to 3, and `cm publish` when the first package of somebody else is wanted.
