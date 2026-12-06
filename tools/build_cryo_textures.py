#!/usr/bin/env python3
"""
Builds the complete 19-texture 32-bit pixel-art Stage 2 (*OUTDOOR SNOWY ALPINE MOUNTAIN*)
environment & 2085 Snowmobile suite (`assets/textures/cryo/`) and renders visual QA
composite previews (`raw_assets/showcases/stage2_cryo_preview.png`).
"""

from __future__ import annotations

import argparse
import math
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "assets" / "textures" / "cryo"
PORTRAIT_DIR = ROOT / "assets" / "ui" / "portraits"
SHOWCASE_DIR = ROOT / "raw_assets" / "showcases"


def make_rgba(w: int, h: int) -> np.ndarray:
    return np.zeros((h, w, 4), dtype=np.uint8)


def put(arr: np.ndarray, x: int, y: int, rgba: tuple[int, int, int, int]) -> None:
    h, w, _ = arr.shape
    if 0 <= x < w and 0 <= y < h:
        arr[y, x] = rgba


def blend_put(arr: np.ndarray, x: int, y: int, rgba: tuple[int, int, int, int]) -> None:
    h, w, _ = arr.shape
    if 0 <= x < w and 0 <= y < h:
        sr, sg, sb, sa = rgba
        if sa == 0:
            return
        if sa == 255 or arr[y, x, 3] == 0:
            arr[y, x] = rgba
            return
        a = sa / 255.0
        dr, dg, db, da = arr[y, x].astype(np.float32)
        out_a = a + (da / 255.0) * (1.0 - a)
        if out_a <= 1e-5:
            return
        arr[y, x, 0] = int(np.clip((sr * a + dr * (da / 255.0) * (1.0 - a)) / out_a, 0, 255))
        arr[y, x, 1] = int(np.clip((sg * a + dg * (da / 255.0) * (1.0 - a)) / out_a, 0, 255))
        arr[y, x, 2] = int(np.clip((sb * a + db * (da / 255.0) * (1.0 - a)) / out_a, 0, 255))
        arr[y, x, 3] = int(np.clip(out_a * 255.0, 0, 255))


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
    print(f"  [ALPINE] {name} ({im.width}x{im.height})")
    return im


def periodic_ridge(x: np.ndarray, w: int, harmonics: list[tuple[int, float, float]]) -> np.ndarray:
    """100% seamless periodic ridge height curve over width `w`."""
    t = (x / float(w)) * math.tau
    val = np.zeros_like(x, dtype=np.float32)
    for freq, amp, phase in harmonics:
        # Triangle-sharpened harmonic for crisp craggy alpine peaks
        s = np.sin(t * freq + phase)
        sharp = np.sign(s) * (np.abs(s) ** 0.78)
        val += sharp * amp
    return val


