pub const DEFAULT_INTERVAL_SECS: f64 = 2.0;
pub const DEFAULT_CLIP_THRESHOLD: f32 = 0.85;
pub const DEFAULT_LOCAL_MATCH_THRESHOLD: f32 = 0.20;
pub const DEFAULT_TOP_K: usize = 20;
pub const DEFAULT_BATCH_SIZE: usize = 32;
pub const DEFAULT_SAMPLE_FRAMES_COUNT: usize = 8;
pub const DEFAULT_FAST_HASH: bool = true;
pub const DEFAULT_WORKERS: usize = 4;
pub const DEFAULT_CHECK_AUDIO: bool = false;
pub const DEFAULT_AUDIO_THRESHOLD: f32 = 0.85;
pub const DEFAULT_MIN_DURATION_SECS: f64 = 0.1;
pub const DEFAULT_VERIFY_FRAMES: usize = 5;
pub const DEFAULT_FRAME_SIZE: u32 = 224;
pub const DEFAULT_MAX_FILE_SIZE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const DEFAULT_MAX_DURATION_SECS: f64 = 2.0 * 60.0 * 60.0;
pub const DEFAULT_LARGE_VIDEO_INTERVAL_SECS: f64 = 6.0;
pub const DEFAULT_EFFECTIVE_FRAME_THRESHOLD: f32 = 0.15;

pub const CLIP_MODEL_FILENAME: &str = "clip-vit-base-patch32-vision.onnx";
pub const CLIP_EMBEDDING_DIM: usize = 512;
pub const CLIP_NORM_MEAN: [f32; 3] = [0.48145466, 0.4578275, 0.40821073];
pub const CLIP_NORM_STD: [f32; 3] = [0.26862954, 0.261_302_6, 0.275_777_1];

pub const DINOV2_MODEL_FILENAME: &str = "dinov2-small.onnx";
pub const DINOV2_EMBEDDING_DIM: usize = 384;
pub const DINOV2_NORM_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
pub const DINOV2_NORM_STD: [f32; 3] = [0.229, 0.224, 0.225];

pub const XFEAT_MODEL_FILENAME: &str = "xfeat-256x256.onnx";
pub const XFEAT_INPUT_SIZE: u32 = 256;
pub const XFEAT_DESCRIPTOR_DIM: usize = 64;
pub const XFEAT_TOP_K_KEYPOINTS: usize = 128;
pub const XFEAT_MIN_COSINE_SIM: f32 = 0.80;

pub const NORM_EPS: f32 = 1e-12;

pub const MIN_LUMA_MEAN: f32 = 8.0;
pub const MAX_LUMA_MEAN: f32 = 247.0;
pub const MIN_FRAME_STD: f32 = 10.0;

pub const DHASH_SIZE: u32 = 8;
pub const DHASH_MAX_HAMMING_DISTANCE: u32 = 5;
pub const PERCENT_SAMPLE_POSITIONS: [f64; 8] = [0.10, 0.22, 0.35, 0.48, 0.60, 0.72, 0.82, 0.90];

pub const VERIFY_FRAME_MAX_DIM: u32 = 320;
pub const SIFT_LOWE_RATIO: f32 = 0.75;
pub const SIFT_MIN_GOOD_MATCHES: usize = 4;
pub const SIFT_MAX_CROSS_FRAMES: usize = 8;
pub const HIGH_CONFIDENCE_RATE: f32 = 0.50;
pub const MEDIUM_CONFIDENCE_RATE: f32 = 0.20;

pub const THUMBNAIL_MAX_WIDTH: u32 = 320;
pub const THUMBNAIL_JPEG_QUALITY: u8 = 80;
pub const CACHE_DB_FILENAME: &str = "fingerprints.redb";
pub const REPORT_FILENAME: &str = "report.json";

pub const BOUNDED_FRAME_QUEUE_CAPACITY: usize = 16;

pub const AUDIO_SAMPLE_RATE: u32 = 8000;
pub const AUDIO_MAX_SECS: u32 = 600;
pub const AUDIO_FFT_SIZE: usize = 512;
pub const AUDIO_HOP_SIZE: usize = 256;
pub const AUDIO_NUM_BANDS: usize = 16;
pub const AUDIO_SEGMENTS: usize = 64;
pub const AUDIO_SILENCE_RMS: f32 = 1e-4;

pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "flv", "wmv", "webm", "ts", "m4v", "mpg", "mpeg", "3gp", "vob",
    "rm", "rmvb", "asf",
];

pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp"];
