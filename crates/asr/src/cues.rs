// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Timed Thai subtitles with no aligner model. The sound is cut where it stays quiet, each stretch
//! is heard by OpenThai, and every token keeps the 80 ms encoder frame it was read on. With a
//! script, the script's letters are matched to the heard letters and each line takes their times;
//! a line start or end next to a pause is then moved to where the sound itself starts or stops.

use crate::{
    SAMPLE_RATE,
    openthai::{OpenThai, Token},
};
use anyhow::Result;
use serde::Serialize;

/// 20 ms loudness frames; quiet = more than 35 dB under the loudest frame.
const LOUD_FRAME: usize = 320;
const FLOOR_DB: f64 = 35.0;
/// A stretch of speech ends where the sound stays quiet this long.
const PIECE_GAP_S: f64 = 0.4;
const PAD_S: f64 = 0.1;
/// Longest piece the encoder hears at once; longer stretches are cut at their pauses.
const MAX_PIECE_S: f64 = 300.0;
/// A cue start or end this far from the next line counts as next to a pause.
const PAUSE_S: f64 = 0.3;
const CUE_CHARS: usize = 32;
/// About how long one unheard letter at a line's edge takes to say.
const UNHEARD_S: f64 = 0.4;
const MIN_CUE_S: f64 = 0.7;
const CUE_SPACE_S: f64 = 0.04;
const FRAME_S: f64 = LOUD_FRAME as f64 / SAMPLE_RATE as f64;
/// A dip this short inside a word (a stop, a fading syllable) does not end its loud run.
const DIP_FRAMES: isize = 5;

#[derive(Clone, Debug, Serialize)]
pub struct Cue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// One heard token in clip seconds, with its own text.
#[derive(Clone, Debug)]
struct Said {
    text: String,
    start: f64,
    end: f64,
}

/// One stretch of speech and what was heard in it.
pub struct Stretch {
    pub start: f64,
    pub end: f64,
    pub text: String,
    said: Vec<Said>,
}

/// Everything heard in a recording.
pub struct Hearing {
    pub stretches: Vec<Stretch>,
    loud: Vec<bool>,
}

impl Hearing {
    /// The words, one stretch of speech after another.
    pub fn text(&self) -> String {
        self.stretches.iter().map(|stretch| stretch.text.as_str()).filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n")
    }
}

/// Which 20 ms frames are loud.
fn loudness(x: &[f32]) -> Vec<bool> {
    let levels: Vec<f64> = (0..x.len().saturating_sub(LOUD_FRAME).max(1))
        .step_by(LOUD_FRAME)
        .map(|start| {
            let frame = &x[start..(start + LOUD_FRAME).min(x.len())];
            let power = frame.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / frame.len().max(1) as f64;
            10.0 * (power + 1e-12).log10()
        })
        .collect();
    let top = levels.iter().copied().fold(f64::MIN, f64::max);
    levels.iter().map(|level| *level > top - FLOOR_DB).collect()
}

/// Seconds of speech, cut where the sound stays quiet >= 0.4 s, each padded 0.1 s.
fn speech_pieces(loud: &[bool], duration: f64) -> Vec<(f64, f64)> {
    let mut pieces = Vec::new();
    let mut current: Option<(usize, usize)> = None;
    for (index, _) in loud.iter().enumerate().filter(|(_, loud)| **loud) {
        current = match current {
            Some((a, previous)) if (index - previous) as f64 * FRAME_S >= PIECE_GAP_S => {
                pieces.push((a, previous));
                Some((index, index))
            }
            Some((a, _)) => Some((a, index)),
            None => Some((index, index)),
        };
    }
    pieces.extend(current);
    pieces
        .into_iter()
        .map(|(a, b)| ((a as f64 * FRAME_S - PAD_S).max(0.0), ((b + 1) as f64 * FRAME_S + PAD_S).min(duration)))
        .collect()
}