def build_bg_far() -> Image.Image:
    """640x360 seamless outdoor winter-twilight sky, subtle aurora ribbons, and towering snow-capped alpine peaks."""
    w, h = 640, 360
    arr = make_rgba(w, h)

    # 1. Crisp winter-twilight alpine sky gradient (deep indigo zenith -> cool twilight blue -> frosty horizon)
    yy = np.linspace(0.0, 1.0, h, dtype=np.float32)
    for y in range(h):
        t = float(yy[y])
        if t < 0.55:
            u = t / 0.55
            r = int(11 + u * 16)
            g = int(20 + u * 31)
            b = int(46 + u * 52)
        else:
            u = (t - 0.55) / 0.45
            r = int(27 + u * 26)
            g = int(51 + u * 38)
            b = int(98 + u * 44)
        arr[y, :, :] = (r, g, b, 255)

    # 2. Subtle crisp twilight stars in upper winter sky
    rng = np.random.default_rng(208502)
    for _ in range(72):
        sx = int(rng.integers(0, w))
        sy = int(rng.integers(8, 138))
        bright = int(rng.integers(145, 235))
        put(arr, sx, sy, (bright, min(255, bright + 12), 255, 255))
        if bright > 215:
            blend_put(arr, (sx + 1) % w, sy, (160, 200, 255, 110))
            blend_put(arr, (sx - 1) % w, sy, (160, 200, 255, 110))

    # 3. Subtle low-opacity aurora borealis ribbons sweeping seamlessly across the winter twilight sky
    xs = np.arange(w, dtype=np.float32)
    t_x = (xs / float(w)) * math.tau
    ribbons = [
        # (base_y, amp1, amp2, phase, thick, rgb, peak_alpha)
        (68.0, 22.0, 10.0, 0.3, 36.0, (56, 214, 178), 64),
        (94.0, 18.0, 9.0, 1.9, 30.0, (98, 152, 245), 54),
        (56.0, 15.0, 7.0, 3.6, 24.0, (148, 96, 228), 44),
    ]
    for base_y, a1, a2, ph, thick, (cr, cg, cb), peak_a in ribbons:
        center_y = base_y + np.sin(t_x + ph) * a1 + np.sin(t_x * 2.0 + ph * 1.7) * a2
        curtain_mod = 0.55 + 0.45 * np.sin(t_x * 3.0 + ph * 2.2)
        for x in range(w):
            cy = float(center_y[x])
            mod = float(curtain_mod[x])
            y0 = max(0, int(cy - thick))
            y1 = min(215, int(cy + thick * 0.45))
            # Faint vertical aurora shimmer streaks
            streak = 0.78 + 0.22 * math.sin(x * 0.27 + ph * 3.0)
            for y in range(y0, y1):
                # Sharp glowing bottom edge fading softly upward like real northern lights!
                if y > cy:
                    d = (y - cy) / (thick * 0.45)
                else:
                    d = (cy - y) / thick
                falloff = max(0.0, 1.0 - d) ** 1.85
                alpha = int(peak_a * falloff * mod * streak)
                if alpha > 2:
                    blend_put(arr, x, y, (cr, cg, cb, alpha))

    # 4. Far Towering Snow-Capped Alpine Peaks (moonlit right-lit faces, shaded indigo-blue left faces)
    far_ridge = (
        186.0
        + periodic_ridge(xs, w, [(2, -46.0, 0.4), (3, -24.0, 1.8), (5, -13.0, 0.9), (9, -5.0, 2.3)])
    )
    far_slope = np.gradient(far_ridge)
    for x in range(w):
        ry = int(far_ridge[x])
        lit_face = far_slope[x] > 0.08  # Right-facing slopes catch cool moonlight snow sheen!
        # Jagged snowline hugs the upper 30..48px of each tall peak
        snow_depth = int(28 + 14 * math.sin(x * 0.055) + 7 * math.cos(x * 0.13))
        for y in range(max(0, ry), h):
            depth = y - ry
            fog = np.clip((y - 245.0) / 115.0, 0.0, 1.0)
            if depth < snow_depth:
                # Snow-capped summit (muted cool twilight white so foreground snow caps still pop brighter!)
                if depth < 3:
                    base = (196, 222, 246) if lit_face else (142, 174, 212)
                elif lit_face:
                    base = (162, 194, 228)
                else:
                    base = (96, 128, 172)
            else:
                # Craggy distant alpine slate granite with diagonal strata (no checkerboard!)
                strata = int(math.sin(x * 0.08 + y * 0.14) * 5.0 + math.cos(x * 0.17 - y * 0.09) * 3.0)
                if lit_face:
                    base = (52 + strata, 74 + strata, 114 + strata)
                else:
                    base = (32 + strata, 48 + strata, 82 + strata)
            r = int(base[0] * (1.0 - fog * 0.42) + 46 * fog * 0.42)
            g = int(base[1] * (1.0 - fog * 0.42) + 74 * fog * 0.42)
            b = int(base[2] * (1.0 - fog * 0.42) + 112 * fog * 0.42)
            arr[y, x] = (r, g, b, 255)

    # 5. Secondary Closer Alpine Mountain Range (darker blue-slate silhouettes with crisp snow crests)
    mid_peaks = (
        238.0
        + periodic_ridge(xs, w, [(1, -18.0, 2.1), (3, -32.0, 0.2), (6, -11.0, 1.4), (11, -4.5, 0.7)])
    )
    mid_slope = np.gradient(mid_peaks)
    for x in range(w):
        ry = int(mid_peaks[x])
        lit_face = mid_slope[x] > 0.05
        snow_depth = int(15 + 7 * math.sin(x * 0.09 + 1.2))
        for y in range(max(0, ry), h):
            depth = y - ry
            if depth < snow_depth:
                col = (158, 190, 224) if lit_face else (84, 114, 156)
            else:
                band = ((x // 4 - y // 5) % 2) * 5
                col = (34 + band, 50 + band, 82 + band) if lit_face else (22 + band, 34 + band, 60 + band)
            arr[y, x] = (col[0], col[1], col[2], 255)

    # Subtle frosty valley mist along bottom 42px
    for y in range(h - 46, h):
        a = int(((y - (h - 46)) / 46.0) * 85)
        for x in range(w):
            blend_put(arr, x, y, (82, 122, 162, a))

    return save_png("cryo_bg_far.png", arr)


def draw_pine_tree(arr: np.ndarray, cx: int, base_y: int, height: int, dark: bool = False) -> None:
    """Draws a crisp pixel-art snow-dusted alpine pine tree wrapping seamlessly horizontally."""
    h_img, w_img, _ = arr.shape
    body_col = (14, 24, 42, 248) if dark else (20, 34, 56, 242)
    lit_col = (28, 48, 76, 246) if dark else (38, 62, 92, 242)
    snow_col = (156, 192, 224, 232) if dark else (182, 214, 240, 236)

    # Trunk
    for y in range(base_y - 5, base_y + 4):
        for dx in (-1, 0, 1):
            put(arr, (cx + dx) % w_img, y, (12, 18, 30, 248))

    # Tiered evergreen boughs with snow-dusted top edges
    tiers = 4 if height >= 26 else 3
    for t in range(tiers):
        ty_top = base_y - height + int(t * (height * 0.21))
        tier_h = int(height * 0.34)
        max_hw = int(3 + (t + 1) * (height * 0.085))
        for dy in range(tier_h):
            frac = dy / max(1, tier_h - 1)
            hw = max(0, int(frac * max_hw))
            y = ty_top + dy
            if not (0 <= y < h_img):
                continue
            for dx in range(-hw, hw + 1):
                px = (cx + dx) % w_img
                if dy <= 1 and dx >= 0:
                    put(arr, px, y, snow_col)
                elif dx > 0:
                    put(arr, px, y, lit_col)
                else:
                    put(arr, px, y, body_col)


def draw_relay_tower(arr: np.ndarray, cx: int, base_y: int, height: int) -> None:
    """Draws a sparse distant snowbound 2085 Directorate steel lattice relay tower on a mountain ridge."""
    _, w_img, _ = arr.shape
    steel_dark = (22, 32, 48, 244)
    steel_lit = (56, 78, 108, 242)
    snow_cap = (196, 224, 246, 245)
    amber_led = (242, 164, 58, 245)
    cyan_led = (102, 224, 255, 235)

    top_y = base_y - height
    for dy in range(height):
        y = top_y + dy
        frac = dy / max(1, height)
        hw = int(2 + frac * 11)
        # Left & right angled legs
        for dx in (-hw, -hw + 1):
            put(arr, (cx + dx) % w_img, y, steel_dark)
        for dx in (hw - 1, hw):
            put(arr, (cx + dx) % w_img, y, steel_lit)
        # Diagonal X cross-bracing every 12px
        if dy % 12 == 0 and hw >= 3:
            for dx in range(-hw, hw + 1):
                put(arr, (cx + dx) % w_img, y, steel_dark)
        else:
            step = dy % 12
            bx = int(-hw + (2 * hw) * (step / 12.0))
            put(arr, (cx + bx) % w_img, y, steel_dark)
            put(arr, (cx - bx) % w_img, y, steel_lit)

    # Dish / comm platform + snow crust near top
    plat_y = top_y + 18
    for dx in range(-10, 11):
        put(arr, (cx + dx) % w_img, plat_y, steel_dark)
        put(arr, (cx + dx) % w_img, plat_y - 1, snow_cap)
    # Antenna spire & blinking aviation beacon
    for y in range(top_y - 16, top_y + 2):
        put(arr, cx % w_img, y, steel_lit)
    rect(arr, (cx - 1) % w_img, top_y - 18, (cx + 2) % w_img, top_y - 15, amber_led)
    # Small 2085 telemetry dish glow
    rect(arr, (cx + 6) % w_img, plat_y - 5, (cx + 9) % w_img, plat_y - 2, cyan_led)


def build_bg_mid() -> Image.Image:
    """640x360 dark slate-blue pine tree ridges, craggy mountain cliffs, and sparse distant 2085 relay towers."""
    w, h = 640, 360
    arr = make_rgba(w, h)
    xs = np.arange(w, dtype=np.float32)

    # Craggy slate-blue mid-mountain cliff ridge across lower half (upper half stays open twilight sky!)
    ridge = (
        252.0
        + periodic_ridge(xs, w, [(2, -26.0, 1.1), (4, -14.0, 2.5), (7, -7.0, 0.3)])
    )
    ridge_slope = np.gradient(ridge)
    for x in range(w):
        ry = int(ridge[x])
        lit = ridge_slope[x] > 0.0
        for y in range(max(0, ry), h):
            depth = y - ry
            if depth < 4:
                col = (142, 178, 214, 240) if lit else (84, 116, 156, 238)
            else:
                rock = int(math.sin(x * 0.09 - y * 0.13) * 4.0)
                col = (24 + rock, 36 + rock, 58 + rock, 246) if lit else (16 + rock, 25 + rock, 44 + rock, 248)
            arr[y, x] = col

    # Sparse snowbound 2085 relay towers on two prominent cliff crests (grounds 2085 without factory clutter!)
    for tx, th in [(136, 78), (474, 68)]:
        base_y = int(ridge[tx]) + 4
        draw_relay_tower(arr, tx, base_y, th)

    # Silhouetted snow-dusted evergreen pine tree line marching along the mountain ridges!
    pine_positions = [
        (16, 30), (34, 38), (52, 26), (72, 34), (96, 28), (178, 34), (196, 42),
        (216, 30), (236, 36), (258, 28), (282, 40), (304, 32), (326, 26), (348, 36),
        (372, 44), (394, 30), (416, 36), (438, 28), (518, 34), (538, 42), (560, 28),
        (582, 38), (604, 32), (624, 36),
    ]
    for px, ph in pine_positions:
        base_y = int(ridge[px % w]) + 6
        draw_pine_tree(arr, px, base_y, ph, dark=False)

    return save_png("cryo_bg_mid.png", arr)


def build_bg_near() -> Image.Image:
    """640x360 near-parallax dark alpine boulder outcrops, lower pine silhouettes, and sparse ski-cable posts."""
    w, h = 640, 360
    arr = make_rgba(w, h)
    xs = np.arange(w, dtype=np.float32)

    # Low craggy alpine outcrops strictly along bottom 76px so sky and gameplay always breathe!
    crag_y = 312.0 + periodic_ridge(xs, w, [(3, -18.0, 0.8), (6, -9.0, 2.2), (10, -4.0, 1.3)])
    for x in range(w):
        ry = int(crag_y[x])
        for y in range(max(0, ry), h):
            depth = y - ry
            if depth < 3:
                arr[y, x] = (118, 154, 192, 210)
            else:
                arr[y, x] = (12, 19, 34, 232)

    # Dark foreground-receding pine tree clusters along the ridge valleys
    for px, ph in [
        (42, 46), (68, 56), (92, 40), (226, 50), (250, 42),
        (398, 54), (424, 44), (566, 48), (594, 58), (618, 38),
    ]:
        base_y = int(crag_y[px % w]) + 10
        draw_pine_tree(arr, px, base_y, ph, dark=True)

    return save_png("cryo_bg_near.png", arr)


def build_tile_mountain_stone() -> Image.Image:
    """64x64 seamless dark rocky earth & craggy alpine granite mountain stone (high-contrast under snow caps!)."""
    w, h = 64, 64
    arr = make_rgba(w, h)
    # Deep dark slate-charcoal rocky mountain earth so snow caps (#F4FAFF) & Levy pop sharply!
    base = (28, 36, 52, 255)
    rect(arr, 0, 0, w, h, base)

    # Stratified irregular granite stone blocks / craggy alpine rock polygons
    stones = [
        (0, 0, 30, 18, (36, 46, 64), (50, 64, 86), (16, 22, 34)),
        (30, 0, 64, 20, (32, 41, 58), (46, 58, 80), (15, 20, 32)),
        (0, 18, 22, 40, (30, 39, 56), (44, 56, 78), (14, 19, 30)),
        (22, 20, 50, 42, (38, 48, 68), (54, 68, 92), (16, 22, 34)),
        (50, 20, 64, 44, (31, 40, 57), (46, 58, 79), (14, 20, 32)),
        (0, 40, 36, 64, (35, 45, 63), (50, 62, 85), (15, 21, 33)),
        (36, 42, 64, 64, (29, 38, 54), (44, 56, 76), (14, 19, 30)),
    ]
    for x0, y0, x1, y1, fill, hi, sh in stones:
        rect(arr, x0, y0, x1, y1, (*fill, 255))
        # Top-left rocky bevel highlight & bottom-right deep earth crevice
        rect(arr, x0 + 1, y0 + 1, x1 - 1, y0 + 3, (*hi, 255))
        rect(arr, x0 + 1, y0 + 1, x0 + 2, y1 - 1, (*hi, 255))
        rect(arr, x0, y1 - 2, x1, y1, (*sh, 255))
        rect(arr, x1 - 2, y0, x1, y1, (*sh, 255))

    # Crisp rocky texture dither & subtle trapped frost flecks inside rock fissures
    for y in range(h):
        for x in range(w):
            n = (x * 37 + y * 59 + (x ^ y) * 13) % 29
            if n == 0:
                arr[y, x, :3] = np.clip(arr[y, x, :3].astype(int) - 10, 8, 255)
            elif n == 1:
                arr[y, x, :3] = np.clip(arr[y, x, :3].astype(int) + 12, 0, 255)
            elif n == 2 and (y % 20 in (18, 19)):
                # Subtle frost dust tucked into rock cracks
                arr[y, x] = (118, 152, 186, 255)

    return save_png("cryo_tile_metal.png", arr)


def build_tile_snow_cap() -> Image.Image:
    """64x12 bright crisp alpine white snow cap draped with organic snow-drift overhangs over mountain stone!"""
    w, h = 64, 12
    arr = make_rgba(w, h)
    for x in range(w):
        # Organic pillowy snow-drift thickness (6..11px thick across tile)
        drift = int(7 + 2.4 * math.sin(x / w * math.tau * 2.0) + 1.3 * math.cos(x / w * math.tau * 5.0))
        drift = max(5, min(h - 1, drift))
        for y in range(h):
            if y < 2:
                # Blinding crisp sunlit alpine snow crest!
                put(arr, x, y, (246, 252, 255, 255))
            elif y < drift - 2:
                # Bright clean packed mountain snow
                put(arr, x, y, (220, 238, 252, 255))
            elif y < drift:
                # Cool blue-white shaded underside of snow overhang
                put(arr, x, y, (148, 190, 224, 255))
            elif y == drift:
                # Crisp dark rock shadow directly beneath the snow lip for unmistakable edge read!
                put(arr, x, y, (18, 26, 40, 220))
    # Tiny crisp sparkle glints on snow crest
    for sx in (6, 22, 39, 54):
        put(arr, sx, 0, (255, 255, 255, 255))
        put(arr, sx + 1, 1, (236, 248, 255, 255))
    return save_png("cryo_tile_trim_top.png", arr)


def build_tile_ice_top() -> Image.Image:
    """64x14 distinct gleaming glacial-cyan slick ice cap with specular highlights & crystal teeth."""
    w, h = 64, 14
    arr = make_rgba(w, h)
    rect(arr, 0, 0, w, 2, (236, 253, 255, 255))   # Razor specular top-edge highlight!
    rect(arr, 0, 2, w, 6, (94, 220, 255, 252))    # Vibrant glacial-cyan slick ice body
    rect(arr, 0, 6, w, 9, (44, 158, 228, 245))    # Deep translucent glacier blue core
    # Diagonal mirror-ice sheen streaks (unmistakably slick vs matte white snow!)
    for x in range(0, w, 16):
        for k in range(7):
            put(arr, (x + k) % w, min(8, 1 + k), (235, 253, 255, 250))
            put(arr, (x + k + 1) % w, min(8, 1 + k), (168, 242, 255, 232))
    # Jagged crystal icicle fringe underneath
    for x in range(w):
        tooth = 1 + int(abs(math.sin(x * 0.45)) * 4.4)
        for dy in range(tooth):
            y = 9 + dy
            if y < h:
                col = (164, 238, 255, 240) if dy == 0 else (66, 178, 238, 215)
                put(arr, x, y, col)
    return save_png("cryo_tile_ice_top.png", arr)


def build_tile_cliff_wall() -> Image.Image:
    """32x64 craggy vertical alpine granite cliff face with frozen ice seams & snow ledges."""
    w, h = 32, 64
    arr = make_rgba(w, h)
    rect(arr, 0, 0, w, h, (26, 35, 50, 255))
    # Crisp snow-frosted cliff edges so wall-slide surfaces pop cleanly!
    rect(arr, 0, 0, 3, h, (176, 216, 242, 255))
    rect(arr, w - 3, 0, w, h, (176, 216, 242, 255))
    rect(arr, 3, 0, 5, h, (56, 76, 104, 255))
    rect(arr, w - 5, 0, w - 3, h, (18, 24, 36, 255))

    # Stratified rock shelves + diagonal frozen glacial vein
    for y in range(0, h, 16):
        rect(arr, 4, y, w - 4, y + 3, (48, 62, 84, 255))
        rect(arr, 4, y + 3, w - 4, y + 5, (14, 20, 32, 255))
        # Small frost/snow shelf perched on cliff strata
        rect(arr, 5, y, 13, y + 2, (204, 232, 248, 255))
    for y in range(h):
        vx = 15 + int(math.sin(y * 0.19) * 3.0)
        put(arr, vx, y, (88, 206, 245, 255))
        put(arr, vx + 1, y, (182, 240, 255, 255))
    return save_png("cryo_tile_wall.png", arr)


def build_platform_oneway() -> Image.Image:
    """64x12 snow-capped alpine mountain trestle bridge with dark timber/steel cross-bracing."""
    w, h = 64, 12
    arr = make_rgba(w, h)
    rect(arr, 0, 0, w, 2, (244, 252, 255, 255))   # Crisp white snow top crust
    rect(arr, 0, 2, w, 4, (172, 214, 240, 255))   # Packed snow lip
    rect(arr, 0, 4, w, 7, (54, 46, 44, 255))      # Weathered alpine timber/dark-steel beam
    rect(arr, 0, 7, w, 9, (34, 30, 32, 255))      # Underside beam shadow
    for x in range(0, w, 16):
        rect(arr, x, 5, x + 2, 12, (46, 56, 74, 255))
        for k in range(5):
            put(arr, (x + 2 + k) % w, 6 + k, (64, 78, 100, 235))
            put(arr, (x + 14 - k) % w, 6 + k, (64, 78, 100, 235))
        # Tiny hanging icicle
        put(arr, x + 8, 9, (162, 230, 252, 225))
        put(arr, x + 8, 10, (98, 194, 240, 205))
    return save_png("cryo_platform_oneway.png", arr)


def build_platform_moving() -> Image.Image:
    """64x16 2085 alpine hover ski-gondola with snow-white cowl, cobalt trim & glowing thruster vents."""
    w, h = 64, 16
    arr = make_rgba(w, h)
    rect(arr, 2, 0, w - 2, 3, (242, 251, 255, 255))
    rect(arr, 0, 3, w, 10, (42, 68, 102, 255))
    rect(arr, 2, 4, w - 2, 8, (76, 114, 158, 255))
    rect(arr, 4, 10, w - 4, 13, (22, 38, 62, 255))
    for tx in [8, 20, 36, 48]:
        rect(arr, tx, 11, tx + 8, 15, (86, 232, 255, 255))
        rect(arr, tx + 2, 12, tx + 6, 14, (236, 253, 255, 255))
        rect(arr, tx + 2, 5, tx + 6, 7, (248, 196, 72, 255))  # Alpine rescue amber marker LED
    return save_png("cryo_platform_moving.png", arr)


def build_breakable_ice() -> Image.Image:
    """32x64 shatterable glacial ice barricade / boulder wall with luminous white-cyan fracture veins."""
    w, h = 32, 64
    arr = make_rgba(w, h)
    for y in range(h):
        for x in range(w):
            facet = ((x // 8 + y // 8) % 2) * 20
            base_r = 66 + facet
            base_g = 156 + facet
            base_b = 220 + min(35, facet)
            if x in (0, w - 1) or y in (0, h - 1):
                put(arr, x, y, (24, 58, 104, 255))
            elif y < 5:
                put(arr, x, y, (232, 248, 255, 255))
            else:
                put(arr, x, y, (base_r, base_g, base_b, 248))
    cracks = [
        (4, 10, 18, 22), (18, 22, 10, 38), (10, 38, 26, 50), (26, 50, 14, 61),
        (18, 22, 28, 16), (10, 38, 3, 44),
    ]
    for x0, y0, x1, y1 in cracks:
        steps = max(abs(x1 - x0), abs(y1 - y0))
        for s in range(steps + 1):
            t = s / max(1, steps)
            cx = int(round(x0 + (x1 - x0) * t))
            cy = int(round(y0 + (y1 - y0) * t))
            rect(arr, cx - 1, cy - 1, cx + 2, cy + 2, (148, 238, 255, 255))
            put(arr, cx, cy, (248, 254, 255, 255))
    return save_png("cryo_breakable_wall.png", arr)


def build_boost_pad() -> Image.Image:
    """64x12 alpine speed-ramp booster strip with blazing cyan & safety-amber `>>>` chevrons."""
    w, h = 64, 12
    arr = make_rgba(w, h)
    rect(arr, 0, 2, w, h, (24, 38, 60, 255))
    rect(arr, 0, 0, w, 2, (232, 248, 255, 255))
    for idx, cx in enumerate(range(6, w - 6, 14)):
        hi = (255, 224, 96, 255) if idx % 2 == 0 else (220, 252, 255, 255)
        lo = (232, 142, 34, 255) if idx % 2 == 0 else (82, 228, 255, 255)
        for dy in range(4):
            put(arr, cx + dy, 3 + dy, hi)
            put(arr, cx + dy + 1, 3 + dy, lo)
            put(arr, cx + dy, 9 - dy, hi)
            put(arr, cx + dy + 1, 9 - dy, lo)
    return save_png("cryo_boost_pad.png", arr)


def build_jump_pad() -> Image.Image:
    """48x14 snow-dusted alpine pneumatic spring pad."""
    w, h = 48, 14
    arr = make_rgba(w, h)
    rect(arr, 4, 10, w - 4, 14, (28, 42, 62, 255))
    rect(arr, 10, 5, 16, 10, (124, 212, 246, 255))
    rect(arr, 32, 5, 38, 10, (124, 212, 246, 255))
    rect(arr, 2, 0, w - 2, 5, (72, 198, 248, 255))
    rect(arr, 4, 0, w - 4, 2, (244, 253, 255, 255))
    rect(arr, 18, 2, 30, 5, (255, 206, 78, 255))
    return save_png("cryo_jump_pad.png", arr)


def build_spikes() -> Image.Image:
    """32x16 jagged dark mountain crag + razor crystalline glacial spikes (high readability on snow!)."""
    w, h = 32, 16
    arr = make_rgba(w, h)
    rect(arr, 0, 12, w, 16, (26, 34, 48, 255))
    for sx in [0, 8, 16, 24]:
        for y in range(13):
            half = max(0, int((y / 12.0) * 3.8))
            cx = sx + 4
            for x in range(cx - half, cx + half + 1):
                if y < 3:
                    col = (255, 246, 240, 255)
                elif y < 6:
                    col = (242, 92, 96, 255)  # Subtle danger-crimson hazard glint at tip edge!
                elif x <= cx:
                    col = (112, 216, 252, 255)
                else:
                    col = (38, 96, 164, 255)
                put(arr, x, y, col)
    return save_png("cryo_spikes.png", arr)


def build_turret() -> Image.Image:
    """24x24 snow-camo 2085 alpine perimeter turret."""
    w, h = 24, 24
    arr = make_rgba(w, h)
    rect(arr, 2, 4, 18, 20, (44, 62, 88, 255))
    rect(arr, 4, 6, 16, 18, (212, 228, 244, 255))
    rect(arr, 14, 9, 24, 15, (36, 52, 76, 255))
    rect(arr, 21, 10, 24, 14, (112, 236, 255, 255))
    rect(arr, 7, 9, 13, 15, (18, 28, 44, 255))
    rect(arr, 9, 11, 11, 13, (255, 118, 86, 255))
    return save_png("cryo_turret.png", arr)


def build_checkpoint() -> Image.Image:
    """20x44 alpine mountain expedition trail beacon pylon."""
    w, h = 20, 44
    arr = make_rgba(w, h)
    rect(arr, 2, 38, 18, 44, (34, 48, 70, 255))
    rect(arr, 2, 37, 18, 39, (236, 248, 255, 255))
    rect(arr, 6, 14, 14, 38, (54, 78, 110, 255))
    rect(arr, 8, 16, 12, 36, (108, 228, 255, 255))
    rect(arr, 3, 9, 17, 14, (226, 244, 255, 255))
    rect(arr, 5, 11, 15, 13, (255, 192, 64, 255))
    return save_png("cryo_checkpoint.png", arr)


def build_ravine_mist() -> Image.Image:
    """128x28 billowing freezing alpine cloudbank / valley blizzard mist."""
    w, h = 128, 28
    arr = make_rgba(w, h)
    for x in range(w):
        crest = int(6 + 4.0 * math.sin(x / w * math.tau * 2.0) + 2.0 * math.cos(x / w * math.tau * 5.0))
        for y in range(crest, h):
            d = y - crest
            if d < 3:
                put(arr, x, y, (228, 246, 255, 185))
            elif d < 8:
                put(arr, x, y, (158, 206, 238, 175))
            elif d < 16:
                put(arr, x, y, (84, 136, 186, 190))
            else:
                put(arr, x, y, (42, 78, 126, 215))
    return save_png("cryo_lava_strip.png", arr)


def build_glacier_waterfall() -> Image.Image:
    """24x128 windswept alpine glacier waterfall / drifting mountain spindrift plume."""
    w, h = 24, 128
    arr = make_rgba(w, h)
    for y in range(h):
        for x in range(w):
            cx = abs(x - (w - 1) * 0.5)
            wob = math.sin(y * 0.20 + x * 0.35) * 1.5
            if cx <= 8.5 + wob:
                if cx < 2.5:
                    put(arr, x, y, (232, 248, 255, 165))
                elif cx < 5.5:
                    put(arr, x, y, (142, 208, 242, 135))
                else:
                    put(arr, x, y, (72, 136, 192, 95))
    return save_png("cryo_molten_cascade.png", arr)


def build_alpine_beacon_cap() -> Image.Image:
    """28x14 sleek alpine trail light-bar cap."""
    w, h = 28, 14
    arr = make_rgba(w, h)
    rect(arr, 11, 0, 17, 4, (44, 62, 88, 255))
    rect(arr, 4, 4, 24, 9, (64, 88, 118, 255))
    rect(arr, 4, 3, 24, 5, (236, 248, 255, 255))
    rect(arr, 6, 9, 22, 12, (255, 212, 118, 255))
    return save_png("cryo_lamp_fixture.png", arr)


def build_snowmobile() -> Image.Image:
    """72x34 crisp pixel-art 2085 Alpine Cyber-Snowmobile (facing right) with armored prow, ski, treads, headlight & turbo nozzle!"""
    w, h = 72, 34
    arr = make_rgba(w, h)

    dark_out = (14, 20, 32, 255)
    tread_dark = (22, 28, 38, 255)
    tread_hi = (52, 64, 82, 255)
    chassis_dark = (34, 48, 72, 255)
    chassis_mid = (62, 92, 134, 255)
    cowl_white = (232, 244, 255, 255)
    cowl_shade = (168, 200, 228, 255)
    cyan_glow = (92, 236, 255, 255)
    cyan_core = (226, 253, 255, 255)
    amber_trim = (248, 168, 48, 255)
    headlight = (255, 252, 210, 255)
    glass_dark = (28, 76, 118, 235)
    glass_hi = (152, 236, 255, 245)

    # 1. Rear armored snow-tread track assembly (x = 8..44, y = 24..33)
    rect(arr, 10, 24, 43, 33, dark_out)
    rect(arr, 11, 25, 42, 32, tread_dark)
    # Tread cleats along bottom
    for tx in range(11, 42, 4):
        rect(arr, tx, 31, tx + 2, 34, tread_hi)
        rect(arr, tx, 24, tx + 2, 26, tread_hi)
    # Suspension bogie wheels inside track
    for wx in (15, 24, 33, 39):
        rect(arr, wx - 2, 26, wx + 2, 31, (76, 94, 118, 255))
        rect(arr, wx - 1, 27, wx + 1, 30, (142, 174, 206, 255))
        put(arr, wx, 28, cyan_glow)
    # Rear suspension struts
    for k in range(7):
        put(arr, 16 + k, 24 - k // 2, chassis_mid)
        put(arr, 34 + k, 24 - k // 2, chassis_mid)

    # 2. Front upturned Alpine Ski Runner (x = 46..70, y = 28..33)
    rect(arr, 46, 30, 66, 33, dark_out)
    rect(arr, 47, 31, 65, 32, cowl_shade)
    # Upturned ski tip curling up cleanly to the right!
    for i, (sx, sy) in enumerate([(65, 30), (66, 29), (67, 28), (68, 27), (69, 26), (70, 25)]):
        rect(arr, sx, sy, sx + 2, sy + 2, dark_out)
        put(arr, sx, sy, cowl_white if i >= 3 else cyan_glow)
    # Front ski suspension fork
    for k in range(9):
        rect(arr, 52 + k // 3, 22 + k, 55 + k // 3, 23 + k, chassis_dark)
        put(arr, 53 + k // 3, 22 + k, amber_trim if k % 3 == 0 else chassis_mid)

    # 3. Main Sleek 2085 Snowmobile Hull & Armored Nose Cowling
    # Under-frame spine
    rect(arr, 7, 18, 56, 25, dark_out)
    rect(arr, 8, 19, 55, 24, chassis_dark)
    rect(arr, 10, 20, 52, 22, chassis_mid)

    # Rear tail cowl + twin turbo exhaust thruster ports (x = 2..16, y = 14..22)
    rect(arr, 4, 15, 16, 22, dark_out)
    rect(arr, 5, 16, 15, 21, chassis_mid)
    rect(arr, 5, 15, 15, 17, cowl_white)
    # Glowing thruster exhaust nozzle at rear (x = 1..5)
    rect(arr, 2, 17, 6, 21, dark_out)
    rect(arr, 2, 18, 5, 20, amber_trim)
    put(arr, 2, 19, (255, 245, 190, 255))

    # Rider saddle seat indentation (x = 15..33, y = 15..20)
    rect(arr, 15, 15, 33, 20, dark_out)
    rect(arr, 16, 16, 32, 19, (38, 44, 58, 255))
    rect(arr, 17, 16, 30, 17, (72, 82, 102, 255))

    # Swept forward white/cobalt armored nose cowling + angled cyan ice-ram prow (x = 32..66)
    for dy in range(13):
        y = 11 + dy
        x_left = 32 + max(0, (3 - dy) * 2)
        x_right = 46 + min(20, dy * 2)
        if dy > 9:
            x_right = 66 - (dy - 9) * 2
        rect(arr, x_left, y, x_right, y + 1, dark_out)
        if x_right - x_left > 2:
            if dy < 3:
                col = cowl_white
            elif dy < 6:
                col = cowl_shade
            elif dy < 9:
                col = chassis_mid
            else:
                col = chassis_dark
            rect(arr, x_left + 1, y, x_right - 1, y + 1, col)

    # Racing amber stripe & cyan plasma ramming edge along front prow!
    for k in range(12):
        put(arr, 38 + k * 2, 15 + k // 3, amber_trim)
        put(arr, 39 + k * 2, 15 + k // 3, amber_trim)
    # Armored glowing cyan front ice-ram prow nose!
    for dy in range(7):
        px = 58 + dy
        py = 16 + dy
        if px < w - 1 and py < 26:
            rect(arr, px - 1, py, px + 2, py + 1, cyan_glow)
            put(arr, px, py, cyan_core)
    # Bright forward headlight lens at nose crest
    rect(arr, 57, 15, 62, 18, headlight)
    rect(arr, 60, 16, 63, 17, (255, 255, 255, 255))

    # Aerodynamic tinted windscreen & handlebars (x = 34..49, y = 4..12)
    for dy in range(7):
        wx = 38 + dy
        wy = 5 + dy
        rect(arr, wx, wy, wx + 4, wy + 1, dark_out)
        rect(arr, wx + 1, wy, wx + 3, wy + 1, glass_hi if dy < 3 else glass_dark)
    # Handlebar stem + grips
    rect(arr, 34, 9, 37, 16, dark_out)
    rect(arr, 35, 10, 36, 15, cowl_shade)
    rect(arr, 31, 8, 37, 11, dark_out)
    rect(arr, 32, 9, 36, 10, amber_trim)

    return save_png("cryo_snowmobile.png", arr)


def build_preview(
    bg_far: Image.Image,
    bg_mid: Image.Image,
    bg_near: Image.Image,
    tile: Image.Image,
    snow_cap: Image.Image,
    ice_top: Image.Image,
    break_ice: Image.Image,
    mist: Image.Image,
    snowmobile: Image.Image,
) -> None:
    SHOWCASE_DIR.mkdir(parents=True, exist_ok=True)
    canvas = Image.new("RGBA", (640, 360), (14, 24, 48, 255))
    canvas.alpha_composite(bg_far)
    canvas.alpha_composite(bg_mid)
    canvas.alpha_composite(bg_near)
    # Left snow-capped rocky mountain deck + snowmobile
    for x in range(16, 272, 64):
        canvas.alpha_composite(tile, (x, 268))
        canvas.alpha_composite(snow_cap, (x, 266))
    canvas.alpha_composite(snowmobile, (108, 236))
    # Right glacial-cyan slick ice ridge + breakable ice barricade
    for x in range(320, 576, 64):
        canvas.alpha_composite(tile, (x, 256))
        canvas.alpha_composite(ice_top, (x, 254))
    canvas.alpha_composite(break_ice, (496, 192))
    for x in range(0, 640, 128):
        canvas.alpha_composite(mist, (x, 332))
    out = canvas.resize((1280, 720), Image.Resampling.NEAREST)
    out.save(SHOWCASE_DIR / "stage2_cryo_preview.png")
    print(f"  [QA]   {SHOWCASE_DIR / 'stage2_cryo_preview.png'}")


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--portrait-raw", required=False, type=Path)
    args = p.parse_args()

    bg_far = build_bg_far()
    bg_mid = build_bg_mid()
    bg_near = build_bg_near()
    tile = build_tile_mountain_stone()
    snow_cap = build_tile_snow_cap()
    ice_top = build_tile_ice_top()
    build_tile_cliff_wall()
    build_platform_oneway()
    build_platform_moving()
    break_ice = build_breakable_ice()
    build_boost_pad()
    build_jump_pad()
    build_spikes()
    build_turret()
    build_checkpoint()
    mist = build_ravine_mist()
    build_glacier_waterfall()
    build_alpine_beacon_cap()
    snowmobile = build_snowmobile()

    if args.portrait_raw and args.portrait_raw.exists():
        PORTRAIT_DIR.mkdir(parents=True, exist_ok=True)
        im = Image.open(args.portrait_raw).convert("RGBA").resize((128, 128), Image.Resampling.LANCZOS)
        im.save(PORTRAIT_DIR / "borealis.png")
        print("  [UI]   assets/ui/portraits/borealis.png (128x128)")

    build_preview(bg_far, bg_mid, bg_near, tile, snow_cap, ice_top, break_ice, mist, snowmobile)


if __name__ == "__main__":
    main()
