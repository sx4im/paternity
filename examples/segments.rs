//! Prints every function found under the given paths: path, language, line, end line, name.
use std::path::Path;

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
        if meta.is_dir() {
            if e.file_name() != ".git" && e.file_name() != "node_modules" {
                walk(&p, out);
            }
        } else if meta.is_file() && meta.len() < 1_000_000 {
            out.push(p);
        }
    }
}

fn main() {
    for root in std::env::args().skip(1) {
        let mut files = Vec::new();
        walk(Path::new(&root), &mut files);
        files.sort();
        for f in files {
            let Ok(src) = std::fs::read_to_string(&f) else { continue };
            let name = f.to_string_lossy();
            let Some(lang) = paternity::lang::detect(&name, &src) else { continue };
            let toks = paternity::lex::lex(&src, lang);
            for g in paternity::segment::functions(&src, &toks, lang) {
                println!("{name}\t{}\t{}\t{}\t{}", lang.name, g.line, g.end_line, g.name);
            }
        }
    }
}
