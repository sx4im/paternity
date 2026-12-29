//! The versions of one project next to each other: which one was a rewrite made from?

use crate::DISCLAIMER;
use crate::excerpt::quoted;
use crate::json::{NOTE, SCHEMA, Value, verdict_id};
use crate::left_out::LeftOut;
use crate::lineup::{Mark, Seen};
use crate::marks::Kind;
use crate::project::Project;
use crate::score::Verdict;
use crate::term::{columns, fit, number, pad, some, wrap};
use std::collections::HashSet;
use std::fmt::Write;

/// Names and words shown as the reason.
const EXAMPLES: usize = 5;
/// Versions with nearly as many markers fit as well as the best. One changed line can be worth this many.
const SLACK: usize = 2;

#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    pub tag: String,
    pub commit: Option<String>,
    pub score: u8,
    pub verdict: Verdict,
    /// Markers that it shares with the rewrite.
    pub shared: usize,
    pub left_out: LeftOut,
}

/// A version and what the rewrite has of it, or has not.
#[derive(Debug, Clone, PartialEq)]
pub struct Neighbour {
    pub tag: String,
    pub count: usize,
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct History {
    pub original: String,
    pub rewrite: String,
    pub commit: Option<String>,
    pub left_out: LeftOut,
    /// How many releases there are.
    pub releases: usize,
    /// Those that were tried, oldest first.
    pub versions: Vec<Version>,
    /// Those that could not be read, with the reason.
    pub unread: Vec<(String, String)>,
    /// The first and the last version that fit best.
    pub best: (usize, usize),
    /// What the rewrite shares with the first of the best versions, and not with the one tried before it.
    pub not_older: Option<Neighbour>,
    /// What the rewrite shares with the last of the best versions, and not with the one tried after it.
    pub not_newer: Option<Neighbour>,
}

impl History {
    /// From the versions that were tried, oldest first. There has to be one.
    pub fn new(original: &str, rewrite: &Project, releases: usize, tried: Vec<(String, Seen)>, unread: Vec<(String, String)>) -> History {
        let count = |i: usize| tried[i].1.marks.len();
        let most = (0..tried.len()).map(count).max().unwrap_or(0);
        let top = (0..tried.len()).find(|i| count(*i) == most).unwrap_or(0);
        let fits = |i: &usize| count(*i) + SLACK >= most;
        let first = (0..=top).rev().take_while(fits).last().unwrap_or(top);
        let last = (top..tried.len()).take_while(fits).last().unwrap_or(top);
        // What one version has and the other has not.
        let beyond = |here: usize, there: Option<usize>| {
            let there = there.filter(|i| *i < tried.len())?;
            let known: HashSet<u64> = tried[there].1.marks.iter().map(|m| m.hash).collect();
            let new: Vec<&Mark> = tried[here].1.marks.iter().filter(|m| !known.contains(&m.hash)).collect();
            Some(Neighbour { tag: tried[there].0.clone(), count: new.len(), examples: examples(&new) })
        };
        let not_older = beyond(first, first.checked_sub(1));
        let not_newer = beyond(last, Some(last + 1));
        let versions = tried.iter().map(|(tag, s)| Version {
            tag: tag.clone(),
            commit: s.candidate.commit.clone(),
            score: s.candidate.score,
            verdict: s.candidate.verdict,
            shared: s.marks.len(),
            left_out: s.candidate.left_out.clone(),
        });
        History {
            original: original.into(),
            rewrite: rewrite.name.clone(),
            commit: rewrite.commit.clone(),
            left_out: rewrite.left_out.shown(),
            releases,
            versions: versions.collect(),
            unread,
            best: (first, last),
            not_older,
            not_newer,
        }
    }

    /// A line for the rewrite and one for the best version, if they were not compared as a whole.
    fn left_out(&self, name: &dyn Fn(&str) -> String) -> Vec<String> {
        let best = &self.versions[self.best.0];
        [(&self.rewrite, &self.left_out), (&best.tag, &best.left_out)].iter().filter_map(|(who, left)| left.line(who, name)).collect()
    }

    /// Whether the best version matches at all.
    fn found(&self) -> bool {
        self.versions[self.best.0..=self.best.1].iter().any(|v| v.verdict == Verdict::Match)
    }

