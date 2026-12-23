//! Written by `bench/calibrate.py` from the pairs in `bench/pairs.tsv`. Do not edit.
#![allow(clippy::approx_constant)]

use crate::compare::Locus;

/// For each kind of evidence, the beta distribution of the shared part in ports and in independent projects.
pub const LOCI: [(Locus, [f64; 2], [f64; 2]); 7] = [
    (Locus::Names, [1.5814, 1.4500], [0.9937, 46.7810]),
    (Locus::Functions, [0.6558, 0.8058], [0.3383, 25.9085]),
    (Locus::Messages, [0.4025, 1.0343], [0.3594, 52.4820]),
    (Locus::Comments, [0.7439, 1.0334], [2.3943, 3710.3348]),
    (Locus::Flow, [0.9890, 2.9368], [1.8134, 518.3181]),
    (Locus::Twins, [0.8313, 1.3671], [0.2291, 94.2769]),
    (Locus::Order, [3.6556, 0.5773], [20.3102, 13.0526]),
];

/// Turns the sum of the logs into a score.
pub const SLOPE: f64 = 0.7508;

/// What the middle 80% of ports and of independent projects share, in percent.
pub const USUAL: [(Locus, [f32; 2], [f32; 2]); 7] = [
    (Locus::Names, [21.8, 86.6], [0.0, 6.6]),
    (Locus::Functions, [7.5, 89.2], [0.0, 7.2]),
    (Locus::Messages, [0.0, 75.2], [0.0, 3.9]),
    (Locus::Comments, [2.3, 84.1], [0.0, 0.2]),
    (Locus::Flow, [3.9, 52.6], [0.0, 1.4]),
    (Locus::Twins, [6.5, 74.5], [0.0, 1.2]),
    (Locus::Order, [62.5, 100.0], [34.3, 64.8]),
];

/// Scores of known ports. No score comes from a fit that has seen the project.
pub const PORTS: [u8; 56] = [
    3, 12, 43, 79, 93, 95, 97, 97, 98, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

/// Scores of independent projects that do the same job. No score comes from a fit that has seen the project.
pub const OTHERS: [u8; 103] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    2, 3, 3, 4, 4, 5, 9, 10, 12, 22, 22, 29, 33,
];

/// Some results of the script, to check the Rust version with.
#[cfg(test)]
pub const CHECKS: [(Locus, u32, u32, f64); 49] = [
    (Locus::Names, 0, 1, -0.30648),
    (Locus::Names, 1, 1, 1.23440),
    (Locus::Names, 3, 17, 0.57706),
    (Locus::Names, 0, 90, -2.22424),
    (Locus::Names, 60, 150, 1.78142),
    (Locus::Names, 700, 2100, 1.75699),
    (Locus::Names, 5, 4000, -2.40552),
    (Locus::Functions, 0, 1, -0.24947),
    (Locus::Functions, 1, 1, 1.29822),
    (Locus::Functions, 3, 17, 0.77288),
    (Locus::Functions, 0, 90, -1.17612),
    (Locus::Functions, 60, 150, 1.64140),
    (Locus::Functions, 700, 2100, 1.64307),
    (Locus::Functions, 5, 4000, -1.16226),
    (Locus::Messages, 0, 1, -0.13811),
    (Locus::Messages, 1, 1, 1.23232),
    (Locus::Messages, 3, 17, 1.27547),
    (Locus::Messages, 0, 90, -0.67544),
    (Locus::Messages, 60, 150, 1.73796),
    (Locus::Messages, 700, 2100, 1.74590),
    (Locus::Messages, 5, 4000, -0.67615),
    (Locus::Comments, 0, 1, -0.23207),
    (Locus::Comments, 1, 1, 1.59683),
    (Locus::Comments, 3, 17, 1.77568),
    (Locus::Comments, 0, 90, -1.45485),
    (Locus::Comments, 60, 150, 1.94644),
    (Locus::Comments, 700, 2100, 1.96771),
    (Locus::Comments, 5, 4000, -1.52601),
    (Locus::Flow, 0, 1, -0.12308),
    (Locus::Flow, 1, 1, 1.28209),
    (Locus::Flow, 3, 17, 1.93845),
    (Locus::Flow, 0, 90, -1.35571),
    (Locus::Flow, 60, 150, 2.09872),
    (Locus::Flow, 700, 2100, 2.10676),
    (Locus::Flow, 5, 4000, -1.50861),
    (Locus::Twins, 0, 1, -0.20260),
    (Locus::Twins, 1, 1, 1.48787),
    (Locus::Twins, 3, 17, 1.71575),
    (Locus::Twins, 0, 90, -1.46701),
    (Locus::Twins, 60, 150, 1.86092),
    (Locus::Twins, 700, 2100, 1.86568),
    (Locus::Twins, 5, 4000, -1.40368),
    (Locus::Order, 0, 1, -0.43752),
    (Locus::Order, 1, 1, 0.14975),
    (Locus::Order, 3, 17, 0.11491),
    (Locus::Order, 0, 90, 0.00068),
    (Locus::Order, 60, 150, 0.43286),
    (Locus::Order, 700, 2100, 0.45010),
    (Locus::Order, 5, 4000, 0.00012),
];
