use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, sync_channel};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::audio::{AudioFingerprint, compare_audio_fingerprints, compute_audio_fingerprint};
use crate::cache::{CacheKeyParams, CachedFingerprint, FingerprintCache, stat_media_file};
use crate::config::{DedupConfig, discover_media};
use crate::constants::{
    AUDIO_MAX_SECS, AUDIO_SAMPLE_RATE, DHASH_MAX_HAMMING_DISTANCE, SIFT_MAX_CROSS_FRAMES,
    XFEAT_MODEL_FILENAME,
};
use crate::embedder::{ExecutionBranch, VisualEmbedder, resolve_execution_branch};
use crate::error::{DedupError, DedupResult};
use crate::extractor::FrameExtractor;
use crate::hasher::{DHashPair, compute_representative_dhash_pair, find_dhash_matches};
use crate::indexer::query_topk_pairs;
use crate::local_verify::{LocalFeatureVerifier, LocalSequenceFeatures, XFeatExtractor};
use crate::reporter::{ReportData, VerifiedMatchEdge, build_report, write_report_json};
use crate::types::{
    AnalysisPhase, ComputeDevice, ConfidenceLevel, LogLevel, MediaCategory, MediaMetadata,
    NormalizedEmbedding, PipelineEvent,
};

pub fn run_pipeline(
    config: &DedupConfig,
    cancel: &AtomicBool,
    events: Option<&Sender<PipelineEvent>>,
) -> DedupResult<ReportData> {
    config.validate()?;
    let started = Instant::now();

    emit(
        events,
        PipelineEvent::Log {
            level: LogLevel::Info,
            message: "正在检查 FFmpeg / FFprobe 运行环境...".to_string(),
        },
    );

    let extractor = FrameExtractor::new(
        config.ffmpeg_path.as_deref(),
        config.ffprobe_path.as_deref(),
        config.frame_size,
        config.use_hw_decode,
    );
    extractor.verify_available()?;

    let discovered = discover_media(config);
    let total_discovered = discovered.len();
    emit(
        events,
        PipelineEvent::Discovered {
            total_media: total_discovered,
        },
    );

    if cancel.load(Ordering::Relaxed) {
        return cancelled(events);
    }

    let cache = FingerprintCache::open(&config.cache_dir)?;
    let mut media_items: Vec<MediaMetadata> = Vec::with_capacity(discovered.len());
    let mut embeddings: Vec<NormalizedEmbedding> = Vec::with_capacity(discovered.len());
    let mut dhashes: Vec<Option<DHashPair>> = Vec::with_capacity(discovered.len());
    let mut thumbnails: Vec<Option<PathBuf>> = Vec::with_capacity(discovered.len());
    let mut to_process_indices: Vec<usize> = Vec::new();
    let mut cache_keys: Vec<String> = Vec::with_capacity(discovered.len());

    let mut cached_count = 0usize;

    let load_done = AtomicUsize::new(0);
    let indexed_discovered: Vec<(usize, (PathBuf, crate::types::MediaCategory))> =
        discovered.into_iter().enumerate().collect();

    let mut loaded_results: Vec<(usize, LoadedItem)> = indexed_discovered
        .into_par_iter()
        .map(|(orig_idx, (path, category))| {
            let step = load_done.fetch_add(1, Ordering::Relaxed) + 1;
            emit(
                events,
                PipelineEvent::Progress {
                    phase: AnalysisPhase::Load,
                    processed: step,
                    total: total_discovered,
                    current_file: Some(path.display().to_string()),
                },
            );
            if cancel.load(Ordering::Relaxed) {
                return Err(DedupError::Cancelled);
            }
            let Ok((size, mtime_ms, cat)) = stat_media_file(&path, category) else {
                return Ok(None);
            };
            if size > config.max_file_size_bytes {
                return Ok(None);
            }
            let key = FingerprintCache::build_key(&CacheKeyParams {
                path: &path,
                file_size: size,
                modified_unix_ms: mtime_ms,
                backbone: config.backbone,
                sampling_mode: config.sampling_mode,
                interval_secs: config.interval_secs,
                sample_frames_count: config.sample_frames_count,
                frame_size: config.frame_size,
            });

            if config.resume
                && let Ok(Some(entry)) = cache.get(&key)
            {
                let meta = entry.metadata.clone();
                let dhash = entry.dhash_pair();
                let thumb = entry.thumbnail_path.clone();
                let emb = entry.into_embedding();
                return Ok(Some((
                    orig_idx,
                    LoadedItem::Cached {
                        meta,
                        emb,
                        dhash,
                        thumb,
                        key,
                    },
                )));
            }

            let meta = extractor.probe_metadata(&path, cat, size, mtime_ms)?;
            if meta.duration_seconds > 0.0
                && (meta.duration_seconds < config.min_duration_secs
                    || meta.duration_seconds > config.max_duration_secs)
            {
                return Ok(None);
            }

            Ok(Some((orig_idx, LoadedItem::ToProcess { meta, key })))
        })
        .collect::<DedupResult<Vec<Option<(usize, LoadedItem)>>>>()?
        .into_iter()
        .flatten()
        .collect();

    loaded_results.sort_by_key(|(orig_idx, _)| *orig_idx);

    for (_, item) in loaded_results {
        match item {
            LoadedItem::Cached {
                meta,
                emb,
                dhash,
                thumb,
                key,
            } => {
                media_items.push(meta);
                embeddings.push(emb);
                dhashes.push(dhash);
                thumbnails.push(thumb);
                cache_keys.push(key);
                cached_count += 1;
            }
            LoadedItem::ToProcess { meta, key } => {
                let idx = media_items.len();
                media_items.push(meta);
                embeddings.push(NormalizedEmbedding::from_trusted_normalized(Vec::new()));
                dhashes.push(None);
                thumbnails.push(None);
                cache_keys.push(key);
                to_process_indices.push(idx);
            }
        }
    }

    emit(
        events,
        PipelineEvent::CacheHit {
            cached: cached_count,
            to_process: to_process_indices.len(),
        },
    );

    if !to_process_indices.is_empty() {
        run_extract_and_embed_stage(
            config,
            cancel,
            events,
            &extractor,
            &cache,
            &media_items,
            &cache_keys,
            &to_process_indices,
            &mut embeddings,
            &mut dhashes,
            &mut thumbnails,
        )
        .map_err(|e| {
            if matches!(e, DedupError::Cancelled) {
                emit(events, PipelineEvent::Cancelled);
            }
            e
        })?;
    }

    if cancel.load(Ordering::Relaxed) {
        return cancelled(events);
    }

    emit(
        events,
        PipelineEvent::Progress {
            phase: AnalysisPhase::Index,
            processed: 0,
            total: 1,
            current_file: Some("计算全局相似度与候选对...".to_string()),
        },
    );

    let dhash_matches = if config.fast_hash {
        find_dhash_matches(&dhashes, DHASH_MAX_HAMMING_DISTANCE)
    } else {
        Vec::new()
    };

    let valid_indices: Vec<usize> = embeddings
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.as_slice().is_empty())
        .map(|(i, _)| i)
        .collect();
    let valid_embeddings: Vec<NormalizedEmbedding> = valid_indices
        .iter()
        .map(|&i| embeddings[i].clone())
        .collect();

    let raw_candidates = query_topk_pairs(&valid_embeddings, config.top_k, config.clip_threshold);

    emit(
        events,
        PipelineEvent::Progress {
            phase: AnalysisPhase::Index,
            processed: 1,
            total: 1,
            current_file: Some("候选对检索完成".to_string()),
        },
    );

    let mut dhash_pair_set: HashSet<(usize, usize)> = HashSet::new();
    let mut verified_edges: Vec<VerifiedMatchEdge> = Vec::new();
    for m in &dhash_matches {
        let key = ordered_pair(m.a_idx, m.b_idx);
        dhash_pair_set.insert(key);
        verified_edges.push(VerifiedMatchEdge {
            a_idx: key.0,
            b_idx: key.1,
            clip_similarity: 1.0,
            local_match_rate: 1.0,
            confidence: ConfidenceLevel::High,
            audio_similarity: None,
        });
    }

    let mut to_verify: Vec<(usize, usize, f32)> = Vec::new();
    for cand in raw_candidates {
        let orig_a = valid_indices[cand.a_idx];
        let orig_b = valid_indices[cand.b_idx];
        let key = ordered_pair(orig_a, orig_b);
        if !dhash_pair_set.contains(&key) {
            to_verify.push((key.0, key.1, cand.similarity));
        }
    }

    emit(
        events,
        PipelineEvent::CandidatesFound {
            dhash_pairs: dhash_matches.len(),
            vector_pairs: to_verify.len(),
        },
    );

    if !to_verify.is_empty() {
        let newly_verified =
            run_local_verify_stage(config, cancel, events, &extractor, &media_items, &to_verify)
                .map_err(|e| {
                    if matches!(e, DedupError::Cancelled) {
                        emit(events, PipelineEvent::Cancelled);
                    }
                    e
                })?;
        verified_edges.extend(newly_verified);
    }

    if config.check_audio && !verified_edges.is_empty() {
        verified_edges = run_audio_verify_stage(
            config,
            cancel,
            events,
            &extractor,
            &media_items,
            verified_edges,
        )
        .map_err(|e| {
            if matches!(e, DedupError::Cancelled) {
                emit(events, PipelineEvent::Cancelled);
            }
            e
        })?;
    }

    let now_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let elapsed = started.elapsed().as_secs_f64();
    let report = build_report(
        &config.input_dir,
        &media_items,
        &thumbnails,
        &verified_edges,
        elapsed,
        now_unix,
    );
    let report_path = write_report_json(&config.output_dir, &report)?;
    emit(events, PipelineEvent::Finished { report_path });
    Ok(report)
}

