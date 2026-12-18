use std::f32::consts::PI;

use crate::constants::{
    AUDIO_FFT_SIZE, AUDIO_HOP_SIZE, AUDIO_NUM_BANDS, AUDIO_SEGMENTS, AUDIO_SILENCE_RMS, NORM_EPS,
};

#[derive(Debug, Clone)]
pub struct AudioFingerprint {
    pub segments: Vec<[f32; AUDIO_NUM_BANDS]>,
}

/// Computes a compact temporal-spectral audio fingerprint from mono PCM samples.
/// Returns `None` if the audio is too short or effectively silent.
pub fn compute_audio_fingerprint(samples: &[f32], sample_rate: u32) -> Option<AudioFingerprint> {
    if samples.len() < AUDIO_FFT_SIZE || sample_rate == 0 {
        return None;
    }

    let rms = (samples.iter().map(|&s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    if rms < AUDIO_SILENCE_RMS {
        return None;
    }

    let hann = build_hann_window(AUDIO_FFT_SIZE);
    let band_bins = build_log_band_bins(sample_rate, AUDIO_FFT_SIZE, AUDIO_NUM_BANDS);

    let mut frame_vectors: Vec<[f32; AUDIO_NUM_BANDS]> = Vec::new();
    let mut re = vec![0.0_f32; AUDIO_FFT_SIZE];
    let mut im = vec![0.0_f32; AUDIO_FFT_SIZE];

    let mut offset = 0usize;
    while offset + AUDIO_FFT_SIZE <= samples.len() {
        for i in 0..AUDIO_FFT_SIZE {
            re[i] = samples[offset + i] * hann[i];
            im[i] = 0.0;
        }
        fft_radix2(&mut re, &mut im);

        let mut bands = [0.0_f32; AUDIO_NUM_BANDS];
        for (b_idx, &(lo, hi)) in band_bins.iter().enumerate() {
            let mut sum = 0.0_f32;
            for bin in lo..hi {
                sum += re[bin] * re[bin] + im[bin] * im[bin];
            }
            let count = (hi - lo).max(1) as f32;
            bands[b_idx] = (1.0 + sum / count).ln();
        }

        normalize_zero_mean_unit(&mut bands);
        frame_vectors.push(bands);
        offset += AUDIO_HOP_SIZE;
    }

    if frame_vectors.is_empty() {
        return None;
    }

    let seg_count = frame_vectors.len().min(AUDIO_SEGMENTS);
    let mut segments = Vec::with_capacity(seg_count);
    for seg_idx in 0..seg_count {
        let start = seg_idx * frame_vectors.len() / seg_count;
        let end = ((seg_idx + 1) * frame_vectors.len() / seg_count).max(start + 1);
        let mut avg = [0.0_f32; AUDIO_NUM_BANDS];
        for fv in &frame_vectors[start..end] {
            for (d, &v) in avg.iter_mut().zip(fv.iter()) {
                *d += v;
            }
        }
        let inv = 1.0 / (end - start) as f32;
        for d in &mut avg {
            *d *= inv;
        }
        normalize_zero_mean_unit(&mut avg);
        segments.push(avg);
    }

    Some(AudioFingerprint { segments })
}

/// Compares two audio fingerprints with small temporal shift tolerance,
/// returning a similarity score in `[0.0, 1.0]`.
pub fn compare_audio_fingerprints(a: &AudioFingerprint, b: &AudioFingerprint) -> f32 {
    if a.segments.is_empty() || b.segments.is_empty() {
        return 0.0;
    }

    let len_a = a.segments.len() as isize;
    let len_b = b.segments.len() as isize;
    let mut best_sim = 0.0_f32;

    for shift in -3_isize..=3 {
        let mut sum = 0.0_f32;
        let mut count = 0usize;
        for i in 0..len_a {
            let j = i + shift;
            if j >= 0 && j < len_b {
                sum += dot(&a.segments[i as usize], &b.segments[j as usize]);
                count += 1;
            }
        }
        if count > 0 {
            let avg = (sum / count as f32).clamp(0.0, 1.0);
            if avg > best_sim {
                best_sim = avg;
            }
        }
    }

    best_sim
}

fn dot(a: &[f32; AUDIO_NUM_BANDS], b: &[f32; AUDIO_NUM_BANDS]) -> f32 {
    a.iter().zip(b.iter()).map(|(&x, &y)| x * y).sum()
}

fn normalize_zero_mean_unit(vec: &mut [f32; AUDIO_NUM_BANDS]) {
    let mean = vec.iter().sum::<f32>() / AUDIO_NUM_BANDS as f32;
    let mut norm_sq = 0.0_f32;
    for v in vec.iter_mut() {
        *v -= mean;
        norm_sq += *v * *v;
    }
    let norm = norm_sq.sqrt();
    if norm > NORM_EPS {
        let inv = 1.0 / norm;
        for v in vec.iter_mut() {
            *v *= inv;
        }
    }
}

fn build_hann_window(size: usize) -> Vec<f32> {
    let denom = (size.saturating_sub(1)).max(1) as f32;
    (0..size)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / denom).cos()))
        .collect()
}

fn build_log_band_bins(sample_rate: u32, fft_size: usize, num_bands: usize) -> Vec<(usize, usize)> {
    let min_freq = 60.0_f32;
    let max_freq = (sample_rate as f32 * 0.475)
        .min(3800.0)
        .max(min_freq + 100.0);
    let ratio = max_freq / min_freq;
    let max_bin = fft_size / 2;

    let mut edges = Vec::with_capacity(num_bands + 1);
    for k in 0..=num_bands {
        let freq = min_freq * ratio.powf(k as f32 / num_bands as f32);
        let bin = ((freq * fft_size as f32 / sample_rate as f32).round() as usize)
            .clamp(1, max_bin.saturating_sub(1));
        edges.push(bin);
    }

    let mut bins = Vec::with_capacity(num_bands);
    for k in 0..num_bands {
        let lo = edges[k];
        let hi = edges[k + 1].max(lo + 1).min(max_bin);
        bins.push((lo, hi));
    }
    bins
}

fn fft_radix2(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && n == im.len());

    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= n {
        let half = len / 2;
        let angle_step = -2.0 * PI / len as f32;
        for start in (0..n).step_by(len) {
            for k in 0..half {
                let angle = angle_step * k as f32;
                let (sin_a, cos_a) = angle.sin_cos();
                let even = start + k;
                let odd = even + half;
                let tr = cos_a * re[odd] - sin_a * im[odd];
                let ti = sin_a * re[odd] + cos_a * im[odd];
                re[odd] = re[even] - tr;
                im[odd] = im[even] - ti;
                re[even] += tr;
                im[even] += ti;
            }
        }
        len <<= 1;
    }
}
