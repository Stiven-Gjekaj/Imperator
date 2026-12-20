#!/usr/bin/env python3
"""Make the sounds of the application.

    python3 scripts/make_sounds.py

It writes `assets/sounds/<set>/<sound>.wav`. Each sound is a sum of tones
that this script computes, so no sound comes from another author. The sounds
are short and quiet: no sample is above a quarter of the full scale.

The sets are:

- wood: a wooden piece on a wooden board.
- glass: soft tones.
"""

import math
import random
import struct
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = ROOT / "assets" / "sounds"
RATE = 44_100
PEAK = 0.25

Samples = list[float]


def silence(seconds: float) -> Samples:
    return [0.0] * round(seconds * RATE)


def add(target: Samples, source: Samples, at: float, loud: float = 1.0) -> None:
    """Add a sound to another one at a time in seconds."""
    start = round(at * RATE)
    for index, value in enumerate(source):
        if start + index < len(target):
            target[start + index] += value * loud


def tone(pitch: float, seconds: float, fall: float, parts: tuple[float, ...] = (1.0,)) -> Samples:
    """A tone that starts fast and becomes quiet. `fall` is the time in
    seconds in which it loses about two thirds of its strength."""
    out = []
    for index in range(round(seconds * RATE)):
        time = index / RATE
        # The start and the end are soft, so that there is no click.
        rise = min(1.0, time / 0.002, (seconds - time) / 0.02)
        value = sum(
            loud * math.sin(2 * math.pi * pitch * (part + 1) * time) * math.exp(-part * time / fall)
            for part, loud in enumerate(parts)
        )
        out.append(value * rise * math.exp(-time / fall))
    return out


def knock(body: float, seconds: float = 0.12, seed: int = 1) -> Samples:
    """A piece that touches the board: a short noise and the body of the wood."""
    noise = random.Random(seed)
    out = silence(seconds)
    low = 0.0
    for index in range(len(out)):
        time = index / RATE
        low += 0.22 * (noise.uniform(-1, 1) - low)
        out[index] = 1.6 * low * math.exp(-time / 0.006) * min(1.0, time / 0.0005)
    add(out, tone(body, seconds, 0.022), 0, 0.8)
    add(out, tone(body * 2.71, seconds, 0.011), 0, 0.35)
    return out


def wood() -> dict[str, Samples]:
    capture = silence(0.2)
    add(capture, knock(330, seed=2), 0, 0.8)
    add(capture, knock(190, seed=3), 0.055)
    check = silence(0.3)
    add(check, knock(230, seed=4), 0)
    add(check, tone(740, 0.22, 0.05, (1, 0.3)), 0.06, 0.45)
    end = silence(0.9)
    for step, pitch in enumerate((392, 494, 587)):
        add(end, knock(pitch / 2, seed=5 + step), step * 0.13, 0.7)
        add(end, tone(pitch, 0.6, 0.16, (1, 0.3, 0.1)), step * 0.13, 0.5)
    low = silence(0.24)
    add(low, knock(900, 0.05, seed=8), 0, 0.8)
    add(low, knock(900, 0.05, seed=9), 0.13, 0.8)
    return {"move": knock(210), "capture": capture, "check": check, "end": end, "low_time": low}


def glass() -> dict[str, Samples]:
    bell = (1, 0.25, 0.12)
    capture = silence(0.22)
    add(capture, tone(440, 0.2, 0.035, bell), 0)
    add(capture, tone(659, 0.17, 0.04, bell), 0.04, 0.8)
    check = silence(0.34)
    add(check, tone(659, 0.2, 0.05, bell), 0)
    add(check, tone(988, 0.22, 0.06, bell), 0.09, 0.8)
    end = silence(1.0)
    for step, pitch in enumerate((523, 659, 784, 1047)):
        add(end, tone(pitch, 0.6, 0.17, bell), step * 0.11, 0.7)
    low = silence(0.3)
    add(low, tone(1175, 0.1, 0.025), 0)
    add(low, tone(1175, 0.1, 0.025), 0.15)
    return {
        "move": tone(523, 0.14, 0.03, bell),
        "capture": capture,
        "check": check,
        "end": end,
        "low_time": low,
    }


def save(path: Path, samples: Samples) -> None:
    peak = max(abs(value) for value in samples)
    fade = round(0.005 * RATE)
    data = bytearray()
    for index, value in enumerate(samples):
        # The end goes to zero, so that there is no click.
        end = min(1.0, (len(samples) - 1 - index) / fade)
        data += struct.pack("<h", round(value / peak * PEAK * end * 32_767))
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(RATE)
        file.writeframes(bytes(data))


def main() -> None:
    for name, sounds in {"wood": wood(), "glass": glass()}.items():
        for sound, samples in sounds.items():
            save(TARGET / name / f"{sound}.wav", samples)


if __name__ == "__main__":
    main()
