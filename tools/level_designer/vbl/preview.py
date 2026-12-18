"""Renders a level to one PNG for review: terrain, entities, encounter zones, the solver's critical
path coloured by move difficulty, lint markers, screen-sized grid, and a pacing strip."""

from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

from . import source as S
from .compile import slope_chains
from .lint import Finding
from .reach import CLASS_NAMES, ReachResult

SCREEN_COLS = 40  # 640 px / 16
BG = (14, 16, 24)
ROOM_BANDS = [(21, 26, 38), (26, 32, 46)]
CLASS_COLORS = [
    (61, 220, 132),  # walk
    (61, 220, 132),  # jump
    (255, 210, 63),  # hard jump
    (77, 171, 247),  # double jump
    (177, 151, 252),  # wall climb
    (255, 107, 214),  # sprint jump
    (255, 77, 77),  # skill jump
]
TILE_COLORS = {
    S.SOLID: (139, 147, 166),
    S.ICE: (155, 231, 255),
    S.BREAKABLE: (224, 130, 61),
}
GLYPHS = {
    S.SPAWN: ("P", (51, 224, 255)),
    S.CHECKPOINT: ("C", (56, 189, 248)),
    S.HEAL: ("+", (74, 222, 128)),
    S.FULL_HEAL: ("+", (187, 247, 208)),
    S.CORE: ("o", (253, 224, 71)),
    S.RELIC: ("K", (217, 70, 239)),
    S.TURRET_L: ("T", (245, 158, 11)),
    S.TURRET_R: ("t", (245, 158, 11)),
    S.BOSS: ("M", (244, 63, 94)),
    S.NOTE: ("!", (255, 255, 255)),
    S.JUMP_PAD: ("J", (250, 204, 21)),
}
ENEMY_COLORS = {"light": (251, 113, 133), "heavy": (239, 68, 68), "assassin": (168, 85, 247), "mage": (56, 189, 248)}


def _font(size: int) -> ImageFont.ImageFont:
    try:
        return ImageFont.load_default(size=size)
    except TypeError:
        return ImageFont.load_default()


