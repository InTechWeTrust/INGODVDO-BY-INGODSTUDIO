# INGODVDO · Ingodvdo-Preview-V1.7.0

![INGOD Studio](docs/images/banner.jpg)

A Windows app for planning, rendering, reviewing and editing video on your own PC, made by **[INGODSTUDIO · ingodstudio.com](https://ingodstudio.com)**.
It renders images and video with the official **Tela 0.5.23** builds, and **GODO** (โกโด), its built-in agent, can run the whole app for you from one request.

[ภาษาไทย + English](README.md) · [Download the latest Windows 64-bit installer (~18 MB)](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/latest/download/INGODVDO_x64-setup.exe) · [User guide & Q&A (PDF, Thai)](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/raw/main/docs/INGODVDO-Manual-QA.pdf) · [License: BSL 1.1](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.md) · [CLI](docs/CLI.en.md)

![INGODVDO project library](docs/images/projects.png)

## Install and update

1. Download the [latest installer](https://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/releases/latest/download/INGODVDO_x64-setup.exe)
   (about 18 MB, Windows 10/11 64-bit, the bare program with no models or media) and run it.
   Recommended location: `D:\Programs\INGODVDO-INGODSTUDIO\app` (any folder whose name starts with `INGODVDO` and holds an `app` folder works).
2. Choose the models the app downloads on first start: **standard** (about 139 GB, 19 items, recommended), **none** (you already have
   them; set the Models folder in **Settings**) or **every model** (about 295 GB, 31 items).
3. The installer then downloads about 0.8 GB of runtimes by itself, each file pinned by SHA-256: the official Tela 0.5.23 build
   (cu134 or cu128 to match the driver), Basalt for GODO and the Bandit v2 sound splitter (no Python). If a step did not
   finish, use **Settings → Install the runtimes for me**.
4. Set FFmpeg/FFprobe in **Settings** (not bundled).
5. The app checks GitHub for a newer version on every start. The update channel always points at the **latest** release; updates are signed and verified before they install.

### Everything stays in the program folder

When `ingodvdo.exe` sits in `<INGODVDO… folder>\app`, the app keeps all its files beside it:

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
deliveries in `output\`. On its first start this version moves older projects into these folders by itself (the
database is copied to `data\backup` first; the log is `data\layout-2.log`).

If the program folder is read-only (for example under Program Files), the app uses `%LOCALAPPDATA%\com.ingodstudio.ingodvdo` instead.
Scripts and tests can choose their own location with `INGODVDO_DATA`. **Settings** shows the paths in use.

### Uninstall

The uninstaller (Windows → Apps → INGODVDO → Uninstall) always removes the program and its runtimes (Tela, Basalt, Bandit v2, and the speech Python of older versions),
then asks with two tick boxes:

| Ticked | Also removes |
| --- | --- |
| nothing | nothing more: models and media stay |
| Models | every model the app installed |
| Media | `projects\` `studio\` `sound\` `input\` `output\` `temp\` `data\` |

Everything goes to the Windows Recycle Bin. The app removes only files it installed or made: other programs' files in a shared Models folder stay,
and a projects folder moved elsewhere loses only the folders of projects the app knows. An update never asks and removes nothing but the program.

## GODO, the in-app agent

<img src="docs/images/godo.png" alt="GODO" width="140" align="right">

Press the round GODO button in the bottom-right corner and say what you want, in English or Thai, for example
“Make a vertical short about an orange cat lost at a floating market: 1 episode, 2 scenes, then render it.”

- GODO uses the same operations as the app's CLI: it creates projects, episodes, scenes and clips, writes prompts, renders, waits for results, reviews takes and exports.
- Every step appears as a ✓/✗ line you can open. GPU work, exports and cancelling a job **wait for your approval** unless you turn on Autopilot.
- The default brain is **Qwen4** on your PC (`qwen4-35b-a3b@basalt`, through a local service on `127.0.0.1:1234` or the bundled Basalt runtime). Change it in **Settings → AI brain**.
- Chats are saved in `data\godo`; start a new chat, reopen an earlier one or delete it from the panel.
- More in the [GODO guide](docs/GODO.md).

### Skills

GODO reads skills before it writes prompts. **Settings → GODO's skills** installs a `.skill` / `.zip` file or a folder with a `SKILL.md`, and uninstalls skills to the Recycle Bin.
Three skills are installed by default:

- **director-skill-ingodvdoversion** (the director, version 0.1): from an idea or a script it reads the story and the reference pictures, sharpens the hook and the pacing, lays out scenes and clips with every spoken line written, lists missing pictures, writes clip prompts 3–5 at a time, gives an episode plan JSON the app imports, repairs failed takes, plans the cut on the Timeline and writes the publish pack.
- **ingodvdo-workflow:** how an agent works the app, from a new project to the export: the order of operations, which steps ask first, and the house rules.
- MiniMax's **h3-prompt-writing:** on first start the app downloads it from its [official repository](https://github.com/MiniMax-AI/MiniMax-H3/tree/main/skills/h3-prompt-writing) at a fixed commit and checks every file's SHA-256 first. The skill belongs to MiniMax, so it is not part of this repository or the installer.

The first two are INGODVDO's own and ship with the app (sources in `skills\`, `.skill` files in `resources\skills\` for use with other agents). An uninstalled default skill stays uninstalled; an installed one is updated with the app.

## Features

- **Projects and episodes:** theme, synopsis, aspect (16:9, 9:16, 1:1) and 480p/720p/1080p resolution; AI or offline episode drafts; JSON plan import.
- **Reference pictures:** a clip's character, prop and place pictures are tagged in its prompt (`<Picture N>` after each name) before it renders, so the look comes from the picture.
- **Clips:** grouped by scene, with previews, takes (one click shows any older take), reviews and the selected take.
- **Clips that join up:** each clip starts from the real last frame of the clip before it in the episode, across scenes too. Mark a clip **Hard cut** for a new place or a time jump.
- **Covers:** generate the project cover and each episode cover with GPT Image or Tela from the story, the main characters and your own instruction; Regen keeps the instruction, and every drawn cover stays as a version.
- **Versions:** pictures, takes, character voices, spoken lines, BGM and music keep numbered versions (v1, v2 …) under one name; the newest is in use, older ones open with one click. Voices and spoken lines can be renamed.
- **Standalone studio:** text to video, first/last frame, image/clip/audio references, shot splits and stills, with a live preview while rendering.
- **Text to H3prompt:** writes an H3 prompt from text in any language with the h3-prompt-writing skill installed in the app; dialogue and reference tags stay as written.
- **Tela tools:** FL2VA, Ref2VA, talking images, H3 Image, Long Take up to 5 minutes, FaceFix, RelayVSR ×2/×4, RefMod and INT4/NVFP4 conversion.
- **Model Standby:** AUTO / ON / OFF from the status strip on every page, with a running line of the models in memory and their VRAM/RAM; one click opens them all.
- **Models page:** what is loaded now (VRAM and RAM per model) and every model folder by kind, with buttons to open them.
- **Memory budget:** each clip is counted in tokens (picture size × length × references, plus sound) against your GPU's VRAM and RAM. The clip editor shows the meter; GODO warns and says what fits; left as is, the queue shortens the clip first (3–15 s), then lowers the resolution, and keeps the model.
- **Queue page:** read top to bottom: running now (steps and time) → needs you (plain reasons) → waiting (in order) → finished (with pictures), plus episode progress and GPUs.
- **Smart Audit:** a picture-reading AI (local Qwen4) scores every take part by part: file, picture, people, head count and positions, wardrobe, place, continuity from the previous shot, action and sound. For a clip with lines it also looks at frames taken while the voice plays, to check the mouth moves. Each part's weight is set in Settings.
- **Seed / take hunting:** on per episode; by default 3 renders over 2 takes. Seeds first; if none passes, the prompt is fixed from what Smart Audit found, and the best-scoring take waits for your call.
- **Lip-sync:** in a clip with lines, each speaker's Voice Master (a bound one, or one made from the character's notes) goes to H3 as a voice reference. H3 speaks the lines in that voice and makes the sound effects and the mouth movement together. For the exact cloned voice word for word, turn on "Lip-sync with the exact cloned voice" in Settings (lines are placed where the prompt puts them and only the spoken part is locked; H3 makes the sound effects outside it). The dub language is set when the project is created and can change.
- **Continuity notebook:** the AI writes tables of characters, scenes and clips (people, positions, wardrobe, lines, end state) into the project database; Smart Audit and lip-sync read it.
- **GPT Image:** with the Codex CLI signed in to a ChatGPT plan (the app finds `codex.exe` by itself), draw character, prop, place or keyframe references and four-view character sheets. References may have any background colour; a red ✕ removes one, a click enlarges it, and ☆ makes it the main reference.
- **Clip check, FaceFix and A/B:** dark, white or frozen frames · FaceFix follows the face through the clip, has Tela redraw it zoomed in from the clip's first picture reference and pastes it back softly (the face detector ships with the app; credits in THIRD_PARTY_NOTICES), with Tela's own face fix as the fallback, into a new take · A/B two takes on the screen, either side chosen, sound from the side you pick.
- **Sound library:** shelves for character voices, BGM, music and effects fed by folders you keep (read only, never moved); play, search, pick several and add them to a project; make character voices and speak lines with VoxCPM2; Thai lines use Drama-3 Thai (Built with Fish Audio) once you install it from its official page and accept its terms (the app ships neither the model nor CUDA files); transcribe to SRT on the CPU with no Python: Thai with OpenThai2.1 ASR Edge (built on OpenThai2.1 ASR Edge by iApp Technology), timed on the sound or on your script, other languages with Whisper large-v3 ([Speech setup](docs/VOICE.md)).
- **Multi-track timeline:** trims, speed, layers, audio fades, subtitles and MP4 export.
- **Model library:** scans weights and shows their licenses; core downloads are SHA-256 checked.
- **White/blue and dark themes**, Thai and English.
- **CLI / headless:** scripts and external agents send JSON and share the desktop queue.

## Scripts and external agents

```powershell
'{"op":"board","episode":null}' | .\ingodvdo.exe --cli
'{"op":"godo","message":"What is in the render queue?"}' | .\ingodvdo.exe --cli
.\ingodvdo.exe --headless | ConvertFrom-Json
```

`--cli` reads one UTF-8 JSON object on stdin and writes JSON to stdout. See the [CLI guide](docs/CLI.en.md).

## Test results

Real Tela runs on an RTX 5090 and an RTX 5070 Ti: see [hardware results](docs/HARDWARE.md).

## Build from source

Install Rust, Trunk, the Tauri CLI, the MSVC build tools and WebView2 (timeline export needs an FFmpeg build with `-/filter_complex`).

```powershell
python -B tools/prepare_basalt.py
rustup target add wasm32-unknown-unknown
Push-Location ui; trunk build --release; Pop-Location
cargo test --workspace --locked
cargo tauri build -- --locked
```

The installer carries no runtimes: after copying the program it runs `ingodvdo.exe --setup-runtime`, which downloads them, each pinned by size and SHA-256 in `src-tauri/src/runtime_setup.rs`. See [docs/RELEASE.md](docs/RELEASE.md) step 5.

### Releasing (automatic version bump)

```powershell
.\tools\release.ps1
```

The script reads the commits since the last tag and picks the next version (`feat` → minor, `BREAKING CHANGE` or `!` → major, anything else → patch).
It updates Cargo, Tauri, the window title and LICENSE, builds the signed installer, writes `latest.json` and `SHA256SUMS.txt`,
and publishes a GitHub Release marked **Latest**, so installed apps update themselves. The signing key always stays outside the repository. See [Releasing](docs/RELEASE.md).

## License

INGODVDO is under the **[Business Source License 1.1](LICENSE)** with INGODSTUDIO's Additional Use Grant. The license summary for
personal use and for companies, in Thai and English, is at the top of [README.md](README.md#-ไลเซนส์--license--อ่านก่อนใช้--read-this-first).

- Free production use for making media, including client work and monetized content, while the Total Finances of you and your affiliates stay at or below **USD 100,000** a year.
- After the threshold is exceeded, 60 days of continued use, then a Commercial License.
- Operating or selling it as a commercial software product or service (SaaS, hosted API, white-label, reselling, embedding in a product sold to others) needs a Commercial License from the start, whatever your revenue.
- You may copy, modify, fork and redistribute under BSL 1.1; keep the LICENSE and do not present a fork as an official INGODSTUDIO release.
- Each version becomes **GPL-2.0-or-later** four years after its first public release.
- Tela, Basalt, models and other people's skills keep their own terms: see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and [component provenance](docs/PROVENANCE.md).

© 2026 [INGODSTUDIO](https://ingodstudio.com)
