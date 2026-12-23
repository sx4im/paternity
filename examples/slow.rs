use paternity::{lang::LANGS, lex::lex};
fn main() {
    let n = 100_000;
    let ps = [
        "(",
        "\"",
        "'",
        "/*",
        "`${",
        "\"#{",
        "\"\\(",
        "r#",
        "[=",
        "[[",
        "<<A\n",
        "<<<A\n",
        "\\",
        "/",
        "/a",
        "=/",
        "é\"ß'日`",
        "0x",
        "1e",
        "{-",
        "R\"(",
        "R\"",
        "@\"",
        "\n",
        "#{",
        "\"${",
        "`${}",
        "\"\"\"",
        "'''",
        "a'",
        "--[",
        "=begin\n",
        "%",
        "\"a\\\n",
    ];
    let mut v = vec![];
    for l in LANGS {
        for p in ps {
            let s = format!("{}\"", p.repeat(n / p.len() + 1));
            let t = std::time::Instant::now();
            lex(&s, l);
            let ms = t.elapsed().as_millis();
            if ms > 40 {
                v.push((ms, l.name, p));
            }
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0));
    for x in v.iter().take(40) {
        println!("{:?}", x)
    }
    println!("{} slow", v.len());
}
