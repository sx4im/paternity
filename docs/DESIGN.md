# Design

## The problem

An AI agent can rewrite a project in another language over a weekend. The author
calls it "clean-room", changes the licence, and publishes. The people who wrote the
original believe it is their work. Neither side can show anything, because the usual
plagiarism checkers compare files written in the same language, and here not one line
of text is the same.

`paternity` compares two codebases in any two languages and shows its evidence.

## Who it is for

1. A maintainer who suspects a rewrite is a port of their project.
2. An author of a rewrite who wants to check it before calling it independent, or to
   show others that it is.
3. A team that wants to know whether an agent carried someone else's code into their repo.

## Goals

- Works across languages. A C library against its Rust port is the normal case.
- Every claim comes with a file and a line on both sides. No score without exhibits.
- Argues the other side too. Shared vocabulary that any implementation would have is
  set aside, and the report says what was set aside and why.
- Measured, not asserted. The score is calibrated on projects whose history is public,
  and anyone can re-run the calibration.
- Costs nothing: no API key, no account, no model, no upload.
- Safe to point at hostile code. It never runs what it reads.

## Not goals

- Deciding whether something is legal. Similarity is evidence, not a verdict.
- Proving a clean room. Someone who read the original did not work in a clean room,
  whatever the score.
- Detecting AI authorship.

## What would make it a failure

- Calling an independent implementation a copy. This is worse than missing a port,
  so thresholds lean towards "inconclusive".
- A number nobody can check.

## Approaches considered

| Approach | Why not |
|---|---|
| Token or AST matching (JPlag, MOSS, Dolos) | Needs both sides in the same language. |
| Embeddings or an LLM as judge | Needs a model or a key, can't show why, and scores "same purpose" as "same code". |
| **Rare markers, matched function by function (chosen)** | Explainable, language-neutral, fast, runs offline. Weaker when everything is renamed, which the shape and order markers cover in part. |

## How it works

The idea is borrowed from genetics, and so are the words. A paternity test does not
compare whole genomes. It looks at markers that vary a lot between people, checks how
common each value is in the population, and asks how likely a match would be by chance.

1. **Read.** Walk both trees. Skip vendored, generated and minified files.
2. **Lex.** One lexer with a table of comment, string and number rules per language.
3. **Segment.** Split files into functions.
4. **Collect markers.** Names split into words (`parseLinkLabel` and `parse_link_label`
   are the same marker), message text, unusual constants, number tables, comment
   phrases, and the shape of each function's control flow.
5. **Filter.** Drop what is common in a reference population of open source projects,
   what a specification dictates (`--spec`), and what other independent implementations
   also have (`--control`). This follows the filtration step of the
   abstraction-filtration-comparison test used by US courts.
6. **Match.** Pair functions by the rare markers they share, then check whether the
   pairs come in the same order. Geneticists call conserved order *synteny*. Two people
   solving the same problem do not put forty functions in the same order.
7. **Score.** Combine the evidence with weights fitted on known ports and known
   independent implementations.
8. **Report.** Exhibits for the match, then the case for the defence.

## Security model

Input is untrusted. See SECURITY.md.

- No unsafe code and no third-party crates in the engine.
- The engine does no I/O. It is handed bytes and returns a report.
- Nothing from either project is executed, imported or evaluated.
- The npm package runs the engine as WebAssembly with no file system, network, clock or
  environment access.
- The network is used only when the user passes a repository address, and then only to
  run `git clone` with hooks, submodules, LFS and symlinks turned off.
