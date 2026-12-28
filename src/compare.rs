//! Compares two projects: what they share, which functions correspond, and what must not count.

use crate::marks::{self, Kind, TOP};
use crate::project::Project;
use crate::rarity::Table;
use crate::words;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// What the comparison is allowed to know besides the two projects.
#[derive(Default, Clone, Copy)]
pub struct Rules<'a> {
    /// Independent projects that do the same job. What they also have proves nothing.
    pub controls: &'a [Project],
    /// Specifications and other documents that both authors could read.
    pub specs: &'a [Project],
}

/// Why a shared marker does not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// Popular projects use it too.
    Common,
    /// Both projects have it only inside strings, as in a list of keywords.
    Data,
    /// The original's own documentation mentions it.
    Documented,
    /// A specification mentions it.
    Specified,
    /// An independent project has it too.
    Control,
    /// It differs only by a number from one that counts.
    Series,
    /// The rewrite only calls it, or names like it: it belongs to a library or to the original itself.
    Library,
}

impl Reason {
    pub fn label(self) -> &'static str {
        match self {
            Reason::Common => "popular projects have it too",
            Reason::Data => "both have it only as data, as in a list of keywords",
            Reason::Documented => "the original's own documentation mentions it",
            Reason::Specified => "the specification mentions it",
            Reason::Control => "the independent project has it too",
            Reason::Series => "they differ only by a number from one that counts",
            Reason::Library => "the rewrite only calls them: they belong to a library, or to the original itself",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Place {
    pub file: u32,
    /// Index into the functions of the file, or [`TOP`].
    pub func: u32,
    pub line: u32,
    /// Byte range in the file.
    pub start: u32,
    pub end: u32,
}

/// A marker that both projects have.
#[derive(Debug, Clone, PartialEq)]
pub struct Shared {
    pub kind: Kind,
    pub hash: u64,
    /// How surprising it is, in bits.
    pub bits: f32,
    /// Where it is first found in the original and in the rewrite.
    pub at: [Place; 2],
    pub aside: Option<Reason>,
}

/// So many shared, of so many that could have been.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Count {
    pub shared: u32,
    pub of: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Locus {
    Names,
    Functions,
    Messages,
    Comments,
    Flow,
    Twins,
    Order,
}

impl Locus {
    pub fn label(self) -> &'static str {
        match self {
            Locus::Names => "Rare names",
            Locus::Functions => "Function names",
            Locus::Messages => "Messages",
            Locus::Comments => "Comments",
            Locus::Flow => "Control flow",
            Locus::Twins => "Twin functions",
            Locus::Order => "Twins in order",
        }
    }

    pub fn meaning(self) -> &'static str {
        match self {
            Locus::Names => "Identifiers that hardly any other project uses, whatever the naming style.",
            Locus::Functions => "The same, for the names of functions.",
            Locus::Messages => "Wording of messages and patterns.",
            Locus::Comments => "Wording of comments.",
            Locus::Flow => "Runs of six steps, such as loop, compare, assign, call.",
            Locus::Twins => "Functions with a counterpart in the other project.",
            Locus::Order => "How often the next twin in the original also comes later in the rewrite.",
        }
    }
}

/// One kind of evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Finding {
    pub locus: Locus,
    pub all: Count,
    /// Without copied files, so that a few borrowed files can't decide the result.
    pub trimmed: Count,
}

/// A function in the original and its counterpart in the rewrite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Twin {
    pub at: [Place; 2],
    pub bits: f32,
    /// 1 when everything about the two functions matches.
    pub likeness: f32,
}

/// Two files that share more than their projects do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pair {
    pub files: [u32; 2],
    pub count: Count,
    /// What is shared, by [`Kind`].
    pub kinds: [u32; 7],
    pub bits: f32,
}

impl Pair {
    /// Do the two files share code, whatever the rest of the projects do?
    ///
    /// Files that follow the same standard can share a hundred names or a table of numbers. Those
    /// that share code also share comments or control flow. `bench/README.md` has the measurements.
    pub fn is_strong(&self) -> bool {
        let of = |kind: Kind| self.kinds[kind as usize];
        let (shapes, others) = (of(Kind::Shape), self.count.shared - of(Kind::Shape));
        let substance = of(Kind::Comment) >= 5 || (shapes >= 10 && others >= 3) || shapes >= 60;
        self.count.shared >= 20 && self.count.shared * 4 >= self.count.of && substance
    }
}

/// A marker drawn as a band: where it is in each project, if it is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Band {
    pub hash: u64,
    pub at: [Option<Place>; 2],
}

/// Bands per project and kind of evidence.
pub const BANDS: usize = 12;

/// How many of the bands are shared, so that the picture shows the same part as the count.
fn sample(count: Count) -> usize {
    let bands = BANDS.min(count.of as usize);
    if count.of == 0 {
        return 0;
    }
    let part = f64::from(count.shared) / f64::from(count.of);
    let shown = (part * bands as f64).round() as usize;
    // A trace gets a band too, but not one in a thousand. Only a full match gets all of them.
    let least = usize::from(part >= 0.02);
    let most = if count.shared == count.of { bands } else { bands - 1 };
    shown.clamp(least.min(most), most)
}

#[derive(Debug, Default)]
pub struct Comparison {
    pub findings: Vec<Finding>,
    /// Rarest first.
    pub shared: Vec<Shared>,
    /// In the order of the original.
    pub twins: Vec<Twin>,
    /// Best first.
    pub pairs: Vec<Pair>,
    /// A sample of the markers, for a picture.
    pub bands: Vec<(Locus, Vec<Band>)>,
}

/// Bits a marker needs to count: fewer than one family in 250 has it. Shapes need more, because
/// six operations in a row can come out the same by chance.
fn least_bits(kind: Kind) -> f32 {
    if kind == Kind::Shape { 9.0 } else { 8.0 }
}

/// Functions need this much in common, in bits and as a share, to be twins.
const TWIN_BITS: f32 = 30.0;
const TWIN_LIKENESS: f32 = 0.25;
/// A marker found in more functions than this says nothing about which ones correspond.
const CROWD: usize = 40;
/// Candidates looked at for each function.
const CANDIDATES: usize = 8;
/// Twins in the same two files that it takes to speak of an order.
const RUN: usize = 3;
/// Shared markers that make two files worth reporting.
const PAIR: u32 = 6;

/// One occurrence of a marker, once per function.
struct Entry {
    hash: u64,
    unit: u32,
    kind: Kind,
    /// For the name of a function, the same words as a plain name. Else the hash itself.
    alias: u64,
    line: u32,
    start: u32,
    end: u32,
    quoted: bool,
    called: bool,
}

/// A marker of one project, with all its occurrences.
struct Marker {
    hash: u64,
    kind: Kind,
    /// See [`Entry`].
    alias: u64,
    bits: f32,
    /// Where its entries start and end.
    first: u32,
    last: u32,
    /// Only found inside strings.
    quoted: bool,
    /// Always called and never defined, so it belongs to a library.
    called: bool,
    /// The same for all names that differ only by a number, zero for a name without one.
    series: u64,
}

/// A project prepared for comparison. This takes longer than the comparison itself, so keep it to
/// compare a project with several others.
pub struct Sample<'a> {
    pub project: &'a Project,
    /// Lines of code in each file.
    lines: Vec<u32>,
    /// File and function of each unit. The top level of a file is a unit too.
    units: Vec<(u32, u32)>,
    /// Sorted by hash, then by unit.
    entries: Vec<Entry>,
    /// Sorted by hash.
    markers: Vec<Marker>,
}

impl<'a> Sample<'a> {
    pub fn new(project: &'a Project, table: &Table) -> Self {
        let mut units = Vec::new();
        let mut entries = Vec::new();
        for (f, file) in project.files.iter().enumerate() {
            let base = units.len() as u32;
            let top = file.reading.funcs.len() as u32;
            units.extend((0..top).map(|g| (f as u32, g)));
            units.push((f as u32, TOP));
            for m in &file.reading.marks {
                let title = |f: &crate::segment::Func| words::canonical(&f.name).map(|n| marks::hash(Kind::Name, &n));
                let alias = match m.kind {
                    Kind::Title => file.reading.funcs.get(m.func as usize).and_then(title).unwrap_or(m.hash),
                    _ => m.hash,
                };
                let unit = base + if m.func == TOP { top } else { m.func };
                entries.push(Entry {
                    hash: m.hash,
                    unit,
                    kind: m.kind,
                    alias,
                    line: m.line,
                    start: m.start,
                    end: m.end,
                    quoted: m.quoted,
                    called: m.called,
                });
            }
        }
        entries.sort_unstable_by_key(|e| (e.hash, e.unit, e.start));
        let mut markers: Vec<Marker> = Vec::new();
        for (i, e) in entries.iter().enumerate() {
            match markers.last_mut() {
                Some(m) if m.hash == e.hash => {
                    m.last = i as u32 + 1;
                    m.quoted &= e.quoted;
                    m.called &= e.called;
                }
                _ => {
                    let (first, last) = (i as u32, i as u32 + 1);
                    let text = &project.files[units[e.unit as usize].0 as usize].text[e.start as usize..e.end as usize];
                    let series = if matches!(e.kind, Kind::Name | Kind::Title) { series(text) } else { 0 };
                    markers.push(Marker {
                        hash: e.hash,
                        kind: e.kind,
                        alias: e.alias,
                        bits: table.bits(e.hash),
                        first,
                        last,
                        quoted: e.quoted,
                        called: e.called,
                        series,
                    });
                }
            }
        }
        let defined: HashSet<u64> = markers.iter().filter(|m| m.kind == Kind::Title).map(|m| m.alias).collect();
        markers.iter_mut().for_each(|m| m.called &= !defined.contains(&m.hash));
        let lines = project.files.iter().map(|f| f.text.lines().count() as u32).collect();
        Sample { project, lines, units, entries, markers }
    }

