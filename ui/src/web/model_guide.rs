// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

//! Plain descriptions for the install checklist: what each model is, what the app uses it for,
//! and how its builds differ, so a person can pick without knowing the file names.

use super::i18n::Lang;
use ingod_contracts::ModelEntry;

/// What the model is and what the app does with it.
pub(super) fn what(entry: &ModelEntry, lang: Lang) -> &'static str {
    let key = format!("{} {}", entry.name, entry.file).to_ascii_lowercase();
    let has = |part: &str| key.contains(part);
    if has("10eros") {
        lang.t(
            "โมเดลวิดีโอหลักของแอป (ต้องมี: ใช้ได้ทั้งต่อจากภาพแรกและภาพอ้างอิง) H3 ที่ปรับมาให้ภาพสมจริงแบบคนแสดงจริง เหมาะละครแนวตั้งและงานสมจริงทั่วไป เรนเดอร์ 8 สเต็ป ใช้ได้ทั้งพรอมต์อย่างเดียว ภาพแรก/ภาพสุดท้าย และภาพอ้างอิงตัวละคร",
            "The app's main video model (required; serves both first-frame and reference work): an H3 tuned for live-action realism, made for vertical drama and most realistic work. Renders in 8 steps; works from a prompt alone, first/last frames or character reference pictures.",
        )
    } else if has("pi-h3") || has("pi_h3") || has("dwd") {
        lang.t(
            "ตัวเร่งความเร็ว (ตัวเสริม) ทำให้ H3 รุ่นมาตรฐานเรนเดอร์ใน 4 สเต็ป เร็วขึ้นราว 2 เท่า ภาพนุ่มลงเล็กน้อย ใช้เมื่อเลือกโหมดเร็วหรือร่างงาน",
            "Speed adapter (extra): makes the standard H3 render in 4 steps, about twice as fast with a slightly softer picture. Used for fast mode and drafts.",
        )
    } else if has("relayvsr") && has("vae") {
        lang.t(
            "ส่วนประกอบของตัวขยายความละเอียด RelayVSR ต้องลงคู่กับ RelayVSR ขนาดเดียวกัน",
            "Part of the RelayVSR upscaler: install it with the RelayVSR model of the same scale.",
        )
    } else if has("relayvsr") && (has("x4") || has("×4")) {
        lang.t(
            "ขยายความละเอียดวิดีโอ 4 เท่า (เช่น 480P → 1920P) ใช้เมื่อสั่งเท่านั้น ช้ากว่าและใช้หน่วยความจำมากกว่า ×2",
            "Upscales video 4× (for example 480P → 1920P), only when asked. Slower and heavier than ×2.",
        )
    } else if has("relayvsr") {
        lang.t(
            "ขยายความละเอียดวิดีโอ 2 เท่า (เช่น 720P → 1440P) ตอนส่งออก ใช้เมื่อสั่งเท่านั้น",
            "Upscales video 2× (for example 720P → 1440P) at export, only when asked.",
        )
    } else if has("viggle") {
        lang.t(
            "สลับคนในคลิปจริงเป็นตัวละครของเรา (ก๊อปท่าจากวิดีโอต้นแบบ) ใช้กับงาน Remake / Swap",
            "Swaps a person in a real clip for our character, copying the moves of the source video. Used for Remake / Swap work.",
        )
    } else if has("fl2va") {
        lang.t(
            "H3 รุ่นมาตรฐาน: สร้างวิดีโอพร้อมเสียงจากพรอมต์ หรือจากภาพแรก/ภาพสุดท้าย ใช้ต่อคลิปจากเฟรมสุดท้ายของคลิปก่อน",
            "Standard H3: makes video with sound from a prompt or from a first/last frame; used to continue a clip from the last frame of the one before.",
        )
    } else if has("ref2va") {
        lang.t(
            "H3 รุ่นภาพอ้างอิง: ใส่ภาพตัวละคร สถานที่ หรือของ แล้วให้หน้าตาและชุดคงที่ทั้งคลิป",
            "H3 reference build: give it pictures of characters, places or props and their look stays the same through the clip.",
        )
    } else if has("pika") {
        lang.t(
            "LoRA ช่วยให้การเคลื่อนไหวลื่นและกล้องขยับมีชีวิตขึ้น (ตัวเสริม) แอปใส่ให้เองกับโมเดลที่ตรงกัน",
            "LoRA for smoother motion and livelier camera moves (extra); the app adds it to the matching model.",
        )
    } else if has("seedream") {
        lang.t(
            "LoRA ภาพนิ่งสมจริง (ตัวเสริม) ใช้ตอนวาดภาพตัวละคร สถานที่ และคีย์เฟรมเมื่อโปรเจกต์เปิดลุคสมจริง",
            "Photoreal still LoRA (extra), used for character, place and keyframe pictures when a project has the realistic look on.",
        )
    } else if has("audio") && has("vae") {
        lang.t("ส่วนประกอบของ H3 ที่แปลงเสียงในคลิป ต้องมี", "H3 part that decodes the clip's sound. Required.")
    } else if has("video") && has("vae") {
        lang.t("ส่วนประกอบของ H3 ที่แปลงภาพวิดีโอ ต้องมี", "H3 part that decodes the video picture. Required.")
    } else if has("image") && has("vae") {
        lang.t("ส่วนประกอบของ H3 Image ที่แปลงภาพนิ่ง ต้องมีเมื่อวาดภาพ", "H3 Image part that decodes stills. Required for pictures.")
    } else if has("image") {
        lang.t(
            "H3 Image: วาดภาพนิ่ง ใช้ทำภาพตัวละคร สถานที่ ปก และคีย์เฟรม",
            "H3 Image: draws stills for characters, places, covers and keyframes.",
        )
    } else if has("qwen3-vl") || has("text_encoder") || entry.group == "Text Encoder" {
        lang.t(
            "ตัวอ่านพรอมต์ของ H3 (Qwen3-VL) แปลงข้อความและภาพอ้างอิงให้โมเดลวิดีโอเข้าใจ ต้องมีหนึ่งตัว",
            "H3's prompt reader (Qwen3-VL): turns text and reference pictures into what the video model understands. One is required.",
        )
    } else if has("movenet") {
        lang.t(
            "จับท่าทางคนจากวิดีโอ (โครงกระดูก) ใช้ตอนก๊อปท่าหรือคุมท่าทางตัวละคร เล็กมาก",
            "Finds body poses (skeletons) in video; used when copying moves or guiding a character's pose. Tiny.",
        )
    } else if has("drama") && has("runtime") {
        lang.t(
            "โปรแกรมที่ทำให้ Drama-3 พูดได้ (audio.cpp) พร้อม CUDA 12 ของ NVIDIA ต้องลงคู่กับ Drama-3",
            "The program that runs Drama-3 (audio.cpp) with NVIDIA's CUDA 12 files. Install it with Drama-3.",
        )
    } else if has("drama") && has("max") {
        lang.t(
            "Drama-3 Thai รุ่นใหญ่ เสียงไทยดีที่สุด สำหรับการ์ด 12 GB ขึ้นไป ไม่บังคับ",
            "Drama-3 Thai, large edition: the best Thai voice, for 12 GB cards and up. Optional.",
        )
    } else if has("drama") {
        lang.t(
            "เสียงพูดภาษาไทย (ตัวเสริม: เสียงมาตรฐานคือ VoxCPM2) พากย์บทและให้ H3 ขยับปากตาม ใช้ได้กับการ์ด 4 GB ขึ้นไป",
            "Thai speech (extra; VoxCPM2 is the standard voice): voices the lines and H3 moves the mouth to them. Runs on 4 GB cards and up.",
        )
    } else if has("voxcpm") {
        lang.t(
            "สร้างและโคลนเสียงพูดหลายภาษา ใช้ทำ Voice Master ของตัวละคร และพากย์ภาษาอื่นนอกจากไทย",
            "Makes and clones voices in many languages; used for character Voice Masters and dubbing other than Thai.",
        )
    } else if has("bandit") {
        lang.t(
            "แยกเสียงพูด เพลง และเอฟเฟกต์ออกจากกัน ใช้ตอนเอาเสียงพูดออกจากคลิปหรือคุมระดับเสียงตอนตัดต่อ",
            "Separates speech, music and effects; used to lift dialogue out of a clip or balance sound in the edit.",
        )
    } else if has("whisper") || has("asr") {
        lang.t(
            "ถอดเสียงพูดเป็นข้อความ ใช้ทำซับและตรวจว่าคลิปพูดตรงบท",
            "Turns speech into text; used for subtitles and to check a clip says its lines.",
        )
    } else if has("qwen4") || has("basalt") || has("llm") {
        lang.t(
            "สมองของ GODO ที่รันในเครื่อง (ไม่บังคับ) ถ้าไม่ลงและไม่มีบัญชี Codex จะใช้ GODO agent ไม่ได้",
            "GODO's local brain (optional). Without it and without a Codex subscription, the GODO agent cannot work.",
        )
    } else {
        lang.t("โมเดลเสริมของแอป", "An extra model for the app.")
    }
}

