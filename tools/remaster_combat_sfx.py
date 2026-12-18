#!/usr/bin/env python3
"""
Remasters melee & impact combat SFX in `assets/audio/sfx/` into punchy, non-fatiguing
44.1 kHz 16-bit mono PCM WAVs:
  - Crisp metallic Rift Saber swooshes (band-passed noise + subtle plasma ring)
  - Deep low-end Smash impact thuds (sub-bass pitch drop + damped transient snap)
  - Smooth airy Hurricane Cyclone spin & warm resonant Counter/Smash releases
Eliminates high-pitched retro square-wave chirps/boings during rapid combos!
"""

from __future__ import annotations

import math
import struct
import wave
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
SFX_DIR = ROOT / "assets" / "audio" / "sfx"
SR = 44_100


def write_wav(name: str, samples: np.ndarray) -> None:
    SFX_DIR.mkdir(parents=True, exist_ok=True)
    peak = float(np.max(np.abs(samples))) if len(samples) else 1.0
    if peak > 0.92:
        samples = samples * (0.92 / peak)
    pcm = np.clip(samples * 32767.0, -32768, 32767).astype("<i2")
    path = SFX_DIR / name
    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(SR)
        wf.writeframes(pcm.tobytes())
    print(f"  [SFX] remastered {name} ({len(samples) / SR:.3f}s)")


def biquad_bandpass(x: np.ndarray, freq_hz: float, q: float = 1.6) -> np.ndarray:
    """Simple deterministic resonant bandpass filter for airy metallic swooshes."""
    w0 = 2.0 * math.pi * max(40.0, min(freq_hz, SR * 0.42)) / SR
    alpha = math.sin(w0) / (2.0 * max(0.3, q))
    b0 = alpha
    b1 = 0.0
    b2 = -alpha
    a0 = 1.0 + alpha
    a1 = -2.0 * math.cos(w0)
    a2 = 1.0 - alpha
    b0 /= a0
    b2 /= a0
    a1 /= a0
    a2 /= a0

    y = np.zeros_like(x)
    x1 = x2 = y1 = y2 = 0.0
    for i in range(len(x)):
        xi = float(x[i])
        yi = b0 * xi + b2 * x2 - a1 * y1 - a2 * y2
        y[i] = yi
        x2, x1 = x1, xi
        y2, y1 = y1, yi
    return y


def one_pole_lowpass(x: np.ndarray, cutoff_hz: float) -> np.ndarray:
    rc = 1.0 / (2.0 * math.pi * max(40.0, cutoff_hz))
    dt = 1.0 / SR
    alpha = dt / (rc + dt)
    y = np.zeros_like(x)
    prev = 0.0
    for i in range(len(x)):
        prev = prev + alpha * (float(x[i]) - prev)
        y[i] = prev
    return y


def make_hit_light(rng: np.random.Generator) -> np.ndarray:
    """Crisp damped impact thud + tight metallic saber-contact click (no shrill beep)."""
    dur = 0.095
    n = int(SR * dur)
    t = np.linspace(0.0, dur, n, endpoint=False)
    # Fast pitch-dropping body thud: 175 Hz -> 62 Hz
    freq = 62.0 + 113.0 * np.exp(-t * 48.0)
    phase = 2.0 * math.pi * np.cumsum(freq) / SR
    thud = np.sin(phase) * np.exp(-t * 28.0) * 0.72
    # Tight crisp transient snap (filtered noise, 18ms)
    noise = rng.uniform(-1.0, 1.0, n)
    snap = biquad_bandpass(noise, 1450.0, q=1.2) * np.exp(-t * 85.0) * 0.55
    # Subtle metallic body tap
    clang = np.sin(2.0 * math.pi * 620.0 * t) * np.exp(-t * 62.0) * 0.16
    sig = np.tanh((thud + snap + clang) * 1.35) * 0.85
    return sig


def make_hit_heavy(rng: np.random.Generator) -> np.ndarray:
    """Deep chesty Smash low-end punch + crisp metallic crunch + sub shockwave."""
    dur = 0.22
    n = int(SR * dur)
    t = np.linspace(0.0, dur, n, endpoint=False)
    # Deep sub-bass drop: 130 Hz -> 36 Hz
    freq = 36.0 + 94.0 * np.exp(-t * 26.0)
    phase = 2.0 * math.pi * np.cumsum(freq) / SR
    sub = np.sin(phase) * np.exp(-t * 11.5) * 0.92
    # Warm mid-low punch body
    mid_f = 92.0 + 140.0 * np.exp(-t * 36.0)
    mid_p = 2.0 * math.pi * np.cumsum(mid_f) / SR
    body = np.sin(mid_p) * np.exp(-t * 19.0) * 0.45
    # Punchy broadband crack (damped quickly so zero ear fatigue)
    noise = rng.uniform(-1.0, 1.0, n)
    crack = one_pole_lowpass(biquad_bandpass(noise, 1100.0, q=0.9), 2600.0) * np.exp(-t * 34.0) * 0.65
    sig = np.tanh((sub + body + crack) * 1.55) * 0.88
    return sig


