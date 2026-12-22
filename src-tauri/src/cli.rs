// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use crate::{
    commands as api,
    desktop::{Desktop, data_root},
    worker,
};
use anyhow::{Context, Result, bail, ensure};
use ingod_contracts::{Aspect, Id, Mode, RenderSpec, Review, Settings, SpeechDevice, Timeline};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    ops::ControlFlow,
};

#[cfg(test)]
mod cpu_tests;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    ProposeShotEdits {
        episode: Id,
        shots: Vec<Id>,
        draft: Option<ingod_contracts::StoryRevision>,
        instruction: String,
    },
    ApplyShotEdits {
        episode: Id,
        draft: ingod_contracts::StoryRevision,
    },
    OfflineEpisode {
        title: String,
        text: String,
        cast: String,
        pace: u16,
        link: bool,
    },
    CastPlan {
        spec: Box<RenderSpec>,
        batch: bool,
        roles: Vec<String>,
    },
    QueueCast {
        episode: Option<Id>,
        spec: Box<RenderSpec>,
        batch: bool,
        roles: Vec<String>,
    },
    BrainPlan {
        brain: ingod_contracts::BrainSettings,
    },
    SheetPlan {
        series: Id,
        character: Id,
        #[serde(default)]
        notes: String,
    },
    QueueCharacterSheet {
        series: Id,
        character: Id,
        episode: Id,
        #[serde(default)]
        notes: String,
    },
    SaveCharacterSheet {
        series: Id,
        character: Id,
        job: Id,
    },
    PreviewWardrobe {
        series: Id,
        scene: Id,
        outfits: Vec<ingod_contracts::Outfit>,
    },
    SetSceneWardrobe {
        series: Id,
        scene: Id,
        expected: Vec<ingod_contracts::Outfit>,
        outfits: Vec<ingod_contracts::Outfit>,
        /// What preview_wardrobe returned for these outfits, as the app's own save requires.
        reviewed: Vec<ingod_contracts::WardrobePreview>,
    },
    CreateControlMap {
        request: crate::control_maps::MapRequest,
    },
    ExportReview {
        request: crate::review::ReviewRequest,
    },
    InspectTake {
        take: Id,
    },
    DryRun {
        model_standby: Option<ingod_contracts::StandbyMode>,
        spec: Box<RenderSpec>,
        #[serde(default)]
        budget: ingod_contracts::MemoryBudget,
        total_mib: u64,
        binary: Option<String>,
    },
    Workspace,
    Board {
        episode: Option<Id>,
    },
    RuntimeStatus,
    /// What this PC still needs before the first render, and the command for each step.
    Setup,
    /// "The PC freezes": a lighter memory budget worked out for this PC (`lighter`), or back to `auto`.
    Tune {
        #[serde(default)]
        to: String,
    },
    /// The memory budget of a clip, in tokens: a saved clip, or a spec (sized to `series`).
    Budget {
        shot: Option<Id>,
        spec: Option<Value>,
        series: Option<Id>,
    },
    Doctor,
    GetSettings,
    SaveSettings {
        settings: Box<Settings>,
    },
    /// Same as the app's project form: theme, aspect, resolution and dub language are optional.
    CreateSeries {
        title: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        theme: String,
        #[serde(default)]
        aspect: Option<ingod_contracts::Aspect>,
        #[serde(default)]
        resolution: Option<ingod_contracts::FilmResolution>,
        #[serde(default)]
        dub_language: Option<String>,
        /// Main model file for clips that pick none ("" = Auto).
        #[serde(default)]
        main_model: String,
        /// Realistic or cinematic: the realism LoRAs go on every render.
        #[serde(default)]
        realistic: bool,
    },
    /// Change a project's main model and/or realistic look.
    SeriesLook {
        series: Id,
        #[serde(default)]
        main_model: Option<String>,
        #[serde(default)]
        realistic: Option<bool>,
    },
    AddEpisode {
        series: Id,
        title: String,
    },
    SeriesAspect {
        series: Id,
        aspect: Aspect,
    },
    MoveEpisode {
        episode: Id,
        toward_start: bool,
    },
    ImportEpisode {
        series: Id,
        /// The plan object, or the same JSON as text.
        plan: Value,
        /// Clips with lines, sound or music cues get sound (lines lip-sync when that is on).
        #[serde(default = "default_true")]
        cue_audio: bool,
    },
    /// Series line step 1: the bible from a goal, an idea or a source text.
    SeriesBible {
        series: Id,
        brief: crate::series::Order,
    },
    /// Series line steps 2-4 for one episode: script, prompts, import, memory.
    SeriesEpisode {
        series: Id,
        number: u16,
        #[serde(default = "default_true")]
        import: bool,
        /// Write everything again instead of going on from the kept script and prompts.
        #[serde(default)]
        fresh: bool,
    },
    /// The bible and then every episode.
    SeriesRun {
        series: Id,
        brief: crate::series::Order,
        #[serde(default = "default_true")]
        import: bool,
    },
    SeriesStatus {
        series: Id,
    },
    /// The series line with the agent that runs the CLI as the writer: one step per call.
    SeriesNext {
        series: Id,
        #[serde(default)]
        brief: Option<crate::series::Order>,
        #[serde(default)]
        again: Option<u16>,
        #[serde(default)]
        note: String,
    },
    /// A clip as contact sheets: a take, or a sample clip the person brought (cuts and words too).
    Look {
        #[serde(default)]
        take: Option<Id>,
        #[serde(default)]
        file: Option<String>,
        #[serde(default)]
        from: f64,
    },
    /// Make a bad clip again: new prompt or length when given, else another try.
    FixClip {
        clip: Id,
        #[serde(default)]
        prompt: Option<String>,
        #[serde(default)]
        seconds: Option<u16>,
        #[serde(default)]
        why: String,
    },
    /// Follow an episode's renders (up to 900 s per call).
    WaitEpisode {
        episode: Id,
        #[serde(default)]
        max_seconds: Option<u64>,
    },
    /// Make the pictures the series still needs on this PC and save them in the project.
    SeriesPictures {
        series: Id,
        #[serde(default)]
        #[serde(deserialize_with = "names")]
        again: Vec<String>,
        #[serde(default)]
        max_seconds: Option<u64>,
    },
    /// The built-in series templates; `category` and `query` narrow the list.
    SeriesTemplates {
        #[serde(default)]
        category: String,
        #[serde(default)]
        query: String,
        /// One template, with everything it holds.
        #[serde(default)]
        id: Option<String>,
    },
    AddScene {
        episode: Id,
        title: String,
        #[serde(default)]
        description: String,
    },
    MoveScene {
        scene: Id,
        toward_start: bool,
    },
    MoveShot {
        shot: Id,
        scene: Id,
        index: usize,
    },
    SceneVisibility {
        scene: Id,
        hidden: bool,
        skipped: bool,
    },
    AddShot {
        scene: Id,
        title: String,
        /// Width and height are always the project's render size.
        spec: Value,
        /// Left out: the clip continues from the clip before it unless `hard_cut` is set.
        #[serde(default)]
        continues: Option<bool>,
        #[serde(default)]
        hard_cut: bool,
    },
    SetHardCut {
        shot: Id,
        hard_cut: bool,
    },
    SetJoin {
        shot: Id,
        join: String,
    },
    SaveShot {
        shot: Id,
        /// Width and height are always the project's render size.
        spec: Value,
        /// The clip's spec_revision from `board`, so an edit made meanwhile is never overwritten.
        revision: i64,
    },
    Take {
        take: Id,
    },
    SelectTake {
        shot: Id,
        take: Id,
    },
    Review {
        take: Id,
        verdict: Review,
        #[serde(default)]
        notes: String,
    },
    Automation {
        episode: Id,
        auto_qc: bool,
        repair: bool,
        #[serde(default)]
        seeds: Option<u8>,
        #[serde(default)]
        takes: Option<u8>,
    },
    Enqueue {
        shot: Id,
    },
    EnqueueEpisode {
        episode: Id,
    },
    EnqueueBatch {
        episode: Id,
        shots: Vec<Id>,
        upscale: Option<Mode>,
    },
    EnqueueDerived {
        take: Id,
        mode: Mode,
        mask: Option<String>,
    },
    CancelJob {
        job: Id,
    },
    RetryJob {
        job: Id,
    },
    StudioSubmit {
        episode: Option<Id>,
        title: Option<String>,
        /// A render spec; without width and height it takes the project's shape.
        spec: Box<Value>,
    },
    StudioRecent {
        episode: Option<Id>,
    },
    /// Delete a take (its studio job goes with it), clip, episode, film or asset, as the
    /// app's delete button does: files are parked where the app can bring them back.
    DeleteItem {
        kind: ingod_project::DeleteKind,
        id: Id,
    },
    StudioImportTake {
        episode: Option<Id>,
        file: String,
        title: Option<String>,
    },
    RenderLog {
        job: Id,
    },
    /// Wait until a render finishes (up to 900 s per call), as GODO does.
    WaitJob {
        job: Id,
        #[serde(default)]
        max_seconds: Option<u64>,
    },
    SkillsList,
    SkillRead {
        name: String,
        #[serde(default)]
        file: Option<String>,
    },
    ReadRenderFile {
        file: String,
    },
    ScanModels,
    /// The codex.exe used and whether the app's Codex is signed in to ChatGPT.
    CodexAccount,
    /// The models of the signed-in ChatGPT account.
    CodexModels,
    /// Device sign-in: prints the link and code on stderr, returns once signed in.
    CodexConnect,
    CodexLogout,
    ContinuityBook {
        series: Id,
    },
    GptImage {
        series: Id,
        kind: String,
        title: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        shape: Option<String>,
        #[serde(default)]
        references: Vec<String>,
    },
    ContinuityBuild {
        episode: Id,
    },
    // The sound system: one `sound_*` family. Older names are still read.
    SoundModels,
    /// Drama-3 Thai: terms, runtime, editions on disk and the edition it speaks with.
    Drama3Status,
    SoundModelAdopt {
        model: ingod_contracts::SoundModel,
        file: String,
    },
    #[serde(alias = "speech_transcribe")]
    SoundTranscribe {
        file: String,
        language: Option<String>,
    },
    #[serde(alias = "voice_masters")]
    SoundVoices,
    #[serde(alias = "voice_create_master")]
    SoundVoiceCreate {
        name: String,
        style: String,
        text: String,
        #[serde(default)]
        device: SpeechDevice,
    },
    #[serde(alias = "voice_clone")]
    SoundVoiceSpeak {
        master: String,
        text: String,
        #[serde(default)]
        device: SpeechDevice,
    },
    SoundSeparate {
        series: Id,
        #[serde(default)]
        take: Option<Id>,
        #[serde(default)]
        file: Option<String>,
    },
    QuantizeModel {
        #[serde(alias = "checkpoint")]
        model: String,
        format: String,
    },
    StudioPrompt {
        #[serde(default)]
        offline: bool,
        idea: String,
        #[serde(default = "prompt_seconds")]
        seconds: u16,
        #[serde(default)]
        still: bool,
    },
    Assets {
        series: Id,
    },
    ImportAsset {
        series: Id,
        title: String,
        kind: String,
        file: String,
    },
    SaveTimeline {
        episode: Id,
        timeline: Timeline,
    },
    LoadTimeline {
        episode: Id,
    },
    ExportTimeline {
        episode: Id,
        timeline: Timeline,
    },
    Godo {
        #[serde(default)]
        message: Option<String>,
        #[serde(default)]
        session: Option<String>,
        #[serde(default)]
        approve: Option<bool>,
        #[serde(default)]
        autopilot: bool,
    },
    ExportEpisode {
        episode: Id,
        subtitles: Option<String>,
    },
    Run,
}

