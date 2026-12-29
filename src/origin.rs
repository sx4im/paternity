//! What a project says about where it comes from: credits, licence and copyright lines.

use crate::lex::{Kind, Tok, lex};
use crate::project::Project;
use crate::roles::{self, Role};
use std::collections::HashSet;

/// A sentence that names another project as a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credit {
    pub path: String,
    pub line: u32,
    pub text: String,
    /// The sentence says that it does not come from there.
    pub denied: bool,
}

/// Credits shown per project.
pub const MOST: usize = 6;
/// Longest sentence shown.
const WIDTH: usize = 240;
/// Words between the verb and the name, at most.
const REACH: usize = 10;

/// These say where code comes from when `from` stands between them and the name.
const MOVED: &[&str] = &[
    "ported",
    "port",
    "translated",
    "transliterated",
    "rewritten",
    "converted",
    "adapted",
    "derived",
    "copied",
    "taken",
    "borrowed",
    "forked",
    "lifted",
    "extracted",
];
/// These do when `of` stands there.
const NOUNS: &[&str] = &[
    "port",
    "ports",
    "porting",
    "translation",
    "transliteration",
    "conversion",
    "rewrite",
    "reimplementation",
    "adaptation",
    "derivative",
    "fork",
];
/// Weaker words, with what must follow them.
const LEANS: &[(&str, &[&str])] = &[
    ("based", &["on", "off", "upon", "from"]),
    ("inspired", &["by"]),
    ("modeled", &["on", "after"]),
    ("modelled", &["on", "after"]),
    ("clone", &["of"]),
    ("implementation", &["of"]),
    ("mirror", &["the"]),
    ("mirrors", &["the"]),
    ("follows", &[]),
];
/// Names of formats and standards.
const FORMATS: &[&str] = &[
    "yaml",
    "toml",
    "json",
    "xml",
    "html",
    "css",
    "markdown",
    "commonmark",
    "sql",
    "http",
    "graphql",
    "regex",
    "semver",
    "csv",
    "protobuf",
    "ldap",
    "ical",
    "ssh",
    "smtp",
    "mqtt",
    "dns",
    "svg",
    "pdf",
    "rss",
    "websocket",
];
/// Modules that come with a language, and that projects have as a name too.
const STANDARD: &str = "abc accelerate algorithm android any app_kit argparse array assert ast async_hooks asyncio atexit atomic barrier base64 bdb benchmark \
    binascii bisect bit bitset buffer builtins bz2 c_profile calendar charconv charts child_process chrono cluster cmath cmd code codecs \
    codecvt codeop collections colorsys combine compare compileall complex concepts concurrent condition_variable configparser console \
    constants contextlib contextvars copy copyreg core_data core_graphics core_image core_location core_ml coroutine crypto crypto_kit \
    cryptokit csv ctype ctypes curses dart dataclasses date datetime dbm decimal deque dgram diagnostics_channel difflib digest dirent dis \
    dispatch dlfcn dns doctest domain email encodings enum epoll erb errno errors events exception execution expected faulthandler fcntl \
    fenv filecmp fileinput filesystem fileutils flat_map flat_set float fnmatch format forward_list forwardable foundation fractions fs \
    fstream ftplib functional functools future gc generator genericpath getopt getpass gettext glob graphlib grp gzip hashlib \
    hazard_pointer heapq hmac html http http2 https ifaddrs imaplib importlib initializer_list inotify inplace_vector inspect inspector \
    inttypes io iomanip ios iosfwd iostream ipaddress iso646 istream iterator itertools java javax json keyword kotlin kotlinx langinfo \
    latch libgen limits linalg linecache link list locale logger logging lzma mailbox map marshal math matrix mdspan memory \
    memory_resource metal mimetypes mman mmap module modulefinder monitor msvcrt multiprocessing mutex net netdb netrc network new nt \
    ntpath numbers numeric observation observer opcode open3 openssl operator optional optparse os ostream path pathlib pathname pdb \
    perf_hooks pickle pickletools pkgutil platform plistlib poll poplib posix posixpath pprint prime print process profile pstats psych \
    pthread pty punycode pwd py_compile pyclbr pydoc pyexpat querystring queue quopri random ranges ratio rcu re readline regex repl \
    reprlib resource ripper rlcompleter runpy scala sched scope scoped_allocator sea secrets select selectors semaphore set setjmp \
    shared_mutex shelve shlex shutil signal singleton site smtplib socket socketserver source_location span spanstream spawn sqlite \
    sqlite3 ssl sstream stack stacktrace stat statistics stdalign stdarg stdatomic stdbool stddef stdexcept stdfloat stdint stdio stdlib \
    stdnoreturn stop_token stream streambuf string string_decoder string_view stringio stringprep strings strscan strstream struct \
    subprocess swift swift_data swift_ui symtable syncstream syntax sys sysconfig syslog system system_error tabnanny tarfile telnetlib \
    tempfile termios test testing text_encoding textwrap tgmath thread threading threads time timeit timeout timers tkinter tls tmpdir \
    token tokenize tomllib trace trace_events traceback tracemalloc tsort tty tuple turtle type_traits typeindex typeinfo types typing \
    uchar ui_kit unicodedata unistd unittest unordered_map unordered_set uri url urllib util utility utime uuid v8 valarray variant vector \
    venv version vision vm wait warnings wasi wave wchar wctype weakref webbrowser webrick widget_kit windows winreg winsock2 winsound \
    wordexp worker_threads wsgiref xml xmlrpc zipapp zipfile zipimport zlib zoneinfo";
/// "Client IP and port", as opposed to a port of something.
const NETWORK: &[&str] = &["ip", "host", "hostname", "client", "server", "address", "tcp", "udp", "serial", "socket"];
const DENIALS: &[&str] = &["not", "never", "isn", "nor", "neither", "without", "no"];
/// Wording of a claim of independence. A `*` stands for up to four words.
const CLAIMS: &[&str] = &[
    "clean room",
    "cleanroom",
    "written from scratch",
    "rewritten from scratch",
    "implemented from scratch",
    "implementation from scratch",
    "built from scratch",
    "from scratch implementation",
    "independent implementation",
    "independent reimplementation",
    "independently written",
    "without looking at * source",
    "without reading * source",
    "never looked at * source",
    "not looked at * source",
    "shares no code",
    "contains no code from",
    "does not contain * code from",
    "no source code was",
];
/// Endings of project names that people leave out.
const SUFFIXES: &[&str] = &[
    "js", "ts", "py", "rs", "go", "c", "cc", "cpp", "h", "hpp", "java", "lua", "rb", "php", "net", "cs", "jl", "swift", "python", "rust",
    "lib",
];

/// Sentences in `project` that say it comes from, or is modelled on, a project called `name`, and the
/// first place that has the name without saying so.
pub fn credits(project: &Project, name: &str) -> (Vec<Credit>, Option<(String, u32)>) {
    let plain = name_words(name);
    let full = match plain.as_slice() {
        [] => return (Vec::new(), None),
        words if means_anything(words) => owner(name).map_or(Vec::new(), |o| [o, plain.clone()].concat()),
        _ => plain.clone(),
    };
    let short = match full.split_last() {
        Some((last, rest)) if !rest.is_empty() && SUFFIXES.contains(&last.as_str()) && !FORMATS.contains(&rest[0].as_str()) => {
            rest.to_vec()
        }
        _ => Vec::new(),
    };
    let documents = project.prose.iter().map(|(p, t)| (p.as_str(), t.as_str(), Source::Prose));
    let manifests = project.manifests.iter().map(|(p, t)| (p.as_str(), t.as_str(), Source::Fields));
    let code = project.files.iter().map(|f| (f.path.as_str(), f.text.as_str(), Source::Code));
    // Where it stands, and the credit.
    let mut found: Vec<((usize, usize, usize), Credit)> = Vec::new();
    let mut known: HashSet<Vec<String>> = HashSet::new();
    let mut named: Option<(usize, usize, &str, u32)> = None;
    for (path, text, source) in documents.chain(manifests).chain(code) {
        if !contains_word(text, &plain[0]) {
            continue;
        }
        let (weight, depth) = (weight(path), path.matches('/').count());
        for sentence in sentences(text, source) {
            let words = sentence.words();
            let strength =
                [(&full, false), (&short, true)].iter().filter_map(|(n, strict)| credit(&words, &sentence.text, n, *strict)).min();
            let only_named = || credit(&words, &sentence.text, &plain, false).map(|(_, at)| (NAMED, at));
            let Some((strength, at)) = strength.or_else(only_named) else { continue };
            if strength == NAMED {
                let here = (weight, depth, path, sentence.line_at(at));
                named = Some(named.map_or(here, |n| n.min(here)));
                continue;
            }
            // The same words again are no news.
            if known.insert(words.iter().map(|w| w.text.clone()).collect()) {
                let line = sentence.line_at(at);
                let denied = strength == DENIED;
                let credit = Credit { path: path.to_string(), line, text: cut(&sentence.text, at), denied };
                found.push(((weight, strength, depth), credit));
            }
        }
    }
    found.sort_by(|a, b| (a.0, &a.1.path, a.1.line).cmp(&(b.0, &b.1.path, b.1.line)));
    (found.into_iter().take(MOST).map(|f| f.1).collect(), named.map(|(_, _, path, line)| (path.to_string(), line)))
}

