"""Unit tests for the level-designer toolkit.

    python3 -m unittest discover -s tools/level_designer/tests -v
"""

from __future__ import annotations

import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from vbl import source as S  # noqa: E402
from vbl.compile import CompileError, compile_level, merge_rects  # noqa: E402
from vbl.lint import lint  # noqa: E402
from vbl.reach import DOUBLE_JUMP, HARD_JUMP, JUMP, WALK, solve  # noqa: E402


def level_from(rooms: list[str], extra: str = "", room_extra: list[str] | None = None) -> S.Level:
    """Builds a Level from bare maps; each map is a full room, rows top-down."""
    parts = ['[level]\nid = "t"\ntitle = "T"\nidea = "test"\n' + extra]
    for i, m in enumerate(rooms):
        body = textwrap.dedent(m).strip("\n")
        tail = (room_extra or [""] * len(rooms))[i]
        # Room keys first, then the map, then `tail`, which may open sub-tables like [room.encounter].
        keys, _, tables = tail.partition("[")
        tables = "[" + tables if tables else ""
        parts.append(f'[[room]]\nname = "r{i}"\nbeat = "develop"\nintensity = 2\ntarget_secs = 10\n'
                     f'{keys}\nmap = """\n{body}\n"""\n{tables}\n')
    with tempfile.NamedTemporaryFile("w", suffix=".toml", delete=False) as f:
        f.write("\n".join(parts))
    return S.load_level(Path(f.name))


def gap_room(gap: int, rise: int = 0, height: int = 14) -> str:
    """Left ledge with P, a bottomless gap, right ledge `rise` tiles higher."""
    rows = []
    right_top = height - 3 - rise  # map row of the right ledge's top
    for r in range(height):
        left = "#" if r >= height - 3 else "."
        if r == height - 4:
            left_part = "P....."
        else:
            left_part = left * 6 if r >= height - 3 else "." * 6
        right_part = ("#" * 8) if r >= right_top else "." * 8
        rows.append(left_part + "." * gap + right_part)
    return "\n".join(rows)


class MergeRects(unittest.TestCase):
    def test_merges_a_block_into_one_rect(self):
        cells = {(c, r) for c in range(5) for r in range(3)}
        self.assertEqual(merge_rects(cells), [(0, 0, 4, 2)])

    def test_l_shape_becomes_two_rects_covering_every_cell(self):
        cells = {(c, 0) for c in range(6)} | {(0, r) for r in range(1, 4)}
        rects = merge_rects(cells)
        covered = {(c, r) for c0, r0, c1, r1 in rects for c in range(c0, c1 + 1) for r in range(r0, r1 + 1)}
        self.assertEqual(covered, cells)
        self.assertLessEqual(len(rects), 2)

    def test_empty(self):
        self.assertEqual(merge_rects(set()), [])


class Reach(unittest.TestCase):
    def required(self, level: S.Level) -> int | None:
        return solve(level).required_class

    def test_flat_walk(self):
        lvl = level_from(["P.........\n##########"])
        self.assertEqual(self.required(lvl), WALK)

    def test_gap_bands(self):
        self.assertEqual(self.required(level_from([gap_room(4)])), JUMP)
        self.assertEqual(self.required(level_from([gap_room(8)])), HARD_JUMP)
        self.assertIsNone(self.required(level_from([gap_room(30)])), "30 tiles is impossible")

    def test_seven_tile_wall_needs_double_jump(self):
        self.assertEqual(self.required(level_from([gap_room(0, rise=7, height=16)])), DOUBLE_JUMP)

    def test_three_tile_step_is_a_plain_jump(self):
        self.assertEqual(self.required(level_from([gap_room(0, rise=3)])), JUMP)

    def test_low_ceiling_blocks_the_jump(self):
        # A 2-tile gap is easy, but a ceiling one tile above the ledges leaves no room to jump.
        open_lvl = level_from(["......\nP.....\n##..##\n##..##"])
        self.assertEqual(self.required(open_lvl), JUMP)
        low = level_from(["######\nP.....\n##..##\n##..##"])
        self.assertIsNone(self.required(low), "a body 3 tiles tall can't fit under a 2-tile ceiling")

    def test_spawn_must_stand_on_something(self):
        # A spawn a few rows up just drops to the floor; one over a void has nowhere to stand.
        dropping = level_from(["P....\n.....\n.....\n#####"])
        self.assertIsNotNone(solve(dropping).start)
        lvl = level_from(["P....\n.....\n.....\n..###"])
        res = solve(lvl)
        self.assertIsNone(res.start)
        codes = {f.code for f in lint(lvl, res)}
        self.assertIn("R1", codes)


