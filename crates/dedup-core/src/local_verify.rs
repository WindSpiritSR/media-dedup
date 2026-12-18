use image::DynamicImage;
use ort::session::Session;
use ort::value::Tensor;
use std::path::Path;

use crate::constants::{
    NORM_EPS, SIFT_LOWE_RATIO, SIFT_MAX_CROSS_FRAMES, SIFT_MIN_GOOD_MATCHES, VERIFY_FRAME_MAX_DIM,
    XFEAT_DESCRIPTOR_DIM, XFEAT_INPUT_SIZE, XFEAT_MIN_COSINE_SIM, XFEAT_MODEL_FILENAME,
    XFEAT_TOP_K_KEYPOINTS,
};
use crate::embedder::{ExecutionBranch, build_session, resolve_execution_branch};
use crate::error::{DedupError, DedupResult};
use crate::types::{ComputeDevice, ConfidenceLevel};

const SIFT_OCTAVES: usize = 3;
const SIFT_SCALES: usize = 3;

#[derive(Debug, Clone, Copy)]
pub struct LocalVerificationResult {
    pub match_rate: f32,
    pub valid_frames: usize,
    pub total_frames: usize,
    pub confidence: ConfidenceLevel,
}

pub enum LocalSequenceFeatures {
    Sift(Vec<Vec<pure_sift::SiftFeature>>),
    XFeat(Vec<Vec<[f32; XFEAT_DESCRIPTOR_DIM]>>),
}

pub struct XFeatExtractor {
    session: Session,
    active_device: ComputeDevice,
}

impl XFeatExtractor {
    /// Load XFeat ONNX on an already-validated GPU branch.
    pub fn load_gpu(
        model_dir: &Path,
        device: ComputeDevice,
        ort_dylib_path: Option<&Path>,
    ) -> DedupResult<Self> {
        let model_path = model_dir.join(XFEAT_MODEL_FILENAME);
        if !model_path.is_file() {
            return Err(DedupError::ModelMissing(model_path.display().to_string()));
        }
        let (session, active_device, fallback) =
            build_session(&model_path, device, ort_dylib_path)?;
        if active_device == ComputeDevice::Cpu {
            return Err(DedupError::Onnx(
                fallback.unwrap_or_else(|| "XFeat GPU 不可用".to_string()),
            ));
        }
        Ok(Self {
            session,
            active_device,
        })
    }

    /// Resolve whether XFeat GPU can run; returns `None` when CPU fallback is required.
    pub fn try_load_gpu(
        model_dir: &Path,
        device: ComputeDevice,
        ort_dylib_path: Option<&Path>,
    ) -> Option<Self> {
        let model_path = model_dir.join(XFEAT_MODEL_FILENAME);
        match resolve_execution_branch(
            device,
            ort_dylib_path,
            Some((&model_path, "XFeat 局部特征")),
        ) {
            Ok(ExecutionBranch::Gpu { device: gpu_dev }) => {
                Self::load_gpu(model_dir, gpu_dev, ort_dylib_path).ok()
            }
            _ => None,
        }
    }

    pub fn active_device(&self) -> ComputeDevice {
        self.active_device
    }

    pub fn extract_sequence(
        &mut self,
        frames: &[DynamicImage],
    ) -> DedupResult<LocalSequenceFeatures> {
        let sampled = subsample_evenly(frames, SIFT_MAX_CROSS_FRAMES);
        let mut seq = Vec::with_capacity(sampled.len());
        for frame in sampled {
            seq.push(self.extract_single_frame(frame)?);
        }
        Ok(LocalSequenceFeatures::XFeat(seq))
    }

