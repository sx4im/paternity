# How to use paternity

## Get it

| | |
|---|---|
| `npx paternity ORIGINAL REWRITE` | needs Node 18 or later, and nothing to install |
| `npm install --global paternity` | the same program, kept on your computer |
| `cargo install paternity` | the native program, about 3 times faster |
| [sx4im.github.io/paternity](https://sx4im.github.io/paternity/) | the same engine in your browser |

To read repositories it needs git. Folders work without it. There is no account and no API key.

## Name a project

| You type | It reads |
|---|---|
| `owner/repo` | a repository on GitHub |
| `https://gitlab.com/group/project` | a git repository on any server. For GitLab, Codeberg and Bitbucket you can leave out `https://` |
| `./folder`, `../folder`, `/path/to/folder` | a folder on your computer |
| `owner/repo@v2.1` | a branch, a tag or a full commit hash |
| `owner/repo:packages/core` | one folder of a repository |
| `owner/repo@v2.1:packages/core` | both |

`some/folder` could be a folder here or a repository on GitHub. If there is such a folder, paternity stops and asks which one you mean.

A private repository opens by name only if git knows your login already. Otherwise clone it and give the folder.

## Compare two projects

```
paternity mapbox/earcut mapbox/earcut.hpp
```

The original comes first. The result is a score from 1 to 99 and one of these verdicts:

| Verdict | Score | What it means |
|---|---|---|
| Match | 80 or more | One comes from the other, or both come from a third project. |
| Inconclusive | 20 to 79 | There are traces, and they can have other reasons. Look at the evidence. |
| No match | below 20 | Nothing speaks for a common origin. That is no proof of independence. |
| Partial match | below 80 | A few files share code, and the rest of the two projects doesn't. They are often from a library that both have copied. |
| Too small | none | Fewer than 30 rare names, comments and functions are left to compare. |

Below the verdict come the exhibits: names that both have and hardly anyone else, functions in the same order, and code side by side.
Every one has a file and a line in both projects. The report ends with "For the defence", which lists what speaks against a common
origin or explains it. `--full` shows every exhibit in full.

## Write a report

```
paternity a/original b/rewrite -o report.html -o report.json
```

| Ending | Form |
|---|---|
| `.html` | one file with pictures, to open in a browser or to send to somebody. It has no scripts. |
| `.md` | Markdown, for an issue or a pull request |
| `.json` | for other programs. [JSON.md](JSON.md) describes the fields. |
| `.svg` | the picture with the lines |
| `.txt` | what the terminal shows |

`--json` and `--md` print the same to the terminal. paternity replaces only files that it has written itself.

## Find the project that a rewrite comes from

```
paternity who joshuaskelly/earcut-python mapbox/earcut mapbox/delaunator mapbox/polylabel
```

```
  Candidate           Score                  Twins   Shared   only with this one
  mapbox/earcut       99 match               19      145      145
  mapbox/delaunator   1 no match             0       0        0
  mapbox/polylabel    1 no match             0       0        0
```

The rewrite comes first here, then any number of candidates.

## Find the version that a port was made from

```
paternity when joshuaskelly/earcut-python mapbox/earcut
```

```
  v2.0.9    ███████████████████████████████████████████████████████████▋           168
  v2.1.0    ██████████████████████████████████████████████████████████████████     186   best fit
  v2.1.1    ██████████████████████████████████████████████████████████████████     186   best fit
  v2.1.2    █████████████████████████████████████████████████████████████████▊     185   best fit
  v2.1.4    ███████████████████████████████████████████████████████████████▉       180
```

It reads the tags of the original and counts what each release shares with the port. Whatever was fixed after that version is missing in
the port, unless somebody carried it over.

## Make a comparison stricter

What these options name no longer counts as evidence. Both can be repeated.

- `--spec` takes a specification that both projects follow: a file, a folder or a repository. Two parsers for one format share the words of
  its standard.
- `--control` takes an independent project that does the same job, or a template or component library that both projects started from.

```
paternity original/parser new/parser --spec rfc8259.txt
paternity one/app other/app --control shadcn-ui/ui
```

## Use it in CI

`--fail-at 80` makes the program end with 1 if the score is 80 or more, or if a part of the two projects matches.

| Exit code | Meaning |
|---|---|
| 0 | done |
| 1 | done, and `--fail-at` was reached |
| 2 | something went wrong. The message is on stderr. |

There is an action for GitHub:

```yaml
- uses: actions/checkout@v7
- uses: sx4im/paternity@v0.1.1
  id: paternity
  with:
    original: other/project
    fail-at: 80
```

| Input | |
|---|---|
| `original` | the project to compare with (required) |
| `rewrite` | the project to test. Without it, the current checkout |
| `fail-at` | the score at which the step fails. Without it, the step only reports |
| `spec`, `control` | the same as the options above, but only one of each |
| `report` | where to write the HTML report. Without it, `paternity.html` |

Its outputs are `score`, `verdict` and `report`. The report in Markdown goes into the summary of the job.

## Use it with a coding agent

The [skill](../skills/paternity/SKILL.md) tells an agent when to run paternity and how to read the result. In Claude Code:

```
/plugin marketplace add sx4im/paternity
/plugin install paternity@paternity
```

For other agents, copy the folder `skills/paternity` to where they look for skills.

## Use it from JavaScript

```js
import { paternity } from "paternity";

const { code, out, err } = await paternity(["./original", "./rewrite", "--json"]);
if (code < 2) console.log(JSON.parse(out).score);
```

## What is not compared

Tests, bundled libraries, submodules, generated and minified files, files over 1.5 MB, and files and folders whose names start with a dot.
Every report names them. If the code in question could be in one of these places, compare it on its own, as `owner/repo:vendor/thing`.
Links to other files and folders are not followed, and the reports don't mention them.

## Colours and width

Colours are off if the output goes to a file. `--color` and `--no-color` decide it, and so do the variables `FORCE_COLOR` and `NO_COLOR`.
`--width` sets the number of columns. The text report uses at least 60 and at most 160.
