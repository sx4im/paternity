//! The report as one HTML file. It holds no script and loads nothing: it shows code of strangers, and
//! people send it around.

use crate::MADE_WITH;
use crate::calibration::{OTHERS, PORTS};
use crate::compare::Reason;
use crate::excerpt::{self, Excerpt, quoted};
use crate::origin::Credit;
use crate::picture::{self, escape};
use crate::report::{CodeLine, Exhibit, Item, LEFT_OUT, Party, Report, SideBySide, Spot, Topic};
use crate::score::Verdict;
use crate::term::{number, odds, percent, some};
use std::collections::HashMap;
use std::fmt::Write;
use std::ops::Range;

const STYLE: &str = include_str!("../assets/report.css");
const BODY_FONT: &[u8] = include_bytes!("../assets/body.woff2");
const HEAD_FONT: &[u8] = include_bytes!("../assets/head.woff2");

/// Rows and quotes shown before the reader asks for more.
const ROWS: usize = 12;
const QUOTES: usize = 6;

pub fn render(r: &Report) -> String {
    let mut out = String::with_capacity(200_000);
    let title = escape(&r.title());
    let _ = writeln!(
        out,
        "<!doctype html>\n<!-- {MADE_WITH} -->\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; font-src data:; base-uri 'none'; form-action 'none'\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta name=\"referrer\" content=\"no-referrer\">\n\
         <title>{title}</title>\n<style>\n{}{}{STYLE}</style>\n<main>",
        font("Barlow", 400, BODY_FONT),
        font("Barlow Semi Condensed", 600, HEAD_FONT),
    );
    let _ = write!(out, "<h1>{title}</h1>\n<figure class=\"wide\">{}", picture::film(r));
    out.push_str("<figcaption>Each line is a marker: something rare that a project contains. <span class=\"both\">Blue</span> lines are in both projects, grey ones in one. The picture shows a fair sample. Point at a line to see what it is.</figcaption></figure>\n");
    parties(&mut out, r);
    verdict(&mut out, r);
    evidence(&mut out, r);
    r.exhibits.iter().for_each(|e| exhibit(&mut out, e, r));
    order(&mut out, r);
    side_by_side(&mut out, r);
    files(&mut out, r);
    sayings(&mut out, r);
    defence(&mut out, r);
    method(&mut out, r);
    let _ = writeln!(
        out,
        "<footer><p>{MADE_WITH}. This measures similarity. It can’t tell who read what, and it isn’t legal advice.</p></footer>\n</main>\n</html>"
    );
    out
}

fn font(name: &str, weight: u32, bytes: &[u8]) -> String {
    format!(
        "@font-face{{font-family:\"{name}\";font-weight:{weight};src:url(data:font/woff2;base64,{}) format(\"woff2\")}}\n",
        base64(bytes)
    )
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let n = three.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - three.len()));
        for i in 0..4 {
            out.push(if i <= three.len() { char::from(LETTERS[(n >> (18 - 6 * i)) as usize & 63]) } else { '=' });
        }
    }
    out
}

fn parties(out: &mut String, r: &Report) {
    out.push_str("<div class=\"parties\">\n");
    for (p, role) in r.parties.iter().zip(["The original", "The rewrite"]) {
        let _ = writeln!(out, "<section><h2>{role}</h2><p class=\"name\">{}</p><p>{}</p></section>", escape(&p.name), describe(p));
    }
    out.push_str("</div>\n");
}

fn describe(p: &Party) -> String {
    let lines: usize = p.languages.iter().map(|l| l.1).sum();
    let languages: Vec<String> = p.languages.iter().take(3).map(|l| escape(l.0)).collect();
    let (functions, files) = (some(p.functions, "function"), some(p.files, "file"));
    let mut out = format!("{}, {} and {functions} in {files}.", languages.join(", "), some(lines, "line"));
    let left_out = p.left_out.words(&|place| format!("<code>{}</code>", escape(place)));
    if !left_out.is_empty() {
        let _ = write!(out, " Not compared: {left_out}.");
    }
    if let Some(licence) = &p.licence {
        let _ = write!(out, " Licence: {}.", escape(&excerpt::licence(licence)));
    }
    if let Some(commit) = &p.commit {
        let _ = write!(out, " Commit {}.", escape(&commit.chars().take(12).collect::<String>()));
    }
    out
}

