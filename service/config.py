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

from dataclasses import dataclass
from pathlib import Path


@dataclass
class AppConfig:
    """Application-level configuration with all tunable parameters."""

    input_dir: Path
    output_dir: Path = Path("./results")
    interval: float = 2.0
    clip_threshold: float = 0.85
    orb_threshold: float = 0.2
    top_k: int = 20
    batch_size: int = 32
    device: str = "cuda"
    cache_dir: Path = Path("cache")
    model_dir: Path = Path("models")
    workers: int = 4
    resume: bool = False
    min_duration: float = 3.0
    orb_frames: int = 5
    ffmpeg_path: str | None = None
    ffprobe_path: str | None = None
    progress_jsonl: bool = False
    frame_size: int = 224
    max_file_size_bytes: int = 2 * 1024 * 1024 * 1024
    max_duration_seconds: float = 2 * 60 * 60
    large_video_interval: float = 6.0
    orb_effective_frame_threshold: float = 0.15

    def validate(self) -> None:
        if not self.input_dir.exists() or not self.input_dir.is_dir():
            raise ValueError(f"Input directory does not exist or is not a directory: {self.input_dir}")
        if self.interval <= 0:
            raise ValueError("--interval must be greater than 0")
        if not (0.0 <= self.clip_threshold <= 1.0):
            raise ValueError("--clip-threshold must be in [0, 1]")
        if not (0.0 <= self.orb_threshold <= 1.0):
            raise ValueError("--orb-threshold must be in [0, 1]")
        if self.top_k <= 0:
            raise ValueError("--top-k must be greater than 0")
        if self.batch_size <= 0:
            raise ValueError("--batch-size must be greater than 0")
        if self.device not in {"cuda", "cpu"}:
            raise ValueError("--device only supports cuda or cpu")
        if self.workers <= 0:
            raise ValueError("--workers must be greater than 0")
        if self.min_duration < 0:
            raise ValueError("--min-duration cannot be negative")
        if self.orb_frames <= 0:
            raise ValueError("--orb-frames must be greater than 0")


FILE_TYPE_MAP: dict[str, dict[str, object]] = {
    "video": {
        "label": "Video",
        "extensions": {
            ".mp4", ".mkv", ".avi", ".mov", ".flv", ".wmv", ".webm",
            ".ts", ".m4v", ".mpg", ".mpeg", ".3gp", ".vob", ".rm", ".rmvb", ".asf",
        },
    },
    "audio": {
        "label": "Audio",
        "extensions": {
            ".mp3", ".wav", ".flac", ".aac", ".ogg", ".wma", ".m4a", ".opus", ".ape", ".alac",
        },
    },
    "image": {
        "label": "Image",
        "extensions": {
            ".jpg", ".jpeg", ".png", ".gif", ".bmp", ".webp", ".tiff", ".svg", ".ico",
            ".heic", ".heif", ".avif",
        },
    },
}

ALL_EXTENSIONS: set[str] = {
    ext for cat in FILE_TYPE_MAP.values() for ext in cat["extensions"]  # type: ignore[union-attr]
}


def get_category_by_extension(ext: str) -> str | None:
    lower = ext.lower()
    for category, info in FILE_TYPE_MAP.items():
        if lower in info["extensions"]:  # type: ignore[operator]
            return category
    return None
