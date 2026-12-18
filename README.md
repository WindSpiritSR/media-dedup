# MediaDedup

Cross-platform native desktop media deduplication tool built with **Rust**, **GPUI Kit**, **ONNX Runtime (`ort`)**, **pure-sift**, and **FFmpeg**.

## Tech Stack

- **Desktop UI**: `gpui-kit` (GPU-accelerated native UI across Windows DX12, macOS Metal, Linux Vulkan/Wayland/X11)
- **Visual Embeddings**: `ort` (ONNX Runtime dynamic loading) with DirectML (Windows), CoreML (macOS), CUDA/CPU
- **Fast Hashing**: 64-bit `dHash` (normal + horizontal mirror) via `fast_image_resize` + hardware `POPCNT`
- **Local Feature Verification**: `pure-sift` (`#![forbid(unsafe_code)]` SIFT + RANSAC)
- **Cache**: `redb` embedded key-value store
- **Toolchain & Tasks**: Managed via `mise`

## Quick Start

```bash
# Install Rust toolchain via mise
mise install

# Run format and clippy lint
mise run check

# Launch GPUI desktop app
mise run dev

# Run headless CLI
mise run cli -- --input-dir /path/to/media
```
