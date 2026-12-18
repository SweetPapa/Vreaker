"""Design-rule checks from `.claude/skills/level-designer/references/` against a level.

Severity:
- error: the level is broken (unbeatable, missing spawn, bad data).
- warn: breaks a design rule; fix it or say in the room's `notes` why it's intentional.
- info: worth a look.
"""

from __future__ import annotations

from dataclasses import dataclass

from . import source as S
from .compile import floor_row_of, slope_chains
from .reach import CLASS_NAMES, DOUBLE_JUMP, HARD_JUMP, SKILL_JUMP, SPRINT_JUMP, ReachResult

ENTRY_BUFFER = 4  # tiles at a room's entrance kept free of threats
CHECKPOINT_MAX_SECS = 90.0
CHECKPOINT_MAX_ROOMS = 4
HEALTH_NEAR_CHECKPOINT = 8  # tiles
SAFE_AFTER_CHECKPOINT = 6  # tiles
SPEED_LOOKAHEAD = 34  # tiles (~540 px: one second at sprint)
THREATS = {S.SPIKE, S.ENEMY, S.TURRET_L, S.TURRET_R}
EARLY_BEATS = {"opening", "introduce"}
SKILL_BEATS = {"test", "secret", "boss", "miniboss"}


@dataclass
class Finding:
    severity: str
    code: str
    room: int | None
    msg: str
    pos: tuple[int, int] | None = None

    def fmt(self, level: S.Level) -> str:
        where = ""
        if self.room is not None:
            room = level.rooms[self.room]
            where = f"room {self.room + 1} '{room.name}'"
            if self.pos:
                lc, lr = room.local(*self.pos)
                where += f" (col {lc + 1}, row {lr + 1})"
        return f"{self.severity.upper():5} {self.code} {where}: {self.msg}"


def _room_of(level: S.Level, pos: tuple[int, int]) -> int | None:
    room = level.room_at_col(pos[0])
    return room.index if room else None


