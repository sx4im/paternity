//! Numbers as evidence: `0x1F`, `31` and `31u8` are the same value, and most values are
//! too common to mean anything.

/// The value of a numeric literal, written one way.
pub fn canonical(literal: &str) -> Option<String> {
    if literal.len() > 80 {
        return None;
    }
    let s: String = literal.chars().filter(|c| *c != '_' && *c != '\'').map(|c| c.to_ascii_lowercase()).collect();
    for (prefix, radix) in [("0x", 16), ("0b", 2), ("0o", 8)] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return integer(rest, radix);
        }
    }
    // Old octal, such as file modes.
    if s.len() > 2 && s.starts_with('0') && s.bytes().all(|c| (b'0'..b'8').contains(&c)) {
        return integer(&s[1..], 8);
    }
    let body = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    if is_suffix(&s[body..]) {
        return s[..body].parse::<u128>().ok().map(|n| n.to_string());
    }
    // A float: cut the suffix, keep the exponent.
    let bytes = s.as_bytes();
    let mut end = 0;
    while end < bytes.len() {
        let c = bytes[end];
        let digit = bytes.get(end + 1).is_some_and(u8::is_ascii_digit);
        let signed = matches!(bytes.get(end + 1), Some(b'+' | b'-')) && bytes.get(end + 2).is_some_and(u8::is_ascii_digit);
        match c {
            b'0'..=b'9' | b'.' => end += 1,
            b'e' if digit => end += 1,
            b'e' if signed => end += 2,
            _ => break,
        }
    }
    if end == 0 || !is_suffix(&s[end..]) || !s[..end].contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let v: f64 = s[..end].parse().ok()?;
    if !v.is_finite() {
        return None;
    }
    Some(if v == 0.0 || (1e-9..1e15).contains(&v) { format!("{v}") } else { format!("{v:e}") })
}

fn integer(s: &str, radix: u32) -> Option<String> {
    let end = s.find(|c: char| !c.is_digit(radix)).unwrap_or(s.len());
    if !is_suffix(&s[end..]) {
        return None;
    }
    u128::from_str_radix(&s[..end], radix).ok().map(|n| n.to_string())
}

fn is_suffix(s: &str) -> bool {
    matches!(
        s,
        "" | "u"
            | "l"
            | "ul"
            | "lu"
            | "ull"
            | "llu"
            | "ll"
            | "n"
            | "i"
            | "j"
            | "f"
            | "d"
            | "m"
            | "z"
            | "uz"
            | "f32"
            | "f64"
            | "usize"
            | "isize"
    ) || (s.starts_with(['u', 'i']) && matches!(&s[1..], "8" | "16" | "32" | "64" | "128"))
}

/// Is this value odd enough to be worth comparing? Small, round and power-of-two values
/// are not.
pub fn is_distinctive(canonical: &str) -> bool {
    let Ok(n) = canonical.parse::<u128>() else {
        let Ok(v) = canonical.parse::<f64>() else { return false };
        let digits = canonical.split('e').next().unwrap_or("").bytes().filter(u8::is_ascii_digit);
        let digits: Vec<u8> = digits.skip_while(|c| *c == b'0').collect();
        let halves = (v * 1024.0).fract() == 0.0;
        return digits.len() >= 3 && !halves;
    };
    if n < 100 || (1900..=2100).contains(&n) {
        return false;
    }
    if n.is_power_of_two() || (n - 1).is_power_of_two() || n.checked_add(1).is_none_or(u128::is_power_of_two) {
        return false;
    }
    let digits = n.to_string();
    let significant = digits.trim_end_matches('0');
    if significant.len() < digits.len() && significant.len() <= 2 {
        return false;
    }
    // Bit masks: 0x55555555, 0x0F0F0F0F, 0xFFFF0000.
    let bytes: Vec<u8> = n.to_be_bytes().into_iter().skip_while(|b| *b == 0).collect();
    let mask = |b: &u8| matches!(b, 0 | 0xFF | 0x55 | 0xAA | 0x0F | 0xF0 | 0x33 | 0xCC | 0x80 | 0x7F | 0x01 | 0xFE);
    !(bytes.len() >= 2 && bytes.iter().all(mask))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_value_has_one_spelling() {
        for (a, want) in [
            ("31", "31"),
            ("0x1F", "31"),
            ("0b11111", "31"),
            ("0o37", "31"),
            ("31u8", "31"),
            ("31UL", "31"),
            ("31n", "31"),
            ("3_1", "31"),
            ("3'1", "31"),
            ("31.0", "31"),
            ("31.0f", "31"),
            ("31f64", "31"),
            ("0x1Full", "31"),
            ("0.5", "0.5"),
            (".5", "0.5"),
            ("0.50f", "0.5"),
            ("5e-1", "0.5"),
            ("1e3", "1000"),
            ("0", "0"),
            ("0xffffffffffffffff", "18446744073709551615"),
            ("0xCC9E2D51", "3432918353"),
            ("0xdeadbeefu32", "3735928559"),
            ("0755", "493"),
            ("07", "7"),
            ("089", "89"),
            ("1e+3", "1000"),
            ("1.5e3f", "1500"),
            ("1e15", "1e15"),
            ("1e16", "1e16"),
            ("0.0", "0"),
            ("12345678901234567890123ull", "12345678901234567890123"),
            ("1e-10", "1e-10"),
            ("999999999999999.0", "999999999999999"),
        ] {
            assert_eq!(canonical(a).as_deref(), Some(want), "{a}");
        }
    }

    #[test]
    fn nonsense_is_not_a_number() {
        for a in ["", "0x", "abc", "1.2.3", "0xzz", "1e999999", "e5", "_", "1e", "1e+", "1e-x", "12px", "12u7", "."] {
            assert_eq!(canonical(a), None, "{a}");
        }
        assert_eq!(canonical(&"9".repeat(5000)), None);
    }

    #[test]
    fn odd_values_are_distinctive() {
        for a in [
            "3432918353",
            "258",
            "65521",
            "5552",
            "0.7071",
            "573",
            "32753",
            "1779033703",
            "101",
            "1899",
            "2101",
            "1230",
            "0.00123",
            "254",
            "204",
        ] {
            assert!(is_distinctive(a), "{a}");
        }
    }

    #[test]
    fn common_values_are_not() {
        for a in [
            "0",
            "7",
            "42",
            "99",
            "100",
            "255",
            "256",
            "257",
            "1900",
            "2100",
            "1023",
            "1025",
            "1200",
            "0.125",
            "0.012",
            "1.0009765625",
            "1000",
            "1024",
            "3600",
            "65535",
            "65536",
            "1500",
            "2000000",
            "4294967295",
            "2147483647",
            "0.5",
            "0.25",
            "1.5",
            "2024",
            "1999",
            "1431655765",
            "252645135",
            "4294901760",
            "16777215",
        ] {
            assert!(!is_distinctive(a), "{a}");
        }
    }
}
