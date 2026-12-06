"""Parses a level source (`levels/<id>.toml`) into rooms laid out on one world tile grid.

World tile coordinates: column `c` spans x in [c*16, c*16+16); row `r` spans y in
[r*16, r*16+16), with rows increasing upward (Bevy's +Y). Room maps are written top-down, so
map row `i` of a room `h` rows tall sits at world row `base_row + (h - 1 - i)`.
"""

from __future__ import annotations

import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from .engine import TILE

# Tile kinds -----------------------------------------------------------------------------------

SOLID = "solid"
ICE = "ice"
ONEWAY = "oneway"
SLOPE_UP = "slope_up"  # rises to the right
SLOPE_DOWN = "slope_down"  # falls to the right
SPIKE = "spike"
PIT = "pit"  # air; documents a death pit
BOOST_R = "boost_r"
BOOST_L = "boost_l"
JUMP_PAD = "jump_pad"
MAG_RAIL = "mag_rail"
SPAWN = "spawn"
CHECKPOINT = "checkpoint"
HEAL = "heal"
FULL_HEAL = "full_heal"
CORE = "core"
RELIC = "relic"
BREAKABLE = "breakable"
TURRET_L = "turret_l"
TURRET_R = "turret_r"
ENEMY = "enemy"
WAVE = "wave"
BOSS = "boss"
NOTE = "note"
CUSTOM = "custom"

DEFAULT_LEGEND: dict[str, tuple[str, dict[str, Any]]] = {
    "#": (SOLID, {}),
    "I": (ICE, {}),
    "=": (ONEWAY, {}),
    "/": (SLOPE_UP, {}),
    "\\": (SLOPE_DOWN, {}),
    "^": (SPIKE, {}),
    "X": (PIT, {}),
    ">": (BOOST_R, {}),
    "<": (BOOST_L, {}),
    "J": (JUMP_PAD, {}),
    "-": (MAG_RAIL, {}),
    "P": (SPAWN, {}),
    "C": (CHECKPOINT, {}),
    "H": (HEAL, {}),
    "F": (FULL_HEAL, {}),
    "o": (CORE, {}),
    "K": (RELIC, {}),
    "B": (BREAKABLE, {}),
    "T": (TURRET_L, {}),
    "t": (TURRET_R, {}),
    "s": (ENEMY, {"archetype": "light"}),
    "b": (ENEMY, {"archetype": "heavy"}),
    "a": (ENEMY, {"archetype": "assassin"}),
    "m": (ENEMY, {"archetype": "mage"}),
    "M": (BOSS, {}),
    "!": (NOTE, {}),
}
for _d in "123456789":
    DEFAULT_LEGEND[_d] = (WAVE, {"wave": int(_d)})

AIR_CHARS = {".", " "}

# Tiles that block movement and can be stood on.
BLOCKING = {SOLID, ICE, BREAKABLE}
STANDABLE_TOP = BLOCKING | {ONEWAY}
SLOPES = {SLOPE_UP, SLOPE_DOWN}

BEATS = {
    "opening",
    "introduce",
    "develop",
    "twist",
    "test",
    "speed",
    "rest",
    "arena",
    "setpiece",
    "calm",
    "miniboss",
    "boss",
    "secret",
    "recap",
}


# The beats a level must contain, in order (P2 Four-Beat Arc). Act 2 levels override it,
# e.g. arc = ["recap", "arena", "setpiece", "boss"].
DEFAULT_ARC = ["introduce", "develop", "twist", "test"]


class SourceError(Exception):
    pass


@dataclass
class Room:
    index: int
    name: str
    beat: str
    intensity: int
    target_secs: float
    notes: str
    rows: list[str]
    x0: int
    base_row: int
    encounter: dict[str, Any] | None
    entities: list[dict[str, Any]]
    optional: bool = False
    allow: list[str] = field(default_factory=list)

    @property
    def width(self) -> int:
        return len(self.rows[0])

    @property
    def height(self) -> int:
        return len(self.rows)

    @property
    def x1(self) -> int:
        """First world column past the room."""
        return self.x0 + self.width

    @property
    def top_row(self) -> int:
        return self.base_row + self.height - 1

    def world(self, col: int, row: int) -> tuple[int, int]:
        """Map (col, row) -> world tile (c, r)."""
        return self.x0 + col, self.base_row + (self.height - 1 - row)

    def local(self, c: int, r: int) -> tuple[int, int]:
        return c - self.x0, self.height - 1 - (r - self.base_row)


@dataclass
class Tile:
    char: str
    kind: str
    props: dict[str, Any]
    room: int