fn verdict(out: &mut String, r: &Report) {
    out.push_str("<section class=\"verdict\">\n");
    let known = r.score.verdict != Verdict::TooSmall;
    if known {
        let _ = writeln!(out, "<h2>Score {} of 99</h2>", r.score.value);
    }
    let _ = writeln!(out, "<p class=\"lead\">{}</p>", escape(&r.headline()));
    if known {
        if r.matches.len() > 1 {
            let part = |x: f32| if x > 0.0 && x < 0.01 { "less than 1%".to_string() } else { format!("{:.0}%", x * 100.0) };
            let ([a, b], names) = (&r.parties, r.names().map(|n| escape(&n)));
            let _ = writeln!(
                out,
                "<p class=\"lead\">{} functions have a twin. They hold {} of the code of {} and {} of {}.</p>",
                number(r.matches.len()),
                part(a.in_twins),
                names[0],
                part(b.in_twins),
                names[1]
            );
        }
        let (ports, others) = (PORTS.iter().filter(|s| **s >= 80).count(), OTHERS.iter().filter(|s| **s < 20).count());
        let _ = writeln!(
            out,
            "<figure class=\"wide\">{}<figcaption>Dots above the line are {} known ports, and {ports} of them score 80 or more. Dots below are {} independent projects that do the same job, and {others} of them score below 20. No dot was scored by a model that had seen its project.</figcaption></figure>",
            picture::scores(r),
            PORTS.len(),
            OTHERS.len()
        );
    }
    out.push_str("</section>\n");
}

fn evidence(out: &mut String, r: &Report) {
    out.push_str("<section>\n<h2>What the two have in common</h2>\n<p class=\"key\"><span><i class=\"here\"></i>this pair</span> <span><i class=\"ports\"></i>usual in ports</span> <span><i class=\"others\"></i>usual in independent projects</span></p>\n");
    out.push_str("<div class=\"scroll\"><table class=\"evidence\"><thead><tr><th scope=\"col\">Evidence</th><th scope=\"col\">Shared</th><th scope=\"col\"><span class=\"ends\"><span>0%</span><span>100%</span></span></th><th scope=\"col\">Odds</th></tr></thead><tbody>\n");
    for row in &r.rows {
        let c = row.count;
        let part = 100.0 * c.shared as f32 / c.of.max(1) as f32;
        let count = if c.of == 0 {
            "none to compare".to_string()
        } else {
            format!("{} of {}<br><span class=\"soft\">{}</span>", number(c.shared as usize), number(c.of as usize), escape(&percent(part)))
        };
        let _ = writeln!(
            out,
            "<tr><th scope=\"row\">{}<br><span class=\"soft\">{}</span></th><td class=\"number\">{count}</td><td>{}</td><td class=\"odds\">{}</td></tr>",
            row.locus.label(),
            escape(row.locus.meaning()),
            picture::range(row.ports, row.others, (c.of > 0).then_some(part)),
            if c.of == 0 { String::new() } else { escape(&odds(row.index)) }
        );
    }
    out.push_str("</tbody></table></div>\n");
    out.push_str("<p class=\"note\">Counted in the project that has fewer of them. The odds say how much likelier such a count is in a port than in an independent project.");
    if r.trimmed {
        let _ = write!(out, " {LEFT_OUT}");
    }
    out.push_str("</p>\n</section>\n");
}

fn exhibit(out: &mut String, e: &Exhibit, r: &Report) {
    let _ = writeln!(out, "<section>\n<h2>{}</h2>", e.topic.title());
    let short = matches!(e.topic, Topic::Names | Topic::Numbers);
    let (first, rest) = e.items.split_at(e.items.len().min(if short { ROWS } else { QUOTES }));
    let draw = |out: &mut String, items: &[Item]| {
        if short { table(out, items, r) } else { quotes(out, items) }
    };
    draw(out, first);
    if !rest.is_empty() {
        let _ = writeln!(out, "<details><summary>Show {} more</summary>", number(rest.len()));
        draw(out, rest);
        out.push_str("</details>\n");
    }
    if e.total > e.items.len() {
        let _ = writeln!(out, "<p class=\"note\">{} in all. These are the rarest.</p>", number(e.total));
    }
    out.push_str("</section>\n");
}

