use dedup_core::constants::{
    DEFAULT_AUDIO_THRESHOLD, DEFAULT_BATCH_SIZE, DEFAULT_CHECK_AUDIO, DEFAULT_CLIP_THRESHOLD,
    DEFAULT_FAST_HASH, DEFAULT_INTERVAL_SECS, DEFAULT_LOCAL_MATCH_THRESHOLD,
    DEFAULT_SAMPLE_FRAMES_COUNT, DEFAULT_TOP_K, DEFAULT_VERIFY_FRAMES,
};
use dedup_core::{ComputeDevice, DeleteMode, EmbedderBackbone, ReportData, SamplingMode};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppScreen {
    Workflow,
    Tasks,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkflowStep {
    Select,
    Config,
    Detect,
    Report,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LanguageCode {
    #[default]
    Zh,
    En,
}

impl LanguageCode {
    pub fn as_locale(self) -> &'static str {
        match self {
            Self::Zh => "zh",
            Self::En => "en",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MirrorPreset {
    #[default]
    Official,
    CnMirror,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickSelectStrategy {
    Largest,
    HighestResolution,
    LongestDuration,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectionDefaults {
    pub backbone: EmbedderBackbone,
    pub device: ComputeDevice,
    pub sampling_mode: SamplingMode,
    pub interval_secs: f64,
    pub sample_frames_count: usize,
    pub fast_hash: bool,
    pub clip_threshold: f32,
    pub local_match_threshold: f32,
    pub top_k: usize,
    pub batch_size: usize,
    pub verify_frames: usize,
    #[serde(default)]
    pub check_audio: bool,
    #[serde(default = "default_audio_threshold")]
    pub audio_threshold: f32,
}

fn default_audio_threshold() -> f32 {
    DEFAULT_AUDIO_THRESHOLD
}

impl Default for DetectionDefaults {
    fn default() -> Self {
        Self {
            backbone: EmbedderBackbone::Clip,
            device: ComputeDevice::Auto,
            sampling_mode: SamplingMode::Interval,
            interval_secs: DEFAULT_INTERVAL_SECS,
            sample_frames_count: DEFAULT_SAMPLE_FRAMES_COUNT,
            fast_hash: DEFAULT_FAST_HASH,
            clip_threshold: DEFAULT_CLIP_THRESHOLD,
            local_match_threshold: DEFAULT_LOCAL_MATCH_THRESHOLD,
            top_k: DEFAULT_TOP_K,
            batch_size: DEFAULT_BATCH_SIZE,
            verify_frames: DEFAULT_VERIFY_FRAMES,
            check_audio: DEFAULT_CHECK_AUDIO,
            audio_threshold: DEFAULT_AUDIO_THRESHOLD,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeSettings {
    pub language: LanguageCode,
    pub theme: ThemeMode,
    pub delete_mode: DeleteMode,
    pub allow_delete_fallback: bool,
    pub mirror_preset: MirrorPreset,
    pub output_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub model_dir: PathBuf,
    pub custom_ffmpeg_path: Option<PathBuf>,
    pub custom_ffprobe_path: Option<PathBuf>,
    pub custom_ort_path: Option<PathBuf>,
    #[serde(default = "default_auto_check_update")]
    pub auto_check_update: bool,
    #[serde(default)]
    pub auto_update: bool,
    pub defaults: DetectionDefaults,
}

fn default_auto_check_update() -> bool {
    true
}

impl RuntimeSettings {
    pub fn resolve_path(&self, app_root: &Path, path: &Path) -> PathBuf {
        let joined = if path.is_absolute() {
            path.to_path_buf()
        } else {
            app_root.join(path)
        };
        clean_path(&joined)
    }
}

/// Lexically normalizes a path by removing `.` segments, folding `..` where possible,
/// and unifying platform separators without requiring the path to exist on disk.
fn clean_path(path: &Path) -> PathBuf {
    use std::path::Component;

    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else if !matches!(
                    out.components().next_back(),
                    Some(Component::RootDir | Component::Prefix(_))
                ) {
                    out.push(comp);
                }
            }
            other => out.push(other),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

pub fn resolve_app_root() -> PathBuf {
    if let Ok(cwd) = std::env::current_dir()
        && cwd.join("Cargo.toml").is_file()
    {
        return cwd;
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        return dir.to_path_buf();
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

impl Default for RuntimeSettings {
    fn default() -> Self {
        Self {
            language: LanguageCode::Zh,
            theme: ThemeMode::Dark,
            delete_mode: DeleteMode::Trash,
            allow_delete_fallback: false,
            mirror_preset: MirrorPreset::Official,
            output_dir: PathBuf::from("results"),
            cache_dir: PathBuf::from("cache"),
            model_dir: PathBuf::from("models"),
            custom_ffmpeg_path: None,
            custom_ffprobe_path: None,
            custom_ort_path: None,
            auto_check_update: true,
            auto_update: false,
            defaults: DetectionDefaults::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTask {
    pub id: String,
    pub created_unix: i64,
    pub scan_dir: String,
    pub report: ReportData,
    pub keep_by_group: HashMap<usize, HashSet<PathBuf>>,
}

pub fn app_data_dir() -> PathBuf {
    ProjectDirs::from("com", "local", "media-dedup")
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("./.media-dedup"))
}

pub fn load_settings() -> RuntimeSettings {
    let path = app_data_dir().join("settings.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_settings(settings: &RuntimeSettings) -> Result<(), String> {
    let dir = app_data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(dir.join("settings.json"), json).map_err(|e| e.to_string())
}

pub fn load_tasks() -> Vec<SavedTask> {
    let path = app_data_dir().join("tasks.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_tasks(tasks: &[SavedTask]) -> Result<(), String> {
    let dir = app_data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(tasks).map_err(|e| e.to_string())?;
    fs::write(dir.join("tasks.json"), json).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_path_cleans_cur_and_parent_dirs() {
        let settings = RuntimeSettings::default();
        let root = Path::new("D:\\MediaDedup");
        assert_eq!(
            settings.resolve_path(root, Path::new("./models")),
            PathBuf::from("D:\\MediaDedup\\models")
        );
        assert_eq!(
            settings.resolve_path(root, Path::new("sub/../models")),
            PathBuf::from("D:\\MediaDedup\\models")
        );
    }
}
