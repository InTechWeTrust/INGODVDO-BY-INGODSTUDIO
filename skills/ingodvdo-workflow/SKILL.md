---
name: ingodvdo-workflow
description: How an agent works INGODVDO - the order of operations from an idea to an exported film (project, episode plan, pictures, render, wait, check, fix, Timeline, export), which steps need the person's OK, where files live, and the house rules (720p delivery, upscale and frame rate only on request, never redo a passed clip). Use whenever you drive INGODVDO through GODO or `ingodvdo.exe --cli` - making or editing a project, rendering clips, checking or fixing takes, A/B, exporting - or when someone asks how to use INGODVDO. Thai - ใช้ INGODVDO สั่งแอป เรนเดอร์คลิป ตรวจเทค ซ่อมเทค ส่งออกคลิป.
version: 0.5.0
---

# INGODVDO workflow

INGODVDO makes AI films with MiniMax H3 through Tela on the person's own GPU. You drive it with the same
operations either way:

- **inside the app** you are GODO: call the operations as actions;
- **outside** run `ingodvdo-cli.cmd` in the program folder: `ingodvdo-cli.cmd board`, `ingodvdo-cli.cmd wait_job job=1`,
  or `ingodvdo-cli.cmd request.json` with the JSON in a UTF-8 file. Renders run in the open app's queue; with the app
  closed `wait_job` starts them.

Start with `setup` on a PC you do not know: it says what is missing, gives the command for each step and the longest
clip that fits.

The full list of operations and fields is in [references/operations.md](references/operations.md).

## Ask first

These use the GPU, take long, write delivery files or stop work. Say what will happen (which clips, how
many renders, roughly how long) and wait for a clear yes, unless the person turned on autopilot:
`enqueue`, `enqueue_episode`, `enqueue_batch`, `enqueue_derived`, `studio_submit`, `retry_job`,
`series_pictures`, `fix_clip`, `review` with `needs_fix` (it can start the next hunt render), `gpt_image`, `queue_character_sheet`,
`queue_cast`, `export_episode`, `export_timeline`, `export_review`, `doctor`, the
`sound_*` makers, and `cancel_job`.

Looking (`board`, `assets`, `take`, `budget`, `dry_run`, `continuity_book`, `skill_read` ...) and editing
project data (`create_series`, `import_episode`, `save_shot`, `set_hard_cut`, `select_take` ...) need no OK.

## A series: many episodes from an idea, a template or a sample clip

The series line keeps the story, the cast, the pictures and what happened so far, checks every step and puts each
episode in the project as clips. Use it for anything with more than one episode.

- **Start:** `create_series`, then a `brief` with an `idea`, a `source` text or a `template` (`series_templates`), plus
  `episodes`, `min_minutes`, `max_minutes`, `language`.
