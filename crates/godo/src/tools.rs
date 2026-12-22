// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
//! What GODO may ask the app to do. Names match the `ingodvdo.exe --cli` operations, so a step
//! GODO writes is the same JSON a person could pipe into the CLI. Three tools live in GODO only:
//! `wait_job`, `skills_list` and `skill_read`.

/// How much a step costs the person if it goes wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// Reads only.
    Look,
    /// Writes project data that the person can edit back.
    Edit,
    /// Uses the GPU or long CPU work, downloads, or writes files outside the project.
    Spend,
    /// Stops or discards work.
    Undo,
}

impl Gate {
    /// Steps the person approves first unless GODO's autopilot is on.
    pub fn needs_approval(self) -> bool {
        matches!(self, Gate::Spend | Gate::Undo)
    }

    fn tag(self) -> &'static str {
        match self {
            Gate::Look => "read",
            Gate::Edit => "edit",
            Gate::Spend => "asks first: GPU/heavy",
            Gate::Undo => "asks first: stops work",
        }
    }
}

pub struct Tool {
    pub op: &'static str,
    pub args: &'static str,
    pub about: &'static str,
    pub gate: Gate,
}

const fn tool(op: &'static str, args: &'static str, about: &'static str, gate: Gate) -> Tool {
    Tool { op, args, about, gate }
}

