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
| `apps.txt`, `templates.txt`, `held-out.txt` | what the table of common names counts besides popular packages, and what it must not contain |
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
99 to 33, while justjshtml and its port to Swift stay at 99. Most of these pairs don't even do the same job, so this is easier than telling
rivals apart. After all the changes below, the comparison was repeated. 89 of the 90 pairs matched again, and no other one did.

The 18,502 pairs served for a second rule. Two unrelated projects can share one file, and the report then says PARTIAL. A pair of
files counts if it shares 20 markers and a quarter of those of the smaller file, and if these include 5 comments, or 10
functions with the same steps and 3 other markers, or 60 functions with the same steps. Names alone never do: files that
implement one standard share a hundred of them.

## Pairs from other researchers

[Launder-Bench](https://arxiv.org/abs/2611.01966) lists 1,244 pairs of a project and a neighbour from the same field, which it takes for
independent because little of their text is the same. 1,218 of them could be fetched, and 1,162 are large enough for a score:

| | 80 or more | 50 to 79 | 20 to 49 | below 20 |
|---|---|---|---|---|
| 1,162 pairs | 54 | 25 | 32 | 1,051 |

Judged by the reports and by what the projects say about themselves, the 54 are:

| | |
|---|---|
| 28 | One is a copy, a fork or a port of the other, or both contain code from the same place. |
| 9 | Both come from the same team. |
| 17 | The second one is a plugin or client of the first, or is built on it. |

The last group is a real limit. A plugin has to use the names of the hooks that it fills in, and it needn't contain a line of the program itself.
For 12 of the 17, the report says that the code imports the original, which a rewrite hardly ever does: among the 88 ports in the two lists
above, only one does. Another plugin of the same program as `--control` helped in 3 of 7 tries.

## Small apps with the same framework

Small apps from GitHub have nothing to do with one another, but many start from the same generator. Four groups of them were compared, always
each app with each other one. None of these apps is in the table of common names, and neither is anything else by their owners.

| | Pairs | 80 or more |
|---|---|---|
| Group 1, the same framework, before anything was done about it | 1,421 | 78 |
| Group 1, the same framework, now | 1,287 | 0 |
| Group 2, the same framework, now | 1,267 | 3 |
| Group 2, different frameworks, now | 20,438 | 1 |
| Group 3, the same topic, first and only try | 1,742 | 30 |
| Group 3, different topics, first and only try | 287,190 | 3 |
| Group 4, the same topic, now | 1,053 | 15 |
| Group 4, different topics, now | 101,576 | 3 |

Groups 1 and 2 are 448 apps with 16 frameworks. Group 1 showed the problem and served to solve it. Groups 3 and 4 hold 833 and 498 projects
from 139 and 83 other topics on GitHub, chosen before anybody looked at them. What group 3 showed was fixed afterwards. Group 4 came last, so
its numbers are the ones to expect. It had 13 matches when it was compared for the first time. The table was made once more after that, for
another reason, and now it has 15.

What the matches of groups 3 and 4 have in common is mostly a library that both have copied into their own folders, such as Dear ImGui, or an app
that JHipster has written. Plugins for the same program come next. `--control` can help, with the library or with a fresh app from the same
version of the generator.

## Translations by an AI

The first group was used while the score was made, the second one was not. Those marked with * were written for this test by an AI
coding agent that was given the original and asked to translate it. The others are public.

| Original | Rewrite | Score |
|---|---|---|
| robfig/cron | Python * | 99 |
| TinyColor | Go * | 79 |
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
| The table of common names counts small apps and what generators write | Unrelated apps built with the same framework got a match, see [above](#small-apps-with-the-same-framework) |
| Libraries for web pages, CMSIS and the drivers of ST are bundled code wherever they lie | Unrelated pages and firmware contain copies of them |
| A name that the rewrite only calls doesn't count | It belongs to a library that both use, or to the original itself |
| More kinds of strings and comments are read correctly, such as here-documents in shell scripts, text blocks in PowerShell and regexes in Haxe, and Puppet and Lisp files are no longer taken for Pascal and OpenCL | A comparison with Pygments on 7,800 files and a review showed the mistakes |
| Functions in MATLAB, methods in Pascal, modules in Verilog, short functions in Julia and functions in variables with a type have their own names | They had none, or that of the type |
| Functions in Fortran and inside the modules of OCaml and F#, functions of TypeScript that return a list, and short definitions in Lisp, Clojure and Haskell are found | A comparison with ctags on the same files showed that they were missing |
| Functions in Erlang, Elm, F#, Clojure and SQL have their own names, and what a Fortran interface declares is no function | Every function of Erlang with a type was called `spec`, and the `view` of every program in Elm had the name of its type |
| Functions after a variable of a class in Cython are found, and so are functions called `map`, `lock` or `when` | The same comparison with ctags |

Of the 64 pairs, two have another verdict since. The two MP4 libraries went from 61 to 9, and the Elixir port of just-bash from 14 to 21,
which is inconclusive. Four other ports moved within theirs: from 90 to 93, 68 to 77, 60 to 44 and 45 to 25. Among the 180 pairs, no port
and no independent pair has another verdict. The ports that moved the most are jieba, from 13 to 19, geojson-vt-cpp, from 97 to 91, and
comrak, from 93 to 98. The Go version of TinyColor that an AI wrote fell from 92 to 79, just below a match.

Both lists were known when these changes were made, so that second result proves less than the first.

## How common a name is

A name counts as rare if few popular projects have it. `data/rarity.bin` says how many do. It was made from 2,965 packages: the
most downloaded ones of npm, PyPI and crates.io, and GitHub repositories with many stars in 18 other languages. Packages whose
names begin with the same word count as one family, so that 40 `@babel` packages don't make a name look common. Everything that
appears in `pairs.tsv` was left out (`held-out.txt`), which leaves 1,961 families.

Popular packages say little about what a generator writes into every app, or which components everybody copies. So the table also counts
17,607 small apps from GitHub, at most one for each owner. `apps.txt` lists them, and 14 more that had no code to count. What 71 generators and
boilerplates write counts as eight apps each, because it is in every app that was started with them. `templates.txt` lists them. Files of more
than 400 lines are left out of both, since they are often copies of libraries. All this can only make a name more common.

The table has 808,745 entries: whatever occurs in four families of packages, or in six apps. An entry is 28 bits of a hash and a rough count.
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
