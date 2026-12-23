//! Written by `bench/calibrate.py` from the pairs in `bench/pairs.tsv`. Do not edit.
#![allow(clippy::approx_constant)]

use crate::compare::Locus;

/// For each kind of evidence, the beta distribution of the shared part in ports and in independent projects.
pub const LOCI: [(Locus, [f64; 2], [f64; 2]); 7] = [
    (Locus::Names, [1.7974, 1.5597], [1.0543, 43.6437]),
    (Locus::Functions, [1.3475, 1.1539], [0.4975, 28.0149]),
    (Locus::Messages, [0.6700, 1.2293], [0.4552, 39.5294]),
    (Locus::Comments, [0.9109, 1.1543], [4.3513, 5110.2952]),
    (Locus::Flow, [1.4824, 3.8790], [1.8510, 389.4683]),
    (Locus::Twins, [1.1469, 1.6366], [0.3634, 112.9334]),
    (Locus::Order, [4.1172, 0.5432], [9.2565, 5.8913]),
];

/// Turns the sum of the logs into a score.
pub const SLOPE: f64 = 1.0953;

/// What the middle 80% of ports and of independent projects share, in percent.
pub const USUAL: [(Locus, [f32; 2], [f32; 2]); 7] = [
    (Locus::Names, [22.4, 86.3], [0.0, 6.6]),
    (Locus::Functions, [7.3, 89.2], [0.0, 7.2]),
    (Locus::Messages, [0.0, 75.2], [0.0, 3.9]),
    (Locus::Comments, [2.3, 84.1], [0.0, 0.2]),
    (Locus::Flow, [3.9, 52.6], [0.0, 1.4]),
    (Locus::Twins, [6.5, 74.5], [0.0, 1.2]),
    (Locus::Order, [62.5, 100.0], [34.3, 64.8]),
];

/// Scores of known ports. No score comes from a fit that has seen the project.
pub const PORTS: [u8; 56] = [
    3, 12, 88, 96, 97, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

/// Scores of independent projects that do the same job. No score comes from a fit that has seen the project.
pub const OTHERS: [u8; 103] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2,
    3, 3, 4, 5, 6, 8, 9, 10, 11, 15, 28, 32, 34,
];

/// Some results of the script, to check the Rust version with.
#[cfg(test)]
pub const CHECKS: [(Locus, u32, u32, f64); 49] = [
    (Locus::Names, 0, 1, -0.27318),
    (Locus::Names, 1, 1, 1.16530),
    (Locus::Names, 3, 17, 0.42014),
    (Locus::Names, 0, 90, -0.98538),
    (Locus::Names, 60, 150, 1.74615),
    (Locus::Names, 700, 2100, 1.71003),
    (Locus::Names, 5, 4000, -0.99074),
    (Locus::Functions, 0, 1, -0.27782),
    (Locus::Functions, 1, 1, 1.25443),
    (Locus::Functions, 3, 17, 0.52835),
    (Locus::Functions, 0, 90, -0.97295),
    (Locus::Functions, 60, 150, 1.68494),
    (Locus::Functions, 700, 2100, 1.66147),
    (Locus::Functions, 5, 4000, -0.98019),
    (Locus::Messages, 0, 1, -0.15964),
    (Locus::Messages, 1, 1, 1.18275),
    (Locus::Messages, 3, 17, 0.98498),
    (Locus::Messages, 0, 90, -0.74509),
    (Locus::Messages, 60, 150, 1.71322),
    (Locus::Messages, 700, 2100, 1.71741),
    (Locus::Messages, 5, 4000, -0.75333),
    (Locus::Comments, 0, 1, -0.21647),
    (Locus::Comments, 1, 1, 1.56631),
    (Locus::Comments, 3, 17, 1.71931),
    (Locus::Comments, 0, 90, -0.92880),
    (Locus::Comments, 60, 150, 1.79159),
    (Locus::Comments, 700, 2100, 1.79902),
    (Locus::Comments, 5, 4000, -0.94558),
    (Locus::Flow, 0, 1, -0.12105),
    (Locus::Flow, 1, 1, 1.23999),
    (Locus::Flow, 3, 17, 1.89578),
    (Locus::Flow, 0, 90, -0.94681),
    (Locus::Flow, 60, 150, 2.00590),
    (Locus::Flow, 700, 2100, 2.00705),
    (Locus::Flow, 5, 4000, -0.96890),
    (Locus::Twins, 0, 1, -0.19749),
    (Locus::Twins, 1, 1, 1.45385),
    (Locus::Twins, 3, 17, 1.65341),
    (Locus::Twins, 0, 90, -0.95170),
    (Locus::Twins, 60, 150, 1.78103),
    (Locus::Twins, 700, 2100, 1.78131),
    (Locus::Twins, 5, 4000, -0.95884),
    (Locus::Order, 0, 1, -0.41360),
    (Locus::Order, 1, 1, 0.14443),
    (Locus::Order, 3, 17, -0.00921),
    (Locus::Order, 0, 90, 0.00013),
    (Locus::Order, 60, 150, 0.02842),
    (Locus::Order, 700, 2100, 0.03133),
    (Locus::Order, 5, 4000, 0.00002),
];
