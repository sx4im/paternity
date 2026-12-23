//! What the lexer needs to know about each language.

/// How function bodies are delimited.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Blocks {
    Braces,
    Indent,
    /// `def … end`, `function … end`
    End,
    /// No reliable marker. Files are split on blank lines.
    Paragraphs,
}

/// What a single quote starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Single {
    Str,
    Char,
    Nothing,
}

pub const TRIPLE_DQ: u32 = 1;
pub const TRIPLE_SQ: u32 = 1 << 1;
/// JavaScript template literals.
pub const TEMPLATE: u32 = 1 << 2;
/// Go raw strings.
pub const BACKTICK_RAW: u32 = 1 << 3;
/// `/regex/` literals.
pub const REGEX: u32 = 1 << 4;
/// Double-quoted strings may span lines.
pub const MULTILINE: u32 = 1 << 5;
/// Rust `r#"…"#`.
pub const RUST_RAW: u32 = 1 << 6;
/// C++ `R"x(…)x"` and `1'000` digit separators.
pub const CPP: u32 = 1 << 7;
/// C# `@"…"` with doubled quotes.
pub const VERBATIM: u32 = 1 << 8;
/// `<<EOF` bodies.
pub const HEREDOC: u32 = 1 << 9;
/// `#` starts a comment only after whitespace.
pub const SPACED_HASH: u32 = 1 << 10;
/// Identifiers may contain `-`, `?`, `!`, `*`, `<`, `>`.
pub const LISP: u32 = 1 << 11;
/// Identifiers may end in `'`.
pub const PRIMES: u32 = 1 << 12;
/// Quotes are escaped by doubling them, not with a backslash.
pub const DOUBLED: u32 = 1 << 13;
/// Lua `[[ … ]]`.
pub const LONG_BRACKET: u32 = 1 << 14;
/// `#{…}` inside strings.
pub const INTERP_HASH: u32 = 1 << 15;
/// `${…}` inside strings.
pub const INTERP_DOLLAR: u32 = 1 << 16;
/// `\(…)` inside strings.
pub const INTERP_SWIFT: u32 = 1 << 17;
/// A string on its own line is documentation.
pub const DOCSTRING: u32 = 1 << 18;
/// Identifiers may end in `?` or `!`.
pub const BANG: u32 = 1 << 19;
/// `=begin … =end` and POD.
pub const POD: u32 = 1 << 20;
/// Ruby `%w(…)`, `%r{…}`.
pub const PERCENT: u32 = 1 << 21;
/// Elixir `~r/…/`, `~s(…)`.
pub const SIGIL: u32 = 1 << 22;
/// Perl `qw(…)`, `m{…}`, `s/…/…/`.
pub const PERL_QUOTES: u32 = 1 << 23;

#[derive(Debug)]
pub struct Lang {
    pub name: &'static str,
    pub exts: &'static [&'static str],
    pub line: &'static [&'static str],
    pub block: &'static [(&'static str, &'static str)],
    pub nested: bool,
    pub single: Single,
    pub blocks: Blocks,
    pub flags: u32,
}

impl Lang {
    pub fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
}

/// Finds the language of a file from its name and, where the extension is ambiguous,
/// its content.
pub fn detect(path: &str, src: &str) -> Option<&'static Lang> {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let Some((stem, ext)) = file.rsplit_once('.') else {
        return shebang(src);
    };
    if stem.is_empty() {
        return None;
    }
    let ext = ext.to_ascii_lowercase();
    if ext == "m" {
        let head: String = src.chars().take(4000).collect();
        let objc = ["#import", "#include", "@interface", "@implementation", "@import"];
        return by_name(if objc.iter().any(|w| head.contains(w)) { "Objective-C" } else { "MATLAB" });
    }
    LANGS.iter().find(|l| l.exts.contains(&ext.as_str()))
}

fn shebang(src: &str) -> Option<&'static Lang> {
    let first = src.lines().next()?.strip_prefix("#!")?;
    let program = first.split_whitespace().map(|w| w.rsplit('/').next().unwrap_or(w)).find(|w| *w != "env" && !w.starts_with('-'))?;
    let program = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    by_name(match program {
        "sh" | "bash" | "zsh" | "ksh" | "dash" => "Shell",
        "python" | "pypy" => "Python",
        "node" | "bun" | "deno" => "JavaScript",
        "ruby" => "Ruby",
        "perl" => "Perl",
        "php" => "PHP",
        "lua" | "luajit" => "Lua",
        "Rscript" => "R",
        _ => return None,
    })
}

/// Looks a language up by name. Used by tests and the panel builder.
pub fn by_name(name: &str) -> Option<&'static Lang> {
    LANGS.iter().find(|l| l.name == name)
}

const SLASH: &[&str] = &["//"];
const HASH: &[&str] = &["#"];
const DASH: &[&str] = &["--"];
const SEMI: &[&str] = &[";"];
const PERCENT_SIGN: &[&str] = &["%"];
const C_BLOCK: &[(&str, &str)] = &[("/*", "*/")];
const NONE: &[(&str, &str)] = &[];

