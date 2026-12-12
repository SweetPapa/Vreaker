#!/usr/bin/env python3
"""Reusable animated parallax backdrop pipeline for *VELOCITY // BREAKER*.

End-to-end local homelab pipeline:
  1. Generate a 16:9 keyframe on WARLOCK via **Qwen-Image 2.1 UC** (or ingest `--keyframe`).
  2. Horizontally seamless-wrap the keyframe (edge crossfade without duplicating center hero art).
  3. Animate locked-camera ambient motion on WARLOCK via **Wan 2.2 TI2V 5B** (lossless PNG frames).
  4. Build a 100% seamless forward-flowing temporal loop (cosine overlap crossfade) + per-frame
     horizontal seam lock + readability grading.
  5. Quantize all frames against ONE unified global pixel-art palette using **FFmpeg**
     (`palettegen` + `paletteuse`) for zero frame-to-frame palette flicker.
  6. Pack frames into a GPU-portable spritesheet PNG + emit `bg_<layer>_anim.ron` manifest for Bevy.
  7. Render QA previews (looping GIF + horizontal parallax scroll-seam MP4) via FFmpeg.

Examples:
  # List all configured campaign backdrops and build status
  python3 tools/bg_pipeline/build_animated_bg.py --list

  # Build one level backdrop from backdrops.toml
  python3 tools/bg_pipeline/build_animated_bg.py --id cryo

  # Build all configured backdrops
  python3 tools/bg_pipeline/build_animated_bg.py --all

  # Fast-iterate grading/loop/quantization in <2s without re-running ComfyUI
  python3 tools/bg_pipeline/build_animated_bg.py --id foundry --reuse-frames --brightness 0.68 --colors 48

  # Create an ad-hoc backdrop for a future level (and optionally save to backdrops.toml)
  python3 tools/bg_pipeline/build_animated_bg.py \\
    --id final_fortress \\
    --prompt "2D side-scrolling pixel art background of a colossal orbital citadel..." \\
    --motion "Static locked-off camera, drifting crimson storm clouds and pulsing reactor vents..."
"""

from __future__ import annotations

import argparse
import math
import shutil
import subprocess
import sys
import tempfile
import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import numpy as np
from PIL import Image, ImageEnhance

from comfy_client import DEFAULT_COMFY_URL, WarlockComfyClient

ROOT = Path(__file__).resolve().parent.parent.parent
CONFIG_PATH = Path(__file__).resolve().parent / "backdrops.toml"
RAW_ROOT = ROOT / "raw_assets" / "backdrops"
ASSETS_BACKDROPS_ROOT = ROOT / "assets" / "textures" / "backdrops"
SHOWCASE_DIR = ROOT / "raw_assets" / "showcases"

MAX_GPU_ATLAS_DIM = 8192


@dataclass
class BackdropSpec:
    id: str
    title: str
    prompt: str
    motion_prompt: str
    negative_prompt: str
    layer: str = "far"
    seed: int = 2085
    motion_seed: int = 2085
    qwen_width: int = 1408
    qwen_height: int = 704
    qwen_steps: int = 20
    qwen_enhance: bool = False
    keyframe_seam_px: int = 160
    wan_width: int = 768
    wan_height: int = 448
    wan_length: int = 49
    wan_steps: int = 16
    wan_cfg: float = 5.0
    wan_shift: float = 8.0
    wan_sampler: str = "uni_pc"
    wan_scheduler: str = "simple"
    wan_lora: str = "none"
    trim_start: int = 4
    loop_frames: int = 24
    overlap_frames: int = 14
    frame_width: int = 640
    frame_height: int = 360
    atlas_cols: int = 6
    fps: float = 10.0
    playback: str = "Loop"
    post_seam_px: int = 36
    colors: int = 64
    dither: str = "bayer:bayer_scale=4"
    brightness: float = 0.80
    contrast: float = 1.10
    saturation: float = 1.05
    parallax_x: float = 0.18
    parallax_y: float = 0.08
    tint: list[float] | None = field(default=None)


