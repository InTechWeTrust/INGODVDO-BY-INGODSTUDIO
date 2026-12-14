# Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
"""Run in Speech Python with Pillow and NumPy. Does not fetch MoveNet or run inference."""
import importlib.util
from pathlib import Path
import tempfile
import unittest

source = Path(__file__).resolve().parents[1] / "crates/media/src/control_map/pose.py"
spec = importlib.util.spec_from_file_location("control_pose", source)
pose = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pose)


class PoseTests(unittest.TestCase):
    def test_removes_padding_and_clips_low_confidence(self):
        points = [[0.5, 0.5, 0.1]] * 17
        points[5:7] = [[0.45, 0.4, 0.95], [0.45, 0.6, 0.9]]
        points[0] = [0.1, 0.5, 0.9]
        joints = pose.project(points, 640, 360)
        self.assertEqual(joints[17], (320, 148))
        self.assertIsNone(joints[0])
        self.assertIsNone(joints[3])
        frame, links = pose.skeleton(points, 640, 360)
        self.assertEqual(links, 2)
        self.assertNotEqual(frame.getpixel((320,148)), (0,0,0))

    def test_portrait_reference_has_no_false_lines(self):
        points = [[0.5,0.02,0.8]] * 17
        frame, links = pose.skeleton(points, 384,640)
        self.assertEqual(links,0)
        self.assertIsNone(frame.getbbox())

    def test_detector_digest_checked_before_inference(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "fixture.onnx"
            path.write_bytes(b"invalid model")
            with self.assertRaisesRegex(ValueError,"weights changed"):
                pose.render(path,"bad digest",640,360,1)


if __name__ == "__main__":
    unittest.main()