/// The first place where the code of `rewrite` imports `original`. A plugin or a client does that, a rewrite hardly ever.
pub fn imports(rewrite: &Project, original: &Project) -> Option<(String, u32)> {
    let mut name = name_words(&original.name);
    if name.len() > 1 && name.last().is_some_and(|n| SUFFIXES.contains(&n.as_str())) {
        name.pop();
    }
    if name.is_empty() || means_anything(&name) || STANDARD.split_whitespace().any(|module| module == name.join("_")) {
        return None;
    }
    let is_name = |parts: &[&str]| {
        let mut words = Vec::new();
        parts.iter().take(name.len()).any(|part| {
            words.extend(name_words(part));
            words == name
        })
    };
    // A rewrite often has a module of the same name.
    let has_name = |path: &str| {
        let parts: Vec<&str> = path.split(['/', '.']).collect();
        (0..parts.len()).any(|i| is_name(&parts[i..]))
    };
    if name_words(&rewrite.name) == name || rewrite.files.iter().any(|f| has_name(&f.path)) {
        return None;
    }
    let owner = owner(&original.name);
    let is_original = |path: &str| {
        let parts: Vec<&str> = path.split(['/', '.', ':', '\\']).filter(|p| !p.is_empty()).collect();
        let starts = |i: usize| i == 0 || matches!(parts[..i], ["com" | "org" | "io" | "net"]) || owner == Some(name_words(parts[i - 1]));
        !path.starts_with('.') && (0..parts.len()).any(|i| starts(i) && is_name(&parts[i..]))
    };
    let langs: HashSet<&str> = original.files.iter().map(|f| f.lang.name).collect();
    let script = original.files.iter().any(|f| f.lang.is_script());
    let mut files: Vec<_> = rewrite.files.iter().filter(|f| langs.contains(f.lang.name) || script && f.lang.is_script()).collect();
    files.sort_by_key(|f| &f.path);
    // A copy that has kept the namespace of the original imports itself.
    let has_namespace = |line: &str, words: &[&str]| {
        let name = words.iter().find_map(|word| line.strip_prefix(word));
        name.is_some_and(|n| is_original(n.trim_end_matches([' ', ';', '{', '}'])))
    };
    let mut modules = rewrite.manifests.iter().filter(|m| m.0.ends_with("go.mod")).flat_map(|m| m.1.lines());
    if modules.any(|l| has_namespace(l, &["module "]))
        || files.iter().any(|f| f.text.lines().any(|l| has_namespace(l, &["namespace ", "package ", "mod ", "pub mod "])))
    {
        return None;
    }
    files.into_iter().find_map(|f| {
        let mut toks = None;
        let mut next = 0;
        f.text.split_inclusive('\n').enumerate().find_map(|(n, line)| {
            let start = next;
            next += line.len();
            let (at, path, more) = imported(line, f.lang.name)?;
            // The packages that come with Go have no domain.
            let comes_with_go = f.lang.name == "Go" && !path.split('/').next()?.contains('.');
            if comes_with_go || !is_original(path) && !more.split(',').any(|m| is_original(m.split_whitespace().next().unwrap_or(""))) {
                return None;
            }
            let toks = toks.get_or_insert_with(|| lex(&f.text, f.lang));
            imports_at(&f.text, toks, start + at).then(|| (f.path.clone(), n as u32 + 1))
        })
    })
}

/// If a line looks as if it imports something: where that starts, the package or the path to it, and what Python has after it.
fn imported<'a>(line: &'a str, lang: &str) -> Option<(usize, &'a str, &'a str)> {
    let mut code = if lang == "Python" { line.split('#').next().unwrap_or("") } else { line }.trim();
    for word in ["pub ", "global ", "#[macro_use] "] {
        code = code.strip_prefix(word).unwrap_or(code);
    }
    let start = code.as_ptr() as usize - line.as_ptr() as usize;
    let (keyword, rest) = code.split_at(code.find([' ', '\t', '(', '"', '\'', '<']).unwrap_or(code.len()));
    let (at, rest) = match keyword {
        "from" if !matches!(lang, "Python" | "Nim") && !rest.contains(['"', '\'']) => return None,
        "import" | "from" | "require" | "#include" => (0, rest),
        "use" if matches!(lang, "Rust" | "PHP" | "Perl" | "Elixir") => (0, rest),
        "using" if matches!(lang, "C#" | "Julia") && !rest.contains(['(', '=']) => (0, rest),
        "library" if lang == "R" => (0, rest),
        "#" => (0, rest.trim_start().strip_prefix("include")?),
        "extern" if rest.trim_start().starts_with("crate ") => (0, rest),
        "}" | "export" if code.contains(" from ") => {
            let module = code.split(" from ").last().filter(|m| m.trim_start().starts_with(['"', '\'']))?;
            (0, module)
        }
        // One package on each line, with a name of its own if need be.
        _ if lang == "Go" && package_of_go(code) => {
            let quote = code.find('"')?;
            (quote + 1, &code[quote..])
        }
        _ => {
            let at = code.find("require(").or_else(|| code.find("import("))?;
            (at, &code[at..])
        }
    };
    let word = || rest.split([' ', '\t', '(', ';', '<', '>']).find(|w| !matches!(*w, "" | "static" | "crate" | "function" | "const"));
    let path = rest.split(['"', '\'']).nth(1).or_else(word)?.trim_start_matches('@');
    let more = rest.split_once(',').filter(|_| lang == "Python" && keyword == "import").map_or("", |(_, more)| more);
    Some((start + at, path, more))
}

/// A line in the brackets after `import`: `"path"` or `name "path"`, and maybe a comment.
fn package_of_go(code: &str) -> bool {
    let code = code.split(" //").next().unwrap_or("").trim_end();
    code.ends_with('"') && code.split_whitespace().count() < 3
}

/// Is this code, and not a comment or a part of a string? A string by itself has to be in a list after `import`, as in Go.
fn imports_at(src: &str, toks: &[Tok], at: usize) -> bool {
    const FAR: usize = 1000;
    let Ok(i) = toks.binary_search_by_key(&at, |t| t.start as usize) else { return false };
    let mut before = toks[..i].iter().rev().take(FAR).filter(|t| t.kind != Kind::Str).map(|t| t.text(src));
    match toks[i].kind {
        Kind::Ident | Kind::Punct => true,
        Kind::Str => before.find(|t| matches!(*t, "(" | ")")) == Some("(") && before.next() == Some("import"),
        _ => false,
    }
}

