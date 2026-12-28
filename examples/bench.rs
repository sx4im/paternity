//! Compares every pair in a list and prints what was counted. Feeds `bench/calibrate.py`.
//!
//! usage: cargo run --release --example bench -- counts|files|show|origin|cross PAIRS REPOS OUT
//!
//! `files` lists the best matching files, `show` everything two projects share, `cross` compares every project with every other.
//! A project is `owner/repo`, or `owner/repo:folder`. REPOS holds one folder `owner_repo` for each.

use paternity::compare::{Comparison, Pair, Rules, Sample, compare};
use paternity::origin;
use paternity::project::Project;
use paternity::rarity::Table;
use paternity::score::score;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() && e.file_name() != ".git" {
            walk(&e.path(), out);
        } else if t.is_file() {
            out.push(e.path());
        }
    }
}

fn load(repos: &str, name: &str) -> Project {
    let (repo, sub) = name.split_once(':').unwrap_or((name, ""));
    let root = Path::new(repos).join(repo.replace('/', "_")).join(sub);
    let mut files = Vec::new();
    walk(&root, &mut files);
    assert!(!files.is_empty(), "there are no files in {}", root.display());
    let mut p = Project::new(name);
    for f in files {
        if std::fs::metadata(&f).is_ok_and(|m| m.len() < 8_000_000)
            && let (Ok(bytes), Ok(path)) = (std::fs::read(&f), f.strip_prefix(&root))
        {
            p.add(&path.to_string_lossy(), &bytes);
        }
    }
    p.finish();
    p
}

/// Runs jobs on four threads and returns the results in the order of the jobs.
fn parallel<'a, T: Sync, R: Send>(jobs: &'a [T], work: impl Fn(&'a T) -> R + Sync) -> Vec<R> {
    let next = Mutex::new(0);
    let done = Mutex::new(BTreeMap::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let i = {
                        let mut next = next.lock().unwrap();
                        *next += 1;
                        *next - 1
                    };
                    let Some(job) = jobs.get(i) else { break };
                    let result = work(job);
                    done.lock().unwrap().insert(i, result);
                }
            });
        }
    });
    done.into_inner().unwrap().into_values().collect()
}

fn describe(c: &Comparison) -> String {
    let mut line = String::new();
    for f in &c.findings {
        line += &format!("\t{:?}={}/{}:{}/{}", f.locus, f.all.shared, f.all.of, f.trimmed.shared, f.trimmed.of);
    }
    line
}

/// The best matching files, with what they share by kind.
fn files(a: &Project, b: &Project, c: &Comparison, least: u32) -> String {
    let path = |p: &Project, f: u32| p.files[f as usize].path.clone();
    let line = |p: &Pair| {
        let (a, b) = (path(a, p.files[0]), path(b, p.files[1]));
        format!("    {}/{} {:.0} bits {:?}  {a} ~ {b}\n", p.count.shared, p.count.of, p.bits, p.kinds)
    };
    c.pairs.iter().filter(|p| p.count.shared >= least).take(12).map(line).collect()
}

/// Everything the two have in common that counts, by kind, rarest first.
fn show(a: &Project, b: &Project, c: &Comparison) -> String {
    let mut out = String::new();
    let line = |p: &Project, at: &paternity::compare::Place| {
        let file = &p.files[at.file as usize];
        let text = file.text.lines().nth(at.line.saturating_sub(1) as usize).unwrap_or("").trim();
        format!("{}:{}  {}", file.path, at.line, text.chars().take(90).collect::<String>())
    };
    for s in c.shared.iter().filter(|s| s.aside.is_none()) {
        out += &format!("  {:?} {:.1}\n      {}\n      {}\n", s.kind, s.bits, line(a, &s.at[0]), line(b, &s.at[1]));
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [mode, pairs, repos, out] = args.as_slice() else {
        eprintln!("usage: bench counts|files|show|origin|cross PAIRS REPOS OUT");
        std::process::exit(2);
    };
    let table = Table::parse(include_bytes!("../data/rarity.bin")).unwrap();
    let list = std::fs::read_to_string(pairs).unwrap();
    let rows: Vec<Vec<&str>> = list.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).map(|l| l.split('\t').collect()).collect();
    // A row is a labelled pair, or a project and its commit.
    let mut names: Vec<&str> = rows.iter().flat_map(|r| if r.len() > 2 { &r[1..3] } else { &r[..1] }).copied().collect();
    names.sort_unstable();
    names.dedup();
    let started = std::time::Instant::now();
    let projects = parallel(&names, |n| load(repos, n));
    eprintln!("read {} projects in {:.1?}", projects.len(), started.elapsed());
    let samples: BTreeMap<&str, Sample> = names.iter().copied().zip(parallel(&projects, |p| Sample::new(p, &table))).collect();
    let rules = Rules::default();
    let text = match mode.as_str() {
        "counts" => parallel(&rows, |r| {
            let c = compare(&samples[r[1]], &samples[r[2]], &rules);
            format!("{}\t{}\t{}{}\n", r[0], r[1], r[2], describe(&c))
        }),
        "files" => parallel(&rows, |r| {
            let (a, b) = (&samples[r[1]], &samples[r[2]]);
            format!("{}\t{}\t{}\n{}", r[0], r[1], r[2], files(a.project, b.project, &compare(a, b, &rules), 0))
        }),
        "show" => parallel(&rows, |r| {
            let (a, b) = (&samples[r[1]], &samples[r[2]]);
            format!("{}\t{}\t{}\n{}", r[0], r[1], r[2], show(a.project, b.project, &compare(a, b, &rules)))
        }),
        "origin" => parallel(&rows, |r| {
            let (a, b) = (samples[r[1]].project, samples[r[2]].project);
            let (credits, _) = origin::credits(b, r[1]);
            let first = credits.first().map_or(String::new(), |c| format!("{}:{}  {}", c.path, c.line, c.text));
            let kept = origin::copyrights(a).first().map(|c| (c.clone(), origin::keeps(b, c)));
            let licences = (origin::licence(a), origin::licence(b));
            let imports = origin::imports(b, a).map_or(String::new(), |(path, line)| format!("{path}:{line}"));
            format!("{}\t{}\t{}\t{}\t{licences:?}\t{kept:?}\t{first}\t{imports}\n", r[0], r[1], r[2], credits.len())
        }),
        // Every project against every other. Nearly all of these have nothing to do with each other.
        _ => {
            let jobs: Vec<(&str, &str)> = names.iter().flat_map(|a| names.iter().map(move |b| (*a, *b))).filter(|(a, b)| a < b).collect();
            parallel(&jobs, |(a, b)| {
                let c = compare(&samples[a], &samples[b], &rules);
                let files = files(samples[a].project, samples[b].project, &c, 12);
                format!("{}\t{a}\t{b}{}\n{files}", score(&c.findings).value, describe(&c))
            })
        }
    };
    std::fs::write(out, text.concat()).unwrap();
    eprintln!("compared {} pairs after {:.1?}", text.len(), started.elapsed());
}