    pub fn headline(&self) -> String {
        self.sentence(&str::to_string)
    }

    fn sentence(&self, name: &dyn Fn(&str) -> String) -> String {
        if !self.found() {
            return format!("No version of {} matches {}.", name(&self.original), name(&self.rewrite));
        }
        let (first, last) = (&self.versions[self.best.0], &self.versions[self.best.1]);
        let mut out = if self.versions.len() == 1 {
            format!("{} matches. There is no other version to compare it with.", name(&first.tag))
        } else if self.best.0 == self.best.1 {
            format!("{} fits best.", name(&first.tag))
        } else if self.best == (0, self.versions.len() - 1) {
            return "All of them fit about equally well, so this can't tell them apart.".into();
        } else {
            format!("{} to {} fit best, and about equally well.", name(&first.tag), name(&last.tag))
        };
        if self.best.1 + 1 < self.versions.len() {
            let _ = write!(out, " Check what was fixed after {}: a rewrite doesn't get fixes by itself.", name(&last.tag));
        }
        out
    }

    /// The reasons, as a sentence and its examples.
    fn reasons(&self, name: &dyn Fn(&str) -> String) -> Vec<(String, &[String])> {
        if !self.found() {
            return Vec::new();
        }
        let (first, last) = (&self.versions[self.best.0].tag, &self.versions[self.best.1].tag);
        let older = self.not_older.iter().map(|n| {
            (
                format!("Not older: {} of {} are in the rewrite and not yet in {}", some(n.count, "marker"), name(first), name(&n.tag)),
                &n.examples[..],
            )
        });
        let newer = self.not_newer.iter().map(|n| {
            let text =
                format!("Not newer: {} of {} are in the rewrite and no longer in {}", some(n.count, "marker"), name(last), name(&n.tag));
            (text, &n.examples[..])
        });
        older.chain(newer).collect()
    }

    fn title(&self, name: &dyn Fn(&str) -> String) -> String {
        format!("Which version of {} was {} made from?", name(&self.original), name(&self.rewrite))
    }

    fn tried(&self, name: &dyn Fn(&str) -> String) -> String {
        let count = self.versions.len() + self.unread.len();
        let mut out = Vec::new();
        if count < self.releases {
            out.push(format!("{} of {} releases were tried.", number(count), number(self.releases)));
        }
        match &self.unread[..] {
            [] => {}
            [(tag, why)] => out.push(format!("{} could not be read: {}", name(tag), name(why))),
            [(tag, why), ..] => {
                out.push(format!("{} could not be read. The first is {}: {}", number(self.unread.len()), name(tag), name(why)));
            }
        }
        out.join(" ")
    }

    pub fn text(&self, width: usize) -> String {
        let width = width.clamp(60, 160);
        let mut out = String::from("\n");
        let say = |out: &mut String, text: &str, indent: usize| {
            wrap(text, width - indent - 2).iter().for_each(|line| _ = writeln!(out, "{}{line}", " ".repeat(indent)));
        };
        say(&mut out, &format!("Paternity test: {}", lower(&self.title(&str::to_string))), 2);
        out.push('\n');
        let tag = self.versions.iter().map(|v| columns(&v.tag)).max().unwrap_or(0).clamp(7, width / 3) + 3;
        let bars = width - 2 - tag - 22;
        let most = self.versions.iter().map(|v| v.shared).max().unwrap_or(0).max(1);
        let _ = writeln!(out, "  {}Shared markers", pad("Version", tag));
        for (i, v) in self.versions.iter().enumerate() {
            // In eighths of a column.
            let eighths = (v.shared * bars * 8).div_ceil(most);
            let part = ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"][eighths % 8];
            let bar = format!("{}{part}", "█".repeat(eighths / 8));
            let best = if self.found() && (self.best.0..=self.best.1).contains(&i) { "best fit" } else { "" };
            let line = format!("  {}{} {:>7}   {best}", pad(&fit(&v.tag, tag - 2), tag), pad(&bar, bars), number(v.shared));
            let _ = writeln!(out, "{}", line.trim_end());
        }
        out.push('\n');
        say(&mut out, &self.headline(), 2);
        for (reason, examples) in self.reasons(&str::to_string) {
            out.push('\n');
            say(&mut out, &format!("{reason}{}", if examples.is_empty() { "." } else { "," }), 2);
            if !examples.is_empty() {
                say(&mut out, &format!("such as {}", examples.join(", ")), 2);
            }
        }
        out.push('\n');
        let tried = self.tried(&str::to_string);
        if !tried.is_empty() {
            say(&mut out, &tried, 2);
        }
        let left_out = self.left_out(&crate::excerpt::named);
        left_out.iter().for_each(|line| say(&mut out, line, 2));
        if !left_out.is_empty() {
            out.push('\n');
        }
        say(&mut out, DISCLAIMER, 2);
        out
    }

