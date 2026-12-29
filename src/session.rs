//! What the program does with its arguments. It asks a [`Host`] for everything outside, so the
//! native program, the WebAssembly sandbox and the tests run the same code.

use crate::args::{self, Command, Format, Request};
use crate::compare::{Rules, Sample, compare};
use crate::excerpt::clean;
use crate::history::History;
use crate::html;
use crate::json;
use crate::left_out::Why;
use crate::lineup::{Candidate, Lineup, Seen};
use crate::markdown;
use crate::picture;
use crate::project::{MAX_FILE, Project, wants};
use crate::rarity::Table;
use crate::report::Report;
use crate::roles::{Filled, is_installed};
use crate::score::Verdict;
use crate::source::Source;
use crate::term::{self, Style};
use crate::versions;
use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::task::{Context, Poll, Waker};

/// A project that the host has found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Opened {
    /// Whether it is a repository from the web.
    pub fetched: bool,
    pub name: String,
    pub commit: Option<String>,
    /// Paths inside the project with their size, in a stable order. One with a slash at its end is a folder that nobody could
    /// look into: a submodule, or on this machine a folder that is locked.
    pub files: Vec<(String, u64)>,
}

/// The world outside. In a browser its answers take a while, so a session can wait for them.
#[allow(async_fn_in_trait, reason = "a session never leaves its thread")]
pub trait Host {
    /// Finds a project and lists its files. Those larger than `most` will not be read.
    async fn open(&mut self, source: &Source, most: u64) -> Result<Opened, String>;
    /// Reads some files of the project that was opened last. Nothing for a file that can't be read.
    async fn read(&mut self, files: &[usize]) -> Result<Vec<Option<Vec<u8>>>, String>;
    async fn write(&mut self, file: &str, bytes: &[u8]) -> Result<(), String>;
    /// The names of all tags of a project on the web.
    async fn tags(&mut self, source: &Source) -> Result<Vec<String>, String>;
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Outcome {
    /// For the standard output.
    pub out: String,
    /// For the standard error.
    pub err: String,
    /// 0 is fine, 1 is a score that `--fail-at` does not accept, 2 is a mistake.
    pub code: u8,
}

/// What the host knows about the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Terminal {
    pub color: bool,
    pub width: usize,
}

/// How reports begin. A file that begins in another way belongs to somebody else.
pub const STARTS: [&str; 5] = [
    "<!doctype html>\n<!-- Made with paternity ",
    "<!-- Made with paternity ",
    "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"paternity\"",
    "{\n  \"paternity\": \"",
    "\n  Paternity test",
];
/// Bytes read in one go.
const BATCH: u64 = 32_000_000;
/// A specification can be one large page.
const MAX_SPEC: u64 = 30_000_000;
/// Largest project, in bytes. Reading one takes about four times as much memory.
const MAX_SUM: u64 = 600_000_000;
/// No longer path fits on a disk, but git can list one of many megabytes, and a report repeats it often.
const MAX_PATH: usize = 4096;

pub async fn run<H: Host>(args: &[String], terminal: Terminal, host: &mut H) -> Outcome {
    let mut o = Outcome::default();
    let done = match args::parse(args) {
        Ok(request) => act(&request, terminal, host, &mut o).await,
        Err(message) => Err(message),
    };
    match done {
        Ok(()) => o,
        Err(message) => Outcome { out: String::new(), err: format!("{message}\n"), code: 2 },
    }
}

/// Runs a session with a host that answers at once.
pub fn run_now<H: Host>(args: &[String], terminal: Terminal, host: &mut H) -> Outcome {
    now(run(args, terminal, host))
}

/// The result of something that never has to wait.
pub fn now<T>(work: impl Future<Output = T>) -> T {
    match std::pin::pin!(work).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(result) => result,
        Poll::Pending => unreachable!("this host does not wait"),
    }
}