    fn entries(&self, m: &Marker) -> &[Entry] {
        &self.entries[m.first as usize..m.last as usize]
    }

    /// A marker as it is written where it was found first.
    fn text(&self, marker: usize) -> &str {
        let e = &self.entries(&self.markers[marker])[0];
        &self.project.files[self.units[e.unit as usize].0 as usize].text[e.start as usize..e.end as usize]
    }

    fn place(&self, e: &Entry) -> Place {
        let (file, func) = self.units[e.unit as usize];
        Place { file, func, line: e.line, start: e.start, end: e.end }
    }

    fn unit_place(&self, unit: u32) -> Place {
        let (file, func) = self.units[unit as usize];
        let reading = &self.project.files[file as usize].reading;
        let line = reading.funcs.get(func as usize).map_or(1, |f| f.line);
        Place { file, func, line, start: 0, end: 0 }
    }

    /// Files that have a marker, unless there are many.
    fn files(&self, m: &Marker) -> Vec<u32> {
        let mut files: Vec<u32> = self.entries(m).iter().take(CROWD).map(|e| self.units[e.unit as usize].0).collect();
        files.dedup();
        files
    }
}

/// Identifies a name without its numbers, however it is spelled. Zero if it has none.
fn series(name: &str) -> u64 {
    if !name.bytes().any(|b| b.is_ascii_digit()) {
        return 0;
    }
    let rest: String = name.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase).collect();
    marks::hash(Kind::Name, &rest).max(1)
}

/// Names that differ only by a number count as one name, and what is known about one is known about all.
fn settle_series<'a>(a: &mut Side<'a>, b: &mut Side<'a>, joined: &[(usize, usize)]) {
    let mut known: HashMap<u64, Reason> = HashMap::new();
    for side in [&*a, &*b] {
        for (m, aside) in side.sample.markers.iter().zip(&side.aside).filter(|(m, _)| m.series != 0) {
            if let Some(reason @ (Reason::Documented | Reason::Specified | Reason::Control)) = aside {
                known.entry(m.series).and_modify(|r| *r = (*r).min(*reason)).or_insert(*reason);
            }
        }
    }
    for side in [&mut *a, &mut *b] {
        for (m, aside) in side.sample.markers.iter().zip(&mut side.aside).filter(|(m, a)| m.series != 0 && a.is_none()) {
            *aside = known.get(&m.series).copied();
        }
    }
    // Both sides keep the same member, if they have one in common.
    let mut both: HashMap<(Kind, u64), u64> = HashMap::new();
    for m in joined.iter().filter(|(i, j)| a.counts(*i) && b.counts(*j)).map(|(i, _)| &a.sample.markers[*i]) {
        both.entry((m.kind, m.series)).or_insert(m.hash);
    }
    for side in [&mut *a, &mut *b] {
        let mut kept = both.clone();
        for i in 0..side.sample.markers.len() {
            let m = &side.sample.markers[i];
            if m.series != 0 && side.counts(i) && *kept.entry((m.kind, m.series)).or_insert(m.hash) != m.hash {
                side.aside[i] = Some(Reason::Series);
            }
        }
    }
}

/// The first word of a name: `glfw` in `glfwInit`, `GLFW` in `GLFW_PRESS`. Where the next word
/// starts can be unclear, as in `GLFWwindow` and `XMLParser`, so there can be two.
fn first_words(name: &str) -> impl Iterator<Item = &str> {
    let upper = name.bytes().take_while(u8::is_ascii_uppercase).count();
    let lower = name.bytes().skip(upper).take_while(u8::is_ascii_lowercase).count();
    let ends = if upper < 2 { [upper + lower, 0] } else { [upper, if lower > 0 { upper - 1 } else { 0 }] };
    ends.into_iter().filter(|n| *n > 1).map(|n| &name[..n])
}

/// A library marks its names: `glfwInit`, `GLFW_PRESS`, `GLFWwindow`. If both projects call it, none of
/// these names count.
fn settle_libraries<'a>(a: &mut Side<'a>, b: &mut Side<'a>, joined: &[(usize, usize)]) {
    const CALLS: u32 = 3;
    let word = |name: &str| first_words(name).next().map(str::to_lowercase);
    let mut called: HashMap<String, u32> = HashMap::new();
    for (i, j) in joined {
        if a.markers[*i].called && b.markers[*j].called {
            word(a.text(*i)).into_iter().for_each(|w| *called.entry(w).or_default() += 1);
        }
    }
    called.retain(|_, n| *n >= CALLS);
    // A few helpers may have names like these. Whoever defines more of them is the library.
    for side in [&*a, &*b] {
        let mut defined: HashMap<String, u32> = HashMap::new();
        for i in (0..side.markers.len()).filter(|i| side.markers[*i].kind == Kind::Title) {
            word(side.text(i)).into_iter().for_each(|w| *defined.entry(w).or_default() += 1);
        }
        called.retain(|w, n| defined.get(w).is_none_or(|d| d * 2 < *n));
    }
    if called.is_empty() {
        return;
    }
    for side in [a, b] {
        for i in 0..side.markers.len() {
            let theirs = |s: &Side| first_words(s.text(i)).any(|w| called.contains_key(&w.to_lowercase()));
            if side.markers[i].kind == Kind::Name && side.aside[i].is_none() && theirs(side) {
                side.aside[i] = Some(Reason::Library);
            }
        }
    }
}

/// One project in one comparison.
struct Side<'a> {
    sample: &'a Sample<'a>,
    /// For each marker, why it does not count.
    aside: Vec<Option<Reason>>,
    /// For each marker, is it only found inside strings, in both projects if both have it?
    quoted: Vec<bool>,
}

impl<'a> std::ops::Deref for Side<'a> {
    type Target = Sample<'a>;
    fn deref(&self) -> &Sample<'a> {
        self.sample
    }
}

impl<'a> Side<'a> {
    fn new(sample: &'a Sample<'a>, judge: &Judge) -> Self {
        let aside = sample.markers.iter().map(|m| judge.reason(m).or(m.called.then_some(Reason::Library))).collect();
        Side { sample, aside, quoted: sample.markers.iter().map(|m| m.quoted).collect() }
    }

    /// Can this marker be shared in a way that counts?
    fn counts(&self, i: usize) -> bool {
        self.aside[i].is_none() && !(self.markers[i].kind == Kind::Name && self.quoted[i])
    }

    /// The markers that count, of one kind.
    fn of_kind(&self, kind: Kind) -> impl Iterator<Item = usize> {
        (0..self.markers.len()).filter(move |&i| self.markers[i].kind == kind && self.counts(i))
    }
}

/// Decides which markers do not count.
struct Judge<'a> {
    original: &'a Project,
    specs: &'a [Project],
    /// Names in a specification.
    specified: HashSet<u64>,
    control_marks: HashSet<u64>,
}

impl<'a> Judge<'a> {
    fn new(original: &Sample<'a>, rewrite: &Sample<'a>, rules: &Rules<'a>) -> Self {
        let mut specified = HashSet::new();
        if !rules.specs.is_empty() {
            let names: HashSet<u64> = original.markers.iter().chain(&rewrite.markers).map(|m| m.alias).collect();
            specified.extend(rules.specs.iter().flat_map(|s| s.spells(&names)));
        }
        let control_marks = rules.controls.iter().flat_map(|p| &p.files).flat_map(|f| &f.reading.marks).map(|m| m.hash).collect();
        Judge { original: original.project, specs: rules.specs, specified, control_marks }
    }

    fn reason(&self, m: &Marker) -> Option<Reason> {
        if m.bits < least_bits(m.kind) {
            Some(Reason::Common)
        } else if self.original.public_names.contains(&m.alias) {
            Some(Reason::Documented)
        } else if self.specified.contains(&m.alias) {
            Some(Reason::Specified)
        } else if self.control_marks.contains(&m.hash) {
            Some(Reason::Control)
        } else {
            None
        }
    }

