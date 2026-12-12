# Animated Parallax Backdrop Pipeline (`tools/bg_pipeline/`)

Generates seamless, loopable, pixel-art animated parallax backgrounds for **VELOCITY // BREAKER**
entirely on the local homelab — **zero cloud cost, zero Rust edits needed for future levels**.

## How it works

```text
1. Keyframe     WARLOCK ComfyUI (Qwen-Image 2.1 UC, 1408×704, 20 steps)
                  └─ edge-crossfade seamless wrap → 1248×704 (exact 16:9, center landmark untouched)
2. Animation    WARLOCK ComfyUI (Base Wan 2.2 TI2V 5B, 768×448 × 49 lossless PNG frames)
                  └─ automatic /free VRAM handoff between Qwen 2.1 and Wan 2.2 on the RTX 3060
3. Loop + Wrap  Python/NumPy forward temporal overlap crossfade + per-frame horizontal seam lock
                  └─ directional motion (lava, snow, clouds, vortices) flows continuously forward
4. Pixel-Art    FFmpeg 2-pass global palettegen + paletteuse (one shared palette → zero flicker)
5. Export       Packed 8-bit PNG atlas + AnimatedBackdropManifest (.ron) in assets/textures/backdrops/<id>/
                  └─ plus looping GIF & horizontal scroll-seam QA MP4 in raw_assets/showcases/
```

## Quick Start

Make sure ComfyUI is running on WARLOCK (`http://192.168.1.151:8188`).

```bash
# Check configured level backdrops and build status
python3 tools/bg_pipeline/build_animated_bg.py --list

# Build one backdrop from backdrops.toml
python3 tools/bg_pipeline/build_animated_bg.py --id cryo

# Build every campaign backdrop
python3 tools/bg_pipeline/build_animated_bg.py --all
```

## Adding an Animated Background for a Future Level

### Option A: Add a preset to `backdrops.toml` (recommended)

1. Add a `[backdrop.<new_id>]` block to `tools/bg_pipeline/backdrops.toml` (copy any existing block
   and edit `prompt`, `motion_prompt`, `brightness`, `colors`, and `tint`).
2. Run:
   ```bash
   python3 tools/bg_pipeline/build_animated_bg.py --id <new_id>
   ```
3. Point the zone or act at it in `assets/stages/stages.ron`:
   ```ron
   backdrop: Some("<new_id>"),
   ```
4. Inspect `raw_assets/showcases/bg_<new_id>_preview.gif` and `bg_<new_id>_scroll_test.mp4`, then
   run `cargo test` (which automatically validates every shipped manifest and atlas path).

### Option B: One-liner for quick prototyping

```bash
python3 tools/bg_pipeline/build_animated_bg.py \
  --id final_fortress \
  --prompt "2D side-scrolling pixel art background of a colossal orbital citadel in crimson lightning..." \
  --motion "Static locked-off camera, drifting storm clouds and pulsing reactor vents..." \
  --save-preset
```

## Fast Iteration (No GPU Re-Runs)

All intermediate keyframes and lossless Wan 2.2 frames are cached under `raw_assets/backdrops/<id>/`
(gitignored).

- **Re-grade, re-quantize, or change FPS/loop length in <2 seconds:**
  ```bash
  python3 tools/bg_pipeline/build_animated_bg.py --id foundry --reuse-frames \
    --brightness 0.68 --contrast 1.18 --colors 48 --fps 12
  ```
- **Re-animate an approved keyframe with a new motion prompt or seed:**
  ```bash
  python3 tools/bg_pipeline/build_animated_bg.py --id aegis --reuse-keyframe \
    --motion-seed 99999
  ```
- **Animate an existing hand-painted or previously generated PNG:**
  ```bash
  python3 tools/bg_pipeline/build_animated_bg.py --id foundry \
    --keyframe assets/textures/foundry/foundry_bg_far.png
  ```

## Engine Integration

Bevy loads `assets/textures/backdrops/<backdrop_id>/bg_<layer>_anim.ron` (`far`, `mid`, or `near`)
automatically on stage start and switch (`src/rendering/animated_backdrop.rs`). If an animated
manifest is not present for a layer, the engine falls back cleanly to the stage's static `bg_*.png`.