def make_slash_light(rng: np.random.Generator) -> np.ndarray:
    """Subtle, crisp cloth/saber air-cut whoosh (short, low-fatigue, zero high-pitched chirp!)."""
    dur = 0.085
    n = int(SR * dur)
    t = np.linspace(0.0, dur, n, endpoint=False)
    env = np.sin(math.pi * (t / dur) ** 0.78) ** 1.5
    noise = rng.uniform(-1.0, 1.0, n)
    whoosh_mid = biquad_bandpass(noise, 1450.0, q=1.1) * 0.42
    whoosh_lo = biquad_bandpass(noise, 540.0, q=0.95) * 0.46
    # Subtle soft metallic shimmer (very quiet, non-resonant)
    glint = biquad_bandpass(noise, 2600.0, q=1.8) * 0.14
    sig = (whoosh_mid + whoosh_lo + glint) * env
    return one_pole_lowpass(sig, 3200.0) * 0.46


def make_slash_heavy(rng: np.random.Generator) -> np.ndarray:
    """Clean resonant heavy saber cleave whoosh with deep air displacement (no piercing chirp)."""
    dur = 0.155
    n = int(SR * dur)
    t = np.linspace(0.0, dur, n, endpoint=False)
    env = np.sin(math.pi * (t / dur) ** 0.68) ** 1.35
    noise = rng.uniform(-1.0, 1.0, n)
    whoosh_lo = biquad_bandpass(noise, 420.0, q=1.05) * 0.64
    whoosh_mid = biquad_bandpass(noise, 1180.0, q=1.25) * 0.36
    # Warm low blade-air hum (190 -> 82 Hz, zero nasal/boing harmonics)
    hum_f = 82.0 + 108.0 * np.exp(-t * 16.0)
    hum = np.sin(2.0 * math.pi * np.cumsum(hum_f) / SR) * 0.22
    sig = np.tanh((whoosh_lo + whoosh_mid + hum) * env * 1.15)
    return one_pole_lowpass(sig, 2800.0) * 0.56


def make_jump_whoosh(rng: np.random.Generator) -> np.ndarray:
    """Subtle, crisp cloth/boot-push air whoosh (replaces old loud 'wah/boing' chirp!)."""
    dur = 0.088
    n = int(SR * dur)
    t = np.linspace(0.0, dur, n, endpoint=False)
    env = np.sin(math.pi * (t / dur) ** 0.68) ** 1.6
    noise = rng.uniform(-1.0, 1.0, n)
    cloth = biquad_bandpass(noise, 680.0, q=0.9) * 0.48
    air = biquad_bandpass(noise, 1550.0, q=1.15) * 0.28
    # Tiny soft boot-lift low thump (120 -> 165 Hz, damped in 30ms — tactile, never boingy!)
    lift_f = 120.0 + 45.0 * (t / dur)
    thump = np.sin(2.0 * math.pi * np.cumsum(lift_f) / SR) * np.exp(-t * 48.0) * 0.18
    sig = (cloth + air) * env + thump
    return one_pole_lowpass(sig, 2600.0) * 0.44


def make_dodge_whoosh(rng: np.random.Generator) -> np.ndarray:
    """Short, silky air-cut dash/dodge rustle at relaxed level."""
    dur = 0.095
    n = int(SR * dur)
    t = np.linspace(0.0, dur, n, endpoint=False)
    env = np.sin(math.pi * (t / dur) ** 0.72) ** 1.45
    noise = rng.uniform(-1.0, 1.0, n)
    sig = (
        biquad_bandpass(noise, 920.0, q=1.0) * 0.48
        + biquad_bandpass(noise, 1950.0, q=1.35) * 0.24
    ) * env
    return one_pole_lowpass(sig, 3000.0) * 0.46


def make_side_blitz_whoosh(rng: np.random.Generator) -> np.ndarray:
    """Crisp metallic dash-slash whoosh without high-pitched laser whine."""
    dur = 0.135
    n = int(SR * dur)
    t = np.linspace(0.0, dur, n, endpoint=False)
    env = np.sin(math.pi * (t / dur) ** 0.65) ** 1.3
    noise = rng.uniform(-1.0, 1.0, n)
    rush = biquad_bandpass(noise, 1280.0, q=1.2) * 0.48 + biquad_bandpass(noise, 520.0, q=1.0) * 0.42
    low_f = 180.0 - 70.0 * (t / dur)
    low = np.sin(2.0 * math.pi * np.cumsum(low_f) / SR) * 0.18
    return one_pole_lowpass((rush + low) * env, 3100.0) * 0.52


