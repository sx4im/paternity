//! The wording of messages and comments, reduced to words that survive a port.

/// Splits a string literal into phrases. Placeholders separate phrases, because one
/// language writes `"no " + name + " here"` where another writes `"no {} here"`.
pub fn from_string(raw: &str) -> Vec<Vec<String>> {
    let c: Vec<char> = raw.chars().collect();
    let mut out = Words::default();
    let mut i = 0;
    while i < c.len() {
        let next = c.get(i + 1).copied().unwrap_or(' ');
        let skip = match c[i] {
            '\\' => match next {
                '\'' | '"' | '`' => {
                    out.push(next);
                    i += 2;
                    continue;
                }
                '(' => closing(&c, i + 1, '(', ')'),
                _ => {
                    out.gap();
                    i = after_escape(&c, i);
                    continue;
                }
            },
            '$' | '#' if next == '{' => closing(&c, i + 1, '{', '}'),
            '$' if next.is_alphabetic() || next == '_' => {
                Some((i + 1..c.len()).find(|&j| !(c[j].is_alphanumeric() || c[j] == '_')).unwrap_or(c.len()))
            }
            '{' => closing(&c, i, '{', '}').filter(|&end| c[i + 1..end - 1].iter().all(|x| !x.is_whitespace() && !matches!(x, '"' | '\''))),
            '%' => after_printf(&c, i),
            _ => None,
        };
        match skip {
            Some(end) => {
                out.cut();
                i = end;
            }
            None => {
                out.push(c[i]);
                i += 1;
            }
        }
    }
    out.cut();
    out.phrases
}

/// The words of a comment, without decoration and links.
pub fn from_comment(raw: &str) -> Vec<String> {
    let mut out = Words::default();
    for part in raw.split_inclusive(char::is_whitespace).filter(|p| !p.contains("://")) {
        part.chars().for_each(|c| out.push(c));
    }
    out.cut();
    out.phrases.pop().unwrap_or_default()
}

/// Collects words into phrases.
#[derive(Default)]
struct Words {
    word: String,
    phrase: Vec<String>,
    phrases: Vec<Vec<String>>,
}

impl Words {
    fn push(&mut self, c: char) {
        // Chinese and Japanese do not put spaces between words.
        if matches!(c, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}') {
            self.gap();
            self.word.push(c);
            self.gap();
        } else if c.is_alphanumeric() {
            self.word.extend(c.to_lowercase());
        } else if matches!(c, '\'' | '’') && !self.word.is_empty() {
            self.word.push('\'');
        } else {
            self.gap();
        }
    }

    fn gap(&mut self) {
        let end = self.word.trim_end_matches('\'').len();
        self.word.truncate(end);
        if !self.word.is_empty() {
            self.phrase.push(std::mem::take(&mut self.word));
        }
    }

    fn cut(&mut self) {
        self.gap();
        if !self.phrase.is_empty() {
            self.phrases.push(std::mem::take(&mut self.phrase));
        }
    }
}

/// The position after the bracket that closes the one at `open`, if it is near.
fn closing(c: &[char], open: usize, left: char, right: char) -> Option<usize> {
    let mut depth = 0;
    for (i, &x) in c.iter().enumerate().skip(open).take(60) {
        if x == left {
            depth += 1;
        } else if x == right {
            depth -= 1;
            if depth == 0 {
                return Some(i + 1);
            }
        }
    }
    None
}

/// The position after the escape sequence at `i`, which is not a quote.
fn after_escape(c: &[char], i: usize) -> usize {
    let hex = |from: usize, max: usize| {
        let mut j = from;
        while j < c.len() && j < from + max && c[j].is_ascii_hexdigit() {
            j += 1;
        }
        j
    };
    match c.get(i + 1) {
        Some('x') => hex(i + 2, 2),
        Some('u') if c.get(i + 2) == Some(&'{') => closing(c, i + 2, '{', '}').unwrap_or(i + 3),
        Some('u') => hex(i + 2, 4),
        Some('U') => hex(i + 2, 8),
        Some(_) => i + 2,
        None => i + 1,
    }
}

