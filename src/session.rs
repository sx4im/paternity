//! What the program does with its arguments. It asks a [`Host`] for everything outside, so the
//! native program, the WebAssembly sandbox and the tests run the same code.

use crate::args::{self, Command, Format, Request};
use crate::compare::{Rules, Sample, compare};
use crate::excerpt::clean;
use crate::html;
use crate::json;
use crate::lineup::{Candidate, Lineup, Seen};
use crate::markdown;
use crate::picture;
use crate::project::{MAX_FILE, Project, Wanted, wants};
use crate::rarity::Table;
use crate::report::Report;
use crate::score::Verdict;
use crate::source::Source;
use crate::term::{self, Style};

/// A project that the host has found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Opened {
    pub name: String,
    pub commit: Option<String>,
    /// Paths inside the project with their size, in a stable order.
    pub files: Vec<(String, u64)>,
}

/// The world outside.
pub trait Host {
    /// Finds a project and lists its files. Those larger than `most` will not be read.
    fn open(&mut self, source: &Source, most: u64) -> Result<Opened, String>;
    /// Reads some files of the project that was opened last. Nothing for a file that can't be read.
    fn read(&mut self, files: &[usize]) -> Result<Vec<Option<Vec<u8>>>, String>;
    fn write(&mut self, file: &str, bytes: &[u8]) -> Result<(), String>;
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

/// Each report has one of these near its start.
pub const MARKS: [&str; 3] = ["\"paternity\": ", "Paternity test", "Made with paternity"];
/// Bytes read in one go.
const BATCH: u64 = 32_000_000;
/// A specification can be one large page.
const MAX_SPEC: u64 = 30_000_000;

pub fn run(args: &[String], terminal: Terminal, host: &mut dyn Host) -> Outcome {
    let mut o = Outcome::default();
    if let Err(message) = args::parse(args).and_then(|request| act(&request, terminal, host, &mut o)) {
        return Outcome { out: String::new(), err: format!("{message}\n"), code: 2 };
    }
    o
}

fn act(request: &Request, terminal: Terminal, host: &mut dyn Host, o: &mut Outcome) -> Result<(), String> {
    match &request.command {
        Command::Help => o.out = args::HELP.to_string(),
        Command::Version => o.out = format!("paternity {}\n", env!("CARGO_PKG_VERSION")),
        Command::Compare { original, rewrite } => compare_two(request, [original, rewrite], terminal, host, o)?,
        Command::Who { rewrite, candidates } => line_up(request, rewrite, candidates, terminal, host, o)?,
    }
    Ok(())
}

fn compare_two(request: &Request, sources: [&Source; 2], terminal: Terminal, host: &mut dyn Host, o: &mut Outcome) -> Result<(), String> {
    let table = table()?;
    let original = load(host, sources[0])?;
    let rewrite = load(host, sources[1])?;
    let controls = request.controls.iter().map(|s| load(host, s)).collect::<Result<Vec<_>, _>>()?;
    let specs = request.specs.iter().map(|s| load_spec(host, s)).collect::<Result<Vec<_>, _>>()?;
    let rules = Rules { controls: &controls, specs: &specs };
    let comparison = compare(&Sample::new(&original, &table), &Sample::new(&rewrite, &table), &rules);
    let report = Report::new(&original, &rewrite, &comparison, table.families());

    let style =
        Style { color: request.color.unwrap_or(terminal.color), width: request.width.unwrap_or(terminal.width), full: request.full };
    o.out = render(&report, request.print, style);
    for (format, file) in &request.files {
        host.write(file, render(&report, *format, Style { color: false, width: 100, full: true }).as_bytes())?;
        o.err.push_str(&format!("Wrote {}\n", clean(file)));
    }
    let related = |least: u8| report.score.verdict != Verdict::TooSmall && report.score.value >= least;
    if request.fail_at.is_some_and(|least| related(least) || report.score.verdict == Verdict::Partial) {
        o.code = 1;
    }
    Ok(())
}

fn line_up(
    request: &Request,
    rewrite: &Source,
    candidates: &[Source],
    terminal: Terminal,
    host: &mut dyn Host,
    o: &mut Outcome,
) -> Result<(), String> {
    let mut formats = request.files.iter().map(|f| f.0).chain([request.print]);
    if formats.any(|f| matches!(f, Format::Html | Format::Svg)) {
        return Err("`paternity who` writes text, Markdown and JSON. For a page or a picture, compare two projects.".into());
    }
    let table = table()?;
    let rewrite = load(host, rewrite)?;
    let controls = request.controls.iter().map(|s| load(host, s)).collect::<Result<Vec<_>, _>>()?;
    let specs = request.specs.iter().map(|s| load_spec(host, s)).collect::<Result<Vec<_>, _>>()?;
    let rules = Rules { controls: &controls, specs: &specs };
    let sample = Sample::new(&rewrite, &table);
    let mut seen = Vec::new();
    for source in candidates {
        let original = load(host, source)?;
        let comparison = compare(&Sample::new(&original, &table), &sample, &rules);
        seen.push(Seen::new(&Report::new(&original, &rewrite, &comparison, table.families()), &comparison, &original));
    }
    let lineup = Lineup::new(rewrite.name.clone(), rewrite.commit.clone(), seen);
    let render = |format: Format, width: usize| match format {
        Format::Json => lineup.json(),
        Format::Markdown => lineup.markdown(),
        _ => lineup.text(width),
    };
    o.out = render(request.print, request.width.unwrap_or(terminal.width));
    for (format, file) in &request.files {
        host.write(file, render(*format, 100).as_bytes())?;
        o.err.push_str(&format!("Wrote {}\n", clean(file)));
    }
    let related = |c: &Candidate, least: u8| c.verdict == Verdict::Partial || (c.verdict != Verdict::TooSmall && c.score >= least);
    if request.fail_at.is_some_and(|least| lineup.candidates.iter().any(|c| related(c, least))) {
        o.code = 1;
    }
    Ok(())
}

fn table() -> Result<Table, String> {
    Table::parse(include_bytes!("../data/rarity.bin")).ok_or_else(|| "The built-in table of names is damaged.".into())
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

/// Reads a project through the host.
pub fn load(host: &mut dyn Host, source: &Source) -> Result<Project, String> {
    let opened = host.open(source, MAX_FILE as u64)?;
    let mut project = Project::new(&opened.name);
    project.commit = opened.commit.clone();
    let (wanted, rest): (Vec<usize>, Vec<usize>) =
        (0..opened.files.len()).partition(|i| wants(&opened.files[*i].0, opened.files[*i].1) == Wanted::Read);
    for i in rest {
        project.skip(&opened.files[i].0, opened.files[i].1);
    }
    in_batches(host, &opened, &wanted, |files| project.add_all(files))?;
    if project.files.is_empty() {
        return Err(format!("There is no source code in {} that paternity can read.", clean(&source.text)));
    }
    project.finish();
    Ok(project)
}

fn load_spec(host: &mut dyn Host, source: &Source) -> Result<Project, String> {
    let opened = host.open(source, MAX_SPEC)?;
    let mut project = Project::new(&opened.name);
    let wanted: Vec<usize> = (0..opened.files.len()).filter(|i| opened.files[*i].1 <= MAX_SPEC).collect();
    in_batches(host, &opened, &wanted, |files| files.iter().for_each(|(path, bytes)| project.add_spec(path, bytes)))?;
    if project.counts.docs == 0 {
        return Err(format!("There is no text in {} that could be a specification.", clean(&source.text)));
    }
    project.finish();
    Ok(project)
}

fn in_batches(host: &mut dyn Host, opened: &Opened, wanted: &[usize], mut take: impl FnMut(Vec<(String, Vec<u8>)>)) -> Result<(), String> {
    let mut rest = wanted;
    while !rest.is_empty() {
        let mut size = 0;
        let fits = |i: &&usize| {
            size += opened.files[**i].1;
            size <= BATCH
        };
        let count = rest.iter().take_while(fits).count().max(1);
        let (now, later) = rest.split_at(count);
        let bytes = host.read(now)?;
        let files = now.iter().zip(bytes).filter_map(|(i, b)| Some((opened.files[*i].0.clone(), b?)));
        take(files.collect());
        rest = later;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::tests::{ORIGINAL, REWRITE};
    use std::collections::BTreeMap;

    type Files = Vec<(String, Vec<u8>)>;

    #[derive(Default)]
    struct Fake {
        projects: BTreeMap<String, Files>,
        last: Files,
        written: BTreeMap<String, String>,
        reads: Vec<String>,
    }

    impl Host for Fake {
        fn open(&mut self, source: &Source, _: u64) -> Result<Opened, String> {
            self.last = self.projects.get(&source.text).cloned().ok_or(format!("There is no folder {}.", source.text))?;
            let files = self.last.iter().map(|(p, b)| (p.clone(), b.len() as u64)).collect();
            Ok(Opened { name: source.text.clone(), commit: Some("0123456789abcdef0123456789abcdef01234567".into()), files })
        }
        fn read(&mut self, files: &[usize]) -> Result<Vec<Option<Vec<u8>>>, String> {
            self.reads.extend(files.iter().map(|i| self.last[*i].0.clone()));
            Ok(files.iter().map(|i| Some(self.last[*i].1.clone())).collect())
        }
        fn write(&mut self, file: &str, bytes: &[u8]) -> Result<(), String> {
            if file.starts_with("/no/") {
                return Err(format!("{file} can't be written: no such folder."));
            }
            self.written.insert(file.into(), String::from_utf8(bytes.to_vec()).unwrap());
            Ok(())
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
        f
    }

    fn go(line: &str) -> (Outcome, Fake) {
        let mut host = fake();
        let args: Vec<String> = line.split_whitespace().map(String::from).collect();
        let outcome = run(&args, Terminal { color: false, width: 100 }, &mut host);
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
    fn explains_what_went_wrong() {
        for (line, words) in [
            ("old gone", "no folder gone"),
            ("old", "two projects"),
            ("old new --nope", "--nope"),
            ("old empty", "no source code in empty"),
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
}