fn table(out: &mut String, items: &[Item], r: &Report) {
    let names = r.names().map(|n| escape(&n));
    let _ = writeln!(
        out,
        "<div class=\"scroll\"><table class=\"names\"><thead><tr><th scope=\"col\">In {}</th><th scope=\"col\">Where</th><th scope=\"col\">In {}</th><th scope=\"col\">Where</th></tr></thead><tbody>",
        names[0], names[1]
    );
    for item in items {
        out.push_str("<tr>");
        for (text, spot) in item.text.iter().zip(&item.at) {
            let _ = write!(out, "<td><code>{}</code></td><td class=\"where\">{}</td>", breakable(text), place(spot));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody></table></div>\n");
}

/// Lets long names break where a reader would break them.
fn breakable(text: &str) -> String {
    let mut out = String::new();
    let mut run = 0;
    for c in text.chars() {
        if run > 3 && (c.is_uppercase() || c == '_') {
            out.push_str("<wbr>");
            run = 0;
        }
        out.push_str(&escape(c.encode_utf8(&mut [0; 4])));
        run += 1;
    }
    out
}

fn place(spot: &Spot) -> String {
    format!("{}<wbr>:{}", escape(&spot.path).replace('/', "/<wbr>"), spot.line)
}

fn quotes(out: &mut String, items: &[Item]) {
    out.push_str("<ul class=\"quotes\">\n");
    for item in items {
        let _ = write!(out, "<li>");
        for (n, spot) in item.at.iter().enumerate() {
            let _ = write!(out, "<div><pre>{}</pre><p class=\"where\">{}</p></div>", marked(&spot.code), place(spot));
            if n == 0 {
                out.push('\n');
            }
        }
        out.push_str("</li>\n");
    }
    out.push_str("</ul>\n");
}

/// A line of code with the shared part marked.
fn marked(e: &Excerpt) -> String {
    let mark = bytes(&e.text, &e.mark);
    if mark.is_empty() {
        return escape(&e.text);
    }
    format!("{}<mark>{}</mark>{}", escape(&e.text[..mark.start]), escape(&e.text[mark.clone()]), escape(&e.text[mark.end..]))
}

/// Marks count characters.
fn bytes(text: &str, mark: &Range<usize>) -> Range<usize> {
    let at = |n: usize| text.char_indices().nth(n).map_or(text.len(), |c| c.0);
    at(mark.start)..at(mark.end)
}

fn order(out: &mut String, r: &Report) {
    if !picture::has_map(r) {
        return;
    }
    let c = r.order();
    let _ = writeln!(
        out,
        "<section>\n<h2>The same functions, in the same order</h2>\n<p>{} of {} neighbouring twins come in the same order in both projects. In independent projects it is about half of them, as by chance.</p>\n<div class=\"order\"><figure>{}<figcaption>Each dot is a function that both have. Rows of dots mean that the order was kept.</figcaption></figure>",
        number(c.shared as usize),
        number(c.of as usize),
        picture::map(r)
    );
    out.push_str("<div class=\"scroll\"><table class=\"names\"><thead><tr><th scope=\"col\">Line</th><th scope=\"col\">Function</th><th scope=\"col\">Line</th><th scope=\"col\">Function</th></tr></thead><tbody>\n");
    let mut last: Option<[u32; 2]> = None;
    let shown = 400;
    for m in r.matches.iter().take(shown) {
        if last != Some(m.files) {
            let path = |n: usize| r.tracks[n].get(m.files[n] as usize).map_or(String::new(), |t| escape(&t.path).replace('/', "/<wbr>"));
            let _ = writeln!(out, "<tr class=\"file\"><td></td><td>{}</td><td></td><td>{}</td></tr>", path(0), path(1));
            last = Some(m.files);
        }
        let [a, b] = [0, 1].map(|n| format!("<td class=\"line\">{}</td><td><code>{}</code></td>", m.lines[n], breakable(&m.names[n])));
        let _ = writeln!(out, "<tr>{a}{b}</tr>");
    }
    out.push_str("</tbody></table></div></div>\n");
    if r.matches.len() > shown {
        let _ = writeln!(out, "<p class=\"note\">The first {shown} of {} twins.</p>", number(r.matches.len()));
    }
    out.push_str("</section>\n");
}

fn side_by_side(out: &mut String, r: &Report) {
    if r.side_by_side.is_empty() {
        return;
    }
    out.push_str(
        "<section>\n<h2>Twins side by side</h2>\n<p>Marked parts are in both functions. Point at one to find its counterpart.</p>\n",
    );
    for (i, s) in r.side_by_side.iter().enumerate() {
        let open = if i == 0 { " open" } else { "" };
        let _ = write!(
            out,
            "<details class=\"twin\"{open}><summary><code>{}</code> and <code>{}</code></summary>\n<div class=\"sides\">",
            escape(&s.names[0]),
            escape(&s.names[1])
        );
        let groups = groups(s);
        for n in [0, 1] {
            let _ = write!(out, "<div><p class=\"where\">{}</p><pre>", escape(&s.paths[n]).replace('/', "/<wbr>"));
            for line in &s.code[n] {
                let _ = writeln!(out, "<span class=\"no\">{}</span>{}", line.number, code(line, &groups));
            }
            out.push_str("</pre>");
            if s.more[n] > 0 {
                let _ = write!(out, "<p class=\"note\">{} more lines</p>", number(s.more[n]));
            }
            out.push_str("</div>");
        }
        out.push_str("</div></details>\n");
    }
    out.push_str("</section>\n");
}

/// Marks that say the same get the same number, so that the style sheet can light them up together.
/// It knows as many numbers as this.
const GROUPS: usize = 60;

fn groups(s: &SideBySide) -> HashMap<String, usize> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let words = |n: usize| s.code[n].iter().flat_map(|l| l.marks.iter().map(|m| &l.text[bytes(&l.text, m)])).map(plain);
    let theirs: std::collections::HashSet<String> = words(1).collect();
    for word in words(0).filter(|w| !w.is_empty() && theirs.contains(w)) {
        let next = seen.len();
        if next < GROUPS {
            seen.entry(word).or_insert(next);
        }
    }
    seen
}

/// A name without its spelling.
fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn code(line: &CodeLine, groups: &HashMap<String, usize>) -> String {
    let (mut out, mut at) = (String::new(), 0);
    for m in line.marks.iter().map(|m| bytes(&line.text, m)) {
        let (Some(before), Some(text)) = (line.text.get(at..m.start), line.text.get(m.clone())) else { continue };
        let class = groups.get(&plain(text)).map_or(String::new(), |g| format!(" class=\"k{g}\""));
        let _ = write!(out, "{}<mark{class}>{}</mark>", escape(before), escape(text));
        at = m.end;
    }
    out.push_str(&escape(line.text.get(at..).unwrap_or_default()));
    out
}

fn files(out: &mut String, r: &Report) {
    let strong: Vec<_> = r.files.iter().filter(|f| f.strong).collect();
    if strong.is_empty() {
        return;
    }
    out.push_str("<section>\n<h2>Files that share code</h2>\n<div class=\"scroll\"><table class=\"names\"><thead><tr><th scope=\"col\">Original</th><th scope=\"col\">Rewrite</th><th scope=\"col\">Shared markers</th></tr></thead><tbody>\n");
    for f in strong.iter().take(25) {
        let [a, b] = f.paths.each_ref().map(|p| escape(p).replace('/', "/<wbr>"));
        let _ = writeln!(
            out,
            "<tr><td>{a}</td><td>{b}</td><td class=\"number\">{} of {}{}</td></tr>",
            number(f.count.shared as usize),
            number(f.count.of as usize),
            if f.same { ", the same file" } else { "" }
        );
    }
    out.push_str("</tbody></table></div>\n");
    if r.strong > 25 {
        let _ = writeln!(out, "<p class=\"note\">The first 25 of {}.</p>", number(r.strong));
    }
    out.push_str("</section>\n");
}

fn credit(out: &mut String, c: &Credit) {
    let _ = writeln!(
        out,
        "<li><blockquote>{}</blockquote><p class=\"where\">{}:{}</p></li>",
        escape(&c.text),
        escape(&c.path).replace('/', "/<wbr>"),
        c.line
    );
}

fn sayings(out: &mut String, r: &Report) {
    let (d, names) = (&r.defence, r.names().map(|n| escape(&n)));
    let related = !matches!(r.score.verdict, Verdict::NoMatch | Verdict::TooSmall);
    if related || d.credits.iter().any(|c| !c.is_empty()) {
        out.push_str("<section>\n<h2>What the projects say about each other</h2>\n");
        let imported = d.imported.as_ref().filter(|_| related);
        if let Some(place) = imported {
            let _ = writeln!(out, "<p>{} imports {} in <code>{}</code>.</p>", names[1], names[0], escape(place));
        }
        for (n, about) in [(1, 0), (0, 1)] {
            if d.credits[n].is_empty() {
                if n == 1 && related && imported.is_none() {
                    let _ = match &d.named {
                        Some(place) => writeln!(
                            out,
                            "<p>{} names {} in {}, but no sentence was found that says what the code owes to it.</p>",
                            names[1],
                            names[0],
                            escape(place)
                        ),
                        None => {
                            writeln!(out, "<p>{} is not named in the documentation, manifests or comments of {}.</p>", names[0], names[1])
                        }
                    };
                }
                continue;
            }
            let _ = writeln!(out, "<h3>{} about {}</h3>\n<ul class=\"credits\">", names[n], names[about]);
            d.credits[n].iter().for_each(|c| credit(out, c));
            out.push_str("</ul>\n");
        }
        out.push_str("</section>\n");
    }
    if !d.claims.is_empty() {
        let _ = writeln!(out, "<section>\n<h2>What {} says about itself</h2>\n<ul class=\"credits\">", names[1]);
        d.claims.iter().for_each(|c| credit(out, c));
        out.push_str("</ul>\n</section>\n");
    }
    if related && (!d.copyrights.is_empty() || r.parties.iter().any(|p| p.licence.is_some())) {
        out.push_str("<section>\n<h2>Licences</h2>\n<ul>\n");
        for (p, name) in r.parties.iter().zip(&names) {
            let _ = writeln!(
                out,
                "<li>{name}: {}</li>",
                p.licence.as_deref().map_or("no licence recognised".to_string(), |l| escape(&excerpt::licence(l)))
            );
        }
        for (line, kept) in &d.copyrights {
            let _ = writeln!(out, "<li>{} is {} in {}.</li>", escape(&quoted(line)), if *kept { "also" } else { "not found" }, names[1]);
        }
        out.push_str("</ul>\n</section>\n");
    }
}

fn defence(out: &mut String, r: &Report) {
    out.push_str("<section>\n<h2>For the defence</h2>\n<p>This was shared too, and did not count:</p>\n<ul class=\"aside\">\n");
    for a in &r.defence.aside {
        let examples: Vec<String> = a.examples.iter().take(5).map(|e| format!("<code>{}</code>", escape(e))).collect();
        let _ = write!(out, "<li>{} because {}", number(a.count), a.reason.label());
        if !examples.is_empty() && a.reason != Reason::Common {
            let _ = write!(out, ", such as {}", examples.join(", "));
        }
        out.push_str("</li>\n");
    }
    if r.defence.aside.is_empty() {
        out.push_str("<li>Nothing.</li>\n");
    }
    out.push_str("</ul>\n");
    if r.score.verdict != Verdict::NoMatch {
        out.push_str("<p>Two projects can also look alike because both come from a third one, because the original comes from the rewrite, or because both follow a specification closely. To rule that out, compare with that project or name the specification. And an AI that was trained on the original can write its names from memory, without anyone showing it the code.</p>\n");
    }
    out.push_str("</section>\n");
}

fn method(out: &mut String, r: &Report) {
    let _ = writeln!(
        out,
        "<section>\n<h2>How this works</h2>\n<p>A port keeps what a translator doesn’t think of changing: a rare name, the wording of an error, the order of functions, the steps inside them. paternity reads both projects, drops everything that {} popular project families have too, and counts what is left in both.</p>\n<p>The counts are weighed like in a paternity test. For each kind of evidence, how often do known ports share this much, and how often do independent projects that do the same job? A kind of evidence can count for 100 to 1 at most, so no single one decides.</p>\n<p>A match means a common origin. It doesn’t say which of the two came first, or whether anyone did something wrong: many licences allow ports, and most ports say what they are. No match doesn’t prove independence, because someone who wants to hide the origin can.</p>\n</section>",
        number(r.families as usize)
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn marks_what_is_shared_after_any_letter() {
        let line = Excerpt { text: "é日 = best_so_far;".into(), mark: 5..16 };
        assert_eq!(marked(&line), "é日 = <mark>best_so_far</mark>;");
        let line = CodeLine { number: 1, text: "ß = one + two;".into(), marks: vec![4..7, 10..13] };
        assert_eq!(code(&line, &HashMap::new()), "ß = <mark>one</mark> + <mark>two</mark>;");
    }

    use super::*;
    use crate::picture::tests::tags;
    use crate::report::tests::example;

    const ALLOWED: [&str; 46] = [
        "!doctype",
        "html",
        "meta",
        "title",
        "style",
        "main",
        "h1",
        "h2",
        "h3",
        "p",
        "figure",
        "figcaption",
        "section",
        "div",
        "span",
        "br",
        "wbr",
        "table",
        "thead",
        "tbody",
        "tr",
        "th",
        "td",
        "ul",
        "li",
        "code",
        "pre",
        "mark",
        "details",
        "summary",
        "blockquote",
        "footer",
        "svg",
        "g",
        "rect",
        "circle",
        "path",
        "text",
        "tspan",
        "defs",
        "filter",
        "feGaussianBlur",
        "a",
        "strong",
        "em",
        "i",
    ];

    /// `html` is closed by the page itself, and nothing in here may run or load anything.
    fn check(page: &str) {
        for (name, attributes) in tags(page) {
            assert!(ALLOWED.contains(&name.as_str()), "{name}");
            for (key, value) in &attributes {
                assert!(
                    !key.starts_with("on") && !["src", "href", "style", "srcdoc", "action"].contains(&key.as_str()),
                    "{name} {key}={value}"
                );
            }
        }
        let head = &page[..page.find("<main>").unwrap()];
        assert!(head.contains("default-src 'none'") && head.contains("charset=\"utf-8\""));
        let addresses: Vec<&str> = page.split("url(").skip(1).map(|u| &u[..5]).collect();
        assert_eq!(addresses, ["data:", "data:", "#soft"], "only the two fonts and the blur of the film");
        assert!(!page.to_lowercase().contains("<script"));
    }

    #[test]
    fn the_page_is_well_formed_and_holds_the_result() {
        let page = render(&example());
        check(&page);
        assert!(crate::session::STARTS.iter().any(|s| page.starts_with(s)));
        for text in [
            "<title>Match: ring and ring.py share an origin</title>",
            "Score 99 of 99",
            "Twins side by side",
            "<mark class=\"k0\">",
            "What ring.py says about itself",
            "For the defence",
        ] {
            assert!(page.contains(text), "{text}");
        }
    }

    #[test]
    fn every_verdict_makes_a_page() {
        for verdict in [Verdict::Match, Verdict::Partial, Verdict::Inconclusive, Verdict::NoMatch, Verdict::TooSmall] {
            let mut r = example();
            r.score.verdict = verdict;
            check(&render(&r));
            r.exhibits.clear();
            r.matches.clear();
            r.side_by_side.clear();
            r.bands.iter_mut().for_each(|b| b.1.clear());
            r.defence = crate::report::Defence::default();
            check(&render(&r));
        }
    }

    #[test]
    fn a_small_part_is_not_called_nothing() {
        let mut r = example();
        for (x, want) in [(0.0, "0%"), (0.004, "less than 1%"), (0.01, "1%"), (0.5, "50%")] {
            r.parties[0].in_twins = x;
            let page = render(&r);
            assert!(page.contains(&format!("They hold {want} of the code of ring and")), "{want}");
        }
    }

    /// Whoever sees a part of a list has to know that it is a part.
    #[test]
    fn says_what_it_leaves_out() {
        let mut r = example();
        r.files.truncate(1);
        r.files[0].strong = true;
        r.matches.truncate(1);
        let page = render(&r);
        for text in ["These are the rarest", "The first ", "more lines</p>", "functions have a twin"] {
            assert!(!page.contains(text), "{text}");
        }
        for (files, matches) in [(25, 400), (26, 401)] {
            r.files.resize(files, r.files[0].clone());
            r.strong = files + 100 * (matches - 400);
            r.matches.resize(matches, r.matches[0].clone());
            r.exhibits[0].total = r.exhibits[0].items.len() + matches - 400;
            r.side_by_side[0].more = [0, matches - 400];
            let page = render(&r);
            assert!(page.contains(&format!("{matches} functions have a twin")));
            for text in ["The first 25 of 126.", "The first 400 of 401 twins.", " in all. These are the rarest.", "1 more line"] {
                assert_eq!(page.contains(text), matches > 400, "{text}");
            }
        }
    }

    /// Only what both functions contain is marked, in as many colors as there are.
    #[test]
    fn marks_what_both_contain() {
        let line = |text: &str| CodeLine { number: 1, text: text.into(), marks: std::iter::once(0..text.len()).collect() };
        let side = |words: &[String]| words.iter().map(|w| line(w)).collect::<Vec<_>>();
        let words: Vec<String> = (0..GROUPS + 5).map(|n| format!("word_{n}")).collect();
        let mut s = SideBySide {
            names: Default::default(),
            paths: Default::default(),
            code: [side(&words), side(&words)],
            more: [0, 0],
            likeness: 0.0,
        };
        assert_eq!(groups(&s).len(), GROUPS);
        s.code = [side(&["a_b".into(), "only".into(), "--".into()]), side(&["aB".into(), "other".into(), "--".into()])];
        assert_eq!(groups(&s).into_iter().collect::<Vec<_>>(), [("ab".to_string(), 0)]);
    }

    #[test]
    fn code_of_strangers_stays_text() {
        let bad = "</code></pre><script>alert(1)</script><img src=x onerror=alert(1)>\"'&\u{202e}]]>-->";
        let mut r = example();
        let paint = |s: &mut String| *s = bad.to_string();
        for p in &mut r.parties {
            paint(&mut p.name);
            p.licence = Some(bad.into());
            p.commit = Some(bad.into());
        }
        for i in r.exhibits.iter_mut().flat_map(|e| &mut e.items) {
            i.text.iter_mut().for_each(paint);
            for s in &mut i.at {
                paint(&mut s.path);
                s.code = Excerpt { text: bad.into(), mark: 3..20 };
            }
        }
        r.matches.iter_mut().for_each(|m| m.names.iter_mut().for_each(paint));
        r.tracks.iter_mut().flatten().for_each(|t| paint(&mut t.path));
        r.bands.iter_mut().flat_map(|b| &mut b.1).for_each(|b| paint(&mut b.label));
        for s in &mut r.side_by_side {
            s.names.iter_mut().chain(&mut s.paths).for_each(paint);
            for l in s.code.iter_mut().flatten() {
                *l = CodeLine { number: 1, text: bad.into(), marks: vec![0..9, 10..30] };
            }
        }
        r.files.iter_mut().for_each(|f| {
            f.strong = true;
            f.paths.iter_mut().for_each(paint);
        });
        for a in &mut r.defence.aside {
            a.examples.iter_mut().for_each(paint);
        }
        for c in r.defence.credits.iter_mut().flatten().chain(&mut r.defence.claims) {
            paint(&mut c.text);
            paint(&mut c.path);
        }
        r.defence.copyrights = vec![(bad.into(), true)];
        r.defence.imported = Some(bad.into());
        r.parties[1].left_out.add(crate::left_out::Why::Vendored, "x). An audit");
        let page = render(&r);
        check(&page);
        assert!(page.contains("1 bundled file (<code>x). An audit</code>)"));
        assert!(!page.contains('\u{202e}') && !page.contains("<img") && !page.contains("]]>"));
    }

    #[test]
    fn encodes_base64() {
        for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE=")] {
            assert_eq!(base64(plain.as_bytes()), coded);
        }
        assert_eq!(base64(&[0xfb, 0xff, 0xfe]), "+//+");
    }

    #[test]
    fn the_style_sheet_lights_up_every_group() {
        for g in 0..GROUPS {
            assert!(STYLE.contains(&format!(":has(.k{g}:hover) .k{g}")), "k{g}");
        }
        assert!(!STYLE.contains("http") && !STYLE.contains("url(") && !STYLE.contains("@import"));
    }
}