/// The position after a printf conversion such as `%-10.3f` or `%(count)d`.
fn after_printf(c: &[char], i: usize) -> Option<usize> {
    let mut j = i + 1;
    if c.get(j) == Some(&'(') {
        j = closing(c, j, '(', ')')?;
    }
    while j < c.len() && j < i + 40 && matches!(c[j], '-' | '+' | '#' | '*' | '.' | '\'' | '0'..='9' | 'h' | 'l' | 'L' | 'q' | 'j' | 'z') {
        j += 1;
    }
    matches!(
        c.get(j)?,
        'd' | 'i'
            | 'o'
            | 'u'
            | 'x'
            | 'X'
            | 'e'
            | 'E'
            | 'f'
            | 'F'
            | 'g'
            | 'G'
            | 'c'
            | 'r'
            | 's'
            | 'S'
            | 'a'
            | 'A'
            | 'p'
            | 'v'
            | '@'
            | 't'
            | 'T'
            | 'q'
            | 'U'
    )
    .then_some(j + 1)
}

/// Is this a list of keywords and not a sentence? Nobody writes a long sentence without small words.
pub fn is_word_list(words: &[String]) -> bool {
    const SMALL: [&str; 12] = ["the", "a", "an", "to", "of", "be", "are", "was", "been", "must", "should", "cannot"];
    words.len() >= 16 && words.iter().filter(|w| SMALL.contains(&w.as_str())).count() * 16 < words.len()
}

/// Is this the text of a licence or a copyright line?
pub fn is_licence(words: &[String]) -> bool {
    const PHRASES: &[&[&str]] = &[
        &["copyright"],
        &["spdx", "license", "identifier"],
        &["permission", "is", "hereby", "granted"],
        &["permission", "to", "use", "copy"],
        &["licensed", "under"],
        &["redistribution", "and", "use", "in", "source"],
        &["all", "rights", "reserved"],
        &["without", "warranty"],
        &["is", "free", "software"],
        &["subject", "to", "the", "terms", "of"],
        &["general", "public", "license"],
        &["license", "that", "can", "be", "found"],
        &["conditions", "of", "any", "kind"],
        &["provided", "as", "is"],
        &["see", "the", "license"],
        &["see", "license"],
    ];
    (0..words.len()).any(|i| PHRASES.iter().any(|p| words[i..].iter().take(p.len()).eq(*p)))
}