    pub fn markdown(&self) -> String {
        use crate::markdown::{cell, code};
        let mut out = format!("<!-- {} -->\n## {}\n\n", crate::MADE_WITH, self.title(&code));
        out.push_str("| Version | Shared markers | Score | |\n|---|--:|--:|---|\n");
        for (i, v) in self.versions.iter().enumerate() {
            let best = if self.found() && (self.best.0..=self.best.1).contains(&i) { "best fit" } else { "" };
            let score = if v.verdict == Verdict::TooSmall { String::new() } else { v.score.to_string() };
            let _ = writeln!(out, "| {} | {} | {score} | {best} |", cell(&v.tag), number(v.shared));
        }
        let _ = write!(out, "\n{}\n", self.sentence(&code));
        for (reason, examples) in self.reasons(&code) {
            let examples: Vec<String> = examples.iter().map(|e| code(e)).collect();
            let _ =
                write!(out, "\n{reason}{}\n", if examples.is_empty() { ".".into() } else { format!(", such as {}", examples.join(", ")) });
        }
        self.left_out(&code).iter().for_each(|line| _ = writeln!(out, "\n{line}"));
        let tried = self.tried(&code);
        let _ = write!(out, "\n{tried}{}{DISCLAIMER}\n", if tried.is_empty() { "" } else { " " });
        out
    }

    pub fn json(&self) -> String {
        let text = |t: &str| Value::Text(t.to_string());
        let maybe = |t: &Option<String>| t.as_deref().map_or(Value::Null, text);
        let count = |n: usize| Value::Int(n as u64);
        let versions = self.versions.iter().map(|v| {
            Value::Map(vec![
                ("version", text(&v.tag)),
                ("commit", maybe(&v.commit)),
                ("shared", count(v.shared)),
                ("score", if v.verdict == Verdict::TooSmall { Value::Null } else { Value::Int(u64::from(v.score)) }),
                ("verdict", text(verdict_id(v.verdict))),
                ("not_compared", v.left_out.json()),
            ])
        });
        let unread = self.unread.iter().map(|(tag, why)| Value::Map(vec![("version", text(tag)), ("reason", text(why))]));
        let neighbour = |n: &Option<Neighbour>| {
            n.as_ref().map_or(Value::Null, |n| {
                let examples = n.examples.iter().map(|e| text(e)).collect();
                Value::Map(vec![("than", text(&n.tag)), ("markers", count(n.count)), ("examples", Value::List(examples))])
            })
        };
        let best = if self.found() { &self.versions[self.best.0..=self.best.1] } else { &[] };
        Value::Map(vec![
            ("paternity", text(env!("CARGO_PKG_VERSION"))),
            ("schema", Value::Int(u64::from(SCHEMA))),
            ("note", text(NOTE)),
            ("original", text(&self.original)),
            (
                "rewrite",
                Value::Map(vec![("name", text(&self.rewrite)), ("commit", maybe(&self.commit)), ("not_compared", self.left_out.json())]),
            ),
            ("meaning", text(&self.headline())),
            ("best", Value::List(best.iter().map(|v| text(&v.tag)).collect())),
            ("not_older", neighbour(&self.not_older)),
            ("not_newer", neighbour(&self.not_newer)),
            ("releases", count(self.releases)),
            ("versions", Value::List(versions.collect())),
            ("not_read", Value::List(unread.collect())),
        ])
        .pretty()
            + "\n"
    }
}

fn lower(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |c| c.to_lowercase().chain(chars).collect())
}

