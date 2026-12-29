//! The report as GitHub Markdown, for a comment or a job summary.
//!
//! Text from the projects always goes into code spans. Outside of them GitHub would turn
//! `@name` and `#12` into notifications and links, and HTML into HTML.

use crate::report::{LEFT_OUT, Match, Party, Report, Spot, Topic};
use crate::score::Verdict;
use crate::term::{number, odds, percent, some};

pub fn render(r: &Report) -> String {
    let mut out = format!("<!-- {} -->\n", crate::MADE_WITH);
    let mut line = |text: &str| {
        out.push_str(text);
        out.push('\n');
    };
    let verdict = r.score.verdict.title().to_lowercase();
    let score = if r.score.verdict == Verdict::TooSmall { String::new() } else { format!(", score {} of 99", r.score.value) };
    line(&format!("## Paternity test: {verdict}{score}\n"));
    for p in &r.parties {
        line(&format!("- {} {}", code(&p.name), describe(p)));
    }
    line(&format!("\n{}\n", r.headline()));
    let left_out = r.parties.iter().filter_map(|p| p.left_out.line(&p.name, &code));
    if r.score.verdict == Verdict::TooSmall {
        left_out.for_each(|text| line(&format!("{text}\n")));
        line(&format!("<sub>{}</sub>", crate::DISCLAIMER));
        return out;
    }

    line("| What both have | Shared | Usual in ports | If independent | Odds |");
    line("|---|---|---|---|---|");
    for row in &r.rows {
        let c = row.count;
        if c.of == 0 {
            line(&format!("| {} | none to compare | | | |", row.locus.label()));
            continue;
        }
        let range = |r: [f32; 2]| format!("{} to {}", percent(r[0]).trim_end_matches('%'), percent(r[1]));
        let part = percent(100.0 * c.shared as f32 / c.of as f32);
        let count = format!("{} of {} ({part})", number(c.shared as usize), number(c.of as usize));
        line(&format!("| {} | {count} | {} | {} | {} |", row.locus.label(), range(row.ports), range(row.others), odds(row.index)));
    }
    line("");

    let folded = |line: &mut dyn FnMut(&str), title: &str, total: usize, shown: usize, rows: Vec<String>| {
        if rows.is_empty() {
            return;
        }
        line(&format!("<details><summary>{title} ({})</summary>\n", number(total)));
        rows.iter().for_each(|row| line(row));
        if total > shown {
            line(&format!("\nand {} more", number(total - shown)));
        }
        line("\n</details>\n");
    };
    let place = |s: &Spot| code(&format!("{}:{}", s.path, s.line));
    let spot = |s: &Spot| cell(&format!("{}:{}", s.path, s.line));
    let table = |heads: &str| vec![heads.to_string(), "|---|---|---|---|".to_string()];

    let strong: Vec<_> = r.files.iter().filter(|f| f.strong).take(ROWS).collect();
    if r.score.verdict == Verdict::Partial {
        line("Files that share code:\n");
        for f in strong {
            let same = if f.same { ", the same file" } else { "" };
            line(&format!("- {} and {}, {} of {} markers{same}", code(&f.paths[0]), code(&f.paths[1]), f.count.shared, f.count.of));
        }
        line("");
    }
    for e in &r.exhibits {
        let items = e.items.iter().take(ROWS);
        let rows: Vec<String> = match e.topic {
            Topic::Names | Topic::Numbers => {
                let mut rows = table("| Original | Rewrite | Where in the original | Where in the rewrite |");
                rows.extend(
                    items.map(|i| format!("| {} | {} | {} | {} |", cell(&i.text[0]), cell(&i.text[1]), spot(&i.at[0]), spot(&i.at[1]))),
                );
                rows
            }
            _ => items.map(|i| format!("- {}<br>{} and {}", code(&i.text[0]), place(&i.at[0]), place(&i.at[1]))).collect(),
        };
        folded(&mut line, e.topic.title(), e.total, e.items.len().min(ROWS), rows);
    }
    if r.matches.len() > 1 {
        let mut rows = table("| Original | Rewrite | Where in the original | Where in the rewrite |");
        let at = |n: usize, m: &Match| cell(&format!("{}:{}", r.tracks[n][m.files[n] as usize].path, m.lines[n]));
        rows.extend(
            r.matches.iter().take(ROWS).map(|m| format!("| {} | {} | {} | {} |", cell(&m.names[0]), cell(&m.names[1]), at(0, m), at(1, m))),
        );
        folded(&mut line, "The same functions, in the order of the original", r.matches.len(), r.matches.len().min(ROWS), rows);
    }

    let d = &r.defence;
    let related = r.score.verdict != Verdict::NoMatch;
    line("### For the defence\n");
    for (n, credits) in [(1, &d.credits[1]), (0, &d.credits[0])] {
        for c in credits.iter().take(3) {
            let (who, whom) = (code(&r.parties[n].name), code(&r.parties[1 - n].name));
            line(&format!("- {who} says about {whom}: {} ({})", code(&c.text), code(&format!("{}:{}", c.path, c.line))));
        }
    }
    if let Some(place) = d.imported.as_ref().filter(|_| related) {
        line(&format!("- {} imports {} in {}.", code(&r.parties[1].name), code(&r.parties[0].name), code(place)));
    } else if d.credits[1].is_empty() && related {
        let (who, whom) = (code(&r.parties[1].name), code(&r.parties[0].name));
        line(&match &d.named {
            Some(place) => {
                format!("- {who} names {whom} in {}, but no sentence was found that says what the code owes to it.", code(place))
            }
            None => format!("- {who} does not name {whom} in its documentation, manifests or comments."),
        });
    }
    let licence = |n: usize| r.parties[n].licence.as_deref().map_or("no licence found".to_string(), code);
    line(&format!("- Licences: {} for the original, {} for the rewrite.", licence(0), licence(1)));
    for (text, kept) in d.copyrights.iter().take(if related { 3 } else { 0 }) {
        line(&format!("- {} {} in the rewrite.", code(text), if *kept { "is also" } else { "is not" }));
    }
    for a in &d.aside {
        let examples: Vec<String> = a.examples.iter().map(|e| code(e)).collect();
        let examples = if examples.is_empty() { String::new() } else { format!(": {}", examples.join(", ")) };
        line(&format!("- {} shared but not counted, because {}{examples}", number(a.count), a.reason.label()));
    }
    left_out.for_each(|text| line(&format!("- {text}")));
    if r.trimmed {
        line(&format!("- {LEFT_OUT}"));
    }
    line("");
    line(&format!("<sub>{}</sub>", crate::DISCLAIMER));
    out
}

