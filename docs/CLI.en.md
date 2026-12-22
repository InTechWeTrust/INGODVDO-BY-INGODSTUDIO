# INGODVDO CLI

[ภาษาไทย](CLI.md) · [INGODSTUDIO](https://ingodstudio.com)

`ingodvdo.exe --cli` reads one UTF-8 JSON object from stdin and produces one JSON value on stdout. Errors go to stderr with a nonzero exit code. `--headless` drains all ready jobs using the same SQLite queue as the desktop. An existing worker returns `queue_busy`, exit code 3. Headless exit 0 means the queue drained or stopped; inspect each job and the returned `drain` counts for success.

The program folder also holds `ingodvdo-cli.cmd`, which waits for the answer by itself: `ingodvdo-cli.cmd setup`, `ingodvdo-cli.cmd wait_job job=1` (simple fields as `name=value`), or `ingodvdo-cli.cmd temp\request.json` for anything with text (write the JSON to a UTF-8 file first; PowerShell drops the quotes of JSON on a command line). `AGENTS.md` beside it is the guide the app writes for outside agents (OpenCode, Codex, Claude) at every install and start.

The desktop and CLI keep project data in `data` inside the program folder (for example `D:\Programs\INGODVDO-INGODSTUDIO\data` when the app sits in `...\app`); when that folder is read-only they use `%LOCALAPPDATA%\com.ingodstudio.ingodvdo`. Set `INGODVDO_DATA` to an absolute path for an isolated workspace. Blank `settings.input_folder` and `settings.export_folder` use `input` and `output` under the main program folder (the folder that holds `app`), or under `INGODVDO_DATA` when set. `runtime_status.temp_folder` reports the resolved Temp.

```powershell
$OutputEncoding = [System.Text.UTF8Encoding]::new($false)
'{"op":"studio_submit","title":"Test take","spec":{"prompt":"Clouds cross a quiet lake","seconds":3}}' | .\ingodvdo.exe --cli
.\ingodvdo.exe --headless | ConvertFrom-Json
'{"op":"studio_recent"}' | .\ingodvdo.exe --cli
```

| Operation | Fields and result |
|---|---|
| `setup` | What this PC still needs before the first render: `ready`, `next`, `steps` (each open one has `run`, the command that fixes it) and `can_make`, the longest clip that fits. Downloaded model files are put in place. |
| `tune` | `to`: `lighter` (default) or `auto`. For a PC that freezes while it renders: works out a VRAM/RAM budget one step lighter for this PC, saves it, and answers with the old and new values and the longest clip that still fits. `auto` goes back to automatic. |
| `workspace`, `runtime_status`, `doctor`, `get_settings` | Workspace location, device and engine status, Tela diagnostics (runs Tela on the GPU for about a minute) or settings. |
| `save_settings` | Full `settings` object. Read existing settings before modifying. |
| `board`, `assets` | Optional `episode` for board; `series` for assets. |
| `create_series` | `title`; optional `description`, `theme`, `aspect` (`wide`, `vertical`, `square`), `resolution` (`p480`, `p720`, `p1080`), `dub_language` (such as `th`). Same values as the app's new-project form. Returns an ID. |
| `add_episode`, `add_scene`, `add_shot` | `title`, parent ID; `add_shot` accepts `spec` and `hard_cut`. A new clip starts from the last frame of the clip before it in the episode (across scenes too) unless `hard_cut` is `true`; the first clip of an episode always starts fresh. `add_shot` and `save_shot` always use the project's render size, whatever `width`/`height` the `spec` carries. Returns an ID. |
| `set_hard_cut` | `shot`, `hard_cut`. `true`: the clip starts a fresh picture. `false`: it continues from the last frame of the clip before it. The next render follows the new setting. |
| `budget` | `shot`, or `spec` with `series`. The memory budget of one clip in tokens (picture size × length × references, plus sound) against the GPU's VRAM and the machine's RAM, with `fits` and `advice` (the longest length and the size that fit). When left as is, the queue shortens an over-budget clip first (3–15 s), then lowers the resolution; the model is kept. |
| `series_aspect`, `move_episode`, `move_scene`, `scene_visibility` | Update by ID. Aspects `wide`, `vertical`, `square`; existing `scope` is readable. |
| `import_episode`, `save_shot`, `import_asset` | A `series` and `plan`; a `shot`, `spec` and `revision` (the clip's `spec_revision` from `board`, so an edit made meanwhile is never overwritten); or a `series`, `title`, `kind` (`character`, `location`, `prop`, `keyframe`, `media`) and absolute `file`. Character and prop pictures may have any background colour. |
| `studio_submit`, `studio_recent`, `studio_import_take` | `spec` for new jobs, optional `episode` and `title`; import accepts a previously rendered INGODVDO MP4/PNG in `file`. |
| `delete_item` | `kind` (`take`, `clip`, `episode`, `film`, `asset`) and `id`. Deletes as the app's delete button does: deleting a take removes its studio job too; files are parked for recovery (`recovery_path`). |
| `enqueue`, `enqueue_episode`, `enqueue_batch`, `enqueue_derived` | Queue a shot, selected `shots`, or a derivative from an existing `take` (`mode` `relay_vsr`). `enqueue_episode` answers `queued` (how many) and `do` (what next), and names every episode's id when the id is wrong; it renders every clip without a usable take: none chosen, out of date, or reviewed as needs fix; takes waiting for review are left alone. `run` is the CLI equivalent of `--headless`. |
| `render_log`, `cancel_job`, `retry_job` | `job`. |
| `wait_job` | `job`, `max_seconds` (optional, up to 900): waits until the render finishes and returns its state and take; call again while `finished` is false. |
| `skills_list`, `skill_read` | none; `name` and optional `file`: the installed skills and their text. |
| `take`, `select_take`, `review`, `automation` | Take details, select by `shot`/`take`, review with `verdict` and `notes`, or set Smart Audit (`auto_qc`) and seed/take hunting (`repair`, optional `seeds` and `takes`, default 3 and 2) for an `episode`. |
| `save_timeline`, `load_timeline`, `export_timeline`, `export_episode` | `episode`; pass `timeline` or `subtitles` text where applicable. Save requires the current `timeline.revision`. |
| `godo` | `message` (what to ask GODO), optional `session` (continue a chat), `approve` (`true`/`false` for a step waiting for permission), optional `autopilot`. Returns the chat: `session`, the steps taken, the answer and any step waiting for approval ([GODO guide](GODO.md)). |
| `scan_models`, `quantize_model` | Inventory with license details and each model's download page (files dropped at the top of the Models folder are moved into place first; the app downloads no model); `model` and `format` (`int4` or `nvfp4`) for conversion. |
| `read_render_file`, `studio_prompt` | Saved Tela settings from `file`; Text to H3prompt from `idea` and optional `seconds`, `still`, returning `prompt` and `skill` (the skill really followed, `h3-prompt-writing` for video when installed, or `null` for basic rules). |
| `continuity_book`, `continuity_build` | `series`; or `episode`. The project's continuity notebook (characters, scenes, clips), or have the brain write or refresh one episode's rows. |
| `codex_account`, `codex_models`, `codex_connect`, `codex_logout` | No fields. The ChatGPT connection (`signed_in`, `email`, `plan`); the models the account may use with their efforts; connect with a one-time code (the link and code are printed on stderr and OpenAI's page opens; returns once you have entered it); sign out. The sign-in is the app's own (`data\codex`), apart from your Codex CLI. |
| `gpt_image` | `series`, `kind` (`character`, `prop`, `location`, `keyframe`), `title`; optional `description`, `shape` (`portrait`, `landscape`, `square`), `references`. Draws a reference picture with GPT Image through the ChatGPT account connected in the app (gpt-image-2, the plan's image allowance; no Codex CLI) and adds it to the project. |
| `sound_models` | No fields. One row per sound model (ASR, TTS, Audio): `path`, where it was found (`setting`, `env` or `models`), `ready`, and every place looked at. |
| `drama3_status` | No fields. Drama-3 Thai: whether its terms are accepted, the runtime, the editions on disk, the edition it speaks with, `ready` and `problem`. |
| `sound_model_adopt` | `model` (`stems`), `file`. Checks the file's size and SHA-256, then copies it into `Models\Audio`. |
| `sound_transcribe` | ASR. `file`, optional `language` (such as `th`, `en`, or `auto`). Returns `text`, `language` and the SRT path `subtitle`. |
| `sound_voices`, `sound_voice_create`, `sound_voice_speak` | TTS. List Voice Masters; create with `name`, voice `style`, sample `text`; speak with `master` ID and new `text`. `device` defaults to `cpu`, optional `cuda`. |
| `sound_separate` | Audio. `series` and either `take` or `file`. Splits it into Speech, Music and SFX tracks saved in the project. |

The older names `speech_transcribe`, `voice_masters`, `voice_create_master` and `voice_clone` still work.

Configure `settings.speech` as described in [Speech setup](VOICE.md). All image and video rendering uses Tela through lsplug. See [`RenderSpec`](../crates/contracts/src/lib.rs) and [`RenderOptions`](../crates/contracts/src/render.rs) for the complete fields. `vram_gib` and `ram_gib` are optional Tela planner budgets. Imported references and timeline media must belong to the selected series.

## CPU planning and review

Send `{"op":"dry_run","total_mib":8192,"budget":{"mode":"compact"},"model_standby":"auto","spec":{"prompt":"Morning mist","seconds":3}}` over stdin with `--cli`. The planner uses the supplied memory size without opening the workspace, querying devices or launching processes. An optional absolute `binary` path enables official bundle validation. Media, model availability and real memory consumption are outside this check.

Use `model_standby` values `on`, `off` or `auto`. The queue applies the saved mode at dispatch. The live preview (`options.live_preview`) is on by default, so `auto` renders one-shot to show it, while `on` keeps the model loaded and skips the preview; send `"live_preview":false` to turn it off. Use `inspect_take` with a take ID for CPU frame inspection, or `studio_prompt` with `offline:true` to format a prompt locally without a model.

## Preview text provider settings without opening a profile or calling a model

```json
{"op":"brain_plan","brain":{"provider":"subscription","model":"gpt-6.2-sol","effort":"high"}}
```

```json
{"op":"brain_plan","brain":{"provider":"local","managed_basalt":true}}
```

## Episode, cast and wardrobe planning

The two examples below open no profile and invoke no model. Other project commands use the app's data or the `INGODVDO_DATA` profile.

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
| `preview_wardrobe` / `set_scene_wardrobe` | `series`, `scene`, `outfits` · when saving, pass `expected` (the outfits now saved) and `reviewed` (what `preview_wardrobe` returned) |
| `create_control_map` | `request` with project `series` or `episode`, managed `source`, and `map` e.g. `{"kind":"edges","threshold":18}` |
| `export_review` | `request` with `primary` take ID, `kind` (`slow`, `smooth`, `horizontal`, `vertical`), `secondary` for comparisons, optional `audio` take ID |

## Series line

Give a goal, an idea or an existing novel or script, and the app writes a series with the number of episodes and the length range you set, using the app's brain (the ChatGPT sign-in of the app is recommended, e.g. `gpt-6-luna` at high). Every step is checked; an answer that fails goes back with the reasons, up to 3 times.

1. **Bible**: characters (with their other looks, such as a child self), places with fixed layouts, props, every episode's beat, and prompts for pictures the project does not have yet.
2. **Script**: scenes, clips of 3–15 s, shot size, camera, action, spoken lines, sound and where everyone ends.
3. **Story edit**: a story editor reads the whole episode and fixes props that jump hands, clips in the wrong place, slow or repeated beats, facts left on screens and stiff lines.
4. **Clip prompts** (English, with spoken lines in the story's language inside `<d>`), then the **episode is imported** into the project.
5. **Memory**: the story so far, where everyone is, who holds what and what is still open, for the next episode.

```json
{"op":"series_run","series":2,"brief":{"idea":"A night rider gets a delivery to the same house every night at 3 a.m.","episodes":3,"min_minutes":2,"max_minutes":3,"film_language":""}}
```

| Operation | JSON fields |
|---|---|
| `series_bible` | `series`, `brief` · step 1 only |
| `series_episode` | `series`, `number`, `import` (default `true`), `fresh` · steps 2–5 of one episode; episode n needs the memory of episode n-1. A kept `script.json` / `prompts.json` (hand edits too) is used again once it passes the checks, and the same plan is not imported twice; `fresh: true` writes everything again |
| `series_run` | `series`, `brief`, `import` · the bible, then every episode |
| `series_status` | `series` · how far it has got, the `episode` id of each written episode, and how many pictures are still missing |
| `series_templates` | `category` (`drama`, `comic`, `mv`, `ad`, `game`, `pet`, `talking`, `other`), `query` (words), `id` (one template in full), all optional · the 217 built-in series templates; see the app's Story templates page or [SERIES-TEMPLATES.md](SERIES-TEMPLATES.md) |
| `series_next` | `series`, `brief` (starts a new story), `again` (an episode to write anew), `note` (what to change) · an agent outside the app writes instead of the app's brain, one step per call. The answer names a `task_file` to read and an `answer_file` to write JSON to; call it again after that. What fails the checks comes back in `problems` |
| `series_pictures` | `series`, `again` (names to redo), `max_seconds` · make the missing pictures of people, places and props on this PC and save them under their names; call it until `left` is 0. Uses H3 Image when installed, else the video model |
| `wait_episode` | `episode`, `max_seconds` · follow an episode's renders: state, take and file of every clip |
| `look` | `take` or `file`, `from` · a clip as contact sheets with the time of every frame; for a sample file also its cuts, and its words when a speech-to-text model is installed |
| `fix_clip` | `clip`, `prompt`, `seconds`, `why` · make a bad clip again with a new prompt or length, or another try of the same prompt |

`brief`: `goal`, `idea`, `source` (text) or `source_file` (a UTF-8 text file), `episodes` (1–30), `min_minutes`, `max_minutes` (e.g. 2 and 3), `language` (blank = Thai), `film_language` (an installed film-language skill, or blank), `template` (a series template id; its episodes and length fill what you leave at zero). At least one of goal, idea, source or template is needed. The frame shape comes from the project; saved character, place and prop pictures are used by their names.

Every step is kept as JSON in `projects\<project>\series\` (`brief.json`, `bible.json`, `pictures.json`, `ep01\draft.json`, `review.json`, `script.json`, `prompts.json`, `plan.json`, `memory.json`): edit them and run the next episode. Progress goes to stderr.
