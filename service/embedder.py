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

from collections.abc import Callable
from dataclasses import dataclass

import numpy as np
import torch
from PIL import Image
from transformers import CLIPModel, CLIPProcessor


@dataclass
class EmbeddingResult:
    embedding: np.ndarray
    frame_count: int


class ClipEmbedder:
    """CLIP visual embedding extraction with GPU and batch inference."""

    def __init__(self, device: str = "cuda", batch_size: int = 32, model_dir: str | None = None) -> None:
        self.requested_device = device
        self.batch_size = batch_size
        self.device = self._resolve_device(device)
        self.model = CLIPModel.from_pretrained("openai/clip-vit-base-patch32", cache_dir=model_dir)
        self.processor = CLIPProcessor.from_pretrained("openai/clip-vit-base-patch32", cache_dir=model_dir)
        self.model.eval()
        self.model.to(self.device)

    @staticmethod
    def _resolve_device(device: str) -> torch.device:
        if device == "cuda" and torch.cuda.is_available():
            return torch.device("cuda")
        return torch.device("cpu")

    @staticmethod
    def _l2_normalize(vec: np.ndarray) -> np.ndarray:
        norm = float(np.linalg.norm(vec))
        if norm < 1e-12:
            return vec
        return vec / norm

    def embed_video_frames(
        self,
        frames: list[np.ndarray],
        progress_cb: Callable[[int, int], None] | None = None,
    ) -> EmbeddingResult:
        if not frames:
            return EmbeddingResult(embedding=np.zeros((512,), dtype=np.float32), frame_count=0)

        images = [Image.fromarray(f) for f in frames]
        total = len(images)
        n_batches = (total + self.batch_size - 1) // self.batch_size

        gpu_vecs: list[torch.Tensor] = []
        for batch_idx in range(n_batches):
            start = batch_idx * self.batch_size
            end = min(start + self.batch_size, total)
            batch_images = images[start:end]

            inputs = self.processor(images=batch_images, return_tensors="pt", padding=True)
            inputs = {k: v.to(self.device) for k, v in inputs.items()}

            with torch.no_grad():
                feats = self.model.get_image_features(**inputs)
                if not isinstance(feats, torch.Tensor):
                    feats = feats.pooler_output
                feats = torch.nn.functional.normalize(feats, p=2, dim=1)
            gpu_vecs.append(feats)

            if progress_cb is not None:
                progress_cb(end, total)

        all_feats = torch.cat(gpu_vecs, dim=0)
        mean_vec = all_feats.mean(dim=0)
        mean_vec = torch.nn.functional.normalize(mean_vec, p=2, dim=0)
        result = mean_vec.cpu().numpy().astype(np.float32)
        return EmbeddingResult(embedding=result, frame_count=total)
