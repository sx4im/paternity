# How the score was made and checked

| File | What it holds |
|---|---|
| `pairs.tsv` | 180 pairs of projects with a label: port, independent, and a few that can't be told |
| `results.tsv` | the score of each pair, by a fit that has seen neither of its projects |
| `validation.tsv` | 64 more pairs, scored once, after the score was frozen |
| `commits.tsv` | the commit of every project in these lists |
| `unexpected.tsv` | pairs that share code although `pairs.tsv` doesn't say so |
| `matches.tsv` | what matches among 394 other projects, and why |
| `others.tsv` | these 394 projects with their commits |
| `versions.tsv` | 23 statements of ports about the version that they follow |
| `cleanroom/` | nine libraries that an AI wrote again from their documentation only |

## Labels

A pair counts as a port only if a file of the rewrite says so. The file and its words are in the last column of
`pairs.tsv`, and `check_quotes.py` looks each of them up. Independent pairs do the same job, name no common source, and are
mostly well-known rivals: ripgrep and The Silver Searcher, Raft in two companies. Ten more pairs share an API on purpose, such
as React and Preact. Pairs without a clear history are marked `unsure` or `sibling` and are not used.

## The score

Seven kinds of evidence are counted: names, function names, messages, comments, control flow, functions with a counterpart, and
their order. For each kind, `calibrate.py` fits two distributions (beta-binomial), one for ports and one for independent
projects, and asks how much more likely the count is under the first. Geneticists call that ratio the paternity index. The
logarithms are added, and one slope turns the sum into a number from 1 to 99. The slope is there because the seven are not
independent of each other.

Every pair is judged by a fit that has seen neither of its two projects:

- 54 of 56 ports score 80 or more. The two others get 3 (Pygments and Chroma, where mostly tables of keywords were ported) and
  12 (jieba and its Java version).
- None of the 103 independent pairs reaches 50. The highest is 34.

## The check

64 pairs with 128 other projects were kept aside while the score was made. The score was frozen in commit `1eb0f00` and then
used on them once.

| | 80 or more | 50 to 79 | 20 to 49 | below 20 |
|---|---|---|---|---|
| 32 ports | 27 | 2 | 1 | 2 |
| 32 independent pairs | 0 | 1 | 0 | 31 |

The two misses are `vercel-labs/just-bash` with its Elixir port (14) and `boltdb/bolt` with `jammdb` (2), which "started life
as a Rust port" and has moved far away since. The independent pair with 61 is two Go libraries for MP4 files. They share
the names of the ISO standard, and their comments link to the same page.

## Projects that have nothing to do with each other

Comparing every project of `pairs.tsv` with every other gives 18,502 pairs without a label. 23 of them score 80 or more, and
each of these shares real code. three.js ships a copy of earcut, for example, and highlight.php carries a file of lodash.
`unexpected.tsv` lists them with the place.

394 more projects turned up in the search for the 64 pairs. They had no part in making the score. Compared with each other they give
77,421 pairs, of which 90 match:

| | |
|---|---|
| 75 | One project says that it comes from the other. |
| 12 | Both have code from a third project, such as two ports of FPDF. |
| 1 | They have whole comments in common, word for word, and don't say why. |
| 2 | Mistakes. Two NES emulators explain the processor's instructions in the words of the same reference (84), and two HTML parsers have the names and the order of the HTML standard (99). |

`matches.tsv` has the reason for each. `--spec` helps with the second mistake: with the text of the HTML standard, the two parsers go from
99 to 32, while justjshtml and its port to Swift stay at 99. Most of these pairs don't even do the same job, so this is easier than telling rivals apart. It
was done before the last three changes below.

The 18,502 pairs served for a second rule. Two unrelated projects can share one file, and the report then says PARTIAL. A pair of
files counts if it shares 20 markers and a quarter of those of the smaller file, and if these include 5 comments, or 10
functions with the same steps and 3 other markers, or 60 functions with the same steps. Names alone never do: files that
implement one standard share a hundred of them.

## Small apps with the same framework

448 small apps from GitHub, 28 for each of 16 frameworks, were compared with each other. They have nothing to do with one another, so no
pair should match. The first half showed the problem, and the last three changes below are the answer to it. The second half was compared
once, at the end.

| | Pairs | 80 or more |
|---|---|---|
| First half, the same framework, before the changes | 1,421 | 78 |
| First half, the same framework, after them | 1,328 | 6 |
| Second half, the same framework | 1,331 | 16 |
| Second half, different frameworks | 21,402 | 2 |

11 of the 16 are pairs of Rails apps. They contain a `config/puma.rb` and other files from a version of the generator that the table doesn't
know well. The others share copied components or a tutorial. A fresh app as `--control` helps if it comes from the same version of the generator.
One pair then went from 99 to 9. For two others the version was another one, and they stayed above 90.

## Translations by an AI

