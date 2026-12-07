# GlassDo

> A featherweight, Apple-style **liquid glass** to-do widget that lives directly on your Windows desktop wallpaper layer.

Built in native **Rust** with **Win32**, **Direct2D**, **DirectWrite**, and **DirectComposition** — zero Electron, zero WebView2, zero polling loops.

---

## Screenshots

<!-- Replace these placeholders after capturing on your desktop -->
> **Capturing screenshots / GIFs:**
> 1. Launch `GlassDo.exe` over your desktop wallpaper.
> 2. Use **Win + Shift + S** (Snipping Tool) to capture the widget over both a light and dark wallpaper, and save as `docs/screenshot-dark.png` and `docs/screenshot-light.png`.
> 3. Use ScreenToGif or Xbox Game Bar to record a short clip of clicking bullets and using `Ctrl+Alt+T` to edit, saved as `docs/demo.gif`.

| Dark Glass (Dark Wallpaper) | Light Glass (Light Wallpaper) |
| :---: | :---: |
| `docs/screenshot-dark.png` *(placeholder)* | `docs/screenshot-light.png` *(placeholder)* |

---

## Features

- **Wallpaper-Integrated Display:** Sits behind all normal windows and above the desktop wallpaper (`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`), never appears in the taskbar or `Alt+Tab`, never steals focus, and survives `Win+D` ("Show Desktop").
- **Liquid Glass Visuals:**
  - **Windows 11 (22H2+):** Native `DWMWA_SYSTEMBACKDROP_TYPE` Acrylic + rounded corners.
  - **Windows 10 (1909+):** `SetWindowCompositionAttribute` Acrylic blur-behind with `CreateRoundRectRgn` corner clipping.
  - **Fallback:** Semi-transparent frosted gradient panel on unsupported builds.
  - **Layered Glass Details:** 1px directional top-left inner highlight stroke, diagonal specular sheen, subtle wrapped procedural grain, soft outer drop shadow, and automatic text contrast from sampled wallpaper luminance.
- **Direct Interaction:** Click any bullet directly on the desktop to toggle completion with a soft strikethrough and 60fps on-demand pulse animation.
- **Quick Native Editor (`Ctrl+Alt+T` or Double-Click):** Add, inline edit (`F2`), delete (`Del`), drag-and-drop reorder, 1-level subtasks, priority color dots, and full undo/redo (`Ctrl+Z` / `Ctrl+Y`). Destroys its window and frees resources on `Esc`/close.
- **Live JSON Reload:** Edit `%APPDATA%\GlassDo\tasks.json` or `settings.json` in any text editor and watch GlassDo reload instantly via `ReadDirectoryChangesW` (no polling).
- **Resilient Persistence:** Atomic writes (`.tmp` → rename) with rolling `.bak` recovery and schema versioning.
- **System Integration:** Tray icon menu, click-through mode, Per-Monitor V2 DPI scaling, monitor-aware position restore, `HKCU` Run autostart toggle, single-instance mutex, and `TaskbarCreated` Explorer-restart recovery.

---

## Measured Performance

Measured on **Windows 10 22H2 (Build 19045)** with the LTO release build (`GlassDo.exe`, `419.5 KB`):

| Metric | Measured Result | Target |
| :--- | :--- | :--- |
| **Executable Size (`GlassDo.exe`)** | **419.5 KB** (`218.8 KB` zipped) | Minimal |
| **Idle Working Set (post-init)** | **0.37 MB** (active after redraw: **9.03 MB**) | < 25 MB (aim < 15 MB) |
| **Idle Private Bytes** | **11.36 MB** | Minimal |
| **Idle CPU (3s window)** | **0.00% (0.0000s)** | 0% |
| **500-Task Stress Test** | **8.52 MB WS / 12.31 MB Private** | No leaks |
| **After Restoring 4 Tasks** | **9.03 MB WS / 12.52 MB Private** | Returns to baseline |

---

## Installation

### Option 1: Windows Installer (Recommended)
1. Download `GlassDo-v1.0.0-setup-x64.exe` from [Releases](../../releases).
2. Run the installer (no administrator rights required; installs per-user under `%LOCALAPPDATA%\Programs\GlassDo`).
3. Optionally check **"Start GlassDo automatically with Windows"** during setup.

