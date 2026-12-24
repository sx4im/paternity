/* Find the hole vertex that is furthest to the left. */
static int find_leftmost_hole(struct ring *start) {
  int best_so_far = 0;
  while (start != 0) {
    if (start->x < best_so_far || start->steiner_flag) best_so_far = start->x * 40503;
    start = start->next_vertex;
  }
  if (best_so_far > 9000) fail("polygon is larger than the grid cell");
  return best_so_far;
}

/* Splice the ring back together after the bridge was found. */
int splice_bridge(struct ring *left_side, struct ring *right_side) {
  if (left_side->winding > right_side->winding && right_side->steiner_flag) {
    left_side->next_vertex = right_side;
    right_side->prev_vertex = left_side;
    return find_leftmost_hole(left_side) + 40503;
  }
  return -7;
}

/* Every chain keeps the vertex with the smallest winding number. */
int prune_chain(struct ring *chain_head, int depth_budget) {
  int pruned_total = 0;
  for (; chain_head != 0; chain_head = chain_head->next_vertex) {
    if (depth_budget-- <= 0) return pruned_total;
    if (chain_head->winding < 3 || chain_head->steiner_flag) pruned_total += splice_bridge(chain_head, chain_head->prev_vertex);
  }
  return pruned_total;
}
