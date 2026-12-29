# Questions and answers

## How do I find out if a project is a rewrite of my code?

Run `npx paternity your/project their/project`, or open [the web page](https://sx4im.github.io/paternity/). A score of 80 or more is a
match. Then look at the evidence yourself: each name, comment and function has a file and a line in both projects.

If you don't know which project a piece of code comes from, `paternity who` compares it with several.

## Can it compare code in different programming languages?

Yes, any two of 51. It compares what a translator tends to keep: rare names, messages, the wording of comments, the steps inside a
function, and the order of the functions. `parseLinkLabel` and `parse_link_label` count as one name.

The languages are Assembly, ActionScript, C, C#, C++, Clojure, CoffeeScript, Crystal, D, Dart, Elixir, Elm, Erlang, F#, Fortran, GDScript,
Go, Groovy, Haskell, Haxe, Java, JavaScript, Julia, Kotlin, Lisp, Lua, MATLAB, Nim, OCaml, Objective-C, Pascal, Perl, PHP, PowerShell,
Protobuf, Python, R, Ruby, Rust, Scala, shaders, shell scripts, Solidity, SQL, Swift, Tcl, TypeScript, Vala, Verilog, VHDL and Zig.

## Does a match prove that somebody copied the code?

No. It says that the two projects share things that hardly any other project has. One can come from the other, both can come from a third
project, or an AI wrote the names from memory. The report can't tell which, so read the evidence and ask the authors.

## Does a low score prove that a rewrite is clean?

No. Somebody who renames everything and rewrites each comment gets a low score. We had an agent do that on purpose, and it got a 1.

## Can it tell whether an AI wrote the code?

No. It compares two projects, whoever wrote them.

## How can I check my own rewrite before I publish it?

Compare it with the original and go through the names, messages and comments that both have. Each one is either in the documentation, where
anybody could find it, or it came from the code or from the memory of an AI. Documented names are already left out of the score. If you
kept something on purpose, say so in your README and keep the licence. [What happened when an AI did it](../bench/cleanroom/README.md)
shows what to look for.

## Why does it say that my project matches one that I have never seen?

Look at the files that the report names. These are the usual reasons:

- Both contain the same template or component library, for example the components of shadcn/ui. Add it with `--control shadcn-ui/ui`.
- One is a plugin or a client of the other. It uses the names of the hooks that it fills in. If its code imports the original, the report
  says so.
- Both have copied the same library or framework into their own code. Add that library with `--control`.
- Both follow the same specification and use its words. Add the text with `--spec`.
- An AI wrote a part of your project, and it remembers the other one.

If none of these fits, please [open an issue](https://github.com/sx4im/paternity/issues/new?template=wrong-result.yml).

## How is it different from JPlag, Dolos and other plagiarism checkers?

[JPlag](https://github.com/jplag/JPlag) and [Dolos](https://github.com/dodona-edu/dolos) compare a set of programs, such as the homework of a
class, and look for long sequences of tokens that two of them share. That works well within one language. A port to another language has
hardly any such sequence left.

paternity compares two projects by what is rare in both of them. It knows how common a name, a phrase or a function shape is in other
software, and it says how likely the result would be for two projects that have nothing to do with each other.

## Who else works on this?

[Launder-Bench](https://arxiv.org/abs/2611.01966), a study from November 2026, had an agent rewrite 282 repositories from a specification,
without showing it the code. The best static method that it tried reached an AUROC of 0.66, where 0.5 is a coin toss. A rewrite from a
specification alone is hard for paternity too, as [our own experiment](../bench/cleanroom/README.md) shows. It finds ports and translations.

[AI-Generated Code Search](https://github.com/aboutcode-org/ai-gen-code-search) by AboutCode looks for pieces of your code in an index of
open source projects. Use it if you don't know what to compare with.

## Is it a licence scanner?

No. A licence scanner reads licence texts and headers. paternity notes the licence of both projects and which copyright lines were kept,
but whether a licence was broken is for people to decide.

## Does it upload my code?

No. The command line program uses the network only to fetch the repositories that you name. The web page reads public repositories from
GitHub, and folders that you choose stay in your browser.

## Do I need an account, an API key or an AI?

No. There is no model behind it, and the same two projects always get the same result.

On the web page, GitHub limits how much a visitor may read in an hour. The command line has no such limit.

## How large can a project be?

600 MB of code, or 80 MB and 6,000 files on the web page. The part of Linux that contains zstd against zstd itself takes about half a minute.

## Is it safe to run on code that I don't trust?

It is made for that. It only reads the code. [SECURITY.md](../SECURITY.md) says how it protects itself, and what you have to look after.

## Is a translation to another language a derived work?

That depends on the country and on the case, and this is no legal advice. paternity can only show what the two projects have in common.
