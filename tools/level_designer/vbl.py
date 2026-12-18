#!/usr/bin/env python3
"""VELOCITY // BREAKER level designer CLI.

  python3 tools/level_designer/vbl.py build levels/<id>.toml   compile + lint + preview
  python3 tools/level_designer/vbl.py check levels/<id>.toml   lint only (fast)
  python3 tools/level_designer/vbl.py show levels/<id>.toml [--room N]   maps with column/row rulers
  python3 tools/level_designer/vbl.py metrics                  movement metrics from the physics
  python3 tools/level_designer/vbl.py new <id> [--act 1|2]     scaffold a level from a pacing template

Outputs:
  assets/levels/designed/<id>.ldtk        (play it: VB_LEVEL_OVERRIDE=levels/designed/<id>.ldtk cargo run)
  levels/previews/<id>.png                (review image)
  levels/previews/<id>.lint.txt           (full lint report)
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from vbl import source as S  # noqa: E402
from vbl.compile import CompileError, compile_level  # noqa: E402
from vbl.engine import REPO, TILE, metrics, physics_defaults  # noqa: E402
from vbl.ldtk import build_project  # noqa: E402
from vbl.lint import lint  # noqa: E402
from vbl.reach import CLASS_NAMES, solve  # noqa: E402

DESIGNED_DIR = REPO / "assets" / "levels" / "designed"
PREVIEW_DIR = REPO / "levels" / "previews"


def _load(path: str) -> S.Level:
    try:
        return S.load_level(Path(path))
    except S.SourceError as e:
        sys.exit(f"source error: {e}")


def _report(level: S.Level, findings, reach) -> str:
    lines = [f"{level.title} [{level.id}]", f"Idea: {level.idea}", ""]
    total = sum(r.target_secs for r in level.rooms)
    width = (level.max_col - level.min_col + 1) / 40
    req = CLASS_NAMES[reach.required_class] if reach.required_class is not None else "UNREACHABLE"
    lines.append(f"{len(level.rooms)} rooms, {width:.1f} screens wide, ~{total / 60:.1f} min planned, "
                 f"hardest required move: {req}")
    lines.append(f"surfaces: {len(reach.nodes)} standable, {len(reach.reachable)} reachable from P")
    lines.append("")
    for sev in ("error", "warn", "info", "allow"):
        for f in findings:
            if f.severity == sev:
                lines.append(f.fmt(level))
    if not findings:
        lines.append("no findings")
    return "\n".join(lines)


def cmd_check(args) -> int:
    level = _load(args.source)
    try:
        compile_level(level)
    except CompileError as e:
        print(f"compile error: {e}")
        return 2
    reach = solve(level)
    findings = lint(level, reach)
    print(_report(level, findings, reach))
    return 1 if any(f.severity == "error" for f in findings) else 0


def cmd_build(args) -> int:
    from vbl.preview import render

    level = _load(args.source)
    try:
        ents = compile_level(level)
    except CompileError as e:
        print(f"compile error: {e}")
        return 2
    DESIGNED_DIR.mkdir(parents=True, exist_ok=True)
    out = DESIGNED_DIR / f"{level.id}.ldtk"
    out.write_text(json.dumps(build_project(level.id, ents), indent=1), encoding="utf-8")

    reach = solve(level)
    findings = lint(level, reach)
    report = _report(level, findings, reach)
    PREVIEW_DIR.mkdir(parents=True, exist_ok=True)
    (PREVIEW_DIR / f"{level.id}.lint.txt").write_text(report + "\n", encoding="utf-8")
    png = render(level, reach, findings, PREVIEW_DIR / f"{level.id}.png", scale=args.scale)

    counts: dict[str, int] = {}
    for e in ents:
        counts[e.ident] = counts.get(e.ident, 0) + 1
    print(report)
    print("")
    print(f"wrote {out.relative_to(REPO)} ({len(ents)} entities: "
          + ", ".join(f"{k} {v}" for k, v in sorted(counts.items())) + ")")
    print(f"wrote {png.relative_to(REPO)}")
    if level.id == "prologue":
        print("play: cargo run, then pick PROLOGUE: THE UNDERCITY on the title screen")
    else:
        print(f"play: VB_LEVEL_OVERRIDE=levels/designed/{level.id}.ldtk "
              f"VB_LEVEL_OVERRIDE_STAGE={level.stage_slot} cargo run   "
              f"(then pick {'PROLOGUE' if level.stage_slot == 0 else f'STAGE {level.stage_slot}'})")
    return 1 if any(f.severity == "error" for f in findings) else 0


def cmd_metrics(_args) -> int:
    m = metrics()
    p = physics_defaults()
    print("Movement metrics from PhysicsConfig::default() (ballistic; verify in a test room)")
    print(f"  gravity {m.gravity:.0f}, jump {m.jump_v:.0f}, air jump {m.air_jump_v:.0f}, "
          f"run {m.run:.0f}, sprint {m.sprint:.0f} px/s, coyote {m.coyote:.2f} s")
    print(f"  full jump height      {m.jump_height_tiles:5.1f} tiles")
    print(f"  jump + air jump       {m.double_jump_height_tiles:5.1f} tiles")
    print(f"  wall-jump rise        {p['wall_jump_vy'] ** 2 / (2 * m.gravity) / TILE:5.1f} tiles")
    print("  max gap (tiles of air) by rise, at run / sprint:")
    for rise in (-4, -2, 0, 1, 2, 3, 4):
        run = m.single_jump_reach_tiles(rise, m.run)
        spr = m.single_jump_reach_tiles(rise, m.sprint)
        dbl = m.double_jump_reach_tiles(rise, m.run)
        fmt = lambda v: f"{v:5.1f}" if v is not None else "   - "  # noqa: E731
        print(f"    rise {rise:+d}: single {fmt(run)} / {fmt(spr)}   double {fmt(dbl)}")
    print("  design bands: standard gap <= 6, hard 7-8, never 9-11 on the critical path; "
          "single-jump ledges <= 3 (4 is hard)")
    return 0


def cmd_show(args) -> int:
    level = _load(args.source)
    rooms = level.rooms if args.room is None else [level.rooms[args.room - 1]]
    for room in rooms:
        print(f"room {room.index + 1} '{room.name}'  beat={room.beat} intensity={room.intensity} "
              f"{room.width}x{room.height}  world cols {room.x0}..{room.x1 - 1}, rows {room.base_row}..{room.top_row}"
              f"  (y = bottom of each row in world px)")
        tens = "".join(str((c // 10) % 10) if c % 10 == 0 else " " for c in range(room.width))
        ones = "".join(str(c % 10) for c in range(room.width))
        print(f"     {tens}")
        print(f"     {ones}")
        for i, line in enumerate(room.rows):
            print(f"{i:>3}  {line}  y={room.world(0, i)[1] * TILE}")
        print("")
    return 0


ARCS = {1: ["introduce", "develop", "twist", "test"], 2: ["recap", "arena", "setpiece", "boss"]}

TEMPLATES = {
    1: [
        ("Opening", "opening", 1, 30), ("Introduce I", "introduce", 2, 30), ("Introduce II", "introduce", 2, 30),
        ("Develop A", "develop", 3, 40), ("Develop A2", "develop", 3, 35), ("Runway", "speed", 3, 25),
        ("Vista", "rest", 1, 20), ("Develop B", "develop", 3, 40), ("Arena", "arena", 3, 45),
        ("Twist", "twist", 3, 40), ("Twist II", "twist", 4, 40), ("Test", "test", 4, 45),
        ("Final Test", "test", 5, 45), ("Calm", "calm", 1, 20), ("Miniboss", "miniboss", 4, 75),
    ],
    2: [
        ("Recap", "recap", 2, 40), ("Arena I", "arena", 3, 60), ("Connective", "develop", 2, 50),
        ("Arena II", "arena", 4, 75), ("Set Piece", "setpiece", 4, 70), ("Breather", "rest", 1, 25),
        ("Arena III", "arena", 5, 75), ("Calm", "calm", 1, 25), ("Boss", "boss", 5, 90),
    ],
}


def cmd_new(args) -> int:
    path = REPO / "levels" / f"{args.id}.toml"
    if path.exists():
        sys.exit(f"{path} already exists")
    rooms = TEMPLATES[args.act]
    blank = "\n".join(["." * 40] * 19 + ["#" * 40] * 3)
    parts = [
        "[level]",
        f'id = "{args.id}"',
        f'title = "{args.id.replace("_", " ").upper()}"',
        'idea = "ONE SENTENCE: the single idea this level introduces, develops, twists and tests."',
        'theme = "foundry"',
        "stage_slot = 0",
        "arc = [" + ", ".join(f'"{b}"' for b in ARCS[args.act]) + "]",
        f"target_minutes = {sum(r[3] for r in rooms) / 60:.0f}",
        "",
    ]
    for i, (name, beat, inten, secs) in enumerate(rooms):
        body = blank.replace(".", "P", 1) if i == 0 else blank
        if i == 0:
            lines = body.split("\n")
            lines[18] = "P" + lines[18][1:]
            lines[0] = "." * 40
            body = "\n".join(lines)
        parts += [
            "[[room]]",
            f'name = "{name}"',
            f'beat = "{beat}"',
            f"intensity = {inten}",
            f"target_secs = {secs}",
            'notes = ""',
            f'map = """\n{body}\n"""',
            "",
        ]
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(parts), encoding="utf-8")
    print(f"wrote {path.relative_to(REPO)} ({len(rooms)} rooms from the Act {args.act} template)")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    b = sub.add_parser("build")
    b.add_argument("source")
    b.add_argument("--scale", type=int, default=6)
    c = sub.add_parser("check")
    c.add_argument("source")
    sh = sub.add_parser("show")
    sh.add_argument("source")
    sh.add_argument("--room", type=int, help="1-based room number (default: all)")
    sub.add_parser("metrics")
    n = sub.add_parser("new")
    n.add_argument("id")
    n.add_argument("--act", type=int, choices=(1, 2), default=1)
    args = ap.parse_args()
    cmds = {"build": cmd_build, "check": cmd_check, "show": cmd_show, "metrics": cmd_metrics, "new": cmd_new}
    return cmds[args.cmd](args)


if __name__ == "__main__":
    sys.exit(main())
