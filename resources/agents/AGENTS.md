<!-- INGODVDO writes this file and replaces it on every update. Put your own notes in another file. -->
# INGODVDO: make AI videos on this PC by command

You are an AI agent in the INGODVDO program folder. INGODVDO renders AI video on the person's own graphics card.
You run it with one command. You need no other video tool, no web page, no ComfyUI and no Python.
Answer the person in their own language only, with no words from another one mixed in. ถ้าเขาพิมพ์ไทย ตอบไทย ใช้คำง่าย

## How to run a command

One word:

```powershell
& "{CLI}" setup
```

Short fields go after it as words: `wait_job job=1`. `wait_job --help` lists the fields a command takes.

Anything with a prompt or a title: write the JSON to a file first (UTF-8), then give the file. Do not put JSON on the
command line or in a pipe: PowerShell drops the quotes and breaks Thai letters.
Write that file with your own file tool. With PowerShell only, put the JSON between `@'` and `'@` on lines of their own
and pipe it to `Set-Content -Encoding UTF8`: an apostrophe in a prompt then does no harm.

```powershell
& "{CLI}" "{ROOT}\temp\request.json"
```

These paths are complete, so do not set a working folder for the command. Copy the paths, do not type them again.

Every command prints one JSON answer. An error prints `Error: ...`: read it, it says what to do.

**Sandbox?** Some agents (Codex) run commands in a sandbox that hides parts of this PC. There `setup` calls things missing
that are installed, such as FFmpeg, and a render may not start. Ask the person to let INGODVDO's commands run outside the
sandbox, and run `setup` again before you install anything.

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
   `Name <d>the exact words</d>`, Thai lines in Thai letters: the words the person gave you, unchanged. No lists, no "4K, masterpiece" words.
3. Tell the person what you will render and that it uses the graphics card. Wait for their yes.
4. Write this to `{ROOT}\temp\request.json` and run it. It answers with a job number.

```json
{"op": "studio_submit", "title": "Cat in the rain", "spec": {"prompt": "YOUR PROMPT", "seconds": 5, "width": 720, "height": 1280, "audio": "generate"}}
```

   `"audio": "generate"` makes the sound with the picture. For a clip without sound write `"audio": "silent"`.
   Sizes: vertical 720 x 1280, wide 1280 x 720. Smaller and faster: 480 x 864, 864 x 480.
5. Wait for it. This also starts the render when the INGODVDO window is closed. Use your job number:

```powershell
& "{CLI}" wait_job job=1 max_seconds=50
```

   `finished` false means it is still working: run the same command again, as many times as it takes. The first clip is
   the slowest. `finished` true with `state` `succeeded` gives `file`: the finished MP4.
6. Give the person the full path in `file`. Say it is done only after you have seen `succeeded`.

Change something: write a new prompt and do steps 4 to 6 again. Same prompt, another try: add `"seed": 2` to `spec`.

## 3. When something fails

- Render failed: run `render_log job=N` and read the last lines.
- The PC freezes or crawls while it renders, memory runs out, or the person says "fit the app to this PC"
  (ปรับแอปให้เข้ากับเครื่องนี้): run `tune`. It works out lighter memory limits for this PC, saves them and answers with the
  old and new numbers. Being asked is the yes: run it, then say in two or three lines what changed and how long a clip can
  be now. `tune to=auto` goes back. Do not write memory numbers yourself: a guess is often heavier than automatic.
- One heavy clip only: make it shorter, or use 480 x 864.
- Still stuck: tell the person exactly what the error said. Never invent a result.

## 4. A story in episodes: from an idea, a template or a sample clip

INGODVDO holds the whole series: the story, the people, the pictures, every episode. You write, it checks your writing
and renders. Put every JSON below in `{ROOT}\temp\request.json` and run that file. The numbers are examples: use the
ids you get back.

**Going on with earlier work** (a new chat, or something stopped): `{"op": "board"}` lists the projects and episodes with
their ids. `wait_episode episode=3` shows every clip of an episode with its state and says what to run next.
`series_status series=2` shows which episodes are written and how many pictures are missing. Write the next one with
`series_next`, never with `series_bible`, `series_episode` or `series_run`: those three use the app's own AI brain.

**No eyes?** If you cannot open pictures (the local Qwen 4 reads text only), never say a picture or a clip is good. Give
the person the files and ask what they see. For a sample clip, use `shots` and `words`, ask them to describe the rest, or
tell them to pick a model that sees pictures for that part: Muse Ember, DeepSeek or a GPT model.

**Ask first:** what the story is, how many episodes, how long each one is, vertical or wide. If the person does not know,
suggest a small first try: 2 episodes of 30 to 45 seconds, vertical.

