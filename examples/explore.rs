//! Scratch tool: features of every ground-truth pair, to calibrate with.
use paternity::compare::{Rarity, Side, Unit};
use paternity::marks::{Kind, TOP};
use paternity::project::Project;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Raw {
    keys: Vec<u64>,
    df: Vec<u16>,
}
impl Rarity for Raw {
    fn bits(&self, kind: Kind, hash: u64) -> f32 {
        let key = (kind as u64) << 32 | (hash & 0xFFFF_FFFF);
        let df = self.keys.binary_search(&key).map_or(1.5, |i| f32::from(self.df[i]));
        (2012.0 / df).log2().max(0.0)
    }
}
fn load_raw(path: &str) -> Raw {
    let b = std::fs::read(path).unwrap();
    let n = u64::from_le_bytes(b[..8].try_into().unwrap()) as usize;
    let keys = b[8..8 + 8 * n].chunks(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
    let df = b[8 + 8 * n..].chunks(2).map(|c| u16::from_le_bytes(c.try_into().unwrap())).collect();
    Raw { keys, df }
}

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

fn load(repos: &str, spec: &str) -> Project {
    let (repo, sub) = spec.split_once(':').unwrap_or((spec, ""));
    let root = Path::new(repos).join(repo.replace('/', "_")).join(sub);
    let mut files = Vec::new();
    walk(&root, &mut files);
    let mut p = Project::new(spec);
    for f in files {
        if std::fs::metadata(&f).map_or(true, |m| m.len() > 8_000_000) {
            continue;
        }
        if let Ok(b) = std::fs::read(&f) {
            p.add(&f.strip_prefix(&root).unwrap().to_string_lossy(), &b);
        }
    }
    p.finish();
    p
}

fn vocab(s: &Side, kind: Kind, public: &HashSet<u64>, min_bits: f32) -> HashMap<u64, f32> {
    s.units.iter().flat_map(|u| &u.marks).filter(|m| m.1 == kind && m.2 >= min_bits && !public.contains(&m.0)).map(|m| (m.0, m.2)).collect()
}

struct Twin {
    a: u32,
    b: u32,
    bits: f32,
    sim: f32,
}

/// Greedy one-to-one matching of functions by shared rare markers.
fn twins(a: &Side, b: &Side, lex: bool, shape: bool) -> Vec<Twin> {
    const CROWD: usize = 40;
    let use_kind = |k: Kind| if k == Kind::Shape { shape } else { lex && k != Kind::Comment };
    // A marker's weight: rare in the population and rare in both projects.
    let weight = |m: &(u64, Kind, f32)| -> f32 {
        let fa = a.index.get(&m.0).map_or(0, Vec::len).max(1) as f32;
        let fb = b.index.get(&m.0).map_or(0, Vec::len).max(1) as f32;
        let local = 11.0 - fa.max(fb).log2() * 1.5;
        let w = m.2.min(local).max(0.0);
        if m.1 == Kind::Shape { w / 4.0 } else { w }
    };
    let total = |u: &Unit| -> f32 { u.marks.iter().filter(|m| use_kind(m.1)).map(weight).sum() };
    let ta: Vec<f32> = a.units.iter().map(total).collect();
    let tb: Vec<f32> = b.units.iter().map(total).collect();
    let mut found = Vec::new();
    let mut score: HashMap<u32, f32> = HashMap::new();
    for (i, u) in a.units.iter().enumerate() {
        if u.func == TOP {
            continue;
        }
        score.clear();
        for m in u.marks.iter().filter(|m| use_kind(m.1)) {
            let Some(at) = b.index.get(&m.0) else { continue };
            if at.len() > CROWD {
                continue;
            }
            let w = weight(m);
            for &j in at {
                if b.units[j as usize].func != TOP {
                    *score.entry(j).or_default() += w;
                }
            }
        }
        let mut best: Vec<(u32, f32)> = score.iter().map(|(j, s)| (*j, *s)).filter(|(_, s)| *s >= 12.0).collect();
        best.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0)));
        for (j, s) in best.into_iter().take(8) {
            let sim = s / (ta[i] * tb[j as usize]).sqrt().max(1.0);
            found.push(Twin { a: i as u32, b: j, bits: s, sim });
        }
    }
    found.sort_by(|x, y| (y.bits * y.sim).total_cmp(&(x.bits * x.sim)).then(x.a.cmp(&y.a)).then(x.b.cmp(&y.b)));
    let (mut used_a, mut used_b) = (HashSet::new(), HashSet::new());
    found.retain(|t| !used_a.contains(&t.a) && !used_b.contains(&t.b) && used_a.insert(t.a) && used_b.insert(t.b));
    found
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (pairs, repos, raw, out) = (&args[1], &args[2], &args[3], &args[4]);
    let raw = load_raw(raw);
    if let Some(n) = args.get(5) {
        return explain(&load(repos, pairs), &load(repos, out), &raw, n.parse().unwrap());
    }
    let rows: Vec<Vec<String>> = std::fs::read_to_string(pairs)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect();
    let mut specs: Vec<String> = rows.iter().flat_map(|r| [r[1].clone(), r[2].clone()]).collect();
    specs.sort();
    specs.dedup();
    let t0 = std::time::Instant::now();
    let todo = Mutex::new(specs.clone());
    let loaded = Mutex::new(BTreeMap::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let Some(spec) = todo.lock().unwrap().pop() else { break };
                    let p = load(repos, &spec);
                    loaded.lock().unwrap().insert(spec, p);
                }
            });
        }
    });
    let projects = loaded.into_inner().unwrap();
    eprintln!("read {} projects in {:?}", projects.len(), t0.elapsed());
    let sides: BTreeMap<&String, Side> = projects.iter().map(|(k, p)| (k, Side::new(p, &raw))).collect();
    eprintln!("indexed after {:?}", t0.elapsed());
    let todo = Mutex::new((0..rows.len()).collect::<Vec<_>>());
    let done = Mutex::new(BTreeMap::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let Some(i) = todo.lock().unwrap().pop() else { break };
                    let r = &rows[i];
                    let (a, b) = (&sides[&r[1]], &sides[&r[2]]);
                    let line = format!("{}\t{}\t{}{}", r[0], r[1], r[2], features(a, b));
                    done.lock().unwrap().insert(i, line);
                }
            });
        }
    });
    let text: Vec<String> = done.into_inner().unwrap().into_values().collect();
    std::fs::write(out, text.join("\n")).unwrap();
    eprintln!("done after {:?}", t0.elapsed());
}

