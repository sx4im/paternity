//! Genetic markers: the names, wording, numbers and shapes that a port carries over.

use crate::lang::Lang;
use crate::lex::{self, Tok, lex};
use crate::segment::{Func, functions};
use crate::{number, phrase, shape, words};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Kind {
    /// An identifier, in one spelling for all conventions.
    Name,
    /// The name of a function, where it is defined.
    Title,
    /// Wording of a message or a pattern.
    Text,
    /// An odd constant.
    Number,
    /// Part of a table of numbers.
    Table,
    /// Wording of a comment.
    Comment,
    /// A few operations in a row, without names.
    Shape,
}

/// One marker and where it was found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mark {
    pub hash: u64,
    pub kind: Kind,
    /// Index into the functions of the file, or [`TOP`].
    pub func: u32,
    pub line: u32,
    /// Byte range in the file.
    pub start: u32,
    pub end: u32,
    /// Found inside a string.
    pub quoted: bool,
    /// The name of something that is called here.
    pub called: bool,
}

/// Code outside every function.
pub const TOP: u32 = u32::MAX;

/// Words per fingerprint of a long text.
const SHINGLE: usize = 6;
/// Operations per fingerprint of a shape.
const GRAM: usize = 6;
/// Numbers in a row that make a table.
const TABLE: usize = 8;
/// Strings longer than this are data.
const MAX_TEXT: usize = 20_000;

/// Words that can stand before a call. Any other word there is a type, or declares something.
const BEFORE_A_CALL: [&str; 24] = [
    "return", "else", "do", "then", "await", "yield", "in", "and", "or", "not", "new", "throw", "raise", "assert", "go", "defer", "try",
    "if", "while", "when", "unless", "until", "is", "delete",
];

/// What was read from one file.
#[derive(Debug, Default)]
pub struct Reading {
    pub funcs: Vec<Func>,
    pub marks: Vec<Mark>,
    /// Where each comment starts and ends. Line comments that follow each other are one.
    pub comments: Vec<std::ops::Range<u32>>,
    /// Licence and copyright comments, as written.
    pub notices: Vec<String>,
}

/// The identity of a marker. The rarity table stores these, so they must never change.
pub fn hash(kind: Kind, text: &str) -> u64 {
    let mut h = start(kind);
    for b in text.bytes() {
        h = step(h, b);
    }
    finish(h)
}

/// Every phrase in a text that could be a marker of this kind.
pub fn phrases(kind: Kind, words: &[&str], mut found: impl FnMut(u64)) {
    // The words of a name are joined as in `words::canonical`.
    let (joint, most) = if kind == Kind::Name { (b'_', 12) } else { (b' ', SHINGLE + 1) };
    for i in 0..words.len() {
        let mut h = start(kind);
        for (n, w) in words[i..].iter().take(most).enumerate() {
            if n > 0 {
                h = step(h, joint);
            }
            h = w.bytes().fold(h, step);
            if n > 0 {
                found(finish(h));
            }
        }
    }
}

fn hash_words(kind: Kind, words: &[String]) -> u64 {
    let mut h = start(kind);
    for (i, w) in words.iter().enumerate() {
        if i > 0 {
            h = step(h, b' ');
        }
        h = w.bytes().fold(h, step);
    }
    finish(h)
}

