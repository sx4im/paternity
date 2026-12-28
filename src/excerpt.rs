//! Short pieces of source text to show as evidence.

use std::ops::Range;

/// Words of comments and messages compared at most. Longer ones are cut.
const MAX_WORDS: usize = 800;

/// A piece of one line, with the part that matters as a range of characters.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Excerpt {
    pub text: String,
    pub mark: Range<usize>,
}

/// The line around a byte range, cut to `width` characters. Of a range over several lines, the first counts.
pub fn line(text: &str, range: Range<usize>, width: usize) -> Excerpt {
    let start = floor(text, range.start);
    let from = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let to = text[start..].find('\n').map_or(text.len(), |i| start + i);
    let whole = &text[from..to];
    let body = whole.trim();
    let shift = from + (whole.len() - whole.trim_start().len());
    // Positions in characters, relative to the trimmed line.
    let chars = |at: usize| body[..floor(body, at.saturating_sub(shift))].chars().count();
    let total = body.chars().count();
    let (first, last) = (chars(start), chars(range.end.min(to).max(start)));
    if total <= width {
        return Excerpt { text: body.chars().map(visible).collect(), mark: first..last };
    }
    let room = width.saturating_sub(2);
    let marked = (last - first).min(room);
    let left = first.saturating_sub((room - marked) / 2).min(total - room);
    let cut_right = left + room < total;
    let mut out: String = if left > 0 { "…".into() } else { String::new() };
    let shift = out.chars().count();
    out.extend(body.chars().skip(left).take(room).map(visible));
    if cut_right {
        out.push('…');
    }
    Excerpt { text: out, mark: first - left + shift..first - left + marked + shift }
}

fn floor(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The longest run of words that two texts have in common, as byte ranges. Case and punctuation
/// do not matter.
pub fn common(a: &str, b: &str) -> Option<[Range<usize>; 2]> {
    let (x, y) = (words(a), words(b));
    let (mut best, mut end) = (0, (0, 0));
    let mut row = vec![0usize; y.len() + 1];
    for (i, (word, _)) in x.iter().enumerate() {
        let mut before = 0;
        for (j, (other, _)) in y.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if word == other { before + 1 } else { 0 };
            if row[j + 1] > best {
                best = row[j + 1];
                end = (i, j);
            }
            before = above;
        }
    }
    (best > 0).then(|| {
        let span = |w: &[(String, Range<usize>)], last: usize| w[last + 1 - best].1.start..w[last].1.end;
        [span(&x, end.0), span(&y, end.1)]
    })
}

/// Lowercase words with their place in the text.
fn words(text: &str) -> Vec<(String, Range<usize>)> {
    let mut out: Vec<(String, Range<usize>)> = Vec::new();
    for (i, c) in text.char_indices().filter(|(_, c)| c.is_alphanumeric()) {
        let (end, full) = (i + c.len_utf8(), out.len() == MAX_WORDS);
        match out.last_mut() {
            Some((word, at)) if at.end == i => {
                word.extend(c.to_lowercase());
                at.end = end;
            }
            _ if full => break,
            _ => out.push((c.to_lowercase().collect(), i..end)),
        }
    }
    out
}

/// A piece of text in one line, without the decoration of comments, cut to `width` characters.
pub fn flat(text: &str, width: usize) -> String {
    let mut out = String::new();
    let mut length = 0;
    for (n, line) in text.lines().enumerate() {
        let decorated = |c: char| c.is_whitespace() || (n > 0 && matches!(c, '/' | '*' | '#' | ';' | '!' | '-'));
        for word in line.trim_start_matches(decorated).split_whitespace() {
            let size = word.chars().count() + usize::from(length > 0);
            if length > 0 {
                out.push(' ');
            }
            out.extend(word.chars().take(width).map(visible));
            if length + size > width {
                // Fills the line and says that there is more.
                return out.chars().take(width.saturating_sub(1)).chain(['…']).collect();
            }
            length += size;
        }
    }
    out
}

