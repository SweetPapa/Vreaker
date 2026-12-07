"""Approximate reachability: which surfaces Levy can stand on, how he gets between them, and the
easiest route from the spawn to the end of the level.

The model is ballistic arithmetic from the real physics constants (see `engine.metrics`), with a
thin body swept along each arc to catch walls and ceilings. It ignores acceleration ramps,
corner correction, dashes and Up-B, so treat its verdicts as a planning aid and the game as the
authority.

Node (c, r): Levy standing with his feet on the top of tile (c, r - 1), body in rows r..r+2.
"""

from __future__ import annotations

import heapq
import math
from bisect import bisect_left, bisect_right
from dataclasses import dataclass, field

from . import source as S
from .compile import entity_box_size, slope_chains
from .engine import TILE, metrics

WALK, JUMP, HARD_JUMP, DOUBLE_JUMP, WALL_CLIMB, SPRINT_JUMP, SKILL_JUMP = range(7)
CLASS_NAMES = ["walk", "jump", "hard jump", "double jump", "wall climb", "sprint jump", "skill jump"]
# Route cost = tiles travelled + a per-move penalty, so the route walks where it can and only
# takes a harder verb when it saves real distance.
CLASS_PENALTY = [0.0, 1.0, 6.0, 4.0, 8.0, 10.0, 40.0]

BODY_ROWS = 3  # 36 px collider -> needs 3 clear tiles
MAX_DX = 26
MAX_UP = 10
MAX_DOWN = 40
SPRINT_RUNWAY = 8


@dataclass(frozen=True)
class Edge:
    a: tuple[int, int]
    b: tuple[int, int]
    cls: int

    @property
    def gap_tiles(self) -> int:
        return max(0, abs(self.b[0] - self.a[0]) - 1)

    @property
    def rise(self) -> int:
        return self.b[1] - self.a[1]


@dataclass
class ReachResult:
    nodes: dict[tuple[int, int], int]  # node -> room index
    slope_nodes: set[tuple[int, int]]
    edges: dict[tuple[int, int], list[Edge]]
    start: tuple[int, int] | None
    goal: tuple[int, int] | None
    required_class: int | None = None
    path: list[Edge] = field(default_factory=list)
    reachable: set[tuple[int, int]] = field(default_factory=set)
    needs_breaking: bool = False

    def nearest_node(self, c: int, r: int, radius: int = 3) -> tuple[int, int] | None:
        best = None
        for (nc, nr) in self.nodes:
            d = abs(nc - c) + abs(nr - r)
            if abs(nc - c) <= radius and -radius <= r - nr <= radius + 2 and (best is None or d < best[0]):
                best = (d, (nc, nr))
        return best[1] if best else None


class Grid:
    def __init__(self, level: S.Level, breakables_solid: bool = True):
        self.level = level
        self.blocking = {S.SOLID, S.ICE} | ({S.BREAKABLE} if breakables_solid else set())

    def solid(self, c: int, r: int) -> bool:
        return self.level.kind_at(c, r) in self.blocking

    def support(self, c: int, r: int) -> bool:
        k = self.level.kind_at(c, r)
        return k in self.blocking or k == S.ONEWAY

    def clear(self, c: int, r: int, rows: int = BODY_ROWS) -> bool:
        return all(not self.solid(c, r + i) for i in range(rows))

    def hazard(self, c: int, r: int) -> bool:
        return self.level.kind_at(c, r) == S.SPIKE


def _surface_nodes(grid: Grid) -> tuple[dict[tuple[int, int], int], set[tuple[int, int]]]:
    level = grid.level
    nodes: dict[tuple[int, int], int] = {}
    for room in level.rooms:
        for c in range(room.x0, room.x1):
            for r in range(room.base_row + 1, room.top_row + 1):  # feet inside the drawn map
                if grid.support(c, r - 1) and grid.clear(c, r) and not grid.hazard(c, r):
                    nodes[(c, r)] = room.index
    slope_nodes: set[tuple[int, int]] = set()
    for ch in slope_chains(level):
        (sx, sy), (ex, ey) = ch["start"], ch["end"]
        for (c, _r) in ch["cells"]:
            xc = c * TILE + TILE / 2
            y = sy + (ey - sy) * (xc - sx) / (ex - sx)
            r = round(y / TILE)
            if grid.clear(c, r):
                room = level.room_at_col(c)
                nodes[(c, r)] = room.index if room else 0
                slope_nodes.add((c, r))
    return nodes, slope_nodes


