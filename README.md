<div align="center">
  <img src="docs/assets/FXdisk_rev.png" alt="FXdisk" height="48" />
  <p><strong>Ultra-Fast Native Windows 11 NTFS Disk Space Analyzer</strong></p>
  <p>
    <em>Direct <code>$MFT</code> Volume Parsing • Virtualized Tree Table • GPU-Blitted 3D Cushion Treemap</em>
  </p>
</div>

---

![FXdisk Main Interface](docs/assets/fxdisk_main.png)

## Key Features

- **Direct NTFS `$MFT` Engine:** Reads the Master File Table directly via `FSCTL_GET_NTFS_VOLUME_DATA` and `FSCTL_GET_RETRIEVAL_POINTERS` (with fragmented run, `$ATTRIBUTE_LIST` `0x20`, and extension record merging) to scan 1M+ files in seconds. Falls back to `NtQueryDirectoryFile` for subfolders and non-NTFS volumes (`ReFS`, `exFAT`, `FAT32`).
- **3D Parabolic Pillow Cushion Treemap:** Offscreen-rendered squarified treemap with zero-gap integer edge snapping, remainder consolidation (`[X files < Min Size]`), and `Free Space` right-hand slice.
- **Virtualized Tree Table:** $O(1)$ pre-sorted folder expansion via `egui_extras::TableBuilder` with `% PARENT` progress bars, logical/allocated sizes, file/folder counts, timestamps, and DOS attributes.
- **Synced `FILE TYPES` Shade Key:** Live extension breakdown with color swatches, inline `%` bars, allocated size, file count, `File Type | File Size` mode toggle, and click-to-highlight in the treemap.
- **Right-Click Context Menus:** Open in File Explorer (`/select`), Open/Launch, Copy Full/Parent Path, Zoom Treemap to Folder, and native Windows Properties (`ShellExecuteExW`).
- **Dual-Mode FXdesignz Design System:** Dark (`#141414` Deep Jet) and Light (`#F0F2F5` Soft Gray) parity with Selective Spot Crimson (`#AA182C`), adjustable UI/Table Font Scale (`85%–140%`), and persistent config in `%APPDATA%\FXdesignz\FXdisk\config.toml`.

## Documentation

- Open [docs/help.html](docs/help.html) in any browser for the full illustrated User Guide.

## Building from Source

### Prerequisites
- Windows 10 / 11 (x64)
- Rust toolchain (`1.75+`, MSVC or `x86_64-pc-windows-gnullvm`)

### Commands
```powershell
cd app
cargo test
cargo build --release
```
The standalone executable is output to `app/target/release/fxdisk.exe` (with embedded icon and `requireAdministrator` manifest for direct `$MFT` access).

## Repository Structure
```
FXtree/
├── app/
│   ├── src/
│   │   ├── main.rs        # Entry point, window icon, CLI flags (--scan, --screenshot)
│   │   ├── model.rs       # Cache-friendly MftArena & MftNode structs
│   │   ├── scanner.rs     # Direct NTFS $MFT parser + NtQueryDirectoryFile fallback
│   │   ├── theme.rs       # FXdesignz Design System v2.0.0 tokens & font scaling
│   │   ├── treemap.rs     # Zero-gap squarified 3D pillow cushion renderer
│   │   └── ui/            # Modular egui UI (mod.rs, settings.rs, about.rs)
│   ├── assets/            # Brand logos, .ico/.png icons, DESIGN.md
│   ├── build.rs           # Embeds app icon & UAC manifest on Windows
│   └── Cargo.toml
├── docs/
│   ├── help.html          # Illustrated HTML User Guide
│   └── assets/            # Help screenshots & logos
├── installer/
│   ├── fxdisk.iss         # Inno Setup script
│   └── install.cmd        # Self-extracting installer script
└── LICENSE
```

---

**FXdesignz FZC** • [fxcodez.com](https://fxcodez.com) • `V1.1.0`
