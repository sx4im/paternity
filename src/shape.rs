//! The shape of a function: its loops, branches, arithmetic and small constants, without
//! a single name. Renaming everything does not change it.

use crate::lang::{Blocks, Lang};
use crate::lex::{Kind, Tok};

const LOOP: u32 = 1;
const BRANCH: u32 = 2;
const SWITCH: u32 = 3;
const RETURN: u32 = 4;
const CONTINUE: u32 = 5;
const THROW: u32 = 6;
const ASSIGN: u32 = 7;
const AND: u32 = 8;
const OR: u32 = 9;
const EQUAL: u32 = 10;
const DIFFERENT: u32 = 11;
const LESS: u32 = 12;
const AT_MOST: u32 = 13;
const PLUS: u32 = 14;
const MINUS: u32 = 15;
/// Other operators are their first character. Values start here.
const VALUE: u32 = 1 << 16;

/// Reduces the body of a function to a list of operations.
pub fn operations(src: &str, toks: &[Tok], lang: &Lang) -> Vec<u32> {
    let code: Vec<&Tok> = toks.iter().filter(|t| t.kind != Kind::Comment).collect();
    let mut out = Vec::new();
    // Where the last plain `return` is, and how much came after it.
    let mut last_return = None;
    let mut depth = 0usize;
    let mut i = 0;
    while i < code.len() {
        let t = code[i];
        let text = t.text(src);
        match t.kind {
            Kind::Num => out.push(value(crate::number::canonical(text).as_deref().unwrap_or(""))),
            Kind::Str => {
                if let Some(c) = one_char(text) {
                    out.push(value(&(c as u32).to_string()));
                }
            }
            Kind::Ident => match text {
                "for" | "foreach" => {
                    out.push(LOOP);
                    i = after_header(src, &code, i, lang);
                    continue;
                }
                "while" | "loop" | "until" | "repeat" => out.push(LOOP),
                "if" | "elif" | "elsif" | "elseif" | "elseIf" | "unless" | "guard" => out.push(BRANCH),
                "switch" | "match" | "when" => out.push(SWITCH),
                "return" => {
                    last_return = Some(out.len());
                    out.push(RETURN);
                }
                "continue" | "next" => out.push(CONTINUE),
                "throw" | "raise" => out.push(THROW),
                "and" => out.push(AND),
                "or" => out.push(OR),
                "true" | "True" | "TRUE" | "YES" => out.push(value("1")),
                "false" | "False" | "FALSE" | "NO" => out.push(value("0")),
                _ => {}
            },
            Kind::Punct => {
                match text {
                    "(" | "[" | "{" => depth += 1,
                    ")" | "]" | "}" => depth = depth.saturating_sub(1),
                    _ => {}
                }
                operator(src, &code, i, lang, depth, &mut out);
            }
            _ => {}
        }
        i += 1;
    }
    // Rust and Ruby leave out the last `return`.
    if let Some(at) = last_return
        && !out[at + 1..].iter().any(|o| matches!(*o, LOOP | SWITCH | RETURN | CONTINUE | THROW | ASSIGN))
    {
        out.remove(at);
    }
    out
}

fn value(canonical: &str) -> u32 {
    let hash = canonical.bytes().fold(0x811C_9DC5_u32, |h, c| (h ^ u32::from(c)).wrapping_mul(0x0100_0193));
    VALUE | (hash >> 8)
}

/// The character of a literal such as `'a'` or `"\n"`.
fn one_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let first = chars.next()?;
    let second = chars.next();
    match (first, second) {
        (c, None) => Some(c),
        ('\\', Some(e)) if chars.next().is_none() => Some(match e {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '0' => '\0',
            c => c,
        }),
        _ => None,
    }
}

/// Languages write loop headers too differently to compare. Returns the position after
/// the header, or just after `for` when it is Go's spelling of `while`.
fn after_header(src: &str, code: &[&Tok], at: usize, lang: &Lang) -> usize {
    const LIMIT: usize = 200;
    let text = |i: usize| code.get(i).filter(|t| t.kind != Kind::Str).map_or("", |t| t.text(src));
    let next = at + 1;
    let mut depth = 0usize;
    let mut counted = false;
    for i in next..(next + LIMIT).min(code.len()) {
        match text(i) {
            "{" if depth == 0 => return if counted { i } else { next },
            ":" if depth == 0 && lang.blocks == Blocks::Indent => return i,
            "do" if depth == 0 && lang.blocks != Blocks::Braces => return i,
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth = depth.saturating_sub(1);
                if depth == 0 && text(next) == "(" {
                    return i + 1;
                }
            }
            ";" | "in" | "range" | ":=" | ".." | "..<" => counted = true,
            _ => {}
        }
    }
    next
}

