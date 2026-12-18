# เสียงและซับไตเติล / Speech and subtitles

[ภาษาไทย](../README.md) · [English](../README.md#english) · [INGODSTUDIO](https://ingodstudio.com)

## โมเดลเสียงอยู่ที่ไหน / Where sound models live

```text
Models\
├── LLM\        Qwen4 Basalt
├── Diffusion\  Tela (diffusion_models, text_encoders, vae, loras …)
├── ASR\        OpenThai2.1-ASR-Edge-20261205\  whisper-large-v3-onnx\
├── TTS\        VoxCPM2\
├── Audio\      bandit-v2-multi.onnx  (หรือ / or bandit-v2-multi\bandit-v2-multi.onnx)
└── Other\      (สร้างเมื่อจัดของเข้า / made when something is sorted in)
```

ถ้ามีโมเดล Tela อยู่ที่อื่นแล้ว ใส่โฟลเดอร์นั้นใน **ตั้งค่า → โฟลเดอร์โมเดล Tela ที่มีอยู่แล้ว** แอปอ่านจากที่เดิมแทน `Models\Diffusion` ไม่ต้องย้ายหรือคัดลอก
ไฟล์ที่เลือกเข้ามาบนไดรฟ์เดียวกันจะลิงก์แบบ hardlink แทนการคัดลอก จึงไม่เปลืองพื้นที่

If your Tela models already live elsewhere, set that folder in **Settings → Existing Tela models folder**; the app reads it in place of `Models\Diffusion`, with nothing moved or copied. A model file picked from the same drive is hardlinked rather than copied, so it takes no extra space.

ทุกโมเดลเสียงหาด้วยลำดับเดียวกัน: พาธที่ตั้งใน **ตั้งค่า → โมเดลเสียงในเครื่อง** → ตัวแปร `INGOD_THAI_ASR_MODEL` / `INGOD_ASR_MODEL` / `INGOD_TTS_MODEL` / `INGOD_BANDIT_ONNX` → โฟลเดอร์ประเภทของมันใน Models → (เฉพาะ Bandit) ไฟล์ที่มากับโปรแกรมใน `app\bundled\` ถ้าไม่เจอที่ไหนเลย แอปให้เลือกไฟล์เอง ไฟล์ `bandit-v2-multi.onnx` ต้องผ่าน SHA-256 ก่อน แล้วแอปคัดลอกเข้า `Models\Audio` ดูสถานะทั้งหมดด้วยคำสั่ง `sound_models`

Every sound model is found in the same order: the path in **Settings → Local sound models**, then `INGOD_THAI_ASR_MODEL` / `INGOD_ASR_MODEL` / `INGOD_TTS_MODEL` / `INGOD_BANDIT_ONNX`, then its kind folder in Models, then (Bandit only) the copy that comes with the program in `app\bundled\`. When none has it, the app asks you to pick the file; `bandit-v2-multi.onnx` must pass its SHA-256 check and is then copied into `Models\Audio`. `sound_models` shows the state of all of them.

| งาน / Job | โฟลเดอร์ / Folder | คำสั่ง / Commands |
|---|---|---|
| ถอดเสียง / Speech to text | `Models\ASR` | `sound_transcribe` |
| เสียงตัวละคร / Voices | `Models\TTS` | `sound_voices`, `sound_voice_create`, `sound_voice_speak` |
| แยกเสียงพูด เพลง SFX / Split speech, music, SFX | `Models\Audio` | `sound_separate`, `sound_model_adopt` |
| คลังเสียง Voice · BGM · Music · SFX / Sound library | โฟลเดอร์ที่ผูกไว้ / bound folders | หน้า **คลังเสียง** / **Sound library** page |

## ถอดเสียงเป็นซับ / Speech to text

ถอดเสียงทำในตัวแอปเอง ใช้ CPU อย่างเดียว ไม่ใช้ GPU และไม่ต้องมี Python มีสองโมเดล โหลดได้ในหน้า Models:

- **เสียงไทย: [OpenThai2.1 ASR Edge](https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205)** ของ iApp Technology (Built on OpenThai2.1 ASR Edge by iApp Technology) เร็วประมาณ 100 เท่าของเวลาจริง ซับไทยจับเวลาจากเสียงเอง ตัดบรรทัดตามช่วงหยุดหายใจ ถ้าใส่บทมาด้วย แอปวางบทของเราบนเสียงทีละบรรทัด (ตัวสะกดตามบท ไม่ใช่ตามที่โมเดลได้ยิน) ก่อนโหลดต้องติ๊กยอมรับ OpenThai Community License 1.1 ใน **ตั้งค่า → โมเดลเสียงในเครื่อง**
- **ภาษาอื่นและการตรวจภาษา: [Whisper large-v3](https://huggingface.co/openai/whisper-large-v3)** ของ OpenAI แบบ int8 ONNX (1.8 GB) ถ้าไม่ได้เลือกภาษา Whisper ฟังช่วงแรกแล้วบอกว่าเป็นภาษาอะไร ถ้าเป็นไทยจะส่งให้ OpenThai

ข้อจำกัดของ OpenThai: ไม่มีเครื่องหมายวรรคตอน ตัวเลขออกมาเป็นคำ ชื่อคนอาจฟังผิด ใส่บทมาด้วยจะแก้ได้ทั้งหมด ซับที่ถอดอัตโนมัติเป็นร่างให้ตรวจก่อนใช้จริง ต้องใช้ CPU ที่มี AVX2 (Intel ตั้งแต่ปี 2013 / AMD ตั้งแต่ปี 2015)

Speech to text runs inside the app on the CPU only, with no GPU and no Python. One standard model per job, both linked on the Models page; drop the downloaded files in the Models folder (no sub-folders) and press Rescan:

- **Thai: [OpenThai2.1 ASR Edge](https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205)** by iApp Technology (Built on OpenThai2.1 ASR Edge by iApp Technology), about 100× real time. Thai subtitles are timed on the sound and cut at breaths; given the script, the app lays each script line on the sound (spelled as written, not as heard). Download its 7 files from [its page](https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205/tree/3791e157165e9f72d1c7010858de5228203be860) (`LICENSE`, `NOTICE` and, in `onnx`, `encoder.onnx`, `decoder_joint.onnx`, `frontend.npz`, `meta.json`, `tokenizer.model`) after reading the OpenThai Community License 1.1 there, and drop them in the Models folder.
- **Every other language, and language detection: [Whisper large-v3](https://huggingface.co/openai/whisper-large-v3)** by OpenAI as int8 ONNX (1.8 GB; 5 files from [its page](https://huggingface.co/onnx-community/whisper-large-v3-ONNX/tree/3b6257ad5e67aa523c7c07f4fea04d445eecc4a6): `config.json`, `added_tokens.json`, `vocab.json` and, in `onnx`, `encoder_model_int8.onnx`, `decoder_model_merged_int8.onnx`). With no language chosen, Whisper names the language first; Thai then goes to OpenThai.

OpenThai writes no punctuation, says numbers as words and may mishear names; a script fixes all three. Auto subtitles are a draft to check. A CPU with AVX2 is needed.

## สร้างเสียง / Voices

**VoxCPM2** ตัวเดียวสำหรับสร้างเสียง Master และโคลนจาก Master รองรับภาษาไทยและหลายภาษา รันในแอปด้วย [audio.cpp](https://github.com/0xShug0/audio.cpp) ไม่ใช้ Python ค่าเริ่มต้นคือ CPU เลือก GPU ได้ (ผ่าน Vulkan ถ้าเปิดบน GPU ไม่ได้จะกลับไปใช้ CPU เอง)

1. ตัวสร้างเสียงมาตรฐาน: โหลด `voxcpm2-q8_0.gguf` (2.96 GB) จาก[หน้าโหลด](https://huggingface.co/audio-cpp/audio.cpp-gguf/blob/d10b30545a7488e023baf7e34833c26a431734d7/VoxCPM2-GGUF/voxcpm2-q8_0.gguf) วางในโฟลเดอร์ Models แล้วกด สแกนใหม่ ในหน้า **Models** แอปตรวจ SHA-256 แล้วย้ายเข้า `Models\TTS\VoxCPM2` ส่วน runtime ของ audio.cpp (58 MB) แอปโหลดให้: ติ๊ก VoxCPM2 runtime แล้วกด ถัดไป
2. คำบรรยายเสียงเขียนภาษาไทยได้ แอปแปลเป็นภาษาอังกฤษก่อนส่งให้โมเดล (ถ้าสมองเป็นบัญชี ChatGPT ใช้บัญชีนั้นแปล ไม่อย่างนั้นใช้รายการคำในแอป) เพราะ VoxCPM2 จะอ่านคำบรรยายภาษาไทยออกเสียงไปด้วย
3. โฟลเดอร์ VoxCPM2 แบบเดิมของรุ่นก่อน (`model.safetensors`, `audiovae.pth`) ไม่ใช้แล้ว ลบได้
4. ไป **เสียงและซับไตเติล** เลือกคลิปเพื่อถอดเสียงและบันทึก SRT หรือบรรยายลักษณะเสียง ใส่ข้อความตัวอย่าง แล้วกด **สร้างและเก็บเสียง Master** เลือก Master เดิมเพื่ออ่านบทอื่นหรือเปลี่ยนภาษา เสียงที่สร้างอยู่ใน `sound\voice-lines` ซับไตเติล SRT อยู่ใน Folder Output เอาเข้าไทม์ไลน์ได้

**VoxCPM2** designs a synthetic Voice Master and clones from it. It runs in the app on [audio.cpp](https://github.com/0xShug0/audio.cpp), with no Python. The CPU is the default; the GPU choice runs it through Vulkan and falls back to the CPU when that does not start.

1. The standard voice model: download `voxcpm2-q8_0.gguf` (2.96 GB) from [its page](https://huggingface.co/audio-cpp/audio.cpp-gguf/blob/d10b30545a7488e023baf7e34833c26a431734d7/VoxCPM2-GGUF/voxcpm2-q8_0.gguf), drop it in the Models folder and press Rescan on the **Models** page: the app checks it and moves it into `Models\TTS\VoxCPM2`. The app fetches audio.cpp's runtime (58 MB) itself: tick VoxCPM2 runtime and press Next.
2. A voice description may be written in Thai: the app puts it into English first (with the ChatGPT account when that is the brain, otherwise with a word list in the app), because VoxCPM2 reads a Thai description out loud.
3. The VoxCPM2 folder of older versions (`model.safetensors`, `audiovae.pth`) is no longer used and can be deleted.
4. In **Speech and subtitles**, select a clip to transcribe and write an SRT. To create a voice, describe it and supply a sample line, then create a Voice Master. Reuse the saved Master to speak new lines, including in another supported language. Generated WAV lines are in `sound\voice-lines`; SRT subtitles are in Folder Output.

## Drama-3 Thai · Built with Fish Audio

เสียงพูดภาษาไทยที่ดีที่สุดในแอป เมื่อติดตั้งและยอมรับเงื่อนไขแล้ว บทภาษาไทยทุกบรรทัด (พากย์บท เสียงตัวละคร ลิปซิงก์แบบเสียงตรงตัว) ใช้ Drama-3 และ Voice Master ภาษาไทยที่สร้างใหม่จะพูดซ้ำด้วย Drama-3 ในเสียงเดิม บทภาษาอื่นยังใช้ VoxCPM2 ถ้า Drama-3 ทำงานไม่ได้ แอปกลับไปใช้ VoxCPM2 เอง

1. ตัวเสริม: โหลด `drama3-thai-anygpu-4gb.gguf` (หรือรุ่น Max สำหรับการ์ด 12 GB ขึ้นไป) จาก [หน้าโมเดลทางการ](https://huggingface.co/SanookAi/drama-3-thai) อ่านเงื่อนไขบนหน้านั้น วางไฟล์ในโฟลเดอร์ Models แล้วกด สแกนใหม่ แอปย้ายเข้า `Models\TTS\drama-3-thai` ส่วน runtime ติ๊ก Drama-3 Thai runtime ในหน้า Models แล้วกด ถัดไป แอปโหลด runtime พร้อม CUDA 12 DLL ของ NVIDIA (cudart, cuBLAS, cuFFT จากแพ็กเกจทางการของ NVIDIA) ไว้ข้างกัน ไม่ต้องติดตั้ง CUDA เอง ทุกไฟล์ตรวจ SHA-256
2. **ตั้งค่า → โมเดลเสียงในเครื่อง → Drama-3 Thai** ติ๊กยอมรับเงื่อนไข (โคลนเฉพาะเสียงของตัวเองหรือเสียงที่เจ้าของยินยอม ไม่แอบอ้างบุคคลจริง ไม่ใช้หลอกลวงหรือฉ้อโกง) แล้วบันทึก แอปใช้ Any GPU เป็นค่าเริ่มต้น เลือกรุ่นอื่นได้ในหน้าเดียวกัน

The best Thai speech in the app. Once installed and its terms accepted, every Thai line (dubbing, character voices, exact-voice lip-sync) uses Drama-3, and a new Thai Voice Master is said again by Drama-3 in the same voice. Other languages keep VoxCPM2, and the app falls back to VoxCPM2 if Drama-3 cannot run. It is an extra: download `drama3-thai-anygpu-4gb.gguf` (or Max, for 12 GB cards and up) from the [official page](https://huggingface.co/SanookAi/drama-3-thai), reading its terms there, drop it in the Models folder and press Rescan; the app moves it into `Models\TTS\drama-3-thai`. For the runtime, tick Drama-3 Thai runtime on the Models page and press Next: the app fetches it with NVIDIA's CUDA 12 DLLs (cudart, cuBLAS, cuFFT, from NVIDIA's own packages) beside it, so no CUDA install is needed; every file is checked against its SHA-256. Then accept the terms in **Settings → Local sound models → Drama-3 Thai**. Any GPU is the default edition; another can be chosen there.

### ไลเซนส์ / Licenses

| Model | สิทธิ์และข้อจำกัด / Rights and limits |
|---|---|
| [OpenThai2.1 ASR Edge](https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205) · iApp Technology | [OpenThai Community License 1.1](https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205/blob/main/LICENSE). ใช้ฟรีเพื่อวิจัย ส่วนตัว และทดสอบ ใช้เชิงพาณิชย์ฟรีเมื่อรายได้รวมทั้งกลุ่มไม่เกิน 10 ล้านดอลลาร์สหรัฐต่อปี (เก็บหลักฐานรายได้ไว้) เกินนั้นต้องขอ Enterprise License จาก iApp (sale@iapp.co.th) ก่อน แอปเก็บ `LICENSE` และ `NOTICE` ของ iApp ไว้ข้างโมเดล ตัวถอดใน Rust ของแอปพอร์ตมาจาก `edge_onnx.py` ของ iApp: Based on OpenThai2.1 ASR Edge made available by iApp Technology Co., Ltd. under the OpenThai Community License 1.1. Modified by INGODSTUDIO. / Free for research, personal use and evaluation, and for commercial use up to USD 10M annual group revenue (keep records); above that an Enterprise License from iApp first. |
| [Whisper large-v3](https://huggingface.co/openai/whisper-large-v3) (int8 ONNX by [onnx-community](https://huggingface.co/onnx-community/whisper-large-v3-ONNX)) | Apache-2.0 (OpenAI). ใช้เชิงพาณิชย์ แก้ไข และแจกจ่ายได้เมื่อคงประกาศ / Commercial use, modification and redistribution with the license notice. |
| [VoxCPM2](https://huggingface.co/openbmb/VoxCPM2) | Apache-2.0. ใช้เชิงพาณิชย์ได้ตามประกาศและข้อกำหนดต้นทาง ผู้เผยแพร่โมเดลห้ามการแอบอ้าง ฉ้อโกง และข้อมูลบิดเบือน / Commercial use with Apache-2.0 obligations. The model card prohibits impersonation, fraud and disinformation. |
| [Higgs TTS 3](https://huggingface.co/bosonai/higgs-tts-3-4b/blob/main/LICENSE) | โมเดลในเครื่องที่มีเงื่อนไขของผู้สร้าง ไม่ใช่โมเดลในแอป Higgs ให้สิทธิ์สร้างคอนเทนต์แบบมีเครดิตในบางกรณี แต่การนำไปฝังหรือให้บริการต้องมีสิทธิ์แยก / A local alternative with separate terms, not integrated. Its creator exception does not cover app integration or hosted use. |
| Drama-3 Thai โดย SanookAi (Built with Fish Audio) | [Fish Audio Community License v1.0](https://huggingface.co/SanookAi/drama-3-thai/blob/main/LICENSE): เสียงของตัวเองหรือที่เจ้าของยินยอมเท่านั้น ห้ามแอบอ้าง หลอกลวง ฉ้อโกง ผู้ใช้ต้องยอมรับเงื่อนไขในแอปก่อนใช้ / own or consented voices only; no impersonation, deception or fraud; accept in the app first. Runtime: Apache-2.0 |

INGODVDO runs speech locally and obtains no model weights during inference. Keep the original model notices with the files you install. ซับจากการถอดอัตโนมัติควรตรวจคำและจังหวะก่อนใช้ตัดต่อจริง / Auto-transcribed subtitles are a draft for editing.
