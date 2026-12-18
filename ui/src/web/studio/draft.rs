// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use super::*;

pub(super) const VIDEO: &[Mode] = &[
    Mode::TextVideo,
    Mode::ImageVideo,
    Mode::FirstLast,
    Mode::Reference,
    Mode::TalkingImage,
    Mode::LongVideo,
    Mode::CharacterSwap,
    Mode::Remake,
];
pub(super) const STILL: &[Mode] = &[Mode::Still, Mode::EditStill];
pub(super) const PROCESS: &[Mode] = &[Mode::Inpaint, Mode::RelayVsr];

pub(in crate::web) fn mode_name(lang: Lang, mode: Mode) -> &'static str {
    match mode {
        Mode::TextVideo => lang.t("สร้างวิดีโอจากข้อความ", "Text to video"),
        Mode::ImageVideo => lang.t("ขยับภาพนิ่ง", "Animate an image"),
        Mode::FirstLast => lang.t("เชื่อมภาพแรกกับภาพสุดท้าย", "Connect opening and closing images"),
        Mode::Reference => lang.t("สร้างจากไฟล์อ้างอิง", "Create from references"),
        Mode::TalkingImage => lang.t("ทำให้ภาพพูดตามเสียง", "Make a portrait speak"),
        Mode::LongVideo => lang.t("สร้างวิดีโอยาว", "Create a longer video"),
        Mode::CharacterSwap => lang.t("สลับตัวละคร", "Swap a character"),
        Mode::Remake => lang.t("สร้างตามคลิปตัวอย่าง", "Follow a guide clip"),
        Mode::Still => lang.t("สร้างภาพจากข้อความ", "Text to image"),
        Mode::EditStill => lang.t("แก้ภาพด้วยข้อความ", "Edit an image"),
        Mode::Inpaint => lang.t("แก้เฉพาะบริเวณ", "Repair a selected area"),
        Mode::FaceFix => lang.t("ซ่อมใบหน้า (เอาออกแล้ว)", "Repair a face (removed)"),
        Mode::RelayVsr => lang.t("เพิ่มความละเอียดด้วย RelayVSR ×2 / ×4", "Upscale with RelayVSR ×2 / ×4"),
    }
}

pub(super) fn mode_guide(lang: Lang, mode: Mode) -> &'static str {
    match mode {
        Mode::TextVideo | Mode::Still => lang.t(
            "บอกสิ่งที่อยากเห็น แล้วเลือกขนาดผลงาน",
            "Describe what you want to see and choose an output size.",
        ),
        Mode::ImageVideo => lang.t(
            "เลือกภาพเปิด แล้วบอกว่าควรขยับอย่างไร",
            "Add the opening image and describe how it should move.",
        ),
        Mode::FirstLast => lang.t(
            "เลือกภาพแรกและภาพท้าย แล้วบอกว่าเกิดอะไรขึ้นระหว่างสองภาพ",
            "Add opening and closing images and describe what happens between them.",
        ),
        Mode::Reference => lang.t(
            "เพิ่มภาพ วิดีโอ หรือเสียงที่ต้องการให้อ้างอิง",
            "Add the images, videos, or sounds you want to use as references.",
        ),
        Mode::TalkingImage => lang.t(
            "เพิ่มภาพบุคคลและเสียงพูดต้นฉบับ",
            "Add a portrait and the speech audio you want it to follow.",
        ),
        Mode::LongVideo => lang.t(
            "สร้างวิดีโอได้ถึง 5 นาที (300 วินาที) จะใส่ภาพเปิดและภาพท้ายด้วยก็ได้",
            "Make a video up to 5 minutes (300 seconds) long. Opening and closing images are optional.",
        ),
        Mode::CharacterSwap => lang.t(
            "เพิ่มวิดีโอต้นฉบับและภาพตัวละครใหม่",
            "Add a guide video and an image of the new character.",
        ),
        Mode::Remake => lang.t(
            "เพิ่มวิดีโอตัวอย่างหนึ่งไฟล์และภาพอ้างอิงอย่างน้อยหนึ่งภาพ",
            "Add one guide video and at least one reference image.",
        ),
        Mode::EditStill => lang.t(
            "เลือกภาพต้นฉบับ แล้วบอกว่าต้องการเปลี่ยนส่วนไหน",
            "Select the source image and describe what to change.",
        ),
        Mode::Inpaint | Mode::FaceFix => lang.t(
            "เลือกต้นฉบับ ทำเครื่องหมายบริเวณที่ต้องการแก้ แล้วบอกผลที่ต้องการ",
            "Select a source, mark the area to repair, and describe the intended result.",
        ),
        Mode::RelayVsr => lang.t(
            "เลือกภาพหรือวิดีโอต้นฉบับ แล้วเลือกโมเดลขยายภาพ",
            "Select the source image or video and the upscaling model.",
        ),
    }
}