/// Cut points (samples) so every piece is at most `max_s` long: the middle of the longest pause in
/// the last 40% of each window, or its quietest 0.2 s when it has no pause (edge_onnx.split_at_pauses).
fn split_at_pauses(x: &[f32], max_s: f64) -> Vec<usize> {
    let (hop, win) = (SAMPLE_RATE / 100, SAMPLE_RATE * 25 / 1000);
    let n = (1 + x.len().saturating_sub(win) / hop).max(1);
    let db: Vec<f64> = (0..n)
        .map(|i| {
            let frame = &x[(i * hop).min(x.len())..(i * hop + win).min(x.len())];
            let power = frame.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / frame.len().max(1) as f64;
            20.0 * ((power + 1e-12).sqrt() + 1e-9).log10()
        })
        .collect();
    let percentile = |p: f64| {
        let mut sorted = db.clone();
        sorted.sort_by(f64::total_cmp);
        sorted[((sorted.len() - 1) as f64 * p).round() as usize]
    };
    let threshold = (percentile(0.10) + 8.0).max(percentile(0.95) - 35.0);
    let quiet: Vec<bool> = db.iter().map(|value| *value < threshold).collect();
    let (min_frames, max_frames) = ((max_s * 0.6 * 100.0) as usize, (max_s * 100.0) as usize);
    let mut cuts = Vec::new();
    let mut t0 = 0;
    while n - t0 > max_frames {
        let (lo, hi) = (t0 + min_frames, (t0 + max_frames).min(n));
        let (mut best, mut best_len, mut run) = (None, 0, 0);
        for (i, quiet) in quiet.iter().enumerate().take(hi).skip(lo) {
            if *quiet {
                run += 1;
                if run > best_len {
                    best_len = run;
                    best = Some(i - run / 2);
                }
            } else {
                run = 0;
            }
        }
        let cut = match best {
            Some(at) if best_len >= 25 => at,
            _ => {
                let span = &db[lo..hi];
                let sums: Vec<f64> = span.windows(20.min(span.len())).map(|w| w.iter().sum()).collect();
                lo + sums.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(i, _)| i) + 10
            }
        };
        cuts.push(cut * hop);
        t0 = cut.max(t0 + 1);
    }
    cuts
}

/// Stretches of speech in clip seconds, cut where the sound stays quiet, none longer than `max_s`
/// (a longer one is cut at its pauses).
pub fn stretches(x: &[f32], max_s: f64) -> Vec<(f64, f64)> {
    let loud = loudness(x);
    let rate = SAMPLE_RATE as f64;
    let mut out = Vec::new();
    for (a, b) in speech_pieces(&loud, crate::seconds(x)) {
        let sound = &x[(a * rate) as usize..((b * rate) as usize).min(x.len())];
        if b - a <= max_s {
            out.push((a, b));
            continue;
        }
        let mut bounds = vec![0];
        bounds.extend(split_at_pauses(sound, max_s));
        bounds.push(sound.len());
        out.extend(bounds.windows(2).map(|pair| (a + pair[0] as f64 / rate, a + pair[1] as f64 / rate)));
    }
    out
}

/// The text of each token, by itself (byte pieces joined with the token they belong to).
fn token_texts(model: &OpenThai, tokens: &[Token]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    let mut pending: Vec<usize> = Vec::new();
    let mut frame = 0;
    for token in tokens {
        let piece = model.pieces().piece(token.id);
        if piece.starts_with("<0x") {
            if pending.is_empty() {
                frame = token.frame;
            }
            pending.push(token.id);
            continue;
        }
        if !pending.is_empty() {
            out.push((model.pieces().decode(&pending), frame));
            pending.clear();
        }
        out.push((piece.replace('\u{2581}', " "), token.frame));
    }
    if !pending.is_empty() {
        out.push((model.pieces().decode(&pending), frame));
    }
    out
}