async fn act<H: Host>(request: &Request, terminal: Terminal, host: &mut H, o: &mut Outcome) -> Result<(), String> {
    match &request.command {
        Command::Help => o.out = args::HELP.to_string(),
        Command::Version => o.out = format!("paternity {}\n", env!("CARGO_PKG_VERSION")),
        Command::Compare { original, rewrite } => compare_two(request, [original, rewrite], terminal, host, o).await?,
        Command::When { rewrite, original } => history(request, rewrite, original, terminal, host, o).await?,
        Command::Who { rewrite, candidates } => line_up(request, rewrite, candidates, terminal, host, o).await?,
    }
    Ok(())
}

async fn compare_two<H: Host>(
    request: &Request,
    sources: [&Source; 2],
    terminal: Terminal,
    host: &mut H,
    o: &mut Outcome,
) -> Result<(), String> {
    let table = table()?;
    let original = load(host, sources[0]).await?;
    let rewrite = load(host, sources[1]).await?;
    let controls = load_all(host, &request.controls).await?;
    let specs = load_specs(host, &request.specs).await?;
    let rules = Rules { controls: &controls, specs: &specs };
    let comparison = compare(&Sample::new(&original, table), &Sample::new(&rewrite, table), &rules);
    let report = Report::new(&original, &rewrite, &comparison, table.families());

    let style =
        Style { color: request.color.unwrap_or(terminal.color), width: request.width.unwrap_or(terminal.width), full: request.full };
    o.out = render(&report, request.print, style);
    for (format, file) in &request.files {
        host.write(file, render(&report, *format, Style { color: false, width: 100, full: true }).as_bytes()).await?;
        o.err.push_str(&format!("Wrote {}\n", clean(file)));
    }
    let related = |least: u8| report.score.verdict != Verdict::TooSmall && report.score.value >= least;
    if request.fail_at.is_some_and(|least| related(least) || report.score.verdict == Verdict::Partial) {
        o.code = 1;
    }
    Ok(())
}

/// Several projects at once have no page and no picture.
fn only_text(request: &Request) -> Result<(), String> {
    if request.files.iter().any(|f| matches!(f.0, Format::Html | Format::Svg)) {
        return Err("This command writes text, Markdown and JSON. For a page or a picture, compare two projects.".into());
    }
    Ok(())
}

/// Tries the releases of the original.
async fn history<H: Host>(
    request: &Request,
    rewrite: &Source,
    original: &Source,
    terminal: Terminal,
    host: &mut H,
    o: &mut Outcome,
) -> Result<(), String> {
    only_text(request)?;
    let what = clean(&original.text);
    let Some(remote) = &original.remote else {
        return Err(format!("Give {what} as owner/repo or as a link. This command fetches its releases."));
    };
    let mut releases = versions::releases(&host.tags(original).await?);
    releases.retain(|tag| remote.at(tag).is_some());
    if releases.is_empty() {
        return Err(format!("{what} has no tags that look like versions."));
    }
    let table = table()?;
    let rewrite = load(host, rewrite).await?;
    let controls = load_all(host, &request.controls).await?;
    let specs = load_specs(host, &request.specs).await?;
    let rules = Rules { controls: &controls, specs: &specs };
    let sample = Sample::new(&rewrite, table);
    let mut seen: BTreeMap<usize, Seen> = BTreeMap::new();
    let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
    let mut unread: BTreeMap<usize, String> = BTreeMap::new();
    loop {
        let now = versions::next(releases.len(), &counts);
        if now.is_empty() {
            break;
        }
        for i in now {
            let project = match remote.at(&releases[i]) {
                Some(source) => load(host, &source).await,
                None => continue,
            };
            let count = match project {
                Ok(original) => {
                    let comparison = compare(&Sample::new(&original, table), &sample, &rules);
                    let new = Seen::new(&Report::new(&original, &rewrite, &comparison, table.families()), &comparison, &original, true);
                    let count = new.marks.len();
                    seen.insert(i, new);
                    count
                }
                // Old versions can lack the folder, or hold no code yet.
                Err(e) => {
                    unread.insert(i, clean(&e));
                    0
                }
            };
            counts.insert(i, count);
        }
    }
    if seen.is_empty() {
        return Err(unread.into_values().next().unwrap_or_default());
    }
    let unread = unread.into_iter().map(|(i, why)| (releases[i].clone(), why)).collect();
    let tried = seen.into_iter().map(|(i, s)| (releases[i].clone(), s)).collect();
    let history = History::new(&remote.name, &rewrite, releases.len(), tried, unread);
    print(request, terminal, host, o, &|format, width| match format {
        Format::Json => history.json(),
        Format::Markdown => history.markdown(),
        _ => history.text(width),
    })
    .await
}

