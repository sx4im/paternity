//! What the comparison found, in a form that every output shows. Nothing in here needs the
//! projects any more, and every piece of their text went through [`excerpt`].

use crate::calibration::USUAL;
use crate::compare::{BANDS, Comparison, Count, Locus, Pair, Place, Reason, Shared, Twin};
use crate::excerpt::{self, Excerpt, clean, flat};
use crate::left_out::LeftOut;
use crate::marks::{Kind, TOP};
use crate::origin::{self, Credit};
use crate::project::{File, Project};
use crate::score::{Score, Verdict, score};
use crate::term::{self, short_name};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Items kept for each exhibit.
const ITEMS: usize = 60;
/// Pairs of functions shown with their code, and the lines shown of each.
const TWINS: usize = 8;
const TWIN_LINES: usize = 90;
/// Width of a line of code.
const WIDTH: usize = 160;

/// One of the two projects.
#[derive(Debug, Clone, PartialEq)]
pub struct Party {
    pub name: String,
    pub commit: Option<String>,
    /// Languages of the compared code with their lines, largest first.
    pub languages: Vec<(&'static str, usize)>,
    /// How many files were compared, and how many were read as documentation.
    pub files: usize,
    pub documents: usize,
    pub left_out: LeftOut,
    pub functions: usize,
    pub licence: Option<String>,
    /// The part of the code that is in functions with a twin.
    pub in_twins: f32,
}

/// One kind of evidence.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub locus: Locus,
    pub count: Count,
    /// Log10 of how much likelier this is if the projects are related.
    pub index: f32,
    /// What the middle 80% of known ports and of independent projects share, in percent.
    pub ports: [f32; 2],
    pub others: [f32; 2],
}

/// A place in one of the projects.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Spot {
    pub path: String,
    pub line: u32,
    pub code: Excerpt,
}

/// Something that both projects have.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// As written in each project.
    pub text: [String; 2],
    pub at: [Spot; 2],
    /// How many markers it stands for.
    pub weight: u32,
    /// About how many popular projects have it too. Nothing means fewer than the table lists.
    pub seen: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topic {
    Names,
    Messages,
    Comments,
    Numbers,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Exhibit {
    pub topic: Topic,
    /// Best first, at most [`ITEMS`].
    pub items: Vec<Item>,
    /// How many there are in all.
    pub total: usize,
}

/// Two functions that correspond.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub names: [String; 2],
    pub files: [u32; 2],
    /// Position among the functions of the file.
    pub at: [u32; 2],
    pub lines: [u32; 2],
    pub likeness: f32,
}

/// Two functions with their code.
#[derive(Debug, Clone, PartialEq)]
pub struct SideBySide {
    pub names: [String; 2],
    pub paths: [String; 2],
    pub likeness: f32,
    pub code: [Vec<CodeLine>; 2],
    /// Lines left out at the end.
    pub more: [usize; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeLine {
    pub number: u32,
    pub text: String,
    /// Ranges of characters that the other function has too.
    pub marks: Vec<std::ops::Range<usize>>,
}

/// A file with its functions, for the map of the order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub path: String,
    pub functions: usize,
}

/// Two files that share code.
#[derive(Debug, Clone, PartialEq)]
pub struct FilePair {
    pub paths: [String; 2],
    pub count: Count,
    /// Shared markers by [`Kind`].
    pub kinds: [u32; 7],
    pub strong: bool,
    /// The two hold the same text.
    pub same: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Aside {
    pub reason: Reason,
    pub count: usize,
    pub examples: Vec<String>,
}

/// For reports with [`Report::trimmed`].
pub const LEFT_OUT: &str = "The score leaves out copied files, because a few borrowed files say little about the rest.";

/// What speaks for an independent origin, or explains what is shared.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Defence {
    pub aside: Vec<Aside>,
    /// What the rewrite says about the original, and the original about the rewrite.
    pub credits: [Vec<Credit>; 2],
    /// Where the rewrite names the original without saying what for, as `path:line`.
    pub named: Option<String>,
    /// Where the rewrite imports the original, as `path:line`.
    pub imported: Option<String>,
    /// Claims of independence in the documentation of the rewrite.
    pub claims: Vec<Credit>,
    /// Copyright lines of the original, and whether the rewrite has them too.
    pub copyrights: Vec<(String, bool)>,
}

/// A band in the picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    /// Is it in the original, and in the rewrite?
    pub own: [bool; 2],
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub parties: [Party; 2],
    pub score: Score,
    pub rows: Vec<Row>,
    /// A fair sample of the markers, for the picture.
    pub bands: Vec<(Locus, Vec<Drawn>)>,
    pub exhibits: Vec<Exhibit>,
    /// All twins, in the order of the original.
    pub matches: Vec<Match>,
    /// Files with twins, in the order of the matches on the side of the original, and so that the
    /// matches rise on the side of the rewrite.
    pub tracks: [Vec<Track>; 2],
    pub side_by_side: Vec<SideBySide>,
    pub files: Vec<FilePair>,
    /// How many of all pairs of files share code, listed or not.
    pub strong: usize,
    /// How many files of the rewrite are in the original too, word for word.
    pub same_files: usize,
    pub defence: Defence,
    /// Whether the score leaves out files that one project has copied.
    pub trimmed: bool,
    /// Project families in the population table.
    pub families: u32,
}

impl Topic {
    pub fn title(self) -> &'static str {
        match self {
            Topic::Names => "Names that both have and hardly anyone else",
            Topic::Messages => "Messages and patterns with the same wording",
            Topic::Comments => "Comments with the same wording",
            Topic::Numbers => "Odd numbers that both have, not counted by themselves",
        }
    }
}

impl Report {
    /// Short names of the two, or the full ones if the short ones are the same.
    pub fn names(&self) -> [String; 2] {
        let short = self.parties.each_ref().map(|p| short_name(&p.name));
        if short[0] == short[1] { self.parties.each_ref().map(|p| p.name.clone()) } else { short }
    }

