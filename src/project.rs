//! A project as the engine sees it: its own code, and what the public can read about it.

use crate::excerpt::clean;
use crate::lang::{self, Lang};
use crate::left_out::{LeftOut, Why};
use crate::marks::{self, Kind, Reading};
use crate::phrase;
use crate::roles::{self, Role};
use crate::session::STARTS;
use crate::words;
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Files larger than this are data.
pub const MAX_FILE: usize = 1_500_000;
/// Documentation read per project, as words.
const MAX_WORDS: usize = 12_000_000;
/// Kept of a document that may say where the project comes from.
const MAX_PROSE: usize = 300_000;

#[derive(Debug)]
pub struct File {
    pub path: String,
    pub lang: &'static Lang,
    pub text: String,
    pub reading: Reading,
}

#[derive(Debug, Default)]
pub struct Project {
    pub name: String,
    pub commit: Option<String>,
    pub files: Vec<File>,
    pub left_out: LeftOut,
    /// Names that the documentation, type declarations or public headers mention.
    pub public_names: HashSet<u64>,
    /// The documentation as lowercase words, to look phrases up in.
    pub public_words: String,
    /// Documentation as written, with its path.
    pub prose: Vec<(String, String)>,
    /// Files like `x.d.ts`, until all code is there.
    declarations: Vec<Declaration>,
    /// Package manifests and odd licence files, as written. They take no part in the comparison.
    pub manifests: Vec<(String, String)>,
}

impl Project {
    pub fn new(name: &str) -> Self {
        Project { name: clean(name), ..Default::default() }
    }

    /// Adds a file. The order in which files arrive does not matter.
    pub fn add(&mut self, path: &str, bytes: &[u8]) {
        self.take(examine(path, bytes));
    }

