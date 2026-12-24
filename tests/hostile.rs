//! Whole runs on input that was made to do harm. A repository can hold anything.

mod common;

use common::{Dice, Memory, ORIGINAL, REWRITE, without_code};
use std::fmt::Write;
use std::time::Instant;

/// `n` words that no other project has.
fn word(i: usize) -> String {
    let letters = "bcdfghklmnprstvz".as_bytes();
    let vowels = "aeiou".as_bytes();
    let part = |k: usize| [letters[k % 16], vowels[k / 16 % 5], letters[k / 80 % 16]].map(char::from).iter().collect::<String>();
    format!("{}_{}", part(i % 1280), part(i / 1280 % 1280 + 7))
}

fn many(n: usize, line: impl Fn(usize) -> String) -> String {
    (0..n).fold(String::new(), |mut all, i| {
        let _ = writeln!(all, "{}", line(i));
        all
    })
}

/// Pairs of projects, each about `n` lines or files, that would keep a careless comparison busy for hours.
fn traps(n: usize) -> Vec<(&'static str, Memory)> {
    let one = |path: &str, text: String| vec![(path.to_string(), text)];
    let with_code = |path: &str, text: String| vec![(path.to_string(), text), ("hole.py".into(), REWRITE.into())];
    let both = |a: Vec<(String, String)>, b: Vec<(String, String)>| Memory::default().with("a", a).with("b", b);
    let function = |name: &str| {
        format!("def {name}(x, y):\n    while x < y:\n        x = turn(x)\n        if x == y:\n            return emit(x)\n    return y\n")
    };
    vec![
        (
            "a readme that credits the original in every line",
            both(
                one("a.py", ORIGINAL.into()),
                with_code("README.md", many(n, |i| format!("This part, {}, was ported from a.\n", word(i)))),
            ),
        ),
        (
            "a readme that claims a clean room in every line",
            both(one("a.py", ORIGINAL.into()), with_code("README.md", many(n, |i| format!("{} is a clean room rewrite.\n", word(i))))),
        ),
        ("the same function again and again", {
            let same = many(n / 6, |_| function("spin"));
            both(one("a.py", same.clone()), one("b.py", same))
        }),
        ("functions that differ only in their names", {
            both(one("a.py", many(n / 6, |i| function(&word(i)))), one("b.rb", many(n / 6, |i| function(&word(i + 9)).replace(':', ""))))
        }),
        ("the same words in another sequence", {
            let words = |k: usize| many(n, move |i| format!("# {} {} {}", word(i * k % n), word(i % 97), word(i % 89)));
            both(one("a.py", words(1)), one("b.py", words(7)))
        }),
        (
            "one long comment of one word",
            both(
                one("a.c", format!("int one;\n/* {} */\nint two;", "steiner steiner steiner steiner\n".repeat(n))),
                one("b.c", format!("int one;\n/* {} */\nint two;", "steiner steiner steiner steiner\n".repeat(n))),
            ),
        ),
        (
            "one long line",
            both(
                one("a.js", many(n, |i| format!("f({});", word(i))).replace('\n', " ")),
                one("b.js", many(n, |i| format!("f({});", word(i))).replace('\n', " ")),
            ),
        ),
        ("many small files", {
            let files = |ending: &str| (0..n / 20).map(|i| (format!("src/{}.{ending}", word(i)), ORIGINAL.to_string())).collect::<Vec<_>>();
            both(files("c"), files("h"))
        }),
        ("deep nesting", both(one("a.js", "(function(){".repeat(n)), one("b.js", "[{a:".repeat(n)))),
    ]
}

#[test]
fn time_grows_with_the_input_and_no_faster() {
    for ((name, mut small), (_, mut large)) in traps(3_000).into_iter().zip(traps(24_000)) {
        let time = |m: &mut Memory| {
            let start = Instant::now();
            let o = m.run(&["a", "b", "--json"]);
            // One long line is taken for the work of a tool.
            assert!(o.code == 0 || o.err.contains("There is no source code in"), "{name}: {}", o.err);
            start.elapsed().as_secs_f64()
        };
        let (short, long) = (time(&mut small), time(&mut large));
        eprintln!("{:6.0} ms {:6.0} ms  {name}", short * 1e3, long * 1e3);
        // Eight times the input. Quadratic work would take 64 times as long.
        assert!(long < 0.3 || long < short * 24.0, "{name}: {short:.2} s, then {long:.2} s");
    }
}

/// Text that does something in a terminal, in HTML, in Markdown or in a JSON string, and text that hides.
const NASTY: &[&str] = &[
    "\u{1b}[2J\u{1b}]0;owned\u{7}",
    "\u{1b}]8;;https://evil.example\u{1b}\\here",
    "\u{9b}31m",
    "\r\u{8}\u{8}\u{8}",
    "\u{202e}txet desrever\u{202c}",
    "\u{200b}\u{feff}\u{2066}",
    "</script><script>alert(1)</script>",
    "\"><img src=x onerror=alert(1)>",
    "&#x3c;svg onload=alert(1)&#x3e;",
    "`` ` ``` [x](javascript:alert(1)) ![x](https://evil.example/pixel.png)",
    "| | |\n\n# Heading",
    "\\\"\\u0000\u{1}",
    "{{7*7}} ${7*7} <%= 7*7 %>",
];

