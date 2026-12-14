# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
"""CPU MoveNet SinglePose to colored skeleton frames. The detector is optional."""
import hashlib
import sys

from PIL import Image, ImageDraw
import numpy as np

# Indices follow the 17 COCO landmarks. The extra index is the midpoint of the shoulders.
BONES = ((17, 6), (17, 5), (6, 8), (8, 10), (5, 7), (7, 9),
         (17, 12), (12, 14), (14, 16), (17, 11), (11, 13), (13, 15),
         (17, 0), (0, 2), (2, 4), (0, 1), (1, 3))
COLORS = ("#ff0000", "#ff5500", "#ffaa00", "#ffff00", "#aaff00", "#55ff00",
          "#00ff00", "#00ff55", "#00ffaa", "#00ffff", "#00aaff", "#0055ff",
          "#0000ff", "#5500ff", "#aa00ff", "#ff00ff", "#ff00aa")


def project(points, width, height):
    scale = max(width, height)
    def xy(y, x, confidence):
        px = (x - 0.5) * scale + width / 2
        py = (y - 0.5) * scale + height / 2
        if 0.25 <= confidence <= 1 and 0 <= px < width and 0 <= py < height:
            return round(px), round(py)
        return None
    joints = [xy(*point) for point in points]
    neck = None
    if joints[5] and joints[6]:
        neck = tuple((a + b) // 2 for a, b in zip(joints[5], joints[6]))
    return joints + [neck]


def skeleton(points, width, height):
    joints = project(points, width, height)
    image = Image.new("RGB", (width, height))
    draw = ImageDraw.Draw(image)
    radius = max(2, round(min(width, height) * 0.007))
    links = 0
    for (start, end), color in zip(BONES, COLORS):
        if joints[start] and joints[end]:
            draw.line([joints[start], joints[end]], color, width=radius)
            links += 1
    for i, joint in enumerate(joints):
        if joint:
            x, y = joint
            draw.ellipse((x-radius, y-radius, x+radius, y+radius), fill=COLORS[i % len(COLORS)])
    return image, links


def render(model, expected, width, height, frames):
    import onnxruntime as ort
    with open(model, "rb") as f:
        raw = f.read(9_413_269)
    if hashlib.sha256(raw).hexdigest() != expected:
        raise ValueError("MoveNet weights changed")
    opt = ort.SessionOptions()
    opt.intra_op_num_threads = 2
    session = ort.InferenceSession(raw, opt, providers=["CPUExecutionProvider"])
    if session.get_providers() != ["CPUExecutionProvider"]:
        raise ValueError("CPU provider required")
    tensor = session.get_inputs()[0]
    dtype = {"tensor(int32)": np.int32, "tensor(float)": np.float32, "tensor(uint8)": np.uint8}[tensor.type]
    found = 0
    with open("frames.rgb", "rb") as data:
        for i in range(frames):
            pix = np.frombuffer(data.read(192*192*3), np.uint8).reshape(1, 192, 192, 3)
            if tensor.shape[1] == 3:
                pix = pix.transpose(0, 3, 1, 2)
            points = session.run(None, {tensor.name: pix.astype(dtype)})[0].reshape(17, 3)
            image, links = skeleton(points, width, height)
            found += links >= 2
            image.save(f"pose-{i:05d}.png", compress_level=1)
    if not found:
        raise ValueError("No reliable pose detected. Choose a clear single person.")


if __name__ == "__main__":
    render(*sys.argv[1:3], *map(int, sys.argv[3:]))