    fn extract_single_frame(
        &mut self,
        img: &DynamicImage,
    ) -> DedupResult<Vec<[f32; XFEAT_DESCRIPTOR_DIM]>> {
        let (shape, flat) = preprocess_xfeat_frame(img);
        let input_value =
            Tensor::from_array((shape, flat)).map_err(|e| DedupError::Onnx(e.to_string()))?;

        let outputs = self
            .session
            .run(ort::inputs![input_value])
            .map_err(|e| DedupError::Onnx(e.to_string()))?;

        let mut desc_map: Option<(usize, usize, Vec<f32>)> = None;
        let mut heat_map: Option<(usize, usize, Vec<f32>)> = None;

        for i in 0..outputs.len() {
            let Ok((out_shape, data)) = outputs[i].try_extract_tensor::<f32>() else {
                continue;
            };
            let dims: &[i64] = out_shape;
            if dims.len() == 4 && dims[1] == XFEAT_DESCRIPTOR_DIM as i64 {
                let h = dims[2].max(1) as usize;
                let w = dims[3].max(1) as usize;
                desc_map = Some((h, w, data.to_vec()));
            } else if dims.len() == 4 && dims[1] == 1 {
                let h = dims[2].max(1) as usize;
                let w = dims[3].max(1) as usize;
                heat_map = Some((h, w, data.to_vec()));
            }
        }

        let Some((dh, dw, feats)) = desc_map else {
            return Err(DedupError::Onnx(
                "XFeat ONNX output missing 64-channel descriptor map".into(),
            ));
        };

        let spatial_cells = dh * dw;
        if feats.len() < XFEAT_DESCRIPTOR_DIM * spatial_cells {
            return Ok(Vec::new());
        }

        let mut scored_cells: Vec<(usize, f32)> = (0..spatial_cells)
            .map(|idx| {
                let score = match &heat_map {
                    Some((hh, hw, hdata)) if *hh == dh && *hw == dw && idx < hdata.len() => {
                        hdata[idx]
                    }
                    _ => 1.0,
                };
                (idx, score)
            })
            .collect();

        scored_cells.sort_by(|a, b| b.1.total_cmp(&a.1));
        scored_cells.truncate(XFEAT_TOP_K_KEYPOINTS);

        let mut descriptors = Vec::with_capacity(scored_cells.len());
        for (cell_idx, score) in scored_cells {
            if heat_map.is_some() && score <= 0.02 {
                continue;
            }
            let mut desc = [0.0_f32; XFEAT_DESCRIPTOR_DIM];
            let mut norm_sq = 0.0_f32;
            for (c, slot) in desc.iter_mut().enumerate() {
                let val = feats[c * spatial_cells + cell_idx];
                *slot = val;
                norm_sq += val * val;
            }
            let inv_norm = 1.0 / norm_sq.sqrt().max(NORM_EPS);
            for slot in &mut desc {
                *slot *= inv_norm;
            }
            descriptors.push(desc);
        }

        Ok(descriptors)
    }
}

pub struct LocalFeatureVerifier {
    pub effective_frame_threshold: f32,
}

impl LocalFeatureVerifier {
    pub fn new(effective_frame_threshold: f32) -> Self {
        Self {
            effective_frame_threshold,
        }
    }

    pub fn extract_sift_sequence(&self, frames: &[DynamicImage]) -> LocalSequenceFeatures {
        let sampled = subsample_evenly(frames, SIFT_MAX_CROSS_FRAMES);
        let feats = sampled.iter().map(|f| extract_sift_features(f)).collect();
        LocalSequenceFeatures::Sift(feats)
    }

    pub fn verify_precomputed(
        &self,
        seq_a: &LocalSequenceFeatures,
        seq_b: &LocalSequenceFeatures,
    ) -> LocalVerificationResult {
        match (seq_a, seq_b) {
            (LocalSequenceFeatures::Sift(fa), LocalSequenceFeatures::Sift(fb)) => {
                self.score_frame_pairs(fa, fb, match_sift_pair)
            }
            (LocalSequenceFeatures::XFeat(fa), LocalSequenceFeatures::XFeat(fb)) => {
                self.score_frame_pairs(fa, fb, match_xfeat_pair)
            }
            _ => LocalVerificationResult {
                match_rate: 0.0,
                valid_frames: 0,
                total_frames: 0,
                confidence: ConfidenceLevel::Low,
            },
        }
    }

    pub fn verify_frame_sequences(
        &self,
        frames_a: &[DynamicImage],
        frames_b: &[DynamicImage],
    ) -> LocalVerificationResult {
        if frames_a.is_empty() || frames_b.is_empty() {
            return LocalVerificationResult {
                match_rate: 0.0,
                valid_frames: 0,
                total_frames: 0,
                confidence: ConfidenceLevel::Low,
            };
        }
        let seq_a = self.extract_sift_sequence(frames_a);
        let seq_b = self.extract_sift_sequence(frames_b);
        self.verify_precomputed(&seq_a, &seq_b)
    }

    fn score_frame_pairs<T, F>(
        &self,
        feats_a: &[Vec<T>],
        feats_b: &[Vec<T>],
        matcher: F,
    ) -> LocalVerificationResult
    where
        F: Fn(&[T], &[T]) -> f32,
    {
        if feats_a.is_empty() || feats_b.is_empty() {
            return LocalVerificationResult {
                match_rate: 0.0,
                valid_frames: 0,
                total_frames: 0,
                confidence: ConfidenceLevel::Low,
            };
        }

        let mut valid_frames = 0usize;
        let total_frames = feats_a.len();

        for kp_a in feats_a {
            let mut best_frame_score = 0.0_f32;
            for kp_b in feats_b {
                let score = matcher(kp_a, kp_b);
                best_frame_score = best_frame_score.max(score);
                if best_frame_score >= self.effective_frame_threshold {
                    break;
                }
            }
            if best_frame_score >= self.effective_frame_threshold {
                valid_frames += 1;
            }
        }

        let match_rate = if total_frames > 0 {
            valid_frames as f32 / total_frames as f32
        } else {
            0.0
        };

        LocalVerificationResult {
            match_rate,
            valid_frames,
            total_frames,
            confidence: ConfidenceLevel::from_match_rate(match_rate),
        }
    }
}

