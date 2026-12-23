//! A project as the engine sees it: its own code, and what the public can read about it.

use crate::lang::{self, Lang};
use crate::marks::{self, Kind, Reading};
use crate::phrase;
use crate::roles::{self, Role};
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
    /// Tests and examples are read, but reported apart.
    pub test: bool,
}

/// How many files were set aside, and why.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Counts {
    pub code: usize,
    pub tests: usize,
    pub docs: usize,
    pub vendored: usize,
    pub generated: usize,
    pub minified: usize,
    pub too_large: usize,
    pub lines: usize,
}

#[derive(Debug, Default)]
pub struct Project {
    pub name: String,
    pub commit: Option<String>,
    pub files: Vec<File>,
    pub counts: Counts,
    /// Names that the documentation, type declarations or public headers mention.
    pub public_names: HashSet<u64>,
    /// The documentation as lowercase words, to look phrases up in.
    pub public_words: String,
    /// Documentation as written, with its path.
    pub prose: Vec<(String, String)>,
    /// Package manifests and odd licence files, as written. They take no part in the comparison.
    pub manifests: Vec<(String, String)>,
}

impl Project {
    pub fn new(name: &str) -> Self {
        Project { name: name.to_string(), ..Default::default() }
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

    /// Counts a file that was not read, because [`wants`] said so.
    pub fn skip(&mut self, path: &str, size: u64) {
        let what = match roles::by_path(path) {
            Role::Vendored => What::Vendored,
            Role::Generated => What::Generated,
            Role::Minified => What::Minified,
            Role::Docs if size > MAX_FILE as u64 => What::TooLarge,
            Role::Code | Role::Test if size > MAX_FILE as u64 && lang::detect(path, "").is_some() => What::TooLarge,
            _ => What::Nothing,
        };
        self.take(Examined { what, ..Default::default() });
    }

    fn take(&mut self, e: Examined) {
        self.manifests.extend(e.manifest);
        self.public_names.extend(e.public_names);
        match e.what {
            What::Nothing => {}
            What::Vendored => self.counts.vendored += 1,
            What::Generated => self.counts.generated += 1,
            What::Minified => self.counts.minified += 1,
            What::TooLarge => self.counts.too_large += 1,
            What::Docs { path, prose, words } => {
                self.counts.docs += 1;
                if self.public_words.len() < MAX_WORDS {
                    self.public_words.push_str(&words);
                    // Phrases do not run from one document into the next.
                    self.public_words.push_str(" |");
                }
                self.prose.push((path, prose));
            }
            What::Code(file) => {
                if file.test {
                    self.counts.tests += 1;
                } else {
                    self.counts.code += 1;
                    self.counts.lines += file.text.lines().count();
                }
                self.files.push(*file);
            }
        }
    }

    /// Call this after the last file.
    pub fn finish(&mut self) {
        self.public_words.push(' ');
        self.files.sort_by(|a, b| (a.test, &a.path).cmp(&(b.test, &b.path)));
        self.prose.sort();
        self.manifests.sort();
    }

    /// Which of these phrases the documentation contains, word for word.
    pub fn mentions(&self, phrases: &HashSet<u64>) -> HashSet<u64> {
        let mut found = HashSet::new();
        for document in self.public_words.split('|') {
            let words: Vec<&str> = document.split_ascii_whitespace().collect();
            for kind in [Kind::Text, Kind::Comment] {
                marks::phrases(kind, &words, |h| {
                    if phrases.contains(&h) {
                        found.insert(h);
                    }
                });
            }
        }
        found
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Read,
    Skip,
}

/// Whether a file has to be read at all.
pub fn wants(path: &str, size: u64) -> Wanted {
    let useful = matches!(roles::by_path(path), Role::Code | Role::Test | Role::Docs) || is_manifest(path);
    if useful && size <= MAX_FILE as u64 { Wanted::Read } else { Wanted::Skip }
}

/// What one file adds to a project. Finding out needs nothing but the file.
#[derive(Debug, Default)]
struct Examined {
    manifest: Option<(String, String)>,
    public_names: Vec<u64>,
    what: What,
}

#[derive(Debug, Default)]
enum What {
    #[default]
    Nothing,
    Vendored,
    Generated,
    Minified,
    TooLarge,
    Docs {
        path: String,
        prose: String,
        words: String,
    },
    Code(Box<File>),
}

fn examine(path: &str, bytes: &[u8]) -> Examined {
    let mut e = Examined::default();
    let role = roles::by_path(path);
    if matches!(role, Role::Other | Role::Code) && is_manifest(path) && bytes.len() <= MAX_PROSE {
        e.manifest = Some((path.replace('\\', "/"), String::from_utf8_lossy(bytes).into_owned()));
    }
    let large = bytes.len() > MAX_FILE;
    e.what = match role {
        Role::Other => What::Nothing,
        Role::Vendored => What::Vendored,
        Role::Generated => What::Generated,
        Role::Minified => What::Minified,
        Role::Docs if large => What::TooLarge,
        Role::Docs => examine_docs(path, &String::from_utf8_lossy(bytes), &mut e.public_names),
        Role::Code | Role::Test => {
            let text = String::from_utf8_lossy(bytes);
            let text = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
            match lang::detect(path, text) {
                None => What::Nothing,
                Some(_) if large => What::TooLarge,
                Some(lang) => match roles::by_content(text) {
                    Role::Generated => What::Generated,
                    Role::Minified => What::Minified,
                    Role::Code => examine_code(path, lang, text, role == Role::Test, &mut e.public_names),
                    // Not text at all.
                    _ => What::Nothing,
                },
            }
        }
    };
    e
}

fn examine_code(path: &str, lang: &'static Lang, text: &str, test: bool, public: &mut Vec<u64>) -> What {
    // What a C library publishes in its headers is no secret.
    let header = path.split(['/', '\\']).any(|d| d == "include") && path.rsplit('.').next().is_some_and(|e| e.starts_with('h'));
    if header && !test {
        public.extend(published(text));
    }
    let reading = marks::read(text, lang);
    What::Code(Box::new(File { path: path.replace('\\', "/"), lang, text: text.to_string(), reading, test }))
}

fn examine_docs(path: &str, text: &str, public: &mut Vec<u64>) -> What {
    public.extend(published(text));
    let mut words = String::new();
    for word in phrase::from_comment(text) {
        words.push(' ');
        words.push_str(&word);
    }
    What::Docs { path: path.replace('\\', "/"), prose: text.chars().take(MAX_PROSE).collect(), words }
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
        "package.json" | "cargo.toml" | "pyproject.toml" | "setup.py" | "setup.cfg" | "composer.json" | "pom.xml" | "pubspec.yaml"
    ) || [".gemspec", ".nuspec", ".csproj", ".podspec", ".cabal", ".opam"].iter().any(|e| file.ends_with(e))
        || ["license.", "licence.", "copying.", "notice."].iter().any(|s| file.starts_with(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::{Kind, hash};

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
        ]);
        let paths: Vec<_> = p.files.iter().map(|f| (f.path.as_str(), f.test)).collect();
        assert_eq!(paths, [("src/a.js", false), ("src/b.js", false), ("test/a.js", true)]);
        let want = Counts { code: 2, tests: 1, docs: 1, vendored: 1, generated: 1, minified: 1, too_large: 0, lines: 3 };
        assert_eq!(p.counts, want);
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
        p.add("", b"");
        p.add("../../etc/passwd.c", b"int x;");
        p.finish();
        assert_eq!(p.counts.too_large, 1);
        assert_eq!(p.counts.code, 2);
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
        assert_eq!(one.counts, all.counts);
        assert_eq!(one.public_names, all.public_names);
        assert_eq!(one.public_words, all.public_words);
        assert_eq!((&one.prose, &one.manifests), (&all.prose, &all.manifests));
        assert_eq!(one.files.len(), all.files.len());
        for (a, b) in one.files.iter().zip(&all.files) {
            assert_eq!((&a.path, &a.text, a.test, &a.reading.marks), (&b.path, &b.text, b.test, &b.reading.marks));
        }
    }