fn prompt_seconds() -> u16 {
    8
}

/// `arguments`: an operation by its name with simple fields (`setup`, `wait_job job=3`), or a file
/// that holds the JSON request; without them the request comes on stdin.
pub fn run(headless: bool, arguments: &[std::ffi::OsString]) -> Result<()> {
    let arguments = without_verb(arguments);
    let argument = arguments.first().map(|text| text.as_os_str());
    let request = if headless {
        Request::Run
    } else if let Some(name) = argument.and_then(operation_name) {
        // `help series_pictures` is `series_pictures --help`.
        let help = name == "help" && arguments.len() > 1;
        let name = arguments.get(1).filter(|_| help).and_then(|text| operation_name(text)).unwrap_or(name);
        let mut request = operation(name, &arguments[if help { 2 } else { 1 }.min(arguments.len())..])?;
        if help {
            request[HELP] = true.into();
        }
        typed(name, request)?
    } else {
        const MAX_BYTES: u64 = 2 * 1024 * 1024;
        let mut input = Vec::new();
        match argument {
            Some(text) if text.to_string_lossy().trim_start().starts_with('{') => {
                bail!("A command line loses the quotes of JSON. Save the JSON in a file (UTF-8) and give the file, or write simple fields as words: wait_job job=1")
            }
            Some(file) => std::fs::File::open(file)
                .with_context(|| format!("No request file at {}", std::path::Path::new(file).display()))?
                .take(MAX_BYTES + 1)
                .read_to_end(&mut input)?,
            None => io::stdin().take(MAX_BYTES + 1).read_to_end(&mut input)?,
        };
        ensure!(input.len() as u64 <= MAX_BYTES, "CLI request exceeds 2 MiB");
        serde_json::from_str(&request_text(&input)?).context("Expected one CLI JSON request, such as {\"op\": \"setup\"}")?
    };
    let result = run_request(request, data_root)?;
    if !headless && let Err(error) = crate::setup::tell_agents() {
        eprintln!("No skill for new chats: {error:#}");
    }
    write_result(result)
}

