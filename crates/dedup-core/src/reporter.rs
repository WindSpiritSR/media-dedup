use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::constants::REPORT_FILENAME;
use crate::error::DedupResult;
use crate::types::{ConfidenceLevel, MediaMetadata};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifiedMatchEdge {
    pub a_idx: usize,
    pub b_idx: usize,
    pub clip_similarity: f32,
    pub local_match_rate: f32,
    pub confidence: ConfidenceLevel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_similarity: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportMeta {
    pub scan_dir: String,
    pub scan_time_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportSummary {
    pub total_media: usize,
    pub duplicate_pairs: usize,
    pub duplicate_groups: usize,
    pub high_confidence: usize,
    pub medium_confidence: usize,
    pub processing_time_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateMediaItem {
    pub path: PathBuf,
    pub thumbnail_path: Option<PathBuf>,
    pub file_size: u64,
    pub duration_seconds: f64,
    pub width: u32,
    pub height: u32,
    pub bitrate: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateGroup {
    pub group_id: usize,
    pub confidence: ConfidenceLevel,
    pub clip_similarity: f32,
    pub local_match_rate: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_similarity: Option<f32>,
    pub items: Vec<DuplicateMediaItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportData {
    pub meta: ReportMeta,
    pub summary: ReportSummary,
    pub duplicate_groups: Vec<DuplicateGroup>,
}

struct DisjointSet {
    parent: Vec<usize>,
}

impl DisjointSet {
    fn new(size: usize) -> Self {
        Self {
            parent: (0..size).collect(),
        }
    }

    fn find(&mut self, x: usize) -> usize {
        if self.parent[x] != x {
            self.parent[x] = self.find(self.parent[x]);
        }
        self.parent[x]
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

pub fn build_report(
    scan_dir: &Path,
    media_items: &[MediaMetadata],
    thumbnails: &[Option<PathBuf>],
    edges: &[VerifiedMatchEdge],
    elapsed_secs: f64,
    scan_time_unix: i64,
) -> ReportData {
    let mut dsu = DisjointSet::new(media_items.len());
    for edge in edges {
        dsu.union(edge.a_idx, edge.b_idx);
    }

    let mut groups_map: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut active_indices: Vec<usize> = edges.iter().flat_map(|e| [e.a_idx, e.b_idx]).collect();
    active_indices.sort_unstable();
    active_indices.dedup();

    for idx in active_indices {
        let root = dsu.find(idx);
        groups_map.entry(root).or_default().push(idx);
    }

    let mut group_edges: HashMap<usize, Vec<&VerifiedMatchEdge>> = HashMap::new();
    for edge in edges {
        let root = dsu.find(edge.a_idx);
        group_edges.entry(root).or_default().push(edge);
    }

    let mut duplicate_groups: Vec<DuplicateGroup> = groups_map
        .into_iter()
        .filter(|(_, members)| members.len() >= 2)
        .map(|(root, mut members)| {
            members.sort_unstable();
            let es = group_edges.get(&root).map(Vec::as_slice).unwrap_or(&[]);
            let max_sim = es.iter().map(|e| e.clip_similarity).fold(0.0_f32, f32::max);
            let max_rate = es
                .iter()
                .map(|e| e.local_match_rate)
                .fold(0.0_f32, f32::max);
            let audio_similarity = es
                .iter()
                .filter_map(|e| e.audio_similarity)
                .reduce(f32::max);
            let confidence = es
                .iter()
                .map(|e| e.confidence)
                .max()
                .unwrap_or(ConfidenceLevel::Low);

            let items = members
                .into_iter()
                .map(|idx| {
                    let m = &media_items[idx];
                    DuplicateMediaItem {
                        path: m.path.clone(),
                        thumbnail_path: thumbnails.get(idx).and_then(Clone::clone),
                        file_size: m.file_size,
                        duration_seconds: m.duration_seconds,
                        width: m.width,
                        height: m.height,
                        bitrate: m.bitrate,
                    }
                })
                .collect();

            DuplicateGroup {
                group_id: 0,
                confidence,
                clip_similarity: max_sim,
                local_match_rate: max_rate,
                audio_similarity,
                items,
            }
        })
        .collect();

    duplicate_groups.sort_by(|a, b| {
        b.confidence
            .cmp(&a.confidence)
            .then_with(|| b.clip_similarity.total_cmp(&a.clip_similarity))
    });

    for (idx, group) in duplicate_groups.iter_mut().enumerate() {
        group.group_id = idx + 1;
    }

    let high_confidence = duplicate_groups
        .iter()
        .filter(|g| g.confidence == ConfidenceLevel::High)
        .count();
    let medium_confidence = duplicate_groups
        .iter()
        .filter(|g| g.confidence == ConfidenceLevel::Medium)
        .count();

    ReportData {
        meta: ReportMeta {
            scan_dir: scan_dir.display().to_string(),
            scan_time_unix,
        },
        summary: ReportSummary {
            total_media: media_items.len(),
            duplicate_pairs: edges.len(),
            duplicate_groups: duplicate_groups.len(),
            high_confidence,
            medium_confidence,
            processing_time_seconds: elapsed_secs,
        },
        duplicate_groups,
    }
}

pub fn write_report_json(output_dir: &Path, report: &ReportData) -> DedupResult<PathBuf> {
    fs::create_dir_all(output_dir)?;
    let path = output_dir.join(REPORT_FILENAME);
    let json = serde_json::to_string_pretty(report)
        .map_err(|e| crate::error::DedupError::Serialization(e.to_string()))?;
    fs::write(&path, json)?;
    Ok(path)
}
