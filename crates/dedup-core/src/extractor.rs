use image::{DynamicImage, GenericImageView, ImageBuffer, Rgb};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::constants::{
    MAX_LUMA_MEAN, MIN_FRAME_STD, MIN_LUMA_MEAN, PERCENT_SAMPLE_POSITIONS, THUMBNAIL_JPEG_QUALITY,
    THUMBNAIL_MAX_WIDTH,
};
use crate::error::{DedupError, DedupResult};
use crate::types::{MediaCategory, MediaMetadata, SamplingMode};

#[derive(Debug, Clone)]
pub struct FrameExtractor {
    pub ffmpeg_bin: PathBuf,
    pub ffprobe_bin: PathBuf,
    pub frame_size: u32,
    pub use_hw_decode: bool,
}

impl FrameExtractor {
    pub fn new(
        ffmpeg_path: Option<&Path>,
        ffprobe_path: Option<&Path>,
        frame_size: u32,
        use_hw_decode: bool,
    ) -> Self {
        Self {
            ffmpeg_bin: ffmpeg_path
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(default_bin_name("ffmpeg"))),
            ffprobe_bin: ffprobe_path
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(default_bin_name("ffprobe"))),
            frame_size,
            use_hw_decode,
        }
    }

    pub fn verify_available(&self) -> DedupResult<()> {
        let ffmpeg_ok = Command::new(&self.ffmpeg_bin)
            .arg("-version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !ffmpeg_ok {
            return Err(DedupError::FfmpegUnavailable(format!(
                "Cannot execute {}",
                self.ffmpeg_bin.display()
            )));
        }
        Ok(())
    }

    pub fn probe_metadata(
        &self,
        path: &Path,
        category: MediaCategory,
        file_size: u64,
        modified_unix_ms: i64,
    ) -> DedupResult<MediaMetadata> {
        if category == MediaCategory::Image {
            let (width, height) = image::image_dimensions(path).unwrap_or((0, 0));
            return Ok(MediaMetadata {
                path: path.to_path_buf(),
                category,
                file_size,
                modified_unix_ms,
                duration_seconds: 0.0,
                width,
                height,
                bitrate: 0,
            });
        }

        let output = Command::new(&self.ffprobe_bin)
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height,bit_rate:format=duration,bit_rate",
                "-of",
                "json",
            ])
            .arg(path)
            .output();

        let Ok(out) = output else {
            return Ok(MediaMetadata {
                path: path.to_path_buf(),
                category,
                file_size,
                modified_unix_ms,
                duration_seconds: 0.0,
                width: 0,
                height: 0,
                bitrate: 0,
            });
        };

        if !out.status.success() {
            return Ok(MediaMetadata {
                path: path.to_path_buf(),
                category,
                file_size,
                modified_unix_ms,
                duration_seconds: 0.0,
                width: 0,
                height: 0,
                bitrate: 0,
            });
        }

        let parsed: serde_json::Value =
            serde_json::from_slice(&out.stdout).unwrap_or(serde_json::Value::Null);
        let stream = parsed
            .get("streams")
            .and_then(|s| s.as_array())
            .and_then(|arr| arr.first());
        let format = parsed.get("format");

        let width = stream
            .and_then(|s| s.get("width"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        let height = stream
            .and_then(|s| s.get("height"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        let duration_seconds = format
            .and_then(|f| f.get("duration"))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let bitrate = stream
            .and_then(|s| s.get("bit_rate"))
            .or_else(|| format.and_then(|f| f.get("bit_rate")))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        Ok(MediaMetadata {
            path: path.to_path_buf(),
            category,
            file_size,
            modified_unix_ms,
            duration_seconds,
            width,
            height,
            bitrate,
        })
    }

    pub fn extract_frames(
        &self,
        meta: &MediaMetadata,
        sampling_mode: SamplingMode,
        interval_secs: f64,
        sample_frames_count: usize,
        max_frames: Option<usize>,
    ) -> DedupResult<Vec<DynamicImage>> {
        self.extract_frames_with_progress(
            meta,
            sampling_mode,
            interval_secs,
            sample_frames_count,
            max_frames,
            None,
            |_, _| {},
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn extract_frames_with_progress<F>(
        &self,
        meta: &MediaMetadata,
        sampling_mode: SamplingMode,
        interval_secs: f64,
        sample_frames_count: usize,
        max_frames: Option<usize>,
        cancel: Option<&AtomicBool>,
        mut on_progress: F,
    ) -> DedupResult<Vec<DynamicImage>>
    where
        F: FnMut(usize, usize),
    {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(DedupError::Cancelled);
        }
        if meta.category == MediaCategory::Image {
            let img = image::ImageReader::open(&meta.path)?
                .with_guessed_format()?
                .decode()?;
            return Ok(vec![img]);
        }

        let frames = match sampling_mode {
            SamplingMode::Percent => self.extract_percent_frames(
                &meta.path,
                meta.duration_seconds,
                sample_frames_count,
                cancel,
                &mut on_progress,
            )?,
            SamplingMode::Interval => self.extract_interval_frames(
                &meta.path,
                meta.duration_seconds,
                interval_secs,
                max_frames,
                cancel,
                &mut on_progress,
            )?,
        };

        let valid: Vec<DynamicImage> = frames.into_iter().filter(is_informative_frame).collect();
        Ok(valid)
    }

    fn extract_interval_frames<F>(
        &self,
        path: &Path,
        duration_secs: f64,
        interval_secs: f64,
        max_frames: Option<usize>,
        cancel: Option<&AtomicBool>,
        on_progress: &mut F,
    ) -> DedupResult<Vec<DynamicImage>>
    where
        F: FnMut(usize, usize),
    {
        let interval = interval_secs.max(1e-3);
        let fps = 1.0 / interval;
        let size = self.frame_size;
        let vf = format!(
            "fps={fps:.6},scale={size}:{size}:force_original_aspect_ratio=increase,crop={size}:{size}"
        );

        let mut expected_total = if duration_secs > 0.0 {
            ((duration_secs / interval).floor() as usize + 1).max(1)
        } else {
            1
        };
        if let Some(limit) = max_frames {
            expected_total = expected_total.min(limit.max(1));
        }
        on_progress(0, expected_total);

        let mut cmd = Command::new(&self.ffmpeg_bin);
        cmd.args(["-v", "error", "-nostdin"]);
        if self.use_hw_decode {
            cmd.args(["-hwaccel", "auto"]);
        }
        cmd.arg("-i").arg(path).args(["-vf", &vf]);
        if let Some(limit) = max_frames {
            cmd.args(["-vframes", &limit.to_string()]);
        }
        cmd.args(["-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let frame_bytes = (size * size * 3) as usize;
        if frame_bytes == 0 {
            return Ok(Vec::new());
        }

        let mut child = cmd.spawn()?;
        let mut stdout = child.stdout.take();
        let mut stderr = child.stderr.take();

        let mut frames = Vec::new();
        if let Some(ref mut out) = stdout {
            let mut buf = vec![0u8; frame_bytes];
            loop {
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(DedupError::Cancelled);
                }
                let mut read = 0usize;
                while read < frame_bytes {
                    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(DedupError::Cancelled);
                    }
                    let n = out.read(&mut buf[read..])?;
                    if n == 0 {
                        break;
                    }
                    read += n;
                }
                if read < frame_bytes {
                    break;
                }
                if let Some(img) =
                    ImageBuffer::<Rgb<u8>, Vec<u8>>::from_raw(size, size, buf.clone())
                        .map(DynamicImage::ImageRgb8)
                {
                    frames.push(img);
                    let current = frames.len();
                    let denom = expected_total.max(current);
                    on_progress(current, denom);
                }
            }
        }

        let status = child.wait()?;
        if !status.success() && frames.is_empty() {
            let mut err_buf = String::new();
            if let Some(ref mut err) = stderr {
                let _ = err.read_to_string(&mut err_buf);
            }
            return Err(DedupError::FfmpegFailed(err_buf));
        }

        let final_count = frames.len().max(1);
        on_progress(final_count, final_count);
        Ok(frames)
    }

    fn extract_percent_frames<F>(
        &self,
        path: &Path,
        duration_secs: f64,
        count: usize,
        cancel: Option<&AtomicBool>,
        on_progress: &mut F,
    ) -> DedupResult<Vec<DynamicImage>>
    where
        F: FnMut(usize, usize),
    {
        if duration_secs <= 0.0 {
            return self.extract_interval_frames(path, 0.0, 1.0, Some(count), cancel, on_progress);
        }

        let positions: Vec<f64> = if count <= PERCENT_SAMPLE_POSITIONS.len() {
            PERCENT_SAMPLE_POSITIONS[..count].to_vec()
        } else {
            (0..count)
                .map(|i| 0.08 + 0.84 * (i as f64 / (count.saturating_sub(1).max(1)) as f64))
                .collect()
        };

        let total = positions.len();
        on_progress(0, total);

        let size = self.frame_size;
        let frame_bytes = (size * size * 3) as usize;
        let vf =
            format!("scale={size}:{size}:force_original_aspect_ratio=increase,crop={size}:{size}");
        let mut frames = Vec::with_capacity(total);

        for (i, pos) in positions.into_iter().enumerate() {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err(DedupError::Cancelled);
            }
            let ts = (duration_secs * pos).max(0.0);
            let mut cmd = Command::new(&self.ffmpeg_bin);
            cmd.args(["-v", "error", "-nostdin"]);
            if self.use_hw_decode {
                cmd.args(["-hwaccel", "auto"]);
            }
            let output = cmd
                .args(["-ss", &format!("{ts:.3}"), "-i"])
                .arg(path)
                .args([
                    "-vframes", "1", "-vf", &vf, "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1",
                ])
                .output()?;

            if output.stdout.len() >= frame_bytes
                && let Some(buf) = ImageBuffer::<Rgb<u8>, Vec<u8>>::from_raw(
                    size,
                    size,
                    output.stdout[..frame_bytes].to_vec(),
                )
            {
                frames.push(DynamicImage::ImageRgb8(buf));
            }
            on_progress(i + 1, total);
        }
        Ok(frames)
    }

    pub fn save_representative_thumbnail(
        &self,
        meta: &MediaMetadata,
        frames: &[DynamicImage],
        thumbnail_dir: &Path,
    ) -> DedupResult<Option<PathBuf>> {
        fs::create_dir_all(thumbnail_dir)?;
        let Some(rep) = frames.get(frames.len() / 2) else {
            return Ok(None);
        };

        let mut hasher = Sha256::new();
        hasher.update(meta.path.to_string_lossy().as_bytes());
        hasher.update(meta.file_size.to_le_bytes());
        let name = format!("{:x}.jpg", hasher.finalize());
        let out_path = thumbnail_dir.join(name);

        if out_path.exists() {
            return Ok(Some(out_path));
        }

        let (w, h) = rep.dimensions();
        let resized = if w > THUMBNAIL_MAX_WIDTH {
            let new_h = ((h as u64 * THUMBNAIL_MAX_WIDTH as u64) / w.max(1) as u64).max(1) as u32;
            rep.resize_exact(
                THUMBNAIL_MAX_WIDTH,
                new_h,
                image::imageops::FilterType::Triangle,
            )
        } else {
            rep.clone()
        };

        let mut file = fs::File::create(&out_path)?;
        let mut encoder =
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, THUMBNAIL_JPEG_QUALITY);
        encoder.encode_image(&resized)?;
        Ok(Some(out_path))
    }

    /// Extracts mono PCM audio samples in `[-1.0, 1.0]` at `sample_rate` Hz (up to `max_secs`).
    /// Returns `Ok(None)` if the media has no audio stream or produces empty audio.
    pub fn extract_audio_pcm(
        &self,
        path: &Path,
        sample_rate: u32,
        max_secs: u32,
    ) -> DedupResult<Option<Vec<f32>>> {
        let output = Command::new(&self.ffmpeg_bin)
            .args(["-v", "error", "-t", &max_secs.to_string(), "-i"])
            .arg(path)
            .args([
                "-vn",
                "-ac",
                "1",
                "-ar",
                &sample_rate.to_string(),
                "-f",
                "s16le",
                "-",
            ])
            .output();

        let Ok(out) = output else {
            return Ok(None);
        };
        if !out.status.success() || out.stdout.len() < 2 {
            return Ok(None);
        }

        let (chunks, _) = out.stdout.as_chunks::<2>();
        let samples: Vec<f32> = chunks
            .iter()
            .map(|c| i16::from_le_bytes(*c) as f32 / 32768.0)
            .collect();
        if samples.is_empty() {
            Ok(None)
        } else {
            Ok(Some(samples))
        }
    }
}

fn is_informative_frame(img: &DynamicImage) -> bool {
    let luma = img.to_luma8();
    let pixels = luma.as_raw();
    if pixels.is_empty() {
        return false;
    }

    let n = pixels.len() as f64;
    let sum: u64 = pixels.iter().map(|&p| u64::from(p)).sum();
    let mean = (sum as f64 / n) as f32;
    if !(MIN_LUMA_MEAN..=MAX_LUMA_MEAN).contains(&mean) {
        return false;
    }

    let var: f64 = pixels
        .iter()
        .map(|&p| {
            let diff = f64::from(p) - f64::from(mean);
            diff * diff
        })
        .sum::<f64>()
        / n;
    var.sqrt() as f32 >= MIN_FRAME_STD
}

fn default_bin_name(tool: &str) -> String {
    if cfg!(target_os = "windows") {
        format!("{tool}.exe")
    } else {
        tool.to_string()
    }
}