pub(super) fn input_issue(lang: Lang, spec: &RenderSpec) -> Option<&'static str> {
    let has_image = spec
        .references
        .iter()
        .any(|file| media::media_type(file) == "image");
    let videos = spec
        .references
        .iter()
        .filter(|file| media::media_type(file) == "video")
        .count();
    let has_refmod = !spec.options.refmods.is_empty();
    let issue = match spec.mode {
        _ if spec
            .options
            .native
            .control
            .as_ref()
            .is_some_and(|c| c.source.is_empty()) =>
        {
            (
                "เลือกภาพหรือวิดีโอควบคุมสำหรับ ControlNet",
                "Select a ControlNet image or video.",
            )
        }
        Mode::ImageVideo if spec.first_frame.is_none() => ("เลือกภาพเปิด", "Add an opening image."),
        Mode::FirstLast if spec.first_frame.is_none() || spec.last_frame.is_none() => (
            "เลือกทั้งภาพเปิดและภาพท้าย",
            "Add both opening and closing images.",
        ),
        Mode::Reference if spec.references.is_empty() && !has_refmod => {
            ("เพิ่มไฟล์อ้างอิงอย่างน้อยหนึ่งไฟล์", "Add at least one reference.")
        }
        Mode::TalkingImage if !has_image => ("เพิ่มภาพบุคคล", "Add a portrait image."),
        Mode::CharacterSwap if videos == 0 || !has_image => (
            "เพิ่มวิดีโอตัวอย่างและภาพตัวละคร",
            "Add a guide video and a character image.",
        ),
        Mode::Remake if videos != 1 || !(has_image || has_refmod) => (
            "เพิ่มวิดีโอตัวอย่างหนึ่งไฟล์และภาพหรือ RefMod",
            "Add exactly one guide video and an image or RefMod.",
        ),
        mode if (mode.is_upscale() || mode.is_canvas_repair() || mode == Mode::EditStill)
            && spec.input.is_none() =>
        {
            ("เลือกไฟล์ต้นฉบับ", "Select the source file.")
        }
        mode if mode.is_canvas_repair() && spec.mask.is_none() => (
            "เลือกไฟล์มาสก์หรือระบายบริเวณที่จะแก้",
            "Add a mask or paint the area to repair.",
        ),
        mode if !mode.is_upscale()
            && spec.options.storyboard.is_empty()
            && spec.prompt.trim().is_empty() =>
        {
            ("ใส่คำอธิบายสิ่งที่อยากเห็น", "Describe what you want to see.")
        }
        _ if spec.audio == Audio::External && spec.audio_file.is_none() => {
            ("เลือกไฟล์เสียง", "Select an audio file.")
        }
        _ if spec.audio == Audio::Guide
            && videos
                + spec
                    .references
                    .iter()
                    .filter(|file| media::media_type(file) == "audio")
                    .count()
                != 1 =>
        {
            (
                "เพิ่มไฟล์วิดีโอหรือเสียงอ้างอิงเพียงหนึ่งไฟล์",
                "Add exactly one audio or video reference.",
            )
        }
        _ if spec.prompt.len() > 24_000 || spec.negative.len() > 24_000 => {
            ("ย่อคำอธิบายให้สั้นลง", "Shorten the prompt before creating.")
        }
        _ if spec
            .options
            .storyboard
            .iter()
            .any(|shot| shot.prompt.trim().is_empty() || shot.prompt.len() > 3_000) =>
        {
            (
                "ใส่คำอธิบายสั้น ๆ ให้ครบทุกช็อต",
                "Add a short description to every shot.",
            )
        }
        _ if spec
            .options
            .storyboard
            .iter()
            .map(|shot| u32::from(shot.seconds))
            .sum::<u32>()
            > 60 =>
        {
            (
                "ลดความยาวรวมของช็อตให้เหลือไม่เกิน 60 วินาที",
                "Keep the combined shot duration at 60 seconds or less.",
            )
        }
        _ if spec.audio == Audio::External && !spec.options.storyboard.is_empty() => (
            "เลือกโหมดเสียงอื่นเพื่อใช้หลายช็อต",
            "Choose another audio option for a multi-shot render.",
        ),
        _ => return None,
    };
    Some(lang.t(issue.0, issue.1))
}

