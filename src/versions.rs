//! The releases of a project, and how to find the best one without trying them all.

use std::cmp::Reverse;
use std::collections::BTreeMap;

/// Versions tried at first, spread over the whole history.
const FIRST: usize = 8;
/// Versions tried at most. Each one is fetched and read.
const MOST: usize = 24;

/// A tag, taken apart: `release-1.2.3-beta` is `release-`, 1.2.3 and `-beta`.
fn take_apart(tag: &str) -> Option<(&str, Vec<u64>, &str)> {
    let digit = |b: u8| b.is_ascii_digit();
    let bytes = tag.as_bytes();
    // The version starts at the first digit that is followed by a dot or an underscore and another
    // digit, as in `h2-1.4`, or else at the last number.
    let starts = |i: usize| digit(bytes[i]) && (i == 0 || !digit(bytes[i - 1]));
    let number = |i: usize| bytes[i..].iter().take_while(|b| digit(**b)).count();
    let more = |i: usize| matches!(bytes.get(i), Some(b'.' | b'_')) && bytes.get(i + 1).is_some_and(|b| digit(*b));
    let all: Vec<usize> = (0..bytes.len()).filter(|i| starts(*i)).collect();
    let from = all.iter().find(|i| more(**i + number(**i))).or(all.last()).copied()?;
    let (mut at, mut numbers) = (from, Vec::new());
    loop {
        let end = at + number(at);
        numbers.push(tag[at..end].parse().ok()?);
        if !more(end) || numbers.len() == 6 {
            let before = tag[..from].strip_suffix(['v', 'V']).unwrap_or(&tag[..from]);
            return Some((before, numbers, &tag[end..]));
        }
        at = end + 1;
    }
}

/// The releases among the tags of a repository, oldest first.
pub fn releases(tags: &[String]) -> Vec<String> {
    // By the text before the number, because a repository can hold several packages.
    let mut families: BTreeMap<&str, BTreeMap<Vec<u64>, (&str, &str)>> = BTreeMap::new();
    for tag in tags {
        let Some((before, mut numbers, rest)) = take_apart(tag) else { continue };
        // 1.2 and 1.2.0 are the same.
        while numbers.len() > 1 && numbers.last() == Some(&0) {
            numbers.pop();
        }
        // A finished release comes before its previews.
        let entry = families.entry(before).or_default().entry(numbers).or_insert((tag, rest));
        if (rest.len(), tag.as_str()) < (entry.1.len(), entry.0) {
            *entry = (tag, rest);
        }
    }
    let finished = |f: &BTreeMap<Vec<u64>, (&str, &str)>| f.values().filter(|v| v.1.is_empty()).count();
    let Some(family) = families.iter().max_by_key(|(name, f)| (finished(f), f.len(), Reverse(name.len()))).map(|f| f.1) else {
        return Vec::new();
    };
    let some = finished(family) > 0;
    family.values().filter(|v| v.1.is_empty() || !some).map(|v| v.0.to_string()).collect()
}

/// The versions to try next. `tried` holds how much of the rewrite each one has.
///
/// What a rewrite shares with a version grows until the version that it was made from, and shrinks
/// after it. So it is enough to look closer and closer around the best.
pub fn next(count: usize, tried: &BTreeMap<usize, usize>) -> Vec<usize> {
    if tried.is_empty() {
        if count <= FIRST + 2 {
            return (0..count).collect();
        }
        return (0..FIRST).map(|i| i * (count - 1) / (FIRST - 1)).collect();
    }
    let best = tried.values().max().copied().unwrap_or(0);
    let ends: Vec<(usize, usize)> = tried.iter().map(|(i, n)| (*i, *n)).collect();
    let gaps = ends.windows(2).filter(|w| w[1].0 - w[0].0 > 1 && (w[0].1 == best || w[1].1 == best));
    gaps.map(|w| usize::midpoint(w[0].0, w[1].0)).take(MOST.saturating_sub(tried.len())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(tags: &str) -> String {
        releases(&tags.split(' ').map(String::from).collect::<Vec<_>>()).join(" ")
    }

    #[test]
    fn sorts_versions_as_numbers() {
        assert_eq!(sorted("v1.10.0 v1.9.0 v1.2.0 1.0.0"), "1.0.0 v1.2.0 v1.9.0 v1.10.0");
        assert_eq!(sorted("R_2_4_1 R_2_10_0 R_2_4_0"), "R_2_4_0 R_2_4_1 R_2_10_0");
        assert_eq!(sorted("h2-1.4 h2-1.3"), "h2-1.3 h2-1.4");
        assert_eq!(sorted("v3 v1 v2"), "v1 v2 v3");
    }

    #[test]
    fn leaves_out_previews_and_other_packages() {
        assert_eq!(sorted("v1.0.0 v1.1.0-beta.1 v1.1.0 v2.0.0-rc1 nightly"), "v1.0.0 v1.1.0");
        assert_eq!(sorted("core@1.0.0 core@1.1.0 cli@7.0.0 core@1.2.0"), "core@1.0.0 core@1.1.0 core@1.2.0");
        // Better than nothing.
        assert_eq!(sorted("0.1.0-alpha 0.2.0-alpha"), "0.1.0-alpha 0.2.0-alpha");
        assert_eq!(sorted("latest stable"), "");
    }

    #[test]
    fn a_version_counts_once() {
        assert_eq!(sorted("1.0 v1.0.0 1.0.1"), "1.0 1.0.1");
        assert_eq!(sorted("v2.0.0-rc.1 v2.0.0 v1.0.0"), "v1.0.0 v2.0.0");
    }

    #[test]
    fn survives_strange_tags() {
        for tag in ["", ".", "v", "1", "99999999999999999999999999.1", "é1.2", "1.2é", "1._2", "..1..2..", "1.2.3.4.5.6.7.8.9"] {
            releases(&[tag.to_string()]);
        }
        assert_eq!(sorted("99999999999999999999999999.1 1.0.0"), "1.0.0");
    }

    /// Runs the search on a history where the rewrite was made from version `from`.
    fn search(count: usize, shared: impl Fn(usize) -> usize) -> (Vec<usize>, usize) {
        let mut tried = BTreeMap::new();
        loop {
            let now = next(count, &tried);
            if now.is_empty() {
                break;
            }
            for i in now {
                assert!(i < count);
                assert!(tried.insert(i, shared(i)).is_none(), "{i} was tried twice");
            }
        }
        let best = tried.values().max().unwrap();
        (tried.iter().filter(|t| t.1 == best).map(|t| *t.0).collect(), tried.len())
    }

    #[test]
    fn finds_the_version_in_a_long_history() {
        for count in [1, 2, 9, 10, 11, 40, 100, 377, 1000] {
            for from in 0..count {
                let (best, tried) = search(count, |i| 5000 - i.abs_diff(from));
                assert_eq!(best, [from], "of {count}");
                assert!(tried <= MOST, "{tried} of {count}");
            }
        }
    }

    #[test]
    fn versions_without_a_difference_all_fit() {
        // Nothing changed between 50 and 55.
        let (best, tried) = search(100, |i| 500 - 50usize.saturating_sub(i) - i.saturating_sub(55));
        assert_eq!((best.first(), best.last()), (Some(&50), Some(&55)), "{best:?}");
        assert!(tried <= MOST);
        // Nothing in common at all.
        assert!(search(500, |_| 0).1 <= MOST);
    }
}