    /// The verdict and the names in one line.
    pub fn title(&self) -> String {
        let [a, b] = self.names();
        match self.score.verdict {
            Verdict::Match => format!("Match: {a} and {b} share an origin"),
            Verdict::Partial => match self.strong {
                1 => format!("Partial match: one file of {b} shares code with {a}"),
                n => format!("Partial match: {n} files of {b} share code with {a}"),
            },
            Verdict::Inconclusive => format!("Inconclusive: {a} and {b} share traces, but too few to tell"),
            Verdict::NoMatch => format!("No match: {a} and {b} share as little as independent projects do"),
            Verdict::TooSmall => format!("Too small: {a} and {b} hold too little distinctive code to tell"),
        }
    }

    /// What the verdict means. No text of the projects is in here.
    pub fn headline(&self) -> String {
        let same = match self.same_files {
            0 => String::new(),
            1 => " One file is the same in both.".into(),
            n => format!(" {} files are the same in both.", term::number(n)),
        };
        let meaning: String = match self.score.verdict {
            Verdict::Match => "The two share an origin: one comes from the other, or both come from a third project.".into(),
            Verdict::Partial if self.strong == 1 => {
                "One file in each shares code with the other. Apart from it there is too little to connect the two projects.".into()
            }
            Verdict::Partial => {
                format!("{} files share code. Apart from them there is too little to connect the two projects.", term::number(self.strong))
            }
            Verdict::Inconclusive if self.score.only_names() => {
                let given = self.defence.aside.iter().any(|a| a.reason == Reason::Specified);
                let hint = if given { "" } else { " On the command line, --spec takes its text, and then its words no longer count." };
                format!("Only names match, which also happens when two projects follow the same standard.{hint}")
            }
            Verdict::Inconclusive => "There are traces of a common origin, but too few to tell.".into(),
            Verdict::NoMatch => {
                "Independent projects score this low, but so does a port that was disguised on purpose. This is no proof of independence."
                    .into()
            }
            Verdict::TooSmall => "There is too little distinctive code to tell.".into(),
        };
        let credited = self.defence.credits[1].iter().any(|c| !c.denied);
        let but = match &self.defence.imported {
            Some(_) if !matches!(self.score.verdict, Verdict::NoMatch | Verdict::TooSmall) => {
                " But the rewrite imports the original. A plugin or a client shares names with it without being a copy.".into()
            }
            _ if credited && self.score.verdict != Verdict::Match => {
                " But the rewrite mentions the original, so read what it says about it.".into()
            }
            _ => String::new(),
        };
        meaning + &same + &but
    }

    /// Order of the neighbouring twins: how many keep it, of how many.
    pub fn order(&self) -> Count {
        self.rows.iter().find(|r| r.locus == Locus::Order).map_or(Count::default(), |r| r.count)
    }

    pub fn new(original: &Project, rewrite: &Project, c: &Comparison, families: u32) -> Report {
        let projects = [original, rewrite];
        let mut score = score(&c.findings);
        let files: Vec<FilePair> = c.pairs.iter().take(ITEMS).map(|p| file_pair(projects, p)).collect();
        let strong = c.pairs.iter().filter(|p| p.is_strong()).count();
        if score.verdict != Verdict::Match && strong > 0 {
            score.verdict = Verdict::Partial;
        }
        let rows = c.findings.iter().zip(&score.index).map(|(f, (_, index))| {
            let usual = USUAL.iter().find(|u| u.0 == f.locus);
            let (ports, others) = usual.map_or(([0.0; 2], [0.0; 2]), |u| (u.1, u.2));
            Row { locus: f.locus, count: f.all, index: *index, ports, others }
        });
        let bands = c.bands.iter().map(|(locus, bands)| {
            let one = |b: &crate::compare::Band| {
                let (n, at) = if let Some(at) = b.at[0] { (0, at) } else { (1, b.at[1].unwrap_or(NOWHERE)) };
                Drawn { own: b.at.map(|p| p.is_some()), label: label(projects[n], &at, *locus) }
            };
            (*locus, bands.iter().take(3 * BANDS).map(one).collect())
        });
        let (matches, tracks) = map_of(projects, &c.twins);
        Report {
            parties: [party(original, c, 0), party(rewrite, c, 1)],
            rows: rows.collect(),
            bands: bands.collect(),
            exhibits: exhibits(projects, c, families),
            side_by_side: side_by_side(projects, c),
            matches,
            tracks,
            files,
            strong,
            same_files: same_files(projects),
            defence: defence(projects, c),
            trimmed: c.findings.iter().any(|f| f.all != f.trimmed),
            families,
            score,
        }
    }
}

const NOWHERE: Place = Place { file: 0, func: TOP, line: 0, start: 0, end: 0 };

fn party(p: &Project, c: &Comparison, side: usize) -> Party {
    let mut lines: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut functions = 0;
    let mut covered: HashMap<u32, Vec<bool>> = HashMap::new();
    for (i, f) in p.files.iter().enumerate() {
        let n = f.text.lines().count();
        *lines.entry(f.lang.name).or_default() += n;
        functions += f.reading.funcs.len();
        covered.insert(i as u32, vec![false; n]);
    }
    for t in &c.twins {
        let at = &t.at[side];
        let func = p.files[at.file as usize].reading.funcs.get(at.func as usize);
        if let (Some(f), Some(lines)) = (func, covered.get_mut(&at.file)) {
            let last = (f.end_line as usize).min(lines.len());
            lines[(f.line as usize - 1).min(last)..last].fill(true);
        }
    }
    let total: usize = lines.values().sum();
    let twins = covered.values().flatten().filter(|x| **x).count();
    let mut languages: Vec<(&'static str, usize)> = lines.into_iter().collect();
    languages.sort_by_key(|(name, n)| (std::cmp::Reverse(*n), *name));
    Party {
        name: p.name.clone(),
        commit: p.commit.as_deref().map(clean),
        languages,
        files: p.files.len(),
        documents: p.prose.len(),
        left_out: p.left_out.shown(),
        functions,
        licence: origin::licence(p).map(|l| clean(&l)),
        in_twins: if total == 0 { 0.0 } else { twins as f32 / total as f32 },
    }
}

fn file_pair(projects: [&Project; 2], p: &Pair) -> FilePair {
    let path = |n: usize| clean(&projects[n].files[p.files[n] as usize].path);
    let [a, b] = [0, 1].map(|n| projects[n].files[p.files[n] as usize].text.as_str());
    FilePair { paths: [path(0), path(1)], count: p.count, kinds: p.kinds, strong: p.is_strong(), same: content(a).eq(content(b)) }
}

/// A text without the differences that git makes on some systems.
fn content(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
}

fn same_files([original, rewrite]: [&Project; 2]) -> usize {
    // Files with a line or two can be the same by chance.
    const LEAST: usize = 200;
    let texts = |p: &'_ Project| -> HashSet<Vec<String>> {
        let long = p.files.iter().filter(|f| f.text.len() >= LEAST);
        long.map(|f| content(&f.text).map(String::from).collect()).collect()
    };
    texts(original).intersection(&texts(rewrite)).count()
}