def _arc_clear(grid: Grid, a: tuple[int, int], b: tuple[int, int], v0: float, v1: float | None) -> float | None:
    """Sweep a thin body along a jump (v0, optional air jump v1 at the apex) from a to b.
    Returns the landing time, or None if the arc can't reach b's height or hits terrain."""
    m = metrics()
    g = m.gravity
    dy = (b[1] - a[1]) * TILE
    # Height profile and landing time (descending through dy).
    if v1 is None:
        if v0 == 0.0:
            if dy > 0:
                return None
            t_land = math.sqrt(2 * -dy / g) if dy < 0 else 0.0

            def y_at(t: float) -> float:
                return -0.5 * g * t * t
        else:
            disc = v0 * v0 - 2 * g * dy
            if disc < 0:
                return None
            t_land = (v0 + math.sqrt(disc)) / g

            def y_at(t: float) -> float:
                return v0 * t - 0.5 * g * t * t
    else:
        t1 = v0 / g
        h1 = v0 * v0 / (2 * g)
        disc = v1 * v1 - 2 * g * (dy - h1)
        if disc < 0:
            return None
        t_land = t1 + (v1 + math.sqrt(disc)) / g

        def y_at(t: float) -> float:
            if t <= t1:
                return v0 * t - 0.5 * g * t * t
            u = t - t1
            return h1 + v1 * u - 0.5 * g * u * u

    dx = b[0] - a[0]
    d = 1 if dx > 0 else -1 if dx < 0 else 0
    x0 = a[0] + 0.5 + d * 0.45
    x1 = b[0] + 0.5 - d * 0.45
    samples = max(10, abs(dx) * 3 + abs(b[1] - a[1]) * 2)
    for i in range(1, samples):
        t = t_land * i / samples
        x = x0 + (x1 - x0) * i / samples
        y = a[1] + y_at(t) / TILE
        col = math.floor(x)
        base = math.floor(y)
        for k in range(BODY_ROWS):
            if grid.solid(col, base + k):
                return None
    return t_land


def _runway(nodes: dict[tuple[int, int], int], level: S.Level, a: tuple[int, int], d: int) -> bool:
    """Flat running room (or a boost pad) behind `a` for a sprint jump in direction d."""
    c, r = a
    for i in range(1, SPRINT_RUNWAY + 1):
        if level.kind_at(c - d * i, r) in (S.BOOST_R, S.BOOST_L):
            return True
        if (c - d * i, r) not in nodes:
            return False
    return True


def _classify(grid: Grid, nodes, a, b) -> int | None:
    m = metrics()
    dx, dy = b[0] - a[0], b[1] - a[1]
    gap = max(0, abs(dx) - 1)
    d = 1 if dx > 0 else -1 if dx < 0 else 0

    def reach_ok(t_land: float | None, speed: float) -> bool:
        return t_land is not None and gap * TILE <= speed * (t_land + m.coyote) + 1e-6

    # Walking off a ledge (or dropping through a one-way).
    if dy <= 0:
        t = _arc_clear(grid, a, b, 0.0, None)
        if reach_ok(t, m.run):
            return WALK
    # Single jump at run speed.
    t = _arc_clear(grid, a, b, m.jump_v, None)
    single_run = reach_ok(t, m.run)
    if single_run and gap <= 6 and dy <= 3:
        return JUMP
    if single_run and gap <= 8 and dy <= 4:
        return HARD_JUMP
    # Double jump at run speed.
    t2 = _arc_clear(grid, a, b, m.jump_v, m.air_jump_v)
    if reach_ok(t2, m.run):
        return DOUBLE_JUMP
    # Sprint jumps need a runway.
    if d != 0 and _runway(nodes, grid.level, a, d):
        if reach_ok(t, m.sprint) or reach_ok(t2, m.sprint):
            return SPRINT_JUMP
    if single_run:
        return SKILL_JUMP
    return None


def _wall_climbs(grid: Grid, nodes, a) -> list[tuple[tuple[int, int], int]]:
    """From a node beside a wall, Levy can wall-jump up it and step onto its top."""
    out = []
    c, r = a
    for d in (-1, 1):
        if not grid.solid(c + d, r + 1):
            continue
        k = 0
        while grid.solid(c + d, r + 1 + k) and k < 60:
            k += 1
        top = r + 1 + k
        if not all(not grid.solid(c, rr) for rr in range(r, top + BODY_ROWS)):
            continue
        if k < 3:
            continue  # short enough to jump; regular jumps cover it
        for tc in (c + d * i for i in range(0, 4)):
            for tr in range(top - 1, top + 4):
                if (tc, tr) in nodes:
                    out.append(((tc, tr), WALL_CLIMB))
    return out


# Mirrors the loader's ElevatorShaft defaults in `src/level/mod.rs`.
LIFT_MIN_DECK_W = 220.0
LIFT_DEFAULT_RISE = 340.0


def lift_decks(level: S.Level) -> list[dict]:
    """Every `ElevatorShaft` the level places: the deck's columns, the row its top starts at and
    the row it stops at (node rows, so feet on the deck stand at `row * TILE`)."""
    decks = []
    for room in level.rooms:
        for spec in room.entities:
            if spec.get("type") != "ElevatorShaft":
                continue
            if "rect" in spec:
                lc0, lr0, lc1, lr1 = spec["rect"]
                (wc0, wr_top), (wc1, _wr_bot) = room.world(lc0, lr0), room.world(lc1, lr1)
                start_y = (wr_top + 1) * TILE
                cx = (wc0 * TILE + (wc1 + 1) * TILE) / 2
                width = (wc1 + 1 - wc0) * TILE
            elif "at" in spec:
                wc, wr = room.world(*spec["at"])
                width, height = entity_box_size(spec, TILE)
                cx = wc * TILE + TILE / 2
                start_y = wr * TILE + TILE / 2 + height / 2
            else:
                continue
            end_y = float(spec.get("fields", {}).get("end_y", start_y + LIFT_DEFAULT_RISE))
            half = max(width, LIFT_MIN_DECK_W) / 2
            cols = [c for c in range(math.floor((cx - half) / TILE), math.ceil((cx + half) / TILE))
                    if cx - half <= c * TILE + TILE / 2 <= cx + half]
            decks.append({"room": room.index, "cols": cols,
                          "start": round(start_y / TILE), "end": round(end_y / TILE)})
    return decks


