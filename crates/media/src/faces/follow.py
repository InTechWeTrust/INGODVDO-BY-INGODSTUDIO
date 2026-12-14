# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
"""Face-follow FaceFix helper, run on the CPU with numpy, Pillow and onnxruntime.

The method follows PixelAI Labs' H3 FaceFix workflow (MIT, see THIRD_PARTY_NOTICES.md): find one
face on every frame, smooth its track, cut a square around it and scale it up so Tela redraws the
face large, then put the redraw back through a soft mask that fades out on faces that are already
big. Faces are found with face_yolov8n (Bingsu/adetailer, Apache-2.0) exported to ONNX.

  track <clip> <model> <work> <ffmpeg> <ffprobe> <pick> <zoom> <frames>
      writes work/crop.mp4, work/crop_mask.mp4, work/full_mask.mp4 and work/track.json
  paste <clip> <redraw> <work> <ffmpeg> <ffprobe> <out>
      writes out: the clip with the redrawn face, its own sound kept

Progress and problems go to stderr as one line each, starting with "facefix".
"""
import json
import subprocess
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

DETECT_SIZE = 640
CONFIDENCE = 0.3
CROP_FACTOR = 2.5  # the square is this many face sizes wide
MASK_GROW = 1.25  # the soft oval covers this much more than the face box
SMOOTH = 5  # frames each side averaged into the track
FADE_FULL, FADE_NONE = 110.0, 180.0  # face size in px on a 1080-high frame


def say(text):
    print(f"facefix: {text}", file=sys.stderr, flush=True)


def probe(ffprobe, clip):
    out = subprocess.run(
        [ffprobe, "-v", "error", "-select_streams", "v:0", "-count_packets",
         "-show_entries", "stream=width,height,nb_read_packets", "-of", "json", clip],
        capture_output=True, text=True, check=True,
    ).stdout
    stream = json.loads(out)["streams"][0]
    return int(stream["width"]), int(stream["height"]), int(stream["nb_read_packets"])