    /// Sets phrases aside that a document contains word for word.
    fn check_phrases(&self, shared: &mut [Shared]) {
        let wanted: HashSet<u64> =
            shared.iter().filter(|s| s.aside.is_none() && matches!(s.kind, Kind::Text | Kind::Comment)).map(|s| s.hash).collect();
        if wanted.is_empty() {
            return;
        }
        let documented = self.original.mentions(&wanted);
        let specified: HashSet<u64> = self.specs.iter().flat_map(|s| s.mentions(&wanted)).collect();
        for s in shared.iter_mut().filter(|s| s.aside.is_none()) {
            if documented.contains(&s.hash) {
                s.aside = Some(Reason::Documented);
            } else if specified.contains(&s.hash) {
                s.aside = Some(Reason::Specified);
            }
        }
    }
}

impl Finding {
    /// Counts what is shared, on the side that has less to share.
    fn new(locus: Locus) -> Self {
        Finding { locus, all: Count::default(), trimmed: Count::default() }
    }

    fn add(&mut self, shared: bool, borrowed: bool) {
        for count in [Some(&mut self.all), (!borrowed).then_some(&mut self.trimmed)].into_iter().flatten() {
            count.of += 1;
            count.shared += u32::from(shared);
        }
    }
}

/// Files that both projects have prove something about these files, and little about the rest. This finds
/// the files to leave out on each side.
fn borrowed(sides: [&Side; 2], pairs: &[Pair]) -> [BTreeSet<u32>; 2] {
    // Nearly the same, so somebody copied it, often from a library that both use.
    let is_copy = |p: &Pair| {
        let [x, y] = [0, 1].map(|i| sides[i].project.files[p.files[i] as usize].lang.name);
        x == y && p.count.shared * 5 >= p.count.of * 4
    };
    // The files of some pairs, and how much of the project they are.
    let part = |i: usize, wanted: &dyn Fn(&Pair) -> bool| {
        let lines = &sides[i].lines;
        let files: BTreeSet<u32> = pairs.iter().filter(|p| p.is_strong() && wanted(p)).map(|p| p.files[i]).collect();
        let sum: u32 = files.iter().map(|f| lines[*f as usize]).sum();
        (files, f64::from(sum) / f64::from(lines.iter().sum::<u32>().max(1)))
    };
    // If both projects consist of copies for the most part, the copies are what they are about.
    let same = [0, 1].iter().all(|i| part(*i, &is_copy).1 >= 0.5);
    [0, 1].map(|i| match part(i, &|_| true) {
        (strong, share) if strong.len() == 1 && share <= 1.0 / 7.0 => strong,
        _ if same => BTreeSet::new(),
        _ => part(i, &is_copy).0,
    })
}

pub fn compare<'a>(original: &'a Sample<'a>, rewrite: &'a Sample<'a>, rules: &Rules<'a>) -> Comparison {
    let judge = Judge::new(original, rewrite, rules);
    let (mut a, mut b) = (Side::new(original, &judge), Side::new(rewrite, &judge));
    let joined = join(&a, &b);
    // What is an enum in one language is often a string in another. One of them is enough.
    for &(i, j) in &joined {
        let quoted = a.quoted[i] && b.quoted[j];
        a.quoted[i] = quoted;
        b.quoted[j] = quoted;
        // What the rewrite only calls, it didn't write. What only the original calls, the rewrite had to write.
        if b.sample.markers[j].called {
            a.aside[i] = a.aside[i].or(b.aside[j]);
        } else {
            a.aside[i] = a.aside[i].filter(|r| *r != Reason::Library);
        }
    }
    settle_libraries(&mut a, &mut b, &joined);
    settle_series(&mut a, &mut b, &joined);
    let mut shared: Vec<Shared> = joined
        .iter()
        .map(|&(i, j)| {
            let (m, n) = (&a.markers[i], &b.markers[j]);
            let data = m.kind == Kind::Name && a.quoted[i];
            let aside = a.aside[i].or(data.then_some(Reason::Data));
            Shared { kind: m.kind, hash: m.hash, bits: m.bits, at: [a.place(&a.entries(m)[0]), b.place(&b.entries(n)[0])], aside }
        })
        .collect();
    judge.check_phrases(&mut shared);
    for (&(i, j), s) in joined.iter().zip(&shared) {
        if matches!(s.aside, Some(Reason::Documented | Reason::Specified)) {
            (a.aside[i], b.aside[j]) = (s.aside, s.aside);
        }
    }

    let pairs = pairs(&a, &b, &joined, &shared);
    let borrowed = borrowed([&a, &b], &pairs);
    let mut findings = Vec::new();
    let mut bands = Vec::new();
    for (locus, kind) in [
        (Locus::Names, Kind::Name),
        (Locus::Functions, Kind::Title),
        (Locus::Messages, Kind::Text),
        (Locus::Comments, Kind::Comment),
        (Locus::Flow, Kind::Shape),
    ] {
        let less = usize::from(b.of_kind(kind).count() < a.of_kind(kind).count());
        let side = [&a, &b][less];
        let mut is_shared = vec![false; side.markers.len()];
        for (pair, s) in joined.iter().zip(&shared) {
            is_shared[[pair.0, pair.1][less]] = s.aside.is_none();
        }
        let mut finding = Finding::new(locus);
        for i in side.of_kind(kind) {
            let places = side.entries(&side.markers[i]);
            finding.add(is_shared[i], places.iter().all(|e| borrowed[less].contains(&side.units[e.unit as usize].0)));
        }
        bands.push((locus, draw([&a, &b], kind, finding.all, &joined, &shared)));
        findings.push(finding);
    }

    let (twins, sizes) = twins(&a, &b, &joined, &shared);
    let less = usize::from(sizes[1].len() < sizes[0].len());
    let (side, big) = ([&a, &b][less], &sizes[less]);
    let paired: HashSet<u32> = twins.iter().map(|t| t.units[less]).collect();
    let mut finding = Finding::new(Locus::Twins);
    for u in big {
        finding.add(paired.contains(u), borrowed[less].contains(&side.units[*u as usize].0));
    }
    findings.push(finding);
    let twins: Vec<Twin> = twins.into_iter().map(|t| t.twin).collect();
    findings.push(Finding {
        locus: Locus::Order,
        all: order(&twins, |_| true),
        trimmed: order(&twins, |t| !borrowed[less].contains(&t.at[less].file)),
    });

    choose_places(&mut shared, &joined, &a, &b, &twins);
    shared.sort_by(|x, y| {
        let key = |s: &Shared| (s.aside, s.kind, s.at[0].file, s.at[0].start, s.hash);
        (x.aside.is_some(), -x.bits).partial_cmp(&(y.aside.is_some(), -y.bits)).unwrap_or(Ordering::Equal).then(key(x).cmp(&key(y)))
    });
    Comparison { findings, shared, twins, pairs, bands }
}

/// Markers that both sides have, as indexes into their lists.
fn join(a: &Side, b: &Side) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while let (Some(m), Some(n)) = (a.markers.get(i), b.markers.get(j)) {
        match m.hash.cmp(&n.hash) {
            Ordering::Less => i += 1,
            Ordering::Greater => j += 1,
            Ordering::Equal => {
                out.push((i, j));
                i += 1;
                j += 1;
            }
        }
    }
    out
}

struct Match {
    units: [u32; 2],
    twin: Twin,
}

