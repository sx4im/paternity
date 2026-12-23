//! Compares every pair in a list and prints what was counted. Feeds `bench/calibrate.py`.
//!
//! usage: cargo run --release --example bench -- PAIRS REPOS OUT [FILES]
//!
//! A project is `owner/repo`, or `owner/repo:folder`. REPOS holds one folder `owner_repo` for each.

use paternity::compare::{Comparison, Rules, compare};
use paternity::project::Project;
use paternity::rarity::Table;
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
fn parallel<T: Sync, R: Send>(jobs: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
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

/// The best matching files of a comparison, one per line.
fn files(a: &Project, b: &Project, c: &Comparison) -> String {
    let path = |p: &Project, f: u32| p.files[f as usize].path.clone();
    c.pairs
        .iter()
        .take(12)
        .map(|p| {
            let mut kinds = [0u32; 7];
            for s in c.shared.iter().filter(|s| s.aside.is_none() && s.at[0].file == p.files[0] && s.at[1].file == p.files[1]) {
                kinds[s.kind as usize] += 1;
            }
            format!(
                "    {}/{} {:.0} bits {kinds:?}  {} ~ {}\n",
                p.count.shared,
                p.count.of,
                p.bits,
                path(a, p.files[0]),
                path(b, p.files[1])
            )
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [pairs, repos, out, rest @ ..] = args.as_slice() else {
        eprintln!("usage: bench PAIRS REPOS OUT [FILES]");
        std::process::exit(2);
    };
    let table = Table::parse(include_bytes!("../data/rarity.bin")).unwrap();
    let list = std::fs::read_to_string(pairs).unwrap();
    let rows: Vec<Vec<&str>> = list.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).map(|l| l.split('\t').collect()).collect();
    let mut names: Vec<&str> = rows.iter().flat_map(|r| [r[1], r[2]]).collect();
    names.sort_unstable();
    names.dedup();
    let started = std::time::Instant::now();
    let projects: BTreeMap<&str, Project> = names.iter().copied().zip(parallel(&names, |n| load(repos, n))).collect();
    eprintln!("read {} projects in {:.1?}", projects.len(), started.elapsed());
    let rules = Rules { table: &table, controls: &[], specs: &[] };
    let lines =
        parallel(&rows, |r| format!("{}\t{}\t{}{}", r[0], r[1], r[2], describe(&compare(&projects[r[1]], &projects[r[2]], &rules))));
    std::fs::write(out, lines.join("\n") + "\n").unwrap();
    if let Some(out) = rest.first() {
        let text = parallel(&rows, |r| {
            let (a, b) = (&projects[r[1]], &projects[r[2]]);
            format!("{}\t{}\t{}\n{}", r[0], r[1], r[2], files(a, b, &compare(a, b, &rules)))
        });
        std::fs::write(out, text.concat()).unwrap();
    }
    eprintln!("compared {} pairs after {:.1?}", rows.len(), started.elapsed());
}