/// `run request.json` is `request.json`: small models put a verb before the file. `run` alone stays the
/// operation that renders the queue here.
fn without_verb(arguments: &[std::ffi::OsString]) -> &[std::ffi::OsString] {
    match arguments {
        [verb, rest @ ..]
            if !rest.is_empty() && ["run", "exec", "execute", "submit", "send", "call"].iter().any(|word| verb == word) => rest,
        _ => arguments,
    }
}

fn operation_name(argument: &std::ffi::OsStr) -> Option<&str> {
    argument.to_str().filter(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_' || b.is_ascii_digit()))
}

/// How long a waiting command waits when nothing is said: under the minute many agents give a command.
const WAIT_SECONDS: u64 = 50;

/// No request has this field, so the answer to `--help` is the list of those it does have.
const HELP: &str = "--help";

/// One name, several with commas, or a list: `again=ชื่อ` and `"again": ["ชื่อ"]` are the same.
fn names<'de, D: serde::Deserializer<'de>>(input: D) -> std::result::Result<Vec<String>, D::Error> {
    Ok(match Value::deserialize(input)? {
        Value::Array(list) => list.iter().map(|one| one.as_str().map_or_else(|| one.to_string(), str::to_owned)).collect(),
        Value::String(text) => text.split(',').map(|name| name.trim().to_owned()).filter(|name| !name.is_empty()).collect(),
        Value::Null => Vec::new(),
        other => vec![other.to_string()],
    })
}

/// `wait_job job=3 max_seconds=90` as a request: numbers and true/false as such, the rest as text.
/// A JSON file after the name (`fix_clip request.json`, `fix_clip file=request.json`) is read too:
/// small models write it that way.
fn operation(name: &str, fields: &[std::ffi::OsString]) -> Result<Value> {
    let mut request = json!({"op": name});
    for field in fields {
        let field = field.to_string_lossy();
        if matches!(field.as_ref(), "--help" | "-h" | "/?" | "help") {
            request[HELP] = true.into();
            continue;
        }
        let file = std::path::Path::new(field.strip_prefix("file=").unwrap_or(&field));
        if file.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("json")) && file.is_file() {
            let more: serde_json::Map<String, Value> = serde_json::from_str(&request_text(&std::fs::read(file)?)?)
                .with_context(|| format!("{} is not one JSON object", file.display()))?;
            for (key, value) in more.into_iter().filter(|(key, _)| key != "op") {
                request[key] = value;
            }
            continue;
        }
        let (key, value) = field.split_once('=').with_context(|| {
            format!("\"{field}\" is not name=value. Write simple fields as words ({name} series=1), or save the JSON in a file (UTF-8) and give only the file")
        })?;
        request[key] = serde_json::from_str::<Value>(value)
            .ok()
            .filter(|value| value.is_number() || value.is_boolean())
            .unwrap_or_else(|| value.into());
    }
    Ok(request)
}

