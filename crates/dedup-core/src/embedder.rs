use fast_image_resize as fir;
use image::{DynamicImage, GenericImageView};
use ort::environment::Environment;
use ort::ep::ExecutionProvider as _;
use ort::session::{Session, builder::GraphOptimizationLevel};
use ort::value::Tensor;
use std::path::Path;
use std::sync::OnceLock;

static ORT_ENV: OnceLock<Environment> = OnceLock::new();

fn get_or_init_env(ort_dylib_path: Option<&Path>) -> DedupResult<&'static Environment> {
    if let Some(env) = ORT_ENV.get() {
        return Ok(env);
    }

    let builder = if let Some(path) = ort_dylib_path {
        ort::init_from(path).map_err(|e| DedupError::Onnx(e.to_string()))?
    } else {
        let default_lib = default_ort_lib_name();
        ort::init_from(default_lib).map_err(|e| DedupError::Onnx(e.to_string()))?
    };

    let env = builder
        .with_name("media-dedup")
        .build()
        .map_err(|e| DedupError::Onnx(e.to_string()))?;
    let _ = ORT_ENV.set(env);
    ORT_ENV
        .get()
        .ok_or_else(|| DedupError::Onnx("Failed to initialize ONNX Runtime environment".into()))
}

fn default_ort_lib_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    }
}

use crate::constants::{
    CLIP_EMBEDDING_DIM, CLIP_MODEL_FILENAME, CLIP_NORM_MEAN, CLIP_NORM_STD, DEFAULT_FRAME_SIZE,
    DINOV2_EMBEDDING_DIM, DINOV2_MODEL_FILENAME, DINOV2_NORM_MEAN, DINOV2_NORM_STD,
};
use crate::error::{DedupError, DedupResult};
use crate::types::{ComputeDevice, EmbedderBackbone, NormalizedEmbedding};

#[derive(Debug, Clone)]
pub enum ExecutionBranch {
    Gpu { device: ComputeDevice },
    Cpu { fallback_reason: Option<String> },
}

/// Unified GPU/CPU capability check for any ONNX-accelerated pipeline stage.
pub fn resolve_execution_branch(
    requested: ComputeDevice,
    ort_dylib_path: Option<&Path>,
    required_gpu_model: Option<(&Path, &str)>,
) -> DedupResult<ExecutionBranch> {
    let _ = get_or_init_env(ort_dylib_path)?;

    if requested == ComputeDevice::Cpu {
        return Ok(ExecutionBranch::Cpu {
            fallback_reason: None,
        });
    }

    if let Some((model_path, label)) = required_gpu_model
        && !model_path.is_file()
    {
        return Ok(ExecutionBranch::Cpu {
            fallback_reason: Some(format!(
                "未检测到 {label} 模型（{}），已回退到 CPU",
                model_path.display()
            )),
        });
    }

    #[cfg(target_os = "windows")]
    if matches!(
        requested,
        ComputeDevice::Auto | ComputeDevice::DirectMl | ComputeDevice::Cuda
    ) {
        if ort::ep::DirectML::is_available().unwrap_or(false) {
            return Ok(ExecutionBranch::Gpu {
                device: ComputeDevice::DirectMl,
            });
        }
        return Ok(ExecutionBranch::Cpu {
            fallback_reason: Some(
                "当前 ONNX Runtime 为纯 CPU 构建（不支持 DirectML），已回退到 CPU 推理；如需 GPU 加速请在「运行资源」中安装 GPU 版 ONNX Runtime"
                    .to_string(),
            ),
        });
    }

    #[cfg(target_os = "macos")]
    if matches!(requested, ComputeDevice::Auto | ComputeDevice::CoreMl) {
        return Ok(ExecutionBranch::Gpu {
            device: ComputeDevice::CoreMl,
        });
    }

    Ok(ExecutionBranch::Cpu {
        fallback_reason: Some("当前平台无可用 GPU 加速后端，已回退到 CPU 推理".to_string()),
    })
}

pub struct VisualEmbedder {
    session: Session,
    backbone: EmbedderBackbone,
    batch_size: usize,
    embedding_dim: usize,
    active_device: ComputeDevice,
    fallback_reason: Option<String>,
}

impl VisualEmbedder {
    pub fn load_for_branch(
        model_dir: &Path,
        backbone: EmbedderBackbone,
        branch: &ExecutionBranch,
        batch_size: usize,
        ort_dylib_path: Option<&Path>,
    ) -> DedupResult<Self> {
        let device = match branch {
            ExecutionBranch::Gpu { device } => *device,
            ExecutionBranch::Cpu { .. } => ComputeDevice::Cpu,
        };
        Self::load(model_dir, backbone, device, batch_size, ort_dylib_path)
    }