/// Pairs functions by the rare markers they share. Common ones help to find the right function, but the
/// functions of a library or template that many projects contain have nothing else. Also returns the
/// functions on each side that hold enough markers to have a twin.
fn twins(a: &Side, b: &Side, joined: &[(usize, usize)], shared: &[Shared]) -> (Vec<Match>, [Vec<u32>; 2]) {
    // How much a marker says about which functions belong together: rare elsewhere, and rare here.
    let weight = |m: &Marker, aside: Option<Reason>, occurrences: u32| {
        if !matches!(aside, None | Some(Reason::Common | Reason::Series)) {
            return 0.0;
        }
        let bits = m.bits.min(11.0 - 1.5 * (occurrences as f32).log2()).max(0.0);
        let bits = match m.kind {
            Kind::Shape => bits / 4.0,
            Kind::Comment => bits / 3.0,
            _ => bits,
        };
        // Whole parts add up to the same sum in any sequence, on any computer.
        (bits * 256.0).round() / 256.0
    };
    let occurrences = |m: &Marker| m.last - m.first;
    let mut weights: [Vec<f32>; 2] = [a, b].map(|s| s.markers.iter().zip(&s.aside).map(|(m, x)| weight(m, *x, occurrences(m))).collect());
    let mut partner = vec![None; a.markers.len()];
    for (&(i, j), s) in joined.iter().zip(shared) {
        let (m, n) = (&a.markers[i], &b.markers[j]);
        let w = weight(m, s.aside, occurrences(m).max(occurrences(n)));
        weights[0][i] = w;
        weights[1][j] = w;
        if w > 0.0 && occurrences(m) as usize <= CROWD && occurrences(n) as usize <= CROWD {
            partner[i] = Some((j, s.aside.is_none()));
        }
    }
    let totals = |s: &Side, w: &[f32]| {
        let mut totals = vec![0f32; s.units.len()];
        for (m, w) in s.markers.iter().zip(w) {
            for e in s.entries(m) {
                totals[e.unit as usize] += w;
            }
        }
        totals
    };
    let total = [totals(a, &weights[0]), totals(b, &weights[1])];
    let mut held: Vec<Vec<u32>> = vec![Vec::new(); a.units.len()];
    for (i, m) in a.markers.iter().enumerate().filter(|(i, _)| partner[*i].is_some()) {
        for e in a.entries(m) {
            held[e.unit as usize].push(i as u32);
        }
    }

    let mut found: Vec<Match> = Vec::new();
    // What a function of the other project shares with this one, and whether any of it is rare.
    let mut score = vec![(0f32, false); b.units.len()];
    let mut touched: Vec<u32> = Vec::new();
    for (u, held) in held.iter().enumerate().filter(|(u, _)| a.units[*u].1 != TOP) {
        for &i in held {
            let Some((j, counts)) = partner[i as usize] else { continue };
            for e in b.entries(&b.markers[j]) {
                if b.units[e.unit as usize].1 != TOP {
                    let (bits, rare) = &mut score[e.unit as usize];
                    if *bits == 0.0 {
                        touched.push(e.unit);
                    }
                    *bits += weights[0][i as usize];
                    *rare |= counts;
                }
            }
        }
        let enough = |v: &u32| Some((score[*v as usize].0, *v)).filter(|(bits, v)| *bits >= TWIN_BITS && score[*v as usize].1);
        let mut best: Vec<(f32, u32)> = touched.iter().filter_map(enough).collect();
        best.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
        for (bits, v) in best.into_iter().take(CANDIDATES) {
            let likeness = bits / (total[0][u] * total[1][v as usize]).sqrt().max(1.0);
            if likeness >= TWIN_LIKENESS {
                let twin = Twin { at: [a.unit_place(u as u32), b.unit_place(v)], bits, likeness };
                found.push(Match { units: [u as u32, v], twin });
            }
        }
        for v in touched.drain(..) {
            score[v as usize] = (0.0, false);
        }
    }
    // The best pairs choose first.
    let rank = |m: &Match| m.twin.bits * m.twin.likeness;
    found.sort_by(|x, y| rank(y).total_cmp(&rank(x)).then(x.units.cmp(&y.units)));
    let mut taken = [vec![false; a.units.len()], vec![false; b.units.len()]];
    found.retain(|m| {
        let [u, v] = m.units.map(|u| u as usize);
        let free = !taken[0][u] && !taken[1][v];
        taken[0][u] |= free;
        taken[1][v] |= free;
        free
    });
    found.sort_by_key(|m| m.units);
    let able = |s: &Side, total: &[f32]| {
        (0..s.units.len() as u32).filter(|&u| s.units[u as usize].1 != TOP && total[u as usize] >= TWIN_BITS).collect()
    };
    (found, [able(a, &total[0]), able(b, &total[1])])
}

/// Counts how often the next twin in the original is also further on in the rewrite.
fn order(twins: &[Twin], keep: impl Fn(&Twin) -> bool) -> Count {
    let mut count = Count::default();
    for run in runs(twins) {
        for w in run.windows(2).filter(|w| keep(w[0])) {
            count.of += 1;
            count.shared += u32::from(w[0].at[1].func < w[1].at[1].func);
        }
    }
    count
}

/// Twins that share both files, in the order of the original.
pub fn runs(twins: &[Twin]) -> Vec<Vec<&Twin>> {
    let mut runs: BTreeMap<(u32, u32), Vec<&Twin>> = BTreeMap::new();
    for t in twins {
        runs.entry((t.at[0].file, t.at[1].file)).or_default().push(t);
    }
    runs.into_values().filter(|r| r.len() >= RUN).collect()
}

/// Chooses the bands for one kind of evidence: as many shared ones as the count says, and as many
/// others in each project as there is room for. Hashes are random, so taking the lowest is fair.
fn draw(sides: [&Side; 2], kind: Kind, count: Count, joined: &[(usize, usize)], shared: &[Shared]) -> Vec<Band> {
    let ours: Vec<&(usize, usize)> =
        joined.iter().zip(shared).filter(|(_, s)| s.kind == kind && s.aside.is_none()).map(|(j, _)| j).collect();
    let both = sample(count);
    let mut bands: Vec<Band> = ours.iter().take(both).map(|&&(i, j)| band(sides, [Some(i), Some(j)])).collect();
    for (n, side) in sides.iter().enumerate() {
        let known: HashSet<usize> = ours.iter().map(|p| if n == 0 { p.0 } else { p.1 }).collect();
        let own = side.of_kind(kind).filter(|i| !known.contains(i));
        bands.extend(own.take(BANDS - both).map(|i| band(sides, if n == 0 { [Some(i), None] } else { [None, Some(i)] })));
    }
    bands.sort_by_key(|b| b.hash);
    bands
}

fn band(sides: [&Side; 2], markers: [Option<usize>; 2]) -> Band {
    let mut band = Band { hash: 0, at: [None; 2] };
    for (n, side) in sides.iter().enumerate() {
        if let Some(i) = markers[n] {
            let m = &side.markers[i];
            band.hash = m.hash;
            band.at[n] = Some(side.place(&side.entries(m)[0]));
        }
    }
    band
}

/// A marker can occur in many places. Shows it where the functions correspond, if possible.
fn choose_places(shared: &mut [Shared], joined: &[(usize, usize)], a: &Side, b: &Side, twins: &[Twin]) {
    let place = |p: &Place| (p.file, p.func);
    let twin_of: BTreeMap<(u32, u32), (u32, u32)> = twins.iter().map(|t| (place(&t.at[0]), place(&t.at[1]))).collect();
    let files: HashSet<(u32, u32)> = twins.iter().map(|t| (t.at[0].file, t.at[1].file)).collect();
    for (s, &(i, j)) in shared.iter_mut().zip(joined).filter(|(s, _)| s.aside.is_none()) {
        let here = |s: &Side, m: &Marker| s.entries(m).iter().take(CANDIDATES).map(|e| s.place(e)).collect::<Vec<_>>();
        let (left, right) = (here(a, &a.markers[i]), here(b, &b.markers[j]));
        let mut best = 0;
        for x in &left {
            for y in &right {
                let rank = if twin_of.get(&place(x)) == Some(&place(y)) { 2 } else { i32::from(files.contains(&(x.file, y.file))) };
                if rank > best {
                    best = rank;
                    s.at = [*x, *y];
                }
            }
        }
    }
}

/// For each file of the rewrite, the file of the original that it shares most with.
fn pairs(a: &Side, b: &Side, joined: &[(usize, usize)], shared: &[Shared]) -> Vec<Pair> {
    let sizes = |s: &Side| {
        let mut n = vec![0u32; s.project.files.len()];
        for i in (0..s.markers.len()).filter(|&i| s.counts(i)) {
            s.files(&s.markers[i]).iter().for_each(|f| n[*f as usize] += 1);
        }
        n
    };
    let (in_a, in_b) = (sizes(a), sizes(b));
    let mut found: BTreeMap<(u32, u32), ([u32; 7], f32)> = BTreeMap::new();
    for (&(i, j), s) in joined.iter().zip(shared).filter(|(_, s)| s.aside.is_none()) {
        let (left, right) = (a.files(&a.markers[i]), b.files(&b.markers[j]));
        if left.len() * right.len() > PAIR as usize {
            continue;
        }
        for x in &left {
            for y in &right {
                let sum = found.entry((*y, *x)).or_default();
                sum.0[s.kind as usize] += 1;
                sum.1 += s.bits;
            }
        }
    }
    let mut best: Vec<Pair> = Vec::new();
    for ((y, x), (kinds, bits)) in found {
        let shared = kinds.iter().sum();
        if shared < PAIR {
            continue;
        }
        let pair = Pair { files: [x, y], count: Count { shared, of: in_a[x as usize].min(in_b[y as usize]) }, kinds, bits };
        match best.last_mut() {
            Some(last) if last.files[1] == y => {
                if pair.bits > last.bits {
                    *last = pair;
                }
            }
            _ => best.push(pair),
        }
    }
    best.sort_by(|p, q| q.bits.total_cmp(&p.bits).then(p.files.cmp(&q.files)));
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::hash;

    fn project(name: &str, files: &[(&str, &str)]) -> Project {
        let mut p = Project::new(name);
        for (path, text) in files {
            p.add(path, text.as_bytes());
        }
        p.finish();
        p
    }

    /// Everything is rare, except for keywords and these names.
    fn table(common: &[&str]) -> Table {
        let keywords = ["return", "while", "static", "struct", "raise", "range", "package", "func", "false"];
        let counts: Vec<(u64, u32)> = common.iter().chain(&keywords).map(|n| (hash(Kind::Name, n), 900)).collect();
        Table::parse(&Table::encode(2000, &counts)).unwrap()
    }

    fn run(a: &Project, b: &Project) -> Comparison {
        run_with(a, b, &[], &Rules::default())
    }

    fn run_with(a: &Project, b: &Project, common: &[&str], rules: &Rules) -> Comparison {
        let table = table(common);
        compare(&Sample::new(a, &table), &Sample::new(b, &table), rules)
    }

    fn finding(c: &Comparison, locus: Locus) -> &Finding {
        c.findings.iter().find(|f| f.locus == locus).unwrap()
    }

    fn all(c: &Comparison, locus: Locus) -> (u32, u32) {
        let f = finding(c, locus);
        (f.all.shared, f.all.of)
    }

    fn trimmed(c: &Comparison, locus: Locus) -> (u32, u32) {
        let f = finding(c, locus);
        (f.trimmed.shared, f.trimmed.of)
    }

    /// The names of the shared markers of a kind, as the original spells them.
    fn shared<'a>(a: &'a Project, c: &Comparison, kind: Kind, aside: Option<Reason>) -> Vec<&'a str> {
        let mut out: Vec<&str> = c
            .shared
            .iter()
            .filter(|s| s.kind == kind && s.aside == aside)
            .map(|s| &a.files[s.at[0].file as usize].text[s.at[0].start as usize..s.at[0].end as usize])
            .collect();
        out.sort_unstable();
        out
    }

    const LIST_C: &str = r#"
