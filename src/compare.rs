//! Compares two projects marker by marker.

use crate::marks::{Kind, TOP};
use crate::project::Project;
use std::collections::HashMap;

/// How rare a marker is, in bits. 10 bits: one project family in a thousand has it.
pub trait Rarity: Sync {
    fn bits(&self, kind: Kind, hash: u64) -> f32;
}

/// A function, or the code outside functions, with its markers.
#[derive(Debug, Clone)]
pub struct Unit {
    pub file: u32,
    /// Index into the functions of the file, or [`TOP`].
    pub func: u32,
    pub ops: u32,
    /// Hash, kind and rarity, sorted by hash.
    pub marks: Vec<(u64, Kind, f32)>,
}

/// One project prepared for comparison.
pub struct Side<'a> {
    pub project: &'a Project,
    pub units: Vec<Unit>,
    /// Which units hold a marker.
    pub index: HashMap<u64, Vec<u32>>,
}

impl<'a> Side<'a> {
    pub fn new(project: &'a Project, rarity: &dyn Rarity) -> Self {
        let mut units = Vec::new();
        for (f, file) in project.files.iter().enumerate().filter(|(_, f)| !f.test) {
            let base = units.len();
            let n = file.reading.funcs.len();
            for g in 0..=n {
                let func = if g == n { TOP } else { g as u32 };
                let ops = file.reading.sizes.get(g).copied().unwrap_or(0);
                units.push(Unit { file: f as u32, func, ops, marks: Vec::new() });
            }
            for m in &file.reading.marks {
                let at = base + if m.func == TOP { n } else { m.func as usize };
                units[at].marks.push((m.hash, m.kind, rarity.bits(m.kind, m.hash)));
            }
        }
        let mut index: HashMap<u64, Vec<u32>> = HashMap::new();
        for (i, u) in units.iter_mut().enumerate() {
            u.marks.sort_by_key(|m| m.0);
            for m in &u.marks {
                index.entry(m.0).or_default().push(i as u32);
            }
        }
        Side { project, units, index }
    }
}