/// Prints and writes something that comes as text, Markdown or JSON.
async fn print<H: Host>(
    request: &Request,
    terminal: Terminal,
    host: &mut H,
    o: &mut Outcome,
    render: &dyn Fn(Format, usize) -> String,
) -> Result<(), String> {
    o.out = render(request.print, request.width.unwrap_or(terminal.width));
    for (format, file) in &request.files {
        host.write(file, render(*format, 100).as_bytes()).await?;
        o.err.push_str(&format!("Wrote {}\n", clean(file)));
    }
    Ok(())
}

async fn line_up<H: Host>(
    request: &Request,
    rewrite: &Source,
    candidates: &[Source],
    terminal: Terminal,
    host: &mut H,
    o: &mut Outcome,
) -> Result<(), String> {
    only_text(request)?;
    let table = table()?;
    let rewrite = load(host, rewrite).await?;
    let controls = load_all(host, &request.controls).await?;
    let specs = load_specs(host, &request.specs).await?;
    let rules = Rules { controls: &controls, specs: &specs };
    let sample = Sample::new(&rewrite, table);
    let mut seen = Vec::new();
    for source in candidates {
        let original = load(host, source).await?;
        let comparison = compare(&Sample::new(&original, table), &sample, &rules);
        seen.push(Seen::new(&Report::new(&original, &rewrite, &comparison, table.families()), &comparison, &original, false));
    }
    let lineup = Lineup::new(&rewrite, seen);
    print(request, terminal, host, o, &|format, width| match format {
        Format::Json => lineup.json(),
        Format::Markdown => lineup.markdown(),
        _ => lineup.text(width),
    })
    .await?;
    let related = |c: &Candidate, least: u8| c.verdict == Verdict::Partial || (c.verdict != Verdict::TooSmall && c.score >= least);
    if request.fail_at.is_some_and(|least| lineup.candidates.iter().any(|c| related(c, least))) {
        o.code = 1;
    }
    Ok(())
}

/// Unpacking it takes longer than comparing two small projects, so it happens once.
fn table() -> Result<&'static Table, String> {
    static TABLE: OnceLock<Option<Table>> = OnceLock::new();
    let table = TABLE.get_or_init(|| Table::parse(include_bytes!("../data/rarity.bin")));
    table.as_ref().ok_or_else(|| "The built-in table of names is damaged.".into())
}

fn render(report: &Report, format: Format, style: Style) -> String {
    match format {
        Format::Text => term::render(report, style),
        Format::Json => json::render(report),
        Format::Markdown => markdown::render(report),
        Format::Html => html::render(report),
        Format::Svg => picture::card(report),
    }
}

async fn load_all<H: Host>(host: &mut H, sources: &[Source]) -> Result<Vec<Project>, String> {
    let mut all = Vec::new();
    for source in sources {
        all.push(load(host, source).await?);
    }
    Ok(all)
}

async fn load_specs<H: Host>(host: &mut H, sources: &[Source]) -> Result<Vec<Project>, String> {
    let mut all = Vec::new();
    for source in sources {
        all.push(load_spec(host, source).await?);
    }
    Ok(all)
}

/// Opens a project. Also says which number the host gave to each file.
async fn open<H: Host>(host: &mut H, source: &Source, most: u64) -> Result<(Opened, Vec<usize>), String> {
    let mut opened = host.open(source, most).await?;
    if opened.files.iter().any(|f| f.0.len() > MAX_PATH) {
        return Err(format!("{} holds a path of more than {MAX_PATH} bytes.", clean(&source.text)));
    }
    let mut places: Vec<usize> = (0..opened.files.len()).collect();
    if let Some(remote) = &source.remote {
        if !opened.fetched {
            // Nobody may guess here. A project under test can bring a folder along that has the name of the original.
            let text = clean(&source.text);
            return Err(format!("There is a {text} here, and it could also mean {}. Write ./{text} or the whole link.", remote.url));
        }
        opened.name.clone_from(&remote.name);
        if let Some(folder) = &remote.folder {
            let mut files = inside(std::mem::take(&mut opened.files), folder);
            if files.iter().all(|f| f.0.starts_with("../")) {
                return Err(format!("There is no folder {folder} in {}.", remote.url));
            }
            files.sort();
            places = files.iter().map(|f| f.2).collect();
            opened.files = files.into_iter().map(|f| (f.0, f.1)).collect();
        }
    }
    Ok((opened, places))
}

