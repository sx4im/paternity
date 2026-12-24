//! What is not compared. Every report has to say it, because somebody could hide a copy there.

use crate::excerpt::clean;
use crate::json::Value;
use crate::roles::Role;
use crate::term::number;
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// Places that a report keeps for each reason, and those that it names in a sentence.
const KEPT: usize = 100;
const NAMED: usize = 5;

/// Why a file is not compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    Test,
    Vendored,
    Submodule,
    Generated,
    Minified,
    Hidden,
    TooLarge,
    Unreadable,
}

impl Why {
    /// Nothing if files with this role are compared, or hold no code.
    pub fn of(role: Role) -> Option<Why> {
        match role {
            Role::Test => Some(Why::Test),
            Role::Vendored => Some(Why::Vendored),
            Role::Generated => Some(Why::Generated),
            Role::Minified => Some(Why::Minified),
            Role::Hidden => Some(Why::Hidden),
            Role::Code | Role::Docs | Role::Other => None,
        }
    }

    /// In JSON, and in words: one file and several.
    fn names(self) -> [&'static str; 3] {
        match self {
            Why::Test => ["tests", "test file", "test files"],
            Why::Vendored => ["vendored", "bundled file", "bundled files"],
            Why::Submodule => ["submodules", "submodule", "submodules"],
            Why::Generated => ["generated", "generated file", "generated files"],
            Why::Minified => ["minified", "minified file", "minified files"],
            Why::Hidden => ["hidden", "hidden file", "hidden files"],
            Why::TooLarge => ["too_large", "file over 1.5 MB", "files over 1.5 MB"],
            Why::Unreadable => ["unreadable", "unreadable file or folder", "unreadable files or folders"],
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LeftOut(BTreeMap<Why, Files>);

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Files {
    count: usize,
    /// Folders and files by name, with the number of files in each.
    places: BTreeMap<String, usize>,
    /// How many other places there are.
    more: usize,
}

impl Files {
    /// The places with the most files first.
    fn sorted(&self) -> Vec<(&str, usize)> {
        let mut all: Vec<_> = self.places.iter().map(|(name, count)| (name.as_str(), *count)).collect();
        all.sort_by_key(|place| Reverse(place.1));
        all
    }
}

impl LeftOut {
    /// Adds a file. Its place is the folder that is left out as a whole, or the file itself.
    pub fn add(&mut self, why: Why, place: &str) {
        let files = self.0.entry(why).or_default();
        files.count += 1;
        *files.places.entry(place.into()).or_default() += 1;
    }

    /// For a report: the names are safe to show, and there are not too many.
    pub fn shown(&self) -> LeftOut {
        let short = |files: &Files| {
            let mut places = BTreeMap::new();
            for (name, count) in files.sorted().into_iter().take(KEPT) {
                *places.entry(clean(name)).or_default() += count;
            }
            Files { count: files.count, places, more: files.places.len().saturating_sub(KEPT) }
        };
        LeftOut(self.0.iter().map(|(why, files)| (*why, short(files))).collect())
    }

    /// `show` prepares the name of a place.
    pub fn words(&self, show: &dyn Fn(&str) -> String) -> String {
        let some = self.0.iter().map(|(why, files)| {
            let [_, one, many] = why.names();
            let names: Vec<String> = files.sorted().into_iter().take(NAMED).map(|place| show(place.0)).collect();
            let more = files.places.len() - names.len() + files.more;
            let last = if more > 0 { format!(" and {} more", number(more)) } else { String::new() };
            format!("{} {} ({}{last})", number(files.count), if files.count == 1 { one } else { many }, names.join(", "))
        });
        some.collect::<Vec<_>>().join(", ")
    }

    /// A line for a report about several projects, if there is something to say.
    pub fn line(&self, name: &str, show: &dyn Fn(&str) -> String) -> Option<String> {
        (!self.0.is_empty()).then(|| format!("Not compared in {}: {}", show(name), self.words(show)))
    }

    pub fn json(&self) -> Value {
        let int = |n: usize| Value::Int(n as u64);
        let place = |(name, count): (&str, usize)| Value::Map(vec![("name", Value::Text(name.into())), ("files", int(count))]);
        let files = |(why, files): (&Why, &Files)| {
            Value::Map(vec![
                ("kind", Value::Text(why.names()[0].into())),
                ("files", int(files.count)),
                ("places", Value::List(files.sorted().into_iter().map(place).collect())),
                ("more_places", int(files.more)),
            ])
        };
        Value::List(self.0.iter().map(files).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left_out(files: &[(Why, &str)]) -> LeftOut {
        let mut all = LeftOut::default();
        files.iter().for_each(|(why, place)| all.add(*why, place));
        all
    }

    #[test]
    fn names_the_largest_places() {
        assert_eq!(LeftOut::default().line("x", &str::to_string), None);
        let vendor = [(Why::Vendored, "vendor"); 3];
        let caches: Vec<_> = ["a", "b", "c", "d", "e", "f"].map(|name| (Why::Vendored, name)).to_vec();
        let all = left_out(&[&caches[..], &vendor, &[(Why::Submodule, "zlib")]].concat());
        let line = all.shown().line("x", &|name| format!("[{name}]")).unwrap();
        assert_eq!(line, "Not compared in [x]: 9 bundled files ([vendor], [a], [b], [c], [d] and 2 more), 1 submodule ([zlib])");
    }

    #[test]
    fn counts_the_places_that_a_report_has_no_room_for() {
        let names: Vec<String> = (0..KEPT + 7).map(|i| format!("lib/{i}/vendor\u{1b}")).collect();
        let all = left_out(&names.iter().map(|name| (Why::Vendored, name.as_str())).collect::<Vec<_>>()).shown();
        assert!(all.words(&str::to_string).ends_with(&format!(" and {} more)", KEPT + 7 - NAMED)));
        let json = all.json().pretty();
        assert_eq!(json.matches("\"name\"").count(), KEPT);
        assert!(json.contains("\"more_places\": 7") && json.contains(&format!("\"files\": {}", KEPT + 7)), "{json}");
        assert!(!all.words(&str::to_string).contains('\u{1b}'));
    }
}
