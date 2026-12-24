//! Several candidates for the origin of one project, next to each other.

use crate::DISCLAIMER;
use crate::compare::{Comparison, Reason};
use crate::excerpt::flat;
use crate::json::{SCHEMA, Value, verdict_id};
use crate::marks::Kind;
use crate::project::Project;
use crate::report::Report;
use crate::score::Verdict;
use crate::term::{columns, fit, number, pad};
use std::collections::HashMap;
use std::fmt::Write;

/// Names shown for each candidate.
const EXAMPLES: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub name: String,
    pub commit: Option<String>,
    pub score: u8,
    pub verdict: Verdict,
    pub twins: usize,
    /// Markers that it shares with the rewrite.
    pub shared: usize,
    /// Those that no other candidate shares.
    pub alone: usize,
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lineup {
    pub rewrite: String,
    pub commit: Option<String>,
    /// Closest first.
    pub candidates: Vec<Candidate>,
    /// Markers that the rewrite shares with at least one of them.
    pub all: usize,
}

/// Something rare that the rewrite shares with a candidate.
pub struct Mark {
    /// Its identity.
    pub hash: u64,
    /// Its rarity.
    pub bits: f32,
    pub kind: Kind,
    /// How the candidate writes it.
    pub text: String,
}

/// A candidate with its markers, before the others are known.
pub struct Seen {
    pub candidate: Candidate,
    /// Rarest first, without control flow: that would say little to a reader.
    pub marks: Vec<Mark>,
}

impl Seen {
    /// Versions of one project differ in what they document too. When the question is only which of them it was,
    /// a documented name says as much as any other, so `documented` lets those count.
    pub fn new(report: &Report, c: &Comparison, original: &Project, documented: bool) -> Seen {
        let mut marks: Vec<Mark> = c
            .shared
            .iter()
            .filter(|s| s.aside.is_none() || (documented && s.aside == Some(Reason::Documented)))
            .filter(|s| s.kind != Kind::Shape)
            .map(|s| {
                let text = original.files[s.at[0].file as usize].text.get(s.at[0].start as usize..s.at[0].end as usize);
                Mark { hash: s.hash, bits: s.bits, kind: s.kind, text: flat(text.unwrap_or_default(), 40) }
            })
            .collect();
        let length = |m: &Mark| std::cmp::Reverse(m.text.len());
        marks.sort_by(|x, y| y.bits.total_cmp(&x.bits).then(length(x).cmp(&length(y))).then(x.text.cmp(&y.text)).then(x.hash.cmp(&y.hash)));
        let party = &report.parties[0];
        let candidate = Candidate {
            name: party.name.clone(),
            commit: party.commit.clone(),
            score: report.score.value,
            verdict: report.score.verdict,
            twins: report.matches.len(),
            shared: marks.len(),
            alone: 0,
            examples: Vec::new(),
        };
        Seen { candidate, marks }
    }
}

impl Lineup {
    pub fn new(rewrite: String, commit: Option<String>, seen: Vec<Seen>) -> Lineup {
        let mut holders: HashMap<u64, u32> = HashMap::new();
        seen.iter().flat_map(|s| &s.marks).for_each(|m| *holders.entry(m.hash).or_default() += 1);
        let mut candidates: Vec<Candidate> = seen
            .into_iter()
            .map(|s| {
                let alone: Vec<&Mark> = s.marks.iter().filter(|m| holders[&m.hash] == 1).collect();
                let mut examples: Vec<String> = Vec::new();
                for m in alone.iter().filter(|m| matches!(m.kind, Kind::Name | Kind::Title)) {
                    if examples.len() < EXAMPLES && !examples.contains(&m.text) {
                        examples.push(m.text.clone());
                    }
                }
                Candidate { alone: alone.len(), examples, ..s.candidate }
            })
            .collect();
        // All that match have about the same score. The source has most of what the rewrite shares with its relatives.
        let rank = |c: &Candidate| (c.verdict == Verdict::Match, if c.verdict == Verdict::Match { c.shared } else { 0 }, c.score, c.shared);
        candidates.sort_by(|a, b| rank(b).cmp(&rank(a)).then(a.name.cmp(&b.name)));
        Lineup { rewrite, commit, candidates, all: holders.len() }
    }

    /// What the lineup says, in one or two sentences.
    pub fn headline(&self) -> String {
        self.sentence(&str::to_string)
    }

