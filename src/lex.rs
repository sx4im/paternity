//! One lexer for every language in [`crate::lang`].
//!
//! It never fails. Code that does not parse, truncated files and random bytes all give
//! some list of tokens, in one pass, without recursion on the input.

use crate::lang::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Ident,
    Num,
    /// The range covers the content, without quotes.
    Str,
    Regex,
    Comment,
    Punct,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tok {
    pub kind: Kind,
    pub start: u32,
    pub end: u32,
    /// First line of the token, starting at 1.
    pub line: u32,
}

impl Tok {
    pub fn text<'a>(&self, src: &'a str) -> &'a str {
        src.get(self.start as usize..self.end as usize).unwrap_or("")
    }
}

/// Interpolated code inside strings is lexed too, this many levels deep.
const MAX_DEPTH: u8 = 6;

/// More marks than this around a string are none: `###"text"###`.
const MOST_MARKS: usize = 9;

/// Splits `src` into tokens. Whitespace is skipped.
pub fn lex(src: &str, lang: &Lang) -> Vec<Tok> {
    let mut lexer = Lexer {
        b: src.as_bytes(),
        lang,
        i: 0,
        end: src.len(),
        line: 1,
        depth: 0,
        open: 0,
        conditions: Vec::new(),
        after_condition: false,
        wasted: 0,
        texts: Vec::new(),
        ended: false,
        escapes: lang.name == "SQL" && escapes_quotes(src),
        out: Vec::new(),
    };
    lexer.run();
    lexer.out
}

/// MySQL writes `'it\'s'`, and others `'C:\'`. Every line with a `\'` has a say.
fn escapes_quotes(src: &str) -> bool {
    let says = |line: &str| {
        let escaped = line.matches("\\'").count();
        if escaped == 0 || line.trim_start().starts_with("--") {
            return None;
        }
        let path = line.contains(":\\") && !line.contains("\\\\");
        let all = line.matches('\'').count();
        // What leaves every quote with a partner is right, unless a string goes on below.
        let escapes = match (all % 2, (all - escaped) % 2) {
            (1, 0) => true,
            (0, 1) => line.as_bytes().windows(4).any(|w| w[0].is_ascii_alphabetic() && &w[1..3] == b"\\'" && w[3].is_ascii_lowercase()),
            _ => line.split("\\'").skip(1).any(|rest| rest.starts_with(|c: char| c.is_ascii_alphabetic())),
        };
        Some(escapes && !path)
    };
    let (yes, no): (Vec<bool>, Vec<bool>) = src.lines().filter_map(says).partition(|says| *says);
    !yes.is_empty() && yes.len() >= no.len()
}

struct Lexer<'a> {
    b: &'a [u8],
    lang: &'a Lang,
    i: usize,
    end: usize,
    line: u32,
    depth: u8,
    /// Open brackets of any kind, to tell a Python docstring from an argument.
    open: u32,
    /// For every open `(`, does it follow `if`, `for` or `while`?
    conditions: Vec<bool>,
    /// The same for the bracket that was closed last. A regex can follow it.
    after_condition: bool,
    /// Bytes scanned while looking for a closing mark that was not there. See [`Lexer::gave_up`].
    wasted: usize,
    /// What begins below this line, as in `cat <<EOF`: start and end of the text, and where the code goes on.
    texts: Vec<(usize, usize, usize)>,
    /// Is this below `__END__`?
    ended: bool,
    /// Does a backslash escape a quote where one usually doubles it?
    escapes: bool,
    out: Vec<Tok>,
}

/// Longest first, so the first match wins.
const OPERATORS: &[&[u8]] = &[
    b">>>=", b"===", b"!==", b">>>", b"<<=", b">>=", b"...", b"..=", b"**=", b"&&=", b"||=", b"??=", b"<=>", b"->", b"=>", b"::", b":=",
    b"==", b"!=", b"<=", b">=", b"&&", b"||", b"++", b"--", b"+=", b"-=", b"*=", b"/=", b"%=", b"&=", b"|=", b"^=", b"<<", b">>", b"**",
    b"??", b"?.", b"..", b"~=", b"<>", b"|>",
];

/// After these words a `/` starts a regex, not a division.
const BEFORE_REGEX: &[&[u8]] = &[
    b"return",
    b"typeof",
    b"case",
    b"in",
    b"of",
    b"delete",
    b"void",
    b"throw",
    b"new",
    b"else",
    b"do",
    b"instanceof",
    b"yield",
    b"await",
    b"if",
    b"unless",
    b"when",
    b"and",
    b"or",
    b"not",
    b"while",
    b"until",
    b"elsif",
];