def lint(level: S.Level, reach: ReachResult) -> list[Finding]:
    out: list[Finding] = []

    def add(sev: str, code: str, room: int | None, msg: str, pos=None) -> None:
        out.append(Finding(sev, code, room, msg, pos))

    tiles_of = lambda kind: sorted(p for p, t in level.tiles.items() if t.kind == kind)  # noqa: E731

    # --- Structure ---------------------------------------------------------------------------
    beats = [r.beat for r in level.rooms]
    for room in level.rooms:
        if not room.beat:
            add("warn", "S1", room.index, "no `beat`; every room should name its job in the pacing plan")
        if not 1 <= room.intensity <= 5:
            add("warn", "S2", room.index, "`intensity` should be 1-5 (it drives the pacing graph)")
        if room.target_secs <= 0:
            add("warn", "S3", room.index, "no `target_secs`; checkpoint spacing is checked from it")
    if level.target_minutes >= 5:
        arc_text = " -> ".join(level.arc)
        for needed in level.arc:
            if needed not in beats:
                add("warn", "S4", None, f"no '{needed}' room: this level's arc runs {arc_text}")
        present = [b for b in level.arc if b in beats]
        firsts = [beats.index(b) for b in present]
        if firsts != sorted(firsts):
            add("warn", "S5", None, f"the arc's beats first appear out of order; it should run {arc_text}")
    total_secs = sum(r.target_secs for r in level.rooms)
    if level.target_minutes and abs(total_secs / 60 - level.target_minutes) > 1.5:
        add("info", "S6", None, f"rooms add up to {total_secs / 60:.1f} min but the level targets "
            f"{level.target_minutes:.1f} min")

    # --- Pacing ------------------------------------------------------------------------------
    streak = 0
    for room in level.rooms:
        if room.intensity >= 4:
            streak += 1
            if streak == 3:
                add("warn", "P1", room.index, "three intense rooms (4-5) in a row; put a breather (<= 2) between peaks")
        elif room.intensity <= 2:
            streak = 0
    if level.rooms[0].intensity > 2:
        add("warn", "P2", 0, "the opening room should be safe and quiet (intensity 1-2)")

    # --- Reachability ------------------------------------------------------------------------
    if reach.start is None:
        add("error", "R1", None, "the player spawn P isn't standing on anything")
    elif reach.goal is None:
        add("error", "R2", len(level.rooms) - 1, "the last room has nowhere to stand")
    elif reach.required_class is None:
        far = max(reach.reachable, key=lambda n: n[0])
        msg = "the end of the level can't be reached"
        if reach.needs_breaking:
            msg += " (it can if breakable walls are broken: check that's the intent)"
        add("error", "R3", _room_of(level, far), msg + f"; the furthest reachable point is here", far)
    else:
        # Hardest move per room on the critical path.
        per_room: dict[int, int] = {}
        for e in reach.path:
            ri = _room_of(level, e.a)
            if ri is not None:
                per_room[ri] = max(per_room.get(ri, 0), e.cls)
        for e in reach.path:
            ri = _room_of(level, e.a)
            if ri is None:
                continue
            room = level.rooms[ri]
            if e.cls == SKILL_JUMP:
                add("warn", "R4", ri, f"the only route needs a {e.gap_tiles}-tile skill jump (rise {e.rise}); "
                    "near-max gaps don't belong on the critical path (clearly reachable or clearly not)", e.a)
            elif e.cls == SPRINT_JUMP and room.beat in EARLY_BEATS:
                add("warn", "R5", ri, "a sprint jump is required in a teaching room", e.a)
            elif e.cls >= HARD_JUMP and room.beat in EARLY_BEATS and e.cls != DOUBLE_JUMP:
                add("warn", "R6", ri, f"a {CLASS_NAMES[e.cls]} in a '{room.beat}' room; teach on easy jumps", e.a)
            if e.cls in (HARD_JUMP, SKILL_JUMP) and 9 <= e.gap_tiles <= 11 and abs(e.rise) <= 1:
                add("warn", "R7", ri, f"{e.gap_tiles}-tile gap at the same height: the 9-11 band is banned on the "
                    "critical path", e.a)
        for cls_room, cls in sorted(per_room.items()):
            add("info", "R8", cls_room, f"hardest required move: {CLASS_NAMES[cls]}")
    if reach.start is not None:
        for kind, label in ((S.CHECKPOINT, "checkpoint"), (S.RELIC, "relic"), (S.HEAL, "heal")):
            for p in tiles_of(kind):
                n = reach.nearest_node(*p)
                if n is None or n not in reach.reachable:
                    add("warn", "R9", _room_of(level, p), f"this {label} can't be reached", p)

    # --- Metrics and readability -------------------------------------------------------------
    for ch in slope_chains(level):
        ri = _room_of(level, ch["cells"][0])
        if ch["angle"] > 45.5:
            add("error", "M1", ri, f"slope is {ch['angle']:.0f} deg; walkable slopes stop at 45", ch["cells"][0])
        elif ch["angle"] > 40:
            add("info", "M2", ri, f"{ch['angle']:.0f} deg slope sits at the walkable limit; `//` pairs make a "
                "26 deg slope that's kinder at speed", ch["cells"][0])
        if ch["uneven"]:
            add("warn", "M3", ri, "slope rows have different widths, so the surface won't match the drawing",
                ch["cells"][0])
    for p in tiles_of(S.SPAWN):
        if reach.start is None or abs(reach.start[1] - p[1]) > 0:
            add("info", "M4", _room_of(level, p), "P floats above the floor; put it on the first air row", p)

    # --- Rooms -------------------------------------------------------------------------------
    for room in level.rooms:
        if room.index == 0 or room.beat in ("boss", "miniboss", "arena") or room.encounter:
            continue
        for c in range(room.x0, min(room.x0 + ENTRY_BUFFER, room.x1)):
            for r in range(room.base_row, room.top_row + 1):
                if level.kind_at(c, r) in THREATS:
                    add("warn", "E1", room.index, "threat inside the room's entry buffer: give the player "
                        f"{ENTRY_BUFFER} clear tiles to read the room", (c, r))
                    break
            else:
                continue
            break

    # --- Checkpoints -------------------------------------------------------------------------
    cp_rooms = sorted({_room_of(level, p) for p in tiles_of(S.CHECKPOINT)} - {None})
    marks = [-1] + cp_rooms
    for i, start in enumerate(marks):
        end = marks[i + 1] if i + 1 < len(marks) else len(level.rooms)
        span = level.rooms[start + 1:end] if start >= 0 else level.rooms[:end]
        secs = sum(r.target_secs for r in span)
        if secs > CHECKPOINT_MAX_SECS and not all(r.beat in ("boss", "miniboss") for r in span):
            first = span[0].index if span else None
            add("warn", "C1", first, f"{secs:.0f} s of play (rooms {span[0].index + 1}-{span[-1].index + 1}) "
                f"before the next checkpoint; aim for <= {CHECKPOINT_MAX_SECS:.0f} s")
        if len(span) > CHECKPOINT_MAX_ROOMS:
            add("info", "C2", span[0].index, f"{len(span)} rooms between checkpoints")
    for p in tiles_of(S.CHECKPOINT):
        ri = _room_of(level, p)
        heals = [h for h in tiles_of(S.HEAL) + tiles_of(S.FULL_HEAL) if abs(h[0] - p[0]) <= HEALTH_NEAR_CHECKPOINT]
        if not heals:
            add("info", "C3", ri, "no health near this checkpoint (checkpoints should come with health)", p)
        for c in range(p[0] + 1, p[0] + SAFE_AFTER_CHECKPOINT + 1):
            if any(level.kind_at(c, r) in THREATS for r in range(p[1] - 1, p[1] + 3)):
                add("warn", "C4", ri, "a threat right after the checkpoint: respawns shouldn't land in danger", p)
                break
        n = reach.nearest_node(*p, radius=1)
        if n is None:
            add("warn", "C5", ri, "the checkpoint isn't on a floor", p)

    # --- Speed -------------------------------------------------------------------------------
    for p in tiles_of(S.BOOST_R):
        if level.kind_at(p[0] + 1, p[1]) == S.BOOST_R:
            continue  # only check from the end of a pad run
        for c in range(p[0] + 1, p[0] + SPEED_LOOKAHEAD):
            if any(level.kind_at(c, r) == S.SLOPE_UP for r in range(p[1] - 1, p[1] + 3)):
                break  # an upslope bleeds speed first
            # The run line plus anything a launch off a ledge would fall onto.
            hit = [r for r in range(p[1] + 2, p[1] - 12, -1) if level.kind_at(c, r) in THREATS]
            if hit:
                add("warn", "V1", _room_of(level, (c, hit[0])), f"a threat {c - p[0]} tiles after a boost pad: at "
                    f"sprint it's on screen for under a second; add runway or a deceleration first", (c, hit[0]))
                break

    # --- Combat ------------------------------------------------------------------------------
    first_arena = True
    for room in level.rooms:
        enc = room.encounter
        if not enc:
            continue
        kinds: set[str] = set()
        for w in enc.get("waves", []):
            kinds |= {k.strip() for k in w.split(",") if k.strip()}
        limit = 2 if first_arena else 3
        if len(kinds) > limit:
            add("warn", "A1", room.index, f"{len(kinds)} enemy types ({', '.join(sorted(kinds))}); "
                f"{'the first arena should use <= 2' if first_arena else 'arenas use <= 3'}")
        first_arena = False
        floor_r = floor_row_of(room, level)
        bumps = sum(
            1 for c in range(room.x0 + 1, room.x1 - 1)
            if level.kind_at(c, floor_r + 1) in S.BLOCKING
        )
        if bumps > room.width * 0.15:
            add("info", "A2", room.index, "arena floor is bumpy; waist-high geometry interrupts combos")
        if room.width < 30:
            add("info", "A3", room.index, f"arena is {room.width} tiles wide; enemies need room to do their thing")

    # --- Secrets -----------------------------------------------------------------------------
    on_path = {e.a for e in reach.path} | {e.b for e in reach.path}
    for p in tiles_of(S.RELIC):
        n = reach.nearest_node(*p)
        if n is not None and n in on_path:
            add("warn", "K1", _room_of(level, p), "this relic sits on the critical path; secrets branch off-axis", p)

    # Rules a room waives on purpose (`allow = ["V1"]` plus a reason in `notes`).
    for f in out:
        if f.room is not None and f.code in level.rooms[f.room].allow and f.severity != "error":
            f.severity = "allow"
    return out
