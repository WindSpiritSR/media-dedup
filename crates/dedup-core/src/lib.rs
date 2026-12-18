pub mod audio;
pub mod cache;
pub mod config;
pub mod constants;
pub mod embedder;
pub mod error;
pub mod extractor;
pub mod hasher;
pub mod indexer;
pub mod local_verify;
pub mod pipeline;
pub mod reporter;
pub mod types;

pub use config::{DedupConfig, classify_media, discover_media};
pub use error::{DedupError, DedupResult};
pub use pipeline::run_pipeline;
pub use reporter::{DuplicateGroup, DuplicateMediaItem, ReportData, ReportSummary};
pub use types::{
    AnalysisPhase, ComputeDevice, ConfidenceLevel, DeleteMode, EmbedderBackbone, LogLevel,
    MediaCategory, MediaMetadata, NormalizedEmbedding, PipelineEvent, SamplingMode,
};
