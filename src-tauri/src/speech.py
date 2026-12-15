# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

import json
import os
from pathlib import Path
import sys


def synthesize(request):
    import numpy as np
    import soundfile
    import torch
    from voxcpm import VoxCPM

    torch.set_num_threads(min(8, os.cpu_count() or 1))
    if request["device"] == "cuda" and not torch.cuda.is_available():
        raise RuntimeError("Select a Python runtime with CUDA-enabled PyTorch")
    model = VoxCPM.from_pretrained(request["model"], device=request["device"],
                                   load_denoiser=False, optimize=False, local_files_only=True)
    rate = model.tts_model.sample_rate
    lines = request.get("lines", [request])
    with soundfile.SoundFile("speech.wav", "w", rate, 1, subtype="PCM_16") as combined:
        for index, line in enumerate(lines):
            text = line["text"]
            if line["style"]:
                text = f"({line['style']}){text}"
            audio = model.generate(text=text, reference_wav_path=line["reference"],
                                   inference_timesteps=10, cfg_value=2.0)
            if audio.size < rate // 10 or not np.isfinite(audio).all():
                raise RuntimeError(f"Voice synthesis returned invalid audio on line {index + 1}")
            audio = np.asarray(audio).reshape(-1)
            if "lines" in request:
                soundfile.write(f"line-{index}.wav", audio, rate, subtype="PCM_16")
                combined.write(np.zeros(round(rate * line["gap_ms"] / 1000), dtype=np.float32))
            combined.write(audio)


if __name__ == "__main__":
    request = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    if request["action"] == "synthesize":
        synthesize(request)
    else:
        raise ValueError("Unknown speech operation")