#[allow(clippy::too_many_arguments)]
fn run_extract_and_embed_stage(
    config: &DedupConfig,
    cancel: &AtomicBool,
    events: Option<&Sender<PipelineEvent>>,
    extractor: &FrameExtractor,
    cache: &FingerprintCache,
    media_items: &[MediaMetadata],
    cache_keys: &[String],
    to_process_indices: &[usize],
    embeddings: &mut [NormalizedEmbedding],
    dhashes: &mut [Option<DHashPair>],
    thumbnails: &mut [Option<PathBuf>],
) -> DedupResult<()> {
    if to_process_indices.is_empty() || cancel.load(Ordering::Relaxed) {
        return Ok(());
    }

    emit(
        events,
        PipelineEvent::Log {
            level: LogLevel::Info,
            message: "正在检查视觉特征计算设备...".to_string(),
        },
    );

    let branch = resolve_execution_branch(config.device, config.ort_dylib_path.as_deref(), None)?;
    if let ExecutionBranch::Cpu {
        fallback_reason: Some(ref reason),
    } = branch
    {
        emit(
            events,
            PipelineEvent::Log {
                level: LogLevel::Warn,
                message: reason.clone(),
            },
        );
    }

    match branch {
        ExecutionBranch::Gpu { device } => run_extract_and_embed_gpu(
            config,
            device,
            cancel,
            events,
            extractor,
            cache,
            media_items,
            cache_keys,
            to_process_indices,
            embeddings,
            dhashes,
            thumbnails,
        ),
        ExecutionBranch::Cpu { .. } => run_extract_and_embed_cpu(
            config,
            cancel,
            events,
            extractor,
            cache,
            media_items,
            cache_keys,
            to_process_indices,
            embeddings,
            dhashes,
            thumbnails,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn run_extract_and_embed_gpu(
    config: &DedupConfig,
    gpu_device: ComputeDevice,
    cancel: &AtomicBool,
    events: Option<&Sender<PipelineEvent>>,
    extractor: &FrameExtractor,
    cache: &FingerprintCache,
    media_items: &[MediaMetadata],
    cache_keys: &[String],
    to_process_indices: &[usize],
    embeddings: &mut [NormalizedEmbedding],
    dhashes: &mut [Option<DHashPair>],
    thumbnails: &mut [Option<PathBuf>],
) -> DedupResult<()> {
    emit(
        events,
        PipelineEvent::Log {
            level: LogLevel::Info,
            message: format!("正在加载 ONNX 视觉模型 ({gpu_device:?})..."),
        },
    );
    let embedder = VisualEmbedder::load_for_branch(
        &config.model_dir,
        config.backbone,
        &ExecutionBranch::Gpu { device: gpu_device },
        config.batch_size,
        config.ort_dylib_path.as_deref(),
    )?;
    run_extract_and_embed_with_embedder(
        config,
        embedder,
        cancel,
        events,
        extractor,
        cache,
        media_items,
        cache_keys,
        to_process_indices,
        embeddings,
        dhashes,
        thumbnails,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_extract_and_embed_cpu(
    config: &DedupConfig,
    cancel: &AtomicBool,
    events: Option<&Sender<PipelineEvent>>,
    extractor: &FrameExtractor,
    cache: &FingerprintCache,
    media_items: &[MediaMetadata],
    cache_keys: &[String],
    to_process_indices: &[usize],
    embeddings: &mut [NormalizedEmbedding],
    dhashes: &mut [Option<DHashPair>],
    thumbnails: &mut [Option<PathBuf>],
) -> DedupResult<()> {
    emit(
        events,
        PipelineEvent::Log {
            level: LogLevel::Info,
            message: "正在加载 ONNX 视觉模型 (CPU)...".to_string(),
        },
    );
    let embedder = VisualEmbedder::load_for_branch(
        &config.model_dir,
        config.backbone,
        &ExecutionBranch::Cpu {
            fallback_reason: None,
        },
        config.batch_size,
        config.ort_dylib_path.as_deref(),
    )?;
    run_extract_and_embed_with_embedder(
        config,
        embedder,
        cancel,
        events,
        extractor,
        cache,
        media_items,
        cache_keys,
        to_process_indices,
        embeddings,
        dhashes,
        thumbnails,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_extract_and_embed_with_embedder(
    config: &DedupConfig,
    mut embedder: VisualEmbedder,
    cancel: &AtomicBool,
    events: Option<&Sender<PipelineEvent>>,
    extractor: &FrameExtractor,
    cache: &FingerprintCache,
    media_items: &[MediaMetadata],
    cache_keys: &[String],
    to_process_indices: &[usize],
    embeddings: &mut [NormalizedEmbedding],
    dhashes: &mut [Option<DHashPair>],
    thumbnails: &mut [Option<PathBuf>],
) -> DedupResult<()> {
    emit(
        events,
        PipelineEvent::Log {
            level: LogLevel::Info,
            message: format!("Loaded ONNX embedder on {:?}", embedder.active_device()),
        },
    );

    let total_proc = to_process_indices.len();
    let extract_done = AtomicUsize::new(0);
    let embed_done = AtomicUsize::new(0);
    let (frame_tx, frame_rx) = sync_channel::<ExtractedItem>(6);
    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 4))
        .unwrap_or(2);
    let extract_pool = rayon::ThreadPoolBuilder::new()
        .num_threads(worker_count)
        .build()
        .map_err(|e| DedupError::Onnx(format!("Failed to create extract pool: {e}")))?;

    let mut embed_result: DedupResult<()> = Ok(());
    std::thread::scope(|scope| {
        let producer_tx = frame_tx;
        scope.spawn(move || {
            extract_pool.install(|| {
                to_process_indices
                    .par_iter()
                    .for_each_with(producer_tx, |tx, &idx| {
                        if cancel.load(Ordering::Relaxed) {
                            return;
                        }
                        let meta = &media_items[idx];
                        let step = extract_done.fetch_add(1, Ordering::Relaxed) + 1;
                        let current_file_str = meta.path.display().to_string();
                        emit(
                            events,
                            PipelineEvent::Progress {
                                phase: AnalysisPhase::Extract,
                                processed: step,
                                total: total_proc,
                                current_file: Some(current_file_str.clone()),
                            },
                        );

                        let effective_interval = if meta.duration_seconds > 1800.0 {
                            config.large_video_interval_secs
                        } else {
                            config.interval_secs
                        };

                        let is_video = meta.category == crate::types::MediaCategory::Video;
                        let frames = match extractor.extract_frames_with_progress(
                            meta,
                            config.sampling_mode,
                            effective_interval,
                            config.sample_frames_count,
                            None,
                            Some(cancel),
                            |extracted_frames, total_frames| {
                                if is_video {
                                    emit(
                                        events,
                                        PipelineEvent::SubTaskProgress {
                                            phase: AnalysisPhase::Extract,
                                            current_file: current_file_str.clone(),
                                            processed: extracted_frames,
                                            total: total_frames,
                                        },
                                    );
                                }
                            },
                        ) {
                            Ok(f) if !f.is_empty() => f,
                            Ok(_) => {
                                if is_video {
                                    emit(
                                        events,
                                        PipelineEvent::SubTaskProgress {
                                            phase: AnalysisPhase::Extract,
                                            current_file: current_file_str,
                                            processed: 1,
                                            total: 1,
                                        },
                                    );
                                }
                                return;
                            }
                            Err(err) => {
                                if is_video {
                                    emit(
                                        events,
                                        PipelineEvent::SubTaskProgress {
                                            phase: AnalysisPhase::Extract,
                                            current_file: current_file_str,
                                            processed: 1,
                                            total: 1,
                                        },
                                    );
                                }
                                emit(
                                    events,
                                    PipelineEvent::Log {
                                        level: LogLevel::Warn,
                                        message: format!("Skip {}: {err}", meta.path.display()),
                                    },
                                );
                                return;
                            }
                        };

                        let dhash_pair = if config.fast_hash {
                            compute_representative_dhash_pair(&frames)
                        } else {
                            None
                        };
                        let thumb = extractor
                            .save_representative_thumbnail(meta, &frames, &config.thumbnail_dir)
                            .unwrap_or(None);

                        let _ = tx.send(ExtractedItem {
                            idx,
                            frames,
                            dhash_pair,
                            thumb,
                        });
                    });
            });
        });

        while let Ok(item) = frame_rx.recv() {
            if cancel.load(Ordering::Relaxed) {
                continue;
            }
            let idx = item.idx;
            let meta = &media_items[idx];
            let current_file_str = meta.path.display().to_string();
            let step = embed_done.fetch_add(1, Ordering::Relaxed) + 1;
            emit(
                events,
                PipelineEvent::Progress {
                    phase: AnalysisPhase::Embed,
                    processed: step,
                    total: total_proc,
                    current_file: Some(current_file_str.clone()),
                },
            );

            match embedder.embed_frames_with_progress(&item.frames, |done_frames, total_frames| {
                emit(
                    events,
                    PipelineEvent::SubTaskProgress {
                        phase: AnalysisPhase::Embed,
                        current_file: current_file_str.clone(),
                        processed: done_frames,
                        total: total_frames,
                    },
                );
            }) {
                Ok(embedding) => {
                    drop(item.frames);
                    let cached_entry = CachedFingerprint {
                        metadata: meta.clone(),
                        embedding: embedding.as_slice().to_vec(),
                        dhash_normal: item.dhash_pair.map(|d| d.normal),
                        dhash_mirror: item.dhash_pair.map(|d| d.mirror),
                        thumbnail_path: item.thumb.clone(),
                    };
                    let _ = cache.put(&cache_keys[idx], &cached_entry);

                    embeddings[idx] = embedding;
                    dhashes[idx] = item.dhash_pair;
                    thumbnails[idx] = item.thumb;
                }
                Err(err) => {
                    embed_result = Err(err);
                    cancel.store(true, Ordering::Relaxed);
                }
            }
        }
    });

    embed_result?;
    if cancel.load(Ordering::Relaxed) {
        return Err(DedupError::Cancelled);
    }
    Ok(())
}

fn run_local_verify_stage(
    config: &DedupConfig,
    cancel: &AtomicBool,
    events: Option<&Sender<PipelineEvent>>,
    extractor: &FrameExtractor,
    media_items: &[MediaMetadata],
    to_verify: &[(usize, usize, f32)],
) -> DedupResult<Vec<VerifiedMatchEdge>> {
    if to_verify.is_empty() || cancel.load(Ordering::Relaxed) {
        return Ok(Vec::new());
    }

    let xfeat_path = config.model_dir.join(XFEAT_MODEL_FILENAME);
    let branch = resolve_execution_branch(
        config.device,
        config.ort_dylib_path.as_deref(),
        Some((&xfeat_path, "XFeat 局部特征")),
    )?;
    if let ExecutionBranch::Cpu {
        fallback_reason: Some(ref reason),
    } = branch
    {
        emit(
            events,
            PipelineEvent::Log {
                level: LogLevel::Warn,
                message: reason.clone(),
            },
        );
    }

    let unique_verify_indices: HashSet<usize> =
        to_verify.iter().flat_map(|&(a, b, _)| [a, b]).collect();
    let verify_total = unique_verify_indices.len();
    let verify_done = AtomicUsize::new(0);
    let verify_vec: Vec<usize> = unique_verify_indices.into_iter().collect();

    let extract_workers = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 4))
        .unwrap_or(2);
    let extract_pool = rayon::ThreadPoolBuilder::new()
        .num_threads(extract_workers)
        .build()
        .map_err(|e| DedupError::Onnx(format!("Failed to create verify extract pool: {e}")))?;

    let verify_frames_map: HashMap<usize, Vec<image::DynamicImage>> = extract_pool.install(|| {
        verify_vec
            .into_par_iter()
            .filter_map(|idx| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let step = verify_done.fetch_add(1, Ordering::Relaxed) + 1;
                let current_file_str = media_items[idx].path.display().to_string();
                let is_video = media_items[idx].category == crate::types::MediaCategory::Video;
                emit(
                    events,
                    PipelineEvent::Progress {
                        phase: AnalysisPhase::Verify,
                        processed: step,
                        total: verify_total,
                        current_file: Some(current_file_str.clone()),
                    },
                );
                let res = extractor.extract_frames_with_progress(
                    &media_items[idx],
                    crate::types::SamplingMode::Percent,
                    config.interval_secs,
                    config.verify_frames.min(SIFT_MAX_CROSS_FRAMES),
                    Some(config.verify_frames),
                    Some(cancel),
                    |extracted_frames, total_frames| {
                        if is_video {
                            emit(
                                events,
                                PipelineEvent::SubTaskProgress {
                                    phase: AnalysisPhase::Verify,
                                    current_file: current_file_str.clone(),
                                    processed: extracted_frames,
                                    total: total_frames,
                                },
                            );
                        }
                    },
                );
                if is_video {
                    emit(
                        events,
                        PipelineEvent::SubTaskProgress {
                            phase: AnalysisPhase::Verify,
                            current_file: current_file_str,
                            processed: 1,
                            total: 1,
                        },
                    );
                }
                res.ok().map(|frames| (idx, frames))
            })
            .collect()
    });
    if cancel.load(Ordering::Relaxed) {
        return Err(DedupError::Cancelled);
    }

    let verifier = LocalFeatureVerifier::new(config.effective_frame_threshold);
    let local_features_map = match branch {
        ExecutionBranch::Gpu { device } => {
            run_local_verify_gpu(config, device, cancel, events, &verify_frames_map)?
        }
        ExecutionBranch::Cpu { .. } => {
            run_local_verify_cpu(cancel, events, &verifier, &verify_frames_map)?
        }
    };
    drop(verify_frames_map);

    if cancel.load(Ordering::Relaxed) {
        return Err(DedupError::Cancelled);
    }

    let pair_total = to_verify.len();
    let pair_done = AtomicUsize::new(0);
    let newly_verified: Vec<VerifiedMatchEdge> = to_verify
        .par_iter()
        .filter_map(|&(a, b, sim)| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let p_step = pair_done.fetch_add(1, Ordering::Relaxed) + 1;
            if p_step.is_multiple_of(8) || p_step == pair_total {
                emit(
                    events,
                    PipelineEvent::Progress {
                        phase: AnalysisPhase::Verify,
                        processed: p_step,
                        total: pair_total,
                        current_file: Some(format!("局部特征匹配校验 ({p_step}/{pair_total})")),
                    },
                );
            }
            let fa = local_features_map.get(&a)?;
            let fb = local_features_map.get(&b)?;
            let res = verifier.verify_precomputed(fa, fb);
            (res.match_rate >= config.local_match_threshold).then_some(VerifiedMatchEdge {
                a_idx: a,
                b_idx: b,
                clip_similarity: sim,
                local_match_rate: res.match_rate,
                confidence: res.confidence,
                audio_similarity: None,
            })
        })
        .collect();
    if cancel.load(Ordering::Relaxed) {
        return Err(DedupError::Cancelled);
    }

    Ok(newly_verified)
}

fn run_local_verify_gpu(
    config: &DedupConfig,
    gpu_device: ComputeDevice,
    cancel: &AtomicBool,
    events: Option<&Sender<PipelineEvent>>,
    verify_frames_map: &HashMap<usize, Vec<image::DynamicImage>>,
) -> DedupResult<HashMap<usize, LocalSequenceFeatures>> {
    let mut xfeat = XFeatExtractor::load_gpu(
        &config.model_dir,
        gpu_device,
        config.ort_dylib_path.as_deref(),
    )?;
    emit(
        events,
        PipelineEvent::Log {
            level: LogLevel::Info,
            message: format!(
                "局部特征校验使用 GPU (XFeat on {:?})",
                xfeat.active_device()
            ),
        },
    );
    let feat_total = verify_frames_map.len();
    let mut map = HashMap::with_capacity(feat_total);
    for (step_idx, (&idx, frames)) in verify_frames_map.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(DedupError::Cancelled);
        }
        emit(
            events,
            PipelineEvent::Progress {
                phase: AnalysisPhase::Verify,
                processed: step_idx + 1,
                total: feat_total,
                current_file: Some(format!(
                    "XFeat GPU 特征提取 ({}/{feat_total})",
                    step_idx + 1
                )),
            },
        );
        match xfeat.extract_sequence(frames) {
            Ok(seq) => {
                map.insert(idx, seq);
            }
            Err(err) => {
                emit(
                    events,
                    PipelineEvent::Log {
                        level: LogLevel::Warn,
                        message: format!("XFeat GPU 特征提取失败: {err}"),
                    },
                );
            }
        }
    }
    Ok(map)
}

