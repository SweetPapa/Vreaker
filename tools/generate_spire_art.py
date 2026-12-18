#!/usr/bin/env python3
"""
Builds the complete 18-texture 32-bit pixel-art Stage 3 (*THE ORBITAL SPIRE*)
environment suite (`assets/textures/spire/`) and prepares Vex-9's crisp 128x128
dialogue portrait (`assets/ui/portraits/vex9.png`).

Color Separation Rules (`STAGE3_SPEC.md`):
  - Far/Mid/Near Parallax: Deep storm-indigo, charcoal clouds, muted dark steel silhouettes.
  - Walkable Platforms & Walls: Bright brushed titanium + safety-gold hazard trim.
  - Interactive Hazards & Volt Elements: Bright Electric Violet / white-hot core.
"""

from __future__ import annotations

import argparse
import math
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "assets" / "textures" / "spire"
PORTRAIT_DIR = ROOT / "assets" / "ui" / "portraits"
SHOWCASE_DIR = ROOT / "raw_assets" / "showcases"


def make_rgba(w: int, h: int) -> np.ndarray:
    return np.zeros((h, w, 4), dtype=np.uint8)


def put(arr: np.ndarray, x: int, y: int, rgba: tuple[int, int, int, int]) -> None:
    h, w, _ = arr.shape
    if 0 <= x < w and 0 <= y < h:
        arr[y, x] = rgba


def rect(arr: np.ndarray, x0: int, y0: int, x1: int, y1: int, rgba: tuple[int, int, int, int]) -> None:
    h, w, _ = arr.shape
    x0, x1 = max(0, x0), min(w, x1)
    y0, y1 = max(0, y0), min(h, y1)
    if x1 > x0 and y1 > y0:
        arr[y0:y1, x0:x1] = rgba


def save_png(name: str, arr: np.ndarray) -> Image.Image:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    im = Image.fromarray(arr)
    im.save(OUT_DIR / name)
    print(f"  [SPIRE] {name} ({im.width}x{im.height})")
    return im


def build_bg_far(raw_path: Path) -> Image.Image:
    """640x360 seamless storm-indigo cloud bank & orbital spire distant panorama."""
    raw = Image.open(raw_path).convert("RGB")
    im = raw.resize((640, 360), Image.Resampling.LANCZOS)
    arr = np.array(im, dtype=np.float32)
    seam = 48
    left = arr[:, :seam, :].copy()
    right = arr[:, -seam:, :].copy()
    w = np.linspace(0.0, 1.0, seam, dtype=np.float32)[None, :, None]
    blended = right * (1.0 - w) + left * w
    arr[:, : seam // 2, :] = blended[:, seam // 2 :, :]
    arr[:, -seam // 2 :, :] = blended[:, : seam // 2, :]
    # Keep dark muted storm-indigo values so titanium/gold decks & violet hazards pop cleanly!
    arr[:, :, 0] = arr[:, :, 0] * 0.72 + 4.0
    arr[:, :, 1] = arr[:, :, 1] * 0.70 + 4.0
    arr[:, :, 2] = arr[:, :, 2] * 0.84 + 10.0
    q = (
        Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8))
        .quantize(colors=64, method=Image.Quantize.MEDIANCUT)
        .convert("RGBA")
    )
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    q.save(OUT_DIR / "spire_bg_far.png")
    print("  [SPIRE] spire_bg_far.png (640x360)")
    return q