/// Rows shown of each table.
const ROWS: usize = 20;

fn describe(p: &Party) -> String {
    let languages: Vec<&str> = p.languages.iter().take(3).map(|l| l.0).collect();
    let lines: usize = p.languages.iter().map(|l| l.1).sum();
    let commit = p.commit.as_deref().map_or(String::new(), |c| format!(", commit {}", code(&c.chars().take(7).collect::<String>())));
    format!("({}, {}{commit})", languages.join(", "), some(lines, "line"))
}

/// A code span in a table. Only there GitHub takes the backslash away again.
pub fn cell(text: &str) -> String {
    code(text).replace('|', "\\|")
}

/// A code span that shows a text as it is.
pub fn code(text: &str) -> String {
    let mut text = text.replace(['\n', '\r'], " ");
    if text.trim().is_empty() {
        return String::new();
    }
    let mut longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    // GitHub takes a fence of more than 80 for text, and then the rest is no code either.
    if longest > 10 {
        text = text.replace('`', "'");
        longest = 0;
    }
    let fence = "`".repeat(longest + 1);
    let space = if text.starts_with('`') || text.ends_with('`') { " " } else { "" };
    format!("{fence}{space}{text}{space}{fence}")
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::left_out::Why;
    use crate::report::tests::example;

    /// A text without its code spans.
    pub fn without_code(text: &str) -> String {
        let mut bare = String::new();
        let mut rest = text;
        while let Some(at) = rest.find('`') {
            bare.push_str(&rest[..at]);
            let fence: String = rest[at..].chars().take_while(|c| *c == '`').collect();
            let inside = &rest[at + fence.len()..];
            let mut end = 0;
            loop {
                let next = inside[end..].find(&fence).expect("an open code span") + end;
                let run = inside[next..].chars().take_while(|c| *c == '`').count();
                if run == fence.len() {
                    rest = &inside[next + run..];
                    break;
                }
                end = next + run;
            }
        }
        bare.push_str(rest);
        bare
    }

    #[test]
    fn code_spans_hold_anything() {
        assert_eq!(code("a_b"), "`a_b`");
        assert_eq!(code("a`b"), "``a`b``");
        assert_eq!(code("`x``"), "``` `x`` ```");
        assert_eq!(code("a|b"), "`a|b`");
        assert_eq!(cell("a|b"), "`a\\|b`");
        assert_eq!(code("two\nlines"), "`two lines`");
        assert_eq!(code(&("`".repeat(80) + "x")), format!("`{}x`", "'".repeat(80)));
        assert_eq!(code(""), "");
        // A span of only spaces would lose one on each side.
        assert_eq!(code(" "), "");
    }

    #[test]
    fn shows_the_result() {
        let text = render(&example());
        for part in [
            "Made with paternity",
            "## Paternity test: match",
            "score 99 of 99",
            "`ada/ring`",
            "| Rare names | 15 of 17 (88%) |",
            "| `best_so_far` | `bestSoFar` | `src/ring.c:3` | `ring/hole.py:5` |",
            "`Find the hole vertex that is furthest to the left`",
            "`A clean-room implementation, not derived from ring.`",
            "isn't legal advice",
        ] {
            assert!(text.contains(part), "{part} is missing in\n{text}");
        }
        assert_eq!(text.matches("<details>").count(), text.matches("</details>").count());
    }

    #[test]
    fn nothing_foreign_stands_outside_of_code() {
        let mut r = example();
        let evil = "@torvalds </details><img src=x> [x](javascript:1) #12 | `";
        r.parties[0].name = evil.into();
        r.parties[1].licence = Some(evil.into());
        for e in &mut r.exhibits {
            for i in &mut e.items {
                i.text = [evil.into(), evil.into()];
                i.at[0].path = evil.into();
            }
        }
        r.defence.credits[1][0].text = evil.into();
        r.defence.credits[1][0].path = evil.into();
        r.defence.copyrights[0].0 = evil.into();
        r.defence.imported = Some(evil.into());
        r.defence.aside[0].examples = vec![evil.into()];
        r.parties[1].left_out.add(Why::Vendored, evil);
        let text = render(&r);
        // Without the code spans nothing of it is left.
        let bare = without_code(&text);
        for bad in ["@torvalds", "<img", "javascript", "#12"] {
            assert!(!bare.contains(bad), "{bad} in\n{bare}");
        }
        assert!(bare.contains("imports"), "{bare}");
        // Each row of a table still has its number of cells.
        for line in text.lines().filter(|l| l.starts_with("| ``")) {
            assert_eq!(line.replace("\\|", "").matches('|').count(), 5, "{line}");
        }
    }

    #[test]
    fn every_verdict_renders() {
        for v in [Verdict::Match, Verdict::Partial, Verdict::Inconclusive, Verdict::NoMatch, Verdict::TooSmall] {
            let mut r = example();
            r.score.verdict = v;
            assert!(render(&r).to_lowercase().contains(&v.title().to_lowercase()));
        }
    }
}