impl Lexer<'_> {
    fn run(&mut self) {
        while self.i < self.end {
            let before = self.i;
            self.step();
            // Whatever happens above, move forward.
            if self.i <= before {
                self.i = before + 1;
            }
        }
    }

    fn at(&self, i: usize) -> u8 {
        if i < self.end { self.b[i] } else { 0 }
    }

    fn rest(&self) -> &[u8] {
        &self.b[self.i.min(self.end)..self.end]
    }

    fn step(&mut self) {
        let c = self.at(self.i);
        if c == b'\n' {
            self.line += 1;
            self.i += 1;
            for (from, to, next) in std::mem::take(&mut self.texts) {
                // A string that goes on below the line can get in the way.
                if from < self.i {
                    self.wasted += to - from;
                    continue;
                }
                self.advance(from);
                self.push(Kind::Str, from, to, next);
            }
            return;
        }
        if c.is_ascii_whitespace() || c == 0 {
            self.i += 1;
            return;
        }
        if self.data() || self.markup() || self.comment() || self.character() || self.string(c) || self.number(c) || self.ident(c) {
            return;
        }
        self.punct(c);
    }

    /// Records a token whose content is `start..end` and continues reading at `next`.
    fn push(&mut self, kind: Kind, start: usize, end: usize, next: usize) {
        let (start, end) = (start.min(self.end), end.min(self.end));
        let end = end.max(start);
        self.out.push(Tok { kind, start: start as u32, end: end as u32, line: self.line });
        self.advance(next);
    }

    /// Moves to `next`, counting the lines passed.
    fn advance(&mut self, next: usize) {
        let next = next.min(self.end).max(self.i);
        self.line += self.b[self.i..next].iter().filter(|&&c| c == b'\n').count() as u32;
        self.i = next;
    }

    fn find(&self, from: usize, needle: &[u8]) -> Option<usize> {
        let from = from.min(self.end);
        find(&self.b[from..self.end], needle).map(|p| from + p)
    }

    /// Looking ahead for a closing mark and not finding it costs time and gives nothing.
    /// A hostile file can force that at every byte, so each file gets a fixed allowance.
    /// Once it is spent, unclosed constructs are read as plain punctuation.
    fn gave_up(&self) -> bool {
        self.wasted > 4 * self.b.len() + 65_536
    }

    fn line_end(&self, from: usize) -> usize {
        self.find(from, b"\n").unwrap_or(self.end)
    }

    fn line_start(&self) -> bool {
        self.i == 0 || self.b[self.i - 1] == b'\n'
    }

    // ---- comments ----

    fn comment(&mut self) -> bool {
        let lang = self.lang;
        if lang.has(LONG_BRACKET)
            && self.rest().starts_with(b"--[")
            && let Some((from, to, next)) = self.long_bracket(self.i + 2)
        {
            self.push(Kind::Comment, from, to, next);
            return true;
        }
        // Perl has `=begin` too, and only `=cut` ends it.
        let (open, close): (&[u8], &[u8]) = if lang.name == "Ruby" { (b"=begin", b"\n=end") } else { (b"=", b"\n=cut") };
        if lang.has(POD) && self.line_start() && self.rest().starts_with(open) && self.at(self.i + 1).is_ascii_alphabetic() {
            let from = self.i + open.len();
            let to = self.find(from, close).unwrap_or(self.end);
            let next = self.line_end((to + close.len()).min(self.end));
            // Keep the newline that belongs to the last line of text.
            self.push(Kind::Comment, from, (to + 1).min(self.end), next);
            return true;
        }
        for (open, close) in lang.block {
            // F#: `List.fold (*) 1`
            if self.rest().starts_with(open.as_bytes()) && !(lang.name == "F#" && self.rest().starts_with(b"(*)")) {
                let from = self.i + open.len();
                // In D, only this kind can be nested.
                let nested = lang.nested || *open == "/+";
                let to = self.block_end(from, open.as_bytes(), close.as_bytes(), nested);
                self.push(Kind::Comment, from, to, to + close.len());
                return true;
            }
        }
        for prefix in lang.line {
            if self.rest().starts_with(prefix.as_bytes()) && self.starts_line_comment(prefix) {
                let from = self.i + prefix.len();
                let to = if lang.name == "PHP" {
                    // `?>` ends the comment, too.
                    (from..self.end).find(|&i| self.b[i] == b'\n' || self.b[i..].starts_with(b"?>")).unwrap_or(self.end)
                } else {
                    self.line_end(from)
                };
                self.push(Kind::Comment, from, to, to);
                return true;
            }
        }
        false
    }

    fn starts_line_comment(&self, prefix: &str) -> bool {
        match prefix {
            // Tcl: `set color #fff`
            "#" if self.lang.name == "Tcl" => {
                let blank = self.b[..self.i].iter().rev().take_while(|c| matches!(c, b' ' | b'\t')).count();
                match self.b[..self.i - blank].last() {
                    None | Some(b'\n' | b';') => true,
                    Some(b'{') => blank > 0,
                    Some(_) => false,
                }
            }
            "#" if self.lang.has(SPACED_HASH) => {
                let before = if self.i == 0 { b' ' } else { self.b[self.i - 1] };
                // zsh has `(#i)` and `${(M)#x}`, and `case` has `a)# comment`.
                let paired = || {
                    let mut depth = 0;
                    self.b[..self.i].iter().rev().take(200).take_while(|c| **c != b'\n').any(|c| {
                        depth += i32::from(*c == b')') - i32::from(*c == b'(');
                        depth == 0
                    })
                };
                let alone = self.at(self.i + 1) == b' ' || before == b';' || before == b')' && !paired();
                before.is_ascii_whitespace() || b";()".contains(&before) && alone
            }
            // MySQL
            "#" if self.lang.name == "SQL" => self.line_start() && self.at(self.i + 1) == b' ',
            // PHP attributes: `#[Route]`
            "#" if self.lang.name == "PHP" => self.at(self.i + 1) != b'[',
            // Assembly immediates: `mov r0, #4`
            "#" | "@" if self.lang.name == "Assembly" => self.at(self.i + 1).is_ascii_whitespace(),
            _ => true,
        }
    }

    fn block_end(&self, from: usize, open: &[u8], close: &[u8], nested: bool) -> usize {
        let mut depth = 1usize;
        let mut i = from;
        while i < self.end {
            let here = &self.b[i..self.end];
            if here.starts_with(close) {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
                i += close.len();
            } else if nested && here.starts_with(open) {
                depth += 1;
                i += open.len();
            } else {
                i += 1;
            }
        }
        self.end
    }

    /// Lua `[==[ … ]==]` starting at `at`. Gives content start, content end, next position.
    fn long_bracket(&mut self, at: usize) -> Option<(usize, usize, usize)> {
        if self.at(at) != b'[' || self.gave_up() {
            return None;
        }
        let mut i = at + 1;
        while self.at(i) == b'=' && i - at < 64 {
            i += 1;
        }
        if self.at(i) != b'[' {
            return None;
        }
        let mut close = vec![b']'];
        close.extend(std::iter::repeat_n(b'=', i - at - 1));
        close.push(b']');
        let from = i + 1;
        let Some(to) = self.find(from, &close) else {
            self.wasted += self.end.saturating_sub(from);
            return None;
        };
        Some((from, to, to + close.len()))
    }

    // ---- strings ----

    /// What a script holds for itself below `__END__`. Perl keeps its documentation there.
    fn data(&mut self) -> bool {
        let perl = self.lang.name == "Perl";
        if !(perl || self.lang.name == "Ruby") || !(self.ended || self.line_start() && self.at(self.i) == b'_') {
            return false;
        }
        let word = self.b[self.i..self.line_end(self.i)].trim_ascii_end();
        self.ended |= word == b"__END__" || perl && word == b"__DATA__";
        if !self.ended {
            return false;
        }
        if !(perl && self.at(self.i) == b'=' && self.comment()) {
            let next = if perl { self.find(self.i, b"\n=").map(|at| at + 1) } else { None };
            self.advance(next.unwrap_or(self.end));
        }
        true
    }

    /// The part of a PHP file that is outside of `<?php … ?>`.
    fn markup(&mut self) -> bool {
        if self.lang.name != "PHP" || !(self.i == 0 || self.rest().starts_with(b"?>")) {
            return false;
        }
        match self.find(self.i, b"<?") {
            Some(at) if self.b[at + 2..].starts_with(b"php") => self.advance(at + 5),
            Some(at) => self.advance(at + 2),
            // A piece of code without any mark.
            None if self.i == 0 => return false,
            None => self.advance(self.end),
        }
        true
    }

    /// A single character that could be taken for the start of a string:
    /// `\'` in a shell script, `{"}` in Tcl, `?"` in Ruby, `$"` in Erlang, `#\"` in Scheme.
    fn character(&mut self) -> bool {
        let lead: &[u8] = match self.lang.name {
            "Tcl" if self.rest().starts_with(b"{\"}") => b"{",
            "Shell" | "Tcl" | "Clojure" => b"\\",
            "PowerShell" => b"`",
            "Ruby" | "Crystal" | "Elixir" if !self.after_value() && self.at(self.i) == b'?' => b"?",
            "Ruby" | "Perl" if matches!(self.at(self.i + 1), b'"' | b'\'' | b'`') => b"$",
            "Erlang" => b"$",
            "Lisp" if self.at(self.i) == b'?' => b"?",
            "Lisp" => b"#\\",
            _ => return false,
        };
        if !self.rest().starts_with(lead) {
            return false;
        }
        let mut at = self.i + lead.len();
        at += usize::from(!lead.ends_with(b"\\") && self.at(at) == b'\\');
        let found = self.at(at).is_ascii_punctuation();
        if found {
            self.i = at + 1;
        }
        found
    }

    fn string(&mut self, c: u8) -> bool {
        let lang = self.lang;
        match c {
            b'"' | b'\'' if self.triple(c) => true,
            // Tcl: in `{^"([^"]*)"$}` the quotes are ordinary characters.
            b'"' if lang.name == "Tcl"
                && self.i > 0
                && (self.b[self.i - 1].is_ascii_alphanumeric() || b"[^)]*+?.'_".contains(&self.b[self.i - 1])) =>
            {
                self.i += 1;
                true
            }
            b'"' => {
                self.quoted(self.i + 1, b'"', lang.has(MULTILINE), true);
                true
            }
            b'\'' => match lang.single {
                Single::Str => {
                    self.quoted(self.i + 1, b'\'', lang.has(MULTILINE), false);
                    true
                }
                Single::Char => {
                    self.char_literal();
                    true
                }
                // `x'` and `x{1}'` turn a matrix around.
                Single::Nothing
                    if lang.name == "MATLAB" && !self.after_value() && !(self.i > 0 && b"}'.".contains(&self.b[self.i - 1])) =>
                {
                    self.quoted(self.i + 1, b'\'', false, false);
                    true
                }
                Single::Nothing => {
                    self.i += 1;
                    true
                }
            },
            b'`' if lang.has(TEMPLATE) => {
                let from = self.i + 1;
                let (to, code) = self.template_end(from);
                self.push_with_code(from, to, to + 1, &code);
                true
            }
            b'`' if lang.has(BACKTICK_RAW) => {
                let from = self.i + 1;
                let to = self.find(from, b"`").unwrap_or(self.end);
                self.push(Kind::Str, from, to, to + 1);
                true
            }
            // A command: `ls #{path}`. In `def `(command)` it is a name.
            b'`' if matches!(lang.name, "Ruby" | "Crystal" | "Perl" | "PHP" | "Julia" | "CoffeeScript") && !self.after_def() => {
                self.quoted(self.i + 1, b'`', true, true);
                true
            }
            b'[' if lang.has(LONG_BRACKET) => {
                let Some((from, to, next)) = self.long_bracket(self.i) else { return false };
                self.push(Kind::Str, from, to, next);
                true
            }
            b'@' if lang.has(VERBATIM) && self.at(self.i + 1) == b'"' => {
                let from = self.i + 2;
                let to = self.doubled_end(from, b'"', true);
                self.push(Kind::Str, from, to, to + 1);
                true
            }
            b'\\' if lang.name == "Zig" && self.at(self.i + 1) == b'\\' => {
                let to = self.line_end(self.i);
                self.push(Kind::Str, self.i + 2, to, to);
                true
            }
            b'@' if lang.name == "PowerShell" && matches!(self.at(self.i + 1), b'"' | b'\'') => self.here_string(),
            b'{' if lang.name == "OCaml" => {
                // `{|text|}` and `{id|text|id}`
                let size = self.rest()[1..].iter().take_while(|c| c.is_ascii_lowercase() || **c == b'_').count();
                let bar = self.i + 1 + size;
                self.at(bar) == b'|' && self.enclosed(bar + 1, &[b"|", &self.b[self.i + 1..bar], b"}"].concat())
            }
            b'#' if lang.name == "Swift" => {
                // `#"text"#`
                let from = self.i + self.rest().iter().take(MOST_MARKS).take_while(|c| **c == b'#').count();
                let quotes = self.b[from..self.end].iter().take_while(|c| **c == b'"').count().min(3);
                let quotes = if quotes == 2 { 1 } else { quotes };
                quotes > 0 && self.enclosed(from + quotes, &[&self.b[from..from + quotes], &self.b[self.i..from]].concat())
            }
            b'/' if lang.name == "CoffeeScript" && self.rest().starts_with(b"///") => {
                let from = self.i + 3;
                let to = self.find(from, b"///").unwrap_or(self.end);
                self.push(Kind::Regex, from, to, self.letters_from(to + 3));
                true
            }
            b'/' if lang.has(REGEX) && self.regex_allowed() => self.regex(),
            b'/' if lang.name == "Haxe" && self.i > 0 && self.b[self.i - 1] == b'~' => self.regex(),
            b'<' if lang.has(HEREDOC) && self.at(self.i + 1) == b'<' => self.heredoc(),
            b'%' if lang.has(PERCENT) => self.percent(),
            b'~' if lang.has(SIGIL) => self.sigil(),
            _ => false,
        }
    }

    /// Is this the name of a method, as in `def +`, `:+` and `x.+`?
    fn after_def(&self) -> bool {
        match self.b[..self.i] {
            _ if !matches!(self.lang.name, "Ruby" | "Crystal") => false,
            [.., b'.'] | [b':'] => true,
            // `{a:`ls`}` has a key and a command.
            [.., before, b':'] => !before.is_ascii_alphanumeric() && !b"_\"')]}".contains(&before),
            _ => self.b[..self.i].trim_ascii_end().ends_with(b"def"),
        }
    }

    /// A string without escapes, if it ends somewhere.
    fn enclosed(&mut self, from: usize, close: &[u8]) -> bool {
        let to = if self.gave_up() { None } else { self.find(from, close) };
        match to {
            Some(to) => self.push(Kind::Str, from, to, to + close.len()),
            None => self.wasted += self.end.saturating_sub(from),
        }
        to.is_some()
    }

    fn triple(&mut self, c: u8) -> bool {
        let flag = if c == b'"' { TRIPLE_DQ } else { TRIPLE_SQ };
        if !self.lang.has(flag) || !self.rest().starts_with(&[c; 3]) {
            return false;
        }
        // C# takes more, if the text has three of them.
        let more = self.rest()[3..].iter().take(MOST_MARKS).take_while(|q| **q == c && self.lang.name == "C#").count();
        let marker = vec![c; 3 + more];
        let from = self.i + marker.len();
        let raw = matches!(self.lang.name, "Kotlin" | "Scala" | "C#" | "F#" | "Nim" | "Vala" | "Erlang")
            || (self.lang.name == "Dart" && self.i > 0 && self.b[self.i - 1] == b'r');
        let mut to = from;
        loop {
            match self.find(to, &marker) {
                None => {
                    to = self.end;
                    break;
                }
                Some(p) if !raw && p > from && self.b[p - 1] == b'\\' && !self.escaped_backslash(from, p) => to = p + 1,
                Some(p) => {
                    to = p;
                    break;
                }
            }
        }
        // `"""say "hi""""`: the last three close it.
        while self.at(to + marker.len()) == c {
            to += 1;
        }
        let kind = if self.lang.has(DOCSTRING) && self.starts_statement() { Kind::Comment } else { Kind::Str };
        self.push(kind, from, to, to + marker.len());
        true
    }

    /// Is the backslash just before `p` itself escaped?
    fn escaped_backslash(&self, from: usize, p: usize) -> bool {
        self.b[from..p].iter().rev().take_while(|&&c| c == b'\\').count() % 2 == 0
    }

    /// Is this position the start of a statement? Used to recognise docstrings.
    fn starts_statement(&self) -> bool {
        self.open == 0 && self.out.last().is_none_or(|t| t.line < self.line || t.kind == Kind::Comment)
    }

    fn quoted(&mut self, from: usize, quote: u8, multiline: bool, interpolate: bool) {
        if self.lang.has(DOUBLED) {
            let to = self.doubled_end(from, quote, multiline);
            self.push(Kind::Str, from, to, to + 1);
            return;
        }
        let openers: &[&[u8]] = match () {
            () if !interpolate => &[],
            () if self.lang.has(INTERP_HASH) => &[b"#{"],
            () if self.lang.has(INTERP_DOLLAR) => &[b"${"],
            () if self.lang.has(INTERP_SWIFT) => &[b"\\("],
            () if matches!(self.lang.name, "Shell" | "PowerShell") => &[b"${", b"$("],
            () => &[],
        };
        let escape = match self.lang.name {
            "PowerShell" if interpolate => Some(b'`'),
            "PowerShell" => None,
            // Only `$'…'` knows escapes.
            "Shell" if quote == b'\'' && (from < 2 || self.b[from - 2] != b'$') => None,
            // `r"C:\"`
            "Dart" | "D" if from > 1 && self.b[from - 2] == b'r' => None,
            _ => Some(b'\\'),
        };
        let mut code = Vec::new();
        let mut i = from;
        while i < self.end {
            let c = self.b[i];
            if c == quote {
                break;
            }
            if c == b'\n' && !multiline {
                break;
            }
            if openers.iter().any(|o| self.b[i..self.end].starts_with(o)) {
                let inner = i + 2;
                if let Some(close) = self.code_end(inner, multiline) {
                    code.push((inner, close));
                    i = close + 1;
                    continue;
                }
            }
            // An escaped line break continues the string, also in a file from Windows.
            i += match () {
                () if Some(c) != escape => 1,
                // Haskell goes on after a second backslash.
                () if self.lang.name == "Haskell" => 2 + self.b[i + 1..self.end].iter().take_while(|c| c.is_ascii_whitespace()).count(),
                () if self.at(i + 1) == b'\r' && self.at(i + 2) == b'\n' => 3,
                () => 2,
            };
        }
        let to = i.min(self.end);
        let next = if self.at(to) == quote { to + 1 } else { to };
        self.push_with_code(from, to, next, &code);
    }

    /// PowerShell `@"` and `@'`. The text starts on the next line, and only a line that starts with `"@` ends it.
    fn here_string(&mut self) -> bool {
        let blank = self.rest()[2..].iter().take_while(|c| matches!(c, b' ' | b'\t' | b'\r')).count();
        let from = self.i + 2 + blank;
        if self.at(from) != b'\n' {
            return false;
        }
        let close = [b'\n', self.b[self.i + 1], b'@'];
        let to = self.find(from, &close).unwrap_or(self.end);
        self.push(Kind::Str, from + 1, to, to + close.len());
        true
    }

    fn doubled_end(&self, from: usize, quote: u8, multiline: bool) -> usize {
        let mut i = from;
        while i < self.end {
            if self.b[i] == quote {
                if self.at(i + 1) != quote {
                    return i;
                }
                i += 1;
            } else if self.escapes && self.b[i] == b'\\' {
                i += 1;
            } else if self.b[i] == b'\n' && !multiline {
                return i;
            }
            i += 1;
        }
        self.end
    }

    /// End of interpolated code that started at `from`: the bracket that closes it.
    /// Gives up at the end of the line, or after a while.
    fn code_end(&mut self, from: usize, multiline: bool) -> Option<usize> {
        if self.gave_up() {
            return None;
        }
        let limit = self.end.min(from + 2000);
        let mut depth = 0u32;
        let mut quote = 0u8;
        let mut i = from;
        while i < limit {
            let c = self.b[i];
            match c {
                b'\n' if !multiline => break,
                b'\\' => i += 1,
                _ if quote != 0 => {
                    if c == quote {
                        quote = 0;
                    }
                }
                b'"' | b'\'' => quote = c,
                b'/' => i = self.regex_end(from, i).unwrap_or(i),
                b'{' | b'(' | b'[' => depth += 1,
                b'}' | b')' | b']' if depth == 0 => return Some(i),
                b'}' | b')' | b']' => depth -= 1,
                _ => {}
            }
            i += 1;
        }
        self.wasted += i.saturating_sub(from);
        None
    }

    /// In code that is embedded in a string: the end of the regex that starts at `at`, because it can hold quotes and braces.
    fn regex_end(&self, from: usize, at: usize) -> Option<usize> {
        let before = self.b[from..at].iter().rev().take(9).find(|c| **c != b' ').unwrap_or(&b'(');
        if !self.lang.has(REGEX) || !b"(,=:[!&|?{};".contains(before) || matches!(self.at(at + 1), b'/' | b'*') {
            return None;
        }
        let mut class = false;
        let mut i = at + 1;
        while i < self.end.min(at + 200) {
            match self.b[i] {
                b'\n' => return None,
                b'\\' => i += 1,
                b'[' => class = true,
                b']' => class = false,
                b'/' if !class => return Some(i),
                _ => {}
            }
            i += 1;
        }
        None
    }

    /// Records a string and then lexes the code embedded in it.
    fn push_with_code(&mut self, from: usize, to: usize, next: usize, code: &[(usize, usize)]) {
        let (mut line, mut counted) = (self.line, self.i);
        self.push(Kind::Str, from, to, next);
        if self.depth >= MAX_DEPTH {
            return;
        }
        let saved = (self.i, self.end, self.line);
        for &(a, b) in code {
            if a >= b || b > saved.1 {
                continue;
            }
            line += self.b[counted..a].iter().filter(|&&c| c == b'\n').count() as u32;
            counted = a;
            self.line = line;
            (self.i, self.end) = (a, b);
            self.depth += 1;
            self.run();
            self.depth -= 1;
            self.end = saved.1;
        }
        (self.i, self.end, self.line) = saved;
    }

    /// Finds the end of a template literal and the code ranges directly inside it.
    fn template_end(&self, from: usize) -> (usize, Vec<(usize, usize)>) {
        // Each entry is the brace depth inside one `${`. Nested templates push `None`.
        let mut stack: Vec<Option<u32>> = Vec::new();
        let mut code = Vec::new();
        let mut code_start = 0;
        let mut i = from;
        while i < self.end {
            let c = self.b[i];
            match stack.last_mut() {
                // In template text.
                None | Some(None) => match c {
                    b'\\' => i += 1,
                    b'`' => {
                        if stack.pop().is_none() {
                            return (i, code);
                        }
                    }
                    b'$' if self.at(i + 1) == b'{' => {
                        if stack.is_empty() {
                            code_start = i + 2;
                        }
                        stack.push(Some(0));
                        i += 1;
                    }
                    _ => {}
                },
                // In code.
                Some(Some(depth)) => match c {
                    b'{' => *depth += 1,
                    b'}' if *depth == 0 => {
                        stack.pop();
                        if stack.is_empty() {
                            code.push((code_start, i));
                        }
                    }
                    b'}' => *depth -= 1,
                    b'`' => stack.push(None),
                    // As inside the string below. Otherwise each quote of `'\'\'\'…` looks for the end again.
                    b'\\' => i += 1,
                    b'"' | b'\'' => {
                        // Skip a plain string, which may contain braces.
                        let mut j = i + 1;
                        while j < self.end && self.b[j] != c && self.b[j] != b'\n' {
                            j += if self.b[j] == b'\\' { 2 } else { 1 };
                        }
                        if self.at(j) == c {
                            i = j;
                        }
                    }
                    b'/' if self.at(i + 1) == b'/' => i = self.line_end(i),
                    b'/' if self.at(i + 1) == b'*' => i = self.find(i + 2, b"*/").map_or(self.end, |at| at + 1),
                    b'/' => i = self.regex_end(from, i).unwrap_or(i),
                    _ => {}
                },
            }
            i += 1;
        }
        (self.end, code)
    }

    /// `'a'`, `'\n'`, `'\u{1F600}'`. Anything else is a lifetime, a label or a type variable.
    fn char_literal(&mut self) {
        let from = self.i + 1;
        if self.at(from) == b'\\' {
            let limit = self.end.min(from + 14);
            let mut i = from + 2;
            while i < limit && self.b[i] != b'\'' && self.b[i] != b'\n' {
                i += 1;
            }
            if i < limit && self.b[i] == b'\'' {
                self.push(Kind::Str, from, i, i + 1);
                return;
            }
        } else if from < self.end {
            let len = match self.b[from] {
                0xF0.. => 4,
                0xE0.. => 3,
                0xC0.. => 2,
                _ => 1,
            };
            if self.at(from + len) == b'\'' && self.b[from] != b'\'' && self.b[from] != b'\n' {
                self.push(Kind::Str, from, from + len, from + len + 1);
                return;
            }
        }
        self.i += 1;
    }

    fn regex_allowed(&self) -> bool {
        let Some(last) = self.out.last() else { return true };
        let text = &self.b[last.start as usize..last.end as usize];
        match last.kind {
            // Perl's `//` operator reads as two slashes.
            // In Ruby and CoffeeScript a line ends a statement.
            Kind::Punct if matches!(text, b")" | b"]") && last.line < self.line && self.lang.blocks != crate::lang::Blocks::Braces => {
                self.at(self.i + 1) != b' '
            }
            Kind::Punct if text == b")" => self.after_condition,
            // A statement of its own, below a block.
            Kind::Punct if text == b"}" && last.line < self.line => self.at(self.i + 1) != b' ',
            Kind::Punct => !matches!(text, b"]" | b"}" | b"<" | b"++" | b"--" | b"/"),
            Kind::Ident if BEFORE_REGEX.contains(&text) => true,
            Kind::Ident if self.lang.has(PERL_QUOTES) => matches!(text, b"split" | b"grep" | b"map"),
            // Ruby and CoffeeScript allow `split /x/`: a space before, none after.
            Kind::Ident => {
                self.lang.blocks != crate::lang::Blocks::Braces
                    && self.i > 0
                    && self.b[self.i - 1] == b' '
                    && !matches!(self.at(self.i + 1), b' ' | b'=')
            }
            Kind::Comment => true,
            _ => false,
        }
    }

    fn regex(&mut self) -> bool {
        if self.gave_up() {
            return false;
        }
        let from = self.i + 1;
        let mut class = false;
        let mut i = from;
        while i < self.end {
            match self.b[i] {
                b'\n' => break,
                b'\\' if self.at(i + 1) != b'\n' => i += 1,
                b'[' => class = true,
                b']' => class = false,
                b'/' if !class => break,
                _ => {}
            }
            i += 1;
        }
        if i >= self.end || i == from || self.b[i] == b'\n' {
            self.wasted += i.saturating_sub(from);
            return false;
        }
        let mut next = i + 1;
        while self.at(next).is_ascii_alphabetic() {
            next += 1;
        }
        self.push(Kind::Regex, from, i, next);
        true
    }

    /// `<<EOF`, `<<-EOF`, `<<~EOF`, `<<"EOF"`, PHP `<<<EOF`. The text starts on the next line.
    fn heredoc(&mut self) -> bool {
        if self.gave_up() {
            return false;
        }
        let mut i = self.i + 2;
        let (php, shell) = (self.lang.name == "PHP", self.lang.name == "Shell");
        if (self.at(i) == b'<') != php {
            return false;
        }
        i += usize::from(php);
        let indented = matches!(self.at(i), b'-' | b'~');
        i += usize::from(indented);
        let blank = self.b[i.min(self.end)..self.end].iter().take_while(|c| **c == b' ').count();
        if php || shell || self.lang.name == "Perl" && matches!(self.at(i + blank), b'"' | b'\'') {
            i += blank;
        }
        let quote = matches!(self.at(i), b'"' | b'\'').then(|| self.at(i));
        i += usize::from(quote.is_some() || shell && self.at(i) == b'\\');
        let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || shell && !c.is_ascii_whitespace() && !b"|&;()<>".contains(&c);
        let size = self.b[i.min(self.end)..self.end].iter().take_while(|c| quote.map_or(word(**c), |q| **c != q && **c != b'\n')).count();
        let tag = &self.b[i.min(self.end)..][..size];
        // `c << D` is a shift, except in a shell script. A tag is quoted, marked with - or ~, or in capitals and glued on.
        let plausible = !tag.is_empty()
            && !tag[0].is_ascii_digit()
            && (quote.is_some() || indented || php || shell || tag.iter().all(|c| c.is_ascii_uppercase() || *c == b'_'));
        if !plausible {
            return false;
        }
        i += size + usize::from(quote.is_some());
        let from = self.line_end(self.texts.last().map_or(i, |t| t.2)) + 1;
        let mut at = from;
        while at < self.end {
            let to = self.line_end(at);
            let line = self.b[at..to].trim_ascii_start();
            let after = line.strip_prefix(tag);
            // In PHP, code can follow: `EOT);`
            let closes =
                |rest: &[u8]| if php { !rest.first().is_some_and(|c| word(*c)) } else { matches!(rest.trim_ascii_end(), b"" | b";") };
            if let Some(rest) = after.filter(|rest| closes(rest)) {
                self.texts.push((from, at, to - rest.len()));
                self.advance(i);
                return true;
            }
            at = to + 1;
        }
        // No closing tag, so it was not a heredoc.
        self.wasted += self.end - self.i;
        false
    }

    /// The content between the bracket or other mark at `open` and the one that closes it.
    /// Brackets nest, backslashes escape.
    fn delimited(&mut self, open: usize) -> Option<(usize, usize)> {
        if self.gave_up() {
            return None;
        }
        let first = self.at(open);
        let last = match first {
            b'(' => b')',
            b'[' => b']',
            b'{' => b'}',
            b'<' => b'>',
            _ => first,
        };
        let from = open + 1;
        let mut depth = 0usize;
        let mut i = from;
        while i < self.end {
            let c = self.b[i];
            if c == b'\\' {
                i += 1;
            } else if c == last {
                if depth == 0 {
                    return Some((from, i));
                }
                depth -= 1;
            } else if c == first {
                depth += 1;
            }
            i += 1;
        }
        self.wasted += self.end.saturating_sub(open);
        None
    }

    fn letters_from(&self, mut i: usize) -> usize {
        while self.at(i).is_ascii_alphabetic() {
            i += 1;
        }
        i
    }

    /// Does the last token end a value, so that an operator is expected here?
    fn after_operand(&self) -> bool {
        self.out.last().is_some_and(|t| {
            let text = &self.b[t.start as usize..t.end as usize];
            match t.kind {
                Kind::Punct => matches!(text, b")" | b"]" | b"}"),
                Kind::Ident => !BEFORE_REGEX.contains(&text),
                Kind::Comment => false,
                _ => true,
            }
        })
    }

    /// Ruby `%w(a b)`, `%r{x}`, `%(text)`. In `x % y` and `x %(1)` it is an operator.
    fn percent(&mut self) -> bool {
        let letter = self.at(self.i + 1);
        let marked = b"rwWiIqQxs".contains(&letter);
        let open = self.i + 1 + usize::from(marked);
        let plausible = match self.at(open) {
            b'(' | b'[' | b'{' | b'<' | b'|' => true,
            b'/' | b'!' | b'#' | b'@' | b'"' | b'\'' | b'^' | b'~' | b'-' => marked,
            _ => false,
        };
        let spaced = self.i > 0 && self.b[self.i - 1].is_ascii_whitespace();
        if !plausible || (self.after_operand() && !(marked && spaced)) {
            return false;
        }
        let Some((from, to)) = self.delimited(open) else { return false };
        if letter == b'r' && marked {
            self.push(Kind::Regex, from, to, self.letters_from(to + 1));
        } else {
            self.push(Kind::Str, from, to, to + 1);
        }
        true
    }

    /// Elixir `~r/x/i`, `~s(text)`, `~w[a b]a`, `~S"""…"""`.
    fn sigil(&mut self) -> bool {
        let open = self.letters_from(self.i + 1);
        if open == self.i + 1 || !matches!(self.at(open), b'/' | b'|' | b'"' | b'\'' | b'(' | b'[' | b'{' | b'<') {
            return false;
        }
        let kind = if matches!(self.at(self.i + 1), b'r' | b'R') { Kind::Regex } else { Kind::Str };
        let quotes = [self.at(open); 3];
        if matches!(quotes[0], b'"' | b'\'') && self.b[open..self.end].starts_with(&quotes) {
            let to = self.find(open + 3, &quotes).unwrap_or(self.end);
            self.push(kind, open + 3, to, to + 3);
            return true;
        }
        let Some((from, to)) = self.delimited(open) else { return false };
        self.push(kind, from, to, self.letters_from(to + 1));
        true
    }

    /// Perl `q{…}`, `qw(…)`, `m/…/`, `s/…/…/`. The word is `from..at`.
    fn perl_quote(&mut self, from: usize, at: usize) -> bool {
        let word = &self.b[from..at];
        let kind = match word {
            b"qr" | b"m" | b"s" => Kind::Regex,
            b"q" | b"qq" | b"qw" | b"qx" | b"tr" | b"y" => Kind::Str,
            _ => return false,
        };
        let two = matches!(word, b"s" | b"tr" | b"y");
        // `$h{s}`, `->y(…)`, `sub m {`, `%q`
        let last = self.out.last().map_or(&b""[..], |t| &self.b[t.start as usize..t.end as usize]);
        if matches!(last, b"->" | b"sub" | b"&" | b"%" | b"@" | b"::") {
            return false;
        }
        let mut open = at;
        while self.at(open) == b' ' {
            open += 1;
        }
        let mark = self.at(open);
        let bracket = matches!(mark, b'(' | b'[' | b'{' | b'<');
        let glued = open == at
            && mark.is_ascii_punctuation()
            && !matches!(mark, b',' | b';' | b')' | b'=' | b'}' | b']' | b'>' | b'-' | b'_' | b':');
        if !bracket && !glued {
            return false;
        }
        let Some((a, b)) = self.delimited(open) else { return false };
        let mut second = None;
        let mut next = b + 1;
        if two {
            let mut reopen = b;
            if bracket {
                reopen += 1;
                while self.at(reopen).is_ascii_whitespace() {
                    reopen += 1;
                }
            }
            let Some((c, d)) = self.delimited(reopen) else { return false };
            second = Some((c, d));
            next = d + 1;
        }
        let next = self.letters_from(next);
        self.push(kind, a, b, second.map_or(next, |s| s.0));
        if let Some((c, d)) = second {
            self.push(Kind::Str, c, d, next);
        }
        true
    }

    // ---- numbers, names, punctuation ----

    fn number(&mut self, c: u8) -> bool {
        let from = self.i;
        let dot = c == b'.' && self.at(from + 1).is_ascii_digit() && !self.after_value();
        if !c.is_ascii_digit() && !dot {
            return false;
        }
        let radix = c == b'0' && matches!(self.at(from + 1), b'x' | b'X' | b'b' | b'B' | b'o' | b'O');
        let mut i = from;
        let mut seen_dot = false;
        while i < self.end {
            let c = self.b[i];
            let next = self.at(i + 1);
            let ok = match c {
                b'.' => !seen_dot && !radix && next.is_ascii_digit() && !self.after_dot(from),
                b'+' | b'-' => !radix && i > from && matches!(self.b[i - 1], b'e' | b'E') && next.is_ascii_digit(),
                b'\'' => self.lang.has(CPP) && next.is_ascii_hexdigit(),
                _ => c.is_ascii_alphanumeric() || c == b'_',
            };
            if !ok {
                break;
            }
            seen_dot |= c == b'.';
            i += 1;
        }
        self.push(Kind::Num, from, i, i);
        true
    }

    /// `x.0` is a field, `(…).5` does not occur, `[.5]` is a number.
    fn after_value(&self) -> bool {
        self.i > 0 && (self.b[self.i - 1].is_ascii_alphanumeric() || matches!(self.b[self.i - 1], b')' | b']' | b'_'))
    }

    /// In `x.0.1` neither part is a decimal.
    fn after_dot(&self, from: usize) -> bool {
        from > 0 && self.b[from - 1] == b'.'
    }

    fn ident(&mut self, c: u8) -> bool {
        let lang = self.lang;
        let lisp = lang.has(LISP);
        let starts = |c: u8| c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c >= 0x80;
        if !starts(c) && !(lisp && matches!(c, b'*' | b'+' | b'-' | b'<' | b'>' | b'!' | b'?' | b'=' | b'/')) {
            return false;
        }
        let from = self.i;
        let mut i = from + 1;
        while i < self.end {
            let c = self.b[i];
            let ok = starts(c)
                || c.is_ascii_digit()
                || (lang.has(PRIMES) && c == b'\'')
                || (lisp && matches!(c, b'*' | b'+' | b'-' | b'<' | b'>' | b'!' | b'?' | b'=' | b'/'));
            if !ok {
                break;
            }
            i += 1;
        }
        if lang.has(BANG) && matches!(self.at(i), b'?' | b'!') && self.at(i + 1) != b'=' {
            i += 1;
        }
        if lang.has(PERL_QUOTES) && i - from <= 2 && self.perl_quote(from, i) {
            return true;
        }
        if (self.at(i) == b'"' || self.at(i) == b'\'' || self.at(i) == b'#') && self.string_prefix(from, i) {
            return true;
        }
        self.push(Kind::Ident, from, i, i);
        true
    }

    /// `r"…"`, `b'…'`, `f"""…"""`, `R"x(…)x"`, `r#"…"#`: the letters belong to the string.
    fn string_prefix(&mut self, from: usize, at: usize) -> bool {
        let lang = self.lang;
        let prefix = &self.b[from..at];
        let quote = self.at(at);
        if lang.has(RUST_RAW) && matches!(prefix, b"r" | b"br" | b"cr") {
            let mut hashes = 0;
            while self.at(at + hashes) == b'#' {
                hashes += 1;
            }
            if self.at(at + hashes) != b'"' {
                return false;
            }
            let mut close = vec![b'"'];
            close.extend(std::iter::repeat_n(b'#', hashes));
            let start = at + hashes + 1;
            let to = self.find(start, &close).unwrap_or(self.end);
            self.push(Kind::Str, start, to, to + close.len());
            return true;
        }
        if quote == b'#' {
            return false;
        }
        if lang.name == "R" && matches!(prefix, b"r" | b"R") {
            let dashes = self.b[at + 1..self.end].iter().take_while(|c| **c == b'-').count();
            let open = at + 1 + dashes;
            let close = match self.at(open) {
                b'(' => b')',
                b'[' => b']',
                b'{' => b'}',
                _ => return false,
            };
            let close = [&[close], &self.b[at + 1..open], &[quote]].concat();
            let to = self.find(open + 1, &close).unwrap_or(self.end);
            self.push(Kind::Str, open + 1, to, to + close.len());
            return true;
        }
        if lang.has(CPP) && quote == b'"' && matches!(prefix, b"R" | b"LR" | b"uR" | b"UR" | b"u8R") {
            let start = at + 1;
            // The delimiter between the quote and the bracket is at most 16 characters.
            let Some(paren) = (start..self.end.min(start + 17)).find(|&p| self.b[p] == b'(') else { return false };
            let mut close = vec![b')'];
            close.extend_from_slice(&self.b[start..paren]);
            close.push(b'"');
            let to = self.find(paren + 1, &close).unwrap_or(self.end);
            self.push(Kind::Str, paren + 1, to, to + close.len());
            return true;
        }
        let known = prefix.len() <= 2
            && match lang.name {
                "Python" | "GDScript" => prefix.iter().all(|c| b"rRbBuUfFtT".contains(c)),
                "Rust" => matches!(prefix, b"b" | b"c"),
                "C" | "C++" | "Objective-C" => matches!(prefix, b"L" | b"u" | b"U" | b"u8"),
                "Dart" | "D" | "Julia" => prefix == b"r",
                "Scala" => matches!(prefix, b"s" | b"f"),
                _ => false,
            };
        if !known || (quote == b'\'' && lang.single == Single::Nothing) {
            return false;
        }
        // Continue as an ordinary string from the quote.
        let statement = self.starts_statement();
        self.i = at;
        if statement && self.triple(quote) {
            return true;
        }
        self.string(quote)
    }

    fn punct(&mut self, c: u8) {
        match c {
            b'(' | b'[' | b'{' => self.open += 1,
            b')' | b']' | b'}' => self.open = self.open.saturating_sub(1),
            _ => {}
        }
        if c == b'(' {
            let last = self.out.last().map_or(&b""[..], |t| &self.b[t.start as usize..t.end as usize]);
            self.conditions.push(matches!(last, b"if" | b"for" | b"while"));
        } else if c == b')' {
            self.after_condition = self.conditions.pop().unwrap_or(false);
        }
        let len = OPERATORS.iter().find(|op| self.rest().starts_with(op)).map_or(1, |op| op.len());
        self.push(Kind::Punct, self.i, self.i + len, self.i + len);
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    let (&first, rest) = needle.split_first()?;
    let mut from = 0;
    while let Some(p) = haystack[from..].iter().position(|&c| c == first) {
        let at = from + p;
        if haystack[at + 1..].starts_with(rest) {
            return Some(at);
        }
        from = at + 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{LANGS, by_name};

    fn all(lang: &str, src: &str) -> Vec<(Kind, String)> {
        lex(src, by_name(lang).unwrap()).iter().map(|t| (t.kind, t.text(src).to_string())).collect()
    }

    fn only(lang: &str, src: &str, kind: Kind) -> Vec<String> {
        all(lang, src).into_iter().filter(|t| t.0 == kind).map(|t| t.1).collect()
    }

    /// Every kind of string, comment and number, token by token. After a change on purpose, write the
    /// file again and read what is different: `UPDATE=1 cargo test every_language && git diff tests`
    #[test]
    fn every_language_reads_as_before() {
        let mut out = String::new();
        for sample in include_str!("../tests/fixtures/lexer.txt").split("==> ").skip(1) {
            let (file, src) = sample.split_once('\n').unwrap();
            let lang = crate::lang::detect(file, src).unwrap();
            out += &format!("==> {file}: {}", lang.name);
            let mut line = 0;
            for t in lex(src, lang) {
                let sep = if t.line == line { " ".into() } else { format!("\n{}: ", t.line) };
                line = t.line;
                let text = t.text(src).replace('\n', "⏎");
                out += &match t.kind {
                    Kind::Ident | Kind::Punct => format!("{sep}{text}"),
                    kind => format!("{sep}{kind:?}‹{text}›"),
                };
            }
            out += "\n";
        }
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/lexer.out");
        if std::env::var_os("UPDATE").is_some() {
            std::fs::write(path, &out).unwrap();
        }
        assert_eq!(out, std::fs::read_to_string(path).unwrap());
    }

    #[test]
    fn c_basics() {
        let src = "int x = 0x1F; // note\n/* block */ char c = '\\''; char *s = \"a\\\"b\";";
        assert_eq!(only("C", src, Kind::Num), ["0x1F"]);
        assert_eq!(only("C", src, Kind::Str), ["\\'", "a\\\"b"]);
        assert_eq!(only("C", src, Kind::Comment), [" note", " block "]);
        assert_eq!(only("C", src, Kind::Ident), ["int", "x", "char", "c", "char", "s"]);
    }

    #[test]
    fn operators_are_read_whole() {
        let src = "a >>= b === c && d->e ... f => g";
        assert_eq!(only("JavaScript", src, Kind::Punct), [">>=", "===", "&&", "->", "...", "=>"]);
    }

    #[test]
    fn numbers_stop_where_they_should() {
        assert_eq!(only("Rust", "0..10 1.5e-3 1_000u32 x.0", Kind::Num), ["0", "10", "1.5e-3", "1_000u32", "0"]);
        assert_eq!(only("Python", "1.real .5 3.", Kind::Num), ["1", ".5", "3"]);
        assert_eq!(only("C++", "1'000'000 0xFF", Kind::Num), ["1'000'000", "0xFF"]);
    }

    #[test]
    fn javascript_regex_is_not_division() {
        let src = "a / b / c; x = /ab+c[/]\\/d/gi.test(y); return /x/;";
        assert_eq!(only("JavaScript", src, Kind::Regex), ["ab+c[/]\\/d", "x"]);
        assert!(only("JavaScript", "(a + b) / 2 / c", Kind::Regex).is_empty());
        assert!(only("JavaScript", "x[0] / 2 / c", Kind::Regex).is_empty());
        assert!(only("JavaScript", "<b>x</b> and <i>y</i>", Kind::Regex).is_empty());
    }

    #[test]
    fn haxe_regex() {
        let src = "var r = ~/[a-z'\"]+\\/x/i; // note\nvar s = 'x'; var n = ~a / b;";
        assert_eq!(only("Haxe", src, Kind::Regex), ["[a-z'\"]+\\/x"]);
        assert_eq!(only("Haxe", src, Kind::Comment), [" note"]);
        assert_eq!(only("Haxe", src, Kind::Str), ["x"]);
    }

    #[test]
    fn powershell_text_blocks() {
        let src = "$a = @'\nIt's \"x\" # y\n'@\n$b = @\"  \n<# \"@ no\n\"@ # note\n$c = @('x', \"y\")";
        assert_eq!(only("PowerShell", src, Kind::Str), ["It's \"x\" # y", "<# \"@ no", "x", "y"]);
        assert_eq!(only("PowerShell", src, Kind::Comment), [" note"]);
        assert_eq!(only("PowerShell", "$a = @'\nnever closed", Kind::Str).len(), 1);
    }

    #[test]
    fn commands_in_backticks() {
        assert_eq!(only("Perl", "chomp(my @a = `ls 'x' $y*`); # note", Kind::Str), ["ls 'x' $y*"]);
        for lang in ["Ruby", "Crystal"] {
            let src = "x = `ls #{path} \"y`\nputs 'a' # note\n";
            assert_eq!(only(lang, src, Kind::Str)[0], "ls #{path} \"y", "{lang}");
            assert_eq!(only(lang, src, Kind::Ident), ["x", "path", "puts"], "{lang}");
            assert_eq!(only(lang, src, Kind::Comment), [" note"], "{lang}");
        }
    }

    #[test]
    fn a_backslash_continues_a_string_on_the_next_line() {
        for lang in ["C", "C++", "JavaScript", "Lua", "Python", "Haskell"] {
            for newline in ["\n", "\r\n"] {
                let src = format!("x = \"it's \\{newline}  \\two\"{newline}y = \"never closed{newline}z = 1");
                let strings = [format!("it's \\{newline}  \\two"), format!("never closed{}", newline.trim_end_matches('\n'))];
                assert_eq!(only(lang, &src, Kind::Str), strings, "{lang}");
                assert_eq!(only(lang, &src, Kind::Ident), ["x", "y", "z"], "{lang}");
            }
        }
    }

    #[test]
    fn zig_text_lines() {
        let src = "const a =\n    \\\\Don't \"stop\" // here\n    \\\\\n;\nconst b = '\\\\'; // note";
        assert_eq!(only("Zig", src, Kind::Str), ["Don't \"stop\" // here", "", "\\\\"]);
        assert_eq!(only("Zig", src, Kind::Comment), [" note"]);
    }

    #[test]
    fn crystal_heredoc() {
        let src = "a = <<-TEXT\n# no note\nTEXT\nb << c # note\n";
        assert_eq!(only("Crystal", src, Kind::Str), ["# no note\n"]);
        assert_eq!(only("Crystal", src, Kind::Comment), [" note"]);
    }

    #[test]
    fn tcl_comments_stand_where_a_command_does() {
        let src = "# one\nproc a {} { # two\n  after 10 ;# three\n  set c #fff\n  set d {#000}\n\t#four\n}";
        assert_eq!(only("Tcl", src, Kind::Comment), [" one", " two", " three", "four"]);
    }

    #[test]
    fn nim_documentation_blocks() {
        let src = "proc a =\n  ##[ one #[ two ]# ##[ three ]##\n  four ]##\n  #[ five ]#\n  ## six\n  echo 1";
        assert_eq!(only("Nim", src, Kind::Comment), [" one #[ two ]# ##[ three ]##\n  four ", " five ", "# six"]);
    }

    #[test]
    fn javascript_templates_keep_text_and_code() {
        let src = "`a ${f(`b ${c}`)} d` + e";
        assert_eq!(only("JavaScript", src, Kind::Str)[0], "a ${f(`b ${c}`)} d");
        assert_eq!(only("JavaScript", src, Kind::Ident), ["f", "c", "e"]);
    }

    #[test]
    fn rust_lifetimes_raw_strings_and_nested_comments() {
        let src = "fn f<'a>(x: &'a str) { let c = 'a'; r#\"x\"y\"#; b\"z\"; /* a /* b */ c */ 'outer: loop {} }";
        assert_eq!(only("Rust", src, Kind::Str), ["a", "x\"y", "z"]);
        assert_eq!(only("Rust", src, Kind::Comment), [" a /* b */ c "]);
        assert!(only("Rust", src, Kind::Ident).contains(&"loop".to_string()));
    }

    #[test]
    fn python_strings_and_docstrings() {
        let src = "def f(a):\n    \"\"\"Doc text.\n    More.\"\"\"\n    x = '''in\nline'''  # note\n    return rb'\\d' + f\"{a} b\"\n";
        assert_eq!(only("Python", src, Kind::Comment), ["Doc text.\n    More.", " note"]);
        assert_eq!(only("Python", src, Kind::Str), ["in\nline", "\\d", "{a} b"]);
    }

    #[test]
    fn python_docstring_rule_does_not_eat_arguments() {
        let src = "f(\n    \"\"\"not a doc\"\"\",\n    b)\nx = [\n  '''also not''',\n]\n";
        assert_eq!(only("Python", src, Kind::Str), ["not a doc", "also not"]);
    }

    #[test]
    fn cpp_raw_strings() {
        assert_eq!(only("C++", "auto s = R\"x(a)\"b)x\"; int y;", Kind::Str), ["a)\"b"]);
    }

    #[test]
    fn go_raw_strings_span_lines() {
        assert_eq!(only("Go", "s := `a\n\"b\\` + x", Kind::Str), ["a\n\"b\\"]);
    }

    #[test]
    fn csharp_verbatim_strings() {
        assert_eq!(only("C#", "x = @\"c:\\dir\\\"; y = @\"a\"\"b\";", Kind::Str), ["c:\\dir\\", "a\"\"b"]);
    }

    #[test]
    fn shell_hash_is_only_a_comment_after_space() {
        let src = "echo ${#arr} $# x#y # real\n";
        assert_eq!(only("Shell", src, Kind::Comment), [" real"]);
    }

    #[test]
    fn heredocs_are_one_string() {
        let src = "cat <<EOF\nline 'one\nEOF\necho done\n";
        assert_eq!(only("Shell", src, Kind::Str), ["line 'one\n"]);
        assert!(only("Shell", src, Kind::Ident).contains(&"done".to_string()));
        let src = "x = <<~SQL\n  select 1\n  SQL\ny = 2\n";
        assert_eq!(only("Ruby", src, Kind::Str), ["  select 1\n"]);
        assert_eq!(only("Ruby", "a << b\nc << D\nputs 'z'", Kind::Str), ["z"]);
        assert_eq!(only("Shell", "x=$((1 << n)); f 'z'", Kind::Str), ["z"]);
        assert_eq!(only("PHP", "<?php $a <<b; f('z');", Kind::Str), ["z"]);
    }

    /// The text starts on the next line, and what follows the mark is still code.
    #[test]
    fn heredocs_leave_the_rest_of_the_line() {
        for (lang, src, strings, names) in [
            ("Shell", "cat << 'EOF' | f \"$x\"\nit's\nEOF\ng", &["$x", "it's\n"][..], &["cat", "f", "g"][..]),
            ("Shell", "cat <<eof >&2\nit's\neof\ng", &["it's\n"], &["cat", "g"]),
            ("Shell", "cat <<\\EOF\nit's\nEOF\ng", &["it's\n"], &["cat", "g"]),
            ("Shell", "cat <<- \"EOF\"\n\tit's\n\tEOF\ng", &["\tit's\n"], &["cat", "g"]),
            ("Shell", "cat <<A - <<B\nit's\nA\nshe's\nB\ng", &["it's\n", "she's\n"], &["cat", "g"]),
            ("Ruby", "f(<<~A, x) do |y|\n  it's\nA\nend", &["  it's\n"], &["f", "x", "do", "y", "end"]),
            ("Ruby", "f(<<~A, <<~B)\n  it's\nA\n  she's\nB\ng", &["  it's\n", "  she's\n"], &["f", "g"]),
            ("Ruby", "f <<~A, 'a\nb'\nit's\nA\n", &["a\nb", "s\nA\n"], &["f", "it"]),
            ("Perl", "f(<< 'A', $x);\nit's\nA\ng;", &["it's\n"], &["f", "$x", "g"]),
            ("Perl", "f(<<\"END OF IT\", $x);\nit's\nEND OF IT\ng;", &["it's\n"], &["f", "$x", "g"]),
            ("PHP", "<?php f(<<<EOT\n  it's\n  EOT, $x); g();", &["  it's\n"], &["f", "$x", "g"]),
            ("PHP", "<?php f(<<<'EOT'\nEOTS don't\nEOT);\ng();", &["EOTS don't\n"], &["f", "g"]),
        ] {
            assert_eq!(only(lang, src, Kind::Str), strings, "{lang}: {src}");
            assert_eq!(only(lang, src, Kind::Ident), names, "{lang}: {src}");
        }
        let toks = lex("f(<<~A, <<~B)\na\nA\nb\nB\ng", by_name("Ruby").unwrap());
        let lines: Vec<(Kind, u32)> = toks.iter().filter(|t| t.kind != Kind::Punct).map(|t| (t.kind, t.line)).collect();
        assert_eq!(lines, [(Kind::Ident, 1), (Kind::Str, 2), (Kind::Str, 4), (Kind::Ident, 6)]);
    }

    #[test]
    fn lua_long_brackets() {
        let src = "--[[ c\n ]] x = [[ s ]] --[==[ y ]] ]==] z -- tail";
        assert_eq!(only("Lua", src, Kind::Comment), [" c\n ", " y ]] ", " tail"]);
        assert_eq!(only("Lua", src, Kind::Str), [" s "]);
        assert_eq!(only("Lua", "a[b[1]]", Kind::Num), ["1"]);
    }

    #[test]
    fn ruby_strings_regex_and_block_comments() {
        let src = "x = \"b#{c[\"k\"]}d\"\ny = s.split(/a\\/b/)\n=begin\nnote\n=end\nz = 4 / 2 / 1\n";
        assert_eq!(only("Ruby", src, Kind::Str)[0], "b#{c[\"k\"]}d");
        assert_eq!(only("Ruby", src, Kind::Regex), ["a\\/b"]);
        assert_eq!(only("Ruby", src, Kind::Comment), ["\nnote\n"]);
        assert_eq!(only("Ruby", "x\n=y\n", Kind::Ident), ["x", "y"]);
        assert_eq!(only("Ruby", "=end", Kind::Ident), ["end"]);
    }

    #[test]
    fn perl_documentation_ends_with_cut() {
        let src = "my $first =shift;\n=begin comment\n\nnote\n\n=end comment\n\n=cut\nmy $second = 1;\n=head1 NAME\n\ntool\n\n=cut\nmy $third = 2;\n";
        let names = only("Perl", src, Kind::Ident);
        assert!(["first", "shift", "second", "third"].iter().all(|n| names.iter().any(|m| m.trim_start_matches('$') == *n)), "{names:?}");
        assert_eq!(only("Perl", src, Kind::Comment), ["begin comment\n\nnote\n\n=end comment\n\n", "head1 NAME\n\ntool\n\n"]);
    }

    #[test]
    fn ruby_percent_literals() {
        let src = r#"a = %r/(["'])x/i; b = %w(x (y) z); c = x % 2; d = %q{it's}; e = %(don't #{f("g")}); h = n%w; i = x %(1)"#;
        assert_eq!(only("Ruby", src, Kind::Regex), ["([\"'])x"]);
        assert_eq!(only("Ruby", src, Kind::Str), ["x (y) z", "it's", "don't #{f(\"g\")}"]);
        assert_eq!(only("Ruby", src, Kind::Num), ["2", "1"]);
    }

    #[test]
    fn elixir_sigils() {
        let src = "a = ~r/don't/i; b = ~s(it's \"x\"); c = ~w[a b]a; d = ~~~1";
        assert_eq!(only("Elixir", src, Kind::Regex), ["don't"]);
        assert_eq!(only("Elixir", src, Kind::Str), ["it's \"x\"", "a b"]);
    }

    #[test]
    fn perl_quote_operators() {
        let src = "$x =~ s/'/\"/g; my @a = qw(a b); if ($y =~ m{^'(.*)$}x) { $h{s} = $h{y}{q}; } my %o = (q => 1); $z = q{it's}; tr/a-z/A-Z/; s{a'}{b}; $n = 4 / 2 / 1; split /,'/, $x;";
        assert_eq!(only("Perl", src, Kind::Regex), ["'", "^'(.*)$", "a'", ",'"]);
        assert_eq!(only("Perl", src, Kind::Str), ["\"", "a b", "it's", "a-z", "A-Z", "b"]);
        assert_eq!(only("Perl", src, Kind::Num), ["1", "4", "2", "1"]);
    }

    #[test]
    fn php_attributes_are_not_comments() {
        let src = "<?php #[Attr] function f() {} # note\n";
        assert_eq!(only("PHP", src, Kind::Comment), [" note"]);
        assert!(only("PHP", src, Kind::Ident).contains(&"Attr".to_string()));
        assert_eq!(only("Python", "x = 1 #[see y]\n", Kind::Comment), ["[see y]"]);
    }

    #[test]
    fn assembly_tells_numbers_from_comments() {
        let src = "mov r0, #41 @ first\nldr r1, #0x2f # second\n.type f, @function ; third\n";
        assert_eq!(only("Assembly", src, Kind::Comment), [" first", " second", " third"]);
        assert_eq!(only("Assembly", src, Kind::Num), ["41", "0x2f"]);
        assert!(only("Assembly", src, Kind::Ident).contains(&"function".to_string()));
    }

    #[test]
    fn haskell_primes_are_part_of_the_name() {
        assert_eq!(only("Haskell", "foldl' 'a' x -- c", Kind::Ident), ["foldl'", "x"]);
        assert_eq!(only("Haskell", "foldl' 'a' x -- c", Kind::Str), ["a"]);
        assert_eq!(only("Haskell", "f = \"one\\\n  \\\" ++ g \"two\"", Kind::Str), ["one\\\n  \\", "two"]);
    }

    #[test]
    fn lisp_names_keep_their_dashes() {
        let src = "(defun parse-link-label (x) 'quoted ; c\n \"s\")";
        assert_eq!(only("Lisp", src, Kind::Ident), ["defun", "parse-link-label", "x", "quoted"]);
        assert_eq!(only("Lisp", src, Kind::Comment), [" c"]);
    }

    #[test]
    fn sql_doubles_its_quotes() {
        assert_eq!(only("SQL", "select 'it''s' -- c", Kind::Str), ["it''s"]);
    }

    #[test]
    fn swift_and_kotlin_interpolation_may_contain_quotes() {
        assert_eq!(only("Swift", "let s = \"a \\(d[\"k\"]) b\"; x", Kind::Str)[0], "a \\(d[\"k\"]) b");
        assert_eq!(only("Kotlin", "val s = \"a ${m[\"k\"]} b\"; x", Kind::Str)[0], "a ${m[\"k\"]} b");
    }

    /// Without its end, a string must not swallow the rest of the file.
    #[test]
    fn a_line_break_ends_a_string_where_the_language_says_so() {
        let goes_on = |l: &&Lang| only(l.name, "x = \"one\ntwo\" + 1", Kind::Str) == ["one\ntwo"];
        let names: Vec<&str> = LANGS.iter().filter(goes_on).map(|l| l.name).collect();
        let want = "Rust PHP CoffeeScript Ruby Crystal Elixir Julia Perl Shell PowerShell Tcl R D Haxe SQL OCaml F# Erlang Clojure Lisp";
        assert_eq!(names.join(" "), want);
    }

    #[test]
    fn line_numbers_survive_multi_line_tokens() {
        let src = "/* a\nb */ x\n`c\nd` y\n";
        let toks = lex(src, by_name("JavaScript").unwrap());
        let lines: Vec<(String, u32)> = toks.iter().map(|t| (t.text(src).to_string(), t.line)).collect();
        assert_eq!(lines[0].1, 1);
        assert_eq!(lines[1], ("x".into(), 2));
        assert_eq!(lines[2].1, 3);
        assert_eq!(lines[3], ("y".into(), 4));
    }

    #[test]
    fn an_unterminated_string_stops_at_the_end_of_the_line() {
        assert_eq!(only("C", "x = \"abc\ny = 1;", Kind::Ident), ["x", "y"]);
    }

    /// A quote that opens no string must not swallow the rest of the file.
    #[test]
    fn quotes_that_open_no_string() {
        for (lang, line) in [
            ("Shell", r"echo don\'t"),
            ("Shell", r"tr '\' /"),
            ("Shell", r"echo 'it'\''s'"),
            ("Shell", r"x=$'it\'s'"),
            ("Tcl", r#"puts \""#),
            ("PowerShell", r#"$root = "C:\""#),
            ("PowerShell", r"$root = 'C:\'"),
            ("PowerShell", "$x = \"a `\" b\""),
            ("Elixir", r#"x = ?""#),
            ("Elixir", r#"x = ?\""#),
            ("Ruby", r#"x = s[0] == ?""#),
            ("Ruby", "x = $'"),
            ("Ruby", "x = $`"),
            ("Ruby", "def `(command)"),
            ("Ruby", "alias :` :run"),
            ("Ruby", "Kernel.`(command)"),
            ("Crystal", "def `(command)"),
            ("Perl", r#"local $" = 1;"#),
            ("Perl", "return $`;"),
            ("Perl", "@parts = split $/, $&;"),
            ("Vala", r#"x = """C:""";"#),
            ("Dart", r#"x = r"""a""";"#),
            ("Dart", "x = r'''a\\''';"),
            ("Erlang", r#"one($") -> 1."#),
            ("Erlang", r#"one($\") -> 1."#),
            ("Clojure", r#"(def q \")"#),
            ("Lisp", r#"(define q #\")"#),
            ("Lisp", r#"(setq q ?\")"#),
            ("JavaScript", "if (a) /[`]/.test(a);"),
            ("JavaScript", "while (f(a)) /[`]/.test(a);"),
            ("Perl", "print \"Date: \".`date`;"),
            ("Perl", "$x ? 1 :`ls`;"),
            ("Ruby", "{sha:`git rev-parse HEAD`}"),
            ("Crystal", "{\"sha\":`git rev-parse HEAD`}"),
            ("Shell", "cat <<!\nit's\n!"),
            ("Shell", "cat <<END-OF-FILE;\nit's\nEND-OF-FILE"),
            ("Shell", r#"x="$(grep '"' f)""#),
            ("Shell", r#"x="${y:-"a"}""#),
            ("PowerShell", r#"$x = "$(Get-X "it's")""#),
            ("F#", "let mul = List.fold (*) 1"),
            ("Tcl", r#"regsub -all {"} $s {}"#),
            ("Tcl", r#"regexp {["']} $s"#),
            ("Tcl", r#"set re {^"([^"]*)"$}"#),
            ("Tcl", r#"if {$a==" "} { b }"#),
            ("Shell", "foo;# it's"),
            ("Shell", "foo;#it's"),
            ("Shell", "(# it's\n)"),
            ("Shell", "(( ${(M)#a:#b:*} != 0 ))"),
            ("Shell", "[[ $x == (#i)it* ]]"),
            ("Shell", "f $(pwd)#x"),
            ("JavaScript", r"const x = `'${s.replace(/'/g, `'\\''`)}'`;"),
            ("JavaScript", "const x = `${s.replace(/`/g, '')}`;"),
            ("JavaScript", "const x = `${/[/`]/.test(s) || a / b + c / d}`;"),
            ("Ruby", "x = \"#{s.gsub(/\"/, '')}\""),
            ("Ruby", "def f(line)\n  /[\"']\\s*/.match?(line)\nend"),
            ("Ruby", "f a[0]\n/[\"']/.match?(b)"),
            ("SQL", r"SET x = '5\' tall';"),
            ("SQL", r"SELECT 1 WHERE a LIKE '%\'AND y = 'it''s';"),
            ("SQL", r"SELECT 1 WHERE a LIKE '%\' ESCAPE '\';"),
            ("SQL", "# it's MySQL"),
            ("PHP", "<?php $x = `ls 'a\"`;"),
            ("Julia", "c = `ls 'a\"' $x`"),
            ("CoffeeScript", "x = `a \"b' c`"),
            ("Elixir", "x = '''\n it's\n'''"),
            ("Groovy", r#"def r = /["']/"#),
            ("Groovy", "if (a =~ /it's/) {}"),
            ("Vala", r#"var r = /["`]\/*x/;"#),
            ("C#", "var s = \"\"\"\"\n  a \"\"\" c\n  \"\"\"\";"),
            ("Swift", "let s = #\"\"\"\n a \"\"\" b\n \"\"\"#"),
            ("Swift", r###"let s = ##"a "# b"##"###),
            ("OCaml", r#"let a = {|don't "x|}"#),
            ("OCaml", r#"let a = {sql|don't "x|}|sql}"#),
            ("R", r##"x <- r"(["'])""##),
            ("R", r##"x <- R'--[a]-' "]--'"##),
            ("SQL", r"insert into a values ('it\'s');"),
            ("SQL", r"select 'C:\', 'b';"),
            ("SQL", "-- it's in 'C:\\Backup\\'\nSET @p = 'C:\\Backup\\';"),
            ("SQL", "SET @cmd = 'xp_cmdshell ''dir C:\\Backup\\''\n , no_output';"),
            ("SQL", "x = 'it\\'s\ntwo lines';"),
            ("SQL", "x = '%\\'; y = '\\';\n-- '\\'x'\nz = '\\';"),
            ("Shell", "case $x in\na)#it's\nesac"),
            ("JavaScript", "if (a) {\n}\n/`/.test(s);"),
            ("CoffeeScript", "x = /// ^ (\"|') # it's\n ///g"),
            ("Erlang", "-doc \"\"\"\n  one \" two\n  \"\"\"."),
            ("Haskell", "x = \"a\\\r\n   \\b\""),
            ("MATLAB", "y = x' * [a', b.', c{1}'];"),
            ("MATLAB", "disp('it''s \" 5%'), z = 1"),
            ("PHP", "<p>Don't</p>\n<?php"),
            ("PHP", "<?php\nf(); ?>\n<p>Don't</p>\n<?php"),
            ("PHP", "<?php\n// f() ?>\n<p>Don't</p>\n<?php"),
        ] {
            let src = format!("{line}\n after(\"text\")\n");
            assert!(only(lang, &src, Kind::Ident).contains(&"after".to_string()), "{lang}: {line}: {:?}", all(lang, &src));
            assert_eq!(only(lang, &src, Kind::Str).last().unwrap(), "text", "{lang}: {line}");
        }
    }

    /// A mark that opens a string in one language is an operator in another.
    #[test]
    fn the_strings_of_a_line() {
        for (lang, src, strings) in [
            ("C++", "[[nodiscard]] int f(); g(\"a\");", &["a"][..]),
            ("C", "x = 1 <<N;\nf(\"a\");\nN\n", &["a"]),
            ("C", "x = a %(b[\"c\"]) % d;", &["c"]),
            ("Ruby", "a { |b| c }\nd {|e| \"f\" }\ng {|h|}", &["f"]),
            ("JavaScript", "@\"a\"\nx = {|y: 'b'|}", &["a", "b"]),
            ("Kotlin", "#\"a\" + \"b\"#", &["a", "b"]),
            ("Rust", "x!{#\"a\" + \"b\"#}", &["a", "b"]),
            ("Rust", "x?\"a\" $\"b\"", &["a", "b"]),
            ("PHP", "<?php f($\"a\");", &["a"]),
            ("Perl", "print \"a\";\n__END__\n\"b\"\n=pod\n\n\"c\"\n\n=cut\n\"d\"\n", &["a"]),
            ("Perl", "print \"a\";\n__DATA__\n\"b\"\n", &["a"]),
            ("Ruby", "puts \"a\"\n__END__\n\"b\"\n", &["a"]),
            ("Ruby", "x = __END__ + \"b\"\n__END__x\n\"c\"", &["b", "c"]),
            ("Python", "print(\"a\")\n__END__\n\"b\"\n", &["a", "b"]),
            ("Shell", "echo $(a b)#\"c\" (d)# \"e\"", &["c"]),
            ("Shell", "a(b(c))#\"d\"\n e f(g) \\\nh)#\"i\"\necho $( \\\n j)#\"k", &["d"]),
            ("Lua", "x = [==[a]=]b]==] .. [[c]] .. d[e[1]] .. [=f .. 'g'", &["a]=]b", "c", "g"]),
            ("Kotlin", "x = \"${a\n} + \"b\"", &["${a", "b"]),
            ("Ruby", "x = \"#{a\n\"b\"}\" + \"c\"", &["#{a\n\"b\"}", "b", "c"]),
            ("JavaScript", "f(`${/[a]}/} c`, `d`)", &["${/[a]}/} c", "d"]),
            ("JavaScript", "f(`${=/a\n} b/ c`, `d`)", &["${=/a\n} b/ c", "d"]),
            ("JavaScript", "f(`${a ? /}/ : b} c`, `d`)", &["${a ? /}/ : b} c", "d"]),
            ("JavaScript", "f(`${a /* } */} c`, `d`)", &["${a /* } */} c", "d"]),
            ("JavaScript", "f(`${a /*/ } ` */} c`, `d`)", &["${a /*/ } ` */} c", "d"]),
            ("Ruby", "f(a)\n/it's/ =~ 'b'", &["b"]),
            ("Ruby", "x = (a) /'b' /c", &["b"]),
            ("JavaScript", "f(a)\n/'b'/c", &["b"]),
            ("JavaScript", "x = {} /'a'/ 2", &["a"]),
            ("JavaScript", "x = /a\n'b'/c", &["b"]),
            ("JavaScript", "x = /a\\\n'b'/c", &["b"]),
            ("JavaScript", "x = /'a'\n'b'", &["a", "b"]),
            ("Ruby", "x << \"B\"\nf('c')\nB\n", &["B", "c"]),
            ("Perl", "x << B;\nf('c');\nB\n", &["c"]),
            ("Ruby", "x <<a\n'b'\na\n", &["b"]),
            ("Ruby", "x <<2\n'b'\n2\n", &["b"]),
            ("Ruby", "x(<<A_B)\n'b'\nA_B\n", &["'b'\n"]),
            ("Ruby", "%w<a <b> 'c'> + 'd'", &["a <b> 'c'", "d"]),
            ("Ruby", "return %(a 'b')", &["a 'b'"]),
            ("Ruby", "# a\n%(b 'c')", &["b 'c'"]),
            ("Ruby", "puts %w('a' b)\nx%w('c')", &["'a' b", "c"]),
            ("Elixir", "x ~/'b'/ y", &["b"]),
            ("Elixir", "x = ~a 'b' c", &["b"]),
            ("Elixir", "~s\"a\" <> \"b\"", &["a", "b"]),
            ("Haskell", "x = a \\\\ b \"c\"", &["c"]),
            ("Haskell", "x = a `div` b", &[]),
            ("MATLAB", "x = a' + ['%d ' 'it''s' b']; % c", &["%d ", "it''s"]),
            ("OCaml", "f {|a \"|} { b with c = \"d\" } {x|e|}|x}", &["a \"", "d", "e|}"]),
            ("R", "f(r'(a)b)', R\"--{c}-\"}--\", r\"d\")", &["a)b", "c}-\"", "d"]),
            ("JavaScript", "x = {\n}\n/ 'a' / 2", &["a"]),
            ("PowerShell", "\"a $(f 'b') c\"", &["a $(f 'b') c", "b"]),
            ("Haxe", "x = a / b[\"c\"] / d;", &["c"]),
            ("Python", r#"x = "\(a)""#, &["\\(a)"]),
            ("PowerShell", "x 'a`' 'b'", &["a`", "b"]),
            ("Ruby", r##"x = "#{f "b"}" + "c""##, &["#{f \"b\"}", "b", "c"]),
            ("Ruby", r##"x = "#{h["}"]} a" + "c""##, &["#{h[\"}\"]} a", "}", "c"]),
            ("Ruby", r##"x = "#{'\'}'} a" + "c""##, &["#{'\\'}'} a", "\\'}", "c"]),
            ("Ruby", "puts /it's/, 'a'", &["a"]),
            ("JavaScript", "f(`$5 a`, `b`)", &["$5 a", "b"]),
            ("JavaScript", "f(`${a ? `}` : b} c`, `d`)", &["${a ? `}` : b} c", "}", "d"]),
            ("JavaScript", "// a\n/it's/.test('b')", &["b"]),
            ("Python", r#"x = """a\\""", "b""#, &["a\\\\", "b"]),
            ("Python", r#"x = """a\""" b""", "c""#, &["a\\\"\"\" b", "c"]),
            ("Rust", "f('a','b','ü','結','🦀','c')", &["a", "b", "ü", "結", "🦀", "c"]),
            ("Rust", r"f('\n','\u{1F600}','\'','c')", &["\\n", "\\u{1F600}", "\\'", "c"]),
            ("C#", "f(@\"a\nb\", \"c\")", &["a\nb", "c"]),
            ("Pascal", "x := 'a\ny := 'b';", &["a", "b"]),
            ("SQL", "x = 'a\nb', 'c'", &["a\nb", "c"]),
            ("Lua", "--x[ a\nf([[b]], [=[c]]]=])", &["b", "c]]"]),
            ("SQL", "x = a #> 'b'\n#> 'c'\n# it's\ny = 'd'", &["b", "c", "d"]),
            ("Perl", "x(__END__);\n_x('a');\n__END__\nit's", &["a"]),
            ("Ruby", "f {|a| \"b\" }; f {|| \"c\" }", &["b", "c"]),
            ("Tcl", "set x {a\"b}; f \"c\"", &["c"]),
            ("MATLAB", "x = a{1}' + b.' + c'' + ['d'];", &["d"]),
            ("Swift", "#if A\nf(#\"\"\"\na\"#\n\"\"\"#, #\"b\"#)\n#endif", &["\na\"#\n", "b"]),
            ("CoffeeScript", "x = ///\na\"b\n///g; f 'c'", &["c"]),
            ("Dart", "x = \'\'\'a\\\'\'\'b\'\'\'; f('c')", &["a\\\'\'\'b", "c"]),
            ("C", "f(\"a\\ \", \"${b}\", \"c\")", &["a\\ ", "${b}", "c"]),
            ("JavaScript", "f(`${a.b(/[/`}]/, c)} d`, 'e')", &["${a.b(/[/`}]/, c)} d", "e"]),
            ("JavaScript", "f(`${a.b(/\\/`/, c)} d`, 'e')", &["${a.b(/\\/`/, c)} d", "e"]),
            ("JavaScript", "f(`${a / 2 + `b`} / d`, 'e')", &["${a / 2 + `b`} / d", "b", "e"]),
            ("JavaScript", "f(`${a( // `\n)} d`, 'e')", &["${a( // `\n)} d", "e"]),
            ("JavaScript", "f(`${/* `it's` */ a} d`, 'e')", &["${/* `it's` */ a} d", "e"]),
            ("Perl", "f(<< \"A\", 'b');\nit's\nA\nf('c', 1 << 2, 'd');", &["b", "it's\n", "c", "d"]),
            ("PHP", "f(<<< 'A', 'b');\nit's\nA;\nf('c');", &["b", "it's\n", "c"]),
            ("Shell", "cat <<\\A 'b'\nit's\nA\ncat 'c' <<-'D E'\nit's\n\tD E\ncat 'f'", &["b", "it's\n", "c", "it's\n", "f"]),
            ("JavaScript", "x = a / b['c'] / d; y = (a) / 'e' / 2; z++ / 'f' / 2", &["c", "e", "f"]),
            ("Ruby", "x = (a)\n/it's/ =~ 'b'\ny = [a]\n/ 'c' / 2", &["b", "c"]),
        ] {
            assert_eq!(only(lang, src, Kind::Str), strings, "{lang}: {src}");
        }
        assert!(only("Python", r#""\(a)""#, Kind::Ident).is_empty(), "that is Swift");
        assert!(only("C", r#""${a}""#, Kind::Ident).is_empty(), "that is a shell script");
        // However often there is code in a string, it is read.
        assert_eq!(only("Ruby", &"\"#{a}\"\n".repeat(100), Kind::Ident).len(), 100);
    }

    #[test]
    fn nothing_below_the_end_is_code() {
        let ruby = "a = 1\n__END__\nit's \"data\"\n=begin\nb\n=end\n";
        assert_eq!(all("Ruby", ruby), all("Ruby", "a = 1\n"));
        let perl = "$a = 1;\n__DATA__\nit's\n====\n# data\n\n=head1 Doc\n\nIt's text.\n\n=cut\n\nit's\n";
        assert_eq!(only("Perl", perl, Kind::Comment), ["head1 Doc\n\nIt's text.\n\n"]);
        assert_eq!((only("Perl", perl, Kind::Ident), only("Perl", perl, Kind::Str)), (vec!["$a".to_string()], vec![]));
        assert_eq!(only("Python", "x = 1\n__END__\ny = 2", Kind::Ident), ["x", "__END__", "y"]);
        assert_eq!(only("Ruby", "x = [__END__,\n__END__x]", Kind::Ident).len(), 3);
    }

    #[test]
    fn a_question_mark_after_a_value_is_no_character() {
        assert_eq!(only("Ruby", "x = (a)?\"b\":\"c\"", Kind::Str), ["b", "c"]);
        assert_eq!(only("Ruby", "a.empty?\"b\":\"c\"", Kind::Str), ["b", "c"]);
    }

    #[test]
    fn a_slash_after_a_call_is_a_division() {
        assert_eq!(only("JavaScript", "x = f(a) / b / c;", Kind::Regex), [""; 0]);
        assert_eq!(only("JavaScript", "if (f(a) / b / c) d();", Kind::Regex), [""; 0]);
    }

    #[test]
    fn php_code_may_come_without_its_mark() {
        assert_eq!(only("PHP", "function f() {}", Kind::Ident), ["function", "f"]);
        assert_eq!(only("PHP", "<html lang='en'><?= g() ?></html>", Kind::Ident), ["g"]);
    }

    /// Every token must be in order, in bounds and on character boundaries.
    fn check(lang: &crate::lang::Lang, src: &str) {
        let toks = lex(src, lang);
        for t in &toks {
            assert!(t.start <= t.end && t.end as usize <= src.len(), "{} {t:?}", lang.name);
            assert!(src.get(t.start as usize..t.end as usize).is_some(), "{} {t:?}", lang.name);
        }
        assert!(toks.windows(2).all(|w| w[0].line <= w[1].line), "{}", lang.name);
    }

    /// Input built to make a careless lexer slow or make it panic, each about `n` bytes.
    fn hostile(n: usize) -> Vec<String> {
        [
            "(",
            "\"",
            "'",
            "/*",
            "`${",
            "\"#{",
            "\"\\(",
            "r#",
            "[=",
            "[[",
            "<<A\n",
            "<<<A\n",
            "\\",
            "/",
            "/a",
            "=/",
            "=/[",
            "${(/[",
            "#",
            "é\"ß'日`",
            "0x",
            "1e",
            "{-",
            "R\"(",
            "R\"",
            "@\"",
            "\n",
            "\0\u{1}\u{7f}",
            "#{",
            "\"${",
            "`${}",
            "\"\"\"",
            "'''",
            "a'",
            "--[",
            "=begin\n",
            "%",
            "\"a\\\n",
            "<<~A ",
            "(*",
            "'\\",
            " %(",
            " %w{",
            " q(",
            " s/",
            " s{a}",
            "~r/",
            "~s(",
            "qw<",
            "//?><?",
            "?>",
            "if (",
            "?\"",
            "$\"",
        ]
        .iter()
        .map(|p| format!("{}\"", p.repeat(n / p.len() + 1)))
        .collect()
    }

    #[test]
    fn hostile_input_is_handled_in_every_language() {
        let cases = hostile(1_500);
        for lang in LANGS {
            for src in &cases {
                check(lang, src);
            }
        }
    }

    fn assert_linear(langs: &[&str]) {
        for src in hostile(200_000) {
            for lang in langs {
                let start = std::time::Instant::now();
                lex(&src, by_name(lang).unwrap());
                let ms = start.elapsed().as_millis();
                // Linear work takes a few milliseconds here. Quadratic work takes seconds.
                assert!(ms < 700, "{lang} took {ms} ms on {:?}", src.chars().take(8).collect::<String>());
            }
        }
    }

    #[test]
    fn hostile_input_takes_linear_time_in_curly_languages() {
        assert_linear(&["C++", "C#", "JavaScript", "PHP", "Swift"]);
    }

    #[test]
    fn hostile_input_takes_linear_time_elsewhere() {
        assert_linear(&["Ruby", "Elixir", "Perl", "Shell", "Lua", "Haskell", "PowerShell", "Erlang", "Lisp"]);
    }

    #[test]
    fn random_soup_never_breaks_the_invariants() {
        let pieces = [
            "\"", "'", "`", "/", "*", "/*", "*/", "//", "#", "--", "[[", "]]", "{-", "-}", "(*", "*)", "\\", "\n", " ", "${", "}", "{",
            "(", ")", "r#\"", "\"#", "R\"x(", ")x\"", "@\"", "<<EOF\n", "\nEOF\n", "abc", "é", "0x1f", "1.", ".5", "=begin\n", "\n=end",
            "\"\"\"", "'''", "$", "'a", "日本", "\u{0}", ";", "%", "::", "->",
        ];
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as usize
        };
        for round in 0..400 {
            let src: String = (0..60).map(|_| pieces[next() % pieces.len()]).collect();
            check(&LANGS[round % LANGS.len()], &src);
        }
    }
}
