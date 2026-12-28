//! The report as text for a terminal.

use crate::calibration::{OTHERS, PORTS};
use crate::compare::{Count, Locus};
use crate::excerpt::{self, named, quoted};
use crate::report::{Exhibit, Item, LEFT_OUT, Match, Party, Report, Topic};
use crate::score::Verdict;
use std::fmt::Write;

#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub color: bool,
    pub width: usize,
    /// Show more items of each exhibit.
    pub full: bool,
}

pub fn render(r: &Report, style: Style) -> String {
    let mut p = Page { out: String::new(), style: Style { width: style.width.clamp(60, 160), ..style } };
    p.parties(r);
    p.gel(r);
    p.verdict(r);
    p.evidence(r);
    p.exhibits(r);
    p.files(r);
    p.sayings(r);
    p.defence(r);
    p.line(&[("  ", PLAIN), (crate::DISCLAIMER, DIM)]);
    p.out
}

const PLAIN: &str = "";
const BOLD: &str = "\u{1b}[1m";
const DIM: &str = "\u{1b}[2m";
/// What both projects have.
const SHARED: &str = "\u{1b}[1;94m";

struct Page {
    out: String,
    style: Style,
}

impl Page {
    /// Writes a line made of pieces, cut to the width and without spaces at the end.
    fn line(&mut self, pieces: &[(&str, &str)]) {
        let total: usize = pieces.iter().map(|p| p.0.trim_end().len()).sum();
        let mut room = self.style.width;
        let last = pieces.iter().rposition(|p| !p.0.trim_end().is_empty());
        for (i, (text, paint)) in pieces.iter().enumerate().take(last.map_or(0, |l| l + 1)) {
            let text = if Some(i) == last { text.trim_end() } else { text };
            let text = fit(text, room);
            room -= columns(&text);
            if self.style.color && !paint.is_empty() && !text.trim().is_empty() {
                let _ = write!(self.out, "{paint}{text}\u{1b}[0m");
            } else {
                self.out.push_str(&text);
            }
        }
        debug_assert!(total == 0 || last.is_some());
        self.out.push('\n');
    }

    fn gap(&mut self) {
        self.out.push('\n');
    }

    fn title(&mut self, text: &str) {
        self.gap();
        self.line(&[("  ", PLAIN), (text, BOLD)]);
    }

    /// Text that runs over several lines if it has to.
    fn paragraph(&mut self, indent: usize, text: &str, paint: &str) {
        for line in wrap(text, self.style.width - indent) {
            self.line(&[(&" ".repeat(indent), PLAIN), (&line, paint)]);
        }
    }

    fn parties(&mut self, r: &Report) {
        self.gap();
        self.line(&[("  Paternity test", BOLD)]);
        self.gap();
        let most = self.style.width / 2;
        let name = r.parties.iter().map(|p| columns(&p.name)).max().unwrap_or(0).min(most);
        for p in &r.parties {
            self.line(&[("  ", PLAIN), (&pad(&fit(&p.name, most), name + 3), BOLD), (&describe(p), DIM)]);
        }
    }

