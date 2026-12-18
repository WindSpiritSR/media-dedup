use fast_image_resize as fir;
use image::{DynamicImage, GrayImage};

use crate::constants::{DHASH_MAX_HAMMING_DISTANCE, DHASH_SIZE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DHashPair {
    pub normal: u64,
    pub mirror: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DHashMatch {
    pub a_idx: usize,
    pub b_idx: usize,
    pub hamming_distance: u32,
}

pub fn compute_dhash(image: &DynamicImage) -> u64 {
    let gray = image.to_luma8();
    compute_dhash_from_luma(&gray)
}

fn compute_dhash_from_luma(gray: &GrayImage) -> u64 {
    let target_w = DHASH_SIZE + 1;
    let target_h = DHASH_SIZE;

    let src = fir::images::ImageRef::new(
        gray.width(),
        gray.height(),
        gray.as_raw(),
        fir::PixelType::U8,
    );

    let resized_buf = match src {
        Ok(src_img) => {
            let mut dst = fir::images::Image::new(target_w, target_h, fir::PixelType::U8);
            let mut resizer = fir::Resizer::new();
            let options = fir::ResizeOptions::new()
                .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear));
            if resizer.resize(&src_img, &mut dst, Some(&options)).is_ok() {
                dst.into_vec()
            } else {
                image::imageops::resize(
                    gray,
                    target_w,
                    target_h,
                    image::imageops::FilterType::Triangle,
                )
                .into_raw()
            }
        }
        Err(_) => image::imageops::resize(
            gray,
            target_w,
            target_h,
            image::imageops::FilterType::Triangle,
        )
        .into_raw(),
    };

    let mut hash: u64 = 0;
    let stride = target_w as usize;
    for y in 0..target_h as usize {
        let row = &resized_buf[y * stride..(y + 1) * stride];
        for x in 0..DHASH_SIZE as usize {
            hash = (hash << 1) | u64::from(row[x + 1] > row[x]);
        }
    }
    hash
}

pub fn compute_representative_dhash_pair(frames: &[DynamicImage]) -> Option<DHashPair> {
    if frames.is_empty() {
        return None;
    }
    let mid = &frames[frames.len() / 2];
    let normal = compute_dhash(mid);
    let flipped = mid.fliph();
    let mirror = compute_dhash(&flipped);
    Some(DHashPair { normal, mirror })
}

#[inline]
pub fn hamming_distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

pub fn find_dhash_matches(hashes: &[Option<DHashPair>], max_distance: u32) -> Vec<DHashMatch> {
    let n = hashes.len();
    let mut matches = Vec::new();
    for i in 0..n {
        let Some(a) = hashes[i] else {
            continue;
        };
        for (j, item_b) in hashes.iter().enumerate().skip(i + 1) {
            let Some(b) = item_b else {
                continue;
            };
            let dist =
                hamming_distance(a.normal, b.normal).min(hamming_distance(a.normal, b.mirror));
            if dist <= max_distance {
                matches.push(DHashMatch {
                    a_idx: i,
                    b_idx: j,
                    hamming_distance: dist,
                });
            }
        }
    }
    matches
}

pub fn default_find_dhash_matches(hashes: &[Option<DHashPair>]) -> Vec<DHashMatch> {
    find_dhash_matches(hashes, DHASH_MAX_HAMMING_DISTANCE)
}
