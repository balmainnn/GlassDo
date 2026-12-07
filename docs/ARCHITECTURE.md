# GlassDo Architecture

## Process & Threading Model
GlassDo runs as a single, tiny native Win32 process (`GlassDo.exe`) with no runtime VMs, no Electron, and no WebView2:
- **Main UI Thread:** Pure event-driven `GetMessageW` loop hosting the always-on widget (`WidgetController`) and the on-demand editor (`EditorController`, destroyed completely when closed).
- **Directory Watcher Thread:** Blocks on `ReadDirectoryChangesW` on `%APPDATA%\GlassDo` with 0% CPU until `tasks.json` or `settings.json` changes externally, then posts `WM_APP_RELOAD_DATA` to the UI thread.

## Wallpaper-Layer Integration (`Win+D` & Z-Order)
GlassDo uses a top-level `WS_POPUP` window with `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP` and `DWMWA_EXCLUDED_FROM_PEEK = TRUE`:
- An out-of-context `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` listens for foreground changes (0% CPU).
- Whenever a normal application window is foreground, `WM_WINDOWPOSCHANGING` and `SetWindowPos(HWND_BOTTOM)` keep GlassDo below all app windows.
- Whenever `Progman` or `WorkerW` (the desktop) becomes foreground (such as pressing `Win+D` or clicking the desktop), GlassDo raises itself just above the desktop so it remains visible and clickable, then drops back to `HWND_BOTTOM` as soon as any app window is focused.

## Liquid Glass Rendering Pipeline
1. **System Backdrop:**
   - Windows 11 (22H2+): `DwmSetWindowAttribute(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW)` + `DWMWA_WINDOW_CORNER_PREFERENCE`.
   - Windows 10 (1909+): `SetWindowCompositionAttribute(WCA_ACCENT_POLICY, ACCENT_ENABLE_ACRYLICBLURBEHIND)` + `CreateRoundRectRgn` / `SetWindowRgn`.
   - Fallback: Rich semi-transparent gradient panel.
2. **DirectComposition + Direct2D Overlay:**
   - Premultiplied-alpha DXGI flip-sequential swap chain bound to `IDCompositionVisual`.
   - Soft outer shadow, frosted tint, diagonal specular sheen, 64×64 wrapped procedural grain bitmap, and 1px directional top-left highlight stroke.
   - Wallpaper luminance sampled via `StretchBlt` + `GetDIBits` only on startup, wallpaper change, or move/resize.