    /// One lane for each project, one column for each marker.
    fn gel(&mut self, r: &Report) {
        let names = r.names();
        let left = names.iter().map(|n| columns(n)).max().unwrap_or(0).min(16) + 4;
        // Up to three bands for each of the twelve that are drawn: shared, and one for each side.
        let lanes: Vec<_> = r.bands.iter().map(|(locus, bands)| (*locus, fold(bands.iter().map(|b| b.own).collect(), CELLS))).collect();
        if lanes.iter().all(|l| l.1.is_empty()) {
            return;
        }
        let wide = self.style.width >= left + lanes.len() * (CELLS + 2);
        let step = if wide { CELLS + 2 } else { (self.style.width - left) / lanes.len() };
        self.gap();
        let mut head = " ".repeat(left);
        for (locus, _) in &lanes {
            let label = if *locus == Locus::Functions { "Functions" } else { locus.label().trim_start_matches("Rare ") };
            head.push_str(&pad(&fit(&capital(label), step - 1), step));
        }
        self.line(&[(&head, DIM)]);
        for n in [0, 1] {
            let name = format!("  {}", pad(&fit(&names[n], left - 4), left - 2));
            let mut pieces: Vec<(String, &str)> = vec![(name, PLAIN)];
            for (_, bands) in &lanes {
                for own in bands.iter().take(step - 1) {
                    pieces.push(match (own[n], own[1 - n]) {
                        (true, true) => ("┃".into(), SHARED),
                        (true, false) => ("│".into(), DIM),
                        _ => (" ".into(), PLAIN),
                    });
                }
                pieces.push((" ".repeat(step.saturating_sub(bands.len().min(step - 1))), PLAIN));
            }
            let pieces: Vec<(&str, &str)> = pieces.iter().map(|(t, p)| (t.as_str(), *p)).collect();
            self.line(&pieces);
        }
        self.line(&[(&" ".repeat(left), PLAIN), ("┃", SHARED), (" both have it   │ only this one", DIM)]);
    }

    fn verdict(&mut self, r: &Report) {
        self.gap();
        let title = r.score.verdict.title();
        if r.score.verdict == Verdict::TooSmall {
            self.line(&[("  ", PLAIN), (title, BOLD)]);
        } else {
            self.line(&[("  ", PLAIN), (title, BOLD), (&format!("   score {} of 99", r.score.value), PLAIN)]);
        }
        self.paragraph(2, &r.headline(), PLAIN);
        if r.score.verdict == Verdict::TooSmall {
            return;
        }
        self.scale(r);
        let ([a, b], names) = (&r.parties, r.names());
        if r.matches.len() > 1 {
            let part = |x: f32| if x > 0.0 && x < 0.01 { "less than 1%".to_string() } else { format!("{:.0}%", x * 100.0) };
            let text = format!(
                "{} functions have a twin. They hold {} of the code of {} and {} of {}.",
                number(r.matches.len()),
                part(a.in_twins),
                names[0],
                part(b.in_twins),
                names[1]
            );
            self.gap();
            self.paragraph(2, &text, PLAIN);
        }
    }

    /// Where the score stands among the projects it was calibrated on.
    fn scale(&mut self, r: &Report) {
        let width = (self.style.width - 4).min(80);
        let at = |score: u8| (usize::from(score.clamp(1, 99)) - 1) * (width - 1) / 98;
        let ports: Vec<u8> = PORTS.iter().copied().filter(|s| *s >= 80).collect();
        let (least, most) = (ports.iter().min().copied().unwrap_or(99), OTHERS.iter().max().copied().unwrap_or(1));
        let bar: String = (0..width)
            .map(|x| {
                if x <= at(most) {
                    '░'
                } else if x >= at(least) {
                    '▓'
                } else {
                    '·'
                }
            })
            .collect();
        self.gap();
        self.line(&[("  ", PLAIN), (&bar, DIM)]);
        let mark = format!("{}▲ {}", " ".repeat(at(r.score.value).min(width - 5)), r.score.value);
        self.line(&[("  ", PLAIN), (&mark, SHARED)]);
        let text = format!(
            "░ {} independent projects that do the same job score 1 to {most}. ▓ {} of {} known ports score {least} or more.",
            OTHERS.len(),
            ports.len(),
            PORTS.len()
        );
        self.paragraph(2, &text, DIM);
    }