/// The operation, or what is wrong with its fields in words a small model can act on.
fn typed(name: &str, request: Value) -> Result<Request> {
    serde_json::from_value(request).map_err(|error| {
        let id = if error.to_string().contains("expected i64") {
            " An id is a whole number. A clip's title such as 1.9 is not its id: wait_episode episode=ID lists every clip with its id."
        } else {
            ""
        };
        anyhow::Error::new(error).context(format!("{name}: simple fields go as words, {name} field=value; long text goes in a JSON file, given as the only word after the command.{id} This is what it takes"))
    })
}

/// UTF-8 with or without a mark, or the UTF-16 that Windows PowerShell's `>` writes.
fn request_text(input: &[u8]) -> Result<String> {
    if let Some(rest) = input.strip_prefix(b"\xff\xfe") {
        let units: Vec<u16> = rest.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        return String::from_utf16(&units).context("The request is broken UTF-16; save it as UTF-8");
    }
    let text = input.strip_prefix(b"\xef\xbb\xbf").unwrap_or(input);
    String::from_utf8(text.to_vec()).context("The request is not UTF-8; save the file as UTF-8")
}

/// A queued render needs a worker. The app's window is one; without it `wait_job` starts one of its
/// own in the background, which ends when the queue is empty.
pub(crate) fn start_worker(desktop: &Desktop) -> Result<()> {
    match desktop.own_queue() {
        Ok(free) => drop(free),
        Err(error) if error.is::<crate::desktop::QueueBusy>() => return Ok(()),
        Err(error) => return Err(error),
    }
    let mut worker = std::process::Command::new(std::env::current_exe()?);
    worker
        .arg("--headless")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        worker.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
        keep_output_to_ourselves();
    }
    worker.spawn().context("Start the render worker")?;
    Ok(())
}

/// Windows hands every inheritable handle to a new process, also the pipe an agent reads this command's
/// answer from. The worker then kept that pipe open, and the agent waited until the last render was done.
#[cfg(windows)]
fn keep_output_to_ourselves() {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
    for handle in [std::io::stdin().as_raw_handle(), std::io::stdout().as_raw_handle(), std::io::stderr().as_raw_handle()] {
        // SAFETY: the handles are this process's own standard ones; a missing one only makes the call fail.
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
    }
}

fn run_request(
    request: Request,
    root: impl FnOnce() -> Result<std::path::PathBuf>,
) -> Result<Value> {
    let request = match without_data(request) {
        ControlFlow::Break(result) => return result,
        ControlFlow::Continue(request) => request,
    };
    let root = root()?;
    ensure!(root.is_absolute(), "INGODVDO_DATA must be an absolute path");
    if matches!(request, Request::Workspace) {
        Ok(
            json!({"data_root":dunce::canonicalize(&root).unwrap_or_else(|_|root.clone()),
            "database_exists":root.join("studio.sqlite3").is_file()}),
        )
    } else {
        execute(&Desktop::open(root)?, request)
    }
}

