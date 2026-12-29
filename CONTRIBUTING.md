# Contributing

## A pair that it gets wrong

This helps most. Open an issue with the two projects, their commits, the score you got, and where it says that one is a port of the
other, or why you know that it isn't. Pairs with a quote end up in `bench/`.

Please don't use issues here to accuse somebody. Write to them first.

## Building

Rust 1.88 or later is all you need for the engine and the command line. There are no dependencies to download.

```
cargo test --release          # about a minute, most of it for hostile input
FUZZ=1000 cargo test --release --test hostile -- --include-ignored   # some minutes, also run by CI
cargo clippy --release --workspace --all-targets
```

The npm package and the web page run the same engine as a WebAssembly module:

```
cargo build --release
sh npm/build.sh                                            # makes npm/paternity.wasm
cd npm && PATERNITY=../target/release/paternity npm test   # also compares it with the native program
cd .. && node web/build.mjs                                # makes web/dist, reads five projects from GitHub
node --test web/test/page.test.mjs                         # needs Playwright with Chromium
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
3. `cargo publish`.
