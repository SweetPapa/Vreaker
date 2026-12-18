#!/usr/bin/env python3
"""
Builds the complete 32-bit pixel-art Stage 4 (*AEGIS PRIME — THE TEMPORAL FRACTURE*)
environment suite (`assets/textures/aegis/`), The Architect's 128x128 dialogue portrait
(`assets/ui/portraits/architect.png`), and the 640x360 True Ending homecoming illustration
(`assets/ui/ending_homecoming.png`).

Two-Eras Visual Contrast Rules (`STAGE4_SPEC.md`):
  - Far/Mid/Near Parallax: Deep obsidian-violet void torn open by a massive swirling
    Crimson-Gold Singularity Portal, towering white-and-gold Directorate monoliths, and
    floating ruined 1700s silhouettes (steeples, arches, autumn trees suspended in zero-G).
  - Active 2085 Platforms: Clean alabaster-white & matte-obsidian slabs with sharp
    Crimson-Gold edge trim.
  - Active 1700s Rift Platforms: Warm weathered oak timber & cobblestone ledges lit by
    glowing amber-cyan temporal runes.
  - Inactive Phase Platforms: Rendered in Bevy at 22% opacity + dashed wireframe outline.
"""

from __future__ import annotations

import argparse
import math
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "assets" / "textures" / "aegis"
PORTRAIT_DIR = ROOT / "assets" / "ui" / "portraits"
UI_DIR = ROOT / "assets" / "ui"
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
    print(f"  [AEGIS] {name} ({im.width}x{im.height})")
    return im


def build_bg_far(raw_path: Path) -> Image.Image:
    """640x360 seamless obsidian-violet temporal fracture backdrop with Crimson-Gold portal."""
    raw = Image.open(raw_path).convert("RGB")
    im = raw.resize((640, 360), Image.Resampling.LANCZOS)
    arr = np.array(im, dtype=np.float32)
    seam = 44
    left = arr[:, :seam, :].copy()
    right = arr[:, -seam:, :].copy()
    w = np.linspace(0.0, 1.0, seam, dtype=np.float32)[None, :, None]
    blended = right * (1.0 - w) + left * w
    arr[:, : seam // 2, :] = blended[:, seam // 2 :, :]
    arr[:, -seam // 2 :, :] = blended[:, : seam // 2, :]
    # Keep obsidian-violet sky deep so alabaster 2085 & warm oak 1700s decks pop immediately!
    arr[:, :, 0] = arr[:, :, 0] * 0.84 + 3.0
    arr[:, :, 1] = arr[:, :, 1] * 0.78 + 2.0
    arr[:, :, 2] = arr[:, :, 2] * 0.86 + 6.0
    q = (
        Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8))
        .quantize(colors=64, method=Image.Quantize.MEDIANCUT)
        .convert("RGBA")
    )
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    q.save(OUT_DIR / "aegis_bg_far.png")
    print("  [AEGIS] aegis_bg_far.png (640x360)")
    return q