/// The source text that a place covers.
fn source<'a>(p: &'a Project, at: &Place) -> &'a str {
    let text = p.files.get(at.file as usize).map_or("", |f| f.text.as_str());
    text.get(at.start as usize..at.end as usize).unwrap_or("")
}

fn function(p: &Project, at: &Place) -> Option<String> {
    let func = p.files.get(at.file as usize)?.reading.funcs.get(at.func as usize)?;
    Some(flat(&func.name, 80))
}

fn label(p: &Project, at: &Place, locus: Locus) -> String {
    match locus {
        Locus::Flow => format!("steps in {}", function(p, at).unwrap_or_else(|| "the top level".into())),
        Locus::Functions => function(p, at).unwrap_or_default(),
        _ => flat(source(p, at).trim_start_matches(['/', '*', '#', ' ', '\n', '"']), 70),
    }
}

/// The line that starts at or before a byte, and the text of that line.
fn spot(p: &Project, file: u32, range: std::ops::Range<usize>) -> Spot {
    let Some(f) = p.files.get(file as usize) else { return Spot::default() };
    let start = range.start.min(f.text.len());
    let line = f.text.as_bytes()[..start].iter().filter(|b| **b == b'\n').count() as u32 + 1;
    Spot { path: clean(&f.path), line, code: excerpt::line(&f.text, range, WIDTH) }
}

fn exhibits(projects: [&Project; 2], c: &Comparison, families: u32) -> Vec<Exhibit> {
    let ours: Vec<&Shared> = c.shared.iter().filter(|s| s.aside.is_none()).collect();
    let of = |kinds: &[Kind]| ours.iter().copied().filter(|s| kinds.contains(&s.kind)).collect::<Vec<_>>();
    let all = [
        (Topic::Names, (names(projects, &of(&[Kind::Title, Kind::Name]), families), 0)),
        (Topic::Messages, wording(projects, &of(&[Kind::Text]))),
        (Topic::Comments, wording(projects, &of(&[Kind::Comment]))),
        (Topic::Numbers, (numbers(projects, &of(&[Kind::Number, Kind::Table]), families), 0)),
    ];
    all.into_iter()
        .filter(|(_, (drafts, _))| !drafts.is_empty())
        .map(|(topic, (mut drafts, more))| {
            let total = drafts.len() + more;
            let place = |d: &Draft| (projects[0].files.get(d.at[0].0 as usize).map(|f| f.path.clone()), d.at[0].1.start);
            drafts.sort_by(|x, y| y.rank.total_cmp(&x.rank).then_with(|| (place(x), &x.text).cmp(&(place(y), &y.text))));
            drafts.truncate(ITEMS);
            Exhibit { topic, items: drafts.into_iter().map(|d| d.finish(projects)).collect(), total }
        })
        .collect()
}

/// An item before its lines are looked up, which takes time and is needed only for those that are shown.
struct Draft {
    rank: f32,
    text: [String; 2],
    /// The file and the bytes.
    at: [(u32, std::ops::Range<usize>); 2],
    weight: u32,
    seen: Option<u32>,
}

impl Draft {
    fn finish(self, projects: [&Project; 2]) -> Item {
        let [a, b] = self.at;
        let at = [spot(projects[0], a.0, a.1), spot(projects[1], b.0, b.1)];
        Item { text: self.text, at, weight: self.weight, seen: self.seen }
    }
}

/// About how many families have a marker with this many bits, if the table lists it.
fn seen(bits: f32, families: u32) -> Option<u32> {
    let n = families as f32 / bits.exp2();
    (n >= crate::rarity::FLOOR as f32).then_some(n.round() as u32)
}

fn names(projects: [&Project; 2], shared: &[&Shared], families: u32) -> Vec<Draft> {
    let mut known: HashSet<String> = HashSet::new();
    let mut found = Vec::new();
    // Titles first, so that the name of a function points to its definition.
    let (titles, plain): (Vec<&&Shared>, Vec<&&Shared>) = shared.iter().partition(|s| s.kind == Kind::Title);
    for s in titles.into_iter().chain(plain) {
        let text = [0, 1].map(|n| {
            let written = source(projects[n], &s.at[n]);
            // A title can cover more than the name, as in `Class.method`.
            if s.kind == Kind::Title && written.is_empty() {
                function(projects[n], &s.at[n]).unwrap_or_default()
            } else {
                flat(written, 80)
            }
        });
        let words = crate::words::split(&text[0]);
        if words.is_empty() || !known.insert(words.join(" ")) {
            continue;
        }
        let at = s.at.map(|p| (p.file, p.start as usize..p.end as usize));
        let letters = text[0].chars().count().min(30) as f32;
        let rank = s.bits + 1.2 * words.len().min(5) as f32 + 0.05 * letters;
        found.push(Draft { rank, text, at, weight: 1, seen: seen(s.bits, families) });
    }
    found
}