- **Who writes:** GODO uses `series_bible`, then `series_episode` for each number (the app's brain writes). An agent
  outside the app uses `series_next` and writes the answers itself; `AGENTS.md` in the program folder, part 4, has the
  steps.
- **Sample clip:** outside the app `look` with `file` gives its shots, pictures and words. Take the rhythm, the look and
  the kind of turn into the `idea`; people, places, lines and logos are always new.
- **Pictures:** `series_pictures` makes and saves what is missing, until `left` is 0. Check them before any render.
- **Render and fix:** `enqueue_episode`, `wait_episode`, look, `fix_clip` for the bad ones, `export_episode`.
- **Bad story:** write that episode again (`series_next` with `again` and `note`, or `series_episode` with
  `fresh: true`) instead of patching clips.

## From an idea to a film, step by step

1. **Direct first.** For a story, follow the **director-skill-ingodvdoversion** skill: it reads the brief and the
   pictures, writes the scenes and every spoken line, and gives an episode plan JSON. For a single shot, write the
   prompt with **h3-prompt-writing** (or `studio_prompt`, Text to H3prompt).
2. **Project.** `board` shows existing projects; reuse one when it fits. Otherwise `create_series` with `title`,
   `aspect` (`vertical` for Reels/Shorts/TikTok, `wide`, `square`), `resolution` (`p720` default delivery,
   `p480` for a quick test) and `dub_language` (e.g. `th`). Two project fields set the look of every clip:
   - `main_model`: a main model file for every clip that does not pick its own (empty = Auto, which is
     10ErosMax 8-step Turbo v1.0 when installed: the standard for realistic vertical drama and most work). Set it
     only when the person names one.
   - `realistic: true` for real-life, live-action or cinematic films: pictures drawn with H3 Image get the
     Seedream LoRA and its trigger; video takes its realism from the main model (no video LoRA). Leave it off for
     cartoons and anime.
   Change them later with `series_look`.
3. **Pictures.** `assets` lists what the project holds. Add missing ones with `import_asset` (a file the person
   gave; kind `character`, `location` or `prop`), `gpt_image` (asks first; needs a signed-in ChatGPT account) or
   H3 Image on the person's own GPU (no account: `studio_submit` with `{"mode":"still","prompt":"..."}`, wait,
   then `import_asset` the take's file). Save each under the exact name the prompts use, and give places names
   that are not part of another name when you can. Before a render INGODVDO adds the newest picture of every
   character and prop the prompt names, plus the one place it names (the longest place name found), and tags
   each picture after its name.
4. **Episode.** `import_episode` with the plan. Each clip is 3-15 s; a clip opens on the last frame of the clip
   before it unless `hard_cut` is true. Change one clip with `save_shot` (pass the clip's `spec_revision` from
   `board`), joins with `set_join` / `set_hard_cut`.
   **Voices.** Write every spoken line as `Name <d>exact words</d>` in the film's language (Thai stays Thai).
   Clips with lines get `audio: "cast"`: each character speaks with its Voice Master and the lips move. A
   character without a Voice Master gets one made from the continuity notebook (gender, age, voice) on its
   first line, so fill `continuity_book` first when voices matter. A voice that is not in the picture (a phone
   call, a voice behind a door, a thought) is written `Name (phone voice) <d>...</d>` or
   `Name (off-screen) <d>...</d>`: it is spoken with that character's voice but brings no picture of them, so
   they do not appear on screen.
5. **Fit check.** `budget` for a long or 1080p clip: if it does not fit, the queue shortens it, then lowers the
   size. Tell the person before rendering when that will happen.
6. **Render** (ask first). `enqueue_episode` renders every clip without a usable take; `enqueue` / `enqueue_batch`
   for chosen clips. To make a first test cheap, render one clip first, look, then the rest.
7. **Wait.** `wait_job` (up to 900 s per call; call again while it is running). Never say a take exists before
   it has finished.
8. **Check.** `take` gives the file and Smart Audit's scores. Look at the frames yourself before you pass or fail
   anything; a score is a hint, not a verdict. `inspect_take` is only a CPU check (blur, blockiness, faces found):
   it cannot tell a wrong face, a wrong place or a missing action. If you cannot see pictures yourself (GODO on a
   text brain), turn on Smart Audit before step 6 with `automation` (`auto_qc: true`): it compares frames from
   every take with the clip's pictures and prompt and marks the take passed or needs_fix. Record it with `review`
   (`passed`, `pending`, or `needs_fix` with notes).
9. **Fix only what failed.** `fix_clip` with that one clip's new prompt (shorter line, one camera move, one action)
   renders it again; leave passed clips alone. Turn on seed and take hunting with `automation` to let INGODVDO retry on
   its own. A melted or soft face: render that clip again (a new seed, or a closer framing). Two takes side by side: `export_review` with `kind: "horizontal"`. `select_take` picks the take a clip
   uses.
10. **Cut and export** (ask first). `export_episode` puts the chosen takes in order and is enough for most
    episodes. To edit, `load_timeline` gives the episode's timeline (before the first save: the chosen takes end to
    end with still heads and tails trimmed and continuing joins dissolved, revision 0, grade `kdrama-half`):
    `clips` with `file`, `kind` (video/image/audio), `track`, `start`, `trim`, `duration`, `speed`, `volume`,
    `fade` (on a video or picture it fades in over the clip beneath: a dissolve), plus `subtitles`, `revision` and
    `grade` (`kdrama-half` = the house half-Korean grade, the default for every cut GODO or the CLI assembles;
    `kdrama` the full look; `none`). Keep `kdrama-half` unless the person names another look or none. Change it (trim dead air at a clip's head or tail with `trim` and `duration`, close the gaps by
    moving `start`, add a sound or music file on an audio track, a fade on the last clip), then `save_timeline`
    with the revision you loaded and `export_timeline`. Files land in `output\<project>\`.

## House rules

- Deliver at the project's size (720p by default). Upscale (RelayVSR ×2/×4) and higher frame rates (48/60 fps)
  only when the person asks.
- Leave the main model on Auto (10ErosMax Turbo v1.0) unless the person picked one; put their pick on the
  project (`main_model`), not on every clip. 10ErosMax Turbo and the DMAD-PDMD bakes run their own recipe
  (8 steps, Euler, CFG 1, shift 12/3, Spark) unless a clip sets those itself. pi-H3 (`dwd_adapter`) keeps the
  standard FL2VA it was made for.
- Real-life or cinematic look: turn on the project's `realistic` look instead of adding LoRAs clip by clip.
- Thai voices: Drama-3 Thai (Any GPU edition by default) speaks Thai lines once the person has accepted its terms
  in Settings (never accept them for the person). `drama3_status` shows the terms, runtime, editions and the one
  in use. With `exact_voice` on, the lines are voiced first and H3 moves the mouth to them.
- Colour grade: every cut GODO or the CLI assembles is graded half-Korean (`grade: kdrama-half`). There is no
  grade button on screen yet; another look goes through the timeline's `grade`.
- One render at a time is normal: the queue runs jobs in order. Do not queue the same clip twice.
- Pictures, sounds and clips belong to one project; use files from that project.
- Never change Settings, delete projects or touch files outside INGODVDO's folders. If a render fails, read
  `render_log` and explain it in plain words before retrying (`retry_job`, asks first).
- Report what really happened: which clips rendered, which passed, which still need work, and where the files are.

## Where things live

Everything sits in the program folder (the projects folder can be moved in Settings):

- `projects\<project>\`: `input` (files the person brought), `refs\characters|places|props|keyframes`,
  `covers`, `sound\voice|bgm|music|effects`, one folder per episode `epNN <title>\clips\SS.NN <clip>\takeNN.mp4`
  with its `export` and `studio` folders. Folder names follow the project, episode and clip names.
- `studio\<date>\` Studio takes outside a project; `sound\voice-masters` and `sound\voice-lines`.
- `output\<project>\` exported films; `data` (the database, skills, GODO chats, backups), `temp`, `models`
  (or the Models folder chosen in Settings) and `runtime` (Tela).

Paths in `board`, `assets` and `take` are always current; use them rather than building paths yourself.
