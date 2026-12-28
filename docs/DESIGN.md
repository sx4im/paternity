# Design

## The problem

An agent can translate a project into another language in a weekend. The author calls it "clean-room", changes the licence and
publishes. The people who wrote the original believe that it is their work, and neither side can show anything. Checkers for plagiarism
mostly compare files in the same language, and here no line of text is the same.

## Goals

- Compare any two languages. A C library and its Rust port are the normal case.
- Give a file and a line on both sides for every claim.
- Argue the other side too: say what was left out and why, and what speaks for an independent origin.
- Be measured on projects whose history is public, so that anybody can check the numbers.
- Cost nothing: no key, no account, no model, no upload.
- Be safe to point at hostile code.

It doesn't decide whether something is legal, it doesn't prove a clean room, and it doesn't detect whether an AI wrote something.

Calling independent work a copy is the worst mistake it can make, so the limits lean towards "inconclusive".

## Why not something else

| | |
|---|---|
| Comparing tokens or syntax trees | needs the same language on both sides |
| Embeddings, or a language model as the judge | needs a model or a key, can't say why, and takes "does the same" for "is the same" |
| Rare markers, function by function | explains itself, works across languages, fast and offline, but finds little when everything was renamed |

The third one is what paternity does.

## From two folders to a score

1. **Choose the files** (`roles.rs`). Tests, bundled libraries, submodules, generated and minified files, files over 1.5 MB, whatever has a
   name that starts with a dot, and folders that a tool has filled are not compared, and the reports name them. Files in a documentation
   format are kept as documentation.
2. **Split into tokens and functions** (`lex.rs`, `segment.rs`). One lexer with a table of rules for each language, no grammars. It never
   fails: code that it can't follow becomes one long function.
3. **Collect markers** (`marks.rs`):
   - names, as a list of words, so that `parseLinkLabel` and `parse_link_label` are the same
   - messages, regular expressions and other texts. Long ones are cut into runs of six words
   - comments, in runs of six words
   - unusual numbers, and tables of numbers
   - the steps of a function, six in a row: its loops, branches, comparisons and calls, without any names
4. **Leave out what proves nothing** (`compare.rs`). A marker is worth more bits the fewer popular packages and small apps have it
   (`rarity.rs`). Below 8 bits it doesn't count, which means that eight of them have it. Four other groups don't count either: names and
   wording that the original's documentation contains, names that the rewrite only calls but doesn't define, numbered series after the first,
   and long lists of data. The same goes for whatever a `--spec` or `--control` contains, and in a specification a name can be written in
   words: "reset the insertion mode" covers `resetInsertionMode`. Shared but uncounted markers are listed in the report under "For the
   defence".
5. **Pair the functions** (`compare.rs`). Two functions can be twins if the markers that they share add up to 30 bits and to a quarter of what
   both contain. Common markers help to find the right function, but at least one has to be rare. The best pairs choose first, and each
   function gets one twin at most. Then it counts how many neighbours among the twins come in the same order in both projects. In genetics
   that is called synteny. Two people who solve the same problem don't put forty functions in the same order.
6. **Score** (`score.rs`). For each of the seven kinds of evidence there are two distributions, one of known ports and one of independent
   projects. The logarithms of the ratios are added up. [bench/README.md](../bench/README.md) says how they were fitted and checked.

Copied files are left out of the score, because a bundled helper would make two unrelated projects match. A file counts as copied if it
is in the same language on both sides and four fifths of its markers are shared, or if it is the only file that the projects share and at
most a seventh of the code. If the two projects consist of such copies for the most part, the copies stay in. When the rest is no match, the
report says PARTIAL and lists the files.

80 or more is a match, below 20 is no match. If only names speak for a common origin, the score stops at 79, because two projects that
follow one standard share its vocabulary. Fewer than 30 markers in one of the projects are too few to say anything.

What the projects say about each other never changes the score (`origin.rs`). The reports quote it, and they say so if the rewrite imports the
original, because a plugin or a client shares names without being a copy.

## `who` and `when`

`who` compares the rewrite with each candidate and sorts them. If a candidate is much closer than the others it says so.

`when` lists the release tags of the original and compares the rewrite with eight of them, spread over the whole history. Then it halves the
gaps next to the best one until nothing is left between, or until it has tried 24. Often several versions fit equally well, so the
answer is a range. Names from the documentation count here, because all versions have about the same.

## One engine, three programs

The library never opens a file or a connection. `session::run` is an async function that asks a `Host` for what it needs: open a project, read
these files, write this report, list the tags. There are three of them:

- `native.rs` for the command line,
- `npm/lib/host.js` for the npm package,
- `web/host.js` for the browser, which reads from the GitHub API or from folders that the user picks.

The WebAssembly module has no imports at all. It can't call its host. Instead `resume()` returns when it needs something, the host reads
the request from the memory of the module, puts the answer there and calls `resume()` again. So the module can't reach anything, whatever
the code it reads does to it.

## Hostile input

See [SECURITY.md](../SECURITY.md). What it means for the code:

- No recursion that depends on the input. Nesting is counted.
- No work that grows with the square of the input. `tests/hostile.rs` has a trap for each case that was found.
- Repositories are never checked out. git fetches into a bare repository, and files and folders are read with `git cat-file --batch`.
- Reports escape everything that comes from a project, in every format.