/* Move the gap so that it starts right before the cursor. */
static int shift_gap(struct buf *pending_buffer, int cursor_slot) {
    int stale_bytes = pending_buffer->gap_end - cursor_slot;
    while (stale_bytes > 0) {
        if (pending_buffer->locked) return -1;
        stale_bytes -= 4;
    }
    return cursor_slot * 31;
}

static int flush_tail(struct buf *pending_buffer, int drain_limit) {
    for (int spill_index = 0; spill_index < drain_limit; spill_index++) {
        if (spill_index % 7 == 3) report("tail is longer than the drain limit allows");
        emit_block(pending_buffer, spill_index);
    }
    return 0;
}
"#;

    const LIST_PY: &str = r#"
# Move the gap so that it starts right before the cursor.
def shift_gap(pending_buffer, cursor_slot):
    stale_bytes = pending_buffer.gap_end - cursor_slot
    while stale_bytes > 0:
        if pending_buffer.locked:
            return -1
        stale_bytes -= 4
    return cursor_slot * 31


def flushTail(pendingBuffer, drainLimit):
    for spillIndex in range(drainLimit):
        if spillIndex % 7 == 3:
            raise Overflow("tail is longer than the drain limit allows")
        emitBlock(pendingBuffer, spillIndex)
    return 0
