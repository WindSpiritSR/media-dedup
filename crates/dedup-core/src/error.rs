use thiserror::Error;

#[derive(Debug, Error)]
pub enum DedupError {
    #[error("Invalid configuration: {0}")]
    Config(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("FFmpeg or FFprobe is unavailable: {0}")]
    FfmpegUnavailable(String),

    #[error("FFmpeg execution failed: {0}")]
    FfmpegFailed(String),

    #[error("Image processing error: {0}")]
    Image(#[from] image::ImageError),

    #[error("ONNX inference error: {0}")]
    Onnx(String),

    #[error("Model file not found: {0}")]
    ModelMissing(String),

    #[error("Local feature verification error: {0}")]
    LocalVerify(String),

    #[error("Cache error: {0}")]
    Cache(String),

    #[error("Serialization error: {0}")]
    Serialization(String),

    #[error("Pipeline cancelled by user")]
    Cancelled,
}

pub type DedupResult<T> = Result<T, DedupError>;
