# เสียงและซับไตเติล / Speech and subtitles

[ภาษาไทย](../README.md) · [English](../README.en.md) · [INGODSTUDIO](https://ingodstudio.com)

## โมเดลเสียงอยู่ที่ไหน / Where sound models live

```text
Models\
├── LLM\        Qwen4 Basalt
├── Diffusion\  Tela (diffusion_models, text_encoders, vae, loras …)
├── ASR\        faster-whisper-large-v3\
├── TTS\        VoxCPM2\
├── Audio\      bandit-v2-multi.onnx  (หรือ / or bandit-v2-multi\bandit-v2-multi.onnx)
└── Other\      (สร้างเมื่อจัดของเข้า / made when something is sorted in)
```

ถ้ามีโมเดล Tela อยู่ที่อื่นแล้ว ใส่โฟลเดอร์นั้นใน **ตั้งค่า → โฟลเดอร์โมเดล Tela ที่มีอยู่แล้ว** แอปอ่านจากที่เดิมแทน `Models\Diffusion` ไม่ต้องย้ายหรือคัดลอก
ไฟล์ที่เลือกเข้ามาบนไดรฟ์เดียวกันจะลิงก์แบบ hardlink แทนการคัดลอก จึงไม่เปลืองพื้นที่

If your Tela models already live elsewhere, set that folder in **Settings → Existing Tela models folder**; the app reads it in place of `Models\Diffusion`, with nothing moved or copied. A model file picked from the same drive is hardlinked rather than copied, so it takes no extra space.

ทุกโมเดลเสียงหาด้วยลำดับเดียวกัน: พาธที่ตั้งใน **ตั้งค่า → โมเดลเสียงในเครื่อง** → ตัวแปร `INGOD_ASR_MODEL` / `INGOD_TTS_MODEL` / `INGOD_BANDIT_ONNX` → โฟลเดอร์ประเภทของมันใน Models → (เฉพาะ Bandit) ไฟล์ที่มากับโปรแกรมใน `app\bundled\` ถ้าไม่เจอที่ไหนเลย แอปให้เลือกไฟล์เอง ไฟล์ `bandit-v2-multi.onnx` ต้องผ่าน SHA-256 ก่อน แล้วแอปคัดลอกเข้า `Models\Audio` ดูสถานะทั้งหมดด้วยคำสั่ง `sound_models`

Every sound model is found in the same order: the path in **Settings → Local sound models**, then `INGOD_ASR_MODEL` / `INGOD_TTS_MODEL` / `INGOD_BANDIT_ONNX`, then its kind folder in Models, then (Bandit only) the copy that comes with the program in `app\bundled\`. When none has it, the app asks you to pick the file; `bandit-v2-multi.onnx` must pass its SHA-256 check and is then copied into `Models\Audio`. `sound_models` shows the state of all three.

| งาน / Job | โฟลเดอร์ / Folder | คำสั่ง / Commands |
|---|---|---|
| ถอดเสียง / Speech to text | `Models\ASR` | `sound_transcribe` |
| เสียงตัวละคร / Voices | `Models\TTS` | `sound_voices`, `sound_voice_create`, `sound_voice_speak` |
| แยกเสียงพูด เพลง SFX / Split speech, music, SFX | `Models\Audio` | `sound_separate`, `sound_model_adopt` |
| คลังเสียง Voice · BGM · Music · SFX / Sound library | โฟลเดอร์ที่ผูกไว้ / bound folders | หน้า **คลังเสียง** / **Sound library** page |

## ติดตั้งและใช้งาน

ใช้สองโมเดลในเครื่อง: **faster-whisper large-v3** ถอดเสียงไทยและหลายภาษาด้วย CPU INT8 และ **VoxCPM2** ตัวเดียวสำหรับสร้างเสียง Master และโคลนจาก Master รองรับภาษาไทยและหลายภาษา เลือก CPU เป็นค่าเริ่มต้น และเลือก NVIDIA GPU ได้ถ้าต้องการและ Python ใช้ CUDA ได้

1. สร้าง Python 3.12 virtual environment แยก แล้วติดตั้งแพ็กเกจตามตัวอย่างด้านล่าง
2. ดาวน์โหลด [faster-whisper-large-v3](https://huggingface.co/Systran/faster-whisper-large-v3) และ [VoxCPM2](https://huggingface.co/openbmb/VoxCPM2) เอง วางทั้งโฟลเดอร์ที่ `Models\ASR\faster-whisper-large-v3` และ `Models\TTS\VoxCPM2` หรือเลือกโฟลเดอร์ของโมเดลที่มีแล้วใน **ตั้งค่า → โมเดลเสียงในเครื่อง** จึงไม่ต้องเก็บซ้ำ
3. เลือก `python.exe` ของ venv บันทึกการตั้งค่า แล้วกด **สแกนโมเดล** ดูสถานะและไลเซนส์
4. ไป **เสียงและซับไตเติล** เลือกคลิปเพื่อถอดเสียงและบันทึก SRT (เวลาเป็นช่วงประโยค) หรือบรรยายลักษณะเสียง ใส่ข้อความตัวอย่าง แล้วกด **สร้างและเก็บเสียง Master** เลือก Master เดิมเพื่ออ่านบทอื่นหรือเปลี่ยนภาษา เสียงที่สร้างอยู่ใน `sound\voice-lines` ซับไตเติล SRT อยู่ใน Folder Output เอาเข้าไทม์ไลน์ได้

## Install and use

Use **faster-whisper large-v3** for Thai and multilingual transcription (CPU INT8) and **VoxCPM2** for both synthetic Voice Master design and cloning. Synthesis defaults to CPU. Choose NVIDIA GPU only if your Python environment has CUDA-enabled PyTorch.

1. Create a Python 3.12 virtual environment and install the packages below.
2. Download [faster-whisper-large-v3](https://huggingface.co/Systran/faster-whisper-large-v3) and [VoxCPM2](https://huggingface.co/openbmb/VoxCPM2) yourself. Put the complete model folders at `Models\ASR\faster-whisper-large-v3` and `Models\TTS\VoxCPM2`, or choose existing folders in **Settings → Local sound models**.
3. Point the app to that virtual environment's `python.exe`, save, and scan the Model list.
4. In **Speech and subtitles**, select a clip to transcribe and write segment-timed SRT. To create a voice, describe it and supply a sample line, then create a Voice Master. Reuse the saved Master to speak new lines, including in another supported language. Generated WAV lines are in `sound\voice-lines`; SRT subtitles are in Folder Output.

```powershell
py -3.12 -m venv speech
.\speech\Scripts\python.exe -m pip install torch torchaudio --index-url https://download.pytorch.org/whl/cpu
.\speech\Scripts\python.exe -m pip install faster-whisper==1.1.1 av==17.1.0 ctranslate2==4.8.1 voxcpm==2.0.3
```

## Drama-3 Thai · Built with Fish Audio

เสียงพูดภาษาไทยที่ดีที่สุดในแอป เมื่อติดตั้งและยอมรับเงื่อนไขแล้ว บทภาษาไทยทุกบรรทัด (พากย์บท เสียงตัวละคร ลิปซิงก์แบบเสียงตรงตัว) ใช้ Drama-3 และ Voice Master ภาษาไทยที่สร้างใหม่จะพูดซ้ำด้วย Drama-3 ในเสียงเดิม บทภาษาอื่นยังใช้ VoxCPM2 ถ้า Drama-3 ทำงานไม่ได้ แอปกลับไปใช้ VoxCPM2 เอง

1. รายการติดตั้งของแอป (หน้า Models หรือหน้าแรกตอนเปิดแอปครั้งแรก) ติ๊ก Drama-3 Any GPU และ runtime ไว้ให้เป็นค่าเริ่มต้น กด ถัดไป แล้วแอปโหลดจาก [หน้าโมเดลทางการ](https://huggingface.co/SanookAi/drama-3-thai) ลง `Models\TTS\drama-3-thai` พร้อม CUDA 12 DLL ของ NVIDIA (cudart, cuBLAS, cuFFT จากแพ็กเกจทางการของ NVIDIA) ไว้ข้างตัว runtime ไม่ต้องติดตั้ง CUDA เอง ทุกไฟล์ตรวจ SHA-256 รุ่น Max (การ์ด 12 GB ขึ้นไป) ติ๊กเองได้
2. **ตั้งค่า → โมเดลเสียงในเครื่อง → Drama-3 Thai** ติ๊กยอมรับเงื่อนไข (โคลนเฉพาะเสียงของตัวเองหรือเสียงที่เจ้าของยินยอม ไม่แอบอ้างบุคคลจริง ไม่ใช้หลอกลวงหรือฉ้อโกง) แล้วบันทึก แอปใช้ Any GPU เป็นค่าเริ่มต้น เลือกรุ่นอื่นได้ในหน้าเดียวกัน

The best Thai speech in the app. Once installed and its terms accepted, every Thai line (dubbing, character voices, exact-voice lip-sync) uses Drama-3, and a new Thai Voice Master is said again by Drama-3 in the same voice. Other languages keep VoxCPM2, and the app falls back to VoxCPM2 if Drama-3 cannot run. The install checklist ticks Drama-3 Any GPU and its runtime by default: Next downloads them from the [official page](https://huggingface.co/SanookAi/drama-3-thai) into `Models\TTS\drama-3-thai`, with NVIDIA's CUDA 12 DLLs (cudart, cuBLAS, cuFFT, from NVIDIA's own packages) beside the runtime, so no CUDA install is needed; every file is checked against its SHA-256. Max (12 GB cards and up) is optional. Then accept the terms in **Settings → Local sound models → Drama-3 Thai**. Any GPU is the default edition; another can be chosen there.

### ไลเซนส์ / Licenses

| Model | สิทธิ์และข้อจำกัด / Rights and limits |
|---|---|
| [faster-whisper large-v3](https://huggingface.co/Systran/faster-whisper-large-v3) | MIT. ใช้เชิงพาณิชย์ แก้ไข และแจกจ่ายได้เมื่อคงประกาศ / Commercial use, modification and redistribution with the license and copyright notice. |
| [VoxCPM2](https://huggingface.co/openbmb/VoxCPM2) | Apache-2.0. ใช้เชิงพาณิชย์ได้ตามประกาศและข้อกำหนดต้นทาง ผู้เผยแพร่โมเดลห้ามการแอบอ้าง ฉ้อโกง และข้อมูลบิดเบือน / Commercial use with Apache-2.0 obligations. The model card prohibits impersonation, fraud and disinformation. |
| [OpenThai 2.1 ASR Edge](https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205) | ทางเลือกไทยล้วนที่ใช้ CPU นอกแอป ไม่เพิ่มเป็นโมเดลซ้ำในแอป / Thai-only CPU alternative used separately. OpenThai Community License: commercial use up to USD 10M annual group revenue or applicable budget; above that requires an enterprise license. |
| [Higgs TTS 3](https://huggingface.co/bosonai/higgs-tts-3-4b/blob/main/LICENSE) | โมเดลในเครื่องที่มีเงื่อนไขของผู้สร้าง ไม่ใช่โมเดลในแอป Higgs ให้สิทธิ์สร้างคอนเทนต์แบบมีเครดิตในบางกรณี แต่การนำไปฝังหรือให้บริการต้องมีสิทธิ์แยก / A local alternative with separate terms, not integrated. Its creator exception does not cover app integration or hosted use. |
| Drama-3 Thai (Built with Fish Audio) | [Fish Audio Community License v1.0](https://huggingface.co/SanookAi/drama-3-thai/blob/main/LICENSE): เสียงของตัวเองหรือที่เจ้าของยินยอมเท่านั้น ห้ามแอบอ้าง หลอกลวง ฉ้อโกง ผู้ใช้ต้องยอมรับเงื่อนไขในแอปก่อนใช้ / own or consented voices only; no impersonation, deception or fraud; accept in the app first. Runtime: Apache-2.0 |

INGODVDO runs speech locally and obtains no model weights during inference. Keep the original model notices with the files you install. ซับจากการถอดอัตโนมัติควรตรวจคำและจังหวะก่อนใช้ตัดต่อจริง / Auto-transcribed subtitles are a draft for editing.
