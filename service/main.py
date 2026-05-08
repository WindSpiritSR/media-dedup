# Copyright (C) 2026 
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as
# published by the Free Software Foundation, either version 3 of the
# License, or (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program. If not, see <http://www.gnu.org/licenses/>.

from __future__ import annotations

import argparse
import json
import logging
import sys
import threading
import time
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path
from typing import Any

import numpy as np
import torch

from cache import EmbeddingCache
from config import AppConfig
from embedder import ClipEmbedder
from extractor import FrameExtractor
from indexer import CandidatePair, SimilarityIndexer
from matcher import OrbVerifier, classify_match_rate
from reporter import PairResult, Reporter
from utils import (
	FfmpegUnavailableError,
	VideoDedupError,
	check_ffmpeg_or_raise,
	find_media_files,
	load_image_frame,
	probe_duration,
)


def build_parser() -> argparse.ArgumentParser:
	parser = argparse.ArgumentParser(description="Duplicate video detection tool")
	parser.add_argument("input_dir", type=Path, help="Directory to scan")
	parser.add_argument("--output", type=Path, default=Path("./results"), help="Output directory")
	parser.add_argument("--interval", type=float, default=2.0, help="Frame extraction interval (seconds)")
	parser.add_argument(
		"--clip-threshold",
		type=float,
		default=0.85,
		help="CLIP coarse filtering cosine similarity threshold",
	)
	parser.add_argument(
		"--orb-threshold",
		type=float,
		default=0.2,
		help="ORB final filtering threshold (below this = not duplicate)",
	)
	parser.add_argument("--top-k", type=int, default=20, help="FAISS query Top-K")
	parser.add_argument("--batch-size", type=int, default=32, help="CLIP inference batch size")
	parser.add_argument(
		"--device",
		type=str,
		default="cuda",
		choices=["cuda", "cpu"],
		help="Inference device",
	)
	parser.add_argument("--cache-dir", type=Path, default=Path("./cache"), help="Cache directory")
	parser.add_argument("--model-dir", type=Path, default=Path("./models"), help="HuggingFace model cache directory")
	parser.add_argument("--workers", type=int, default=4, help="Parallel frame extraction thread count")
	parser.add_argument("--resume", action="store_true", help="Enable incremental mode")
	parser.add_argument("--min-duration", type=float, default=0.1, help="Minimum video duration")
	parser.add_argument("--ffmpeg-path", type=str, default=None, help="Custom ffmpeg executable path")
	parser.add_argument("--ffprobe-path", type=str, default=None, help="Custom ffprobe executable path")
	parser.add_argument("--progress-jsonl", action="store_true", help="Output JSONL structured progress events")
	parser.add_argument(
		"--orb-frames",
		type=int,
		default=5,
		help="Phase 2 ORB evenly sampled frame count",
	)
	return parser


def to_config(args: argparse.Namespace) -> AppConfig:
	cfg = AppConfig(
		input_dir=args.input_dir,
		output_dir=args.output,
		interval=args.interval,
		clip_threshold=args.clip_threshold,
		orb_threshold=args.orb_threshold,
		top_k=args.top_k,
		batch_size=args.batch_size,
		device=args.device,
		cache_dir=args.cache_dir,
		model_dir=args.model_dir,
		workers=args.workers,
		resume=args.resume,
		min_duration=args.min_duration,
		orb_frames=args.orb_frames,
		ffmpeg_path=args.ffmpeg_path,
		ffprobe_path=args.ffprobe_path,
		progress_jsonl=args.progress_jsonl,
	)
	cfg.validate()
	return cfg


def pick_interval(cfg: AppConfig, video_path: Path, duration: float) -> float:
	stat = video_path.stat()
	if (
		stat.st_size > cfg.max_file_size_bytes
		or duration > cfg.max_duration_seconds
	):
		return max(cfg.interval, cfg.large_video_interval)
	return cfg.interval