/// Where a reader looks first.
fn weight(path: &str) -> usize {
    let file = path.rsplit('/').next().unwrap_or("").to_lowercase();
    let starts = |names: &[&str]| names.iter().any(|n| file.starts_with(n));
    // `README.ja.md` repeats what `README.md` says.
    if file.strip_prefix("readme").is_some_and(|rest| rest.is_empty() || rest.rfind('.') == Some(0)) {
        0
    } else if starts(&["readme", "license", "licence", "copying", "copyright", "notice", "authors", "credits"]) {
        1
    } else if file.contains(".") && crate::project::is_manifest(path) {
        2
    } else if roles::by_path(path) == Role::Code {
        3
    } else if starts(&["change", "history", "news", "release"]) {
        5
    } else {
        4
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Prose,
    /// One field per line.
    Fields,
    Code,
}

/// Sentences in the documentation that claim independence, such as "a clean-room implementation".
pub fn claims(project: &Project) -> Vec<Credit> {
    let claims: Vec<Vec<&str>> = CLAIMS.iter().map(|c| c.split(' ').collect()).collect();
    let mut found: Vec<Credit> = Vec::new();
    let mut known: HashSet<String> = HashSet::new();
    for (path, text) in project.prose.iter().chain(&project.manifests) {
        for sentence in sentences(text, Source::Prose) {
            let words = sentence.words();
            let Some(first) = (0..words.len()).find(|&i| claims.iter().any(|c| says(&words[i..], c))) else { continue };
            let (at, text) = (words[first].start, cut(&sentence.text, words[first].start));
            if known.insert(text.clone()) {
                found.push(Credit { path: path.clone(), line: sentence.line_at(at), text, denied: false });
            }
        }
    }
    found.sort_by(|a, b| (a.path.matches('/').count(), &a.path, a.line).cmp(&(b.path.matches('/').count(), &b.path, b.line)));
    found.truncate(MOST);
    found
}

/// Do these words start with the pattern?
fn says(words: &[Word], pattern: &[&str]) -> bool {
    match pattern {
        [] => true,
        ["*", rest @ ..] => (0..=4.min(words.len())).any(|skip| says(&words[skip..], rest)),
        [first, rest @ ..] => words.first().is_some_and(|w| w.text == *first) && says(&words[1..], rest),
    }
}

/// A project with such a name has to be named with its owner.
fn means_anything(name: &[String]) -> bool {
    matches!(name, [only] if only.chars().count() < 2 || FORMATS.contains(&only.as_str()))
}

/// The owner in `owner/repo`, or in the address of a repository.
fn owner(name: &str) -> Option<Vec<String>> {
    let path = name.split("://").last()?.split(':').next()?.trim_matches('/');
    let mut parts = path.rsplit('/');
    parts.next()?;
    let owner = split_words(parts.next()?).into_iter().map(|w| w.text).collect::<Vec<_>>();
    (!owner.is_empty()).then_some(owner)
}

/// `https://github.com/janl/mustache.js.git` is called `mustache js`.
fn name_words(name: &str) -> Vec<String> {
    let name = name.trim_end_matches('/').trim_end_matches(".git");
    let name = match name.rfind(':') {
        // A folder within a repository, but not the scheme of an address.
        Some(at) if !name[at..].starts_with("://") => &name[..at],
        _ => name,
    };
    let last = name.trim_end_matches('/').rsplit(['/', '\\']).next().unwrap_or("");
    split_words(last).into_iter().map(|w| w.text).collect()
}

struct Word {
    text: String,
    start: usize,
    end: usize,
}

fn split_words(text: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    for (i, c) in text.char_indices().filter(|(_, c)| c.is_alphanumeric()) {
        let end = i + c.len_utf8();
        match words.last_mut() {
            Some(w) if w.end == i => {
                w.end = end;
                w.text.extend(c.to_lowercase());
            }
            _ => words.push(Word { text: c.to_lowercase().collect(), start: i, end }),
        }
    }
    words
}

/// A cheap test that saves looking at most files in detail.
fn contains_word(text: &str, word: &str) -> bool {
    let Some(first) = word.bytes().next() else { return false };
    if !word.is_ascii() {
        return text.to_lowercase().contains(word);
    }
    let bytes = text.as_bytes();
    let same = |i: usize| bytes.get(i..i + word.len()).is_some_and(|s| s.eq_ignore_ascii_case(word.as_bytes()));
    bytes.iter().enumerate().any(|(i, b)| b.eq_ignore_ascii_case(&first) && same(i))
}

/// The rank of a sentence that says the opposite.
const DENIED: usize = 2;
/// The rank of a sentence that has the name and does not say what for.
const NAMED: usize = 3;

/// How strong the credit is, lowest first, and where the name stands.
fn credit(words: &[Word], text: &str, name: &[String], strict: bool) -> Option<(usize, usize)> {
    if name.is_empty() {
        return None;
    }
    let at = |i: usize| words.get(i).map_or("", |w| w.text.as_str());
    let mut best: Option<(usize, usize)> = None;
    for i in (0..words.len()).filter(|&i| (0..name.len()).all(|k| at(i + k) == name[k])) {
        let (start, end) = (words[i].start, words[i + name.len() - 1].end);
        // `semver` is not `semver-utils`, and `mustache.js` is not `mustache.java`.
        let joined = |c: Option<char>, next: Option<char>| {
            matches!(c, Some('-' | '_')) && next.is_some_and(char::is_alphanumeric)
                || strict && c == Some('.') && next.is_some_and(char::is_alphanumeric)
        };
        let (mut after, mut before) = (text[end..].chars(), text[..start].chars().rev());
        let prefixed = matches!(before.next(), Some('-' | '_')) && !(i > 0 && SUFFIXES.contains(&at(i - 1)));
        if joined(after.next(), after.next()) || prefixed {
            continue;
        }
        let from = i.saturating_sub(REACH);
        let between = |k: usize, link: &str| (k + 1..i).any(|j| at(j) == link);
        let before = |k: usize, n: usize, words: &[&str]| (k.saturating_sub(n)..k).any(|j| words.contains(&at(j)));
        // "A port of our shapes to earcut"
        let target = before(i - usize::from(before(i, 1, &["the"])), 1, &["to", "into"]);
        let source = (from..i).filter(|_| !target).find(|&k| {
            (MOVED.contains(&at(k)) && between(k, "from"))
                || (NOUNS.contains(&at(k)) && between(k, "of") && !before(k, 3, NETWORK))
                || (at(k) == "implementation" && before(k, 1, &["re"]) && between(k, "of"))
                || (at(k) == "version" && before(k, 2, SUFFIXES) && between(k, "of"))
                || (matches!(at(k), "port" | "translate" | "rewrite" | "convert") && before(k, 1, &["to"]) && i - k <= 4)
                || (at(k) == "porting" && i - k <= 3)
                || (matches!(at(k), "rewrote" | "ported" | "translated" | "converted" | "reimplemented")
                    && i - k <= 3
                    && !["to", "into", "by", "with", "for", "of"].iter().any(|link| between(k, link)))
        });
        let strong = source.is_some();
        // "No part of this code was copied from X"
        let nothing = |j: usize| {
            matches!(at(j), "none" | "nothing")
                || at(j) == "no" && matches!(at(j + 1), "part" | "parts" | "code" | "line" | "lines" | "source" | "file" | "files")
        };
        let denied = source.is_some_and(|k| before(k, 3, DENIALS) || (k.saturating_sub(REACH)..k).any(nothing));
        // "zlib port to JavaScript", "X was rewritten in Rust"
        let next = i + name.len();
        let moved = (next..next + 4).any(|k| {
            matches!(at(k), "port" | "ported" | "rewrite" | "rewritten" | "translated" | "converted")
                && matches!(at(k + 1), "to" | "in" | "into")
        });
        let leans = || {
            (from..i).any(|k| {
                let follows = |links: &[&str]| links.is_empty() || (k + 1..(k + 3).min(i)).any(|j| links.contains(&at(j)));
                LEANS.iter().any(|(word, links)| at(k) == *word && follows(links))
            })
        };
        let rank = if denied {
            DENIED
        } else if strong || moved {
            0
        } else if !strict && leans() {
            1
        } else {
            NAMED
        };
        if best.is_none_or(|b| rank < b.0) {
            best = Some((rank, start));
        }
    }
    best
}

/// A sentence with the line on which each part of it starts.
struct Sentence {
    text: String,
    lines: Vec<(usize, u32)>,
}

impl Sentence {
    fn words(&self) -> Vec<Word> {
        split_words(&self.text)
    }

    fn line_at(&self, at: usize) -> u32 {
        self.lines.iter().take_while(|(start, _)| *start <= at).last().map_or(1, |l| l.1)
    }
}

/// Splits a text into sentences, without the decoration of comments.
fn sentences(text: &str, source: Source) -> Vec<Sentence> {
    let code = source == Source::Code;
    let mut out = Vec::new();
    let mut open = Sentence { text: String::new(), lines: Vec::new() };
    let mut was_comment = false;
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        let bare = if source == Source::Fields { line.trim_end_matches(',') } else { undecorated(line) };
        let is_comment = code && bare.len() < line.len();
        let heading = source == Source::Prose && line.starts_with('#');
        if bare.is_empty() || heading || is_comment != was_comment || (code && !is_comment) || source == Source::Fields {
            close(&mut out, &mut open);
        }
        was_comment = is_comment;
        // Lines of data are not sentences.
        if bare.is_empty() || bare.len() > 4000 {
            continue;
        }
        if !open.text.is_empty() {
            open.text.push(' ');
        }
        open.lines.push((open.text.len(), n as u32 + 1));
        open.text.push_str(bare);
        if heading || open.text.len() > 8000 {
            close(&mut out, &mut open);
        }
    }
    close(&mut out, &mut open);
    out
}

/// A line without the marks of a comment, a list, a quotation or a heading.
fn undecorated(line: &str) -> &str {
    let mut line = line;
    loop {
        let before = line.len();
        line = line.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '/' | '*' | '#' | ';' | '%' | '!' | '-' | '"' | '\''));
        line = line.strip_prefix("<!--").unwrap_or(line);
        line = line.strip_prefix("> ").unwrap_or(line);
        line = line.trim_end_matches(['*', '/', ' ']);
        line = line.strip_suffix("-->").unwrap_or(line).trim_end();
        if line.len() == before {
            return line;
        }
    }
}