fn run_local_verify_cpu(
    cancel: &AtomicBool,
    events: Option<&Sender<PipelineEvent>>,
    verifier: &LocalFeatureVerifier,
    verify_frames_map: &HashMap<usize, Vec<image::DynamicImage>>,
) -> DedupResult<HashMap<usize, LocalSequenceFeatures>> {
    emit(
        events,
        PipelineEvent::Log {
            level: LogLevel::Info,
            message: "局部特征校验使用 CPU (SIFT 预提取)".to_string(),
        },
    );
    let feat_total = verify_frames_map.len();
    let feat_done = AtomicUsize::new(0);
    let map: HashMap<usize, LocalSequenceFeatures> = verify_frames_map
        .par_iter()
        .filter_map(|(&idx, frames)| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let step = feat_done.fetch_add(1, Ordering::Relaxed) + 1;
            emit(
                events,
                PipelineEvent::Progress {
                    phase: AnalysisPhase::Verify,
                    processed: step,
                    total: feat_total,
                    current_file: Some(format!("SIFT 特征预提取 ({step}/{feat_total})")),
                },
            );
            Some((idx, verifier.extract_sift_sequence(frames)))
        })
        .collect();
    if cancel.load(Ordering::Relaxed) {
        return Err(DedupError::Cancelled);
    }
    Ok(map)
}