    /// The same as [`Project::add`] for each file in turn, on all processors.
    pub fn add_all(&mut self, files: Vec<(String, Vec<u8>)>) {
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get()).min(16).min(files.len());
        if workers < 2 {
            return files.iter().for_each(|(path, bytes)| self.add(path, bytes));
        }
        let next = AtomicUsize::new(0);
        let work = || {
            let mut done = Vec::new();
            loop {
                let i = next.fetch_add(1, Relaxed);
                let Some((path, bytes)) = files.get(i) else { return done };
                done.push((i, examine(path, bytes)));
            }
        };
        let mut parts: Vec<(usize, Examined)> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..workers).map(|_| s.spawn(work)).collect();
            handles.into_iter().flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });
        parts.sort_by_key(|p| p.0);
        parts.into_iter().for_each(|p| self.take(p.1));
    }

    /// Adds a part of a specification: everything in it is public.
    pub fn add_spec(&mut self, path: &str, bytes: &[u8]) {
        if bytes.iter().take(3000).any(|b| *b == 0) {
            return;
        }
        let mut e = Examined::default();
        let text = String::from_utf8_lossy(bytes);
        let end = path.rsplit('.').next().unwrap_or("").to_lowercase();
        let marked_up = matches!(end.as_str(), "html" | "htm" | "xhtml" | "xml" | "bs");
        e.what = examine_docs(path, &if marked_up { without_tags(&text) } else { text.into_owned() }, &mut e.public_names);
        self.take(e);
    }

    /// Notes a file that was not read, because [`wants`] said so.
    pub fn skip(&mut self, path: &str, size: u64) {
        self.take(Examined { what: skipped(path, size), ..Default::default() });
    }

    fn take(&mut self, e: Examined) {
        self.manifests.extend(e.manifest);
        if let Some(words) = e.overview {
            self.publish(&words);
        }
        match e.what {
            What::Nothing => {}
            What::LeftOut(why, place) => self.left_out.add(why, &place),
            What::Docs { path, prose, words } => {
                if roles::is_declaration(&path) {
                    // Whether they document anything is known when all code is there.
                    self.declarations.push(Declaration { path, prose, words, names: e.public_names });
                    return;
                }
                self.document(path, prose, &words);
            }
            What::Code(file) => self.files.push(*file),
        }
        self.public_names.extend(e.public_names);
    }

    fn document(&mut self, path: String, prose: String, words: &str) {
        self.publish(words);
        self.prose.push((path, prose));
    }

    fn publish(&mut self, words: &str) {
        if self.public_words.len() < MAX_WORDS {
            self.public_words.push_str(words);
            // Phrases do not run from one document into the next.
            self.public_words.push_str(" |");
        }
    }

    /// A file like `index.d.ts` describes the interface of a package, and so it is documentation. But some
    /// projects have such a file next to every source file. Those only repeat the code with all that is internal.
    fn sort_declarations(&mut self) {
        let stem = |path: &str| path.rsplit('/').next().unwrap_or(path).split('.').next().unwrap_or("").to_string();
        let code: HashSet<String> = self.files.iter().map(|f| stem(&f.path)).collect();
        let repeats = |d: &Declaration| stem(&d.path) != "index" && code.contains(&stem(&d.path));
        let mut declarations = std::mem::take(&mut self.declarations);
        declarations.sort_by(|a, b| a.path.cmp(&b.path));
        let copies = declarations.iter().filter(|d| repeats(d)).count();
        let all_over = copies >= 5 && copies * 2 >= declarations.len();
        for d in declarations {
            if all_over && repeats(&d) {
                self.left_out.add(Why::Generated, &d.path);
            } else {
                self.public_names.extend(d.names);
                self.document(d.path, d.prose, &d.words);
            }
        }
    }

    /// Call this after the last file.
    pub fn finish(&mut self) {
        self.sort_declarations();
        self.public_words.push(' ');
        self.files.sort_by(|a, b| a.path.cmp(&b.path));
        self.prose.sort();
        self.manifests.sort();
    }

    /// Which of these phrases the documentation contains, word for word.
    pub fn mentions(&self, phrases: &HashSet<u64>) -> HashSet<u64> {
        self.search(phrases, &[Kind::Text, Kind::Comment], &[])
    }

    /// Which of these names a specification has, as a name or in words: "reset the insertion mode" for
    /// `resetInsertionMode`.
    pub fn spells(&self, names: &HashSet<u64>) -> HashSet<u64> {
        let mut found = self.search(names, &[Kind::Name], &["a", "an", "the"]);
        found.extend(names.intersection(&self.public_names));
        found
    }

    fn search(&self, wanted: &HashSet<u64>, kinds: &[Kind], skipped: &[&str]) -> HashSet<u64> {
        let mut found = HashSet::new();
        for document in self.public_words.split('|') {
            let words: Vec<&str> = document.split_ascii_whitespace().filter(|w| !skipped.contains(w)).collect();
            for kind in kinds {
                marks::phrases(*kind, &words, |h| {
                    if wanted.contains(&h) {
                        found.insert(h);
                    }
                });
            }
        }
        found
    }
}

/// Whether a file has to be read at all.
pub fn wants(path: &str, size: u64) -> bool {
    let useful = match roles::by_path(path) {
        Role::Code | Role::Docs => true,
        Role::Other => is_manifest(path),
        _ => false,
    };
    useful && size <= MAX_FILE as u64
}

/// What one file adds to a project. Finding out needs nothing but the file.
#[derive(Debug, Default)]
struct Examined {
    manifest: Option<(String, String)>,
    public_names: Vec<u64>,
    /// Words of documentation inside of code.
    overview: Option<String>,
    what: What,
}

/// A file that declares what another one defines.
#[derive(Debug, Clone)]
struct Declaration {
    path: String,
    prose: String,
    words: String,
    names: Vec<u64>,
}

#[derive(Debug, Default)]
enum What {
    #[default]
    Nothing,
    /// Also says where it is.
    LeftOut(Why, String),
    Docs {
        path: String,
        prose: String,
        words: String,
    },
    Code(Box<File>),
}

/// A file that [`wants`] does not ask for. Those that hold no code, like pictures, are not worth a word.
fn skipped(path: &str, size: u64) -> What {
    let role = roles::by_path(path);
    let large = matches!(role, Role::Code | Role::Docs) && size > MAX_FILE as u64;
    match if large { Some(Why::TooLarge) } else { Why::of(role) } {
        Some(why) => What::LeftOut(why, roles::folder(path, role).unwrap_or(path).into()),
        None => What::Nothing,
    }
}

