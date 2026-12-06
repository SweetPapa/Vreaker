#!/usr/bin/env python3
"""
Synthesizes looping placeholder soundtrack tracks for Stage 4 (*AEGIS PRIME — THE TEMPORAL FRACTURE*),
Final Boss **THE ARCHITECT** (Phases 1–2 & Phase 3 Climax), and the **True Ending** epilogue:
  - `assets/audio/music/stage4_theme.ogg`       (162 BPM D-minor Baroque-Cyber Rock: harpsichord + metal guitar)
  - `assets/audio/music/boss4_theme.ogg`        (172 BPM C-minor Sovereign Order: orchestral brass + cyber-metal)
  - `assets/audio/music/boss4_climax_theme.ogg` (188 BPM C-minor -> D-major Overdrive Finale anthem)
  - `assets/audio/music/ending_theme.ogg`       (96 BPM G-major bittersweet acoustic folk + glowing synth homecoming)

Drop in Suno OGGs with those exact filenames at any time to seamlessly replace these placeholders.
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
    x = np.tanh(stereo * 1.04)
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


def synth_action_track(
    bpm: float,
    bars: int,
    bass_prog: list[int],
    arp_notes: list[list[int]],
    lead_melody: list[tuple[int, int, int]],
    seed: int,
    harpsichord_arp: bool = False,
    double_kick: bool = False,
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

    kick_steps = (0, 2, 6, 8, 10, 14) if double_kick else (0, 3, 6, 8, 14)
    snare_steps = (4, 12)

    for step in range(total_steps):
        t0 = step * step_sec
        in_bar = step % 16
        if in_bar in kick_steps:
            n = int(SR * 0.12)
            u = np.linspace(0.0, 1.0, n)
            ph = np.cumsum(2.0 * math.pi * (165.0 * np.exp(-u * 7.6) + 46.0) / SR)
            k = np.sin(ph) * np.exp(-u * 7.8) * 0.64
            add_seg(t0, k, k)
        if in_bar in snare_steps:
            n = int(SR * 0.16)
            u = np.linspace(0.0, 1.0, n)
            noise = rng.standard_normal(n) * np.exp(-u * 10.5) * 0.36
            body = np.sin(2.0 * math.pi * 210.0 * u * 0.16) * np.exp(-u * 15.0) * 0.34
            s = noise + body
            add_seg(t0, s * 0.94, s * 1.06)
        n = int(SR * (0.06 if in_bar % 4 == 2 else 0.025))
        u = np.linspace(0.0, 1.0, n)
        h_raw = rng.standard_normal(n)
        h_hp = np.diff(h_raw, prepend=0.0) * np.exp(-u * 13.0) * (0.14 if in_bar % 2 == 0 else 0.08)
        pan_l = 0.80 if in_bar % 2 == 0 else 1.20
        add_seg(t0, h_hp * pan_l, h_hp * (2.0 - pan_l))

    # Driving bass & orchestral brass/organ pad
    for step in range(total_steps):
        bar = (step // 16) % len(bass_prog)
        root = bass_prog[bar]
        note = root + (12 if step % 4 == 3 else 0)
        f = midi_to_hz(note)
        n = int(SR * step_sec * 0.96)
        st = np.linspace(0.0, n / SR, n)
        saw = (
            0.55 * np.sin(2 * math.pi * f * st)
            + 0.34 * np.sin(2 * math.pi * 2 * f * st)
            + 0.24 * np.sin(2 * math.pi * 3 * f * st)
            + 0.16 * np.sin(2 * math.pi * 4 * f * st)
        )
        b = np.tanh(saw * 2.0) * np.exp(-st * 9.5) * (1.0 - np.exp(-st * 220.0)) * 0.32
        add_seg(step * step_sec, b, b)

    # Baroque harpsichord OR symphonic choir-synth arpeggio
    for step in range(total_steps):
        bar = (step // 16) % len(arp_notes)
        chord = arp_notes[bar]
        midi = chord[step % len(chord)]
        f = midi_to_hz(midi)
        n = int(SR * step_sec * (1.45 if harpsichord_arp else 1.25))
        st = np.linspace(0.0, n / SR, n)
        if harpsichord_arp:
            sig_raw = (
                0.55 * np.sin(2 * math.pi * f * st)
                + 0.48 * np.sin(2 * math.pi * 2 * f * st)
                + 0.36 * np.sin(2 * math.pi * 3 * f * st)
                + 0.25 * np.sin(2 * math.pi * 5 * f * st)
            )
            env = np.exp(-st * 13.5) * (1.0 - np.exp(-st * 500.0))
            sig = np.tanh(sig_raw * 1.4) * env * 0.17
        else:
            sig_raw = np.sin(2 * math.pi * f * st) + 0.52 * np.sin(6 * math.pi * f * st)
            env = np.exp(-st * 10.5) * (1.0 - np.exp(-st * 240.0))
            sig = np.tanh(sig_raw * 1.9) * env * 0.16
        pan = 0.5 + 0.38 * math.sin(step * 0.78)
        add_seg(step * step_sec, sig * (1.0 - pan), sig * pan)

    # Heroic electric guitar / brass lead
    for start_step, dur_steps, midi in lead_melody:
        if start_step >= total_steps:
            continue
        f = midi_to_hz(midi)
        n = int(SR * step_sec * dur_steps * 0.96)
        st = np.linspace(0.0, n / SR, n)
        vib = 1.0 + 0.011 * np.sin(2 * math.pi * 6.0 * st) * np.clip(st * 4.5, 0.0, 1.0)
        ph = np.cumsum(2.0 * math.pi * f * vib / SR)
        lead = np.tanh((0.64 * np.sin(ph) + 0.44 * np.sin(ph * 2.0) + 0.28 * np.sin(ph * 3.0)) * 2.1)
        env = (1.0 - np.exp(-st * 180.0)) * np.exp(-st * 1.7)
        sig = lead * env * 0.24
        add_seg(start_step * step_sec, sig * 0.92, sig * 1.08)

    delay = int(SR * step_sec * 3.0)
    if delay < total_samples:
        left[delay:] += right[:-delay] * 0.24
        right[delay:] += left[:-delay] * 0.24

    return np.stack([left, right], axis=1)


def synth_ending_theme() -> np.ndarray:
    """96 BPM G-major bittersweet 1700s acoustic guitar & warm sunrise string/synth pad."""
    bpm = 96.0
    step_sec = 60.0 / bpm / 4.0
    bars = 8
    total_steps = bars * 16
    total_samples = int(round(total_steps * step_sec * SR))
    left = np.zeros(total_samples, dtype=np.float64)
    right = np.zeros(total_samples, dtype=np.float64)

    def add_seg(start_s: float, sig_l: np.ndarray, sig_r: np.ndarray) -> None:
        i0 = int(round(start_s * SR))
        n = min(len(sig_l), total_samples - i0)
        if i0 >= 0 and n > 0:
            left[i0 : i0 + n] += sig_l[:n]
            right[i0 : i0 + n] += sig_r[:n]

    # G -> D/F# -> Em7 -> Cmaj9 -> G -> D -> C -> G
    chords = [
        [43, 55, 59, 62, 67],
        [42, 54, 57, 62, 66],
        [40, 52, 59, 62, 67],
        [48, 55, 60, 62, 67],
        [43, 55, 59, 62, 67],
        [50, 57, 62, 66, 69],
        [48, 55, 60, 64, 67],
        [43, 55, 59, 62, 67],
    ]

    # Warm glowing synth-string pad (whole-bar swells)
    bar_sec = step_sec * 16.0
    for bar, ch in enumerate(chords):
        n = int(round(bar_sec * SR))
        st = np.linspace(0.0, bar_sec, n)
        env = np.sin(np.clip(st / bar_sec, 0.0, 1.0) * math.pi) ** 0.7
        pad_l = np.zeros(n)
        pad_r = np.zeros(n)
        for idx, m in enumerate(ch):
            f = midi_to_hz(m)
            w1 = np.sin(2 * math.pi * f * st)
            w2 = np.sin(2 * math.pi * (f * 1.003) * st)
            pad_l += (w1 * 0.6 + w2 * 0.4) * (0.075 if idx > 0 else 0.11)
            pad_r += (w1 * 0.4 + w2 * 0.6) * (0.075 if idx > 0 else 0.11)
        add_seg(bar * bar_sec, pad_l * env, pad_r * env)

    # Fingerpicked 1700s acoustic folk arpeggio
    pick_pattern = [0, 2, 3, 4, 2, 3, 4, 3]
    for bar, ch in enumerate(chords):
        for eighth in range(8):
            m = ch[pick_pattern[eighth]]
            f = midi_to_hz(m)
            n = int(SR * 0.72)
            st = np.linspace(0.0, n / SR, n)
            pluck = (
                0.65 * np.sin(2 * math.pi * f * st)
                + 0.30 * np.sin(2 * math.pi * 2 * f * st) * np.exp(-st * 4.5)
                + 0.15 * np.sin(2 * math.pi * 3 * f * st) * np.exp(-st * 7.5)
            )
            env = (1.0 - np.exp(-st * 320.0)) * np.exp(-st * 3.8)
            sig = pluck * env * 0.18
            pan = 0.35 + 0.30 * (eighth % 2)
            add_seg((bar * 16 + eighth * 2) * step_sec, sig * (1.0 - pan), sig * pan)

    # Gentle nostalgic flute / violin melody
    melody = [
        (0, 6, 74), (6, 2, 76), (8, 8, 79),
        (16, 6, 78), (22, 2, 74), (24, 8, 71),
        (32, 6, 74), (38, 2, 76), (40, 4, 79), (44, 4, 81),
        (48, 8, 79), (56, 8, 76),
        (64, 6, 74), (70, 2, 76), (72, 8, 79),
        (80, 6, 81), (86, 2, 78), (88, 8, 74),
        (96, 6, 76), (102, 2, 74), (104, 8, 71),
        (112, 16, 79),
    ]
    for start_step, dur_steps, midi in melody:
        f = midi_to_hz(midi)
        n = int(SR * step_sec * dur_steps * 0.98)
        st = np.linspace(0.0, n / SR, n)
        vib = 1.0 + 0.006 * np.sin(2 * math.pi * 5.0 * st) * np.clip(st * 2.5, 0.0, 1.0)
        ph = np.cumsum(2.0 * math.pi * f * vib / SR)
        tone = 0.72 * np.sin(ph) + 0.22 * np.sin(ph * 2.0) + 0.08 * np.sin(ph * 3.0)
        env = (1.0 - np.exp(-st * 18.0)) * np.exp(-st * 0.9)
        sig = tone * env * 0.22
        add_seg(start_step * step_sec, sig * 0.95, sig * 1.05)

    delay = int(SR * step_sec * 6.0)
    if delay < total_samples:
        left[delay:] += right[:-delay] * 0.26
        right[delay:] += left[:-delay] * 0.26
    return np.stack([left, right], axis=1)


def main() -> None:
    print("Synthesizing Stage 4 Aegis Prime, Architect Boss (Phase 1-2 & Climax), and Ending BGM...")
    # Stage 4: 162 BPM D-minor Baroque-Cyber Rock (1700s harpsichord colliding with 2085 metal)
    s4_bass = [38, 38, 34, 36, 38, 41, 34, 33]  # Dm -> Bb -> C -> Dm -> F -> Bb -> A
    s4_arps = [
        [62, 65, 69, 74], [62, 65, 69, 73], [58, 62, 65, 70], [60, 64, 67, 72],
        [62, 65, 69, 74], [65, 69, 72, 77], [58, 62, 65, 70], [57, 61, 64, 69],
    ]
    s4_lead = [
        (0, 3, 74), (3, 3, 77), (6, 2, 76), (8, 4, 74), (12, 4, 73),
        (16, 3, 74), (19, 3, 79), (22, 2, 77), (24, 6, 76), (30, 2, 74),
        (32, 3, 70), (35, 3, 74), (38, 2, 77), (40, 4, 76), (44, 4, 72),
        (48, 4, 74), (52, 4, 77), (56, 8, 81),
        (64, 3, 81), (67, 3, 79), (70, 2, 77), (72, 4, 76), (76, 4, 74),
        (80, 3, 77), (83, 3, 76), (86, 2, 74), (88, 6, 72), (94, 2, 74),
        (96, 4, 70), (100, 4, 74), (104, 4, 77), (108, 4, 79),
        (112, 4, 81), (116, 4, 76), (120, 8, 73),
    ]
    write_ogg(
        "stage4_theme",
        synth_action_track(162.0, 8, s4_bass, s4_arps, s4_lead, seed=4085, harpsichord_arp=True, double_kick=False),
    )

    # Boss 4 (Phases 1 & 2): 172 BPM C-minor Sovereign Order Symphonic Cyber-Metal
    b4_bass = [36, 36, 32, 34, 36, 39, 32, 31]  # Cm -> Ab -> Bb -> Cm -> Eb -> Ab -> G
    b4_arps = [
        [60, 63, 67, 72], [60, 63, 67, 71], [56, 60, 63, 68], [58, 62, 65, 70],
        [60, 63, 67, 72], [63, 67, 70, 75], [56, 60, 63, 68], [55, 59, 62, 67],
    ]
    b4_lead = [
        (0, 4, 72), (4, 2, 75), (6, 2, 74), (8, 4, 72), (12, 4, 71),
        (16, 4, 72), (20, 4, 77), (24, 8, 75),
        (32, 4, 80), (36, 2, 79), (38, 2, 77), (40, 4, 75), (44, 4, 74),
        (48, 4, 75), (52, 4, 79), (56, 8, 74),
        (64, 2, 72), (66, 2, 75), (68, 4, 79), (72, 4, 77), (76, 4, 75),
        (80, 4, 74), (84, 4, 72), (88, 8, 79),
        (96, 4, 80), (100, 4, 79), (104, 4, 77), (108, 4, 75),
        (112, 4, 74), (116, 4, 77), (120, 8, 83),
    ]
    write_ogg(
        "boss4_theme",
        synth_action_track(172.0, 8, b4_bass, b4_arps, b4_lead, seed=4086, harpsichord_arp=False, double_kick=True),
    )

    # Boss 4 Climax (Phase 3 Overdrive Resonance): 188 BPM blistering heroic finale anthem!
    c4_bass = [38, 38, 43, 45, 42, 47, 43, 45]  # D -> G -> A -> F#m -> Bm -> G -> A (triumphant lift!)
    c4_arps = [
        [62, 66, 69, 74], [62, 66, 69, 78], [67, 71, 74, 79], [69, 73, 76, 81],
        [66, 69, 73, 78], [71, 74, 78, 83], [67, 71, 74, 79], [69, 73, 76, 81],
    ]
    c4_lead = [
        (0, 3, 74), (3, 3, 78), (6, 2, 81), (8, 4, 86), (12, 4, 85),
        (16, 3, 81), (19, 3, 78), (22, 2, 79), (24, 8, 81),
        (32, 3, 79), (35, 3, 83), (38, 2, 86), (40, 4, 85), (44, 4, 81),
        (48, 4, 83), (52, 4, 85), (56, 8, 86),
        (64, 2, 86), (66, 2, 85), (68, 4, 81), (72, 4, 83), (76, 4, 85),
        (80, 4, 86), (84, 4, 88), (88, 8, 90),
        (96, 4, 86), (100, 4, 83), (104, 4, 81), (108, 4, 78),
        (112, 4, 79), (116, 4, 81), (120, 8, 86),
    ]
    write_ogg(
        "boss4_climax_theme",
        synth_action_track(188.0, 8, c4_bass, c4_arps, c4_lead, seed=4087, harpsichord_arp=True, double_kick=True),
    )

    # Ending Theme: bittersweet 1700s homecoming
    write_ogg("ending_theme", synth_ending_theme())


if __name__ == "__main__":
    main()
