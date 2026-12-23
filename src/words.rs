//! Splits identifiers into words, so that names can be compared across languages.

/// Longest identifier worth splitting. Anything longer is generated or mangled.
const MAX_IDENT: usize = 96;

/// Splits an identifier into lowercase words.
///
/// `parseLinkLabel`, `parse_link_label` and `PARSE_LINK_LABEL` all give
/// `["parse", "link", "label"]`.
pub fn split(ident: &str) -> Vec<String> {
    if ident.len() > MAX_IDENT {
        return Vec::new();
    }
    let chars: Vec<char> = ident.chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            flush(&mut word, &mut words);
            continue;
        }
        if i > 0 && starts_word(chars[i - 1], c, chars.get(i + 1).copied()) {
            flush(&mut word, &mut words);
        }
        word.extend(c.to_lowercase());
    }
    flush(&mut word, &mut words);
    // `m_lastLine` and `mLastLine` are `lastLine` with a "member" prefix.
    if words.len() > 1 && words[0] == "m" && words[1].chars().next().is_some_and(char::is_alphabetic) {
        words.remove(0);
    }
    words
}

fn flush(word: &mut String, words: &mut Vec<String>) {
    if !word.is_empty() {
        words.push(std::mem::take(word));
    }
}

/// Does a new word start at `c`, given its neighbours?
fn starts_word(prev: char, c: char, next: Option<char>) -> bool {
    if prev.is_numeric() != c.is_numeric() {
        return true;
    }
    if !c.is_uppercase() {
        return false;
    }
    // `linkLabel` splits before L. `HTMLParser` splits before P, not inside HTML.
    prev.is_lowercase() || (prev.is_uppercase() && next.is_some_and(char::is_lowercase))
}

/// The form used to compare names: words joined with `_`.
///
/// Returns `None` for names too short to say anything, such as `i`, `x2` or `tmp`.
pub fn canonical(ident: &str) -> Option<String> {
    let words = split(ident);
    let letters: usize = words.iter().flat_map(|w| w.chars()).filter(|c| c.is_alphabetic()).count();
    if letters < 4 {
        return None;
    }
    Some(words.join("_"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(ident: &str) -> String {
        split(ident).join(" ")
    }

    #[test]
    fn every_naming_style_gives_the_same_words() {
        for ident in [
            "parseLinkLabel",
            "ParseLinkLabel",
            "parse_link_label",
            "PARSE_LINK_LABEL",
            "parse-link-label",
            "_parseLinkLabel",
            "__parse_link_label__",
            "$parseLinkLabel",
        ] {
            assert_eq!(s(ident), "parse link label", "{ident}");
        }
    }

    #[test]
    fn keeps_acronyms_whole() {
        assert_eq!(s("parseHTMLBlock"), "parse html block");
        assert_eq!(s("HTMLParser"), "html parser");
        assert_eq!(s("toURL"), "to url");
    }

    #[test]
    fn separates_digits() {
        assert_eq!(s("utf8Decode"), "utf 8 decode");
        assert_eq!(s("scan_url2"), "scan url 2");
        assert_eq!(s("scanUrl2"), "scan url 2");
    }

    #[test]
    fn drops_the_member_prefix_used_in_cpp() {
        assert_eq!(s("m_lastLine"), "last line");
        assert_eq!(s("mLastLine"), "last line");
        assert_eq!(s("m"), "m");
        assert_eq!(s("m2"), "m 2");
    }

    #[test]
    fn handles_letters_outside_ascii() {
        assert_eq!(s("naïveCount"), "naïve count");
        assert_eq!(s("名前_表"), "名前 表");
        assert_eq!(s("ÄpfelZahl"), "äpfel zahl");
    }

    #[test]
    fn empty_and_symbol_only_names_give_nothing() {
        assert!(split("").is_empty());
        assert!(split("___").is_empty());
        assert!(split("$").is_empty());
    }

    #[test]
    fn refuses_mangled_names() {
        assert!(split(&"a".repeat(MAX_IDENT + 1)).is_empty());
        assert_eq!(split(&"a".repeat(MAX_IDENT)).len(), 1);
    }

    #[test]
    fn canonical_form_needs_enough_letters_to_mean_something() {
        assert_eq!(canonical("parseLinkLabel").as_deref(), Some("parse_link_label"));
        assert_eq!(canonical("lheading").as_deref(), Some("lheading"));
        assert_eq!(canonical("bMarks").as_deref(), Some("b_marks"));
        assert_eq!(canonical("i"), None);
        assert_eq!(canonical("x2"), None);
        assert_eq!(canonical("_"), None);
        assert_eq!(canonical("tmp"), None);
    }
}