/// `<summary>`, `</p>`, `<see cref="x"/>`: a tag at the start of the text, and its length.
fn tag(text: &str) -> Option<usize> {
    let name = text.strip_prefix('<')?.trim_start_matches('/');
    let end = text.bytes().take(200).position(|b| b == b'>')?;
    let known = ["summary", "see", "para", "remarks", "p", "br", "b", "i", "em", "strong", "code", "c", "a", "h1", "h2", "h3", "li", "ul"];
    let word: String = name.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    known.contains(&word.to_ascii_lowercase().as_str()).then_some(end + 1)
}

/// Splits collected lines where a sentence ends.
fn close(out: &mut Vec<Sentence>, open: &mut Sentence) {
    let text = std::mem::take(&mut open.text);
    let lines = std::mem::take(&mut open.lines);
    let mut start = 0;
    for (i, _) in text.char_indices().filter(|(_, c)| matches!(c, '.' | '!' | '?')) {
        let next = text[i + 1..].strip_prefix(' ').and_then(|rest| rest.chars().next());
        if next.is_some_and(|n| !n.is_lowercase()) {
            push(out, &text, &lines, start, i + 1);
            start = i + 1;
        }
    }
    push(out, &text, &lines, start, text.len());
}

fn push(out: &mut Vec<Sentence>, text: &str, lines: &[(usize, u32)], from: usize, to: usize) {
    let mut sentence = Sentence { text: String::new(), lines: Vec::new() };
    let mut at = from;
    let first = lines.partition_point(|(start, _)| *start <= from).saturating_sub(1);
    let mut lines = lines[first..].iter().take_while(|(start, _)| *start < to).peekable();
    while let Some(c) = text[at..to].chars().next() {
        while let Some((_, n)) = lines.next_if(|(start, _)| *start <= at) {
            sentence.lines.push((sentence.text.len(), *n));
        }
        if let Some(length) = tag(&text[at..to]) {
            at += length;
            continue;
        }
        // One space between words, none at the start.
        if c != ' ' || !(sentence.text.is_empty() || sentence.text.ends_with(' ')) {
            sentence.text.push(c);
        }
        at += c.len_utf8();
    }
    sentence.text.truncate(sentence.text.trim_end().len());
    if !sentence.text.is_empty() {
        out.push(sentence);
    }
}

/// Shortens a sentence to the part around `at`.
fn cut(text: &str, at: usize) -> String {
    let total = text.chars().count();
    if total <= WIDTH {
        return text.to_string();
    }
    let middle = text[..at].chars().count();
    let from = middle.saturating_sub(WIDTH / 2).min(total - (WIDTH - 2));
    let piece: String = text.chars().skip(from).take(WIDTH - 2).collect();
    let (left, right) = (if from > 0 { "…" } else { "" }, if from + WIDTH - 2 < total { "…" } else { "" });
    format!("{left}{}{right}", piece.trim())
}

/// The licence of a project, as an SPDX identifier.
pub fn licence(project: &Project) -> Option<String> {
    let mut names: Vec<&str> = licence_files(project).iter().filter_map(|(_, t)| identify(t)).collect();
    names.sort_unstable();
    names.dedup();
    if !names.is_empty() {
        return Some(names.join(" OR "));
    }
    let mut manifests: Vec<_> = project.manifests.iter().collect();
    manifests.sort_by_key(|(p, _)| (p.matches('/').count(), p.clone()));
    manifests.iter().find_map(|(_, text)| declared(text))
}

/// The files that hold the licence, from the folder that is closest to the root.
fn licence_files(project: &Project) -> Vec<&(String, String)> {
    let is_licence = |p: &str| {
        let file = p.rsplit('/').next().unwrap_or("").to_lowercase();
        ["license", "licence", "copying", "unlicense"].iter().any(|n| file.starts_with(n)) && roles::folder(p, Role::Vendored).is_none()
    };
    let depth = |p: &str| p.matches('/').count();
    let files: Vec<_> = project.prose.iter().chain(&project.manifests).filter(|(p, _)| is_licence(p)).collect();
    let least = files.iter().map(|(p, _)| depth(p)).min();
    files.into_iter().filter(|(p, _)| Some(depth(p)) == least).collect()
}

/// Recognizes a licence by its wording. When a file holds several, the first one counts.
fn identify(text: &str) -> Option<&'static str> {
    let words: Vec<String> = split_words(text).into_iter().take(12_000).map(|w| w.text).collect();
    let text = format!(" {} ", words.join(" "));
    let find = |s: &str| text.find(s);
    let after = |s: &str| find(s).map_or("", |i| text[i + s.len()..].trim_start());
    // "Version 2.1" and "v2.1"
    let version = |s: &str| {
        let words: Vec<&str> = after(s).split(' ').take(24).collect();
        let at = |i: usize| words.get(i).copied().unwrap_or("");
        (0..words.len()).find_map(|i| match at(i) {
            "version" => Some((at(i + 1), at(i + 2))),
            w => w.strip_prefix('v').filter(|v| v.starts_with(['2', '3'])).map(|v| (v, at(i + 1))),
        })
    };
    let gnu = |s: &str, names: [&'static str; 4]| match version(s) {
        Some(("2", "1")) => names[1],
        Some(("2", _)) => names[0],
        Some(("3", _)) => names[2],
        _ => names[3],
    };
    let affero = " gnu affero general public license ";
    let lesser = " gnu lesser general public license ";
    let library = " gnu library general public license ";
    let general = " gnu general public license ";
    let bsd = " redistribution and use in source and binary forms ";
    let candidates = [
        (find(affero), "AGPL-3.0"),
        (find(lesser), gnu(lesser, ["LGPL-2.0", "LGPL-2.1", "LGPL-3.0", "LGPL"])),
        (find(library), "LGPL-2.0"),
        (find(general), gnu(general, ["GPL-2.0", "GPL-2.0", "GPL-3.0", "GPL"])),
        (find(" mozilla public license version 2 0 "), "MPL-2.0"),
        (find(" business source license 1 1 "), "BUSL-1.1"),
        (find(" apache license "), "Apache-2.0"),
        (find(" permission is hereby granted free of charge to any person "), "MIT"),
        (find(" permission to use copy modify and or distribute this software for any purpose "), "ISC"),
        (find(" permission to use copy modify and distribute this software for any purpose "), "ISC"),
        (find(bsd), if text.contains(" neither the name ") { "BSD-3-Clause" } else { "BSD-2-Clause" }),
        (find(" without any express or implied warranty in no event will the authors be held liable "), "Zlib"),
        (find(" free and unencumbered software released into the public domain "), "Unlicense"),
        (find(" boost software license version 1 0 "), "BSL-1.0"),
        (find(" cc0 1 0 universal "), "CC0-1.0"),
        (find(" eclipse public license v 2 0 "), "EPL-2.0"),
    ];
    candidates.iter().filter_map(|(at, name)| at.map(|at| (at, *name))).min().map(|(_, name)| name)
}

/// The value of a `license` field in a manifest.
fn declared(text: &str) -> Option<String> {
    let mut rest = text;
    while let Some(at) = rest.find("license") {
        rest = &rest[at + "license".len()..];
        let value = rest.trim_start_matches(['"', '\'', ' ', '\t']);
        let Some(value) = value.strip_prefix([':', '=']) else { continue };
        let value = value.trim_start_matches([' ', '\t', '{', '[', '\n', '\r']);
        let value = value.strip_prefix("text = ").unwrap_or(value);
        let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) else { continue };
        let name = value[1..].split(quote).next().unwrap_or("");
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '+' | ' ' | '(' | ')' | '/');
        if (2..=60).contains(&name.len()) && name.chars().all(plain) {
            return Some(name.trim_end_matches(" License").to_string());
        }
    }
    None
}

/// Copyright holders shown per project.
const HOLDERS: usize = 8;

/// Copyright lines from the licence files and file headers, without repetitions.
pub fn copyrights(project: &Project) -> Vec<String> {
    let mut found: Vec<(String, Vec<String>, usize)> = Vec::new();
    let mut add = |line: &str, weight: usize| {
        let Some(holder) = holder(line) else { return };
        match found.iter_mut().find(|f| f.1 == holder) {
            Some(f) => f.2 += 1,
            None => found.push((shown(line), holder, weight)),
        }
    };
    for (_, text) in licence_files(project) {
        // The licences of the GNU project carry a copyright line about their own text.
        let gnu = identify(text).is_some_and(|n| n.contains("GPL"));
        for line in text.lines().filter(|l| !(gnu && l.contains("Free Software Foundation"))) {
            add(line, 1_000_000);
        }
    }
    for notice in project.files.iter().flat_map(|f| &f.reading.notices) {
        notice.lines().for_each(|l| add(l, 1));
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.2));
    found.into_iter().take(HOLDERS).map(|f| f.0).collect()
}

