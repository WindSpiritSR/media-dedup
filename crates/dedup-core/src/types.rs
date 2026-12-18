use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::constants::{HIGH_CONFIDENCE_RATE, MEDIUM_CONFIDENCE_RATE, NORM_EPS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaCategory {
    Video,
    Image,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConfidenceLevel {
    Low,
    Medium,
    High,
}

impl ConfidenceLevel {
    pub fn from_match_rate(rate: f32) -> Self {
        if rate > HIGH_CONFIDENCE_RATE {
            Self::High
        } else if rate > MEDIUM_CONFIDENCE_RATE {
            Self::Medium
        } else {
            Self::Low
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ComputeDevice {
    #[default]
    Auto,
    DirectMl,
    CoreMl,
    Cuda,
    Cpu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum EmbedderBackbone {
    #[default]
    Clip,
    Dinov2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SamplingMode {
    #[default]
    Interval,
    Percent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DeleteMode {
    #[default]
    Trash,
    Permanent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnalysisPhase {
    Load,
    Extract,
    Embed,
    Index,
    Verify,
    Report,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PipelineEvent {
    Log {
        level: LogLevel,
        message: String,
    },
    Discovered {
        total_media: usize,
    },
    CacheHit {
        cached: usize,
        to_process: usize,
    },
    Progress {
        phase: AnalysisPhase,
        processed: usize,
        total: usize,
        current_file: Option<String>,
    },
    SubTaskProgress {
        phase: AnalysisPhase,
        current_file: String,
        processed: usize,
        total: usize,
    },
    CandidatesFound {
        dhash_pairs: usize,
        vector_pairs: usize,
    },
    Finished {
        report_path: PathBuf,
    },
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaMetadata {
    pub path: PathBuf,
    pub category: MediaCategory,
    pub file_size: u64,
    pub modified_unix_ms: i64,
    pub duration_seconds: f64,
    pub width: u32,
    pub height: u32,
    pub bitrate: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedEmbedding(Vec<f32>);

impl NormalizedEmbedding {
    pub fn from_raw(mut values: Vec<f32>) -> Self {
        let norm_sq: f32 = values.iter().map(|v| v * v).sum();
        let norm = norm_sq.sqrt().max(NORM_EPS);
        for v in &mut values {
            *v /= norm;
        }
        Self(values)
    }

    pub fn from_trusted_normalized(values: Vec<f32>) -> Self {
        Self(values)
    }

    pub fn as_slice(&self) -> &[f32] {
        &self.0
    }

    pub fn dim(&self) -> usize {
        self.0.len()
    }
}
