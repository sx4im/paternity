//! Written by `bench/calibrate.py` from the pairs in `bench/pairs.tsv`. Do not edit.

use crate::compare::Locus;

/// For each kind of evidence, the beta distribution of the shared part in ports and in independent projects.
pub const LOCI: [(Locus, [f64; 2], [f64; 2]); 7] = [
    (Locus::Names, [1.5312, 1.4473], [0.9937, 46.7810]),
    (Locus::Functions, [0.6652, 0.8262], [0.3383, 25.9085]),
    (Locus::Messages, [0.4114, 1.0816], [0.3594, 52.4820]),
    (Locus::Comments, [0.7401, 1.0472], [2.3943, 3710.3348]),
    (Locus::Flow, [0.9761, 2.9265], [1.8134, 518.3181]),
    (Locus::Twins, [0.8070, 1.3627], [0.2291, 94.2769]),
    (Locus::Order, [3.8531, 0.5982], [20.3102, 13.0526]),
];

/// Turns the sum of the logs into a score.
pub const SLOPE: f64 = 0.7739;

/// Some results of the script, to check the Rust version with.
#[cfg(test)]
pub const CHECKS: [(Locus, u32, u32, f64); 49] = [
    (Locus::Names, 0, 1, -0.29979),
    (Locus::Names, 1, 1, 1.22816),
    (Locus::Names, 3, 17, 0.59188),
    (Locus::Names, 0, 90, -2.15459),
    (Locus::Names, 60, 150, 1.78262),
    (Locus::Names, 700, 2100, 1.76191),
    (Locus::Names, 5, 4000, -2.32712),
    (Locus::Functions, 0, 1, -0.24741),
    (Locus::Functions, 1, 1, 1.29570),
    (Locus::Functions, 3, 17, 0.77756),
    (Locus::Functions, 0, 90, -1.18612),
    (Locus::Functions, 60, 150, 1.64703),
    (Locus::Functions, 700, 2100, 1.64871),
    (Locus::Functions, 5, 4000, -1.17302),
    (Locus::Messages, 0, 1, -0.13539),
    (Locus::Messages, 1, 1, 1.22541),
    (Locus::Messages, 3, 17, 1.28375),
    (Locus::Messages, 0, 90, -0.68290),
    (Locus::Messages, 60, 150, 1.74681),
    (Locus::Messages, 700, 2100, 1.75479),
    (Locus::Messages, 5, 4000, -0.68215),
    (Locus::Comments, 0, 1, -0.22880),
    (Locus::Comments, 1, 1, 1.59228),
    (Locus::Comments, 3, 17, 1.78051),
    (Locus::Comments, 0, 90, -1.44327),
    (Locus::Comments, 60, 150, 1.95409),
    (Locus::Comments, 700, 2100, 1.97590),
    (Locus::Comments, 5, 4000, -1.51396),
    (Locus::Flow, 0, 1, -0.12204),
    (Locus::Flow, 1, 1, 1.27909),
    (Locus::Flow, 3, 17, 1.93752),
    (Locus::Flow, 0, 90, -1.33876),
    (Locus::Flow, 60, 150, 2.10226),
    (Locus::Flow, 700, 2100, 2.11086),
    (Locus::Flow, 5, 4000, -1.48934),
    (Locus::Twins, 0, 1, -0.19837),
    (Locus::Twins, 1, 1, 1.48088),
    (Locus::Twins, 3, 17, 1.71776),
    (Locus::Twins, 0, 90, -1.42646),
    (Locus::Twins, 60, 150, 1.86683),
    (Locus::Twins, 700, 2100, 1.87244),
    (Locus::Twins, 5, 4000, -1.35961),
    (Locus::Order, 0, 1, -0.44347),
    (Locus::Order, 1, 1, 0.15074),
    (Locus::Order, 3, 17, 0.08247),
    (Locus::Order, 0, 90, 0.00038),
    (Locus::Order, 60, 150, 0.38376),
    (Locus::Order, 700, 2100, 0.40075),
    (Locus::Order, 5, 4000, 0.00006),
];
