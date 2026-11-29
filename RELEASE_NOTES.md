# FXdisk v1.1.0

**FXdesignz FZC** • [fxcodez.com](https://fxcodez.com)

## Core Engine
- **Direct Raw-Volume NTFS `$MFT` Parsing:** `FSCTL_GET_RETRIEVAL_POINTERS` multi-extent support, extension MFT record merging, `$ATTRIBUTE_LIST` (`0x20`) handling, and 48-bit parent reference masking.
- **Multi-Threaded Fallback:** `NtQueryDirectoryFile` fallback for ReFS, exFAT, FAT32, and network shares.

## Native Rust UI (`eframe` / `egui`)
- **Virtualized Tree Table & `FILE TYPES` Sidebar:** Synchronized breakdown sidebar with draggable splitters and configurable UI font scaling.
- **GPU-Blitted 3D Parabolic Cushion Squarified Treemap:** `File Type` and `File Size` shade keys, minimum file size culling, left-justified layout, border-only folder selection highlights, and native Windows Explorer right-click actions (`Open in File Explorer`, `Properties`, `Copy Full Path`, `Zoom Treemap to Folder`).
- **Dual Theme Parity:** Dark (`#141414`) and Light (`#F0F2F5`) themes with Selective Spot Crimson (`#AA182C`) accents (`DESIGN.md` v2.0.0).

## Downloads Included
- `FXdisk_Setup_1.1.0_x64.exe` — Windows 11 x64 Inno Setup installer (with optional Explorer context-menu integration).
- `FXdisk_Portable_1.1.0_x64.zip` — Standalone single-binary portable release (`fxdisk.exe`).
