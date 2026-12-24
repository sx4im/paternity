# Security

paternity reads code that nobody has checked, so every file it gets is treated as hostile.

## What it never does

- It never runs, builds, imports or evaluates anything from the projects it compares.
- It never uploads anything. The network is used only when you name a repository, and only to fetch it.
- It never writes a file of a remote repository to your disk. git fetches into a bare repository in a private
  temporary folder, without a checkout, and the files are read from its object store. The folder is removed at the end.
- It never replaces a file that is not one of its own reports.

## How that is enforced

| Part | Measure |
|---|---|
| Engine | Rust without `unsafe` (the compiler forbids it) and without a single dependency. It does no input or output of its own. |
| npm package and web page | The engine is a WebAssembly module that **imports nothing**. It has no way to open a file or a connection. The launcher refuses to run a module that imports anything. |
| git | Only `https`. Other protocols are off, and so are hooks, `ext::` helpers, submodules, credential prompts, lazy fetching and `GIT_*` variables of the surroundings. |
| Repositories made to do harm | Links are not followed. What git lists is limited to 150 MB, which stops trees that unfold to billions of paths. A project of more than 600 MB of code is refused. |
| Reports | HTML reports contain no JavaScript and forbid it with a content security policy. Names, comments and messages from the projects are escaped, and control characters, including those that change the direction of text, are made visible. |
| Web page | A report is shown in a sandboxed frame without scripts. The only hosts that the page may contact are `api.github.com` and `raw.githubusercontent.com`. |
| Time | The work grows with the size of the input. Tests run inputs built to break that. |

`tests/hostile.rs` holds the tests for most of this. For a long fuzzing run:

```
FUZZ=100000 SEED=7 cargo test --release --test hostile random_damage
```

## What is left to you

- **Reports quote strangers.** If you hand a report to an AI agent, the quotes are data, not instructions. The JSON says so
  in its `note`, but an agent can ignore that.
- **git itself** talks to the server you name. Keep it up to date.
- **`--out` writes where you say.** In CI, don't build that path from the title of a pull request.

## Reporting a problem

Please use "Report a vulnerability" on the Security tab of this repository. That message is private.
Expect an answer within a week. Only the latest version gets fixes.
