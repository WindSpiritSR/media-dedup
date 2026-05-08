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

import numpy as np


@dataclass
class CandidatePair:
    a_idx: int
    b_idx: int
    clip_similarity: float


class SimilarityIndexer:
    """Video-level vector nearest-neighbor retrieval. Prefers FAISS, falls back to sklearn."""

    def __init__(self) -> None:
        self.backend = "unknown"
        self._faiss = None
        try:
            import faiss  # type: ignore

            self._faiss = faiss
            self.backend = "faiss"
        except Exception:
            self.backend = "sklearn"

    @staticmethod
    def l2_normalize(mat: np.ndarray) -> np.ndarray:
        norms = np.linalg.norm(mat, axis=1, keepdims=True)
        norms = np.clip(norms, 1e-12, None)
        return mat / norms

    def query_topk_pairs(
        self,
        embeddings: np.ndarray,
        top_k: int,
        threshold: float,
    ) -> list[CandidatePair]:
        if embeddings.ndim != 2:
            raise ValueError("embeddings must be a 2D matrix")
        n = embeddings.shape[0]
        if n < 2:
            return []

        embs = self.l2_normalize(embeddings.astype(np.float32))

        if self.backend == "faiss" and self._faiss is not None:
            return self._query_with_faiss(embs, top_k, threshold)
        return self._query_with_sklearn(embs, top_k, threshold)

    def _query_with_faiss(
        self,
        embs: np.ndarray,
        top_k: int,
        threshold: float,
    ) -> list[CandidatePair]:
        faiss = self._faiss
        assert faiss is not None
        index = faiss.IndexFlatIP(embs.shape[1])
        index.add(embs)
        distances, indices = index.search(embs, min(top_k + 1, embs.shape[0]))

        pairs: dict[tuple[int, int], float] = {}
        for i in range(embs.shape[0]):
            for score, j in zip(distances[i], indices[i]):
                if j < 0 or i == j:
                    continue
                if score < threshold:
                    continue
                a, b = (i, int(j)) if i < int(j) else (int(j), i)
                prev = pairs.get((a, b), -1.0)
                if score > prev:
                    pairs[(a, b)] = float(score)
        return [CandidatePair(a_idx=a, b_idx=b, clip_similarity=s) for (a, b), s in pairs.items()]

    def _query_with_sklearn(
        self,
        embs: np.ndarray,
        top_k: int,
        threshold: float,
    ) -> list[CandidatePair]:
        from sklearn.metrics.pairwise import cosine_similarity

        sim = cosine_similarity(embs)
        pairs: dict[tuple[int, int], float] = {}
        for i in range(sim.shape[0]):
            order = np.argsort(sim[i])[::-1]
            rank_count = 0
            for j in order:
                if i == j:
                    continue
                rank_count += 1
                if rank_count > top_k:
                    break
                score = float(sim[i, j])
                if score < threshold:
                    continue
                a, b = (i, int(j)) if i < int(j) else (int(j), i)
                prev = pairs.get((a, b), -1.0)
                if score > prev:
                    pairs[(a, b)] = score
        return [CandidatePair(a_idx=a, b_idx=b, clip_similarity=s) for (a, b), s in pairs.items()]
