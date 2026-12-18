#!/usr/bin/env python3
"""
Synthesizes looping high-energy placeholder cyber-rock BGM for Stage 3 (*THE ORBITAL SPIRE*)
and **DIRECTORATE ACE: VEX-9**, encoded cleanly via `ffmpeg` to OGG Vorbis:
  - `assets/audio/music/stage3_theme.ogg` (166 BPM E-minor soaring storm synthwave rock)
  - `assets/audio/music/boss3_theme.ogg`  (180 BPM G-minor hyper-speed cyber-rival DnB rock)

Drop in Suno OGGs with those exact filenames at any time to seamlessly replace these tracks.
"""

from __future__ import annotations

import math
import subprocess
import tempfile
import wave
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
MUSIC_DIR = ROOT / "assets" / "audio" / "music"
SR = 44_100


def midi_to_hz(m: float) -> float:
    return 440.0 * (2.0 ** ((m - 69.0) / 12.0))


def write_ogg(stem: str, stereo: np.ndarray) -> None:
    MUSIC_DIR.mkdir(parents=True, exist_ok=True)
    x = np.tanh(stereo * 1.05)
    peak = float(np.max(np.abs(x))) if x.size else 1.0
    if peak > 1e-5:
        x = x * (0.88 / peak)
    pcm = np.clip(x * 32767.0, -32768.0, 32767.0).astype(np.int16)
    with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as tf:
        wav_path = Path(tf.name)
    try:
        with wave.open(str(wav_path), "wb") as wf:
            wf.setnchannels(2)
            wf.setsampwidth(2)
            wf.setframerate(SR)
            wf.writeframes(pcm.tobytes())
        ogg_path = MUSIC_DIR / f"{stem}.ogg"
        subprocess.run(
            ["ffmpeg", "-y", "-loglevel", "error", "-i", str(wav_path), "-c:a", "libvorbis", "-q:a", "5", str(ogg_path)],
            check=True,
        )
        print(f"  [BGM] {ogg_path.name} ({len(stereo)/SR:.2f}s stereo OGG)")
    finally:
        wav_path.unlink(missing_ok=True)


