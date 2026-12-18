use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use crate::constants::{
    DEFAULT_AUDIO_THRESHOLD, DEFAULT_BATCH_SIZE, DEFAULT_CHECK_AUDIO, DEFAULT_CLIP_THRESHOLD,
    DEFAULT_EFFECTIVE_FRAME_THRESHOLD, DEFAULT_FAST_HASH, DEFAULT_FRAME_SIZE,
    DEFAULT_INTERVAL_SECS, DEFAULT_LARGE_VIDEO_INTERVAL_SECS, DEFAULT_LOCAL_MATCH_THRESHOLD,
    DEFAULT_MAX_DURATION_SECS, DEFAULT_MAX_FILE_SIZE_BYTES, DEFAULT_MIN_DURATION_SECS,
    DEFAULT_SAMPLE_FRAMES_COUNT, DEFAULT_TOP_K, DEFAULT_VERIFY_FRAMES, DEFAULT_WORKERS,
    IMAGE_EXTENSIONS, VIDEO_EXTENSIONS,
};
use crate::error::{DedupError, DedupResult};
use crate::types::{ComputeDevice, EmbedderBackbone, MediaCategory, SamplingMode};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DedupConfig {
    pub input_dir: PathBuf,
    pub explicit_files: Option<Vec<PathBuf>>,
    pub output_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub model_dir: PathBuf,
    pub thumbnail_dir: PathBuf,
    pub interval_secs: f64,
    pub clip_threshold: f32,
    pub local_match_threshold: f32,
    pub top_k: usize,
    pub batch_size: usize,
    pub device: ComputeDevice,
    pub backbone: EmbedderBackbone,
    pub sampling_mode: SamplingMode,
    pub sample_frames_count: usize,
    pub fast_hash: bool,
    pub workers: usize,
    pub resume: bool,
    pub min_duration_secs: f64,
    pub verify_frames: usize,
    pub frame_size: u32,
    pub max_file_size_bytes: u64,
    pub max_duration_secs: f64,
    pub large_video_interval_secs: f64,
    pub effective_frame_threshold: f32,
    pub ffmpeg_path: Option<PathBuf>,
    pub ffprobe_path: Option<PathBuf>,
    pub ort_dylib_path: Option<PathBuf>,
    pub use_hw_decode: bool,
    pub check_audio: bool,
    pub audio_threshold: f32,
}

impl DedupConfig {
    pub fn with_input_dir(input_dir: PathBuf) -> Self {
        Self {
            input_dir,
            explicit_files: None,
            output_dir: PathBuf::from("./results"),
            cache_dir: PathBuf::from("./cache"),
            model_dir: PathBuf::from("./models"),
            thumbnail_dir: PathBuf::from("./cache/thumbnails"),
            interval_secs: DEFAULT_INTERVAL_SECS,
            clip_threshold: DEFAULT_CLIP_THRESHOLD,
            local_match_threshold: DEFAULT_LOCAL_MATCH_THRESHOLD,
            top_k: DEFAULT_TOP_K,
            batch_size: DEFAULT_BATCH_SIZE,
            device: ComputeDevice::Auto,
            backbone: EmbedderBackbone::Clip,
            sampling_mode: SamplingMode::Interval,
            sample_frames_count: DEFAULT_SAMPLE_FRAMES_COUNT,
            fast_hash: DEFAULT_FAST_HASH,
            workers: DEFAULT_WORKERS,
            resume: true,
            min_duration_secs: DEFAULT_MIN_DURATION_SECS,
            verify_frames: DEFAULT_VERIFY_FRAMES,
            frame_size: DEFAULT_FRAME_SIZE,
            max_file_size_bytes: DEFAULT_MAX_FILE_SIZE_BYTES,
            max_duration_secs: DEFAULT_MAX_DURATION_SECS,
            large_video_interval_secs: DEFAULT_LARGE_VIDEO_INTERVAL_SECS,
            effective_frame_threshold: DEFAULT_EFFECTIVE_FRAME_THRESHOLD,
            ffmpeg_path: None,
            ffprobe_path: None,
            ort_dylib_path: None,
            use_hw_decode: true,
            check_audio: DEFAULT_CHECK_AUDIO,
            audio_threshold: DEFAULT_AUDIO_THRESHOLD,
        }
    }

    pub fn validate(&self) -> DedupResult<()> {
        if self.explicit_files.is_none() && !self.input_dir.is_dir() {
            return Err(DedupError::Config(format!(
                "Input directory does not exist: {}",
                self.input_dir.display()
            )));
        }
        if self.interval_secs <= 0.0 {
            return Err(DedupError::Config("interval_secs must be > 0".into()));
        }
        if !(0.0..=1.0).contains(&self.clip_threshold) {
            return Err(DedupError::Config(
                "clip_threshold must be in [0, 1]".into(),
            ));
        }
        if !(0.0..=1.0).contains(&self.local_match_threshold) {
            return Err(DedupError::Config(
                "local_match_threshold must be in [0, 1]".into(),
            ));
        }
        if !(0.0..=1.0).contains(&self.audio_threshold) {
            return Err(DedupError::Config(
                "audio_threshold must be in [0, 1]".into(),
            ));
        }
        if self.top_k == 0 || self.batch_size == 0 || self.workers == 0 {
            return Err(DedupError::Config(
                "top_k, batch_size, and workers must be > 0".into(),
            ));
        }
        if self.sample_frames_count == 0 || self.verify_frames == 0 || self.frame_size == 0 {
            return Err(DedupError::Config(
                "sample_frames_count, verify_frames, and frame_size must be > 0".into(),
            ));
        }
        if self.min_duration_secs < 0.0 {
            return Err(DedupError::Config(
                "min_duration_secs cannot be negative".into(),
            ));
        }
        Ok(())
    }
}

pub fn classify_media(path: &Path) -> MediaCategory {
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return MediaCategory::Unknown;
    };
    let lower = ext.to_ascii_lowercase();
    if VIDEO_EXTENSIONS.contains(&lower.as_str()) {
        MediaCategory::Video
    } else if IMAGE_EXTENSIONS.contains(&lower.as_str()) {
        MediaCategory::Image
    } else {
        MediaCategory::Unknown
    }
}

pub fn discover_media(config: &DedupConfig) -> Vec<(PathBuf, MediaCategory)> {
    if let Some(files) = &config.explicit_files {
        return files
            .iter()
            .filter(|p| p.is_file())
            .filter_map(|p| {
                let cat = classify_media(p);
                (cat != MediaCategory::Unknown).then(|| (p.clone(), cat))
            })
            .collect();
    }

    let mut items = Vec::new();
    for entry in WalkDir::new(&config.input_dir)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.into_path();
        let cat = classify_media(&path);
        if cat != MediaCategory::Unknown {
            items.push((path, cat));
        }
    }
    items.sort_by(|a, b| a.0.cmp(&b.0));
    items
}