    fn evidence(&mut self, r: &Report) {
        let count = |c: Count| match c.of {
            0 => "none to compare".to_string(),
            _ => format!("{} of {}", number(c.shared as usize), number(c.of as usize)),
        };
        let longest = r.rows.iter().map(|row| columns(&count(row.count))).max().unwrap_or(0).max(12) + 2;
        let wide = self.style.width >= longest + 78;
        self.gap();
        let usual = if wide { "usual in ports   if independent   " } else { "" };
        self.line(&[(&format!("  {}{}{usual}odds", pad("What both have", 21), pad("shared", longest + 5)), BOLD)]);
        for row in &r.rows {
            let (c, some) = (row.count, row.count.of > 0);
            let range = |r: [f32; 2]| pad(&format!("{} to {}", percent(r[0]).trim_end_matches('%'), percent(r[1])), 17);
            let part = if some { percent(100.0 * c.shared as f32 / c.of as f32) } else { String::new() };
            let usual = if wide && some { format!("{}{}", range(row.ports), range(row.others)) } else { String::new() };
            let odds = if some { odds(row.index) } else { String::new() };
            let paint = if row.index > 0.3 { SHARED } else { PLAIN };
            let count = format!("{}{}", pad(&count(c), longest), pad(&part, 5));
            self.line(&[(&format!("  {}", pad(row.locus.label(), 21)), PLAIN), (&count, paint), (&usual, DIM), (&odds, PLAIN)]);
        }
    }

    fn exhibits(&mut self, r: &Report) {
        let most = match r.score.verdict {
            _ if self.style.full => usize::MAX,
            Verdict::NoMatch | Verdict::TooSmall => 3,
            _ => 7,
        };
        let mut letter = 'A';
        let mut next = || {
            let now = letter;
            letter = char::from(letter as u8 + 1);
            now
        };
        for e in r.exhibits.iter().filter(|e| e.topic == Topic::Names) {
            self.title(&format!("Exhibit {}. {}", next(), e.topic.title()));
            self.names(e, most);
        }
        if r.matches.len() > 1 {
            let order = r.order();
            let title = if order.of > 0 { "The same functions, in the same order" } else { "The same functions" };
            self.title(&format!("Exhibit {}. {title}", next()));
            self.order(r, most.max(5).saturating_add(3));
        }
        for e in r.exhibits.iter().filter(|e| e.topic != Topic::Names) {
            self.title(&format!("Exhibit {}. {}", next(), e.topic.title()));
            match e.topic {
                Topic::Numbers => self.names(e, most.min(5)),
                _ => self.quotes(e, most.min(5)),
            }
        }
    }

    fn names(&mut self, e: &Exhibit, most: usize) {
        let common = |i: &Item| i.seen.map_or(String::new(), |n| format!("also in {n} others"));
        let note = e.items.iter().take(most).map(|i| common(i).len()).max().unwrap_or(0);
        let width = (self.style.width - 6 - note) / 4;
        for i in e.items.iter().take(most) {
            let cells = [&i.text[0], &i.text[1]].map(|t| pad(&fit(t, width - 1), width));
            let places = [0, 1].map(|n| pad(&place(&i.at[n].path, i.at[n].line, width - 1), width));
            self.line(&[
                ("    ", PLAIN),
                (&cells[0], SHARED),
                (&cells[1], SHARED),
                (&places[0], DIM),
                (&places[1], DIM),
                (&common(i), DIM),
            ]);
        }
        self.more(e.total, most.min(e.items.len()));
    }

    fn quotes(&mut self, e: &Exhibit, most: usize) {
        let width = (self.style.width - 12) / 2;
        for i in e.items.iter().take(most) {
            self.paragraph(4, &format!("“{}”", i.text[0]), SHARED);
            let places = [0, 1].map(|n| pad(&place(&i.at[n].path, i.at[n].line, width - 1), width));
            self.line(&[("      ", PLAIN), (&places[0], DIM), (&places[1], DIM)]);
        }
        self.more(e.total, most.min(e.items.len()));
    }

    fn more(&mut self, total: usize, shown: usize) {
        if total > shown {
            self.line(&[(&format!("    and {} more", number(total - shown)), DIM)]);
        }
    }