def load_config(path: Path = CONFIG_PATH) -> tuple[dict[str, Any], dict[str, BackdropSpec]]:
    data = tomllib.loads(path.read_text(encoding="utf-8"))
    defaults = data.get("defaults", {})
    specs: dict[str, BackdropSpec] = {}
    for bid, raw in data.get("backdrop", {}).items():
        merged = dict(defaults)
        merged.update(raw)
        merged["id"] = bid
        merged.setdefault("title", bid)
        specs[bid] = BackdropSpec(**{k: v for k, v in merged.items() if k in BackdropSpec.__dataclass_fields__})
    return defaults, specs


def ensure_ffmpeg() -> str:
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("ffmpeg not found on PATH. Install ffmpeg (e.g. `brew install ffmpeg`).")
    return ffmpeg


def seamless_edge_wrap(img: Image.Image, overlap_px: int) -> Image.Image:
    """Makes `img` 100% horizontally seamless by crossfading its right edge over its left edge.

    Unlike a half-shift blend, this preserves centered hero focal landmarks untouched (no duplicate
    portals or towers) while guaranteeing pixel[w_out - 1] and pixel[0] are original neighbors.
    Output width is `img.width - overlap_px`.
    """
    arr = np.asarray(img.convert("RGB"), dtype=np.float32)
    h, w, _ = arr.shape
    b = max(0, min(overlap_px, w // 3))
    if b < 4:
        return img.convert("RGB")

    w_out = w - b
    out = arr[:, :w_out, :].copy()
    xs = np.arange(b, dtype=np.float32)
    # Cosine ramp: 0.0 at x=0 (pure right edge = pixel w-b) -> 1.0 at x=b-1 (pure left interior)
    t = 0.5 * (1.0 - np.cos(math.pi * xs / float(b)))[None, :, None]
    out[:, :b, :] = (1.0 - t) * arr[:, w - b :, :] + t * arr[:, :b, :]

    # Shift by +b//2 so the crossfade zone straddles the x=0 / x=w_out wrap edge cleanly.
    out = np.roll(out, shift=-(b // 2), axis=1)
    return Image.fromarray(np.clip(out, 0, 255).astype(np.uint8))


def crop_to_aspect(img: Image.Image, target_w: int, target_h: int) -> Image.Image:
    """Center-crops `img` to match `target_w / target_h` without stretching."""
    rw, rh = img.size
    target_ar = target_w / float(target_h)
    cur_ar = rw / float(rh)
    if abs(cur_ar - target_ar) < 1e-3:
        return img
    if cur_ar > target_ar:
        nw = int(round(rh * target_ar))
        x0 = (rw - nw) // 2
        return img.crop((x0, 0, x0 + nw, rh))
    nh = int(round(rw / target_ar))
    y0 = (rh - nh) // 2
    return img.crop((0, y0, rw, y0 + nh))


def build_seamless_forward_loop(
    raw_frames: list[np.ndarray],
    *,
    trim_start: int,
    loop_frames: int,
    overlap_frames: int,
) -> list[np.ndarray]:
    """Builds a seamless forward-only loop by crossfading the tail into the head.

    Motion always flows forward (e.g. falling lava, drifting clouds, swirling portals)
    with zero ping-pong reversal and zero jump cut between frame N-1 and frame 0.
    """
    avail = raw_frames[trim_start:]
    if len(avail) < 4:
        avail = raw_frames

    # Clamp loop + overlap cleanly to available frames
    max_avail = len(avail)
    eff_loop = min(loop_frames, max_avail)
    eff_overlap = min(overlap_frames, max_avail - eff_loop, eff_loop // 2)

    if eff_overlap < 2:
        # Not enough tail headroom for overlap; fallback to copying available frames cleanly
        return [f.copy() for f in avail[:eff_loop]]

    head = avail[:eff_loop]
    tail = avail[eff_loop : eff_loop + eff_overlap]
    looped: list[np.ndarray] = []

    for i in range(eff_loop):
        if i < eff_overlap:
            # Cosine ease: at i=0 mostly tail[0] (continuing directly from head[eff_loop-1]!),
            # smoothly easing to head[i] by i=eff_overlap.
            alpha = 0.5 * (1.0 - math.cos(math.pi * (i + 1) / float(eff_overlap + 1)))
            blended = head[i] * alpha + tail[i] * (1.0 - alpha)
            looped.append(blended)
        else:
            looped.append(head[i].copy())
    return looped


def grade_frame(img: Image.Image, brightness: float, contrast: float, saturation: float) -> Image.Image:
    out = img
    if abs(brightness - 1.0) > 1e-3:
        out = ImageEnhance.Brightness(out).enhance(brightness)
    if abs(contrast - 1.0) > 1e-3:
        out = ImageEnhance.Contrast(out).enhance(contrast)
    if abs(saturation - 1.0) > 1e-3:
        out = ImageEnhance.Color(out).enhance(saturation)
    return out


def quantize_sequence_ffmpeg(
    ffmpeg: str,
    frames: list[Image.Image],
    *,
    colors: int,
    dither: str,
) -> list[Image.Image]:
    """Quantizes all frames against ONE unified FFmpeg palette for zero palette flicker."""
    with tempfile.TemporaryDirectory(prefix="vreaker_bg_quant_") as tmp:
        tmp_dir = Path(tmp)
        in_dir = tmp_dir / "in"
        out_dir = tmp_dir / "out"
        in_dir.mkdir()
        out_dir.mkdir()

        for idx, frame in enumerate(frames):
            frame.save(in_dir / f"f_{idx:03d}.png")

        palette_path = tmp_dir / "palette.png"
        subprocess.run(
            [
                ffmpeg,
                "-y",
                "-loglevel",
                "error",
                "-framerate",
                "10",
                "-start_number",
                "0",
                "-i",
                str(in_dir / "f_%03d.png"),
                "-vf",
                f"palettegen=max_colors={colors}:reserve_transparent=0:stats_mode=full",
                str(palette_path),
            ],
            check=True,
        )

        # Build paletteuse options string (supports "none" or "bayer:bayer_scale=4", etc.)
        dither_args = f"dither={dither}"

        subprocess.run(
            [
                ffmpeg,
                "-y",
                "-loglevel",
                "error",
                "-framerate",
                "10",
                "-start_number",
                "0",
                "-i",
                str(in_dir / "f_%03d.png"),
                "-i",
                str(palette_path),
                "-lavfi",
                f"[0:v][1:v]paletteuse={dither_args}",
                "-start_number",
                "0",
                str(out_dir / "q_%03d.png"),
            ],
            check=True,
        )

        quantized: list[Image.Image] = []
        for idx in range(len(frames)):
            with Image.open(out_dir / f"q_{idx:03d}.png") as qim:
                quantized.append(qim.convert("RGB"))
        return quantized


def pack_atlas(
    frames: list[Image.Image],
    *,
    cols: int,
    out_atlas_path: Path,
    colors: int,
) -> tuple[int, int, int, int]:
    """Packs `frames` into a grid atlas PNG, enforcing GPU max-dimension limits."""
    fw, fh = frames[0].size
    n = len(frames)
    cols = max(1, min(cols, n))
    rows = math.ceil(n / cols)

    atlas_w = fw * cols
    atlas_h = fh * rows
    if atlas_w > MAX_GPU_ATLAS_DIM or atlas_h > MAX_GPU_ATLAS_DIM:
        raise ValueError(
            f"Packed atlas {atlas_w}x{atlas_h} ({cols}x{rows} of {fw}x{fh}) exceeds "
            f"MAX_GPU_ATLAS_DIM={MAX_GPU_ATLAS_DIM}. Reduce --frames, --cols, or frame size."
        )

    atlas = Image.new("RGB", (atlas_w, atlas_h), (0, 0, 0))
    for idx, frame in enumerate(frames):
        c = idx % cols
        r = idx // cols
        atlas.paste(frame, (c * fw, r * fh))

    # Quantize-save as indexed 8-bit PNG (same exact colors, 3-4x smaller on disk, lossless!)
    out_atlas_path.parent.mkdir(parents=True, exist_ok=True)
    pal_atlas = atlas.quantize(colors=min(256, max(colors, 16)), dither=Image.Dither.NONE)
    pal_atlas.save(out_atlas_path, optimize=True)
    return fw, fh, cols, rows


def write_manifest_ron(spec: BackdropSpec, *, fw: int, fh: int, cols: int, rows: int, count: int, out_ron: Path, atlas_rel: str) -> None:
    tint_str = (
        f"Some(({spec.tint[0]:.3f}, {spec.tint[1]:.3f}, {spec.tint[2]:.3f}, {spec.tint[3]:.3f}))"
        if spec.tint is not None
        else "None"
    )
    ron_text = f"""// Auto-generated by tools/bg_pipeline/build_animated_bg.py ({spec.title})
AnimatedBackdropManifest(
    atlas_path: "{atlas_rel}",
    frame_size: ({fw}, {fh}),
    columns: {cols},
    rows: {rows},
    frame_count: {count},
    fps: {spec.fps:.2f},
    playback: {spec.playback},
    parallax_x: Some({spec.parallax_x:.3f}),
    parallax_y: Some({spec.parallax_y:.3f}),
    tint: {tint_str},
)
"""
    out_ron.parent.mkdir(parents=True, exist_ok=True)
    out_ron.write_text(ron_text, encoding="utf-8")


def export_qa_previews(
    ffmpeg: str,
    frames: list[Image.Image],
    *,
    backdrop_id: str,
    fps: float,
) -> tuple[Path, Path]:
    """Exports an animated GIF and a horizontal parallax scroll-seam MP4 to `raw_assets/showcases/`."""
    SHOWCASE_DIR.mkdir(parents=True, exist_ok=True)
    gif_path = SHOWCASE_DIR / f"bg_{backdrop_id}_preview.gif"
    mp4_path = SHOWCASE_DIR / f"bg_{backdrop_id}_scroll_test.mp4"

    with tempfile.TemporaryDirectory(prefix="vreaker_bg_qa_") as tmp:
        tmp_dir = Path(tmp)
        for idx, frame in enumerate(frames):
            frame.save(tmp_dir / f"f_{idx:03d}.png")

        # 1. Clean looping GIF preview
        pal = tmp_dir / "gif_pal.png"
        subprocess.run(
            [
                ffmpeg,
                "-y",
                "-loglevel",
                "error",
                "-framerate",
                f"{fps:.2f}",
                "-start_number",
                "0",
                "-i",
                str(tmp_dir / "f_%03d.png"),
                "-vf",
                "palettegen=stats_mode=full",
                str(pal),
            ],
            check=True,
        )
        subprocess.run(
            [
                ffmpeg,
                "-y",
                "-loglevel",
                "error",
                "-framerate",
                f"{fps:.2f}",
                "-start_number",
                "0",
                "-i",
                str(tmp_dir / "f_%03d.png"),
                "-i",
                str(pal),
                "-lavfi",
                "[0:v][1:v]paletteuse=dither=none",
                str(gif_path),
            ],
            check=True,
        )

        # 2. 3-loop horizontal scrolling seam-check MP4 (tiles 2x horizontally and pans across x=0..W)
        fw, fh = frames[0].size
        n = len(frames)
        scroll_dir = tmp_dir / "scroll"
        scroll_dir.mkdir()
        total_scroll_frames = n * 3
        for s in range(total_scroll_frames):
            base = frames[s % n]
            shift_x = int(round((s / float(total_scroll_frames)) * fw)) % fw
            arr = np.roll(np.asarray(base), shift=-shift_x, axis=1)
            Image.fromarray(arr).save(scroll_dir / f"s_{s:03d}.png")

        subprocess.run(
            [
                ffmpeg,
                "-y",
                "-loglevel",
                "error",
                "-framerate",
                f"{fps:.2f}",
                "-start_number",
                "0",
                "-i",
                str(scroll_dir / "s_%03d.png"),
                "-vf",
                f"scale={fw * 2}:{fh * 2}:flags=neighbor",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-crf",
                "16",
                str(mp4_path),
            ],
            check=True,
        )

    return gif_path, mp4_path


def run_pipeline(
    spec: BackdropSpec,
    *,
    comfy_url: str,
    keyframe_override: Path | None = None,
    reuse_keyframe: bool = False,
    reuse_frames: bool = False,
    no_seam_wrap: bool = False,
    update_static: bool = False,
    skip_qa: bool = False,
) -> dict[str, Any]:
    ffmpeg = ensure_ffmpeg()
    raw_dir = RAW_ROOT / spec.id
    raw_dir.mkdir(parents=True, exist_ok=True)
    raw_frames_dir = raw_dir / "raw_frames"

    keyframe_raw_path = raw_dir / "keyframe_raw.png"
    keyframe_wrapped_path = raw_dir / "keyframe_wrapped.png"

    print(f"\n=== [{spec.id}] {spec.title} (layer={spec.layer}) ===", flush=True)

    # Stage 1 & 2: Acquire raw animated frames (either reuse cache or run WARLOCK ComfyUI)
    existing_raw_frames = sorted(raw_frames_dir.glob("frame_*.png")) if raw_frames_dir.exists() else []
    if reuse_frames and existing_raw_frames:
        print(f"[{spec.id}] reusing {len(existing_raw_frames)} cached Wan 2.2 frames from {raw_frames_dir}", flush=True)
        frame_paths = existing_raw_frames
    else:
        client = WarlockComfyClient(comfy_url)
        client.check_health()

        # Stage 1: Keyframe
        if keyframe_override is not None:
            if not keyframe_override.exists():
                raise FileNotFoundError(f"--keyframe not found: {keyframe_override}")
            shutil.copy2(keyframe_override, keyframe_raw_path)
            print(f"[{spec.id}] copied custom keyframe -> {keyframe_raw_path}", flush=True)
        elif reuse_keyframe and keyframe_raw_path.exists():
            print(f"[{spec.id}] reusing cached keyframe {keyframe_raw_path}", flush=True)
        else:
            _, revised = client.generate_qwen_keyframe(
                prompt=spec.prompt,
                width=spec.qwen_width,
                height=spec.qwen_height,
                steps=spec.qwen_steps,
                seed=spec.seed,
                enhance=spec.qwen_enhance,
                out_path=keyframe_raw_path,
            )
            (raw_dir / "revised_prompt.txt").write_text(revised, encoding="utf-8")

        # Pre-wrap keyframe seamlessly horizontally BEFORE Wan 2.2 so left/right borders already match
        with Image.open(keyframe_raw_path) as kf_img:
            kf_rgb = kf_img.convert("RGB")
            if not no_seam_wrap and spec.keyframe_seam_px > 0:
                wrapped = seamless_edge_wrap(kf_rgb, spec.keyframe_seam_px)
            else:
                wrapped = kf_rgb
            wrapped = crop_to_aspect(wrapped, spec.frame_width, spec.frame_height)
            wrapped.save(keyframe_wrapped_path)
        print(f"[{spec.id}] prepared wrapped keyframe {keyframe_wrapped_path} ({wrapped.size})", flush=True)

        # Stage 2: Animate with Wan 2.2 TI2V 5B
        frame_paths = client.animate_wan22_i2v(
            start_image=keyframe_wrapped_path,
            motion_prompt=spec.motion_prompt,
            negative_prompt=spec.negative_prompt,
            out_frames_dir=raw_frames_dir,
            width=spec.wan_width,
            height=spec.wan_height,
            length=spec.wan_length,
            steps=spec.wan_steps,
            cfg=spec.wan_cfg,
            shift=spec.wan_shift,
            seed=spec.motion_seed,
            sampler=spec.wan_sampler,
            scheduler=spec.wan_scheduler,
            lora=spec.wan_lora,
        )

    # Stage 3: Load frames & build seamless forward temporal loop
    raw_arrays: list[np.ndarray] = []
    for fp in frame_paths:
        with Image.open(fp) as im:
            raw_arrays.append(np.asarray(im.convert("RGB"), dtype=np.float32))

    if spec.playback == "Loop":
        looped_arrays = build_seamless_forward_loop(
            raw_arrays,
            trim_start=spec.trim_start,
            loop_frames=spec.loop_frames,
            overlap_frames=spec.overlap_frames,
        )
    else:
        avail = raw_arrays[spec.trim_start :]
        looped_arrays = [a.copy() for a in avail[: spec.loop_frames]]

    # Stage 4: Aspect crop, per-frame horizontal seam lock, target pixel size, readability grade
    seam_pad = 0 if no_seam_wrap else spec.post_seam_px
    processed_frames: list[Image.Image] = []
    for arr in looped_arrays:
        im = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8))
        im = crop_to_aspect(im, spec.frame_width + seam_pad, spec.frame_height)
        im = im.resize((spec.frame_width + seam_pad, spec.frame_height), Image.Resampling.LANCZOS)
        if seam_pad > 0:
            im = seamless_edge_wrap(im, seam_pad)
        im = grade_frame(im, spec.brightness, spec.contrast, spec.saturation)
        processed_frames.append(im)

    # Stage 5: FFmpeg global-palette pixel-art quantization (zero flicker!)
    print(
        f"[{spec.id}] quantizing {len(processed_frames)} frames "
        f"({spec.frame_width}x{spec.frame_height}, colors={spec.colors}, dither={spec.dither}) via FFmpeg...",
        flush=True,
    )
    quantized_frames = quantize_sequence_ffmpeg(
        ffmpeg,
        processed_frames,
        colors=spec.colors,
        dither=spec.dither,
    )

    # Stage 6: Pack GPU spritesheet atlas + emit Bevy .ron manifest
    out_dir = ASSETS_BACKDROPS_ROOT / spec.id
    atlas_name = f"bg_{spec.layer}_anim.png"
    ron_name = f"bg_{spec.layer}_anim.ron"
    atlas_path = out_dir / atlas_name
    ron_path = out_dir / ron_name
    atlas_rel = f"textures/backdrops/{spec.id}/{atlas_name}"

    fw, fh, cols, rows = pack_atlas(
        quantized_frames,
        cols=spec.atlas_cols,
        out_atlas_path=atlas_path,
        colors=spec.colors,
    )
    write_manifest_ron(
        spec,
        fw=fw,
        fh=fh,
        cols=cols,
        rows=rows,
        count=len(quantized_frames),
        out_ron=ron_path,
        atlas_rel=atlas_rel,
    )
    atlas_kb = atlas_path.stat().st_size / 1024.0
    print(
        f"[{spec.id}] wrote {atlas_path.relative_to(ROOT)} "
        f"({fw * cols}x{fh * rows}, {len(quantized_frames)} frames, {atlas_kb:.0f} KB)",
        flush=True,
    )
    print(f"[{spec.id}] wrote {ron_path.relative_to(ROOT)}", flush=True)

    if update_static:
        static_path = out_dir / f"bg_{spec.layer}_static.png"
        quantized_frames[0].save(static_path, optimize=True)
        print(f"[{spec.id}] wrote static fallback {static_path.relative_to(ROOT)}", flush=True)

    # Stage 7: Export QA GIF + seamless horizontal scroll MP4
    gif_path = None
    mp4_path = None
    if not skip_qa:
        gif_path, mp4_path = export_qa_previews(
            ffmpeg,
            quantized_frames,
            backdrop_id=spec.id,
            fps=spec.fps,
        )
        print(
            f"[{spec.id}] QA previews: {gif_path.relative_to(ROOT)} & {mp4_path.relative_to(ROOT)}",
            flush=True,
        )

    # Compute numeric loop & seam continuity checks
    f0 = np.asarray(quantized_frames[0], dtype=np.float32)
    flast = np.asarray(quantized_frames[-1], dtype=np.float32)
    fmid = np.asarray(quantized_frames[len(quantized_frames) // 2], dtype=np.float32)
    loop_seam_mae = float(np.abs(flast - f0).mean())
    motion_range_mae = float(np.abs(fmid - f0).mean())
    horiz_seam_mae = float(np.abs(f0[:, 0, :] - f0[:, -1, :]).mean())
    print(
        f"[{spec.id}] metrics: motion_mae={motion_range_mae:.2f} "
        f"loop_seam_mae={loop_seam_mae:.2f} horiz_seam_mae={horiz_seam_mae:.2f}",
        flush=True,
    )

    return {
        "id": spec.id,
        "atlas_path": str(atlas_path),
        "ron_path": str(ron_path),
        "frames": len(quantized_frames),
        "atlas_kb": round(atlas_kb, 1),
        "motion_mae": round(motion_range_mae, 2),
        "loop_seam_mae": round(loop_seam_mae, 2),
        "horiz_seam_mae": round(horiz_seam_mae, 2),
    }


def append_preset_to_toml(spec: BackdropSpec, config_path: Path = CONFIG_PATH) -> None:
    """Appends a new ad-hoc backdrop preset to `backdrops.toml` for future reproducibility."""
    tint_line = f"tint = {spec.tint}\n" if spec.tint is not None else ""
    block = (
        f"\n[backdrop.{spec.id}]\n"
        f'title = "{spec.title}"\n'
        f"seed = {spec.seed}\n"
        f"motion_seed = {spec.motion_seed}\n"
        f"brightness = {spec.brightness}\n"
        f"contrast = {spec.contrast}\n"
        f"saturation = {spec.saturation}\n"
        f"colors = {spec.colors}\n"
        f'dither = "{spec.dither}"\n'
        f"fps = {spec.fps}\n"
        f"loop_frames = {spec.loop_frames}\n"
        f"{tint_line}"
        f'prompt = """{spec.prompt}"""\n'
        f'motion_prompt = """{spec.motion_prompt}"""\n'
    )
    with config_path.open("a", encoding="utf-8") as fh:
        fh.write(block)
    print(f"[config] saved preset [backdrop.{spec.id}] to {config_path}", flush=True)


def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(
        description="Build seamless animated pixel-art parallax backdrops via WARLOCK Qwen-Image 2.1 + Wan 2.2 + FFmpeg."
    )
    p.add_argument("--config", type=Path, default=CONFIG_PATH, help="Path to backdrops.toml")
    p.add_argument("--list", action="store_true", help="List presets in backdrops.toml and build status")
    p.add_argument("--all", action="store_true", help="Build every preset in backdrops.toml")
    p.add_argument("--id", action="append", help="Backdrop id to build (may be repeated)")
    p.add_argument("--title", type=str, default=None, help="Human title for an ad-hoc backdrop")
    p.add_argument("--prompt", type=str, default=None, help="Qwen-Image 2.1 keyframe prompt override")
    p.add_argument("--motion", type=str, default=None, help="Wan 2.2 motion prompt override")
    p.add_argument("--negative", type=str, default=None, help="Negative prompt override")
    p.add_argument("--layer", choices=["far", "mid", "near"], default=None, help="Parallax layer slot")
    p.add_argument("--keyframe", type=Path, default=None, help="Use an existing local keyframe PNG (skips Qwen 2.1)")
    p.add_argument("--reuse-keyframe", action="store_true", help="Reuse cached raw_assets/backdrops/<id>/keyframe_raw.png")
    p.add_argument("--reuse-frames", action="store_true", help="Reuse cached Wan 2.2 frames and re-run FFmpeg/pack only")
    p.add_argument("--seed", type=int, default=None, help="Qwen-Image 2.1 seed override")
    p.add_argument("--motion-seed", type=int, default=None, help="Wan 2.2 seed override")
    p.add_argument("--enhance", action="store_true", help="Enable WARLOCK LLM prompt enhancer on Qwen-Image 2.1")
    p.add_argument("--lora", type=str, default=None, help="Wan 2.2 LoRA override: none | fastwan | turbo")
    p.add_argument("--frames", type=int, default=None, help="Output loop frame count override")
    p.add_argument("--overlap", type=int, default=None, help="Temporal crossfade overlap frames override")
    p.add_argument("--fps", type=float, default=None, help="Playback FPS override")
    p.add_argument("--colors", type=int, default=None, help="Global pixel-art palette color count override")
    p.add_argument("--dither", type=str, default=None, help="FFmpeg paletteuse dither (e.g. none, bayer:bayer_scale=4)")
    p.add_argument("--brightness", type=float, default=None, help="Readability brightness multiplier override")
    p.add_argument("--contrast", type=float, default=None, help="Readability contrast multiplier override")
    p.add_argument("--saturation", type=float, default=None, help="Readability saturation multiplier override")
    p.add_argument("--frame-size", type=str, default=None, help="Per-frame pixel dimensions WxH (e.g. 640x360 or 320x180)")
    p.add_argument("--cols", type=int, default=None, help="Atlas grid column count override")
    p.add_argument("--no-seam-wrap", action="store_true", help="Disable horizontal seamless edge crossfade")
    p.add_argument("--update-static", action="store_true", help="Also write frame 0 as bg_<layer>_static.png")
    p.add_argument("--skip-qa", action="store_true", help="Skip generating GIF/MP4 previews")
    p.add_argument("--save-preset", action="store_true", help="Append ad-hoc backdrop to backdrops.toml")
    p.add_argument("--comfy-url", type=str, default=DEFAULT_COMFY_URL, help="WARLOCK ComfyUI base URL")
    return p.parse_args()


def main() -> None:
    args = parse_args()
    defaults, specs = load_config(args.config)

    if args.list:
        print(f"Configured backdrops in {args.config.relative_to(ROOT)}:")
        for bid, spec in specs.items():
            ron = ASSETS_BACKDROPS_ROOT / bid / f"bg_{spec.layer}_anim.ron"
            atlas = ASSETS_BACKDROPS_ROOT / bid / f"bg_{spec.layer}_anim.png"
            status = (
                f"BUILT ({atlas.stat().st_size / 1024:.0f} KB)"
                if ron.exists() and atlas.exists()
                else "not built"
            )
            print(f"  - {bid:<14} [{spec.layer}]  {status:<20}  {spec.title}")
        return

    targets: list[BackdropSpec] = []
    if args.all:
        targets = list(specs.values())
    elif args.id:
        for bid in args.id:
            if bid in specs:
                targets.append(specs[bid])
            else:
                if not args.prompt and not args.keyframe and not args.reuse_frames:
                    raise SystemExit(
                        f"Backdrop '{bid}' is not in {args.config}. "
                        "Pass --prompt and --motion (or --keyframe) to create a new backdrop."
                    )
                merged = dict(defaults)
                merged["id"] = bid
                merged["title"] = args.title or bid.replace("_", " ").title()
                merged["prompt"] = args.prompt or ""
                merged["motion_prompt"] = args.motion or (
                    "Static locked-off camera, zero pan, zero zoom. Subtle continuous ambient motion."
                )
                targets.append(
                    BackdropSpec(**{k: v for k, v in merged.items() if k in BackdropSpec.__dataclass_fields__})
                )
    else:
        raise SystemExit("Pass --list, --all, or --id <name>. See --help for examples.")

    for spec in targets:
        if args.prompt is not None:
            spec.prompt = args.prompt
        if args.motion is not None:
            spec.motion_prompt = args.motion
        if args.negative is not None:
            spec.negative_prompt = args.negative
        if args.layer is not None:
            spec.layer = args.layer
        if args.seed is not None:
            spec.seed = args.seed
        if args.motion_seed is not None:
            spec.motion_seed = args.motion_seed
        if args.enhance:
            spec.qwen_enhance = True
        if args.lora is not None:
            spec.wan_lora = args.lora
        if args.frames is not None:
            spec.loop_frames = args.frames
        if args.overlap is not None:
            spec.overlap_frames = args.overlap
        if args.fps is not None:
            spec.fps = args.fps
        if args.colors is not None:
            spec.colors = args.colors
        if args.dither is not None:
            spec.dither = args.dither
        if args.brightness is not None:
            spec.brightness = args.brightness
        if args.contrast is not None:
            spec.contrast = args.contrast
        if args.saturation is not None:
            spec.saturation = args.saturation
        if args.cols is not None:
            spec.atlas_cols = args.cols
        if args.frame_size is not None:
            fw_s, fh_s = args.frame_size.lower().split("x")
            spec.frame_width, spec.frame_height = int(fw_s), int(fh_s)

        run_pipeline(
            spec,
            comfy_url=args.comfy_url,
            keyframe_override=args.keyframe,
            reuse_keyframe=args.reuse_keyframe,
            reuse_frames=args.reuse_frames,
            no_seam_wrap=args.no_seam_wrap,
            update_static=args.update_static,
            skip_qa=args.skip_qa,
        )

        if args.save_preset and spec.id not in specs:
            append_preset_to_toml(spec, args.config)


if __name__ == "__main__":
    main()