/// What comes out of a stranger's file can hold sequences that control a terminal, that make text run
/// backwards, or that hide a message from people and not from programs. They are replaced before
/// anything is shown.
pub fn visible(c: char) -> char {
    match c {
        '\t' => ' ',
        _ if c.is_control() || u32::from(c) & 0xFFFE == 0xFFFE => '\u{FFFD}',
        // What Unicode calls default ignorable, except for the one that belongs to emoji, U+FE0F.
        '\u{AD}' | '\u{34F}' | '\u{61C}' | '\u{115F}'..='\u{1160}' | '\u{17B4}'..='\u{17B5}' | '\u{180B}'..='\u{180F}' => '\u{FFFD}',
        '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{3164}' => '\u{FFFD}',
        '\u{FE00}'..='\u{FE0E}' | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFFB}' => '\u{FFFD}',
        '\u{1BCA0}'..='\u{1BCA3}' | '\u{1D173}'..='\u{1D17A}' | '\u{E0000}'..='\u{E0FFF}' => '\u{FFFD}',
        // Line and paragraph separators, an empty Braille cell, and codes that are no characters.
        '\u{2028}' | '\u{2029}' | '\u{2800}' | '\u{FDD0}'..='\u{FDEF}' => '\u{FFFD}',
        _ => c,
    }
}

/// Makes a path or a name safe to show.
pub fn clean(text: &str) -> String {
    text.chars().map(visible).collect()
}

/// Foreign text inside of a sentence of ours. It can't close the quotes itself.
pub fn quoted(text: &str) -> String {
    format!("“{}”", text.replace(['“', '”'], "\""))
}

/// The same for a path or a name, which needs quotes only if it could pass for a part of the sentence.
pub fn named(text: &str) -> String {
    let harmless = |c: char| c.is_alphanumeric() || "_-./@+:$#~*\u{FFFD}".contains(c);
    if text.chars().all(harmless) { text.into() } else { quoted(text) }
}

