// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use serde::{Deserialize, Serialize};

/// Face positions only. No identities or embeddings are collected.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct FaceReport {
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub interval_ms: u32,
    pub faces: Vec<FaceFinding>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct FaceFinding {
    pub at_ms: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub confidence: f32,
    /// Face height rescaled to a frame whose shorter side is 1080 pixels.
    pub short_side_1080: f32,
    pub risks: Vec<FaceRisk>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceRisk {
    Small,
    Soft,
    Blocky,
    Landmarks,
}

impl FaceFinding {
    pub fn eligible(&self) -> bool {
        self.short_side_1080 > 0.0 && self.short_side_1080 < 180.0
    }

    /// Padded source-pixel rectangle for review or a user-selected still frame mask.
    /// A sample cannot define a track for a moving person.
    pub fn mask_rect(&self, canvas_width: u32, canvas_height: u32) -> Option<[u32; 4]> {
        let span = |origin: u32, length: u32, limit: u32| {
            let end = origin.checked_add(length)?;
            if length == 0 || end > limit {
                return None;
            }
            let pad = length.checked_mul(16)?.div_ceil(100);
            let start = origin.saturating_sub(pad);
            Some((start, end.saturating_add(pad).min(limit) - start))
        };
        let (x, width) = span(self.x, self.width, canvas_width)?;
        let (y, height) = span(self.y, self.height, canvas_height)?;
        Some([x, y, width, height])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(x: u32, y: u32) -> FaceFinding {
        FaceFinding {
            x,
            y,
            width: 100,
            height: 50,
            at_ms: 1_250,
            confidence: 0.92,
            short_side_1080: 50.0,
            risks: vec![FaceRisk::Small],
        }
    }

    #[test]
    fn repair_rect_pads_each_side_and_stays_inside_source() {
        assert!(face(0, 0).eligible());
        assert!(
            !FaceFinding {
                short_side_1080: 180.,
                ..face(0, 0)
            }
            .eligible()
        );
        assert_eq!(face(100, 50).mask_rect(320, 180), Some([84, 42, 132, 66]));
        assert_eq!(face(0, 0).mask_rect(320, 180), Some([0, 0, 116, 58]));
        assert_eq!(
            face(220, 130).mask_rect(320, 180),
            Some([204, 122, 116, 58])
        );
        assert_eq!(face(221, 130).mask_rect(320, 180), None);
        assert_eq!(face(u32::MAX, 0).mask_rect(320, 180), None);
        assert_eq!(
            FaceFinding {
                width: 0,
                ..face(0, 0)
            }
            .mask_rect(320, 180),
            None
        );
    }
}
