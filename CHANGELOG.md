# Changelog

All notable changes to **GlassDo** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-12-07

### Added
- Always-on desktop wallpaper-layer widget rendered with Direct2D, DirectWrite, and DirectComposition.
- Liquid glass aesthetic: Win11 `DWMWA_SYSTEMBACKDROP_TYPE` Acrylic, Win10 `SetWindowCompositionAttribute` Acrylic with rounded region clipping, and semi-transparent gradient fallback.
- Procedural grain overlay, directional 1px inner highlight stroke, diagonal specular sheen, and soft outer shadow.
- Automatic wallpaper luminance sampling and Windows light/dark theme adaptation.
- `Win+D` survival and non-focus-stealing behavior (`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`, `DWMWA_EXCLUDED_FROM_PEEK`, `SetWinEventHook` z-order guard).
- Per-Monitor V2 DPI awareness, monitor-aware position/size persistence, and display hot-plug clamping.
- On-demand native editor (`Ctrl+Alt+T` or double-click) with inline edit, subtasks, priorities, drag-and-drop reorder, and undo/redo (`Ctrl+Z` / `Ctrl+Y`).
- Live reload via `ReadDirectoryChangesW` on `%APPDATA%\GlassDo\tasks.json` and `settings.json`.
- Atomic JSON persistence with rolling `.bak` recovery and schema versioning.
- System tray icon with context menu, click-through mode, HKCU autostart toggle, single-instance mutex, and `TaskbarCreated` recovery.
- Portable zip, Inno Setup installer, and GitHub Actions CI/Release workflows.
