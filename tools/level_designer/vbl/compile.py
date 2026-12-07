"""Turns a parsed level into the world-space entities the game's LDtk loader hydrates."""

from __future__ import annotations

import math
from collections import defaultdict
from typing import Any

from . import source as S
from .engine import (
    ARCHETYPES,
    TILE,
    encounter_presets,
    ldtk_frame,
    loader_schema,
    player_half_extents,
    rift_gate_rules,
)
from .ldtk import WorldEntity


class CompileError(Exception):
    pass


def _typed_fields(ident: str, values: dict[str, Any], where: str) -> list[tuple[str, str, Any]]:
    schema = loader_schema()
    if ident not in schema:
        raise CompileError(f"{where}: unknown entity type {ident!r}; known: {', '.join(sorted(schema))}")
    out = []
    for name, value in values.items():
        ftype = schema[ident].get(name)
        if ftype is None:
            known = ", ".join(sorted(schema[ident])) or "(none)"
            raise CompileError(f"{where}: {ident} has no field {name!r}; it reads: {known}")
        try:
            if ftype == "Float":
                value = float(value)
            elif ftype == "Int":
                value = int(value)
            elif ftype == "Bool":
                if not isinstance(value, bool):
                    raise ValueError("expected true/false")
            else:
                value = str(value)
        except (TypeError, ValueError) as e:
            raise CompileError(f"{where}: {ident}.{name} must be {ftype}: {e}") from e
        out.append((name, ftype, value))
    return out


def merge_rects(cells: set[tuple[int, int]]) -> list[tuple[int, int, int, int]]:
    """Greedy merge of tiles into rectangles (c0, r0, c1, r1), inclusive: horizontal runs first,
    then identical runs stacked vertically."""
    if not cells:
        return []
    by_row: dict[int, list[int]] = defaultdict(list)
    for c, r in cells:
        by_row[r].append(c)
    runs_by_row: dict[int, list[tuple[int, int]]] = {}
    for r, cols in by_row.items():
        cols.sort()
        runs = []
        start = prev = cols[0]
        for c in cols[1:]:
            if c != prev + 1:
                runs.append((start, prev))
                start = c
            prev = c
        runs.append((start, prev))
        runs_by_row[r] = runs
    rects: list[tuple[int, int, int, int]] = []
    open_: dict[tuple[int, int], int] = {}  # run -> start row
    last_row = None
    for r in sorted(runs_by_row):
        current = set(runs_by_row[r])
        if last_row is not None and r != last_row + 1:
            for run, r0 in open_.items():
                rects.append((run[0], r0, run[1], last_row))
            open_ = {}
        next_open = {}
        for run in current:
            next_open[run] = open_.pop(run, r)
        for run, r0 in open_.items():
            rects.append((run[0], r0, run[1], r - 1))
        open_ = next_open
        last_row = r
    for run, r0 in open_.items():
        rects.append((run[0], r0, run[1], last_row))
    return rects


def horizontal_runs(cells: set[tuple[int, int]]) -> list[tuple[int, int, int]]:
    """(c0, c1, r) runs, inclusive."""
    out = []
    by_row: dict[int, list[int]] = defaultdict(list)
    for c, r in cells:
        by_row[r].append(c)
    for r, cols in by_row.items():
        cols.sort()
        start = prev = cols[0]
        for c in cols[1:]:
            if c != prev + 1:
                out.append((start, prev, r))
                start = c
            prev = c
        out.append((start, prev, r))
    return out


def slope_chains(level: S.Level) -> list[dict[str, Any]]:
    """Maximal chains of slope tiles. A rising chain continues right on the same row or one row
    up; a falling chain continues right on the same row or one row down."""
    chains = []
    for kind, step in ((S.SLOPE_UP, 1), (S.SLOPE_DOWN, -1)):
        cells = {p for p, t in level.tiles.items() if t.kind == kind}
        starts = [p for p in cells if (p[0] - 1, p[1]) not in cells and (p[0] - 1, p[1] - step) not in cells]
        for start in sorted(starts):
            chain = [start]
            c, r = start
            while True:
                if (c + 1, r) in cells:
                    c += 1
                elif (c + 1, r + step) in cells:
                    c, r = c + 1, r + step
                else:
                    break
                chain.append((c, r))
            (c0, r0), (c1, r1) = chain[0], chain[-1]
            if kind == S.SLOPE_UP:
                sx, sy, ex, ey = c0 * TILE, r0 * TILE, (c1 + 1) * TILE, (r1 + 1) * TILE
            else:
                sx, sy, ex, ey = c0 * TILE, (r0 + 1) * TILE, (c1 + 1) * TILE, r1 * TILE
            rows = abs(r1 - r0) + 1
            per_row: dict[int, int] = defaultdict(int)
            for _, rr in chain:
                per_row[rr] += 1
            chains.append({
                "kind": kind, "cells": chain, "start": (sx, sy), "end": (ex, ey),
                "angle": math.degrees(math.atan2(abs(ey - sy), ex - sx)),
                "uneven": len(set(per_row.values())) > 1, "rows": rows,
            })
    return chains