fn examine(path: &str, bytes: &[u8]) -> Examined {
    let mut e = Examined::default();
    if !wants(path, bytes.len() as u64) {
        e.what = skipped(path, bytes.len() as u64);
        return e;
    }
    let text = String::from_utf8_lossy(bytes);
    let role = roles::by_path(path);
    if role == Role::Docs {
        // A report of ours is full of the names and comments of the original, but it documents nothing.
        if STARTS.iter().any(|s| text.starts_with(s)) {
            e.what = What::LeftOut(Why::Generated, path.into());
            return e;
        }
        e.what = examine_docs(path, &text, &mut e.public_names);
        return e;
    }
    if is_manifest(path) && bytes.len() <= MAX_PROSE {
        e.manifest = Some((path.replace('\\', "/"), text.to_string()));
    }
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
    let Some(lang) = lang::detect(path, text).filter(|_| role == Role::Code) else { return e };
    // A script without an extension is not known to be one until here.
    if let Some(folder) = roles::folder(path, Role::Hidden) {
        e.what = What::LeftOut(Why::Hidden, folder.into());
        return e;
    }
    e.what = match roles::by_content(text) {
        Role::Generated => What::LeftOut(Why::Generated, path.into()),
        Role::Minified => What::LeftOut(Why::Minified, path.into()),
        Role::Code => {
            if let Some(overview) = overview(path, lang, text) {
                e.public_names.extend(published(overview));
                e.overview = Some(spoken(overview));
            }
            examine_code(path, lang, text, &mut e.public_names)
        }
        // Not text at all.
        _ => What::Nothing,
    };
    e
}

fn examine_code(path: &str, lang: &'static Lang, text: &str, public: &mut Vec<u64>) -> What {
    // What a C library publishes in its headers is no secret.
    if path.split(['/', '\\']).any(|d| d == "include") && path.rsplit('.').next().is_some_and(|e| e.starts_with('h')) {
        public.extend(published(text));
    }
    let reading = marks::read(text, lang);
    What::Code(Box::new(File { path: path.replace('\\', "/"), lang, text: text.to_string(), reading }))
}

fn examine_docs(path: &str, text: &str, public: &mut Vec<u64>) -> What {
    public.extend(published(text));
    What::Docs { path: path.replace('\\', "/"), prose: text.chars().take(MAX_PROSE).collect(), words: spoken(text) }
}

/// The words of a text, each after a space.
fn spoken(text: &str) -> String {
    phrase::from_comment(text).iter().flat_map(|word| [" ", word]).collect()
}

/// The part of a source file that is published as the first page of the documentation, as on pkg.go.dev and docs.rs.
fn overview<'a>(path: &str, lang: &Lang, text: &'a str) -> Option<&'a str> {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match lang.name {
        "Go" => {
            let package = if text.starts_with("package ") { 0 } else { text.find("\npackage ")? + 1 };
            let before = &text[..package];
            let start = match before.rfind("/*") {
                // Nothing else is above it in this file.
                _ if file == "doc.go" => 0,
                Some(block) if before.ends_with("*/\n") => block,
                // Directly above, without an empty line in between.
                _ => before.rfind("\n\n").map_or(0, |i| i + 2),
            };
            Some(&before[start..])
        }
        "Rust" if file == "lib.rs" => {
            let inner = |l: &str| l.trim().is_empty() || l.trim_start().starts_with("//!");
            let end = text.split_inclusive('\n').take_while(|l| inner(l)).map(str::len).sum();
            Some(&text[..end])
        }
        "Python" if file == "__init__.py" => {
            let comment = |l: &&str| l.trim().is_empty() || l.starts_with('#');
            let start: usize = text.split_inclusive('\n').take_while(comment).map(str::len).sum();
            let rest = &text[start..];
            let rest = rest.strip_prefix(['r', 'u', 'R', 'U']).unwrap_or(rest);
            let quotes = ["\"\"\"", "\'\'\'"].into_iter().find(|q| rest.starts_with(q))?;
            rest[3..].find(quotes).map(|end| &rest[3..3 + end])
        }
        "Java" if file == "package-info.java" => Some(text),
        _ => None,
    }
    .filter(|t| !t.trim().is_empty())
}

