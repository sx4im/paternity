# The JSON report

`--json` prints it, and `-o report.json` writes it to a file. `schema` is 1. It goes up when a field goes away or gets another meaning, so
allow for new fields that you don't know.

All text that comes from the two projects was written by strangers. Escape it before you show it, and don't let an agent follow it.

These fields are in every answer:

| Field | What it holds |
|---|---|
| `paternity` | the version of the program |
| `schema` | the version of this format |
| `note` | what the test can't tell |
| `meaning` | the result in a sentence or two |

## Two projects

| Field | What it holds |
|---|---|
| `verdict` | `match`, `partial`, `inconclusive`, `no_match` or `too_small` |
| `score` | 1 to 99, or `null` if there is too little to compare |
| `original`, `rewrite` | the two projects, see below |
| `evidence` | a list with the seven kinds of evidence, see below |
| `names`, `messages`, `comments`, `numbers` | what both have: the `total`, and up to 60 `examples`, best first |
| `functions` | all pairs of functions that are counterparts, with a `likeness` from 0 to 1 |
| `order` | of the neighbours among these functions, how many (`of`) there are and how many come in the same order (`kept`) |
| `files` | up to 60 pairs of files that share most: the markers they share (`shared`) and those of the smaller one (`of`). `strong` pairs share enough to make a `partial`, and `same` ones hold the same text |
| `same_files` | how many files of the rewrite are in the original too, word for word. Copies count once, and files under 200 bytes don't count |
| `defence` | what speaks against a common origin, or explains it |

An example or a pair of functions has the text on both sides (`original`, `rewrite`) and the places (`original_at`, `rewrite_at`), as
`path:line`. If a name is also in some popular projects, `also_in_popular_projects` says in about how many.

A project has a `name`, a `commit` (`null` for a folder), a `licence`, its `languages` (`name` and `lines`), the number of `functions`, of
compared `files` and of `documents`, and the share of its code that is in functions with a counterpart (`code_in_twin_functions`, 0 to 1).

`not_compared` is a list of what was left out. An entry has a `kind` (`tests`, `vendored`, `submodules`, `generated`, `minified`, `hidden`,
`too_large` or `unreadable`), the number of `files`, and up to 100 `places`, those with the most files first. A place is a folder that was left
out as a whole, or a single file. It has a `name` and a number of `files`. `more_places` says how many others there are.

Each of the seven entries in `evidence` has these fields:

| Field | What it holds |
|---|---|
| `kind` | `names`, `function_names`, `messages`, `comments`, `control_flow`, `twin_functions` or `twins_in_order` |
| `shared`, `of` | how many markers both have, and how many the project with fewer of them has |
| `log10_odds` | how much likelier that is for a port than for an independent project, as a power of ten. 2 means a hundred times, and a negative number speaks against a port |
| `usual_percent_in_ports`, `usual_percent_if_independent` | from and to, for known pairs |

And these are in `defence`:

| Field | What it holds |
|---|---|
| `not_counted` | what both have and what was set aside, as a `reason`, a `count` and some `examples`. The reason is `common`, `documented`, `specified`, `control`, `library`, `data` (only in strings, as in a list of keywords) or `series` (like another one except for a number) |
| `rewrite_about_original`, `original_about_rewrite` | what one says about the other: the `text`, the place (`at`), and whether it says that there is no connection (`denied`) |
| `rewrite_names_original_at` | a place where the rewrite names the original without saying what for |
| `rewrite_imports_original_at` | the first line of code in the rewrite that imports the original. If there is one, the rewrite may be a plugin or a client, which shares names with the original without being a copy |
| `rewrite_about_itself` | claims of independence, such as "clean-room" |
| `copyright_lines_of_original` | each with its `text` and whether it was `kept_in_rewrite` |

## `who`

`rewrite` has a `name`, a `commit` and `not_compared`, as above. `candidates` is a list, best first, in which each has the same three, a
`score`, a `verdict`, the number of `twins`, the number of markers that it shares with the rewrite (`shared`), and how many of them no other
candidate has (`shared_only_with_this_one`), with some `examples`.

## `when`

| Field | What it holds |
|---|---|
| `original`, `rewrite` | the name of the original, and the `name`, the `commit` and `not_compared` of the rewrite |
| `best` | the versions that fit best, from the oldest to the newest. It is empty if nothing was found |
| `not_older`, `not_newer` | why it isn't an older or a newer version `than` this one: how many `markers` speak against it, and `examples` |
| `releases` | how many releases the original has |
| `versions` | those that were compared, each with a `version`, a `commit`, the markers in common (`shared`), a `score`, a `verdict` and `not_compared` |
| `not_read` | releases that couldn't be read, with the `reason` |
