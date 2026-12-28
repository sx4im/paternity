//! Every kind of report, letter by letter, for one port with everything that a report can mention.
//!
//! After a change on purpose, write the files again and read what is different:
//! `UPDATE=1 cargo test --test reports && git diff tests/fixtures/reports`

mod common;

use common::{Memory, ORIGINAL, REWRITE};
use std::path::Path;

const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/reports");

fn files(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files.iter().map(|(path, text)| (path.to_string(), text.to_string())).collect()
}

fn projects() -> Memory {
    let mit = "MIT License\n\nCopyright (c) 2019 Olga Original\n\nPermission is hereby granted, free of charge, to any person\n";
    let ring = [
        ("ring.c", ORIGINAL),
        ("list.c", include_str!("fixtures/reports/list.c")),
        ("LICENSE", mit),
        ("README.md", "# ring\n\nThe function `find_leftmost` returns NULL if there is none.\n"),
        ("tests/ring.c", ORIGINAL),
    ];
    let hole = [
        ("hole.py", REWRITE),
        ("linked.py", include_str!("fixtures/reports/linked.py")),
        ("README.md", "# hole\n\nThis is a port of ring to Python. It is a clean-room implementation.\n"),
        ("vendor/earcut.py", REWRITE),
        ("build/hole.py", REWRITE),
    ];
    let mut projects = Memory::default().with("a/ring", files(&ring)).with("a/hole", files(&hole));
    for (version, text) in [("v1.0", ORIGINAL.replace("splice", "merge")), ("v2.0", ORIGINAL.into())] {
        projects = projects.with(&format!("a/ring@{version}"), files(&[("ring.c", &text)]));
    }
    projects
}

#[test]
fn reports_stay_as_they_are() {
    let mut projects = projects();
    let mut found: Vec<(String, String)> = projects.reports("a/ring", "a/hole").into_iter().collect();
    for command in [["who", "a/hole", "a/ring", "a/ring@v1.0"], ["when", "a/hole", "a/ring", ""]] {
        for option in ["--color", "--md", "--json"] {
            let args: Vec<&str> = command.into_iter().filter(|a| !a.is_empty()).chain([option]).collect();
            found.push((format!("{}{}", command[0], option.replace("--color", ".txt").replace("--", ".")), projects.run(&args).out));
        }
    }
    let update = std::env::var_os("UPDATE").is_some();
    for (name, text) in found {
        // The style sheet and the fonts are the same in every page.
        let text = text.find("<main>").map_or(text.as_str(), |start| &text[start..]);
        let path = Path::new(FOLDER).join(name);
        if update {
            std::fs::write(&path, text).unwrap();
            continue;
        }
        let known = std::fs::read_to_string(&path).unwrap();
        let line = known.lines().zip(text.lines()).position(|(old, new)| old != new);
        assert!(known == text, "{} is different in line {:?}. The top of this file says what to do.", path.display(), line.map(|n| n + 1));
    }
}