/// Requests that need no workspace.
fn without_data(request: Request) -> ControlFlow<Result<Value>, Request> {
    ControlFlow::Break(match request {
        Request::OfflineEpisode {
            title,
            text,
            cast,
            pace,
            link,
        } => {
            ingod_director::offline_episode(&title, &text, &cast, pace, link).and_then(encode)
        }
        Request::CastPlan { spec, batch, roles } => {
            crate::casting::plan(&spec, batch, &roles).and_then(encode)
        }
        Request::BrainPlan { brain } => {
            crate::brain::plan(&brain, ingod_contracts::DEFAULT_PROMPT_MODEL)
        }
        Request::DryRun {
            model_standby,
            spec,
            budget,
            total_mib,
            binary,
        } => {
            let spec = model_standby.map_or_else(|| (*spec).clone(), |m| m.apply(&spec));
            ingod_tela::dry_run(&spec, &budget, total_mib, binary.as_deref())
        }
        Request::StudioPrompt {
            offline: true,
            idea,
            seconds,
            still,
        } => ingod_director::offline_h3(&idea, seconds, still)
            .map(|prompt| json!({"prompt": prompt, "skill": null})),
        other => return ControlFlow::Continue(other),
    })
}

/// One request against an open workspace, as GODO sends it.
pub(crate) fn execute_value(desktop: &Desktop, value: Value) -> Result<Value> {
    let request: Request =
        serde_json::from_value(value).context("The arguments do not match this operation")?;
    match without_data(request) {
        ControlFlow::Break(result) => result,
        ControlFlow::Continue(Request::Run | Request::Workspace | Request::Godo { .. }) => {
            anyhow::bail!("GODO cannot run this operation")
        }
        ControlFlow::Continue(request) => execute(desktop, request),
    }
}

fn write_result(value: Value) -> Result<()> {
    let mut output = io::stdout().lock();
    serde_json::to_writer(&mut output, &value)?;
    output.write_all(b"\n")?;
    output.flush()?;
    Ok(())
}

