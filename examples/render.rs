//! Prints a report on two folders: `render ORIGINAL REWRITE [WIDTH] [full]`.

use paternity::compare::{Rules, Sample, compare};
use paternity::project::Project;
use paternity::rarity::Table;
use paternity::report::Report;
use paternity::term::{Style, render};
use std::path::Path;

fn load(dir: &str) -> Project {
    let mut p = Project::new(Path::new(dir).file_name().map_or("project".into(), |n| n.to_string_lossy().replacen('_', "/", 1)).as_str());
    let mut stack = vec![Path::new(dir).to_path_buf()];
    let mut files = Vec::new();
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let t = e.file_type().unwrap();
            if t.is_dir() && e.file_name() != ".git" {
                stack.push(e.path());
            } else if t.is_file() {
                files.push(e.path());
            }
        }
    }
    files.sort();
    let read = |f: &std::path::PathBuf| (f.strip_prefix(dir).unwrap().to_string_lossy().into_owned(), std::fs::read(f).unwrap_or_default());
    for part in files.chunks(2000) {
        p.add_all(part.iter().map(read).collect());
    }
    p.finish();
    p
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let clock = std::time::Instant::now();
    let step = |what: &str| {
        if std::env::var_os("TIMES").is_some() {
            eprintln!("{:6} ms  {what}", clock.elapsed().as_millis());
        }
    };
    let (a, b) = (load(&args[0]), load(&args[1]));
    step("read");
    let table = Table::parse(include_bytes!("../data/rarity.bin")).unwrap();
    step("table");
    let (x, y) = (Sample::new(&a, &table), Sample::new(&b, &table));
    step("samples");
    let c = compare(&x, &y, &Rules::default());
    step("compare");
    let r = Report::new(&a, &b, &c, table.families());
    step("report");
    let width = args.get(2).and_then(|w| w.parse().ok()).unwrap_or(110);
    let full = args.iter().any(|a| a == "full");
    print!("{}", render(&r, Style { color: std::env::var_os("COLOR").is_some(), width, full }));
}