/// The files of one folder, and what the repository says about itself at the top.
fn inside(all: Vec<(String, u64)>, folder: &str) -> Vec<(String, u64, usize)> {
    let (mut mine, mut top) = (Vec::new(), Vec::new());
    for (place, (path, size)) in all.into_iter().enumerate() {
        match path.strip_prefix(folder).map(|rest| rest.strip_prefix('/')) {
            Some(Some(rest)) if !rest.is_empty() => mine.push((rest.to_string(), size, place)),
            // The "folder" is a file.
            Some(None) if path == folder => mine.push((path.rsplit('/').next().unwrap_or(&path).to_string(), size, place)),
            _ if !path.contains('/') => top.push((path, size, place)),
            _ => {}
        }
    }
    let starts = |path: &str, with: &[&str]| with.iter().any(|w| path.to_lowercase().starts_with(w));
    const LICENCES: [&str; 5] = ["license", "licence", "copying", "copyright", "notice"];
    let licensed = mine.iter().any(|f| starts(&f.0, &LICENCES));
    top.retain(|f| starts(&f.0, &["readme"]) || (!licensed && starts(&f.0, &LICENCES)));
    mine.extend(top.into_iter().map(|(path, size, place)| (format!("../{path}"), size, place)));
    mine
}

/// Reads a project through the host.
pub async fn load<H: Host>(host: &mut H, source: &Source) -> Result<Project, String> {
    let (opened, places) = open(host, source, MAX_FILE as u64).await?;
    let mut project = Project::new(&opened.name);
    project.commit = opened.commit.clone();
    let filled = Filled::find(&opened.files);
    let mut wanted = Vec::new();
    for (i, (path, size)) in opened.files.iter().enumerate() {
        if let Some(folder) = path.strip_suffix('/') {
            project.left_out.add(if opened.fetched { Why::Submodule } else { Why::Unreadable }, folder);
        } else if let Some((folder, why)) = filled.holding(path) {
            project.left_out.add(why, folder);
        } else if wants(path, *size) {
            wanted.push(i);
        } else {
            project.skip(path, *size);
        }
    }
    for i in in_batches(host, &opened, &places, &wanted, |files| project.add_all(files)).await? {
        project.left_out.add(Why::Unreadable, &opened.files[i].0);
    }
    if project.files.is_empty() {
        let left_out = project.left_out.shown().words(&crate::excerpt::named);
        let left_out = if left_out.is_empty() { left_out } else { format!(" It left out {left_out}.") };
        return Err(format!("There is no source code in {} that paternity compares.{left_out}", clean(&source.text)));
    }
    project.finish();
    Ok(project)
}

async fn load_spec<H: Host>(host: &mut H, source: &Source) -> Result<Project, String> {
    let (opened, places) = open(host, source, MAX_SPEC).await?;
    let mut project = Project::new(&opened.name);
    let filled = Filled::find(&opened.files);
    let part =
        |(path, size): &(String, u64)| *size <= MAX_SPEC && !path.ends_with('/') && !is_installed(path) && filled.holding(path).is_none();
    let wanted: Vec<usize> = (0..opened.files.len()).filter(|i| part(&opened.files[*i])).collect();
    in_batches(host, &opened, &places, &wanted, |files| files.iter().for_each(|(path, bytes)| project.add_spec(path, bytes))).await?;
    if project.prose.is_empty() {
        return Err(format!("There is no text in {} that could be a specification.", clean(&source.text)));
    }
    project.finish();
    Ok(project)
}