    #[test]
    fn knows_which_files_to_read() {
        for path in ["src/a.rs", "README.md", "LICENSE", "package.json", "tests/a.py", "bin/tool", "docs/x.rst"] {
            assert_eq!(wants(path, 100), Wanted::Read, "{path}");
        }
        for path in ["logo.png", "a.wasm", "node_modules/x/index.js", "vendor/lib/a.c", "x.min.js"] {
            assert_eq!(wants(path, 100), Wanted::Skip, "{path}");
        }
        assert_eq!(wants("src/table.c", MAX_FILE as u64 + 1), Wanted::Skip);
        // The project counts what it does not read.
        let mut p = project(&[]);
        for (path, size) in [("a.png", 9), ("node_modules/a.js", 9), ("x.min.js", 9), ("src/big.c", MAX_FILE as u64 + 1)] {
            p.skip(path, size);
        }
        assert_eq!((p.counts.vendored, p.counts.minified, p.counts.too_large, p.counts.code), (1, 1, 1, 0));
    }

    #[test]
    fn a_specification_is_text_whatever_its_name() {
        let mut p = Project::new("spec");
        p.add_spec("rfc.html", b"<p>The <code>sealed_frame_header</code> must be<br>sent before any other frame.</p>");
        p.add_spec("grammar.ebnf", b"rule = window_update_size ;");
        p.add_spec("logo.png", b"\x89PNG\0\0\0");
        assert_eq!(p.counts.docs, 2);
        let has = |n: &str| p.public_names.contains(&marks::hash(Kind::Name, &words::canonical(n).unwrap()));
        assert!(has("sealedFrameHeader") && has("window_update_size") && !has("code"));
        assert!(p.public_words.contains("must be sent before any other frame"), "{}", p.public_words);
    }
}