fn execute(desktop: &Desktop, request: Request) -> Result<Value> {
    match request {
        Request::ProposeShotEdits {
            episode,
            shots,
            draft,
            instruction,
        } => encode(crate::story::propose_saved(
            desktop,
            episode,
            &shots,
            draft,
            &instruction,
        )?),
        Request::ApplyShotEdits { episode, draft } => {
            encode(crate::story::commit(desktop, episode, &draft)?)
        }
        Request::QueueCast {
            episode,
            spec,
            batch,
            roles,
        } => encode(crate::casting::enqueue(
            desktop, episode, &spec, batch, &roles,
        )?),
        Request::SheetPlan {
            series,
            character,
            notes,
        } => encode(desktop.db(|db| db.sheet_spec(series, character, &notes))?),
        Request::QueueCharacterSheet {
            series,
            character,
            episode,
            notes,
        } => encode(crate::wardrobe::queue(
            desktop, series, character, episode, &notes,
        )?),
        Request::SaveCharacterSheet {
            series,
            character,
            job,
        } => encode(crate::wardrobe::save(desktop, series, character, job)?),
        Request::PreviewWardrobe {
            series,
            scene,
            outfits,
        } => encode(crate::wardrobe::preview(desktop, series, scene, &outfits)?),
        Request::SetSceneWardrobe {
            series,
            scene,
            expected,
            outfits,
            reviewed,
        } => encode(crate::wardrobe::set(
            desktop, series, scene, &expected, &outfits, &reviewed,
        )?),
        Request::CreateControlMap { request } => {
            encode(crate::control_maps::build(desktop, request)?)
        }
        Request::ExportReview { request } => encode(crate::review::export(desktop, request)?),
        Request::InspectTake { take } => encode(crate::visual_qc::inspect(desktop, take)?),
        Request::Board { episode } => encode(desktop.db(|s| s.board(episode))?),
        Request::RuntimeStatus => encode(api::read_runtime(desktop)?),
        Request::Setup => crate::setup::check(desktop),
        Request::Tune { to } => crate::setup::tune(desktop, &to),
        Request::Budget { shot, spec, series } => {
            let spec = match (shot, spec) {
                (Some(shot), None) => desktop.db(|s| s.shot_spec(shot))?,
                (None, Some(spec)) => match series {
                    Some(series) => project_sized(desktop, series, spec)?,
                    None => serde_json::from_value(spec)?,
                },
                _ => anyhow::bail!("Give either shot or spec"),
            };
            let settings = desktop.settings()?;
            let estimate = crate::clip_cost::estimate(desktop, &settings, &spec, None)?;
            let advice = crate::clip_cost::advice(&estimate, &spec);
            let mut value = serde_json::to_value(&estimate)?;
            value["fits"] = estimate.fits().into();
            value["advice"] = advice.into();
            Ok(value)
        }
        Request::Doctor => api::diagnose(desktop),
        Request::GetSettings => encode(desktop.settings()?),
        Request::SaveSettings { settings } => encode(api::update_settings(desktop, &settings)?),
        Request::CreateSeries {
            title,
            description,
            theme,
            aspect,
            resolution,
            dub_language,
            main_model,
            realistic,
        } => {
            let defaults = ingod_contracts::FilmSettings::default();
            let film = ingod_contracts::FilmSettings {
                title,
                description,
                theme,
                aspect: aspect.unwrap_or(defaults.aspect),
                resolution: resolution.unwrap_or(defaults.resolution),
                dub_language: dub_language.unwrap_or(defaults.dub_language),
                main_model,
                realistic,
            };
            encode(desktop.db(|s| s.create_film(&film))?)
        }
        Request::SeriesLook {
            series,
            main_model,
            realistic,
        } => {
            let film = desktop.db(|s| s.film(series))?;
            let settings = ingod_contracts::FilmSettings {
                title: film.title,
                description: film.description,
                theme: film.theme,
                aspect: film.aspect,
                resolution: film.resolution,
                dub_language: film.dub_language,
                main_model: main_model.unwrap_or(film.main_model),
                realistic: realistic.unwrap_or(film.realistic),
            };
            desktop.db(|s| s.update_film(series, &settings))?;
            encode(json!({"main_model": settings.main_model, "realistic": settings.realistic}))
        }
        Request::AddEpisode { series, title } => {
            encode(desktop.db(|s| s.add_episode(series, &title))?)
        }
        Request::SeriesAspect { series, aspect } => {
            encode(desktop.db(|s| s.set_aspect(series, aspect))?)
        }
        Request::MoveEpisode {
            episode,
            toward_start,
        } => encode(desktop.db(|s| s.move_episode(episode, toward_start))?),
        Request::ImportEpisode {
            series,
            plan,
            cue_audio,
        } => {
            let text = match plan {
                Value::String(text) => text,
                other => other.to_string(),
            };
            encode(api::import_plan_with_audio(desktop, series, &text, cue_audio)?)
        }
        Request::SeriesBible { series, brief } => crate::series::bible(desktop, series, brief).map_err(|e| write_it_yourself(e, series)),
        Request::SeriesEpisode { series, number, import, fresh } => {
            crate::series::episode(desktop, series, number, import, fresh).map_err(|e| write_it_yourself(e, series))
        }
        Request::SeriesRun { series, brief, import } => {
            crate::series::run(desktop, series, brief, import).map_err(|e| write_it_yourself(e, series))
        }
        Request::SeriesStatus { series } => crate::series::status(desktop, series),
        Request::SeriesNext { series, brief, again, note } => crate::series::next(desktop, series, brief, again, &note),
        Request::Look { take, file, from } => crate::agent_ops::look(desktop, take, file, from),
        Request::FixClip { clip, prompt, seconds, why } => crate::agent_ops::fix_clip(desktop, clip, prompt, seconds, &why),
        Request::WaitEpisode { episode, max_seconds } => {
            crate::agent_ops::wait_episode(desktop, episode, std::time::Duration::from_secs(max_seconds.unwrap_or(WAIT_SECONDS).clamp(5, 900)))
        }
        Request::SeriesPictures { series, again, max_seconds } => {
            crate::series::pictures::make(desktop, series, &again, std::time::Duration::from_secs(max_seconds.unwrap_or(WAIT_SECONDS).clamp(5, 900)))
        }
        Request::SeriesTemplates { category, query, id } => match id {
            Some(id) => encode(ingod_director::series::templates::find(&id)?),
            None => Ok(crate::series::templates(&category, &query)),
        },
        Request::AddScene {
            episode,
            title,
            description,
        } => encode(desktop.db(|s| s.add_scene(episode, &title, &description))?),
        Request::MoveShot { shot, scene, index } => encode(desktop.db(|s| s.move_shot(shot, scene, index))?),
        Request::MoveScene {
            scene,
            toward_start,
        } => encode(desktop.db(|s| s.move_scene(scene, toward_start))?),
        Request::SceneVisibility {
            scene,
            hidden,
            skipped,
        } => encode(desktop.db(|s| s.scene_visibility(scene, hidden, skipped))?),
        Request::AddShot {
            scene,
            title,
            spec,
            continues,
            hard_cut,
        } => {
            let series = desktop.db(|s| s.scene_series(scene))?;
            let spec = project_sized(desktop, series, spec)?;
            let continues = continues.unwrap_or(!hard_cut) && !hard_cut;
            encode(api::create_shot(desktop, scene, &title, &spec, continues)?)
        }
        Request::SetJoin { shot, join } => encode(desktop.db(|s| s.set_join(shot, &join))?),
        Request::SetHardCut { shot, hard_cut } => {
            encode(desktop.db(|s| s.set_hard_cut(shot, hard_cut))?)
        }
        Request::SaveShot {
            shot,
            spec,
            revision,
        } => {
            let (series, _) = desktop.db(|s| s.shot_identity(shot))?;
            let spec = project_sized(desktop, series, spec)?;
            encode(api::update_shot_at(desktop, shot, &spec, Some(revision))?)
        }
        Request::Take { take } => encode(desktop.db(|s| s.take(take))?),
        Request::SelectTake { shot, take } => encode(desktop.db(|s| s.select_take(shot, take))?),
        Request::Review {
            take,
            verdict,
            notes,
        } => encode(api::review_take(desktop, take, verdict, &notes)?),
        Request::Automation {
            episode,
            auto_qc,
            repair,
            seeds,
            takes,
        } => encode(crate::commands::set_automation(desktop, episode, auto_qc, repair, seeds, takes)?),
        Request::Enqueue { shot } => encode(desktop.db(|s| s.enqueue_shot(shot))?),
        Request::EnqueueEpisode { episode } => crate::agent_ops::enqueue_episode(desktop, episode),
        Request::EnqueueBatch {
            episode,
            shots,
            upscale,
        } => encode(desktop.db(|s| s.enqueue_batch(episode, &shots, upscale))?),
        Request::EnqueueDerived { take, mode, mask } => {
            encode(api::enqueue_processing(desktop, take, mode, mask)?)
        }
        Request::CancelJob { job } => encode(desktop.db(|s| s.cancel(job))?),
        Request::RetryJob { job } => encode(desktop.db(|s| s.retry(job))?),
        Request::StudioSubmit {
            episode,
            title,
            spec,
        } => {
            let sized = spec.get("width").is_some() || spec.get("height").is_some();
            let sound_unsaid = spec.get("audio").is_none();
            let mut spec: RenderSpec = serde_json::from_value(*spec).context("spec is not a render spec")?;
            // A clip asked for in words is expected to be heard; silence is chosen with "audio": "silent".
            if sound_unsaid
                && matches!(spec.mode, Mode::TextVideo | Mode::ImageVideo | Mode::FirstLast | Mode::Reference | Mode::LongVideo)
            {
                spec.audio = ingod_contracts::Audio::Generate;
            }
            if spec.audio == ingod_contracts::Audio::Generate {
                crate::agent_ops::words_are_there(&spec.prompt)?;
            }
            if let Some(episode) = episode.filter(|_| !sized) {
                (spec.width, spec.height) = project_size(desktop, episode, &spec)?;
            }
            crate::setup::can_render(desktop, &spec)
                .context("Not sent: this PC is not ready to render yet. Run setup, finish its steps, then send this again")?;
            encode(crate::studio::submit(desktop, episode, title.as_deref(), &spec)?)
        }
        Request::StudioRecent { episode } => encode(desktop.db(|s| s.studio_recent(episode))?),
        Request::DeleteItem { kind, id } => encode(crate::deletion::delete(desktop, kind, id)?),
        Request::StudioImportTake {
            episode,
            file,
            title,
        } => encode(crate::studio::import_take(
            desktop,
            episode,
            &file,
            title.as_deref(),
        )?),
        Request::RenderLog { job } => encode(crate::studio::read_render_log(desktop, job)?),
        Request::WaitJob { job, max_seconds } => {
            encode(crate::godo::wait_job(desktop, &serde_json::json!({"job": job, "max_seconds": max_seconds}))?)
        }
        Request::SkillsList => encode(crate::skills::list(desktop)?),
        Request::SkillRead { name, file } => encode(crate::skills::read(desktop, &name, file.as_deref())?),
        Request::ReadRenderFile { file } => {
            encode(crate::studio::load_render_spec(desktop, &file)?)
        }
        Request::ScanModels => encode(crate::models::inventory(desktop, None)?),
        Request::CodexAccount => {
            encode(ingod_director::subscription::account(&desktop.settings()?.brain.codex_binary)?)
        }
        Request::CodexModels => {
            encode(ingod_director::subscription::models(&desktop.settings()?.brain.codex_binary)?)
        }
        Request::CodexConnect => {
            encode(crate::brain::connect_from_cli(&desktop.settings()?.brain.codex_binary)?)
        }
        Request::CodexLogout => {
            let binary = desktop.settings()?.brain.codex_binary;
            ingod_director::subscription::logout(&binary)?;
            encode(ingod_director::subscription::account(&binary)?)
        }
        Request::GptImage {
            series,
            kind,
            title,
            description,
            shape,
            references,
        } => encode(crate::gpt_image::make(
            desktop,
            series,
            &kind,
            &title,
            &description,
            shape.as_deref(),
            &references,
        )?),
        Request::ContinuityBook { series } => encode(desktop.db(|s| s.continuity_book(series))?),
        Request::ContinuityBuild { episode } => encode(crate::notebook::build(desktop, episode)?),
        Request::Drama3Status => encode(crate::speech::drama::status(&desktop.settings()?)),
        Request::SoundModels => {
            let settings = desktop.settings()?;
            encode(ingod_contracts::SoundModel::ALL.map(|m| crate::model_layout::status(&settings, m)))
        }
        Request::SoundModelAdopt { model, file } => {
            encode(crate::model_layout::adopt_saved(desktop, model, &file)?)
        }
        Request::SoundSeparate { series, take, file } => encode(
            crate::speech::production::separate(desktop, series, take, file.as_deref())?,
        ),
        Request::SoundTranscribe { file, language } => {
            encode(crate::speech::transcribe(desktop, &file, language)?)
        }
        Request::SoundVoices => encode(crate::speech::list_masters(desktop)?),
        Request::SoundVoiceCreate {
            name,
            style,
            text,
            device,
        } => encode(crate::speech::create_master(
            desktop, &name, &style, &text, device,
        )?),
        Request::SoundVoiceSpeak {
            master,
            text,
            device,
        } => encode(crate::speech::clone_voice(desktop, &master, &text, device)?),
        Request::QuantizeModel { model, format } => {
            encode(crate::studio::convert_model(desktop, &model, &format)?)
        }
        Request::StudioPrompt { offline: true, .. } => {
            anyhow::bail!("Offline requests must run without a desktop")
        }
        Request::StudioPrompt {
            offline: false,
            idea,
            seconds,
            still,
        } => encode(crate::studio::rewrite_prompt(
            desktop, &idea, seconds, still,
        )?),
        Request::Assets { series } => encode(desktop.db(|s| s.assets(series))?),
        Request::ImportAsset {
            series,
            title,
            kind,
            file,
        } => encode(api::copy_asset(desktop, series, &title, &kind, &file)?),
        Request::SaveTimeline { episode, timeline } => {
            encode(api::store_timeline(desktop, episode, &timeline)?)
        }
        // Before the first save, the timeline is the chosen takes in order, ready to edit.
        Request::LoadTimeline { episode } => match api::read_timeline(desktop, episode)? {
            Some(timeline) => encode(timeline),
            None => encode(crate::commands::takes_timeline(desktop, episode)?.1),
        },
        Request::ExportTimeline { episode, timeline } => {
            encode(api::write_timeline_export(desktop, episode, timeline)?)
        }
        Request::Godo {
            message,
            session,
            approve,
            autopilot,
        } => crate::godo::cli(desktop, message, session, approve, autopilot),
        Request::ExportEpisode { episode, subtitles } => {
            crate::agent_ops::export_episode(desktop, episode, subtitles)
        }
        Request::Run => {
            let report = worker::work_queue(desktop, true)?;
            let jobs = desktop.db(|s| s.jobs())?;
            Ok(
                json!({"jobs":jobs,"queued":jobs.iter().filter(|job|job.state=="queued").count(),"drain":report}),
            )
        }
        Request::OfflineEpisode { .. }
        | Request::CastPlan { .. }
        | Request::BrainPlan { .. }
        | Request::DryRun { .. }
        | Request::Workspace => {
            anyhow::bail!("Read workspace status before opening the database")
        }
    }
}

