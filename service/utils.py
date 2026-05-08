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

import json
import logging
import shutil
import subprocess
from dataclasses import dataclass
from datetime import datetime
from pathlib import Path
from typing import Iterable

import numpy as np
from PIL import Image

from config import ALL_EXTENSIONS, get_category_by_extension, FILE_TYPE_MAP


class VideoDedupError(Exception):
    """Base project exception."""


class FfmpegUnavailableError(VideoDedupError):
    """FFmpeg unavailable exception."""


@dataclass
class VideoMeta:
    """Basic video metadata."""

    path: Path
    size_bytes: int
    duration_seconds: float


def setup_logger(level: str = "INFO") -> logging.Logger:
    logger = logging.getLogger("video_dedup")
    if logger.handlers:
        return logger
    logger.setLevel(level)
    handler = logging.StreamHandler()
    formatter = logging.Formatter("%(asctime)s [%(levelname)s] %(message)s", "%H:%M:%S")
    handler.setFormatter(formatter)
    logger.addHandler(handler)
    logger.propagate = False
    return logger


def ensure_dir(path: Path) -> None:
    path.mkdir(parents=True, exist_ok=True)


def find_media_files(root: Path) -> list[tuple[Path, str]]:
    """Return list of (path, category) for all supported media files."""
    results = []
    for p in root.rglob("*"):
        if p.is_file():
            cat = get_category_by_extension(p.suffix)
            if cat is not None:
                results.append((p, cat))
    results.sort(key=lambda x: str(x[0]))
    return results


def find_videos(root: Path) -> list[Path]:
    return [p for p, cat in find_media_files(root) if cat == "video"]


def load_image_frame(image_path: Path, frame_size: int = 224) -> np.ndarray:
    """Load an image file as an RGB numpy array resized to frame_size x frame_size."""
    with Image.open(image_path) as im:
        rgb = im.convert("RGB")
        rgb = rgb.resize((frame_size, frame_size), Image.LANCZOS)
        return np.asarray(rgb).copy()


def format_bytes(num: int) -> str:
    units = ["B", "KB", "MB", "GB", "TB"]
    value = float(num)
    for unit in units:
        if value < 1024.0 or unit == units[-1]:
            return f"{value:.1f}{unit}"
        value /= 1024.0
    return f"{num}B"


def format_duration(seconds: float) -> str:
    total = int(max(0, seconds))
    h = total // 3600
    m = (total % 3600) // 60
    s = total % 60
    if h > 0:
        return f"{h:02d}:{m:02d}:{s:02d}"
    return f"{m:02d}:{s:02d}"


def now_str() -> str:
    return datetime.now().strftime("%Y-%m-%d %H:%M:%S")


def resolve_command_path(command: str | None, fallback_name: str) -> str | None:
    if command:
        candidate = Path(command)
        if candidate.exists():
            return str(candidate)
        return None
    return shutil.which(fallback_name)


def check_ffmpeg_or_raise(ffmpeg_path: str | None = None, ffprobe_path: str | None = None) -> None:
    ffmpeg = resolve_command_path(ffmpeg_path, "ffmpeg")
    ffprobe = resolve_command_path(ffprobe_path, "ffprobe")
    if not ffmpeg or not ffprobe:
        raise FfmpegUnavailableError(
            "ffmpeg/ffprobe not found. Install FFmpeg and add to PATH, e.g. run `ffmpeg -version` to verify."
        )


def probe_duration(video_path: Path, ffprobe_path: str | None = None) -> float:
    ffprobe = resolve_command_path(ffprobe_path, "ffprobe") or "ffprobe"
    cmd = [
        ffprobe,
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
        str(video_path),
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode != 0:
        raise VideoDedupError(f"ffprobe failed to read duration: {video_path} | {proc.stderr.strip()}")
    try:
        return float(proc.stdout.strip())
    except ValueError as exc:
        raise VideoDedupError(f"Failed to parse video duration: {video_path}") from exc


def probe_pixel_format(video_path: Path, ffprobe_path: str | None = None) -> str | None:
    """Return the pixel format of the first video stream, or None on failure."""
    ffprobe = resolve_command_path(ffprobe_path, "ffprobe") or "ffprobe"
    cmd = [
        ffprobe,
        "-v", "error",
        "-select_streams", "v:0",
        "-show_entries", "stream=pix_fmt",
        "-of", "default=noprint_wrappers=1:nokey=1",
        str(video_path),
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True, timeout=10)
    if proc.returncode != 0:
        return None
    fmt = proc.stdout.strip()
    return fmt if fmt else None


def dump_json(path: Path, payload: dict) -> None:
    ensure_dir(path.parent)
    path.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")


def chunked(items: Iterable, size: int):
    batch = []
    for item in items:
        batch.append(item)
        if len(batch) >= size:
            yield batch
            batch = []
    if batch:
        yield batch