/// Hear a recording: cut at quiet, each stretch heard on its own, every token with its times.
pub fn hear(model: &mut OpenThai, x: &[f32]) -> Result<Hearing> {
    let loud = loudness(x);
    let duration = crate::seconds(x);
    let step = model.frame_seconds();
    let mut stretches = Vec::new();
    for (a, b) in speech_pieces(&loud, duration) {
        let (from, to) = ((a * SAMPLE_RATE as f64) as usize, ((b * SAMPLE_RATE as f64) as usize).min(x.len()));
        let sound = &x[from..to];
        let mut bounds = vec![0];
        if sound.len() as f64 > MAX_PIECE_S * SAMPLE_RATE as f64 {
            bounds.extend(split_at_pauses(sound, MAX_PIECE_S));
        }
        bounds.push(sound.len());
        let (mut said, mut texts) = (Vec::new(), Vec::new());
        for pair in bounds.windows(2) {
            let offset = a + pair[0] as f64 / SAMPLE_RATE as f64;
            let piece_end = a + pair[1] as f64 / SAMPLE_RATE as f64;
            let heard = model.hear(&sound[pair[0]..pair[1]])?;
            let pieces = token_texts(model, &heard.tokens);
            for (index, (text, frame)) in pieces.iter().enumerate() {
                let start = offset + *frame as f64 * step;
                let next = pieces.get(index + 1).map(|(_, next)| offset + *next as f64 * step);
                let end = match next {
                    Some(next) if next > start => next,
                    _ => (start + step).min(piece_end),
                };
                said.push(Said { text: text.clone(), start, end });
            }
            if !heard.text.trim().is_empty() {
                texts.push(heard.text.trim().to_string());
            }
        }
        let text = texts.join(" ");
        if !text.is_empty() {
            stretches.push(Stretch { start: a, end: b, text, said });
        }
    }
    Ok(Hearing { stretches, loud })
}

/// Letters that carry sound: no spaces, punctuation or repeat marks.
fn sounding(ch: char) -> bool {
    !(ch.is_whitespace() || "\u{0E46}.,!?…\"'“”‘’()-–—:;/".contains(ch))
}

/// Characters as they take room on screen (Thai vowel and tone marks above or below take none).
pub fn shown(text: &str) -> usize {
    text.chars().filter(|ch| !matches!(*ch as u32, 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E)).count()
}

impl Hearing {
    fn loud_at(&self, frame: isize) -> bool {
        frame >= 0 && self.loud.get(frame as usize).copied().unwrap_or(false)
    }

    /// Where the sound starts for a line heard from `start`: back to the start of its loud run
    /// (not before `floor`), or on to the first loud frame within 0.3 s.
    fn onset(&self, start: f64, floor: f64) -> f64 {
        let mut frame = (start / FRAME_S).floor() as isize;
        let lowest = (floor / FRAME_S).ceil() as isize;
        if self.loud_at(frame) {
            while let Some(earlier) = (1..=DIP_FRAMES).map(|back| frame - back).find(|f| *f >= lowest && self.loud_at(*f)) {
                frame = earlier;
            }
            return (frame as f64 * FRAME_S).max(floor);
        }
        let limit = frame + (PAUSE_S / FRAME_S) as isize;
        while frame < limit {
            frame += 1;
            if self.loud_at(frame) {
                return frame as f64 * FRAME_S;
            }
        }
        start
    }

    /// Where the sound stops for a line heard until `end`: on to the end of its loud run (not past
    /// `ceiling`), or back to the last loud frame within 0.3 s.
    fn offset(&self, end: f64, ceiling: f64) -> f64 {
        let mut frame = (end / FRAME_S).floor() as isize - 1;
        let highest = (ceiling / FRAME_S).floor() as isize - 1;
        if self.loud_at(frame) {
            while let Some(later) = (1..=DIP_FRAMES).map(|on| frame + on).find(|f| *f <= highest && self.loud_at(*f)) {
                frame = later;
            }
            return ((frame + 1) as f64 * FRAME_S).min(ceiling);
        }
        let limit = frame - (PAUSE_S / FRAME_S) as isize;
        while frame > limit {
            frame -= 1;
            if self.loud_at(frame) {
                return (frame + 1) as f64 * FRAME_S;
            }
        }
        end
    }

    /// The first loud moment from `from` (not before `floor`), else `keep`.
    fn sound_from(&self, from: f64, floor: f64, keep: f64) -> f64 {
        let (lo, hi) = ((from.max(floor) / FRAME_S).ceil() as isize, (keep / FRAME_S).floor() as isize);
        (lo..hi).find(|frame| self.loud_at(*frame)).map_or(keep, |frame| frame as f64 * FRAME_S)
    }