def build_bg_mid() -> Image.Image:
    """640x360 towering ivory-obsidian Directorate monoliths interleaved with floating 1700s ruins."""
    w, h = 640, 360
    arr = make_rgba(w, h)
    # 2085 Directorate monoliths (muted deep ivory/slate silhouettes with thin gold accents)
    for idx, px in enumerate([22, 196, 392, 554]):
        pw = 30 if idx % 2 == 0 else 24
        rect(arr, px, 0, px + pw, h, (26, 22, 38, 228))
        rect(arr, px, 0, px + 3, h, (68, 60, 82, 224))
        rect(arr, px + pw - 3, 0, px + pw, h, (14, 10, 22, 236))
        # Crimson-gold vertical spine slits
        rect(arr, px + pw // 2 - 1, 20, px + pw // 2 + 1, h - 20, (142, 46, 56, 170))
        for y in range(24, h - 20, 44):
            rect(arr, px + 4, y, px + pw - 4, y + 2, (48, 42, 62, 220))
            if ((y // 44) + idx) % 2 == 0:
                rect(arr, px + pw // 2 - 2, y + 14, px + pw // 2 + 2, y + 18, (206, 152, 54, 190))

    # Floating zero-G 1700s colonial ruin fragments (broken brick arch & tilted timber rafters)
    # Fragment 1: Floating stone archway around x=104..168, y=132..216
    rect(arr, 106, 156, 118, 214, (44, 34, 42, 210))
    rect(arr, 154, 156, 166, 214, (44, 34, 42, 210))
    rect(arr, 106, 146, 166, 158, (54, 42, 48, 215))
    rect(arr, 112, 142, 160, 148, (64, 48, 52, 205))
    # Tiny glowing 1700s lantern ember hanging under arch
    rect(arr, 134, 158, 138, 168, (32, 26, 30, 210))
    rect(arr, 133, 168, 139, 175, (238, 174, 72, 210))
    rect(arr, 135, 170, 137, 173, (255, 242, 198, 230))

    # Fragment 2: Floating colonial wagon wheel / clockwork ring around x=304, y=224
    cx, cy, r = 304, 224, 24
    for deg in range(0, 360, 3):
        rad = math.radians(deg)
        wx = int(round(cx + math.cos(rad) * r))
        wy = int(round(cy + math.sin(rad) * r))
        rect(arr, wx - 1, wy - 1, wx + 2, wy + 2, (56, 42, 46, 200))
    for spoke in range(6):
        rad = math.radians(spoke * 60 + 18)
        for s in range(0, r):
            wx = int(round(cx + math.cos(rad) * s))
            wy = int(round(cy + math.sin(rad) * s))
            put(arr, wx, wy, (66, 48, 48, 195))
    rect(arr, cx - 3, cy - 3, cx + 4, cy + 4, (198, 142, 54, 195))

    # Fragment 3: Floating crooked 1700s timber beam & autumn leaves cluster around x=470, y=108
    for dx in range(56):
        wy = 114 - dx // 5
        rect(arr, 452 + dx, wy, 453 + dx, wy + 7, (52, 38, 36, 205))
        rect(arr, 452 + dx, wy, 453 + dx, wy + 2, (82, 58, 48, 195))
    for lx, ly in [(462, 102), (478, 96), (496, 108), (512, 94), (488, 126)]:
        rect(arr, lx, ly, lx + 4, ly + 3, (192, 92, 38, 185))
    return save_png("aegis_bg_mid.png", arr)


def build_bg_near() -> Image.Image:
    """640x360 dark fracture ribbons, floating obsidian shards, and faint golden rift threads."""
    w, h = 640, 360
    arr = make_rgba(w, h)
    # Floating obsidian monolith ribs
    for sx in [142, 462]:
        for y in range(h):
            cx = int(sx + math.sin(y * 0.015) * 14.0)
            rect(arr, cx, y, cx + 14, y + 1, (16, 12, 26, 204))
            rect(arr, cx, y, cx + 2, y + 1, (82, 56, 72, 180))
            if y % 52 == 12:
                rect(arr, cx + 5, y, cx + 9, y + 3, (214, 152, 54, 185))
    # Diagonal crimson-gold temporal crack lines
    for y in range(0, h, 2):
        rx = int(312 + math.sin(y * 0.045) * 18.0 + math.cos(y * 0.11) * 6.0)
        put(arr, rx, y, (198, 72, 68, 110))
        put(arr, rx + 1, y, (242, 196, 86, 95))
    return save_png("aegis_bg_near.png", arr)


def build_tile_2085(raw_path: Path) -> Image.Image:
    """64x64 crisp alabaster-white & matte-obsidian Directorate 2085 armor tile with crimson-gold seam."""
    raw = Image.open(raw_path).convert("RGB")
    im = raw.resize((64, 64), Image.Resampling.LANCZOS)
    q = im.quantize(colors=48, method=Image.Quantize.MEDIANCUT).convert("RGBA")
    arr = np.array(q)
    # Crisp bevel framing so every 2085 block pops against the dark obsidian-violet sky
    arr[0, :, :3] = np.clip(arr[0, :, :3].astype(int) + 32, 0, 255).astype(np.uint8)
    arr[-1, :, :3] = (arr[-1, :, :3] * 0.55).astype(np.uint8)
    arr[:, 0, :3] = (arr[:, 0, :3] * 0.82).astype(np.uint8)
    arr[:, -1, :3] = (arr[:, -1, :3] * 0.58).astype(np.uint8)
    return save_png("aegis_tile_2085.png", arr)


def build_tile_1700(raw_path: Path) -> Image.Image:
    """64x64 warm 1700s cobblestone + oak timber tile lit by amber-cyan temporal runes."""
    raw = Image.open(raw_path).convert("RGB")
    rw, rh = raw.size
    # Crop the rich cobblestone + amber-cyan rune band (right half) blended with a top timber rail
    cobble_crop = raw.crop((int(rw * 0.46), 0, int(rw * 0.90), rh)).resize((64, 64), Image.Resampling.LANCZOS)
    oak_crop = raw.crop((0, 0, int(rw * 0.44), rh)).resize((64, 64), Image.Resampling.LANCZOS)
    q = cobble_crop.quantize(colors=48, method=Image.Quantize.MEDIANCUT).convert("RGBA")
    oak_q = oak_crop.quantize(colors=40, method=Image.Quantize.MEDIANCUT).convert("RGBA")
    arr = np.array(q)
    oak_arr = np.array(oak_q)
    # Top 16px weathered oak beam capping the 1700s cobblestone stonework!
    arr[:14, :, :] = oak_arr[:14, :, :]
    rect(arr, 0, 14, 64, 16, (54, 212, 224, 255))  # Cyan temporal rune seam
    arr[0, :, :3] = np.clip(arr[0, :, :3].astype(int) + 24, 0, 255).astype(np.uint8)
    arr[-1, :, :3] = (arr[-1, :, :3] * 0.58).astype(np.uint8)
    save_png("aegis_tile_1700_oak.png", oak_arr)
    return save_png("aegis_tile_1700.png", arr)


def build_trim_2085() -> Image.Image:
    """64x12 alabaster-white lip + blazing crimson-gold Directorate 2085 deck trim."""
    w, h = 64, 12
    arr = make_rgba(w, h)
    rect(arr, 0, 0, w, 2, (255, 250, 240, 255))    # Bright alabaster edge
    rect(arr, 0, 2, w, 4, (242, 186, 62, 255))     # Imperial gold trim
    rect(arr, 0, 4, w, 7, (196, 46, 58, 255))      # Crimson-gold band
    rect(arr, 0, 7, w, 10, (32, 28, 42, 255))      # Matte obsidian shadow
    rect(arr, 0, 10, w, 12, (16, 14, 24, 255))
    for x in range(4, w, 16):
        rect(arr, x, 4, x + 8, 7, (248, 206, 92, 255))
        put(arr, x + 3, 1, (255, 255, 255, 255))
    return save_png("aegis_trim_2085.png", arr)


def build_trim_1700() -> Image.Image:
    """64x12 weathered 1700s oak plank edge inlaid with glowing amber-cyan temporal runes."""
    w, h = 64, 12
    arr = make_rgba(w, h)
    rect(arr, 0, 0, w, 2, (226, 174, 108, 255))    # Warm sunlit oak highlight
    rect(arr, 0, 2, w, 7, (132, 86, 50, 255))      # Weathered oak timber
    rect(arr, 0, 7, w, 10, (76, 48, 30, 255))      # Underside grain shadow
    rect(arr, 0, 10, w, 12, (36, 22, 16, 255))
    for x in range(6, w, 16):
        # Alternating amber & cyan temporal rune glyphs
        col = (74, 232, 242, 255) if (x // 16) % 2 == 0 else (255, 198, 76, 255)
        rect(arr, x, 4, x + 6, 6, col)
        put(arr, x + 2, 3, col)
        put(arr, x + 3, 6, col)
    return save_png("aegis_trim_1700.png", arr)


def build_wall_both() -> Image.Image:
    """32x64 fractured alabaster-obsidian pillar split by a crimson-gold temporal energy seam."""
    w, h = 32, 64
    arr = make_rgba(w, h)
    rect(arr, 0, 0, w, h, (218, 214, 208, 255))
    rect(arr, 0, 0, 3, h, (242, 186, 62, 255))     # Crisp gold wall-jump grip edge
    rect(arr, w - 3, 0, w, h, (242, 186, 62, 255))
    rect(arr, 10, 0, 22, h, (26, 22, 36, 255))
    rect(arr, 14, 0, 18, h, (212, 54, 66, 255))
    rect(arr, 15, 0, 17, h, (255, 224, 128, 255))
    for y in range(0, h, 16):
        rect(arr, 3, y, w - 3, y + 2, (248, 244, 236, 255))
        rect(arr, 3, y + 2, w - 3, y + 4, (58, 50, 68, 255))
    return save_png("aegis_tile_wall.png", arr)


def build_platform_oneway_2085() -> Image.Image:
    """64x12 ivory & crimson-gold hard-light Directorate catwalk."""
    w, h = 64, 12
    arr = make_rgba(w, h)
    rect(arr, 0, 0, w, 2, (255, 252, 244, 255))
    rect(arr, 0, 2, w, 4, (244, 188, 64, 255))
    rect(arr, 0, 4, w, 7, (198, 46, 58, 255))
    rect(arr, 0, 7, w, 12, (28, 24, 38, 228))
    for x in range(4, w, 12):
        rect(arr, x, 8, x + 6, 10, (238, 186, 72, 240))
    return save_png("aegis_platform_2085.png", arr)


def build_platform_oneway_1700() -> Image.Image:
    """64x12 1700s colonial oak bridge plank with iron bolts & glowing amber-cyan temporal runes."""
    w, h = 64, 12
    arr = make_rgba(w, h)
    rect(arr, 0, 0, w, 2, (230, 176, 110, 255))
    rect(arr, 0, 2, w, 8, (138, 90, 52, 255))
    rect(arr, 0, 8, w, 12, (68, 42, 24, 255))
    for x in range(0, w, 16):
        rect(arr, x, 2, x + 2, 10, (44, 32, 26, 255))
        rect(arr, x + 6, 4, x + 11, 6, (72, 232, 242, 255))
        rect(arr, x + 12, 4, x + 14, 6, (255, 198, 76, 255))
    return save_png("aegis_platform_1700.png", arr)


def build_platform_moving() -> Image.Image:
    """64x16 levitating ivory & crimson-gold temporal dais."""
    w, h = 64, 16
    arr = make_rgba(w, h)
    rect(arr, 2, 0, w - 2, 3, (252, 248, 240, 255))
    rect(arr, 0, 3, w, 6, (242, 186, 62, 255))
    rect(arr, 2, 6, w - 2, 11, (38, 32, 52, 255))
    rect(arr, 6, 11, w - 6, 13, (206, 54, 66, 255))
    for tx in [10, 28, 46]:
        rect(arr, tx, 12, tx + 8, 16, (255, 198, 78, 255))
        rect(arr, tx + 2, 13, tx + 6, 15, (255, 248, 224, 255))
    return save_png("aegis_platform_moving.png", arr)


def build_breakable_wall() -> Image.Image:
    """32x64 cracked alabaster-and-oak dual-era temporal bulkhead glowing crimson-gold inside."""
    w, h = 32, 64
    arr = make_rgba(w, h)
    for y in range(h):
        for x in range(w):
            if x < 16:
                # 2085 alabaster left half
                v = 204 + ((x // 8 + y // 8) % 2) * 18
                put(arr, x, y, (v, v - 4, v - 10, 255))
            else:
                # 1700s timber right half
                v = 112 + ((y // 6) % 2) * 18
                put(arr, x, y, (v + 24, v - 10, v - 48, 255))
    rect(arr, 0, 0, w, 3, (242, 186, 62, 255))
    rect(arr, 0, h - 3, w, h, (242, 186, 62, 255))
    cracks = [(6, 6, 18, 20), (18, 20, 12, 38), (12, 38, 24, 54), (16, 0, 16, 64)]
    for x0, y0, x1, y1 in cracks:
        steps = max(abs(x1 - x0), abs(y1 - y0))
        for s in range(steps + 1):
            t = s / max(1, steps)
            cx = int(round(x0 + (x1 - x0) * t))
            cy = int(round(y0 + (y1 - y0) * t))
            rect(arr, cx - 1, cy - 1, cx + 2, cy + 2, (224, 62, 68, 255))
            put(arr, cx, cy, (255, 232, 132, 255))
    return save_png("aegis_breakable_wall.png", arr)


def build_chrono_bell() -> Image.Image:
    """28x32 floating golden-cyan Chrono Bell temporal chime switch."""
    w, h = 28, 32
    arr = make_rgba(w, h)
    # Top suspension ring
    rect(arr, 11, 1, 17, 5, (244, 194, 72, 255))
    rect(arr, 13, 2, 15, 4, (24, 18, 36, 255))
    # Flared bronze-gold bell silhouette
    for y in range(5, 25):
        t = (y - 5) / 19.0
        half = int(round(4 + 8 * (t ** 1.25)))
        cx = 14
        rect(arr, cx - half, y, cx + half, y + 1, (218, 158, 52, 255))
        rect(arr, cx - half + 1, y, cx - half + 3, y + 1, (255, 236, 148, 255))
        rect(arr, cx + half - 2, y, cx + half, y + 1, (146, 86, 28, 255))
    # Glowing cyan-gold temporal rune core band
    rect(arr, 8, 14, 20, 18, (64, 234, 244, 255))
    rect(arr, 11, 15, 17, 17, (255, 252, 232, 255))
    # Bell rim + clapper orb
    rect(arr, 3, 24, 25, 27, (248, 202, 82, 255))
    rect(arr, 11, 26, 17, 31, (236, 72, 78, 255))
    rect(arr, 13, 27, 15, 29, (255, 244, 184, 255))
    return save_png("aegis_chrono_bell.png", arr)


def build_spikes() -> Image.Image:
    """32x16 razor crimson-gold Directorate resonance teeth."""
    w, h = 32, 16
    arr = make_rgba(w, h)
    rect(arr, 0, 13, w, 16, (34, 26, 44, 255))
    rect(arr, 0, 12, w, 13, (242, 186, 62, 255))
    for sx in [0, 8, 16, 24]:
        for y in range(12):
            half = max(0, int((y / 11.0) * 3.6))
            cx = sx + 4
            for x in range(cx - half, cx + half + 1):
                if y < 4:
                    col = (255, 242, 186, 255)
                elif x <= cx:
                    col = (232, 62, 70, 255)
                else:
                    col = (146, 26, 44, 255)
                put(arr, x, y, col)
    return save_png("aegis_spikes.png", arr)


def build_turret() -> Image.Image:
    """24x24 alabaster, obsidian & crimson-gold Directorate Prime turret."""
    w, h = 24, 24
    arr = make_rgba(w, h)
    rect(arr, 2, 4, 18, 20, (44, 38, 56, 255))
    rect(arr, 4, 6, 16, 18, (236, 230, 222, 255))
    rect(arr, 14, 9, 24, 15, (38, 32, 48, 255))
    rect(arr, 21, 10, 24, 14, (236, 66, 72, 255))
    rect(arr, 7, 9, 13, 15, (28, 22, 36, 255))
    rect(arr, 9, 11, 11, 13, (252, 198, 72, 255))
    return save_png("aegis_turret.png", arr)


def build_checkpoint() -> Image.Image:
    """20x44 alabaster & colonial-lantern hybrid temporal beacon."""
    w, h = 20, 44
    arr = make_rgba(w, h)
    rect(arr, 2, 38, 18, 44, (44, 38, 56, 255))
    rect(arr, 5, 14, 15, 38, (222, 216, 208, 255))
    rect(arr, 8, 16, 12, 36, (236, 72, 76, 255))
    rect(arr, 3, 10, 17, 15, (246, 194, 68, 255))
    return save_png("aegis_checkpoint.png", arr)


def build_void_horizon() -> Image.Image:
    """128x28 deep obsidian-crimson singularity rift horizon along the chasm floor."""
    w, h = 128, 28
    arr = make_rgba(w, h)
    for x in range(w):
        crest = int(6 + 3.8 * math.sin(x / w * math.tau * 2.0) + 2.0 * math.cos(x / w * math.tau * 5.0))
        for y in range(crest, h):
            d = y - crest
            if d < 2:
                put(arr, x, y, (218, 146, 68, 190))
            elif d < 6:
                put(arr, x, y, (148, 40, 56, 210))
            elif d < 14:
                put(arr, x, y, (46, 20, 54, 232))
            else:
                put(arr, x, y, (18, 10, 28, 248))
    return save_png("aegis_void_horizon.png", arr)


def build_rift_column() -> Image.Image:
    """24x128 faint crimson-gold temporal energy distortion column."""
    w, h = 24, 128
    arr = make_rgba(w, h)
    for y in range(h):
        zig = int(math.sin(y * 0.12) * 3.0)
        cx = 12 + zig
        rect(arr, cx - 2, y, cx + 3, y + 1, (188, 56, 68, 72))
        put(arr, cx, y, (246, 202, 104, 118))
    return save_png("aegis_rift_column.png", arr)


def build_lamp_fixture() -> Image.Image:
    """28x14 warm 1700s wrought-iron lantern + gold Directorate ceiling sconce."""
    w, h = 28, 14
    arr = make_rgba(w, h)
    rect(arr, 11, 0, 17, 4, (54, 48, 64, 255))
    rect(arr, 4, 4, 24, 9, (226, 220, 212, 255))
    rect(arr, 2, 9, 26, 12, (242, 186, 62, 255))
    rect(arr, 6, 12, 22, 14, (255, 226, 142, 255))
    return save_png("aegis_lamp_fixture.png", arr)


def prep_architect_portrait(raw_path: Path) -> None:
    PORTRAIT_DIR.mkdir(parents=True, exist_ok=True)
    im = Image.open(raw_path).convert("RGBA")
    im = im.resize((128, 128), Image.Resampling.LANCZOS)
    im.save(PORTRAIT_DIR / "architect.png")
    print("  [UI]    assets/ui/portraits/architect.png (128x128)")


def prep_ending_homecoming(raw_path: Path) -> None:
    UI_DIR.mkdir(parents=True, exist_ok=True)
    im = Image.open(raw_path).convert("RGBA")
    im = im.resize((640, 360), Image.Resampling.LANCZOS)
    im.save(UI_DIR / "ending_homecoming.png")
    print("  [UI]    assets/ui/ending_homecoming.png (640x360)")


def build_preview(
    bg_far: Image.Image,
    bg_mid: Image.Image,
    tile_2085: Image.Image,
    trim_2085: Image.Image,
    tile_1700: Image.Image,
    trim_1700: Image.Image,
    bell: Image.Image,
    horizon: Image.Image,
) -> None:
    SHOWCASE_DIR.mkdir(parents=True, exist_ok=True)
    canvas = Image.new("RGBA", (640, 360), (14, 10, 24, 255))
    canvas.alpha_composite(bg_far)
    canvas.alpha_composite(bg_mid)
    # Left half: Active 2085 Alabaster + Crimson-Gold platform
    for x in range(24, 280, 64):
        canvas.alpha_composite(tile_2085, (x, 252))
        canvas.alpha_composite(trim_2085, (x, 250))
    # Right half: Active 1700s Oak + Cobblestone + Amber-Cyan Runes platform
    for x in range(340, 596, 64):
        canvas.alpha_composite(tile_1700, (x, 252))
        canvas.alpha_composite(trim_1700, (x, 250))
    # Center Chrono Bell
    canvas.alpha_composite(bell, (296, 186))
    for x in range(0, 640, 128):
        canvas.alpha_composite(horizon, (x, 332))
    out = canvas.resize((1280, 720), Image.Resampling.NEAREST)
    out.save(SHOWCASE_DIR / "stage4_aegis_preview.png")
    print(f"  [QA]    {SHOWCASE_DIR / 'stage4_aegis_preview.png'}")


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--far-raw", required=True, type=Path)
    p.add_argument("--ivory-raw", required=True, type=Path)
    p.add_argument("--era1700-raw", required=True, type=Path)
    p.add_argument("--portrait-raw", required=True, type=Path)
    p.add_argument("--ending-raw", required=True, type=Path)
    args = p.parse_args()

    bg_far = build_bg_far(args.far_raw)
    bg_mid = build_bg_mid()
    build_bg_near()
    tile_2085 = build_tile_2085(args.ivory_raw)
    tile_1700 = build_tile_1700(args.era1700_raw)
    trim_2085 = build_trim_2085()
    trim_1700 = build_trim_1700()
    build_wall_both()
    build_platform_oneway_2085()
    build_platform_oneway_1700()
    build_platform_moving()
    build_breakable_wall()
    bell = build_chrono_bell()
    build_spikes()
    build_turret()
    build_checkpoint()
    horizon = build_void_horizon()
    build_rift_column()
    build_lamp_fixture()
    prep_architect_portrait(args.portrait_raw)
    prep_ending_homecoming(args.ending_raw)
    build_preview(bg_far, bg_mid, tile_2085, trim_2085, tile_1700, trim_1700, bell, horizon)


if __name__ == "__main__":
    main()
