pub const APP_VERSION: &str = env!("APP_VERSION");
pub const GITHUB_REPO_OWNER: &str = "WindSpiritSR";
pub const GITHUB_REPO_NAME: &str = "media-dedup";

pub const WINDOW_DEFAULT_WIDTH: f32 = 1200.0;
pub const WINDOW_DEFAULT_HEIGHT: f32 = 780.0;
pub const MAX_LOG_LINES: usize = 400;

pub const DEFAULT_GITHUB_MIRROR: &str = "https://github.com";
pub const CN_GITHUB_MIRROR: &str = "https://gh-proxy.com/https://github.com";
pub const DEFAULT_HF_ENDPOINT: &str = "https://huggingface.co";
pub const CN_HF_MIRROR: &str = "https://hf-mirror.com";

pub const FFMPEG_WIN_ZIP_PATH: &str =
    "/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";

pub const ORT_WIN_ZIP_PATH: &str =
    "/microsoft/onnxruntime/releases/download/v1.22.0/onnxruntime-win-x64-1.22.0.zip";
pub const ORT_WIN_DML_NUPKG_URL: &str =
    "https://www.nuget.org/api/v2/package/Microsoft.ML.OnnxRuntime.DirectML/1.22.0";

pub const CLIP_ONNX_HF_PATH: &str =
    "/Xenova/clip-vit-base-patch32/resolve/main/onnx/vision_model.onnx";
pub const DINOV2_ONNX_HF_PATH: &str =
    "/sefaburak/dinov2-small-onnx/resolve/main/dinov2_vits14.onnx";
pub const XFEAT_ONNX_HF_PATH: &str =
    "/kornia/ONNX_models/resolve/main/models/kornia.feature.xfeat.XFeat_256x256.onnx";
