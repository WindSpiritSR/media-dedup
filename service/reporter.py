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

from config import get_category_by_extension
from utils import dump_json, ensure_dir, now_str


def _get_file_category(file_path: str) -> str:
    return get_category_by_extension(Path(file_path).suffix) or "unknown"


@dataclass
class PairResult:
    a_path: str
    b_path: str
    clip_similarity: float
    orb_match_rate: float
    confidence: str


class Reporter:
    """Generate JSON report."""

    def __init__(self, output_dir: Path) -> None:
        self.output_dir = output_dir
        ensure_dir(self.output_dir)

    @staticmethod
    def build_groups(pairs: list[PairResult]) -> list[list[str]]:
        parent: dict[str, str] = {}

        def find(x: str) -> str:
            parent.setdefault(x, x)
            if parent[x] != x:
                parent[x] = find(parent[x])
            return parent[x]

        def union(a: str, b: str) -> None:
            ra, rb = find(a), find(b)
            if ra != rb:
                parent[rb] = ra

        for p in pairs:
            union(p.a_path, p.b_path)

        groups: dict[str, set[str]] = {}
        for node in list(parent.keys()):
            root = find(node)
            groups.setdefault(root, set()).add(node)

        return [sorted(list(v)) for v in groups.values()]

    def write(
        self,
        scan_dir: Path,
        total_videos: int,
        processing_seconds: float,
        pairs: list[PairResult],
        video_meta: dict[str, dict],
    ) -> Path:
        groups = self.build_groups(pairs)
        scan_time = now_str()

        pair_lookup: dict[tuple[str, str], PairResult] = {}
        for p in pairs:
            k = tuple(sorted([p.a_path, p.b_path]))
            pair_lookup[k] = p

        duplicate_groups = []
        for i, videos in enumerate(groups, start=1):
            group_pairs = []
            for ia in range(len(videos)):
                for ib in range(ia + 1, len(videos)):
                    key = tuple(sorted([videos[ia], videos[ib]]))
                    if key in pair_lookup:
                        group_pairs.append(pair_lookup[key])

            if not group_pairs:
                continue

            best = max(group_pairs, key=lambda x: (x.orb_match_rate, x.clip_similarity))
            confidence = "medium"
            if any(p.confidence == "high" for p in group_pairs):
                confidence = "high"

            duplicate_groups.append(
                {
                    "group_id": i,
                    "confidence": confidence,
                    "clip_similarity": round(float(best.clip_similarity), 6),
                    "orb_match_rate": round(float(best.orb_match_rate), 6),
                    "videos": videos,
                    "category": _get_file_category(videos[0]) if videos else "unknown",
                }
            )

        category_counts: dict[str, int] = {}
        for path in video_meta:
            cat = _get_file_category(path)
            category_counts[cat] = category_counts.get(cat, 0) + 1

        summary = {
            "total_videos": total_videos,
            "duplicate_pairs": len(pairs),
            "high_confidence": len([p for p in pairs if p.confidence == "high"]),
            "medium_confidence": len([p for p in pairs if p.confidence == "medium"]),
            "processing_time_seconds": round(processing_seconds, 3),
            "category_counts": category_counts,
        }

        payload = {
            "meta": {
                "scan_dir": str(scan_dir),
                "scan_time": scan_time,
            },
            "summary": summary,
            "duplicate_groups": duplicate_groups,
            "video_stats": {
                path: {"size_bytes": int(meta.get("size_bytes", 0)), "mtime": float(meta.get("mtime", 0))}
                for path, meta in video_meta.items()
            },
        }

        json_path = self.output_dir / "report.json"
        dump_json(json_path, payload)
        return json_path
