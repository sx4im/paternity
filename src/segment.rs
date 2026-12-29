//! Splits a file into functions.
//!
//! This is not a parser. It recognises how each family of languages introduces a
//! function and how its body ends, which is enough to compare functions one by one.
//! Every scan is bounded, so the work stays linear on hostile input.

use crate::lang::{Blocks, Lang};
use crate::lex::{Kind, Tok};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Func {
    pub name: String,
    /// Index of the token where the function starts.
    pub start: usize,
    /// Token range of the body, including its brackets.
    pub body: Range<usize>,
    pub line: u32,
    pub end_line: u32,
}

/// Finds the functions of a file, in source order. Functions without a name are skipped:
/// their code belongs to the function around them.
pub fn functions(src: &str, toks: &[Tok], lang: &Lang) -> Vec<Func> {
    let scan = Scan::new(src, toks, lang);
    let mut found = match lang.blocks {
        Blocks::Braces => scan.braces(),
        Blocks::Indent => scan.indented(),
        Blocks::End if lang.name == "Lua" => scan.lua(),
        Blocks::End => scan.ended(),
        Blocks::Paragraphs if lang.name == "Fortran" => scan.fortran(),
        Blocks::Paragraphs if matches!(lang.name, "OCaml" | "F#") => scan.indented(),
        Blocks::Paragraphs => scan.paragraphs(),
    };
    found.sort_by_key(|f| f.start);
    found
}

const NONE: usize = usize::MAX;
/// How many tokens a signature may have after its parameters.
const MAX_TAIL: usize = 160;
/// How many tokens to look back for a name.
const MAX_BACK: usize = 48;

/// Words that look like `name(…) {` but are not functions.
fn is_control(lang: &str, word: &str) -> bool {
    let of_the_language: &[&str] = match lang {
        "C" | "C++" | "Objective-C" | "Shader" => &[
            "foreach",
            "synchronized",
            "alignof",
            "alignas",
            "decltype",
            "defined",
            "noexcept",
            "requires",
            "static_assert",
            "_Generic",
            "__attribute__",
            "__declspec",
        ],
        "C#" => &["using", "lock", "fixed", "foreach", "when"],
        "D" | "Vala" => &["foreach", "foreach_reverse", "with", "synchronized", "lock", "version", "scope", "debug"],
        "Java" | "Groovy" => &["synchronized"],
        "JavaScript" | "Flow" | "TypeScript" => &["with"],
        _ => &[],
    };
    const ALL: &[&str] = &[
        "if", "for", "while", "switch", "catch", "return", "try", "sizeof", "typeof", "await", "throw", "new", "else", "do", "case",
        "super", "function",
    ];
    ALL.contains(&word) || of_the_language.contains(&word)
}

/// After Go's `func(…)`, these start a type instead of a name.
const TYPES: &[&str] = &["func", "interface", "struct", "map", "chan"];

/// A line that starts with one of these is a new statement, not the rest of a signature.
const STATEMENT: &[&str] = &[
    "func",
    "fun",
    "fn",
    "function",
    "def",
    "sub",
    "class",
    "struct",
    "enum",
    "interface",
    "trait",
    "impl",
    "var",
    "let",
    "val",
    "const",
    "static",
    "public",
    "private",
    "protected",
    "internal",
    "abstract",
    "open",
    "override",
    "return",
    "if",
    "for",
    "while",
    "switch",
    "case",
    "import",
    "export",
    "type",
    "declare",
    "namespace",
    "module",
    "using",
    "typedef",
    "template",
    "extern",
    "mutating",
    "associatedtype",
    "init",
    "subscript",
    "pub",
    "fileprivate",
    "object",
    "data",
    "sealed",
    "final",
    "inline",
    "void",
    "int",
    "char",
    "abstract",
    "async",
];

/// How the languages with braces introduce a function.
struct Style {
    /// Words that introduce one.
    words: &'static [&'static str],
    /// `name(…) {` introduces one.
    calls: bool,
    /// Functions can be named inside other functions.
    nested: bool,
    tail: Tail,
}

/// What may stand between the parameters and the body.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tail {
    /// Nothing.
    Direct,
    /// `throws A, B`
    Java,
    /// Qualifiers, constructor initialisers, trailing return types, old-style parameters.
    C,
    /// Constraints, base calls, `=> expression`.
    CSharp,
    /// `async`, initialisers, `=> expression`.
    Dart,
    /// A type annotation, `=> expression`.
    Script,
    /// Anything but the end of a statement.
    Typed,
}

fn style(lang: &Lang) -> Style {
    let s = |words, calls, nested, tail| Style { words, calls, nested, tail };
    match lang.name {
        "C" | "C++" | "Objective-C" | "Shader" => s(&[], true, false, Tail::C),
        "D" | "Vala" => s(&[], true, false, Tail::Typed),
        "Java" => s(&[], true, true, Tail::Java),
        "Groovy" => s(&[], true, true, Tail::Java),
        "C#" => s(&[], true, true, Tail::CSharp),
        "Dart" => s(&[], true, true, Tail::Dart),
        "JavaScript" => s(&["function"], true, true, Tail::Direct),
        "Flow" | "TypeScript" => s(&["function"], true, true, Tail::Script),
        "ActionScript" | "Haxe" => s(&["function"], false, true, Tail::Typed),
        "PHP" => s(&["function"], false, true, Tail::Typed),
        "Go" => s(&["func"], false, false, Tail::Typed),
        "Rust" | "Zig" => s(&["fn"], false, true, Tail::Typed),
        "Swift" => s(&["func", "init"], false, true, Tail::Typed),
        "Kotlin" => s(&["fun"], false, true, Tail::Typed),
        "Scala" => s(&["def"], false, true, Tail::Typed),
        "Perl" => s(&["sub"], false, true, Tail::Typed),
        "Shell" => s(&["function"], true, false, Tail::Direct),
        "PowerShell" => s(&["function", "filter"], false, true, Tail::Direct),
        "R" => s(&["function"], false, true, Tail::Direct),
        "Solidity" => s(&["function", "modifier", "constructor"], false, false, Tail::Typed),
        "Tcl" => s(&["proc"], false, true, Tail::Direct),
        _ => s(&[], false, false, Tail::Direct),
    }
}

/// The code tokens of a file, without comments, with their brackets paired.
struct Scan<'a> {
    src: &'a str,
    toks: &'a [Tok],
    lang: &'a Lang,
    /// Token index of each code token.
    code: Vec<usize>,
    /// The other bracket of a pair, or `NONE`.
    pair: Vec<usize>,
    /// Column of a token that is the first on its line, or `NONE`.
    indent: Vec<usize>,
    /// Line on which each code token ends.
    last_line: Vec<u32>,
}

impl<'a> Scan<'a> {
    fn new(src: &'a str, toks: &'a [Tok], lang: &'a Lang) -> Self {
        let code: Vec<usize> = (0..toks.len()).filter(|&i| toks[i].kind != Kind::Comment).collect();
        let mut indent = Vec::with_capacity(code.len());
        let mut last_line = Vec::with_capacity(code.len());
        let bytes = src.as_bytes();
        let mut from = 0;
        for &i in &code {
            let start = toks[i].start as usize;
            // Only the gap since the previous token is looked at, so this is linear.
            let gap = &bytes[from.min(start)..start];
            let blank = gap.iter().rev().take_while(|c| **c == b' ' || **c == b'\t').count();
            // The text of a here-document starts at the left margin, whatever is around it.
            let fresh = toks[i].kind != Kind::Str && (start - blank == 0 || bytes[start - blank - 1] == b'\n');
            indent.push(if fresh { blank } else { NONE });
            from = toks[i].end as usize;
            let inside = toks[i].text(src).bytes().filter(|&c| c == b'\n').count() as u32;
            last_line.push(toks[i].line + inside);
        }
        let mut scan = Scan { src, toks, lang, code, pair: Vec::new(), indent, last_line };
        scan.pair = scan.pairs();
        scan
    }

    fn len(&self) -> usize {
        self.code.len()
    }

