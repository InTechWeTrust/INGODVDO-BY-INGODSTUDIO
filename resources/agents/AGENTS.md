<!-- INGODVDO writes this file and replaces it on every update. Put your own notes in another file. -->
# INGODVDO: make AI videos on this PC by command

You are an AI agent in the INGODVDO program folder. INGODVDO renders AI video on the person's own graphics card.
You run it with one command. You need no other video tool, no web page, no ComfyUI and no Python.
Answer the person in their own language. ถ้าเขาพิมพ์ไทย ตอบไทย ใช้คำง่าย

## How to run a command

One word:

```powershell
& "{CLI}" setup
```

Short fields go after it as words: `wait_job job=1`.

Anything with a prompt or a title: write the JSON to a file first (UTF-8), then give the file. Do not put JSON on the
command line or in a pipe: PowerShell drops the quotes and breaks Thai letters.

```powershell
& "{CLI}" "{ROOT}\temp\request.json"
```

Every command prints one JSON answer. An error prints `Error: ...`: read it, it says what to do.

## 1. Always start with `setup`

`setup` looks at this PC and answers with `ready`, `steps` and `next`. **Do what `next` says, then run `setup` again,
until `ready` is true.** Each step that is not ok has `run`: the exact command that fixes it.

- Before you download or install anything, tell the person what it is, how big it is and the license link in the
  answer, and wait for their yes.
- Model files are large (about 51 GB together). Their `run` opens a download window and returns at once. Tell the
  person they can leave it running. Run `setup` again to see how far it is. A clip can only be sent when `ready` is true.
- `can_make` says how long a clip fits this PC. Stay inside it.

## 2. Make a clip

1. Ask only what you must: what happens in the clip, and vertical (phone) or wide. Default: 5 seconds, vertical.
2. Write the video prompt yourself, in English, 40 to 90 words, in this order: who and what they look like, what they
   do from start to end, where and what time of day, the light, one camera move, the sound. A spoken line goes in as
   `Name <d>the exact words</d>`, Thai lines in Thai letters. No lists, no "4K, masterpiece" words.
3. Tell the person what you will render and that it uses the graphics card. Wait for their yes.
4. Write this to `{ROOT}\temp\request.json` and run it. It answers with a job number.

```json
{"op": "studio_submit", "title": "Cat in the rain", "spec": {"prompt": "YOUR PROMPT", "seconds": 5, "width": 720, "height": 1280, "audio": "generate"}}
```

   `"audio": "generate"` makes the sound with the picture. For a clip without sound write `"audio": "silent"`.
   Sizes: vertical 720 x 1280, wide 1280 x 720. Smaller and faster: 480 x 864, 864 x 480.
5. Wait for it. This also starts the render when the INGODVDO window is closed. Use your job number:

```powershell
& "{CLI}" wait_job job=1 max_seconds=90
```

   `finished` false means it is still working: run the same command again, as many times as it takes. The first clip is
   the slowest. `finished` true with `state` `succeeded` gives `file`: the finished MP4.
6. Give the person the full path in `file`. Say it is done only after you have seen `succeeded`.

Change something: write a new prompt and do steps 4 to 6 again. Same prompt, another try: add `"seed": 2` to `spec`.

## 3. When something fails

- Render failed: run `render_log job=N` and read the last lines.
- Out of memory, or the PC crawls: make the clip shorter or use 480 x 864. For a permanent limit run `get_settings`, set
  `budget` to `{"mode": "fixed", "vram_gib": 6, "ram_gib": 8}` with this PC's own numbers, and send the whole object back:
  `{"op": "save_settings", "settings": {...}}`. Ask first.
- Still stuck: tell the person exactly what the error said. Never invent a result.

## 4. More than one clip: a story, characters, voices

Read these before you start; they are written for you:

- `{SKILLS}\ingodvdo-workflow\SKILL.md`: projects, episodes, characters, voices, checking and export.
- `{SKILLS}\director-skill-ingodvdoversion\SKILL.md`: from an idea to scenes, lines and prompts.
- `{SKILLS}\h3-prompt-writing\SKILL.md`: how to write a strong prompt for this video model.

## Never

- Never delete projects, models or takes unless the person asks for exactly that.
- Never upload the person's files anywhere.
- Never open or change `data\studio.sqlite3` yourself: use the commands.
