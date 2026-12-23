//! How common each marker is among popular open source projects.
//!
//! The table holds hashes and rough counts, no source code. `bench/README.md` says how it was made.

/// Markers found in fewer project families than this are left out: nearly all markers are that rare.
pub const FLOOR: u32 = 4;
/// Bits kept of each hash. One rare marker in about 400 is mistaken for a common one, which only
/// makes the comparison more careful.
const HASH_BITS: u32 = 28;

/// Frequencies are kept as powers of two, up to this many steps above [`FLOOR`].
const CLASSES: u32 = 8;
/// The lookup starts from this many leading bits.
const PREFIX: u32 = 16;
const MAGIC: &[u8; 5] = b"PTRN1";
const HEADER: usize = MAGIC.len() + 4 + 4 + 1;

pub struct Table {
    families: u32,
    /// Hash and frequency class in one number, sorted.
    entries: Vec<u32>,
    /// Where the entries of each prefix start.
    starts: Vec<u32>,
    /// Bits for each class, then for markers that are not in the table.
    bits: [f32; CLASSES as usize + 1],
}

fn short(hash: u64) -> u32 {
    (hash & ((1 << HASH_BITS) - 1)) as u32
}

impl Table {
    /// Packs `(hash, number of families)` pairs. Used by `examples/table.rs`.
    pub fn encode(families: u32, counts: &[(u64, u32)]) -> Vec<u8> {
        let mut entries: Vec<(u32, u32)> = counts
            .iter()
            .filter(|(_, n)| *n >= FLOOR)
            // When two markers share a hash, the common one wins: it comes last and replaces the other.
            .map(|(h, n)| (short(*h), (n / FLOOR).ilog2().min(CLASSES - 1)))
            .collect();
        entries.sort_unstable_by_key(|(h, class)| (*h, CLASSES - class));
        entries.dedup_by_key(|(h, _)| *h);
        let gap = (1u64 << HASH_BITS) / entries.len().max(1) as u64;
        let low = (gap * 7 / 10).max(1).ilog2();
        let mut out = MAGIC.to_vec();
        out.extend(families.to_le_bytes());
        out.extend((entries.len() as u32).to_le_bytes());
        out.push(low as u8);
        let mut bits = BitWriter { out, used: 8 };
        let mut next = 0;
        for (h, class) in entries {
            let delta = h - next;
            next = h + 1;
            bits.unary(delta >> low);
            bits.plain(delta, low);
            bits.unary(class);
        }
        bits.out
    }

    /// Unpacks a table. Returns nothing when it is damaged.
    pub fn parse(bytes: &[u8]) -> Option<Table> {
        let (header, body) = bytes.split_at_checked(HEADER)?;
        let number = |at: usize| Some(u32::from_le_bytes(header.get(at..at + 4)?.try_into().ok()?));
        let families = number(5)?;
        let len = number(9)?;
        let low = u32::from(header[13]);
        if !header.starts_with(MAGIC) || families == 0 || low >= HASH_BITS || u64::from(len) > body.len() as u64 * 8 {
            return None;
        }
        let mut bits = BitReader { bytes: body, at: 0 };
        let mut entries = Vec::with_capacity(len as usize);
        let mut next = 0u32;
        for _ in 0..len {
            let high = bits.unary(1 << (HASH_BITS - low))?;
            let hash = next.checked_add((high << low) | bits.plain(low)?)?;
            if hash >> HASH_BITS != 0 {
                return None;
            }
            entries.push(hash * CLASSES + bits.unary(CLASSES - 1)?);
            next = hash + 1;
        }
        if !bits.finished() {
            return None;
        }
        let mut starts = Vec::with_capacity((1 << PREFIX) + 1);
        for prefix in 0..=1u64 << PREFIX {
            let first = (prefix << (HASH_BITS - PREFIX)) * u64::from(CLASSES);
            starts.push(entries.partition_point(|e| u64::from(*e) < first) as u32);
        }
        // What is not in the table was in one, two or three families, or in none.
        let bits_for = |n: f32| (families as f32 / n).log2().max(0.0);
        let bits = std::array::from_fn(|c| {
            if c == CLASSES as usize { bits_for(1.5) } else { bits_for((FLOOR << c) as f32 * std::f32::consts::SQRT_2) }
        });
        Some(Table { families, entries, starts, bits })
    }

    /// How many project families were counted.
    pub fn families(&self) -> u32 {
        self.families
    }

