"""WARLOCK ComfyUI client for the VELOCITY // BREAKER animated backdrop pipeline.

Supports:
  1. Keyframe generation via WARLOCK's Qwen-Image 2.1 Uncensored endpoint
     (`POST /v1/images/generations`), with automatic VRAM handoff (`POST /free`).
  2. Locked-camera ambient animation via WARLOCK's Wan 2.2 TI2V 5B workflow
     (`Wan22ImageToVideoLatent` + `wan2.2_ti2v_5B_fp16.safetensors`), returning
     lossless PNG frames via `PreviewImage` so nothing piles up on WARLOCK's D: drive.
"""

from __future__ import annotations

import base64
import json
import mimetypes
import os
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from pathlib import Path
from typing import Any

DEFAULT_COMFY_URL = os.environ.get("WARLOCK_COMFY_URL", "http://192.168.1.151:8188")

WAN_LORAS: dict[str, str] = {
    "fastwan": "Wan2_2_5B_FastWanFullAttn_lora_rank_128_bf16.safetensors",
    "turbo": "Wan22_TI2V_5B_Turbo_lora_rank_64_fp16.safetensors",
}


class WarlockComfyClient:
    """Thin stdlib-only HTTP client for WARLOCK's ComfyUI instance."""

    def __init__(self, base_url: str = DEFAULT_COMFY_URL) -> None:
        self.base_url = base_url.rstrip("/")

    def _get_json(self, path: str, timeout: int = 20) -> Any:
        with urllib.request.urlopen(f"{self.base_url}{path}", timeout=timeout) as resp:
            return json.loads(resp.read().decode("utf-8"))

    def _post_json(self, path: str, payload: dict[str, Any], timeout: int = 60) -> Any:
        req = urllib.request.Request(
            f"{self.base_url}{path}",
            data=json.dumps(payload).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        try:
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                raw = resp.read().decode("utf-8")
                return json.loads(raw) if raw.strip() else {}
        except urllib.error.HTTPError as exc:
            detail = exc.read().decode("utf-8", "replace")[:800]
            raise RuntimeError(f"WARLOCK ComfyUI HTTP {exc.code} on {path}: {detail}") from exc

    def check_health(self) -> dict[str, Any]:
        """Verifies WARLOCK ComfyUI is reachable and returns `/system_stats`."""
        try:
            return self._get_json("/system_stats", timeout=10)
        except Exception as exc:
            raise RuntimeError(
                f"Cannot reach WARLOCK ComfyUI at {self.base_url}. "
                "Start ComfyUI on WARLOCK (Stability Matrix -> ComfyUI -> Launch) and retry."
            ) from exc

    def free_vram(self) -> None:
        """Unloads cached ComfyUI models so Qwen-Image 2.1 and Wan 2.2 swap cleanly on 12 GB VRAM."""
        self._post_json("/free", {"unload_models": True, "free_memory": True}, timeout=30)
        time.sleep(1.2)

    def upload_image(self, image_path: Path, remote_name: str | None = None) -> str:
        """Uploads a local PNG/JPG to ComfyUI's input directory and returns the stored filename."""
        fname = remote_name or image_path.name
        ctype = mimetypes.guess_type(fname)[0] or "image/png"
        boundary = uuid.uuid4().hex
        body = (
            f"--{boundary}\r\n"
            f'Content-Disposition: form-data; name="image"; filename="{fname}"\r\n'
            f"Content-Type: {ctype}\r\n\r\n"
        ).encode("utf-8") + image_path.read_bytes() + (
            f"\r\n--{boundary}\r\n"
            f'Content-Disposition: form-data; name="overwrite"\r\n\r\ntrue\r\n'
            f"--{boundary}--\r\n"
        ).encode("utf-8")

        req = urllib.request.Request(
            f"{self.base_url}/upload/image",
            data=body,
            headers={"Content-Type": f"multipart/form-data; boundary={boundary}"},
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=30) as resp:
            return json.loads(resp.read().decode("utf-8"))["name"]

    def generate_qwen_keyframe(
        self,
        *,
        prompt: str,
        width: int = 1408,
        height: int = 704,
        steps: int = 20,
        seed: int = 2085,
        cfg: float = 1.0,
        negative_prompt: str = "",
        enhance: bool = False,
        out_path: Path,
        timeout: int = 600,
    ) -> tuple[Path, str]:
        """Generates a 16:9 keyframe using Qwen-Image 2.1 UC on WARLOCK."""
        self.free_vram()
        t0 = time.time()
        print(
            f"[warlock:qwen2.1] generating {width}x{height} keyframe "
            f"(steps={steps}, seed={seed}, enhance={enhance})...",
            flush=True,
        )
        payload: dict[str, Any] = {
            "prompt": prompt,
            "size": f"{width}x{height}",
            "steps": steps,
            "seed": seed,
            "cfg": cfg,
            "enhance": enhance,
            "output_format": "png",
            "response_format": "b64_json",
        }
        if negative_prompt:
            payload["negative_prompt"] = negative_prompt

        resp = self._post_json("/v1/images/generations", payload, timeout=timeout)
        entry = resp["data"][0]
        raw_png = base64.b64decode(entry["b64_json"])
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_bytes(raw_png)
        revised = entry.get("revised_prompt", prompt)
        print(f"[warlock:qwen2.1] saved {out_path} in {time.time() - t0:.1f}s", flush=True)
        return out_path, revised

    def animate_wan22_i2v(
        self,
        *,
        start_image: Path,
        motion_prompt: str,
        negative_prompt: str,
        out_frames_dir: Path,
        width: int = 768,
        height: int = 448,
        length: int = 49,
        steps: int = 16,
        cfg: float = 5.0,
        shift: float = 8.0,
        seed: int = 2085,
        sampler: str = "uni_pc",
        scheduler: str = "simple",
        lora: str = "none",
        lora_strength: float = 1.0,
        timeout: int = 900,
    ) -> list[Path]:
        """Animates `start_image` with Wan 2.2 TI2V 5B on WARLOCK and downloads lossless PNG frames."""
        # Wan 2.2 VAE requires spatial dims divisible by 32 and temporal length = 4*k + 1.
        width = max(256, round(width / 32) * 32)
        height = max(256, round(height / 32) * 32)
        length = max(9, ((length - 1) // 4) * 4 + 1)

        self.free_vram()
        remote_name = f"vreaker_bg_{start_image.stem}.png"
        uploaded = self.upload_image(start_image, remote_name)

        graph: dict[str, Any] = {
            "1": {
                "class_type": "UNETLoader",
                "inputs": {
                    "unet_name": "wan2.2_ti2v_5B_fp16.safetensors",
                    "weight_dtype": "default",
                },
            },
            "4": {
                "class_type": "CLIPLoader",
                "inputs": {
                    "clip_name": "umt5_xxl_fp8_e4m3fn_scaled.safetensors",
                    "type": "wan",
                    "device": "default",
                },
            },
            "5": {
                "class_type": "VAELoader",
                "inputs": {
                    "vae_name": "wan2.2_vae.safetensors",
                },
            },
            "6": {
                "class_type": "CLIPTextEncode",
                "inputs": {
                    "clip": ["4", 0],
                    "text": motion_prompt,
                },
            },
            "7": {
                "class_type": "CLIPTextEncode",
                "inputs": {
                    "clip": ["4", 0],
                    "text": negative_prompt,
                },
            },
            "8": {
                "class_type": "LoadImage",
                "inputs": {
                    "image": uploaded,
                },
            },
            "9": {
                "class_type": "Wan22ImageToVideoLatent",
                "inputs": {
                    "vae": ["5", 0],
                    "width": width,
                    "height": height,
                    "length": length,
                    "batch_size": 1,
                    "start_image": ["8", 0],
                },
            },
            "11": {
                "class_type": "VAEDecode",
                "inputs": {
                    "samples": ["10", 0],
                    "vae": ["5", 0],
                },
            },
            "12": {
                "class_type": "PreviewImage",
                "inputs": {
                    "images": ["11", 0],
                },
            },
        }

        model_ref: list[Any] = ["1", 0]
        if lora and lora != "none":
            lora_file = WAN_LORAS.get(lora, lora)
            graph["2"] = {
                "class_type": "LoraLoaderModelOnly",
                "inputs": {
                    "model": model_ref,
                    "lora_name": lora_file,
                    "strength_model": lora_strength,
                },
            }
            model_ref = ["2", 0]

        graph["3"] = {
            "class_type": "ModelSamplingSD3",
            "inputs": {
                "model": model_ref,
                "shift": shift,
            },
        }
        graph["10"] = {
            "class_type": "KSampler",
            "inputs": {
                "model": ["3", 0],
                "positive": ["6", 0],
                "negative": ["7", 0],
                "latent_image": ["9", 0],
                "seed": seed,
                "steps": steps,
                "cfg": cfg,
                "sampler_name": sampler,
                "scheduler": scheduler,
                "denoise": 1.0,
            },
        }

        t0 = time.time()
        print(
            f"[warlock:wan2.2] animating {width}x{height} x {length} frames "
            f"(steps={steps}, cfg={cfg}, shift={shift}, lora={lora}, seed={seed})...",
            flush=True,
        )
        queued = self._post_json(
            "/prompt",
            {"prompt": graph, "client_id": f"vreaker-bg-{uuid.uuid4().hex[:8]}"},
            timeout=30,
        )
        prompt_id = queued["prompt_id"]
        print(f"[warlock:wan2.2] queued prompt_id={prompt_id}", flush=True)

        while time.time() - t0 < timeout:
            hist = self._get_json(f"/history/{prompt_id}", timeout=20)
            if prompt_id in hist:
                entry = hist[prompt_id]
                status = entry.get("status", {})
                if status.get("status_str") != "success":
                    raise RuntimeError(f"Wan 2.2 ComfyUI error: {json.dumps(status, indent=2)}")
                images = entry["outputs"]["12"]["images"]
                out_frames_dir.mkdir(parents=True, exist_ok=True)
                for old in out_frames_dir.glob("frame_*.png"):
                    old.unlink()
                saved: list[Path] = []
                for idx, info in enumerate(images):
                    qs = urllib.parse.urlencode(
                        {
                            "filename": info["filename"],
                            "subfolder": info.get("subfolder", ""),
                            "type": info.get("type", "temp"),
                        }
                    )
                    with urllib.request.urlopen(f"{self.base_url}/view?{qs}", timeout=30) as ir:
                        dest = out_frames_dir / f"frame_{idx:03d}.png"
                        dest.write_bytes(ir.read())
                        saved.append(dest)
                print(
                    f"[warlock:wan2.2] downloaded {len(saved)} lossless frames "
                    f"in {time.time() - t0:.1f}s",
                    flush=True,
                )
                return saved
            time.sleep(2.0)

        raise TimeoutError(f"Timed out after {timeout}s waiting for Wan 2.2 prompt {prompt_id}")