#[test]
fn reports_hold_no_control_characters_and_no_markup_of_strangers() {
    for nasty in NASTY {
        let line = nasty.replace('\n', " ");
        // It stands in names of projects and files, in comments, in messages, in a licence and in the readme.
        let old = [
            (
                format!("src/{line}ring.c"),
                format!(
                    "{ORIGINAL}\n/* The vertex {line} splices the ring back together */\nchar *lost = \"steiner {line} vertex was lost\";\n"
                ),
            ),
            ("LICENSE".into(), format!("{line} Licence\n\nCopyright (c) 2020 {nasty}")),
        ];
        let new = [
            (
                format!("{line}/hole.py"),
                format!("{REWRITE}\n# The vertex {line} splices the ring back together\nlost = 'steiner {line} vertex was lost'\n"),
            ),
            ("README.md".into(), format!("A hole finder, ported from ring{line} with {nasty}.")),
        ];
        // Folders have such names too.
        let mut pair =
            Memory::default().with("a", old).with("b", new).called("a", &format!("old{nasty}")).called("b", &format!("new{nasty}"));
        let reports = pair.reports("a", "b");
        assert_eq!(reports.len(), 5, "{nasty:?}: {reports:?}");
        for (kind, text) in reports {
            for c in text.chars() {
                let hidden =
                    c.is_control() && c != '\n' || ('\u{200b}'..='\u{200f}').contains(&c) || ('\u{202a}'..='\u{202e}').contains(&c);
                assert!(!hidden && !('\u{2060}'..='\u{2069}').contains(&c) && c != '\u{feff}', "{kind} holds {c:?} of {nasty:?}");
            }
            if matches!(kind.as_str(), "r.html" | "r.svg") {
                for bad in ["<script", "<img", "onload=alert(1)>", "&#x3c;", "href=\"javascript", "src=x onerror=alert(1)>"] {
                    assert!(!text.contains(bad), "{kind} holds {bad} of {nasty:?}");
                }
            }
            if kind == "r.md" {
                // What strangers wrote stands in code spans, where Markdown means nothing.
                let mut bare = without_code(&text);
                for ours in ["<!-- Made", "<details>", "</details>", "<summary>", "</summary>", "<br>", "<sub>", "</sub>", "<1%"] {
                    bare = bare.replace(ours, "");
                }
                for bad in ["](", "<", "alert", "7*7", "Heading"] {
                    assert!(!bare.contains(bad), "{kind} holds {bad} of {nasty:?} as Markdown: {bare}");
                }
            }
        }
    }
}

/// Damages real files at random. Set `FUZZ` to the number of rounds for a longer run.
#[test]
fn random_damage_never_makes_it_crash() {
    let rounds = std::env::var("FUZZ").ok().and_then(|n| n.parse().ok()).unwrap_or(150);
    let seed = std::env::var("SEED").ok().and_then(|n| n.parse().ok()).unwrap_or(0x9E37_79B9_7F4A_7C15);
    let endings = [
        "c", "py", "js", "ts", "rs", "go", "rb", "java", "cs", "php", "swift", "kt", "lua", "pl", "ex", "hs", "sh", "scala", "dart", "zig",
        "ml", "md", "json", "d.ts", "sql", "r", "jl", "clj", "erl", "f90", "pas", "vue", "html", "css", "yaml", "toml", "lock", "nim", "m",
    ];
    let pieces = [
        "/*",
        "*/",
        "//",
        "#",
        "\"",
        "'",
        "`",
        "\\",
        "\"\"\"",
        "'''",
        "${",
        "#{",
        "{",
        "}",
        "(",
        ")",
        "<<EOF\n",
        "\n",
        "\r\n",
        "é",
        "日本",
        "\u{0}",
        "\u{1b}[",
        "\u{202e}",
        "=begin\n",
        "[[",
        "]]",
        "<script>",
        "|",
        "ported from old",
        "function ",
        "def ",
        "fn ",
        "class ",
        "=> {",
        "@flow",
        "r#\"",
        "0x",
        "%w(",
    ];
    let mut dice = Dice(seed);
    for round in 0..rounds {
        let start = dice.0;
        let mut project = |from: &str| {
            (0..=dice.below(4))
                .map(|i| {
                    let mut bytes = from.as_bytes().to_vec();
                    for _ in 0..dice.below(24) {
                        let at = dice.below(bytes.len() + 1);
                        let end = (at + dice.below(200)).min(bytes.len());
                        match dice.below(6) {
                            0 => bytes.truncate(at),
                            1 => drop(bytes.drain(at..end)),
                            2 => {
                                let part = bytes[at..end].repeat(1 + dice.below(5));
                                bytes.splice(at..at, part);
                            }
                            3 => bytes.splice(at..at, pieces[dice.below(pieces.len())].bytes()).for_each(drop),
                            4 if at < bytes.len() => bytes[at] = u8::try_from(dice.below(256)).unwrap(),
                            _ => bytes.splice(at..at, pieces[dice.below(pieces.len())].repeat(dice.below(60)).into_bytes()).for_each(drop),
                        }
                    }
                    (format!("{}{i}.{}", ["", "src/", "test/", "docs/README"][dice.below(4)], endings[dice.below(endings.len())]), bytes)
                })
                .collect::<Vec<_>>()
        };
        let (old, new) = (project(ORIGINAL), project(REWRITE));
        let run = || Memory::default().with("old", old).with("new", new).reports("old", "new");
        assert!(std::panic::catch_unwind(run).is_ok(), "round {round}, SEED={start}");
    }
}
