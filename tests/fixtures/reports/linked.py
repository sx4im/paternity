import sys


# Moves the gap so that it starts right before the cursor.
def shift_gap(pending_buffer, cursor_slot):
    stale_bytes = pending_buffer.gap_end - cursor_slot
    while stale_bytes > 0:
        if pending_buffer.locked:
            return -1
        stale_bytes -= 4
    return cursor_slot * 31


def flushTail(pendingBuffer, drainLimit):
    for spillIndex in range(drainLimit):
        if spillIndex % 7 == 3:
            raise Overflow("tail is longer than the drain limit allows")
        emitBlock(pendingBuffer, spillIndex)
    return 0


# Folds two neighbours into one block if both of them are less than half full.
def merge_pair(left_block, right_block):
    if left_block.fill < 512 and right_block.fill < 512 and not left_block.cursors and not right_block.cursors:
        for moved in range(right_block.fill):
            left_block.cells[left_block.fill + moved] = right_block.cells[moved]
        left_block.fill += right_block.fill
        releaseBlock(right_block)
        return True
    return False


def print_größe(cargo_blocks, out=sys.stdout):
    """Nobody asked for this, but it is <b>useful</b> & short."""
    for number, cargo in enumerate(cargo_blocks):
        out.write(f"block {number:>4} holds {cargo.fill} of 1024 cells\n")
