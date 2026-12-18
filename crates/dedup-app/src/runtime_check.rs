use dedup_core::constants::{CLIP_MODEL_FILENAME, DINOV2_MODEL_FILENAME, XFEAT_MODEL_FILENAME};
use futures_util::StreamExt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::constants::{
    CLIP_ONNX_HF_PATH, CN_GITHUB_MIRROR, CN_HF_MIRROR, DEFAULT_GITHUB_MIRROR, DEFAULT_HF_ENDPOINT,
    DINOV2_ONNX_HF_PATH, FFMPEG_WIN_ZIP_PATH, ORT_WIN_DML_NUPKG_URL, ORT_WIN_ZIP_PATH,
    XFEAT_ONNX_HF_PATH,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrtVariant {
    DirectMl,
    Cpu,
}
use crate::state::{MirrorPreset, RuntimeSettings};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceSource {
    Managed,
    Custom,
    SystemPath,
    Missing,
}

#[derive(Debug, Clone)]
pub struct BinaryCheckStatus {
    pub available: bool,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub source: ResourceSource,
}

#[derive(Debug, Clone)]
pub struct ModelCheckStatus {
    pub name: &'static str,
    pub filename: &'static str,
    pub hf_subpath: &'static str,
    pub available: bool,
    pub path: PathBuf,
    pub size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct RuntimeCheckReport {
    pub ffmpeg: BinaryCheckStatus,
    pub ffprobe: BinaryCheckStatus,
    pub ort_lib: BinaryCheckStatus,
    pub models: Vec<ModelCheckStatus>,
    pub accelerator_label: &'static str,
}

impl RuntimeCheckReport {
    pub fn is_ready_for_detection(&self) -> bool {
        let has_backbone = self
            .models
            .iter()
            .any(|m| m.available && m.filename != XFEAT_MODEL_FILENAME);
        let has_xfeat = self
            .models
            .iter()
            .any(|m| m.available && m.filename == XFEAT_MODEL_FILENAME);
        self.ffmpeg.available && self.ort_lib.available && has_backbone && has_xfeat
    }
}

pub fn check_runtime_resources(app_root: &Path, settings: &RuntimeSettings) -> RuntimeCheckReport {
    let ffmpeg = check_binary(
        app_root,
        "ffmpeg",
        settings.custom_ffmpeg_path.as_deref(),
        &["-version"],
    );
    let ffprobe = check_binary(
        app_root,
        "ffprobe",
        settings.custom_ffprobe_path.as_deref(),
        &["-version"],
    );
    let ort_lib = check_ort_library(app_root, settings.custom_ort_path.as_deref());

    let model_dir = settings.resolve_path(app_root, &settings.model_dir);
    let clip_path = model_dir.join(CLIP_MODEL_FILENAME);
    let dino_path = model_dir.join(DINOV2_MODEL_FILENAME);
    let xfeat_path = model_dir.join(XFEAT_MODEL_FILENAME);
    let models = vec![
        ModelCheckStatus {
            name: "CLIP ViT-B/32",
            filename: CLIP_MODEL_FILENAME,
            hf_subpath: CLIP_ONNX_HF_PATH,
            available: clip_path.is_file(),
            size_bytes: fs::metadata(&clip_path).map(|m| m.len()).unwrap_or(0),
            path: clip_path,
        },
        ModelCheckStatus {
            name: "DINOv2 Small",
            filename: DINOV2_MODEL_FILENAME,
            hf_subpath: DINOV2_ONNX_HF_PATH,
            available: dino_path.is_file(),
            size_bytes: fs::metadata(&dino_path).map(|m| m.len()).unwrap_or(0),
            path: dino_path,
        },
        ModelCheckStatus {
            name: "XFeat 局部特征 (GPU)",
            filename: XFEAT_MODEL_FILENAME,
            hf_subpath: XFEAT_ONNX_HF_PATH,
            available: xfeat_path.is_file(),
            size_bytes: fs::metadata(&xfeat_path).map(|m| m.len()).unwrap_or(0),
            path: xfeat_path,
        },
    ];

    RuntimeCheckReport {
        ffmpeg,
        ffprobe,
        ort_lib,
        models,
        accelerator_label: detect_accelerator_label(),
    }
}

fn check_binary(
    app_root: &Path,
    tool: &str,
    custom: Option<&Path>,
    version_args: &[&str],
) -> BinaryCheckStatus {
    let exe_name = if cfg!(target_os = "windows") {
        format!("{tool}.exe")
    } else {
        tool.to_string()
    };

    let managed = app_root.join("runtime").join("ffmpeg").join(&exe_name);
    if managed.is_file()
        && let Some(ver) = probe_version(&managed, version_args)
    {
        return BinaryCheckStatus {
            available: true,
            path: Some(managed),
            version: Some(ver),
            source: ResourceSource::Managed,
        };
    }

    if let Some(c) = custom.filter(|p| p.is_file())
        && let Some(ver) = probe_version(c, version_args)
    {
        return BinaryCheckStatus {
            available: true,
            path: Some(c.to_path_buf()),
            version: Some(ver),
            source: ResourceSource::Custom,
        };
    }

    let sys_cmd = Path::new(&exe_name);
    if let Some(ver) = probe_version(sys_cmd, version_args) {
        return BinaryCheckStatus {
            available: true,
            path: Some(sys_cmd.to_path_buf()),
            version: Some(ver),
            source: ResourceSource::SystemPath,
        };
    }

    BinaryCheckStatus {
        available: false,
        path: None,
        version: None,
        source: ResourceSource::Missing,
    }
}

fn check_ort_library(app_root: &Path, custom: Option<&Path>) -> BinaryCheckStatus {
    let lib_name = if cfg!(target_os = "windows") {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    };

    let ort_dir = app_root.join("runtime").join("ort");
    let managed = ort_dir.join(lib_name);
    if managed.is_file() {
        let variant_label = fs::read_to_string(ort_dir.join(".ort-variant"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        return BinaryCheckStatus {
            available: true,
            path: Some(managed),
            version: variant_label,
            source: ResourceSource::Managed,
        };
    }

    if let Some(c) = custom.filter(|p| p.is_file()) {
        return BinaryCheckStatus {
            available: true,
            path: Some(c.to_path_buf()),
            version: None,
            source: ResourceSource::Custom,
        };
    }

    BinaryCheckStatus {
        available: false,
        path: None,
        version: None,
        source: ResourceSource::Missing,
    }
}

fn probe_version(bin: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let first = raw.lines().next().map(str::trim).unwrap_or_default();
    if first.is_empty() {
        return None;
    }
    let cleaned = first.split(" Copyright").next().unwrap_or(first).trim();
    let concise = cleaned
        .strip_prefix("ffmpeg version ")
        .or_else(|| cleaned.strip_prefix("ffprobe version "))
        .unwrap_or(cleaned)
        .trim();
    Some(concise.to_string())
}

fn detect_accelerator_label() -> &'static str {
    if cfg!(target_os = "windows") {
        "DirectML (DX12) / CPU"
    } else if cfg!(target_os = "macos") {
        "CoreML (Metal/ANE) / CPU"
    } else {
        "CUDA / CPU"
    }
}

pub fn github_base_url(preset: MirrorPreset) -> &'static str {
    match preset {
        MirrorPreset::Official => DEFAULT_GITHUB_MIRROR,
        MirrorPreset::CnMirror => CN_GITHUB_MIRROR,
    }
}

pub fn hf_base_url(preset: MirrorPreset) -> &'static str {
    match preset {
        MirrorPreset::Official => DEFAULT_HF_ENDPOINT,
        MirrorPreset::CnMirror => CN_HF_MIRROR,
    }
}

pub async fn download_ffmpeg_windows(
    app_root: &Path,
    mirror: MirrorPreset,
    cancel: Arc<AtomicBool>,
    on_progress: impl Fn(u64, Option<u64>) + Send,
) -> Result<PathBuf, String> {
    let target_dir = app_root.join("runtime").join("ffmpeg");
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    let zip_path = target_dir.join("ffmpeg-download.zip");
    let url = format!("{}{FFMPEG_WIN_ZIP_PATH}", github_base_url(mirror));

    download_file_stream(&url, &zip_path, &cancel, on_progress).await?;
    extract_matching_files(
        &zip_path,
        &target_dir,
        &["ffmpeg.exe", "ffprobe.exe"],
        &cancel,
    )?;
    let _ = fs::remove_file(&zip_path);
    Ok(target_dir)
}

pub async fn download_ort_windows(
    app_root: &Path,
    variant: OrtVariant,
    mirror: MirrorPreset,
    cancel: Arc<AtomicBool>,
    on_progress: impl Fn(u64, Option<u64>) + Send,
) -> Result<PathBuf, String> {
    let target_dir = app_root.join("runtime").join("ort");
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    let zip_path = target_dir.join("ort-download.zip");
    let (url, required_path_part, variant_tag) = match variant {
        OrtVariant::DirectMl => (
            ORT_WIN_DML_NUPKG_URL.to_string(),
            Some("win-x64"),
            "GPU (DirectML)",
        ),
        OrtVariant::Cpu => (
            format!("{}{ORT_WIN_ZIP_PATH}", github_base_url(mirror)),
            None,
            "CPU",
        ),
    };

    download_file_stream(&url, &zip_path, &cancel, on_progress).await?;
    extract_matching_files_filtered(
        &zip_path,
        &target_dir,
        &["onnxruntime.dll", "onnxruntime_providers_shared.dll"],
        required_path_part,
        &cancel,
    )?;
    let _ = fs::write(target_dir.join(".ort-variant"), variant_tag);
    let _ = fs::remove_file(&zip_path);
    Ok(target_dir)
}

pub async fn download_onnx_model(
    model_dir: &Path,
    filename: &str,
    hf_subpath: &str,
    mirror: MirrorPreset,
    cancel: Arc<AtomicBool>,
    on_progress: impl Fn(u64, Option<u64>) + Send,
) -> Result<PathBuf, String> {
    fs::create_dir_all(model_dir).map_err(|e| e.to_string())?;
    let dest = model_dir.join(filename);
    let tmp = model_dir.join(format!("{filename}.tmp"));
    let url = format!("{}{hf_subpath}", hf_base_url(mirror));

    download_file_stream(&url, &tmp, &cancel, on_progress).await?;
    fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}

fn extract_matching_files(
    zip_path: &Path,
    target_dir: &Path,
    targets: &[&str],
    cancel: &AtomicBool,
) -> Result<(), String> {
    extract_matching_files_filtered(zip_path, target_dir, targets, None, cancel)
}

fn extract_matching_files_filtered(
    zip_path: &Path,
    target_dir: &Path,
    targets: &[&str],
    required_path_part: Option<&str>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let file = fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Download cancelled".into());
        }
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let entry_name = entry.name().to_string();
        if let Some(part) = required_path_part
            && !entry_name.contains(part)
        {
            continue;
        }
        let Some(base_name) = Path::new(&entry_name).file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if targets.contains(&base_name) {
            let mut out =
                fs::File::create(target_dir.join(base_name)).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

async fn download_file_stream(
    url: &str,
    dest: &Path,
    cancel: &AtomicBool,
    on_progress: impl Fn(u64, Option<u64>),
) -> Result<(), String> {
    let client = reqwest::Client::new();
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;

    let total = resp.content_length();
    let mut stream = resp.bytes_stream();
    let mut file = fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut downloaded = 0u64;

    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            return Err("Download cancelled".into());
        }
        let bytes = chunk.map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        downloaded += bytes.len() as u64;
        on_progress(downloaded, total);
    }
    Ok(())
}