/// Three series steps use the app's own AI brain. Without one, an outside agent can still go on.
fn write_it_yourself(error: anyhow::Error, series: Id) -> anyhow::Error {
    if format!("{error:#}").contains(crate::basalt::NO_BRAIN) {
        anyhow::anyhow!("This step uses the app's own AI brain, and this PC has none. You do not need it: run series_next series={series} and write the text yourself. Rendering, look and export_episode need no brain either.")
    } else {
        error
    }
}

/// A clip spec from a script or GODO. Every clip of a project renders at the project's size,
/// whatever width and height the request carries (an agent may guess a size of its own).
pub(crate) fn project_sized(desktop: &Desktop, series: Id, mut spec: Value) -> Result<RenderSpec> {
    let film = desktop.db(|s| s.film(series))?;
    let (width, height) = film.resolution.render_size(film.aspect);
    if let Some(fields) = spec.as_object_mut() {
        fields.insert("width".into(), width.into());
        fields.insert("height".into(), height.into());
    }
    Ok(serde_json::from_value(spec)?)
}

fn default_true() -> bool {
    true
}

/// The size a Studio render of a project's episode takes when its spec names none: the project's
/// shape at its render size, or at 1080p for a picture (a reference picture should be sharp).
fn project_size(desktop: &Desktop, episode: Id, spec: &RenderSpec) -> Result<(u16, u16)> {
    desktop.db(|store| {
        let film = store.film(store.episode_series(episode)?)?;
        let resolution = if spec.still_output() {
            ingod_contracts::FilmResolution::P1080
        } else {
            film.resolution
        };
        Ok(resolution.render_size(film.aspect))
    })
}

fn encode(value: impl Serialize) -> Result<Value> {
    Ok(serde_json::to_value(value)?)
}
