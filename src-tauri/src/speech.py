# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

import json
import os
from pathlib import Path
import sys


def timecode(milliseconds):
    minutes, remainder = divmod(milliseconds, 60_000)
    hours, minute = divmod(minutes, 60)
    second, millisecond = divmod(remainder, 1000)
    return f"{hours:02}:{minute:02}:{second:02},{millisecond:03}"


def transcribe(request):
    from faster_whisper import WhisperModel

    source = request["input"]
    level = None
    if request.get("compare"):
        from faster_whisper.audio import decode_audio
        import numpy as np
        source = decode_audio(source, sampling_rate=16000)
        if source.size == 0:
            raise ValueError("Empty audio stream")
        level = round(10 * np.log10(max(float(np.mean(source**2)), 1.0e-12)), 1)

    model = WhisperModel(request["model"], device="cpu", compute_type="int8",
                         cpu_threads=min(8, os.cpu_count() or 1), local_files_only=True)
    segments, info = model.transcribe(source, language=request["language"],
                                      vad_filter=True, beam_size=5)
    duration_ms = round(info.duration * 1000)
    sentences, captions = [], []
    for segment in segments:
        text = segment.text.strip()
        start_ms = round(max(0, segment.start) * 1000)
        end_ms = min(duration_ms, round(segment.end * 1000))
        if not text or end_ms <= start_ms:
            continue
        sentences.append(text)
        captions.append(f"{len(captions) + 1}\n{timecode(start_ms)} --> "
                        f"{timecode(end_ms)}\n{text}")
    if not sentences and not request.get("compare"):
        raise RuntimeError("No speech detected in the selected file")
    Path("transcript.srt").write_text("\n\n".join(captions) + "\n", encoding="utf-8")
    Path("result.json").write_text(json.dumps({"text": "\n".join(sentences),
                                               "language": info.language,
                                               "rms_dbfs":level}, ensure_ascii=False),
                                  encoding="utf-8")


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
    if request["action"] == "transcribe":
        transcribe(request)
    elif request["action"] == "synthesize":
        synthesize(request)
    else:
        raise ValueError("Unknown speech operation")