### Option 2: Portable
1. Download `GlassDo-v1.0.0-portable-x64.zip` from [Releases](../../releases).
2. Extract and run `GlassDo.exe`.

---

## Usage & Hotkeys

| Action | Shortcut / Gesture |
| :--- | :--- |
| **Open Quick Editor** | `Ctrl+Alt+T` (global) or double-click widget or tray icon |
| **Toggle Task on Desktop** | Click the bullet circle directly on the widget |
| **Move / Resize Widget** | Drag widget body / drag bottom-right corner |
| **Add Task (Editor)** | `Enter` |
| **Inline Edit (Editor)** | Double-click task or press `F2` |
| **Reorder Tasks (Editor)** | Drag and drop, or `Alt+Up` / `Alt+Down` |
| **Toggle Selected (Editor)** | `Space` |
| **Delete Selected (Editor)** | `Delete` |
| **Undo / Redo (Editor)** | `Ctrl+Z` / `Ctrl+Y` |
| **Close Editor** | `Esc` |

---

## Configuration Reference

Data and logs are stored in `%APPDATA%\GlassDo\`:
- `tasks.json` — your tasks, subtasks, priorities (`none`, `low`, `medium`, `high`), and due dates.
- `settings.json` — widget appearance and behavior:

```json
{
  "schema_version": 1,
  "x": 48,
  "y": 48,
  "width": 340,
  "height": 420,
  "monitor_name": null,
  "theme": "auto",
  "accent_color": "#0A84FF",
  "opacity": 0.72,
  "blur_strength": 1.0,
  "corner_radius": 26.0,
  "font_size": 14.5,
  "click_through": false,
  "visible": true,
  "hotkey": "Ctrl+Alt+T",
  "autostart": false
}
```
- `glassdo.log` — rotating log file (max 256 KB).

---

## Building from Source

### Prerequisites
- [Rust](https://rustup.rs/) (stable toolchain)
- Optional: [Inno Setup 6](https://jrsoftware.org/isinfo.php) to build the `.exe` installer locally

### One-Command Build & Package
```powershell
.\build.ps1
```
Outputs are placed in `dist/` (`GlassDo-v1.0.0-portable-x64.zip`, `GlassDo-v1.0.0-setup-x64.exe` if Inno Setup is installed, and `SHA256SUMS.txt`).

### Tests & Linting
```powershell
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

---

## Wallpaper-Layer Design & Tradeoffs

There are two common ways to place a widget on the Windows desktop:
1. **`Progman` / `WorkerW` Parenting:** Sends `0x052C` to `Progman` and parents the widget to the spawned `WorkerW`. *Tradeoff:* Breaks or loses DWM Acrylic backdrop composition on several Windows 10/11 builds, and the `WorkerW` hierarchy changed in **Windows 11 24H2**.
2. **`HWND_BOTTOM` + `EVENT_SYSTEM_FOREGROUND` Z-Order Guard (Used by GlassDo):** Keeps GlassDo as a top-level `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` window with `DWMWA_EXCLUDED_FROM_PEEK = TRUE`. An out-of-context `SetWinEventHook` watches foreground changes at 0% CPU: when any app window is focused, GlassDo stays at `HWND_BOTTOM`; when `Progman` or `WorkerW` becomes foreground (`Win+D` or clicking the desktop), GlassDo raises itself just above the desktop so it remains visible and clickable, then drops back to `HWND_BOTTOM` when any app activates.

---

## Known Limitations & FAQ

- **Why is `GlassDo.exe` not using WebView2?** To keep idle memory well below 25 MB and startup under 15 ms, both the widget and the on-demand editor are pure native Rust + Direct2D/DirectWrite.
- **Does it require administrator privileges?** No. Everything runs per-user, including the installer (`{localappdata}`) and autostart (`HKCU\...\Run`).
- **Windows 10 Acrylic during drag:** On some Windows 10 builds, DWM Acrylic may briefly stutter while dragging the window rapidly; this is a known Windows 10 DWM behavior and settles immediately on release.

---

## License

[MIT](LICENSE)