fn operator(src: &str, code: &[&Tok], i: usize, lang: &Lang, depth: usize, out: &mut Vec<u32>) {
    let t = code[i];
    let text = t.text(src);
    let bytes = src.as_bytes();
    let space_before = t.start == 0 || bytes[t.start as usize - 1].is_ascii_whitespace();
    let space_after = bytes.get(t.end as usize).is_none_or(u8::is_ascii_whitespace);
    let after_value = i > 0 && {
        let p = code[i - 1];
        match p.kind {
            Kind::Num | Kind::Str => true,
            Kind::Ident => !matches!(p.text(src), "return" | "in" | "and" | "or" | "not" | "if" | "while" | "case" | "yield"),
            Kind::Punct => matches!(p.text(src), ")" | "]" | "}"),
            _ => false,
        }
    };
    // `a * b` and `a*b` multiply, `char *p` does not.
    let binary = after_value && space_before == space_after;
    let near_number = i > 0 && code[i - 1].kind == Kind::Num || code.get(i + 1).is_some_and(|n| n.kind == Kind::Num);
    let compares = binary && (!has_generics(lang) || space_before || near_number);
    let one = |c: u8| u32::from(c) + 256;
    match text {
        "=" | ":=" => {
            // `f(a=1)` names an argument.
            if text == ":=" || depth == 0 || lang.blocks != Blocks::Indent {
                out.push(ASSIGN);
            }
        }
        "++" => out.extend([ASSIGN, PLUS, value("1")]),
        "--" => out.extend([ASSIGN, MINUS, value("1")]),
        "+=" => out.extend([ASSIGN, PLUS]),
        "-=" => out.extend([ASSIGN, MINUS]),
        "*=" | "/=" | "%=" | "&=" | "|=" | "^=" => out.extend([ASSIGN, one(text.as_bytes()[0])]),
        "<<=" => out.extend([ASSIGN, one(b'<')]),
        ">>=" | ">>>=" => out.extend([ASSIGN, one(b'>')]),
        "==" | "===" => out.push(EQUAL),
        "!=" | "!==" | "~=" | "<>" => out.push(DIFFERENT),
        "<=" | ">=" => out.push(AT_MOST),
        "<" | ">" if compares => out.push(LESS),
        "<<" if compares => out.push(one(b'<')),
        ">>" | ">>>" if compares => out.push(one(b'>')),
        "&&" => out.push(AND),
        "||" => out.push(OR),
        "?" if space_before && space_after => out.push(BRANCH),
        "+" if binary => out.push(PLUS),
        "-" if binary => out.push(MINUS),
        "*" | "%" | "&" | "|" | "^" if binary => out.push(one(text.as_bytes()[0])),
        // Python's `//` arrives as two tokens.
        "/" if binary || (i > 0 && code[i - 1].text(src) == "/" && space_after) => out.push(one(b'/')),
        "~" => out.push(one(b'~')),
        _ => {}
    }
}