/// Names first, and then a few words of comments and messages.
fn examples(marks: &[&Mark]) -> Vec<String> {
    let name = |m: &&&Mark| matches!(m.kind, Kind::Name | Kind::Title);
    let quote = |m: &Mark| if matches!(m.kind, Kind::Name | Kind::Title) { m.text.clone() } else { quoted(&m.text) };
    let mut out: Vec<String> = Vec::new();
    let mut words = 0;
    for m in marks.iter().filter(name).chain(marks.iter().filter(|m| !name(m))) {
        let text = quote(m);
        words += usize::from(!name(&m));
        // Neighbouring runs of words say the same thing, so two are enough.
        if out.len() < EXAMPLES && words <= 2 && !m.text.is_empty() && !out.contains(&text) {
            out.push(text);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::left_out::Why;
    use crate::lineup::Candidate;

    /// Versions that hold the words from one number to another.
    fn history(list: &[(&str, std::ops::Range<u32>)]) -> History {
        let tried = list.iter().map(|(tag, range)| {
            let marks: Vec<Mark> = range
                .clone()
                .map(|i| {
                    let text = format!("word_{}", char::from_u32(0x4e00 + i).unwrap());
                    Mark { hash: crate::marks::hash(Kind::Name, &text), bits: 11.0, kind: Kind::Name, text }
                })
                .collect();
            let score = if marks.len() > 20 { 99 } else { 2 };
            let verdict = if score == 99 { Verdict::Match } else { Verdict::NoMatch };
            let candidate = Candidate {
                name: tag.to_string(),
                commit: None,
                score,
                verdict,
                twins: 0,
                shared: marks.len(),
                alone: 0,
                examples: vec![],
                left_out: LeftOut::default(),
            };
            (tag.to_string(), Seen { candidate, marks })
        });
        History::new("a/original", &Project::new("b/port"), 40, tried.collect(), Vec::new())
    }

    #[test]
    fn names_the_best_version_and_says_why() {
        let h = history(&[("v1", 0..30), ("v2", 0..60), ("v3", 9..58)]);
        assert_eq!(h.best, (1, 1));
        assert_eq!(h.headline(), "v2 fits best. Check what was fixed after v2: a rewrite doesn't get fixes by itself.");
        assert_eq!(h.not_older.as_ref().map(|n| (n.tag.as_str(), n.count)), Some(("v1", 30)));
        assert_eq!(h.not_newer.as_ref().map(|n| (n.tag.as_str(), n.count)), Some(("v3", 11)));
        assert_eq!(h.not_older.unwrap().examples.len(), EXAMPLES);
    }

    #[test]
    fn versions_with_nearly_the_same_count_fit_as_well() {
        let h = history(&[("v1", 0..30), ("v2", 0..59), ("v3", 0..60), ("v4", 2..60), ("v5", 5..60)]);
        assert_eq!(h.best, (1, 3));
        assert!(h.headline().starts_with("v2 to v4 fit best, and about equally well. Check what was fixed after v4"), "{}", h.headline());
        let same = history(&[("v1", 0..40), ("v2", 0..40)]);
        assert!(same.headline().contains("can't tell them apart"), "{}", same.headline());
    }

    #[test]
    fn the_newest_version_needs_no_warning() {
        let h = history(&[("v1", 0..30), ("v2", 0..60)]);
        assert_eq!((h.headline().as_str(), h.not_newer), ("v2 fits best.", None));
    }

    #[test]
    fn claims_nothing_without_a_match() {
        let h = history(&[("v1", 0..3), ("v2", 0..7)]);
        assert_eq!(h.headline(), "No version of a/original matches b/port.");
        assert!(h.json().contains("\"best\": []"), "{}", h.json());
        assert!(!h.text(80).contains("best fit") && !h.text(80).contains("Not older") && !h.markdown().contains("best fit"));
    }

    #[test]
    fn every_form_shows_every_version() {
        let h = history(&[("v1.0.0", 0..30), ("v2.0.0", 0..60), ("v3.0.0", 9..58)]);
        for out in [h.text(80), h.markdown(), h.json()] {
            assert!(["a/original", "b/port", "v1.0.0", "v2.0.0", "v3.0.0", "word_"].iter().all(|n| out.contains(n)), "{out}");
            assert!(crate::session::STARTS.iter().any(|s| out.starts_with(s)), "{out}");
            assert!(out.replace("\n ", "").contains("isn't legal advice"), "{out}");
        }
        for width in [60, 80, 160] {
            assert!(h.text(width).lines().all(|line| columns(line) <= width), "{}", h.text(width));
        }
        assert!(h.text(80).contains("3 of 40 releases were tried."));
        let bars = "
  Version   Shared markers
  v1.0.0    █████████████                   30
  v2.0.0    ██████████████████████████      60   best fit
  v3.0.0    █████████████████████▎          49
";
        assert!(h.text(60).contains(bars), "{}", h.text(60));
        assert!(h.markdown().contains("\n| `v1.0.0` | 30 | 99 |  |\n| `v2.0.0` | 60 | 99 | best fit |\n"), "{}", h.markdown());
        let long = history(&[("v1", 0..30), (&"v2.".repeat(40), 0..60)]).text(60);
        assert!(long.contains("\n  v2.v2.v2.v2.v2.v2.v2…  █████████████      60   best fit\n"), "{long}");
    }

    #[test]
    fn counts_the_releases_that_were_tried() {
        let mut h = history(&[("v1", 0..30), ("v2", 0..60)]);
        h.unread = vec![("v3".into(), "It is too large.".into())];
        assert_eq!(h.tried(&str::to_string), "3 of 40 releases were tried. v3 could not be read: It is too large.");
        h.releases = 3;
        assert_eq!(h.tried(&str::to_string), "v3 could not be read: It is too large.");
        h.unread.push(("v4".into(), "It is gone.".into()));
        h.releases = 4;
        assert_eq!(h.tried(&str::to_string), "2 could not be read. The first is v3: It is too large.");
    }

    #[test]
    fn examples_are_names_and_two_quotes() {
        let mark = |kind: Kind, text: &str| Mark { hash: 0, bits: 11.0, kind, text: text.into() };
        let marks = [
            mark(Kind::Comment, "one odd thing"),
            mark(Kind::Name, "odd_name"),
            mark(Kind::Text, "another odd thing"),
            mark(Kind::Comment, "a third"),
            mark(Kind::Title, "odd_name"),
        ];
        assert_eq!(examples(&marks.iter().collect::<Vec<_>>()), ["odd_name", "“one odd thing”", "“another odd thing”"]);
    }

    #[test]
    fn says_what_was_left_out() {
        let mut h = history(&[("v1", 0..30), ("v2", 0..60), ("v3", 9..58)]);
        assert!([h.text(90), h.markdown()].iter().all(|out| !out.contains("Not compared")));
        assert_eq!(h.json().matches("\"not_compared\": []").count(), 4);
        // Of the versions, only the best one matters to a reader.
        h.versions[0].left_out.add(Why::Vendored, "deps");
        h.versions[1].left_out.add(Why::Submodule, "zlib");
        h.left_out.add(Why::Vendored, "vendor");
        let text = h.text(90);
        let want = "\n  Not compared in b/port: 1 bundled file (vendor)\n  Not compared in v2: 1 submodule (zlib)\n\n  This measures";
        assert!(text.contains(want) && !text.contains("deps"), "{text}");
        let markdown = h.markdown();
        let want = "\n\nNot compared in `b/port`: 1 bundled file (`vendor`)\n\nNot compared in `v2`: 1 submodule (`zlib`)\n\n";
        assert!(markdown.contains(want) && !markdown.contains("deps"), "{markdown}");
        let json = h.json();
        assert!(["deps", "zlib", "vendor"].iter().all(|name| json.contains(&format!("\"name\": \"{name}\""))), "{json}");
    }

    #[test]
    fn foreign_text_stays_in_code_spans() {
        let mut h = history(&[("v1`<b>|", 0..30), ("v2@someone", 0..60), ("v3`<b>|", 9..58)]);
        h.left_out.add(Why::Vendored, "<b>`@someone");
        h.versions[1].left_out.add(Why::Vendored, "<b>`@someone");
        h.not_older.as_mut().unwrap().examples = vec!["<script>`".into(), "@someone".into()];
        let out = h.markdown();
        let bare = crate::markdown::tests::without_code(&out);
        assert!(["<b>", "@someone", "<script>"].iter().all(|w| !bare.contains(w)), "{out}");
    }
}