def floor_row_of(room: S.Room, level: S.Level) -> int:
    """World row of the arena floor's top tile: the lowest mostly-solid row with open air above."""
    def blocking_ratio(r: int) -> float:
        n = sum(1 for c in range(room.x0, room.x1) if level.kind_at(c, r) in S.STANDABLE_TOP)
        return n / room.width
    for r in range(room.base_row, room.top_row):
        if blocking_ratio(r) >= 0.5 and blocking_ratio(r + 1) < 0.5:
            return r
    return room.base_row


def rift_exit_position(e: WorldEntity) -> tuple[float, float]:
    """Where Levy's center comes out of RiftGate `e` (mirrors `RiftGate::exit_position`)."""
    rules = rift_gate_rules()
    f = {name: value for name, _, value in e.fields}
    radius = min(max(float(f.get("radius", rules.default_radius)), rules.min_radius), rules.max_radius)
    angle = math.radians(float(f.get("exit_angle_deg", 90.0)))
    dx, dy = math.cos(angle), math.sin(angle)
    hx, hy = player_half_extents()
    dist = radius + hx * abs(dx) + hy * abs(dy) + rules.exit_clearance
    cx, cy = e.center
    return cx + dx * dist, cy + dy * dist


def check_rift_gates(level: S.Level, ents: list[WorldEntity]) -> None:
    """RiftGates come in pairs (two per `link_id`), both gates must be in open air, and so must
    the point Levy is fired out at from every gate he can come out of.

    A pair is two-way by default. Marking one gate `exit_only` makes the pair one-way: the other
    gate is the entry (it teleports, but nobody comes out of it, so its exit point is never
    used) and the `exit_only` gate is the arrival ring (it never teleports). Both gates of a
    pair `exit_only` is an error: neither would ever teleport."""
    by_link: dict[int, list[WorldEntity]] = defaultdict(list)
    for e in ents:
        if e.ident == "RiftGate":
            link = {name: value for name, _, value in e.fields}.get("link_id", 0)
            by_link[int(link)].append(e)
    hx, hy = player_half_extents()

    def exit_only(g: WorldEntity) -> bool:
        return bool({name: value for name, _, value in g.fields}.get("exit_only", False))

    def blocked(x0: float, y0: float, x1: float, y1: float) -> bool:
        for c in range(math.floor(x0 / TILE), math.floor((x1 - 1e-3) / TILE) + 1):
            for r in range(math.floor(y0 / TILE), math.floor((y1 - 1e-3) / TILE) + 1):
                if level.kind_at(c, r) in S.BLOCKING:
                    return True
        return False

    for link, gates in sorted(by_link.items()):
        if len(gates) != 2:
            tags = ", ".join(g.tag for g in gates)
            raise CompileError(f"RiftGate link_id {link} has {len(gates)} gate(s) ({tags}); "
                               f"every link_id needs exactly two")
        if all(exit_only(g) for g in gates):
            raise CompileError(
                f"RiftGate link_id {link}: both gates ({gates[0].tag}, {gates[1].tag}) are "
                f"`exit_only`, so neither ever teleports; clear it on the entry"
            )
        one_way = any(exit_only(g) for g in gates)
        for g in gates:
            cx, cy = g.center
            if blocked(cx - 1, cy - 1, cx + 1, cy + 1):
                raise CompileError(f"RiftGate {g.tag} (link {link}) is buried in a solid tile at {g.center}")
            if one_way and not exit_only(g):
                # The entry of a one-way pair: Levy never comes out of it.
                continue
            ex, ey = rift_exit_position(g)
            if blocked(ex - hx, ey - hy, ex + hx, ey + hy):
                raise CompileError(
                    f"RiftGate {g.tag} (link {link}) fires Levy out at ({ex:.0f}, {ey:.0f}), inside "
                    f"solid tiles; turn `exit_angle_deg` toward open air or move the gate"
                )


