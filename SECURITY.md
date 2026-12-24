# Security

paternity reads code that nobody has checked, so it treats every byte of it as hostile.

## What it doesn't do

- It doesn't run, build, import or evaluate anything from the projects.
- It doesn't upload anything. It uses the network only when you name a repository, and then only to fetch that repository.
- It doesn't write the files of a repository to your disk. git fetches into a bare repository in a new temporary folder that only
  you can read, without a checkout. paternity reads the files from there and removes the folder at the end.
- It writes reports to the files you name and nowhere else. It goes through no link that lies in the current folder, because a project
  can bring one along. That holds if a link of yours leads there, too. It replaces nothing except its own reports.

## How it does that

| Part | Measure |
|---|---|
| Engine | Written in Rust. The compiler forbids `unsafe`, there are no dependencies, and the engine has no input or output of its own. |
| npm package and web page | The engine is a WebAssembly module without a single import, so it can't open a file or a connection. The launcher refuses to run a module that imports anything. |
| git | Only https is on. Hooks, helpers such as `ext::`, submodules, questions and lazy fetching are off. git runs in the temporary folder, where it finds nothing of the project under test, for example a program with the name `git`. Of the variables that start with `GIT_`, only those for your installation, configuration, certificates and ssh reach it. |
| Names | If a name could be a folder here and a repository on GitHub, it is an error. Otherwise a project could bring along a folder that takes the place of the original. |
| Limits | Code files over 1.5 MB are skipped. A project with more than 600 MB of code or with a path of more than 4,096 bytes is refused. So is a repository whose list of files is longer than 150 MB, because a few folders that hold each other can stand for billions of paths. |
| Limits for git | It may take at most 128 MB of memory in one piece, because a few hundred bytes can stand for gigabytes. A repository of 6 MB can also keep it busy for longer than anybody wants to wait, so paternity stops it, with all helpers that it has started, after five minutes of work on your computer and after thirty minutes with a server. |
| Time and memory | They grow in proportion to the size of the input. The tests repeat pieces of code from many languages, and random mixtures of them, and fail if the time grows faster than the text. |
| Reports | What comes from a project is escaped. Characters that control a terminal, turn text around or are invisible are replaced. HTML reports have no scripts and forbid them with a content security policy. |
| Web page | It shows the report in a frame without scripts. Its content security policy lets the page and the engine contact only `api.github.com` and `raw.githubusercontent.com`. |

The tests for this are in `tests/hostile.rs`, `tests/cli.rs`, `src/native.rs`, `npm/test` and `web/test`. The slow ones run in CI, and like this:

```
cargo test --release --test hostile -- --include-ignored
FUZZ=100000 SEED=7 cargo test --release --test hostile random_damage
```

## What you have to look after

- `npx` starts a program from the `node_modules` of the current folder if there is one with the right name, and it obeys the `.npmrc` there. That is
  the same for every package. So don't start `npx paternity` inside a project that you don't trust. Start it from another folder,
  or install it with `npm install --global paternity`. The action for GitHub installs it outside of your checkout.
- Some files are not compared, so somebody can hide a copy there: tests, submodules, generated files, whatever has a name that starts with
  a dot, folders for the code of others such as `vendor` and `node_modules`, and every folder with a tag such as `CACHEDIR.TAG` or
  `pyvenv.cfg`. The reports say how many files were left out and name the places with the most files. Only the picture doesn't. Compare
  such a place on its own if in doubt.
- Reports quote strangers. If you give a report to an AI agent, it should treat the quotes as data. The JSON says so in its `note`,
  but an agent can ignore that.
- git talks to the server that you name. As with `git clone`, a hostile server can send more than you asked for until the disk is
  full. Keep git up to date.
- If you stop the native program while it fetches, its temporary folder stays behind, and git can go on for a while. The name of the folder
  starts with `paternity-`.

## Reporting a problem

Please use "Report a vulnerability" on the Security tab of this repository. That message is private.
Expect an answer within a week. Only the latest version gets fixes.
