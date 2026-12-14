# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
"""CPU Bandit v2 multi inference. Read and write eight-second windows."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import sys

import numpy as np
import onnxruntime as ort
import soundfile as sf
from scipy.signal import stft, istft

RATE = 48000
FFT = 2048
HOP = 512
WINDOW = RATE * 8
STEP = WINDOW // 2
OUTPUTS = ("speech", "music", "sfx")


def predict(engine, channel):
    # spectrum scaling divides by sum(window); Bandit uses a unitary FFT.
    options = dict(window="hann", nperseg=FFT, noverlap=FFT - HOP)
    _, _, spectrum = stft(channel, boundary="even", padded=True, **options)
    scaled = spectrum * np.float32((FFT / 2) / np.sqrt(FFT))
    features = np.stack((scaled.real, scaled.imag), axis=-1)[None]
    masks = engine.run(["masks"], {"spec": features})[0]
    if masks.shape != (1, 3, *spectrum.shape, 2) or not np.isfinite(masks).all():
        raise ValueError("Invalid Bandit multi mask output")
    complex_masks = masks[0, :, :, :, 0] + 1j * masks[0, :, :, :, 1]
    _, stems = istft(complex_masks * spectrum[None], **options)
    return stems[:, :len(channel)].T


def separate(engine, source):
    if source.samplerate != RATE or source.channels not in (1, 2) or not source.frames:
        raise ValueError("Expected mono or stereo 48 kHz audio")
    ramp = np.sin(np.linspace(0, np.pi / 2, STEP, endpoint=False)) ** 2
    ramp = ramp.astype(np.float32)[:, None, None]
    with ExitStack() as stack:
        writers = [stack.enter_context(sf.SoundFile(name + ".wav", "x", RATE,
                   source.channels, subtype="PCM_16")) for name in OUTPUTS]
        tail = None
        for start in range(0, source.frames, STEP):
            source.seek(start)
            samples = source.read(WINDOW, dtype="float32", always_2d=True)
            n = len(samples)
            # Short inputs still need enough context for the FFT and RNN.
            if n < FFT:
                samples = np.pad(samples, ((0, FFT - n), (0, 0)))
            stems = np.stack([predict(engine, ch)[:n] for ch in samples.T], axis=2)
            if tail is not None:
                overlap = len(tail)
                stems[:overlap] = tail * (1 - ramp[:overlap]) + stems[:overlap] * ramp[:overlap]
            final = start + n == source.frames
            count = n if final else STEP
            for k, writer in enumerate(writers):
                writer.write(stems[:count, k, :])
            if final:
                break
            tail = stems[STEP:].copy()


if __name__ == "__main__":
    request = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    options = ort.SessionOptions()
    options.intra_op_num_threads = min(6, os.cpu_count() or 1)
    options.inter_op_num_threads = 1
    session = ort.InferenceSession(request["model"], options, providers=["CPUExecutionProvider"])
    with sf.SoundFile(request["input"]) as stream:
        separate(session, stream)