class SourceAndCompile(unittest.TestCase):
    def test_ragged_rows_are_rejected(self):
        with self.assertRaises(S.SourceError) as ctx:
            level_from(["P....\n####"])
        self.assertIn("same width", str(ctx.exception))

    def test_allow_needs_notes(self):
        with self.assertRaises(S.SourceError):
            level_from(["P...\n####"], room_extra=['allow = ["V1"]'])

    def test_rooms_stitch_and_rise(self):
        lvl = level_from(["P...\n####", "....\n####"], room_extra=["", "rise = 2"])
        self.assertEqual(lvl.rooms[1].x0, lvl.rooms[0].x1)
        self.assertEqual(lvl.rooms[1].base_row, lvl.rooms[0].base_row + 2)

    def test_waves_must_match_markers(self):
        good = level_from(
            ["P.........1....1...\n###################"],
            room_extra=['[room.encounter]\nwaves = ["light,heavy"]\nboss = true'],
        )
        ents = compile_level(good)
        enc = next(e for e in ents if e.ident == "EncounterZone")
        waves = dict((n, v) for n, _, v in enc.fields)["waves"]
        self.assertTrue(waves.startswith("light@") and ";heavy@" in waves, waves)
        bad = level_from(
            ["P.........1........\n###################"],
            room_extra=['[room.encounter]\nwaves = ["light,heavy"]'],
        )
        with self.assertRaises(CompileError):
            compile_level(bad)

    def test_unknown_entity_field_is_a_compile_error(self):
        lvl = level_from(
            ["P...\n####"],
            room_extra=['[[room.entity]]\ntype = "JumpPad"\nat = [2, 0]\nfields = { launch_vyy = 900.0 }'],
        )
        with self.assertRaises(CompileError) as ctx:
            compile_level(lvl)
        self.assertIn("launch_vy", str(ctx.exception), "the error lists the real field names")

    def test_spawn_and_solids_land_in_world_pixels(self):
        lvl = level_from(["P...\n####"], extra="base_row = -1\nstart_col = 0\n")
        ents = compile_level(lvl)
        solid = next(e for e in ents if e.ident == "SolidBlock")
        self.assertEqual((solid.min_x, solid.min_y, solid.max_x, solid.max_y), (0, -16, 64, 0))
        spawn = next(e for e in ents if e.ident == "PlayerSpawn")
        self.assertEqual(spawn.center, (8.0, 20.0), "spawn center sits 20 px above the floor top")


def rift_entity(at: tuple[int, int], link: int, angle: float, speed: float = 500.0,
                exit_only: bool | None = None) -> str:
    extra = "" if exit_only is None else f", exit_only = {'true' if exit_only else 'false'}"
    return (f'[[room.entity]]\ntype = "RiftGate"\nat = [{at[0]}, {at[1]}]\n'
            f'fields = {{ link_id = {link}, exit_angle_deg = {angle}, exit_speed = {speed}{extra} }}\n')


RIFT_ROOM = "\n".join([
    "...........#",
    "...........#",
    "...........#",
    "P..........#",
    "############",
    "############",
    "############",
])


