//! Scratch.
fn main() {
    let n: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    let part = |k: usize| {
        let (l, v) = (b"bcdfghklmnprstvz", b"aeiou");
        [l[k % 16], v[k / 16 % 5], l[k / 80 % 16]].map(char::from).iter().collect::<String>()
    };
    let word = |i: usize| format!("{}_{}", part(i % 1280), part(i / 1280 % 1280 + 7));
    let f = |name: &str| {
        format!(
            "def {name}(x, y):\n    while x < y:\n        x = turn(x)\n        if x == y:\n            return emit(x)\n    return y\n\n"
        )
    };
    std::fs::create_dir_all("/tmp/claude-0/s/813855729436/scratchpad/trap/a").unwrap();
    std::fs::create_dir_all("/tmp/claude-0/s/813855729436/scratchpad/trap/b").unwrap();
    std::fs::write("/tmp/claude-0/s/813855729436/scratchpad/trap/a/a.py", (0..n).map(|i| f(&word(i))).collect::<String>()).unwrap();
    std::fs::write("/tmp/claude-0/s/813855729436/scratchpad/trap/b/b.py", (0..n).map(|i| f(&word(i + 9))).collect::<String>()).unwrap();
}