def render(level: S.Level, reach: ReachResult, findings: list[Finding], out: Path,
           scale: int = 6, wrap_cols: int = 200) -> Path:
    s = scale
    row_lo, row_hi = level.min_row - 2, level.max_row + 4
    rows = row_hi - row_lo + 1
    strip_h = rows * s
    pacing_h = 46
    header_h = 64
    col0, col1 = level.min_col, level.max_col + 1
    n_strips = max(1, -(-(col1 - col0) // wrap_cols))
    width = wrap_cols * s + 20
    height = header_h + n_strips * (strip_h + pacing_h + 14) + 120
    img = Image.new("RGB", (width, height), BG)
    d = ImageDraw.Draw(img, "RGBA")
    f_small, f_med, f_big = _font(10), _font(12), _font(16)

    # Header
    total = sum(r.target_secs for r in level.rooms)
    d.text((10, 8), f"{level.title}  [{level.id}]", fill=(240, 240, 250), font=f_big)
    d.text((10, 28), f"Idea: {level.idea}", fill=(200, 205, 220), font=f_med)
    req = CLASS_NAMES[reach.required_class] if reach.required_class is not None else "UNREACHABLE"
    n_err = sum(1 for f in findings if f.severity == "error")
    n_warn = sum(1 for f in findings if f.severity == "warn")
    stats = (f"{len(level.rooms)} rooms · {(col1 - col0) / SCREEN_COLS:.1f} screens wide · "
             f"~{total / 60:.1f} min planned · hardest required move: {req} · "
             f"{n_err} errors, {n_warn} warnings")
    d.text((10, 45), stats, fill=(170, 178, 196), font=f_small)

    def strip_origin(c: int) -> tuple[int, int]:
        idx = (c - col0) // wrap_cols
        return idx, header_h + idx * (strip_h + pacing_h + 14)

    def to_px(c: float, r: float) -> tuple[float, float]:
        idx, oy = strip_origin(int(c) if c >= col0 else col0)
        x = 10 + (c - col0 - idx * wrap_cols) * s
        y = oy + (row_hi - r) * s
        return x, y

    # Room bands and labels
    for room in level.rooms:
        for c in range(room.x0, room.x1):
            x, y = to_px(c, row_hi)
            d.rectangle([x, y, x + s, y + strip_h], fill=ROOM_BANDS[room.index % 2])
    # Screen grid
    for c in range(col0, col1, SCREEN_COLS):
        x, y = to_px(c, row_hi)
        d.line([x, y, x, y + strip_h], fill=(60, 66, 84), width=1)
    # Floor reference (y = 0)
    for c in range(col0, col1):
        x, y = to_px(c, 0)
        d.point((x, y), fill=(50, 56, 72))

    # Encounter zones
    for room in level.rooms:
        if room.encounter:
            fill = (190, 18, 60, 40) if not room.encounter.get("boss") else (245, 158, 11, 40)
            # A room can straddle a strip wrap: draw one box per strip it touches.
            seg_start = room.x0
            while seg_start < room.x1:
                strip_end = col0 + ((seg_start - col0) // wrap_cols + 1) * wrap_cols
                seg_end = min(room.x1, strip_end)
                x0, y0 = to_px(seg_start, room.top_row + 1)
                x1, _ = to_px(seg_end - 1, room.top_row + 1)
                _, y1 = to_px(seg_start, room.base_row)
                d.rectangle([x0, y0, x1 + s, y1], fill=fill, outline=(190, 18, 60, 160))
                if seg_start == room.x0:
                    d.text((x0 + 3, y0 + 2), room.encounter.get("title", "ARENA"),
                           fill=(255, 180, 190), font=f_small)
                seg_start = seg_end

    # Tiles
    for (c, r), t in level.tiles.items():
        x, y = to_px(c, r + 1)
        box = [x, y, x + s - 1, y + s - 1]
        k = t.kind
        if k in TILE_COLORS:
            d.rectangle(box, fill=TILE_COLORS[k])
        elif k == S.ONEWAY:
            d.rectangle([x, y, x + s - 1, y + 1], fill=(250, 204, 21))
        elif k == S.SPIKE:
            d.polygon([(x, y + s), (x + s / 2, y + s * 0.3), (x + s, y + s)], fill=(225, 29, 72))
        elif k == S.PIT:
            d.line([x, y + s, x + s, y], fill=(120, 20, 30))
        elif k in (S.BOOST_R, S.BOOST_L):
            dx = 1 if k == S.BOOST_R else -1
            cx = x + s / 2
            d.polygon([(cx - dx * s * 0.4, y + 1), (cx + dx * s * 0.4, y + s / 2), (cx - dx * s * 0.4, y + s - 1)],
                      fill=(236, 72, 153))
        elif k == S.MAG_RAIL:
            d.rectangle([x, y + s - 2, x + s - 1, y + s - 1], fill=(245, 158, 11))
        elif k == S.ENEMY:
            col = ENEMY_COLORS.get(t.props.get("archetype", "light"), (251, 113, 133))
            d.text((x, y - 4), t.char, fill=col, font=f_med)
        elif k == S.WAVE:
            d.text((x, y - 4), t.char, fill=(255, 99, 99), font=f_med)
        elif k in GLYPHS:
            ch, col = GLYPHS[k]
            d.text((x, y - 4), ch, fill=col, font=f_med)
        elif k == S.CUSTOM:
            d.rectangle(box, outline=(148, 163, 184))
            d.text((x + 1, y - 3), t.char, fill=(148, 163, 184), font=f_small)
    for ch in slope_chains(level):
        (sx, sy), (ex, ey) = ch["start"], ch["end"]
        a = to_px(sx / 16, sy / 16)
        b = to_px(ex / 16, ey / 16)
        d.line([a, b], fill=(234, 179, 8), width=2)

    # Critical path
    def node_px(n: tuple[int, int]) -> tuple[float, float]:
        x, y = to_px(n[0] + 0.5, n[1] + 1)
        return x, y

    for e in reach.path:
        if (e.a[0] - col0) // wrap_cols != (e.b[0] - col0) // wrap_cols:
            continue  # crosses a strip wrap
        a, b = node_px(e.a), node_px(e.b)
        col = CLASS_COLORS[e.cls]
        if e.cls == 0 and abs(e.rise) <= 1 and abs(e.b[0] - e.a[0]) <= 1:
            d.line([a, b], fill=col + (150,), width=2)
            continue
        apex_y = min(a[1], b[1]) - (3 + abs(e.b[0] - e.a[0]) * 0.35) * s * (0 if e.cls == 0 else 1)
        mid = ((a[0] + b[0]) / 2, apex_y)
        pts = []
        for i in range(13):
            t = i / 12
            px = (1 - t) ** 2 * a[0] + 2 * (1 - t) * t * mid[0] + t * t * b[0]
            py = (1 - t) ** 2 * a[1] + 2 * (1 - t) * t * mid[1] + t * t * b[1]
            pts.append((px, py))
        d.line(pts, fill=col + (230,), width=2)

    # Lint markers
    marked = [f for f in findings if f.pos and f.severity in ("error", "warn")]
    for i, f in enumerate(marked, start=1):
        x, y = to_px(f.pos[0], f.pos[1] + 1)
        col = (255, 60, 60) if f.severity == "error" else (255, 170, 0)
        d.ellipse([x - 7, y - 7, x + 7, y + 7], fill=col + (220,))
        d.text((x - 4, y - 6), str(i), fill=(0, 0, 0), font=f_small)

    # Pacing strip per wrapped strip
    for room in level.rooms:
        idx, oy = strip_origin(room.x0)
        x0, _ = to_px(room.x0, row_hi)
        x1 = x0 + room.width * s
        base_y = oy + strip_h + pacing_h
        h = max(1, room.intensity) * 7
        hue = [(61, 220, 132), (132, 204, 22), (250, 204, 21), (249, 115, 22), (239, 68, 68)][
            min(4, max(0, room.intensity - 1))]
        d.rectangle([x0 + 1, base_y - h, min(x1, width - 10) - 1, base_y], fill=hue + (200,))
        d.text((x0 + 3, oy + strip_h + 2), f"{room.index + 1} {room.name}"[:max(4, room.width // 2)],
               fill=(220, 224, 235), font=f_small)
        d.text((x0 + 3, oy + strip_h + 13), f"{room.beat} · {room.target_secs:.0f}s", fill=(150, 158, 176),
               font=f_small)

    # Legend and findings list
    y = height - 112
    x = 10
    for i, name in enumerate(CLASS_NAMES):
        d.rectangle([x, y + 3, x + 14, y + 7], fill=CLASS_COLORS[i])
        d.text((x + 18, y), name, fill=(200, 205, 220), font=f_small)
        x += 30 + len(name) * 6
    y += 16
    for i, f in enumerate(marked[:7], start=1):
        d.text((10, y), f"{i}. {f.fmt(level)}"[:220], fill=(255, 200, 120) if f.severity == "warn" else (255, 120, 120),
               font=f_small)
        y += 13
    if len(marked) > 7:
        d.text((10, y), f"... {len(marked) - 7} more in the lint report", fill=(160, 160, 170), font=f_small)

    out.parent.mkdir(parents=True, exist_ok=True)
    img.save(out)
    return out
