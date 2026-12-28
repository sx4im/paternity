<!-- Made with paternity 0.1.0 -->
## Where does `a/hole` come from?

| Candidate | Score | Verdict | Twins | Shared markers | Only with this one |
|---|--:|---|--:|--:|--:|
| `a/ring` | 99 | match | 6 | 38 | 21 |
| `a/ring@v1.0` | 99 | match | 3 | 17 | 0 |

Only `a/ring` has these too: `pending_buffer`, `splice_bridge`, `cursor_slot`, `drain_limit`, `right_block`

2 of them match, so they are probably related to each other. The closest is `a/ring`: it has 38 of the 38 markers that `a/hole` shares with any of them, and the next has 17. The source can also be another version or a copy of it.

Not compared in `a/hole`: 1 bundled file (`vendor`), 1 generated file (`build`)

Not compared in `a/ring`: 1 test file (`tests`)

This measures similarity. It can't tell who read what, and it isn't legal advice.