    pub fn load(
        model_dir: &Path,
        backbone: EmbedderBackbone,
        device: ComputeDevice,
        batch_size: usize,
        ort_dylib_path: Option<&Path>,
    ) -> DedupResult<Self> {
        let (filename, embedding_dim) = match backbone {
            EmbedderBackbone::Clip => (CLIP_MODEL_FILENAME, CLIP_EMBEDDING_DIM),
            EmbedderBackbone::Dinov2 => (DINOV2_MODEL_FILENAME, DINOV2_EMBEDDING_DIM),
        };
        let model_path = model_dir.join(filename);
        if !model_path.is_file() {
            return Err(DedupError::ModelMissing(model_path.display().to_string()));
        }

        let (session, active_device, fallback_reason) =
            build_session(&model_path, device, ort_dylib_path)?;
        let effective_batch_size = resolve_effective_batch_size(&session, batch_size);

        Ok(Self {
            session,
            backbone,
            batch_size: effective_batch_size,
            embedding_dim,
            active_device,
            fallback_reason,
        })
    }

    pub fn active_device(&self) -> ComputeDevice {
        self.active_device
    }

    pub fn fallback_reason(&self) -> Option<&str> {
        self.fallback_reason.as_deref()
    }

    pub fn embedding_dim(&self) -> usize {
        self.embedding_dim
    }

    pub fn embed_frames(&mut self, frames: &[DynamicImage]) -> DedupResult<NormalizedEmbedding> {
        self.embed_frames_with_progress(frames, |_, _| {})
    }

    pub fn embed_frames_with_progress<F>(
        &mut self,
        frames: &[DynamicImage],
        mut on_progress: F,
    ) -> DedupResult<NormalizedEmbedding>
    where
        F: FnMut(usize, usize),
    {
        if frames.is_empty() {
            return Err(DedupError::Onnx("Cannot embed empty frame sequence".into()));
        }

        let total_frames = frames.len();
        on_progress(0, total_frames);

        let mut pooled = vec![0.0_f32; self.embedding_dim];
        let mut total_count = 0usize;

        for chunk in frames.chunks(self.batch_size) {
            let (shape, flat) = preprocess_batch(chunk, self.backbone);
            let input_value =
                Tensor::from_array((shape, flat)).map_err(|e| DedupError::Onnx(e.to_string()))?;

            let outputs = self
                .session
                .run(ort::inputs![input_value])
                .map_err(|e| DedupError::Onnx(e.to_string()))?;

            let (_, output_data) = outputs[0]
                .try_extract_tensor::<f32>()
                .map_err(|e| DedupError::Onnx(e.to_string()))?;

            for row in output_data.chunks_exact(self.embedding_dim) {
                let norm_row = NormalizedEmbedding::from_raw(row.to_vec());
                for (acc, val) in pooled.iter_mut().zip(norm_row.as_slice()) {
                    *acc += *val;
                }
                total_count += 1;
            }
            on_progress(total_count.min(total_frames), total_frames);
        }

        if total_count > 0 {
            let scale = 1.0 / total_count as f32;
            for v in &mut pooled {
                *v *= scale;
            }
        }
        Ok(NormalizedEmbedding::from_raw(pooled))
    }
}

pub(crate) fn build_session(
    model_path: &Path,
    requested: ComputeDevice,
    ort_dylib_path: Option<&Path>,
) -> DedupResult<(Session, ComputeDevice, Option<String>)> {
    let env = get_or_init_env(ort_dylib_path)?;

    let mut builder = Session::builder(env)
        .map_err(|e| DedupError::Onnx(e.to_string()))?
        .with_optimization_level(GraphOptimizationLevel::All)
        .map_err(|e| DedupError::Onnx(e.to_string()))?;

    let mut active_device = ComputeDevice::Cpu;
    let mut fallback_reason = None;

    #[cfg(target_os = "windows")]
    if matches!(
        requested,
        ComputeDevice::Auto | ComputeDevice::DirectMl | ComputeDevice::Cuda
    ) {
        if ort::ep::DirectML::is_available().unwrap_or(false) {
            match builder
                .clone()
                .with_execution_providers([ort::ep::DirectML::default().build()])
            {
                Ok(b) => {
                    builder = b;
                    active_device = ComputeDevice::DirectMl;
                }
                Err(err) => {
                    fallback_reason = Some(format!(
                        "DirectML (GPU) 初始化失败（{err}），已回退到 CPU 推理"
                    ));
                }
            }
        } else {
            fallback_reason = Some(
                "当前 ONNX Runtime 为纯 CPU 构建（不支持 DirectML），已回退到 CPU 推理；如需 GPU 加速请在「运行资源」中安装 GPU 版 ONNX Runtime"
                    .to_string(),
            );
        }
    }

    #[cfg(target_os = "macos")]
    if matches!(requested, ComputeDevice::Auto | ComputeDevice::CoreMl) {
        match builder
            .clone()
            .with_execution_providers([ort::ep::CoreML::default().build()])
        {
            Ok(b) => {
                builder = b;
                active_device = ComputeDevice::CoreMl;
            }
            Err(err) => {
                fallback_reason = Some(format!("CoreML 初始化失败（{err}），已回退到 CPU 推理"));
            }
        }
    }

    let _ = requested;
    let session = builder
        .commit_from_file(model_path)
        .map_err(|e| DedupError::Onnx(e.to_string()))?;

    Ok((session, active_device, fallback_reason))
}

