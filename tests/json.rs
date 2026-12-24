//! Other programs build on `docs/JSON.md`, so it has to name everything that they can meet.

mod common;

use common::{Memory, ORIGINAL, REWRITE};
use std::collections::BTreeSet;

#[test]
fn every_field_is_described() {
    // The package on crates.io comes without documentation.
    let Ok(page) = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/JSON.md")) else { return };
    let files = |files: &[(&str, &str)]| files.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect::<Vec<_>>();
    let old =
        [("ring.c", ORIGINAL), ("LICENSE", "Copyright (c) 2019 Olga Original\n"), ("README.md", "hole is a port of ring to Python.\n")];
    let new = [
        ("hole.py", REWRITE),
        ("README.md", "# hole\n\nThis is a port of ring. It is a clean-room implementation.\n"),
        ("vendor/earcut.py", REWRITE),
    ];
    let mut projects = Memory::default().with("a/ring", files(&old)).with("a/hole", files(&new));
    // An older version lacks something, and an even older one has no code at all.
    let older = ORIGINAL.replace("splice", "merge");
    for (version, code) in [("v1.0", ""), ("v1.1", older.as_str()), ("v2.0", ORIGINAL)] {
        projects = projects.with(&format!("a/ring@{version}"), files(&[("ring.c", code)]));
    }
    let mut fields = BTreeSet::new();
    for args in [["a/ring", "a/hole"].as_slice(), &["who", "a/hole", "a/ring", "a/ring@v1.1"], &["when", "a/hole", "a/ring"]] {
        let outcome = projects.run(&[args, &["--json"]].concat());
        assert_eq!((outcome.code, outcome.err.as_str()), (0, ""), "{args:?}");
        fields.extend(outcome.out.lines().filter_map(|l| Some(l.trim_start().strip_prefix('"')?.split_once("\": ")?.0.to_string())));
    }
    for rare in ["kept_in_rewrite", "denied", "also_in_popular_projects", "likeness", "reason", "than"] {
        assert!(fields.contains(rare), "these projects should make it write {rare}: {fields:?}");
    }
    fields.retain(|f| !page.contains(&format!("`{f}`")));
    assert!(fields.is_empty(), "docs/JSON.md says nothing about {fields:?}");
}