class RiftGates(unittest.TestCase):
    def test_a_pair_compiles_with_typed_fields_and_disc_sized_boxes(self):
        lvl = level_from([RIFT_ROOM], room_extra=[rift_entity((2, 3), 4, 90.0) + rift_entity((7, 1), 4, 0.0, 300.0)])
        gates = [e for e in compile_level(lvl) if e.ident == "RiftGate"]
        self.assertEqual(len(gates), 2)
        for g in gates:
            self.assertEqual(g.max_x - g.min_x, 48.0, "the box is the 24 px capture disc")
            fields = {n: (t, v) for n, t, v in g.fields}
            self.assertEqual(fields["link_id"], ("Int", 4))
            self.assertEqual(fields["exit_angle_deg"][0], "Float")

    def test_an_unpaired_gate_is_a_compile_error(self):
        lvl = level_from([RIFT_ROOM], room_extra=[rift_entity((2, 3), 4, 90.0)])
        with self.assertRaises(CompileError) as ctx:
            compile_level(lvl)
        self.assertIn("exactly two", str(ctx.exception))

    def test_an_exit_into_a_wall_or_floor_is_a_compile_error(self):
        # Fired right from beside the wall.
        into_wall = level_from([RIFT_ROOM], room_extra=[rift_entity((2, 3), 4, 90.0) + rift_entity((9, 2), 4, 0.0)])
        with self.assertRaises(CompileError) as ctx:
            compile_level(into_wall)
        self.assertIn("inside", str(ctx.exception))
        # Fired straight down into the floor.
        into_floor = level_from([RIFT_ROOM], room_extra=[rift_entity((2, 3), 4, 90.0) + rift_entity((5, 3), 4, -90.0)])
        with self.assertRaises(CompileError):
            compile_level(into_floor)

    def test_an_exit_only_flag_compiles_as_a_bool(self):
        lvl = level_from([RIFT_ROOM], room_extra=[
            rift_entity((2, 3), 4, 90.0) + rift_entity((7, 1), 4, 0.0, 300.0, exit_only=True)])
        flags = sorted(
            dict((n, (t, v)) for n, t, v in g.fields).get("exit_only", ("Bool", False))
            for g in compile_level(lvl) if g.ident == "RiftGate"
        )
        self.assertEqual(flags, [("Bool", False), ("Bool", True)])
        bad = level_from([RIFT_ROOM], room_extra=[
            rift_entity((2, 3), 4, 90.0) + rift_entity((7, 1), 4, 0.0).replace(
                "exit_speed = 500.0", 'exit_speed = 500.0, exit_only = "yes"')])
        with self.assertRaises(CompileError) as ctx:
            compile_level(bad)
        self.assertIn("Bool", str(ctx.exception))

    def test_a_pair_with_both_gates_exit_only_is_a_compile_error(self):
        lvl = level_from([RIFT_ROOM], room_extra=[
            rift_entity((2, 3), 4, 90.0, exit_only=True) + rift_entity((7, 1), 4, 0.0, exit_only=True)])
        with self.assertRaises(CompileError) as ctx:
            compile_level(lvl)
        self.assertIn("neither ever teleports", str(ctx.exception))

    def test_a_one_way_entry_never_fires_levy_out_so_its_exit_is_not_checked(self):
        # The gate beside the wall aims into it. As the entry of a one-way pair nobody comes out
        # of it, so that is fine...
        ok = level_from([RIFT_ROOM], room_extra=[
            rift_entity((9, 2), 4, 0.0) + rift_entity((2, 3), 4, 90.0, exit_only=True)])
        self.assertEqual(len([e for e in compile_level(ok) if e.ident == "RiftGate"]), 2)
        # ...but as the arrival ring it fires Levy into the wall.
        bad = level_from([RIFT_ROOM], room_extra=[
            rift_entity((2, 3), 4, 90.0) + rift_entity((9, 2), 4, 0.0, exit_only=True)])
        with self.assertRaises(CompileError) as ctx:
            compile_level(bad)
        self.assertIn("inside", str(ctx.exception))



def lift_room(with_lift: bool) -> S.Level:
    """A dock at the bottom left and a one-tile landing 20 tiles up on the right: too high to jump,
    so only an `ElevatorShaft` (deck in the dock's row, cols 4-19) can carry the route up."""
    rows = ["." * 30 for _ in range(24)]
    rows[3] = "." * 20 + "#" * 10
    rows[22] = ".P" + "." * 28
    rows[23] = "####" + "." * 26
    lift = ('[[room.entity]]\ntype = "ElevatorShaft"\nrect = [4, 23, 19, 23]\n'
            'fields = { shaft_id = 1, end_y = 336.0, speed = 30.0 }\n') if with_lift else ""
    return level_from(["\n".join(rows)], extra="base_row = 0\nstart_col = 0\n", room_extra=[lift])


class Lifts(unittest.TestCase):
    def landing_reached(self, level: S.Level) -> bool:
        return any(r == 21 and c >= 20 for c, r in solve(level).reachable)

    def test_a_lift_carries_the_route_up_to_a_floating_landing(self):
        self.assertFalse(self.landing_reached(lift_room(False)), "20 tiles is no jump")
        self.assertTrue(self.landing_reached(lift_room(True)), "the ride reaches the landing")

    def test_a_box_placed_with_at_can_be_sized_in_pixels(self):
        lvl = level_from(
            ["P.......\n########"],
            extra="base_row = -1\nstart_col = 0\n",
            room_extra=['[[room.entity]]\ntype = "ElevatorShaft"\nat = [4, 0]\nsize = [272, 16]\n'
                        'fields = { shaft_id = 1, end_y = 200.0 }'],
        )
        deck = next(e for e in compile_level(lvl) if e.ident == "ElevatorShaft")
        self.assertEqual((deck.max_x - deck.min_x, deck.max_y - deck.min_y), (272.0, 16.0))
        self.assertEqual(((deck.min_x + deck.max_x) / 2, (deck.min_y + deck.max_y) / 2), (72.0, 8.0),
                         "centred on the tile")
        bad = level_from(
            ["P...\n####"],
            room_extra=['[[room.entity]]\ntype = "JumpPad"\nat = [2, 0]\nsize = [16, 16, 16]'],
        )
        with self.assertRaises(CompileError):
            compile_level(bad)


if __name__ == "__main__":
    unittest.main()
