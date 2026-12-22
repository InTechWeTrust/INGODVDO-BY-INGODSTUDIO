# INGODVDO · Ingodvdo-Preview-V1.12.5

![INGOD Studio](docs/images/banner.png)

> **ภาษาไทยอยู่ด้านบน ฉบับภาษาอังกฤษอยู่ด้านล่าง → [English version below](#english)**

<a id="thai"></a>

## ภาษาไทย

**แอป Windows สำหรับวางแผน เรนเดอร์ ตรวจ และตัดต่อวิดีโอ AI ในเครื่องของคุณเอง** พัฒนาโดย **[INGODSTUDIO · ingodstudio.com](https://ingodstudio.com)**
เรนเดอร์ด้วย Tela 0.5.26 รุ่นทางการ (MiniMax H3) และมี **GODO (โกโด)** ผู้ช่วยที่สั่งงานแอปให้ได้ตั้งแต่ต้นจนจบ

### ⬇ ดาวน์โหลด

#### [**INGODVDO_x64-setup.exe · รุ่นล่าสุด**](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/latest/download/INGODVDO_x64-setup.exe) · Windows 10/11 64-bit · ~33 MB

#### [**📘 คู่มือการใช้ + คำถาม-คำตอบ (PDF)**](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/raw/main/docs/INGODVDO-Manual-QA.pdf) · สารบัญกดได้

| | |
| --- | --- |
| ตัวติดตั้ง | ราว 33 MB (รวม Visual C++ Redistributable) ไม่มีโมเดลสร้างงานและไม่มีมีเดีย ลิงก์นี้ให้รุ่นล่าสุดเสมอ ขนาดจริงทุกไบต์ดูได้ในหน้า Release |
| ระหว่างติดตั้ง | ดาวน์โหลด runtime ให้เองราว **0.8 GB** (Tela, สมอง GODO, ตัวแยกเสียง Bandit v2) ไม่มี Python สำหรับเสียง ไม่โหลดโมเดล (ดูหัวข้อโมเดลด้านล่าง) |
| พื้นที่หลังติดตั้ง | ราว 1.3 GB ก่อนโหลดโมเดล |
| SHA-256 | [SHA256SUMS.txt](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/latest/download/SHA256SUMS.txt) (รุ่นล่าสุด) · ทุกรุ่น: [Releases](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases) |

### 🤖 ให้เอเจนต์ติดตั้งและทำคลิปให้

ไม่ต้องตั้งค่าเอง เปิด [OpenCode](https://opencode.ai) หรือเอเจนต์ตัวอื่นที่รันคำสั่งในเครื่องได้ แล้ววางข้อความนี้

> ช่วยติดตั้ง INGODVDO จาก https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO ทำตามหัวข้อ "For AI agents" ใน README แล้วพาฉันทำวิดีโอคลิปแรก

เอเจนต์จะติดตั้งแอป เช็กเครื่อง บอกว่าต้องโหลดอะไรขนาดเท่าไร ถามก่อนโหลด แล้วทำคลิปให้
ติดตั้งแอปไว้แล้ว: เปิดแอป → **ตั้งค่า** → **คัดลอกข้อความ** แล้วเอาไปวางให้เอเจนต์

โมเดลฟรีใน OpenCode ที่ลองแล้วทำจนจบ: **Muse Ember 1.1 Free** (เร็ว) และ **DeepSeek V4.1 Flash Free** (คิดนานกว่า) เลือกตัวที่เขียนว่า Free ไม่ต้องล็อกอิน

สั่งต่อเป็นภาษาบ้านๆ ได้เลย เช่น

- ละครหลายตอนจากไอเดีย: *อยากได้ละครสั้น 2 ตอน ตอนละครึ่งนาที ป้าขายข้าวแกงโดนดูถูก ที่แท้เป็นเจ้าของตลาด*
- จากคลิปตัวอย่าง: *ชอบคลิปนี้ "C:\Users\...\คลิป.mp4" อยากได้ละครแนวประมาณนี้ 2 ตอน แต่งเรื่องใหม่ให้*
- จากแม่แบบ: เปิดแอป → **แม่แบบเรื่อง** → เลือกเรื่อง → **คัดลอกคำสั่งไปวางใน OpenCode**
- แก้งานที่เสีย: *คลิปที่ 3 มือเพี้ยน ทำใหม่ให้หน่อย*
- เครื่องค้างหรือช้า: *เรนเดอร์ทีไรคอมค้าง ปรับแอปให้เข้ากับเครื่องนี้ที* (เอเจนต์ใช้คำสั่ง `tune` ลดการใช้การ์ดจอและแรมลงทีละขั้น)

เปิดแชตใหม่ก็สั่งต่อได้ ไม่ต้องบอกใหม่ว่า INGODVDO คืออะไร แอปวางสกิลเล็กๆ ไว้ที่ `.agents\skills\ingodvdo` (และ `.claude\skills` ถ้ามีโฟลเดอร์ `.claude`)
ในโฟลเดอร์ผู้ใช้ให้ ถอนแอปแล้วสกิลนี้หายไปด้วย

### 🧠 โมเดล: โหลดเองจากหน้าเว็บ วางในโฟลเดอร์เดียว

> **INGODVDO ไม่แจกโมเดล และไม่ดาวน์โหลดโมเดลให้** ยกเว้นโมเดลที่ไลเซนส์อนุญาตให้แจกต่อได้เมื่อให้เครดิตที่มา
> ตัวติดตั้งและตัวแอปไม่มีโมเดลสำหรับสร้างวิดีโอ ภาพ เสียง ซับ หรือสมอง AI ผู้ใช้โหลดเองจากหน้าของเจ้าของโมเดล
> อ่านและยอมรับไลเซนส์กับเจ้าของโดยตรง แอปแค่ชี้ลิงก์ ตรวจไฟล์ และจัดเข้าที่
>
> ที่มากับโปรแกรมมีไฟล์เดียว คือตัวแยกเสียง Bandit v2 (`bandit-v2-multi.onnx`, 143 MB, CC BY-SA 4.0 ของ
> Karn N. Watcharasupat, Chih-Wei Wu, Iroro Orife) ไลเซนส์อนุญาตให้แจกต่อเมื่อให้เครดิต และเงื่อนไขมีผลกับไฟล์นี้เท่านั้น
> ไม่ลามถึงตัวแอป INGODSTUDIO แปลงเป็น ONNX เอง เครดิต ไลเซนส์ และบันทึกการแปลงอยู่ใน
> [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES.md) และใน `bundled/LICENSE-bandit-v2.txt`
>
> โมเดลไหนที่ไลเซนส์จะบังคับเงื่อนไขมาถึงตัวแอป จะไม่ใส่มากับแอป ต้องโหลดเองจากต้นทาง หรือตัดออก
> (FaceFix ถูกเอาออกใน v1.9.1 ด้วยเหตุนี้)

แอปไม่โหลดโมเดลให้ กดลิงก์ไปหน้าจริงของแต่ละโมเดล อ่านไลเซนส์บนหน้านั้น แล้วกดดาวน์โหลดไฟล์
วางไฟล์ไว้ในโฟลเดอร์ Models ได้เลย (ค่าเริ่มต้น `<โฟลเดอร์ INGODVDO…>\models`) **ไม่ต้องสร้างโฟลเดอร์ย่อย**
เปิดแอป → หน้า **โมเดล** (แถบซ้าย) กด **สแกนใหม่** แอปตรวจขนาดไฟล์แล้วย้ายเข้าที่ให้เอง ลิงก์ชุดเดียวกันนี้อยู่ในหน้าโมเดลของแอปด้วย

**1. สร้างวิดีโอ: ขั้นต่ำที่ต้องมี 4 ไฟล์ (~51 GB)**

| ไฟล์ | ขนาด | ใช้ทำอะไร |
| --- | ---: | --- |
| [10Eros_Max_8stepTurbo_v1.0_ref2va_orthfix_int8.safetensors](https://huggingface.co/TenStrip/10Eros-Max/blob/e2411fbe43e7a4629e271aba9aad68fe3a5c0137/10Eros_Max_8stepTurbo_v1.0_ref2va_orthfix_int8.safetensors) | 20.2 GB | โมเดลวิดีโอหลัก ใช้ได้ทั้งจากพรอมต์ ภาพแรก/ภาพสุดท้าย และภาพอ้างอิงตัวละคร |
| [qwen3vl_32b_minimax_h3_int8_convrot.safetensors](https://huggingface.co/Comfy-Org/MiniMax-H3/blob/4b53a35191437de05370da548e59aeabe2a5a09a/text_encoders/qwen3vl_32b_minimax_h3_int8_convrot.safetensors) | 27.1 GB | ตัวอ่านพรอมต์ (ใช้ได้ทุกการ์ด) |
| [minimax_h3_video_vae_int8_convrot.safetensors](https://huggingface.co/Comfy-Org/MiniMax-H3/blob/4b53a35191437de05370da548e59aeabe2a5a09a/vae/minimax_h3_video_vae_int8_convrot.safetensors) | 2.8 GB | VAE ภาพ |
| [minimax_h3_audio_vae_fp32.safetensors](https://huggingface.co/Comfy-Org/MiniMax-H3/blob/4b53a35191437de05370da548e59aeabe2a5a09a/vae/minimax_h3_audio_vae_fp32.safetensors) | 0.6 GB | VAE เสียง |

**2. เสียงและซับ: มาตรฐานอย่างละ 1**

| โมเดล | ขนาด | ใช้ทำอะไร |
| --- | ---: | --- |
| [VoxCPM2 · voxcpm2-q8_0.gguf](https://huggingface.co/audio-cpp/audio.cpp-gguf/blob/d10b30545a7488e023baf7e34833c26a431734d7/VoxCPM2-GGUF/voxcpm2-q8_0.gguf) | 3.0 GB | ตัวสร้างเสียงมาตรฐาน ไทยและหลายภาษา CPU หรือ GPU (ตัวรัน audio.cpp แอปโหลดให้: กด **ถัดไป** ในหน้าโมเดล) |
| [OpenThai2.1 ASR Edge](https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205/tree/3791e157165e9f72d1c7010858de5228203be860) | 0.14 GB · 7 ไฟล์ | ซับไทย: `LICENSE`, `NOTICE` และในโฟลเดอร์ `onnx`: `encoder.onnx`, `decoder_joint.onnx`, `frontend.npz`, `meta.json`, `tokenizer.model` |
| [Whisper large-v3 int8](https://huggingface.co/onnx-community/whisper-large-v3-ONNX/tree/3b6257ad5e67aa523c7c07f4fea04d445eecc4a6) | 1.8 GB · 5 ไฟล์ | ซับภาษาอื่น: `config.json`, `added_tokens.json`, `vocab.json` และในโฟลเดอร์ `onnx`: `encoder_model_int8.onnx`, `decoder_model_merged_int8.onnx` |

**3. ตัวเสริม (ไม่บังคับ)** อยู่ในหน้าโมเดลของแอป ป้าย "เสริม" พร้อมลิงก์หน้าโหลด

| กลุ่ม | ไฟล์ | ใช้เมื่อ |
| --- | --- | --- |
| H3 มาตรฐาน | FL2VA / Ref2VA INT8 (21 GB ต่อไฟล์) | อยากใช้ H3 ต้นฉบับแทน 10Eros หรือใช้ตัวเร่ง pi-H3 |
| รุ่นเล็ก | INT4 (11.8 GB) ทุกการ์ด, NVFP4 (12.8 GB) และตัวอ่านพรอมต์ NVFP4 (15.7 GB) เฉพาะ RTX 50 | การ์ด VRAM น้อยหรืออยากเร็วขึ้น |
| ภาพนิ่ง | H3 Image INT8 + Image VAE, LoRA Seedream style | วาดภาพตัวละคร สถานที่ คีย์เฟรมในเครื่อง |
| เร่งและแต่ง | pi-H3 (4 สเต็ป), Pika Flex LoRA ×2 | ร่างงานเร็ว หรือให้การเคลื่อนไหวลื่นขึ้น |
| อัปสเกล | RelayVSR ×2 / ×4 + VAE | ขยายความละเอียดตอนส่งออก |
| สลับคน | Viggle Remake | งาน Remake / Swap |
| อื่น ๆ | TAEH3 (พรีวิวสดคม 22 MB), MoveNet (ท่าทาง), Drama-3 Thai Any GPU / Max (เสียงไทยของ SanookAi), Qwen4 Basalt (สมอง GODO ในเครื่อง 34 GB) | ตามงาน |

ต้องมี FFmpeg/FFprobe เอง (ไม่ได้แนบมา)

### ⚖ ไลเซนส์ — อ่านก่อนใช้

INGODVDO ใช้ **[Business Source License 1.1 (BUSL-1.1)](LICENSE)** พร้อม **Additional Use Grant** ของ INGODSTUDIO ([สรุปภาษาไทย](docs/LICENSE.th.md))

#### ✅ ใช้ส่วนตัว และคนทำงานรายย่อย — ฟรี

ใช้ผลิตสื่อได้ฟรี **ตราบที่ "Total Finances" ของคุณ (รวมบริษัทในเครือ) ไม่เกิน USD 100,000 ต่อปี**

- สร้างภาพ วิดีโอ เสียง หนัง ซีรีส์ คลิป
- ทำคอนเทนต์ลงโซเชียล และหารายได้บน YouTube / TikTok / Facebook
- รับจ้างผลิตงานให้ลูกค้า ทำโฆษณา ขายหรือให้สิทธิ์ผลงาน
- ใช้ในองค์กรเพื่อผลิตสื่อ ใช้ CLI / AI agent / สคริปต์ของแอปกับงานตัวเอง
- คัดลอก แก้ไข fork และแจกจ่ายซ้ำตาม BSL 1.1 (ต้องแนบ LICENSE)

**"Total Finances"** = ค่าที่สูงกว่าระหว่าง (1) รายได้รวมก่อนหักค่าใช้จ่ายใน 12 เดือนล่าสุดหรือปีบัญชีล่าสุด กับ (2) เงินทุนจากภายนอกที่เคยระดมรวมทั้งหมด
นับรวมทุกบริษัทในเครือ บุคคลธรรมดานับรายได้จากธุรกิจทุกอย่าง ผลงานที่สร้างเป็นของคุณ INGODSTUDIO ไม่อ้างสิทธิ์ในผลงาน

#### 💼 บริษัทและธุรกิจ

| กรณี | ต้องทำอะไร |
| --- | --- |
| Total Finances **เกิน USD 100,000** | ใช้ต่อได้อีก **60 วัน** จากนั้นต้องมี **Commercial License** จาก INGODSTUDIO |
| นำแอปไปให้บริการหรือขายเป็นซอฟต์แวร์ **ไม่ว่ารายได้เท่าไร**: ขายต่อ, white-label, เปลี่ยนแบรนด์, SaaS / PaaS, API โฮสต์, บริการ inference, ฝังในผลิตภัณฑ์หรือ backend ที่ขาย, ให้คนอื่นเข้าถึงความสามารถหลักของแอปผ่านบริการของคุณ | **Commercial License ตั้งแต่วันแรก** (รวมการเรียกผ่าน CLI / API / subprocess / proxy / UI wrapper / AI agent ด้วย) |

Commercial License ตกลงเป็นลายลักษณ์อักษรกับ INGODSTUDIO (แบ่งรายได้ ค่าลิขสิทธิ์ enterprise ค่าธรรมเนียมคงที่ หรือพาร์ตเนอร์): [ingodstudio.com](https://ingodstudio.com)

#### 📅 เปลี่ยนเป็นโอเพนซอร์ส

แต่ละรุ่นเปลี่ยนเป็น **GPL-2.0-or-later** อัตโนมัติเมื่อครบ 4 ปีนับจากวันเผยแพร่ครั้งแรก (รุ่น 1.0.0: 14 ธ.ค. 2030)

#### ⚠ ส่วนประกอบและโมเดลของผู้อื่น

ไลเซนส์นี้ครอบคลุมเฉพาะงานของ INGODSTUDIO **Tela, Basalt, FFmpeg และโมเดลทุกตัวใช้เงื่อนไขของเจ้าของแต่ละราย** ต้องทำตามด้วย

- **Tela** (Sfumato AI): BSL 1.1 ของ Tela เอง เกณฑ์ USD 1M และข้อจำกัดการโฮสต์
- **MiniMax H3 / H3-Image**: Community License **ไม่อนุญาตให้ใช้ใน EU, UK, เกาหลีใต้ และสหรัฐฯ (รวมผลงานที่สร้าง)** และมีเกณฑ์รายได้ของตัวเอง
- **[Drama-3 Thai](https://huggingface.co/SanookAi/drama-3-thai) โดย [SanookAi](https://huggingface.co/SanookAi)** (Built with Fish Audio) สร้างจาก
  **[Fish Audio Drama 3](https://huggingface.co/fishaudio/drama-3)** ของ Fish Audio ทั้งสองใช้
  **[Fish Audio Community License 1.0](https://huggingface.co/SanookAi/drama-3-thai/blob/main/LICENSE)**
  ([ฉบับของ Drama 3 เต็ม](https://huggingface.co/fishaudio/drama-3/blob/main/LICENSE)):
  - ใช้ส่วนตัว วิจัย และไม่หวังกำไร ได้ฟรี
  - ใช้เชิงพาณิชย์ได้ฟรีเฉพาะเมื่อรายได้ต่อปี **ต่ำกว่า USD 500,000** เกินกว่านั้นต้องขอไลเซนส์จาก Fish Audio
  - **ห้าม** เปิดเป็นบริการ TTS / API ให้คนอื่นส่งข้อความหรือเสียงมาเอง ถ้าไม่มีไลเซนส์แยก
  - เลียนเสียงคนจริงได้เฉพาะเสียงตัวเองหรือที่เจ้าของเสียงยินยอมก่อน และห้ามเอาเสียงที่สร้างไปเทรนโมเดลเสียง
  - ต้องแสดง "Built with Fish Audio" และข้อความ "These Fish Audio Materials are licensed under the Fish Audio Community License, Version 1.0. Copyright © 39 AI, INC. All Rights Reserved."
- รายละเอียดและเครดิตทั้งหมด: **[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)** · [ที่มาของส่วนประกอบ](docs/PROVENANCE.md)

> สรุปนี้ช่วยให้อ่านง่าย ข้อความใน [LICENSE](LICENSE) เป็นตัวที่มีผล

### ตัวอย่างงาน

คลิปตัวอย่าง 60 วินาที ทำด้วย INGODVDO โดยทีม Ingodstudio (กดเล่นได้บนหน้านี้)

https://github.com/user-attachments/assets/562d7781-8634-4d60-b513-8216da2b058c

### ภาพหน้าจอ

| คลังโปรเจ้ค + GODO | คิวงาน |
| --- | --- |
| ![Projects](docs/images/projects.png) | ![Queue](docs/images/queue.png) |
| **สตูดิโองานอิสระ** | **โมเดล** |
| ![Studio](docs/images/studio.png) | ![Models](docs/images/models.png) |
| **คลังเสียง** | |
| ![Sound](docs/images/sound.png) | |

### ทำอะไรได้บ้าง

- **โปรเจ้ค ตอน ซีน คลิป** พร้อมรูปเรฟตัวละคร พร็อพ สถานที่ และคลิปต่อจากเฟรมท้ายจริงของคลิปก่อน
- **สตูดิโองานอิสระ**: ข้อความ → วิดีโอ, เฟรมเปิด–ปิด, เรฟภาพ/คลิป/เสียง, แบ่งช็อต, ภาพนิ่ง, Long Take สูงสุด 5 นาที และพรีวิวสดระหว่างเรนเดอร์ (จอเล็ก กดขยายได้)
- **คิวงาน** กำลังทำ → ต้องให้คุณดู → รอคิว → เสร็จแล้ว พร้อมความคืบหน้าแต่ละตอน
- **Smart Audit** ให้ AI ตรวจทุกเทค ล่า seed เก็บเทคที่ดีที่สุด
- **เสียง**: เสียงตัวละคร พากย์ไทยด้วย Drama-3 / VoxCPM2 ลิปซิงก์ ถอดเสียงเป็นซับ แยกเสียงพูด/เพลง/เอฟเฟกต์
- **ไทม์ไลน์หลายแทร็ก** ตัด สปีด เลเยอร์ ซับ ส่งออก MP4
- **งบหน่วยความจำ** เทียบคลิปกับ VRAM/RAM ของเครื่อง และ Model Standby AUTO / ON / OFF
- **GODO** สั่งงานเป็นภาษาไทยหรืออังกฤษ ทำได้ตั้งแต่สร้างโปรเจ้คจนส่งออก และขออนุญาตก่อนใช้ GPU
- **CLI / Headless** ให้สคริปต์หรือ AI agent สั่งผ่าน JSON ใช้คิวเดียวกับหน้าจอ
- **สายผลิตซีรีส์ (CLI)** จากเป้าหมาย ไอเดีย หรือนิยาย/บท เป็นไบเบิลเรื่อง บท ตรวจเรื่อง พรอมต์คลิป และนำเข้าเป็นตอน ตามจำนวนตอนและช่วงความยาวที่สั่ง พร้อมความจำข้ามตอน เลือกสกิลภาษาภาพได้ และมี[แม่แบบซีรีส์ 217 แบบ](docs/SERIES-TEMPLATES.md)ให้ตั้งต้น

รายละเอียดเต็ม: [GODO](docs/GODO.md) · [CLI](docs/CLI.md) · [เสียง](docs/VOICE.md)

### ทดสอบแล้ว

| เครื่อง | ผล |
| --- | --- |
| RTX 5090 (32 GB) + RAM 128 GB | ผ่าน |
| RTX 5070 Ti (16 GB) + RAM 64 GB | ผ่าน |
| จำกัด VRAM 8 GB + RAM 16 GB | ผ่าน |
| จำกัด VRAM 6 GB + RAM 16 GB (จำลองบน RTX 5090) | ผ่าน: 720p 5 วินาที, 480p 10 วินาที |

ยังต้องไล่ทดสอบกรณีอื่นเพิ่มเติม ตัวเลขละเอียด: [docs/HARDWARE.md](docs/HARDWARE.md)

### ติดตั้ง

1. รันตัวติดตั้ง ใช้โฟลเดอร์ที่ให้มาได้เลย (ไดรฟ์นั้นควรเป็น SSD ที่ว่างอย่างน้อย 70 GB ถ้าไม่พอค่อยเลือกไดรฟ์อื่น) ตัวติดตั้งดาวน์โหลด runtime ให้เอง
2. โหลดโมเดลจากลิงก์ในหัวข้อ **โมเดล** ด้านบน (ขั้นต่ำ 4 ไฟล์สำหรับวิดีโอ) วางในโฟลเดอร์ Models แล้วกด **สแกนใหม่** ในหน้าโมเดล ถ้าใช้เสียงด้วย กด **ถัดไป** ให้แอปโหลด runtime ของ VoxCPM2
3. ติดตั้ง FFmpeg ด้วย `winget install --id Gyan.FFmpeg -e` แอปหาเจอเอง (ถ้า winget เออเรอร์ โหลด zip จาก [GitHub ของผู้ทำ](https://github.com/GyanD/codexffmpeg/releases) แตกไฟล์ แล้วเลือกไฟล์ใน **ตั้งค่า**)
4. แอปตรวจรุ่นใหม่จาก GitHub ทุกครั้งที่เปิด ไฟล์อัปเดตมีลายเซ็น

ถ้าขั้นดาวน์โหลด runtime ไม่เสร็จ (เช่นเน็ตหลุด) กด **ตั้งค่า → ติดตั้ง runtime ให้อัตโนมัติ**

#### ทุกอย่างอยู่ในโฟลเดอร์โปรแกรม

เมื่อ `ingodvdo.exe` อยู่ใน `<โฟลเดอร์ INGODVDO…>\app` แอปเก็บทุกอย่างไว้ข้างกัน ไม่ลงไดรฟ์ C

| โฟลเดอร์ | เก็บอะไร |
| --- | --- |
| `app\` | โปรแกรม Tela, Basalt, Bandit v2 |
| `runtime\` | Python สำหรับเสียงของรุ่นก่อน 1.5 ไม่ใช้แล้ว ลบได้ |
| `projects\` `studio\` `sound\` `input\` `output\` | โปรเจ้ค งานสตูดิโอ คลังเสียง ไฟล์นำเข้าและส่งมอบ |
| `data\` `temp\` | ฐานข้อมูล แชต สกิล ไฟล์ชั่วคราว |
| `models\` | โฟลเดอร์ Models เริ่มต้น ย้ายได้ในตั้งค่า |

#### ถอนการติดตั้ง

ตัวถอนการติดตั้งถอนโปรแกรมและ runtime เสมอ แล้วถามด้วยกล่องติ๊กสองช่อง

| ติ๊ก | ลบเพิ่ม |
| --- | --- |
| — | ไม่มี: โมเดลและมีเดียอยู่ครบ |
| โมเดล | โมเดลที่แอปติดตั้งเอง |
| มีเดีย | `projects\` `studio\` `sound\` `input\` `output\` `temp\` `data\` |

ทุกอย่างไปถังรีไซเคิลของ Windows และแอปลบเฉพาะไฟล์ที่ตัวเองติดตั้งหรือสร้าง ไฟล์ของโปรแกรมอื่นในโฟลเดอร์ Models เดียวกันไม่ถูกแตะ

### สร้างจากซอร์ส

ต้องมี Rust, Trunk, Tauri CLI, MSVC build tools, WebView2

```powershell
python -B tools/prepare_basalt.py
rustup target add wasm32-unknown-unknown
Push-Location ui; trunk build --release; Pop-Location
cargo test --workspace --locked
cargo tauri build -- --locked
```

ขั้นตอนออกรุ่น: [docs/RELEASE.md](docs/RELEASE.md)

### ขอบคุณ

ขอบคุณผู้สร้าง Tela (Sfumato AI), Basalt (Jesús Gulfo), MiniMax H3, Bandit v2 (Karn N. Watcharasupat, Chih-Wei Wu, Iroro Orife),
audio.cpp (ShugoAI), Drama-3 Thai (SanookAi), Drama 3 (Fish Audio), OpenThai2.1 ASR Edge (iApp Technology), Whisper (OpenAI), VoxCPM (OpenBMB), ONNX Runtime, ฟอนต์ Anuphan และ Mali
และทุกโครงการโอเพนซอร์สที่ INGODVDO ใช้ รายชื่อ เวอร์ชัน และไลเซนส์ครบใน [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)

---

<a id="english"></a>

## English

[↑ ภาษาไทย](#thai)

**A Windows app to plan, render, check and edit AI video on your own PC**, made by **[INGODSTUDIO · ingodstudio.com](https://ingodstudio.com)**.
It renders images and video with the official **Tela 0.5.26** builds (MiniMax H3), and **GODO**, its built-in agent, can run the whole app for you from one request.

### ⬇ Download

#### [**INGODVDO_x64-setup.exe · latest**](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/latest/download/INGODVDO_x64-setup.exe) · Windows 10/11 64-bit · ~33 MB

#### [**📘 User guide & Q&A (PDF)**](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/raw/main/docs/INGODVDO-Manual-QA.en.pdf) · clickable contents

| | |
| --- | --- |
| Installer | about 33 MB with the Visual C++ Redistributable: no generation models, no media. The link always gives the latest version; exact sizes are on the release page |
| During setup | downloads about **0.8 GB** of runtimes by itself (Tela, GODO's engine, the Bandit v2 sound splitter; no speech Python). No models: see Models below |
| Disk after setup | about 1.3 GB before models |
| SHA-256 | [SHA256SUMS.txt](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/latest/download/SHA256SUMS.txt) (latest) · all releases: [Releases](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases) |

### 🤖 For AI agents

People: open [OpenCode](https://opencode.ai), or another agent that can run commands on this PC, and paste
*"Install INGODVDO from https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO, follow 'For AI agents' in the README, then help me make my first clip."*
With the app already installed: **Settings → Copy message**. Free OpenCode models we saw finish the work: **Muse Ember 1.1 Free** (fast)
and **DeepSeek V4.1 Flash Free** (thinks longer). Then ask in plain words: a two-episode drama from an idea, a story like a clip on
your disk (give its path), a template from the app's **Story templates** page, or "clip 3 has a bad hand, make it again".
The PC freezes while it renders? Say "fit the app to this PC": the agent runs `tune`, which lowers VRAM and RAM use one step at a time. A new chat
knows INGODVDO too: the app puts one small skill in `.agents\skills\ingodvdo` (and in `.claude\skills` when `.claude` exists) in your user
folder; uninstalling removes it.

Agents: write to the person in their own language (ถ้าเขาพิมพ์ไทย ตอบไทย). Tell the person what you will install (about 33 MB, then about 0.8 GB of runtimes) and that the app's license is
[BUSL-1.1](LICENSE), wait for their yes, then run these three commands in PowerShell. Setup is silent and takes a few minutes;
Windows may ask the person once to allow the Microsoft Visual C++ Redistributable. Install into the default folder below; do not offer other folders.
Only when C: has less than 70 GB free, use another SSD: add `/D=E:\INGODVDO` after `/S` (last, no quotes) and read the guide from there.

```powershell
curl.exe -L --fail -o "$env:TEMP\INGODVDO_x64-setup.exe" https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/latest/download/INGODVDO_x64-setup.exe
Start-Process -Wait "$env:TEMP\INGODVDO_x64-setup.exe" -ArgumentList '/S'
Get-Content "$env:LOCALAPPDATA\INGODVDO\AGENTS.md" -Encoding UTF8
```

The last one prints the guide the app wrote for you: follow it from "Always start with `setup`". You need nothing else from this README.

### 🧠 Models: download them yourself, drop them in one folder

> **INGODVDO does not distribute models and does not download them for you**, except models whose license allows
> redistribution with credit to the source. Neither the installer nor the app contains any model for video, images, voice,
> subtitles or the AI brain. You download each from its owner's page and accept its license with the owner directly; the app
> only links to the page, checks the file and puts it in place.
>
> One model file comes with the program: the Bandit v2 sound splitter (`bandit-v2-multi.onnx`, 143 MB, CC BY-SA 4.0, by
> Karn N. Watcharasupat, Chih-Wei Wu and Iroro Orife). Its license allows redistribution with credit, and its terms cover
> that file only, not the app. INGODSTUDIO converted it to ONNX; credits, license and conversion note are in
> [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES.md) and `bundled/LICENSE-bandit-v2.txt`.
>
> A model whose license would reach into the app is never shipped with it: it is downloaded from its source or left out
> (FaceFix was removed in v1.9.1 for this reason).

The app downloads no models. Follow each link to the model's own page, read its license there, and download the file.
Drop the files into the Models folder as they are (default `<INGODVDO… folder>\models`); **no sub-folders needed**.
Open the app → the **Models** page (left bar) and press **Rescan**: the app checks each file's size and puts it in place. The same links are on the app's Models page.

**1. Video: the minimum, 4 files (~51 GB)**

| File | Size | What for |
| --- | ---: | --- |
| [10Eros_Max_8stepTurbo_v1.0_ref2va_orthfix_int8.safetensors](https://huggingface.co/TenStrip/10Eros-Max/blob/e2411fbe43e7a4629e271aba9aad68fe3a5c0137/10Eros_Max_8stepTurbo_v1.0_ref2va_orthfix_int8.safetensors) | 20.2 GB | the main video model: from a prompt, first/last frames or character references |
| [qwen3vl_32b_minimax_h3_int8_convrot.safetensors](https://huggingface.co/Comfy-Org/MiniMax-H3/blob/4b53a35191437de05370da548e59aeabe2a5a09a/text_encoders/qwen3vl_32b_minimax_h3_int8_convrot.safetensors) | 27.1 GB | prompt encoder (any GPU) |
| [minimax_h3_video_vae_int8_convrot.safetensors](https://huggingface.co/Comfy-Org/MiniMax-H3/blob/4b53a35191437de05370da548e59aeabe2a5a09a/vae/minimax_h3_video_vae_int8_convrot.safetensors) | 2.8 GB | video VAE |
| [minimax_h3_audio_vae_fp32.safetensors](https://huggingface.co/Comfy-Org/MiniMax-H3/blob/4b53a35191437de05370da548e59aeabe2a5a09a/vae/minimax_h3_audio_vae_fp32.safetensors) | 0.6 GB | audio VAE |

**2. Voice and subtitles: one standard model each**

| Model | Size | What for |
| --- | ---: | --- |
| [VoxCPM2 · voxcpm2-q8_0.gguf](https://huggingface.co/audio-cpp/audio.cpp-gguf/blob/d10b30545a7488e023baf7e34833c26a431734d7/VoxCPM2-GGUF/voxcpm2-q8_0.gguf) | 3.0 GB | the standard voice model, Thai and many languages, CPU or GPU (the app fetches its audio.cpp runtime: press **Next** on the Models page) |
| [OpenThai2.1 ASR Edge](https://huggingface.co/iapp/OpenThai2.1-ASR-Edge-20261205/tree/3791e157165e9f72d1c7010858de5228203be860) | 0.14 GB · 7 files | Thai subtitles: `LICENSE`, `NOTICE` and, in the `onnx` folder, `encoder.onnx`, `decoder_joint.onnx`, `frontend.npz`, `meta.json`, `tokenizer.model` |
| [Whisper large-v3 int8](https://huggingface.co/onnx-community/whisper-large-v3-ONNX/tree/3b6257ad5e67aa523c7c07f4fea04d445eecc4a6) | 1.8 GB · 5 files | subtitles in other languages: `config.json`, `added_tokens.json`, `vocab.json` and, in the `onnx` folder, `encoder_model_int8.onnx`, `decoder_model_merged_int8.onnx` |

**3. Extras (optional)**, marked "Extra" on the app's Models page with their download links

| Group | Files | Use when |
| --- | --- | --- |
| Standard H3 | FL2VA / Ref2VA INT8 (21 GB each) | you want the original H3 instead of 10Eros, or the pi-H3 speed adapter |
| Smaller builds | INT4 (11.8 GB) any GPU; NVFP4 (12.8 GB) and the NVFP4 prompt encoder (15.7 GB) RTX 50 only | little VRAM, or more speed |
| Stills | H3 Image INT8 + Image VAE, Seedream style LoRA | character, place and keyframe pictures on this PC |
| Speed and motion | pi-H3 (4 steps), Pika Flex LoRA ×2 | fast drafts, smoother motion |
| Upscale | RelayVSR ×2 / ×4 + VAE | higher resolution at export |
| Person swap | Viggle Remake | Remake / Swap work |
| Others | TAEH3 (sharp live preview, 22 MB), MoveNet (pose), Drama-3 Thai Any GPU / Max (SanookAi's Thai voice), Qwen4 Basalt (GODO's local brain, 34 GB) | as the work needs |

FFmpeg/FFprobe are not bundled; install your own.

### ⚖ License — read this first

INGODVDO is under the **[Business Source License 1.1 (BUSL-1.1)](LICENSE)** with INGODSTUDIO's **Additional Use Grant**.

#### ✅ Personal use and small creators — free

Free production use **while your Total Finances (with your affiliates) stay at or under USD 100,000 a year**:

- make images, video, audio, films, series and clips
- make social content and earn from YouTube / TikTok / Facebook
- produce for paying clients, make ads, sell or license your work
- use it inside an organization, and drive it with its CLI, agents and scripts for your own work
- copy, modify, fork and redistribute under BSL 1.1 (keep the LICENSE; do not present a fork as an official INGODSTUDIO release)

**Total Finances** = the higher of (1) gross revenue for the last 12 months or last fiscal year and (2) all outside funding ever raised,
counted across you and your affiliates. What you make is yours; INGODSTUDIO claims no ownership of it.

#### 💼 Companies and businesses

| Case | What you need |
| --- | --- |
| Total Finances **over USD 100,000** | **60 days** of grace, then a **Commercial License** from INGODSTUDIO |
| Running it as a software product or service **at any revenue**: resale, white-label, rebranding, SaaS / PaaS, hosted API, managed inference, embedding in a product or backend you sell, giving others access to its core features through your service | **Commercial License from day one** (also when called through CLI, API, subprocess, proxy, UI wrapper or AI agent) |

A Commercial License is agreed in writing with INGODSTUDIO (revenue share, royalty, enterprise, fixed fee or partnership): [ingodstudio.com](https://ingodstudio.com)

#### 📅 Change to open source

Each version becomes **GPL-2.0-or-later** four years after its first release (1.0.0: 2030-12-14).

#### ⚠ Other people's components and models

This license covers INGODSTUDIO's own work only. **Tela, Basalt, FFmpeg and every model keep their owners' terms**, which you must follow too:

- **Tela** (Sfumato AI): Tela's own BSL 1.1, USD 1M threshold and hosting limits
- **MiniMax H3 / H3-Image**: the Community License **excludes the EU, UK, Republic of Korea and US (outputs included)** and has its own revenue limits
- **[Drama-3 Thai](https://huggingface.co/SanookAi/drama-3-thai) by [SanookAi](https://huggingface.co/SanookAi)** (Built with Fish Audio), made from
  **[Fish Audio Drama 3](https://huggingface.co/fishaudio/drama-3)** by Fish Audio. Both are under the
  **[Fish Audio Community License 1.0](https://huggingface.co/SanookAi/drama-3-thai/blob/main/LICENSE)**
  ([the full Drama 3's copy](https://huggingface.co/fishaudio/drama-3/blob/main/LICENSE)):
  - personal, research and non-commercial use is free
  - commercial use is free only while annual revenue is **under USD 500,000**; above that you need a licence from Fish Audio
  - **no** hosted TTS service or API where others send their own text or voice, without a separate licence
  - imitate a real person's voice only your own or with the owner's prior consent, and do not train speech models on its output
  - show "Built with Fish Audio" and the notice "These Fish Audio Materials are licensed under the Fish Audio Community License, Version 1.0. Copyright © 39 AI, INC. All Rights Reserved."
- Full credits and licenses: **[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)** · [component provenance](docs/PROVENANCE.md)

> This summary is for reading ease; the [LICENSE](LICENSE) text governs.

### Sample clip

A 60-second sample made with INGODVDO by the Ingodstudio team (plays on this page): see the video in the Thai part above.

### Install and update

1. Download the [latest installer](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/latest/download/INGODVDO_x64-setup.exe)
   and run it. Keep the folder it suggests; pick another drive only when that one is not an SSD or has less than 70 GB free.
2. Download the models from the links under **Models** above (4 files is the minimum for video), drop them in the Models folder and
   press **Rescan** on the Models page. For voices, press **Next** there so the app fetches VoxCPM2's runtime.
3. The installer downloads about 0.8 GB of runtimes by itself, each file pinned by SHA-256: the official Tela 0.5.26 build
   (cu134 or cu128 to match the driver), Basalt for GODO and the Bandit v2 sound splitter (no Python). If a step did not
   finish, use **Settings → Install the runtimes for me**.
4. Install FFmpeg with `winget install --id Gyan.FFmpeg -e`; the app finds it. If winget fails, unpack a zip from [its maker's GitHub](https://github.com/GyanD/codexffmpeg/releases) and pick the files in **Settings**.
5. The app checks GitHub for a newer version on every start. Updates are signed and verified before they install.

#### Everything stays in the program folder

When `ingodvdo.exe` sits in `<INGODVDO… folder>\app`, the app keeps all its files beside it, not on drive C:

| Folder | Holds |
| --- | --- |
| `app\` | the program and the runtimes the installer downloads (Tela, Basalt, Bandit v2) |
| `projects\` | one folder per project (see below); can move to another drive in **Settings**, existing projects move with it |
| `studio\` | standalone studio work, one folder per day (`studio\2026-12-14\`) |
| `sound\` | the shared sound library: `voice`, `bgm`, `music`, `effects`, Voice Masters (`voice-masters`) and generated lines (`voice-lines`) |
| `output\` | deliveries, one folder per project (`output\<project>\`), and SRT subtitles |
| `input\` | files not yet in any project |
| `data\` | system files: the database, render work folders, GODO chats, skills and database copies in `data\backup` |
| `temp\` | temporary files, caches and WebView data |
| `models\` | the default Models folder, sorted by kind: `LLM`, `Diffusion`, `ASR`, `TTS`, `Audio`, `Other`. Move it in Settings, and point at an existing Tela model folder instead of `Diffusion`. |
| `runtime\` | the speech Python of versions before 1.5: no longer used, safe to delete |

Inside a project, folders are named after the project, its episodes and clips:

```
projects\<project>\
  input\                      files to import; this project's file pickers open here
  refs\characters|locations|props|keyframes|clips|other\
  covers\                     project.png and episode covers ep01.png
  sound\                      the project's dubbing and other sound
  ep01 <title>\clips\01.02 <clip>\take01.mp4   take01-preview.png   take01-last.png
  ep01 <title>\export\ep01.mp4   ep01_v2.mp4
  studio\                     studio work tied to this project
```

📁 buttons on the project, episode, clip, studio and settings pages open these folders. The project page shows its disk
use and **Clean unused takes** (takes that are not chosen, not marked good and not continued by another take);
**Settings** has **Clean temporary files**. Both move files to the Windows Recycle Bin. Deleting a project keeps its
deliveries in `output\`.

If the program folder is read-only (for example under Program Files), the app uses `%LOCALAPPDATA%\com.ingodstudio.ingodvdo` instead.
Scripts and tests can choose their own location with `INGODVDO_DATA`. **Settings** shows the paths in use.

#### Uninstall

The uninstaller (Windows → Apps → INGODVDO → Uninstall) always removes the program and its runtimes (Tela, Basalt, Bandit v2, and the speech Python of older versions),
then asks with two tick boxes:

| Ticked | Also removes |
| --- | --- |
| nothing | nothing more: models and media stay |
| Models | every model the app installed |
| Media | `projects\` `studio\` `sound\` `input\` `output\` `temp\` `data\` |

Everything goes to the Windows Recycle Bin. The app removes only files it installed or made: other programs' files in a shared Models folder stay,
and a projects folder moved elsewhere loses only the folders of projects the app knows. An update never asks and removes nothing but the program.

### GODO, the in-app agent

<img src="docs/images/godo.png" alt="GODO" width="140" align="right">

Press the round GODO button in the bottom-right corner and say what you want, in English or Thai, for example
“Make a vertical short about an orange cat lost at a floating market: 1 episode, 2 scenes, then render it.”

- GODO uses the same operations as the app's CLI: it creates projects, episodes, scenes and clips, writes prompts, renders, waits for results, reviews takes and exports.
- Every step appears as a ✓/✗ line you can open. GPU work, exports and cancelling a job **wait for your approval** unless you turn on Autopilot.
- The default brain is **Qwen4** on your PC (`qwen4-35b-a3b@basalt`, through a local service on `127.0.0.1:1234` or the bundled Basalt runtime). Change it in **Settings → AI brain**.
- Chats are saved in `data\godo`; start a new chat, reopen an earlier one or delete it from the panel.
- More in the [GODO guide](docs/GODO.md).

#### Skills

GODO reads skills before it writes prompts. **Settings → GODO's skills** installs a `.skill` / `.zip` file or a folder with a `SKILL.md`, and uninstalls skills to the Recycle Bin.
Three skills are installed by default:

- **director-skill-ingodvdoversion** (the director, version 0.1): from an idea or a script it reads the story and the reference pictures, sharpens the hook and the pacing, lays out scenes and clips with every spoken line written, lists missing pictures, writes clip prompts 3–5 at a time, gives an episode plan JSON the app imports, repairs failed takes, plans the cut on the Timeline and writes the publish pack.
- **ingodvdo-workflow:** how an agent works the app, from a new project to the export: the order of operations, which steps ask first, and the house rules.
- MiniMax's **h3-prompt-writing:** on first start the app downloads it from its [official repository](https://github.com/MiniMax-AI/MiniMax-H3/tree/main/skills/h3-prompt-writing) at a fixed commit and checks every file's SHA-256 first. The skill belongs to MiniMax, so it is not part of this repository or the installer.

The first two are INGODVDO's own and ship with the app (sources in `skills\`, `.skill` files in `resources\skills\` for use with other agents). An uninstalled default skill stays uninstalled; an installed one is updated with the app.

### Features

- **Projects and episodes:** theme, synopsis, aspect (16:9, 9:16, 1:1) and 480p/720p/1080p resolution; AI or offline episode drafts; JSON plan import.
- **Reference pictures:** a clip's character, prop and place pictures are tagged in its prompt (`<Picture N>` after each name) before it renders, so the look comes from the picture.
- **Clips:** grouped by scene, with previews, takes (one click shows any older take), reviews and the selected take.
- **Clips that join up:** each clip starts from the real last frame of the clip before it in the episode, across scenes too. Mark a clip **Hard cut** for a new place or a time jump.
- **Covers:** generate the project cover and each episode cover with GPT Image or Tela from the story, the main characters and your own instruction; Regen keeps the instruction, and every drawn cover stays as a version.
- **Versions:** pictures, takes, character voices, spoken lines, BGM and music keep numbered versions (v1, v2 …) under one name; the newest is in use, older ones open with one click. Voices and spoken lines can be renamed.
- **Standalone studio:** text to video, first/last frame, image/clip/audio references, shot splits and stills, with a live preview while rendering (a small picture you can enlarge or show full screen; on by default).
- **Text to H3prompt:** writes an H3 prompt from text in any language with the h3-prompt-writing skill installed in the app; dialogue and reference tags stay as written.
- **Tela tools:** FL2VA, Ref2VA, talking images, H3 Image, Long Take up to 5 minutes, RelayVSR ×2/×4, SelfLift, RefMod and INT4/NVFP4 conversion.
- **Model Standby:** AUTO / ON / OFF from the status strip on every page, with a running line of the models in memory and their VRAM/RAM; one click opens them all.
- **Models page:** what is loaded now (VRAM and RAM per model) and every model folder by kind, with buttons to open them.
- **Memory budget:** each clip is counted in tokens (picture size × length × references, plus sound) against your GPU's VRAM and RAM. The clip editor shows the meter; GODO warns and says what fits; left as is, the queue shortens the clip first (3–15 s), then lowers the resolution, and keeps the model.
- **Queue page:** read top to bottom: running now (steps and time) → needs you (plain reasons) → waiting (in order) → finished (with pictures), plus episode progress and GPUs.
- **Smart Audit:** a picture-reading AI (local Qwen4) scores every take part by part: file, picture, people, head count and positions, wardrobe, place, continuity from the previous shot, action and sound. For a clip with lines it also looks at frames taken while the voice plays, to check the mouth moves. Each part's weight is set in Settings.
- **Seed / take hunting:** on per episode; by default 3 renders over 2 takes. Seeds first; if none passes, the prompt is fixed from what Smart Audit found, and the best-scoring take waits for your call.
- **Lip-sync:** in a clip with lines, each speaker's Voice Master (a bound one, or one made from the character's notes) goes to H3 as a voice reference. H3 speaks the lines in that voice and makes the sound effects and the mouth movement together. For the exact cloned voice word for word, turn on "Lip-sync with the exact cloned voice" in Settings (lines are placed where the prompt puts them and only the spoken part is locked; H3 makes the sound effects outside it). The dub language is set when the project is created and can change.
- **Continuity notebook:** the AI writes tables of characters, scenes and clips (people, positions, wardrobe, lines, end state) into the project database; Smart Audit and lip-sync read it.
- **GPT Image:** sign in with your ChatGPT account in Settings and draw character, prop, place or keyframe references and four-view character sheets within your plan's allowance. References may have any background colour; a red ✕ removes one, a click enlarges it, and ☆ makes it the main reference.
- **Clip check and A/B:** dark, white or frozen frames · A/B two takes on the screen, either side chosen, sound from the side you pick.
- **Sound library:** shelves for character voices, BGM, music and effects fed by folders you keep (read only, never moved); play, search, pick several and add them to a project; make character voices and speak lines with VoxCPM2; Thai lines use Drama-3 Thai by SanookAi (Built with Fish Audio) once you install it from its official page and accept its terms (the app ships neither the model nor CUDA files); transcribe to SRT on the CPU with no Python: Thai with OpenThai2.1 ASR Edge (iApp Technology), timed on the sound or on your script, other languages with Whisper large-v3 ([Speech setup](docs/VOICE.md)).
- **Multi-track timeline:** trims, speed, layers, audio fades, subtitles and MP4 export.
- **Model library:** links to each model's own download page, sorts the files you drop in the Models folder into place (checked by size, small files by SHA-256) and shows their licenses.
- **White/blue and dark themes**, Thai and English.
- **Series in episodes** from an idea, a sample clip, a novel or script, or one of 217 story templates (the Story templates page: by category, searchable). Your own agent, such as OpenCode, writes the story, makes the character pictures, renders, looks at the result and fixes the bad clips; the app checks every step and remembers the story between episodes.
- **CLI / headless:** scripts and external agents send JSON and share the desktop queue.

### Scripts and external agents

```powershell
.\ingodvdo-cli.cmd setup                  # what this PC still needs, and the command for each step
.\ingodvdo-cli.cmd wait_job job=1         # simple fields as words
.\ingodvdo-cli.cmd temp\request.json      # anything with text: JSON in a UTF-8 file
'{"op":"board","episode":null}' | .\ingodvdo.exe --cli
'{"op":"godo","message":"What is in the render queue?"}' | .\ingodvdo.exe --cli
.\ingodvdo.exe --headless | ConvertFrom-Json
```

The program folder holds `ingodvdo-cli.cmd` and `AGENTS.md`, the guide an agent reads first. `--cli` also reads one UTF-8 JSON object on stdin; it writes JSON to stdout. See the [CLI guide](docs/CLI.en.md).

### Tested on

| Machine | Result |
| --- | --- |
| RTX 5090 (32 GB) + 128 GB RAM | passed |
| RTX 5070 Ti (16 GB) + 64 GB RAM | passed |
| limited to 8 GB VRAM + 16 GB RAM | passed |
| limited to 6 GB VRAM + 16 GB RAM (simulated on an RTX 5090) | passed: 5 s at 720p, 10 s at 480p |

More cases still need testing. Numbers: [docs/HARDWARE.md](docs/HARDWARE.md)

### Build from source

Install Rust, Trunk, the Tauri CLI, the MSVC build tools and WebView2 (timeline export needs an FFmpeg build with `-/filter_complex`).

```powershell
python -B tools/prepare_basalt.py
rustup target add wasm32-unknown-unknown
Push-Location ui; trunk build --release; Pop-Location
cargo test --workspace --locked
cargo tauri build -- --locked
```

The installer carries no runtimes: after copying the program it runs `ingodvdo.exe --setup-runtime`, which downloads them, each pinned by size and SHA-256 in `src-tauri/src/runtime_setup.rs`.
Releases: `.\tools\release.ps1` reads the commits since the last tag and picks the next version (`feat` → minor, `BREAKING CHANGE` or `!` → major, anything else → patch),
builds the signed installer, writes `latest.json` and `SHA256SUMS.txt` and publishes a GitHub Release marked **Latest**, so installed apps update themselves.
The signing key always stays outside the repository. See [docs/RELEASE.md](docs/RELEASE.md).

### Credits

Thanks to the authors of Tela (Sfumato AI), Basalt (Jesús Gulfo), MiniMax H3, Bandit v2 (Karn N. Watcharasupat, Chih-Wei Wu, Iroro Orife),
audio.cpp (ShugoAI), Drama-3 Thai (SanookAi), Drama 3 (Fish Audio), OpenThai2.1 ASR Edge (iApp Technology), Whisper (OpenAI), VoxCPM (OpenBMB), ONNX Runtime, the
Anuphan and Mali typefaces and every open-source project INGODVDO uses. Names, versions and licenses:
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

---

© 2026 INGODSTUDIO · [ingodstudio.com](https://ingodstudio.com)