/// `name=k/n` for every channel: how many of the smaller side's markers are shared.
fn features(a: &Side, b: &Side) -> String {
    let none = HashSet::new();
    let pa = &a.project.public_names;
    let both: HashSet<u64> = pa.union(&b.project.public_names).copied().collect();
    let mut line = String::new();
    let mut put = |name: &str, k: usize, n: usize| line += &format!("\t{name}={k}/{n}");
    for (name, kind, public, min) in [
        ("name", Kind::Name, &none, 6.0),
        ("name8", Kind::Name, &none, 8.0),
        ("nameA", Kind::Name, pa, 6.0),
        ("nameAB", Kind::Name, &both, 6.0),
        ("nameAB8", Kind::Name, &both, 8.0),
        ("text", Kind::Text, &none, 6.0),
        ("text8", Kind::Text, &none, 8.0),
        ("number", Kind::Number, &none, 6.0),
        ("table", Kind::Table, &none, 6.0),
        ("comment", Kind::Comment, &none, 6.0),
        ("comment8", Kind::Comment, &none, 8.0),
        ("shape", Kind::Shape, &none, 6.0),
        ("shape8", Kind::Shape, &none, 8.0),
        ("shape9", Kind::Shape, &none, 9.3),
    ] {
        let (va, vb) = (vocab(a, kind, public, min), vocab(b, kind, public, min));
        put(name, va.keys().filter(|h| vb.contains_key(h)).count(), va.len().min(vb.len()));
    }
    // Function names. A title is public when the same words are.
    let titles = |s: &Side, public: &HashSet<u64>| -> HashSet<u64> {
        let mut out = HashSet::new();
        for f in s.project.files.iter().filter(|f| !f.test) {
            for g in &f.reading.funcs {
                if let Some(n) = paternity::words::canonical(&g.name) {
                    let h = paternity::marks::hash(Kind::Name, &n);
                    if n.contains('_') && !public.contains(&h) {
                        out.insert(h);
                    }
                }
            }
        }
        out
    };
    for (name, public) in [("title", &none), ("titleA", pa), ("titleAB", &both)] {
        let (ta, tb) = (titles(a, public), titles(b, public));
        put(name, ta.intersection(&tb).count(), ta.len().min(tb.len()));
    }
    for (name, lex, shape) in [("both", true, true), ("lex", true, false), ("shp", false, true)] {
        let t = twins(a, b, lex, shape);
        let big = |s: &Side| {
            s.units
                .iter()
                .filter(|u| u.func != TOP && u.marks.iter().map(|m| if m.1 == Kind::Shape { m.2 / 4.0 } else { m.2 }).sum::<f32>() >= 30.0)
                .count()
        };
        let n = big(a).min(big(b));
        for (tag, sim, bits) in [("20", 0.2, 15.0), ("25", 0.25, 15.0), ("35", 0.35, 15.0), ("25b", 0.25, 30.0), ("35b", 0.35, 30.0)] {
            put(&format!("{name}{tag}"), t.iter().filter(|t| t.sim >= sim && t.bits >= bits).count(), n);
        }
        // Order of twins that share a pair of files.
        let mut groups: HashMap<(u32, u32), Vec<(u32, u32)>> = HashMap::new();
        for x in t.iter().filter(|t| t.sim >= 0.2) {
            groups.entry((a.units[x.a as usize].file, b.units[x.b as usize].file)).or_default().push((x.a, x.b));
        }
        let (mut same, mut pairs) = (0, 0);
        for g in groups.values().filter(|g| g.len() >= 3) {
            for i in 0..g.len() {
                for j in 0..i {
                    pairs += 1;
                    same += usize::from((g[i].0 < g[j].0) == (g[i].1 < g[j].1));
                }
            }
        }
        put(&format!("{name}Ord"), same, pairs);
    }
    line
}