    /// The last loud moment up to `until` (not after `ceiling`), else `keep`.
    fn sound_until(&self, until: f64, ceiling: f64, keep: f64) -> f64 {
        let (lo, hi) = ((keep / FRAME_S).ceil() as isize, (until.min(ceiling) / FRAME_S).floor() as isize);
        (lo..hi).rev().find(|frame| self.loud_at(*frame)).map_or(keep, |frame| (frame + 1) as f64 * FRAME_S)
    }

    /// Move cue edges that sit next to a pause onto the sound itself.
    fn settle(&self, cues: &mut [Cue]) {
        for index in 0..cues.len() {
            let floor = if index == 0 { 0.0 } else { cues[index - 1].end };
            if cues[index].start - floor >= PAUSE_S || index == 0 {
                cues[index].start = self.onset(cues[index].start, floor);
            }
        }
        for index in 0..cues.len() {
            let ceiling = cues.get(index + 1).map_or(self.loud.len() as f64 * FRAME_S, |next| next.start);
            if ceiling - cues[index].end >= PAUSE_S || index + 1 == cues.len() {
                cues[index].end = self.offset(cues[index].end, ceiling).max(cues[index].start + FRAME_S);
            }
        }
    }

    /// One cue per stretch of speech, split at 32 shown characters (at the widest gap between tokens).
    pub fn cues(&self) -> Vec<Cue> {
        let mut out: Vec<Cue> = Vec::new();
        for stretch in &self.stretches {
            let said: Vec<&Said> = stretch.said.iter().filter(|s| !s.text.trim().is_empty()).collect();
            let mut begin = 0;
            while begin < said.len() {
                let mut end = begin;
                let mut width = 0;
                while end < said.len() && (end == begin || width + shown(said[end].text.trim()) <= CUE_CHARS) {
                    width += shown(said[end].text.trim());
                    end += 1;
                }
                if end < said.len() {
                    // Break at the widest gap in the second half of the cue, so a word is rarely cut.
                    let half = begin + (end - begin).div_ceil(2);
                    if let Some(best) = (half.max(begin + 1)..end)
                        .max_by(|a, b| (said[*a].start - said[*a - 1].end).total_cmp(&(said[*b].start - said[*b - 1].end)))
                        && said[best].start - said[best - 1].end > 0.0
                    {
                        end = best;
                    }
                }
                let text: String = said[begin..end].iter().map(|s| s.text.as_str()).collect::<String>().trim().to_string();
                out.push(Cue { start: said[begin].start, end: said[end - 1].end, text });
                begin = end;
            }
        }
        self.settle(&mut out);
        readable(&mut out);
        out
    }

    /// One cue per script line: the script's letters matched to the heard letters, each line timed
    /// by the letters it matched.
    pub fn script_cues(&self, lines: &[String]) -> Vec<Cue> {
        let mut letters: Vec<(char, f64, f64)> = Vec::new();
        for said in self.stretches.iter().flat_map(|stretch| &stretch.said) {
            letters.extend(said.text.chars().filter(|ch| sounding(*ch)).map(|ch| (ch, said.start, said.end)));
        }
        let mut wanted: Vec<char> = Vec::new();
        let mut line_of: Vec<usize> = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            for ch in line.chars().filter(|ch| sounding(*ch)) {
                wanted.push(ch);
                line_of.push(index);
            }
        }
        let heard: Vec<char> = letters.iter().map(|(ch, _, _)| *ch).collect();
        let mut matched: Vec<Option<usize>> = vec![None; wanted.len()];
        for op in similar::capture_diff_slices(similar::Algorithm::Myers, &wanted, &heard) {
            match op {
                similar::DiffOp::Equal { old_index, new_index, len } => {
                    for k in 0..len {
                        matched[old_index + k] = Some(new_index + k);
                    }
                }
                // A misheard run (a name, a word) takes the times of what was heard in its place.
                similar::DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                    for k in 0..old_len {
                        matched[old_index + k] = Some(new_index + k * new_len / old_len);
                    }
                }
                _ => {}
            }
        }
        let mut unheard = Vec::new();
        let mut cues: Vec<Option<Cue>> = lines
            .iter()
            .enumerate()
            .map(|(index, line)| {
                let mine: Vec<usize> =
                    line_of.iter().zip(&matched).filter(|(l, _)| **l == index).filter_map(|(_, m)| *m).collect();
                let (first, last) = (mine.first()?, mine.last()?);
                // Letters at the line's edges that nobody heard (a name, a soft first word) still took time.
                let edge = |rev: bool| {
                    let ours = line_of.iter().zip(&matched).filter(|(l, _)| **l == index);
                    if rev { ours.rev().take_while(|(_, m)| m.is_none()).count() } else { ours.take_while(|(_, m)| m.is_none()).count() }
                };
                unheard.push((index, edge(false), edge(true)));
                Some(Cue { start: letters[*first].1, end: letters[*last].2, text: line.trim().to_string() })
            })
            .collect();
        for (index, lead, trail) in unheard {
            let before = cues[..index].iter().rev().flatten().next().map_or(0.0, |cue| cue.end);
            let after = cues[index + 1..].iter().flatten().next().map_or(f64::MAX, |cue| cue.start);
            if let Some(cue) = cues[index].as_mut() {
                if lead > 0 {
                    cue.start = self.sound_from(cue.start - (lead as f64 * UNHEARD_S).min(1.5), before, cue.start);
                }
                if trail > 0 {
                    cue.end = self.sound_until(cue.end + (trail as f64 * UNHEARD_S).min(1.5), after, cue.end);
                }
            }
        }
        // A line nobody heard sits between its neighbours.
        for index in 0..cues.len() {
            if cues[index].is_none() {
                let before = cues[..index].iter().rev().flatten().next().map_or(0.0, |cue| cue.end);
                let after = cues[index + 1..].iter().flatten().next().map_or(before + 1.0, |cue| cue.start);
                cues[index] = Some(Cue { start: before, end: after.max(before), text: lines[index].trim().to_string() });
            }
        }
        let mut out: Vec<Cue> = cues.into_iter().flatten().collect();
        self.settle(&mut out);
        readable(&mut out);
        out
    }
}