def frames_of(ffmpeg, clip, width, height):
    """Every frame of `clip` as an RGB array, one at a time."""
    proc = subprocess.Popen(
        [ffmpeg, "-v", "error", "-nostdin", "-i", clip, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
        stdout=subprocess.PIPE,
    )
    size = width * height * 3
    try:
        while True:
            raw = proc.stdout.read(size)
            if len(raw) < size:
                break
            yield np.frombuffer(raw, np.uint8).reshape(height, width, 3)
    finally:
        proc.stdout.close()
        proc.wait()


def writer(ffmpeg, path, width, height, gray, extra=()):
    return subprocess.Popen(
        [ffmpeg, "-v", "error", "-nostdin", "-y", "-f", "rawvideo", "-pix_fmt", "gray" if gray else "rgb24",
         "-s", f"{width}x{height}", "-r", "24", "-i", "-", *extra,
         "-c:v", "libx264", "-crf", "12", "-preset", "medium", "-pix_fmt", "yuv420p", path],
        stdin=subprocess.PIPE,
    )


def finish(proc):
    proc.stdin.close()
    if proc.wait() != 0:
        raise SystemExit("facefix: FFmpeg could not write a video")


def detect(session, frame):
    """Face boxes [x0, y0, x1, y1, score] on one frame (letterboxed to 640, then mapped back)."""
    height, width = frame.shape[:2]
    scale = DETECT_SIZE / max(width, height)
    w, h = max(1, round(width * scale)), max(1, round(height * scale))
    board = np.full((DETECT_SIZE, DETECT_SIZE, 3), 114, np.uint8)
    left, top = (DETECT_SIZE - w) // 2, (DETECT_SIZE - h) // 2
    board[top:top + h, left:left + w] = np.asarray(Image.fromarray(frame).resize((w, h), Image.BILINEAR))
    blob = (board.astype(np.float32) / 255.0).transpose(2, 0, 1)[None]
    out = session.run(None, {session.get_inputs()[0].name: blob})[0][0]  # (5, anchors)
    keep = out[4] >= CONFIDENCE
    if not keep.any():
        return np.zeros((0, 5), np.float32)
    cx, cy, bw, bh, score = out[:, keep]
    boxes = np.stack([cx - bw / 2, cy - bh / 2, cx + bw / 2, cy + bh / 2], 1)
    boxes -= [left, top, left, top]
    boxes /= scale
    order = np.argsort(-score)
    chosen = []
    while order.size:
        best = order[0]
        chosen.append(best)
        rest = order[1:]
        x0 = np.maximum(boxes[best, 0], boxes[rest, 0])
        y0 = np.maximum(boxes[best, 1], boxes[rest, 1])
        x1 = np.minimum(boxes[best, 2], boxes[rest, 2])
        y1 = np.minimum(boxes[best, 3], boxes[rest, 3])
        inter = np.clip(x1 - x0, 0, None) * np.clip(y1 - y0, 0, None)
        area = lambda b: (b[..., 2] - b[..., 0]) * (b[..., 3] - b[..., 1])
        iou = inter / (area(boxes[best]) + area(boxes[rest]) - inter + 1e-6)
        order = rest[iou < 0.45]
    return np.column_stack([boxes[chosen], score[chosen]])


def follow(found, pick):
    """One face through the clip: the largest (or smallest) face where faces first show, then on
    each frame the face nearest the last one. Frames without it are filled in between."""
    track = [None] * len(found)
    start = next((i for i, boxes in enumerate(found) if len(boxes)), None)
    if start is None:
        raise SystemExit("facefix: no face found in the clip")
    sizes = lambda b: (b[:, 2] - b[:, 0]) * (b[:, 3] - b[:, 1])
    first = found[start]
    last = first[int(np.argmax(sizes(first)) if pick == "largest" else np.argmin(sizes(first)))][:4]
    track[start] = last
    for i in list(range(start + 1, len(found))) + list(range(start - 1, -1, -1)):
        if i == start - 1:
            last = track[start]
        boxes = found[i]
        if len(boxes):
            centres = (boxes[:, :2] + boxes[:, 2:4]) / 2
            here = (last[:2] + last[2:]) / 2
            reach = max(last[2] - last[0], last[3] - last[1])
            dist = np.hypot(*(centres - here).T)
            near = int(np.argmin(dist))
            if dist[near] <= reach:
                last = boxes[near][:4]
                track[i] = last
    known = [i for i, box in enumerate(track) if box is not None]
    filled = np.array([np.interp(range(len(track)), known, [track[i][k] for i in known]) for k in range(4)]).T
    return filled, len(track) - len(known)


def smooth(track):
    centre = (track[:, :2] + track[:, 2:]) / 2
    size = np.maximum(track[:, 2] - track[:, 0], track[:, 3] - track[:, 1])
    kernel = np.ones(2 * SMOOTH + 1) / (2 * SMOOTH + 1)
    pad = lambda a: np.pad(a, (SMOOTH, SMOOTH), mode="edge")
    cx = np.convolve(pad(centre[:, 0]), kernel, "valid")
    cy = np.convolve(pad(centre[:, 1]), kernel, "valid")
    s = np.convolve(pad(size), kernel, "valid")
    return cx, cy, s


def crop_square(frame, x0, y0, side):
    """The square at (x0, y0), edge pixels repeated where it leaves the frame."""
    height, width = frame.shape[:2]
    xs = np.clip(np.arange(x0, x0 + side), 0, width - 1)
    ys = np.clip(np.arange(y0, y0 + side), 0, height - 1)
    return frame[ys][:, xs]


def oval(size, box, blur):
    """A soft oval over `box` (x0, y0, x1, y1) on a size x size gray picture."""
    picture = Image.new("L", size, 0)
    ImageDraw.Draw(picture).ellipse([float(v) for v in box], fill=255)
    blur = float(blur)
    return picture.filter(ImageFilter.GaussianBlur(blur)) if blur > 0 else picture


def track_cmd(clip, model, work, ffmpeg, ffprobe, pick, zoom, frames):
    import onnxruntime

    zoom, frames = int(zoom), int(frames)
    width, height, count = probe(ffprobe, clip)
    session = onnxruntime.InferenceSession(model, providers=["CPUExecutionProvider"])
    found = [detect(session, frame) for frame in frames_of(ffmpeg, clip, width, height)]
    say(f"faces found on {sum(1 for f in found if len(f))} of {len(found)} frames")
    track, gaps = follow(found, pick)
    cx, cy, size = smooth(track)
    sides = np.clip(np.round(size * CROP_FACTOR), 64, None).astype(int)
    lefts = np.round(cx - sides / 2).astype(int)
    tops = np.round(cy - sides / 2).astype(int)
    short = min(width, height)
    fades = np.clip((FADE_NONE - size * 1080.0 / short) / (FADE_NONE - FADE_FULL), 0.0, 1.0)
    crop = writer(ffmpeg, f"{work}/crop.mp4", zoom, zoom, False)
    crop_mask = writer(ffmpeg, f"{work}/crop_mask.mp4", zoom, zoom, True)
    full_mask = writer(ffmpeg, f"{work}/full_mask.mp4", width, height, True)
    for i, frame in enumerate(frames_of(ffmpeg, clip, width, height)):
        side, x0, y0 = int(sides[i]), int(lefts[i]), int(tops[i])
        picture = Image.fromarray(crop_square(frame, x0, y0, side)).resize((zoom, zoom), Image.LANCZOS)
        crop.stdin.write(picture.tobytes())
        half = size[i] * MASK_GROW / 2
        local = (zoom / side) * np.array([cx[i] - x0 - half, cy[i] - y0 - half, cx[i] - x0 + half, cy[i] - y0 + half])
        crop_mask.stdin.write(oval((zoom, zoom), local, zoom * 0.02).tobytes())
        whole = [cx[i] - half, cy[i] - half, cx[i] + half, cy[i] + half]
        full_mask.stdin.write(oval((width, height), whole, max(2.0, half * 0.15)).tobytes())
    # Tela redraws as many frames as the canvas has: hold the last crop to the frame count asked.
    for _ in range(max(0, frames - len(found))):
        crop.stdin.write(picture.tobytes())
        crop_mask.stdin.write(oval((zoom, zoom), local, zoom * 0.02).tobytes())
    for proc in (crop, crop_mask, full_mask):
        finish(proc)
    with open(f"{work}/track.json", "w", encoding="utf-8") as file:
        json.dump({
            "width": width, "height": height, "frames": len(found), "zoom": zoom, "filled": gaps,
            "sides": sides.tolist(), "lefts": lefts.tolist(), "tops": tops.tolist(),
            "cx": cx.tolist(), "cy": cy.tolist(), "size": size.tolist(), "fade": fades.tolist(),
        }, file)
    say(f"tracked one face, {gaps} frames filled, fade {fades.min():.2f}-{fades.max():.2f}")


def paste_cmd(clip, redraw, work, ffmpeg, ffprobe, out):
    with open(f"{work}/track.json", encoding="utf-8") as file:
        track = json.load(file)
    width, height, zoom = track["width"], track["height"], track["zoom"]
    result = writer(ffmpeg, out, width, height, False, ["-i", clip, "-map", "0:v:0", "-map", "1:a?", "-c:a", "copy"])
    redrawn = frames_of(ffmpeg, redraw, zoom, zoom)
    for i, frame in enumerate(frames_of(ffmpeg, clip, width, height)):
        face = next(redrawn, None)
        if face is None:
            raise SystemExit("facefix: the redraw has fewer frames than the clip")
        fade = track["fade"][i]
        if fade <= 0.0:
            result.stdin.write(frame.tobytes())
            continue
        side, x0, y0 = track["sides"][i], track["lefts"][i], track["tops"][i]
        half = track["size"][i] * MASK_GROW / 2
        cx, cy = track["cx"][i] - x0, track["cy"][i] - y0
        alpha = np.asarray(oval((side, side), [cx - half, cy - half, cx + half, cy + half], max(2.0, side * 0.02)), np.float32)
        alpha *= fade / 255.0
        patch = np.asarray(Image.fromarray(face).resize((side, side), Image.LANCZOS), np.float32)
        # Only the part of the square inside the frame is written back.
        fx0, fy0 = max(0, x0), max(0, y0)
        fx1, fy1 = min(width, x0 + side), min(height, y0 + side)
        if fx1 <= fx0 or fy1 <= fy0:
            result.stdin.write(frame.tobytes())
            continue
        px0, py0 = fx0 - x0, fy0 - y0
        px1, py1 = px0 + (fx1 - fx0), py0 + (fy1 - fy0)
        frame = frame.copy()
        base = frame[fy0:fy1, fx0:fx1].astype(np.float32)
        a = alpha[py0:py1, px0:px1, None]
        frame[fy0:fy1, fx0:fx1] = np.clip(base * (1 - a) + patch[py0:py1, px0:px1] * a + 0.5, 0, 255).astype(np.uint8)
        result.stdin.write(frame.tobytes())
    finish(result)
    say("pasted the redrawn face back")


if __name__ == "__main__":
    command, *args = sys.argv[1:]
    {"track": track_cmd, "paste": paste_cmd}[command](*args)
