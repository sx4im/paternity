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
    /// JavaScript, or a language that adds types to it.
    pub fn is_script(&self) -> bool {
        matches!(self.name, "JavaScript" | "Flow" | "TypeScript")
    }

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
    let other = match ext.as_str() {
        // Puppet has the same ending as Free Pascal, where every file ends with `end.`.
        "pp" => !src.lines().any(|l| l.trim_start().get(..4).is_some_and(|w| w.eq_ignore_ascii_case("end."))),
        // Translations of Qt.
        "ts" => src.trim_start().starts_with("<?xml") || src.trim_start().starts_with("<!DOCTYPE"),
        "v" => is_coq(src),
        _ => false,
    };
    // Of a mere path nobody can tell.
    if other && !src.is_empty() {
        return None;
    }
    if ext == "fs" && src.contains("void main") && !starts_a_line(src, &["let ", "module ", "namespace ", "open ", "type "]) {
        return by_name("Shader");
    }
    if ext == "cl" && ["(", ";", "#|"].iter().any(|start| src.trim_start().starts_with(start)) {
        return by_name("Lisp");
    }
    let lang = LANGS.iter().find(|l| l.exts.contains(&ext.as_str()))?;
    if lang.name == "JavaScript" && has_flow_types(src) { by_name("Flow") } else { Some(lang) }
}

/// Whether a line begins with one of these.
fn starts_a_line(src: &str, starts: &[&str]) -> bool {
    src.lines().any(|line| starts.iter().any(|start| line.trim_start().starts_with(start)))
}

/// Coq has the same ending as Verilog. A comment must not hide a file.
fn is_coq(src: &str) -> bool {
    (src.contains("Qed.") || src.contains("Require ")) && !starts_a_line(src, &["module ", "endmodule", "`"])
}

/// Whether a JavaScript file has type annotations. Some files say so in one of their first comments.
fn has_flow_types(src: &str) -> bool {
    let end = src.char_indices().nth(4000).map_or(src.len(), |(i, _)| i);
    let says_so = src[..end].match_indices("@flow").any(|(i, mark)| {
        let line = src[..i].rfind('\n').map_or(0, |n| n + 1);
        let comment = matches!(src[line..i].trim(), "//" | "/*" | "/**" | "*");
        comment && !src[i + mark.len()..].starts_with(|c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '/'))
    });
    // None of these is JavaScript.
    const ONLY_TYPES: [&str; 5] = ["import type ", "import typeof ", "export type ", "export opaque type ", "declare export "];
    says_so || src.lines().any(|l| ONLY_TYPES.iter().any(|t| l.starts_with(t))) || declarations(src).take(2000).any(returns_type)
}

/// The text from each `function` on that begins a declaration, which is the first thing in its line.
fn declarations(src: &str) -> impl Iterator<Item = &str> {
    let starts = std::iter::once(0).chain(src.match_indices('\n').map(|(i, _)| i + 1));
    starts.filter_map(|start| {
        let mut rest = src[start..].trim_start_matches([' ', '\t']);
        for word in ["export ", "default ", "async "] {
            rest = rest.strip_prefix(word).unwrap_or(rest).trim_start_matches([' ', '\t']);
        }
        rest.starts_with("function").then_some(rest)
    })
}