fn start(kind: Kind) -> u64 {
    0xCBF2_9CE4_8422_2325 ^ (kind as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

fn step(h: u64, b: u8) -> u64 {
    (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3)
}

fn finish(mut h: u64) -> u64 {
    h = (h ^ (h >> 33)).wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h = (h ^ (h >> 33)).wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^ (h >> 33)
}

/// Reads all markers of a file.
pub fn read(src: &str, lang: &Lang) -> Reading {
    let mut toks = lex(src, lang);
    if lang.name == "Rust" {
        drop_test_modules(src, &mut toks);
    }
    let funcs = functions(src, &toks, lang);
    let owner = owners(toks.len(), &funcs);
    let types = matches!(lang.name, "Flow" | "TypeScript");
    let mut reader = Reader { src, toks: &toks, owner: &owner, types, seen: HashSet::new(), out: Reading::default() };
    reader.titles(&funcs);
    reader.names_and_texts();
    reader.numbers();
    reader.comments();
    reader.shapes(&funcs, lang);
    let mut out = reader.out;
    out.funcs = funcs;
    out
}

/// The innermost function around each token.
fn owners(len: usize, funcs: &[Func]) -> Vec<u32> {
    let mut owner = vec![TOP; len];
    let mut stack: Vec<usize> = Vec::new();
    let mut next = 0;
    for (i, slot) in owner.iter_mut().enumerate() {
        while stack.last().is_some_and(|&f| funcs[f].body.end <= i) {
            stack.pop();
        }
        while next < funcs.len() && funcs[next].start <= i {
            stack.push(next);
            next += 1;
        }
        while stack.last().is_some_and(|&f| funcs[f].body.end <= i) {
            stack.pop();
        }
        if let Some(&f) = stack.last() {
            *slot = f as u32;
        }
    }
    owner
}

/// Removes `#[cfg(test)] mod tests { … }`.
fn drop_test_modules(src: &str, toks: &mut Vec<Tok>) {
    const OPENING: [&str; 7] = ["#", "[", "cfg", "(", "test", ")", "]"];
    let text = |t: &Tok| if t.kind == lex::Kind::Str { "" } else { t.text(src) };
    let mut keep = vec![true; toks.len()];
    let mut i = 0;
    while i + OPENING.len() < toks.len() {
        if !OPENING.iter().enumerate().all(|(k, w)| text(&toks[i + k]) == *w) {
            i += 1;
            continue;
        }
        let body = i + OPENING.len();
        // As in `pub(crate) mod tests {`. With `mod tests;` they are in another file.
        let head: Vec<&str> = toks[body..].iter().take(8).map(text).collect();
        let open = head.iter().position(|t| matches!(*t, "{" | ";")).filter(|&at| head[at] == "{" && head[..at].contains(&"mod"));
        let Some(open) = open.map(|at| body + at) else {
            i = body;
            continue;
        };
        let mut depth = 0usize;
        let mut end = open;
        while end < toks.len() {
            match text(&toks[end]) {
                "{" => depth += 1,
                "}" => depth -= 1,
                _ => {}
            }
            end += 1;
            if depth == 0 {
                break;
            }
        }
        keep[i..end].fill(false);
        i = end;
    }
    let mut at = 0;
    toks.retain(|_| {
        at += 1;
        keep[at - 1]
    });
}

struct Reader<'a> {
    src: &'a str,
    toks: &'a [Tok],
    owner: &'a [u32],
    /// Is this JavaScript with types?
    types: bool,
    /// A marker counts once per function.
    seen: HashSet<(u32, u64)>,
    out: Reading,
}

impl Reader<'_> {
    fn add(&mut self, hash: u64, kind: Kind, tok: usize) {
        let func = self.owner[tok];
        if self.seen.insert((func, hash)) {
            let t = &self.toks[tok];
            let quoted = t.kind == lex::Kind::Str;
            let called = kind == Kind::Name && self.is_call(tok);
            self.out.marks.push(Mark { hash, kind, func, line: t.line, start: t.start, end: t.end, quoted, called });
        }
    }

    /// `f(x)` is a call, unless a word before it declares something: `class f(x)`, `int f(x)`.
    fn is_call(&self, tok: usize) -> bool {
        let word = |t: &Tok| t.kind == lex::Kind::Ident;
        let (t, next) = (&self.toks[tok], self.toks.get(tok + 1));
        let before = tok.checked_sub(1).map(|i| &self.toks[i]).filter(|p| word(p) && p.line == t.line);
        word(t)
            && next.is_some_and(|n| n.text(self.src) == "(")
            && before.is_none_or(|p| BEFORE_A_CALL.contains(&p.text(self.src)))
            && !self.is_declared(tok)
    }

    /// `function TPool.f(x)` in Pascal, `function y = f(x)` in MATLAB, and `f(x: A): B` in an interface.
    fn is_declared(&self, tok: usize) -> bool {
        const FAR: usize = 200;
        let text = |t: &Tok| if t.kind == lex::Kind::Str { "" } else { t.text(self.src) };
        let line = self.toks[tok].line;
        let mut before = self.toks[..tok].iter().rev().take_while(|t| t.line == line).map(text).take(FAR);
        let first = before.clone().next().is_none();
        if before.by_ref().take_while(|t| *t != "(").any(|t| ["function", "procedure"].iter().any(|w| t.eq_ignore_ascii_case(w))) {
            return true;
        }
        let mut depth = 0;
        let close = self.toks[tok + 1..].iter().take(FAR).position(|t| {
            depth += i32::from(text(t) == "(") - i32::from(text(t) == ")");
            depth == 0
        });
        first && self.types && close.is_some_and(|n| self.toks.get(tok + n + 2).is_some_and(|t| text(t) == ":"))
    }

    fn titles(&mut self, funcs: &[Func]) {
        for f in funcs {
            if let Some(name) = words::canonical(&f.name) {
                // Points to the name itself. `Ring::find` and `Ring.find` end in the token `find`.
                // Some languages do not set the body apart from the header.
                let mut header = f.start..f.body.start.max(f.start + 4).min(self.toks.len());
                let named = |i: &usize| f.name.ends_with(self.toks[*i].text(self.src)) && self.toks[*i].kind == lex::Kind::Ident;
                self.add(hash(Kind::Title, &name), Kind::Title, header.find(named).unwrap_or(f.start));
            }
        }
    }

    fn names_and_texts(&mut self) {
        // `from "x"`, `import y "x"`, `import ("x" "y")` and `require("x")` name packages of others, unless it is a path.
        let mut listed = false;
        let mut before = ["", ""];
        for i in 0..self.toks.len() {
            let text = self.toks[i].text(self.src);
            listed = matches!((before[1], text), ("import" | "require", "(")) || (listed && text != ")");
            let package = listed || matches!(before, [_, "from" | "import" | "require"] | ["import", _]);
            let package = package && !text.starts_with(['.', '/']);
            before = [before[1], if self.toks[i].kind == lex::Kind::Str { "" } else { text }];
            match self.toks[i].kind {
                lex::Kind::Ident => self.name(text, i),
                lex::Kind::Str if text.len() <= MAX_TEXT && !package => self.string(text, i),
                lex::Kind::Regex => self.pattern(text, i),
                _ => {}
            }
        }
    }

    fn name(&mut self, text: &str, tok: usize) {
        if let Some(name) = words::canonical(text) {
            self.add(hash(Kind::Name, &name), Kind::Name, tok);
        }
    }

    fn string(&mut self, text: &str, tok: usize) {
        let mut chars = text.chars();
        let word =
            chars.next().is_some_and(|c| c.is_alphabetic() || c == '_') && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '-');
        if word {
            // What is an enum in one language is often a string in another.
            return self.name(text, tok);
        }
        if text.chars().filter(|c| "[](){}^$*+?|\\".contains(*c)).count() >= 4 {
            self.pattern(text, tok);
        }
        for phrase in phrase::from_string(text).iter().filter(|p| !phrase::is_word_list(p)) {
            self.wording(Kind::Text, phrase, 2, |_| tok);
        }
    }

    /// Adds a phrase, whole if it is short, else as fingerprints. `tok` gives the token
    /// that holds a word.
    fn wording(&mut self, kind: Kind, words: &[String], least: usize, tok: impl Fn(usize) -> usize) {
        let letters: usize = words.iter().map(String::len).sum();
        if words.len() < least || letters < 8 {
            return;
        }
        if words.len() < SHINGLE + 2 {
            return self.add(hash_words(kind, words), kind, tok(0));
        }
        let hashes: Vec<u64> = words.windows(SHINGLE).map(|w| hash_words(kind, w)).collect();
        for p in phrase::winnow(&hashes) {
            self.add(hashes[p], kind, tok(p));
        }
    }

    /// A regular expression. Languages disagree only on what needs a backslash.
    fn pattern(&mut self, text: &str, tok: usize) {
        let mut body = text;
        // PHP writes the delimiters inside the string.
        if let Some((inner, flags)) = text.strip_prefix('/').and_then(|t| t.rsplit_once('/'))
            && flags.chars().all(|c| c.is_ascii_alphabetic())
        {
            body = inner;
        }
        let plain: String = body.chars().filter(|c| *c != '\\' && !c.is_whitespace()).collect();
        if plain.chars().count() >= 8 {
            self.add(hash(Kind::Text, &plain), Kind::Text, tok);
        }
    }

    fn numbers(&mut self) {
        // Positions and values of the numbers since the last token that breaks a table.
        let mut run: Vec<(usize, String)> = Vec::new();
        for i in 0..self.toks.len() {
            let t = &self.toks[i];
            match t.kind {
                lex::Kind::Num => {
                    if let Some(value) = number::canonical(t.text(self.src)) {
                        run.push((i, value));
                    }
                }
                lex::Kind::Comment => {}
                lex::Kind::Punct if matches!(t.text(self.src), "," | "-" | "+" | "{" | "}" | "[" | "]" | "(" | ")") => {}
                _ => self.table(&mut run),
            }
        }
        self.table(&mut run);
    }

    fn table(&mut self, run: &mut Vec<(usize, String)>) {
        if run.len() < TABLE {
            for (i, value) in run.drain(..) {
                if number::is_distinctive(&value) {
                    self.add(hash(Kind::Number, &value), Kind::Number, i);
                }
            }
            return;
        }
        let values: Vec<String> = run.iter().map(|r| r.1.clone()).collect();
        let hashes: Vec<u64> = values.windows(SHINGLE).map(|w| hash_words(Kind::Table, w)).collect();
        for p in phrase::winnow(&hashes) {
            let window = &values[p..p + SHINGLE];
            let distinct: HashSet<&String> = window.iter().collect();
            let steps: HashSet<i128> =
                window.windows(2).filter_map(|w| Some(w[1].parse::<i128>().ok()?.wrapping_sub(w[0].parse::<i128>().ok()?))).collect();
            // 0, 0, 0, 0 and 1, 2, 3, 4 say nothing.
            if distinct.len() >= 4 && steps.len() != 1 {
                self.add(hashes[p], Kind::Table, run[p].0);
            }
        }
        run.clear();
    }

    fn comments(&mut self) {
        let toks = self.toks;
        let mut i = 0;
        while i < toks.len() {
            if toks[i].kind != lex::Kind::Comment {
                i += 1;
                continue;
            }
            let first = i;
            let mut last_line = self.last_line(i);
            i += 1;
            while i < toks.len() && toks[i].kind == lex::Kind::Comment && toks[i].line <= last_line + 1 {
                last_line = self.last_line(i);
                i += 1;
            }
            let mut words = Vec::new();
            let mut tok_of = Vec::new();
            for (k, t) in toks.iter().enumerate().take(i).skip(first) {
                let part = phrase::from_comment(t.text(self.src));
                tok_of.extend(std::iter::repeat_n(k, part.len()));
                words.extend(part);
            }
            if phrase::is_licence(&words) {
                let from = toks[first].start as usize;
                let to = toks[i - 1].end as usize;
                self.out.notices.push(self.src.get(from..to).unwrap_or("").chars().take(4000).collect());
                continue;
            }
            self.out.comments.push(toks[first].start..toks[i - 1].end);
            self.wording(Kind::Comment, &words, 4, |w| tok_of[w]);
        }
    }

    fn last_line(&self, tok: usize) -> u32 {
        let t = &self.toks[tok];
        t.line + t.text(self.src).bytes().filter(|&c| c == b'\n').count() as u32
    }

    fn shapes(&mut self, funcs: &[Func], lang: &Lang) {
        // Named functions inside others are looked at on their own.
        let mut own: Vec<Vec<Tok>> = vec![Vec::new(); funcs.len()];
        for (i, f) in self.owner.iter().enumerate() {
            if funcs.get(*f as usize).is_some_and(|func| func.body.contains(&i)) {
                own[*f as usize].push(self.toks[i]);
            }
        }
        for (func, own) in funcs.iter().zip(&own) {
            for w in shape::operations(self.src, own, lang).windows(GRAM) {
                let h = w.iter().flat_map(|o| o.to_le_bytes()).fold(start(Kind::Shape), step);
                self.add(finish(h), Kind::Shape, func.body.start);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::by_name;
    use std::collections::BTreeSet;

    fn reading(lang: &str, src: &str) -> Reading {
        read(src, by_name(lang).unwrap())
    }

    /// The markers of a kind as hashes, to compare files with.
    fn set(lang: &str, src: &str, kind: Kind) -> BTreeSet<u64> {
        reading(lang, src).marks.iter().filter(|m| m.kind == kind).map(|m| m.hash).collect()
    }

    fn texts(src: &str, r: &Reading, kind: Kind) -> Vec<String> {
        r.marks.iter().filter(|m| m.kind == kind).map(|m| src[m.start as usize..m.end as usize].to_string()).collect()
    }

    #[test]
    fn tells_a_call_from_a_definition() {
        for (lang, src, call) in [
            ("C", "  copy_row(a);", true),
            ("C", "x = copy_row(a);", true),
            ("C", "return copy_row(a);", true),
            ("C", "int copy_row(a);", false),
            ("C", "copy_row = 1;", false),
            ("C", "x(copy_row);", false),
            ("Python", "class copy_row(a):", false),
            ("Pascal", "function TPool.copy_row(a);", false),
            ("Pascal", "PROCEDURE TPool.copy_row(a);", false),
            ("Pascal", "x := f(procedure(a) z.copy_row(b));", true),
            ("MATLAB", "function y = copy_row(a)", false),
            ("TypeScript", "copy_row(x: A, y: (z) => B): C;", false),
            ("TypeScript", "copy_row(x, y(z));", true),
            ("TypeScript", "x ? copy_row(y) : z", true),
            ("JavaScript", "copy_row(x): y", true),
        ] {
            let r = reading(lang, src);
            let marks: Vec<_> = r.marks.iter().filter(|m| m.kind == Kind::Name && src[m.start as usize..].starts_with("copy")).collect();
            assert_eq!(marks.iter().map(|m| m.called).collect::<Vec<_>>(), [call], "{lang}: {src}");
        }
    }

    const PINNED_NAME: u64 = 5_703_721_206_463_144_126;
    const PINNED_SHAPE: u64 = 7239703709713400244;

    #[test]
    fn a_long_list_of_words_is_not_a_message() {
        let list = "if else while for switch case default break continue return goto sizeof typedef struct union enum static extern";
        assert!(set("Python", &format!("x = '{list}'"), Kind::Text).is_empty());
        let long = "the file could not be opened because another process holds a lock on it and the lock did not go away in time";
        assert!(!set("Python", &format!("x = '{long}'"), Kind::Text).is_empty());
    }

    #[test]
    fn hashes_are_stable_and_separate_kinds() {
        // These values are stored in the rarity table. They must never change.
        assert_eq!(hash(Kind::Name, "link_label"), PINNED_NAME);
        assert_eq!(hash(Kind::Shape, ""), PINNED_SHAPE);
        assert_ne!(hash(Kind::Name, "link_label"), hash(Kind::Text, "link_label"));
    }

    #[test]
    fn names_agree_across_spelling_conventions() {
        let c = set("C", "int chop_trailing_hashtags() { block_info = fence_char; }", Kind::Name);
        let js = set("JavaScript", "function chopTrailingHashtags() { blockInfo = fenceChar }", Kind::Name);
        let rust = set("Rust", "fn chop_trailing_hashtags() { BLOCK_INFO = FenceChar; }", Kind::Name);
        assert!(c.is_subset(&js) && c.is_subset(&rust));
        assert_eq!(
            set("C", "int chop_trailing_hashtags(void) { }", Kind::Title),
            set("JavaScript", "function chopTrailingHashtags() { }", Kind::Title)
        );
    }

    #[test]
    fn tells_a_call_from_a_declaration() {
        let called = |lang: &str, src: &str, name: &str| {
            let marks = reading(lang, src).marks;
            let mut found = marks.iter().filter(|m| m.kind == Kind::Name && m.hash == hash(Kind::Name, name)).map(|m| m.called);
            let first = found.next().unwrap_or_else(|| panic!("no {name} in {src}"));
            assert!(found.all(|c| c == first), "{src}");
            first
        };
        for (lang, src) in [
            ("C", "int f(int x) { swap_surfaces(x); return 0; }"),
            ("C", "int f(int x) { return swap_surfaces(x); }"),
            ("JavaScript", "const y = window.swapSurfaces(3)"),
            ("Python", "assert not swap_surfaces(3)"),
            ("Java", "int f() { throw new SwapSurfaces(3); }"),
            ("JavaScript", "function f(x) { x.swapSurfaces(3); }"),
            ("TypeScript", "x = y\n  ? a\n  : swapSurfaces(b);\nswapSurfaces(3);"),
        ] {
            assert!(called(lang, src, "swap_surfaces"), "{src}");
        }
        for (lang, src) in [
            ("C", "int swap_surfaces(int x);"),
            ("C", "#define SWAP_SURFACES(x) x"),
            ("Python", "class SwapSurfaces(Base): pass"),
            ("Kotlin", "class SwapSurfaces(val x: Int)"),
            ("Swift", "enum E { case swapSurfaces(Int) }"),
            ("Rust", "struct SwapSurfaces(u8);"),
            ("Go", "x := swapSurfaces"),
            ("Pascal", "Function TPool.SwapSurfaces(x: integer): integer;"),
            ("MATLAB", "function [y, z] = swap_surfaces(x)\n  y = x;\nend\n"),
            ("Verilog", "function automatic [7:0] swap_surfaces(input x);"),
            ("TypeScript", "interface A {\n  swapSurfaces(x: (y: B) => C): D;\n}"),
            ("JavaScript", "push('swap_surfaces')"),
        ] {
            assert!(!called(lang, src, "swap_surfaces"), "{src}");
        }
    }

    #[test]
    fn names_in_strings_count_as_names() {
        let a = set("JavaScript", "f(x) { push('link_open') }", Kind::Name);
        let b = set("Rust", "enum T { LinkOpen }", Kind::Name);
        assert!(b.is_subset(&a) || a.intersection(&b).count() == 1);
    }

    #[test]
    fn messages_agree_across_format_styles() {
        let py = set("Python", "raise E('unexpected closing bracket near %s' % x)", Kind::Text);
        let rs = set("Rust", "panic!(\"Unexpected closing bracket near {x}\")", Kind::Text);
        let js = set("JavaScript", "throw `Unexpected closing bracket near ${x}`", Kind::Text);
        assert_eq!(py.len(), 1);
        assert_eq!(py, rs);
        assert_eq!(py, js);
    }

    #[test]
    fn the_name_of_a_package_is_not_a_message() {
        let words = |src: &str| [Kind::Text, Kind::Name].map(|kind| set("JavaScript", src, kind));
        let code =
            |[a, b, c, d]: [&str; 4]| format!("import {{ on }} from {a};\nimport {b};\nconst x = require({c}), y = await import({d});\n");
        let theirs = code(["'node:events'", "'core-js/stable'", "'@scope/odd-plugin'", "'oddPlugin'"]);
        assert_eq!(words(&theirs), words(&code(["0"; 4])));
        // What a project calls its own files is its own choice.
        let own = code(["'./block/fence_lines'", "'../inline/strike_through'", "'./oddNames'", "0"]);
        assert_eq!(words(&own)[0].len(), 2);
        // `from` and `require` can be anything else too.
        assert_eq!(set("Rust", "let x = String::from(\"odd words of a message\");", Kind::Text).len(), 1);
        assert_eq!(
            set("Go", "import (\n\t\"odd/path/one\"\n\tx \"odd/path/two\"\n)\nvar y = f(\"odd words of a message\")\n", Kind::Text).len(),
            1
        );
        assert_eq!(set("Go", "import _ \"odd/path/one\"\nimport x \"odd/path/two\"\n", Kind::Text).len(), 0);
        let help = "help = { \"import\", \"restore the odd words\", \"from\", \"write the other words\" }";
        assert_eq!(set("Lua", help, Kind::Text).len(), 2);
    }

    #[test]
    fn a_long_message_is_caught_even_when_edited_at_the_end() {
        let a = "x = \"the window size must be a power of two and not larger than the maximum allowed by the format\"";
        let b = "x = \"the window size must be a power of two and not larger than the maximum allowed by this build\"";
        let (a, b) = (set("Go", a, Kind::Text), set("Go", b, Kind::Text));
        assert!(a.len() > 2 && a.intersection(&b).count() * 2 >= a.len(), "{} of {}", a.intersection(&b).count(), a.len());
    }

    #[test]
    fn patterns_agree_when_only_the_escaping_differs() {
        let js = set("JavaScript", "x = /^([a-z][a-z0-9+.\\-]{1,31}):\\/\\/([^<>\\x00-\\x20]*)$/i", Kind::Text);
        let py = set("Python", "x = re.compile(r'^([a-z][a-z0-9+.\\-]{1,31})://([^<>\\x00-\\x20]*)$')", Kind::Text);
        assert_eq!(js.len(), 1);
        assert!(!js.is_disjoint(&py));
    }

    #[test]
    fn odd_numbers_agree_across_bases() {
        assert_eq!(set("C", "x = 0xCC9E2D51; y = 64; z = 3;", Kind::Number), set("Python", "x = 3432918353", Kind::Number));
    }

    #[test]
    fn tables_are_one_kind_of_evidence_not_many() {
        let c = "static const int dist[] = { 1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769 };";
        let py = "dist = [\n  0x1, 2, 3, 4,\n  5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769]";
        assert!(!set("C", c, Kind::Table).is_empty());
        assert_eq!(set("C", c, Kind::Table), set("Python", py, Kind::Table));
        assert!(set("C", c, Kind::Number).is_empty());
    }

    #[test]
    fn comments_flow_across_lines() {
        let c = "/* Skip the lookup when the previous\n * match already reached the end of the window. */";
        let go = "// Skip the lookup when the previous match\n// already reached the end of the window.";
        assert_eq!(set("C", c, Kind::Comment), set("Go", go, Kind::Comment));
        assert!(!set("C", c, Kind::Comment).is_empty());
    }

    /// Two people who link to the same page have not read each other's code.
    #[test]
    fn links_are_no_wording() {
        let a =
            "// Boxes are described in https://example.com/standards/iso-14496/part-12/boxes?lang=en#section-four of the standard.\nint x;";
        assert_eq!(set("C", a, Kind::Comment), set("C", &a.replace("example.com/standards/iso", "example.org/x/y/z"), Kind::Comment));
        assert!(!set("C", a, Kind::Comment).is_empty());
    }

    #[test]
    fn licence_comments_are_kept_apart() {
        let src = "// Copyright 2020 Jane Doe. All rights reserved.\n// Licensed under the MIT licence, see the file.\n\n// Counts the number of bits that are still missing here.\nint x;";
        let r = reading("C", src);
        assert_eq!(r.notices.len(), 1);
        assert!(r.notices[0].contains("Jane Doe") && r.notices[0].contains("MIT licence"));
        assert!(texts(src, &r, Kind::Comment).iter().all(|t| t.contains("Counts")));
    }

    #[test]
    fn markers_know_their_function() {
        let src = "var topLevel = 1;\nfunction outer() {\n  outerName();\n  function inner() { innerName() }\n  outerAgain()\n}\n";
        let r = reading("JavaScript", src);
        let of = |name: &str| {
            let m = r.marks.iter().find(|m| m.kind == Kind::Name && &src[m.start as usize..m.end as usize] == name).unwrap();
            if m.func == TOP { "top" } else { r.funcs[m.func as usize].name.as_str() }
        };
        assert_eq!(of("topLevel"), "top");
        assert_eq!(of("outerName"), "outer");
        assert_eq!(of("innerName"), "inner");
        assert_eq!(of("outerAgain"), "outer");
    }

    #[test]
    fn tests_inside_a_file_are_no_code() {
        let code = "fn kept_one() {}\n";
        let more = "use foo::{bar};\nfn kept_two() { bar(); }\n";
        for (test, names) in [
            ("#[cfg(test)]\nmod tests {\n  fn dropped() { if x { y } }\n}\n", 2),
            ("#[cfg(test)]\npub(crate) mod tests {\n  fn dropped() {}\n}\n", 2),
            // Here the tests are in another file.
            ("#[cfg(test)]\nmod tests;\n", 2),
            ("#[cfg(test)]\nfn kept_too() {}\n", 3),
        ] {
            let src = format!("{code}{test}{more}");
            let found: Vec<String> = reading("Rust", &src).funcs.into_iter().map(|f| f.name).collect();
            assert_eq!(found.len(), names, "{test}: {found:?}");
            assert!(found.iter().all(|f| f.starts_with("kept")), "{found:?}");
        }
    }

    #[test]
    fn shapes_ignore_names() {
        let a = "int f(int n) { int total = 0; while (n > 0) { total = (total << 3) ^ (n & 7); if (total > 9) { total = total - 5; } n = n / 2; } return total; }";
        let b = "int g(int q) { int hashed = 0; while (q > 0) { hashed = (hashed << 3) ^ (q & 7); if (hashed > 9) { hashed = hashed - 5; } q = q / 2; } return hashed; }";
        assert_eq!(set("C", a, Kind::Shape), set("C", b, Kind::Shape));
        assert!(set("C", a, Kind::Shape).len() >= 10);
        assert_ne!(set("C", a, Kind::Name), set("C", b, Kind::Name));
    }

    #[test]
    fn unicode_escapes_are_not_names() {
        let r = reading("JavaScript", "var x = /[\\uFDF0\\uFEFF\\u200cabcd]/; var y = '\\uFDF0\\uFEFF';");
        assert!(r.marks.iter().all(|m| m.kind != Kind::Name), "{:?}", r.marks);
    }

    #[test]
    fn any_input_is_read_without_panicking() {
        for lang in crate::lang::LANGS {
            for src in
                ["", "\"", "é", "0x", "/*", "f(", "'\\", "1,1,1,1,1,1,1,1,1,1,1", "a.b.c(\u{1F600})", "\\u{", "\"%\"", "// \n//\n", "\"{\""]
            {
                read(src, lang);
                read(&src.repeat(50), lang);
            }
        }
    }

    #[test]
    fn a_title_points_to_the_name() {
        for (lang, src, name) in [
            ("a.py", "def find_hole(x):\n    return x\n", "find_hole"),
            ("a.js", "export async function findHole(x) { return x; }", "findHole"),
            ("a.js", "const findHole = (x) => { return x; };", "findHole"),
            ("a.rs", "impl Ring { pub fn find_hole(&self) -> u8 { 1 } }", "find_hole"),
            ("a.cpp", "int Ring::findHole(int x) const { return x; }", "findHole"),
            ("a.go", "func (r *Ring) FindHole(x int) int { return x }", "FindHole"),
            ("a.java", "class R { @Override public int findHole(int x) { return x; } }", "findHole"),
            ("a.pas", "procedure FindHole(x: Integer);\nvar i: Integer;\nbegin\n  Turn(x);\nend;\n", "FindHole"),
            ("a.hs", "findHole :: Int -> Int\nfindHole x = x + 1\n", "findHole"),
        ] {
            let reading = read(src, crate::lang::detect(lang, src).unwrap());
            let title = reading.marks.iter().find(|m| m.kind == Kind::Title).expect(src);
            assert_eq!(&src[title.start as usize..title.end as usize], name, "{src}");
            assert_eq!(title.func, 0);
        }
    }
}