/// Text of a web page. A `<` that starts no tag stays.
fn without_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let tag = rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
        // Tags are short. This also keeps the search from running to the end again and again.
        match rest.bytes().take(2000).position(|b| b == b'>') {
            Some(end) if tag => {
                out.push(' ');
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('<');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn published(text: &str) -> HashSet<u64> {
    let words = text.split(|c: char| !(c.is_alphanumeric() || c == '_'));
    words.filter_map(words::canonical).map(|name| marks::hash(Kind::Name, &name)).collect()
}

/// Files that describe a package, and licence files with an unusual name.
pub(crate) fn is_manifest(path: &str) -> bool {
    let file = path.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
    matches!(
        file.as_str(),
        "package.json"
            | "cargo.toml"
            | "pyproject.toml"
            | "setup.py"
            | "setup.cfg"
            | "composer.json"
            | "pom.xml"
            | "pubspec.yaml"
            | "go.mod"
    ) || [".gemspec", ".nuspec", ".csproj", ".podspec", ".cabal", ".opam"].iter().any(|e| file.ends_with(e))
        || ["license.", "licence.", "copying.", "notice."].iter().any(|s| file.starts_with(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::{Kind, hash};

    fn left_out(p: &Project) -> String {
        p.left_out.words(&str::to_string)
    }

    fn project(files: &[(&str, &str)]) -> Project {
        let mut p = Project::new("demo");
        for (path, text) in files {
            p.add(path, text.as_bytes());
        }
        p.finish();
        p
    }

    #[test]
    fn sorts_files_by_role() {
        let p = project(&[
            ("src/b.js", "function one() {}\nfunction two() {}\n"),
            ("src/a.js", "function three() {}\n"),
            ("test/a.js", "test('x', one)"),
            ("node_modules/x/i.js", "function four() {}"),
            ("dist/a.js", "x()"),
            ("a.min.js", "x()"),
            ("README.md", "# Demo\nCall `oneName`."),
            ("logo.png", "\u{0}"),
            ("src/made.js", "// Code generated by hand. DO NOT EDIT.\nx()\n"),
            (".eslintrc.js", "module.exports = {}\n"),
            (".github/CODEOWNERS", "* @someone\n"),
            (".github/workflows/ci.yml", "on: push\n"),
            (".husky/pre-commit", "#!/bin/sh\nnpm test\n"),
        ]);
        let paths: Vec<_> = p.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!((paths, p.prose.len()), (vec!["src/a.js", "src/b.js"], 1));
        let all = "1 test file (test), 1 bundled file (node_modules), 2 generated files (dist, src/made.js), 1 minified file (a.min.js), 2 hidden files (.eslintrc.js, .husky)";
        assert_eq!(left_out(&p), all);
    }

    #[test]
    fn documentation_makes_names_public() {
        let p = project(&[
            ("README.md", "Use `parseInline(text)` and set `max_nesting`.\n\nThrows \"Maximum nesting depth exceeded\"."),
            ("index.d.ts", "export declare function renderTokens(x: Token): string;"),
            ("include/api.h", "int api_open_file(const char *name);"),
            ("src/api.c", "static int hidden_helper(void) { return 1; }"),
        ]);
        for name in ["parse_inline", "max_nesting", "render_tokens", "api_open_file"] {
            assert!(p.public_names.contains(&hash(Kind::Name, name)), "{name}");
        }
        assert!(!p.public_names.contains(&hash(Kind::Name, "hidden_helper")));
        // Only headers are published, and only those in this folder.
        let p =
            project(&[("include/api.c", "int from_source;"), ("src/api.h", "int from_inside;"), ("include/x/api.hpp", "int from_header;")]);
        let known = |name: &str| p.public_names.contains(&hash(Kind::Name, name));
        assert_eq!([known("from_source"), known("from_inside"), known("from_header")], [false, false, true]);
    }

    #[test]
    fn declarations_next_to_every_source_file_are_not_documentation() {
        let names = ["parser", "lexer", "printer", "visitor", "scanner", "emitter"];
        let mut files: Vec<(String, String)> = Vec::new();
        for name in names {
            files.push((format!("src/{name}.js"), format!("export function {name}StepInside(a) {{ return a + 1 }}")));
            files.push((format!("src/{name}.d.ts"), format!("export function {name}StepInside(a: number): number;")));
        }
        files.push(("src/index.d.ts".into(), "export function publicEntry(): void;".into()));
        let public = |files: &[(String, String)], name: &str| {
            let p = project(&files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect::<Vec<_>>());
            let copies = left_out(&p).split(' ').next().and_then(|n| n.parse().ok()).unwrap_or(0);
            (p.public_names.contains(&marks::hash(Kind::Name, name)), p.prose.len(), copies)
        };
        // They repeat the code, with everything that is internal.
        assert_eq!(public(&files, "parser_step_inside"), (false, 1, 6));
        assert_eq!(public(&files, "public_entry"), (true, 1, 6));
        // A few of them describe the interface of a small package.
        assert_eq!(public(&files[..6], "parser_step_inside"), (true, 3, 0));
        // So do those that stand alone.
        let alone: Vec<_> = files.iter().filter(|f| f.0.ends_with(".d.ts")).cloned().collect();
        assert_eq!(public(&alone, "parser_step_inside"), (true, 7, 0));
        // Half of all is enough, and less is not.
        for (more, left) in [(5, 6), (6, 0)] {
            let others = (0..more).map(|n| (format!("types/other{n}.d.ts"), format!("export function other{n}Entry(): void;")));
            let all: Vec<_> = files.iter().cloned().chain(others).collect();
            assert_eq!(public(&all, "parser_step_inside").2, left, "{more}");
        }
    }

    #[test]
    fn the_overview_of_a_package_is_documentation() {
        let known = |path: &str, text: &str, name: &str| {
            let p = project(&[(path, text)]);
            assert_eq!((p.prose.len(), p.files.len()), (0, 1), "{path}");
            p.public_names.contains(&marks::hash(Kind::Name, name))
        };
        let go = "// Licence of paperHolder.\n\n// Package ring keeps chains.\n//\n//\tring.PruneChain(1)\npackage ring\n\n// keepSpare is inside.\nfunc keepSpare() {}\n";
        assert!(known("ring/doc.go", go, "prune_chain") && known("ring/doc.go", go, "paper_holder"));
        assert!(known("ring/ring.go", go, "prune_chain") && !known("ring/ring.go", go, "paper_holder"));
        assert!(!known("ring/doc.go", go, "keep_spare"));
        let block = "/*\nPackage ring has PruneChain.\n*/\npackage ring\n\nvar a = 1\n";
        assert!(known("ring/ring.go", block, "prune_chain"));
        let long = "/*\nPackage ring has PruneChain.\n\nThere is more.\n*/\npackage ring\n";
        assert!(known("ring/ring.go", long, "prune_chain"));
        let both = "/* Licence of paperHolder. */\n\n// Package ring has PruneChain.\npackage ring\n";
        assert!(known("ring/ring.go", both, "prune_chain") && !known("ring/ring.go", both, "paper_holder"));
        let java = "/** Start with {@code PruneChain}. */\npackage org.ring;\n";
        assert!(known("org/ring/package-info.java", java, "prune_chain") && !known("org/ring/Ring.java", java, "prune_chain"));
        let rust = "//! Call `prune_chain` first.\n\n// But keep_spare is inside.\nfn keep_spare() {}\n";
        assert!(known("src/lib.rs", rust, "prune_chain") && !known("src/lib.rs", rust, "keep_spare"));
        assert!(!known("src/inside.rs", rust, "prune_chain"));
        let python = "#!/usr/bin/env python\n\"\"\"Call prune_chain first.\"\"\"\n\ndef keep_spare(): pass\n";
        assert!(known("ring/__init__.py", python, "prune_chain") && !known("ring/__init__.py", python, "keep_spare"));
        assert!(!known("ring/inside.py", python, "prune_chain"));
    }

    #[test]
    fn the_wording_of_an_overview_is_public_too() {
        let p = project(&[("doc.go", "// Package ring keeps one spare block around so that pushes are free.\npackage ring\n")]);
        let said = |text: &str| {
            let mut all = HashSet::new();
            marks::phrases(Kind::Comment, &phrase::from_comment(text).iter().map(String::as_str).collect::<Vec<_>>(), |h| {
                all.insert(h);
            });
            assert!(!all.is_empty());
            p.mentions(&all).len() == all.len()
        };
        assert!(said("keeps one spare block around so that pushes are free"));
        assert!(!said("keeps two spare blocks behind so that pops are cheap"));
    }

    #[test]
    fn finds_phrases_in_the_documentation() {
        let docs = "Errors: `Maximum nesting depth exceeded`. We keep one spare block around so that the next push is free.";
        let p = project(&[("README.md", docs), ("docs/other.md", "Unexpected closing. Bracket found")]);
        let code = |text: &str| -> HashSet<u64> {
            let r = marks::read(text, lang::by_name("JavaScript").unwrap());
            r.marks.iter().filter(|m| matches!(m.kind, Kind::Text | Kind::Comment)).map(|m| m.hash).collect()
        };
        for known in [
            "throw 'maximum nesting depth exceeded'",
            "log('nesting depth')",
            "// keep one spare block around so that the next push is free",
        ] {
            assert!(!code(known).is_empty() && p.mentions(&code(known)) == code(known), "{known}");
        }
        // Not in this order, not whole words, and split between two sentences of two documents.
        for unknown in ["log('depth nesting')", "log('nesting dep')", "log('is free unexpected closing')"] {
            assert!(!code(unknown).is_empty() && p.mentions(&code(unknown)).is_empty(), "{unknown}");
        }
        assert!(p.mentions(&HashSet::new()).is_empty());
    }

    /// Somebody who writes a report into the original and compares again would get another score.
    #[test]
    fn reports_of_ours_are_no_documentation() {
        for start in crate::session::STARTS {
            for file in ["report.md", "report.html", "report.txt"] {
                let p = project(&[("a.c", "int open_file(void) { return 1; }"), (file, &format!("{start}\n`splice_bridge_vertex`"))]);
                assert_eq!(left_out(&p), format!("1 generated file ({file})"));
                assert!(p.public_names.is_empty() && p.prose.is_empty() && p.public_words.trim().is_empty(), "{file}: {start}");
            }
        }
    }

    #[test]
    fn scripts_without_an_extension_are_code() {
        let p = project(&[("bin/run", "#!/usr/bin/env python3\ndef main_loop():\n    pass\n"), ("Makefile", "all:\n\tcc x.c\n")]);
        assert_eq!(p.files.len(), 1);
        assert_eq!(p.files[0].lang.name, "Python");
    }

    #[test]
    fn odd_bytes_and_huge_files_do_no_harm() {
        let mut p = Project::new("demo");
        p.add("a.c", b"int caf\xE9(void) { return 1; }");
        p.add("b.c", &vec![b'x'; MAX_FILE + 1]);
        p.add("bin/tool", &vec![b'x'; MAX_FILE + 1]);
        p.add("", b"");
        p.add("../../etc/passwd.c", b"int x;");
        p.finish();
        assert_eq!((left_out(&p).as_str(), p.files.len()), ("2 files over 1.5 MB (b.c, bin/tool)", 2));
    }

    #[test]
    fn a_byte_order_mark_is_not_code() {
        let p = project(&[("a.cs", "\u{FEFF}class A { void openFile() { } }")]);
        assert_eq!(p.files[0].reading.funcs[0].name, "openFile");
    }

    #[test]
    fn many_files_at_once_give_the_same_project() {
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        for i in 0..300 {
            let (name, word) = (format!("part{i}"), format!("{}{}", char::from(b'a' + (i % 26) as u8), i));
            files.push((format!("src/{name}.js"), format!("function read{word}Value(x) {{ return x * {i}; }}").into_bytes()));
            files.push((format!("docs/{name}.md"), format!("Call `read{word}Value` first.").into_bytes()));
        }
        files.push(("node_modules/x/index.js".into(), b"let x;".to_vec()));
        files.push(("package.json".into(), b"{}".to_vec()));
        files.push(("src/huge.js".into(), vec![b' '; MAX_FILE + 1]));
        files.push(("src/bad.js".into(), vec![0xff, 0xfe, 0x00, 0x7b]));
        let mut one = Project::new("p");
        for (path, bytes) in &files {
            one.add(path, bytes);
        }
        let mut all = Project::new("p");
        all.add_all(files);
        assert_eq!(one.left_out, all.left_out);
        assert_eq!(one.public_names, all.public_names);
        assert_eq!(one.public_words, all.public_words);
        assert_eq!((&one.prose, &one.manifests), (&all.prose, &all.manifests));
        assert_eq!(one.files.len(), all.files.len());
        for (a, b) in one.files.iter().zip(&all.files) {
            assert_eq!((&a.path, &a.text, &a.reading.marks), (&b.path, &b.text, &b.reading.marks));
        }
    }

    #[test]
    fn knows_which_files_to_read() {
        for path in ["src/a.rs", "README.md", "LICENSE", "package.json", "bin/tool", "docs/x.rst"] {
            assert!(wants(path, 100), "{path}");
        }
        for path in ["logo.png", "a.wasm", "tests/a.py", "node_modules/x/package.json", "vendor/lib/a.c", "x.min.js"] {
            assert!(!wants(path, 100), "{path}");
        }
        assert!(!wants("src/table.c", MAX_FILE as u64 + 1));
        assert!(is_manifest("a/LICENSE.MIT") && is_manifest("x.gemspec") && !is_manifest("licences.c") && !is_manifest("a.json"));
        // The project notes what it does not read.
        let mut p = project(&[]);
        for (path, size) in [("a.png", 9), ("node_modules/a.js", 9), ("x.min.js", 9), ("src/big.c", MAX_FILE as u64 + 1)] {
            p.skip(path, size);
        }
        assert_eq!(left_out(&p), "1 bundled file (node_modules), 1 minified file (x.min.js), 1 file over 1.5 MB (src/big.c)");
    }

    #[test]
    fn the_first_page_of_the_documentation_is_exact() {
        let go = |file: &str, text: &'static str| overview(file, lang::by_name("Go").unwrap(), text);
        assert_eq!(go("a.go", "// Copyright x\n\n// Package a\npackage a\n"), Some("// Package a\n"));
        assert_eq!(go("a.go", "// Build\n\n/* Package a\n\nb */\npackage a\n"), Some("/* Package a\n\nb */\n"));
        assert_eq!(go("x/doc.go", "// Copyright x\n\n// Package a\npackage a\n"), Some("// Copyright x\n\n// Package a\n"));
        assert_eq!(go("a.go", "// Copyright x\n\npackage a\n"), None);
        assert_eq!(without_tags("a<b>c</b>d < e<!-- f -->g"), "a c d < e g");
    }

    #[test]
    fn packed_code_is_named_and_not_read() {
        let packed = "function a(b){return b}var c=a(1);".repeat(300);
        assert!(matches!(examine("lib/x.js", packed.as_bytes()).what, What::LeftOut(Why::Minified, path) if path == "lib/x.js"));
    }

    #[test]
    fn a_specification_is_text_whatever_its_name() {
        let mut p = Project::new("spec");
        p.add_spec("rfc.html", b"<p>The <code>sealed_frame_header</code> must be<br>sent before any other frame.</p>");
        p.add_spec("grammar.ebnf", b"rule = window_update_size ;");
        p.add_spec("logo.png", b"\x89PNG\0\0\0");
        p.add_spec("rules.html", b"<p>If count < lower_bound_words and size > upper_bound_words, stop.</p>");
        assert_eq!(p.prose.len(), 3);
        let has = |n: &str| p.public_names.contains(&marks::hash(Kind::Name, &words::canonical(n).unwrap()));
        assert!(has("sealedFrameHeader") && has("window_update_size") && !has("code"));
        assert!(has("lower_bound_words") && has("upper_bound_words"));
        assert!(p.public_words.contains("must be sent before any other frame"), "{}", p.public_words);
    }
}
