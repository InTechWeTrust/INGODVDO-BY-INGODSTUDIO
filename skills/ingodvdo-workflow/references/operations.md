# INGODVDO operations

The same operations work as GODO actions and through `ingodvdo.exe --cli` (one JSON object on stdin:
`{"op":"<name>", ...fields}`). Ids come from `board`, `assets` and earlier results. Fields with `?` are optional.

| op | fields | what it does | gate |
| --- | --- | --- | --- |
| `continuity_book` | series | The project's continuity notebook: characters (gender, age, look, wardrobe, voice), scenes (place, time, light) and each clip's people, positions, wardrobe, lines and end state. | look |
| `board` | episode? | Projects, episodes, the scenes and clips of one episode, the render queue and episode reports. | look |
| `assets` | series | Characters, places, props and keyframes saved in a project. | look |
| `take` | take | One rendered take: file, spec, review state. | look |
| `studio_recent` | episode? | Recent Studio takes. | look |
| `render_log` | job | The Tela log of a render job, for explaining failures. | look |
| `setup` | - | What this PC still needs before it can render, in order, each with the command that fixes it, and the longest clip that fits. | look |
| `runtime_status` | - | GPU, RAM, Tela and FFmpeg status. | look |
| `budget` | shot / spec, series? | The memory budget of a clip in tokens: fits or not, the longest length that fits at its size (max_seconds), what the queue would render (fitted: seconds, width, height) and advice. | look |
| `doctor` | - | Tela diagnostics. Runs Tela on the GPU for up to a minute and unloads models held in standby. | **ask first** |
| `scan_models` | - | Model files found, with their licenses. | look |
| `sound_models` | - | Sound models by kind (ASR, TTS, Audio): where each was found and whether it is ready. | look |
| `sound_voices` | - | Saved Voice Masters. | look |
| `load_timeline` | episode | The edit timeline of an episode. | look |
| `sheet_plan` | series, character, notes? | Preview the character-sheet render for a character. | look |
| `inspect_take` | take | CPU visual check of a take (faces, blur, blockiness). | look |
| `dry_run` | spec, total_mib, budget? | Plan a render on paper: memory and settings, no GPU. Uses only the values you pass, not saved Settings. | look |
| `studio_prompt` | idea, seconds?, still?, offline? | Text to H3prompt: write an H3 video prompt from an idea. Returns prompt and skill: the skill it really followed (h3-prompt-writing when installed and the prompt is for video), or null for basic rules. offline:true lays it out by rules only. | look |
| `wait_job` | job, max_seconds? | Wait until a queued render finishes (up to 900 s per call) and report its state and take. | look |
| `wait_episode` | episode, max_seconds? | Follow an episode's renders until none is left (up to 900 s per call): each clip's state, take and file, and what to do next. | look |
| `series_templates` | category? (drama/comic/mv/ad/game/pet/talking/other), query?, id? | The 217 built-in series templates: ready starting points for a brief. With id: everything one template holds. | look |
| `series_status` | series | How far a project's series is: its story, episodes and pictures still to make. | look |
| `skills_list` | - | Installed skills with their descriptions. | look |
| `skill_read` | name, file? | Read an installed skill (SKILL.md, or a file under it such as references/base-en.txt). | look |
| `create_series` | title, description?, theme?, aspect? (wide/vertical/square), resolution? (p480/p720/p1080), dub_language?, main_model?, realistic? | Create a project. Returns its id. `main_model` is a main model file for every clip (empty = Auto); `realistic: true` gives every clip the realism LoRA and H3 Image pictures the photoreal still LoRA. | edit |
| `series_look` | series, main_model?, realistic? | Change a project's main model and realistic look; the next renders use them. | edit |
| `series_aspect` | series, aspect | Set a project's aspect: wide, vertical or square. | edit |
| `add_episode` | series, title | Add an episode. Returns its id. | edit |
| `add_scene` | episode, title, description? | Add a scene to an episode. Returns its id. | edit |
| `add_shot` | scene, title, spec, hard_cut? | Add a clip with a render spec. Returns its id. Every clip renders at the project's size; width and height are set for you. It starts from the last frame of the clip before it in the episode unless hard_cut is true. | edit |
| `set_hard_cut` | shot, hard_cut | Make a clip a hard cut (it starts fresh) or let it continue from the last frame of the clip before it. | edit |
| `set_join` | shot, join | How a clip joins the one before it: hard_cut (starts fresh) or last_frame (opens on the previous clip's last frame). | edit |
| `save_shot` | shot, spec, revision | Replace a clip's render spec. revision is the clip's spec_revision from board; editing a clip whose render is queued stops that render. | edit |
| `continuity_build` | episode | Have the brain write or refresh the continuity notebook rows of one episode. | edit |
| `import_episode` | series, plan {title, synopsis?, scenes: [{title, shots: [{title, prompt, seconds, hard_cut?}]}]}, cue_audio? | Add a whole planned episode (scenes and clips) at once, sized to the project. It makes the episode itself: do not call `add_episode` first. Clips with lines or sound cues get sound (cue_audio, default true); lines lip-sync. | edit |
| `series_bible` | series, brief {goal?, idea?, source?, template?, episodes, min_minutes, max_minutes, language?, film_language?} | Write the story of a whole series from an idea, a text or a template: people, places, props, look and every episode. Saved in the project's series folder. Takes minutes. | edit |
| `series_episode` | series, number, fresh? | Write one episode of the series: script, story edit, clip prompts, then into the project as clips. fresh: true writes it again. | edit |
| `offline_episode` | title, text, cast, pace, link | Turn a written script into an episode plan without a model. | look |
| `move_scene` | scene, toward_start | Reorder a scene. | edit |
| `move_shot` | shot, scene, index | Move a clip to place index (0 = first) of a scene in the same episode; continuing clips then follow the clip before them. | edit |
| `scene_visibility` | scene, hidden, skipped | Hide or skip a scene. | edit |
| `select_take` | shot, take | Choose which take a clip uses. | edit |
| `review` | take, verdict, notes? | Record a review: verdict passed, needs_fix or pending. needs_fix starts the next hunt render when the episode's hunt is on, so it asks first. | edit |
| `automation` | episode, auto_qc, repair, seeds?, takes? | Smart Audit (auto_qc) and seed/take hunting (repair) on or off for an episode; seeds = most renders, takes = most prompt versions (default 3 and 2). | edit |
| `import_asset` | series, title, kind, file | Copy a reference file into a project (kind: character, location, prop, keyframe; media for other files). Any background colour is fine. | edit |
| `save_timeline` | episode, timeline | Save an edited timeline (needs the current revision). | edit |
| `propose_shot_edits` | episode, shots, instruction | Draft changes to several clips from one instruction. | look |
| `apply_shot_edits` | episode, draft | Save a reviewed draft from propose_shot_edits. | edit |
| `preview_wardrobe` | series, scene, outfits | Preview scene outfits. | look |
| `set_scene_wardrobe` | series, scene, expected, outfits, reviewed | Save scene outfits. reviewed is exactly what preview_wardrobe returned for these outfits. | edit |
| `enqueue` | shot | Render one clip with Tela. | **ask first** |
| `enqueue_episode` | episode | Render every clip of an episode without a usable take: none chosen, out of date, or marked needs_fix. Takes waiting for review are left alone; review them first. | **ask first** |
| `series_pictures` | series, again? [names], max_seconds? | Make the pictures of the people, places and props the series still needs on this PC and save them under their names. Run again until left is 0. again redoes the named ones. | **ask first** |
| `fix_clip` | clip, prompt?, seconds?, why? | Make a bad clip again: marks its take, changes the prompt or length when given (else the same prompt with a new seed) and queues the render. Returns the job. | **ask first** |
| `enqueue_batch` | episode, shots, upscale? | Render chosen clips. | **ask first** |
| `enqueue_derived` | take, mode, mask? | Make a derived take: relay_vsr (upscale). | **ask first** |
| `gpt_image` | series, kind (character/prop/location/keyframe), title, description?, shape? (portrait/landscape/square), references? | Draw a reference picture with GPT Image through the signed-in ChatGPT subscription and add it to the project. | **ask first** |
| `studio_submit` | spec, episode?, title? | Render a one-off Studio take; it needs no project. Give `spec.width` and `spec.height`: 720 x 1280 vertical, 1280 x 720 wide (left out: the shape of the episode's project). Sound is made unless `spec.audio` is `silent`. With `"mode":"still"` it draws one picture with H3 Image on the GPU (no account needed); `"mode":"edit_still"` edits the picture in `references`. | **ask first** |
| `queue_character_sheet` | series, character, episode, notes? | Render a four-view character sheet. | **ask first** |
| `queue_cast` | episode, spec, roles, batch | Render a character swap from a guide video. | **ask first** |
| `retry_job` | job | Queue a failed render again. | **ask first** |
| `export_episode` | episode, subtitles? | Join the chosen takes into one video file (episode `export` folder and `output\\<project>`); answers `file` and `accepted_without_review`. Clips nobody has judged are accepted by the order; a clip that is missing, out of date or marked `needs_fix` stops it and is named. `subtitles` is SRT text to embed; leave it out for none. | **ask first** |
| `export_timeline` | episode, timeline | Export an edited timeline. | **ask first** |
| `export_review` | request {primary, kind: horizontal/vertical/slow/smooth, secondary?, audio?} | Export a review video: side by side (horizontal or vertical, secondary = a second take id), slow motion or smooth; audio = take id whose sound to keep. | **ask first** |
| `create_control_map` | request {series, episode?, source, map: {kind: edges, threshold} or {kind: pose}} | Make an edge or pose control map on the CPU. Pose maps need the pose model installed in Settings. | **ask first** |
| `sound_voice_create` | name, style, text, device? | Design a synthetic Voice Master (TTS). | **ask first** |
| `sound_voice_speak` | master, text, device? | Speak new text with a Voice Master (TTS). | **ask first** |
| `sound_transcribe` | file, language? | Transcribe audio or video to text and SRT (ASR). | **ask first** |
| `sound_separate` | series, take? or file? | Split a take or file into speech, music and SFX tracks (Audio model). | **ask first** |
| `sound_model_adopt` | model (stems), file | Check a picked model file by SHA-256 and copy it into Models\\Audio. | edit |
| `cancel_job` | job | Cancel a queued or running render. | **ask first** |

Only outside GODO, for an agent that can write files and see pictures:

| op | fields | what it does | gate |
| --- | --- | --- | --- |
| `series_next` | series, brief?, again?, note? | The series line with you as the writer, one step per call. It names a task_file; write your JSON to answer_file and call it again. brief starts a new story, again rewrites one episode, note is what the person wants changed. | edit |
| `look` | take? or file?, from? | A clip as contact sheets (JPG) with the time of every frame. For a sample clip the person brought: also its cuts and its spoken words. | look |

Outside GODO the CLI also has `workspace`, `get_settings`, `runtime_status`, `run` (same as `--headless`),
`studio_recent`, `studio_import_take` and the sound operations; see the app's docs/CLI.en.md.

## A render spec in short

`{"mode":"text_video","prompt":"...","seconds":6,"audio":"generate","references":["hero.png"]}`
- `mode`: `text_video` (default), `image_video`, `first_last`, `reference`, `talking_image`, `character_swap`, `long_video`, `still`, `edit_still`, `remake`, `inpaint`; `relay_vsr` is made from a take with `enqueue_derived`.
- `audio`: `silent`, `generate` (H3 makes the sound), `cast` (Voice Masters speak the `<d>` lines with lip-sync), `guide`, `external`.
- Spoken lines: `Name <d>words</d>`; a voice not in the picture: `Name (phone voice) <d>words</d>` or `Name (off-screen) <d>words</d>`.
- Width and height follow the project; leave them out. `options.model` picks a main model file; leave it out for Auto.
- Read an existing clip's `spec` from `board` and change only what you need.
