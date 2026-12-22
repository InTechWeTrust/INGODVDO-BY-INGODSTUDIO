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

## 5. When the free model runs out for today

A free model in an agent app has a daily limit. Tell the person the three ways and let them pick:

1. Wait: the limit comes back the next day.
2. ChatGPT Plus or Pro: in OpenCode choose **Connect provider → OpenAI → Sign in with ChatGPT**, then pick a GPT model.
   The person signs in; never ask for their password.
3. A free model on this PC: Qwen 4 (Apache-2.0). No limit and no internet, but slower and less clever. It needs about
   25 GB of free disk and an NVIDIA card. It uses about 3 GB of VRAM and gives the memory back 15 seconds after its last
   answer, so a render gets the whole card. Say the size, wait for their yes, then:

```powershell
$q = "$env:USERPROFILE\qwen4"; New-Item -ItemType Directory -Force $q | Out-Null
$r = "https://github.com/ggml-org/llama.cpp/releases/download/b13597"; $cuda = "12.4"   # RTX 50 series: "13.5"
curl.exe -L --fail -o "$q\1.zip" "$r/llama-b13597-bin-win-cuda-$cuda-x64.zip"
curl.exe -L --fail -o "$q\2.zip" "$r/cudart-llama-bin-win-cuda-$cuda-x64.zip"
Expand-Archive "$q\1.zip","$q\2.zip" -DestinationPath "$q\engine" -Force
$m = "https://huggingface.co/unsloth/Qwen4-35B-A3B-GGUF/resolve/main/UD-IQ2_XXS"
1..2 | ForEach-Object { $f = "Qwen4-35B-A3B-UD-IQ2_XXS-0000$_-of-00002.gguf"; Start-Process curl.exe -ArgumentList '-L','--fail','--retry','20','-C','-','-o',"`"$q\$f`"","$m/$f" }
```

   The two model files (11.9 and 11.5 GB) download in their own windows. When both windows have closed by themselves,
   write `Start Qwen 4.cmd` to the person's Desktop with this one line and open it. They open it again after a restart:

```bat
"%USERPROFILE%\qwen4\engine\llama-server.exe" -m "%USERPROFILE%\qwen4\Qwen4-35B-A3B-UD-IQ2_XXS-00001-of-00002.gguf" -a qwen4 --host 127.0.0.1 --port 18466 --jinja -np 1 -ngl 99 --n-cpu-moe 48 -c 32768 --flash-attn on --cache-type-k q8_0 --cache-type-v q8_0 --load-mode mmap --lazy-mode on -ot per_layer_token_embd=CPU --reasoning off --temp 0.7 --top-p 0.8 --top-k 20 --min-p 0.01 --presence-penalty 1.5 --sleep-idle-seconds 15
```

   It is ready when `http://127.0.0.1:18466/health` answers `ok`. For OpenCode, add this to
   `%USERPROFILE%\.config\opencode\opencode.jsonc` (keep what is already there), then ask the person to close and open
   OpenCode and pick **Qwen 4 (this PC)**:

```json
{"providers": {"local": {"name": "This PC", "package": "@opencode/ai/providers/openai-compatible", "settings": {"baseURL": "http://127.0.0.1:18466/v1", "timeout": false, "chunkTimeout": 300000}, "models": {"qwen4": {"name": "Qwen 4 (this PC)", "capabilities": {"tools": true, "input": ["text"], "output": ["text"]}, "limit": {"context": 32768, "input": 26000, "output": 4096}}}}}}
```

## Never

- Never delete projects, models or takes unless the person asks for exactly that.
- Never upload the person's files anywhere.
- Never open or change `data\studio.sqlite3` yourself: use the commands.