def make_fast_fall_whoosh(rng: np.random.Generator) -> np.ndarray:
    """Ultra-short quiet downward air zip."""
    dur = 0.065
    n = int(SR * dur)
    t = np.linspace(0.0, dur, n, endpoint=False)
    env = np.sin(math.pi * (t / dur) ** 0.75) ** 1.5
    noise = rng.uniform(-1.0, 1.0, n)
    sig = biquad_bandpass(noise, 1150.0, q=1.05) * env * 0.36
    return one_pole_lowpass(sig, 2500.0) * 0.42


def make_cyclone_spin(rng: np.random.Generator) -> np.ndarray:
    """Smooth rhythmic airy whirlwind blade-spin whoosh (no piercing siren!)."""
    dur = 0.26
    n = int(SR * dur)
    t = np.linspace(0.0, dur, n, endpoint=False)
    env = np.sin(math.pi * (t / dur)) ** 0.85
    pulse = 0.60 + 0.40 * np.sin(2.0 * math.pi * 11.5 * t)
    noise = rng.uniform(-1.0, 1.0, n)
    air = biquad_bandpass(noise, 920.0, q=1.4) * 0.72 + biquad_bandpass(noise, 460.0, q=1.2) * 0.42
    hum = np.sin(2.0 * math.pi * (145.0 + 45.0 * np.sin(2.0 * math.pi * 7.5 * t)) * t) * 0.16
    sig = (air + hum) * env * pulse
    return one_pole_lowpass(sig, 3200.0) * 0.78


def make_smash_release(rng: np.random.Generator) -> np.ndarray:
    """Deep kinetic Smash release boom + clean metallic lock snap."""
    dur = 0.22
    n = int(SR * dur)
    t = np.linspace(0.0, dur, n, endpoint=False)
    sub_f = 42.0 + 118.0 * np.exp(-t * 22.0)
    sub = np.sin(2.0 * math.pi * np.cumsum(sub_f) / SR) * np.exp(-t * 11.0) * 0.85
    noise = rng.uniform(-1.0, 1.0, n)
    whoosh = biquad_bandpass(noise, 960.0, q=1.1) * np.exp(-t * 18.0) * 0.55
    ring = np.sin(2.0 * math.pi * 440.0 * t) * np.exp(-t * 24.0) * 0.18
    return np.tanh((sub + whoosh + ring) * 1.4) * 0.85


def make_counter_boom(rng: np.random.Generator) -> np.ndarray:
    """Resonant low-mid Smash parry/kill-spark impact gong + sub shockwave."""
    dur = 0.28
    n = int(SR * dur)
    t = np.linspace(0.0, dur, n, endpoint=False)
    sub_f = 38.0 + 102.0 * np.exp(-t * 20.0)
    sub = np.sin(2.0 * math.pi * np.cumsum(sub_f) / SR) * np.exp(-t * 8.5) * 0.88
    # Warm metallic chord (330 Hz + 495 Hz fifth, low-passed so zero ear pierce)
    gong = (
        np.sin(2.0 * math.pi * 330.0 * t) * 0.28
        + np.sin(2.0 * math.pi * 495.0 * t) * 0.18
    ) * np.exp(-t * 12.0)
    noise = rng.uniform(-1.0, 1.0, n)
    burst = one_pole_lowpass(biquad_bandpass(noise, 1300.0, q=1.0), 2800.0) * np.exp(-t * 26.0) * 0.50
    return np.tanh((sub + gong + burst) * 1.45) * 0.88


def main() -> None:
    rng = np.random.default_rng(2085)
    print("Remastering combat SFX into punchy metallic swooshes & deep Smash thuds...")
    write_wav("hit_light.wav", make_hit_light(rng))
    write_wav("hit_heavy.wav", make_hit_heavy(rng))
    write_wav("slash_light.wav", make_slash_light(rng))
    write_wav("slash_heavy.wav", make_slash_heavy(rng))
    write_wav("jump.wav", make_jump_whoosh(rng))
    write_wav("air_dodge.wav", make_dodge_whoosh(rng))
    write_wav("side_blitz.wav", make_side_blitz_whoosh(rng))
    write_wav("fast_fall.wav", make_fast_fall_whoosh(rng))
    write_wav("cyclone_spin.wav", make_cyclone_spin(rng))
    write_wav("smash_release.wav", make_smash_release(rng))
    write_wav("counter_boom.wav", make_counter_boom(rng))
    print("Done.")


if __name__ == "__main__":
    main()