def build_bg_mid() -> Image.Image:
    """640x360 muted steel orbital transit elevator pylons & distant tilted solar collector arrays."""
    w, h = 640, 360
    arr = make_rgba(w, h)
    # Towering dark-steel spire elevator struts every 160px
    for idx, px in enumerate([28, 188, 348, 508]):
        rect(arr, px, 0, px + 24, h, (16, 19, 32, 228))
        rect(arr, px, 0, px + 3, h, (34, 40, 62, 232))
        rect(arr, px + 21, 0, px + 24, h, (9, 11, 20, 240))
        # Diagonal steel truss cross-bracing & dim aviation/gold marker beacons
        for y in range(0, h, 32):
            rect(arr, px + 3, y, px + 21, y + 3, (26, 31, 48, 232))
            for k in range(18):
                put(arr, px + 3 + k, (y + 3 + k) % h, (28, 34, 54, 210))
                put(arr, px + 20 - k, (y + 3 + k) % h, (28, 34, 54, 210))
            if ((y // 32) + idx) % 2 == 0:
                rect(arr, px + 10, y + 12, px + 14, y + 15, (198, 148, 42, 185))  # Muted gold aircraft beacon
            else:
                rect(arr, px + 10, y + 12, px + 14, y + 15, (132, 76, 206, 175))  # Dim violet spire conduit

        # Distant muted solar wing panels extending off every other tower
        if idx % 2 == 0:
            sy = 148 if idx == 0 else 210
            for dx in range(74):
                wy = sy - dx // 4
                rect(arr, px + 24 + dx, wy, px + 25 + dx, wy + 22, (20, 26, 46, 205))
                if dx % 12 == 0:
                    rect(arr, px + 24 + dx, wy, px + 25 + dx, wy + 22, (42, 50, 78, 215))
                rect(arr, px + 24 + dx, wy, px + 25 + dx, wy + 2, (56, 66, 98, 200))

    # Muted horizontal orbital cable suspension lines
    for gy in [92, 272]:
        rect(arr, 0, gy, w, gy + 6, (18, 22, 36, 220))
        rect(arr, 0, gy, w, gy + 1, (44, 52, 78, 200))
    return save_png("spire_bg_mid.png", arr)


def build_bg_near() -> Image.Image:
    """640x360 dark charcoal storm superstructure diagonal cables & wind-shear silhouettes."""
    w, h = 640, 360
    arr = make_rgba(w, h)
    for sx in [110, 430]:
        for y in range(h):
            cx = int(sx + (y - 180) * 0.22)
            rect(arr, cx, y, cx + 18, y + 1, (11, 13, 24, 212))
            rect(arr, cx, y, cx + 2, y + 1, (34, 40, 62, 195))
            if y % 40 < 4:
                rect(arr, cx + 2, y, cx + 16, y + 1, (22, 26, 42, 218))
            if y % 80 == 20:
                rect(arr, cx + 7, y, cx + 11, y + 3, (176, 132, 42, 185))
    # High-tension orbital cables whipping across upper sky
    for x in range(w):
        sag = int(math.sin((x % 320) / 320.0 * math.pi) * 18.0)
        rect(arr, x, 24 + sag, x + 1, 27 + sag, (13, 16, 28, 210))
        rect(arr, x, 24 + sag, x + 1, 25 + sag, (46, 54, 82, 180))
    return save_png("spire_bg_near.png", arr)


def build_tile_metal(raw_path: Path) -> Image.Image:
    """64x64 bright brushed titanium & gunmetal orbital station armor tile."""
    raw = Image.open(raw_path).convert("RGB")
    im = raw.resize((64, 64), Image.Resampling.LANCZOS)
    q = im.quantize(colors=48, method=Image.Quantize.MEDIANCUT).convert("RGBA")
    arr = np.array(q)
    # Lift luminance slightly so walkable titanium decks pop sharply off dark storm-indigo clouds!
    arr[:, :, :3] = np.clip(arr[:, :, :3].astype(int) + 14, 0, 255).astype(np.uint8)
    arr[0, :, :3] = np.clip(arr[0, :, :3].astype(int) + 28, 0, 255).astype(np.uint8)
    arr[-1, :, :3] = (arr[-1, :, :3] * 0.55).astype(np.uint8)
    arr[:, 0, :3] = (arr[:, 0, :3] * 0.78).astype(np.uint8)
    arr[:, -1, :3] = (arr[:, -1, :3] * 0.55).astype(np.uint8)
    return save_png("spire_tile_metal.png", arr)


def build_tile_trim_top() -> Image.Image:
    """64x12 crisp brushed-titanium lip + safety-gold industrial hazard chevron deck trim!"""
    w, h = 64, 12
    arr = make_rgba(w, h)
    rect(arr, 0, 0, w, 2, (242, 248, 255, 255))    # Razor-bright titanium top highlight!
    rect(arr, 0, 2, w, 4, (248, 198, 48, 255))     # Safety-gold aerospace caution rail!
    rect(arr, 0, 4, w, 9, (52, 58, 72, 255))       # Brushed titanium fascia
    rect(arr, 0, 9, w, 12, (22, 26, 36, 255))      # Deep drop shadow
    for x in range(0, w, 16):
        # Safety-gold & gunmetal orbital hazard stripes
        for dy in range(4):
            for dx in range(6):
                put(arr, (x + dx + dy) % w, 5 + dy, (232, 174, 34, 255))
        put(arr, x + 2, 1, (255, 255, 255, 255))
    return save_png("spire_tile_trim_top.png", arr)


def build_tile_wall() -> Image.Image:
    """32x64 bright brushed titanium wall bulkhead with safety-gold grip ribs & violet conduit."""
    w, h = 32, 64
    arr = make_rgba(w, h)
    rect(arr, 0, 0, w, h, (72, 82, 98, 255))
    rect(arr, 0, 0, 3, h, (238, 192, 46, 255))     # Safety-gold wall-jump edge markers!
    rect(arr, w - 3, 0, w, h, (238, 192, 46, 255))
    rect(arr, 12, 0, 20, h, (30, 34, 48, 255))
    rect(arr, 14, 0, 18, h, (164, 78, 255, 255))   # Electric-violet power bus
    rect(arr, 15, 0, 17, h, (236, 206, 255, 255))
    for y in range(0, h, 16):
        rect(arr, 3, y, w - 3, y + 3, (124, 136, 156, 255))
        rect(arr, 3, y + 3, w - 3, y + 4, (24, 28, 40, 255))
        rect(arr, 5, y + 7, 9, y + 10, (245, 200, 62, 255))
        rect(arr, 23, y + 7, 27, y + 10, (245, 200, 62, 255))
    return save_png("spire_tile_wall.png", arr)


def build_platform_oneway() -> Image.Image:
    """64x12 high-contrast titanium + safety-gold drop-through sky catwalk."""
    w, h = 64, 12
    arr = make_rgba(w, h)
    rect(arr, 0, 0, w, 2, (244, 248, 255, 255))
    rect(arr, 0, 2, w, 4, (245, 192, 44, 255))
    rect(arr, 0, 4, w, 6, (68, 76, 94, 255))
    rect(arr, 0, 10, w, 12, (34, 38, 52, 255))
    for x in range(0, w, 16):
        rect(arr, x, 5, x + 2, 11, (142, 152, 172, 255))
        for k in range(6):
            put(arr, (x + 2 + k) % w, 5 + k, (110, 120, 140, 240))
            put(arr, (x + 14 - k) % w, 5 + k, (110, 120, 140, 240))
    return save_png("spire_platform_oneway.png", arr)


def build_platform_moving() -> Image.Image:
    """64x16 sleek aerospace orbital transit lift platform with gold edge rails & violet thrusters."""
    w, h = 64, 16
    arr = make_rgba(w, h)
    rect(arr, 2, 0, w - 2, 3, (246, 250, 255, 255))
    rect(arr, 0, 3, w, 5, (244, 190, 42, 255))
    rect(arr, 0, 5, w, 11, (72, 82, 102, 255))
    rect(arr, 2, 6, w - 2, 9, (124, 136, 158, 255))
    rect(arr, 4, 11, w - 4, 13, (28, 32, 46, 255))
    for tx in [8, 20, 36, 48]:
        rect(arr, tx, 11, tx + 8, 15, (176, 82, 255, 255))
        rect(arr, tx + 2, 12, tx + 6, 14, (245, 224, 255, 255))
        rect(arr, tx + 2, 6, tx + 6, 8, (248, 202, 58, 255))
    return save_png("spire_platform_moving.png", arr)


def build_mag_rail() -> Image.Image:
    """64x12 hyper-velocity electrified violet MagRail floor strip with white-hot `>>>` chevrons."""
    w, h = 64, 12
    arr = make_rgba(w, h)
    rect(arr, 0, 2, w, h, (32, 22, 54, 255))
    rect(arr, 0, 0, w, 2, (206, 122, 255, 255))
    rect(arr, 0, 10, w, 12, (238, 184, 42, 255))
    for cx in range(4, w - 6, 12):
        for dy in range(4):
            put(arr, cx + dy, 3 + dy, (252, 240, 255, 255))
            put(arr, cx + dy + 1, 3 + dy, (186, 84, 255, 255))
            put(arr, cx + dy, 9 - dy, (252, 240, 255, 255))
            put(arr, cx + dy + 1, 9 - dy, (186, 84, 255, 255))
    return save_png("spire_mag_rail.png", arr)


def build_breakable_wall() -> Image.Image:
    """32x64 fractured titanium & violet-capacitor maintenance bulkhead."""
    w, h = 32, 64
    arr = make_rgba(w, h)
    for y in range(h):
        for x in range(w):
            panel = ((x // 8 + y // 8) % 2) * 14
            if x in (0, w - 1) or y in (0, h - 1):
                put(arr, x, y, (34, 38, 52, 255))
            else:
                put(arr, x, y, (98 + panel, 106 + panel, 124 + panel, 255))
    rect(arr, 1, 1, w - 1, 4, (238, 184, 42, 255))
    rect(arr, 1, h - 4, w - 1, h - 1, (238, 184, 42, 255))
    cracks = [
        (5, 8, 18, 22), (18, 22, 10, 38), (10, 38, 25, 52), (25, 52, 14, 60),
        (18, 22, 27, 16), (10, 38, 3, 44),
    ]
    for x0, y0, x1, y1 in cracks:
        steps = max(abs(x1 - x0), abs(y1 - y0))
        for s in range(steps + 1):
            t = s / max(1, steps)
            cx = int(round(x0 + (x1 - x0) * t))
            cy = int(round(y0 + (y1 - y0) * t))
            rect(arr, cx - 1, cy - 1, cx + 2, cy + 2, (182, 86, 255, 255))
            put(arr, cx, cy, (250, 236, 255, 255))
    return save_png("spire_breakable_wall.png", arr)


def build_boost_pad() -> Image.Image:
    """64x12 gold & electric-violet orbital launch booster strip."""
    w, h = 64, 12
    arr = make_rgba(w, h)
    rect(arr, 0, 2, w, h, (36, 30, 58, 255))
    rect(arr, 0, 0, w, 2, (248, 198, 50, 255))
    for cx in range(6, w - 6, 14):
        for dy in range(4):
            put(arr, cx + dy, 3 + dy, (252, 240, 255, 255))
            put(arr, cx + dy + 1, 3 + dy, (192, 92, 255, 255))
            put(arr, cx + dy, 9 - dy, (252, 240, 255, 255))
            put(arr, cx + dy + 1, 9 - dy, (192, 92, 255, 255))
    return save_png("spire_boost_pad.png", arr)


def build_jump_pad() -> Image.Image:
    """48x14 pneumatic titanium & safety-gold orbital spring launcher with violet core."""
    w, h = 48, 14
    arr = make_rgba(w, h)
    rect(arr, 4, 10, w - 4, 14, (44, 48, 62, 255))
    rect(arr, 10, 5, 16, 10, (196, 156, 52, 255))
    rect(arr, 32, 5, 38, 10, (196, 156, 52, 255))
    rect(arr, 2, 0, w - 2, 5, (242, 190, 44, 255))
    rect(arr, 4, 0, w - 4, 2, (255, 252, 236, 255))
    rect(arr, 18, 2, 30, 5, (194, 96, 255, 255))
    return save_png("spire_jump_pad.png", arr)


def build_spikes() -> Image.Image:
    """32x16 crackling high-voltage electric-violet arc-pylon teeth."""
    w, h = 32, 16
    arr = make_rgba(w, h)
    rect(arr, 0, 13, w, 16, (52, 46, 68, 255))
    rect(arr, 0, 12, w, 13, (238, 184, 42, 255))
    for sx in [0, 8, 16, 24]:
        for y in range(12):
            half = max(0, int((y / 11.0) * 3.6))
            cx = sx + 4
            for x in range(cx - half, cx + half + 1):
                if y < 4:
                    col = (252, 242, 255, 255)
                elif x <= cx:
                    col = (196, 98, 255, 255)
                else:
                    col = (128, 48, 212, 255)
                put(arr, x, y, col)
    return save_png("spire_spikes.png", arr)


def build_turret() -> Image.Image:
    """24x24 brushed white-titanium & electric-violet Directorate spire security turret."""
    w, h = 24, 24
    arr = make_rgba(w, h)
    rect(arr, 2, 4, 18, 20, (74, 82, 100, 255))
    rect(arr, 4, 6, 16, 18, (212, 220, 234, 255))
    rect(arr, 14, 9, 24, 15, (56, 62, 78, 255))
    rect(arr, 21, 10, 24, 14, (196, 92, 255, 255))
    rect(arr, 7, 9, 13, 15, (28, 24, 44, 255))
    rect(arr, 9, 11, 11, 13, (224, 136, 255, 255))
    return save_png("spire_turret.png", arr)


def build_checkpoint() -> Image.Image:
    """20x44 aerospace titanium & gold orbital beacon mast."""
    w, h = 20, 44
    arr = make_rgba(w, h)
    rect(arr, 2, 38, 18, 44, (64, 72, 88, 255))
    rect(arr, 5, 14, 15, 38, (118, 128, 148, 255))
    rect(arr, 8, 16, 12, 36, (186, 96, 255, 255))
    rect(arr, 3, 10, 17, 15, (242, 190, 46, 255))
    return save_png("spire_checkpoint.png", arr)


def build_storm_horizon() -> Image.Image:
    """128x28 churning dark storm-indigo & charcoal thunderhead cloud bank below the spire."""
    w, h = 128, 28
    arr = make_rgba(w, h)
    for x in range(w):
        crest = int(6 + 4.2 * math.sin(x / w * math.tau * 2.0) + 2.2 * math.cos(x / w * math.tau * 5.0))
        for y in range(crest, h):
            d = y - crest
            if d < 2:
                put(arr, x, y, (84, 74, 124, 195))
            elif d < 7:
                put(arr, x, y, (44, 42, 74, 215))
            elif d < 15:
                put(arr, x, y, (24, 24, 46, 230))
            else:
                put(arr, x, y, (14, 15, 30, 245))
    return save_png("spire_storm_horizon.png", arr)


def build_storm_lightning_strip() -> Image.Image:
    """24x128 faint distant violet-white storm rain/sheet-lightning column."""
    w, h = 24, 128
    arr = make_rgba(w, h)
    for y in range(h):
        zig = int(math.sin(y * 0.14) * 3.0 + math.cos(y * 0.37) * 1.5)
        cx = 12 + zig
        rect(arr, cx - 2, y, cx + 3, y + 1, (124, 84, 186, 85))
        put(arr, cx, y, (218, 196, 255, 130))
    return save_png("spire_storm_column.png", arr)


def build_lamp_fixture() -> Image.Image:
    """28x14 brushed titanium & gold orbital floodlight housing."""
    w, h = 28, 14
    arr = make_rgba(w, h)
    rect(arr, 11, 0, 17, 4, (74, 82, 98, 255))
    rect(arr, 4, 4, 24, 9, (122, 132, 150, 255))
    rect(arr, 2, 9, 26, 12, (242, 190, 46, 255))
    rect(arr, 6, 12, 22, 14, (246, 234, 255, 255))
    return save_png("spire_lamp_fixture.png", arr)


def prep_vex9_portrait(raw_path: Path) -> None:
    PORTRAIT_DIR.mkdir(parents=True, exist_ok=True)
    im = Image.open(raw_path).convert("RGBA")
    im = im.resize((128, 128), Image.Resampling.LANCZOS)
    im.save(PORTRAIT_DIR / "vex9.png")
    print("  [UI]    assets/ui/portraits/vex9.png (128x128)")


def build_preview(
    bg_far: Image.Image,
    bg_mid: Image.Image,
    tile: Image.Image,
    trim: Image.Image,
    mag_rail: Image.Image,
    break_w: Image.Image,
    horizon: Image.Image,
) -> None:
    SHOWCASE_DIR.mkdir(parents=True, exist_ok=True)
    canvas = Image.new("RGBA", (640, 360), (12, 14, 28, 255))
    canvas.alpha_composite(bg_far)
    canvas.alpha_composite(bg_mid)
    for x in range(32, 460, 64):
        canvas.alpha_composite(tile, (x, 256))
        canvas.alpha_composite(trim, (x, 254))
    canvas.alpha_composite(mag_rail, (120, 244))
    canvas.alpha_composite(mag_rail, (184, 244))
    canvas.alpha_composite(break_w, (376, 192))
    for x in range(0, 640, 128):
        canvas.alpha_composite(horizon, (x, 332))
    out = canvas.resize((1280, 720), Image.Resampling.NEAREST)
    out.save(SHOWCASE_DIR / "stage3_spire_preview.png")
    print(f"  [QA]    {SHOWCASE_DIR / 'stage3_spire_preview.png'}")


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--far-raw", required=True, type=Path)
    p.add_argument("--tile-raw", required=True, type=Path)
    p.add_argument("--portrait-raw", required=True, type=Path)
    args = p.parse_args()

    bg_far = build_bg_far(args.far_raw)
    bg_mid = build_bg_mid()
    build_bg_near()
    tile = build_tile_metal(args.tile_raw)
    trim = build_tile_trim_top()
    build_tile_wall()
    build_platform_oneway()
    build_platform_moving()
    mag_rail = build_mag_rail()
    break_w = build_breakable_wall()
    build_boost_pad()
    build_jump_pad()
    build_spikes()
    build_turret()
    build_checkpoint()
    horizon = build_storm_horizon()
    build_storm_lightning_strip()
    build_lamp_fixture()
    prep_vex9_portrait(args.portrait_raw)
    build_preview(bg_far, bg_mid, tile, trim, mag_rail, break_w, horizon)


if __name__ == "__main__":
    main()