fn resolve_effective_batch_size(session: &Session, requested: usize) -> usize {
    let requested = requested.max(1);
    if let Some(input) = session.inputs().first()
        && let ort::value::ValueType::Tensor { shape, .. } = input.dtype()
        && let Some(&batch_dim) = shape.first()
        && batch_dim == 1
    {
        return 1;
    }
    requested
}

fn preprocess_batch(frames: &[DynamicImage], backbone: EmbedderBackbone) -> ([usize; 4], Vec<f32>) {
    let size = DEFAULT_FRAME_SIZE as usize;
    let plane_len = size * size;
    let frame_len = 3 * plane_len;
    let mut flat = vec![0.0_f32; frames.len() * frame_len];

    let (mean, std) = match backbone {
        EmbedderBackbone::Clip => (CLIP_NORM_MEAN, CLIP_NORM_STD),
        EmbedderBackbone::Dinov2 => (DINOV2_NORM_MEAN, DINOV2_NORM_STD),
    };

    for (b_idx, img) in frames.iter().enumerate() {
        let prepared = resize_and_center_crop(img, DEFAULT_FRAME_SIZE);
        let rgb = prepared.to_rgb8();
        let base = b_idx * frame_len;
        for (x, y, pixel) in rgb.enumerate_pixels() {
            let offset = y as usize * size + x as usize;
            flat[base + offset] = (f32::from(pixel[0]) / 255.0 - mean[0]) / std[0];
            flat[base + plane_len + offset] = (f32::from(pixel[1]) / 255.0 - mean[1]) / std[1];
            flat[base + 2 * plane_len + offset] = (f32::from(pixel[2]) / 255.0 - mean[2]) / std[2];
        }
    }

    ([frames.len(), 3, size, size], flat)
}

fn resize_and_center_crop(img: &DynamicImage, target: u32) -> DynamicImage {
    let (w, h) = img.dimensions();
    if w == target && h == target {
        return img.clone();
    }

    let scale = (target as f64 / w.min(h).max(1) as f64).max(1e-6);
    let new_w = ((w as f64 * scale).round() as u32).max(target);
    let new_h = ((h as f64 * scale).round() as u32).max(target);

    let rgb = img.to_rgb8();
    let resized = match fir::images::ImageRef::new(w, h, rgb.as_raw(), fir::PixelType::U8x3) {
        Ok(src) => {
            let mut dst = fir::images::Image::new(new_w, new_h, fir::PixelType::U8x3);
            let mut resizer = fir::Resizer::new();
            let opts = fir::ResizeOptions::new()
                .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::CatmullRom));
            if resizer.resize(&src, &mut dst, Some(&opts)).is_ok() {
                image::ImageBuffer::<image::Rgb<u8>, Vec<u8>>::from_raw(
                    new_w,
                    new_h,
                    dst.into_vec(),
                )
                .map(DynamicImage::ImageRgb8)
                .unwrap_or_else(|| {
                    img.resize_exact(new_w, new_h, image::imageops::FilterType::CatmullRom)
                })
            } else {
                img.resize_exact(new_w, new_h, image::imageops::FilterType::CatmullRom)
            }
        }
        Err(_) => img.resize_exact(new_w, new_h, image::imageops::FilterType::CatmullRom),
    };

    let crop_x = (new_w.saturating_sub(target)) / 2;
    let crop_y = (new_h.saturating_sub(target)) / 2;
    resized.crop_imm(crop_x, crop_y, target, target)
}
