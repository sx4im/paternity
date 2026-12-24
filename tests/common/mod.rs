//! Projects that exist only in memory, for the tests of whole runs.

#![allow(dead_code, reason = "each test uses a part of this")]

use paternity::session::{Host, Opened, Outcome, Terminal, run_now};
use paternity::source::Source;
use std::collections::BTreeMap;

pub const ORIGINAL: &str = include_str!("../fixtures/original/ring.c");
pub const REWRITE: &str = include_str!("../fixtures/rewrite/hole.py");

type Files = Vec<(String, Vec<u8>)>;

#[derive(Default)]
pub struct Memory {
    projects: BTreeMap<String, Files>,
    /// What a project is called, if it is not the text that it was asked for with.
    names: BTreeMap<String, String>,
    open: Files,
    pub written: BTreeMap<String, String>,
}

impl Host for Memory {
    async fn open(&mut self, source: &Source, _: u64) -> Result<Opened, String> {
        self.open = self.projects.get(&source.text).cloned().ok_or(format!("There is no folder {}.", source.text))?;
        let files = self.open.iter().map(|(p, b)| (p.clone(), b.len() as u64)).collect();
        let name = self.names.get(&source.text).unwrap_or(&source.text).clone();
        Ok(Opened { fetched: source.remote.is_some(), name, commit: None, files })
    }
    async fn read(&mut self, files: &[usize]) -> Result<Vec<Option<Vec<u8>>>, String> {
        Ok(files.iter().map(|i| Some(self.open[*i].1.clone())).collect())
    }
    async fn write(&mut self, file: &str, bytes: &[u8]) -> Result<(), String> {
        self.written.insert(file.into(), String::from_utf8(bytes.to_vec()).expect("a report is text"));
        Ok(())
    }
    async fn tags(&mut self, source: &Source) -> Result<Vec<String>, String> {
        let start = format!("{}@", source.text);
        Ok(self.projects.keys().filter_map(|k| k.strip_prefix(&start)).map(String::from).collect())
    }
}

impl Memory {
    pub fn with<B: Into<Vec<u8>>>(mut self, name: &str, files: impl IntoIterator<Item = (String, B)>) -> Memory {
        let mut files: Files = files.into_iter().map(|(p, b)| (p, b.into())).collect();
        files.sort();
        self.projects.insert(name.into(), files);
        self
    }

    pub fn called(mut self, name: &str, really: &str) -> Memory {
        self.names.insert(name.into(), really.into());
        self
    }

    pub fn run(&mut self, args: &[&str]) -> Outcome {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        run_now(&args, Terminal { color: false, width: 100 }, self)
    }

    /// Every kind of report about two projects, by the name of the file. None if there is nothing to compare.
    pub fn reports(&mut self, a: &str, b: &str) -> BTreeMap<String, String> {
        let kinds = ["r.html", "r.svg", "r.json", "r.md"];
        let mut out = BTreeMap::new();
        for kind in kinds {
            let o = self.run(&["-o", kind, "--", a, b]);
            if o.err.contains("There is no source code in") {
                continue;
            }
            assert_eq!(o.code, 0, "{}", o.err);
            out.append(&mut self.written);
        }
        out.insert("r.txt".into(), self.run(&["--full", "--", a, b]).out);
        out
    }
}

/// The same numbers in every run, so that a failure can be repeated.
pub struct Dice(pub u64);

impl Dice {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n.max(1) as u64).unwrap()
    }
}

/// A Markdown text without its code spans.
pub fn without_code(text: &str) -> String {
    let mut bare = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('`') {
        bare.push_str(&rest[..at]);
        let fence = rest[at..].chars().take_while(|c| *c == '`').count();
        rest = &rest[at + fence..];
        loop {
            let next = rest.find('`').expect("an open code span");
            let run = rest[next..].chars().take_while(|c| *c == '`').count();
            rest = &rest[next + run..];
            if run == fence {
                break;
            }
        }
    }
    bare.push_str(rest);
    bare
}
