# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
"""Check the CPU-only brain_plan contract without a desktop, GPU, login or inference."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
EFFORTS = ("low", "medium", "high", "xhigh", "max", "ultra", "persistent")
# Independent acceptance matrix. Changing the app's enum must not silently shrink this test.
MODELS = {
    "gpt-6.3-astra": ("medium", EFFORTS),
    "gpt-6.2-sol": ("low", EFFORTS[:6]),
    "gpt-6-luna": ("medium", EFFORTS[:5]),
}
SUBSCRIPTION = {
    "provider": "subscription",
    "sandbox": "read-only",
    "ephemeral": True,
    "auth": "chatgpt",
    "timeout_seconds": 600,
}
LOCAL = {"model": "qwen4-35b-a3b@basalt", "managed_basalt": False,
         "url": "http://127.0.0.1:1234/v1/chat/completions"}
MANAGED = {
    "model": LOCAL["model"], "managed_basalt": True,
    "pack": "jesdga/Qwen4-35B-A3B-Basalt", "runtime_verified": False,
    "launch": "lsplug run --", "host": "127.0.0.1", "port": "ephemeral",
    "max_context": "32768", "max_running": 1, "ple_io": "direct",
    "shutdown": "after_request",
}


def cases():
    yield "default local", {}, LOCAL
    yield "existing llama-swap", {"provider": "local", "managed_basalt": False}, LOCAL
    yield "managed Basalt", {"provider": "local", "managed_basalt": True}, MANAGED
    sub = {"provider": "subscription"}
    yield "default subscription", sub, dict(SUBSCRIPTION, model="gpt-6.3-astra", effort="medium")
    for model, (default, supported) in MODELS.items():
        settings = dict(sub, model=model)
        expected = dict(SUBSCRIPTION, model=model)
        yield f"{model} default", settings, dict(expected, effort=default)
        for effort in EFFORTS:
            check = dict(expected, effort=effort) if effort in supported else f"does not support {effort}"
            yield f"{model} {effort}", dict(settings, effort=effort), check
    yield "unknown model", dict(sub, model="unlisted"), "unknown variant"
    yield "unknown effort", dict(sub, effort="faster"), "unknown variant"
    yield "unknown provider", {"provider": "unlisted"}, "unknown variant"
    yield "unknown option", dict(sub, unexpected=True), "unknown field"


def isolated_environment(root):
    # No inherited credentials, binary search paths, account folders or model paths.
    env = {k: os.environ[k] for k in ("SystemRoot", "WINDIR", "SystemDrive") if k in os.environ}
    for key in ("INGODVDO_DATA", "USERPROFILE", "HOME", "CODEX_HOME", "LOCALAPPDATA", "APPDATA"):
        env[key] = str(root / key)
    return dict(env, PATH=str(root), TEMP=str(root), TMP=str(root), CUDA_VISIBLE_DEVICES="-1")


def validate(title, completed, expected):
    if isinstance(expected, str):
        error = completed.stderr.decode("utf-8", errors="replace").strip()
        if completed.returncode != 1 or completed.stdout.strip() or expected not in error:
            raise RuntimeError(f"{title}: expected validation error containing {expected!r}")
        return {"case": title, "rejected": error}

    completed.check_returncode()
    plan = json.loads(completed.stdout)
    if not isinstance(plan, dict):
        raise RuntimeError(f"{title}: expected a JSON object")
    checks = {"dry_run": True, "gpu_used": False, **expected}
    for key, value in checks.items():
        if type(plan.get(key)) is not type(value) or plan[key] != value:
            raise RuntimeError(f"{title}: expected {key}={value!r}")
    if expected.get("provider") == "subscription":
        if "url" in plan or "launch" in plan:
            raise RuntimeError(f"{title}: subscription routed to local inference")
    elif plan.get("provider", "local") != "local" or "auth" in plan:
        raise RuntimeError(f"{title}: local plan refers to a subscription")
    return {"case": title, "plan": checks}


def verify(exe):
    command = [str(exe.resolve(strict=True)), "--cli"]
    results = []
    with tempfile.TemporaryDirectory(prefix="ingod-brain-plan-") as temp:
        root = Path(temp)
        env = isolated_environment(root)
        for title, brain, expected in cases():
            payload = json.dumps({"op": "brain_plan", "brain": brain}).encode("utf-8")
            completed = subprocess.run(
                command, input=payload, cwd=root, env=env, capture_output=True, timeout=30,
                creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
            )
            if any(root.iterdir()):
                raise RuntimeError(f"{title}: dry run created a profile or wrote files")
            results.append(validate(title, completed, expected))
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, default=ROOT / "target/release/ingodvdo.exe")
    args = parser.parse_args()
    print(json.dumps(verify(args.exe), indent=2, ensure_ascii=False))
