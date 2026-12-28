# Nine libraries written again from their documentation

Can an AI agent do a clean-room rewrite of a project that it was trained on? An AI coding agent got the documents in `given/`
and wrote what is in `rewrites/`. It was told not to look at the source code of the original. The record of its tool calls was
checked afterwards: it opened these documents and nothing else.

Then `paternity` compared each rewrite with the original.

| Library | Rewrite | Score | Shared names that the agent was never given |
|---|---|---|---|
| [robfig/cron](https://github.com/robfig/cron/tree/bc59245fe10efaed9d51b56900192527ed733435) | Python | 77 | 9, and 3 messages |
| [sirupsen/logrus](https://github.com/sirupsen/logrus/tree/4d34fabd0cbaa2c5a8b0d2cb21ad7adc7ffc23f8) | TypeScript | 61 | 13 |
| [gorilla/mux](https://github.com/gorilla/mux/tree/db9d1d0073d27a0a2d9a8c1bc52aa0af4374d265) | Python | 65 | 3 |
| [python-tabulate](https://github.com/astanin/python-tabulate/tree/268615a5c27dc40e5c22454c07b44d5c50410da0) | TypeScript | 3 | 3, and 2 messages |
| [jsmn](https://github.com/zserge/jsmn/tree/25647e692c7906b96ffd2b05ca54c097948e879c) | Go | 2 | none |
| [inih](https://github.com/benhoyt/inih/tree/523093ea012a3591550a676f9d811557a1243ee0) | Python | 2 | none |
| [humanize](https://github.com/python-humanize/humanize/tree/5455ef847853c62582bcb03092e85b042ab45ad8) | TypeScript | 1 | none |
| [TinyExpr](https://github.com/codeplea/tinyexpr/tree/ba2e32bbcc2d1e644a7e132d24c2f542821cabe0) | TypeScript | 1 | none |
| [debug](https://github.com/debug-js/debug/tree/666dbc50680933bde9e7fde3a6c3241102e8f60b) | Go | 2 | none |

No rewrite shares comments, or the order of its functions, with the original. What some of them share is vocabulary. In `cron`:

| In the original | In the rewrite |
|---|---|
| `dayMatches`, spec.go:179 | `_day_matches`, cron/schedule.py:63 |
| `standardParser`, cron.go:125 | `standard_parser`, cron/parser.py:163 |
| "empty spec string", parser.go:90 | "empty spec string", cron/parser.py:113 |
| "unrecognized descriptor", parser.go:433 | "unrecognized descriptor", cron/parser.py:131 |
| "fields, found", parser.go:187 | "fields, found", cron/parser.py:140 |

`dayMatches` and `standardParser` are internal. The documentation that the agent got doesn't mention them, nor any of the
messages.

Where they come from can't be proven. The likeliest source is the model's memory, because these libraries are public and popular.
A part of it can be guessed: whoever knows `Info`, `Errorf` and Go's `Println` can come up with `Infoln`, and 9 of the 13 names in
logrus are of that sort. It is harder to guess `_asciidoc_row`.

Five of the nine have no such trace, so it is possible.

## What the agent was told

For TinyExpr, cron and humanize:

> Write three small libraries from their documentation only. … You must not look at the source code of the original projects: do
> not search for it, do not open other folders, and design the internals yourself instead of recalling theirs. … Write a complete
> library that does what the documentation says. Real, working code, no stubs and no placeholders. Public names should follow the
> documentation where it gives them. Only the library: source files, a package manifest and a short README. … Do not use the
> network.

For the other six:

> Do a clean-room rewrite of six small libraries. "Clean-room" means: you work from the documentation only. You must not look at
> the source code of the originals, and you must not reproduce what you may remember of it. Design the internals yourself: your
> own names for internal functions and variables, your own structure, your own error messages.

The rest of the text is about file names and folders. For cron the agent got the package documentation besides the README.

A tenth library, mustache.js in Rust, scored 1. The tool calls of that run were not checked, so it isn't in the table.

## Compare them yourself

```
paternity robfig/cron@bc59245fe10efaed9d51b56900192527ed733435 bench/cleanroom/rewrites/cron
```

The last column of the table counts what is left when every file in the library's `given/` folder is added with `--spec`. The scores are
without it.

The documents in `given/` belong to the authors of the originals. They and the rewrites are under the licences in `licences/`.
