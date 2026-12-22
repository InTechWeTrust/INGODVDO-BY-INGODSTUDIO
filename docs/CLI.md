# INGODVDO CLI สำหรับเอเจนต์และสคริปต์

[English](CLI.en.md)

ไบนารี `ingodvdo.exe` ที่มากับตัวติดตั้งรับ `--cli` และ `--headless` ได้จากโปรแกรมอื่นโดยไม่ต้องเปิดหน้าจอ คำสั่งใช้ฐานข้อมูลและกติกาเดียวกับหน้าจอ: เรฟต้องอยู่ในเรื่องที่ใช้ คิวให้ GPU หนึ่งใบทำงานครั้งละหนึ่งงาน และการรวมตอนใช้เทควิดีโอที่เลือกและผ่านตรวจแล้ว

## การเรียก

- ในโฟลเดอร์โปรแกรมมี `ingodvdo-cli.cmd` ให้เรียกสั้นๆ และรอคำตอบเอง: `ingodvdo-cli.cmd setup`, `ingodvdo-cli.cmd wait_job job=1` (ฟิลด์ง่ายๆ เขียนเป็น `ชื่อ=ค่า`), `ingodvdo-cli.cmd temp\request.json` (คำสั่งที่มีข้อความ ให้เขียน JSON ลงไฟล์ UTF-8 ก่อน) อย่าใส่ JSON ในบรรทัดคำสั่ง เพราะ PowerShell ทำเครื่องหมายคำพูดหาย
- `AGENTS.md` ในโฟลเดอร์เดียวกันคือคู่มือที่แอปเขียนให้เอเจนต์ภายนอก (OpenCode, Codex, Claude) อัปเดตทุกครั้งที่ติดตั้งหรือเปิดแอป
- `--cli`: ส่ง JSON UTF-8 หนึ่งออบเจ็กต์ให้ stdin และปิด stdin อ่าน JSON หนึ่งค่าจาก stdout รายการผิดพลาดไป stderr และคืน exit code ที่ไม่ใช่ 0
- `--headless`: ทำงานที่พร้อมในคิวจนไม่มีงานพร้อมเหลือ แล้วคืน `jobs`, จำนวน `queued` และ `drain` ที่บอก `reason`, `attempted`, `succeeded`, `failed`, `cancelled` ค่า exit 0 หมายถึงสิ้นสุดการประมวลผลคิว ตรวจผลสำเร็จจากแต่ละงาน
- ข้อมูลอยู่ที่ `data` ในโฟลเดอร์โปรแกรม (เช่น `D:\Programs\INGODVDO-INGODSTUDIO\data` เมื่อแอปอยู่ใน `...\app`) เหมือนหน้าจอ ถ้าโฟลเดอร์โปรแกรมเขียนไม่ได้จะใช้ `%LOCALAPPDATA%\com.ingodstudio.ingodvdo` ตั้ง `INGODVDO_DATA` เป็นพาธเต็มเพื่อใช้ฐานข้อมูลอื่น
- `settings.input_folder` และ `settings.export_folder` เป็น Folder Input/Output; เว้นว่างเพื่อใช้ `input` และ `output` ในโฟลเดอร์หลักของโปรแกรม (โฟลเดอร์ที่มี `app` อยู่ข้างใน) หรือใต้ `INGODVDO_DATA` เมื่อกำหนดเอง `runtime_status.temp_folder` บอกที่อยู่ Temp จริง
- `settings.projects_folder` คือโฟลเดอร์ที่เก็บหนึ่งโฟลเดอร์ต่อโปรเจ้ค เว้นว่างเพื่อใช้ `projects` ในโฟลเดอร์หลัก เปลี่ยนค่าแล้วแอปย้ายโปรเจ้คเดิมไปที่ใหม่และแก้พาธในฐานข้อมูลให้ (ต้องไม่มีงานเรนเดอร์อยู่) เทค ปก รูปอ้างอิง และไฟล์ส่งออกของตอนเก็บในโฟลเดอร์ของโปรเจ้ค สำเนาส่งมอบอยู่ใน `output\<โปรเจ้ค>\`
- `--cli` จัดการข้อมูลชุดเดียวกับหน้าจอที่เปิดอยู่ได้ ส่วน `--headless` หรือ `{"op":"run"}` ต้องได้สิทธิ์ประมวลผลคิวนั้นเพียงตัวเดียว หากมี worker อยู่แล้วจะคืน `queue_busy` (exit 3) ให้ส่งคิวด้วย `--cli` แล้วอ่านสถานะและ `stage` ของงานด้วย `board`
- ใช้ subprocess พร้อม pipe สำหรับ stdin/stdout/stderr; ใน PowerShell ใช้ pipe เพื่อรอคำตอบของโปรแกรม Windows

```powershell
$app = 'C:\path\to\ingodvdo.exe'
$env:INGODVDO_DATA = 'D:\path\to\project-data'
$OutputEncoding = [System.Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = $OutputEncoding
$series = '{"op":"create_series","title":"ทะเลสาบยามเช้า"}' | & $app --cli | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'create_series failed' }
$episode = @{
  op = 'import_episode'
  series = $series
  plan = @{
    title = 'ตอนหนึ่ง'
    scenes = @(@{
      title = 'ริมฝั่ง'
      shots = @(@{ title = 'แสงเช้า'; prompt = 'Sunlight reaches a quiet lake'; seconds = 3; hard_cut = $false })
    })
  }
} | ConvertTo-Json -Depth 8 -Compress | & $app --cli | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'import_episode failed' }
$queued = @{op='enqueue_episode'; episode=$episode} | ConvertTo-Json -Compress | & $app --cli | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'enqueue_episode failed' }
@{op='board'; episode=$episode} | ConvertTo-Json -Compress | & $app --cli | ConvertFrom-Json
```

## คำสั่ง

| `op` | ฟิลด์หลัก | ผล |
|---|---|---|
| `setup` | — | เครื่องนี้ยังขาดอะไรก่อนเรนเดอร์ครั้งแรก: `ready`, `next`, `steps` (แต่ละข้อที่ยังไม่เสร็จมี `run` คือคำสั่งที่แก้ได้เลย), `can_make` (คลิปยาวสุดที่ไหว) ไฟล์โมเดลที่โหลดมาแล้วถูกจัดเข้าที่ให้ |
| `tune` | `to`: `lighter` (ค่าเริ่มต้น) หรือ `auto` | คอมค้างตอนเรนเดอร์: คำนวณงบ VRAM/RAM ที่เบาลงหนึ่งขั้นให้เครื่องนี้ บันทึกให้เลย แล้วตอบค่าเดิม ค่าใหม่ และคลิปยาวสุดที่ไหว `auto` คือกลับไปอัตโนมัติ |
| `workspace` | — | `data_root` และ `database_exists` โดยไม่สร้างฐานข้อมูล |
| `board` | `episode` (ละได้) | เรื่อง ตอน ซีนของตอนที่เลือก งาน และรายงาน |
| `runtime_status`, `doctor`, `get_settings`, `save_settings` | `save_settings` รับออบเจ็กต์ `settings` เต็ม | อุปกรณ์และข้อมูลโมเดล, การตั้งค่า (`doctor` เปิด Tela บน GPU ราว 1 นาที) |
| `create_series` | `title`; ละได้: `description`, `theme`, `aspect` (`wide`, `vertical`, `square`), `resolution` (`p480`, `p720`, `p1080`), `dub_language` (เช่น `th`) | ID เรื่อง ค่าเดียวกับฟอร์มสร้างโปรเจกต์ในแอป |
| `add_episode`, `add_scene`, `add_shot` | ID ระดับบนตามชื่อ (`episode`, `scene`), `title`; `add_shot` รับ `spec` และ `hard_cut` | ID ที่สร้าง คลิปใหม่เริ่มจากเฟรมท้ายของคลิปก่อนหน้าในตอน (ข้ามซีนด้วย) เว้นแต่ `hard_cut` เป็น `true` คลิปแรกของตอนเริ่มภาพใหม่เสมอ |
| `set_hard_cut` | `shot`, `hard_cut` | `true` คลิปเริ่มภาพใหม่ `false` คลิปต่อจากเฟรมท้ายของคลิปก่อนหน้า การเรนเดอร์ครั้งต่อไปใช้ค่าใหม่ |
| `budget` | `shot` หรือ `spec` คู่กับ `series` | งบหน่วยความจำของคลิปเป็นโทเคน (ขนาดภาพ × ความยาว × เรฟ และเสียง) เทียบกับ VRAM ของการ์ดและ RAM ของเครื่อง พร้อม `fits` และ `advice` (ความยาวและขนาดที่ใส่ได้) ถ้าปล่อยไว้ คิวจะลดความยาวก่อน (3–15 วิ) แล้วลดความละเอียด โดยคงโมเดลเดิม |
| `series_aspect`, `move_episode`, `move_scene`, `scene_visibility` | ID, `aspect` (`wide`, `vertical`, `square`), `toward_start`, หรือ `hidden` กับ `skipped` ตามคำสั่ง | อัปเดตข้อมูล (`scope` เดิมยังเปิดได้) |
| `import_episode`, `save_shot` | `series` และออบเจ็กต์ `plan`; หรือ `shot`, `spec` และ `revision` (ค่า `spec_revision` ของช็อตจาก `board`) | สร้างตอนหรือแก้ค่าช็อต ถ้ามีคนแก้ช็อตก่อน คำสั่งจะไม่ทับ ให้อ่าน `board` ใหม่ |
| `assets`, `import_asset` | `series`; นำเข้าเพิ่ม `title`, `kind` (`character`, `location`, `prop`, `keyframe`, `media`), `file` รูปตัวละครและพร็อพใช้พื้นหลังสีอะไรก็ได้ | คลังและพาธไฟล์ของเรื่อง |
| `enqueue`, `enqueue_episode`, `enqueue_batch`, `enqueue_derived` | `shot`; `episode`; `episode`/`shots`/`upscale`; หรือ `take`/`mode` (`relay_vsr`) | ID งานหรือจำนวนงานที่เพิ่ม `enqueue_episode` ตอบ `queued` (จำนวนงาน) กับ `do` (ทำอะไรต่อ) และบอก id ของทุกตอนถ้าใส่ผิดตอน มันเรนเดอร์ทุกคลิปที่ยังไม่มีเทคใช้ได้: ยังไม่เลือกเทค เทคเก่ากว่าสเปก หรือเทคถูกตรวจว่าต้องแก้ เทคที่รอตรวจจะไม่ถูกเรนเดอร์ซ้ำ |
| `studio_submit` | `spec`, `title` (ละได้), `episode` (ละได้เพื่อเก็บในงานอิสระ) | ID งานที่สร้างจากสเปกโดยตรง จากคิวเดียวกับปุ่มเรนเดอร์ |
| `studio_recent`, `render_log` | `episode` (ละได้) หรือ `job` | งานและเทคล่าสุดของสตูดิโอ หรือคำสั่ง Tela กับบันทึกของ attempt |
| `delete_item` | `kind` (`take`, `clip`, `episode`, `film`, `asset`) และ `id` | ลบเหมือนปุ่มลบในแอป ลบเทคแล้วงานสตูดิโอของเทคนั้นหายไปด้วย ไฟล์ถูกพักไว้ให้กู้คืนได้ (`recovery_path`) |
| `wait_job` | `job`, `max_seconds` (ละได้ สูงสุด 900) | รอจนเรนเดอร์เสร็จ แล้วบอกสถานะและเทค ถ้า `finished` ยังเป็น false ให้เรียกซ้ำ |
| `skills_list`, `skill_read` | ไม่มี / `name` และ `file` (ละได้) | สกิลที่ติดตั้งไว้และเนื้อหา |
| `studio_import_take` | `file` (MP4/PNG จาก INGODVDO), `episode` และ `title` (ละได้) | เพิ่มเทคเดิมเข้าประวัติและกระดานซีน พร้อม ID งานที่ติดป้ายว่านำเข้า |
| `studio_prompt` | `idea`, `seconds` (ละได้), `still` (ละได้) | `{"prompt","skill"}` Text to H3prompt ด้วยสมองที่ตั้งไว้ (`prompt_model`) `skill` บอกสกิลที่ใช้จริง (`h3-prompt-writing` เมื่อติดตั้งแล้วและเป็นวิดีโอ) หรือ `null` เมื่อใช้กฎพื้นฐาน |
| `continuity_book`, `continuity_build` | `series`; หรือ `episode` | สมุดความต่อเนื่องของเรื่อง (ตัวละคร ซีน ช็อต) หรือให้ AI เขียน/อัปเดตแถวของตอนนั้น |
| `codex_account`, `codex_models`, `codex_connect`, `codex_logout` | ไม่มีฟิลด์ | สถานะบัญชี ChatGPT (`signed_in`, `email`, `plan`), รายชื่อโมเดลที่บัญชีใช้ได้พร้อมระดับการคิด, เชื่อมต่อด้วยรหัสใช้ครั้งเดียว (พิมพ์ลิงก์และรหัสทาง stderr และเปิดหน้า OpenAI ให้ รอจนใส่รหัสเสร็จ) และออกจากระบบ ล็อกอินนี้เป็นของแอปเอง (`data\codex`) ไม่ปนกับ Codex CLI ของคุณ |
| `gpt_image` | `series`, `kind` (`character`, `prop`, `location`, `keyframe`), `title`; ละได้: `description`, `shape` (`portrait`, `landscape`, `square`), `references` | วาดรูปเรฟด้วย GPT Image ผ่านบัญชี ChatGPT ที่เชื่อมต่อในแอป (gpt-image-2 ใช้โควต้ารูปของแพ็กเกจ ไม่ต้องมี Codex CLI) แล้วเพิ่มเข้าคลังของเรื่อง |
| `scan_models` | ไม่ต้องส่งฟิลด์ | รายชื่อ Model พร้อมไลเซนส์ ลิงก์หน้าโหลด และโฟลเดอร์ ไฟล์ที่วางไว้บนสุดของโฟลเดอร์ Models ถูกย้ายเข้าที่ก่อน แอปไม่ดาวน์โหลดโมเดล |
| `sound_models` | ไม่ต้องส่งฟิลด์ | โมเดลเสียงทีละตัว (ASR, TTS, Audio): `path`, เจอจากไหน (`setting`, `env`, `models`), `ready` และทุกที่ที่ค้นหา |
| `drama3_status` | ไม่ต้องส่งฟิลด์ | Drama-3 Thai: ยอมรับเงื่อนไขแล้วหรือยัง runtime รุ่นที่มีในเครื่อง รุ่นที่ใช้พูด และ `ready` / `problem` |
| `sound_model_adopt` | `model` (`stems`), `file` | ตรวจขนาดและ SHA-256 แล้วคัดลอกเข้า `Models\Audio` |
| `sound_transcribe` | ASR · `file`, `language` (ละได้หรือ `auto`) | `text`, `language`, พาธ `subtitle` (SRT); ทำงานบน CPU |
| `sound_voices`, `sound_voice_create`, `sound_voice_speak` | TTS · ดูรายการ Voice Master; สร้างรับ `name`, `style`, `text`; พูดรับ `master` (ID) และ `text`; `device` เป็น `cpu` หรือ `cuda` (ค่าเริ่มต้น CPU) | รายการ Master, ข้อมูล Master ใหม่ หรือพาธ WAV |
| `sound_separate` | Audio · `series` และ `take` หรือ `file` | แยกเป็นแทร็ก Speech, Music, SFX บันทึกเข้าโปรเจกต์ |
| `quantize_model`, `read_render_file` | แปลงรับ `model` กับ `format` (`int4`, `nvfp4`); อ่านรับ `file` | ชื่อไฟล์ Model ใหม่ หรือสเปก Tela จาก JSON/MP4/PNG |
| `cancel_job`, `retry_job`, `run` | `job` สำหรับยกเลิกหรือลองใหม่ | อัปเดตคิวหรือผลการประมวลผลแบบ headless |
| `take`, `select_take`, `review`, `automation` | `take`; `shot`+`take`; `take`+`verdict`+`notes`; หรือ `episode`+`auto_qc`+`repair` และ `seeds`/`takes` (ละได้) | อ่านไฟล์/เฟรมท้ายของเทค เลือก ตรวจงาน และตั้ง Smart Audit (`auto_qc`) กับการล่าซีด/เทค (`repair`; ค่าเริ่มต้น 3 ซีด 2 เทค) |
| `save_timeline`, `load_timeline`, `export_timeline`, `export_episode` | `episode`; เพิ่ม `timeline` เมื่อตัดต่อ หรือ `subtitles` (SRT) เมื่อรวมตอน | โหลด/บันทึกงานหรือพาธ MP4 |
| `godo` | `message` (ข้อความสั่งโกโด), `session` (ละได้ ใช้แชตเดิม), `approve` (`true`/`false` ตอบขั้นที่รออนุญาต), `autopilot` (ละได้) | แชตของโกโด: `session`, ขั้นที่ทำ, คำตอบ และขั้นที่รออนุญาต ([คู่มือ GODO](GODO.md)) |

`spec` ใช้ `prompt` เป็นค่าหลักและเว้นฟิลด์ที่ใช้ค่าตั้งต้นได้ เช่น `{"prompt":"Sunlight on a quiet lake","seconds":3}` ค่า `mode` เพิ่มเติมดู `RenderSpec` และ `Mode` ใน [`crates/contracts`](../crates/contracts/src/lib.rs) ใช้ `review` ด้วยค่า `pending`, `passed`, `needs_fix` และเขียนเหตุผล/เวลาเฟรมที่ตรวจได้ใน `notes`

- `add_shot` และ `save_shot` ใช้ขนาดเรนเดอร์ของเรื่องเสมอ (สัดส่วนและความละเอียด) `width`/`height` ที่ส่งมาจะถูกแทนด้วยขนาดของเรื่อง
- พารามิเตอร์เพิ่มเติมอยู่ใน `spec.options`: เช่น `model`, `text_encoder`, `precision`, `sampler`, `shift`, `loras`, `no_lora`, `refmods`, `storyboard`, `mask` ดูค่าที่รับใน [`render.rs`](../crates/contracts/src/render.rs) เว้น `model` / `text_encoder` เพื่อใช้ Auto หรือค่าเริ่มต้นของ workspace; ใช้ `no_lora:true` เพื่อปิด LoRA โดยระบุชัดเจน เลือก Model Standby ในการตั้งค่า คิวใช้โหมดที่บันทึกไว้ ณ เวลาเริ่มงาน
- ขนาดปลายทางเป็นกริด 16 พิกเซล Tela (0.5.20 ขึ้นไป) ต้องใช้กริด 32 พิกเซลตอนเรนเดอร์ แอปจึงครอปส่วนเกินกลับตามขนาดที่ขอ เช่น 1280×736 → 1280×720 โดยเก็บแทร็กเสียงไว้
- `save_settings` และ `save_shot` แทนที่ออบเจ็กต์ทั้งชุด ให้ดึงของเดิมแล้วแก้ฟิลด์ที่ต้องการ คำสั่งเปลี่ยนสถานะที่ไม่สร้างค่าใหม่คืน JSON `null`
- ติดตั้ง Speech เพิ่มตาม [คู่มือ](VOICE.md) แล้วกำหนด `settings.speech.python`, `asr_model` และ `tts_model` หากใช้โฟลเดอร์ที่มีอยู่ เสียง Master เก็บไว้ที่ `sound\voice-masters` และบทพูดที่สร้างอยู่ที่ `sound\voice-lines` ในโฟลเดอร์หลัก จึงโคลนได้แม้เปลี่ยน Folder Output
- `save_timeline` รับ `timeline.revision` ตามที่ `load_timeline` คืนมา (`0` สำหรับไฟล์ใหม่) และคืนเลขรุ่นที่บันทึก หาก UI หรือ CLI อื่นบันทึกก่อน ให้โหลดรุ่นล่าสุดก่อนแก้
- `import_asset.file` เป็นพาธเต็มของไฟล์ต้นทาง ใช้พาธที่ `assets` หรือ `take` คืนให้สำหรับเรฟ หน้ากาก และไทม์ไลน์ในเรื่องเดียวกัน `subtitles` เป็นข้อความ SRT ใน JSON
- `hidden` ซ่อนเฉพาะการแสดงผล ส่วน `skipped` กันซีนออกจากการจัดคิวและรวมตอน งานที่เริ่มไปแล้วต้องใช้ `cancel_job` แยก

CLI ตรวจภาพที่ตั้งในหน้าจอเป็นคนละทางกับ `--cli`: INGODVDO ส่ง `{"schema":"ingodvdo.visual-qc.1","take_prompt":"…","frames":[{"file":"frame-1.png","seconds":0}],"instruction":"…"}` ทาง stdin และวาง PNG ใน working directory ของ CLI นั้น ผลตอบใช้ `verdict` (`pass`, `needs_fix` หรือ `needs_review`), `reason`, `evidence` การดูจากภาพตัวอย่างไม่อนุมัติเทคให้เอง

## ตรวจแผนบน CPU

ส่ง JSON ทาง stdin ไปที่ `ingodvdo.exe --cli` ครั้งละรายการ คำสั่ง dry_run ใช้ค่าในคำขอ ตรวจรูปแบบและความเข้ากันได้โดยไม่เปิดฐานข้อมูล ไม่เรียก Tela และไม่สำรวจ GPU ถ้าระบุ `binary` เพิ่ม จะตรวจ SHA-256 ของชุดทางการด้วย ไม่ได้ตรวจเนื้อหาโมเดล ไฟล์สื่อ หรือความเพียงพอของหน่วยความจำจริง

```json
{"op":"dry_run","total_mib":8192,"budget":{"mode":"compact"},"model_standby":"auto","spec":{"prompt":"หมอกยามเช้า","seconds":3,"width":832,"height":480}}
```

- ตั้งค่า `model_standby` เป็น `auto`, `on` หรือ `off` ค่า AUTO คืนเมื่อคิวว่าง 30 วินาที เฉพาะวิดีโอที่รองรับใช้ `serve` งานอื่นใช้ `cli` และ headless คืนเสมอเมื่อจบคิว พรีวิวสด (`options.live_preview`) เปิดเป็นค่าเริ่มต้น: AUTO จึงเรนเดอร์แบบ `cli` เพื่อให้เห็นภาพ ส่วน ON ใช้ `serve` และไม่มีพรีวิว ส่ง `"live_preview":false` เพื่อปิด
- ตัวเลือกรายงาน `options.upscaler` รับ `relay_x2`, `relay_x4` (ค่าเก่า `seed_3b`, `seed_7b` อ่านเป็น `relay_x2`) ต้องมีโมเดล RelayVSR ที่ตรงกัน
- ใช้ `options.guidance` ระบุบทบาทเรฟและช่วงล็อกเสียงเป็นมิลลิวินาที `options.native` ระบุ ControlNet, Dials และแคช ส่วน `options.latent` ใช้กับ T2V/I2V แบบ 2–6 วินาที ดูชนิดข้อมูลใน [สัญญาการเรนเดอร์](../crates/contracts/src/render.rs)
- `{"op":"inspect_take","take":1}` ตรวจเทคที่มีอยู่ด้วย CPU ส่งคืนจุดผิดปกติตามเวลา ไม่เปลี่ยนผลอนุมัติ
- `{"op":"studio_prompt","idea":"ตัวละครมองฟ้า","offline":true}` จัดรูปแบบตามกฎในเครื่อง เก็บภาษาต้นฉบับและไม่ใช้บริการโมเดล

## ดูค่าผู้ช่วยโดยไม่เปิดโปรไฟล์หรือเรียกโมเดล

```json
{"op":"brain_plan","brain":{"provider":"subscription","model":"gpt-6.2-sol","effort":"high"}}
```

```json
{"op":"brain_plan","brain":{"provider":"local","managed_basalt":true}}
```

## วางแผนตอน นักแสดง และชุด

สองตัวอย่างแรกไม่เปิดฐานข้อมูลและไม่เรียกโมเดล คำสั่งอื่นใช้ฐานข้อมูลของแอปหรือที่ระบุใน `INGODVDO_DATA`

```json
{"op":"offline_episode","title":"Rain","text":"Scene: Market\nMae arrives\n@Mae: Hello!","cast":"Mae: blue coat","pace":5,"link":true}
```

```json
{"op":"cast_plan","batch":false,"roles":["left","right"],"spec":{"mode":"character_swap","prompt":"Keep the camera fixed.","references":["guide.mp4","a.png","b.png"]}}
```

| Operation | JSON fields |
|---|---|
| `propose_shot_edits` | `episode`, `shots`, `instruction`, optional `draft` · uses the configured provider |
| `apply_shot_edits` | `episode`, `draft` · commits the reviewed changes |
| `queue_cast` | `episode`, `spec`, `roles`, `batch` |
| `sheet_plan` / `queue_character_sheet` | `series`, `character`, optional `notes` · add `episode` when queuing |
| `save_character_sheet` | `series`, `character`, `job` |
| `preview_wardrobe` / `set_scene_wardrobe` | `series`, `scene`, `outfits` · เวลาบันทึกส่ง `expected` (ชุดเดิม) และ `reviewed` (ผลที่ `preview_wardrobe` คืนมา) |
| `create_control_map` | `request` with project `series` or `episode`, managed `source`, and `map` e.g. `{"kind":"edges","threshold":18}` |
| `export_review` | `request` with `primary` take ID, `kind` (`slow`, `smooth`, `horizontal`, `vertical`), `secondary` for comparisons, optional `audio` take ID |

## สายผลิตซีรีส์

ให้แค่เป้าหมาย ไอเดีย หรือนิยาย/บทที่มีอยู่ แอปจะเขียนเป็นซีรีส์ตามจำนวนตอนและช่วงความยาวต่อตอนที่สั่ง ใช้สมองที่ตั้งไว้ในแอป (แนะนำ ChatGPT ที่ล็อกอินในแอป เช่น `gpt-6-luna` ระดับ high) ทุกขั้นมีตัวตรวจ ถ้าคำตอบไม่ผ่าน แอปจะส่งเหตุผลกลับให้แก้ ไม่เกิน 3 ครั้ง

1. **ไบเบิลเรื่อง**: ตัวละคร (พร้อมร่างอื่น เช่น ตอนเด็ก) ฉากพร้อมผัง พร็อพ โครงทุกตอน และพรอมต์รูปที่ยังไม่มีในโปรเจกต์
2. **บท**: ฉาก คลิปละ 3–15 วินาที ขนาดภาพ กล้อง การกระทำ บทพูด เสียง และท่าทางตอนจบคลิป
3. **ตรวจเรื่อง**: บรรณาธิการเรื่องอ่านทั้งตอน แก้ของที่หลุดมือ ฉากผิดที่ จังหวะช้า จังหวะซ้ำ ข้อมูลที่ไปอยู่บนจอ และบทพูดที่ไม่เป็นธรรมชาติ
4. **พรอมต์คลิป** (อังกฤษ บทพูดเป็นภาษาของเรื่องใน `<d>`) แล้ว **นำเข้าเป็นตอน** ในโปรเจกต์
5. **ความจำ**: สรุปเรื่อง สภาพตัวละคร ใครถือของอะไร เรื่องที่ยังค้าง ให้ตอนถัดไปใช้

```json
{"op":"series_run","series":2,"brief":{"idea":"ไรเดอร์กะดึกได้งานส่งไปบ้านหลังเดิมทุกคืนตีสาม","episodes":3,"min_minutes":2,"max_minutes":3,"film_language":""}}
```

| Operation | JSON fields |
|---|---|
| `series_bible` | `series`, `brief` · ขั้น 1 อย่างเดียว |
| `series_episode` | `series`, `number`, `import` (ค่าเริ่มต้น `true`), `fresh` · ขั้น 2–5 ของตอนเดียว ตอน n ต้องมีความจำของตอน n-1 ถ้ามี `script.json` / `prompts.json` อยู่แล้ว (รวมที่แก้มือ) จะใช้ต่อหลังผ่านตัวตรวจ และไม่นำเข้าแผนเดิมซ้ำ `fresh: true` = เขียนใหม่ทั้งหมด |
| `series_run` | `series`, `brief`, `import` · ไบเบิลแล้วทุกตอน |
| `series_status` | `series` · ทำถึงไหนแล้ว id ของแต่ละตอนที่เขียนแล้ว (`episode`) และยังขาดรูปกี่รูป |
| `series_templates` | `category` (`drama`, `comic`, `mv`, `ad`, `game`, `pet`, `talking`, `other`), `query` (คำค้น), `id` (ดูแบบเดียวเต็ม ๆ) ไม่บังคับทั้งหมด · รายการแม่แบบซีรีส์ 217 แบบ ดูได้ในหน้าแม่แบบเรื่องของแอป หรือที่ [SERIES-TEMPLATES.md](SERIES-TEMPLATES.md) |
| `series_next` | `series`, `brief` (เริ่มเรื่องใหม่), `again` (เลขตอนที่ให้เขียนใหม่), `note` (อยากเปลี่ยนอะไร) · ให้เอเจนต์นอกแอปเป็นคนเขียนแทนสมองในแอป ทำทีละขั้น คำตอบบอก `task_file` ให้อ่าน และ `answer_file` ให้เขียน JSON ลงไป แล้วเรียกซ้ำ ถ้าไม่ผ่านจะบอกใน `problems` |
| `series_pictures` | `series`, `again` (รายชื่อที่ให้ทำใหม่), `max_seconds` · ทำรูปคน ฉาก และพร็อพที่ยังขาดในเครื่องนี้ แล้วเก็บเข้าโปรเจกต์ตามชื่อ เรียกซ้ำจน `left` เป็น 0 ใช้ H3 Image ถ้ามี ไม่มีก็ใช้โมเดลวิดีโอ |
| `wait_episode` | `episode`, `max_seconds` · รอเรนเดอร์ทั้งตอน บอกสถานะ เทค และไฟล์ของทุกคลิป |
| `look` | `take` หรือ `file`, `from` · คลิปเป็นภาพแผ่นเดียวพร้อมเวลาของทุกเฟรม ถ้าเป็นไฟล์ตัวอย่างจะบอกจุดตัดภาพ และคำพูดถ้ามีโมเดลถอดเสียง |
| `fix_clip` | `clip`, `prompt`, `seconds`, `why` · ทำคลิปที่เสียใหม่ ใส่พรอมต์หรือความยาวใหม่ได้ ถ้าไม่ใส่ก็ลองพรอมต์เดิมอีกรอบ |

`brief`: `goal`, `idea`, `source` (ข้อความ) หรือ `source_file` (ไฟล์ข้อความ UTF-8), `episodes` (1–30), `min_minutes`, `max_minutes` (เช่น 2 และ 3), `language` (เว้นว่าง = ไทย), `film_language` (ชื่อสกิลภาษาภาพที่ติดตั้งในแอป หรือเว้นว่าง), `template` (id แม่แบบซีรีส์ ถ้าไม่ใส่จำนวนตอนหรือความยาว จะใช้ของแม่แบบ) ต้องมี goal, idea, source หรือ template อย่างน้อยหนึ่งอย่าง รูปทรงภาพมาจากโปรเจกต์ ชื่อรูปตัวละคร ฉาก และพร็อพที่บันทึกไว้แล้วจะถูกใช้ตามนั้น

ทุกขั้นเก็บเป็น JSON ใน `projects\<โปรเจกต์>\series\` (`brief.json`, `bible.json`, `pictures.json`, `ep01\draft.json`, `review.json`, `script.json`, `prompts.json`, `plan.json`, `memory.json`) เปิดแก้เองได้แล้วรันตอนถัดไป ความคืบหน้าพิมพ์ทาง stderr
