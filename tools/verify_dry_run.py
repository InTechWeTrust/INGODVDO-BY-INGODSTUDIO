# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
"""Exercise only the CPU planner. No desktop, inference, database, or GPU query."""
from pathlib import Path
import argparse
import json
import os
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SHORT = {"prompt": "แสงเช้าส่องผ่านหน้าต่าง", "width": 832, "height": 480, "seconds": 3}
RELAY = {"mode": "relay_vsr", "input": "sample.mp4", "options": {"upscaler": "relay_x4"}}
CONTROL = {"file": "union.safetensors", "source": "depth.png", "strength": 0.8, "start": 0, "end": 1}
LATENT = {"file": "latent.safetensors", "mode": "split_2_1"}
NATIVE = {"control": CONTROL, "dials": [{"file": "contrast.safetensors", "strength": 0.5}]}


def request(spec, mode="auto", **extra):
    return dict(op="dry_run", total_mib=8192, model_standby=mode,
                budget={"mode": "compact"}, spec=spec, **extra)


def cases(binary):
    yield "verified bundle", request(SHORT, binary=str(binary.resolve())), {
        "version": "0.5.20", "binary_verified": True, "native_size": [832, 480]}
    for mode in ("auto", "on", "off"):
        yield mode, request(SHORT, mode), {"transport": "cli" if mode == "off" else "serve"}
    yield "lower user cap", request(dict(SHORT, vram_gib=4)), {"vram_gib": 4}
    yield "relay x4", request(RELAY), {"transport": "cli", "scale": 4}
    yield "relay x2", request({"mode": "relay_vsr", "input": "a.mp4",
                              "options": {"upscaler": "relay_x2"}}), {"scale": 2}
    yield "control", request(dict(SHORT, options={"native": NATIVE})), {"transport": "cli"}
    yield "latent", request(dict(SHORT, options={"latent": LATENT})), {"scale": 2, "transport": "cli"}
    yield "voice range", request(dict(SHORT, audio="external", audio_file="a.wav",
        options={"guidance": {"audio_lock": {"start_ms": 400, "end_ms": 2400}}})), {"frames": 73}
    face = dict(mode="face_fix", prompt="restore", width=1920, height=1080, seconds=1, steps=8,
                audio="silent", input="take.mp4", mask="track.mp4", references=["actor.png"],
                options={"mask": {"denoise": 0.4, "feather": 6}})
    source_canvas = {"mode": "face_fix", "frames": None, "native_size": None}
    yield "Middle 24 fps canvas", request(face), source_canvas
    yield "Wide still canvas", request(dict(face, input="still.png", mask="mask.png",
        output_still=True, options={"mask": {"denoise": 0.5, "feather": 4}})), source_canvas
    yield "reject missing face mask", request(dict(face, mask=None)), None
    yield "reject invalid face canvas", request(dict(face, width=1919)), None
    yield "live frames", request(dict(SHORT, options={"live_preview": True})), {"live_preview": True, "transport": "cli"}
    split = dict(LATENT, mode="custom", stage1=4, stage2=2, size=[1280, 736], split_sigma=0.15)
    yield "custom SelfLift", request(dict(SHORT, steps=6, options={"latent":split})), {"latent_target":[1280,736],"transport":"cli"}
    yield "mismatched steps", request(dict(SHORT, steps=4, options={"latent":split})), None
    yield "refine x1.5", request(dict(SHORT,options={"latent":dict(LATENT,mode="refine",scale=1.5,denoise=0.4)})), {"scale":1.5,"transport":"cli"}
    yield "bad refine", request(dict(SHORT,options={"latent":dict(LATENT,mode="refine",denoise=1.1)})), None
    yield "Plato", request(dict(SHORT, options={"plato_key":"example.safetensors","text_encoder":"qwen.safetensors"})), {"plato_key":"example.safetensors","transport":"cli"}
    yield "Plato needs donor", request(dict(SHORT, options={"plato_key":"example.safetensors"})), None
    def ref(**options):
        return request(dict(SHORT, mode="reference",references=["a.mp4","b.png"],options=options))
    codec = {"mode":"codec","threshold":True}
    adapter = {"file":"codecopsd_minimax_h3_ref2va.safetensors","strength":1.0,"merge":"ref"}
    yield "full tokens", ref(ref_tokens={"mode":"full"}), {"ref_tokens":"full"}
    yield "PCRG", ref(ref_tokens={"mode":"pcrg","drop":0.65,"sigma":0.4}), {"ref_tokens":"pcrg:0.65:0.4","transport":"cli"}
    yield "Codec", ref(ref_tokens=codec,loras=[adapter]), {"ref_tokens":"codec:threshold","transport":"cli"}
    yield "Codec without ref LoRA", ref(ref_tokens=codec), None
    yield "PCRG window", ref(ref_tokens={"mode":"pcrg"},window={"frames":0}), None
    yield "Full mask", ref(ref_tokens={"mode":"full","mask":"bad.png"}), None
    yield "nested finish", request(dict(RELAY, options=dict(RELAY.get("options", {}), finish="relay_vsr"))), None
    yield "invalid control", request(dict(SHORT, options={"native": dict(NATIVE, step_cache="tea")})), None
    yield "split single window", request(dict(SHORT, negative="fog", options={"latent": LATENT})), {"scale":2}
    yield "invalid split", request(dict(SHORT, options={"latent": dict(LATENT, split_sigma=1.0)})), None
    yield "invalid mode", request(SHORT, "sometimes"), None
    yield "unsupported size", request(dict(SHORT, width=777)), None


def verify(exe, binary):
    results = []
    with tempfile.TemporaryDirectory(prefix="ingod-dry-") as temp:
        profile = Path(temp) / "untouched"
        env = dict(os.environ, INGODVDO_DATA=str(profile), CUDA_VISIBLE_DEVICES="-1")
        for title, payload, expected in cases(binary):
            completed = subprocess.run(
                [str(exe.resolve()), "--cli"], input=json.dumps(payload).encode(),
                env=env, capture_output=True, timeout=100,
                creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
            if profile.exists():
                raise RuntimeError("Dry run opened a workspace")
            if expected is None:
                if completed.returncode == 0 or not completed.stderr:
                    raise RuntimeError(f"{title} missing validation")
                results.append({"case": title, "rejected": completed.stderr.decode().strip()})
                continue
            completed.check_returncode()
            plan = json.loads(completed.stdout)
            checks = dict(dry_run=True, gpu_used=False, vram_gib=6, ram_gib=10,
                          models_checked=False, media_checked=False)
            for key, value in (checks | expected).items():
                if plan.get(key) != value:
                    raise RuntimeError(f"{title} expected {key}={value}, received {plan}")
            results.append({"case": title, "plan": plan})
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, default=ROOT / "target/release/ingodvdo.exe")
    parser.add_argument("--binary", type=Path, default=ROOT / "runtime/Tela-0.5.20/bin/tela.exe")
    args = parser.parse_args()
    print(json.dumps(verify(args.exe, args.binary), indent=2, ensure_ascii=False))