/// Does the project repeat this copyright line, or at least name its holder in one of its own?
pub fn keeps(project: &Project, line: &str) -> bool {
    let Some(holder) = holder(line) else { return false };
    let named = |text: &str| {
        text.lines().filter(|l| is_copyright(l)).any(|l| {
            let words: Vec<String> = split_words(l).into_iter().map(|w| w.text).collect();
            words.windows(holder.len()).any(|w| w == holder)
        })
    };
    let documents = project.prose.iter().chain(&project.manifests).map(|(_, t)| t.as_str());
    documents.chain(project.files.iter().map(|f| f.text.as_str())).any(named)
}

fn is_copyright(line: &str) -> bool {
    line.to_lowercase().contains("copyright") || line.contains('©') || (line.contains("(c)") || line.contains("(C)")) && has_year(line)
}

fn has_year(line: &str) -> bool {
    split_words(line).iter().any(|w| is_year(&w.text))
}

fn is_year(word: &str) -> bool {
    word.len() == 4 && word.parse::<u32>().is_ok_and(|y| (1970..2100).contains(&y))
}

fn shown(line: &str) -> String {
    let line = line.trim().trim_start_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '(' | '©'));
    line.trim_end_matches(['*', '/', ' ']).chars().take(160).collect()
}

/// Who holds the copyright, as words, if this is a copyright line.
fn holder(line: &str) -> Option<Vec<String>> {
    if line.len() > 400 || !is_copyright(line) || line.contains(['<', '[', '{']) && !line.contains("://") && !line.contains('@') {
        return None;
    }
    let words = split_words(line);
    let start = words.iter().position(|w| matches!(w.text.as_str(), "copyright" | "c") || is_year(&w.text)).unwrap_or(0);
    // The line has to start with it. "The above copyright notice" is something else.
    if start > 2 || !(has_year(line) || line.to_lowercase().contains("(c)") || line.contains('©')) {
        return None;
    }
    let filler = |w: &str| {
        matches!(w, "copyright" | "copyrights" | "c" | "by" | "present" | "the" | "all" | "rights" | "reserved" | "and" | "contributors")
    };
    let mut holder: Vec<String> = Vec::new();
    for w in words[start..].iter().map(|w| &w.text) {
        if matches!(w.as_str(), "http" | "https" | "all") && !holder.is_empty() {
            break;
        }
        if !(holder.is_empty() && filler(w)) && !w.chars().all(|c| c.is_ascii_digit()) {
            holder.push(w.clone());
        }
    }
    while holder.last().is_some_and(|w| filler(w) || matches!(w.as_str(), "inc" | "llc" | "ltd" | "gmbh" | "authors")) && holder.len() > 1 {
        holder.pop();
    }
    let vague = ["notice", "holder", "holders", "owner", "law", "license", "year", "yyyy", "fullname"];
    (!holder.is_empty() && !vague.contains(&holder[0].as_str()) && holder.iter().any(|w| w.len() > 1)).then_some(holder)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[(&str, &str)]) -> Project {
        let mut p = Project::new("rewrite");
        for (path, text) in files {
            p.add(path, text.as_bytes());
        }
        p.finish();
        p
    }

    fn found(path: &str, text: &str, name: &str) -> Vec<(u32, String)> {
        credits(&project(&[(path, text)]), name).0.into_iter().map(|c| (c.line, c.text)).collect()
    }

    fn credited(text: &str, name: &str) -> bool {
        !found("README.md", text, name).is_empty()
    }

    #[test]
    fn finds_credits_in_documentation() {
        let text = "# fuzzy\n\nThis is a port of SeatGeek's [fuzzywuzzy](https://github.com/seatgeek/fuzzywuzzy), a string library.\n";
        let expected = "This is a port of SeatGeek's [fuzzywuzzy](https://github.com/seatgeek/fuzzywuzzy), a string library.";
        assert_eq!(found("README.md", text, "seatgeek/fuzzywuzzy"), [(3, expected.to_string())]);
        assert!(credited("A pure Python port of the earcut JavaScript triangulation library.", "mapbox/earcut"));
        assert!(credited("SwiftSoup was ported to Swift from Java [Jsoup](https://jsoup.org/) library.", "jhy/jsoup"));
        assert!(credited("delaunator-cpp is a C++ port from https://github.com/mapbox/delaunator a library", "mapbox/delaunator"));
        assert!(credited("Chroma is based heavily on [Pygments](http://pygments.org/), and includes", "pygments/pygments"));
        assert!(credited("zlib port to javascript - fast, modularized", "madler/zlib"));
        assert!(credited("Fuzzy matching for java based on the [FuzzyWuzzy](https://x) Python algorithm.", "seatgeek/fuzzywuzzy"));
        assert!(credited("An implementation inspired by\nmarkdown-it.", "markdown-it/markdown-it"));
    }

    #[test]
    fn finds_credits_in_code() {
        let text =
            "const x = 1;\n/**\n * Refine a triangulation.\n * Adapted from delaunator's edge legalization.\n */\nfunction refine() {}\n";
        assert_eq!(found("src/earcut.js", text, "mapbox/delaunator"), [(4, "Adapted from delaunator's edge legalization.".to_string())]);
    }

    #[test]
    fn a_mention_is_not_a_credit() {
        assert!(!credited("Faster than fuzzywuzzy in every benchmark.", "seatgeek/fuzzywuzzy"));
        assert!(!credited("This is a port of libfoo. It is faster than libbar.", "a/libbar"));
        assert!(!credited("Transport of earcuts by sea.", "mapbox/earcut"));
        assert!(!credited("We support libbar, which was ported to Windows from Linux.", "x/other"));
        // The name must be the whole name.
        assert!(!credited("A port of node-semver-utils.", "x/semver-extra"));
    }

    #[test]
    fn a_language_suffix_can_be_missing() {
        assert!(credited("A Go port of mustache", "janl/mustache.js"));
        assert!(credited("Ported from GraphQL.js", "graphql/graphql-js"));
        assert!(credited("a port of llama2.c", "karpathy/llama2.c"));
        // Folders and addresses.
        assert!(credited("A port of the Opus library.", "xiph/opus:src"));
        assert!(credited("A port of zlib.", "/home/me/code/zlib/"));
        assert!(credited("A port of zlib.", "https://github.com/madler/zlib.git"));
    }

    #[test]
    fn a_language_prefix_belongs_to_the_name() {
        let text = "It is a partial port of the rrule module from the excellent [python-dateutil](http://x/) library.";
        assert!(credited(text, "dateutil/dateutil"));
        assert!(!credited("A port of better-dateutil.", "dateutil/dateutil"));
    }

    #[test]
    fn more_ways_to_say_it() {
        assert!(credited("This project is an effort to port the Opus reference library to other languages.", "xiph/opus"));
        assert!(credited("An implementation of [docopt](http://docopt.org/) in the Go programming language.", "docopt/docopt"));
        assert!(credited("The Java version of jieba.", "fxsjy/jieba"));
        assert!(!credited("The supported version of libfoo is 2.1.", "x/libfoo"));
    }

    #[test]
    fn a_letter_is_no_name() {
        let text = "Any form that comes from a translation of a source form.";
        assert!(!credited(text, "a"));
        assert!(!credited(text, "./a"));
        assert!(credited("A port of x/a to Python.", "x/a"));
    }

    #[test]
    fn a_rewrite_can_be_told_without_a_from() {
        assert!(credited("We rewrote earcut in JavaScript.", "mapbox/earcut"));
        assert!(credited("I have ported the great earcut library to Go.", "mapbox/earcut"));
        // Here it is the target, the tool, or something that only has to do with it.
        assert!(!credited("The examples were ported to earcut.", "mapbox/earcut"));
        assert!(!credited("Shapes are converted by earcut.", "mapbox/earcut"));
        assert!(!credited("We ported the benchmark of earcut.", "mapbox/earcut"));
    }

    /// How far a word may stand from the name, and what has to be between them.
    #[test]
    fn the_words_around_the_name_decide() {
        for text in [
            "A re-implementation of earcut in Go.",
            "This is about porting the earcut library.",
            "Inspired by earcut.",
            "Here earcut has been carefully ported to Go.",
            "While earcut is fast, this is a port of earcut.",
            "A port of earcut that is faster than earcut.",
        ] {
            assert!(credited(text, "mapbox/earcut"), "{text}");
        }
        for text in [
            "We want to port all of our old shapes over to earcut.",
            "The port of our old shapes to the earcut library.",
            "We want to port each and every old shape after earcut.",
            "This is about porting our own old shapes to earcut.",
            "We rewrote all shapes of ours after earcut.",
            "We like earcut and other small libraries, all ported to Go.",
            "Here earcut is used in a map.",
            "Made by inspired earcut fans.",
            "(_earcut port to Go)",
        ] {
            assert!(!credited(text, "mapbox/earcut"), "{text}");
        }
        assert!(!credited("A port of JSON to Go.", "x/json.js"), "that is a format");
        assert!(!credited("A port of node to Go.", "npm/node-semver"));
        assert!(!credited("Ported from it.", "--"), "a name without a word");
        assert_eq!(found("README.md", "A port of earcut,\nlike the port of earcut in Go.", "mapbox/earcut")[0].0, 1);
    }

    #[test]
    fn a_sentence_ends_with_its_block() {
        let whole = |path: &str, text: &str| found(path, text, "madler/zlib");
        assert_eq!(whole("a.js", "let x = 1;\n// Ported\n// from\n// zlib.\n"), [(4, "Ported from zlib.".to_string())]);
        for (path, text) in [
            ("a.js", "let port = of(\n  zlib)\n"),
            ("a.js", "// A port of\nzlib.run()\n"),
            ("a.js", "let port = of(\n// zlib\n"),
            ("README.md", "# A port of\nzlib is here.\n"),
            ("README.md", "A port of\n# zlib\n"),
            ("README.md", "A port of\n\nzlib is here.\n"),
            ("package.json", "{\n\"a\": \"port of\",\n\"b\": \"zlib\"\n}"),
            // Data.
            ("README.md", &("a ".repeat(2500) + "port of zlib")),
        ] {
            assert_eq!(whole(path, text), [], "{path}: {text}");
        }
    }

    #[test]
    fn knows_what_is_built_on_the_original() {
        let line = |path: &str, text: &str, name: &str| {
            let mut original = Project::new(name);
            original.add(if path == "go.mod" { "a.go" } else { path }, b"x = 1\n");
            let mut files = vec![(path, text)];
            if path == "go.mod" {
                files.push(("b.go", "import (\n\t\"github.com/robfig/cron\"\n)\n"));
            }
            imports(&project(&files), &original).map(|(at, line)| format!("{at}:{line}"))
        };
        for (path, text, name) in [
            ("a.py", "import os\nfrom certbot.plugins import dns_common\n", "certbot/certbot"),
            ("a.py", "\nimport certbot as c\n", "certbot"),
            ("a.py", "\nfrom plone.restapi.services import Service\n", "plone/plone.restapi"),
            ("a.py", "\nfrom django_celery_beat import models\n", "celery/django-celery-beat"),
            ("A.java", "\nimport org.apache.commons.configuration.XMLReader;\n", "apache/commons-configuration"),
            ("A.java", "\nimport static com.google.gson.Gson.fromJson;\n", "google/gson"),
            ("a.js", "\nconst render = require('mustache');\n", "janl/mustache.js"),
            ("a.js", "import {\n} from \"@vue/core\";\n", "vue/core"),
            ("a.go", "import (\n\tcron \"github.com/robfig/cron/v3\"\n)\n", "robfig/cron"),
            ("a.rs", "\nuse pulldown_cmark::Parser;\n", "x/pulldown-cmark"),
            ("a.rb", "\nrequire \"zxing/decode\"\n", "zxing/zxing"),
            ("a.php", "\nuse Monolog\\Logger;\n", "Seldaek/monolog"),
            ("a.cpp", "\n#include <zxing/qrcode/QRCode.h>\n", "zxing/zxing"),
            ("a.cs", "\nusing Newtonsoft.Json;\n", "x/Newtonsoft.Json"),
            ("a.rs", "\nextern crate serde;\n", "serde-rs/serde"),
            ("a.jl", "\nusing Flux\n", "FluxML/Flux.jl"),
            ("a.r", "\nlibrary(jsonlite)\n", "jeroen/jsonlite"),
            ("a.pm", "\nuse Moose::Util;\n", "moose/Moose"),
            ("a.nim", "\nfrom karax import x\n", "karaxnim/karax"),
            ("a.go", "\nimport \"github.com/robfig/cron\"\n", "robfig/cron"),
            ("a.go", "import (\n\t\"github.com/robfig/cron\"\n)\n", "robfig/cron"),
            ("a.js", "f(`${x}`);\nconst render = a || require('mustache');\n", "janl/mustache.js"),
            ("a.py", "\"\"\"Doc.\"\"\"\nfrom certbot import x\n", "certbot/certbot"),
            ("a.py", "\nimport os, certbot as c\n", "certbot/certbot"),
            ("a.js", "\nexport * from 'mustache'\n", "janl/mustache.js"),
            ("a.js", "if (a) {\n} else b = require('mustache');\n", "janl/mustache.js"),
            ("a.js", "\nconst m = await import(\"mustache\");\n", "janl/mustache.js"),
            ("a.rs", "\npub use serde::Serialize;\n", "serde-rs/serde"),
            ("a.rs", "\n#[macro_use] extern crate serde;\n", "serde-rs/serde"),
            ("a.go", "import (\n\t\"github.com/robfig/cron\" // jobs\n)\n", "robfig/cron"),
            ("a.cs", "\nglobal using AutoMapper;\n", "AutoMapper/AutoMapper"),
            ("a.cpp", "\n#  include <fmt/core.h>\n", "fmtlib/fmt"),
            ("a.php", "\nuse function Amp\\delay;\n", "amphp/amp"),
            ("a.rb", "# x\nrequire 'sinatra/base'\nmodule Sinatra\nend\n", "sinatra/sinatra"),
        ] {
            assert_eq!(line(path, text, name), Some(format!("{path}:2")), "{text}");
        }
        for (path, text, name) in [
            // Another package, or a part of one.
            ("a.py", "import certbot_dns\nfrom certbots import x\n", "certbot/certbot"),
            ("a.py", "from app.core import x\n", "x/core"),
            ("a.py", "from .certbot import x\nfrom . import certbot\n", "certbot/certbot"),
            ("a.js", "import x from './mustache';\nconst y = \"from mustache\";\n", "janl/mustache.js"),
            // The name of a format can be that of any package.
            ("a.py", "import json\n", "x/json"),
            ("a.py", "# import certbot\nx = 'import certbot'\n", "certbot/certbot"),
            ("a.py", "import x\n", ""),
            ("a.py", "import yaml\n", "x/yaml"),
            ("a.py", "from x import a, certbot\n", "certbot/certbot"),
            ("a.go", "var a = f(\n\t\"github.com/robfig/cron\"\n)\n", "robfig/cron"),
            // Prose and strings.
            ("a.py", "\"\"\"Ported by hand\nfrom certbot by its authors.\n\"\"\"\n", "certbot/certbot"),
            ("a.c", "/* Ported\nfrom zxing by hand. */\n", "zxing/zxing"),
            ("a.js", "/**\n * const m = require('mustache');\n */\n", "janl/mustache.js"),
            ("a.js", "// We don't use require('mustache')\n", "janl/mustache.js"),
            ("a.js", "f(`\nimport x from 'mustache'\n`);\n", "janl/mustache.js"),
            ("a.sql", "select a\nfrom certbot\n", "certbot/certbot"),
            ("a.go", "func f() string {\n\treturn \"github.com/robfig/cron\"\n}\n", "robfig/cron"),
            ("a.go", "var a = []string{\n\t\"github.com/robfig/cron\"}\n", "robfig/cron"),
            // Modules that come with the language.
            ("a.go", "import (\n\t\"errors\"\n\t\"cron\"\n)\n", "pkg/errors"),
            ("a.go", "import (\n\t\"cron\"\n)\n", "robfig/cron"),
            ("a.js", "const e = require('events');\n", "browserify/events"),
            ("a.py", "import logging\n", "x/logging"),
            ("a.c", "#include <string.h>\n", "x/string"),
            ("A.kt", "import android.os.Bundle\nimport kotlin.math.max\n", "nextcloud/android"),
            ("A.kt", "import android.os.Bundle\nimport kotlin.math.max\n", "JetBrains/kotlin"),
            ("a.cpp", "#include <expected>\n#include <mdspan>\n", "TartanLlama/expected"),
            ("a.cpp", "#include <type_traits>\n", "boostorg/type_traits"),
            ("a.c", "#include <poll.h>\n#include <windows.h>\n", "x/poll"),
            ("a.py", "import pdb, cProfile\n", "x/pdb"),
            ("a.swift", "import Combine\n", "x/Combine"),
            ("a.js", "export const a = b.from('mustache');\n", "janl/mustache.js"),
            ("a.js", "export const name = 'mustache'; // from the package\n", "janl/mustache.js"),
            ("a.js", "export default { name: 'mustache', about: 'made from scratch' };\n", "janl/mustache.js"),
            ("a.py", "import os # a, certbot\n", "certbot/certbot"),
            ("a.rs", "pub mod serde { }\npub use serde::X;\n", "serde-rs/serde"),
            // What imports in one language does something else in another.
            ("a.cpp", "using earcut = std::vector<int>;\nusing namespace earcut;\n", "mapbox/earcut"),
            ("a.c", "extern earcut *f();\n", "mapbox/earcut"),
            ("a.cs", "using (Earcut e = f()) {}\nusing Earcut = A.B;\n", "mapbox/earcut"),
            ("a.js", "use(earcut);\n", "mapbox/earcut"),
            ("a.dart", "library mustache;\n", "xxgreg/mustache"),
            // It has kept the namespace of the original.
            ("a.php", "namespace Monolog;\nuse Monolog\\Logger;\n", "Seldaek/monolog"),
            ("go.mod", "module github.com/robfig/cron/v3\n", "robfig/cron"),
            ("A.java", "package com.google.gson;\nimport com.google.gson.Gson;\n", "google/gson"),
        ] {
            assert_eq!(line(path, text, name), None, "{text}");
        }
        // A rewrite often has a module with the name of the original, and it can't import another language.
        let mut original = Project::new("mapbox/earcut");
        original.add("src/earcut.js", b"var x = 1;\n");
        let using = ("app.js", "import earcut from 'earcut';\n");
        assert!(imports(&project(&[using]), &original).is_some());
        assert!(imports(&project(&[("app.ts", using.1)]), &original).is_some());
        assert_eq!(imports(&project(&[using, ("lib/earcut.js", "var y = 1;\n")]), &original), None);
        assert_eq!(imports(&project(&[using, ("earcut/lib.js", "var y = 1;\n")]), &original), None);
        assert_eq!(imports(&project(&[("a.py", "import earcut\n")]), &original), None);
        let mut original = Project::new("old/rewrite");
        original.add("a.py", b"x = 1\n");
        assert_eq!(imports(&project(&[("b.py", "from rewrite import y\n")]), &original), None);
    }

    #[test]
    fn finds_the_first_place_with_the_name() {
        let first = |files: &[(&str, &str)]| credits(&project(files), "mapbox/earcut.hpp").1;
        let readme = "# Shapes\n\nFaster than\nearcut for most shapes.\n";
        assert_eq!(first(&[("README.md", readme), ("a.py", "# See earcut.\nx = 1\n")]), Some(("README.md".into(), 4)));
        assert_eq!(first(&[("README.md", "Shapes."), ("a.py", "x = 1\n# See earcut.hpp.\n")]), Some(("a.py".into(), 2)));
        // Other projects have longer names.
        assert_eq!(first(&[("README.md", "See earcut-python."), ("a.py", "import earcutter\n")]), None);
        // The name of a format can mean anything, but it is there.
        assert_eq!(credits(&project(&[("README.md", "Reads TOML files.")]), "toml-lang/toml").1, Some(("README.md".into(), 1)));
        assert_eq!(credits(&project(&[("README.md", "Reads TOML files.")]), "toml").1, Some(("README.md".into(), 1)));
    }

    #[test]
    fn a_translated_readme_comes_after_the_first_one() {
        for translated in ["README.ja.md", "README_CN.md", "README-fr.md"] {
            let p = project(&[(translated, "zlib port to JavaScript."), ("README.md", "Loosely based on zlib.")]);
            let found: Vec<String> = credits(&p, "madler/zlib").0.into_iter().map(|c| c.path).collect();
            assert_eq!(found.first().map(String::as_str), Some("README.md"), "{found:?}");
        }
        assert_eq!([weight("readme"), weight("docs/README.rst"), weight("README.zh-CN.md")], [0, 0, 1]);
    }

    #[test]
    fn the_readme_comes_first() {
        let p = project(&[
            ("CHANGELOG.md", "Port of zlib 1.3 fixes."),
            ("README.md", "This project is heavily based on zlib."),
            ("package.json", "{\n  \"name\": \"pako\",\n  \"description\": \"zlib port to javascript\",\n  \"version\": \"3.0.3\"\n}"),
            ("src/a.js", "// Ported from zlib.\nlet x = 1;\n"),
            ("LICENSE", "The files in src were ported from zlib."),
        ]);
        let found: Vec<(String, String)> = credits(&p, "madler/zlib").0.into_iter().map(|c| (c.path, c.text)).collect();
        let expected = [
            ("README.md", "This project is heavily based on zlib."),
            ("LICENSE", "The files in src were ported from zlib."),
            ("package.json", "\"description\": \"zlib port to javascript\""),
            ("src/a.js", "Ported from zlib."),
            ("CHANGELOG.md", "Port of zlib 1.3 fixes."),
        ];
        assert_eq!(found, expected.map(|(p, t)| (p.to_string(), t.to_string())));
    }

    #[test]
    fn leaves_out_tags() {
        let text = "/// <summary>\n/// Port of redis crc64 from <see cref=\"x\"/> here\n/// </summary>\nclass A {}\n";
        assert_eq!(found("src/A.cs", text, "redis/redis")[0].1, "Port of redis crc64 from here");
        let text = "<!-- Ported from redis. -->\n";
        assert_eq!(found("README.md", text, "redis/redis")[0].1, "Ported from redis.");
    }

    #[test]
    fn a_network_port_is_not_a_port() {
        assert!(!credited("A tuple with the client IP and port of incoming requests.", "psf/requests"));
        assert!(credited("A port of requests to Go.", "psf/requests"));
    }

    #[test]
    fn a_format_is_not_a_project() {
        assert!(!credited("Uses a custom fork of the YAML Test Suite.", "go-yaml/yaml"));
        assert!(!credited("Ported from the JSON grammar.", "x/json"));
        assert!(!credited("They are not sent to an LDAP server but are converted to a file.", "go-ldap/ldap:v3"));
        assert!(!credited("Conversion between the formats of iCal and xCal.", "kewisch/ical.js"));
        assert!(credited("Ported from ical.js.", "kewisch/ical.js"));
        assert!(credited("Ported from https://github.com/go-yaml/yaml.", "go-yaml/yaml"));
    }

    #[test]
    fn a_denial_is_marked() {
        let denied = |text: &str| credits(&project(&[("README.md", text)]), "coreutils/coreutils").0.first().map(|c| c.denied);
        assert_eq!(denied("This code is not derived from GNU coreutils."), Some(true));
        assert_eq!(denied("This isn't a port of coreutils."), Some(true));
        assert_eq!(denied("This code is derived from GNU coreutils, not from toybox."), Some(false));
        for text in [
            "It was never copied from coreutils.",
            "Neither copied from coreutils nor from toybox.",
            "This is no toy, nor is it derived from coreutils.",
            "Written without code taken from coreutils.",
            "There is no code taken from coreutils.",
            "This is no port of coreutils.",
            "No part of this code was copied from coreutils.",
        ] {
            assert_eq!(denied(text), Some(true), "{text}");
        }
        assert_eq!(denied("None of it is, in any way, taken from coreutils."), Some(true));
        assert_eq!(denied("There is no reason to hide that it was ported from coreutils."), Some(false));
    }

    #[test]
    fn finds_claims_of_independence() {
        let claimed = |text: &str| claims(&project(&[("README.md", text)])).into_iter().map(|c| (c.line, c.text)).collect::<Vec<_>>();
        let text = "# app\n\nFast. A clean-room implementation of the editor in Rust. Enjoy!\n";
        assert_eq!(claimed(text), [(3, "A clean-room implementation of the editor in Rust.".to_string())]);
        assert_eq!(claimed("It was written from scratch by people who never looked at the source.").len(), 1);
        assert!(claimed("Clean the room. Build from the scratch directory. Start from scratch if the install fails.").is_empty());
    }

    #[test]
    fn does_not_repeat_itself() {
        let text = "A port of zlib.\n\nA port of zlib.\n";
        assert_eq!(found("README.md", text, "madler/zlib").len(), 1);
        let many: String = (0..100).map(|i| format!("Part {i} is a port of zlib.\n\n")).collect();
        assert_eq!(found("README.md", &many, "madler/zlib").len(), MOST);
    }

    #[test]
    fn long_sentences_are_cut_around_the_credit() {
        let text = format!("{} this is a port of zlib {}", "before ".repeat(200), "after ".repeat(200));
        let c = found("README.md", &text, "madler/zlib");
        assert!(c[0].1.chars().count() <= 240 && c[0].1.contains("port of zlib"), "{c:?}");
        let text: String = ('a'..='z').cycle().take(WIDTH + 10).collect();
        for (at, left, right) in [(0, false, true), (WIDTH / 2 + 5, true, true), (WIDTH + 9, true, false)] {
            let part = cut(&text, at);
            assert_eq!((part.starts_with('…'), part.ends_with('…')), (left, right), "{at}: {part}");
            assert_eq!(part.trim_matches('…').chars().count(), WIDTH - 2, "{at}: {part}");
        }
        assert_eq!(cut(&text[..WIDTH], 5), text[..WIDTH]);
    }

    #[test]
    fn recognizes_licences() {
        let of = |text: &str| licence(&project(&[("LICENSE", text)]));
        let mit = "MIT License\n\nCopyright (c) 2020 A\n\nPermission is hereby granted, free of charge, to any person obtaining a copy";
        assert_eq!(of(mit).as_deref(), Some("MIT"));
        assert_eq!(of("Apache License\nVersion 2.0, January 2004").as_deref(), Some("Apache-2.0"));
        assert_eq!(of("GNU GENERAL PUBLIC LICENSE\nVersion 3, 29 June 2007").as_deref(), Some("GPL-3.0"));
        assert_eq!(of("GNU GENERAL PUBLIC LICENSE\n Version 2, June 1991").as_deref(), Some("GPL-2.0"));
        assert_eq!(of("GNU LESSER GENERAL PUBLIC LICENSE\nVersion 2.1, February 1999").as_deref(), Some("LGPL-2.1"));
        assert_eq!(of("GNU AFFERO GENERAL PUBLIC LICENSE\nVersion 3").as_deref(), Some("AGPL-3.0"));
        assert_eq!(of("Mozilla Public License Version 2.0").as_deref(), Some("MPL-2.0"));
        let bsd = "Redistribution and use in source and binary forms, with or without modification, are permitted";
        assert_eq!(of(bsd).as_deref(), Some("BSD-2-Clause"));
        assert_eq!(of(&format!("{bsd}\nNeither the name of X nor the names")).as_deref(), Some("BSD-3-Clause"));
        let isc = "ISC License\nPermission to use, copy, modify, and/or distribute this software for any purpose\nwith or without fee is hereby granted, provided that";
        assert_eq!(of(isc).as_deref(), Some("ISC"));
        assert_eq!(of("This is free and unencumbered software released into the public domain.").as_deref(), Some("Unlicense"));
        assert_eq!(of("All rights reserved. Ask me."), None);
        let business = "Business Source License 1.1\n\nChange License: Apache License, Version 2.0";
        assert_eq!(of(business).as_deref(), Some("BUSL-1.1"));
        assert_eq!(of("Under the GNU General Public License, v2 only.").as_deref(), Some("GPL-2.0"));
        assert_eq!(of("GNU Lesser General Public License v2.1 or later").as_deref(), Some("LGPL-2.1"));
        let header = "under the terms of the GNU General Public License as published by the Free Software Foundation; either version 2 of the License";
        assert_eq!(of(header).as_deref(), Some("GPL-2.0"));
        // Better no version than a wrong one.
        assert_eq!(of("Under the GNU General Public License.").as_deref(), Some("GPL"));
    }

    #[test]
    fn two_licence_files_are_a_choice() {
        let apache = "Apache License\nVersion 2.0, January 2004";
        let mit = "Permission is hereby granted, free of charge, to any person";
        let p = project(&[("LICENSE-MIT", mit), ("LICENSE-APACHE", apache)]);
        assert_eq!(licence(&p).as_deref(), Some("Apache-2.0 OR MIT"));
        // The licence of a part does not count when there is one for the whole.
        let p = project(&[("docs/LICENSE", apache), ("LICENSE", mit)]);
        assert_eq!(licence(&p).as_deref(), Some("MIT"));
        // Nor does the licence of a library.
        assert_eq!(licence(&project(&[("third_party/x/LICENSE", mit), ("README.md", "x")])), None);
    }

    #[test]
    fn a_manifest_names_the_licence_when_there_is_no_file() {
        assert_eq!(licence(&project(&[("package.json", "{\n  \"license\": \"MIT\"\n}")])).as_deref(), Some("MIT"));
        let cargo = "[package]\nname = \"x\"\nlicense = \"MIT OR Apache-2.0\"\n";
        assert_eq!(licence(&project(&[("Cargo.toml", cargo)])).as_deref(), Some("MIT OR Apache-2.0"));
        assert_eq!(licence(&project(&[("setup.py", "setup(name='x', license='MIT License')")])).as_deref(), Some("MIT"));
        assert_eq!(licence(&project(&[("README.md", "nothing")])), None);
    }

    #[test]
    fn collects_copyright_lines() {
        let p = project(&[
            ("LICENSE", "MIT License\n\nCopyright (c) 2016-2024, Mapbox\n\nPermission is hereby granted, free of charge"),
            ("src/a.c", "/*\n * Copyright (C) 1995-2013 Jean-loup Gailly and Mark Adler\n * For conditions see LICENSE\n */\nint x;\n"),
            ("src/b.c", "/*\n * Copyright (C) 1995-2013 Jean-loup Gailly and Mark Adler\n * For conditions see LICENSE\n */\nint y;\n"),
        ]);
        assert_eq!(copyrights(&p), ["Copyright (c) 2016-2024, Mapbox", "Copyright (C) 1995-2013 Jean-loup Gailly and Mark Adler"]);
    }

    #[test]
    fn a_licence_text_is_not_a_copyright_holder() {
        let gpl = "GNU GENERAL PUBLIC LICENSE\nVersion 3\nCopyright (C) 2007 Free Software Foundation, Inc. <https://fsf.org/>\n\n\
                   Copyright (C) <year>  <name of author>\n(c) You must retain, in the Source form\nCopyright [yyyy] [name of copyright owner]\nthe above copyright notice 2 times";
        assert_eq!(copyrights(&project(&[("COPYING", gpl)])), Vec::<String>::new());
        let mine = "Copyright (C) 2020 Ada Example";
        assert_eq!(copyrights(&project(&[("COPYING", &format!("{mine}\n\n{gpl}"))])), [mine]);
    }

    #[test]
    fn knows_who_holds_a_copyright() {
        for (line, want) in [
            ("Copyright (c) 2016, Mapbox", "mapbox"),
            (" * Copyright 2009 The Go Authors. All rights reserved.", "go"),
            ("(c) 2020 Ada Example, Inc.", "ada example"),
            ("© 2011-present Ada Example and contributors", "ada example"),
            ("Copyright © Ada Example", "ada example"),
            ("2014 (C) Ada Example <ada@example.org>", "ada example ada example org"),
            ("Copyright (c) 2020 Ada Example https://example.org", "ada example"),
            ("Copyright (c) 2020 Ada <https://example.org/a>", "ada"),
            ("Portions Copyright (c) 2020 Ada", "ada"),
            ("Copyright (c) 2020 LLC", "llc"),
        ] {
            assert_eq!(holder(line).map(|h| h.join(" ")).as_deref(), Some(want), "{line}");
        }
        for line in [
            "Ada Example, 2020",
            "(c) the second case",
            "Copyright Ada Example",
            "This file is under the copyright (c) 2020 of Ada",
            "Copyright (c) 2020 <b>Ada</b>",
            "Copyright (c) 2020 {name}",
            "Copyright (c) 2020",
            "Copyright (c) 2020 X",
            "Copyright (c) 1920-3000 the holder of it",
            "f(c) = 20201",
        ] {
            assert_eq!(holder(line), None, "{line}");
        }
        assert_eq!(holder(&format!("Copyright (c) 2020 Ada {}", "x".repeat(400))), None);
    }

    /// The licence first, then whoever stands in most files.
    #[test]
    fn names_the_main_holders_first() {
        let file = |name: &str| format!("// Copyright (c) 2020 {name}\nint x;\n");
        let (ada, bob) = (file("Ada"), file("Bob"));
        let mut files = vec![("a.c", ada.as_str()), ("b.c", &bob), ("c.c", &bob)];
        assert_eq!(copyrights(&project(&files)), ["Copyright (c) 2020 Bob", "Copyright (c) 2020 Ada"]);
        files.push(("LICENSE", "Copyright (c) 2019 Eve"));
        assert_eq!(copyrights(&project(&files))[0], "Copyright (c) 2019 Eve");
        assert!(keeps(&project(&[("src/a.c", &ada)]), "(c) 2001 Ada") && !keeps(&project(&[("src/a.c", &ada)]), "(c) 2001 Eve"));
    }

    #[test]
    fn checks_whether_a_copyright_line_was_kept() {
        let line = "Copyright (c) 2016-2024, Mapbox";
        assert!(keeps(&project(&[("LICENSE", "Copyright (c) 2016, Mapbox\nCopyright (c) 2020 Me\n")]), line));
        assert!(keeps(&project(&[("src/a.c", "// Copyright Mapbox 2016\nint x;\n")]), line));
        assert!(keeps(&project(&[("third_party/earcut/LICENSE", "ISC License\n\nCopyright (c) 2016, Mapbox\n")]), line));
        assert!(!keeps(&project(&[("LICENSE", "Copyright (c) 2020 Me\n")]), line));
        assert!(!keeps(&project(&[("LICENSE", "Copyright (c) 2020 Mapboxer\n")]), line));
    }
}