def synth_track(
    bpm: float,
    bars: int,
    bass_prog: list[int],
    arp_notes: list[list[int]],
    lead_melody: list[tuple[int, int, int]],
    seed: int,
    dnb_breaks: bool = False,
) -> np.ndarray:
    step_sec = 60.0 / bpm / 4.0
    total_steps = bars * 16
    total_samples = int(round(total_steps * step_sec * SR))
    left = np.zeros(total_samples, dtype=np.float64)
    right = np.zeros(total_samples, dtype=np.float64)
    rng = np.random.default_rng(seed)

    def add_seg(start_s: float, sig_l: np.ndarray, sig_r: np.ndarray) -> None:
        i0 = int(round(start_s * SR))
        n = min(len(sig_l), total_samples - i0)
        if i0 >= 0 and n > 0:
            left[i0 : i0 + n] += sig_l[:n]
            right[i0 : i0 + n] += sig_r[:n]

    kick_steps = (0, 10) if dnb_breaks else (0, 3, 6, 8, 14)
    snare_steps = (4, 12, 15) if dnb_breaks else (4, 12)

    for step in range(total_steps):
        t0 = step * step_sec
        in_bar = step % 16
        if in_bar in kick_steps:
            n = int(SR * 0.13)
            u = np.linspace(0.0, 1.0, n)
            ph = np.cumsum(2.0 * math.pi * (160.0 * np.exp(-u * 7.2) + 48.0) / SR)
            k = np.sin(ph) * np.exp(-u * 7.5) * 0.66
            add_seg(t0, k, k)
        if in_bar in snare_steps:
            n = int(SR * 0.15)
            u = np.linspace(0.0, 1.0, n)
            vel = 0.65 if in_bar == 15 else 1.0
            noise = rng.standard_normal(n) * np.exp(-u * 11.0) * 0.36 * vel
            body = np.sin(2.0 * math.pi * 215.0 * u * 0.15) * np.exp(-u * 16.0) * 0.32 * vel
            s = noise + body
            add_seg(t0, s * 0.94, s * 1.06)
        hat_dur = 0.065 if in_bar % 4 == 2 else 0.026
        n = int(SR * hat_dur)
        u = np.linspace(0.0, 1.0, n)
        h_raw = rng.standard_normal(n)
        h_hp = np.diff(h_raw, prepend=0.0) * np.exp(-u * 13.0) * (0.15 if in_bar % 2 == 0 else 0.09)
        pan_l = 0.82 if in_bar % 2 == 0 else 1.18
        add_seg(t0, h_hp * pan_l, h_hp * (2.0 - pan_l))

    # Aggressive distorted synth bass
    for step in range(total_steps):
        bar = (step // 16) % len(bass_prog)
        root = bass_prog[bar]
        note = root + (12 if step % 4 == 3 else 0)
        f = midi_to_hz(note)
        n = int(SR * step_sec * 0.96)
        st = np.linspace(0.0, n / SR, n)
        saw = (
            0.58 * np.sin(2 * math.pi * f * st)
            + 0.32 * np.sin(2 * math.pi * 2 * f * st)
            + 0.22 * np.sin(2 * math.pi * 3 * f * st)
            + 0.14 * np.sin(2 * math.pi * 4 * f * st)
        )
        drive = np.tanh(saw * (2.2 if dnb_breaks else 1.6))
        env = np.exp(-st * 10.5) * (1.0 - np.exp(-st * 240.0))
        b = drive * env * 0.34
        add_seg(step * step_sec, b, b)

    # Dazzling electric-violet arpeggios
    for step in range(total_steps):
        bar = (step // 16) % len(arp_notes)
        chord = arp_notes[bar]
        midi = chord[step % len(chord)]
        f = midi_to_hz(midi)
        n = int(SR * step_sec * 1.25)
        st = np.linspace(0.0, n / SR, n)
        sq = np.tanh((np.sin(2 * math.pi * f * st) + 0.5 * np.sin(6 * math.pi * f * st)) * 2.0)
        env = np.exp(-st * 11.0) * (1.0 - np.exp(-st * 260.0))
        sig = sq * env * 0.15
        pan = 0.5 + 0.40 * math.cos(step * 0.85)
        add_seg(step * step_sec, sig * (1.0 - pan), sig * pan)

    # Soaring overdriven electric guitar lead
    for start_step, dur_steps, midi in lead_melody:
        if start_step >= total_steps:
            continue
        f = midi_to_hz(midi)
        n = int(SR * step_sec * dur_steps * 0.96)
        st = np.linspace(0.0, n / SR, n)
        vib = 1.0 + 0.010 * np.sin(2 * math.pi * 6.4 * st) * np.clip(st * 5.0, 0.0, 1.0)
        ph = np.cumsum(2.0 * math.pi * f * vib / SR)
        lead = np.tanh((0.65 * np.sin(ph) + 0.42 * np.sin(ph * 2.0) + 0.25 * np.sin(ph * 3.0)) * 2.1)
        env = (1.0 - np.exp(-st * 180.0)) * np.exp(-st * 1.9)
        sig = lead * env * 0.23
        add_seg(start_step * step_sec, sig * 0.92, sig * 1.08)

    delay = int(SR * step_sec * 3.0)
    if delay < total_samples:
        left[delay:] += right[:-delay] * 0.22
        right[delay:] += left[:-delay] * 0.22

    return np.stack([left, right], axis=1)


def main() -> None:
    print("Synthesizing Stage 3 Orbital Spire (166 BPM) & Vex-9 Rival Duel (180 BPM) BGM...")
    s3_bass = [40, 40, 36, 38, 40, 43, 36, 38]  # Em -> C -> D -> Em -> G -> C -> D
    s3_arps = [
        [64, 67, 71, 76], [64, 67, 71, 74], [60, 64, 67, 72], [62, 66, 69, 74],
        [64, 67, 71, 76], [67, 71, 74, 79], [60, 64, 67, 72], [62, 66, 69, 76],
    ]
    s3_lead = [
        (0, 3, 76), (3, 3, 79), (6, 2, 78), (8, 4, 76), (12, 4, 74),
        (16, 3, 71), (19, 3, 76), (22, 2, 78), (24, 6, 79), (30, 2, 78),
        (32, 3, 76), (35, 3, 72), (38, 2, 74), (40, 4, 76), (44, 4, 78),
        (48, 3, 81), (51, 3, 79), (54, 2, 78), (56, 8, 74),
        (64, 3, 76), (67, 3, 79), (70, 2, 83), (72, 4, 81), (76, 4, 79),
        (80, 3, 78), (83, 3, 76), (86, 2, 74), (88, 6, 76), (94, 2, 78),
        (96, 3, 81), (99, 3, 79), (102, 2, 76), (104, 4, 72), (108, 4, 76),
        (112, 4, 78), (116, 4, 81), (120, 4, 78), (124, 4, 74),
    ]
    write_ogg("stage3_theme", synth_track(166.0, 8, s3_bass, s3_arps, s3_lead, seed=3085, dnb_breaks=False))

    b3_bass = [43, 43, 39, 41, 43, 46, 39, 42]  # Gm -> Eb -> F -> Gm -> Bb -> Eb -> F#dim
    b3_arps = [
        [67, 70, 74, 79], [67, 70, 74, 77], [63, 67, 70, 75], [65, 69, 72, 77],
        [67, 70, 74, 79], [70, 74, 77, 82], [63, 67, 70, 75], [62, 66, 69, 74],
    ]
    b3_lead = [
        (0, 2, 79), (2, 2, 77), (4, 2, 74), (6, 2, 77), (8, 4, 79), (12, 4, 82),
        (16, 2, 81), (18, 2, 79), (20, 2, 77), (22, 2, 74), (24, 6, 75), (30, 2, 77),
        (32, 2, 79), (34, 2, 82), (36, 2, 84), (38, 2, 82), (40, 4, 79), (44, 4, 77),
        (48, 2, 75), (50, 2, 77), (52, 4, 79), (56, 8, 74),
        (64, 2, 79), (66, 2, 82), (68, 2, 84), (70, 2, 86), (72, 4, 82), (76, 4, 79),
        (80, 2, 81), (82, 2, 79), (84, 2, 77), (86, 2, 75), (88, 4, 77), (92, 4, 79),
        (96, 2, 75), (98, 2, 79), (100, 4, 82), (104, 4, 79), (108, 4, 75),
        (112, 3, 74), (115, 3, 78), (118, 2, 81), (120, 8, 86),
    ]
    write_ogg("boss3_theme", synth_track(180.0, 8, b3_bass, b3_arps, b3_lead, seed=3086, dnb_breaks=True))


if __name__ == "__main__":
    main()