async fn in_batches<H: Host>(
    host: &mut H,
    opened: &Opened,
    places: &[usize],
    wanted: &[usize],
    mut take: impl FnMut(Vec<(String, Vec<u8>)>),
) -> Result<Vec<usize>, String> {
    let size: u64 = wanted.iter().map(|i| opened.files[*i].1).sum();
    if size > MAX_SUM {
        let name = clean(&opened.name);
        return Err(format!("{name} holds {} MB of code and text, too much for one test. Name a folder in it.", size / 1_000_000));
    }
    let (mut rest, mut unreadable) = (wanted, Vec::new());
    while !rest.is_empty() {
        let mut size = 0;
        let fits = |i: &&usize| {
            size += opened.files[**i].1;
            size <= BATCH
        };
        let count = rest.iter().take_while(fits).count().max(1);
        let (now, later) = rest.split_at(count);
        let there: Vec<usize> = now.iter().map(|i| places[*i]).collect();
        let mut files = Vec::new();
        for (i, bytes) in now.iter().zip(host.read(&there).await?) {
            match bytes {
                Some(bytes) => files.push((opened.files[*i].0.clone(), bytes)),
                None => unreadable.push(*i),
            }
        }
        take(files);
        rest = later;
    }
    Ok(unreadable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::tests::{ORIGINAL, REWRITE};

    type Files = Vec<(String, Vec<u8>)>;

    #[derive(Default)]
    struct Fake {
        projects: BTreeMap<String, Files>,
        last: Files,
        written: BTreeMap<String, String>,
        reads: Vec<String>,
        /// The size of each file, if it is not the real one.
        pretend: Option<u64>,
    }

    impl Host for Fake {
        async fn open(&mut self, source: &Source, _: u64) -> Result<Opened, String> {
            self.last = self.projects.get(&source.text).cloned().ok_or(format!("There is no folder {}.", source.text))?;
            let files = self.last.iter().map(|(p, b)| (p.clone(), self.pretend.unwrap_or(b.len() as u64))).collect();
            let commit = Some("0123456789abcdef0123456789abcdef01234567".into());
            Ok(Opened { fetched: source.remote.is_some(), name: source.text.clone(), commit, files })
        }
        async fn read(&mut self, files: &[usize]) -> Result<Vec<Option<Vec<u8>>>, String> {
            self.reads.extend(files.iter().map(|i| self.last[*i].0.clone()));
            Ok(files.iter().map(|i| Some(&self.last[*i]).filter(|f| f.0 != "locked.c").map(|f| f.1.clone())).collect())
        }
        async fn write(&mut self, file: &str, bytes: &[u8]) -> Result<(), String> {
            if file.starts_with("/no/") {
                return Err(format!("{file} can't be written: no such folder."));
            }
            self.written.insert(file.into(), String::from_utf8(bytes.to_vec()).unwrap());
            Ok(())
        }
        async fn tags(&mut self, source: &Source) -> Result<Vec<String>, String> {
            let start = format!("{}@", source.text);
            Ok(self.projects.keys().filter_map(|k| k.strip_prefix(&start)).map(String::from).collect())
        }
    }

    fn fake() -> Fake {
        let files = |list: &[(&str, &str)]| list.iter().map(|(p, t)| (p.to_string(), t.as_bytes().to_vec())).collect::<Files>();
        let mut f = Fake::default();
        f.projects.insert("old".into(), files(&[("ring.c", ORIGINAL), ("logo.png", "\u{0}"), ("LICENSE", "MIT License")]));
        f.projects.insert("new".into(), files(&[("hole.py", REWRITE), ("node_modules/x/a.js", "x"), ("package.json", "{}")]));
        let other = "def parse_header(line):\n    key, value = line.split(':')\n    return key.strip(), value.strip()\n";
        f.projects.insert("other".into(), files(&[("web.py", other)]));
        f.projects.insert("names.txt".into(), files(&[("names.txt", "best_so_far steiner_flag pruned_total")]));
        f.projects.insert("empty".into(), files(&[("notes.bin", "x")]));
        f.projects.insert("locked".into(), files(&[("ring.c", ORIGINAL), ("locked.c", "x"), ("vendor/a.c", "x"), ("core/", "")]));
        f.projects.insert("bundle".into(), files(&[("test/a.c", "x"), ("vendor/a.c", "x"), ("README", "x")]));
        f.projects.insert("long".into(), files(&[(&("x/".repeat(2047) + "a.c"), "")]));
        f
    }

    fn go(line: &str) -> (Outcome, Fake) {
        let mut host = fake();
        let args: Vec<String> = line.split_whitespace().map(String::from).collect();
        let outcome = run_now(&args, Terminal { color: false, width: 100 }, &mut host);
        (outcome, host)
    }

    #[test]
    fn compares_and_prints() {
        let (o, host) = go("old new");
        assert_eq!((o.code, o.err.as_str()), (0, ""));
        assert!(o.out.contains("MATCH") && o.out.contains("bestSoFar"), "{}", o.out);
        assert!(o.out.contains("0123456"), "{}", o.out);
        // Pictures and bundled libraries are not even read.
        assert_eq!(host.reads, ["ring.c", "LICENSE", "hole.py", "package.json"]);
    }

    #[test]
    fn writes_reports() {
        let (o, host) = go("old new -o a.json -o b.txt");
        assert_eq!(o.code, 0, "{}", o.err);
        assert!(host.written["a.json"].starts_with("{\n") && host.written["b.txt"].contains("MATCH"));
        // It also says where they are.
        assert!(o.out.contains("MATCH") && o.err.contains("a.json"), "{}", o.err);
        let (o, _) = go("old new -o /no/a.json");
        assert_eq!(o.code, 2);
        assert!(o.err.contains("/no/a.json"), "{}", o.err);
    }

    #[test]
    fn json_stands_alone() {
        let (o, _) = go("old new --json");
        assert!(o.out.starts_with("{\n") && o.out.ends_with("}\n") && o.err.is_empty());
    }

    #[test]
    fn the_exit_code_can_fail_a_build() {
        assert_eq!(go("old new --fail-at 80").0.code, 1);
        assert_eq!(go("old other --fail-at 80").0.code, 0);
        assert_eq!(go("old new").0.code, 0);
    }

    #[test]
    fn controls_and_specifications_take_evidence_away() {
        let names = |o: &Outcome| {
            let line = o.out.lines().find(|l| l.contains("Rare names")).unwrap_or_else(|| panic!("{o:?}"));
            line.split_whitespace().nth(2).unwrap().replace("none", "0").parse::<u32>().unwrap()
        };
        let (all, less, none) = (go("old new").0, go("old new --spec names.txt").0, go("old new --control new").0);
        assert_eq!(names(&less), names(&all) - 3, "{}", less.out);
        assert!(less.out.contains("the specification mentions it") && less.out.contains("steiner_flag"), "{}", less.out);
        assert_eq!(names(&none), 0, "{}", none.out);
    }

    #[test]
    fn names_what_it_could_not_read() {
        let (o, _) = go("locked new");
        let left = "Not compared in locked: 1 bundled file (vendor), 2 unreadable files or folders (core, locked.c)";
        assert!(o.out.contains(left), "{}", o.out);
        // In a repository from the web, such a folder is a submodule.
        let mut host = fake();
        host.projects.insert("a/ring".into(), host.projects["locked"].clone());
        let o = run_now(&["a/ring".into(), "new".into()], Terminal { color: false, width: 200 }, &mut host);
        let left = "Not compared in ring: 1 bundled file (vendor), 1 submodule (core), 1 unreadable file or folder (locked.c)";
        assert!(o.out.contains(left), "{}", o.out);
        let (o, _) = go("bundle new");
        let (code, said) =
            (2, "There is no source code in bundle that paternity compares. It left out 1 test file (test), 1 bundled file (vendor).\n");
        assert_eq!((o.code, o.err.as_str()), (code, said));
    }

    #[test]
    fn nothing_is_read_that_a_tool_has_put_there() {
        let mut host = fake();
        let packages = [
            "env/bin/activate.c",
            "env/pyvenv.cfg",
            "node_modules/x/LICENSE",
            "node_modules/x/package.json",
            "target/CACHEDIR.TAG",
            "target/x.md",
        ];
        host.projects.get_mut("old").unwrap().extend(packages.map(|p| (p.to_string(), b"Copyright 2020 Somebody".to_vec())));
        let run = |host: &mut Fake, line: &str| {
            let args: Vec<String> = line.split_whitespace().map(String::from).collect();
            run_now(&args, Terminal { color: false, width: 200 }, host)
        };
        let o = run(&mut host, "old new");
        assert!(o.out.contains("Not compared in old: 4 bundled files (env, node_modules), 2 generated files (target)"), "{}", o.out);
        assert_eq!(host.reads, ["ring.c", "LICENSE", "hole.py", "package.json"]);
        host.reads.clear();
        run(&mut host, "old new --spec old");
        assert_eq!(host.reads[4..], ["ring.c", "logo.png", "LICENSE"]);
    }

    #[test]
    fn explains_what_went_wrong() {
        for (line, words) in [
            ("old gone", "no folder gone"),
            ("old", "two projects"),
            ("old new --nope", "--nope"),
            ("old empty", "no source code in empty"),
            ("old long", "long holds a path of more than 4096 bytes"),
        ] {
            let (o, _) = go(line);
            assert_eq!((o.code, o.out.as_str()), (2, ""), "{line}");
            assert!(o.err.contains(words), "{line}: {}", o.err);
            assert!(o.err.ends_with('\n'));
        }
    }

    #[test]
    fn help_and_version_go_to_the_standard_output() {
        assert_eq!(go("--help").0.out, crate::args::HELP);
        assert_eq!(go("--version").0.out, format!("paternity {}\n", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn who_ranks_the_candidates() {
        let (o, _) = go("who new other old --json");
        assert_eq!(o.code, 0, "{}", o.err);
        let place = |name: &str| o.out.find(&format!("\"name\": \"{name}\"")).unwrap();
        assert!(place("old") < place("other"), "{}", o.out);
        assert!(o.out.contains("old matches, and none of the others does."), "{}", o.out);
        let (o, host) = go("who new other old -o who.md --fail-at 80");
        assert_eq!(o.code, 1);
        assert!(o.out.contains("Paternity test: where does new come from?"), "{}", o.out);
        assert!(host.written["who.md"].contains("| `old` | 99 |"), "{}", host.written["who.md"]);
        assert_eq!(go("who new other --fail-at 80").0.code, 0);
    }

    #[test]
    fn who_has_no_page_or_picture() {
        let (o, host) = go("who new old -o who.html");
        assert_eq!((o.code, host.written.len(), host.reads.len()), (2, 0, 0));
        assert!(o.err.contains("compare two projects"));
    }

    #[test]
    fn when_finds_the_version() {
        let mut host = fake();
        // The original grew a function at a time, and lost its wording later.
        let functions: Vec<&str> = ORIGINAL.split_inclusive("\n}\n").collect();
        let versions = [("v0.1.0", 1, false), ("v0.2.0", 2, false), ("v1.0.0", functions.len(), false), ("v2.0.0", functions.len(), true)];
        for (tag, count, changed) in versions {
            let mut text = functions[..count].concat();
            if changed {
                text = text.replace("best", "leading").replace("flag", "mark").replace("chain", "strand");
            }
            let mut files = vec![("ring.c".to_string(), text.into_bytes())];
            if tag == "v1.0.0" {
                // This version was the first with a manual. That makes it no worse than the others.
                files.push(("README.md".into(), b"Set `depth_budget` and `pruned_total`, then call `prune_chain`.".to_vec()));
            }
            host.projects.insert(format!("a/ring@{tag}"), files);
        }
        host.projects.insert("a/ring@nightly".into(), vec![]);
        host.projects.insert("a/ring@v0.0.1".into(), vec![("README".into(), b"Soon.".to_vec())]);
        let args = |line: &str| line.split_whitespace().map(String::from).collect::<Vec<_>>();
        let terminal = Terminal { color: false, width: 100 };
        let o = run_now(&args("when new a/ring -o when.md -o when.json"), terminal, &mut host);
        assert_eq!((o.code, o.err.as_str()), (0, "Wrote when.md\nWrote when.json\n"), "{}", o.out);
        assert!(o.out.contains("v1.0.0 fits best. Check what was fixed after v1.0.0"), "{}", o.out);
        assert!(o.out.contains("Not newer:") && o.out.contains("no longer in v2.0.0"), "{}", o.out);
        assert!(!o.out.contains("nightly"), "{}", o.out);
        // A version that can't be read could have been the best one, so the reader has to know.
        assert!(o.out.contains("v0.0.1 could not be read: There is no source code in a/ring@v0.0.1"), "{}", o.out);
        assert!(host.written["when.md"].contains("`v0.0.1` could not be read: `There is no source code in"), "{}", host.written["when.md"]);
        assert!(
            host.written["when.json"].contains("\"not_read\": [\n    {\n      \"version\": \"v0.0.1\""),
            "{}",
            host.written["when.json"]
        );
        assert!(host.written["when.json"].contains("\"best\": [\n    \"v1.0.0\"\n  ]"), "{}", host.written["when.json"]);
        for (line, reason) in [
            ("when new old", "Give old as owner/repo or as a link"),
            ("when new b/none", "b/none has no tags that look like versions"),
            ("when new a/ring -o when.html", "compare two projects"),
        ] {
            let o = run_now(&args(line), terminal, &mut host);
            assert!(o.code == 2 && o.err.contains(reason), "{line}: {}", o.err);
        }
    }

    #[test]
    fn a_project_that_does_not_fit_is_not_read() {
        let mut host = fake();
        // One file under many names costs its sender nothing.
        let same = (0..600).map(|i| (format!("src/{i}.c"), ORIGINAL.as_bytes().to_vec())).collect();
        host.projects.insert("vast".into(), same);
        host.pretend = Some(1_400_000);
        let args = |line: &str| line.split_whitespace().map(String::from).collect::<Vec<_>>();
        let o = run_now(&args("vast new"), Terminal { color: false, width: 100 }, &mut host);
        assert_eq!((o.code, o.err.as_str()), (2, "vast holds 840 MB of code and text, too much for one test. Name a folder in it.\n"));
        assert_eq!(host.reads, [""; 0]);
    }

    #[test]
    fn compares_a_part_of_a_repository() {
        let file = |p: &str, t: &str| (p.to_string(), t.as_bytes().to_vec());
        let mut host = fake();
        host.projects.insert(
            "a/mono:packages/ring".into(),
            vec![
                file("LICENSE", "The licence of the whole repository"),
                file("README.md", "Call `prune_chain`."),
                file("packages/other/x.c", "int not_this_one(void) { return 1; }"),
                file("packages/ring/ring.c", ORIGINAL),
                file("packages/ringing/y.c", "int nor_this_one(void) { return 1; }"),
            ],
        );
        let args = |line: &str| line.split_whitespace().map(String::from).collect::<Vec<_>>();
        let terminal = Terminal { color: false, width: 100 };
        let o = run_now(&args("a/mono:packages/ring new --json"), terminal, &mut host);
        assert_eq!(o.code, 0, "{}", o.err);
        assert!(o.out.contains("\"original_at\": \"ring.c:"), "{}", o.out);
        // The readme of the whole repository still says something about the folder.
        assert_eq!(host.reads[..3], ["LICENSE", "README.md", "packages/ring/ring.c"]);
        // The folder has a licence of its own.
        host.projects.get_mut("a/mono:packages/ring").unwrap().push(file("packages/ring/COPYING", "MIT License"));
        host.reads.clear();
        run_now(&args("a/mono:packages/ring new --json"), terminal, &mut host);
        assert_eq!(host.reads[..3], ["README.md", "packages/ring/COPYING", "packages/ring/ring.c"]);
        // One file is a part too.
        let same = host.projects["a/mono:packages/ring"].clone();
        host.projects.insert("a/mono:packages/ring/ring.c".into(), same.clone());
        assert_eq!(run_now(&args("a/mono:packages/ring/ring.c new"), terminal, &mut host).code, 0);
        host.projects.insert("a/mono:packages/rin".into(), same);
        let o = run_now(&args("a/mono:packages/rin new"), terminal, &mut host);
        assert_eq!((o.code, o.err.as_str()), (2, "There is no folder packages/rin in https://github.com/a/mono.\n"));
    }
}