    /// How many markers are common enough to be listed.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// How surprising it is to meet this marker, in bits: 10 means one family in a thousand has it.
    pub fn bits(&self, hash: u64) -> f32 {
        let hash = short(hash);
        let prefix = (hash >> (HASH_BITS - PREFIX)) as usize;
        let bucket = &self.entries[self.starts[prefix] as usize..self.starts[prefix + 1] as usize];
        let at = bucket.partition_point(|e| e / CLASSES < hash);
        let class = bucket.get(at).filter(|e| *e / CLASSES == hash).map_or(CLASSES, |e| e % CLASSES);
        self.bits[class as usize]
    }
}

struct BitWriter {
    out: Vec<u8>,
    /// Bits used in the last byte.
    used: u32,
}

impl BitWriter {
    fn bit(&mut self, on: bool) {
        if self.used == 8 {
            self.out.push(0);
            self.used = 0;
        }
        if on && let Some(last) = self.out.last_mut() {
            *last |= 1 << self.used;
        }
        self.used += 1;
    }

    /// `n` ones and a zero.
    fn unary(&mut self, n: u32) {
        (0..n).for_each(|_| self.bit(true));
        self.bit(false);
    }

    fn plain(&mut self, n: u32, width: u32) {
        (0..width).for_each(|i| self.bit(n >> i & 1 == 1));
    }
}

struct BitReader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl BitReader<'_> {
    fn bit(&mut self) -> Option<bool> {
        let byte = *self.bytes.get(self.at / 8)?;
        self.at += 1;
        Some(byte >> ((self.at - 1) % 8) & 1 == 1)
    }

    fn unary(&mut self, most: u32) -> Option<u32> {
        let mut n = 0;
        while self.bit()? {
            n += 1;
            if n > most {
                return None;
            }
        }
        Some(n)
    }

    fn plain(&mut self, width: u32) -> Option<u32> {
        (0..width).try_fold(0, |n, i| Some(n | u32::from(self.bit()?) << i))
    }

    /// Nothing but padding is left.
    fn finished(&mut self) -> bool {
        let rest = self.bytes.len() * 8 - self.at;
        rest < 8 && (0..rest).all(|_| self.bit() == Some(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spreads small numbers over the whole range, as real hashes are.
    fn h(i: u64) -> u64 {
        (i + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (i << 7)
    }

    #[test]
    fn the_more_projects_have_it_the_fewer_bits() {
        let counts: Vec<(u64, u32)> = (0..2000).map(|i| (h(i), 1 + i as u32)).collect();
        let t = Table::parse(&Table::encode(2000, &counts)).unwrap();
        assert_eq!(t.families(), 2000);
        let unseen = t.bits(h(1_000_000));
        assert!((10.0..11.0).contains(&unseen), "{unseen}");
        // Below the floor nothing is stored.
        assert_eq!(t.bits(h(2)), unseen);
        // Five of two thousand, thirty, a thousand.
        assert!((8.0..9.0).contains(&t.bits(h(4))), "{}", t.bits(h(4)));
        assert!((5.5..6.6).contains(&t.bits(h(29))), "{}", t.bits(h(29)));
        assert!((0.0..1.5).contains(&t.bits(h(999))), "{}", t.bits(h(999)));
        let mut last = unseen;
        for i in [3, 7, 15, 31, 63, 127, 255, 511, 1999] {
            let b = t.bits(h(i));
            assert!(b <= last, "{i}: {b} after {last}");
            last = b;
        }
        assert!(last >= 0.0);
    }

    #[test]
    fn the_order_of_the_counts_does_not_matter() {
        let mut counts: Vec<(u64, u32)> = (0..500).map(|i| (h(i), 4 + (i % 90) as u32)).collect();
        let a = Table::encode(900, &counts);
        counts.reverse();
        assert_eq!(a, Table::encode(900, &counts));
    }

    #[test]
    fn small() {
        // About a byte and a half per marker at the size we ship.
        let counts: Vec<(u64, u32)> = (0..100_000).map(|i| (h(i), 4 + (i % 7) as u32)).collect();
        assert!(Table::encode(2000, &counts).len() < 200_000);
    }

    #[test]
    fn an_empty_table_makes_everything_rare() {
        let t = Table::parse(&Table::encode(1000, &[])).unwrap();
        assert!(t.bits(h(1)) > 9.0);
    }

    #[test]
    fn damaged_tables_are_refused_without_a_panic() {
        let counts: Vec<(u64, u32)> = (0..300).map(|i| (h(i), 4 + i as u32)).collect();
        let good = Table::encode(2000, &counts);
        assert!(Table::parse(&good).is_some());
        for cut in 0..good.len() {
            assert!(Table::parse(&good[..cut]).is_none(), "cut at {cut}");
        }
        for i in 0..good.len() {
            for flip in [1u8, 0x80, 0xFF] {
                let mut bad = good.clone();
                bad[i] ^= flip;
                let _ = Table::parse(&bad);
            }
        }
    }
}
