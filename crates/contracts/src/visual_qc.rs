// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use serde::{Deserialize, Serialize};

/// Sampled anomalies call for review. Approval belongs to the user's separate review action.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct VisualReport {
    pub samples: u32,
    pub interval_ms: u32,
    pub findings: Vec<VisualFinding>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct VisualFinding {
    pub kind: VisualIssue,
    /// First and last sampled timestamps, inclusive. A single frame has identical times.
    pub start_ms: u32,
    pub end_ms: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualIssue {
    Black,
    White,
    Flat,
    Static,
}

impl VisualReport {
    pub fn has_warnings(&self) -> bool {
        !self.findings.is_empty()
    }

    /// Bounded text for existing take review notes. Detailed evidence stays available via rescan.
    pub fn summary(&self) -> String {
        let mut parts = vec![format!("Clip check · {} samples", self.samples)];
        if !self.has_warnings() {
            parts.push("no sampled anomalies".to_owned());
        }
        for finding in self.findings.iter().take(6) {
            parts.push(format!(
                "{:?} {:.2}–{:.2} s",
                finding.kind,
                f64::from(finding.start_ms) / 1000.0,
                f64::from(finding.end_ms) / 1000.0
            ));
        }
        if self.findings.len() > 6 {
            parts.push(format!("+{} more", self.findings.len() - 6));
        }
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(count: u32) -> VisualReport {
        let findings = (0..count)
            .map(|index| VisualFinding {
                kind: VisualIssue::Static,
                start_ms: index * 2_000 + 250,
                end_ms: index * 2_000 + 1_750,
            })
            .collect();
        VisualReport {
            samples: 120,
            interval_ms: 250,
            findings,
        }
    }

    #[test]
    fn absence_of_warnings_reports_only_sampled_coverage() {
        let clean = report(0);
        assert!(!clean.has_warnings());
        assert_eq!(
            clean.summary(),
            "Clip check · 120 samples · no sampled anomalies"
        );
    }

    #[test]
    fn notes_keep_six_time_ranges_and_count_only_excess_findings() {
        let six = report(6);
        assert!(six.has_warnings());
        let summary = six.summary();
        assert!(summary.contains("Static 0.25–1.75 s"));
        assert!(summary.ends_with("Static 10.25–11.75 s"));
        assert_eq!(summary.matches("Static ").count(), 6);
        for count in [7, 19, 120] {
            let longer = report(count);
            assert_eq!(longer.summary(), format!("{summary} · +{} more", count - 6));
            assert_eq!(longer.findings.len(), count as usize);
        }
    }
}