    fn sentence(&self, name: &dyn Fn(&str) -> String) -> String {
        let matching: Vec<&Candidate> = self.candidates.iter().filter(|c| c.verdict == Verdict::Match).collect();
        let partial = self.candidates.iter().any(|c| c.verdict == Verdict::Partial);
        match matching[..] {
            [] if partial => "None of them matches as a whole, but some share files with it. Compare those two alone to see which.".into(),
            [] => "None of them matches.".into(),
            [one] if self.candidates.len() == 1 => format!("{} matches.", name(&one.name)),
            [one] => format!("{} matches, and none of the others does.", name(&one.name)),
            // Relatives share the same things with the rewrite.
            [_, ref rest @ ..] if rest.iter().any(|c| (c.shared - c.alone) * 4 < c.shared) => format!(
                "{} of them match. They have hardly anything in common, so {} may come from {}.",
                number(matching.len()),
                name(&self.rewrite),
                if matching.len() == 2 { "both" } else { "several of them" }
            ),
            [first, second, ..] => {
                let related = format!("{} of them match, so they are probably related to each other.", number(matching.len()));
                // One line that differs is worth a few markers.
                if first.shared >= second.shared + 3 {
                    format!(
                        "{related} The closest is {}: it has {} of the {} markers that {} shares with any of them, and the next has {}. \
                         The source can also be another version or a copy of it.",
                        name(&first.name),
                        number(first.shared),
                        number(self.all),
                        name(&self.rewrite),
                        number(second.shared)
                    )
                } else {
                    format!("{related} The first two are too close to each other to say which one is the source.")
                }
            }
        }
    }

    pub fn text(&self, width: usize) -> String {
        let width = width.clamp(60, 160);
        let mut out = format!("\n  Paternity test: where does {} come from?\n\n", fit(&self.rewrite, width.saturating_sub(40)));
        let name = self.candidates.iter().map(|c| columns(&c.name)).max().unwrap_or(0).min(width / 2);
        let _ =
            writeln!(out, "  {}{}{}{}only with this one", pad("Candidate", name + 3), pad("Score", 23), pad("Twins", 8), pad("Shared", 9));
        for c in &self.candidates {
            let score = if c.verdict == Verdict::TooSmall { String::new() } else { format!("{} ", c.score) };
            let line = format!(
                "  {}{}{}{}{}",
                pad(&fit(&c.name, name), name + 3),
                pad(&format!("{score}{}", c.verdict.title().to_lowercase()), 23),
                pad(&number(c.twins), 8),
                pad(&number(c.shared), 9),
                number(c.alone)
            );
            let _ = writeln!(out, "{}", line.trim_end());
        }
        for c in self.candidates.iter().filter(|c| !c.examples.is_empty()) {
            let _ = writeln!(out, "\n  Only {} has these too:\n    {}", fit(&c.name, width / 2), fit(&c.examples.join(", "), width - 4));
        }
        out.push('\n');
        crate::term::wrap(&self.headline(), width - 4).iter().for_each(|line| _ = writeln!(out, "  {line}"));
        out.push('\n');
        crate::term::wrap(DISCLAIMER, width - 4).iter().for_each(|line| _ = writeln!(out, "  {line}"));
        out
    }