def extract_video_frames(
	video_path: Path,
	cfg: AppConfig,
	extractor: FrameExtractor,
	frame_progress_cb: Callable[[Path, int, int], None] | None = None,
) -> tuple[list[np.ndarray], float]:
	duration = probe_duration(video_path, ffprobe_path=cfg.ffprobe_path)
	if duration < cfg.min_duration:
		raise VideoDedupError(f"Duration too short, skipped: {video_path} ({duration:.2f}s)")

	eff_interval = pick_interval(cfg, video_path, duration)
	expected_frames = max(1, int(duration / eff_interval) + 1)

	def _on_frame(current: int) -> None:
		if frame_progress_cb is not None:
			frame_progress_cb(video_path, current, expected_frames)

	frames = extractor.extract_frames(video_path, eff_interval, frame_callback=_on_frame)
	if not frames:
		raise VideoDedupError(f"No valid frames extracted: {video_path}")

	return frames, duration


def emit_progress(
	cfg: AppConfig,
	event: str,
	*,
	phase: str = "",
	task: str = "",
	current_file: str = "",
	task_processed: int = 0,
	task_total: int = 0,
	overall_processed: int = 0,
	overall_total: int = 0,
	**extra: Any,
) -> None:
	if not cfg.progress_jsonl:
		return
	payload: dict[str, Any] = {"event": event}
	if phase:
		payload["phase"] = phase
	if task:
		payload["task"] = task
	if current_file:
		payload["current_file"] = current_file
	if task_total > 0:
		payload["task_processed"] = task_processed
		payload["task_total"] = task_total
	if overall_total > 0:
		payload["overall_processed"] = overall_processed
		payload["overall_total"] = overall_total
	payload.update(extra)
	print(json.dumps(payload, ensure_ascii=False), flush=True)