/// Sentences that both have. Each is made of many markers, so they are put back together.
/// Also returns how many more there are.
fn wording(projects: [&Project; 2], shared: &[&Shared]) -> (Vec<Draft>, usize) {
    // A marker knows only the line of a comment where it starts.
    let whole = |n: usize, p: &Place| {
        let comments = projects[n].files.get(p.file as usize).map_or(&[][..], |f| &f.reading.comments);
        let comment = comments.get(comments.partition_point(|c| c.end <= p.start)).filter(|c| c.start <= p.start);
        comment.map_or((p.file, p.start, p.end), |c| (p.file, c.start, c.end))
    };
    let mut groups: BTreeMap<[(u32, u32, u32); 2], u32> = BTreeMap::new();
    for s in shared {
        *groups.entry([whole(0, &s.at[0]), whole(1, &s.at[1])]).or_default() += 1;
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(at, n)| (std::cmp::Reverse(*n), *at));
    let total = groups.len();
    let mut found = Vec::new();
    let mut known: HashSet<String> = HashSet::new();
    for (at, weight) in groups.into_iter().take(ITEMS * 3) {
        let place = |n: usize| Place { file: at[n].0, func: TOP, line: 0, start: at[n].1, end: at[n].2 };
        let Some(runs) = excerpt::common(source(projects[0], &place(0)), source(projects[1], &place(1))) else { continue };
        let whole = [0, 1].map(|n| at[n].1 as usize + runs[n].start..at[n].1 as usize + runs[n].end);
        let text = [0, 1].map(|n| {
            let file = projects[n].files.get(at[n].0 as usize);
            flat(file.and_then(|f| f.text.get(whole[n].clone())).unwrap_or(""), 280)
        });
        if !known.insert(text[0].to_lowercase()) {
            continue;
        }
        let [a, b] = whole;
        let words = text[0].split(' ').count() as f32;
        found.push(Draft { rank: words, text, at: [(at[0].0, a), (at[1].0, b)], weight, seen: None });
    }
    (found, total.saturating_sub(ITEMS * 3))
}

fn numbers(projects: [&Project; 2], shared: &[&Shared], families: u32) -> Vec<Draft> {
    let mut found = Vec::new();
    for s in shared.iter().filter(|s| s.kind == Kind::Number) {
        let text = [0, 1].map(|n| flat(source(projects[n], &s.at[n]), 60));
        let at = s.at.map(|p| (p.file, p.start as usize..p.end as usize));
        let rank = s.bits + text[0].len().min(20) as f32 * 0.1;
        found.push(Draft { rank, text, at, weight: 1, seen: seen(s.bits, families) });
    }
    // A long table is many markers in a row.
    type Functions = [(u32, u32); 2];
    let mut tables: BTreeMap<Functions, (u32, [Place; 2])> = BTreeMap::new();
    for s in shared.iter().filter(|s| s.kind == Kind::Table) {
        let (weight, whole) = tables.entry(s.at.map(|p| (p.file, p.func))).or_insert((0, s.at));
        *weight += 1;
        for (all, p) in whole.iter_mut().zip(&s.at) {
            (all.start, all.end) = (all.start.min(p.start), all.end.max(p.end));
        }
    }
    for (at, (weight, places)) in tables {
        let whole = places.map(|p| p.start as usize..p.end as usize);
        let text = [0, 1].map(|n| {
            let file = projects[n].files.get(at[n].0 as usize);
            flat(file.and_then(|f| f.text.get(whole[n].clone())).unwrap_or(""), 90)
        });
        let [a, b] = whole;
        found.push(Draft { rank: 100.0 + weight as f32, text, at: [(at[0].0, a), (at[1].0, b)], weight, seen: None });
    }
    found
}

/// The twins as points on a map, with the files along both sides.
fn map_of(projects: [&Project; 2], twins: &[Twin]) -> (Vec<Match>, [Vec<Track>; 2]) {
    let mut left: Vec<u32> = twins.iter().map(|t| t.at[0].file).collect();
    left.sort_unstable();
    left.dedup();
    // The files of the rewrite are lined up by where most of their twins are in the original.
    let mut middle: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (i, t) in twins.iter().enumerate() {
        middle.entry(t.at[1].file).or_default().push(i);
    }
    let mut right: Vec<(usize, u32)> = middle.into_iter().map(|(file, at)| (at[at.len() / 2], file)).collect();
    right.sort_unstable();
    let files = [left, right.into_iter().map(|r| r.1).collect::<Vec<u32>>()];
    let places = files.each_ref().map(|list| list.iter().zip(0u32..).map(|(f, i)| (*f, i)).collect::<HashMap<u32, u32>>());
    let index = |n: usize, file: u32| places[n].get(&file).copied().unwrap_or(0);
    let matches = twins
        .iter()
        .map(|t| Match {
            names: [0, 1].map(|n| function(projects[n], &t.at[n]).unwrap_or_default()),
            files: [index(0, t.at[0].file), index(1, t.at[1].file)],
            at: t.at.map(|p| p.func),
            lines: t.at.map(|p| p.line),
            likeness: t.likeness.min(1.0),
        })
        .collect();
    let track = |n: usize| {
        let one = |f: &u32| &projects[n].files[*f as usize];
        files[n].iter().map(one).map(|f: &File| Track { path: clean(&f.path), functions: f.reading.funcs.len() }).collect()
    };
    (matches, [track(0), track(1)])
}

fn side_by_side(projects: [&Project; 2], c: &Comparison) -> Vec<SideBySide> {
    let rare: HashSet<u64> = c.shared.iter().filter(|s| s.aside.is_none()).map(|s| s.hash).collect();
    let length = |t: &Twin| {
        let func = projects[0].files[t.at[0].file as usize].reading.funcs.get(t.at[0].func as usize);
        func.map_or(0, |f| f.end_line.saturating_sub(f.line) + 1)
    };
    // The most telling ones are alike and neither tiny nor endless.
    let mut twins: Vec<(f32, &Twin)> = c.twins.iter().map(|t| (t.likeness * (length(t).min(40) as f32).sqrt(), t)).collect();
    twins.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| (a.1.at[0].file, a.1.at[0].func).cmp(&(b.1.at[0].file, b.1.at[0].func))));
    twins.into_iter().take(TWINS).filter_map(|(_, t)| pair_of_code(projects, t, &rare)).collect()
}

