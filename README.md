<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/img/logo-dark.svg">
    <img src="docs/img/logo.svg" alt="paternity" height="72">
  </picture>
</h1>

A paternity test for code. It finds out whether a project was derived from another one, even if a person or an AI rewrote it in a different
programming language, and shows the evidence.

```
npx paternity mapbox/earcut mapbox/earcut.hpp
```

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/img/earcut-dark.svg">
  <img src="docs/img/earcut.svg" alt="Bands of earcut, a JavaScript library, and earcut.hpp, its port to C++. Most of them are in both projects. Match, score 99 of 99.">
</picture>

Each line is something rare that a project contains: a name, a message, the wording of a comment, the steps inside a function. Blue
lines are in both projects.

You can also try it [in the browser](https://sx4im.github.io/paternity/). It needs no account and no API key, it asks no AI, and
it uploads nothing.

## What it is for

### Somebody published "your library, rewritten in Rust"

They say it is a clean-room rewrite. An agent can translate a project in a weekend, and plagiarism checkers mostly compare files in the
same language. paternity compares any two of about 50 languages, and every claim it makes has a file and a line on both sides:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/img/twins-dark.png">
  <img src="docs/img/twins.png" alt="The function normalizeReference of markdown-it in TypeScript next to its port in Python. The comments have the same wording.">
</picture>

### You wrote the rewrite

Maybe with an agent. Before you call it independent, find out what is left of the original. Agents write things down that nobody
showed them, see [below](#can-an-ai-do-a-clean-room-rewrite). A low score is within reach: [gojq](https://github.com/itchyny/gojq), an
implementation of [jq](https://github.com/jqlang/jq) in Go, gets 1 of 99.

### You depend on a port

It lacks every fix that the original got after the port was made, and a scanner that looks up package names won't tell you. This finds
the version:

```
paternity when joshuaskelly/earcut-python mapbox/earcut
```

It answers "v2.1.0 to v2.1.2". The README of that port says 2.1.1.

## Install

| | |
|---|---|
| Without installing | `npx paternity ORIGINAL REWRITE`, with Node 18 or later |
| Native program, about 3 times faster | `cargo install paternity` |
| Browser | [sx4im.github.io/paternity](https://sx4im.github.io/paternity/) |

## Use

The original comes first. A project is a folder, `owner/repo` on GitHub, or an https link to a git repository. Add `@ref` for a
branch, tag or commit, and `:folder` for a part of the project. Start the path of a folder with `./`, because `some/folder` could
also be a repository.

```
paternity ./original ./rewrite                    compare two projects
paternity a/original b/rewrite -o report.html     write a report to share (.html .md .json .svg .txt)
paternity who ./rewrite one/lib two/lib           find the project that a rewrite comes from
paternity when b/rewrite a/original               find the version that it was made from
```

With `--json`, other programs can use the result. The [guide](docs/USAGE.md) explains every option, and [docs/JSON.md](docs/JSON.md)
describes the fields.

Two options make a comparison stricter. What they contain no longer counts as evidence:

- `--spec` takes a specification that both projects follow, as a file, folder or repository.
- `--control` takes an independent project that does the same job.

In a workflow on GitHub, this step fails if your repository scores 80 or more against the other one:

```yaml
- uses: sx4im/paternity@v0.1.1
  with:
    original: other/project
    fail-at: 80
```

For coding agents there is a [skill](skills/paternity/SKILL.md). In Claude Code:

```
/plugin marketplace add sx4im/paternity
/plugin install paternity@paternity
```

## How often it is right

The score was made with 159 pairs of projects whose history is known, then frozen, and then tried once on 64 pairs that it had never
seen. A pair counts as a port only if the rewrite itself says so.

| | 80 or more, "match" | 50 to 79 | 20 to 49 | below 20, "no match" |
|---|---|---|---|---|
| 32 ports | 27 | 2 | 1 | 2 |
| 32 independent projects that do the same job | 0 | 1 | 0 | 31 |

Then 394 other projects were compared with each other. Of the 77,421 pairs, 90 matched. In 87 of these, one project comes from the other
or both hold the same code, one is unexplained, and two are mistakes.

[bench/](bench/README.md) has the pairs, the scores, the reason for each match, what went wrong, and what was changed later.

### What it can't tell

- It can't tell which project came first. Two that both come from a third one also match.
- It can't tell whether somebody read the code. An AI that was trained on the original can write its names from memory.
- A low score doesn't prove that a rewrite is clean. We had an agent disguise a port on purpose. It renamed everything and rewrote
  every comment, and the score was 1.
- It can't judge a tiny library. With fewer than 30 rare names, comments and functions it says that there is too little to compare.
- Two projects that follow the same standard share its words, which can be enough for a match. With the text of the standard as `--spec`,
  two unrelated HTML parsers went from 99 to 33, and a real port stayed at 99.
- Two apps made with the same generator, or with the same library copied into them, can match. Of 1,053 pairs of unrelated small projects
  of the same kind, 15 did. A fresh app from the same version of the generator helps as `--control`.
- A plugin or a client shares names with the program that it is made for, which can be enough for a match. The report says so if the code
  imports the original.
- It can't say whether a licence was broken. Most ports are welcome, and many are better than the original.

If a report goes against you, look at "For the defence" at its end. It lists what was left out and why, what the projects say about
each other, and which copyright lines were kept.

## Can an AI do a clean-room rewrite?

We gave an AI coding agent the documentation of nine small libraries, told it not to look at their source, and checked afterwards that
it hadn't. Five of the nine rewrites contain nothing of the original. Four contain names or messages that were not in what the agent got.
This is from its version of [robfig/cron](https://github.com/robfig/cron), written in Python:

| In the original | In the rewrite |
|---|---|
| `dayMatches`, spec.go:179 | `_day_matches`, schedule.py:63 |
| `standardParser`, cron.go:125 | `standard_parser`, parser.py:163 |
| "unrecognized descriptor", parser.go:433 | "unrecognized descriptor", parser.py:131 |

The first two are internal names, which the documentation doesn't mention. The [whole experiment](bench/cleanroom/README.md) is in this
repository, with what the agent was told, what it was given and what it wrote.

## How it works

A paternity test in a lab looks at a few places in the genome that differ a lot between people, checks how common each variant is, and
asks how likely a match is by chance. This does the same:

1. Read both projects. Tests, bundled libraries, generated files and files that both have copied are left out.
2. Collect names, messages, comments and the steps inside functions. `parseLinkLabel` and `parse_link_label` are the same name.
3. Drop what is common. A table made from 2,965 popular packages and 17,607 small apps says how many of them have a name. What the
   original's own documentation contains is dropped too, because anybody could have it from there.
4. Pair up the functions that share rare things, and look whether they come in the same order.
5. Ask how likely the counts are for a port and for an independent project. The ratio becomes the score.

[docs/DESIGN.md](docs/DESIGN.md) has the details, and the [questions and answers](docs/FAQ.md) say how it differs from plagiarism
checkers and licence scanners.

## Is it safe to run on code I don't trust?

It is made for that. The code is only read, never run. The engine is written in Rust without `unsafe` and without dependencies. In the
npm package and on the web page it is a WebAssembly module that imports nothing, so it can't open a file or a connection.

Start `npx` from a folder of your own, though. Inside somebody else's project it would run a program of that project if one has the
right name. [SECURITY.md](SECURITY.md) has the rest.

## Licence

[Apache 2.0](LICENSE). The reports contain parts of the typeface Barlow, under the [Open Font License](assets/OFL.txt).

Contributions are welcome, above all pairs of projects that it gets wrong. [CONTRIBUTING.md](CONTRIBUTING.md) says how.
