//! Packs the output of `examples/census.rs` into the rarity table.
//!
//! usage: cargo run --release --example table -- FAMILIES OUT CENSUS...

use paternity::rarity::Table;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [families, out, parts @ ..] = args.as_slice() else {
        eprintln!("usage: table FAMILIES OUT CENSUS...");
        std::process::exit(2);
    };
    let families = families.parse().expect("a number of families");
    // Each record is a kind, the low 32 bits of the hash, and a count. The hash already depends on the kind.
    let mut counts: Vec<(u64, u32)> = Vec::new();
    for part in parts {
        for r in std::fs::read(part)?.as_chunks::<7>().0 {
            counts.push((u64::from(u32::from_le_bytes([r[1], r[2], r[3], r[4]])), u32::from(u16::from_le_bytes([r[5], r[6]]))));
        }
    }
    counts.sort_unstable();
    let mut merged: Vec<(u64, u32)> = Vec::new();
    for (hash, n) in counts {
        match merged.last_mut() {
            Some((h, sum)) if *h == hash => *sum += n,
            _ => merged.push((hash, n)),
        }
    }
    let packed = Table::encode(families, &merged);
    let table = Table::parse(&packed).expect("the table reads back");
    println!("{} markers seen, {} kept, {} bytes", merged.len(), table.markers(), packed.len());
    std::fs::write(out, packed)
}