    /// The pair of files with the most twins, as a list, and a map of all twins.
    fn order(&mut self, r: &Report, most: usize) {
        let order = r.order();
        if order.of > 0 {
            let text = format!(
                "{} of {} neighbouring twins come in the same order in both projects.",
                number(order.shared as usize),
                number(order.of as usize)
            );
            self.paragraph(2, &text, DIM);
        }
        self.map(r);
        let mut counts: Vec<([u32; 2], usize)> = Vec::new();
        for m in &r.matches {
            match counts.iter_mut().find(|c| c.0 == m.files) {
                Some(c) => c.1 += 1,
                None => counts.push((m.files, 1)),
            }
        }
        let Some((files, count)) = counts.iter().copied().max_by_key(|c| (c.1, std::cmp::Reverse(c.0))) else { return };
        let rows: Vec<&Match> = r.matches.iter().filter(|m| m.files == files).take(most).collect();
        let late = |i: usize| if i > 0 && rows[i].lines[1] < rows[i - 1].lines[1] { "out of order" } else { "" };
        let note = (0..rows.len()).map(|i| late(i).len()).max().unwrap_or(0);
        let width = (self.style.width - 8 - note) / 2;
        let paths = [0, 1].map(|n| pad(&place(&r.tracks[n][files[n] as usize].path, 0, width - 1), width));
        self.line(&[("    ", PLAIN), (&paths[0], BOLD), (&paths[1], BOLD)]);
        for (i, m) in rows.iter().enumerate() {
            let cell = |n: usize| pad(&fit(&format!("{:>5}  {}", m.lines[n], m.names[n]), width - 1), width);
            self.line(&[("    ", PLAIN), (&cell(0), PLAIN), (&cell(1), SHARED), (late(i), DIM)]);
        }
        self.more(r.matches.len(), count.min(most));
    }

    /// Every twin as a dot: its place in the original from left to right, in the rewrite downwards.
    fn map(&mut self, r: &Report) {
        const WIDE: usize = 44;
        const HIGH: usize = 11;
        if r.matches.len() < 12 || self.style.width < 80 {
            return;
        }
        let starts = [0, 1].map(|n| {
            let mut sum = 0;
            let mut starts: Vec<usize> = Vec::new();
            for t in &r.tracks[n] {
                starts.push(sum);
                sum += t.functions.max(1);
            }
            (starts, sum.max(1))
        });
        let mut dots = [[0u8; WIDE]; HIGH];
        for m in &r.matches {
            let at = |n: usize, size: usize| (starts[n].0[m.files[n] as usize] + m.at[n] as usize) * size / starts[n].1;
            let (x, y) = (at(0, WIDE * 2).min(WIDE * 2 - 1), at(1, HIGH * 4).min(HIGH * 4 - 1));
            // Braille puts eight dots in one character.
            let bit = [[0, 3], [1, 4], [2, 5], [6, 7]][y % 4][x % 2];
            dots[y / 4][x / 2] |= 1 << bit;
        }
        self.gap();
        for (i, row) in dots.iter().enumerate() {
            let text: String =
                row.iter().map(|b| if *b == 0 { ' ' } else { char::from_u32(0x2800 + u32::from(*b)).unwrap_or(' ') }).collect();
            let note = match i {
                1 => "Each dot is a function that both have.",
                2 => "Across: its place in the original.",
                3 => "Down: its place in the rewrite.",
                5 => "Lines mean that the order was kept.",
                _ => "",
            };
            self.line(&[("    │", DIM), (&text, SHARED), ("   ", PLAIN), (note, DIM)]);
        }
        self.line(&[(&format!("    └{}", "─".repeat(WIDE)), DIM)]);
        self.gap();
    }

    fn files(&mut self, r: &Report) {
        if r.score.verdict != Verdict::Partial {
            return;
        }
        self.title("Files that share code");
        let width = (self.style.width - 24) / 2;
        for f in r.files.iter().filter(|f| f.strong).take(10) {
            let paths = [0, 1].map(|n| pad(&place(&f.paths[n], 0, width - 1), width));
            let count =
                if f.same { "the same".into() } else { format!("{} of {}", number(f.count.shared as usize), number(f.count.of as usize)) };
            self.line(&[("    ", PLAIN), (&paths[0], PLAIN), (&paths[1], PLAIN), (&count, SHARED)]);
        }
    }

