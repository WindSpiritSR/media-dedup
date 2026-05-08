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

import hashlib
import pickle
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import numpy as np

from utils import ensure_dir


@dataclass
class CacheEntry:
    """Cache entry structure."""

    key: str
    embedding: np.ndarray
    frame_count: int
    duration_seconds: float


class EmbeddingCache:
    """Manage video fingerprint cache with incremental run support."""

    def __init__(self, cache_dir: Path) -> None:
        self.cache_dir = cache_dir
        self.cache_file = self.cache_dir / "embeddings.pkl"
        self._data: dict[str, CacheEntry] = {}
        ensure_dir(self.cache_dir)

    def load(self) -> None:
        if not self.cache_file.exists():
            self._data = {}
            return
        with self.cache_file.open("rb") as f:
            raw = pickle.load(f)
        parsed: dict[str, CacheEntry] = {}
        for k, v in raw.items():
            parsed[k] = CacheEntry(
                key=v["key"],
                embedding=np.asarray(v["embedding"], dtype=np.float32),
                frame_count=int(v.get("frame_count", 0)),
                duration_seconds=float(v.get("duration_seconds", 0.0)),
            )
        self._data = parsed

    @property
    def count(self) -> int:
        return len(self._data)

    def save(self) -> None:
        tmp_file = self.cache_file.with_suffix(".pkl.tmp")
        serializable: dict[str, Any] = {}
        for k, v in self._data.items():
            serializable[k] = {
                "key": v.key,
                "embedding": v.embedding.astype(np.float32),
                "frame_count": v.frame_count,
                "duration_seconds": v.duration_seconds,
            }
        with tmp_file.open("wb") as f:
            pickle.dump(serializable, f)
        tmp_file.replace(self.cache_file)

    def make_key(self, path: Path) -> str:
        stat = path.stat()
        signature = f"{path.resolve()}|{stat.st_mtime_ns}|{stat.st_size}"
        return hashlib.sha256(signature.encode("utf-8")).hexdigest()

    def get(self, path: Path) -> CacheEntry | None:
        return self._data.get(self.make_key(path))

    def put(
        self,
        path: Path,
        embedding: np.ndarray,
        frame_count: int,
        duration_seconds: float,
    ) -> None:
        key = self.make_key(path)
        self._data[key] = CacheEntry(
            key=key,
            embedding=np.asarray(embedding, dtype=np.float32),
            frame_count=frame_count,
            duration_seconds=duration_seconds,
        )