pub const TOOLS: &[Tool] = &[
    // Looking around
    tool("continuity_book", "series", "The project's continuity notebook: characters (gender, age, look, wardrobe, voice), scenes (place, time, light) and each clip's people, positions, wardrobe, lines and end state.", Gate::Look),
    tool("board", "episode?", "Projects, episodes, the scenes and clips of one episode, the render queue and episode reports.", Gate::Look),
    tool("assets", "series", "Characters, places, props and keyframes saved in a project.", Gate::Look),
    tool("take", "take", "One rendered take: file, spec, review state.", Gate::Look),
    tool("studio_recent", "episode?", "Recent Studio takes.", Gate::Look),
    tool("render_log", "job", "The Tela log of a render job, for explaining failures.", Gate::Look),
    tool("setup", "", "What this PC still needs before it can render, in order, each with the command that fixes it, and the longest clip that fits.", Gate::Look),
    tool("runtime_status", "", "GPU, RAM, Tela and FFmpeg status.", Gate::Look),
    tool("budget", "shot | spec, series?", "The memory budget of a clip in tokens: fits or not, the longest length that fits at its size (max_seconds), what the queue would render (fitted: seconds, width, height) and advice.", Gate::Look),
    tool("doctor", "", "Tela diagnostics. Runs Tela on the GPU for up to a minute and unloads models held in standby.", Gate::Spend),
    tool("scan_models", "", "Model files found, with their licenses.", Gate::Look),
    tool("sound_models", "", "Sound models by kind (ASR, TTS, Audio): where each was found and whether it is ready.", Gate::Look),
    tool("sound_voices", "", "Saved Voice Masters.", Gate::Look),
    tool("load_timeline", "episode", "The edit timeline of an episode. Before the first save it is the chosen takes end to end, still holds trimmed off, continuing joins dissolved, grade kdrama-half.", Gate::Look),
    tool("sheet_plan", "series, character, notes?", "Preview the character-sheet render for a character.", Gate::Look),
    tool("inspect_take", "take", "CPU visual check of a take (faces, blur, blockiness).", Gate::Look),
    tool("dry_run", "spec, total_mib, budget?", "Plan a render on paper: memory and settings, no GPU. Uses only the values you pass, not saved Settings.", Gate::Look),
    tool("studio_prompt", "idea, seconds?, still?, offline?", "Text to H3prompt: write an H3 video prompt from an idea. Returns prompt and skill: the skill it really followed (h3-prompt-writing when installed and the prompt is for video), or null for basic rules. offline:true lays it out by rules only.", Gate::Look),
    tool("wait_job", "job, max_seconds?", "Wait until a queued render finishes (up to 900 s per call) and report its state and take.", Gate::Look),
    tool("wait_episode", "episode, max_seconds?", "Follow an episode's renders until none is left (up to 900 s per call): each clip's state, take and file, and what to do next.", Gate::Look),
    tool("series_templates", "category? (drama/comic/mv/ad/game/pet/talking/other), query?, id?", "The 217 built-in series templates: ready starting points for a brief. With id: everything one template holds.", Gate::Look),
    tool("series_status", "series", "How far a project's series is: its story, episodes and pictures still to make.", Gate::Look),
    tool("skills_list", "", "Installed skills with their descriptions.", Gate::Look),
    tool("skill_read", "name, file?", "Read an installed skill (SKILL.md, or a file under it such as references/base-en.txt).", Gate::Look),
    // Building a project
    tool("create_series", "title, description?, theme?, aspect? (wide|vertical|square), resolution? (p480|p720|p1080), dub_language?, main_model?, realistic?", "Create a project. Returns its id. main_model: a main model file for every clip (\"\" = Auto, e.g. Minimax-H3-Hybrid-DMAD-PDMD_int8.safetensors). realistic: true for a realistic or cinematic look (the realism LoRAs go on every render).", Gate::Edit),
    tool("series_look", "series, main_model?, realistic?", "Change a project's main model or realistic look; clips that pick their own model keep it.", Gate::Edit),
    tool("series_aspect", "series, aspect", "Set a project's aspect: wide, vertical or square.", Gate::Edit),
    tool("add_episode", "series, title", "Add an episode. Returns its id.", Gate::Edit),
    tool("add_scene", "episode, title, description?", "Add a scene to an episode. Returns its id.", Gate::Edit),
    tool("add_shot", "scene, title, spec, hard_cut?", "Add a clip with a render spec. Returns its id. Every clip renders at the project's size; width and height are set for you. It starts from the last frame of the clip before it in the episode unless hard_cut is true.", Gate::Edit),
    tool("set_hard_cut", "shot, hard_cut", "Make a clip a hard cut (it starts fresh) or let it continue from the last frame of the clip before it.", Gate::Edit),
    tool("set_join", "shot, join", "How a clip joins the one before it: hard_cut (starts fresh) or last_frame (opens on the previous clip's last frame).", Gate::Edit),
    tool("save_shot", "shot, spec, revision", "Replace a clip's render spec. revision is the clip's spec_revision from board; editing a clip whose render is queued stops that render.", Gate::Edit),
    tool("continuity_build", "episode", "Have the brain write or refresh the continuity notebook rows of one episode.", Gate::Edit),
    tool("import_episode", "series, plan {title, synopsis?, scenes: [{title, shots: [{title, prompt, seconds, hard_cut?}]}]}, cue_audio?", "Add a whole planned episode (scenes and clips) at once, sized to the project; it makes the episode itself, so do not call add_episode first (an empty episode of the same title is filled instead of doubled). Clips with lines or sound cues get sound (cue_audio, default true); lines lip-sync. A voice not in the picture is written Name (phone voice) <d>...</d> or Name (off-screen) <d>...</d>.", Gate::Edit),
    tool("series_bible", "series, brief {goal?, idea?, source?, template?, episodes, min_minutes, max_minutes, language? (Thai when left out)}", "Write the story of a whole series from an idea, a text or a template: people, places, props, look and every episode. Saved in the project's series folder. Takes minutes.", Gate::Edit),
    tool("series_episode", "series, number, fresh?", "Write one episode of the series: script, story edit, clip prompts, then into the project as clips. fresh: true writes it again.", Gate::Edit),
    tool("offline_episode", "title, text, cast, pace, link", "Turn a written script into an episode plan without a model.", Gate::Look),
    tool("move_scene", "scene, toward_start", "Reorder a scene.", Gate::Edit),
    tool("move_shot", "shot, scene, index", "Move a clip to place index (0 = first) of a scene in the same episode; continuing clips then follow the clip before them.", Gate::Edit),
    tool("scene_visibility", "scene, hidden, skipped", "Hide or skip a scene.", Gate::Edit),
    tool("select_take", "shot, take", "Choose which take a clip uses.", Gate::Edit),
    tool("review", "take, verdict, notes?", "Record a review: verdict passed, needs_fix or pending. needs_fix starts the next hunt render when the episode's hunt is on, so it asks first.", Gate::Edit),
    tool("automation", "episode, auto_qc, repair, seeds?, takes?", "Smart Audit (auto_qc) and seed/take hunting (repair) on or off for an episode; seeds = most renders, takes = most prompt versions (default 3 and 2).", Gate::Edit),
    tool("import_asset", "series, title, kind, file", "Copy a reference file into a project (kind: character, location, prop, keyframe; media for other files). Any background colour is fine.", Gate::Edit),
    tool("save_timeline", "episode, timeline", "Save an edited timeline (needs the current revision). Its grade is kdrama-half (the house default), kdrama or none; keep kdrama-half unless the user names another look.", Gate::Edit),
    tool("propose_shot_edits", "episode, shots, instruction", "Draft changes to several clips from one instruction.", Gate::Look),
    tool("apply_shot_edits", "episode, draft", "Save a reviewed draft from propose_shot_edits.", Gate::Edit),
    tool("preview_wardrobe", "series, scene, outfits", "Preview scene outfits.", Gate::Look),
    tool("set_scene_wardrobe", "series, scene, expected, outfits, reviewed", "Save scene outfits. reviewed is exactly what preview_wardrobe returned for these outfits.", Gate::Edit),
    // Work that uses the GPU, long CPU time or writes delivery files
    tool("enqueue", "shot", "Render one clip with Tela.", Gate::Spend),
    tool("enqueue_episode", "episode", "Render every clip of an episode without a usable take: none chosen, out of date, or marked needs_fix. Takes waiting for review are left alone; review them first.", Gate::Spend),
    tool("series_pictures", "series, again? [names], max_seconds?", "Make the pictures of the people, places and props the series still needs on this PC and save them under their names. Run again until left is 0. again redoes the named ones.", Gate::Spend),
    tool("fix_clip", "clip, prompt?, seconds?, why?", "Make a bad clip again: marks its take, changes the prompt or length when given (else the same prompt with a new seed) and queues the render. Returns the job.", Gate::Spend),
    tool("enqueue_batch", "episode, shots, upscale?", "Render chosen clips.", Gate::Spend),
    tool("enqueue_derived", "take, mode, mask?", "Make a derived take: relay_vsr (upscale).", Gate::Spend),
    tool("gpt_image", "series, kind (character|prop|location|keyframe), title, description?, shape? (portrait|landscape|square), references?", "Draw a reference picture with GPT Image through the signed-in ChatGPT subscription and add it to the project.", Gate::Spend),
    tool("studio_submit", "spec, episode?, title?", "Render a one-off Studio take; it needs no project. Give spec.width and spec.height the shape the person asked for: 720 x 1280 vertical (phone, Reels, TikTok), 1280 x 720 wide. Left out, it takes the shape of the episode's project. Sound is made unless spec.audio is silent.", Gate::Spend),
    tool("queue_character_sheet", "series, character, episode, notes?", "Render a four-view character sheet.", Gate::Spend),
    tool("queue_cast", "episode, spec, roles, batch", "Render a character swap from a guide video.", Gate::Spend),
    tool("retry_job", "job", "Queue a failed render again.", Gate::Spend),
    tool("export_episode", "episode, subtitles?", "Join the episode's chosen takes into one video file in the episode's export folder and output\\<project>; answers {file, accepted_without_review}. The order accepts clips nobody has judged; a clip that is missing, out of date or marked needs_fix stops it, and the answer names each one. subtitles is SRT text to embed; leave it out for none.", Gate::Spend),
    tool("export_timeline", "episode, timeline", "Export an edited timeline, with its grade (kdrama-half by default).", Gate::Spend),
    tool("export_review", "request {primary, kind: horizontal|vertical|slow|smooth, secondary?, audio?}", "Export a review video: side by side (horizontal or vertical, secondary = a second take id), slow motion or smooth; audio = take id whose sound to keep.", Gate::Spend),
    tool("create_control_map", "request {series, episode?, source, map: {kind: edges, threshold} or {kind: pose}}", "Make an edge or pose control map on the CPU. Pose maps need the pose model installed in Settings.", Gate::Spend),
    tool("sound_voice_create", "name, style, text, device?", "Design a synthetic Voice Master (TTS).", Gate::Spend),
    tool("sound_voice_speak", "master, text, device?", "Speak new text with a Voice Master (TTS).", Gate::Spend),
    tool("sound_transcribe", "file, language?", "Transcribe audio or video to text and SRT (ASR).", Gate::Spend),
    tool("sound_separate", "series, take? or file?", "Split a take or file into speech, music and SFX tracks (Audio model).", Gate::Spend),
    tool("sound_model_adopt", "model (stems), file", "Check a picked model file by SHA-256 and copy it into Models\\Audio.", Gate::Edit),
    tool("cancel_job", "job", "Cancel a queued or running render.", Gate::Undo),
];

pub fn find(op: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.op == op)
}

/// The gate of one step: a few steps cost more with some arguments.
pub fn gate_of(op: &str, args: &serde_json::Map<String, serde_json::Value>) -> Option<Gate> {
    let gate = find(op)?.gate;
    Some(match (op, args.get("verdict").and_then(|v| v.as_str())) {
        // A needs_fix verdict can queue the next hunt render on the GPU.
        ("review", Some("needs_fix")) => Gate::Spend,
        _ => gate,
    })
}

/// The catalogue as GODO reads it in its instructions.
pub fn manual() -> String {
    TOOLS
        .iter()
        .map(|t| format!("- {}({}) [{}]: {}", t.op, t.args, t.gate.tag(), t.about))
        .collect::<Vec<_>>()
        .join("\n")
}