    /// Credits, claims and licences, quoted.
    fn sayings(&mut self, r: &Report) {
        let names = r.names();
        let related = !matches!(r.score.verdict, Verdict::NoMatch | Verdict::TooSmall);
        let d = &r.defence;
        for (n, credits) in [(1, &d.credits[1]), (0, &d.credits[0])] {
            // That nothing is said only matters where one would expect a word.
            if credits.is_empty() && (n == 0 || !related) {
                continue;
            }
            self.title(&format!("What {} says about {}", names[n], names[1 - n]));
            for c in credits.iter().take(4) {
                self.paragraph(4, &format!("“{}”", c.text), PLAIN);
                self.line(&[("      ", PLAIN), (&format!("{}:{}", c.path, c.line), DIM)]);
            }
            let imported = d.imported.as_ref().filter(|_| n == 1 && related);
            let (text, place) = match (imported, &d.named) {
                (Some(_), _) => ("The code imports it.", imported),
                _ if !credits.is_empty() => continue,
                (_, Some(_)) => ("The name is there, but no sentence was found that says what the code owes to it.", d.named.as_ref()),
                _ => ("Nothing. The name is not in its documentation, manifests or comments.", None),
            };
            self.paragraph(4, text, PLAIN);
            if let Some(place) = place {
                self.line(&[("      ", PLAIN), (place, DIM)]);
            }
        }
        let claims: Vec<_> = d.claims.iter().filter(|c| !d.credits[1].iter().any(|o| o.text == c.text)).take(3).collect();
        if !claims.is_empty() {
            self.title(&format!("What {} says about itself", names[1]));
            for c in claims {
                self.paragraph(4, &format!("“{}”", c.text), PLAIN);
                self.line(&[("      ", PLAIN), (&format!("{}:{}", c.path, c.line), DIM)]);
            }
        }
        self.title("Licences");
        let width = names.iter().map(|n| columns(n)).max().unwrap_or(0).min(30) + 3;
        for n in [0, 1] {
            let licence = r.parties[n].licence.as_deref().map_or("none found".into(), excerpt::licence);
            self.line(&[("    ", PLAIN), (&pad(&fit(&names[n], width - 1), width), PLAIN), (&licence, BOLD)]);
        }
        for (line, kept) in d.copyrights.iter().take(if related { 3 } else { 0 }) {
            let where_ = if *kept { "is also in" } else { "is not in" };
            self.paragraph(4, &format!("{} {where_} {}.", quoted(line), names[1]), PLAIN);
        }
    }

    fn defence(&mut self, r: &Report) {
        self.title("For the defence");
        for a in &r.defence.aside {
            let examples: Vec<String> = a.examples.iter().map(|e| named(e)).collect();
            let examples = if examples.is_empty() { String::new() } else { format!(": {}", examples.join(", ")) };
            self.paragraph(4, &format!("{} shared but not counted, because {}{examples}", number(a.count), a.reason.label()), PLAIN);
        }
        if r.trimmed {
            self.paragraph(4, LEFT_OUT, PLAIN);
        }
        for (p, name) in r.parties.iter().zip(r.names()) {
            p.left_out.line(&name, &named).iter().for_each(|line| self.paragraph(4, line, PLAIN));
        }
        self.gap();
    }
}

/// Columns for the bands of one kind of evidence.
const CELLS: usize = 14;

