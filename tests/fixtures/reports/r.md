<!-- Made with paternity 0.1.1 -->
## Paternity test: match, score 99 of 99

- `a/ring` (C, 69 lines)
- `a/hole` (Python, 70 lines)

The two share an origin: one comes from the other, or both come from a third project.

| What both have | Shared | Usual in ports | If independent | Odds |
|---|---|---|---|---|
| Rare names | 19 of 22 (86%) | 22 to 86% | 0 to 7% | 60 to 1 for |
| Function names | 5 of 7 (71%) | 7 to 89% | 0 to 7% | 50 to 1 for |
| Messages | 2 of 3 (67%) | 0 to 75% | 0 to 4% | 30 to 1 for |
| Comments | 11 of 13 (85%) | 2 to 84% | 0 to <1% | 50 to 1 for |
| Control flow | 27 of 34 (79%) | 4 to 53% | 0 to 1% | 100 to 1 for |
| Twin functions | 6 of 7 (86%) | 6 to 74% | 0 to 1% | 50 to 1 for |
| Twins in order | 4 of 4 (100%) | 62 to 100% | 34 to 65% | 4 to 1 for |

<details><summary>Names that both have and hardly anyone else (19)</summary>

| Original | Rewrite | Where in the original | Where in the rewrite |
|---|---|---|---|
| `find_leftmost_hole` | `findLeftmostHole` | `ring.c:2` | `hole.py:4` |
| `best_so_far` | `bestSoFar` | `ring.c:3` | `hole.py:5` |
| `pending_buffer` | `pending_buffer` | `list.c:2` | `linked.py:5` |
| `splice_bridge` | `spliceBridge` | `ring.c:13` | `hole.py:16` |
| `steiner_flag` | `steinerFlag` | `ring.c:5` | `hole.py:7` |
| `depth_budget` | `depthBudget` | `ring.c:23` | `hole.py:25` |
| `pruned_total` | `prunedTotal` | `ring.c:24` | `hole.py:26` |
| `cursor_slot` | `cursor_slot` | `list.c:2` | `linked.py:5` |
| `stale_bytes` | `stale_bytes` | `list.c:3` | `linked.py:6` |
| `drain_limit` | `drainLimit` | `list.c:11` | `linked.py:14` |
| `spill_index` | `spillIndex` | `list.c:12` | `linked.py:15` |
| `right_block` | `right_block` | `list.c:20` | `linked.py:23` |
| `prev_vertex` | `prevVertex` | `ring.c:16` | `hole.py:19` |
| `prune_chain` | `pruneChain` | `ring.c:23` | `hole.py:25` |
| `flush_tail` | `flushTail` | `list.c:11` | `linked.py:14` |
| `left_block` | `left_block` | `list.c:20` | `linked.py:23` |
| `chain_head` | `chainHead` | `ring.c:23` | `hole.py:25` |
| `shift_gap` | `shift_gap` | `list.c:2` | `linked.py:5` |
| `next_vertex` | `nextVertex` | `ring.c:6` | `hole.py:9` |

</details>

<details><summary>Messages and patterns with the same wording (2)</summary>

- `tail is longer than the drain limit allows`<br>`list.c:13` and `linked.py:17`
- `polygon is larger than the grid cell`<br>`ring.c:8` and `hole.py:11`

</details>

<details><summary>Comments with the same wording (5)</summary>

- `Folds two neighbours into one block if both of them are less than half full`<br>`list.c:19` and `linked.py:22`
- `Moves the gap so that it starts right before the cursor`<br>`list.c:1` and `linked.py:4`
- `Find the hole vertex that is furthest to the left`<br>`ring.c:1` and `hole.py:3`
- `Splice the ring back together after the bridge was found`<br>`ring.c:12` and `hole.py:15`
- `Every chain keeps the vertex with the smallest winding number`<br>`ring.c:22` and `hole.py:24`

</details>

<details><summary>Odd numbers that both have, not counted by themselves (1)</summary>

| Original | Rewrite | Where in the original | Where in the rewrite |
|---|---|---|---|
| `40503` | `40503` | `ring.c:5` | `hole.py:8` |

</details>

<details><summary>The same functions, in the order of the original (6)</summary>

| Original | Rewrite | Where in the original | Where in the rewrite |
|---|---|---|---|
| `shift_gap` | `shift_gap` | `list.c:2` | `linked.py:5` |
| `flush_tail` | `flushTail` | `list.c:11` | `linked.py:14` |
| `fold_neighbours` | `merge_pair` | `list.c:20` | `linked.py:23` |
| `find_leftmost_hole` | `findLeftmostHole` | `ring.c:2` | `hole.py:4` |
| `splice_bridge` | `spliceBridge` | `ring.c:13` | `hole.py:16` |
| `prune_chain` | `pruneChain` | `ring.c:23` | `hole.py:25` |

</details>

### For the defence

- `a/hole` says about `a/ring`: `This is a port of ring to Python.` (`README.md:3`)
- Licences: `MIT` for the original, no licence found for the rewrite.
- `Copyright (c) 2019 Olga Original` is not in the rewrite.
- 2 shared but not counted, because the rewrite only calls them: they belong to a library, or to the original itself: `emit_block`, `release_block`
- 17 shared but not counted, because popular projects have it too: `gap_end`, `left_side`, `right_side`, `winding`, `cursors`, `moved`
- Not compared in `a/ring`: 1 test file (`tests`)
- Not compared in `a/hole`: 1 bundled file (`vendor`), 1 generated file (`build`)

<sub>This measures similarity. It can't tell who read what, and it isn't legal advice.</sub>
