# Contributing

Thank you for helping. Questions, bugs and ideas are welcome as [issues](https://github.com/sx4im/paternity/issues). Only a mistake
that puts users in danger goes [here, in private](SECURITY.md). The [code of conduct](CODE_OF_CONDUCT.md) applies everywhere.

## A pair that it gets wrong

This helps most. Open an issue with the two projects, their commits, the score you got, and where it says that one is a port of the
other, or why you know that it isn't. Pairs with a quote end up in `bench/`.

Please don't use issues here to accuse somebody. Write to them first.

## Sending a change

1. For anything larger than a fix, open an issue first, so that nobody works for nothing.
2. Fork the repository, make a branch, and change what you want to change. [Rules](#rules) says what to look out for.
3. Run the commands below that belong to your change. A change to the documentation needs none of them.
4. Open a pull request against `main`. Say what changes and why, and how to check it. CI runs all of these checks, most of them on
   Linux, macOS and Windows.

Your contribution is under the [Apache License 2.0](LICENSE), like the rest. If a part of it comes from another project, say from which
one. We of all people should.

## Building

Rust 1.88 or later is all you need for the engine and the command line. There are no dependencies to download.

```
cargo fmt --all
cargo clippy --release --workspace --all-targets -- -D warnings
cargo test --release --workspace                                     # about a minute, most of it for hostile input
FUZZ=1000 cargo test --release --test hostile -- --include-ignored   # some minutes, for changes to how code is read
```

The npm package and the web page run the same engine as a WebAssembly module. They need Node 18 or later, and Rust from
[rustup](https://rustup.rs):

```
cargo build --release
sh npm/build.sh                                            # makes npm/paternity.wasm
cd npm && PATERNITY=../target/release/paternity npm test   # also compares it with the native program
cd .. && node web/build.mjs                                # makes web/dist, reads five projects from GitHub
```

The tests of the web page run in Chromium. The first two lines are needed only once:

```
npm install --prefix web --no-save --no-package-lock --ignore-scripts playwright@1.63.0
web/node_modules/.bin/playwright install --only-shell chromium
node --test web/test/page.test.mjs
```

## Where things are

| | |
|---|---|
| `src/lang.rs`, `lex.rs`, `segment.rs` | languages, tokens, functions |
| `src/words.rs`, `phrase.rs`, `number.rs`, `shape.rs`, `roles.rs`, `marks.rs` | what counts as a marker |
| `src/rarity.rs`, `compare.rs`, `score.rs`, `calibration.rs` | how common it is, what both have, the score |
| `src/origin.rs`, `report.rs` | licences and credits, the report as data |
| `src/term.rs`, `html.rs`, `markdown.rs`, `json.rs`, `picture.rs` | the report as text and pictures |
| `src/session.rs`, `args.rs`, `lineup.rs`, `history.rs` | the commands, without any input or output of their own |
| `src/native.rs`, `npm/lib/host.js`, `web/host.js` | the three programs that open files and repositories for it |

## Rules

- A new behaviour comes with a test that fails without it.
- No dependencies, and no `unsafe`. This program reads code that may have been written to attack it.
- Whatever comes from a compared project goes through `escape` or its counterpart before it is printed. `tests/hostile.rs` checks it.
- The numbers in `src/calibration.rs` were frozen before they were checked on new projects. Changing them means checking them again, on
  pairs that nobody has looked at. Say so in the pull request.

## A new version

1. Change the version in `Cargo.toml`, `wasm/Cargo.toml`, `npm/package.json`, `.claude-plugin/plugin.json`, `action.yml`,
   `skills/paternity/SKILL.md`, `CITATION.cff` and the examples in `README.md` and `docs/USAGE.md`, and add it to `CHANGELOG.md`.
2. Make a release on GitHub. The workflows publish the npm package and the web page from it.
3. `cargo publish`. It needs a token from crates.io with the scope `publish-update`.
