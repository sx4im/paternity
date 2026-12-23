//! Counts in how many project families each marker occurs. `bench/census.py` feeds it.
//!
//! Input: `G` starts a family, `F` + path length + path + data length + data is a file,
//! `Z` ends. Output: one line per marker kind with totals on stderr, and on stdout
//! records of kind (u8), hash (u32), count (u16) for markers of three or more families.
use paternity::marks::Kind;
use paternity::project::Project;
use std::collections::{HashMap, HashSet};
use std::io::{self, BufWriter, Read, Write};

fn kinds() -> [Kind; 6] {
    [Kind::Name, Kind::Text, Kind::Number, Kind::Table, Kind::Comment, Kind::Shape]
}

fn block(input: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut len = [0; 4];
    input.read_exact(&mut len)?;
    let mut data = vec![0; u32::from_le_bytes(len) as usize];
    input.read_exact(&mut data)?;
    Ok(data)
}

fn main() -> io::Result<()> {
    let least: u16 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(1);
    let mut input = io::stdin().lock();
    let mut counts: HashMap<(u8, u32), u16> = HashMap::new();
    let mut family: HashSet<(u8, u32)> = HashSet::new();
    loop {
        let mut tag = [0];
        input.read_exact(&mut tag)?;
        match tag[0] {
            b'F' => {
                let path = block(&mut input)?;
                let data = block(&mut input)?;
                let mut p = Project::new("");
                p.add(&String::from_utf8_lossy(&path), &data);
                for m in p.files.iter().filter(|f| !f.test).flat_map(|f| &f.reading.marks) {
                    family.insert((m.kind as u8, m.hash as u32));
                }
            }
            _ => {
                for key in family.drain() {
                    let n = counts.entry(key).or_default();
                    *n = n.saturating_add(1);
                }
                if tag[0] == b'Z' {
                    break;
                }
            }
        }
    }
    for k in kinds() {
        let of_kind = counts.iter().filter(|(key, _)| key.0 == k as u8);
        let (mut all, mut kept) = (0, 0);
        for (_, n) in of_kind {
            all += 1;
            kept += usize::from(*n >= 3);
        }
        eprintln!("{k:?}: {all} seen, {kept} in three or more families");
    }
    let mut out = BufWriter::new(io::stdout().lock());
    for ((kind, hash), n) in counts {
        if n >= least {
            out.write_all(&[kind])?;
            out.write_all(&hash.to_le_bytes())?;
            out.write_all(&n.to_le_bytes())?;
        }
    }
    out.flush()
}