/// How this build differs from the other builds of the same model, when the name says.
pub(super) fn build(entry: &ModelEntry, lang: Lang) -> Option<&'static str> {
    let name = entry.name.to_ascii_lowercase();
    if name.contains("nvfp4") {
        Some(lang.t(
            "รุ่น NVFP4: เฉพาะการ์ด RTX 50 (Blackwell) ไฟล์เล็กและเร็วบนการ์ดรุ่นนี้ การ์ดรุ่นอื่นใช้ไม่ได้",
            "NVFP4 build: RTX 50 (Blackwell) cards only; small and fast on them, will not run on other cards.",
        ))
    } else if name.contains("int4") {
        Some(lang.t(
            "รุ่น INT4: ไฟล์เล็กราวครึ่งของ INT8 สำหรับการ์ดหน่วยความจำน้อย ภาพด้อยกว่า INT8 เล็กน้อย",
            "INT4 build: about half the size of INT8, for cards with less memory; slightly lower quality than INT8.",
        ))
    } else if name.contains("int8") {
        Some(lang.t(
            "รุ่น INT8: คุณภาพดีที่สุดในชุดนี้ ไฟล์ใหญ่สุด ใช้ได้กับการ์ดทุกรุ่นที่หน่วยความจำพอ",
            "INT8 build: the best quality of the set and the largest file; runs on any card with enough memory.",
        ))
    } else {
        None
    }
}