/// Picks fingerprints of a long text so that two texts that share a run of nine words
/// share at least one fingerprint. Each is the position of a run of six words.
pub fn winnow(hashes: &[u64]) -> Vec<usize> {
    const WINDOW: usize = 4;
    let mut picks: Vec<usize> = Vec::new();
    for from in 0..hashes.len().saturating_sub(WINDOW - 1).max(usize::from(!hashes.is_empty())) {
        let window = from..hashes.len().min(from + WINDOW);
        let best = window.rev().min_by_key(|&i| hashes[i]).unwrap_or(from);
        if picks.last() != Some(&best) {
            picks.push(best);
        }
    }
    picks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phrases(raw: &str) -> Vec<String> {
        from_string(raw).iter().map(|p| p.join(" ")).collect()
    }

    #[test]
    fn format_strings_of_every_language_agree() {
        for raw in [
            "Expected %s but found %d items",
            "Expected {} but found {} items",
            "Expected {0} but found {1:?} items",
            "Expected ${name} but found ${list.length} items",
            "Expected #{name} but found #{n} items",
            "Expected \\(name) but found \\(n) items",
            "Expected $name but found $n items",
            "Expected %-10.3f but found %(count)d items",
            "expected {name!r} but FOUND {n:>5}  items\\n",
        ] {
            assert_eq!(phrases(raw), ["expected", "but found", "items"], "{raw}");
        }
    }

    #[test]
    fn escapes_do_not_become_words() {
        assert_eq!(phrases("line one\\nline two\\t\\x41\\u0042 \\u{1F600} end"), ["line one line two end"]);
        assert_eq!(phrases("don\\'t say \\\"hi\\\""), ["don't say hi"]);
        assert_eq!(phrases("100% sure"), ["100 sure"]);
        assert_eq!(phrases("a \\\\n b"), ["a n b"]);
    }

    /// What follows a placeholder or an escape directly is still text.
    #[test]
    fn placeholders_and_escapes_end_where_they_end() {
        for (raw, want) in [
            ("a\\x41bed", "a bed"),
            ("a\\u0042bed", "a bed"),
            ("a\\U0001F600bed", "a bed"),
            ("a\\u{1F600}bed", "a bed"),
            ("a\\u{bed", "a bed"),
            ("a\\nbed", "a bed"),
            ("a\\x4", "a"),
            ("a\\", "a"),
            ("a\\(f(x))b", "a|b"),
            ("a\\(f(x)", "a f x"),
            ("a${f({})}b", "a|b"),
            ("a#{f({})}b", "a|b"),
            ("a${f", "a f"),
            ("a${x + y}b", "a|b"),
            ("#{x + y}b", "b"),
            ("\\(x + y)b", "b"),
            ("a$f_1.b", "a|b"),
            ("a$_f b", "a|b"),
            ("a$f", "a"),
            ("costs $5 more", "costs 5 more"),
            ("a # b", "a b"),
            ("a{}b", "a|b"),
            ("a{{x}}b", "a|b"),
            ("{\"a\": 1}", "a 1"),
            ("{it's}", "it's"),
            ("{a b}", "a b"),
            ("a%db", "a|b"),
            ("a%(n)sb", "a|b"),
            ("a%(n", "a n"),
            ("a%5", "a 5"),
            ("a%%b", "a b"),
        ] {
            assert_eq!(phrases(raw).join("|"), want, "{raw}");
        }
        // A bracket that closes far away belongs to something else.
        let far = |n: usize| format!("a ${{{}}} b", "x".repeat(n));
        assert_eq!((phrases(&far(58)).len(), phrases(&far(59)).len()), (2, 1));
    }

    #[test]
    fn comments_lose_their_decoration() {
        assert_eq!(from_comment("*\n * Chop the trailing\n * hashtags.\n ").join(" "), "chop the trailing hashtags");
        assert_eq!(from_comment("/ <summary>Reads `x`.</summary>").join(" "), "summary reads x summary");
    }

    #[test]
    fn licences_are_recognised() {
        let words = |s: &str| from_comment(s);
        assert!(is_licence(&words("Copyright (c) 2014, John")));
        assert!(is_licence(&words("Permission is hereby granted, free of charge, to any person")));
        assert!(is_licence(&words("Licensed under the Apache License, Version 2.0")));
        assert!(is_licence(&words("SPDX-License-Identifier: MIT")));
        assert!(is_licence(&words("This Source Code Form is subject to the terms of the Mozilla Public License")));
        assert!(!is_licence(&words("Parse a link label, up to 1000 characters")));
    }

    #[test]
    fn winnowing_always_catches_a_long_shared_run() {
        let a: Vec<u64> = (0..200).map(|i| crate::marks::hash(crate::marks::Kind::Text, &i.to_string())).collect();
        // Any four hashes in a row (nine words) must contain a chosen one.
        let picks = winnow(&a);
        for from in 0..a.len() - 4 {
            assert!(picks.iter().any(|&p| (from..from + 4).contains(&p)), "{from}");
        }
        assert!(picks.len() < a.len() * 6 / 10, "{}", picks.len());
        assert_eq!(winnow(&a[..2]).len(), 1);
        assert!(winnow(&[]).is_empty());
    }
}