fn run_audio_verify_stage(
    config: &DedupConfig,
    cancel: &AtomicBool,
    events: Option<&Sender<PipelineEvent>>,
    extractor: &FrameExtractor,
    media_items: &[MediaMetadata],
    edges: Vec<VerifiedMatchEdge>,
) -> DedupResult<Vec<VerifiedMatchEdge>> {
    let mut video_indices_set: HashSet<usize> = HashSet::new();
    for edge in &edges {
        if media_items[edge.a_idx].category == MediaCategory::Video
            && media_items[edge.b_idx].category == MediaCategory::Video
        {
            video_indices_set.insert(edge.a_idx);
            video_indices_set.insert(edge.b_idx);
        }
    }

    if video_indices_set.is_empty() {
        return Ok(edges);
    }

    let mut video_indices: Vec<usize> = video_indices_set.into_iter().collect();
    video_indices.sort_unstable();
    let total_videos = video_indices.len();

    emit(
        events,
        PipelineEvent::Log {
            level: LogLevel::Info,
            message: format!("正在提取并分析 {total_videos} 个候选视频的音频相似度..."),
        },
    );

    let done = AtomicUsize::new(0);
    let audio_map: HashMap<usize, Option<AudioFingerprint>> = video_indices
        .into_par_iter()
        .map(|idx| {
            if cancel.load(Ordering::Relaxed) {
                return Err(DedupError::Cancelled);
            }
            let step = done.fetch_add(1, Ordering::Relaxed) + 1;
            emit(
                events,
                PipelineEvent::Progress {
                    phase: AnalysisPhase::Verify,
                    processed: step,
                    total: total_videos,
                    current_file: Some(format!("音频特征提取 ({step}/{total_videos})")),
                },
            );
            let fp = extractor
                .extract_audio_pcm(&media_items[idx].path, AUDIO_SAMPLE_RATE, AUDIO_MAX_SECS)?
                .and_then(|samples| compute_audio_fingerprint(&samples, AUDIO_SAMPLE_RATE));
            Ok((idx, fp))
        })
        .collect::<DedupResult<HashMap<usize, Option<AudioFingerprint>>>>()?;

    if cancel.load(Ordering::Relaxed) {
        return Err(DedupError::Cancelled);
    }

    let before_count = edges.len();
    let filtered: Vec<VerifiedMatchEdge> = edges
        .into_iter()
        .filter_map(|mut edge| {
            let both_videos = media_items[edge.a_idx].category == MediaCategory::Video
                && media_items[edge.b_idx].category == MediaCategory::Video;
            if !both_videos {
                return Some(edge);
            }
            let fa = audio_map.get(&edge.a_idx).and_then(|v| v.as_ref());
            let fb = audio_map.get(&edge.b_idx).and_then(|v| v.as_ref());
            match (fa, fb) {
                (Some(a_fp), Some(b_fp)) => {
                    let sim = compare_audio_fingerprints(a_fp, b_fp);
                    if sim >= config.audio_threshold {
                        edge.audio_similarity = Some(sim);
                        Some(edge)
                    } else {
                        None
                    }
                }
                (None, None) => Some(edge),
                (Some(_), None) | (None, Some(_)) => None,
            }
        })
        .collect();

    emit(
        events,
        PipelineEvent::Log {
            level: LogLevel::Info,
            message: format!(
                "音频相似度校验完成: 保留 {}/{before_count} 组候选对 (阈值 {:.2})",
                filtered.len(),
                config.audio_threshold
            ),
        },
    );

    Ok(filtered)
}

fn ordered_pair(a: usize, b: usize) -> (usize, usize) {
    if a < b { (a, b) } else { (b, a) }
}

fn emit(events: Option<&Sender<PipelineEvent>>, event: PipelineEvent) {
    if let Some(tx) = events {
        let _ = tx.send(event);
    }
}

enum LoadedItem {
    Cached {
        meta: MediaMetadata,
        emb: NormalizedEmbedding,
        dhash: Option<DHashPair>,
        thumb: Option<PathBuf>,
        key: String,
    },
    ToProcess {
        meta: MediaMetadata,
        key: String,
    },
}

struct ExtractedItem {
    idx: usize,
    frames: Vec<image::DynamicImage>,
    dhash_pair: Option<DHashPair>,
    thumb: Option<PathBuf>,
}

fn cancelled(events: Option<&Sender<PipelineEvent>>) -> DedupResult<ReportData> {
    emit(events, PipelineEvent::Cancelled);
    Err(DedupError::Cancelled)
}