/// Prints the rarest markers two projects share.
fn explain(a: &Project, b: &Project, raw: &Raw, n: usize) {
    let (sa, sb) = (Side::new(a, raw), Side::new(b, raw));
    let show = |p: &Project, h: u64| {
        for f in p.files.iter().filter(|f| !f.test) {
            if let Some(m) = f.reading.marks.iter().find(|m| m.hash == h) {
                let text: String =
                    f.text[m.start as usize..m.end as usize].split_whitespace().collect::<Vec<_>>().join(" ").chars().take(110).collect();
                return format!("{text}  [{}:{}]", f.path, m.line);
            }
        }
        String::new()
    };
    for kind in [Kind::Title, Kind::Name, Kind::Text, Kind::Number, Kind::Table, Kind::Comment, Kind::Shape] {
        let va = vocab(&sa, kind, &HashSet::new(), 6.0);
        let vb = vocab(&sb, kind, &HashSet::new(), 6.0);
        let mut both: Vec<(u64, f32)> = va.iter().filter(|(h, _)| vb.contains_key(h)).map(|(h, w)| (*h, *w)).collect();
        both.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0)));
        println!("== {kind:?}: {} shared of {} and {}", both.len(), va.len(), vb.len());
        for (h, w) in both.iter().take(if kind == Kind::Shape { 0 } else { n }) {
            let public = a.public_names.contains(h);
            println!("  {w:4.1}{} {}  ~  {}", if public { " public" } else { "" }, show(a, *h), show(b, *h));
        }
    }
}