fn has_generics(lang: &Lang) -> bool {
    !matches!(lang.name, "C" | "Go" | "JavaScript" | "Python" | "Ruby" | "Lua" | "PHP" | "Perl" | "Shell" | "R" | "Shader")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::by_name;
    use crate::lex::lex;

    fn ops(lang: &str, src: &str) -> Vec<u32> {
        let lang = by_name(lang).unwrap();
        operations(src, &lex(src, lang), lang)
    }

    #[test]
    fn renaming_changes_nothing() {
        let a = "{ int total = 0; if (a[i] > 3) { total += f(b) * 2; } return total; }";
        let b = "{ int zz = 0; if (q[k] > 3) { zz += helper(w) * 2; } return zz; }";
        assert_eq!(ops("C", a), ops("C", b));
        assert!(ops("C", a).len() >= 8);
    }

    #[test]
    fn the_same_code_in_other_languages_has_the_same_shape() {
        let c = "{ for (int i = 0; i < n; i++) { if (x[i] == 5 && y) { c = (c >> 4) ^ (t & 15); } else if (z) { return 1; } } return c; }";
        let want = ops("C", c);
        for (lang, src) in [
            (
                "JavaScript",
                "{ for (let i = 0; i < n; ++i) { if (x[i] === 5 && y) { c = (c >>> 4) ^ (t & 15); } else if (z) { return 1; } } return c; }",
            ),
            ("Rust", "{ for i in 0..n { if x[i] == 5 && y { c = (c >> 4) ^ (t & 15); } else if z { return 1; } } return c; }"),
            (
                "Python",
                "\n  for i in range(n):\n    if x[i] == 5 and y:\n      c = (c >> 4) ^ (t & 15)\n    elif z:\n      return 1\n  return c\n",
            ),
            ("Go", "{ for i := 0; i < n; i++ { if x[i] == 5 && y { c = (c >> 4) ^ (t & 15) } else if z { return 1 } } return c }"),
            ("Java", "{ for (int i : range) { if (x[i] == 5 && y) { c = (c >> 4) ^ (t & 15); } else if (z) { return 1; } } return c; }"),
            ("Swift", "{ for i in 0..<n { if x[i] == 5 && y { c = (c >> 4) ^ (t & 15) } else if z { return 1 } } return c }"),
        ] {
            assert_eq!(ops(lang, src), want, "{lang}");
        }
    }

    #[test]
    fn different_code_has_a_different_shape() {
        assert_ne!(ops("C", "{ return a + b * 2; }"), ops("C", "{ return a * b + 2; }"));
        assert_ne!(ops("C", "{ if (a) { return 1; } }"), ops("C", "{ while (a) { return 1; } }"));
        assert_ne!(ops("C", "{ x = y >> 3; }"), ops("C", "{ x = y >> 5; }"));
    }

    #[test]
    fn types_and_pointers_are_not_arithmetic() {
        assert_eq!(ops("Rust", "{ let v: Vec<Option<u8>> = x; }"), ops("Rust", "{ let v = x; }"));
        assert_eq!(ops("C", "{ char *p = &q; *p = 1; }"), ops("C", "{ char p = q; p = 1; }"));
        assert_eq!(ops("TypeScript", "{ const m: Map<string, number> = x; }"), ops("TypeScript", "{ const m = x; }"));
    }

    /// Operations as words. Numbers stand for themselves.
    fn spelled(lang: &str, src: &str) -> String {
        let word = |op: &u32| match *op {
            LOOP => "loop".to_string(),
            BRANCH => "branch".into(),
            SWITCH => "switch".into(),
            RETURN => "return".into(),
            CONTINUE => "continue".into(),
            THROW => "throw".into(),
            ASSIGN => "=".into(),
            AND => "and".into(),
            OR => "or".into(),
            EQUAL => "==".into(),
            DIFFERENT => "!=".into(),
            LESS => "less".into(),
            AT_MOST => "<=".into(),
            PLUS => "+".into(),
            MINUS => "-".into(),
            op if op < VALUE => char::from_u32(op - 256).unwrap().into(),
            op => (0..128).map(|n| n.to_string()).find(|n| value(n) == op).unwrap(),
        };
        ops(lang, src).iter().map(word).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn what_each_construct_becomes() {
        for (lang, src, want) in [
            ("C", "while (a) { }", "loop"),
            ("Ruby", "until a\nend", "loop"),
            ("Lua", "repeat until a", "loop loop"),
            ("Ruby", "x unless a", "branch"),
            ("Python", "elif a:", "branch"),
            ("C", "switch (a) { }", "switch"),
            ("Rust", "match a { }", "switch"),
            ("Kotlin", "when (a) { }", "switch"),
            ("C", "continue; f();", "continue"),
            ("Ruby", "next\nf", "continue"),
            ("Java", "throw x;", "throw"),
            ("Python", "raise x", "throw"),
            ("Python", "a and b or c", "and or"),
            ("C", "a && b || c", "and or"),
            ("Java", "x = true; y = false;", "= 1 = 0"),
            ("Python", "x = True\ny = False", "= 1 = 0"),
            ("Objective-C", "x = YES; y = NO;", "= 1 = 0"),
            ("R", "x = TRUE; y = FALSE", "= 1 = 0"),
            // A character is its number, and a text is nothing.
            ("C", "f('a', '\\n', '\\t', '\\r', '\\0', '\\'', \"ab\", \"\\nab\", \"\");", "97 10 9 13 0 39"),
            // The last return can be left out.
            ("C", "if (a) { return 1; } return 2 + b;", "branch return 1 2 +"),
            ("C", "return a; x = 1;", "return = 1"),
            ("C", "return a; while (b) { }", "return loop"),
            // What stands in the header of a loop is told in another way in each language.
            ("C", "for (int i = 0; i < 5; i += 2) x = 3;", "loop = 3"),
            ("JavaScript", "for (const a of b[1]) { x = 3 }", "loop = 3"),
            ("Python", "for a in f(b[1:2]):\n  x = 3", "loop = 3"),
            ("Python", "for (a, b) in c:\n  x = 3", "loop = 3"),
            ("Ruby", "for a in 1..2 do\n  x = 3\nend", "loop = 3"),
            ("Lua", "for a = 1, 2 do x = 3 end", "loop = 3"),
            ("Rust", "for a in f({ 1 }) { x = 3; }", "loop = 3"),
            ("Go", "for a := range b { x = 3 }", "loop = 3"),
            ("Go", "for a := 1; a < 2; a++ { x = 3 }", "loop = 3"),
            ("Go", "for { x = 3 }", "loop = 3"),
            ("Go", "for f(a[1]) < 2 { x = 3 }", "loop 1 less 2 = 3"),
            ("C", "a--; --a; a -= 2;", "= - 1 = - 1 = - 2"),
            ("C", "a *= 2; a /= 2; a %= 2; a &= 2; a |= 2; a ^= 2;", "= * 2 = / 2 = % 2 = & 2 = | 2 = ^ 2"),
            ("Java", "a <<= 2; a >>= 2; a >>>= 2;", "= < 2 = > 2 = > 2"),
            ("JavaScript", "a == b; a === b; a != b; a !== b", "== == != !="),
            ("Lua", "a ~= b", "!="),
            ("Pascal", "a <> b", "!="),
            ("C", "a <= b; a >= b; a < b; a > b", "<= <= less less"),
            // Without spaces it can be a type.
            ("C", "a<b", "less"),
            ("Rust", "a<b", ""),
            ("Rust", "a<3; 3<a; a<<3; 3>>a;", "less 3 3 less < 3 3 >"),
            ("Rust", "a << b; a >> b", "< >"),
            ("JavaScript", "a >>> b; a>>b", "> >"),
            ("C", "a ? b : c", "branch"),
            ("Rust", "f()? ; g()?.h", ""),
            ("C", "a + b; a+b; f(a) - b; a[i]-b; 3 - a; 'a' + b", "+ + - - 3 - 97 +"),
            ("C", "f(+a, -b); return -c; a = -b; a +b;", "return ="),
            ("C", "a * b; a % b; a & b; a | b; a ^ b; a / b", "* % & | ^ /"),
            ("C", "char *p; f(&a, *b); *q", ""),
            ("Python", "a // b; a//b; a / b", "/ / /"),
            ("C", "~a", "~"),
            // An argument with a name is no assignment.
            ("Python", "x = f(a=1)\ny = [b]\nz = 2", "= 1 = = 2"),
            ("Python", "f((a := 1))", "= 1"),
            ("C", "if ((a = b)) { }", "branch ="),
        ] {
            assert_eq!(spelled(lang, src), want, "{lang}: {src}");
        }
        let values: std::collections::BTreeSet<u32> = (0..5000).map(|n| value(&n.to_string())).collect();
        assert!(values.len() > 4990 && *values.first().unwrap() >= VALUE, "{}", values.len());
    }

    #[test]
    fn increments_are_spelled_many_ways() {
        let want = ops("C", "{ i = i + 1; }");
        assert_eq!(ops("C", "{ i += 1; }"), want);
        assert_eq!(ops("C", "{ i++; }"), want);
        assert_eq!(ops("C", "{ ++i; }"), want);
    }
}