pub(super) fn set_mode(spec: &mut RenderSpec, mode: Mode) {
    let old = spec.mode;
    if old != mode {
        spec.options.native = Default::default();
    }
    spec.mode = mode;
    if old != mode {
        spec.options.guidance = Guidance::default();
        spec.options.ref_tokens = RefTokens::default();
        spec.options.latent = None;
    }
    if !matches!(mode, Mode::ImageVideo | Mode::FirstLast | Mode::LongVideo) {
        spec.first_frame = None;
        spec.last_frame = None;
    }
    if mode != Mode::FirstLast && mode != Mode::LongVideo {
        spec.last_frame = None;
    }
    if !mode.is_canvas_repair() && !mode.is_upscale() && mode != Mode::EditStill {
        spec.input = None;
    }
    if !mode.is_canvas_repair() {
        spec.mask = None;
        spec.options.mask = MaskOptions::default();
    }
    if ModelFamily::for_mode(old) != ModelFamily::for_mode(mode) {
        spec.options.model = None;
    }
    if mode != Mode::LongVideo {
        spec.seconds = spec.seconds.min(15);
        spec.options.window = WindowOptions::default();
        spec.options.ref_windows.clear();
    } else if mode != old {
        spec.seconds = 20;
        spec.negative.clear();
        spec.options.cfg = None;
        spec.options.keyframe_until = None;
    }
    if mode.is_still() || mode.is_canvas_repair() || mode.is_upscale() {
        spec.audio = Audio::Silent;
        spec.audio_file = None;
        spec.options.frame_pins.clear();
        spec.options.keyframe_until = None;
    }
    if !matches!(mode, Mode::TextVideo | Mode::ImageVideo | Mode::FirstLast) {
        spec.options.dwd_adapter = None;
    }
    if mode.is_still() {
        spec.references
            .retain(|path| media::media_type(path) == "image");
    } else if !media::accepts_references(mode) {
        spec.options.keyframe_until = None;
        spec.references.clear();
        spec.options.refmods.clear();
        spec.options.ref_windows.clear();
        spec.options.frame_pins.clear();
    }
    if mode.is_still()
        || mode.is_canvas_repair()
        || mode.is_upscale()
        || matches!(mode, Mode::Remake | Mode::LongVideo)
    {
        spec.options.storyboard.clear();
    }
    if mode.is_upscale() {
        spec.options = spec.options.standalone();
        if old != mode {
            spec.options.upscaler = None;
        }
    } else if old.is_upscale() || mode.is_canvas_repair() {
        spec.select_upscaler(None);
    }
    if mode == Mode::TalkingImage {
        spec.audio = Audio::External;
    }
    if spec.audio == Audio::Guide && !media::accepts_references(mode) {
        spec.audio = Audio::Silent;
    }
    if mode == Mode::EditStill
        && spec
            .input
            .as_ref()
            .is_some_and(|file| media::media_type(file) != "image")
    {
        spec.input = None;
    }
    spec.output_still = spec
        .input
        .as_ref()
        .is_some_and(|file| media::media_type(file) == "image")
        && (mode.is_upscale() || mode.is_canvas_repair());
    if !spec.supports_warm() {
        spec.options.warm = false;
    }
}