    /// The text of a code token. Strings and out-of-range positions read as empty, so
    /// that a string never passes for a bracket or a keyword.
    fn text(&self, k: usize) -> &'a str {
        match self.code.get(k).map(|&i| &self.toks[i]) {
            Some(t) if matches!(t.kind, Kind::Ident | Kind::Punct | Kind::Num) => t.text(self.src),
            _ => "",
        }
    }

    fn is_name(&self, k: usize) -> bool {
        self.code.get(k).is_some_and(|&i| self.toks[i].kind == Kind::Ident)
    }

    fn line(&self, k: usize) -> u32 {
        self.toks[self.code[k]].line
    }

    fn fresh(&self, k: usize) -> bool {
        self.indent.get(k).is_some_and(|&c| c != NONE)
    }

    /// The bracket that closes the one at `k`.
    fn close(&self, k: usize) -> Option<usize> {
        self.pair.get(k).copied().filter(|&c| c != NONE && c > k)
    }

    /// The bracket that opens the one at `k`.
    fn open(&self, k: usize) -> Option<usize> {
        self.pair.get(k).copied().filter(|&c| c < k)
    }

    /// Pairs brackets. A stray bracket does not disturb the rest of the file.
    fn pairs(&self) -> Vec<usize> {
        let n = self.len();
        let mut pair = vec![NONE; n];
        let mut stack: Vec<(u8, usize)> = Vec::new();
        // One entry per open #if: the stack as its first branch left it, and the floor before it.
        let mut branches: Vec<(Option<usize>, usize)> = Vec::new();
        // What is below this was dealt with in the first branch, so another branch can't close it again.
        let mut floor = 0;
        let directives = matches!(self.lang.name, "C" | "C++" | "Objective-C" | "C#" | "Shader");
        for k in 0..n {
            if directives && self.fresh(k) && self.text(k) == "#" {
                match self.text(k + 1) {
                    "if" | "ifdef" | "ifndef" => branches.push((None, floor)),
                    // Both branches often open the same block. Only the first one counts.
                    "else" | "elif" | "elifdef" | "elifndef" => {
                        if let Some((top, _)) = branches.last_mut() {
                            match *top {
                                None => *top = Some(stack.len()),
                                Some(len) => stack.truncate(len),
                            }
                            floor = top.unwrap_or(floor);
                        }
                    }
                    "endif" => {
                        if let Some((top, before)) = branches.pop() {
                            stack.truncate(top.unwrap_or(stack.len()));
                            floor = before;
                        }
                    }
                    _ => {}
                }
            }
            let wanted = match self.text(k) {
                "(" | "[" | "{" => {
                    stack.push((self.text(k).as_bytes()[0], k));
                    continue;
                }
                ")" => b'(',
                "]" => b'[',
                "}" => b'{',
                _ => continue,
            };
            // A closing brace also ends brackets left open inside it.
            while wanted == b'{' && stack.len() > floor && stack.last().is_some_and(|t| t.0 != b'{') {
                stack.pop();
            }
            if stack.len() > floor && stack.last().is_some_and(|t| t.0 == wanted) {
                let (_, o) = stack.pop().unwrap();
                pair[o] = k;
                pair[k] = o;
            }
        }
        pair
    }

    fn func(&self, name: &str, start: usize, from: usize, to: usize) -> Func {
        Func {
            name: name.to_string(),
            start: self.code[start],
            body: self.code[from]..self.code[to] + 1,
            line: self.line(start),
            end_line: self.last_line[to],
        }
    }

    // ---- languages with braces ----

    fn braces(&self) -> Vec<Func> {
        let style = style(self.lang);
        let ends = self.expression_ends();
        let mut taken = vec![false; self.len()];
        let mut found = Vec::new();
        let mut k = 0;
        while k < self.len() {
            let hit = self.introduced(k, &style, &ends);
            k += 1;
            let Some((name, start, from, to)) = hit else { continue };
            if to < from || taken[from] {
                continue;
            }
            taken[from] = true;
            found.push(self.func(name, start, from, to));
            if !style.nested {
                k = to + 1;
            }
        }
        found
    }

    /// The function introduced at `k`: its name, where it starts, and its body.
    fn introduced(&self, k: usize, style: &Style, ends: &[usize]) -> Option<(&'a str, usize, usize, usize)> {
        let word = self.text(k);
        if style.words.iter().any(|w| *w == word || self.lang.name == "PowerShell" && w.eq_ignore_ascii_case(word)) {
            return self.by_word(k, style, ends);
        }
        let script = self.lang.is_script();
        match word {
            "(" if style.calls => {
                let close = self.close(k)?;
                let before = k.checked_sub(1);
                let named = before.and_then(|p| self.callee(p));
                if script && (named.is_none() || self.text(k - 1) == "async") {
                    // `(a, b) => …`
                    let (from, to) = self.body(close + 1, style, ends)?;
                    let arrow = self.text(from.checked_sub(1)?) == "=>";
                    let name = self.assigned(k, self.text(from) == "{")?;
                    return arrow.then_some((self.text(name), name, from, to));
                }
                let (mut name, last) = named?;
                if self.lang.name == "Shell" {
                    // `my-app()` is several tokens.
                    if close > k + 1 {
                        return None;
                    }
                    while name > 0 && self.touches(name - 1) && self.text(name - 1) != ")" {
                        name -= 1;
                    }
                    if !self.fresh(name) {
                        return None;
                    }
                }
                let (from, to) = self.body(close + 1, style, ends)?;
                if script && self.text(from.checked_sub(1)?) == "=>" {
                    return None;
                }
                Some((self.span(name, last), name, from, to))
            }
            // `a => …`
            "=>" if script => {
                let param = k.checked_sub(1).filter(|&p| self.is_name(p))?;
                let (from, to) = self.block_or_expression(k + 1, ends)?;
                let name = self.assigned(param, self.text(from) == "{")?;
                Some((self.text(name), name, from, to))
            }
            // `- (void)setX:(int)x forKey:(id)k {`
            "-" | "+" if self.lang.name == "Objective-C" && self.fresh(k) && self.text(k + 1) == "(" => {
                let name = self.close(k + 1)? + 1;
                if !self.is_name(name) {
                    return None;
                }
                let mut i = name + 1;
                for _ in 0..MAX_TAIL {
                    match self.text(i) {
                        "{" => return Some((self.text(name), name, i, self.close(i)?)),
                        "(" => i = self.close(i)? + 1,
                        ";" | "}" | "" => return None,
                        _ => i += 1,
                    }
                }
                None
            }
            _ => None,
        }
    }

    /// The source text from one code token to another.
    fn span(&self, a: usize, b: usize) -> &'a str {
        let (from, to) = (self.toks[self.code[a]].start, self.toks[self.code[b]].end);
        self.src.get(from as usize..to as usize).unwrap_or("")
    }

    /// Whether there is nothing between the code token `k` and the next one.
    fn touches(&self, k: usize) -> bool {
        self.toks[self.code[k]].end == self.toks[self.code[k + 1]].start
    }

    /// The name before a parameter list that starts after `p`, as its first and last
    /// token. `None` for control flow, constructor calls and the like.
    fn callee(&self, mut p: usize) -> Option<(usize, usize)> {
        if self.text(p).starts_with('>') && self.text(p.saturating_sub(1)) != "operator" {
            p = self.angles_back(p)?.checked_sub(1)?;
        }
        // `operator==(…)`, `operator bool()`
        if let Some(op) = (1..=3).filter_map(|d| p.checked_sub(d)).find(|&q| self.text(q) == "operator") {
            return Some((op, p));
        }
        if !self.is_name(p) {
            return None;
        }
        let last = p;
        let first = if p > 0 && self.text(p - 1) == "~" { p - 1 } else { p };
        while p >= 2 && matches!(self.text(p - 1), "." | "::") && self.is_name(p - 2) {
            p -= 2;
        }
        let before = p.checked_sub(1).map_or("", |b| self.text(b));
        if is_control(self.lang.name, self.text(last)) || matches!(before, "new" | "record" | "class" | "struct" | "enum" | "interface") {
            return None;
        }
        // Gradle scripts are full of `name(…) { … }` calls.
        if self.lang.name == "Groovy" && !(p > 0 && (self.is_name(p - 1) || matches!(before, ">" | "]")) && before != "return") {
            return None;
        }
        Some((first, last))
    }

    /// A function introduced by a word such as `func`.
    fn by_word(&self, k: usize, style: &Style, ends: &[usize]) -> Option<(&'a str, usize, usize, usize)> {
        let lang = self.lang.name;
        if k > 0 && matches!(self.text(k - 1), "." | "::") {
            return None;
        }
        if lang == "Tcl" {
            // `proc name {args} {body}`
            let open = (k + 2..k + 8).find(|&i| self.text(i) == "{")?;
            let close = self.close(open)?;
            let body = if self.text(close + 1) == "{" && !self.fresh(close + 1) { close + 1 } else { open };
            // `::ns::name` is one word.
            let mut name = k + 1;
            while name + 1 < open && self.touches(name) {
                name += 1;
            }
            return self.is_name(name).then_some((self.text(name), k, body, self.close(body)?));
        }
        let mut name = None;
        let mut i = k + 1;
        for _ in 0..MAX_BACK {
            let t = self.text(i);
            if self.is_name(i) {
                name = Some(i);
                i += 1;
            } else if t.starts_with('<') && !t.contains('=') {
                i = self.angles(i)?;
            } else if t == "[" {
                i = self.close(i)? + 1;
            } else if t == "(" && lang == "Go" && name.is_none() {
                // The receiver. In `func(x int) error {` there is none, and no name either.
                i = self.close(i)? + 1;
                if !(self.is_name(i) && matches!(self.text(i + 1), "(" | "[")) {
                    return None;
                }
            } else if matches!(t, "." | "*" | "&" | "?" | "::" | ":" | "!" | "-" | "$" | "'")
                && lang != "Rust"
                && !(lang == "Scala" && t == ":")
            {
                i += 1;
            } else {
                break;
            }
        }
        let bare = matches!(lang, "Perl" | "Shell" | "PowerShell" | "Scala" | "Solidity");
        if self.text(i) != "(" && !bare {
            return None;
        }
        let name = match name {
            Some(n) if lang == "Go" && TYPES.contains(&self.text(n)) => return None,
            Some(n) => n,
            None if matches!(self.text(k), "init" | "constructor") => k,
            None if matches!(lang, "Go" | "Rust" | "Zig" | "Swift") => return None,
            None => self.assigned(k, true)?,
        };
        while self.text(i) == "(" {
            i = self.close(i)? + 1;
        }
        let (from, to) = self.body(i, style, ends)?;
        if matches!(lang, "PowerShell" | "Shell") && name > k {
            // `Get-Thing` is three tokens.
            return Some((self.span(k + 1, name), k, from, to));
        }
        Some((self.text(name), name.min(k), from, to))
    }

    /// What a function without a name of its own is assigned to: `name = function`,
    /// `name: function`, `name <- function`. `k` is the first token of the function.
    fn assigned(&self, k: usize, block: bool) -> Option<usize> {
        let mut j = k.checked_sub(1)?;
        if self.text(j) == "async" {
            j = j.checked_sub(1)?;
        }
        if self.text(j).starts_with('>') {
            j = self.angles_back(j)?.checked_sub(1)?;
            if self.text(j) == "async" {
                j = j.checked_sub(1)?;
            }
        }
        let before = j.checked_sub(1)?;
        match self.text(j) {
            "=" => {
                if let Some(name) = self.annotated(before) {
                    return Some(name);
                }
                let alias = before > 0 && self.text(before - 1) == "type";
                (self.is_name(before) && !alias).then_some(before)
            }
            // In TypeScript `name: (x) => T` is usually a type.
            ":" if block || self.lang.name == "JavaScript" => self.is_name(before).then_some(before),
            "-" if self.text(before) == "<" => before.checked_sub(1).filter(|&p| self.is_name(p)),
            _ => None,
        }
    }

    /// `const name: Some<Type> = …`. `k` is the last token of the type.
    fn annotated(&self, mut k: usize) -> Option<usize> {
        for _ in 0..MAX_BACK {
            match self.text(k) {
                ":" => {
                    let name = k.checked_sub(1).filter(|&p| self.is_name(p))?;
                    let before = name.checked_sub(1).map_or("", |b| self.text(b));
                    let declares = matches!(
                        before,
                        "const" | "let" | "var" | "val" | "readonly" | "static" | "public" | "private" | "protected" | ";" | "{" | "}"
                    );
                    return declares.then_some(name);
                }
                ")" | "]" | "}" => k = self.open(k)?.checked_sub(1)?,
                ";" | "(" | "[" | "{" | "=" => return None,
                _ => k = k.checked_sub(1)?,
            }
        }
        None
    }

    /// The position after the `<…>` that starts at `k`.
    fn angles(&self, mut k: usize) -> Option<usize> {
        let mut depth = 0usize;
        for _ in 0..MAX_BACK {
            let t = self.text(k);
            match t {
                "<" | "<<" => depth += t.len(),
                ">" | ">>" | ">>>" => {
                    depth = depth.saturating_sub(t.len());
                    if depth == 0 {
                        return Some(k + 1);
                    }
                }
                "(" | "[" | "{" => k = self.close(k)?,
                ";" | ")" | "]" | "}" => return None,
                _ => {}
            }
            k += 1;
        }
        None
    }

    /// The position of the `<` that matches the `>` at `k`.
    fn angles_back(&self, mut k: usize) -> Option<usize> {
        let mut depth = 0usize;
        for _ in 0..MAX_BACK {
            let t = self.text(k);
            match t {
                ">" | ">>" | ">>>" => depth += t.len(),
                "<" | "<<" => {
                    depth = depth.saturating_sub(t.len());
                    if depth == 0 {
                        return Some(k);
                    }
                }
                ")" | "]" | "}" => k = self.open(k)?,
                ";" | "(" | "[" | "{" => return None,
                _ => {}
            }
            k = k.checked_sub(1)?;
        }
        None
    }

    /// Finds the body of a function whose parameters end just before `i`.
    fn body(&self, mut i: usize, style: &Style, ends: &[usize]) -> Option<(usize, usize)> {
        let lang = self.lang.name;
        let script = self.lang.is_script();
        match (style.tail, self.text(i)) {
            (Tail::Direct, "{") => return Some((i, self.close(i)?)),
            (Tail::Direct, "=>") if script => return self.block_or_expression(i + 1, ends),
            (Tail::Direct, _) if lang == "R" => return self.block_or_expression(i, ends),
            (Tail::Direct, _) => return None,
            (Tail::Java, "{" | "throws") => {}
            (Tail::Java, _) => return None,
            (Tail::CSharp, "{" | "=>" | "where" | ":") => {}
            (Tail::CSharp, _) => return None,
            (Tail::Dart, "{" | "=>" | "async" | "sync" | ":") => {}
            (Tail::Dart, _) => return None,
            (Tail::Script, "{" | "=>" | ":") => {}
            (Tail::Script, _) => return None,
            (Tail::C, "(") => return None,
            _ => {}
        }
        let start = i;
        let mut initialisers = false;
        let mut returns = false;
        let mut old_style = false;
        for _ in 0..MAX_TAIL {
            let t = self.text(i);
            let before = i.checked_sub(1).map_or("", |b| self.text(b));
            match t {
                "{" => {
                    let part_of_type = match style.tail {
                        Tail::Script => matches!(before, ":" | "|" | "&" | "<" | "," | "=>"),
                        Tail::C => initialisers && (self.is_name(i - 1) || before.starts_with('>')),
                        Tail::Dart => before == "=",
                        Tail::Typed => (lang == "Go" && matches!(before, "interface" | "struct")) || (lang == "Zig" && before == "error"),
                        _ => false,
                    };
                    if !part_of_type {
                        // Old C: `f(a, b) int a; char *b; {`
                        if (old_style && before != ";") || (before == ":" && style.tail != Tail::Script) {
                            return None;
                        }
                        return Some((i, self.close(i)?));
                    }
                    i = self.close(i)? + 1;
                    continue;
                }
                "=>" if matches!(style.tail, Tail::CSharp | Tail::Dart) => return self.block_or_expression(i + 1, ends),
                // The arrow of a function, unless it belongs to a type: `(x): (y) => z => …`
                "=>" if style.tail == Tail::Script && (before != ")" || i == start) => {
                    return self.block_or_expression(i + 1, ends);
                }
                "=" if matches!(lang, "Kotlin" | "Scala") => return self.block_or_expression(i + 1, ends),
                "=" if lang != "Rust" && !initialisers => return None,
                ";" if lang == "C" && old_style => {}
                ";" | "}" | ")" | "]" => return None,
                "" if i >= self.len() => return None,
                "(" | "[" => {
                    // Two names in a row before a bracket: that is another function. But `string[]` is a type.
                    if style.tail == Tail::Script && self.is_name(i - 1) && (t == "(" || self.fresh(i)) {
                        return None;
                    }
                    i = self.close(i)? + 1;
                    continue;
                }
                ":" if style.tail == Tail::C && lang != "Shader" => initialisers = true,
                "->" => returns = true,
                "#" if self.fresh(i) => {
                    // A preprocessor line between the initialisers of a constructor.
                    let line = self.line(i);
                    while i < self.len() && self.line(i) == line {
                        i += 1;
                    }
                    continue;
                }
                _ if self.is_name(i) => {
                    if self.fresh(i) && STATEMENT.contains(&t) && !old_style && !(lang == "C" && i == start) {
                        return None;
                    }
                    if style.tail == Tail::C && !initialisers && !returns && !old_style && !qualifier(t) {
                        if lang != "C" {
                            return None;
                        }
                        old_style = true;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        None
    }

    fn block_or_expression(&self, i: usize, ends: &[usize]) -> Option<(usize, usize)> {
        if self.text(i) == "{" {
            return Some((i, self.close(i)?));
        }
        let end = *ends.get(i)?;
        (end > i).then(|| (i, end - 1))
    }

    /// For every token, where an expression that starts there ends: at a comma, a
    /// semicolon, a closing bracket, or a line break between two operands.
    /// Computed right to left, so nested expressions share the work.
    fn expression_ends(&self) -> Vec<usize> {
        let n = self.len();
        let mut ends = vec![n; n];
        for k in (0..n).rev() {
            let t = self.text(k);
            let after = match t {
                "," | ";" | ")" | "]" | "}" => {
                    ends[k] = k;
                    continue;
                }
                "(" | "[" | "{" => self.close(k).unwrap_or(k) + 1,
                _ => k + 1,
            };
            let operand = |i: usize| !matches!(self.toks[self.code[i]].kind, Kind::Punct);
            let complete = operand(after - 1) || matches!(self.text(after - 1), ")" | "]" | "}");
            ends[k] = if after >= n {
                n
            } else if self.fresh(after) && complete && (operand(after) || matches!(self.text(after), "@" | "#")) {
                after
            } else {
                ends[after]
            };
        }
        ends
    }

    // ---- languages with indentation ----

    fn indented(&self) -> Vec<Func> {
        struct Open<'a> {
            name: &'a str,
            start: usize,
            from: usize,
            indent: usize,
        }
        let words: &[&str] = match self.lang.name {
            "Nim" => &["proc", "func", "method", "iterator", "converter", "template", "macro"],
            "GDScript" => &["func"],
            "CoffeeScript" => &[],
            _ => &["def", "cdef", "cpdef"],
        };
        let mut found = Vec::new();
        let mut open: Vec<Open> = Vec::new();
        let mut indent = 0;
        let binds = matches!(self.lang.name, "OCaml" | "F#");
        let mut k = 0;
        // Tokens before this one belong to a header that has been read already.
        let mut skip = 0;
        // Lines before this token are inside brackets, so they continue the line above.
        let mut inside = 0;
        while k < self.len() {
            // OCaml and F#: `| A -> …` may stand below the `let` that it belongs to, and so may the first word
            // of the body. `#if` always stands at the left margin.
            let goes_on = |f: &Open| binds && k <= f.from;
            if self.fresh(k) && k >= inside && !(binds && matches!(self.text(k), "|" | "#")) && !open.last().is_some_and(goes_on) {
                indent = self.indent[k];
                while let Some(f) = open.pop_if(|f| f.indent >= indent) {
                    if k > f.from {
                        found.push(self.func(f.name, f.start, f.from, k - 1));
                    }
                }
            }
            if matches!(self.text(k), "(" | "[" | "{") && k >= inside {
                inside = self.close(k).map_or(k, |c| c + 1);
            }
            if k >= skip {
                let header = match self.lang.name {
                    "CoffeeScript" => self.arrow_header(k),
                    _ if binds => self.binding(k),
                    _ => self.header(k, words),
                };
                if let Some((name, start, from)) = header {
                    open.push(Open { name, start, from, indent });
                    skip = from;
                }
            }
            k += 1;
        }
        for f in open {
            if self.len() > f.from {
                found.push(self.func(f.name, f.start, f.from, self.len() - 1));
            }
        }
        found
    }

    /// `def name(…):`. Returns the name, the start, and where the body begins.
    fn header(&self, k: usize, words: &[&str]) -> Option<(&'a str, usize, usize)> {
        if !words.contains(&self.text(k)) {
            return None;
        }
        let nim = self.lang.name == "Nim";
        let mut i = k + 1;
        let mut name = None;
        for _ in 0..MAX_TAIL {
            // Cython: `cdef vector[int] x` declares a variable, and a line below can start a function.
            if self.text(i) == "class" || self.fresh(i) && self.indent[i] <= self.indent[k] {
                return None;
            }
            match self.text(i) {
                "(" | "[" | "{" => {
                    if self.text(i) == "(" && name.is_none() {
                        // Cython: `cdef int f(…)`, the name is the last word.
                        name = Some(i.checked_sub(1).filter(|&p| self.is_name(p) || self.text(p) == "*")?);
                    }
                    i = self.close(i)? + 1;
                    continue;
                }
                ":" if !nim => break,
                "=" if nim => break,
                "=" | ";" | ")" | "]" | "}" => return None,
                "" if i >= self.len() => return None,
                _ => i += 1,
            }
        }
        let mut name = name?;
        while name > k && !self.is_name(name) {
            name -= 1;
        }
        (name > k && matches!(self.text(i), ":" | "=")).then(|| (self.text(name), k, i + 1))
    }

    /// OCaml and F#: `let f x = …`, `let f = function …` and `member this.F(x) = …`.
    fn binding(&self, k: usize) -> Option<(&'a str, usize, usize)> {
        let mut i = k + usize::from(self.text(k) == "static");
        // `[<Fact>] let f () = …`
        let starts = || self.fresh(k) || k > 0 && self.text(k - 1) == "]" && self.open(k - 1).is_some_and(|at| self.fresh(at));
        let word = match self.text(i) {
            "let" | "and" => true,
            "member" | "override" | "default" => self.lang.name == "F#",
            "method" => self.lang.name == "OCaml",
            _ => false,
        };
        if !word || !starts() {
            return None;
        }
        i += 1;
        // `let[@inline] f x = …` and `let%lwt f x = …`
        match self.text(i) {
            "[" => i = self.close(i)? + 1,
            "%" => i += 2,
            "module" | "val" => return None,
            _ => {}
        }
        while matches!(self.text(i), "rec" | "inline" | "private" | "internal" | "mutable") || self.text(i + 1) == "." {
            i += if self.text(i + 1) == "." { 2 } else { 1 };
        }
        // F#: ``let ``adds two numbers`` () = …``
        let quoted = self.text(i) == "`" && self.text(i + 1) == "`";
        i += if quoted { 2 } else { 0 };
        let last = if quoted { (i..i + MAX_TAIL).find(|&end| self.text(end + 1) == "`")? } else { i };
        let mut equals = last + 1;
        for _ in 0..MAX_TAIL {
            match self.text(equals) {
                "(" | "[" | "{" => equals = self.close(equals)?,
                "=" => break,
                "in" | "" => return None,
                _ => {}
            }
            equals += 1;
        }
        // `let x = 1` is no function.
        // `let Some x = …` takes a value apart.
        let value = matches!(self.text(i + 1), "=" | ":" | ",") && !matches!(self.text(equals + 1), "fun" | "function")
            || self.lang.name == "OCaml" && self.text(i).starts_with(|c: char| c.is_uppercase());
        (self.is_name(i) && self.text(equals) == "=" && !value).then(|| (self.span(i, last), k, equals + 1))
    }

    /// CoffeeScript: `name = (x) -> …`.
    fn arrow_header(&self, k: usize) -> Option<(&'a str, usize, usize)> {
        if !matches!(self.text(k), "->" | "=>") {
            return None;
        }
        let first = match k.checked_sub(1) {
            Some(p) if self.text(p) == ")" => self.open(p)?,
            _ => k,
        };
        let sign = first.checked_sub(1)?;
        let name = sign.checked_sub(1)?;
        (matches!(self.text(sign), "=" | ":") && self.is_name(name)).then(|| (self.text(name), name, k + 1))
    }

    // ---- languages with `end` ----

    /// Lua's grammar is small enough to count blocks. Indentation corrects the count when
    /// it goes wrong.
    fn lua(&self) -> Vec<Func> {
        struct Open<'a> {
            indent: usize,
            func: Option<(&'a str, usize, usize)>,
        }
        let mut found = Vec::new();
        let mut open: Vec<Open> = Vec::new();
        let mut indent = 0;
        for k in 0..self.len() {
            if self.fresh(k) {
                indent = self.indent[k];
            }
            // `t.end` and `t.if` are field names.
            if k > 0 && matches!(self.text(k - 1), "." | ":") {
                continue;
            }
            match self.text(k) {
                "function" => {
                    let mut i = k + 1;
                    while i < k + MAX_BACK && (self.is_name(i) || matches!(self.text(i), "." | ":")) {
                        i += 1;
                    }
                    let name = if i > k + 1 { Some(i - 1) } else { self.assigned(k, true) };
                    let from = self.close(i).filter(|_| self.text(i) == "(");
                    let func = name.zip(from).map(|(n, c)| (self.text(n), n.min(k), c + 1));
                    open.push(Open { indent, func });
                }
                "if" | "do" => open.push(Open { indent, func: None }),
                "end" => {
                    // An `end` on its own line closes the block that started at its column.
                    if self.fresh(k)
                        && let Some(back) = open.iter().rev().take(MAX_BACK).position(|o| o.indent == indent)
                    {
                        open.truncate(open.len() - back);
                    }
                    if let Some(Open { func: Some((name, start, from)), .. }) = open.pop()
                        && from <= k
                    {
                        found.push(self.func(name, start, from, k));
                    }
                }
                _ => {}
            }
        }
        found
    }

    /// Ruby, Crystal, Elixir, Julia. The `end` of a function is at its own indentation.
    fn ended(&self) -> Vec<Func> {
        struct Open<'a> {
            name: &'a str,
            start: usize,
            from: usize,
            indent: usize,
            /// `do:` and `=` bodies have no `end`.
            endless: bool,
        }
        let words: &[&str] = match self.lang.name {
            "Julia" => &["function", "macro"],
            "Elixir" => &["def", "defp", "defmacro", "defmacrop"],
            "Crystal" => &["def", "macro"],
            _ => &["def"],
        };
        let mut found = Vec::new();
        let mut open: Vec<Open> = Vec::new();
        let mut indent = 0;
        let mut k = 0;
        while k < self.len() {
            let t = self.text(k);
            let field = k > 0 && matches!(self.text(k - 1), "." | ":" | "&.");
            if self.fresh(k) {
                indent = self.indent[k];
                while let Some(f) = open.pop_if(|f| f.indent > indent || (f.endless && f.indent == indent)) {
                    if f.endless && k > f.from {
                        found.push(self.func(f.name, f.start, f.from, k - 1));
                    }
                }
            }
            if t == "end" && !field {
                let closes = |f: &mut Open| !f.endless && (self.fresh(k) && f.indent == indent || self.line(f.start) == self.line(k));
                if let Some(f) = open.pop_if(closes)
                    && f.from <= k
                {
                    found.push(self.func(f.name, f.start, f.from, k));
                }
            } else if words.contains(&t) && !field {
                let mut i = k + 1;
                while i < k + MAX_BACK && self.is_name(i) && matches!(self.text(i + 1), "." | "::") {
                    i += 2;
                }
                if self.is_name(i) {
                    let name = self.text(i);
                    let mut from = i + 1;
                    if self.text(from) == "("
                        && let Some(c) = self.close(from)
                    {
                        from = c + 1;
                    }
                    let mut endless = self.text(from) == "=";
                    if self.lang.name == "Elixir" {
                        let end = (from..(from + MAX_TAIL).min(self.len())).find(|&j| self.text(j) == "do");
                        endless = end.is_some_and(|j| self.text(j + 1) == ":" && !self.fresh(j + 1));
                        // A header without a body.
                        if end.is_none_or(|j| (from..j).any(|x| self.fresh(x) && words.contains(&self.text(x)))) {
                            k = i + 1;
                            continue;
                        }
                    }
                    if from < self.len() {
                        open.push(Open { name, start: k, from, indent, endless });
                    }
                    k = i;
                }
            } else if self.lang.name == "Julia"
                && self.fresh(k)
                && let Some((name, from)) = self.short_form(k)
            {
                open.push(Open { name: self.text(name), start: k, from, indent, endless: true });
                k = name;
            }
            k += 1;
        }
        for f in open {
            if f.endless && self.len() > f.from {
                found.push(self.func(f.name, f.start, f.from, self.len() - 1));
            }
        }
        found
    }

    /// Julia: `f(x) = x + 1`, `@inline f(x) = …` and `Base.show(io, x::T) where T = …`. Gives the name and the `=`.
    fn short_form(&self, mut k: usize) -> Option<(usize, usize)> {
        if self.text(k) == "@" {
            k += 2;
        }
        while self.is_name(k) && self.text(k + 1) == "." && !self.fresh(k + 2) {
            k += 2;
        }
        let open = if self.text(k + 1) == "{" { self.close(k + 1)? + 1 } else { k + 1 };
        let after = self.close(open).filter(|_| self.is_name(k) && self.text(open) == "(")? + 1;
        if !matches!(self.text(after), "=" | "::" | "where") {
            return None;
        }
        let from = (after..self.len()).take(MAX_TAIL).take_while(|&i| !self.fresh(i)).find(|&i| self.text(i) == "=")?;
        Some((k, from))
    }

    // ---- everything else ----

    /// Fortran: from `subroutine f` to its `end`. Capital letters make no difference.
    fn fortran(&self) -> Vec<Func> {
        let is = |k: usize, word: &str| self.text(k).eq_ignore_ascii_case(word);
        let unit = |k: usize| is(k, "subroutine") || is(k, "function");
        let mut found = Vec::new();
        let mut open = Vec::new();
        // An interface declares what is written somewhere else.
        let mut declares = false;
        for k in 0..self.len() {
            let ends = k > 0 && !self.fresh(k) && is(k - 1, "end");
            if is(k, "interface") && (self.fresh(k) || ends || k > 0 && is(k - 1, "abstract")) || is(k, "endinterface") {
                declares = !ends && is(k, "interface");
            } else if unit(k) && self.is_name(k + 1) && !self.fresh(k + 1) && !ends {
                open.push(k);
            } else if self.fresh(k)
                && (is(k, "endsubroutine")
                    || is(k, "endfunction")
                    || is(k, "end") && (k + 1 == self.len() || self.fresh(k + 1) || unit(k + 1)))
                && let Some(start) = open.pop()
                && !declares
            {
                found.push(self.func(self.text(start + 1), start, start + 2, k));
            }
        }
        found
    }

    /// One "function" per definition at the left margin, as split by blank lines or by the way a definition starts.
    fn paragraphs(&self) -> Vec<Func> {
        // Words that stand before the name of what is defined, and words that start something else.
        let words = |from: usize| -> (&[&str], &[&str]) {
            match self.lang.name {
                "Haskell" | "Elm" => (&["type", "data", "newtype", "class", "instance"], &["import", "module"]),
                "Clojure" | "Lisp" => (
                    &[
                        "def",
                        "defn",
                        "defn-",
                        "defun",
                        "define",
                        "define*",
                        "defmacro",
                        "defmethod",
                        "defmulti",
                        "defgeneric",
                        "defvar",
                        "defparameter",
                        "defconst",
                        "defcustom",
                        "deftype",
                        "defstruct",
                        "let",
                        "begin",
                    ],
                    &["import", "module", "use", "include", "ns", "require", "in-package", "library"],
                ),
                "SQL" => (
                    &[
                        "create",
                        "or",
                        "replace",
                        "global",
                        "temp",
                        "temporary",
                        "unique",
                        "table",
                        "view",
                        "index",
                        "function",
                        "procedure",
                        "trigger",
                        "package",
                        "type",
                        "if",
                        "not",
                        "exists",
                        "begin",
                    ],
                    &["use", "end"],
                ),
                "Pascal" => (
                    &["function", "procedure", "constructor", "destructor", "class", "type", "var", "const", "begin"],
                    &["program", "unit", "library", "uses", "end"],
                ),
                "VHDL" => (
                    &["entity", "architecture", "package", "process", "pure", "function", "procedure", "type", "begin"],
                    &["library", "use", "end"],
                ),
                // A module holds the code itself.
                "Verilog" => (
                    &["module", "function", "always", "begin", "static", "class", "package", "integer", "real", "const", "type"],
                    &["import", "include", "timescale", "end", "endmodule"],
                ),
                "MATLAB" => (&["function"], &["import", "end"]),
                "Erlang" if self.text(from) == "-" => {
                    (&["spec", "type", "opaque", "callback", "define", "record"], &["module", "include", "include_lib", "import", "export"])
                }
                "Erlang" => (&[], &[]),
                _ => (&["globl", "global", "text", "data", "type", "align", "section", "define", "macro"], &["include", "end"]),
            }
        };
        let capitals = matches!(self.lang.name, "SQL" | "VHDL" | "Pascal" | "Lisp");
        let is_one = |words: &[&str], word: &str| words.iter().any(|w| *w == word || capitals && w.eq_ignore_ascii_case(word));
        let mut found = Vec::new();
        let mut from = 0;
        for k in 1..=self.len() {
            let defines = || match self.lang.name {
                "Verilog" => self.text(k) == "module",
                "VHDL" => ["entity", "architecture", "package"].iter().any(|w| w.eq_ignore_ascii_case(self.text(k))),
                "Lisp" | "Clojure" => self.text(k) == "(",
                "Haskell" => self.text(k + 1) == "::",
                "Elm" => self.text(k + 1) == ":",
                _ => false,
            };
            if k < self.len() && !(self.indent[k] == 0 && (self.line(k) > self.last_line[k - 1] + 1 || defines())) {
                continue;
            }
            let (skip, other) = words(from);
            // MATLAB: `function [y, z] = f(x)`
            let results = (from..k.min(from + 60)).take_while(|&i| self.text(i) != "(" && self.line(i) == self.line(from));
            let start = results.filter(|&i| self.lang.name == "MATLAB" && self.text(from) == "function" && self.text(i) == "=").last();
            let start = start.unwrap_or(from);
            let mut after_hint = start;
            let first = (start..k.min(start + 12)).find(|&i| {
                // Clojure: `(defn ^:private ^String f [x] …)`
                if self.lang.name == "Clojure" && self.text(i) == "^" && i >= after_hint {
                    after_hint = self.close(i + 1).unwrap_or(i + 1 + usize::from(self.text(i + 1) == ":")) + 1;
                }
                i >= after_hint && self.is_name(i) && !is_one(skip, self.text(i))
            });
            let opening = (from..k.min(from + 2)).any(|i| is_one(other, self.text(i)));
            if let Some(mut name) = first
                && !opening
            {
                // Pascal: `function TPool.Swap`
                while name + 2 < k && self.text(name + 1) == "." && self.is_name(name + 2) {
                    name += 2;
                }
                found.push(self.func(self.text(name), from, from, k - 1));
            }
            from = k;
        }
        found
    }
}

/// Words and macros that may follow the parameters of a C or C++ function.
fn qualifier(word: &str) -> bool {
    matches!(
        word,
        "const" | "volatile" | "noexcept" | "override" | "final" | "throw" | "try" | "mutable" | "requires" | "__attribute__" | "__asm__"
    ) || word.bytes().all(|c| c.is_ascii_uppercase() || c == b'_' || c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{LANGS, by_name};
    use crate::lex::lex;

    fn funcs(lang: &str, src: &str) -> Vec<Func> {
        let lang = by_name(lang).unwrap();
        functions(src, &lex(src, lang), lang)
    }

    fn names(lang: &str, src: &str) -> Vec<String> {
        funcs(lang, src).into_iter().map(|f| f.name).collect()
    }

    #[test]
    fn c_functions_but_not_prototypes_calls_or_control_flow() {
        let src = "int add(int a, int b);\nstatic int *add(int a, int b)\n{\n  if (a) { return b; }\n  while (x(1)) { y(); }\n  return a + b;\n}\nvoid go(void) { add(1, 2); }\n";
        let f = funcs("C", src);
        assert_eq!(f.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["add", "go"]);
        assert_eq!((f[0].line, f[0].end_line), (2, 7));
        assert_eq!((f[1].line, f[1].end_line), (8, 8));
    }

    /// Without optimisation, looking in front of the first token would be a panic.
    #[test]
    fn a_file_can_start_with_a_form_feed() {
        assert_eq!(names("F#", "\u{c}member this.F(x) = 1\nlet g x = x\n"), ["g"]);
        assert_eq!(names("Fortran", "\u{c}interface\nend interface\n"), [""; 0]);
    }

    #[test]
    fn c_macros_that_look_like_loops_are_not_functions() {
        let src = "void f(void) {\n  LIST_FOREACH(x, y) {\n    use(x);\n  }\n}\n";
        assert_eq!(names("C", src), ["f"]);
    }

    #[test]
    fn cpp_methods_constructors_and_templates() {
        let src = "Foo::Foo(int a) : a_(a), b_{1} { init(); }\nvoid Foo::run() const noexcept override { }\ntemplate <typename T>\nauto max(T a, T b) -> decltype(a) { return a; }\nstruct S { int get() const { return 1; } };\n";
        assert_eq!(names("C++", src), ["Foo", "run", "max", "get"]);
    }

    #[test]
    fn java_methods() {
        let src = "class A {\n  @Override public List<String> names(int a) throws IOException {\n    try { x(); } catch (E e) { }\n    synchronized (this) { }\n    return new Foo() { public void run() { go(); } };\n  }\n  A() { super(); }\n  abstract int none(int a);\n}\n";
        assert_eq!(names("Java", src), ["names", "run", "A"]);
    }

    #[test]
    fn javascript_in_all_its_spellings() {
        let src = "function a(x) { return x }\nconst b = function (x) { return 1 };\nconst c = (x) => { return 2 };\nconst d = async x => x + 1;\nexports.e = function () { };\nFoo.prototype.f = function f2() { };\nclass K { constructor() { } g(x) { if (x) { } } static async *h() { } i = () => { } }\nvar o = { j: function () { }, k(x) { }, l: (x) => { } };\nfoo(function () { bar(); });\n";
        assert_eq!(names("JavaScript", src), ["a", "b", "c", "d", "e", "f2", "constructor", "g", "h", "i", "j", "k", "l"]);
    }

    #[test]
    fn typescript_types_do_not_get_in_the_way() {
        let src = "export function a<T extends B>(x: T, y?: { z: number }): Map<string, T> { return x }\nexport const b: Handler<Foo> = async (x: number): Promise<void> => { };\nclass C { private readonly m = 1; public d(this: C): x is Foo { } }\ninterface I { e(x: number): void }\ndeclare function f(x: number): void;\n";
        assert_eq!(names("TypeScript", src), ["a", "b", "d"]);
    }

    #[test]
    fn go_functions_and_methods() {
        let src = "func Add(a, b int) (int, error) { return a, nil }\nfunc (p *Parser) parseLink(x []byte) *Node {\n\tif x := f(); x != nil { }\n\treturn nil\n}\nvar h = func() { }\ntype I interface { Foo(x int) error }\n";
        assert_eq!(names("Go", src), ["Add", "parseLink"]);
    }

    #[test]
    fn rust_functions() {
        let src = "pub(crate) fn a<'a, T: Into<B>>(x: &'a [T]) -> Result<(), E> where T: Clone { match x { _ => {} } }\nimpl X { fn b(&self) {} }\ntrait T { fn c(&self); fn d(&self) -> i32 { 1 } }\nmacro_rules! m { () => {} }\n";
        assert_eq!(names("Rust", src), ["a", "b", "d"]);
    }

    #[test]
    fn swift_and_kotlin_closures_are_not_functions() {
        let src = "func a(_ x: Int, by y: Int) throws -> [Int] { run(x) { y } }\nclass C { init(x: Int) { } }\n";
        assert_eq!(names("Swift", src), ["a", "init"]);
        let src = "fun <T> List<T>.a(x: Int): Int { list.map(x) { it } }\nfun b(x: Int) = x + 1\noverride suspend fun c() { }\n";
        assert_eq!(names("Kotlin", src), ["a", "b", "c"]);
    }

    #[test]
    fn php_csharp_and_dart() {
        assert_eq!(names("PHP", "<?php class A { public function b(int $x): ?string { if ($x) { } } }\nfunction &c() { }"), ["b", "c"]);
        assert_eq!(
            names(
                "C#",
                "class A { public int B(int x) { foreach (var y in x) { } using (z) { } return 1; } int C => 1; int D(int x) => x + 1; }"
            ),
            ["B", "D"]
        );
        assert_eq!(names("Dart", "class A { int b(int x) { return x; } Future<void> c() async { } int d(x) => x * 2; }"), ["b", "c", "d"]);
    }

    #[test]
    fn a_signature_may_close_on_a_line_of_its_own() {
        let src = "class A:\n    def one(\n        self,\n        x,\n    ) -> int:\n        y = [\n            1,\n        ]\n        return y\n\n    def two(\n        self,\n    ):\n        return 2\n\n\ndef three(\n    x,\n):\n    return x\n";
        let f = funcs("Python", src);
        let got: Vec<_> = f.iter().map(|f| (f.name.as_str(), f.line, f.end_line)).collect();
        assert_eq!(got, [("one", 2, 9), ("two", 11, 14), ("three", 17, 20)]);
    }

    #[test]
    fn python_by_indentation() {
        let src = "def a(x,\n      y=(1, 2)) -> int:\n    if x:\n        return y\n\n    # end\n    return 2\n\nclass B:\n    @prop\n    async def c(self):\n        def inner():\n            pass\n        return inner\n\n    def d(self): return 1\nx = 1\n";
        let f = funcs("Python", src);
        assert_eq!(f.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["a", "c", "inner", "d"]);
        assert_eq!((f[0].line, f[0].end_line), (1, 7));
        assert_eq!((f[1].line, f[1].end_line), (11, 14));
        assert_eq!((f[2].line, f[2].end_line), (12, 13));
        assert_eq!((f[3].line, f[3].end_line), (16, 16));
    }

    #[test]
    fn ruby_lua_elixir_and_julia_by_end() {
        let src = "class A\n  def b(x)\n    x.each do |y|\n      y\n    end\n    return 1 if x\n  end\n  def self.c; 1; end\n  def d?\n  end\nend\n";
        let f = funcs("Ruby", src);
        assert_eq!(f.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["b", "c", "d?"]);
        assert_eq!((f[0].line, f[0].end_line), (2, 7));
        // The text of a here-document starts at the left margin and closes nothing.
        let src = "class A\n  def b\n    log <<~T\n      text\n    T\n  end\n  def c\n    f(<<-T, 1)\n text\n    T\n  end\nend\n";
        assert_eq!(names("Ruby", src), ["b", "c"]);
        assert_eq!(names("Crystal", src), ["b", "c"]);
        let src = "local function a(x)\n  if x then\n    return 1\n  end\nend\nfunction M.b() end\nfunction M:c()\nend\nlocal d = function()\n  return 2\nend\n";
        assert_eq!(names("Lua", src), ["a", "b", "c", "d"]);
        let src = "defmodule A do\n  def b(x) do\n    x\n  end\n  defp c(x), do: x\nend\n";
        assert_eq!(names("Elixir", src), ["b", "c"]);
        assert_eq!(names("Julia", "function f(x)\n  x\nend\n"), ["f"]);
        let src = "f(x) = x + 1\ng(x)::Int = begin\n  x\nend\nBase.show(io, x::T) where T = print(io, x)\nh(x)\ni(x) == 3\nj = k(x)\n";
        assert_eq!(names("Julia", src), ["f", "g", "show"]);
        assert_eq!(names("Julia", "@inline f(x) = x + 1\nV{T}(x) where {T} = new(x)\n@test g(x) == 1\n"), ["f", "V"]);
    }

    #[test]
    fn shell_perl_and_r() {
        assert_eq!(names("Shell", "foo() {\n  echo\n}\nfunction bar {\n  echo\n}\n"), ["foo", "bar"]);
        assert_eq!(names("Shell", "x a-b() { c; }\na-b.c() {\n  echo\n}\nfunction d-e {\n  echo\n}\n"), ["a-b.c", "d-e"]);
        assert_eq!(names("Perl", "sub foo { my $x = shift; }\nsub bar($x) { }\n"), ["foo", "bar"]);
        assert_eq!(names("R", "foo <- function(x, y = 2) {\n  x\n}\nbar = function(x) { x }\n"), ["foo", "bar"]);
    }

    #[test]
    fn other_languages_fall_back_to_paragraphs() {
        let src = "foo :: Int -> Int\nfoo x = x + 1\nfoo y = 2\n\nbar = 3\n  where z = 1\n";
        assert_eq!(names("Haskell", src), ["foo", "bar"]);
        let src = "(defun parse-label (x)\n  (car x))\n\n(define (other y) y)\n";
        assert_eq!(names("Lisp", src), ["parse-label", "other"]);
        // Short definitions often follow each other without a blank line.
        assert_eq!(names("Lisp", "(define (a x) x)\n(define (b x)\n  (c x))\n"), ["a", "b"]);
        assert_eq!(names("Clojure", "(defn a [x] x)\n(defn- b [x]\n (c x))\n"), ["a", "b"]);
        assert_eq!(names("Haskell", "a :: Int\na = 1\nb :: Int -> Int\nb x = c x\n  where c = a\n"), ["a", "b"]);
        assert_eq!(names("Elm", "a : Int\na = 1\nb : Int -> Int\nb x = x\n"), ["a", "b"]);
        // What introduces a function in one language is a name in another.
        assert_eq!(names("Elm", "view : Model -> Html\nview x = x\n"), ["view"]);
        assert_eq!(names("Haskell", "replace :: Eq a => a\nreplace = 1\n\nprocess x = y\n"), ["replace", "process"]);
        assert_eq!(names("Clojure", "(defn ^:private a [x] x)\n(def ^{:private true} b 1)\n(defn ^String c [x] x)\n"), ["a", "b", "c"]);
        let erlang = "-module(a).\n-export([b/1]).\n\n-spec b(x()) -> x().\nb(X) -> X.\n\ntype(X) -> X.\n\n-record(c, {d}).\n";
        assert_eq!(names("Erlang", erlang), ["b", "type", "c"]);
        assert_eq!(names("Assembly", "#define A 1\n\n.globl b\nb:\n ret\n"), ["A", "b"]);
        assert_eq!(names("Clojure", "(defn view [x] x)\n(defn- process [x] x)\n"), ["view", "process"]);
        assert_eq!(
            names("Lisp", "(defun create (x) x)\n(define (table x) x)\n(defmethod function (x) x)\n"),
            ["create", "table", "function"]
        );
        let pascal = "function Replace(const S: string): string;\nbegin\nend;\n\nclass procedure TFoo.Process(Value: T);\nbegin\nend;\n\nPROCEDURE View(Width: Integer);\nbegin\nend;\n";
        assert_eq!(names("Pascal", pascal), ["Replace", "Process", "View"]);
        assert_eq!(
            names("SQL", "CREATE OR REPLACE FUNCTION process(x int) AS\n\ncreate view a as\n\nCREATE TEMP TABLE IF NOT EXISTS b\n"),
            ["process", "a", "b"]
        );
    }

    /// What is a keyword in one language is a name in another.
    #[test]
    fn functions_with_the_names_of_keywords() {
        for (lang, src, want) in [
            ("Rust", "fn map<U>(self, mut f: impl FnMut(T) -> U) -> A<U> { }", &["map"][..]),
            ("JavaScript", "function map(a) { }\nclass A { lock() { } when(b) { with (c) { } } }", &["map", "lock", "when"]),
            ("Kotlin", "fun map(a: Int) { }\nfun interface A { fun b() { } }", &["map", "b"]),
            ("Go", "func a() func(int) map[string]int { }\nvar b map[string]func(int) = c", &["a"]),
            (
                "Java",
                "class A { void lock() { synchronized (b) { } } A with(int c) { } void using(int d) { } }",
                &["lock", "with", "using"],
            ),
            ("C++", "void A::lock() { foreach (a, b) { } }\nint fixed(int a) requires (b) { }\n", &["lock", "fixed"]),
            ("Objective-C", "void lock(void) { @synchronized(self) { } }", &["lock"]),
            (
                "C#",
                "class A { void B() { lock (c) { } using (d) { } fixed (e) { } foreach (f) { } try { } catch (G) when (h) { } } }",
                &["B"],
            ),
            ("D", "void a() { with (b) { } foreach_reverse (c; d) { } version (E) { } scope (exit) { } }", &["a"]),
            ("Vala", "void a() { lock (b) { } foreach (var c in d) { } }", &["a"]),
        ] {
            assert_eq!(names(lang, src), want, "{lang}: {src}");
        }
    }

    #[test]
    fn a_declaration_of_cython_is_no_header() {
        let src = "cdef vector[int] a\ndef b(x):\n    cdef vector[int] y\n    cdef int z\n    return y\n\ncpdef c(x,\n  y\n):\n    z\ncdef int d(int x) \\\n    except -1:\n    z\ncdef class E(F):\n  pass\n";
        let found: Vec<_> = funcs("Python", src).into_iter().map(|f| (f.name, f.line, f.end_line)).collect();
        assert_eq!(found, [("b".into(), 2, 5), ("c".into(), 7, 10), ("d".into(), 11, 13)]);
        assert_eq!(names("Nim", "proc a(x: int): int\n  {.inline.} =\n  x\nproc b(x: int)\nproc c() =\n  y\n"), ["a", "c"]);
    }

    #[test]
    fn ocaml_and_fsharp_by_indentation() {
        let src = "let a x = x\nlet rec b = function\n| 1 -> 2\n| x ->\n  let c = x in\n  let go ~y:z = z in\n  d c\nand e (x : t) : t = b x\n\nlet table = [1; 2]\nlet f, g = h i\nlet j : t -> t = fun x -> x\nmodule M = struct\n  type t = int\n  let k ?(l = 1) () =\n    l\n  class m = object\n    method n o = o\n  end\nend\nlet () = a 1\n";
        assert_eq!(names("OCaml", src), ["a", "b", "go", "e", "j", "k", "n"]);
        assert_eq!(funcs("OCaml", src)[1].end_line, 7);
        let src = "namespace A\n[<RequireQualifiedAccess>]\nmodule B =\n  let inline private a<'t> (x: 't) : int =\n    let b = x\n    c b\n  type D(e: int) =\n    let mutable f = e\n    member this.G(x) = x\n    static member H x =\n      x\n      |> a\n    override _.ToString() = \"\"\n  let i = [ 1\n            2 ]\n";
        assert_eq!(names("F#", src), ["a", "G", "H", "ToString"]);
        assert_eq!(funcs("F#", src)[2].end_line, 12);
        // The body can start at the left margin, and so do conditions.
        let src =
            "let rec a : type b. b t -> int\n= function\n  | C -> 0\nand d x =\nbegin\n  e x\nend\nlet f =\nfun x ->\n  x\nlet g = 1\n";
        assert_eq!(names("OCaml", src), ["a", "d", "f"]);
        assert_eq!(funcs("OCaml", src)[0].end_line, 3);
        let src = "let a x =\n    let y = 1\n#if DEBUG\n    b \"x\"\n#endif\n    c y\n\nlet d x =\n#if DEBUG\n    x\n#endif\n";
        let lines: Vec<_> = funcs("F#", src).iter().map(|f| (f.line, f.end_line)).collect();
        assert_eq!(lines, [(1, 6), (8, 11)]);
        let src = "let ``adds two numbers`` () = 1\n[<Fact>] let a () = 1\ntype T() =\n  member val B = \"\"\n  member val C = f 1 with get, set\n";
        assert_eq!(names("F#", src), ["adds two numbers", "a"]);
        let src = "let[@inline] a x = x\nlet%lwt b x = x\nlet module M = (val id) in\nlet open N in\nlet[@w \"-8\"] Some d = e in\nlet c x =\n  default\nin\nf ~a = 1\n";
        assert_eq!(names("OCaml", src), ["a", "b", "c"]);
    }

    #[test]
    fn fortran_with_and_without_modules() {
        let src = "module m\ncontains\n  pure subroutine a(x)\n    if (x) then\n    end if\n  end subroutine a\n  REAL FUNCTION b(x) result(y)\n    interface\n      subroutine c(z)\n      end subroutine\n    end interface\n    y = x\n  END FUNCTION\nend module\nsubroutine d\n  x = 1\nend\nprogram p\n  call a(1)\nend program\n";
        assert_eq!(names("Fortran", src), ["a", "b", "d"]);
        let lines: Vec<_> = funcs("Fortran", src).iter().map(|f| (f.line, f.end_line)).collect();
        assert_eq!(lines, [(3, 6), (7, 13), (15, 17)]);
        let src =
            "program p\nend\nsubroutine a\n x = 1\nend\n\ninteger function b(x)\n b = 1\nendfunction b\nsubroutine c\nENDSUBROUTINE\n";
        assert_eq!(names("Fortran", src), ["a", "b", "c"]);
        // An interface declares what is written somewhere else.
        let src = "abstract interface\nsubroutine a\nend subroutine\nendinterface\nsubroutine b\nend\n";
        assert_eq!(names("Fortran", src), ["b"]);
        assert!(names("Fortran", "end function\nend\nfunction\nend\nfunction").is_empty());
    }

    #[test]
    fn old_style_c_definitions() {
        let src = "int ZEXPORT inflate(strm, flush)\nz_streamp strm;\nint flush;\n{\n  return 0;\n}\nEXPORT_SYMBOL(foo)\nint bar(void) { return 1; }\n";
        assert_eq!(names("C", src), ["inflate", "bar"]);
    }

    #[test]
    fn both_branches_of_an_ifdef_may_open_the_same_block() {
        let src = "void a(int x) {\n#ifdef A\n  if (x) {\n#elif B\n  if (!x) {\n#else\n  while (x) {\n#endif\n    y();\n  }\n}\nvoid b(void) { }\n#if C\nvoid c(void) { }\n#else\nvoid d(void) { }\n#endif\nvoid e(void) { }\n";
        assert_eq!(names("C", src), ["a", "b", "c", "d", "e"]);
    }

    #[test]
    fn a_stray_bracket_costs_one_function_not_the_file() {
        let src = "void a(void) { foo(; }\nvoid b(void) { x[1; }\nvoid c(void) { ) }\nvoid d(void) { }\n";
        assert_eq!(names("C", src), ["a", "b", "c", "d"]);
    }

    #[test]
    fn flow_is_javascript_with_types() {
        let src = "// @flow strict\nexport function a(x: Reason, y: ?number): string { return x; }\nconst b = (x: number): Array<string> => { };\nexport default function c<T: Node>(x: T): {| +d: T |} { }\ndeclare function e(x: mixed): boolean %checks(x instanceof F);\nfunction g(x: mixed): boolean %checks { return !!x; }\nclass H { i: number; j(x: string): void { } k = (x: number): void => { }; }\nopaque type L = string;\n";
        assert_eq!(names("Flow", src), ["a", "b", "c", "g", "j", "k"]);
    }

    #[test]
    fn types_with_braces_in_signatures() {
        let ts = "function a(x: number): { b: string; c: number } { return x }\nasync function d(): Promise<{ e: 1 }> { }\nconst f = <T>(x: T): x is Foo => { };\ntype G = (x: number) => void;\ntype H<T> = { i: (x: T) => void };\nclass J { k(x: number): void; k(x: string): void { } private l = (): void => { } }\n";
        assert_eq!(names("TypeScript", ts), ["a", "d", "f", "k", "l"]);
        let lists = "function a(x: string): string[] { }\nconst b = async (x: string): Promise<string[]> => { };\nclass C { get d(): number[] { } e(x: { a: number[] }): string[] | undefined { } }\nfunction f(x): x is A[][] { }\nfunction g(): A[\"b\"] { }\nclass D { h(x: A): B\n  [i](x: A) { }\n j(): [A, B[]] { } }\n";
        assert_eq!(names("TypeScript", lists), ["a", "b", "d", "e", "f", "g", "j"]);
        let go = "func a() interface{} { return nil }\nfunc b() map[string]struct{} { }\nfunc c[T any](x T) (y func(int) error) { }\nfunc asm(x int) int\n\nfunc d() func(int) int { return func(x int) int { return x } }\n";
        assert_eq!(names("Go", go), ["a", "b", "c", "d"]);
        let cs = "class A<T> { public A(int x) : base(x) { } T B<U>(U x) where U : class, new() { } bool C() => Foo(x) switch { _ => true }; void D() { var l = new List<int>(3) { 1 }; } }";
        assert_eq!(names("C#", cs), ["A", "B", "C", "D"]);
    }

    #[test]
    fn objective_c_methods() {
        let src = "@implementation Foo\n- (void)setTitle:(NSString *)t forState:(int)s {\n  [self go:^(int x) { y(); }];\n}\n+ (id)shared { return nil; }\nstatic int helper(int x) { return x; }\n@end\n";
        assert_eq!(names("Objective-C", src), ["setTitle", "shared", "helper"]);
    }

    #[test]
    fn less_common_languages() {
        assert_eq!(
            names(
                "Scala",
                "object A {\n  def b[T](x: Int)(implicit y: T): Int = {\n    x\n  }\n  def c = 5\n  def d(x: Int => Int): Int =\n    x(1)\n  def e: Int\n}\n"
            ),
            ["b", "c", "d"]
        );
        assert_eq!(
            names("Zig", "pub fn add(a: i32, b: i32) i32 { return a + b; }\nfn f() error{A}!void { }\nextern fn g() void;\n"),
            ["add", "f"]
        );
        assert_eq!(
            names(
                "Solidity",
                "contract A { constructor(uint x) public { } function b(uint x) external view returns (uint) { } modifier c() { _; } function d() external; }"
            ),
            ["constructor", "b", "c"]
        );
        assert_eq!(names("PowerShell", "function Get-Thing {\n  param($x)\n}\nFunction Foo($y) { }\n"), ["Get-Thing", "Foo"]);
        assert_eq!(names("Tcl", "proc greet {name} {\n  puts $name\n}\nproc noargs args {\n  x\n}\n"), ["greet", "noargs"]);
        assert_eq!(names("Groovy", "def a(x) { b(x) { y() } }\ntask c(type: Copy) { from 'x' }\nvoid d() { }\n"), ["a", "c", "d"]);
        assert_eq!(names("Haxe", "class A { public function new() { } static function b(x:Int):Map<String,Int> { } }"), ["new", "b"]);
    }

    #[test]
    fn less_common_languages_by_indentation() {
        let nim = "proc add*(a, b: int): int =\n  result = a + b\n\nfunc twice(x: int): int = x * 2\nproc fwd(x: int): int\n";
        assert_eq!(names("Nim", nim), ["add", "twice"]);
        assert_eq!(names("GDScript", "func _ready():\n\tpass\n\nfunc go(x: int) -> void:\n\tprint(x)\n"), ["_ready", "go"]);
        let coffee = "square = (x) -> x * x\nclass A\n  go: (x) ->\n    y = 1\n    y\n  stop: => 1\n";
        assert_eq!(names("CoffeeScript", coffee), ["square", "go", "stop"]);
        assert_eq!(names("Python", "cdef int fast(int x) except -1:\n    return x\n"), ["fast"]);
    }

    #[test]
    fn endless_and_header_only_definitions() {
        let f = funcs("Ruby", "def a(x) = x + 1\ndef b\n  1\nend\n");
        assert_eq!(f.iter().map(|f| (f.name.as_str(), f.end_line)).collect::<Vec<_>>(), [("a", 1), ("b", 4)]);
        let f = funcs("Elixir", "def a(x \\\\ 1)\ndef a(x), do: x\n\ndef b(x) when x > 1 do\n  if x do\n    1\n  end\nend\n");
        assert_eq!(f.iter().map(|f| (f.name.as_str(), f.line, f.end_line)).collect::<Vec<_>>(), [("a", 2, 2), ("b", 4, 8)]);
    }

    /// The word after `function` is not always the name.
    #[test]
    fn finds_the_name_in_a_declaration() {
        for (lang, src, name) in [
            ("Verilog", "module ring_buffer #(parameter N = 8) (input clk);\n  assign a = b;\nendmodule\n", "ring_buffer"),
            ("MATLAB", "function y = swap(x)\n  y = x + 1;\nend\n", "swap"),
            ("MATLAB", "function [y, z] = swap(x)\n  y = x + 1;\nend\n", "swap"),
            ("MATLAB", "function swap(x)\n  y = x + 1;\nend\n", "swap"),
            ("Pascal", "function TPool.Swap(x: integer): integer;\nbegin\n  Swap := x + 1;\nend;\n", "Swap"),
            ("Pascal", "procedure Swap(x: integer);\nbegin\n  x := x + 1;\nend;\n", "Swap"),
            ("Pascal", "constructor TPool.Make.Inner;\nbegin\n  x := x + 1;\nend;\n", "Inner"),
            ("SQL", "CREATE FUNCTION public.swap(x int) RETURNS int AS $$\n  SELECT x + 1\n$$;\n", "swap"),
        ] {
            assert_eq!(names(lang, src), [name], "{lang}: {src}");
        }
        assert!(names("Haskell", "module Data.Ring where\n").is_empty());
        assert_eq!(names("Verilog", "`timescale 1ns/1ps\nmodule a(b);\n  c;\n\nendmodule\n"), ["a"]);
        assert_eq!(names("VHDL", "library ieee;\nuse ieee.b;\nENTITY a is\n  b;\nend a;\n\nend;\n"), ["a"]);
        assert_eq!(names("Scala", "override def a: String = b\ndef c[T](d: T): List[T] = { d }\n"), ["a", "c"]);
    }

    #[test]
    fn a_function_is_not_named_after_its_type() {
        assert_eq!(names("Kotlin", "val onDrop: Callback = fun(x: Int): Int { return x }\n"), ["onDrop"]);
        assert_eq!(names("Haxe", "class A { var onDrop:Int->Void = function(x) { trace(x); } }\n"), ["onDrop"]);
        assert_eq!(names("ActionScript", "var onDrop:Function = function(x:int):void { trace(x); };\n"), ["onDrop"]);
        // A colon can also belong to a `case`.
        assert_eq!(names("TypeScript", "switch (x) { case Kind: onDrop = function (y) { return y; }; }\n"), ["onDrop"]);
        assert_eq!(names("JavaScript", "switch (x) { case Kind: onDrop = function (y) { return y; }; }\n"), ["onDrop"]);
        assert_eq!(names("TypeScript", "const a = x ? y : (onDrop = (z) => { return z; });\n"), ["onDrop"]);
    }

    #[test]
    fn names_that_are_keywords_elsewhere() {
        assert_eq!(
            names("Rust", "impl A { pub fn new() -> A { A } fn of(x: i32) { } fn with(self) { } fn delete(&self) { } }"),
            ["new", "of", "with", "delete"]
        );
        assert_eq!(
            names("C", "static int in(void) { return 1; }\nint match(int x) { return x; }\nint version(void) { return 1; }\n"),
            ["in", "match", "version"]
        );
        assert_eq!(
            names("JavaScript", "class A { delete(k) { } of(x) { } get(x) { } set(x, y) { } match(x) { switch (x) { } } }"),
            ["delete", "of", "get", "set", "match"]
        );
        assert_eq!(names("Go", "var a = func(x int) map[string]int { return nil }\nfunc (s *Set) Map(x int) { }\n"), ["Map"]);
    }

    #[test]
    fn cpp_operators_destructors_and_directives_in_initialisers() {
        let src = "A::A(int x)\n    :\n#if !defined(NDEBUG)\n      y_(x),\n#endif\n      z_(x) {\n}\nA::~A() { }\nbool operator==(const A& a, const A& b) { return true; }\nint operator()(int x) const { return x; }\n";
        assert_eq!(names("C++", src), ["A", "~A", "operator==", "operator()"]);
    }

    #[test]
    fn lua_recovers_from_a_miscounted_block() {
        let src = "local function a()\n  if x then\n    y()\nend\n\nfunction b()\n  return 1\nend\nlocal function c() end\n";
        assert_eq!(names("Lua", src), ["a", "b", "c"]);
        assert_eq!(names("Lua", "local function a() if x then y() end end local function b() end"), ["a", "b"]);
    }

    #[test]
    fn ranges_are_valid_and_in_order_on_any_input() {
        let pieces = [
            "function", "def", "fn", "func", "fun", "end", "name", "x", "(", ")", "{", "}", "[", "]", "=", "=>", "->", ":", ";", ",", "\n",
            "\n    ", "if", "<", ">", "::", "const", "class", "do", "(((", "}}}", "*", "async", "<-", "\n\n", "'",
        ];
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as usize
        };
        for round in 0..6000 {
            let lang = &LANGS[round % LANGS.len()];
            let src: String = (0..40).map(|_| format!("{} ", pieces[next() % pieces.len()])).collect();
            let toks = lex(&src, lang);
            let found = functions(&src, &toks, lang);
            for f in &found {
                assert!(f.start <= f.body.start && f.body.start <= f.body.end && f.body.end <= toks.len(), "{} {f:?} {src}", lang.name);
                assert!(f.line <= f.end_line, "{} {f:?} {src}", lang.name);
                assert!(!f.name.is_empty());
            }
            assert!(found.windows(2).all(|w| w[0].start <= w[1].start), "{} {src}", lang.name);
        }
    }

    #[test]
    fn hostile_nesting_takes_linear_time() {
        for (lang, piece) in [
            ("C", "f("),
            ("C", "f(){"),
            ("JavaScript", "a=(b)=>"),
            ("JavaScript", "f(a)"),
            ("Python", "def f(\n"),
            ("Python", "def f():\n"),
            ("Ruby", "def f\n"),
            ("Rust", "fn f<"),
            ("Go", "func ("),
            ("TypeScript", "const a: b"),
            ("C++", "f():a(b),"),
            ("Kotlin", "fun f()="),
            ("Haskell", "f\n\n"),
            ("Lua", "function f("),
            ("R", "f<-function("),
            ("Swift", "func f()->"),
            ("Shell", "a()"),
            ("Shell", "function a-"),
            ("Shell", "a("),
            ("PowerShell", "function a-"),
            ("Fortran", "function a\n"),
            ("OCaml", "let f x=\n"),
            ("F#", "let f("),
            ("F#", "a.b."),
            ("F#", "let ``a "),
            ("Fortran", "interface\nend "),
            ("Julia", "@a f("),
            ("Julia", "a.\n"),
            ("Lisp", "(\n"),
        ] {
            let lang = by_name(lang).unwrap();
            let times = 200_000 / piece.len();
            let open = piece.repeat(times);
            let close = |c| "([{".find(c).map(|i| [")", "]", "}"][i]);
            let closed = open.clone() + &piece.chars().rev().filter_map(close).collect::<String>().repeat(times);
            for src in [open, closed] {
                let toks = lex(&src, lang);
                let start = std::time::Instant::now();
                functions(&src, &toks, lang);
                let ms = start.elapsed().as_millis();
                assert!(ms < 700, "{} took {ms} ms on {piece:?}", lang.name);
            }
        }
    }
}
