//! Turns counts into a score, the way a paternity test does: for each kind of evidence, how much
//! likelier is it if one project comes from the other than if it does not?

use crate::calibration::{LOCI, SLOPE};
use crate::compare::{Count, Finding, Locus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Match,
    /// The projects as a whole do not match, but some of their files do.
    Partial,
    Inconclusive,
    NoMatch,
    /// There is too little code to say anything.
    TooSmall,
}

impl Verdict {
    pub fn title(self) -> &'static str {
        match self {
            Verdict::Match => "MATCH",
            Verdict::Partial => "PARTIAL MATCH",
            Verdict::Inconclusive => "INCONCLUSIVE",
            Verdict::NoMatch => "NO MATCH",
            Verdict::TooSmall => "TOO SMALL",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    /// From 1 to 99. Known ports are high, independent projects are low.
    pub value: u8,
    pub verdict: Verdict,
    /// Log10 of the likelihood ratio of each kind of evidence. Above zero speaks for a port.
    pub index: Vec<(Locus, f32)>,
}

impl Score {
    /// Do only names speak for a common origin? Projects that follow the same standard look like that, too.
    pub fn only_names(&self) -> bool {
        self.index.iter().all(|(l, x)| matches!(l, Locus::Names | Locus::Functions | Locus::Twins) || *x <= 0.0)
    }
}

/// Markers of one project are not independent draws, so a large count is worth this many at most.
const MOST: f64 = 200.0;
/// The share of projects that behave in a way the calibration has not seen. Keeps the index of a
/// single kind of evidence within about 100 to 1.
const SURPRISE: f64 = 0.02;
/// The share of ports in which a kind of evidence is lost entirely, for example because every
/// comment was rewritten. Keeps missing evidence from clearing a project by itself.
const LOST: f64 = 0.1;
/// Fewer markers than this say nothing.
const LEAST: u32 = 30;
const MATCH: u8 = 80;
const NO_MATCH: u8 = 20;

pub fn score(findings: &[Finding]) -> Score {
    let index: Vec<(Locus, f32)> = findings.iter().map(|f| (f.locus, index(f.locus, f.trimmed) as f32)).collect();
    let sum: f64 = index.iter().map(|(_, x)| f64::from(*x)).sum();
    let value = (100.0 / (1.0 + (-SLOPE * sum).exp())).round().clamp(1.0, 99.0) as u8;
    let markers = findings.iter().filter(|f| !matches!(f.locus, Locus::Twins | Locus::Order)).map(|f| u64::from(f.trimmed.of)).sum::<u64>();
    if markers < u64::from(LEAST) {
        return Score { value: 50, verdict: Verdict::TooSmall, index };
    }
    let mut score = Score { value, verdict: Verdict::Match, index };
    if score.only_names() {
        score.value = value.min(MATCH - 1);
    }
    score.verdict = match score.value {
        MATCH.. => Verdict::Match,
        NO_MATCH.. => Verdict::Inconclusive,
        _ => Verdict::NoMatch,
    };
    score
}

/// Log10 of how much likelier the count is for a port than for an independent project.
pub fn index(locus: Locus, count: Count) -> f64 {
    let Some((_, port, other)) = LOCI.iter().find(|l| l.0 == locus) else { return 0.0 };
    if count.of == 0 {
        return 0.0;
    }
    let scale = (f64::from(count.of) / MOST).max(1.0);
    let (k, n) = (f64::from(count.shared) / scale, f64::from(count.of) / scale);
    // The ratio of two distributions can dip near the ends. Sharing more must never count for less.
    let ratio = |k: f64| {
        let other = likelihood(k, n, *other);
        let port = add_logs((1.0 - LOST).ln() + likelihood(k, n, *port), LOST.ln() + other);
        (port - other) / std::f64::consts::LN_10
    };
    (0..=k as u32).map(|j| ratio(f64::from(j))).fold(ratio(k), f64::max)
}

/// Log of the chance to share `k` of `n`, when the share follows a beta distribution.
fn likelihood(k: f64, n: f64, [a, b]: [f64; 2]) -> f64 {
    let ways = ln_gamma(n + 1.0) - ln_gamma(k + 1.0) - ln_gamma(n - k + 1.0);
    let expected = (1.0 - SURPRISE).ln() + ways + ln_beta(k + a, n - k + b) - ln_beta(a, b);
    add_logs(expected, SURPRISE.ln() - (n + 1.0).ln())
}

/// The log of the sum of two numbers that are given as logs.
fn add_logs(a: f64, b: f64) -> f64 {
    a.max(b) + (-(a - b).abs()).exp().ln_1p()
}

fn ln_beta(a: f64, b: f64) -> f64 {
    ln_gamma(a) + ln_gamma(b) - ln_gamma(a + b)
}

/// Stirling's series, shifted to where it is exact enough.
fn ln_gamma(mut x: f64) -> f64 {
    let mut shift = 0.0;
    while x < 12.0 {
        shift += x.ln();
        x += 1.0;
    }
    let y = 1.0 / (x * x);
    let series = (1.0 / 12.0 - y * (1.0 / 360.0 - y * (1.0 / 1260.0 - y / 1680.0))) / x;
    (x - 0.5) * x.ln() - x + 0.5 * (2.0 * std::f64::consts::PI).ln() + series - shift
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calibration::CHECKS;

    fn findings(counts: [(u32, u32); 7]) -> Vec<Finding> {
        LOCI.iter()
            .zip(counts)
            .map(|((locus, ..), (shared, of))| Finding { locus: *locus, all: Count { shared, of }, trimmed: Count { shared, of } })
            .collect()
    }

    #[test]
    fn agrees_with_the_script_that_made_the_calibration() {
        // Computed with scipy by `bench/calibrate.py`.
        for (locus, shared, of, want) in CHECKS {
            let got = index(locus, Count { shared, of });
            assert!((got - want).abs() < 1e-3, "{locus:?} {shared}/{of}: {got} and not {want}");
        }
    }

    #[test]
    fn the_gamma_function_is_right_to_ten_digits() {
        // From scipy.special.gammaln.
        for (x, want) in [
            (0.3634, 0.8955798678020724),
            (1.0, 0.0),
            (2.5, 0.2846828704729192),
            (11.9, 17.25847745059552),
            (12.0, 17.502307845873887),
            (57.25, 173.36191283062726),
            (5110.2952, 38523.22858770438),
        ] {
            assert!((ln_gamma(x) - want).abs() < 1e-10 * f64::max(want, 1.0), "{x}: {}", ln_gamma(x));
        }
    }

    #[test]
    fn a_port_scores_high_and_an_independent_project_low() {
        let port = score(&findings([(139, 162), (29, 36), (10, 16), (613, 845), (232, 556), (38, 40), (37, 37)]));
        assert!(port.value >= 95 && port.verdict == Verdict::Match, "{port:?}");
        assert!(port.index.iter().all(|(_, x)| *x > 0.0), "{port:?}");
        let other = score(&findings([(9, 420), (2, 150), (0, 88), (0, 900), (3, 1400), (0, 120), (0, 0)]));
        assert!(other.value <= 5 && other.verdict == Verdict::NoMatch, "{other:?}");
    }

    #[test]
    fn one_kind_of_evidence_is_not_enough() {
        let nothing = [(5, 300), (1, 100), (0, 80), (0, 600), (3, 900), (0, 90), (0, 0)];
        for i in 0..6 {
            let mut counts = nothing;
            counts[i].0 = counts[i].1;
            let s = score(&findings(counts));
            assert!(s.verdict != Verdict::Match, "{:?} {s:?}", LOCI[i].0);
        }
    }

    /// Two projects that implement AES have a `ShiftRows` and a `KeyExpansion`, because the standard does.
    #[test]
    fn names_alone_are_not_enough() {
        let aes = [(9, 33), (9, 20), (0, 2), (0, 3), (3, 158), (2, 25), (0, 0)];
        let s = score(&findings(aes));
        assert_eq!((s.value, s.verdict, s.only_names()), (79, Verdict::Inconclusive, true));
        let mut more = aes;
        more[2] = (2, 2);
        let s = score(&findings(more));
        assert_eq!((s.verdict, s.only_names()), (Verdict::Match, false), "{s:?}");
    }

    #[test]
    fn the_score_decides_the_verdict() {
        let mut seen = std::collections::BTreeSet::new();
        for k in 0..=300 {
            let s = score(&findings([(k, 300), (k / 5, 60), (k / 10, 30), (0, 80), (k / 6, 600), (0, 90), (0, 0)]));
            let want = match s.value {
                80.. => Verdict::Match,
                20.. => Verdict::Inconclusive,
                _ => Verdict::NoMatch,
            };
            assert_eq!(s.verdict, want, "{s:?}");
            seen.insert(s.value);
        }
        assert!(seen.range(80..90).count() > 0 && seen.range(20..40).count() > 0, "both limits have to be tried: {seen:?}");
    }

    #[test]
    fn missing_evidence_says_nothing() {
        for (locus, ..) in LOCI {
            assert_eq!(index(locus, Count { shared: 0, of: 0 }), 0.0);
        }
        let s = score(&findings([(0, 0); 7]));
        assert_eq!((s.value, s.verdict), (50, Verdict::TooSmall));
        // A few names are not enough to exclude anybody.
        assert_eq!(score(&findings([(0, 4), (0, 2), (0, 0), (0, 0), (0, 3), (0, 1), (0, 0)])).verdict, Verdict::TooSmall);
    }

    #[test]
    fn sharing_more_never_lowers_the_score() {
        for of in [1, 3, 10, 40, 150, 200, 1000, 50_000] {
            for (locus, ..) in LOCI {
                let mut last = f64::MIN;
                for step in 0..=40 {
                    let x = index(locus, Count { shared: of * step / 40, of });
                    assert!(x >= last - 1e-9, "{locus:?} {} of {of}: {x} after {last}", of * step / 40);
                    last = x;
                }
            }
        }
    }

    #[test]
    fn stays_within_bounds() {
        for shared in [0, 1, u32::MAX] {
            let s = score(&findings([(shared, u32::MAX); 7]));
            assert!((1..=99).contains(&s.value), "{s:?}");
            assert!(s.index.iter().all(|(_, x)| x.is_finite()), "{s:?}");
        }
    }
}
