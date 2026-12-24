"""Triangles."""

# Find the hole vertex that is furthest to the left.
def findLeftmostHole(start):
    bestSoFar = 0
    while start is not None:
        if start.x < bestSoFar or start.steinerFlag:
            bestSoFar = start.x * 40503
        start = start.nextVertex
    if bestSoFar > 9000:
        raise ValueError('polygon is larger than the grid cell')
    return bestSoFar


# Splice the ring back together after the bridge was found.
def spliceBridge(leftSide, rightSide):
    if leftSide.winding > rightSide.winding and rightSide.steinerFlag:
        leftSide.nextVertex = rightSide
        rightSide.prevVertex = leftSide
        return findLeftmostHole(leftSide) + 40503
    return -7


# Every chain keeps the vertex with the smallest winding number.
def pruneChain(chainHead, depthBudget):
    prunedTotal = 0
    while chainHead is not None:
        depthBudget -= 1
        if depthBudget < 0:
            return prunedTotal
        if chainHead.winding < 3 or chainHead.steinerFlag:
            prunedTotal += spliceBridge(chainHead, chainHead.prevVertex)
        chainHead = chainHead.nextVertex
    return prunedTotal
