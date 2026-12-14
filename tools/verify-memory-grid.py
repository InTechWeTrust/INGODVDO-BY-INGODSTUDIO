# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

"""Run the six Tela planner budgets through the real INGODVDO headless queue."""

import argparse
import itertools
import json
import os
from pathlib import Path
import shutil
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--app", type=Path, required=True)
    parser.add_argument("--data", type=Path, required=True, help="New, isolated test workspace")
    parser.add_argument("--tela", type=Path, required=True)
    parser.add_argument("--models", type=Path, required=True)
    parser.add_argument("--text-encoder", required=True)
    args = parser.parse_args()
    data = args.data.resolve()
    data.mkdir(parents=True, exist_ok=False)
    app = args.app.resolve(strict=True)
    ffmpeg, ffprobe = (shutil.which(name) for name in ("ffmpeg", "ffprobe"))
    if not ffmpeg or not ffprobe:
        parser.error("FFmpeg and FFprobe must be on PATH")
    env = {**os.environ, "INGODVDO_DATA": str(data)}

    def cli(op, **fields):
        request = json.dumps({"op": op, **fields}).encode("utf-8")
        result = subprocess.run(
            [app, "--cli"], input=request, env=env, capture_output=True, timeout=60
        )
        if result.returncode:
            raise RuntimeError(result.stderr.decode("utf-8", "replace"))
        return json.loads(result.stdout)

    cli(
        "save_settings",
        settings={
            "tela_binary": str(args.tela.resolve(strict=True)),
            "model_root": str(args.models.resolve(strict=True)),
            "text_encoder": args.text_encoder,
            "ffmpeg_binary": ffmpeg,
            "ffprobe_binary": ffprobe,
        },
    )
    device = next(d for d in cli("runtime_status")["devices"] if d["enabled"])
    if "5070 Ti" not in device["name"]:
        raise RuntimeError(f"Expected an RTX 5070 Ti for this matrix; found {device['name']}")
    physical_ram = subprocess.check_output(
        ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
         "[int64](Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory"],
        text=True, timeout=30,
    ).strip()
    series = cli("create_series", title="RTX 5070 Ti · Tela memory budgets")
    episode = cli("add_episode", series=series, title="720p · same prompt and seed")
    report = {"gpu": device["name"], "gpu_mib": device["total_mib"],
              "physical_ram_bytes": int(physical_ram), "results": []}
    for vram, ram in itertools.product((8, 16), (16, 32, 64)):
        label = f"{vram} GiB VRAM, {ram} GiB RAM budget"
        job = cli(
            "studio_submit", episode=episode, title=label,
            spec={
                "prompt": "A blue ball rolls across a pale tabletop and slows to a stop. A fixed camera at table height. A soft rolling sound.",
                "mode": "text_video", "seed": 613, "seconds": 3, "steps": 6,
                "width": 1280, "height": 720, "audio": "generate",
                "vram_gib": vram, "ram_gib": ram,
                "options": {"model": "minimax_h3_fl2va_pruned_int8_convrot.safetensors"},
            },
        )
        subprocess.run([app, "--headless"], env=env, timeout=420, check=True, capture_output=True)
        entry = next(e for e in cli("studio_recent", episode=episode) if e["job"]["id"] == job)
        finished = entry["job"]
        result = {
            "vram_budget_gib": vram, "ram_budget_gib": ram, "state": finished["state"],
            "milliseconds": finished["elapsed_ms"], "peak_card_mib": finished["peak_vram_mib"],
            "error": finished["error"],
        }
        if entry["take"]:
            artifact = entry["take"]["artifact"]
            probe = subprocess.check_output([
                ffprobe, "-v", "error", "-show_entries",
                "stream=codec_name,width,height,nb_frames", "-of", "json", artifact,
            ], timeout=30)
            streams = json.loads(probe)["streams"]
            expected = any(
                s["codec_name"] == "h264" and s.get("width") == 1280
                and s.get("height") == 720 and s.get("nb_frames") == "73"
                for s in streams
            ) and any(s["codec_name"] == "aac" for s in streams)
            decoded = subprocess.run(
                [ffmpeg, "-v", "error", "-xerror", "-nostdin", "-i", artifact, "-f", "null", "-"],
                timeout=45, capture_output=True,
            )
            result.update(artifact=artifact, streams=streams,
                          verified=expected and decoded.returncode == 0)
        report["results"].append(result)
        (data / "memory-grid.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps(result, ensure_ascii=True), flush=True)
    return all(case.get("verified", False) for case in report["results"])


if __name__ == "__main__":
    raise SystemExit(0 if main() else 1)
