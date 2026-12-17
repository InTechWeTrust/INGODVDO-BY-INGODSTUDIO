# INGODVDO · Ingodvdo-Preview-V1.5.0

![INGOD Studio](docs/images/banner.jpg)

**แอป Windows สำหรับวางแผน เรนเดอร์ ตรวจ และตัดต่อวิดีโอ AI ในเครื่องของคุณเอง** พัฒนาโดย **[INGODSTUDIO · ingodstudio.com](https://ingodstudio.com)**
เรนเดอร์ด้วย Tela 0.5.23 รุ่นทางการ (MiniMax H3) และมี **GODO (โกโด)** ผู้ช่วยที่สั่งงานแอปให้ได้ตั้งแต่ต้นจนจบ

**A Windows app to plan, render, check and edit AI video on your own PC.** Made by INGODSTUDIO. It renders with the official
Tela 0.5.23 (MiniMax H3), and **GODO** is an assistant that can run the whole app for you.

## ⬇ ดาวน์โหลด · Download

### [**INGODVDO_x64-setup.exe · รุ่นล่าสุด · latest**](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/latest/download/INGODVDO_x64-setup.exe) · Windows 10/11 64-bit · ~18 MB

### [**📘 คู่มือการใช้ + คำถาม-คำตอบ (PDF) · User guide & Q&A**](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/raw/main/docs/INGODVDO-Manual-QA.pdf) · สารบัญกดได้ · clickable contents

| | ภาษาไทย | English |
| --- | --- | --- |
| ตัวติดตั้ง · Installer | ราว 18 MB ตัวโปรแกรมเปล่า ไม่มีโมเดลหรือมีเดีย ลิงก์นี้ให้รุ่นล่าสุดเสมอ ขนาดจริงทุกไบต์ดูได้ในหน้า Release | about 18 MB, the bare program: no models, no media. The link always gives the latest version; exact sizes are on the release page |
| ระหว่างติดตั้ง · During setup | ดาวน์โหลด runtime ให้เองราว **0.8 GB** (Tela, สมอง GODO, ตัวแยกเสียง Bandit v2) ไม่มี Python สำหรับเสียงแล้ว ข้อ 1 และ 3 แอปโหลด Drama-3 runtime 0.8 GB ตอนเปิดครั้งแรกด้วย (ข้อ 2 ติ๊กเองหลังตั้งโฟลเดอร์ Models) | downloads about **0.8 GB** of runtimes by itself (Tela, GODO's engine, Bandit v2 sound splitter; no speech Python any more), with choices 1 and 3 the app also gets the 0.8 GB Drama-3 runtime on first start (with 2, tick it once your Models folder is set) |
| พื้นที่หลังติดตั้ง · Disk after setup | ราว 1.3 GB ก่อนโหลดโมเดล | about 1.3 GB before models |
| SHA-256 | [SHA256SUMS.txt](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/latest/download/SHA256SUMS.txt) (รุ่นล่าสุด · latest) · ทุกรุ่น / all releases: [Releases](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases) | |

ตอนติดตั้งเลือกได้ว่าจะให้แอปโหลดโมเดลแค่ไหน (โหลดตอนเปิดแอปครั้งแรก ทีละตัว หยุดและต่อได้):
The installer asks how many models the app should download (on first start, one by one; stop and resume any time):

| ตัวเลือก · Choice | ขนาด · Size | เหมาะกับ · For |
| --- | ---: | --- |
| 1. โมเดลมาตรฐาน · Standard models (แนะนำ · recommended) | ~139 GB · 19 items | เริ่มใช้งานครบทุกหน้า · everything the app needs to start |
| 2. ไม่โหลดโมเดล · No models | 0 | มีโมเดลอยู่แล้ว ชี้โฟลเดอร์ Models ในแอปทีหลัง · you already have them; point the app at your Models folder later |
| 3. ครบทุกโมเดล · Every model | ~295 GB · 31 items | ทุกขนาด INT8 / INT4 / NVFP4, Drama-3 Max, สมอง GODO ในเครื่อง · all sizes, Drama-3 Max, GODO's local brain |

ต้องมี FFmpeg/FFprobe เอง (ไม่ได้แนบมา) · FFmpeg/FFprobe are not bundled; install your own.

## ⚖ ไลเซนส์ · License — อ่านก่อนใช้ · read this first

INGODVDO ใช้ **[Business Source License 1.1 (BUSL-1.1)](LICENSE)** พร้อม **Additional Use Grant** ของ INGODSTUDIO ([สรุปภาษาไทย](docs/LICENSE.th.md))
INGODVDO is under the **[Business Source License 1.1 (BUSL-1.1)](LICENSE)** with INGODSTUDIO's **Additional Use Grant**.

### ✅ ใช้ส่วนตัว และคนทำงานรายย่อย · Personal use and small creators — ฟรี · free

ใช้ผลิตสื่อได้ฟรี **ตราบที่ "Total Finances" ของคุณ (รวมบริษัทในเครือ) ไม่เกิน USD 100,000 ต่อปี**
Free production use **while your Total Finances (with your affiliates) stay at or under USD 100,000 a year**:

| ทำได้ฟรี · Free to | |
| --- | --- |
| สร้างภาพ วิดีโอ เสียง หนัง ซีรีส์ คลิป | make images, video, audio, films, series, clips |
| ทำคอนเทนต์ลงโซเชียล และหารายได้บน YouTube / TikTok / Facebook | make social content and earn from YouTube / TikTok / Facebook |
| รับจ้างผลิตงานให้ลูกค้า ทำโฆษณา ขายหรือให้สิทธิ์ผลงาน | produce for paying clients, make ads, sell or license your work |
| ใช้ในองค์กรเพื่อผลิตสื่อ ใช้ CLI / AI agent / สคริปต์ของแอปกับงานตัวเอง | use it inside an organization, and drive it with its CLI, agents and scripts for your own work |
| คัดลอก แก้ไข fork และแจกจ่ายซ้ำตาม BSL 1.1 (ต้องแนบ LICENSE) | copy, modify, fork and redistribute under BSL 1.1 (keep the LICENSE) |

- **"Total Finances"** = ค่าที่สูงกว่าระหว่าง (1) รายได้รวมก่อนหักค่าใช้จ่ายใน 12 เดือนล่าสุดหรือปีบัญชีล่าสุด กับ (2) เงินทุนจากภายนอกที่เคยระดมรวมทั้งหมด
  นับรวมทุกบริษัทในเครือ บุคคลธรรมดานับรายได้จากธุรกิจทุกอย่าง
  The higher of (1) gross revenue for the last 12 months or last fiscal year and (2) all outside funding ever raised, counted across
  you and your affiliates.
- ผลงานที่สร้างเป็นของคุณ INGODSTUDIO ไม่อ้างสิทธิ์ในผลงาน · What you make is yours; INGODSTUDIO claims no ownership of it.

### 💼 บริษัทและธุรกิจ · Companies and businesses

| กรณี · Case | ต้องทำอะไร · What you need |
| --- | --- |
| Total Finances **เกิน USD 100,000** · **over USD 100,000** | ใช้ต่อได้อีก **60 วัน** จากนั้นต้องมี **Commercial License** จาก INGODSTUDIO · **60 days** of grace, then a **Commercial License** from INGODSTUDIO |
| นำแอปไปให้บริการหรือขายเป็นซอฟต์แวร์ **ไม่ว่ารายได้เท่าไร**: ขายต่อ, white-label, เปลี่ยนแบรนด์, SaaS / PaaS, API โฮสต์, บริการ inference, ฝังในผลิตภัณฑ์หรือ backend ที่ขาย, ให้คนอื่นเข้าถึงความสามารถหลักของแอปผ่านบริการของคุณ | **Commercial License ตั้งแต่วันแรก** (รวมการเรียกผ่าน CLI / API / subprocess / proxy / UI wrapper / AI agent ด้วย) |
| Running it as a software product or service **at any revenue**: resale, white-label, rebranding, SaaS / PaaS, hosted API, managed inference, embedding in a product or backend you sell, giving others access to its core features through your service | **Commercial License from day one** (also when called through CLI, API, subprocess, proxy, UI wrapper or AI agent) |

Commercial License ตกลงเป็นลายลักษณ์อักษรกับ INGODSTUDIO (แบ่งรายได้ ค่าลิขสิทธิ์ enterprise ค่าธรรมเนียมคงที่ หรือพาร์ตเนอร์)
A Commercial License is agreed in writing with INGODSTUDIO (revenue share, royalty, enterprise, fixed fee or partnership): [ingodstudio.com](https://ingodstudio.com)

### 📅 เปลี่ยนเป็นโอเพนซอร์ส · Change to open source

แต่ละรุ่นเปลี่ยนเป็น **GPL-2.0-or-later** อัตโนมัติเมื่อครบ 4 ปีนับจากวันเผยแพร่ครั้งแรก (รุ่น 1.0.0: 14 ธ.ค. 2030)
Each version becomes **GPL-2.0-or-later** four years after its first release (1.0.0: 2030-12-14).

### ⚠ ส่วนประกอบและโมเดลของผู้อื่น · Other people's components and models

ไลเซนส์นี้ครอบคลุมเฉพาะงานของ INGODSTUDIO **Tela, Basalt, FFmpeg และโมเดลทุกตัวใช้เงื่อนไขของเจ้าของแต่ละราย** ต้องทำตามด้วย
This license covers INGODSTUDIO's own work only. **Tela, Basalt, FFmpeg and every model keep their owners' terms**, which you must follow too:

- **Tela** (Sfumato AI): BSL 1.1 ของ Tela เอง เกณฑ์ USD 1M และข้อจำกัดการโฮสต์ · Tela's own BSL 1.1, USD 1M threshold and hosting limits
- **MiniMax H3 / H3-Image**: Community License **ไม่อนุญาตให้ใช้ใน EU, UK, เกาหลีใต้ และสหรัฐฯ (รวมผลงานที่สร้าง)** และมีเกณฑ์รายได้ของตัวเอง ·
  Community License **excludes the EU, UK, Republic of Korea and US (outputs included)** and has its own revenue limits
- **Drama-3 Thai**: ใช้ได้กับเสียงของตัวเองหรือที่เจ้าของยินยอมเท่านั้น · own or consented voices only
- รายละเอียดและเครดิตทั้งหมด · Full credits and licenses: **[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)** · [ที่มาของส่วนประกอบ · Provenance](docs/PROVENANCE.md)

> สรุปนี้ช่วยให้อ่านง่าย ข้อความใน [LICENSE](LICENSE) เป็นตัวที่มีผล · This summary is for reading ease; the [LICENSE](LICENSE) text governs.

## ตัวอย่างงาน · Sample clip

คลิปตัวอย่าง 60 วินาที ทำด้วย INGODVDO โดยทีม Ingodstudio (กดเล่นได้บนหน้านี้) · A 60-second sample made with INGODVDO by the Ingodstudio team (plays on this page).

https://github.com/user-attachments/assets/562d7781-8634-4d60-b513-8216da2b058c

## ภาพหน้าจอ · Screenshots

| คลังโปรเจ้ค + GODO · Projects + GODO | คิวงาน · Job queue |
| --- | --- |
| ![Projects](docs/images/projects.png) | ![Queue](docs/images/queue.png) |
| **สตูดิโองานอิสระ · Studio** | **โมเดล · Models** |
| ![Studio](docs/images/studio.png) | ![Models](docs/images/models.png) |
| **คลังเสียง · Sound library** | |
| ![Sound](docs/images/sound.png) | |

## ทำอะไรได้บ้าง · What it does

| ภาษาไทย | English |
| --- | --- |
| **โปรเจ้ค ตอน ซีน คลิป** พร้อมรูปเรฟตัวละคร พร็อพ สถานที่ และคลิปต่อจากเฟรมท้ายจริงของคลิปก่อน | **Projects, episodes, scenes, clips** with character, prop and place refs; each clip continues from the real last frame of the one before |
| **สตูดิโองานอิสระ**: ข้อความ → วิดีโอ, เฟรมเปิด–ปิด, เรฟภาพ/คลิป/เสียง, แบ่งช็อต, ภาพนิ่ง, Long Take สูงสุด 5 นาที | **Studio**: text to video, first/last frame, image/clip/sound refs, shots, stills, Long Take up to 5 minutes |
| **คิวงาน** กำลังทำ → ต้องให้คุณดู → รอคิว → เสร็จแล้ว พร้อมความคืบหน้าแต่ละตอน | **Job queue**: running → needs you → waiting → done, with per-episode progress |
| **Smart Audit** ให้ AI ตรวจทุกเทค ล่า seed เก็บเทคที่ดีที่สุด และ FaceFix ซ่อมหน้า | **Smart Audit** checks every take, hunts seeds, keeps the best take; FaceFix repairs faces |
| **เสียง**: เสียงตัวละคร พากย์ไทยด้วย Drama-3 / VoxCPM2 ลิปซิงก์ ถอดเสียงเป็นซับ แยกเสียงพูด/เพลง/เอฟเฟกต์ | **Sound**: character voices, Thai dubbing (Drama-3 / VoxCPM2), lip-sync, subtitles from speech, speech/music/SFX split |
| **ไทม์ไลน์หลายแทร็ก** ตัด สปีด เลเยอร์ ซับ ส่งออก MP4 | **Multi-track timeline**: cut, speed, layers, subtitles, MP4 export |
| **งบหน่วยความจำ** เทียบคลิปกับ VRAM/RAM ของเครื่อง และ Model Standby AUTO / ON / OFF | **Memory budget** against your VRAM/RAM, and Model Standby AUTO / ON / OFF |
| **GODO** สั่งงานเป็นภาษาไทยหรืออังกฤษ ทำได้ตั้งแต่สร้างโปรเจ้คจนส่งออก และขออนุญาตก่อนใช้ GPU | **GODO** takes Thai or English requests from project to export, and asks before using the GPU |
| **CLI / Headless** ให้สคริปต์หรือ AI agent สั่งผ่าน JSON ใช้คิวเดียวกับหน้าจอ | **CLI / headless** JSON interface on the same queue, for scripts and agents |

รายละเอียดเต็ม · Full details: [GODO](docs/GODO.md) · [CLI](docs/CLI.md) ([EN](docs/CLI.en.md)) · [เสียง · Voice](docs/VOICE.md) · [English README](README.en.md)

## ทดสอบแล้ว · Tested on

| เครื่อง · Machine | ผล · Result |
| --- | --- |
| RTX 5090 (32 GB) + RAM 128 GB | ผ่าน · passed |
| RTX 5070 Ti (16 GB) + RAM 64 GB | ผ่าน · passed |
| จำกัด VRAM 8 GB + RAM 16 GB · limited to 8 GB VRAM + 16 GB RAM | ผ่าน · passed |

ยังต้องไล่ทดสอบกรณีอื่นเพิ่มเติม · More cases still need testing. ตัวเลขละเอียด · Numbers: [docs/HARDWARE.md](docs/HARDWARE.md)

## ติดตั้ง · Install

1. รันตัวติดตั้ง เลือกโฟลเดอร์ (แนะนำ `D:\Programs\INGODVDO-INGODSTUDIO\app`) และเลือกชุดโมเดล ตัวติดตั้งดาวน์โหลด runtime ให้เอง
   Run the installer, pick a folder (suggested `D:\Programs\INGODVDO-INGODSTUDIO\app`) and a model set; it downloads the runtimes itself.
2. เปิดแอปครั้งแรก หน้าโมเดลเปิดเองและเริ่มโหลดชุดที่เลือก ถ้าเลือก "ไม่โหลดโมเดล" ให้ตั้งโฟลเดอร์ Models ใน **ตั้งค่า** ก่อน แล้วติ๊กเฉพาะที่ขาด (เช่น Drama-3 Thai runtime) กด **ถัดไป**
   On first start the Models page opens and starts the chosen downloads. With "No models", set your Models folder in **Settings** first, then tick only what is missing (such as the Drama-3 Thai runtime) and press **Next**.
3. ตั้ง FFmpeg/FFprobe ใน **ตั้งค่า** · Set FFmpeg/FFprobe in **Settings**.
4. แอปตรวจรุ่นใหม่จาก GitHub ทุกครั้งที่เปิด ไฟล์อัปเดตมีลายเซ็น · The app checks GitHub for signed updates at every start.

ถ้าขั้นดาวน์โหลด runtime ไม่เสร็จ (เช่นเน็ตหลุด) กด **ตั้งค่า → ติดตั้ง runtime ให้อัตโนมัติ** · If a runtime download did not finish,
use **Settings → Install the runtimes for me**.

### ทุกอย่างอยู่ในโฟลเดอร์โปรแกรม · Everything stays beside the program

เมื่อ `ingodvdo.exe` อยู่ใน `<โฟลเดอร์ INGODVDO…>\app` แอปเก็บทุกอย่างไว้ข้างกัน ไม่ลงไดรฟ์ C ·
With `ingodvdo.exe` in `<an INGODVDO… folder>\app`, everything is kept next to it, not on drive C:

| โฟลเดอร์ · Folder | เก็บอะไร · Holds |
| --- | --- |
| `app\` | โปรแกรม Tela, Basalt, Bandit v2 · the program, Tela, Basalt, Bandit v2 |
| `runtime\` | Python สำหรับเสียงของรุ่นก่อน 1.5 ไม่ใช้แล้ว ลบได้ · the speech Python of versions before 1.5, no longer used, safe to delete |
| `projects\` `studio\` `sound\` `input\` `output\` | โปรเจ้ค งานสตูดิโอ คลังเสียง ไฟล์นำเข้าและส่งมอบ · projects, studio work, sounds, imports, deliveries |
| `data\` `temp\` | ฐานข้อมูล แชต สกิล ไฟล์ชั่วคราว · database, chats, skills, temporary files |
| `models\` | โฟลเดอร์ Models เริ่มต้น ย้ายได้ในตั้งค่า · default Models folder, can be moved in Settings |

### ถอนการติดตั้ง · Uninstall

ตัวถอนการติดตั้งถอนโปรแกรมและ runtime เสมอ แล้วถามด้วยกล่องติ๊กสองช่อง ·
The uninstaller always removes the program and its runtimes, then asks with two tick boxes:

| ติ๊ก · Ticked | ลบเพิ่ม · Also removes |
| --- | --- |
| — | ไม่มี: โมเดลและมีเดียอยู่ครบ · nothing: models and media stay |
| โมเดล · Models | โมเดลที่แอปติดตั้งเอง · models the app installed |
| มีเดีย · Media | `projects\` `studio\` `sound\` `input\` `output\` `temp\` `data\` |

ทุกอย่างไปถังรีไซเคิลของ Windows และแอปลบเฉพาะไฟล์ที่ตัวเองติดตั้งหรือสร้าง ไฟล์ของโปรแกรมอื่นในโฟลเดอร์ Models เดียวกันไม่ถูกแตะ ·
Everything goes to the Windows Recycle Bin, and only files the app installed or made are taken; other programs' files in a shared
Models folder stay.

## สร้างจากซอร์ส · Build from source

ต้องมี · Needs: Rust, Trunk, Tauri CLI, MSVC build tools, WebView2

```powershell
python -B tools/prepare_basalt.py
rustup target add wasm32-unknown-unknown
Push-Location ui; trunk build --release; Pop-Location
cargo test --workspace --locked
cargo tauri build -- --locked
```

ขั้นตอนออกรุ่น · Release steps: [docs/RELEASE.md](docs/RELEASE.md)

## ขอบคุณ · Credits

ขอบคุณผู้สร้าง Tela (Sfumato AI), Basalt (Jesús Gulfo), MiniMax H3, Bandit v2 (Karn N. Watcharasupat, Chih-Wei Wu, Iroro Orife),
audio.cpp (ShugoAI), Drama-3 Thai, OpenThai2.1 ASR Edge (iApp Technology), Whisper (OpenAI), VoxCPM (OpenBMB), ONNX Runtime, ฟอนต์ Anuphan และ Mali, face_yolov8n (Bingsu),
PixelAI Labs และทุกโครงการโอเพนซอร์สที่ INGODVDO ใช้ รายชื่อ เวอร์ชัน และไลเซนส์ครบใน [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)

Thanks to the authors of Tela, Basalt, MiniMax H3, Bandit v2, audio.cpp, Drama-3 Thai, OpenThai2.1 ASR Edge (iApp Technology), Whisper (OpenAI), VoxCPM (OpenBMB), ONNX Runtime, the
Anuphan and Mali typefaces, face_yolov8n, PixelAI Labs and every open-source project INGODVDO uses. Names, versions and licenses:
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

© 2026 INGODSTUDIO · [ingodstudio.com](https://ingodstudio.com)
