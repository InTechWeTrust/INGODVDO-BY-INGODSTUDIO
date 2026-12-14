# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
"""Run one real Tela render in a new disposable profile. Never open the user's queue."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time


def main(args):
    profile = Path(tempfile.mkdtemp(prefix="tela-test-", dir=args.work.resolve(strict=True)))
    print(profile, flush=True)
    exe = str(args.exe.resolve(strict=True))
    env = dict(os.environ, INGODVDO_DATA=str(profile))
    def cli(op, **payload):
        req = json.dumps(dict(op=op, **payload), ensure_ascii=False).encode()
        proc = subprocess.run([exe, "--cli"], env=env, input=req, capture_output=True, timeout=120)
        if proc.returncode:
            raise RuntimeError(proc.stderr.decode(errors="replace"))
        return json.loads(proc.stdout)
    settings = dict(model_root=str(args.models.resolve(strict=True)),
                    tela_binary=str(args.tela.resolve(strict=True)),
                    lsplug_binary=str(args.launcher.resolve(strict=True)),
                    model_standby="off", budget={"mode": args.budget},
                    ffmpeg_binary=shutil.which("ffmpeg"), ffprobe_binary=shutil.which("ffprobe"))
    cli("save_settings", settings=settings)
    status = cli("runtime_status")
    assert status["tela_ready"] and status["media_ready"] and status["model_root_ready"], status
    assert Path(status["data_root"]).samefile(profile)
    print("Tela",status["tela_version"],[x["name"] for x in status["devices"]],flush=True)
    spec = dict(mode="text_video",prompt=(
        "A small wooden sailboat with an orange triangular sail drifts gently across a quiet pond. "
        "The bow ripples the water. A locked camera at water level, soft early sunlight, natural colors."),
        width=640,height=384,seconds=2,steps=6,seed=14063,audio="silent",
        options={"live_preview":True})
    plan = cli("dry_run",spec=spec,binary=settings["tela_binary"],total_mib=32768,
               budget=settings["budget"],model_standby="off")
    assert plan["binary_verified"] and plan["transport"]=="cli" and plan["live_preview"]
    project=cli("create_series",title="Tela QC")
    episode=cli("add_episode",series=project,title="Preview test")
    job = cli("studio_submit",episode=episode,title="Wooden sailboat",spec=spec)
    previews=set()
    begin=time.monotonic()
    with (profile/"worker.out").open("wb") as out,(profile/"worker.err").open("wb") as err:
        worker=subprocess.Popen([exe,"--headless"],env=env,stdout=out,stderr=err)
        while worker.poll() is None:
            for png in (profile/"runs").glob("*/tela-live.png"):
                try:
                    digest=hashlib.sha256(png.read_bytes()).hexdigest()
                except OSError:
                    continue
                if digest not in previews and cli("render_log",job=job).get("live_preview"):
                    print("live preview",len(previews)+1,round(time.monotonic()-begin,1),flush=True)
                    previews.add(digest)
            time.sleep(.25)
    result = next(x for x in cli("studio_recent",episode=episode) if x["job"]["id"]==job)
    row = result["job"]
    data = {k:row.get(k) for k in ["state","elapsed_ms","peak_vram_mib","error","attempt"]}
    data.update(plan=plan,job=job,previews=len(previews),profile=str(profile),episode=episode,series=project)
    print(json.dumps(data,ensure_ascii=False),flush=True)
    (profile/"check.json").write_text(json.dumps(data,indent=2),encoding="utf-8")
    assert not worker.returncode and row["state"]=="succeeded"
    file = Path(result["take"]["artifact"])
    checks = json.loads(subprocess.check_output([settings["ffprobe_binary"],"-v","error","-select_streams","v:0",
        "-show_entries","stream=width,height,nb_frames,avg_frame_rate,codec_name","-of","json",file]))["streams"][0]
    assert (checks["width"],checks["height"],checks["avg_frame_rate"],int(checks["nb_frames"]))==(640,384,"24/1",plan["frames"]),checks
    data.update(artifact=str(file),video=checks,take=result["take"]["id"])
    data["qc"]=cli("inspect_take",take=data["take"])
    (profile/"check.json").write_text(json.dumps(data,indent=2),encoding="utf-8")
    print(checks,"QC",data["qc"],flush=True)
    assert previews, "No live frame reached the render log"


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("exe","tela","launcher","models","work"):
        parser.add_argument("--"+name, type=Path, required=True)
    parser.add_argument("--budget",choices=["auto","compact"],default="compact")
    main(parser.parse_args())