/// At least 0.7 s on screen, never over the next cue.
fn readable(cues: &mut [Cue]) {
    for index in 0..cues.len() {
        let next = cues.get(index + 1).map(|cue| cue.start - CUE_SPACE_S);
        let end = cues[index].end.max(cues[index].start + MIN_CUE_S);
        cues[index].end = match next {
            Some(next) if next > cues[index].start => end.min(next),
            _ => end,
        };
        cues[index].start = (cues[index].start * 1000.0).round() / 1000.0;
        cues[index].end = (cues[index].end * 1000.0).round() / 1000.0;
    }
}

fn srt_time(seconds: f64) -> String {
    let ms = (seconds.max(0.0) * 1000.0).round() as u64;
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

pub fn to_srt(cues: &[Cue]) -> String {
    cues.iter()
        .enumerate()
        .map(|(index, cue)| format!("{}\n{} --> {}\n{}\n", index + 1, srt_time(cue.start), srt_time(cue.end), cue.text))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_is_cut_at_quiet_and_padded() {
        let mut loud = vec![false; 200];
        loud[10..40].fill(true);
        loud[45..60].fill(true); // a 0.1 s dip stays inside the piece
        loud[100..120].fill(true);
        let pieces = speech_pieces(&loud, 4.0);
        assert_eq!(pieces.len(), 2);
        assert!((pieces[0].0 - 0.1).abs() < 1e-9 && (pieces[0].1 - 1.3).abs() < 1e-9);
        assert!((pieces[1].0 - 1.9).abs() < 1e-9);
    }

    #[test]
    fn subtitle_times_and_width() {
        assert_eq!(srt_time(3725.5), "01:02:05,500");
        assert_eq!(shown("ก็อยากกลับบ้าน"), 11);
        let text = to_srt(&[Cue { start: 0.5, end: 1.94, text: "พูดสิ".into() }]);
        assert_eq!(text, "1\n00:00:00,500 --> 00:00:01,940\nพูดสิ\n");
    }

    #[test]
    fn short_cues_are_held_but_never_cover_the_next() {
        let mut cues = vec![
            Cue { start: 1.0, end: 1.2, text: "a".into() },
            Cue { start: 1.5, end: 2.0, text: "b".into() },
            Cue { start: 3.0, end: 3.1, text: "c".into() },
        ];
        readable(&mut cues);
        assert_eq!(cues[0].end, 1.46);
        assert_eq!(cues[2].end, 3.7);
    }
}