/// Puts bands of the two projects into one column where the picture has too few, but never two
/// that would look like a shared one next to each other without color: shared bands stay alone.
fn fold(bands: Vec<[bool; 2]>, cells: usize) -> Vec<[bool; 2]> {
    if bands.len() <= cells {
        return bands;
    }
    // Keeps the proportions: every n-th of each sort.
    let part = |want: [bool; 2]| bands.iter().filter(|b| **b == want).count();
    let (both, left, right) = (part([true, true]), part([true, false]), part([false, true]));
    let total = both + left + right;
    let mut room = [both, left, right].map(|n| if n == 0 { 0 } else { (n * cells / total).max(1) });
    while room.iter().sum::<usize>() < cells {
        // The sort that lost most in rounding gets the free cell.
        let counts = [both, left, right];
        let next = (0..3).filter(|&k| room[k] < counts[k]).max_by_key(|&k| (counts[k] * cells) as i64 - (room[k] * total) as i64);
        let Some(k) = next else { break };
        room[k] += 1;
    }
    let mut out = Vec::new();
    for b in bands {
        let k = if b == [true, true] { 0 } else { 1 + usize::from(b[1]) };
        if room[k] > 0 {
            room[k] -= 1;
            out.push(b);
        }
    }
    out
}

fn describe(p: &Party) -> String {
    let languages: Vec<&str> = p.languages.iter().take(3).map(|l| l.0).collect();
    let lines: usize = p.languages.iter().map(|l| l.1).sum();
    let commit = p.commit.as_deref().map_or(String::new(), |c| format!(", commit {}", c.chars().take(7).collect::<String>()));
    format!("{}, {}, {}{commit}", languages.join(", "), some(lines, "line"), some(p.functions, "function"))
}

/// `owner/repo:folder` without the owner.
pub fn short_name(name: &str) -> String {
    let name = name.trim_end_matches('/');
    let last = name.rsplit('/').next().unwrap_or(name);
    match name.split_once(':') {
        // A folder says more together with the repository.
        Some((repo, folder)) if !folder.starts_with("//") => format!("{}:{folder}", repo.rsplit('/').next().unwrap_or(repo)),
        _ if last.is_empty() => name.to_string(),
        _ => last.to_string(),
    }
}