def run(cfg: AppConfig) -> int:
	started = time.time()

	logging.basicConfig(level=logging.INFO, format="%(levelname)s: %(message)s", stream=sys.stdout)
	logging.captureWarnings(True)

	# Suppress noisy third-party loggers; captureWarnings routes warnings.warn() to py.warnings logger (stdout only)
	for noisy in ("httpx", "httpcore", "huggingface_hub", "filelock", "transformers", "faiss", "py.warnings"):
		logging.getLogger(noisy).setLevel(logging.WARNING)

	try:
		emit_progress(cfg, "log", message="Checking ffmpeg/ffprobe ...")
		check_ffmpeg_or_raise(cfg.ffmpeg_path, cfg.ffprobe_path)
		emit_progress(cfg, "log", message="Checking ffmpeg/ffprobe ... OK")
	except FfmpegUnavailableError as exc:
		emit_progress(cfg, "error", code="ffmpeg_unavailable", message=str(exc))
		return 2

	emit_progress(cfg, "log", message=f"Scanning directory: {cfg.input_dir}")
	media_files = find_media_files(cfg.input_dir)
	file_categories: dict[str, str] = {str(p): cat for p, cat in media_files}
	processable = [p for p, cat in media_files if cat in ("video", "image")]
	videos = [p for p in processable if file_categories[str(p)] == "video"]
	images = [p for p in processable if file_categories[str(p)] == "image"]
	emit_progress(cfg, "log", message=f"Found {len(media_files)} media files, {len(videos)} videos, {len(images)} images")
	if not processable:
		emit_progress(cfg, "discovered", total=0, input_dir=str(cfg.input_dir))
		return 0

	emit_progress(cfg, "discovered", total=len(processable), input_dir=str(cfg.input_dir))

	cache = EmbeddingCache(cfg.cache_dir)
	cache.load()
	emit_progress(cfg, "log", message=f"Embedding cache loaded: {cache.count} entries")

	extractor = FrameExtractor(
		frame_size=cfg.frame_size,
		ffmpeg_path=cfg.ffmpeg_path,
		use_hw_decode=(cfg.device == "cuda"),
		hw_fallback_cb=lambda msg: emit_progress(cfg, "log", message=msg),
	)

	emit_progress(cfg, "log", message="Loading CLIP model ...")
	embedder = ClipEmbedder(device=cfg.device, batch_size=cfg.batch_size, model_dir=str(cfg.model_dir))
	emit_progress(cfg, "log", message="CLIP model loaded")

	if extractor.use_hw_decode and extractor._check_cuda_decoder():
		emit_progress(cfg, "log", message="Frame decoding: GPU (NVDEC, sequential)")
	else:
		emit_progress(cfg, "log", message="Frame decoding: CPU (software)")

	if embedder.device.type == "cuda":
		gpu_name = torch.cuda.get_device_name(embedder.device)
		emit_progress(cfg, "log", message=f"CLIP device: requested={cfg.device}, actual={embedder.device} ({gpu_name})")
	else:
		emit_progress(cfg, "log", message=f"CLIP device: requested={cfg.device}, actual={embedder.device}")
		if cfg.device == "cuda":
			emit_progress(cfg, "log", message=f"CUDA unavailable, torch={torch.__version__}, cuda={torch.version.cuda}, available={torch.cuda.is_available()}")

	video_paths: list[Path] = []
	embeddings: list[np.ndarray] = []
	meta_map: dict[str, dict] = {}

	to_compute: list[Path] = []
	for v in processable:
		hit = cache.get(v) if cfg.resume else None
		if hit is not None:
			video_paths.append(v)
			embeddings.append(hit.embedding)
			meta_map[str(v)] = {
				"size_bytes": v.stat().st_size,
				"duration_seconds": hit.duration_seconds,
				"frame_count": hit.frame_count,
				"mtime": v.stat().st_mtime,
				"category": file_categories[str(v)],
			}
		else:
			to_compute.append(v)

	emit_progress(cfg, "cache", cached=len(video_paths), pending=len(to_compute))
	emit_progress(cfg, "log", message=f"Found {len(processable)} files, cache hit: {len(video_paths)}, pending: {len(to_compute)}")

	frames_cache: dict[Path, list[np.ndarray]] = {}
	try:
		# Split into videos (need frame extraction) and images (load directly)
		to_compute_videos = [p for p in to_compute if file_categories[str(p)] == "video"]
		to_compute_images = [p for p in to_compute if file_categories[str(p)] == "image"]

		# Load images directly
		for img_idx, img_path in enumerate(to_compute_images, 1):
			try:
				frame = load_image_frame(img_path, frame_size=cfg.frame_size)
				frames_cache[img_path] = [frame]
				meta_map[str(img_path)] = {
					"size_bytes": img_path.stat().st_size,
					"duration_seconds": 0.0,
					"frame_count": 1,
					"mtime": img_path.stat().st_mtime,
					"category": "image",
				}
			except Exception:
				pass
			emit_progress(
				cfg, "progress",
				phase="load", task="Image Loading",
				current_file=str(img_path),
				task_processed=img_idx, task_total=len(to_compute_images),
			)

		emit_progress(
			cfg, "progress",
			phase="extract", task="Frame Extraction",
			task_processed=len(to_compute_images), task_total=len(to_compute),
		)

		# Extract video frames via thread pool
		with ThreadPoolExecutor(max_workers=1) as pool:
			total_to_extract = len(to_compute)
			extract_done = [len(to_compute_images)]
			worker_lock = threading.Lock()
			worker_state: dict[str, dict[str, int]] = {}

			def _emit_extract_progress() -> None:
				workers_list = [
					{"file": f, "frame_current": s["cur"], "frame_total": s["tot"]}
					for f, s in worker_state.items()
				]
				emit_progress(
					cfg, "progress",
					phase="extract", task="Frame Extraction",
					task_processed=extract_done[0], task_total=total_to_extract,
					workers=workers_list,
				)

			def _frame_progress(path: Path, current: int, total: int) -> None:
				with worker_lock:
					worker_state[str(path)] = {"cur": current, "tot": total}
					_emit_extract_progress()

			futures = {
				pool.submit(extract_video_frames, path, cfg, extractor, _frame_progress): path
				for path in to_compute_videos
			}

			for fut in as_completed(futures):
				path = futures[fut]
				try:
					frames, duration = fut.result()
					frames_cache[path] = frames
					meta_map[str(path)] = {
						"size_bytes": path.stat().st_size,
						"duration_seconds": duration,
						"frame_count": len(frames),
						"mtime": path.stat().st_mtime,
						"category": "video",
					}
				except Exception:
					pass
				with worker_lock:
					worker_state.pop(str(path), None)
					extract_done[0] += 1
					_emit_extract_progress()

			with worker_lock:
				worker_state.clear()
				_emit_extract_progress()

		embed_done = 0
		for path in sorted(frames_cache.keys()):
			frames = frames_cache[path]
			current_path_str = str(path)

			def _embed_progress(current: int, total: int, _path: str = current_path_str) -> None:
				emit_progress(
					cfg, "progress",
					phase="embed", task="CLIP Embedding",
					current_file=_path,
					task_processed=embed_done, task_total=len(to_compute),
					workers=[{"file": _path, "frame_current": current, "frame_total": total}],
				)

			emb_res = embedder.embed_video_frames(frames, progress_cb=_embed_progress)
			video_paths.append(path)
			embeddings.append(emb_res.embedding)
			cache.put(path, emb_res.embedding, emb_res.frame_count, meta_map[str(path)]["duration_seconds"])
			meta_map[str(path)]["frame_count"] = emb_res.frame_count
			embed_done += 1
			emit_progress(
				cfg, "progress",
				phase="embed", task="CLIP Embedding",
				current_file=current_path_str,
				task_processed=embed_done, task_total=len(to_compute),
			)
	except KeyboardInterrupt:
		cache.save()
		emit_progress(cfg, "cancelled", message="User cancelled detection")
		return 130

	cache.save()

	del embedder
	torch.cuda.empty_cache() if torch.cuda.is_available() else None

	if len(embeddings) < 2:
		reporter = Reporter(cfg.output_dir)
		reporter.write(
			scan_dir=cfg.input_dir,
			total_videos=len(processable),
			processing_seconds=time.time() - started,
			pairs=[],
			video_meta=meta_map,
		)
		emit_progress(cfg, "finished", report_path=str(cfg.output_dir / "report.json"), duplicate_pairs=0)
		return 0

	embs = np.stack(embeddings, axis=0).astype(np.float32)
	indexer = SimilarityIndexer()

	candidates: list[CandidatePair] = indexer.query_topk_pairs(
		embs,
		top_k=cfg.top_k,
		threshold=cfg.clip_threshold,
	)
	emit_progress(cfg, "candidates", total=len(candidates))
	emit_progress(cfg, "log", message=f"Retrieval backend: {indexer.backend}, candidate pairs: {len(candidates)}")

	verifier = OrbVerifier(frame_valid_threshold=cfg.orb_effective_frame_threshold)
	pair_results: list[PairResult] = []

	needed_videos: set[int] = set()
	for cand in candidates:
		needed_videos.add(cand.a_idx)
		needed_videos.add(cand.b_idx)

	emit_progress(cfg, "verify_prepare", total=len(needed_videos))
	frames_for_verify: dict[int, list[np.ndarray]] = {}
	preload_done = 0
	preload_worker_state: dict[str, dict[str, int]] = {}
	preload_lock = threading.Lock()

	def _make_preload_cb(path: Path, total: int) -> Callable[[int], None]:
		def _on_frame(current: int) -> None:
			with preload_lock:
				preload_worker_state[str(path)] = {"cur": current, "tot": total}
				workers_list = [
					{"file": f, "frame_current": s["cur"], "frame_total": s["tot"]}
					for f, s in preload_worker_state.items()
				]
			emit_progress(
				cfg, "progress",
				phase="preload", task="Frame Preloading",
				task_processed=preload_done, task_total=len(needed_videos),
				workers=workers_list,
			)
		return _on_frame

	for idx in sorted(needed_videos):
		path = video_paths[idx]
		try:
			cat = file_categories.get(str(path), "video")
			if path in frames_cache:
				frames_for_verify[idx] = frames_cache[path]
			elif cat == "image":
				frame = load_image_frame(path, frame_size=cfg.frame_size)
				frames_for_verify[idx] = [frame]
			else:
				dur = float(meta_map.get(str(path), {}).get("duration_seconds", 0.0))
				eff_int = pick_interval(cfg, path, dur)
				expected = max(1, int(dur / eff_int) + 1)
				frames = extractor.extract_frames(path, eff_int, frame_callback=_make_preload_cb(path, expected))
				if frames:
					frames_for_verify[idx] = frames
		except Exception:
			pass
		preload_done += 1
		with preload_lock:
			preload_worker_state.pop(str(path), None)
		emit_progress(
			cfg, "progress",
			phase="preload", task="Frame Preloading",
			task_processed=preload_done, task_total=len(needed_videos),
		)

	def verify_single_pair(cand: CandidatePair) -> PairResult | None:
		if cand.a_idx not in frames_for_verify or cand.b_idx not in frames_for_verify:
			return None
		try:
			path_a = video_paths[cand.a_idx]
			path_b = video_paths[cand.b_idx]
			frames_a = frames_for_verify[cand.a_idx]
			frames_b = frames_for_verify[cand.b_idx]

			sample_a = extractor.sample_frames_evenly(frames_a, cfg.orb_frames)
			sample_b = extractor.sample_frames_evenly(frames_b, cfg.orb_frames)

			vr = verifier.verify(sample_a, sample_b)
			if vr.match_rate <= cfg.orb_threshold:
				return None

			confidence = classify_match_rate(vr.match_rate)
			if confidence == "low":
				return None

			return PairResult(
				a_path=str(path_a),
				b_path=str(path_b),
				clip_similarity=float(cand.clip_similarity),
				orb_match_rate=float(vr.match_rate),
				confidence=confidence,
			)
		except Exception:
			return None

	with ThreadPoolExecutor(max_workers=cfg.workers) as pool:
		futures = {pool.submit(verify_single_pair, cand): cand for cand in candidates}
		verified = 0
		for fut in as_completed(futures):
			result = fut.result()
			verified += 1
			if result is not None:
				pair_results.append(result)
			emit_progress(
				cfg, "progress",
				phase="verify", task="ORB Verification",
				current_file=result.a_path if result else "",
				task_processed=verified, task_total=len(futures),
				duplicate_pairs=len(pair_results),
			)

	del frames_for_verify, frames_cache

	elapsed = time.time() - started
	emit_progress(cfg, "log", message=f"Done. files={len(video_paths)}, pairs={len(pair_results)}, elapsed={elapsed:.1f}s")
	reporter = Reporter(cfg.output_dir)
	json_path = reporter.write(
		scan_dir=cfg.input_dir,
		total_videos=len(processable),
		processing_seconds=elapsed,
		pairs=pair_results,
		video_meta=meta_map,
	)

	emit_progress(
		cfg,
		"finished",
		report_path=str(json_path),
		processed_videos=len(video_paths),
		duplicate_pairs=len(pair_results),
		elapsed_seconds=round(elapsed, 3),
	)
	return 0


def main() -> int:
	parser = build_parser()
	args = parser.parse_args()
	cfg = to_config(args)

	torch.set_grad_enabled(False)
	return run(cfg)


if __name__ == "__main__":
	raise SystemExit(main())
