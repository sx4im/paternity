//! Pictures as SVG: the film with the bands, the scores of known projects, and the map of the
//! functions. They work without scripts: what a mark stands for appears when the pointer is on it.

use crate::calibration::{OTHERS, PORTS};
use crate::compare::Locus;
use crate::report::Report;
use crate::score::Verdict;
use crate::term::fit;
use std::fmt::Write;

/// More dots than this can't be told apart.
const DOTS: usize = 3000;

/// Text that is safe between tags and inside a quoted attribute.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(crate::excerpt::visible(c)),
        }
    }
    out
}

/// Where the parts of the film are.
struct Film {
    left: f32,
    top: f32,
    width: f32,
    /// Height of a lane, and of the space between the lanes.
    lane: f32,
    gap: f32,
}

impl Film {
    fn draw(&self, r: &Report, out: &mut String) {
        // The kinds share one scale, so that a band is as wide as any other.
        let most = r.bands.iter().map(|b| b.1.len()).max().unwrap_or(0).clamp(12, 36);
        let step = self.width / r.bands.len().max(1) as f32;
        let slot = step * 0.87 / most as f32;
        let lanes = [self.top, self.top + self.lane + self.gap];
        let names = r.names();
        for (n, y) in lanes.iter().enumerate() {
            let name = escape(&fit(&names[n], 15));
            let _ = write!(out, r#"<text class="lane" x="{:.1}" y="{:.1}">{name}</text>"#, self.left - 162.0, y + self.lane / 2.0 + 6.0);
        }
        for (i, (locus, bands)) in r.bands.iter().enumerate() {
            let x = self.left + step * i as f32;
            let label = locus.label().trim_start_matches("Rare ");
            let label = label[..1].to_uppercase() + &label[1..];
            let _ = write!(out, r#"<text class="kind" x="{x:.1}" y="{:.1}">{label}</text>"#, self.top - 16.0);
            if bands.is_empty() {
                let y = lanes[0] + self.lane + self.gap / 2.0 + 5.0;
                let _ = write!(out, r#"<text class="none" x="{x:.1}" y="{y:.1}">none to compare</text>"#);
            }
            for (k, band) in bands.iter().enumerate() {
                let (shared, center) = (band.own == [true, true], x + slot * (k as f32 + 0.5));
                let wide = if shared { slot * 0.8 } else { slot * 0.36 };
                let _ = write!(out, r#"<g class="{}">"#, if shared { "band both" } else { "band" });
                // The pointer finds a strip more easily than a thin line.
                let height = 2.0 * self.lane + self.gap;
                let _ = write!(
                    out,
                    r#"<rect class="hit" x="{:.1}" y="{:.1}" width="{slot:.1}" height="{height:.1}"/>"#,
                    center - slot / 2.0,
                    self.top
                );
                if shared {
                    let _ = write!(
                        out,
                        r#"<rect class="tie" x="{:.1}" y="{:.1}" width="1.2" height="{:.1}"/>"#,
                        center - 0.6,
                        lanes[0] + self.lane,
                        self.gap
                    );
                }
                for y in lanes.iter().zip(band.own).filter(|l| l.1).map(|l| l.0) {
                    let _ = write!(
                        out,
                        r#"<rect class="ink" x="{:.1}" y="{y:.1}" width="{wide:.1}" height="{:.1}" rx="1"/>"#,
                        center - wide / 2.0,
                        self.lane
                    );
                }
                let who = match band.own {
                    [true, true] => "both",
                    [true, false] => "only the original",
                    _ => "only the rewrite",
                };
                let y = lanes[1] + self.lane + 27.0;
                let _ = write!(
                    out,
                    r#"<text class="say" x="{:.1}" y="{y:.1}">{} <tspan class="who">({who})</tspan></text></g>"#,
                    self.left,
                    escape(&fit(&band.label, 90))
                );
            }
        }
    }
}

/// The colours and blur that make bands look like bands on a film.
const FILM_STYLE: &str = concat!(
    ".film{fill:#D3DFEA}.lane{font:600 19px var(--head,\"Arial Narrow\",Arial,sans-serif);fill:#14202E}",
    ".kind,.none,.say,.key{font:15px var(--body,Arial,sans-serif);fill:#33465A}.none{fill:#5C7087}",
    ".ink{fill:#5C7087}.both .ink{fill:#1B4BB8}.tie{fill:#1B4BB8;opacity:.35}.hit{fill:transparent}",
    ".say{visibility:hidden}.who{fill:#5C7087}.band:hover .say{visibility:visible}.band:hover .hit{fill:#fff;opacity:.55}",
);

/// The film for the HTML page.
pub fn film(r: &Report) -> String {
    let film = Film { left: 186.0, top: 58.0, width: 904.0, lane: 62.0, gap: 20.0 };
    let mut out = String::from(r#"<svg class="gel" viewBox="0 0 1100 246" role="img" aria-label=""#);
    let _ = write!(out, "{}\">", escape(&spoken(r)));
    let _ = write!(
        out,
        r#"<defs><filter id="soft" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="0.5 1.1"/></filter></defs><style>{FILM_STYLE}.ink{{filter:url(#soft)}}</style>"#
    );
    // A corner is cut off, as on real film, so that it can't be put in the wrong way round.
    out.push_str(r#"<path class="film" d="M0 0H1072L1100 28V246H0Z"/>"#);
    film.draw(r, &mut out);
    out.push_str("</svg>");
    out
}

/// The film in words.
fn spoken(r: &Report) -> String {
    let mut out = String::from("Markers of both projects as bands.");
    for (locus, bands) in &r.bands {
        let both = bands.iter().filter(|b| b.own == [true, true]).count();
        let _ = write!(out, " {}: {both} of {} drawn are in both.", locus.label(), bands.len());
    }
    out
}

/// A picture to share: names, verdict and film.
pub fn card(r: &Report) -> String {
    let film = Film { left: 218.0, top: 312.0, width: 936.0, lane: 72.0, gap: 22.0 };
    let title = match r.score.verdict {
        Verdict::Match => "Match".to_string(),
        Verdict::Partial => "Partial match".to_string(),
        Verdict::Inconclusive => "Inconclusive".to_string(),
        Verdict::NoMatch => "No match".to_string(),
        Verdict::TooSmall => "Too small to tell".to_string(),
    };
    let mut out = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="paternity" viewBox="0 0 1200 630" width="1200" height="630" role="img" aria-label=""#,
    );
    let _ = write!(out, "{}\">\n<!-- {} -->", escape(&format!("{} {}", r.title(), spoken(r))), crate::MADE_WITH);
    let _ = write!(
        out,
        r#"<defs><filter id="soft" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="0.5 1.1"/></filter></defs><style>{FILM_STYLE}.ink{{filter:url(#soft)}}.page{{fill:#FBFCFD}}.names{{font:600 44px "Arial Narrow",Arial,sans-serif;fill:#14202E}}.verdict{{font:600 34px "Arial Narrow",Arial,sans-serif;fill:#14202E}}.note{{font:20px Arial,sans-serif;fill:#55657A}}</style>"#
    );
    out.push_str(r#"<rect class="page" width="1200" height="630"/><path class="film" d="M40 232H1128L1160 264V536H40Z"/>"#);
    for (n, y) in [(0, 84.0), (1, 138.0)] {
        let _ = write!(out, r#"<text class="names" x="40" y="{y}">{}</text>"#, escape(&fit(&r.parties[n].name, 50)));
    }
    let score = if r.score.verdict == Verdict::TooSmall { String::new() } else { format!(", score {} of 99", r.score.value) };
    let _ = write!(out, r#"<text class="verdict" x="40" y="198">{title}{score}</text>"#);
    film.draw(r, &mut out);
    out.push_str(r#"<g class="both"><rect class="ink" x="40" y="566" width="6" height="26" rx="1"/></g><text class="note" x="56" y="586">both have it</text>"#);
    out.push_str(
        r#"<rect class="ink" x="196" y="566" width="3" height="26" rx="1"/><text class="note" x="209" y="586">only this one</text>"#,
    );
    for (y, text) in [(576, "npx paternity, a paternity test for code"), (604, "It measures similarity and can't tell who read what.")] {
        let _ = write!(out, r#"<text class="note" x="1160" y="{y}" text-anchor="end">{text}</text>"#);
    }
    out.push_str("</svg>\n");
    out
}

/// Every project of the calibration as a dot, ports above the line and independent ones below, with the
/// place of this score.
pub fn scores(r: &Report) -> String {
    const BIN: usize = 5;
    const DOT: f32 = 6.0;
    const LEFT: f32 = 10.0;
    let bin = 1080.0 / (100 / BIN) as f32;
    let across = (bin * 0.9 / DOT) as usize;
    let rows = |scores: &[u8]| {
        let mut counts = [0; 100 / BIN];
        scores.iter().for_each(|s| counts[usize::from(*s) / BIN] += 1);
        counts
    };
    let (above, below) = (rows(&PORTS), rows(&OTHERS));
    let deep = |counts: &[usize]| counts.iter().map(|n| n.div_ceil(across)).max().unwrap_or(0) as f32 * DOT;
    let line = 44.0 + deep(&above).max(40.0);
    let height = line + deep(&below).max(40.0) + 34.0;
    let mut out = format!(r#"<svg class="scores" viewBox="0 0 1100 {height:.0}" role="img" aria-label=""#);
    let all = |scores: &[u8], from: u8| scores.iter().filter(|s| **s >= from).count();
    let _ = write!(
        out,
        "{} of {} known ports score 80 or more. {} of {} independent projects do. This pair scores {}.\">",
        all(&PORTS, 80),
        PORTS.len(),
        all(&OTHERS, 80),
        OTHERS.len(),
        r.score.value
    );
    for (counts, class, up) in [(&above, "ports", true), (&below, "others", false)] {
        let _ = write!(out, r#"<g class="{class}">"#);
        for (b, n) in counts.iter().enumerate() {
            for k in 0..*n {
                let x = LEFT + bin * b as f32 + bin * 0.05 + DOT * ((k % across) as f32 + 0.5);
                let away = DOT * ((k / across) as f32 + 0.5) + 5.0;
                let y = if up { line - away } else { line + away };
                let _ = write!(out, r#"<circle cx="{x:.1}" cy="{y:.1}" r="2.3"/>"#);
            }
        }
        out.push_str("</g>");
    }
    let at = |score: f32| LEFT + 1080.0 * score / 100.0;
    let _ = write!(out, r#"<rect class="axis" x="{LEFT}" y="{:.1}" width="1080" height="1.4"/>"#, line - 0.7);
    for tick in [20.0, 80.0] {
        let _ = write!(out, r#"<rect class="tick" x="{:.1}" y="30" width="1" height="{:.1}"/>"#, at(tick), height - 62.0);
        let _ = write!(out, r#"<text class="small" x="{:.1}" y="{:.1}" text-anchor="middle">{tick}</text>"#, at(tick), height - 12.0);
    }
    for (x, text) in [(at(10.0), "no match"), (at(50.0), "inconclusive"), (at(90.0), "match")] {
        let _ = write!(out, r#"<text class="small" x="{x:.1}" y="{:.1}" text-anchor="middle">{text}</text>"#, height - 12.0);
    }
    let here = at(f32::from(r.score.value));
    let _ = write!(out, r#"<rect class="here" x="{:.1}" y="28" width="3" height="{:.1}" rx="1.5"/>"#, here - 1.5, height - 60.0);
    let end = if r.score.value > 85 {
        "end"
    } else if r.score.value < 15 {
        "start"
    } else {
        "middle"
    };
    let _ = write!(out, r#"<text class="this" x="{here:.1}" y="20" text-anchor="{end}">this pair, {}</text></svg>"#, r.score.value);
    out
}

/// A row of the evidence on an axis from 0 to 100%: the usual range of ports, that of independent
/// projects, and this pair.
pub fn range(ports: [f32; 2], others: [f32; 2], here: Option<f32>) -> String {
    let mut out = String::from(
        r#"<svg class="range" width="100%" height="30" aria-hidden="true"><rect class="axis" y="14.5" width="100%" height="1"/>"#,
    );
    for (class, y, [from, to]) in [("ports", 4.0, ports), ("others", 20.0, others)] {
        let _ = write!(out, r#"<rect class="{class}" x="{from:.1}%" y="{y}" width="{:.1}%" height="6" rx="3"/>"#, (to - from).max(0.6));
    }
    if let Some(x) = here {
        // Keeps the dot inside of the picture.
        let _ = write!(out, r#"<circle class="here" cx="{:.1}%" cy="15" r="6.5"/>"#, x.clamp(0.7, 99.3));
    }
    out.push_str("</svg>");
    out
}

/// The map of the functions: a dot for each pair of twins, at its place in both projects.
pub fn map(r: &Report) -> String {
    const SIZE: f32 = 520.0;
    const AT: f32 = 24.0;
    let starts = r.tracks.each_ref().map(|t| {
        let mut sum = 0;
        t.iter().map(|t| (sum, sum += t.functions).0).collect::<Vec<usize>>()
    });
    let total = r.tracks.each_ref().map(|t| t.iter().map(|t| t.functions).sum::<usize>().max(1) as f32);
    let mut out = r#"<svg class="map" viewBox="0 0 560 590" role="img" aria-label="The order of the twins in both projects.""#.to_string();
    let _ = write!(out, r#"><rect class="field" x="{AT}" y="{AT}" width="{SIZE}" height="{SIZE}"/>"#);
    for (n, starts) in starts.iter().enumerate().filter(|(_, s)| s.len() <= 60) {
        for start in starts.iter().skip(1) {
            let at = AT + SIZE * *start as f32 / total[n];
            let (x, y, w, h) = if n == 0 { (at, AT, 0.8, SIZE) } else { (AT, at, SIZE, 0.8) };
            let _ = write!(out, r#"<rect class="edge" x="{x:.1}" y="{y:.1}" width="{w}" height="{h}"/>"#);
        }
    }
    let every = r.matches.len().div_ceil(DOTS).max(1);
    let radius = (60.0 / (r.matches.len() as f32).sqrt()).clamp(2.2, 5.0);
    for m in r.matches.iter().step_by(every) {
        let [x, y] = [0, 1].map(|n| {
            let place = starts[n].get(m.files[n] as usize).copied().unwrap_or(0) + m.at[n] as usize;
            AT + SIZE * ((place as f32 + 0.5) / total[n]).min(1.0)
        });
        let _ = write!(
            out,
            r#"<g class="dot"><circle class="hit" cx="{x:.1}" cy="{y:.1}" r="9"/><circle cx="{x:.1}" cy="{y:.1}" r="{radius:.1}"/>"#
        );
        let _ = write!(
            out,
            r#"<text class="say" x="{AT}" y="16">{}, {}</text></g>"#,
            escape(&fit(&m.names[0], 30)),
            escape(&fit(&m.names[1], 30))
        );
    }
    let names = r.names().map(|n| escape(&fit(&n, 24)));
    let _ = write!(out, r#"<text class="small" x="{AT}" y="568">Across: functions of {}, first to last</text>"#, names[0]);
    let _ = write!(out, r#"<text class="small" x="{AT}" y="586">Down: functions of {}</text></svg>"#, names[1]);
    out
}

/// Is there anything to draw a map of?
pub fn has_map(r: &Report) -> bool {
    r.matches.len() > 3 && r.rows.iter().any(|row| row.locus == Locus::Order && row.count.of > 0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::report::tests::example;

    /// Reads markup the strict way: every tag is closed, every attribute is quoted, and nothing else
    /// contains a bracket. Returns the tags with their attributes.
    pub fn tags(markup: &str) -> Vec<(String, Vec<(String, String)>)> {
        const VOID: [&str; 3] = ["meta", "br", "wbr"];
        let (mut out, mut open, mut rest) = (Vec::new(), Vec::new(), markup);
        while let Some(i) = rest.find('<') {
            assert!(!rest[..i].contains('>') || open.last().is_some_and(|t| t == "style"), "a bracket in {:?}", &rest[..i]);
            rest = &rest[i + 1..];
            if let Some(comment) = rest.strip_prefix("!--") {
                rest = &comment[comment.find("-->").expect("an open comment") + 3..];
                continue;
            }
            if let Some(close) = rest.strip_prefix('/') {
                let end = close.find('>').unwrap();
                assert_eq!(open.pop().as_deref(), Some(&close[..end]), "wrong order of tags");
                rest = &close[end + 1..];
                continue;
            }
            let end = rest.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap();
            let name = rest[..end].to_string();
            rest = rest[end..].trim_start();
            let mut attributes = Vec::new();
            while !rest.starts_with(['>', '/']) {
                let (key, value) = rest.split_once('=').map_or((rest, ""), |x| x);
                if key.contains('>') || key.contains(' ') {
                    // An attribute without a value.
                    let end = rest.find([' ', '>']).unwrap();
                    attributes.push((rest[..end].to_string(), String::new()));
                    rest = rest[end..].trim_start();
                    continue;
                }
                let value = value.strip_prefix('"').unwrap_or_else(|| panic!("{key} of {name} is not quoted"));
                let end = value.find('"').unwrap();
                attributes.push((key.to_string(), value[..end].to_string()));
                rest = value[end + 1..].trim_start();
            }
            let closed = rest.starts_with('/');
            rest = &rest[rest.find('>').unwrap() + 1..];
            if !closed && !VOID.contains(&name.as_str()) && name != "!doctype" {
                open.push(name.clone());
            }
            out.push((name, attributes));
        }
        assert!(open.is_empty(), "still open: {open:?}");
        out
    }

    fn nasty() -> Report {
        let mut r = example();
        for p in &mut r.parties {
            p.name = "a/<script>alert(1)</script>\"'&\u{202e}".into();
        }
        for (_, bands) in &mut r.bands {
            bands.iter_mut().for_each(|b| b.label = "</text><img src=x onerror=alert(1)>".into());
        }
        r.matches.iter_mut().for_each(|m| m.names = ["\"><script>".into(), "</svg>".into()]);
        r
    }

    #[test]
    fn a_shared_picture_says_what_it_can_not_tell() {
        let picture = card(&example());
        assert!(picture.contains("npx paternity") && picture.contains("can't tell who read what"), "{picture}");
    }

    #[test]
    fn every_picture_is_well_formed_and_harmless() {
        for r in [example(), nasty()] {
            for svg in
                [film(&r), card(&r), scores(&r), map(&r), range([20.0, 80.0], [0.0, 0.0], Some(100.0)), range([0.0; 2], [0.0; 2], None)]
            {
                for (name, attributes) in tags(&svg) {
                    assert!(
                        ["svg", "g", "rect", "circle", "path", "text", "tspan", "defs", "filter", "feGaussianBlur", "style"]
                            .contains(&name.as_str()),
                        "{name}"
                    );
                    assert!(attributes.iter().all(|(k, _)| !k.starts_with("on") && !k.contains("href") && k != "style"), "{attributes:?}");
                    let numbers = attributes.iter().filter(|(k, _)| ["x", "y", "cx", "cy", "width", "height", "r"].contains(&k.as_str()));
                    for (k, v) in numbers {
                        assert!(v.trim_end_matches('%').parse::<f32>().is_ok_and(|n| n.is_finite()), "{name} {k}={v}");
                    }
                }
                assert!(!svg.contains('\u{202e}') && !svg.contains("<script") && !svg.contains("<img"));
            }
        }
    }

    #[test]
    fn a_shared_band_is_in_both_lanes() {
        let r = example();
        let svg = film(&r);
        let count = |own: [bool; 2]| r.bands.iter().flat_map(|b| &b.1).filter(|b| b.own == own).count();
        let (both, one) = (count([true, true]), count([true, false]) + count([false, true]));
        assert!(both > 10 && one > 3, "{both} {one}");
        assert_eq!(svg.matches("class=\"band both\"").count(), both);
        assert_eq!(svg.matches("class=\"ink\"").count(), 2 * both + one);
    }

    #[test]
    fn draws_every_project_of_the_calibration_and_this_one() {
        let svg = scores(&example());
        assert_eq!(svg.matches("<circle").count(), PORTS.len() + OTHERS.len());
        assert!(svg.contains("this pair, 99"));
        let height: f32 = svg.split("viewBox=\"0 0 1100 ").nth(1).unwrap().split('"').next().unwrap().parse().unwrap();
        for y in svg.split("cy=\"").skip(1).map(|s| s.split('"').next().unwrap().parse::<f32>().unwrap()) {
            assert!((24.0..height - 20.0).contains(&y), "{y} of {height}");
        }
    }

    #[test]
    fn a_large_map_stays_small() {
        let mut r = example();
        let one = r.matches[0].clone();
        r.matches = (0..20_000).map(|i| crate::report::Match { at: [i, i], ..one.clone() }).collect();
        r.tracks.iter_mut().for_each(|t| t[0].functions = 20_000);
        let svg = map(&r);
        assert!(svg.matches("class=\"dot\"").count() <= DOTS);
        for x in svg.split("cx=\"").skip(1).map(|s| s.split('"').next().unwrap().parse::<f32>().unwrap()) {
            assert!((24.0..=544.0).contains(&x), "{x}");
        }
    }
}
