# ส่วนประกอบภายนอก / Third-party notices

INGODVDO's own code and artwork are under [LICENSE](LICENSE) (BSL 1.1 with INGODSTUDIO's Additional Use Grant).
The components below belong to their authors and keep their own licenses. Credit and license for each one:

## In the installer / อยู่ในตัวติดตั้ง

| Component | Version | Author | License | Where |
| --- | --- | --- | --- | --- |
| [Anuphan](https://github.com/cadsondemak/Anuphan) (UI typeface, variable weight; Thai, Latin and Latin Extended subsets as woff2 from Fontsource 5.3.0) | 5.3.0 package | Copyright 2019 The Anuphan Project Authors | [SIL OFL 1.1](ui/fonts/OFL-Anuphan.txt) | `ui/fonts`, inside the app's web files; licence text in `third-party/licenses/OFL-Anuphan.txt` beside the app |
| [Mali](https://github.com/cadsondemak/Mali) (GODO's name, SemiBold; Thai and Latin subsets as woff2 from Fontsource 5.3.0) | 5.3.0 package | Copyright 2018 The Mali Project Authors | [SIL OFL 1.1](ui/fonts/OFL-Mali.txt) | `ui/fonts`, inside the app's web files; licence text in `third-party/licenses/OFL-Mali.txt` beside the app |
| [face_yolov8n](https://huggingface.co/Bingsu/adetailer) (FaceFix face detector), exported to ONNX by INGODSTUDIO, weights unchanged | `face_yolov8n.pt` SHA-256 `70b640f8…` | Bingsu | [Apache-2.0](resources/face/LICENSE-face_yolov8n.txt) | `resources/face/face_yolov8n.onnx`, run by ONNX Runtime on the CPU; license and change note in `resources/face/LICENSE-face_yolov8n.txt` |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) through the [ort](https://github.com/pykeio/ort) crate (speech to text, sound split, FaceFix, pose maps), linked into `ingodvdo.exe` | 1.31 (ort 2.0.0-rc.15) | Microsoft Corporation; ort by pyke.io | [MIT](https://github.com/microsoft/onnxruntime/blob/main/LICENSE); ort MIT or Apache-2.0 | inside `ingodvdo.exe` |
| Speech-to-text runners (`crates/asr`): OpenThai2.1 ASR Edge's decoding and features ported to Rust from iApp's `onnx/edge_onnx.py`; Whisper large-v3's features and greedy decoding written for the int8 ONNX export | INGODVDO's own code | INGODSTUDIO. Based on OpenThai2.1 ASR Edge made available by iApp Technology Co., Ltd. under the OpenThai Community License 1.1. Modified by INGODSTUDIO (ported to Rust). | the port is a Derivative under the [OpenThai Community License 1.1](https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205/blob/main/LICENSE); the rest BSL 1.1 | inside `ingodvdo.exe` |
| Rust crates | per `Cargo.lock` | their authors | MIT / Apache-2.0 and others | owner, license and source of each in [`third-party/DEPENDENCIES.txt`](third-party/DEPENDENCIES.txt), installed with the app |

## Downloaded by the installer from this project's release / ตัวติดตั้งดาวน์โหลดจาก Release ของโปรเจ้คนี้

Release tag [`runtime-v1`](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/tag/runtime-v1). The installer runs
`ingodvdo.exe --setup-runtime` after copying the program. Each file is pinned by size and SHA-256 in `src-tauri/src/runtime_setup.rs`;
every Basalt file is checked again against `tools/basalt-runtime.sha256` before it runs.
ตัวติดตั้งรัน `ingodvdo.exe --setup-runtime` หลังคัดลอกโปรแกรม แต่ละไฟล์ล็อกขนาดและ SHA-256 ไว้

| Component | Version | Author | License | Where |
| --- | --- | --- | --- | --- |
| [Basalt](https://github.com/jesdga95/basalt/releases/tag/v0.7.3) (local LLM engine) | v0.7.3 (latest release, 11 Dec 2026) | Copyright (c) 2026 Jesús Gulfo | [MIT](https://github.com/jesdga95/basalt/blob/v0.7.3/LICENSE) | `runtime/basalt-v0.7.3` with its `LICENSE`, `THIRD_PARTY_LICENSES` and package notices |
| [CPython embeddable package](https://www.python.org/downloads/release/python-3147/) (Basalt's private Python) | 3.14.7 | Python Software Foundation | [PSF License 2.0](https://docs.python.org/3/license.html) | `runtime/basalt-v0.7.3/python`, full text in `python/LICENSE.txt` |
| `libffi-8.dll` (inside that Python, SHA-256 `eff52743…`, identical to python.org's file) | as shipped in CPython 3.14.7 | Copyright (c) 1996–2022 Anthony Green, Red Hat, Inc and others | [MIT-style libffi license](https://github.com/libffi/libffi/blob/master/LICENSE) | `runtime/basalt-v0.7.3/python/libffi-8.dll`; keep its permission notice and disclaimer in `python/LICENSE.txt` beside the DLL |
| `libssl-3.dll`, `libcrypto-3.dll` (inside that Python) | OpenSSL 3 | The OpenSSL Project Authors | [Apache-2.0](https://www.openssl.org/source/license.html) | same folder; full Apache-2.0 text in `third-party/licenses/LICENSE-OpenSSL.txt` beside the app |
| [Bandit v2 multi](https://github.com/kwatcharasupat/bandit-v2) (split speech, music and SFX), converted to ONNX | `checkpoint-multi.ckpt`, [Zenodo 12701995](https://doi.org/10.5281/zenodo.12701995); ONNX SHA-256 `319b6293…` | Karn N. Watcharasupat, Chih-Wei Wu, Iroro Orife | weights [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/legalcode) (the ONNX file stays under CC BY-SA 4.0); code Apache-2.0 | `bundled/bandit-v2-multi.onnx` beside the app (also release `runtime-v1`), run on the CPU; credit and change note in `bundled/LICENSE-bandit-v2.txt` |

## Downloaded by the installer from each publisher / ตัวติดตั้งดาวน์โหลดจากผู้เผยแพร่โดยตรง

Not redistributed by INGODVDO: the installer fetches the official files, checks them and puts them beside the program.
INGODVDO ไม่ได้แจกจ่ายไฟล์เหล่านี้ ตัวติดตั้งโหลดจากต้นทางทางการแล้วตรวจก่อนวาง

| Component | Version | Author | License | Where |
| --- | --- | --- | --- | --- |
| [Tela](https://github.com/sfumato-ai/tela/tree/v0.5.23) (video engine) | 0.5.23, official Windows ZIP (cu134 when the driver runs CUDA 13.4 or newer, else cu128), pinned SHA-256 | ScrapeGraphAI Inc. (d/b/a Sfumato AI) | [Business Source License 1.1](https://github.com/sfumato-ai/tela/blob/v0.5.23/LICENSE) with its own Additional Use Grant (USD 1M Total Finances threshold, hosting limits) | `runtime/Tela-0.5.23` with its `LICENSE` and `THIRD_PARTY_NOTICES.txt` |

## Model weights: downloaded by the user / โมเดล: ผู้ใช้โหลดเอง

- **Model weights** are not in this repository, the installer or any download the app makes. The user downloads each from its
  publisher's own page (linked on the Models page, where its license is shown), reads and accepts its terms there, and drops the
  file in the Models folder; the app checks its size (small files also SHA-256) and moves it into place.
  แอปไม่โหลดและไม่แจกจ่ายโมเดล ผู้ใช้โหลดเองจากหน้าของผู้เผยแพร่ อ่านและยอมรับเงื่อนไขที่หน้านั้น แล้ววางในโฟลเดอร์ Models
- **[Drama-3 Thai](https://huggingface.co/SanookAi/drama-3-thai)** by **SanookAi**, Built with Fish Audio: a Thai edition of
  [Fish Audio Drama 3](https://huggingface.co/fishaudio/drama-3) by Fish Audio ([arXiv:2610.18010](https://arxiv.org/abs/2610.18010)).
  Copyright © 39 AI, INC. All Rights Reserved. These Fish Audio Materials are licensed under the Fish Audio Community License,
  Version 1.0 ([LICENSE](https://huggingface.co/SanookAi/drama-3-thai/blob/main/LICENSE), [NOTICE](https://huggingface.co/SanookAi/drama-3-thai/blob/main/NOTICE.md)):
  research and non-commercial use free; commercial use free only under USD 500,000 annual revenue; no hosted TTS service or
  API for others without a separate licence; real voices only your own or with prior consent; no training speech models on
  its output. The full [Fish Audio Drama 3](https://huggingface.co/fishaudio/drama-3) is under the same licence
  ([its LICENSE](https://huggingface.co/fishaudio/drama-3/blob/main/LICENSE)). The user downloads it from SanookAi's page and
  ticks the terms in the app's Settings before Drama-3 speaks. SanookAi trained it on Mozilla Common Voice 22.0 Thai (CC0-1.0),
  Google FLEURS (CC-BY-4.0), YODAS2-Sidon Thai TTS (CC-BY-3.0) and SCB 10X Thai-Isan dialect data (Apache-2.0)
  ([attribution](https://huggingface.co/SanookAi/drama-3-thai/blob/main/docs/ATTRIBUTION.md)). Its audio.cpp runtime is under
  Apache-2.0; NVIDIA's CUDA 12 runtime DLLs come from NVIDIA's own packages under NVIDIA's license, each pinned by SHA-256.
  The app downloads only that runtime and the CUDA DLLs, when asked, and ships neither the model nor the CUDA files.
- **[TAEH3](https://github.com/madebyollin/taehv)** (`taeh3.safetensors`, optional, Tela's sharp live preview): Copyright (c) 2025
  Ollin Boer Bohan, [MIT](https://github.com/madebyollin/taehv/blob/main/LICENSE). Downloaded by the user from the author's repository
  at commit `62f7591`; the app checks its SHA-256 and moves it into `Models\Diffusion\vae_approx`.

## Other components / ส่วนประกอบอื่น

- **[h3-prompt-writing skill](https://github.com/MiniMax-AI/MiniMax-H3/tree/main/skills/h3-prompt-writing)**: MiniMax (MiniMax-AI/MiniMax-H3).
  Not included in INGODVDO. On first start the app downloads it from MiniMax's repository at commit `199b7d0`, checks each file's
  SHA-256, and installs it into `data\skills` on the user's own PC, the same way as MiniMax's own install command
  (`npx skills add https://github.com/MiniMax-AI/MiniMax-H3 --skill h3-prompt-writing`). The repository names no license for the
  skill files, so INGODVDO does not redistribute them. Uninstall it in Settings → Skills.
  สกิลนี้เป็นของ MiniMax แอปไม่แจกจ่ายไฟล์ แต่ดาวน์โหลดจากเรโปทางการตอนเปิดครั้งแรกและตรวจ SHA-256 ก่อนติดตั้ง
- **[MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE) and [MiniMax-H3-Image](https://huggingface.co/MiniMaxAI/MiniMax-H3-Image/blob/main/LICENSE)** weights:
  separate Community Licenses. They exclude the EU, UK, Republic of Korea and US, including use of outputs. Prior permission is
  required for H3 video above USD 20M annual product/service revenue, and for H3 Image above USD 1M annualized revenue including
  affiliates or for third-party hosting. Both have commercial UI attribution, acceptable use and redistribution terms.
  Pika Flex and community merges: check each component's terms in addition to the MiniMax H3 license.
- **[Qwen4-35B-A3B for Basalt](https://huggingface.co/jesdga/Qwen4-35B-A3B-Basalt)** (GODO's default brain): downloaded by the user; Apache-2.0, as its model card states (base model Qwen/Qwen4-35B-A3B).
- **PixelAI Labs H3 FaceFix** ([ComfyUI-H3-FaceFix-PixelAILabs](https://github.com/Pixelailabs/ComfyUI-H3-FaceFix-PixelAILabs), MIT,
  Copyright (c) 2026 PixelAI Labs): INGODVDO's FaceFix follows the method of this free workflow (follow one face, redraw a zoomed
  768 px square, paste it back through a soft mask, fade the fix out on faces of 110 to 180 px on a 1080-high frame). The code is
  INGODVDO's own (`crates/media/src/faces/follow.rs`); no file of the workflow is included. Thanks to PixelAI Labs for sharing it.
  FaceFix ของ INGODVDO ทำตามวิธีของ PixelAI Labs (MIT) โค้ดเขียนเองทั้งหมด
- **Speech weights** ([docs/VOICE.md](docs/VOICE.md)), each downloaded by the user and moved by the app into `Models\ASR` or `Models\TTS` after its size and SHA-256 check:
  - **[OpenThai2.1 ASR Edge](https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205)** (Thai speech to text): iApp Technology
    Co., Ltd., under the [OpenThai Community License 1.1](https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205/blob/main/LICENSE).
    Built on OpenThai2.1 ASR Edge by iApp Technology. Free for research, personal use and evaluation, and for commercial use while
    the user's whole group earns no more than USD 10 million a year (keep revenue records); a larger organisation needs an
    Enterprise License from iApp (sale@iapp.co.th) first. The user downloads it from iApp's page with iApp's `LICENSE` and
    `NOTICE`, which the app keeps beside the weights. The names OpenThai and iApp are used only to say where it comes from.
    ใช้ฟรีเชิงพาณิชย์เมื่อรายได้รวมทั้งกลุ่มไม่เกิน 10 ล้านดอลลาร์สหรัฐต่อปี เกินนั้นต้องขอ Enterprise License จาก iApp ก่อน
  - **[Whisper large-v3](https://huggingface.co/openai/whisper-large-v3)** (every other language): OpenAI, Apache-2.0; the int8 ONNX
    export by [onnx-community](https://huggingface.co/onnx-community/whisper-large-v3-ONNX), quantized to int8 by onnx-community (a modified form of
    the original weights; INGODSTUDIO does not change it further).
  - **[VoxCPM2](https://huggingface.co/openbmb/VoxCPM2)** (OpenBMB, Apache-2.0): voices, as the q8_0 GGUF of
    [audio-cpp/audio.cpp-gguf](https://huggingface.co/audio-cpp/audio.cpp-gguf) (pinned revision and SHA-256), with the portable
    Windows build of **[audio.cpp](https://github.com/0xShug0/audio.cpp/releases/tag/v0.9.8-mr3-acemusic)** 0.9.8-mr3-acemusic
    (ShugoAI LLC, Apache-2.0; ggml, MIT; the Microsoft C++ runtime DLLs under Microsoft's redistribution terms) in its `runtime`
    folder with audio.cpp's `LICENSE`. No Python: older versions ran VoxCPM2 in a speech Python (CPython, PyTorch and 150
    packages); the app no longer installs it.
- **[Codex CLI](https://developers.openai.com/codex/noninteractive/)**: optional brain, installed separately. Model availability and quotas depend on the signed-in account.
- **FFmpeg / FFprobe**: chosen by the user under the license of the build they install. Not bundled.
- **WebView2 Runtime**: Microsoft's license. The installer uses the WebView2 already on Windows or Microsoft's installer.

## ประกาศสำหรับไฟล์ INGODVDO ที่ใส่ความเห็นไม่ได้ / Files that cannot carry a header

Copyright © 2026 INGODSTUDIO. This notice applies to INGODVDO configuration files and original artwork, including
`src-tauri/tauri.conf.json`, `src-tauri/capabilities/desktop.json`, `crates/tela/src/model_sources.json`, `src-tauri/icons/`,
`ui/brand-logo.png`, `ui/brand-logo-dark.png`, `ui/godo.png`, `src-tauri/icons/` and `docs/images/` (the GODO character and INGOD Studio artwork were made for INGODSTUDIO).
See [LICENSE](LICENSE).