fn pair_of_code(projects: [&Project; 2], t: &Twin, rare: &HashSet<u64>) -> Option<SideBySide> {
    let file = |n: usize| &projects[n].files[t.at[n].file as usize];
    let marks = |n: usize| file(n).reading.marks.iter().filter(move |m| m.func == t.at[n].func && rare.contains(&m.hash));
    let hashes: [HashMap<u64, (u32, u32)>; 2] = [0, 1].map(|n| marks(n).map(|m| (m.hash, (m.start, m.end))).collect());
    let mut code = [Vec::new(), Vec::new()];
    let mut more = [0; 2];
    for n in [0, 1] {
        let (f, other) = (file(n), file(1 - n));
        let func = f.reading.funcs.get(t.at[n].func as usize)?;
        let both = |hash: &u64| hashes[0].contains_key(hash) && hashes[1].contains_key(hash);
        let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
        for m in marks(n).filter(|m| both(&m.hash)) {
            let range = m.start as usize..m.end as usize;
            match m.kind {
                Kind::Text | Kind::Comment => {
                    // Marks the words that agree, not the whole comment.
                    let (start, end) = hashes[1 - n][&m.hash];
                    let theirs = other.text.get(start as usize..end as usize).unwrap_or("");
                    let run = excerpt::common(f.text.get(range.clone()).unwrap_or(""), theirs);
                    ranges.extend(run.map(|r| range.start + r[0].start..range.start + r[0].end));
                }
                Kind::Shape => {}
                _ => ranges.push(range),
            }
        }
        let lines: Vec<(usize, &str)> = lines_of(&f.text, func.line, func.end_line);
        let (from, to) = (lines.first()?.0, lines.last().map(|l| l.0 + l.1.len())?);
        // A marker is listed once for each function. The name can stand there more often.
        let body = f.text.get(from..to).unwrap_or("");
        for tok in crate::lex::lex(body, f.lang).iter().filter(|t| t.kind == crate::lex::Kind::Ident) {
            let name = crate::words::canonical(tok.text(body));
            if name.is_some_and(|name| both(&crate::marks::hash(Kind::Name, &name)) || both(&crate::marks::hash(Kind::Title, &name))) {
                ranges.push(from + tok.start as usize..from + tok.end as usize);
            }
        }
        let indent = lines.iter().filter(|l| !l.1.trim().is_empty()).map(|l| l.1.len() - l.1.trim_start_matches([' ', '\t']).len()).min();
        more[n] = lines.len().saturating_sub(TWIN_LINES);
        for (i, (start, line)) in lines.iter().take(TWIN_LINES).enumerate() {
            code[n].push(code_line(func.line + i as u32, *start, line, indent.unwrap_or(0), &ranges));
        }
    }
    let name = |n: usize| function(projects[n], &t.at[n]).unwrap_or_default();
    let paths = [0, 1].map(|n| clean(&file(n).path));
    Some(SideBySide { names: [name(0), name(1)], paths, likeness: t.likeness.min(1.0), code, more })
}

/// Lines `first` to `last` with the byte where each starts.
fn lines_of(text: &str, first: u32, last: u32) -> Vec<(usize, &str)> {
    let mut start = 0;
    let mut out = Vec::new();
    for (n, line) in text.split_inclusive('\n').enumerate() {
        let number = n as u32 + 1;
        if number > last {
            break;
        }
        if number >= first {
            out.push((start, line.trim_end_matches(['\n', '\r'])));
        }
        start += line.len();
    }
    out
}

fn code_line(number: u32, start: usize, line: &str, indent: usize, ranges: &[std::ops::Range<usize>]) -> CodeLine {
    let skip = line.char_indices().map(|(i, _)| i).chain([line.len()]).take_while(|i| *i <= indent).last().unwrap_or(0);
    let mut text = String::new();
    let mut marks: Vec<std::ops::Range<usize>> = Vec::new();
    let mut length = 0;
    for (i, c) in line[skip..].char_indices() {
        if length >= WIDTH {
            text.push('…');
            break;
        }
        // Tabs become four spaces, so that both sides line up.
        let width = if c == '\t' { 4 } else { 1 };
        text.extend(std::iter::repeat_n(excerpt::visible(c), width));
        let at = start + skip + i;
        if ranges.iter().any(|r| r.contains(&at)) {
            match marks.last_mut() {
                Some(m) if m.end == length => m.end = length + width,
                _ => marks.push(length..length + width),
            }
        }
        length += width;
    }
    CodeLine { number, text, marks }
}

