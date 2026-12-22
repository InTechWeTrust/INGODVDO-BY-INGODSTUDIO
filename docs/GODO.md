# GODO (โกโด)

<img src="images/godo.png" alt="GODO" width="160">

GODO is the agent inside INGODVDO. You tell it what you want; it works the app step by step with the same operations as
`ingodvdo.exe --cli`, shows every step, and asks before anything that uses the GPU, writes delivery files or stops work.

โกโดคือผู้ช่วยในแอป สั่งเป็นภาษาคนได้เลย โกโดจะทำงานทีละขั้นด้วยคำสั่งชุดเดียวกับ CLI แสดงทุกขั้น และถามก่อนทุกครั้งที่จะใช้ GPU ส่งออกไฟล์ หรือหยุดงาน

## Using it / วิธีใช้

1. Press the round GODO button in the bottom-right corner. / กดปุ่มกลมมุมขวาล่าง
2. Type a request and press Enter (Shift+Enter for a new line). / พิมพ์แล้วกด Enter
3. Open any ✓ or ✗ line to see what the app returned. / กดบรรทัด ✓ ✗ เพื่อดูผล
4. When GODO asks before a step, choose **Allow** or **Decline**. / กด **อนุญาต** หรือ **ไม่อนุญาต**
5. **Stop** ends the turn after the current step. **Autopilot** runs approval steps without asking. / **หยุด** และ **ทำต่อเองไม่ต้องถาม**

Chats live in `data\godo\*.json`. ☰ lists earlier chats, ＋ starts a new one. / แชตเก็บใน `data\godo`

## What GODO may do / ขอบเขต

| Kind | Examples | Asks first |
| --- | --- | --- |
| Look | `board`, `assets`, `take`, `render_log`, `runtime_status`, `dry_run`, `budget`, `skill_read`, `wait_job`, `wait_episode`, `series_status`, `series_templates`, `continuity_book` | no |
| Edit project data | `create_series`, `add_episode`, `add_scene`, `add_shot`, `save_shot`, `set_hard_cut`, `review` (passed/pending), `select_take`, `continuity_build`, `series_bible`, `series_episode` | no |
| GPU, long work or delivery files | `enqueue*`, `series_pictures`, `fix_clip`, `studio_submit`, `export_episode`, `doctor`, `review` with `needs_fix` (it can start the next hunt render), `gpt_image`, `sound_voice_*`, `sound_transcribe`, `sound_separate` | **yes** |
| Stop work | `cancel_job` | **yes** |

GODO cannot change settings, delete projects or reach anything outside these operations. The full list is in
[`crates/godo/src/tools.rs`](../crates/godo/src/tools.rs). One request may take up to 16 brain rounds; then GODO pauses and you can say “continue”.

## Brain / สมอง

GODO uses **Settings → AI brain** unless its own **Brain** list (under GODO's header) says otherwise: “As in Settings”,
“This PC” (Qwen4 `qwen4-35b-a3b@basalt` on `127.0.0.1:1234`, or the bundled Basalt runtime when “managed Basalt” is on), or any
model your ChatGPT account has (“GPT · …”, with its reasoning effort). For GPT, connect the account once in **Settings → AI brain →
Connect ChatGPT account**: the app shows OpenAI's link and a one-time code (OAuth, the way Hermes Agent does it), you sign in to
ChatGPT in the browser and enter the code. No Codex CLI is needed; the chat text then goes to OpenAI.

/ GODO เลือกสมองเองได้จากรายการ “สมอง” ใต้หัวแชต: ตามการตั้งค่า, ในเครื่อง หรือโมเดลไหนก็ได้ที่บัญชี ChatGPT มี (เลือกระดับการคิดได้)
เชื่อมบัญชีครั้งเดียวที่ ตั้งค่า → สมอง → เชื่อมต่อบัญชี ChatGPT: แอปให้ลิงก์และรหัส เข้าสู่ระบบ ChatGPT ในเบราว์เซอร์แล้วใส่รหัส (แบบ Hermes) ไม่ต้องลง Codex CLI
Long chats are folded into a short summary so they fit the model's context.

## Skills / สกิล

Before writing a video prompt GODO reads a matching installed skill (`skill_read`). Manage skills in **Settings → GODO's skills**.
Three skills are installed by default: **director-skill-ingodvdoversion** (plans and directs a film: story, scenes, spoken lines,
clip prompts, an importable episode plan), **ingodvdo-workflow** (the order of operations and house rules) — both INGODVDO's own and
shipped with the app — and MiniMax's **h3-prompt-writing**, downloaded from MiniMax's repository at first start and checked by SHA-256.
/ สกิลเริ่มต้น 3 ตัว: ผู้กำกับ (director-skill-ingodvdoversion), วิธีใช้แอป (ingodvdo-workflow) และ h3-prompt-writing ของ MiniMax

## From the CLI

```powershell
'{"op":"godo","message":"สร้างโปรเจ้คทดสอบชื่อ Rain"}' | .\ingodvdo.exe --cli
'{"op":"godo","session":"<id>","approve":true}' | .\ingodvdo.exe --cli
'{"op":"godo","session":"<id>","message":"render it","autopilot":true}' | .\ingodvdo.exe --cli
```

The reply holds `outcome` (`replied`, `approval` with the waiting `steps`, `paused`, `stopped` or `brain_trouble`) and the whole `session`.
Renders run in the desktop app's queue or in `--headless`; `wait_job` reports “still in the queue” when no worker is running.