    pub fn markdown(&self) -> String {
        use crate::markdown::code;
        let mut out = format!("<!-- {} -->\n## Where does {} come from?\n\n", crate::MADE_WITH, code(&self.rewrite));
        out.push_str("| Candidate | Score | Verdict | Twins | Shared markers | Only with this one |\n|---|--:|---|--:|--:|--:|\n");
        for c in &self.candidates {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} |",
                code(&c.name),
                if c.verdict == Verdict::TooSmall { String::new() } else { c.score.to_string() },
                c.verdict.title().to_lowercase(),
                number(c.twins),
                number(c.shared),
                number(c.alone)
            );
        }
        for c in self.candidates.iter().filter(|c| !c.examples.is_empty()) {
            let examples: Vec<String> = c.examples.iter().map(|e| code(e)).collect();
            let _ = write!(out, "\nOnly {} has these too: {}\n", code(&c.name), examples.join(", "));
        }
        let _ = write!(out, "\n{}\n\n{DISCLAIMER}\n", self.sentence(&code));
        out
    }

    pub fn json(&self) -> String {
        let text = |t: &str| Value::Text(t.to_string());
        let maybe = |t: &Option<String>| t.as_deref().map_or(Value::Null, text);
        let candidates = self.candidates.iter().map(|c| {
            Value::Map(vec![
                ("name", text(&c.name)),
                ("commit", maybe(&c.commit)),
                ("score", if c.verdict == Verdict::TooSmall { Value::Null } else { Value::Int(u64::from(c.score)) }),
                ("verdict", text(verdict_id(c.verdict))),
                ("twins", Value::Int(c.twins as u64)),
                ("shared", Value::Int(c.shared as u64)),
                ("shared_only_with_this_one", Value::Int(c.alone as u64)),
                ("examples", Value::List(c.examples.iter().map(|e| text(e)).collect())),
            ])
        });
        Value::Map(vec![
            ("paternity", text(env!("CARGO_PKG_VERSION"))),
            ("schema", Value::Int(u64::from(SCHEMA))),
            ("note", text(crate::json::NOTE)),
            ("rewrite", Value::Map(vec![("name", text(&self.rewrite)), ("commit", maybe(&self.commit))])),
            ("meaning", text(&self.headline())),
            ("candidates", Value::List(candidates.collect())),
        ])
        .pretty()
            + "\n"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(name: &str, score: u8, marks: &[&str]) -> Seen {
        let verdict = if score >= 80 { Verdict::Match } else { Verdict::NoMatch };
        let candidate =
            Candidate { name: name.into(), commit: None, score, verdict, twins: 7, shared: marks.len(), alone: 0, examples: vec![] };
        let mark = |m: &&str| Mark { hash: crate::marks::hash(Kind::Name, m), bits: 11.0, kind: Kind::Name, text: m.to_string() };
        Seen { candidate, marks: marks.iter().map(mark).collect() }
    }

    fn words(from: usize, to: usize) -> Vec<String> {
        (from..to).map(|i| format!("word_{}", char::from(b'a' + i as u8))).collect()
    }

    fn lineup(list: &[(&str, u8, std::ops::Range<usize>)]) -> Lineup {
        let list: Vec<(&str, u8, Vec<String>)> = list.iter().map(|(n, s, r)| (*n, *s, words(r.start, r.end))).collect();
        let seen = list.iter().map(|(n, s, w)| seen(n, *s, &w.iter().map(String::as_str).collect::<Vec<_>>())).collect();
        Lineup::new("the/rewrite".into(), Some("0123456789".into()), seen)
    }

    #[test]
    fn the_source_shares_what_its_relatives_do_not() {
        // The parent has all of it, a sibling only a part.
        let l = lineup(&[("a/sibling", 99, 0..8), ("a/parent", 99, 0..24), ("b/stranger", 1, 0..0)]);
        let names: Vec<_> = l.candidates.iter().map(|c| (c.name.as_str(), c.alone)).collect();
        assert_eq!(names, [("a/parent", 16), ("a/sibling", 0), ("b/stranger", 0)]);
        assert_eq!(l.candidates[0].examples.len(), EXAMPLES);
        assert!(l.headline().contains("The closest is a/parent: it has 24 of the 24 markers"), "{}", l.headline());
    }

    #[test]
    fn two_sources_need_not_be_related() {
        let l = lineup(&[("a/parser", 99, 0..14), ("b/printer", 99, 14..24)]);
        let text = l.headline();
        assert!(text.starts_with("2 of them match. They have hardly anything in common, so"), "{text}");
        assert!(text.contains("the/rewrite may come from both") && !text.contains("related"), "{text}");
    }

    #[test]
    fn says_so_when_it_can_not_tell() {
        let l = lineup(&[("a/one", 99, 0..12), ("a/two", 97, 2..14)]);
        assert!(l.headline().ends_with("too close to each other to say which one is the source."), "{}", l.headline());
        // Three markers are enough of a difference, two are not.
        assert!(lineup(&[("a/one", 99, 0..12), ("a/two", 97, 0..14)]).headline().contains("too close"));
        assert!(lineup(&[("a/one", 99, 0..12), ("a/two", 97, 0..15)]).headline().contains("The closest is a/two"));
        assert_eq!(lineup(&[("a/one", 99, 0..12), ("a/two", 3, 0..1)]).headline(), "a/one matches, and none of the others does.");
        assert_eq!(lineup(&[("a/one", 9, 0..2), ("a/two", 3, 0..1)]).headline(), "None of them matches.");
    }

    #[test]
    fn without_a_match_the_highest_score_comes_first() {
        let l = lineup(&[("a/one", 3, 0..9), ("a/two", 12, 0..2)]);
        assert_eq!(l.candidates.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["a/two", "a/one"]);
    }

    #[test]
    fn every_form_shows_every_candidate() {
        let l = lineup(&[("a/sibling", 99, 0..8), ("a/parent", 99, 0..24), ("b/stranger", 1, 0..0)]);
        for out in [l.text(80), l.markdown(), l.json()] {
            assert!(["a/parent", "a/sibling", "b/stranger", "the/rewrite", "word_i"].iter().all(|n| out.contains(n)), "{out}");
            assert!(crate::session::STARTS.iter().any(|s| out.starts_with(s)), "{out}");
        }
        assert!(l.text(80).lines().all(|line| columns(line) <= 80), "{}", l.text(80));
        assert!(l.markdown().contains("closest is `a/parent`: it has 24 of the 24 markers that `the/rewrite` shares"), "{}", l.markdown());
    }

    #[test]
    fn names_of_strangers_stay_in_code_spans() {
        let l = lineup(&[("a/`x`<b>|", 99, 0..12), ("@someone/two", 3, 0..1)]);
        let out = l.markdown();
        // Nothing foreign is outside of a code span, so nothing links, mentions or breaks the table.
        let bare = crate::markdown::tests::without_code(&out);
        assert!(["<b>", "@someone", "word_"].iter().all(|w| !bare.contains(w)), "{out}");
        assert!(out.lines().filter(|l| l.starts_with("| `")).all(|l| l.replace("\\|", "").matches('|').count() == 7), "{out}");
    }
}