macro_rules! lang {
    ($name:literal, $exts:expr, $line:expr, $block:expr, $nested:expr, $single:ident, $blocks:ident, $flags:expr) => {
        Lang {
            name: $name,
            exts: $exts,
            line: $line,
            block: $block,
            nested: $nested,
            single: Single::$single,
            blocks: Blocks::$blocks,
            flags: $flags,
        }
    };
}

#[rustfmt::skip]
pub static LANGS: &[Lang] = &[
    lang!("C", &["c", "h"], SLASH, C_BLOCK, false, Char, Braces, 0),
    lang!("C++", &["cc", "cpp", "cxx", "c++", "hpp", "hh", "hxx", "h++", "ipp", "inl", "tpp", "ino", "cu", "cuh"], SLASH, C_BLOCK, false, Char, Braces, CPP),
    lang!("Objective-C", &["mm"], SLASH, C_BLOCK, false, Char, Braces, CPP),
    lang!("Java", &["java"], SLASH, C_BLOCK, false, Char, Braces, TRIPLE_DQ),
    lang!("C#", &["cs", "csx"], SLASH, C_BLOCK, false, Char, Braces, VERBATIM | TRIPLE_DQ),
    lang!("JavaScript", &["js", "mjs", "cjs", "jsx"], SLASH, C_BLOCK, false, Str, Braces, TEMPLATE | REGEX),
    lang!("TypeScript", &["ts", "mts", "cts", "tsx", "vue", "svelte"], SLASH, C_BLOCK, false, Str, Braces, TEMPLATE | REGEX),
    lang!("Go", &["go"], SLASH, C_BLOCK, false, Char, Braces, BACKTICK_RAW),
    lang!("Rust", &["rs"], SLASH, C_BLOCK, true, Char, Braces, RUST_RAW | MULTILINE),
    lang!("Swift", &["swift"], SLASH, C_BLOCK, true, Nothing, Braces, TRIPLE_DQ | INTERP_SWIFT),
    lang!("Kotlin", &["kt", "kts"], SLASH, C_BLOCK, true, Char, Braces, TRIPLE_DQ | INTERP_DOLLAR),
    lang!("Scala", &["scala", "sc"], SLASH, C_BLOCK, true, Char, Braces, TRIPLE_DQ | INTERP_DOLLAR),
    lang!("Groovy", &["groovy", "gradle"], SLASH, C_BLOCK, false, Str, Braces, TRIPLE_DQ | TRIPLE_SQ | INTERP_DOLLAR),
    lang!("Dart", &["dart"], SLASH, C_BLOCK, true, Str, Braces, TRIPLE_DQ | TRIPLE_SQ | INTERP_DOLLAR),
    lang!("PHP", &["php", "phtml", "php5"], &["//", "#"], C_BLOCK, false, Str, Braces, MULTILINE | HEREDOC),
    lang!("Python", &["py", "pyi", "pyx", "pxd"], HASH, NONE, false, Str, Indent, TRIPLE_DQ | TRIPLE_SQ | DOCSTRING),
    lang!("GDScript", &["gd"], HASH, NONE, false, Str, Indent, TRIPLE_DQ | TRIPLE_SQ | DOCSTRING),
    lang!("Nim", &["nim"], HASH, &[("#[", "]#")], true, Char, Indent, TRIPLE_DQ),
    lang!("CoffeeScript", &["coffee"], HASH, &[("###", "###")], false, Str, Indent, TRIPLE_DQ | TRIPLE_SQ | REGEX | INTERP_HASH | MULTILINE),
    lang!("Ruby", &["rb", "rake", "gemspec"], HASH, NONE, false, Str, End, REGEX | INTERP_HASH | MULTILINE | HEREDOC | POD | BANG | PERCENT),
    lang!("Crystal", &["cr"], HASH, NONE, false, Char, End, REGEX | INTERP_HASH | MULTILINE | BANG | PERCENT),
    lang!("Elixir", &["ex", "exs"], HASH, NONE, false, Str, End, TRIPLE_DQ | INTERP_HASH | MULTILINE | BANG | SIGIL),
    lang!("Julia", &["jl"], HASH, &[("#=", "=#")], true, Char, End, TRIPLE_DQ | MULTILINE | DOCSTRING | BANG),
    lang!("Lua", &["lua", "luau"], DASH, NONE, false, Str, End, LONG_BRACKET),
    lang!("Perl", &["pl", "pm"], HASH, NONE, false, Str, Braces, MULTILINE | HEREDOC | POD | SPACED_HASH | REGEX | PERL_QUOTES),
    lang!("Shell", &["sh", "bash", "zsh", "ksh"], HASH, NONE, false, Str, Braces, MULTILINE | HEREDOC | SPACED_HASH),
    lang!("PowerShell", &["ps1", "psm1"], HASH, &[("<#", "#>")], false, Str, Braces, MULTILINE | SPACED_HASH),
    lang!("Tcl", &["tcl"], HASH, NONE, false, Nothing, Braces, MULTILINE | SPACED_HASH),
    lang!("R", &["r"], HASH, NONE, false, Str, Braces, MULTILINE),
    lang!("Zig", &["zig"], SLASH, NONE, false, Char, Braces, 0),
    lang!("D", &["d"], SLASH, &[("/*", "*/"), ("/+", "+/")], false, Char, Braces, MULTILINE | BACKTICK_RAW),
    lang!("Haxe", &["hx"], SLASH, C_BLOCK, false, Str, Braces, MULTILINE | INTERP_DOLLAR),
    lang!("ActionScript", &["as"], SLASH, C_BLOCK, false, Str, Braces, REGEX),
    lang!("Vala", &["vala"], SLASH, C_BLOCK, false, Char, Braces, TRIPLE_DQ),
    lang!("Solidity", &["sol"], SLASH, C_BLOCK, false, Str, Braces, 0),
    lang!("Shader", &["glsl", "vert", "frag", "comp", "hlsl", "metal", "wgsl", "cl"], SLASH, C_BLOCK, false, Char, Braces, 0),
    lang!("Verilog", &["v", "sv", "svh"], SLASH, C_BLOCK, false, Nothing, Paragraphs, 0),
    lang!("VHDL", &["vhd", "vhdl"], DASH, NONE, false, Char, Paragraphs, DOUBLED),
    lang!("Protobuf", &["proto"], SLASH, C_BLOCK, false, Str, Braces, 0),
    lang!("SQL", &["sql"], DASH, C_BLOCK, false, Str, Paragraphs, DOUBLED | MULTILINE),
    lang!("Haskell", &["hs", "lhs"], DASH, &[("{-", "-}")], true, Char, Paragraphs, PRIMES),
    lang!("Elm", &["elm"], DASH, &[("{-", "-}")], true, Char, Paragraphs, TRIPLE_DQ | PRIMES),
    lang!("OCaml", &["ml", "mli"], &[], &[("(*", "*)")], true, Char, Paragraphs, PRIMES | MULTILINE),
    lang!("F#", &["fs", "fsi", "fsx"], SLASH, &[("(*", "*)")], true, Char, Paragraphs, PRIMES | TRIPLE_DQ | VERBATIM | MULTILINE),
    lang!("Pascal", &["pas", "pp", "dpr", "lpr"], SLASH, &[("{", "}"), ("(*", "*)")], false, Str, Paragraphs, DOUBLED),
    lang!("Fortran", &["f90", "f95", "f03", "f08"], &["!"], NONE, false, Str, Paragraphs, DOUBLED),
    lang!("MATLAB", &["matlab"], PERCENT_SIGN, &[("%{", "%}")], false, Nothing, Paragraphs, DOUBLED),
    lang!("Erlang", &["erl", "hrl"], PERCENT_SIGN, NONE, false, Str, Paragraphs, MULTILINE),
    lang!("Clojure", &["clj", "cljs", "cljc"], SEMI, NONE, false, Nothing, Paragraphs, LISP | MULTILINE),
    lang!("Lisp", &["lisp", "el", "scm", "rkt", "ss"], SEMI, &[("#|", "|#")], true, Nothing, Paragraphs, LISP | MULTILINE),
    lang!("Assembly", &["s", "asm"], &[";", "#", "@", "//"], C_BLOCK, false, Char, Paragraphs, 0),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn name(path: &str, src: &str) -> Option<&'static str> {
        detect(path, src).map(|l| l.name)
    }

    #[test]
    fn finds_languages_by_extension() {
        for (path, want) in [
            ("a.rs", "Rust"),
            ("src/a.py", "Python"),
            ("a.TS", "TypeScript"),
            ("a.test.js", "JavaScript"),
            ("deep/er/a.go", "Go"),
            ("a.kt", "Kotlin"),
            ("a.hpp", "C++"),
            ("a.php", "PHP"),
        ] {
            assert_eq!(name(path, ""), Some(want), "{path}");
        }
    }

    #[test]
    fn ignores_files_that_are_not_code() {
        for path in ["README.md", "a.json", "a.png", "LICENSE", "noext", "a.lock", ".gitignore"] {
            assert_eq!(name(path, ""), None, "{path}");
        }
    }

    #[test]
    fn tells_objective_c_from_matlab() {
        assert_eq!(name("a.m", "#import <Foundation/Foundation.h>\n"), Some("Objective-C"));
        assert_eq!(name("a.m", "@implementation Foo\n@end"), Some("Objective-C"));
        assert_eq!(name("a.m", "function y = f(x)\n% square\ny = x^2;\n"), Some("MATLAB"));
    }

    #[test]
    fn reads_a_shebang_when_there_is_no_extension() {
        assert_eq!(name("bin/tool", "#!/usr/bin/env python3\n"), Some("Python"));
        assert_eq!(name("bin/tool", "#!/bin/sh\n"), Some("Shell"));
        assert_eq!(name("bin/tool", "#!/usr/bin/env node\n"), Some("JavaScript"));
    }

    #[test]
    fn no_extension_is_claimed_twice() {
        let mut seen = std::collections::HashSet::new();
        for ext in LANGS.iter().flat_map(|l| l.exts) {
            assert!(seen.insert(ext), "{ext} is listed twice");
        }
        assert!(LANGS.len() >= 45);
    }
}