def entity_box_size(spec: dict, default: float) -> tuple[float, float]:
    """Width and height (px) of a `[[room.entity]]` placed with `at`: `size` is a side, or
    `[width, height]` for a box that isn't square (a lift deck sized to clear its landing)."""
    size = spec.get("size", default)
    if isinstance(size, (list, tuple)):
        if len(size) != 2:
            raise CompileError(f"entity {spec.get('type')}: `size` is a number or [width, height]")
        return float(size[0]), float(size[1])
    return float(size), float(size)


def compile_level(level: S.Level) -> list[WorldEntity]:
    ents: list[WorldEntity] = []
    frame = ldtk_frame()

    def add(ident: str, rect: tuple[float, float, float, float], fields: dict[str, Any], tag: str, where: str = "") -> None:
        ents.append(WorldEntity(ident, *rect, _typed_fields(ident, fields, where or tag), tag))

    by_kind: dict[str, set[tuple[int, int]]] = defaultdict(set)
    for p, t in level.tiles.items():
        by_kind[t.kind].add(p)

    # Terrain ----------------------------------------------------------------------------------
    for kind, icy in ((S.SOLID, False), (S.ICE, True)):
        for i, (c0, r0, c1, r1) in enumerate(merge_rects(by_kind[kind])):
            add("SolidBlock", (c0 * TILE, r0 * TILE, (c1 + 1) * TILE, (r1 + 1) * TILE),
                {"icy": True} if icy else {}, f"{kind}{i}")
    for i, (c0, r0, c1, r1) in enumerate(merge_rects(by_kind[S.BREAKABLE])):
        add("BreakableWall", (c0 * TILE, r0 * TILE, (c1 + 1) * TILE, (r1 + 1) * TILE), {}, f"breakable{i}")
    for i, (c0, c1, r) in enumerate(horizontal_runs(by_kind[S.ONEWAY])):
        top = (r + 1) * TILE
        add("OneWayPlatform", (c0 * TILE, top - 6, (c1 + 1) * TILE, top), {}, f"oneway{i}")
    for i, ch in enumerate(slope_chains(level)):
        (sx, sy), (ex, ey) = ch["start"], ch["end"]
        add("Slope", (min(sx, ex), min(sy, ey), max(sx, ex), max(sy, ey)),
            {"start_x": sx, "start_y": sy, "end_x": ex, "end_y": ey}, f"slope{i}")
    for i, (c0, c1, r) in enumerate(horizontal_runs(by_kind[S.SPIKE])):
        add("SpikeHazard", (c0 * TILE, r * TILE, (c1 + 1) * TILE, r * TILE + 12), {}, f"spike{i}")
    for kind, dir_x in ((S.BOOST_R, 1.0), (S.BOOST_L, -1.0)):
        for i, (c0, c1, r) in enumerate(horizontal_runs(by_kind[kind])):
            add("BoostPad", (c0 * TILE, r * TILE, (c1 + 1) * TILE, r * TILE + 10),
                {"dir_x": dir_x, "target_speed": 500.0}, f"{kind}{i}")
    for i, (c0, c1, r) in enumerate(horizontal_runs(by_kind[S.MAG_RAIL])):
        add("MagRail", (c0 * TILE, r * TILE, (c1 + 1) * TILE, r * TILE + 8), {"dir_x": 1.0}, f"rail{i}")
    for i, (c, r) in enumerate(sorted(by_kind[S.JUMP_PAD])):
        add("JumpPad", (c * TILE, r * TILE, (c + 1) * TILE, r * TILE + 10), {}, f"jumppad{i}")

    # Points -----------------------------------------------------------------------------------
    def point(c: int, r: int, dy: float, size: float) -> tuple[float, float, float, float]:
        cx, cy = c * TILE + TILE / 2, r * TILE + dy
        return cx - size / 2, cy - size / 2, cx + size / 2, cy + size / 2

    spawns = sorted(by_kind[S.SPAWN])
    if len(spawns) != 1:
        raise CompileError(f"the level needs exactly one P (player spawn), found {len(spawns)}")
    c, r = spawns[0]
    add("PlayerSpawn", (c * TILE, r * TILE + 2, c * TILE + TILE, r * TILE + 38), {}, "spawn")

    for i, (c, r) in enumerate(sorted(by_kind[S.CHECKPOINT]), start=1):
        x = c * TILE + TILE / 2
        add("CheckpointBeacon", (x - 10, r * TILE, x + 10, r * TILE + 44), {"checkpoint_id": i}, f"cp{i}")
    for i, (c, r) in enumerate(sorted(by_kind[S.HEAL])):
        add("Collectible", point(c, r, 24, 18), {"kind": "heal"}, f"heal{i}")
    for i, (c, r) in enumerate(sorted(by_kind[S.FULL_HEAL])):
        add("Collectible", point(c, r, 24, 18), {"kind": "heal", "full_reset": True}, f"fullheal{i}")
    for i, (c, r) in enumerate(sorted(by_kind[S.CORE])):
        add("Collectible", point(c, r, 8, 16), {"kind": "core"}, f"core{i}")
    for i, (c, r) in enumerate(sorted(by_kind[S.RELIC])):
        add("Collectible", point(c, r, 11, 22), {"kind": "relic"}, f"relic{i}")
    for kind, facing in ((S.TURRET_L, -1.0), (S.TURRET_R, 1.0)):
        for i, (c, r) in enumerate(sorted(by_kind[kind])):
            add("WallTurret", point(c, r, 8, 20), {"facing": facing}, f"{kind}{i}")
    for i, (c, r) in enumerate(sorted(by_kind[S.ENEMY])):
        arche = level.tiles[(c, r)].props["archetype"]
        add("EnemySpawn", point(c, r, 24, 24), {"archetype": arche}, f"enemy{i}")
    for i, (c, r) in enumerate(sorted(by_kind[S.BOSS])):
        add("BossSpawn", point(c, r, 36, 36), {}, f"boss{i}")

    # Custom legend chars
    custom: dict[tuple[str, str], set[tuple[int, int]]] = defaultdict(set)
    custom_props: dict[tuple[str, str], dict[str, Any]] = {}
    for p, t in level.tiles.items():
        if t.kind == S.CUSTOM:
            custom[(t.char, t.props["shape"])].add(p)
            custom_props[(t.char, t.props["shape"])] = t.props
    for (ch, shape), cells in custom.items():
        props = custom_props[(ch, shape)]
        if shape == "run":
            rects = [(c0, r, c1, r) for c0, c1, r in horizontal_runs(cells)]
        elif shape == "merge":
            rects = merge_rects(cells)
        else:
            rects = [(c, r, c, r) for c, r in sorted(cells)]
        for i, (c0, r0, c1, r1) in enumerate(rects):
            add(props["type"], (c0 * TILE, r0 * TILE, (c1 + 1) * TILE, (r1 + 1) * TILE),
                props["fields"], f"legend_{ord(ch)}_{i}", f"legend {ch!r}")

    # Rooms: encounters and explicit entities --------------------------------------------------
    encounter_id = 0
    boss_center: tuple[float, float] | None = None
    for room in level.rooms:
        where = f"room {room.index + 1} ({room.name})"
        # Each room names its stretch of the level on the HUD.
        add("ZoneLabel", (room.x0 * TILE, max(room.base_row * TILE, frame.world_min_y),
                          room.x1 * TILE, min((room.top_row + 1) * TILE, frame.world_max_y)),
            {"title": room.name.upper()}, f"zone{room.index}", where)
        for j, spec in enumerate(room.entities):
            ident = spec.get("type")
            if not ident:
                raise CompileError(f"{where}: [[room.entity]] #{j + 1} needs `type`")
            if "rect" in spec:
                lc0, lr0, lc1, lr1 = spec["rect"]
                (wc0, wr_top), (wc1, wr_bot) = room.world(lc0, lr0), room.world(lc1, lr1)
                rect = (wc0 * TILE, wr_bot * TILE, (wc1 + 1) * TILE, (wr_top + 1) * TILE)
            elif "at" in spec:
                wc, wr = room.world(*spec["at"])
                # A Rift Gate's box is drawn at its capture disc's size.
                default_size = 16.0
                if ident == "RiftGate":
                    radius = spec.get("fields", {}).get("radius", rift_gate_rules().default_radius)
                    default_size = 2 * float(radius)
                w, h = entity_box_size(spec, default_size)
                cx, cy = wc * TILE + TILE / 2, wr * TILE + TILE / 2
                rect = (cx - w / 2, cy - h / 2, cx + w / 2, cy + h / 2)
            else:
                raise CompileError(f"{where}: [[room.entity]] {ident} needs `rect` or `at`")
            add(ident, rect, dict(spec.get("fields", {})), f"r{room.index}_e{j}", where)

        enc = room.encounter
        wave_cells = {
            p: t for p, t in level.tiles.items() if t.kind == S.WAVE and t.room == room.index
        }
        if not enc:
            if wave_cells:
                raise CompileError(f"{where}: wave digits in the map but no [room.encounter]")
            continue
        encounter_id += 1
        floor_r = floor_row_of(room, level) if "floor_row" not in enc else room.world(0, enc["floor_row"])[1]
        floor_y = (floor_r + 1) * TILE
        x0, x1 = room.x0 * TILE, room.x1 * TILE
        top_y = (room.top_row + 1) * TILE
        fields: dict[str, Any] = {
            "encounter_id": encounter_id,
            "title": enc.get("title", "AMBUSH LOCKDOWN"),
            "preset": enc.get("preset", "designed"),
            "trigger_x": x0 + TILE * float(enc.get("trigger_col", 4)),
            "floor_y": float(floor_y),
            "boss": bool(enc.get("boss", False)),
            "right_gate": bool(enc.get("right_gate", True)),
        }
        if "preset" in enc and enc["preset"] not in encounter_presets():
            raise CompileError(f"{where}: unknown encounter preset {enc['preset']!r}; "
                               f"known: {', '.join(sorted(encounter_presets()))}")
        waves = enc.get("waves")
        if waves:
            wave_texts = []
            for n, wave in enumerate(waves, start=1):
                kinds = [k.strip() for k in wave.split(",") if k.strip()]
                for k in kinds:
                    if k not in ARCHETYPES and k not in {"architect", "vex9", "borealis", "boss"}:
                        raise CompileError(f"{where}: wave {n} has unknown archetype {k!r}; "
                                           f"use {', '.join(ARCHETYPES)}")
                slots = sorted(
                    (p for p, t in wave_cells.items() if t.props["wave"] == n),
                    key=lambda p: (-p[1], p[0]),
                )
                if len(slots) != len(kinds):
                    raise CompileError(f"{where}: wave {n} lists {len(kinds)} enemies but the map "
                                       f"has {len(slots)} '{n}' spawn markers")
                wave_texts.append(";".join(
                    f"{k}@{c * TILE + TILE / 2:.0f},{r * TILE + 24:.0f}" for k, (c, r) in zip(kinds, slots)
                ))
            fields["waves"] = "|".join(wave_texts)
        elif "preset" not in enc:
            raise CompileError(f"{where}: [room.encounter] needs `waves` or a `preset`")
        add("EncounterZone", (x0, floor_y, x1, max(top_y, floor_y + 240)), fields, f"encounter{encounter_id}", where)
        if fields["boss"]:
            boss_center = ((x0 + x1) / 2, floor_y + 160)

    # Blast zone: just past the content, clamped to the LDtk frame ----------------------------
    min_x = max(level.min_col * TILE - 96, frame.origin_x + 8)
    max_x = (level.max_col + 1) * TILE + 96
    min_y = max(level.min_row * TILE - 140, frame.world_min_y + 8)
    max_y = min((level.max_row + 1) * TILE + 420, frame.world_max_y - 8)
    center = boss_center or ((min_x + max_x) / 2, (min_y + max_y) / 2)
    add("BlastZone", (min_x, min_y, max_x, max_y),
        {"arena_center_x": center[0], "arena_center_y": center[1]}, "blastzone")

    check_rift_gates(level, ents)

    # Frame check
    for e in ents:
        if e.ident == "BlastZone":
            continue
        if e.min_y < frame.world_min_y or e.max_y > frame.world_max_y or e.min_x < frame.origin_x:
            raise CompileError(
                f"{e.ident} ({e.tag}) at y {e.min_y:.0f}..{e.max_y:.0f} is outside the LDtk frame "
                f"y {frame.world_min_y:.0f}..{frame.world_max_y:.0f}, x >= {frame.origin_x:.0f}; "
                f"adjust base_row/rise"
            )
    return ents