The first group was used while the score was made, the second one was not. Those marked with * were written for this test by an AI
coding agent that was given the original and asked to translate it. The others are public.

| Original | Rewrite | Score |
|---|---|---|
| robfig/cron | Python * | 99 |
| TinyColor | Go * | 92 |
| MiniJinja | Go, `minijinja-go` | 99 |
| Pokémon Showdown | Rust, `vjeux/pokemon-showdown-rs` | 99 |
| mustache.js | Rust * | 91 |
| TinyExpr | TypeScript * | 17 |
| humanize | TypeScript * | 99 |
| RBush | Rust * | 99 |
| jsdiff | Go * | 99 |
| tiny-regex-c | Python * | 2 |

TinyExpr and tiny-regex-c have few rare names to begin with, 11 and 2. The agents wrote new comments for both.

One more agent was told to hide where its Rust version of mustache.js came from. It got a 1. **A port that was disguised on
purpose looks like independent work**, and no threshold changes that.

## Which version a port was made from

`versions.py` runs `paternity when` on the 23 statements of `versions.tsv`. In 20 cases the stated version is in the range that
it finds. The other three are one to four releases off, all in ports that say one version and contain changes of a later one or
lack some of an earlier one.

## What was changed after the check

The numbers above are those of the frozen score. Its constants are still the same, but what is read and counted has changed since:

| Now | Because |
|---|---|
| All files that both projects have copied are left out | It used to be one at most, and two unrelated projects that both ship `json.hpp`, `stb_truetype.h` or a generated parser got a 99 |
| Names alone reach 79 at most | Two implementations of AES share the names of the standard |
| The words of a link in a comment don't count | Two libraries for MP4 files link to the same page |
| The name of an imported package is no message | Two projects that import the same package share it |
| Messages and comments that the original's documentation quotes are taken out of the total too | Only the shared ones were, which made the share too small |
| `.d.ts` and `.pyi` files that repeat a source file are generated, package overviews are documentation, and JavaScript with Flow types is read with its types | `when` found 18 of the 23 versions before that |
| Scripts of build tools and the results of cargo are generated, licence files in bundled folders are documentation, `com/example/` and Haskell's `src/Test/` are code | They were taken for something else |
| Folders that a tool has filled are not read at all: `node_modules`, `venv`, and others that have a tag such as `CACHEDIR.TAG` | Two unrelated projects with the same Python environment inside got a 99 |
| The results of a build are generated even if they are documentation, and so are pages that show source code, such as `parser.js.html` | They count as documentation of the original, which takes the names in them out of the comparison |
| Quotes that open no string, PHP between its marks, and what follows `#[cfg(test)] mod tests;` are read correctly | Parts of files were lost |
| Ties between functions are broken the same way on every computer | One came out differently in the native program and in WebAssembly |
| Files and folders whose names start with a dot are left out, and more kinds of files that tools have written | Unrelated projects that were made with the same tool shared them |
| Two functions are twins only if they share something rare | Template and library functions that many projects contain were paired |
| The table of common names counts small apps too | Unrelated apps built with the same framework got a match, see [below](#small-apps-with-the-same-framework) |

One of the 64 pairs has another verdict since: the two MP4 libraries went from 61 to 8. Five ports moved too: from 90 to 93, 68 to 70, 60 to 54,
45 to 43 and 14 to 17. Among the 180 pairs, no port and no independent pair has another verdict. The ports that moved the most are comrak, from
93 to 99, and geojson-vt-cpp, from 97 to 92.

Both lists were known when these changes were made, so that second result proves less than the first.

## How common a name is

A name counts as rare if few popular projects have it. `data/rarity.bin` says how many do. It was made from 2,965 packages: the
most downloaded ones of npm, PyPI and crates.io, and GitHub repositories with many stars in 18 other languages. Packages whose
names begin with the same word count as one family, so that 40 `@babel` packages don't make a name look common. Everything that
appears in `pairs.tsv` was left out (`held-out.txt`), which leaves 1,961 families.

Popular packages say little about what a generator writes into every app, or which components everybody copies. So the table also counts
7,876 small apps from GitHub, at most one for each owner. `apps.txt` lists them, and 37 more that had no code to count. An app can only make a name more common.

The table has 855,056 entries for whatever occurs in four families or apps or more. An entry is 28 bits of a hash and a rough count.
There is no source code in it.

## Run it again

```
python3 -I bench/check_quotes.py bench/pairs.tsv REPOS
cargo run --release --example bench -- counts bench/pairs.tsv REPOS counts.tsv
cargo run --release --example bench -- cross bench/others.tsv REPOS all.tsv
python3 bench/calibrate.py counts.tsv
python3 bench/versions.py
```

`REPOS` is a folder with one checkout for each project, named `owner_repo`, at the commit in `commits.tsv`. `calibrate.py` needs
numpy and scipy.