fn defence(projects: [&Project; 2], c: &Comparison) -> Defence {
    let mut aside = Vec::new();
    for reason in [Reason::Documented, Reason::Specified, Reason::Control, Reason::Library, Reason::Data, Reason::Series, Reason::Common] {
        let of: Vec<&Shared> = c.shared.iter().filter(|s| s.aside == Some(reason)).collect();
        if of.is_empty() {
            continue;
        }
        let mut examples: Vec<String> = Vec::new();
        // Names make better examples than fragments of sentences.
        for kind in [Kind::Title, Kind::Name, Kind::Text, Kind::Comment] {
            for s in of.iter().filter(|s| s.kind == kind).take(40) {
                let text = flat(source(projects[0], &s.at[0]).trim_start_matches(['/', '*', '#', ' ', '\n', '"']), 50);
                if examples.len() < 6 && !text.is_empty() && !examples.contains(&text) {
                    examples.push(text);
                }
            }
        }
        aside.push(Aside { reason, count: of.len(), examples });
    }
    let shown =
        |credits: Vec<Credit>| credits.into_iter().map(|c| Credit { path: clean(&c.path), text: clean(&c.text), ..c }).collect::<Vec<_>>();
    let copyrights = origin::copyrights(projects[0]).into_iter().map(|line| (clean(&line), origin::keeps(projects[1], &line)));
    let (credits, named) = origin::credits(projects[1], &projects[0].name);
    let place = |(path, line): (String, u32)| format!("{}:{line}", clean(&path));
    Defence {
        aside,
        credits: [shown(origin::credits(projects[0], &projects[1].name).0), shown(credits)],
        named: named.map(place),
        imported: origin::imports(projects[1], projects[0]).map(place),
        claims: shown(origin::claims(projects[1])),
        copyrights: copyrights.collect(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::compare::{Rules, Sample, compare};
    use crate::rarity::Table;

    pub const ORIGINAL: &str = include_str!("../tests/fixtures/original/ring.c");
    pub const REWRITE: &str = include_str!("../tests/fixtures/rewrite/hole.py");

    fn project(name: &str, files: &[(&str, &str)]) -> Project {
        let mut p = Project::new(name);
        for (path, text) in files {
            p.add(path, text.as_bytes());
        }
        p.finish();
        p
    }

    /// A report on two small projects, as an example for the outputs.
    pub fn example() -> Report {
        let mit = "MIT License\n\nCopyright (c) 2019 Ada Example\n\nPermission is hereby granted, free of charge, to any person";
        let a = project("ada/ring", &[("src/ring.c", ORIGINAL), ("LICENSE", mit), ("README.md", "Uses `depth_budget`.\n")]);
        let readme = "# ring.py\n\nA clean-room implementation, not derived from ring.\n";
        let b = project("someone/ring.py", &[("ring/hole.py", REWRITE), ("README.md", readme), ("tests/test_x.py", "x = 1\n")]);
        report(&a, &b)
    }

    fn report(a: &Project, b: &Project) -> Report {
        let table = Table::parse(&Table::encode(1000, &[])).unwrap();
        let c = compare(&Sample::new(a, &table), &Sample::new(b, &table), &Rules::default());
        Report::new(a, b, &c, table.families())
    }

    fn exhibit(r: &Report, topic: Topic) -> &Exhibit {
        r.exhibits.iter().find(|e| e.topic == topic).unwrap()
    }

    #[test]
    fn describes_the_two_projects() {
        let r = example();
        let [a, b] = &r.parties;
        assert_eq!((a.name.as_str(), b.name.as_str()), ("ada/ring", "someone/ring.py"));
        assert_eq!(a.languages, [("C", ORIGINAL.lines().count())]);
        assert_eq!(b.languages, [("Python", REWRITE.lines().count())]);
        assert_eq!((a.functions, b.functions), (3, 3));
        assert_eq!((a.files, b.files, b.documents), (1, 1, 1));
        assert_eq!((a.licence.as_deref(), b.licence.as_deref()), (Some("MIT"), None));
        assert!(a.in_twins > 0.7 && a.in_twins <= 1.0, "{}", a.in_twins);
    }

    #[test]
    fn has_a_row_for_each_kind_of_evidence() {
        let r = example();
        assert_eq!(r.rows.len(), 7);
        let names = &r.rows[0];
        assert_eq!(names.locus, Locus::Names);
        assert!(names.count.shared * 10 > names.count.of * 8, "{names:?}");
        assert!(names.index > 0.0 && names.ports[1] > names.others[1]);
        assert_eq!(r.bands.len(), 5);
        assert!(r.bands[0].1.iter().any(|b| b.own == [true, true] && !b.label.is_empty()));
    }

    #[test]
    fn shows_names_as_they_are_written() {
        let r = example();
        let names = exhibit(&r, Topic::Names);
        let item = names.items.iter().find(|i| i.text[0] == "best_so_far").expect("best_so_far");
        assert_eq!(item.text[1], "bestSoFar");
        assert_eq!((item.at[0].path.as_str(), item.at[1].path.as_str()), ("src/ring.c", "ring/hole.py"));
        for (n, spot) in item.at.iter().enumerate() {
            let marked: String = spot.code.text.chars().skip(spot.code.mark.start).take(spot.code.mark.len()).collect();
            assert_eq!(marked, item.text[n]);
        }
        assert_eq!(item.seen, None);
        // The name of a function is shown once, not a second time as a plain name.
        assert_eq!(names.items.iter().filter(|i| i.text[0] == "splice_bridge").count(), 1);
        // What the documentation mentions is not evidence.
        assert!(names.items.iter().all(|i| i.text[0] != "depth_budget"));
        // Several words say more than one.
        assert!(names.items[0].text[0].contains('_'), "{:?}", names.items[0]);
    }

    #[test]
    fn quotes_wording_once_and_in_full() {
        let r = example();
        let comments = exhibit(&r, Topic::Comments);
        let quotes: Vec<&str> = comments.items.iter().map(|i| i.text[0].as_str()).collect();
        assert!(quotes.contains(&"Find the hole vertex that is furthest to the left"), "{quotes:?}");
        assert!(quotes.contains(&"Splice the ring back together after the bridge was found"), "{quotes:?}");
        assert_eq!(quotes.len(), 3);
        let messages = exhibit(&r, Topic::Messages);
        assert_eq!(messages.items[0].text, ["polygon is larger than the grid cell", "polygon is larger than the grid cell"]);
        assert_eq!(messages.items[0].at[1].line, 11);
    }

    #[test]
    fn quotes_a_comment_whose_lines_end_elsewhere() {
        let text = "The bridge must be found before the ring is cut open, or else the hole vertex is lost for good.";
        let a = project("a", &[("a.c", &format!("/* {text} */\nint splice_bridge(int x) {{ return x; }}\n"))]);
        let lines = "# The\n# bridge must be found before\n# the ring is cut open, or else the hole vertex\n# is lost for good.\n";
        let b = project("b", &[("b.py", &format!("{lines}def splice_bridge(x):\n    return x\n"))]);
        let r = report(&a, &b);
        let quotes: Vec<&str> = exhibit(&r, Topic::Comments).items.iter().map(|i| i.text[1].as_str()).collect();
        assert_eq!(quotes, [text.trim_end_matches('.')]);
    }

    #[test]
    fn shows_odd_numbers() {
        let r = example();
        let numbers = exhibit(&r, Topic::Numbers);
        assert_eq!(numbers.items[0].text, ["40503", "40503"]);
    }

    #[test]
    fn puts_twins_side_by_side() {
        let r = example();
        let names: Vec<[&str; 2]> = r.matches.iter().map(|m| [m.names[0].as_str(), m.names[1].as_str()]).collect();
        let expected = [["find_leftmost_hole", "findLeftmostHole"], ["splice_bridge", "spliceBridge"], ["prune_chain", "pruneChain"]];
        assert_eq!(names, expected);
        assert_eq!(r.matches[1].at, [1, 1]);
        assert_eq!(r.tracks[0], [Track { path: "src/ring.c".into(), functions: 3 }]);
        let first = r.side_by_side.iter().find(|s| s.names[0] == "find_leftmost_hole").unwrap();
        assert_eq!(first.paths, ["src/ring.c", "ring/hole.py"]);
        assert_eq!(first.code[0][0].number, 2);
        assert_eq!(first.code[0][0].text, "static int find_leftmost_hole(struct ring *start) {");
        assert_eq!(first.code[0].len(), 9);
        let marked =
            |l: &CodeLine| l.marks.iter().map(|m| l.text.chars().skip(m.start).take(m.len()).collect::<String>()).collect::<Vec<_>>();
        // Nothing is common in the empty table of this test, so the parameter counts as well.
        assert_eq!(marked(&first.code[0][0]), ["find_leftmost_hole", "start"]);
        assert!(marked(&first.code[1][1]).contains(&"bestSoFar".to_string()), "{:?}", first.code[1][1]);
        // Indentation stays, relative to the function.
        assert!(first.code[1][1].text.starts_with("    bestSoFar"), "{:?}", first.code[1][1]);
    }

    #[test]
    fn hears_the_defence() {
        let r = example();
        let documented = r.defence.aside.iter().find(|a| a.reason == Reason::Documented).unwrap();
        assert_eq!((documented.count, documented.examples.as_slice()), (1, &["depth_budget".to_string()][..]));
        assert_eq!(r.defence.claims.len(), 1);
        assert_eq!(r.defence.credits[1].iter().map(|c| c.denied).collect::<Vec<_>>(), [true]);
        assert_eq!(r.defence.copyrights, [("Copyright (c) 2019 Ada Example".to_string(), false)]);
    }

    /// Functions that no other project has.
    fn own(tag: &str, n: usize) -> String {
        let word = |i: usize| [i / 26 % 26, i % 26].map(|k| char::from(b'a' + k as u8)).iter().collect::<String>();
        let function = |i: usize| {
            let w = word(i * 11 + 5);
            let number = i * 37 + 1001;
            format!("def {tag}{w}Handler(self):\n    {tag}{w}State = self.{w}{tag}Count + {number}\n    return {tag}{w}State\n")
        };
        (0..n).map(function).collect()
    }

    #[test]
    fn a_shared_file_counts_even_if_the_rest_says_nothing() {
        // Hundreds of lines without a single rare name, and one file in common.
        let plain = "x = x + 1\n".repeat(400);
        let r = report(&project("a", &[("m.py", &plain), ("ring.c", ORIGINAL)]), &project("b", &[("m.py", &plain), ("hole.py", REWRITE)]));
        assert_eq!((r.score.verdict, r.strong), (Verdict::Partial, 1), "{:?} {:?}", r.score, r.files);
    }

    #[test]
    fn a_low_score_does_not_deny_what_the_two_share() {
        let both = "def reticulate_splines(ring):\n    return ring\n";
        let [a, b] = ["alpha", "omega"].map(|name| project(name, &[("main.py", &(own(name, 60) + both))]));
        let r = report(&a, &b);
        assert!(r.score.verdict == Verdict::NoMatch && r.rows.iter().any(|row| row.count.shared > 0), "{:?}", r.score);
        assert_eq!(r.title(), "No match: alpha and omega share as little as independent projects do");
        assert!(!r.headline().contains("no trace"), "{}", r.headline());
    }

    #[test]
    fn the_verdict_does_not_overlook_what_the_rewrite_says() {
        let a = project("x/ring", &[("main.py", &own("alpha", 60))]);
        let says = |readme: &str| {
            let r = report(&a, &project("y/hoop", &[("app.py", &own("omega", 60)), ("README.md", readme)]));
            assert_eq!(r.score.verdict, Verdict::NoMatch, "{:?}", r.score);
            r.headline().ends_with(" But the rewrite mentions the original, so read what it says about it.")
        };
        assert!(says("# hoop\n\nA Python port of ring.\n"));
        assert!(!says("# hoop\n\nA small library.\n"));
        assert!(!says("# hoop\n\nWritten from scratch, not a port of ring.\n"));
    }

    #[test]
    fn says_when_the_rewrite_is_built_on_the_original() {
        let says = |of: &str, first: &str| {
            let r = report(&project("x/ring", &[("ring.py", of)]), &project("y/hoop", &[("hoop.py", &format!("{first}\n{REWRITE}"))]));
            let but = " But the rewrite imports the original. A plugin or a client shares names with it without being a copy.";
            let all = [
                r.headline(),
                crate::term::render(&r, crate::term::Style { color: false, width: 400, full: false }),
                crate::markdown::render(&r),
                crate::html::render(&r),
            ];
            let found = all.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ").contains(but.trim()));
            assert_eq!(found, [found[0]; 4]);
            (r.score.verdict == Verdict::Match, found[0])
        };
        assert_eq!(says(REWRITE, "from ring import seal"), (true, true));
        assert_eq!(says(REWRITE, "from rings import seal"), (true, false));
        // Without a match there is nothing to explain.
        assert_eq!(says(&own("alpha", 60), "from ring import seal"), (false, false));
    }

    #[test]
    fn one_shared_file_is_a_partial_match() {
        // Both projects have plenty of code of their own, and one file in common.
        let (left, right) = (own("alpha", 400), own("omega", 400));
        let a = project("a", &[("main.py", &left), ("ring.c", ORIGINAL)]);
        let b = project("b", &[("app.py", &right), ("hole.py", REWRITE)]);
        let r = report(&a, &b);
        assert_eq!(r.score.verdict, Verdict::Partial, "{:?}", r.score);
        let strong: Vec<_> = r.files.iter().filter(|f| f.strong).map(|f| f.paths.clone()).collect();
        assert_eq!(strong, [["ring.c".to_string(), "hole.py".to_string()]]);
        assert!(r.trimmed && !example().trimmed, "{:?} {:?}", r.files, r.rows);
        assert_eq!(r.title(), "Partial match: one file of b shares code with a");
        // Every form of the report says that this file was left out, and only then.
        for r in [&r, &example()] {
            let terminal = crate::term::render(r, crate::term::Style { color: false, width: 160, full: false });
            for text in [terminal, crate::markdown::render(r), crate::html::render(r)] {
                assert_eq!(text.contains(LEFT_OUT), r.trimmed, "{text}");
            }
        }
        assert!(r.headline().starts_with("One file in each shares code with the other. Apart from it"), "{}", r.headline());
    }

    #[test]
    fn every_report_says_what_was_left_out() {
        let a = project("a", &[("ring.c", ORIGINAL), ("test/a.c", "int a;"), ("test/b.c", "int b;")]);
        let more = [("vendor/z.py", "c = 1"), ("lib/<b>/venv/x.py", "a = 1"), ("lib/<b>/venv/y.py", "b = 1"), ("dist/x.py", "d = 1")];
        let b = project("b", &[&[("hole.py", REWRITE)], &more[..]].concat());
        let r = report(&a, &b);
        // Even if there was too little to compare.
        let small = report(&a, &project("b", &[&[("x.py", "a = 1")], &more[..]].concat()));
        assert_eq!((r.score.verdict, small.score.verdict), (Verdict::Match, Verdict::TooSmall));
        for r in [r, small] {
            let terminal = crate::term::render(&r, crate::term::Style { color: false, width: 160, full: false });
            assert!(terminal.contains("Not compared in a: 2 test files (test)\n"), "{terminal}");
            assert!(
                terminal.contains("Not compared in b: 3 bundled files (“lib/<b>/venv”, vendor), 1 generated file (dist)\n"),
                "{terminal}"
            );
            let markdown = crate::markdown::render(&r);
            assert!(
                markdown.contains("Not compared in `b`: 3 bundled files (`lib/<b>/venv`, `vendor`), 1 generated file (`dist`)\n"),
                "{markdown}"
            );
            let page = crate::html::render(&r);
            assert!(page.contains("Not compared: 3 bundled files (<code>lib/&lt;b&gt;/venv</code>, <code>vendor</code>), 1 generated file (<code>dist</code>)."), "{page}");
            let json = crate::json::render(&r);
            let place = "\"places\": [\n          {\n            \"name\": \"lib/\\u003cb>/venv\",\n            \"files\": 2\n          }";
            assert!(json.contains(place), "{json}");
        }
        // Nothing, if there is nothing to say.
        let whole = report(&project("a", &[("ring.c", ORIGINAL)]), &project("b", &[("hole.py", REWRITE)]));
        assert!(!crate::term::render(&whole, crate::term::Style { color: false, width: 160, full: false }).contains("Not compared"));
    }

    #[test]
    fn counts_all_files_that_share_code() {
        // More than the report lists.
        let count = ITEMS + 10;
        let word = |n: usize| (0..5).map(|k| char::from(b'a' + (n * 7919 / 26usize.pow(k) % 26) as u8)).collect::<String>();
        let file = |i: usize| {
            let comment: String = (0..40).map(|k| format!(" {}", word(i * 100 + k))).collect();
            (format!("{}.py", word(i)), format!("#{comment}\n{}", own(&word(i), 8)))
        };
        let both: Vec<(String, String)> = (0..count).map(file).collect();
        let with = |tag: &str| {
            let rest = own(tag, 700);
            let files = both.iter().map(|(p, t)| (p.as_str(), t.as_str())).chain([("own.py", rest.as_str())]);
            project(tag, &files.collect::<Vec<_>>())
        };
        let r = report(&with("alpha"), &with("omega"));
        assert_eq!((r.score.verdict, r.files.len()), (Verdict::Partial, ITEMS));
        assert!(r.headline().starts_with(&format!("{count} files share code.")), "{}", r.headline());
        assert!(r.title().contains(&format!("{count} files")), "{}", r.title());
    }

    #[test]
    fn names_alone_point_to_a_standard() {
        let list = ["AddRoundKey", "SubBytes", "ShiftRows", "MixColumns", "KeyExpansion", "RotWord", "InvCipher", "InvSubBytes"];
        let c: String = list.iter().map(|n| format!("void {n}(int x) {{ {n}State = x; }}\n")).collect();
        let py: String = list.iter().map(|n| format!("def {n}(self, kettle):\n    self.{n}State = kettle\n")).collect();
        let a = project("a", &[("aes.c", &c), ("own.py", &own("alpha", 12))]);
        let r = report(&a, &project("b", &[("aes.py", &(py + &own("omega", 12)))]));
        assert_eq!(r.score.verdict, Verdict::Inconclusive, "{:?}", r.score);
        assert!(r.headline().starts_with("Only names match") && r.headline().contains("--spec"), "{}", r.headline());
        // Whoever gave one needs no such advice.
        let mut r = r;
        r.defence.aside.push(Aside { reason: Reason::Specified, count: 1, examples: vec!["MixColumns".into()] });
        assert_eq!(r.headline(), "Only names match, which also happens when two projects follow the same standard.");
    }

    #[test]
    fn says_which_files_are_the_same() {
        assert_eq!(example().same_files, 0);
        let tiny = "from .ring import *\n";
        let a = project("a", &[("lib/ring.c", ORIGINAL), ("a/__init__.py", tiny)]);
        let b = project("b", &[("src/copy.c", &ORIGINAL.replace('\n', "\r\n")), ("b/__init__.py", tiny), ("hole.py", REWRITE)]);
        let r = report(&a, &b);
        // Files with a line or two are the same by chance.
        assert_eq!(r.same_files, 1);
        assert!(r.headline().ends_with(" One file is the same in both."), "{}", r.headline());
        let same: Vec<_> = r.files.iter().map(|f| (f.paths[1].as_str(), f.same)).collect();
        assert_eq!(same, [("src/copy.c", true), ("hole.py", false)]);
        assert!(crate::json::render(&r).contains("\"same_files\": 1"));
        for text in [crate::html::render(&r), crate::markdown::render(&r)] {
            assert!(text.contains("One file is the same in both."), "{text}");
        }
        let r = report(&a, &a);
        assert!(r.headline().ends_with(" One file is the same in both."), "{}", r.headline());
    }

    #[test]
    fn projects_with_the_same_name_can_be_told_apart() {
        let mut r = example();
        assert_eq!(r.names(), ["ring", "ring.py"]);
        assert_eq!(r.title(), "Match: ring and ring.py share an origin");
        r.parties[1].name = "someone/ring".into();
        assert_eq!(r.names(), ["ada/ring", "someone/ring"]);
    }

    #[test]
    fn unrelated_projects_make_an_empty_report() {
        let r = report(&project("a", &[("ring.c", ORIGINAL)]), &project("b", &[("x.js", "export const hello = 'world';")]));
        assert!(r.matches.is_empty() && r.exhibits.is_empty() && r.side_by_side.is_empty() && r.files.is_empty());
        let r = report(&project("a", &[]), &project("b", &[]));
        assert_eq!(r.score.verdict, Verdict::TooSmall);
        assert_eq!(r.parties[0].in_twins, 0.0);
    }

    #[test]
    fn hostile_text_is_made_harmless() {
        let evil = ORIGINAL.replace("bridge was found", "bridge \u{1b}]0;x\u{7} was \u{202e}found");
        let r = report(&project("a\u{1b}[2J", &[("src/\u{1b}[1mring.c", &evil)]), &project("b", &[("hole.py", REWRITE)]));
        let shown = format!("{r:?}");
        assert!(!shown.contains("\\u{1b}") && !shown.contains("\\u{7}") && !shown.contains("\\u{202e}"), "{shown}");
    }
}
