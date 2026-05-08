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

import cv2
import numpy as np


@dataclass
class OrbVerificationResult:
    match_rate: float
    valid_frames: int
    total_frames: int


def classify_match_rate(match_rate: float) -> str:
    if match_rate > 0.5:
        return "high"
    if match_rate > 0.2:
        return "medium"
    return "low"


class OrbVerifier:
    """ORB + RANSAC fine-grained verification."""

    def __init__(
        self,
        ratio: float = 0.75,
        nfeatures: int = 1000,
        frame_valid_threshold: float = 0.15,
    ) -> None:
        self.ratio = ratio
        self.frame_valid_threshold = frame_valid_threshold
        self.orb = cv2.ORB_create(nfeatures=nfeatures)
        self.bf = cv2.BFMatcher(cv2.NORM_HAMMING)

    def verify(
        self,
        frames_a: list[np.ndarray],
        frames_b: list[np.ndarray],
    ) -> OrbVerificationResult:
        total = min(len(frames_a), len(frames_b))
        if total == 0:
            return OrbVerificationResult(match_rate=0.0, valid_frames=0, total_frames=0)

        valid = 0
        for frame_a, frame_b in zip(frames_a[:total], frames_b[:total]):
            rate = self._single_frame_rate(frame_a, frame_b)
            if rate > self.frame_valid_threshold:
                valid += 1

        pair_rate = valid / total
        return OrbVerificationResult(match_rate=pair_rate, valid_frames=valid, total_frames=total)

    def _single_frame_rate(self, frame_a: np.ndarray, frame_b: np.ndarray) -> float:
        gray_a = cv2.cvtColor(frame_a, cv2.COLOR_RGB2GRAY)
        gray_b = cv2.cvtColor(frame_b, cv2.COLOR_RGB2GRAY)

        kp1, des1 = self.orb.detectAndCompute(gray_a, None)
        kp2, des2 = self.orb.detectAndCompute(gray_b, None)

        if des1 is None or des2 is None or not kp1 or not kp2:
            return 0.0

        matches = self.bf.knnMatch(des1, des2, k=2)
        good_matches = []
        for pair in matches:
            if len(pair) < 2:
                continue
            m, n = pair
            if m.distance < self.ratio * n.distance:
                good_matches.append(m)

        if len(good_matches) < 4:
            return 0.0

        src_pts = np.float32([kp1[m.queryIdx].pt for m in good_matches]).reshape(-1, 1, 2)
        dst_pts = np.float32([kp2[m.trainIdx].pt for m in good_matches]).reshape(-1, 1, 2)

        _, mask = cv2.findHomography(src_pts, dst_pts, cv2.RANSAC, 5.0)
        if mask is None:
            return 0.0

        inliers = int(mask.ravel().sum())
        denom = max(1, min(len(kp1), len(kp2)))
        return float(inliers) / float(denom)