/// Whether the function that is declared here names the type of its result, as in `function f(a: A): B {`.
fn returns_type(src: &str) -> bool {
    let mut depth = 0;
    for (n, c) in src.char_indices().take(1000) {
        match c {
            '(' => depth += 1,
            ')' if depth == 1 => return src[n + 1..].trim_start().starts_with(':'),
            ')' => depth -= 1,
            '{' | ';' if depth == 0 => return false,
            _ => {}
        }
    }
    false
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

/// Looks a language up by name.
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
    // JavaScript with type annotations. Found by its content.
    lang!("Flow", &[], SLASH, C_BLOCK, false, Str, Braces, TEMPLATE | REGEX),
    lang!("TypeScript", &["ts", "mts", "cts", "tsx", "vue", "svelte"], SLASH, C_BLOCK, false, Str, Braces, TEMPLATE | REGEX),
    lang!("Go", &["go"], SLASH, C_BLOCK, false, Char, Braces, BACKTICK_RAW),
    lang!("Rust", &["rs"], SLASH, C_BLOCK, true, Char, Braces, RUST_RAW | MULTILINE),
    lang!("Swift", &["swift"], SLASH, C_BLOCK, true, Nothing, Braces, TRIPLE_DQ | INTERP_SWIFT),
    lang!("Kotlin", &["kt", "kts"], SLASH, C_BLOCK, true, Char, Braces, TRIPLE_DQ | INTERP_DOLLAR),
    lang!("Scala", &["scala", "sc"], SLASH, C_BLOCK, true, Char, Braces, TRIPLE_DQ | INTERP_DOLLAR),
    lang!("Groovy", &["groovy", "gradle"], SLASH, C_BLOCK, false, Str, Braces, TRIPLE_DQ | TRIPLE_SQ | INTERP_DOLLAR | REGEX),
    lang!("Dart", &["dart"], SLASH, C_BLOCK, true, Str, Braces, TRIPLE_DQ | TRIPLE_SQ | INTERP_DOLLAR),
    lang!("PHP", &["php", "phtml", "php5"], &["//", "#"], C_BLOCK, false, Str, Braces, MULTILINE | HEREDOC),
    lang!("Python", &["py", "pyi", "pyx", "pxd"], HASH, NONE, false, Str, Indent, TRIPLE_DQ | TRIPLE_SQ | DOCSTRING),
    lang!("GDScript", &["gd"], HASH, NONE, false, Str, Indent, TRIPLE_DQ | TRIPLE_SQ | DOCSTRING),
    lang!("Nim", &["nim"], HASH, &[("##[", "]##"), ("#[", "]#")], true, Char, Indent, TRIPLE_DQ),
    lang!("CoffeeScript", &["coffee"], HASH, &[("###", "###")], false, Str, Indent, TRIPLE_DQ | TRIPLE_SQ | REGEX | INTERP_HASH | MULTILINE),
    lang!("Ruby", &["rb", "rake", "gemspec"], HASH, NONE, false, Str, End, REGEX | INTERP_HASH | MULTILINE | HEREDOC | POD | BANG | PERCENT),
    lang!("Crystal", &["cr"], HASH, NONE, false, Char, End, REGEX | INTERP_HASH | MULTILINE | HEREDOC | BANG | PERCENT),
    lang!("Elixir", &["ex", "exs"], HASH, NONE, false, Str, End, TRIPLE_DQ | TRIPLE_SQ | INTERP_HASH | MULTILINE | BANG | SIGIL),
    lang!("Julia", &["jl"], HASH, &[("#=", "=#")], true, Char, End, TRIPLE_DQ | MULTILINE | DOCSTRING | BANG),
    lang!("Lua", &["lua", "luau"], DASH, NONE, false, Str, End, LONG_BRACKET),
    lang!("Perl", &["pl", "pm"], HASH, NONE, false, Str, Braces, MULTILINE | HEREDOC | POD | SPACED_HASH | REGEX | PERL_QUOTES),
    lang!("Shell", &["sh", "bash", "zsh", "ksh"], HASH, NONE, false, Str, Braces, MULTILINE | HEREDOC | SPACED_HASH),
    lang!("PowerShell", &["ps1", "psm1"], HASH, &[("<#", "#>")], false, Str, Braces, MULTILINE | SPACED_HASH),
    lang!("Tcl", &["tcl"], HASH, NONE, false, Nothing, Braces, MULTILINE),
    lang!("R", &["r"], HASH, NONE, false, Str, Braces, MULTILINE),
    lang!("Zig", &["zig"], SLASH, NONE, false, Char, Braces, 0),
    lang!("D", &["d"], SLASH, &[("/*", "*/"), ("/+", "+/")], false, Char, Braces, MULTILINE | BACKTICK_RAW),
    lang!("Haxe", &["hx"], SLASH, C_BLOCK, false, Str, Braces, MULTILINE | INTERP_DOLLAR),
    lang!("ActionScript", &["as"], SLASH, C_BLOCK, false, Str, Braces, REGEX),
    lang!("Vala", &["vala"], SLASH, C_BLOCK, false, Char, Braces, TRIPLE_DQ | REGEX),
    lang!("Solidity", &["sol"], SLASH, C_BLOCK, false, Str, Braces, 0),
    lang!("Shader", &["glsl", "vert", "frag", "comp", "hlsl", "metal", "wgsl", "cl"], SLASH, C_BLOCK, false, Char, Braces, 0),
    lang!("Verilog", &["v", "sv", "svh"], SLASH, C_BLOCK, false, Nothing, Paragraphs, 0),
    lang!("VHDL", &["vhd", "vhdl"], DASH, NONE, false, Char, Paragraphs, DOUBLED),
    lang!("Protobuf", &["proto"], SLASH, C_BLOCK, false, Str, Braces, 0),
    lang!("SQL", &["sql"], &["--", "#"], C_BLOCK, false, Str, Paragraphs, DOUBLED | MULTILINE),
    lang!("Haskell", &["hs", "lhs"], DASH, &[("{-", "-}")], true, Char, Paragraphs, PRIMES),
    lang!("Elm", &["elm"], DASH, &[("{-", "-}")], true, Char, Paragraphs, TRIPLE_DQ | PRIMES),
    lang!("OCaml", &["ml", "mli"], &[], &[("(*", "*)")], true, Char, Paragraphs, PRIMES | MULTILINE),
    lang!("F#", &["fs", "fsi", "fsx"], SLASH, &[("(*", "*)")], true, Char, Paragraphs, PRIMES | TRIPLE_DQ | VERBATIM | MULTILINE),
    lang!("Pascal", &["pas", "pp", "dpr", "lpr"], SLASH, &[("{", "}"), ("(*", "*)")], false, Str, Paragraphs, DOUBLED),
    lang!("Fortran", &["f90", "f95", "f03", "f08"], &["!"], NONE, false, Str, Paragraphs, DOUBLED),
    lang!("MATLAB", &["matlab"], PERCENT_SIGN, &[("%{", "%}")], false, Nothing, Paragraphs, DOUBLED),
    lang!("Erlang", &["erl", "hrl"], PERCENT_SIGN, NONE, false, Str, Paragraphs, MULTILINE | TRIPLE_DQ),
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
    fn tells_lisp_from_opencl() {
        assert_eq!(name("a.cl", "\n;;; int2e\n(defun f (x) x)\n"), Some("Lisp"));
        assert_eq!(name("a.cl", "(load \"utility.cl\")\n"), Some("Lisp"));
        assert_eq!(name("a.cl", "__kernel void f(__global int *a) {}\n"), Some("Shader"));
        assert_eq!(name("a.cl", "#|\nParser\n|#\n"), Some("Lisp"));
        assert_eq!(name("a.cl", "#ifdef A\n"), Some("Shader"));
        assert_eq!(name("a.fs", "#version 330\nvoid main()\n{ }\n"), Some("Shader"));
        assert_eq!(name("a.fs", "let main x = x\n"), Some("F#"));
        assert_eq!(name("a.fs", "module A\nlet v = \"\"\"\nvoid main() { }\"\"\"\n"), Some("F#"));
        assert_eq!(name("a_fr.ts", "<?xml version=\"1.0\"?>\n<!DOCTYPE TS>\n"), None);
        assert_eq!(name("a_fr.ts", "<!DOCTYPE TS><TS>\n"), None);
        assert_eq!(name("a.v", "Lemma a : b.\nProof. auto. Qed.\n"), None);
        assert_eq!(name("a.v", "Require Import List.\n"), None);
        assert_eq!(name("a.v", "module a;\nendmodule\n"), Some("Verilog"));
        // A comment must not hide a file.
        assert_eq!(name("a.v", "// Require reset. Qed.\nmodule a;\nendmodule\n"), Some("Verilog"));
        assert_eq!(name("a.v", "/*\nQed.\n*/\n`define A 1\n"), Some("Verilog"));
    }

    #[test]
    fn tells_pascal_from_puppet() {
        assert_eq!(name("a.pp", "unit a;\ninterface\nimplementation\nEnd.\n"), Some("Pascal"));
        assert_eq!(name("a.pp", "# the backend.\nclass a::b (\n  $x = 1,\n) {\n  service { 'x': ensure => running }\n}\n"), None);
        assert_eq!(name("a.pas", "procedure a;\n"), Some("Pascal"));
    }

    #[test]
    fn tells_objective_c_from_matlab() {
        assert_eq!(name("a.m", "#import <Foundation/Foundation.h>\n"), Some("Objective-C"));
        assert_eq!(name("a.m", "@implementation Foo\n@end"), Some("Objective-C"));
        assert_eq!(name("a.m", "function y = f(x)\n% square\ny = x^2;\n"), Some("MATLAB"));
    }

    #[test]
    fn tells_flow_from_javascript() {
        for src in ["// @flow strict\n\nimport x", "/**\n * Copyright\n *\n * @flow\n */", "/* @flow */", "'use strict';\n// @flow"] {
            assert_eq!(name("a.js", src), Some("Flow"), "{src}");
            assert_eq!(name("a.jsx", src), Some("Flow"), "{src}");
            assert_eq!(name("a.ts", src), Some("TypeScript"), "{src}");
        }
        // Flow can be on for a whole project. Then no file says so.
        for src in [
            "import type { A } from './a';\n",
            "'use strict';\n\nexport type B = string;\n",
            "export default function c(d: string): string {\n}\n",
            "function e(\n  f: Array<(x: number) => void>,\n): void {\n}\n",
            "  async function g(): Promise<void> { }\n",
            "x = 1;\nfunction h({ a, b }: C): D { }\n",
        ] {
            assert_eq!(name("a.js", src), Some("Flow"), "{src}");
        }
        for src in [
            "function a(b = c ? d : e) { }\n",
            "x = y ? function (z) { } : function () { };\n",
            "// function a(b): what it does\n",
            "const schema = `\ntype Query {\n}`;\n",
            "function a(\n",
            "function a(b) // c\n{ }\n",
            "functions = { };\nx = y ? (z) : a;\n",
        ] {
            assert_eq!(name("a.js", src), Some("JavaScript"), "{src}");
        }
        for src in ["", "// @noflow", "// see @flowtype/parser", "// @flow-ignore", "import x from '@flow/x'", "@flows"] {
            assert_eq!(name("a.js", src), Some("JavaScript"), "{src}");
        }
    }

    #[test]
    fn reads_a_shebang_when_there_is_no_extension() {
        assert_eq!(name("bin/tool", "#!/usr/bin/env python3\n"), Some("Python"));
        assert_eq!(name("bin/tool", "#!/bin/sh\n"), Some("Shell"));
        assert_eq!(name("bin/tool", "#!/usr/bin/env node\n"), Some("JavaScript"));
        for (program, want) in [("ruby", "Ruby"), ("perl", "Perl"), ("php", "PHP"), ("lua5.4", "Lua"), ("luajit", "Lua"), ("Rscript", "R")]
        {
            assert_eq!(name("bin/tool", &format!("#!/usr/bin/{program} -w\n")), Some(want));
        }
        assert_eq!(name("bin/tool", "#!/usr/bin/awk -f\n"), None);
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
