#!/usr/bin/env python3
"""Offline unit tests for the animated backdrop pipeline (no WARLOCK network needed)."""

from __future__ import annotations

import math
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_animated_bg as bg  # noqa: E402


def test_backdrops_toml_loads_all_current_levels() -> None:
    _, specs = bg.load_config()
    for expected in ("prologue", "foundry", "cryo", "spire", "aegis"):
        assert expected in specs, f"missing preset {expected}"
        s = specs[expected]
        assert s.prompt.strip()
        assert s.motion_prompt.strip()
        assert s.frame_width * s.atlas_cols <= bg.MAX_GPU_ATLAS_DIM
        rows = math.ceil(s.loop_frames / s.atlas_cols)
        assert s.frame_height * rows <= bg.MAX_GPU_ATLAS_DIM


def test_seamless_edge_wrap_eliminates_boundary_jump() -> None:
    # Build a synthetic image with a stark left-vs-right discontinuity (red on left, blue on right)
    # and a distinct center landmark (green square) that MUST remain intact and unduplicated.
    w, h = 240, 100
    arr = np.zeros((h, w, 3), dtype=np.uint8)
    for x in range(w):
        arr[:, x, 0] = int(200 * (1.0 - x / w))
        arr[:, x, 2] = int(200 * (x / w))
    # Centered landmark
    arr[30:70, 100:140, :] = (20, 220, 40)

    wrapped = bg.seamless_edge_wrap(Image.fromarray(arr), overlap_px=40)
    assert wrapped.size == (200, 100)
    wa = np.asarray(wrapped, dtype=np.float32)

    # Boundary continuity: column 0 and column -1 should be almost identical!
    seam_diff = float(np.abs(wa[:, 0, :] - wa[:, -1, :]).mean())
    assert seam_diff < 5.0, f"horizontal wrap seam too sharp: {seam_diff:.2f}"

    # Center landmark preserved once (still green in the middle region)
    green_mask = (wa[:, :, 1] > 180) & (wa[:, :, 0] < 80)
    assert 1200 <= int(green_mask.sum()) <= 1800, f"center landmark corrupted: {green_mask.sum()}"


def test_seamless_forward_loop_closes_loop_without_reversal() -> None:
    # Linearly rising brightness ramp across 30 frames (representing forward motion)
    raw = [np.full((32, 32, 3), float(i * 6), dtype=np.float32) for i in range(30)]
    looped = bg.build_seamless_forward_loop(raw, trim_start=2, loop_frames=16, overlap_frames=8)
    assert len(looped) == 16

    # Frame 0 blends from tail[0] (frame 18, right after frame 17 = looped[15]),
    # so the transition from looped[-1] -> looped[0] stays small and smooth!
    step_mid = float(np.abs(looped[10] - looped[9]).mean())
    step_wrap = float(np.abs(looped[0] - looped[-1]).mean())
    assert step_wrap <= step_mid * 3.0, f"loop wrap jump too big: wrap={step_wrap:.2f} vs mid={step_mid:.2f}"


def test_ffmpeg_quantize_and_atlas_pack_roundtrip() -> None:
    ffmpeg = bg.ensure_ffmpeg()
    frames = []
    for i in range(6):
        arr = np.zeros((90, 160, 3), dtype=np.uint8)
        arr[:, :, 0] = (i * 35) % 255
        arr[:, :, 1] = 60
        arr[:, :, 2] = 140
        frames.append(Image.fromarray(arr))

    q_frames = bg.quantize_sequence_ffmpeg(ffmpeg, frames, colors=32, dither="none")
    assert len(q_frames) == 6
    assert all(im.size == (160, 90) for im in q_frames)

    with tempfile.TemporaryDirectory() as tmp:
        out_png = Path(tmp) / "bg_far_anim.png"
        out_ron = Path(tmp) / "bg_far_anim.ron"
        fw, fh, cols, rows = bg.pack_atlas(q_frames, cols=3, out_atlas_path=out_png, colors=32)
        assert (fw, fh, cols, rows) == (160, 90, 3, 2)
        with Image.open(out_png) as packed:
            assert packed.size == (480, 180)
        spec = bg.BackdropSpec(id="unit", title="Unit Test", prompt="p", motion_prompt="m", negative_prompt="n")
        bg.write_manifest_ron(spec, fw=fw, fh=fh, cols=cols, rows=rows, count=6, out_ron=out_ron, atlas_rel="x/y.png")
        text = out_ron.read_text(encoding="utf-8")
        assert "AnimatedBackdropManifest(" in text
        assert "frame_count: 6," in text


if __name__ == "__main__":
    test_backdrops_toml_loads_all_current_levels()
    test_seamless_edge_wrap_eliminates_boundary_jump()
    test_seamless_forward_loop_closes_loop_without_reversal()
    test_ffmpeg_quantize_and_atlas_pack_roundtrip()
    print("ALL bg_pipeline unit tests PASSED!")