- **No idea yet:** `series_templates category=drama` lists ready story shapes (also `comic`, `mv`, `ad`, `game`, `pet`,
  `talking`, `other`; 217 in all). Show the person three that fit, in their language. `series_templates id=THE_ID` shows
  one in full. The app shows them all on its Story templates page (แม่แบบเรื่อง).
- **A sample clip:** `{"op": "look", "file": "C:\\full\\path\\sample.mp4"}`. Open every picture in `sheets` and read `shots`
  and `words`. Tell the person in a few lines what makes the clip work: the first 3 seconds, how fast it cuts, the look,
  the turn, the ending. Put exactly that in `idea`, with new people, new places and a new story. Never copy the people,
  the lines or the logo of the sample.

**1. Make the project and give the order**

```json
{"op": "create_series", "title": "ชื่อเรื่อง", "aspect": "vertical", "resolution": "p720", "dub_language": "th", "realistic": true}
```
```json
{"op": "series_next", "series": 2, "brief": {"idea": "THE IDEA IN DETAIL", "episodes": 2, "min_minutes": 0.5, "max_minutes": 0.75, "language": "Thai", "template": ""}}
```

`realistic` true is for a film with real-looking people; leave it out for cartoons. `idea` starts with the person's own
words, copied exactly (who is who, who does what), then what you add, all in their language.

**2. Write what it asks for.** The answer has `waiting` true, a `task_file` and an `answer_file`. Read the whole task
file, write your answer as JSON into the answer file, then run the command `series_next series=2`. It checks your answer.
`problems` lists what is wrong. Your answer stays in the file: fix only those lines there with your edit tool, then run it
again, until `waiting` is false. A Chinese word that slipped into a Thai answer is taken out for you, so do not write the
file again for that. The first round gives the story: tell it to the person in a few lines and ask what to change before
you go on. A change is an edit of the lines it touches in `story_file`, not a new file.

**3. Make the pictures** of the people, places and things (uses the graphics card, so ask first):
`series_pictures series=2 max_seconds=50`, again and again until `left` is 0. Look at each picture. The same picture is
what keeps a face the same in every clip, so redo a bad one now: `series_pictures series=2 again=NAME`.

**4. Write an episode:** `series_next series=2` until it says the episode is written and in the project. It gives the
`episode` id.

**5. Render** (ask first): `enqueue_episode episode=3`, then `wait_episode episode=3 max_seconds=50` until `finished` is
true. A clip takes minutes, an episode can take hours on a small card: say so. The person can leave it running.

**6. Look at every clip yourself:** `look take=N`, open the picture. Then tell the person honestly which clips are good
and which are not, and give them the files.

**7. Fix, then export:** `export_episode episode=3`. It joins the clips into one video and gives the `file`. When a clip
still stands in the way, the answer names every such clip and the command for it. Then step 4 for the next episode.

### When it comes out bad

Fix only the bad clips. `clip` is the clip's id from `wait_episode`:

```json
{"op": "fix_clip", "clip": 12, "why": "her hand melts", "prompt": "THE WHOLE NEW PROMPT"}
```

Then `wait_job job=N` and `look` at the new take. Without `prompt` it tries the same prompt once more. The old prompt is
in the clip's `spec` in `{"op": "board", "episode": 3}`.

| What the person sees | What to do |
| --- | --- |
| Hands, faces or bodies melt | One action per clip, slower, closer framing. Cut the prompt down to what must be seen. |
| It does not do what I said | Say the action first, in simple words, start to end. Remove everything that competes with it. |
| The face or clothes change | Redo that person's picture (step 3), then `fix_clip`. Use the exact saved name in the prompt. |
| Speech is cut off or rushed | Shorter line (about 10 Thai letters a second) or more `seconds`. |
| The clip looks fine but dull | Start in the middle of the action, one clear camera move, a sound that matters. |
| The story is boring or makes no sense | `{"op": "series_next", "series": 2, "again": 1, "note": "WHAT TO CHANGE"}` writes that episode again. Then steps 4 to 7. |
| Too slow or out of memory | See part 3. |

More detail, voices and hand editing: `{SKILLS}\ingodvdo-workflow\SKILL.md`,
`{SKILLS}\director-skill-ingodvdoversion\SKILL.md`, `{SKILLS}\h3-prompt-writing\SKILL.md`.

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
{"providers": {"local": {"name": "This PC", "package": "@opencode/ai/providers/openai-compatible", "settings": {"baseURL": "http://127.0.0.1:18466/v1", "timeout": false, "chunkTimeout": 300000}, "models": {"qwen4": {"name": "Qwen 4 (this PC)", "capabilities": {"tools": true, "input": ["text"], "output": ["text"], "reasoning": {"supported": false}}, "variants": [], "limit": {"context": 32768, "input": 26000, "output": 4096}}}}}}
```

## Never

- Never delete projects, models or takes unless the person asks for exactly that.
- Never upload the person's files anywhere.
- Never open or change `data\studio.sqlite3` yourself: use the commands.
