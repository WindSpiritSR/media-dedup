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

import io
import logging
import subprocess
from collections.abc import Callable
from pathlib import Path

import cv2
import numpy as np
from PIL import Image


logger = logging.getLogger(__name__)


class FrameExtractor:
    """Extract frames via FFmpeg pipe and decode in memory."""

    JPEG_SOI = b"\xff\xd8"
    JPEG_EOI = b"\xff\xd9"

    def __init__(
        self,
        frame_size: int = 224,
        ffmpeg_path: str | None = None,
        use_hw_decode: bool = True,
        hw_fallback_cb: Callable[[str], None] | None = None,
    ) -> None:
        self.frame_size = frame_size
        self.ffmpeg_path = ffmpeg_path or "ffmpeg"
        self.use_hw_decode = use_hw_decode
        self._has_cuda_decoder: bool | None = None
        self._hw_fallback_cb = hw_fallback_cb
        self._last_gpu_error: str | None = None

    def _notify(self, msg: str) -> None:
        logger.warning(msg)
        if self._hw_fallback_cb is not None:
            self._hw_fallback_cb(msg)

    def _check_cuda_decoder(self) -> bool:
        if self._has_cuda_decoder is not None:
            return self._has_cuda_decoder
        try:
            proc = subprocess.run(
                [self.ffmpeg_path, "-hide_banner", "-hwaccels"],
                capture_output=True, text=True, timeout=5,
            )
            self._has_cuda_decoder = "cuda" in proc.stdout.lower()
        except Exception:
            self._has_cuda_decoder = False
        return self._has_cuda_decoder

    def _try_gpu_decode(
        self,
        video_path: Path,
        interval: float,
        frame_callback: Callable[[int], None] | None = None,
    ) -> list[np.ndarray] | None:
        fps = 1.0 / max(interval, 1e-6)
        # scale_cuda scales and converts to nv12 on GPU, then hwdownload transfers
        # only the small frame — no format guessing, minimal PCIe bandwidth.
        vf = (
            f"fps={fps:.6f},"
            f"scale_cuda={self.frame_size}:{self.frame_size}:format=nv12,"
            f"hwdownload,format=nv12,"
            f"format=rgb24"
        )

        self._notify(f"Trying GPU decode for {video_path.name} with CUDA pipeline")
        frames = self._run_ffmpeg_raw([
            "-hwaccel", "cuda", "-hwaccel_output_format", "cuda",
            "-i", str(video_path),
            "-vf", vf,
            "-f", "rawvideo", "-pix_fmt", "rgb24", "-",
        ], frame_callback)
        if frames is not None:
            self._notify(f"GPU decode succeeded for {video_path.name}: {len(frames)} frames")
            return frames

        self._notify(f"GPU decode failed for {video_path.name}")
        return None

    def extract_frames(
        self,
        video_path: Path,
        interval: float,
        frame_callback: Callable[[int], None] | None = None,
    ) -> list[np.ndarray]:
        # Try GPU decode with retries
        if self.use_hw_decode and self._check_cuda_decoder():
            frames = self._try_gpu_decode(video_path, interval, frame_callback)
            if frames is not None:
                return frames

            # All GPU format attempts failed, fall back to CPU for this video
            self._notify(
                f"All GPU decode attempts failed for {video_path.name}, falling back to CPU"
            )

        # Fallback: software decode
        fps = 1.0 / max(interval, 1e-6)
        vf = f"fps={fps:.6f},scale={self.frame_size}:{self.frame_size}"
        return self._run_ffmpeg_or_raise(video_path, [
            "-i", str(video_path),
            "-vf", vf,
            "-f", "image2pipe", "-vcodec", "mjpeg", "-",
        ], frame_callback)

    def _run_ffmpeg_raw(
        self,
        cmd: list[str],
        frame_callback: Callable[[int], None] | None = None,
    ) -> list[np.ndarray] | None:
        """Read rawvideo (rgb24) pipe — no JPEG encode/decode overhead."""
        full_cmd = [self.ffmpeg_path, "-hide_banner", "-loglevel", "error"] + cmd
        proc = subprocess.Popen(
            full_cmd,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            bufsize=1024 * 1024,
        )

        if proc.stdout is None:
            proc.kill()
            return None

        frame_bytes = self.frame_size * self.frame_size * 3
        frames: list[np.ndarray] = []
        self._last_gpu_error = None

        try:
            while True:
                # read() on a pipe may return fewer bytes; loop until a full frame is read
                chunks: list[bytes] = []
                remaining = frame_bytes
                while remaining > 0:
                    chunk = proc.stdout.read(remaining)
                    if not chunk:
                        break
                    chunks.append(chunk)
                    remaining -= len(chunk)
                if remaining > 0:
                    break  # EOF before a complete frame
                raw = b"".join(chunks)
                frame = np.frombuffer(raw, dtype=np.uint8).reshape(
                    (self.frame_size, self.frame_size, 3)
                ).copy()
                frames.append(frame)
                if frame_callback is not None:
                    frame_callback(len(frames))

            stderr_text = (proc.stderr.read() if proc.stderr else b"").decode("utf-8", errors="ignore").strip()
            ret = proc.wait(timeout=10)
            if ret != 0:
                self._last_gpu_error = stderr_text or f"exit code {ret}"
                return None
        finally:
            if proc.poll() is None:
                proc.kill()

        if not frames:
            self._last_gpu_error = stderr_text or "no frames produced"

        return frames if frames else None

    def _run_ffmpeg(
        self,
        cmd: list[str],
        frame_callback: Callable[[int], None] | None = None,
    ) -> list[np.ndarray] | None:
        full_cmd = [self.ffmpeg_path, "-hide_banner", "-loglevel", "error"] + cmd
        proc = subprocess.Popen(
            full_cmd,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            bufsize=1024 * 1024,
        )

        if proc.stdout is None:
            proc.kill()
            return None

        frames: list[np.ndarray] = []
        buffer = bytearray()
        self._last_gpu_error = None

        try:
            while True:
                chunk = proc.stdout.read(4096)
                if not chunk:
                    break
                buffer.extend(chunk)

                while True:
                    soi = buffer.find(self.JPEG_SOI)
                    if soi < 0:
                        if len(buffer) > 2 * 1024 * 1024:
                            del buffer[:-1024]
                        break
                    eoi = buffer.find(self.JPEG_EOI, soi + 2)
                    if eoi < 0:
                        if soi > 0:
                            del buffer[:soi]
                        break

                    frame_bytes = bytes(buffer[soi : eoi + 2])
                    del buffer[: eoi + 2]
                    frame = self._decode_jpeg(frame_bytes)
                    if frame is not None:
                        frames.append(frame)
                        if frame_callback is not None:
                            frame_callback(len(frames))

            # Must read stderr *before* wait() — after wait() the pipe may be closed
            stderr_text = (proc.stderr.read() if proc.stderr else b"").decode("utf-8", errors="ignore").strip()
            ret = proc.wait(timeout=10)
            if ret != 0:
                self._last_gpu_error = stderr_text or f"exit code {ret}"
                return None
        finally:
            if proc.poll() is None:
                proc.kill()

        if not frames:
            self._last_gpu_error = stderr_text or "no frames produced"

        return frames if frames else None

    def _run_ffmpeg_or_raise(
        self,
        video_path: Path,
        cmd: list[str],
        frame_callback: Callable[[int], None] | None = None,
    ) -> list[np.ndarray]:
        full_cmd = [self.ffmpeg_path, "-hide_banner", "-loglevel", "error"] + cmd
        proc = subprocess.Popen(
            full_cmd,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            bufsize=1024 * 1024,
        )

        if proc.stdout is None:
            proc.kill()
            raise RuntimeError("FFmpeg stdout pipe not available")

        frames: list[np.ndarray] = []
        buffer = bytearray()

        try:
            while True:
                chunk = proc.stdout.read(4096)
                if not chunk:
                    break
                buffer.extend(chunk)

                while True:
                    soi = buffer.find(self.JPEG_SOI)
                    if soi < 0:
                        if len(buffer) > 2 * 1024 * 1024:
                            del buffer[:-1024]
                        break
                    eoi = buffer.find(self.JPEG_EOI, soi + 2)
                    if eoi < 0:
                        if soi > 0:
                            del buffer[:soi]
                        break

                    frame_bytes = bytes(buffer[soi : eoi + 2])
                    del buffer[: eoi + 2]
                    frame = self._decode_jpeg(frame_bytes)
                    if frame is not None:
                        frames.append(frame)
                        if frame_callback is not None:
                            frame_callback(len(frames))

            ret = proc.wait(timeout=10)
            if ret != 0:
                stderr = (proc.stderr.read() if proc.stderr else b"").decode("utf-8", errors="ignore")
                raise RuntimeError(f"FFmpeg frame extraction failed: {stderr.strip()}")
        finally:
            if proc.poll() is None:
                proc.kill()

        return frames

    @staticmethod
    def sample_frames_evenly(frames: list[np.ndarray], n: int) -> list[np.ndarray]:
        if not frames:
            return []
        if len(frames) <= n:
            return frames
        idx = np.linspace(0, len(frames) - 1, n, dtype=int)
        return [frames[i] for i in idx]

    @staticmethod
    def to_gray(frame: np.ndarray) -> np.ndarray:
        return cv2.cvtColor(frame, cv2.COLOR_RGB2GRAY)

    @staticmethod
    def _decode_jpeg(frame_bytes: bytes) -> np.ndarray | None:
        try:
            with Image.open(io.BytesIO(frame_bytes)) as im:
                rgb = im.convert("RGB")
                return np.asarray(rgb)
        except Exception:
            return None