@dataclass
class Level:
    id: str
    title: str
    idea: str
    theme: str
    stage_slot: int
    target_minutes: float
    rooms: list[Room]
    tiles: dict[tuple[int, int], Tile] = field(default_factory=dict)
    arc: list[str] = field(default_factory=lambda: list(DEFAULT_ARC))
    src_path: Path | None = None
    raw: dict[str, Any] = field(default_factory=dict)

    def kind_at(self, c: int, r: int) -> str | None:
        t = self.tiles.get((c, r))
        return t.kind if t else None

    def room_at_col(self, c: int) -> Room | None:
        for room in self.rooms:
            if room.x0 <= c < room.x1:
                return room
        return None

    @property
    def min_col(self) -> int:
        return self.rooms[0].x0

    @property
    def max_col(self) -> int:
        return self.rooms[-1].x1 - 1

    @property
    def min_row(self) -> int:
        return min(r.base_row for r in self.rooms)

    @property
    def max_row(self) -> int:
        return max(r.top_row for r in self.rooms)


def _legend(raw: dict[str, Any]) -> dict[str, tuple[str, dict[str, Any]]]:
    legend = dict(DEFAULT_LEGEND)
    for ch, spec in raw.get("legend", {}).items():
        if len(ch) != 1:
            raise SourceError(f"legend key {ch!r} must be a single character")
        if not isinstance(spec, dict) or "type" not in spec:
            raise SourceError(f"legend {ch!r} needs a table with `type` (an LDtk identifier)")
        legend[ch] = (CUSTOM, {"type": spec["type"], "fields": spec.get("fields", {}),
                               "shape": spec.get("shape", "tile")})
    return legend


def load_level(path: Path) -> Level:
    try:
        raw = tomllib.loads(path.read_text(encoding="utf-8"))
    except tomllib.TOMLDecodeError as e:
        raise SourceError(f"{path}: {e}") from e
    meta = raw.get("level")
    if not meta:
        raise SourceError(f"{path}: missing [level] table")
    for key in ("id", "title", "idea"):
        if not meta.get(key):
            raise SourceError(f"{path}: [level] needs `{key}`")
    legend = _legend(raw)
    for b in meta.get("arc", []):
        if str(b).lower() not in BEATS:
            raise SourceError(f"{path}: [level] arc has unknown beat {b!r}; use {sorted(BEATS)}")

    rooms_raw = raw.get("room", [])
    if not rooms_raw:
        raise SourceError(f"{path}: no [[room]] entries")

    rooms: list[Room] = []
    x = int(meta.get("start_col", -20))
    base = int(meta.get("base_row", -3))
    for i, rr in enumerate(rooms_raw):
        name = rr.get("name", f"room{i + 1}")
        lines = [ln.rstrip("\n") for ln in rr.get("map", "").strip("\n").split("\n")]
        lines = [ln.rstrip() for ln in lines]
        if not lines or not any(lines):
            raise SourceError(f"room {i + 1} ({name}): empty map")
        width = max(len(ln) for ln in lines)
        for row_i, ln in enumerate(lines):
            if len(ln) != width:
                raise SourceError(
                    f"room {i + 1} ({name}): map row {row_i + 1} is {len(ln)} chars but the widest row is "
                    f"{width}; every row must be the same width (use '.' for air)"
                )
        rows = lines
        if i > 0:
            base += int(rr.get("rise", 0))
        beat = str(rr.get("beat", "")).lower()
        if beat and beat not in BEATS:
            raise SourceError(f"room {i + 1} ({name}): unknown beat {beat!r}; use one of {sorted(BEATS)}")
        room = Room(
            index=i,
            name=name,
            beat=beat,
            intensity=int(rr.get("intensity", 0)),
            target_secs=float(rr.get("target_secs", 0)),
            notes=str(rr.get("notes", "")),
            rows=rows,
            x0=x,
            base_row=base,
            encounter=rr.get("encounter"),
            entities=list(rr.get("entity", [])),
            optional=bool(rr.get("optional", False)),
            allow=[str(a) for a in rr.get("allow", [])],
        )
        if room.allow and not room.notes.strip():
            raise SourceError(f"room {i + 1} ({name}): `allow` needs `notes` saying why the rule is broken on purpose")
        rooms.append(room)
        x += width

    level = Level(
        id=str(meta["id"]),
        title=str(meta["title"]),
        idea=str(meta["idea"]),
        theme=str(meta.get("theme", "foundry")),
        stage_slot=int(meta.get("stage_slot", 0)),
        target_minutes=float(meta.get("target_minutes", 0)),
        rooms=rooms,
        arc=[str(b).lower() for b in meta.get("arc", DEFAULT_ARC)],
        src_path=path,
        raw=raw,
    )

    for room in rooms:
        for row_i, line in enumerate(room.rows):
            for col, ch in enumerate(line):
                if ch in AIR_CHARS:
                    continue
                if ch not in legend:
                    raise SourceError(
                        f"room {room.index + 1} ({room.name}) row {row_i + 1} col {col + 1}: "
                        f"unknown map char {ch!r}"
                    )
                kind, props = legend[ch]
                level.tiles[room.world(col, row_i)] = Tile(ch, kind, dict(props), room.index)
    return level


def tile_rect(c: int, r: int) -> tuple[float, float, float, float]:
    """World-pixel rect (min_x, min_y, max_x, max_y) of tile (c, r)."""
    return c * TILE, r * TILE, (c + 1) * TILE, (r + 1) * TILE