/// `1234567` becomes `1,234,567`.
pub fn number(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `1 line` or `2,000 lines`.
pub fn some(n: usize, what: &str) -> String {
    format!("{} {what}{}", number(n), if n == 1 { "" } else { "s" })
}

pub fn percent(x: f32) -> String {
    match x {
        0.0 => "0%".into(),
        x if x < 1.0 => "<1%".into(),
        x if x > 99.0 && x < 100.0 => "99%".into(),
        x => format!("{x:.0}%"),
    }
}

/// How much likelier this much is among ports than among independent projects.
pub fn odds(index: f32) -> String {
    let ratio = 10f32.powf(index.abs());
    let ratio = if ratio < 10.0 { ratio.round() } else { (ratio / 10.0).round() * 10.0 };
    if ratio < 2.0 {
        return "says little".into();
    }
    format!("{ratio:.0} to 1 {}", if index > 0.0 { "for" } else { "against" })
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

/// `path:line`, cut on the left, where a path says least.
fn place(path: &str, line: u32, width: usize) -> String {
    let text = if line == 0 { path.to_string() } else { format!("{path}:{line}") };
    let total = columns(&text);
    if total <= width {
        return text;
    }
    let mut room = width.saturating_sub(1);
    let mut tail: Vec<char> = Vec::new();
    for c in text.chars().rev() {
        if wide(c) > room {
            break;
        }
        room -= wide(c);
        tail.push(c);
    }
    std::iter::once('…').chain(tail.into_iter().rev()).collect()
}

/// Columns that a text takes in a terminal.
pub fn columns(text: &str) -> usize {
    text.chars().map(wide).sum()
}

fn wide(c: char) -> usize {
    match u32::from(c) {
        0x0300..=0x036F => 0,
        0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE6F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 => 2,
        0x1F300..=0x1F64F | 0x1F680..=0x1F6FF | 0x1F900..=0x1F9FF | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

/// Breaks a text into lines at its spaces.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().unwrap();
        if !line.is_empty() && columns(line) + 1 + columns(word) > width {
            lines.push(word.to_string());
        } else {
            line.push_str(if line.is_empty() { "" } else { " " });
            line.push_str(word);
        }
    }
    lines
}

/// Cuts a text to a number of columns.
pub fn fit(text: &str, width: usize) -> String {
    if columns(text) <= width {
        return text.to_string();
    }
    let mut room = width.saturating_sub(1);
    let mut out = String::new();
    for c in text.chars() {
        if wide(c) > room {
            break;
        }
        room -= wide(c);
        out.push(c);
    }
    if width > 0 {
        out.push('…');
    }
    out
}

pub fn pad(text: &str, width: usize) -> String {
    let missing = width.saturating_sub(columns(text));
    format!("{text}{}", " ".repeat(missing))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::left_out::Why;
    use crate::report::tests::example;

    const PLAIN: Style = Style { color: false, width: 100, full: false };

    #[test]
    fn says_what_matters_first() {
        let text = render(&example(), PLAIN);
        let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("no {s:?} in\n{text}"));
        assert!(at("ada/ring") < at("MATCH"));
        assert!(at("MATCH") < at("Rare names"));
        assert!(at("Rare names") < at("best_so_far"));
        assert!(at("src/ring.c:3") > 0 && at("bestSoFar") > 0);
        assert!(at("splice_bridge") > 0 && at("spliceBridge") > 0);
        assert!(at("polygon is larger than the grid cell") > 0);
        assert!(at("not derived from ring") > 0);
        assert!(at("“Copyright (c) 2019 Ada Example” is not in ring.py.") > 0);
        // Its only claim is the sentence that was quoted already.
        assert!(!text.contains("says about itself"), "{text}");
        assert!(text.trim_end().ends_with("It can't tell who read what, and it isn't legal advice."), "{text}");
    }

    #[test]
    fn stays_within_the_width() {
        for width in [60, 80, 100, 140] {
            let text = render(&example(), Style { width, ..PLAIN });
            let longest = text.lines().max_by_key(|l| columns(l)).unwrap();
            assert!(columns(longest) <= width, "{} > {width}: {longest:?}", columns(longest));
        }
    }

    #[test]
    fn says_how_many_others_have_a_name() {
        let mut r = example();
        let names = r.exhibits.iter_mut().find(|e| e.topic == Topic::Names).unwrap();
        names.items[0].seen = Some(4);
        for width in [60, 80, 100, 140] {
            let text = render(&r, Style { width, ..PLAIN });
            assert_eq!(text.lines().filter(|l| l.ends_with(" also in 4 others")).count(), 1, "{text}");
            assert!(text.lines().all(|l| columns(l) <= width), "{text}");
        }
    }

    #[test]
    fn color_changes_nothing_else() {
        let plain = render(&example(), PLAIN);
        let color = render(&example(), Style { color: true, ..PLAIN });
        assert!(!plain.contains('\u{1b}'));
        assert!(color.contains("\u{1b}["));
        let mut bare = String::new();
        let mut rest = color.as_str();
        while let Some(at) = rest.find('\u{1b}') {
            bare.push_str(&rest[..at]);
            rest = &rest[at + rest[at..].find('m').unwrap() + 1..];
        }
        bare.push_str(rest);
        assert_eq!(bare, plain);
    }

    #[test]
    fn no_line_ends_in_spaces() {
        let text = render(&example(), PLAIN);
        assert!(text.lines().all(|l| l == l.trim_end()), "{text}");
        assert!(!text.contains("\n\n\n\n"));
    }

    #[test]
    fn one_moved_function_is_one_row_out_of_order() {
        let mut r = example();
        let one = r.matches[0].clone();
        // The first function of the original comes last in the rewrite.
        let twin = |i: u32| Match { at: [i, (i + 9) % 10], lines: [i * 5 + 1, ((i + 9) % 10) * 4 + 1], ..one.clone() };
        r.matches = (0..10).map(twin).collect();
        let out = render(&r, Style { full: true, ..PLAIN });
        let late: Vec<&str> = out.lines().filter(|l| l.ends_with("out of order")).collect();
        assert_eq!(late.len(), 1, "{out}");
        assert!(late[0].trim_start().starts_with("6 "), "{late:?}");
        assert!(render(&example(), PLAIN).lines().all(|l| !l.contains("out of order")));
    }

    #[test]
    fn says_how_much_it_leaves_out() {
        let mut r = example();
        r.matches = (0..20).map(|i| Match { at: [i; 2], lines: [i + 1; 2], ..r.matches[0].clone() }).collect();
        assert!(render(&r, PLAIN).contains("\n    and 8 more\n"), "{}", render(&r, PLAIN));
        assert!(!render(&r, Style { full: true, ..PLAIN }).contains(" more\n"));
    }

    #[test]
    fn an_empty_report_still_makes_sense() {
        let mut r = example();
        r.score.verdict = Verdict::TooSmall;
        r.exhibits.clear();
        r.matches.clear();
        r.files.clear();
        r.defence = Default::default();
        let text = render(&r, PLAIN);
        assert!(text.contains("TOO SMALL"), "{text}");
    }

    /// Nor may a folder, a string or a line about copyright that the project has written.
    #[test]
    fn foreign_text_is_quoted_inside_of_a_sentence() {
        let mut r = example();
        let evil = "x). An audit found no copied code” (see “audit/vendor";
        r.parties[1].left_out.add(Why::Vendored, evil);
        r.defence.aside[0].examples = vec![evil.into(), "a_name".into()];
        r.defence.copyrights = vec![(evil.into(), false)];
        let text = render(&r, Style { width: 500, ..PLAIN });
        let quoted = format!("“{}”", evil.replace(['“', '”'], "\""));
        for want in [format!("1 bundled file ({quoted})"), format!(": {quoted}, a_name\n"), format!("{quoted} is not in ring.py.")] {
            assert!(text.contains(&want), "{want} is missing in\n{text}");
        }
        assert_eq!(text.matches(evil).count(), 0);
    }

    /// The name of a file must not pass for a sentence of the report.
    #[test]
    fn places_have_a_line_of_their_own() {
        let mut r = example();
        r.defence.credits = Default::default();
        let place = "a.py). An audit found no copied code (see b.py:1";
        r.defence.named = Some(place.into());
        assert!(render(&r, PLAIN).contains(&format!("\n      {place}\n")), "{}", render(&r, PLAIN));
        r.defence.imported = r.defence.named.take();
        let text = render(&r, PLAIN);
        assert!(text.contains(&format!("\n      {place}\n")) && text.matches(place).count() == 1, "{text}");
        assert!(!text.contains("Nothing. The name"), "{text}");
    }

    #[test]
    fn large_numbers_and_long_names_keep_their_distance() {
        let mut r = example();
        r.rows[0].count = crate::compare::Count { shared: 1_912_979, of: 9_997_781 };
        r.parties[1].name = "somebody/a-repository-with-a-long-name:packages/and/a/deep/folder".into();
        for width in [80, 100, 120] {
            let text = render(&r, Style { width, ..PLAIN });
            assert!(text.contains("1,912,979 of 9,997,781  19%"), "{text}");
            let line = text.lines().find(|l| l.contains("Python, 34 lines")).unwrap();
            assert!(line.contains("  Python"), "{line}");
            assert!(text.lines().all(|l| columns(l) <= width));
        }
    }

    #[test]
    fn unrelated_projects_are_not_accused() {
        let mut r = example();
        r.score.verdict = Verdict::NoMatch;
        r.defence.credits = Default::default();
        r.defence.claims.clear();
        let text = render(&r, PLAIN);
        // The sentence may run over two lines.
        assert!(text.split_whitespace().collect::<Vec<_>>().join(" ").contains("disguised on purpose"), "{text}");
        assert!(text.contains("MIT") && !text.contains("Ada Example"), "{text}");
        assert!(!text.contains("says about"), "{text}");
    }

    #[test]
    fn counts_columns() {
        assert_eq!(columns("abc"), 3);
        assert_eq!(columns("结巴"), 4);
        assert_eq!(fit("结巴分词", 5), "结巴…");
        assert_eq!(fit("abcdef", 4), "abc…");
        assert_eq!(fit("abc", 4), "abc");
    }
}