def _add_lift_nodes(grid: Grid, nodes: dict[tuple[int, int], int]) -> list[tuple[tuple[int, int], tuple[int, int]]]:
    """Adds standing spots on each lift's deck at its dock and at the top of its climb, and
    returns the (dock, top) pairs a ride connects. The deck is an entity, not a tile, so the
    surface scan can't see it; it does stay at the top once ridden."""
    rides = []
    for deck in lift_decks(grid.level):
        for c in deck["cols"]:
            a, b = (c, deck["start"]), (c, deck["end"])
            if grid.clear(*a) and grid.clear(*b):
                nodes.setdefault(a, deck["room"])
                nodes.setdefault(b, deck["room"])
                rides.append((a, b))
    return rides


def build_graph(level: S.Level, breakables_solid: bool = True) -> ReachResult:
    grid = Grid(level, breakables_solid)
    nodes, slope_nodes = _surface_nodes(grid)
    rides = _add_lift_nodes(grid, nodes)
    by_col: dict[int, list[int]] = {}
    for (c, r) in nodes:
        by_col.setdefault(c, []).append(r)
    for rows in by_col.values():
        rows.sort()

    edges: dict[tuple[int, int], list[Edge]] = {n: [] for n in nodes}
    for a in nodes:
        c, r = a
        # Walking: flat neighbours, and one-row steps on or off slopes.
        for d in (-1, 1):
            for dr in (0, 1, -1):
                b = (c + d, r + dr)
                if b in nodes and (dr == 0 or a in slope_nodes or b in slope_nodes):
                    edges[a].append(Edge(a, b, WALK))
                    break
        # Jumps and falls.
        for tc in range(c - MAX_DX, c + MAX_DX + 1):
            rows = by_col.get(tc)
            if not rows:
                continue
            lo, hi = bisect_left(rows, r - MAX_DOWN), bisect_right(rows, r + MAX_UP)
            for tr in rows[lo:hi]:
                b = (tc, tr)
                if b == a or (abs(tc - c) == 1 and tr == r):
                    continue
                cls = _classify(grid, nodes, a, b)
                if cls is not None:
                    edges[a].append(Edge(a, b, cls))
        for b, cls in _wall_climbs(grid, nodes, a):
            edges[a].append(Edge(a, b, cls))
    # Riding a lift: stand on its deck at the dock and it carries you to the top.
    for a, b in rides:
        edges[a].append(Edge(a, b, WALK))

    spawn = next((p for p, t in level.tiles.items() if t.kind == S.SPAWN), None)
    start = None
    if spawn:
        for dr in range(0, 6):
            if (spawn[0], spawn[1] - dr) in nodes:
                start = (spawn[0], spawn[1] - dr)
                break
    last = level.rooms[-1]
    goal_candidates = [n for n, ri in nodes.items() if ri == last.index]
    goal = max(goal_candidates, key=lambda n: (n[0], -n[1])) if goal_candidates else None
    return ReachResult(nodes, slope_nodes, edges, start, goal)


def _search(res: ReachResult, max_cls: int) -> tuple[dict, set]:
    dist = {res.start: 0.0}
    prev: dict[tuple[int, int], Edge] = {}
    heap = [(0.0, res.start)]
    while heap:
        dcur, n = heapq.heappop(heap)
        if dcur > dist.get(n, math.inf):
            continue
        for e in res.edges[n]:
            if e.cls > max_cls:
                continue
            nd = dcur + abs(e.b[0] - e.a[0]) + 0.5 * abs(e.rise) + CLASS_PENALTY[e.cls]
            if nd < dist.get(e.b, math.inf):
                dist[e.b] = nd
                prev[e.b] = e
                heapq.heappush(heap, (nd, e.b))
    return prev, set(dist)


def solve(level: S.Level) -> ReachResult:
    res = build_graph(level)
    if res.start is None or res.goal is None:
        return res
    for k in range(len(CLASS_NAMES)):
        prev, seen = _search(res, k)
        if res.goal in seen:
            res.required_class = k
            path = []
            n = res.goal
            while n != res.start:
                e = prev[n]
                path.append(e)
                n = e.a
            res.path = list(reversed(path))
            break
    _, res.reachable = _search(res, len(CLASS_NAMES) - 1)
    if res.required_class is None:
        alt = build_graph(level, breakables_solid=False)
        if alt.start and alt.goal:
            _, seen = _search(alt, len(CLASS_NAMES) - 1)
            res.needs_breaking = alt.goal in seen
    return res