fn preprocess_xfeat_frame(img: &DynamicImage) -> ([usize; 4], Vec<f32>) {
    let size = XFEAT_INPUT_SIZE as usize;
    let plane_len = size * size;
    let mut flat = vec![0.0_f32; 3 * plane_len];

    let resized = if img.width() != XFEAT_INPUT_SIZE || img.height() != XFEAT_INPUT_SIZE {
        img.resize_exact(
            XFEAT_INPUT_SIZE,
            XFEAT_INPUT_SIZE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img.clone()
    };
    let rgb = resized.to_rgb8();

    for (y, x, px) in rgb.enumerate_pixels() {
        let idx = (y as usize) * size + (x as usize);
        flat[idx] = f32::from(px[0]) / 255.0;
        flat[plane_len + idx] = f32::from(px[1]) / 255.0;
        flat[2 * plane_len + idx] = f32::from(px[2]) / 255.0;
    }

    ([1, 3, size, size], flat)
}

fn match_xfeat_pair(
    feats_a: &[[f32; XFEAT_DESCRIPTOR_DIM]],
    feats_b: &[[f32; XFEAT_DESCRIPTOR_DIM]],
) -> f32 {
    if feats_a.len() < SIFT_MIN_GOOD_MATCHES || feats_b.len() < SIFT_MIN_GOOD_MATCHES {
        return 0.0;
    }

    let mut good_matches = 0usize;
    for da in feats_a {
        let mut best = -1.0_f32;
        let mut second = -1.0_f32;
        for db in feats_b {
            let mut dot = 0.0_f32;
            for (x, y) in da.iter().zip(db.iter()) {
                dot += x * y;
            }
            if dot > best {
                second = best;
                best = dot;
            } else if dot > second {
                second = dot;
            }
        }
        if best >= XFEAT_MIN_COSINE_SIM && (best - second) >= 0.02 {
            good_matches += 1;
        }
    }

    if good_matches < SIFT_MIN_GOOD_MATCHES {
        return 0.0;
    }
    let denom = feats_a.len().min(feats_b.len()).max(1) as f32;
    (good_matches as f32 / denom).clamp(0.0, 1.0)
}

fn extract_sift_features(img: &DynamicImage) -> Vec<pure_sift::SiftFeature> {
    let resized = if img.width().max(img.height()) > VERIFY_FRAME_MAX_DIM {
        img.resize(
            VERIFY_FRAME_MAX_DIM,
            VERIFY_FRAME_MAX_DIM,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img.clone()
    };

    let gray = resized.to_luma8();
    let arr = pure_sift::luma_to_array2(&gray);
    pure_sift::extract_sift_features(
        &arr,
        SIFT_OCTAVES,
        SIFT_SCALES,
        pure_sift::DEFAULT_CONTRAST_THRESHOLD,
    )
}

fn match_sift_pair(feats_a: &[pure_sift::SiftFeature], feats_b: &[pure_sift::SiftFeature]) -> f32 {
    if feats_a.len() < SIFT_MIN_GOOD_MATCHES || feats_b.len() < SIFT_MIN_GOOD_MATCHES {
        return 0.0;
    }

    let matches = pure_sift::match_descriptors(feats_a, feats_b, SIFT_LOWE_RATIO);
    if matches.len() < SIFT_MIN_GOOD_MATCHES {
        return 0.0;
    }

    let (inliers, _) =
        pure_sift::filter_matches_ransac(&matches, pure_sift::DEFAULT_RANSAC_REPROJ_THRESHOLD);

    let denom = feats_a.len().min(feats_b.len()).max(1) as f32;
    (inliers.len() as f32 / denom).clamp(0.0, 1.0)
}

fn subsample_evenly(frames: &[DynamicImage], max_count: usize) -> Vec<&DynamicImage> {
    if frames.len() <= max_count {
        return frames.iter().collect();
    }
    (0..max_count)
        .map(|i| {
            let idx = (i * (frames.len() - 1)) / (max_count - 1).max(1);
            &frames[idx]
        })
        .collect()
}
