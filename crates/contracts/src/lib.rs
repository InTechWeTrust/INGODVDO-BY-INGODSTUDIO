// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.

use serde::{Deserialize, Serialize};

mod brain;
mod story;
pub use story::*;

/// Longest clip, in seconds, a long video in the standalone studio may run (5 minutes).
pub const MAX_LONG_SECONDS: u16 = 300;
mod budget;
pub use brain::*;
mod faces;
pub use faces::*;
mod standby;
pub use standby::*;
mod native;
pub use native::*;
mod guidance;
mod render;
pub use budget::MemoryBudget;
pub mod cost;
pub use guidance::*;
pub use render::*;

mod wardrobe;
pub use wardrobe::*;

mod visual_qc;
pub use visual_qc::*;

mod audit;
pub use audit::*;
mod continuity;
pub use continuity::*;
mod layout;
pub use layout::*;

/// Spoken language of a project's dubbing when none was chosen.
pub const DEFAULT_DUB_LANGUAGE: &str = "th";

fn default_dub_language() -> String {
    DEFAULT_DUB_LANGUAGE.to_owned()
}

pub type Id = i64;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Aspect {
    #[default]
    Wide,
    Vertical,
    Square,
    // Existing projects can keep their original canvas.
    Scope,
}

impl Aspect {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wide => "wide",
            Self::Vertical => "vertical",
            Self::Square => "square",
            Self::Scope => "scope",
        }
    }

    pub fn render_size(self) -> (u16, u16) {
        FilmResolution::P720.render_size(self)
    }

    pub fn export_size(self) -> (u16, u16) {
        FilmResolution::P720.export_size(self)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FilmResolution {
    P480,
    #[default]
    P720,
    P1080,
}

impl FilmResolution {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::P480 => "p480",
            Self::P720 => "p720",
            Self::P1080 => "p1080",
        }
    }

    pub fn export_size(self, aspect: Aspect) -> (u16, u16) {
        let (wide, short, scope) = match self {
            Self::P480 => (854, 480, 1128),
            Self::P720 => (1280, 720, 1692),
            Self::P1080 => (1920, 1080, 2538),
        };
        match aspect {
            Aspect::Wide => (wide, short),
            Aspect::Vertical => (short, wide),
            Aspect::Square => (short, short),
            Aspect::Scope => (scope, short),
        }
    }

    pub fn render_size(self, aspect: Aspect) -> (u16, u16) {
        let (width, height) = self.export_size(aspect);
        (width.div_ceil(16) * 16, height.div_ceil(16) * 16)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FilmSettings {
    pub title: String,
    pub description: String,
    pub theme: String,
    pub aspect: Aspect,
    pub resolution: FilmResolution,
    /// Language the characters speak in (ISO 639-1, e.g. "th"); can change later.
    #[serde(default = "default_dub_language")]
    pub dub_language: String,
    /// Main model file for clips that do not pick their own ("" = Auto).
    #[serde(default)]
    pub main_model: String,
    /// A realistic or cinematic look: the Seedream LoRA goes on H3 Image pictures that have none.
    /// Video takes its realism from the main model (10ErosMax Turbo).
    #[serde(default)]
    pub realistic: bool,
}

/// The main model a video clip uses when neither the clip, the project nor Settings picks one and
/// it is installed: 10ErosMax 8-step Turbo v1.0, the standard for realistic vertical drama.
pub const DEFAULT_VIDEO_MODEL: &str = "10Eros_Max_8stepTurbo_v1.0_ref2va_orthfix_int8.safetensors";
/// The LoRA a realistic project puts on H3 Image pictures, its strength and trigger word.
pub const REALISM_STILL_LORA: (&str, f32, &str) = ("Seedreamstyle_H3_Resume_6K.safetensors", 0.8, "seedreamstyle.");

impl Default for FilmSettings {
    fn default() -> Self {
        Self {
            title: String::new(),
            description: String::new(),
            theme: String::new(),
            aspect: Aspect::default(),
            resolution: FilmResolution::default(),
            dub_language: default_dub_language(),
            main_model: String::new(),
            realistic: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    TextVideo,
    ImageVideo,
    FirstLast,
    Reference,
    TalkingImage,
    CharacterSwap,
    LongVideo,
    Still,
    EditStill,
    /// FaceFix was removed in 1.9.1 with its face detector. Kept so older projects still load.
    FaceFix,
    /// SeedVR2 was removed in 1.0.0. Older records that used it read as RelayVSR.
    #[serde(alias = "seed_vr2")]
    RelayVsr,
    Inpaint,
    Remake,
}

/// Why a FaceFix can no longer be made or run.
pub const FACEFIX_REMOVED: &str = "FaceFix ถูกเอาออกจากแอปแล้วตั้งแต่ v1.9.1 · FaceFix was removed in v1.9.1";

impl Mode {
    pub fn is_still(self) -> bool {
        matches!(self, Self::Still | Self::EditStill)
    }

    pub fn is_upscale(self) -> bool {
        matches!(self, Self::RelayVsr)
    }

    pub fn is_canvas_repair(self) -> bool {
        matches!(self, Self::Inpaint | Self::FaceFix)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Audio {
    #[default]
    Silent,
    Generate,
    Guide,
    External,
    /// The characters' voices: the app speaks the clip's lines with each character's voice and the
    /// picture follows that sound (lip-sync). Resolved to `External` before Tela runs; a clip with
    /// no spoken lines falls back to `Generate`.
    Cast,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct RenderSpec {
    pub mode: Mode,
    pub prompt: String,
    pub negative: String,
    pub width: u16,
    pub height: u16,
    pub seconds: u16,
    pub fps: u16,
    pub steps: Option<u16>,
    pub seed: i64,
    pub audio: Audio,
    pub references: Vec<String>,
    pub first_frame: Option<String>,
    pub last_frame: Option<String>,
    pub input: Option<String>,
    pub mask: Option<String>,
    pub audio_file: Option<String>,
    pub output_still: bool,
    pub loras: Vec<String>,
    pub vram_gib: Option<u16>,
    pub ram_gib: Option<u16>,
    #[serde(skip_serializing_if = "RenderOptions::is_default")]
    pub options: RenderOptions,
}

impl Default for RenderSpec {
    fn default() -> Self {
        Self {
            mode: Mode::TextVideo,
            prompt: String::new(),
            negative: String::new(),
            width: 1280,
            height: 720,
            seconds: 3,
            fps: 24,
            steps: None,
            seed: -1,
            audio: Audio::Silent,
            references: Vec::new(),
            first_frame: None,
            last_frame: None,
            input: None,
            mask: None,
            audio_file: None,
            output_still: false,
            loras: Vec::new(),
            vram_gib: None,
            ram_gib: None,
            options: RenderOptions::default(),
        }
    }
}

impl RenderSpec {
    pub fn still_output(&self) -> bool {
        self.mode.is_still()
            || (self.output_still && (self.mode.is_upscale() || self.mode.is_canvas_repair()))
    }

    pub fn supports_warm(&self) -> bool {
        !self.still_output()
            && !self.mode.is_upscale()
            && !self.mode.is_canvas_repair()
            && self.mode != Mode::Remake
            && self.options.storyboard.is_empty()
            && self.options.finish.is_none()
            && self.options.latent.is_none()
            && !self.options.live_preview
            && self.options.plato_key.is_none()
            && self.options.ref_tokens.is_default()
            && self.options.native.is_default()
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Review {
    #[default]
    Pending,
    Passed,
    NeedsFix,
}

impl Review {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Passed => "passed",
            Self::NeedsFix => "needs_fix",
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Series {
    pub id: Id,
    pub title: String,
    pub description: String,
    pub aspect: Aspect,
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub resolution: FilmResolution,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default = "default_dub_language")]
    pub dub_language: String,
    #[serde(default)]
    pub main_model: String,
    #[serde(default)]
    pub realistic: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Episode {
    pub id: Id,
    pub series_id: Id,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub number: i64,
    /// Hunt automatically (seeds, then rewritten takes) when Smart Audit fails a take.
    pub automatic_repair: bool,
    /// Smart Audit checks every finished take.
    pub auto_qc: bool,
    pub final_artifact: Option<String>,
    #[serde(default)]
    pub cover: Option<String>,
    /// Renders a clip may use in a hunt, the first included.
    #[serde(default = "default_hunt_seeds")]
    pub hunt_seeds: u8,
    /// Prompt versions a hunt may try, the first included.
    #[serde(default = "default_hunt_takes")]
    pub hunt_takes: u8,
}

fn default_hunt_seeds() -> u8 {
    DEFAULT_HUNT_SEEDS
}

fn default_hunt_takes() -> u8 {
    DEFAULT_HUNT_TAKES
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverKind {
    Film,
    Episode,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Scene {
    pub id: Id,
    pub episode_id: Id,
    pub number: i64,
    pub title: String,
    pub description: String,
    pub hidden: bool,
    pub skipped: bool,
    pub shots: Vec<Shot>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Shot {
    pub id: Id,
    pub scene_id: Id,
    pub number: i64,
    pub title: String,
    pub spec: RenderSpec,
    #[serde(default)]
    pub spec_revision: i64,
    pub continues_from: Option<Id>,
    /// A continuing clip carries the previous clip's last frames into its render (Tela carry)
    /// instead of opening on its last frame only.
    #[serde(default)]

    pub selected_take: Option<Id>,
    pub takes: Vec<Take>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Take {
    pub id: Id,
    pub shot_id: Id,
    pub job_id: Id,
    pub attempt: i64,
    pub artifact: String,
    pub thumbnail: Option<String>,
    pub tail: Option<String>,
    pub source_take: Option<Id>,
    pub derived_from: Option<Id>,
    pub review: Review,
    pub notes: String,
    pub duration: f64,
    pub stale: bool,
    pub accepts_latent: bool,
    pub spec: RenderSpec,
    /// Smart Audit's scores for this take.
    #[serde(default)]
    pub audit: Option<AuditReport>,
    /// Render number within its hunt (1 = the first render) and prompt version.
    #[serde(default)]
    pub hunt_seed: i64,
    #[serde(default)]
    pub hunt_take: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Job {
    pub id: Id,
    pub shot_id: Id,
    pub episode_id: Id,
    pub series_id: Id,
    pub attempt: i64,
    pub spec: RenderSpec,
    pub state: String,
    pub worker: Option<String>,
    pub error: Option<String>,
    pub source_take: Option<Id>,
    pub derived_from: Option<Id>,
    pub elapsed_ms: Option<i64>,
    pub peak_vram_mib: Option<i64>,
    pub shot_title: String,
    pub take_id: Option<Id>,
    pub started_ms: Option<i64>,
    pub blocked: Option<String>,
    #[serde(default)]
    pub stage: Option<String>,
    /// Picture of the finished take, for the queue page.
    #[serde(default)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub scene_number: i64,
    #[serde(default)]
    pub shot_number: i64,
    /// Higher runs first among queued jobs.
    #[serde(default)]
    pub priority: i64,
    /// First take of the hunt this job belongs to; None outside a hunt.
    #[serde(default)]
    pub hunt_root: Option<Id>,
    /// Render number within the hunt (1 = the first render) and prompt version (1 = as written).
    #[serde(default)]
    pub hunt_seed: i64,
    #[serde(default)]
    pub hunt_take: i64,
    /// Rewrite the prompt from Smart Audit's findings before rendering.
    #[serde(default)]
    pub prompt_fix: bool,
    /// The take this job hunts after; its audit says what to fix.
    #[serde(default)]
    pub repair_of: Option<Id>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Board {
    pub projects: Vec<Series>,
    pub episodes: Vec<Episode>,
    #[serde(default)]
    pub studio_episode: Option<Id>,
    pub scenes: Vec<Scene>,
    pub jobs: Vec<Job>,
    pub reports: Vec<EpisodeReport>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EpisodeReport {
    pub episode_id: Id,
    /// All clip slots, including still output and clips in hidden or skipped scenes.
    #[serde(default)]
    pub clips: i64,
    pub required: i64,
    pub rendered: i64,
    pub passed: i64,
    pub needs_fix: i64,
    pub seconds: f64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub brain: BrainSettings,
    /// Retired (the old face scan). Kept so saved settings still load.
    pub face_detector: String,
    pub tela_binary: String,
    pub lsplug_binary: String,
    pub budget: MemoryBudget,
    pub model_root: String,
    /// Optional: an existing Tela model folder (diffusion_models, text_encoders, vae, loras…) used
    /// instead of `Models\Diffusion`, so a collection kept elsewhere is read in place.
    pub diffusion_folder: String,
    pub ffmpeg_binary: String,
    pub ffprobe_binary: String,
    pub director_cli: String,
    pub director_args: Vec<String>,
    pub director_model: String,
    pub prompt_model: String,
    pub text_encoder: String,
    pub qc_cli: String,
    pub qc_args: Vec<String>,
    #[serde(alias = "fl2va_checkpoint")]
    pub fl2va_model: String,
    #[serde(alias = "ref2va_checkpoint")]
    pub ref2va_model: String,
    #[serde(alias = "image_checkpoint")]
    pub image_model: String,
    pub image_vae: String,
    /// Who draws character sheets: "" or "tela" (Tela, the image model above, queued) or
    /// "gpt_image" (GPT Image with the signed-in ChatGPT plan, drawn at once).
    pub sheet_engine: String,
    pub input_folder: String,
    #[serde(alias = "output_folder")]
    pub export_folder: String,
    /// Where each project keeps its own folder (pictures, covers, sound, clips, exports). Blank:
    /// `projects` in the program folder.
    pub projects_folder: String,
    pub speech: SpeechSettings,
    pub gpu_ids: Vec<String>,
    #[serde(alias = "warm_default", deserialize_with = "standby::read_mode")]
    pub model_standby: StandbyMode,
    /// Smart Audit weights and thresholds, and whether new clips lip-sync by default.
    pub audit: AuditSettings,
    /// The person's own standing instructions for GODO, set from the chat bar.
    pub godo_instructions: String,
    /// GODO's own brain, chosen in its chat panel. None: GODO uses the AI setting above.
    pub godo_brain: Option<BrainChoice>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct SpeechSettings {
    /// No longer used: nothing in the app runs on Python. Kept so settings saved by older versions
    /// still load.
    pub python: String,
    /// Optional paths set by the user; empty means look in the Models folder.
    /// Whisper large-v3 (ggml) for every language but Thai.
    pub asr_model: String,
    /// OpenThai2.1 ASR Edge for Thai.
    pub thai_asr_model: String,
    pub tts_model: String,
    pub stems_model: String,
    /// Lip-sync with the cloned voice itself, locked where the lines are spoken (exact words, no sound
    /// effects under them; H3 makes the sound outside that window). Off: each speaker's Voice Master
    /// is a voice reference and H3 makes the speech in that voice together with the sound effects,
    /// and moves the mouth with it.
    pub exact_voice: bool,
    /// audiocpp_server.exe of the Drama-3 Thai runtime; empty means Models\TTS\drama-3-thai\runtime.
    pub drama3_runtime: String,
    /// The person accepted the OpenThai Community License 1.1 (iApp Technology): free for research,
    /// personal use and for commercial use when the whole group earns USD 10 million a year or
    /// less; larger organisations need an Enterprise License. Thai speech to text downloads after this.
    pub openthai_terms: bool,
    /// The person accepted the Drama-3 Thai terms (Fish Audio Community License: own or consented
    /// voices only, no impersonation, deception or fraud). Thai lines use Drama-3 only after this.
    pub drama3_terms: bool,
    /// The Drama-3 Thai edition to speak with: empty means Any GPU (the default, small and runs on
    /// every card), "auto" the best edition that fits the card, else Max, Pro or Turbo.
    pub drama3_edition: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeechDevice {
    #[default]
    Cpu,
    Cuda,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Transcript {
    pub text: String,
    pub language: String,
    pub subtitle: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct VoiceMaster {
    pub id: String,
    pub name: String,
    pub text: String,
    pub file: String,
    #[serde(default)]
    pub output: String,
    /// 1 for the first voice with this name, 2 for the next … (worked out when listed).
    #[serde(default)]
    pub version: u32,
}

pub const DEFAULT_PROMPT_MODEL: &str = "qwen4-35b-a3b@basalt";

impl Settings {
    /// `model_root` is the one Models folder; each kind of model has its own folder in it. The
    /// Tela (Diffusion) models may live in a folder of their own when `diffusion_folder` is set.
    pub fn model_dir(&self, kind: ModelKind) -> std::path::PathBuf {
        if kind == ModelKind::Diffusion && self.diffusion_elsewhere() {
            return std::path::PathBuf::from(self.diffusion_folder.trim());
        }
        model_dir(&self.model_root, kind)
    }

    /// The Tela models are read from `diffusion_folder` rather than the Models folder.
    pub fn diffusion_elsewhere(&self) -> bool {
        !self.diffusion_folder.trim().is_empty()
    }

    pub fn prompt_model(&self) -> &str {
        if self.prompt_model.trim().is_empty() {
            DEFAULT_PROMPT_MODEL
        } else {
            self.prompt_model.trim()
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Device {
    pub id: String,
    pub uuid: String,
    pub name: String,
    pub total_mib: u64,
    pub used_mib: u64,
    pub temperature_c: Option<f32>,
    #[serde(default)]
    pub gpu_percent: Option<f32>,
    #[serde(default)]
    pub compute_capability: Option<f32>,
    pub enabled: bool,
}

impl Device {
    pub fn supports_nvfp4(&self) -> bool {
        self.compute_capability
            .is_some_and(|value| (12.0..13.0).contains(&value))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RuntimeStatus {
    pub data_root: String,
    #[serde(default)]
    pub temp_folder: String,
    pub devices: Vec<Device>,
    pub tela_ready: bool,
    #[serde(default)]
    pub model_standby: StandbyMode,
    #[serde(default)]
    pub standby_models: Vec<StandbyModel>,
    /// Every model in memory now: standby models, the local brain and other GPU programs.
    #[serde(default)]
    pub loaded_models: Vec<LoadedModel>,
    #[serde(default)]
    pub tela_version: Option<String>,
    #[serde(default)]
    pub recommended_tela: Option<String>,
    pub model_root_ready: bool,
    pub media_ready: bool,
    pub model_errors: Vec<(Mode, String)>,
    pub free_bytes: Option<u64>,
    #[serde(default)]
    pub waiting_for_worker: bool,
    #[serde(default)]
    pub cpu_percent: Option<f32>,
    #[serde(default)]
    pub ram_mib: Option<(u64, u64)>,
    /// The guide written for the person's own agent (AGENTS.md in the program folder), when it is there.
    #[serde(default)]
    pub agent_guide: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Asset {
    pub id: Id,
    pub series_id: Id,
    pub title: String,
    pub kind: String,
    pub version: Id,
    pub path: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StudioJob {
    pub job: Job,
    pub take: Option<Take>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct ModelChoices {
    #[serde(alias = "checkpoints")]
    pub models: Vec<String>,
    pub encoders: Vec<String>,
    #[serde(default)]
    pub plato_keys: Vec<String>,
    pub loras: Vec<String>,
    pub refmods: Vec<String>,
    pub dwd: Vec<String>,
    pub vaes: Vec<String>,
    #[serde(default)]
    pub latent: Vec<String>,
    #[serde(default)]
    pub dials: Vec<String>,
    #[serde(default)]
    pub patches: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct ModelInventory {
    pub root: String,
    pub free_bytes: Option<u64>,
    pub entries: Vec<ModelEntry>,
    pub log: Vec<String>,
    /// Folders and files at the top of the Models folder that are not a kind folder.
    #[serde(default)]
    pub unsorted: Vec<String>,
    /// Downloaded model files this scan moved from the top of the Models folder into place.
    #[serde(default)]
    pub placed: Vec<String>,
    /// Downloaded files with a model's name that could not be placed, and why.
    #[serde(default)]
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct ModelEntry {
    pub folder: String,
    pub file: String,
    pub group: String,
    pub name: String,
    pub bytes: Option<u64>,
    pub expected_bytes: Option<u64>,
    pub source: Option<String>,
    pub detail: Option<String>,
    #[serde(default)]
    pub license: ModelLicense,
    #[serde(default)]
    pub manual_install: bool,
    #[serde(default)]
    pub directory: bool,
    /// Part of the set the app uses by default (what "Fast install" fills in).
    #[serde(default)]
    pub needed: bool,
    /// The person must accept the model's terms themselves before it is installed or used.
    #[serde(default)]
    pub consent: bool,
    /// Ships inside the program folder (the installer put it there): it goes with the program,
    /// so it has no Remove button of its own.
    #[serde(default)]
    pub bundled: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct ModelLicense {
    pub name: String,
    pub usage: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StudioPreset {
    pub name: String,
    pub spec: RenderSpec,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct RenderLog {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_preview: Option<(Id, i64, String)>,
    pub command: Vec<String>,
    pub text: String,
    pub step: Option<u32>,
    pub steps: Option<u32>,
    pub seconds_per_step: Option<f64>,
    pub progress_percent: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Video,
    Image,
    Audio,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    pub file: String,
    pub kind: Kind,
    pub track: u8,
    pub start: f64,
    pub trim: f64,
    pub duration: f64,
    pub speed: f64,
    pub volume: f64,
    pub fade: f64,
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl Clip {
    pub fn new(file: String, kind: Kind, start: f64, duration: f64) -> Self {
        Self {
            file,
            kind,
            start,
            duration,
            track: u8::from(kind == Kind::Audio),
            trim: 0.0,
            speed: 1.0,
            volume: 1.0,
            fade: 0.0,
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        }
    }

    pub fn split(&mut self, at: f64) -> Option<Self> {
        if !at.is_finite() || at < 0.04 || self.duration - at < 0.04 || self.fade > 0.0 {
            return None;
        }
        let remainder = Self {
            start: self.start + at,
            trim: if self.kind == Kind::Image {
                self.trim
            } else {
                self.trim + at * self.speed
            },
            duration: self.duration - at,
            ..self.clone()
        };
        self.duration = at;
        Some(remainder)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Timeline {
    pub width: u16,
    pub height: u16,
    pub clips: Vec<Clip>,
    pub subtitles: Option<String>,
    #[serde(default)]
    pub revision: u32,
    /// The colour grade over the whole cut: "" none, "kdrama-half" (the house default, the
    /// K-drama look mixed half with the picture) or "kdrama" (the full look).
    #[serde(default)]
    pub grade: String,
}

/// The grade a default cut gets (GODO and the CLI assemble with it): half K-drama.
pub const DEFAULT_GRADE: &str = "kdrama-half";

impl Default for Timeline {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            clips: Vec::new(),
            subtitles: None,
            revision: 0,
            grade: String::new(),
        }
    }
}