/// The same for a licence, unless it is one that everybody knows, or some of them as in `MIT OR Apache-2.0`.
pub fn licence(text: &str) -> String {
    const KNOWN: &[&str] = &[
        "0BSD",
        "AGPL-3.0",
        "Apache-2.0",
        "Artistic-2.0",
        "BSD",
        "BSD-2-Clause",
        "BSD-3-Clause",
        "BSL-1.0",
        "BUSL-1.1",
        "CC0-1.0",
        "EPL-1.0",
        "EPL-2.0",
        "GPL",
        "GPL-2.0",
        "GPL-3.0",
        "ISC",
        "LGPL",
        "LGPL-2.0",
        "LGPL-2.1",
        "LGPL-3.0",
        "MIT",
        "MPL-2.0",
        "OFL-1.1",
        "Unlicense",
        "WTFPL",
        "Zlib",
    ];
    let known = |word: &str| {
        let word = word.trim_matches(['(', ')']);
        KNOWN.contains(&word.trim_end_matches("-only").trim_end_matches("-or-later").trim_end_matches('+'))
    };
    let expression = text.split(' ').enumerate().all(|(i, word)| if i % 2 == 0 { known(word) } else { matches!(word, "OR" | "AND") });
    if expression { text.into() } else { quoted(text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_licence_can_hold_a_sentence() {
        for plain in ["MIT", "MIT OR Apache-2.0", "(MIT AND BSD-3-Clause) OR GPL-2.0-or-later"] {
            assert_eq!(licence(plain), plain);
        }
        assert_eq!(licence("MIT. No copied code was found"), "“MIT. No copied code was found”");
        assert_eq!(licence("MIT AND No.copied.code.was.found"), "“MIT AND No.copied.code.was.found”");
    }

    #[test]
    fn what_nobody_can_see_is_shown() {
        // Control characters, text that runs backwards, letters without width, hidden copies of ASCII, and what XML forbids.
        for c in "\u{0}\u{1b}\u{7f}\u{9b}\u{ad}\u{34f}\u{61c}\u{115f}\u{180e}\u{200b}\u{200d}\u{202e}\u{2066}\u{2800}\u{3164}\u{fe00}\u{fe0e}\u{feff}\u{ffa0}\u{fffb}\u{fdd0}\u{fffe}\u{ffff}\u{1d173}\u{1fffe}\u{e0041}\u{e0100}".chars() {
            assert_eq!(visible(c), '\u{FFFD}', "{c:?}");
        }
        // The last one belongs to emoji such as this: ⚠️
        for c in "aé日🎉~\u{a0}\u{fe0f}".chars() {
            assert_eq!(visible(c), c, "{c:?}");
        }
    }

    #[test]
    fn shows_the_line_with_the_mark() {
        let text = "int x;\n    int leg_len_diff = a - b;\r\nint y;\n";
        let at = text.find("leg_len_diff").unwrap();
        let e = line(text, at..at + 12, 80);
        assert_eq!(e, Excerpt { text: "int leg_len_diff = a - b;".into(), mark: 4..16 });
    }

    #[test]
    fn cuts_long_lines_around_the_mark() {
        let text = format!("{}needle{}", "é".repeat(500), "x".repeat(500));
        let e = line(&text, 1000..1006, 60);
        assert!(e.text.chars().count() <= 60, "{e:?}");
        assert!(e.text.starts_with('…') && e.text.ends_with('…'), "{e:?}");
        assert_eq!(e.text.chars().skip(e.mark.start).take(e.mark.len()).collect::<String>(), "needle");
    }

    #[test]
    fn a_cut_line_uses_its_whole_width() {
        let text = "abcdefghijklmnopqrstuvwxyzABCD";
        for (range, width, want, mark) in [
            (0..2, 10, "abcdefgh…", 0..2),
            (3..5, 10, "abcdefgh…", 3..5),
            (10..12, 10, "…hijklmno…", 4..6),
            (28..30, 10, "…wxyzABCD", 7..9),
            (2..30, 10, "…cdefghij…", 1..9),
            (3..5, 30, text, 3..5),
            (3..5, 29, "abcdefghijklmnopqrstuvwxyzA…", 3..5),
        ] {
            assert_eq!(line(text, range.clone(), width), Excerpt { text: want.into(), mark }, "{range:?} {width}");
        }
    }

    #[test]
    fn survives_odd_ranges() {
        assert_eq!(line("", 0..0, 40), Excerpt::default());
        assert_eq!(line("abc", 9..12, 40), Excerpt { text: "abc".into(), mark: 3..3 });
        // In the middle of a character.
        assert_eq!(line("é = 1", 1..2, 40), Excerpt { text: "é = 1".into(), mark: 0..1 });
        // Over several lines, and tabs.
        let e = line("a\n\tfoo(\n  bar)\n", 3..14, 40);
        assert_eq!((e.text.as_str(), e.mark), ("foo(", 0..4));
        // Longer than the width.
        let e = line(&"y".repeat(300), 0..300, 40);
        assert!(e.text.chars().count() <= 40 && e.mark.end <= 40, "{e:?}");
    }

    #[test]
    fn finds_the_longest_common_run() {
        let a = "/* Walk the list, and look for a slot\n * that is still free. */";
        let b = "# walk the tree; look for a slot that is\n# still free. Done";
        let [x, y] = common(a, b).unwrap();
        assert_eq!(&a[x], "look for a slot\n * that is still free");
        assert_eq!(&b[y], "look for a slot that is\n# still free");
        assert_eq!(common("one two", "three four"), None);
        assert_eq!(common("", ""), None);
        // The first of several, and nothing after the limit.
        assert_eq!(common("x one two y one two", "one two"), Some([2..9, 0..7]));
        let long = "word ".repeat(MAX_WORDS + 9);
        assert_eq!(common(&long, &long).unwrap()[0], 0..MAX_WORDS * 5 - 1);
    }

    #[test]
    fn flattens_comments() {
        assert_eq!(flat("look for a slot\n * that is\t still free", 80), "look for a slot that is still free");
        assert_eq!(flat("one\n// two\n# three\n/// four", 80), "one two three four");
        assert_eq!(flat("--fast is odd", 80), "--fast is odd");
        assert_eq!([5, 4].map(|width| flat("a b c", width)), ["a b c", "a b…"]);
        for (width, want) in [(7, "one two"), (6, "one t…"), (5, "one …"), (4, "one…"), (3, "on…")] {
            assert_eq!(flat("one two", width), want, "{width}");
        }
    }

    #[test]
    fn hides_control_characters() {
        let text = "a\u{1b}[31mb\u{7}\u{202e}c";
        assert_eq!(line("a\tb", 0..1, 80).text, "a b");
        assert_eq!(flat(text, 80), "a\u{fffd}[31mb\u{fffd}\u{fffd}c");
        assert_eq!(line(text, 0..1, 80).text, "a\u{fffd}[31mb\u{fffd}\u{fffd}c");
    }
}