"#;

    #[test]
    fn a_port_in_another_language_shares_most_of_everything() {
        let (a, b) = (project("a", &[("buf.c", LIST_C)]), project("b", &[("buf.py", LIST_PY)]));
        let c = run(&a, &b);
        let (k, n) = all(&c, Locus::Names);
        assert!(k * 10 >= n * 8, "{k} of {n}");
        assert_eq!(all(&c, Locus::Functions), (2, 2));
        assert_eq!(all(&c, Locus::Messages), (1, 1));
        let (k, n) = all(&c, Locus::Comments);
        assert!(k == n && n > 0, "{k} of {n}");
        let (k, n) = all(&c, Locus::Flow);
        assert!(k * 2 >= n && n > 3, "{k} of {n}");
        assert_eq!(all(&c, Locus::Twins), (2, 2));
        // Two functions have no order to speak of.
        assert_eq!(all(&c, Locus::Order), (0, 0));
        assert!(shared(&a, &c, Kind::Name, None).contains(&"stale_bytes"));
        let lines: Vec<_> = c.twins.iter().map(|t| (t.at[0].line, t.at[1].line)).collect();
        assert_eq!(lines, [(3, 3), (12, 12)]);
        assert!(c.twins.iter().all(|t| t.likeness > 0.5 && t.likeness <= 1.001), "{:?}", c.twins);
        assert_eq!(c.pairs.len(), 1);
    }

    #[test]
    fn a_numbered_series_is_one_name() {
        let c = |name: &str| {
            (0..8).map(|i| format!("static int {name}{i}(int depth_{i}_probe) {{ return depth_{i}_probe; }}\n")).collect::<String>()
        };
        let go =
            |name: &str| (0..8).map(|i| format!("func {name}{i}(depth{i}Probe int) int {{ return depth{i}Probe }}\n")).collect::<String>();
        let a = project("a", &[("arity.c", &(c("ARITY_SLOT") + "int spilled_ledger;\n"))]);
        let b = project("b", &[("arity.go", &format!("package arity\n{}var otherLedger int\n", go("ARITY_SLOT")))]);
        let compared = run(&a, &b);
        // The series, the arguments and one other name.
        assert_eq!(all(&compared, Locus::Names), (2, 3));
        assert_eq!(all(&compared, Locus::Functions), (1, 1));
        assert_eq!(shared(&a, &compared, Kind::Name, None).len(), 2);
        assert_eq!(shared(&a, &compared, Kind::Name, Some(Reason::Series)).len(), 14);

        // If the documentation mentions one of them, it has said it all.
        let told = project(
            "a",
            &[("arity.c", &(c("ARITY_SLOT") + "int spilled_ledger;\n")), ("README.md", "Use `ARITY_SLOT2` for two arguments.")],
        );
        let compared = run(&told, &b);
        assert_eq!(all(&compared, Locus::Names), (1, 2));
        assert_eq!(all(&compared, Locus::Functions), (0, 0));
        assert_eq!(shared(&told, &compared, Kind::Name, Some(Reason::Documented)).len(), 8);
    }

    #[test]
    fn names_of_a_library_that_both_call_do_not_count() {
        let a = project(
            "a",
            &[(
                "view.c",
                "int open_sesame(int w) {\n  vexSetCursorCallback(w);\n  return vexSwapSurfaces(w) + probe_ledger(w) + drain_kettle(w);\n}\n",
            )],
        );
        let b = project(
            "b",
            &[(
                "app.js",
                "function launchPad(w) {\n  vexSetCursorCallback(w);\n  return vexSwapSurfaces(w) * probeLedger(w);\n}\nfunction probeLedger(x) { return x; }\n",
            )],
        );
        let c = run(&a, &b);
        assert_eq!(shared(&a, &c, Kind::Name, Some(Reason::Library)), ["vexSetCursorCallback", "vexSwapSurfaces"]);
        // The rewrite had to write this one itself.
        assert_eq!(shared(&a, &c, Kind::Name, None), ["probe_ledger"]);
        // Names that only one of them calls and nobody defines are left out as well.
        assert_eq!(all(&c, Locus::Names), (1, 2));
    }

    /// A plugin or an app calls what the original defines. A port defines it again.
    #[test]
    fn who_uses_the_original_is_no_port() {
        let a = project("a", &[("buf.c", LIST_C)]);
        let user = "import buf\n\ndef nightly_job(queue_of_jobs):\n    for job_slot in queue_of_jobs:\n        shift_gap(job_slot, 3)\n        flush_tail(job_slot, 90)\n";
        let c = run(&a, &project("b", &[("job.py", user)]));
        assert_eq!(all(&c, Locus::Names).0, 0);
        assert_eq!(shared(&a, &c, Kind::Name, Some(Reason::Library)), ["flush_tail", "shift_gap"]);
        // The other way round, whoever wrote the rewrite had to write these functions.
        let caller = project("a", &[("job.py", user)]);
        assert_eq!(all(&run(&caller, &a), Locus::Names).0, 2);
    }

    #[test]
    fn a_library_marks_its_constants_and_types_too() {
        let calls = "vexlInitCanvas(w); vexlSwapSurfaces(w); vexlPollKettles(w);";
        let uses = "if (w == VEXL_KEY_ESCAPE || VEXLwindow == vexl3) gl = vexled_ledger;";
        let a = project("a", &[("view.c", &format!("int open_sesame(int w) {{ {calls} {uses} return 0; }}"))]);
        let b = project("b", &[("app.cpp", &format!("void Launch::pad(int w) {{ {calls} {uses} }}"))]);
        let c = run(&a, &b);
        assert_eq!(shared(&a, &c, Kind::Name, None), ["vexled_ledger"]);
        assert_eq!(shared(&a, &c, Kind::Name, Some(Reason::Library)).len(), 6);

        // One helper with such a name changes nothing. Whoever defines more is the library.
        let helper = project("a", &[("view.c", &format!("int vexl_drain(int w) {{ {calls} {uses} return 0; }}"))]);
        assert_eq!(shared(&helper, &run(&helper, &b), Kind::Name, None), ["vexled_ledger"]);
        let own = format!("int vexl_drain(int w) {{ {calls} {uses} return 0; }}\nint vexl_refill(int w) {{ return w; }}\n");
        let own = project("a", &[("view.c", &own)]);
        assert!(shared(&own, &run(&own, &b), Kind::Name, None).contains(&"VEXL_KEY_ESCAPE"));
        // Two calls are a coincidence.
        let two = "vexlInitCanvas(w); vexlSwapSurfaces(w);";
        let a = project("a", &[("view.c", &format!("int open_sesame(int w) {{ {two} {uses} return 0; }}"))]);
        assert!(shared(&a, &run(&a, &b), Kind::Name, None).contains(&"VEXL_KEY_ESCAPE"));
    }

    #[test]
    fn finds_the_first_word_of_a_name() {
        let first = |name: &str| first_words(name).map(|w| w.to_lowercase()).collect::<Vec<_>>();
        assert_eq!(first("glfwInit"), ["glfw"]);
        assert_eq!(first("GLFW_PRESS"), ["glfw"]);
        assert_eq!(first("GLFWwindow"), ["glfw", "glf"]);
        assert_eq!(first("XMLParser"), ["xmlp", "xml"]);
        assert_eq!(first("GLinit"), ["gl"]);
        assert_eq!(first("glfw3"), ["glfw"]);
        assert_eq!(first("PyObject"), ["py"]);
        assert_eq!(first("_private"), Vec::<String>::new());
        assert_eq!(first("élan"), Vec::<String>::new());
    }

    #[test]
    fn unrelated_projects_share_nothing() {
        let a = project("a", &[("buf.c", LIST_C)]);
        let b = project(
            "b",
            &[(
                "m.go",
                "package m\nfunc BakeBread(ovenTemp int) int {\n\tif ovenTemp > 230 { return burntCrust }\n\treturn ovenTemp + 5\n}\n",
            )],
        );
        let c = run(&a, &b);
        for f in &c.findings {
            assert_eq!(f.all.shared, 0, "{f:?}");
        }
        assert!(c.twins.is_empty() && c.pairs.is_empty());
        assert!(c.shared.iter().all(|s| s.aside == Some(Reason::Common)));
    }

    #[test]
    fn what_popular_projects_use_does_not_count() {
        let (a, b) = (project("a", &[("buf.c", LIST_C)]), project("b", &[("buf.py", LIST_PY)]));
        let before = all(&run(&a, &b), Locus::Names);
        let c = run_with(&a, &b, &["stale_bytes", "cursor_slot"], &Rules::default());
        assert_eq!(all(&c, Locus::Names), (before.0 - 2, before.1 - 2));
        assert_eq!(shared(&a, &c, Kind::Name, Some(Reason::Common)), ["cursor_slot", "return", "stale_bytes", "while"]);
    }

    #[test]
    fn what_the_documentation_of_the_original_says_does_not_count() {
        let readme = "Call `shift_gap(pending_buffer)`. An error says: tail is longer than the drain limit allows.";
        let a = project("a", &[("buf.c", LIST_C), ("README.md", readme)]);
        let b = project("b", &[("buf.py", LIST_PY)]);
        let c = run(&a, &b);
        assert_eq!(all(&c, Locus::Functions), (1, 1));
        // It does not speak against a common origin either.
        assert_eq!(all(&c, Locus::Messages), (0, 0));
        assert_eq!(shared(&a, &c, Kind::Title, Some(Reason::Documented)).len(), 1);
        assert_eq!(shared(&a, &c, Kind::Text, Some(Reason::Documented)).len(), 1);
        assert!(shared(&a, &c, Kind::Name, Some(Reason::Documented)).contains(&"pending_buffer"));
        // The documentation of the rewrite excuses nothing.
        let a = project("a", &[("buf.c", LIST_C)]);
        let b = project("b", &[("buf.py", LIST_PY), ("README.md", readme)]);
        assert_eq!(all(&run(&a, &b), Locus::Functions), (2, 2));
    }

    #[test]
    fn a_specification_and_a_control_excuse_what_they_contain() {
        let (a, b) = (project("a", &[("buf.c", LIST_C)]), project("b", &[("buf.py", LIST_PY)]));
        let before = all(&run(&a, &b), Locus::Names);
        let spec = [project("spec", &[("rfc.txt", "The stale bytes are called stale_bytes, the slot cursorSlot.")])];
        let control = [project("other", &[("x.go", "package x\nfunc f(drainLimit int, spillIndex int) {}\n")])];
        let c = run_with(&a, &b, &[], &Rules { controls: &control, specs: &spec });
        assert_eq!(all(&c, Locus::Names), (before.0 - 4, before.1 - 4));
        assert_eq!(shared(&a, &c, Kind::Name, Some(Reason::Specified)), ["cursor_slot", "stale_bytes"]);
        assert_eq!(shared(&a, &c, Kind::Name, Some(Reason::Control)), ["drain_limit", "spill_index"]);

        let wording = [project("spec", &[("rfc.txt", "It must say that the tail is longer than the drain limit allows, and stop.")])];
        let c = run_with(&a, &b, &[], &Rules { controls: &[], specs: &wording });
        assert_eq!(all(&c, Locus::Messages), (0, 0));
        assert_eq!(shared(&a, &c, Kind::Text, Some(Reason::Specified)).len(), 1);
    }

    #[test]
    fn a_specification_can_write_names_in_words() {
        let (a, b) = (project("a", &[("buf.c", LIST_C)]), project("b", &[("buf.py", LIST_PY)]));
        let text = "To drain the limit, move the spill-index to the Cursor\nslot.";
        let spec = [project("spec", &[("rfc.txt", text)])];
        let c = run_with(&a, &b, &[], &Rules { controls: &[], specs: &spec });
        assert_eq!(shared(&a, &c, Kind::Name, Some(Reason::Specified)), ["cursor_slot", "drain_limit", "spill_index"]);
        // Not in the documentation of the original, where words that happen to follow each other are no name.
        let a = project("a", &[("buf.c", LIST_C), ("README.md", text)]);
        assert_eq!(shared(&a, &run(&a, &b), Kind::Name, Some(Reason::Documented)), [""; 0]);
    }

    /// Twelve files that have nothing to do with each other.
    fn own_files(tag: &str) -> Vec<(String, String)> {
        let word = |i: usize, k: usize| {
            let (x, y) = (["amber", "birch", "cedar", "delta"][k % 4], ["fox", "gnu", "hen", "ibis", "jay", "kite"][(i + k) % 6]);
            format!("{tag}{x}{y}")
        };
        let odd = usize::from(tag.as_bytes()[0]);
        let line = |i: usize, k: usize| {
            let sign = ["+", "-", "*", "/", "%", "<<", "&", "|"][(i * i * 5 + k * k * 3 + i * k * odd + odd) % 8];
            let end = letters(k * 12 + i);
            format!("  {}_{end} = {}_{end} {sign} {i};\n", word(i, k), word(i + 1, k))
        };
        (0..12)
            .map(|i| {
                let body: String = (0..8).map(|k| line(i, k)).collect();
                (format!("src/{tag}{i}.c"), format!("int {tag}_task_{i}(int x) {{\n{body}  return x;\n}}\n"))
            })
            .collect()
    }

    #[test]
    fn one_borrowed_file_does_not_decide() {
        let build = |tag: &str| {
            let mut files = own_files(tag);
            files.push(("src/gap.c".into(), LIST_C.into()));
            let list: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
            project(tag, &list)
        };
        let c = run(&build("one"), &build("two"));
        for locus in [Locus::Names, Locus::Functions, Locus::Messages, Locus::Comments, Locus::Twins] {
            assert!(all(&c, locus).0 > 0, "{locus:?}");
            assert_eq!(trimmed(&c, locus).0, 0, "{locus:?} {:?}", finding(&c, locus));
        }
        // Lines of arithmetic look alike anywhere, so a few shapes are left.
        assert!(trimmed(&c, Locus::Flow).0 < all(&c, Locus::Flow).0);
        assert!(trimmed(&c, Locus::Names).1 > 50);
        // It is still reported.
        assert!(c.pairs[0].count.shared > 10 && c.pairs[0].count.shared == c.pairs[0].count.of, "{:?}", c.pairs);
    }

    /// Many projects hold a copy of the same library in one or two large files.
    #[test]
    fn copies_of_the_same_files_do_not_decide() {
        const RING: &str = include_str!("../tests/fixtures/original/ring.c");
        // Some names are in both copies. They are left out too.
        let gap =
            format!("{LIST_C}\nint gap_of(struct ring *left_side) {{\n  return splice_bridge(left_side, left_side->next_vertex);\n}}\n");
        let build = |tag: &str, own: usize| {
            let mut files: Vec<(String, String)> = own_files(tag).into_iter().take(own).collect();
            files.extend([("lib/gap.c".into(), gap.clone()), ("lib/ring.c".into(), RING.into())]);
            let list: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
            project(tag, &list)
        };
        for own in [12, 8] {
            let c = run(&build("one", 12), &build("two", own));
            for locus in [Locus::Names, Locus::Functions, Locus::Messages, Locus::Comments, Locus::Twins] {
                assert!(all(&c, locus).0 > 0, "{locus:?}");
                assert_eq!(trimmed(&c, locus).0, 0, "{own} {locus:?} {:?}", finding(&c, locus));
            }
        }
        // If the copies are most of both projects, they are what the projects are about.
        let c = run(&build("one", 1), &build("two", 2));
        assert!(c.findings.iter().all(|f| f.all == f.trimmed), "{:?}", c.findings);
    }

    /// A file that was ported or changed is no copy.
    #[test]
    fn a_ported_file_is_no_copy() {
        let more_c = "int reef_sum(int kelp_row, int kelp_end) {\n  int reef_total = 0;\n  while (kelp_row < kelp_end) {\n    if (kelp_row % 7 == 3) reef_total += kelp_row * 5;\n    kelp_row += 1;\n  }\n  return reef_total;\n}\n";
        let more_py = "def reef_sum(kelp_row, kelp_end):\n    reef_total = 0\n    while kelp_row < kelp_end:\n        if kelp_row % 7 == 3:\n            reef_total += kelp_row * 5\n        kelp_row += 1\n    return reef_total\n";
        let build = |tag: &str, path: &str, text: &str| {
            let own = own_files(tag);
            project(tag, &own[..5].iter().map(|(p, t)| (p.as_str(), t.as_str())).chain([(path, text)]).collect::<Vec<_>>())
        };
        let (gap_c, gap_py) = (format!("{LIST_C}\n{more_c}"), format!("{LIST_PY}\n{more_py}"));
        // In the same language, half of each file is new.
        let with = |tag: &str| format!("{gap_c}\n{}{}", own_files(tag)[0].1, own_files(tag)[1].1);
        for (path, before, after) in [("src/gap.py", &gap_c, &gap_py), ("src/gap.c", &with("six"), &with("ten"))] {
            let c = run(&build("one", "src/gap.c", before), &build("two", path, after));
            assert!(c.pairs[0].is_strong(), "{:?}", c.pairs);
            assert!(c.findings.iter().all(|f| f.all == f.trimmed), "{path}: {:?}", c.findings);
        }
    }

    /// Several files of the original can go into one file of the rewrite. It is shown with the one that says most.
    #[test]
    fn a_file_is_shown_with_the_one_that_it_shares_most_with() {
        let line = |i: usize| format!("  sum += kelp_{0} * reef_{0} - {1};\n", letters(i), 40961 + i * 512);
        let code = |name: &str, lines: std::ops::Range<usize>| {
            format!("int {name}(int sum) {{\n{}  return sum;\n}}\n", lines.map(line).collect::<String>())
        };
        let (few, many, both) = (code("few", 0..5), code("many", 5..20), code("both", 0..20));
        let b = project("b", &[("x.c", both.as_str()), ("y.c", "int lone_heron(int marsh_reed) { return marsh_reed; }")]);
        for (names, at) in [(["a.c", "b.c"], 1), (["b.c", "a.c"], 0)] {
            let a = project("a", &[(names[0], few.as_str()), (names[1], many.as_str())]);
            let c = run(&a, &b);
            let shown: Vec<[&str; 2]> =
                c.pairs.iter().map(|p| [a.files[p.files[0] as usize].path.as_str(), b.files[p.files[1] as usize].path.as_str()]).collect();
            assert_eq!(shown, [[names[1], "x.c"]], "{at}");
        }
    }

    #[test]
    fn a_file_that_makes_up_much_of_the_project_is_not_borrowed() {
        let b = project("b", &[("buf.py", LIST_PY)]);
        let solo = project("a", &[("buf.c", LIST_C)]);
        let small = "int kelp_farm(int tide_table) {\n  tide_table += 2;\n  tide_table *= 3;\n  return tide_table;\n}\n";
        let three = project("a", &[("buf.c", LIST_C), ("kelp.c", small), ("reef.c", &small.replace("kelp", "reef"))]);
        for a in [solo, three] {
            let c = run(&a, &b);
            for f in &c.findings {
                assert_eq!(f.all, f.trimmed, "{f:?}");
            }
        }
    }

    #[test]
    fn tests_do_not_count() {
        let a = project("a", &[("test/buf.c", LIST_C), ("src/x.c", "int solo_flight(int runway_code) { return runway_code; }")]);
        let b = project("b", &[("buf.py", LIST_PY)]);
        assert_eq!(all(&run(&a, &b), Locus::Functions).0, 0);
    }

    #[test]
    fn words_that_are_only_data_on_both_sides_do_not_count() {
        let a = project("a", &[("k.py", "KEYWORDS = ['digitalWrite', 'analogRead', 'pinMode', 'shiftOut']\n")]);
        let b = project("b", &[("k.js", "const words = ['pinMode', 'digitalWrite', 'shiftOut', 'analogRead'];\n")]);
        let c = run(&a, &b);
        assert_eq!(all(&c, Locus::Names).0, 0);
        assert_eq!(shared(&a, &c, Kind::Name, Some(Reason::Data)).len(), 4);
        // An enum in one language is often a string in another. That counts.
        let c = run(&project("a", &[("k.c", "enum { DIGITAL_WRITE, ANALOG_READ, PIN_MODE, SHIFT_OUT };\n")]), &b);
        assert_eq!(all(&c, Locus::Names).0, 4);
    }

    /// Each platform rounds logarithms in its own way. That must not decide between equals.
    #[test]
    fn sums_are_exact() {
        let a = project("a", &[("one/buf.c", LIST_C), ("two/buf.c", LIST_C)]);
        let c = run(&a, &project("b", &[("buf.py", LIST_PY)]));
        assert!(c.twins.len() == 2 && c.twins.iter().all(|t| t.at[0].file == 0 && (t.bits * 256.0).fract() == 0.0), "{:?}", c.twins);
    }

    #[test]
    fn every_function_has_one_twin_at_most() {
        let twice = LIST_PY.replace("shift_gap", "shift_gap_again").replace("flushTail", "flushTailAgain");
        let a = project("a", &[("buf.c", LIST_C)]);
        let b = project("b", &[("a.py", &twice), ("b.py", LIST_PY)]);
        let c = run(&a, &b);
        assert_eq!(c.twins.len(), 2);
        // The one with the same name wins.
        assert!(c.twins.iter().all(|t| b.files[t.at[1].file as usize].path == "b.py"), "{:?}", c.twins);
    }

    #[test]
    fn order_tells_a_port_from_a_reshuffle() {
        let func = |i: usize| {
            let w = ["quartz", "russet", "saffron", "teal", "umber", "violet", "walnut", "xanthic"][i];
            format!("def {w}_step(x):\n    {w}_left = x.{w}_edge\n    {w}_right = {w}_left + {w}_offset\n    return {w}_right\n\n")
        };
        let text = |order: &[usize]| order.iter().map(|i| func(*i)).collect::<String>();
        let a = project("a", &[("m.py", &text(&[0, 1, 2, 3, 4, 5, 6, 7]))]);
        let same = project("b", &[("m.py", &text(&[0, 1, 2, 3, 4, 5, 6, 7]))]);
        let mixed = project("c", &[("m.py", &text(&[4, 0, 6, 2, 7, 1, 5, 3]))]);
        assert_eq!(all(&run(&a, &same), Locus::Order), (7, 7));
        let (k, n) = all(&run(&a, &mixed), Locus::Order);
        assert!(n == 7 && k <= 4, "{k} of {n}");
    }

    #[test]
    fn bands_are_a_fair_sample() {
        // Forty names of its own on each side, ten of them shared.
        let source = |tag: &str| {
            let own: String = (0..30).map(|i| format!("  int {tag}{}_{}_value = {i};\n", letters(i), letters(i * 7 + 3))).collect();
            let both: String = (0..10).map(|i| format!("  int common{}_{}_thing = {i};\n", letters(i), letters(i * 5 + 1))).collect();
            format!("void f() {{\n{own}{both}}}\n")
        };
        let (a, b) = (project("a", &[("a.c", &source("left"))]), project("b", &[("b.c", &source("right"))]));
        let c = run(&a, &b);
        let (_, bands) = c.bands.iter().find(|(l, _)| *l == Locus::Names).unwrap();
        let count = |f: fn(&Band) -> bool| bands.iter().filter(|b| f(b)).count();
        // The word "int" is the eleventh.
        assert_eq!(all(&c, Locus::Names), (11, 41));
        assert_eq!(count(|b| b.at[0].is_some() && b.at[1].is_some()), 3);
        assert_eq!(count(|b| b.at[0].is_some()), BANDS);
        assert_eq!(count(|b| b.at[1].is_some()), BANDS);
        assert!(bands.windows(2).all(|w| w[0].hash < w[1].hash));
        // One band stands for a twelfth. Less than 2% is closer to nothing, and only everything looks like everything.
        let shown = [1, 19, 20, 100, 130, 500, 999, 1000].map(|k| sample(Count { shared: k, of: 1000 }));
        assert_eq!(shown, [0, 0, 1, 1, 2, BANDS / 2, BANDS - 1, BANDS]);
        assert_eq!([0, 1, 3].map(|k| sample(Count { shared: k, of: 3 })), [0, 1, 3]);
    }

    fn letters(i: usize) -> String {
        [i / 26 % 26, i % 26].iter().map(|n| char::from(b'a' + *n as u8)).collect::<String>() + "x"
    }

    #[test]
    fn a_file_pair_needs_more_than_names() {
        let pair = |shared: u32, of: u32, kinds: [u32; 7]| Pair { files: [0, 0], count: Count { shared, of }, kinds, bits: 0.0 };
        // Two programs that list the same CSS properties, or draw the same table of reversed bits.
        assert!(!pair(106, 116, [106, 0, 0, 0, 0, 0, 0]).is_strong());
        assert!(!pair(102, 351, [0, 0, 0, 0, 102, 0, 0]).is_strong());
        assert!(!pair(26, 79, [0, 0, 0, 0, 0, 0, 26]).is_strong());
        // Real ones: wording, or control flow together with something else, or a lot of control flow.
        assert!(pair(21, 54, [3, 0, 0, 0, 0, 18, 0]).is_strong());
        assert!(pair(22, 51, [2, 2, 2, 0, 0, 0, 16]).is_strong());
        assert!(pair(64, 96, [4, 0, 0, 0, 0, 0, 60]).is_strong());
        // Too few, or a small part of both files.
        assert!(!pair(12, 14, [0, 0, 0, 0, 0, 12, 0]).is_strong());
        assert!(!pair(136, 818, [3, 0, 0, 1, 0, 1, 131]).is_strong());
    }

    #[test]
    fn the_result_does_not_depend_on_chance() {
        let mut files = own_files("one");
        files.push(("src/gap.c".into(), LIST_C.into()));
        let list: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
        let (a, b) = (project("a", &list), project("b", &[("buf.py", LIST_PY), ("x.c", LIST_C)]));
        let first = run(&a, &b);
        for _ in 0..5 {
            let again = run(&a, &b);
            assert_eq!(first.shared, again.shared);
            assert_eq!(first.twins, again.twins);
            assert_eq!(first.pairs, again.pairs);
            assert_eq!(first.findings, again.findings);
        }
    }

    #[test]
    fn a_marker_is_shown_where_the_functions_correspond() {
        // Both functions use `hop_budget`, and only the second one has a counterpart.
        let first = "int unrelated_warmup(int x) {\n  hop_budget = x;\n  return x;\n}\n";
        let second = "int settle_wave_front(int x) {\n  hop_budget -= dampen_ripple(x) + shore_line;\n  crest_floor = x;\n  return x;\n}\n";
        let a = project("a", &[("wave.c", &format!("{first}{second}"))]);
        let b = project("b", &[("wave.h", second)]);
        let c = run(&a, &b);
        let at =
            c.shared.iter().find(|s| s.hash == hash(Kind::Name, &crate::words::canonical("hop_budget").unwrap())).expect("hop_budget").at;
        assert_eq!([at[0].line, at[1].line], [6, 2], "{at:?}");
    }

    #[test]
    fn names_that_every_function_uses_pair_none_of_them() {
        let file = |call: &str| {
            let function = |c| format!("int {call}_{c}(int x) {{\n  return quorum_ledger[x] + shard_epoch - lease_drift;\n}}\n");
            ('a'..='t').map(function).collect::<String>()
        };
        let c = run(&project("a", &[("a.c", &file("tally_votes"))]), &project("b", &[("b.c", &file("count_hands"))]));
        assert!(c.twins.is_empty(), "{:?}", c.twins);
        // Two functions that use them and nothing else do correspond.
        let one = |call: &str| format!("int {call}(int x) {{\n  return quorum_ledger[x] + shard_epoch - lease_drift;\n}}\n");
        let c = run(&project("a", &[("a.c", &one("tally_votes"))]), &project("b", &[("b.c", &one("count_hands"))]));
        assert_eq!(c.twins.len(), 1);
    }

    #[test]
    fn what_one_function_shares_does_not_count_for_the_next() {
        let function = |call: &str, names: &str| format!("int {call}(int x) {{\n  return {names};\n}}\n");
        let other = project("b", &[("b.c", &function("lower_keel", "quorum_ledger + shard_epoch + lease_drift"))]);
        let twins = |first: &str, second: &str| {
            let code = function("raise_mast", first) + &function("furl_sail", second);
            run(&project("a", &[("a.c", &code)]), &other).twins.len()
        };
        assert_eq!(twins("quorum_ledger", "shard_epoch + lease_drift"), 0);
        assert_eq!(twins("x", "quorum_ledger + shard_epoch + lease_drift"), 1);
    }

    /// A comment of ten words is several markers, and they all say the same.
    #[test]
    fn a_short_comment_makes_no_twins() {
        let words = "herons wade through shallow marshes before dawn while kelp drifts slowly past rusty anchors under leaking \
                     wooden piers and nobody counts lanterns swinging above tarred ropes until fishermen return carrying crates";
        let twins = |n: usize| {
            let comment = words.split(' ').take(n).collect::<Vec<_>>().join(" ");
            let function = |name: &str| format!("int {name}(int x) {{\n  // {comment}\n  return x;\n}}\n");
            let (a, b) = (project("a", &[("a.c", &function("raise_mast"))]), project("b", &[("b.c", &function("lower_keel"))]));
            run(&a, &b).twins.len()
        };
        assert_eq!([twins(8), twins(12), twins(32)], [0, 0, 1]);
    }

    #[test]
    fn functions_that_hold_too_little_are_not_counted() {
        let code = format!("{LIST_C}\nint nil(void) {{\n  return 0;\n}}\n");
        let (a, b) = (project("a", &[("buf.c", &code)]), project("b", &[("buf.cc", &code)]));
        assert_eq!(all(&run(&a, &b), Locus::Twins), (2, 2));
    }

    #[test]
    fn what_is_in_many_files_says_nothing_about_two_of_them() {
        let names = "return tally_votes + quorum_ledger + shard_epoch + lease_drift + hop_budget + shore_line;";
        let files = |ending: &str, count: usize| -> Vec<(String, String)> {
            let one = |i: usize| (format!("{}.{ending}", letters(i)), format!("int {}_{ending}(int x) {{ {names} }}\n", letters(i + 40)));
            (0..count).map(one).collect()
        };
        let pairs = |count: usize| {
            let (a, b) = (files("c", count), files("h", count));
            let [a, b] = [&a, &b].map(|f| project("p", &f.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect::<Vec<_>>()));
            run(&a, &b).pairs.len()
        };
        assert_eq!([pairs(1), pairs(3)], [1, 0]);
    }

    /// The files of a popular library or template are in many projects, so its functions prove nothing about two of them.
    #[test]
    fn functions_need_something_rare_in_common() {
        let function = |last: &str| {
            format!("int a(int x) {{\n  return tally_votes(quorum_ledger, shard_epoch, lease_drift, hop_budget, shore_line{last});\n}}\n")
        };
        let known = project("known", &[("a.c", &function(""))]);
        let counts: Vec<(u64, u32)> = known.files[0].reading.marks.iter().map(|m| (m.hash, 16)).collect();
        let table = Table::parse(&Table::encode(1961, &counts)).unwrap();
        let twins = |a: &str, b: &str| {
            let (a, b) = (project("a", &[("a.c", &function(a))]), project("b", &[("b.c", &function(b))]));
            compare(&Sample::new(&a, &table), &Sample::new(&b, &table), &Rules::default()).twins.len()
        };
        assert_eq!(twins("", ""), 0);
        assert_eq!(twins(", crest_floor", ", ripple_gate"), 0);
        assert_eq!(twins(", crest_floor", ", crest_floor"), 1);
    }

    #[test]
    fn empty_projects() {
        let nothing = project("a", &[]);
        let something = project("b", &[("buf.py", LIST_PY)]);
        for (a, b) in [(&nothing, &something), (&something, &nothing), (&nothing, &nothing)] {
            let c = run(a, b);
            assert_eq!(c.findings.len(), 7);
            assert!(c.findings.iter().all(|f| f.all == Count::default()), "{:?}", c.findings);
        }
    }
}
