use crate::model::{
    compute_ext_len, dos_attrs_to_flags, DriveInfo, ExtensionStat, MftArena, MftNode, ATTR_DIR,
    INVALID_NODE,
};
use crate::theme::FxTheme;
use crossbeam_channel::{unbounded, Receiver, Sender};
use eframe::egui;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

const MFT_REF_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;

pub enum ScanUpdate {
    Progress {
        files: u64,
        dirs: u64,
        bytes: u64,
    },
    Finished(Result<Arc<MftArena>, String>),
}

pub struct ScanHandle {
    pub cancel: Arc<AtomicBool>,
    pub rx: Receiver<ScanUpdate>,
}

pub fn start_scan(root_path: PathBuf, theme: FxTheme, ctx: egui::Context) -> ScanHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = unbounded();

    let cancel_bg = Arc::clone(&cancel);
    std::thread::spawn(move || {
        let start = Instant::now();
        let result = run_scan(&root_path, &theme, &cancel_bg, &tx, &ctx, start);
        let _ = tx.send(ScanUpdate::Finished(result));
        ctx.request_repaint();
    });

    ScanHandle { cancel, rx }
}

fn run_scan(
    root_path: &Path,
    theme: &FxTheme,
    cancel: &AtomicBool,
    tx: &Sender<ScanUpdate>,
    ctx: &egui::Context,
    start: Instant,
) -> Result<Arc<MftArena>, String> {
    if !root_path.exists() {
        return Err(format!("Path does not exist: {}", root_path.display()));
    }

    let vol_info = query_volume_for_path(root_path);
    let is_vol_root = is_volume_root(root_path);

    if is_vol_root && vol_info.fs_type.eq_ignore_ascii_case("NTFS") {
        #[cfg(target_os = "windows")]
        {
            if let Ok(arena) = scan_ntfs_mft(root_path, &vol_info, theme, cancel, tx, ctx, start) {
                return Ok(Arc::new(arena));
            }
            if cancel.load(Ordering::Relaxed) {
                return Err("Scan cancelled".to_string());
            }
        }
    }

    let arena = scan_nt_directory_fallback(root_path, &vol_info, theme, cancel, tx, ctx, start)?;
    Ok(Arc::new(arena))
}

fn is_volume_root(path: &Path) -> bool {
    let s = path.to_string_lossy();
    let bytes = s.as_bytes();
    (bytes.len() == 3 && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/'))
        || (bytes.len() == 2 && bytes[1] == b':')
}

struct VolumeMeta {
    label: String,
    fs_type: String,
    total_bytes: u64,
    free_bytes: u64,
}

fn query_volume_for_path(path: &Path) -> VolumeMeta {
    #[cfg(target_os = "windows")]
    {
        let s = path.to_string_lossy();
        if s.len() >= 2 && s.as_bytes()[1] == b':' {
            let root = format!("{}:\\", s.chars().next().unwrap_or('C'));
            if let Some(info) = win_query_drive_info(&root) {
                return VolumeMeta {
                    label: info.label,
                    fs_type: info.fs_type,
                    total_bytes: info.total_bytes,
                    free_bytes: info.free_bytes,
                };
            }
        }
    }
    VolumeMeta {
        label: String::new(),
        fs_type: "FS".to_string(),
        total_bytes: 0,
        free_bytes: 0,
    }
}

pub fn enumerate_drives() -> Vec<DriveInfo> {
    #[cfg(target_os = "windows")]
    {
        win_enumerate_drives()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Vec::new()
    }
}

// ============================================================================
// Windows FFI + NTFS $MFT + NtQueryDirectoryFile Engine
// ============================================================================
#[cfg(target_os = "windows")]
mod win_ffi {
    use std::ffi::c_void;

    pub type HANDLE = *mut c_void;
    pub const INVALID_HANDLE_VALUE: HANDLE = (-1isize) as HANDLE;

    pub const GENERIC_READ: u32 = 0x8000_0000;
    pub const FILE_SHARE_READ: u32 = 0x0000_0001;
    pub const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    pub const FILE_SHARE_DELETE: u32 = 0x0000_0004;
    pub const OPEN_EXISTING: u32 = 3;
    pub const FILE_FLAG_NO_BUFFERING: u32 = 0x2000_0000;
    pub const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    pub const FILE_LIST_DIRECTORY: u32 = 0x0001;
    pub const SYNCHRONIZE: u32 = 0x0010_0000;
    pub const FILE_SYNCHRONOUS_IO_NONALERT: u32 = 0x0000_0020;

    pub const FSCTL_GET_NTFS_VOLUME_DATA: u32 = 0x0009_0064;
    pub const FSCTL_GET_RETRIEVAL_POINTERS: u32 = 0x0009_0073;

    pub const DRIVE_FIXED: u32 = 3;
    pub const DRIVE_REMOVABLE: u32 = 2;
    pub const DRIVE_REMOTE: u32 = 4;

    pub const FILE_BOTH_DIR_INFORMATION: u32 = 3;

    #[repr(C)]
    #[derive(Default)]
    pub struct NtfsVolumeDataBuffer {
        pub volume_serial_number: i64,
        pub number_sectors: i64,
        pub total_clusters: i64,
        pub free_clusters: i64,
        pub total_reserved: i64,
        pub bytes_per_sector: u32,
        pub bytes_per_cluster: u32,
        pub bytes_per_file_record_segment: u32,
        pub clusters_per_file_record_segment: u32,
        pub mft_valid_data_length: i64,
        pub mft_start_lcn: i64,
        pub mft2_start_lcn: i64,
        pub mft_zone_start: i64,
        pub mft_zone_end: i64,
    }

    #[repr(C)]
    pub struct StartingVcnInputBuffer {
        pub starting_vcn: i64,
    }

    #[repr(C)]
    pub struct IoStatusBlock {
        pub status_or_pointer: usize,
        pub information: usize,
    }

    #[repr(C)]
    pub struct Luid {
        pub low_part: u32,
        pub high_part: i32,
    }

    #[repr(C)]
    pub struct LuidAndAttributes {
        pub luid: Luid,
        pub attributes: u32,
    }

    #[repr(C)]
    pub struct TokenPrivileges {
        pub privilege_count: u32,
        pub privileges: [LuidAndAttributes; 1],
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetLogicalDriveStringsW(nBufferLength: u32, lpBuffer: *mut u16) -> u32;
        pub fn GetDriveTypeW(lpRootPathName: *const u16) -> u32;
        pub fn GetVolumeInformationW(
            lpRootPathName: *const u16,
            lpVolumeNameBuffer: *mut u16,
            nVolumeNameSize: u32,
            lpVolumeSerialNumber: *mut u32,
            lpMaximumComponentLength: *mut u32,
            lpFileSystemFlags: *mut u32,
            lpFileSystemNameBuffer: *mut u16,
            nFileSystemNameSize: u32,
        ) -> i32;
        pub fn GetDiskFreeSpaceExW(
            lpDirectoryName: *const u16,
            lpFreeBytesAvailableToCaller: *mut u64,
            lpTotalNumberOfBytes: *mut u64,
            lpTotalNumberOfFreeBytes: *mut u64,
        ) -> i32;
        pub fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: u32,
            dwShareMode: u32,
            lpSecurityAttributes: *mut c_void,
            dwCreationDisposition: u32,
            dwFlagsAndAttributes: u32,
            hTemplateFile: HANDLE,
        ) -> HANDLE;
        pub fn CloseHandle(hObject: HANDLE) -> i32;
        pub fn DeviceIoControl(
            hDevice: HANDLE,
            dwIoControlCode: u32,
            lpInBuffer: *mut c_void,
            nInBufferSize: u32,
            lpOutBuffer: *mut c_void,
            nOutBufferSize: u32,
            lpBytesReturned: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> i32;
        pub fn SetFilePointerEx(
            hFile: HANDLE,
            liDistanceToMove: i64,
            lpNewFilePointer: *mut i64,
            dwMoveMethod: u32,
        ) -> i32;
        pub fn ReadFile(
            hFile: HANDLE,
            lpBuffer: *mut c_void,
            nNumberOfBytesToRead: u32,
            lpNumberOfBytesRead: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> i32;
        pub fn VirtualAlloc(
            lpAddress: *mut c_void,
            dwSize: usize,
            flAllocationType: u32,
            flProtect: u32,
        ) -> *mut c_void;
        pub fn VirtualFree(lpAddress: *mut c_void, dwSize: usize, dwFreeType: u32) -> i32;
        pub fn GetCurrentProcess() -> HANDLE;
    }

    #[link(name = "advapi32")]
    extern "system" {
        pub fn OpenProcessToken(
            ProcessHandle: HANDLE,
            DesiredAccess: u32,
            TokenHandle: *mut HANDLE,
        ) -> i32;
        pub fn LookupPrivilegeValueW(
            lpSystemName: *const u16,
            lpName: *const u16,
            lpLuid: *mut Luid,
        ) -> i32;
        pub fn AdjustTokenPrivileges(
            TokenHandle: HANDLE,
            DisableAllPrivileges: i32,
            NewState: *const TokenPrivileges,
            BufferLength: u32,
            PreviousState: *mut TokenPrivileges,
            ReturnLength: *mut u32,
        ) -> i32;
    }

    #[link(name = "ntdll")]
    extern "system" {
        pub fn NtQueryDirectoryFile(
            FileHandle: HANDLE,
            Event: HANDLE,
            ApcRoutine: *mut c_void,
            ApcContext: *mut c_void,
            IoStatusBlock: *mut IoStatusBlock,
            FileInformation: *mut c_void,
            Length: u32,
            FileInformationClass: u32,
            ReturnSingleEntry: u8,
            FileName: *mut c_void,
            RestartScan: u8,
        ) -> i32;
    }

    pub fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn from_wide_slice(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }
}

#[cfg(target_os = "windows")]
fn win_enumerate_drives() -> Vec<DriveInfo> {
    use win_ffi::*;
    let mut buf = vec![0u16; 256];
    let len = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) };
    if len == 0 {
        return Vec::new();
    }
    let mut drives = Vec::new();
    let mut i = 0usize;
    let max = (len as usize).min(buf.len());
    while i < max {
        let end = buf[i..max].iter().position(|&c| c == 0).unwrap_or(0);
        if end == 0 {
            break;
        }
        let root = String::from_utf16_lossy(&buf[i..i + end]);
        i += end + 1;
        let wide = to_wide_null(&root);
        let dtype = unsafe { GetDriveTypeW(wide.as_ptr()) };
        if dtype == DRIVE_FIXED || dtype == DRIVE_REMOVABLE || dtype == DRIVE_REMOTE {
            if let Some(info) = win_query_drive_info(&root) {
                drives.push(info);
            }
        }
    }
    drives
}

#[cfg(target_os = "windows")]
fn win_query_drive_info(root: &str) -> Option<DriveInfo> {
    use win_ffi::*;
    let wide = to_wide_null(root);
    let mut vol_name = [0u16; 128];
    let mut fs_name = [0u16; 64];
    let mut serial = 0u32;
    let mut max_comp = 0u32;
    let mut flags = 0u32;

    let ok = unsafe {
        GetVolumeInformationW(
            wide.as_ptr(),
            vol_name.as_mut_ptr(),
            vol_name.len() as u32,
            &mut serial,
            &mut max_comp,
            &mut flags,
            fs_name.as_mut_ptr(),
            fs_name.len() as u32,
        )
    };
    if ok == 0 {
        return None;
    }

    let mut avail = 0u64;
    let mut total = 0u64;
    let mut free = 0u64;
    unsafe {
        GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free);
    }

    Some(DriveInfo {
        root: root.to_string(),
        label: from_wide_slice(&vol_name),
        fs_type: from_wide_slice(&fs_name),
        total_bytes: total,
        free_bytes: free,
        used_bytes: total.saturating_sub(free),
    })
}

#[cfg(target_os = "windows")]
fn enable_backup_privilege() {
    use win_ffi::*;
    const TOKEN_ADJUST_PRIVILEGES: u32 = 0x0020;
    const TOKEN_QUERY: u32 = 0x0008;
    const SE_PRIVILEGE_ENABLED: u32 = 0x0002;
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return;
        }
        let priv_name = to_wide_null("SeBackupPrivilege");
        let mut luid = Luid {
            low_part: 0,
            high_part: 0,
        };
        if LookupPrivilegeValueW(std::ptr::null(), priv_name.as_ptr(), &mut luid) != 0 {
            let tp = TokenPrivileges {
                privilege_count: 1,
                privileges: [LuidAndAttributes {
                    luid,
                    attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            AdjustTokenPrivileges(
                token,
                0,
                &tp,
                std::mem::size_of::<TokenPrivileges>() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
        CloseHandle(token);
    }
}

#[cfg(target_os = "windows")]
struct ParsedMftFragment {
    record_num: u64,
    base_record: u64, // 0 if base record; >0 if extension record
    parent_num: u64,  // u64::MAX if not present in this fragment
    is_dir: bool,
    attrs: u8,
    has_std_info: bool,
    modified_secs: i64,
    size: u64,
    allocated: u64,
    has_data_vcn0: bool,
    name: String,
    name_rank: u8,
}

#[cfg(target_os = "windows")]
#[derive(Default)]
struct MergedMftRecord {
    record_num: u64,
    parent_num: u64,
    is_dir: bool,
    attrs: u8,
    has_std_info: bool,
    modified_secs: i64,
    size: u64,
    allocated: u64,
    has_data_vcn0: bool,
    name: String,
    name_rank: u8,
}

#[cfg(target_os = "windows")]
#[derive(Clone, Copy)]
struct ExtentRun {
    lcn: i64,
    clusters: u64,
}

#[cfg(target_os = "windows")]
fn scan_ntfs_mft(
    root_path: &Path,
    vol_info: &VolumeMeta,
    theme: &FxTheme,
    cancel: &AtomicBool,
    tx: &Sender<ScanUpdate>,
    ctx: &egui::Context,
    start: Instant,
) -> Result<MftArena, String> {
    use win_ffi::*;

    enable_backup_privilege();

    let drive_letter = root_path
        .to_string_lossy()
        .chars()
        .next()
        .ok_or_else(|| "Invalid drive letter".to_string())?;
    let vol_device = format!("\\\\.\\{}:", drive_letter);
    let vol_wide = to_wide_null(&vol_device);

    let vol_handle = unsafe {
        CreateFileW(
            vol_wide.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_NO_BUFFERING,
            std::ptr::null_mut(),
        )
    };
    if vol_handle == INVALID_HANDLE_VALUE || vol_handle.is_null() {
        return Err("Failed to open raw volume handle".to_string());
    }

    struct HandleGuard(HANDLE);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            unsafe {
                if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
                    CloseHandle(self.0);
                }
            }
        }
    }
    let _vol_guard = HandleGuard(vol_handle);

    let mut ntfs_data = NtfsVolumeDataBuffer::default();
    let mut bytes_returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            vol_handle,
            FSCTL_GET_NTFS_VOLUME_DATA,
            std::ptr::null_mut(),
            0,
            &mut ntfs_data as *mut _ as *mut _,
            std::mem::size_of::<NtfsVolumeDataBuffer>() as u32,
            &mut bytes_returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || ntfs_data.bytes_per_file_record_segment == 0 || ntfs_data.bytes_per_cluster == 0 {
        return Err("FSCTL_GET_NTFS_VOLUME_DATA failed".to_string());
    }

    let record_size = ntfs_data.bytes_per_file_record_segment as usize;
    let sector_size = ntfs_data.bytes_per_sector.max(512) as usize;
    let cluster_size = ntfs_data.bytes_per_cluster as u64;
    let mft_valid_len = ntfs_data.mft_valid_data_length.max(0) as u64;
    let volume_used_bytes = (ntfs_data.total_clusters - ntfs_data.free_clusters).max(0) as u64
        * cluster_size;

    // 1. Try FSCTL_GET_RETRIEVAL_POINTERS on X:\$MFT (looping VCN 0..EOF)
    let mft_path = format!("{}:\\$MFT", drive_letter);
    let mft_wide = to_wide_null(&mft_path);
    let mft_handle = unsafe {
        CreateFileW(
            mft_wide.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };

    let mut extents = if mft_handle != INVALID_HANDLE_VALUE && !mft_handle.is_null() {
        let _mft_guard = HandleGuard(mft_handle);
        query_mft_extents(mft_handle)
    } else {
        Vec::new()
    };

    // 2. If X:\$MFT handle failed or returned no extents, parse MFT Record 0 ($MFT) directly from raw volume!
    if extents.is_empty() {
        extents = read_mft_record0_extents(
            vol_handle,
            ntfs_data.mft_start_lcn,
            cluster_size,
            sector_size,
            record_size,
        );
    }

    if extents.is_empty() {
        let total_clusters = (mft_valid_len + cluster_size - 1) / cluster_size;
        extents.push(ExtentRun {
            lcn: ntfs_data.mft_start_lcn,
            clusters: total_clusters,
        });
    }

    // Allocate 4 MB page-aligned buffer via VirtualAlloc for FILE_FLAG_NO_BUFFERING
    const BUF_SIZE: usize = 4 * 1024 * 1024;
    const MEM_COMMIT: u32 = 0x1000;
    const MEM_RESERVE: u32 = 0x2000;
    const PAGE_READWRITE: u32 = 0x04;
    const MEM_RELEASE: u32 = 0x8000;

    let raw_buf = unsafe {
        VirtualAlloc(
            std::ptr::null_mut(),
            BUF_SIZE,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
    };
    if raw_buf.is_null() {
        return Err("VirtualAlloc failed for 4MB MFT buffer".to_string());
    }
    struct VAllocGuard(*mut std::ffi::c_void);
    impl Drop for VAllocGuard {
        fn drop(&mut self) {
            unsafe {
                VirtualFree(self.0, 0, MEM_RELEASE);
            }
        }
    }
    let _buf_guard = VAllocGuard(raw_buf);

    let est_records = (mft_valid_len / record_size as u64) as usize;
    let mut fragments: Vec<ParsedMftFragment> = Vec::with_capacity(est_records.min(4_000_000));
    let mut record_base_idx: u64 = 0;
    let mut bytes_processed: u64 = 0;
    let mut last_notify = Instant::now();
    let mut scanned_files_est: u64 = 0;
    let mut scanned_dirs_est: u64 = 0;

    for ext in extents {
        if cancel.load(Ordering::Relaxed) {
            return Err("Scan cancelled".to_string());
        }
        if bytes_processed >= mft_valid_len {
            break;
        }
        let extent_bytes = ext.clusters * cluster_size;
        if ext.lcn < 0 {
            let skip_bytes = extent_bytes.min(mft_valid_len - bytes_processed);
            record_base_idx = record_base_idx.saturating_add(skip_bytes / record_size as u64);
            bytes_processed += skip_bytes;
            continue;
        }

        let mut offset_in_extent: u64 = 0;
        let disk_start = ext.lcn as u64 * cluster_size;

        while offset_in_extent < extent_bytes && bytes_processed < mft_valid_len {
            if cancel.load(Ordering::Relaxed) {
                return Err("Scan cancelled".to_string());
            }

            let remaining_ext = extent_bytes - offset_in_extent;
            let remaining_mft = mft_valid_len - bytes_processed;
            let raw_to_read = remaining_ext.min(remaining_mft).min(BUF_SIZE as u64) as usize;
            let aligned_to_read =
                (((raw_to_read + sector_size - 1) / sector_size) * sector_size).min(BUF_SIZE);
            if aligned_to_read < record_size {
                break;
            }

            let seek_pos = (disk_start + offset_in_extent) as i64;
            let mut new_pos = 0i64;
            if unsafe { SetFilePointerEx(vol_handle, seek_pos, &mut new_pos, 0) } == 0 {
                break;
            }

            let mut bytes_read = 0u32;
            if unsafe {
                ReadFile(
                    vol_handle,
                    raw_buf,
                    aligned_to_read as u32,
                    &mut bytes_read,
                    std::ptr::null_mut(),
                )
            } == 0
                || bytes_read == 0
            {
                break;
            }

            let valid_bytes = (bytes_read as usize).min(raw_to_read);
            let num_recs = valid_bytes / record_size;
            let slice =
                unsafe { std::slice::from_raw_parts(raw_buf as *const u8, num_recs * record_size) };

            let batch_base = record_base_idx;
            let batch: Vec<Option<ParsedMftFragment>> = slice
                .par_chunks_exact(record_size)
                .enumerate()
                .map(|(i, rec)| {
                    parse_mft_record(rec, (batch_base + i as u64) & MFT_REF_MASK, sector_size)
                })
                .collect();

            for item in batch.into_iter().flatten() {
                if item.base_record == 0 {
                    if item.is_dir {
                        scanned_dirs_est += 1;
                    } else {
                        scanned_files_est += 1;
                    }
                }
                fragments.push(item);
            }

            record_base_idx = record_base_idx.saturating_add(num_recs as u64);
            offset_in_extent += valid_bytes as u64;
            bytes_processed += valid_bytes as u64;

            if last_notify.elapsed().as_millis() >= 80 {
                let _ = tx.send(ScanUpdate::Progress {
                    files: scanned_files_est,
                    dirs: scanned_dirs_est,
                    bytes: bytes_processed,
                });
                ctx.request_repaint();
                last_notify = Instant::now();
            }
        }
    }

    if fragments.is_empty() {
        return Err("No MFT records parsed".to_string());
    }

    build_arena_from_mft(
        fragments,
        root_path,
        vol_info,
        volume_used_bytes,
        theme,
        start,
    )
}

#[cfg(target_os = "windows")]
fn query_mft_extents(mft_handle: win_ffi::HANDLE) -> Vec<ExtentRun> {
    use win_ffi::*;
    let mut out_buf = vec![0u8; 64 * 1024];
    let mut start_vcn = StartingVcnInputBuffer { starting_vcn: 0 };
    let mut extents = Vec::new();

    loop {
        let mut returned = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                mft_handle,
                FSCTL_GET_RETRIEVAL_POINTERS,
                &mut start_vcn as *mut _ as *mut _,
                std::mem::size_of::<StartingVcnInputBuffer>() as u32,
                out_buf.as_mut_ptr() as *mut _,
                out_buf.len() as u32,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        // ERROR_MORE_DATA = 234, ERROR_HANDLE_EOF = 38
        if ok == 0 && err != 234 {
            break;
        }
        if (returned as usize) < 16 {
            break;
        }
        let extent_count = u32::from_le_bytes(out_buf[0..4].try_into().unwrap()) as usize;
        if extent_count == 0 {
            break;
        }
        let mut prev_vcn = i64::from_le_bytes(out_buf[8..16].try_into().unwrap());
        let mut pos = 16usize;
        for _ in 0..extent_count {
            if pos + 16 > returned as usize {
                break;
            }
            let next_vcn = i64::from_le_bytes(out_buf[pos..pos + 8].try_into().unwrap());
            let lcn = i64::from_le_bytes(out_buf[pos + 8..pos + 16].try_into().unwrap());
            let clusters = (next_vcn - prev_vcn).max(0) as u64;
            if clusters > 0 {
                extents.push(ExtentRun { lcn, clusters });
            }
            prev_vcn = next_vcn;
            pos += 16;
        }
        if ok != 0 {
            break;
        }
        start_vcn.starting_vcn = prev_vcn;
    }

    extents
}

/// Directly reads MFT Record 0 ($MFT) from `mft_start_lcn` on raw volume handle
/// and decodes its $DATA mapping pairs (data runs) as a guaranteed fallback.
#[cfg(target_os = "windows")]
fn read_mft_record0_extents(
    vol_handle: win_ffi::HANDLE,
    mft_start_lcn: i64,
    cluster_size: u64,
    sector_size: usize,
    record_size: usize,
) -> Vec<ExtentRun> {
    use win_ffi::*;
    let read_size = record_size.max(sector_size);
    let mut buf = vec![0u8; read_size + sector_size];
    // Align pointer to sector_size
    let ptr = buf.as_mut_ptr() as usize;
    let aligned_ptr = ((ptr + sector_size - 1) / sector_size) * sector_size;
    let offset = aligned_ptr - ptr;

    let seek_pos = (mft_start_lcn as u64 * cluster_size) as i64;
    let mut new_pos = 0i64;
    if unsafe { SetFilePointerEx(vol_handle, seek_pos, &mut new_pos, 0) } == 0 {
        return Vec::new();
    }
    let mut bytes_read = 0u32;
    if unsafe {
        ReadFile(
            vol_handle,
            aligned_ptr as *mut _,
            read_size as u32,
            &mut bytes_read,
            std::ptr::null_mut(),
        )
    } == 0
        || (bytes_read as usize) < record_size
    {
        return Vec::new();
    }

    let rec = &mut buf[offset..offset + record_size];
    if &rec[0..4] != b"FILE" {
        return Vec::new();
    }
    apply_usa_fixup(rec, sector_size);

    let first_attr = u16::from_le_bytes([rec[20], rec[21]]) as usize;
    let limit = (u32::from_le_bytes([rec[24], rec[25], rec[26], rec[27]]) as usize).min(record_size);
    let mut pos = first_attr;
    while pos + 8 <= limit {
        let attr_type = u32::from_le_bytes([rec[pos], rec[pos + 1], rec[pos + 2], rec[pos + 3]]);
        if attr_type == 0xFFFF_FFFF {
            break;
        }
        let attr_len =
            u32::from_le_bytes([rec[pos + 4], rec[pos + 5], rec[pos + 6], rec[pos + 7]]) as usize;
        if attr_len < 16 || pos + attr_len > limit {
            break;
        }
        let non_resident = rec[pos + 8];
        let name_len = rec[pos + 9];
        if attr_type == 0x80 && name_len == 0 && non_resident != 0 && pos + 34 <= limit {
            let run_offset = u16::from_le_bytes([rec[pos + 32], rec[pos + 33]]) as usize;
            if pos + run_offset < pos + attr_len {
                return decode_ntfs_data_runs(&rec[pos + run_offset..pos + attr_len]);
            }
        }
        pos += attr_len;
    }
    Vec::new()
}

#[cfg(target_os = "windows")]
fn decode_ntfs_data_runs(runs: &[u8]) -> Vec<ExtentRun> {
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut cur_lcn: i64 = 0;

    while i < runs.len() {
        let hdr = runs[i];
        if hdr == 0 {
            break;
        }
        i += 1;
        let len_bytes = (hdr & 0x0F) as usize;
        let off_bytes = ((hdr >> 4) & 0x0F) as usize;
        if len_bytes == 0 || i + len_bytes + off_bytes > runs.len() {
            break;
        }

        let mut clusters: u64 = 0;
        for b in 0..len_bytes {
            clusters |= (runs[i + b] as u64) << (b * 8);
        }
        i += len_bytes;

        if off_bytes == 0 {
            // Sparse run
            out.push(ExtentRun { lcn: -1, clusters });
        } else {
            let mut rel_lcn: i64 = 0;
            for b in 0..off_bytes {
                rel_lcn |= (runs[i + b] as i64) << (b * 8);
            }
            // Sign-extend if negative
            if off_bytes < 8 && (runs[i + off_bytes - 1] & 0x80) != 0 {
                rel_lcn |= !0i64 << (off_bytes * 8);
            }
            i += off_bytes;
            cur_lcn += rel_lcn;
            out.push(ExtentRun {
                lcn: cur_lcn,
                clusters,
            });
        }
    }
    out
}

#[cfg(target_os = "windows")]
fn apply_usa_fixup(rec: &mut [u8], sector_size: usize) {
    let len = rec.len();
    let usa_offset = u16::from_le_bytes([rec[4], rec[5]]) as usize;
    let usa_count = u16::from_le_bytes([rec[6], rec[7]]) as usize;
    if usa_count >= 2 && usa_offset + usa_count * 2 <= len {
        let seq0 = rec[usa_offset];
        let seq1 = rec[usa_offset + 1];
        for i in 1..usa_count {
            let end_of_sector = i * sector_size;
            if end_of_sector <= len && end_of_sector >= 2 {
                if rec[end_of_sector - 2] == seq0 && rec[end_of_sector - 1] == seq1 {
                    rec[end_of_sector - 2] = rec[usa_offset + i * 2];
                    rec[end_of_sector - 1] = rec[usa_offset + i * 2 + 1];
                }
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn parse_mft_record(
    raw: &[u8],
    record_num: u64,
    sector_size: usize,
) -> Option<ParsedMftFragment> {
    if raw.len() < 48 || &raw[0..4] != b"FILE" {
        return None;
    }
    let flags = u16::from_le_bytes([raw[22], raw[23]]);
    if (flags & 0x0001) == 0 {
        return None; // Not in use
    }
    let is_dir = (flags & 0x0002) != 0;

    // Offset 0x20 (32..40): BaseFileRecordSegment (48-bit masked)
    let base_ref = u64::from_le_bytes(raw[32..40].try_into().unwrap()) & MFT_REF_MASK;

    let mut rec = [0u8; 4096];
    let len = raw.len().min(rec.len());
    rec[..len].copy_from_slice(&raw[..len]);
    apply_usa_fixup(&mut rec[..len], sector_size);

    let first_attr = u16::from_le_bytes([rec[20], rec[21]]) as usize;
    let bytes_in_use = u32::from_le_bytes([rec[24], rec[25], rec[26], rec[27]]) as usize;
    let limit = bytes_in_use.min(len);

    let mut pos = first_attr;
    let mut parent_num: u64 = u64::MAX;
    let mut name_rank: u8 = 255;
    let mut best_name = String::new();
    let mut has_std_info = false;
    let mut modified_secs: i64 = 0;
    let mut dos_attrs: u32 = 0;
    let mut data_size: u64 = 0;
    let mut alloc_size: u64 = 0;
    let mut has_data_vcn0 = false;

    while pos + 8 <= limit {
        let attr_type = u32::from_le_bytes([rec[pos], rec[pos + 1], rec[pos + 2], rec[pos + 3]]);
        if attr_type == 0xFFFF_FFFF {
            break;
        }
        let attr_len =
            u32::from_le_bytes([rec[pos + 4], rec[pos + 5], rec[pos + 6], rec[pos + 7]]) as usize;
        if attr_len < 16 || pos + attr_len > limit {
            break;
        }

        let non_resident = rec[pos + 8];
        let name_len = rec[pos + 9];

        match attr_type {
            0x10 if non_resident == 0 && pos + 22 <= limit => {
                // $STANDARD_INFORMATION
                let val_off = u16::from_le_bytes([rec[pos + 20], rec[pos + 21]]) as usize;
                let v = pos + val_off;
                if v + 36 <= pos + attr_len {
                    let mtime = i64::from_le_bytes(rec[v + 16..v + 24].try_into().unwrap());
                    modified_secs = filetime_to_unix(mtime);
                    dos_attrs = u32::from_le_bytes(rec[v + 32..v + 36].try_into().unwrap());
                    has_std_info = true;
                }
            }
            0x30 if non_resident == 0 && pos + 22 <= limit => {
                // $FILE_NAME
                let val_off = u16::from_le_bytes([rec[pos + 20], rec[pos + 21]]) as usize;
                let v = pos + val_off;
                if v + 66 <= pos + attr_len {
                    let p_id = u64::from_le_bytes(rec[v..v + 8].try_into().unwrap()) & MFT_REF_MASK;
                    let fn_len = rec[v + 64] as usize;
                    let ns = rec[v + 65];
                    // Prefer Win32(1) / Win32+DOS(3) / POSIX(0) over DOS(2)
                    let rank = match ns {
                        1 | 3 => 0,
                        0 => 1,
                        _ => 2,
                    };
                    if rank < name_rank && v + 66 + fn_len * 2 <= pos + attr_len {
                        let utf16: Vec<u16> = rec[v + 66..v + 66 + fn_len * 2]
                            .chunks_exact(2)
                            .map(|c| u16::from_le_bytes([c[0], c[1]]))
                            .collect();
                        best_name = String::from_utf16_lossy(&utf16);
                        parent_num = p_id;
                        name_rank = rank;
                    }
                }
            }
            0x80 if name_len == 0 && !has_data_vcn0 => {
                // Unnamed default $DATA stream
                if non_resident == 0 && pos + 24 <= limit {
                    let val_len =
                        u32::from_le_bytes(rec[pos + 16..pos + 20].try_into().unwrap()) as u64;
                    data_size = val_len;
                    alloc_size = (val_len + 7) & !7;
                    has_data_vcn0 = true;
                } else if non_resident != 0 && pos + 64 <= limit {
                    let lowest_vcn =
                        i64::from_le_bytes(rec[pos + 16..pos + 24].try_into().unwrap());
                    if lowest_vcn == 0 {
                        let attr_flags = u16::from_le_bytes([rec[pos + 12], rec[pos + 13]]);
                        let alloc =
                            u64::from_le_bytes(rec[pos + 40..pos + 48].try_into().unwrap());
                        let real =
                            u64::from_le_bytes(rec[pos + 48..pos + 56].try_into().unwrap());
                        let final_alloc =
                            if (attr_flags & 0x8001) != 0 && pos + 72 <= pos + attr_len {
                                u64::from_le_bytes(rec[pos + 64..pos + 72].try_into().unwrap())
                            } else {
                                alloc
                            };
                        data_size = real;
                        alloc_size = final_alloc;
                        has_data_vcn0 = true;
                    }
                }
            }
            _ => {}
        }

        pos += attr_len;
    }

    Some(ParsedMftFragment {
        record_num: record_num & MFT_REF_MASK,
        base_record: base_ref,
        parent_num,
        is_dir,
        attrs: dos_attrs_to_flags(dos_attrs, is_dir),
        has_std_info,
        modified_secs,
        size: data_size,
        allocated: alloc_size,
        has_data_vcn0,
        name: best_name,
        name_rank,
    })
}

#[cfg(target_os = "windows")]
fn build_arena_from_mft(
    fragments: Vec<ParsedMftFragment>,
    root_path: &Path,
    vol_info: &VolumeMeta,
    volume_used_bytes: u64,
    theme: &FxTheme,
    start: Instant,
) -> Result<MftArena, String> {
    // Merge base records and extension records (0x20 / base_file_record_segment)
    let mut merged_map: HashMap<u64, MergedMftRecord> = HashMap::with_capacity(fragments.len());

    for frag in fragments {
        let target_id = if frag.base_record != 0 {
            frag.base_record & MFT_REF_MASK
        } else {
            frag.record_num & MFT_REF_MASK
        };

        let entry = merged_map.entry(target_id).or_insert_with(|| MergedMftRecord {
            record_num: target_id,
            parent_num: u64::MAX,
            name_rank: 255,
            ..Default::default()
        });

        if frag.base_record == 0 {
            entry.is_dir = frag.is_dir;
            if frag.has_std_info {
                entry.attrs = frag.attrs;
                entry.modified_secs = frag.modified_secs;
                entry.has_std_info = true;
            }
        } else if !entry.has_std_info && frag.has_std_info {
            entry.attrs = dos_attrs_to_flags(0, entry.is_dir) | (frag.attrs & !ATTR_DIR);
            entry.modified_secs = frag.modified_secs;
            entry.has_std_info = true;
        }

        if !frag.name.is_empty() && frag.name_rank < entry.name_rank {
            entry.name = frag.name;
            entry.name_rank = frag.name_rank;
            entry.parent_num = frag.parent_num;
        }

        if frag.has_data_vcn0 && !entry.has_data_vcn0 {
            entry.size = frag.size;
            entry.allocated = frag.allocated;
            entry.has_data_vcn0 = true;
        }
    }

    // Filter valid records (skip NTFS internal metadata records 0..=11 except root 5)
    let mut records: Vec<MergedMftRecord> = merged_map
        .into_values()
        .filter(|r| {
            if r.record_num < 12 && r.record_num != 5 {
                return false;
            }
            !r.name.is_empty() || r.record_num == 5
        })
        .collect();

    // Ensure root (record 5) has root_path name and DIR flag
    for r in &mut records {
        if r.record_num == 5 {
            r.is_dir = true;
            r.attrs |= ATTR_DIR;
            r.name = root_path.to_string_lossy().to_string();
        } else if r.is_dir {
            r.size = 0;
            r.allocated = 0;
            r.attrs |= ATTR_DIR;
        }
    }

    let max_mft = records.iter().map(|r| r.record_num).max().unwrap_or(5);
    let use_vec_map = max_mft <= 16_000_000;
    let mut vec_map = if use_vec_map {
        vec![INVALID_NODE; max_mft as usize + 1]
    } else {
        Vec::new()
    };
    let mut hash_map = if !use_vec_map {
        HashMap::with_capacity(records.len())
    } else {
        HashMap::new()
    };

    let total_nodes = records.len();
    let total_name_bytes: usize = records.iter().map(|r| r.name.len()).sum::<usize>() + 64;

    let mut nodes: Vec<MftNode> = Vec::with_capacity(total_nodes);
    let mut name_arena = String::with_capacity(total_name_bytes);
    let mut root_idx: u32 = INVALID_NODE;

    for (idx, rec) in records.iter().enumerate() {
        let node_id = idx as u32;
        if use_vec_map {
            vec_map[rec.record_num as usize] = node_id;
        } else {
            hash_map.insert(rec.record_num, node_id);
        }
        if rec.record_num == 5 {
            root_idx = node_id;
        }

        let name_offset = name_arena.len() as u32;
        name_arena.push_str(&rec.name);
        let name_len = rec.name.len().min(u16::MAX as usize) as u16;
        let ext_len = compute_ext_len(&rec.name, rec.is_dir);

        nodes.push(MftNode {
            parent: INVALID_NODE,
            name_offset,
            name_len,
            ext_len,
            attrs: rec.attrs,
            size: rec.size,
            allocated: rec.allocated,
            file_count: if rec.is_dir { 0 } else { 1 },
            dir_count: 0,
            modified_secs: rec.modified_secs,
            children_start: 0,
            children_len: 0,
        });
    }

    if root_idx == INVALID_NODE {
        return Err("NTFS root record (5) not found".to_string());
    }

    // Link parents using 48-bit masked parent_num
    let mut child_counts = vec![0u32; total_nodes];
    for (idx, rec) in records.iter().enumerate() {
        if idx as u32 == root_idx {
            continue;
        }
        let p_mft = rec.parent_num & MFT_REF_MASK;
        let p_node = if rec.parent_num == u64::MAX {
            root_idx
        } else if use_vec_map {
            if (p_mft as usize) < vec_map.len() && vec_map[p_mft as usize] != INVALID_NODE {
                vec_map[p_mft as usize]
            } else {
                root_idx
            }
        } else {
            hash_map.get(&p_mft).copied().unwrap_or(root_idx)
        };

        if p_node != idx as u32 {
            nodes[idx].parent = p_node;
            child_counts[p_node as usize] += 1;
        }
    }

    // Build CSR children_pool
    let mut total_children = 0u32;
    for i in 0..total_nodes {
        nodes[i].children_start = total_children;
        total_children += child_counts[i];
    }

    let mut children_pool = vec![0u32; total_children as usize];
    let mut write_cursors: Vec<u32> = nodes.iter().map(|n| n.children_start).collect();
    for i in 0..total_nodes {
        let p = nodes[i].parent;
        if p != INVALID_NODE {
            let pos = write_cursors[p as usize] as usize;
            children_pool[pos] = i as u32;
            write_cursors[p as usize] += 1;
            nodes[p as usize].children_len += 1;
        }
    }

    // O(N) BFS topological order from root, then reverse for leaf-to-root aggregation
    let mut order = Vec::with_capacity(total_nodes);
    order.push(root_idx);
    let mut head = 0usize;
    while head < order.len() {
        let cur = order[head];
        head += 1;
        let n = &nodes[cur as usize];
        let start_c = n.children_start as usize;
        let end_c = start_c + n.children_len as usize;
        for &cid in &children_pool[start_c..end_c] {
            order.push(cid);
        }
    }

    for &id in order.iter().rev() {
        let p = nodes[id as usize].parent;
        if p == INVALID_NODE {
            continue;
        }
        let n = nodes[id as usize];
        let parent_node = &mut nodes[p as usize];
        parent_node.size = parent_node.size.saturating_add(n.size);
        parent_node.allocated = parent_node.allocated.saturating_add(n.allocated);
        parent_node.file_count = parent_node.file_count.saturating_add(n.file_count);
        parent_node.dir_count = parent_node
            .dir_count
            .saturating_add(n.dir_count + if n.is_dir() { 1 } else { 0 });
    }

    // Pre-sort every directory's children slice by allocated size descending
    for i in 0..total_nodes {
        let len = nodes[i].children_len as usize;
        if len > 1 {
            let s = nodes[i].children_start as usize;
            children_pool[s..s + len].sort_unstable_by(|&a, &b| {
                nodes[b as usize]
                    .allocated
                    .cmp(&nodes[a as usize].allocated)
                    .then_with(|| nodes[b as usize].size.cmp(&nodes[a as usize].size))
            });
        }
    }

    let extensions = compute_extensions(&nodes, &name_arena, theme);
    let root_node = nodes[root_idx as usize];

    Ok(MftArena {
        nodes,
        name_arena,
        children_pool,
        root: root_idx,
        root_path: root_path.to_path_buf(),
        volume_label: vol_info.label.clone(),
        fs_type: vol_info.fs_type.clone(),
        volume_total_bytes: vol_info.total_bytes,
        volume_free_bytes: vol_info.free_bytes,
        volume_used_bytes,
        total_files: root_node.file_count,
        total_dirs: root_node.dir_count,
        total_size: root_node.size,
        total_allocated: root_node.allocated,
        scan_duration_secs: start.elapsed().as_secs_f64(),
        scan_method: "NTFS $MFT".to_string(),
        extensions,
    })
}

#[cfg(target_os = "windows")]
#[inline]
fn filetime_to_unix(ft: i64) -> i64 {
    const EPOCH_DIFF_100NS: i64 = 116_444_736_000_000_000;
    if ft <= EPOCH_DIFF_100NS {
        0
    } else {
        (ft - EPOCH_DIFF_100NS) / 10_000_000
    }
}

// ============================================================================
// Multi-Threaded NtQueryDirectoryFile Fallback (Non-NTFS / Subfolder Scans)
// ============================================================================
struct TempDirTree {
    name: String,
    attrs: u8,
    size: u64,
    allocated: u64,
    file_count: u64,
    dir_count: u64,
    modified_secs: i64,
    children: Vec<TempDirTree>,
}

struct FallbackCounters<'a> {
    cancel: &'a AtomicBool,
    files: AtomicU64,
    dirs: AtomicU64,
    bytes: AtomicU64,
    tx: &'a Sender<ScanUpdate>,
    ctx: &'a egui::Context,
}

fn scan_nt_directory_fallback(
    root_path: &Path,
    vol_info: &VolumeMeta,
    theme: &FxTheme,
    cancel: &AtomicBool,
    tx: &Sender<ScanUpdate>,
    ctx: &egui::Context,
    start: Instant,
) -> Result<MftArena, String> {
    let root_name = root_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root_path.to_string_lossy().to_string());

    let counters = FallbackCounters {
        cancel,
        files: AtomicU64::new(0),
        dirs: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        tx,
        ctx,
    };

    let mut root_tree = scan_dir_parallel(root_path, root_name, 0, &counters);
    if cancel.load(Ordering::Relaxed) {
        return Err("Scan cancelled".to_string());
    }

    sort_temp_tree(&mut root_tree);

    let total_nodes = (root_tree.file_count + root_tree.dir_count + 1) as usize;
    let mut nodes = Vec::with_capacity(total_nodes);
    let mut name_arena = String::with_capacity(total_nodes * 18);
    let mut children_pool = Vec::with_capacity(total_nodes);

    fn flatten(
        node: TempDirTree,
        parent: u32,
        nodes: &mut Vec<MftNode>,
        name_arena: &mut String,
        children_pool: &mut Vec<u32>,
    ) -> u32 {
        let id = nodes.len() as u32;
        let is_dir = (node.attrs & ATTR_DIR) != 0;
        let name_offset = name_arena.len() as u32;
        name_arena.push_str(&node.name);
        let name_len = node.name.len().min(u16::MAX as usize) as u16;
        let ext_len = compute_ext_len(&node.name, is_dir);

        nodes.push(MftNode {
            parent,
            name_offset,
            name_len,
            ext_len,
            attrs: node.attrs,
            size: node.size,
            allocated: node.allocated,
            file_count: node.file_count,
            dir_count: node.dir_count,
            modified_secs: node.modified_secs,
            children_start: 0,
            children_len: 0,
        });

        let mut child_ids = Vec::with_capacity(node.children.len());
        for c in node.children {
            child_ids.push(flatten(c, id, nodes, name_arena, children_pool));
        }

        let start_c = children_pool.len() as u32;
        let len_c = child_ids.len() as u32;
        children_pool.extend_from_slice(&child_ids);
        nodes[id as usize].children_start = start_c;
        nodes[id as usize].children_len = len_c;
        id
    }

    let root_id = flatten(
        root_tree,
        INVALID_NODE,
        &mut nodes,
        &mut name_arena,
        &mut children_pool,
    );
    let extensions = compute_extensions(&nodes, &name_arena, theme);
    let root_node = nodes[root_id as usize];

    Ok(MftArena {
        nodes,
        name_arena,
        children_pool,
        root: root_id,
        root_path: root_path.to_path_buf(),
        volume_label: vol_info.label.clone(),
        fs_type: vol_info.fs_type.clone(),
        volume_total_bytes: vol_info.total_bytes,
        volume_free_bytes: vol_info.free_bytes,
        volume_used_bytes: vol_info.total_bytes.saturating_sub(vol_info.free_bytes),
        total_files: root_node.file_count,
        total_dirs: root_node.dir_count,
        total_size: root_node.size,
        total_allocated: root_node.allocated,
        scan_duration_secs: start.elapsed().as_secs_f64(),
        scan_method: "NtQueryDirectoryFile".to_string(),
        extensions,
    })
}

fn sort_temp_tree(node: &mut TempDirTree) {
    if node.children.is_empty() {
        return;
    }
    node.children.sort_unstable_by(|a, b| {
        b.allocated
            .cmp(&a.allocated)
            .then_with(|| b.size.cmp(&a.size))
    });
    for c in &mut node.children {
        if (c.attrs & ATTR_DIR) != 0 {
            sort_temp_tree(c);
        }
    }
}

fn scan_dir_parallel(
    path: &Path,
    name: String,
    depth: usize,
    counters: &FallbackCounters<'_>,
) -> TempDirTree {
    if counters.cancel.load(Ordering::Relaxed) {
        return TempDirTree {
            name,
            attrs: ATTR_DIR,
            size: 0,
            allocated: 0,
            file_count: 0,
            dir_count: 0,
            modified_secs: 0,
            children: Vec::new(),
        };
    }

    let mut subdirs: Vec<(PathBuf, String, u8, i64)> = Vec::new();
    let mut files: Vec<TempDirTree> = Vec::new();

    #[cfg(target_os = "windows")]
    let entries = nt_list_dir(path);
    #[cfg(not(target_os = "windows"))]
    let entries = std_list_dir(path);

    for e in entries {
        if e.is_dir {
            subdirs.push((path.join(&e.name), e.name, e.attrs, e.modified_secs));
        } else {
            let f = counters.files.fetch_add(1, Ordering::Relaxed) + 1;
            let b = counters.bytes.fetch_add(e.size, Ordering::Relaxed) + e.size;
            if f % 4096 == 0 {
                let _ = counters.tx.send(ScanUpdate::Progress {
                    files: f,
                    dirs: counters.dirs.load(Ordering::Relaxed),
                    bytes: b,
                });
                counters.ctx.request_repaint();
            }
            files.push(TempDirTree {
                name: e.name,
                attrs: e.attrs,
                size: e.size,
                allocated: e.allocated,
                file_count: 1,
                dir_count: 0,
                modified_secs: e.modified_secs,
                children: Vec::new(),
            });
        }
    }

    let dir_nodes: Vec<TempDirTree> = if depth < 4 && subdirs.len() > 1 {
        subdirs
            .into_par_iter()
            .map(|(sub_path, sub_name, sub_attrs, sub_mtime)| {
                let mut child = scan_dir_parallel(&sub_path, sub_name, depth + 1, counters);
                child.attrs = sub_attrs;
                if child.modified_secs == 0 {
                    child.modified_secs = sub_mtime;
                }
                child
            })
            .collect()
    } else {
        subdirs
            .into_iter()
            .map(|(sub_path, sub_name, sub_attrs, sub_mtime)| {
                let mut child = scan_dir_parallel(&sub_path, sub_name, depth + 1, counters);
                child.attrs = sub_attrs;
                if child.modified_secs == 0 {
                    child.modified_secs = sub_mtime;
                }
                child
            })
            .collect()
    };

    let _ = counters.dirs.fetch_add(dir_nodes.len() as u64, Ordering::Relaxed);

    let mut total_size = 0u64;
    let mut total_alloc = 0u64;
    let mut file_count = 0u64;
    let mut dir_count = 0u64;

    let mut children = Vec::with_capacity(files.len() + dir_nodes.len());
    for f in files {
        total_size = total_size.saturating_add(f.size);
        total_alloc = total_alloc.saturating_add(f.allocated);
        file_count += 1;
        children.push(f);
    }
    for d in dir_nodes {
        total_size = total_size.saturating_add(d.size);
        total_alloc = total_alloc.saturating_add(d.allocated);
        file_count += d.file_count;
        dir_count += d.dir_count + 1;
        children.push(d);
    }

    TempDirTree {
        name,
        attrs: ATTR_DIR,
        size: total_size,
        allocated: total_alloc,
        file_count,
        dir_count,
        modified_secs: 0,
        children,
    }
}

struct DirEntryRaw {
    name: String,
    is_dir: bool,
    attrs: u8,
    size: u64,
    allocated: u64,
    modified_secs: i64,
}

#[cfg(target_os = "windows")]
fn nt_list_dir(path: &Path) -> Vec<DirEntryRaw> {
    use win_ffi::*;
    let path_str = path.to_string_lossy();
    let wide = to_wide_null(&path_str);
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_LIST_DIRECTORY | SYNCHRONIZE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_SYNCHRONOUS_IO_NONALERT,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut restart: u8 = 1;

    loop {
        let mut iosb = IoStatusBlock {
            status_or_pointer: 0,
            information: 0,
        };
        let status = unsafe {
            NtQueryDirectoryFile(
                handle,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut iosb,
                buf.as_mut_ptr() as *mut _,
                buf.len() as u32,
                FILE_BOTH_DIR_INFORMATION,
                0,
                std::ptr::null_mut(),
                restart,
            )
        };
        restart = 0;
        if status < 0 || iosb.information == 0 {
            break;
        }

        let mut offset = 0usize;
        loop {
            if offset + 94 > iosb.information {
                break;
            }
            let next_offset =
                u32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap()) as usize;
            let last_write =
                i64::from_le_bytes(buf[offset + 24..offset + 32].try_into().unwrap());
            let end_of_file =
                u64::from_le_bytes(buf[offset + 40..offset + 48].try_into().unwrap());
            let alloc_size =
                u64::from_le_bytes(buf[offset + 48..offset + 56].try_into().unwrap());
            let file_attrs =
                u32::from_le_bytes(buf[offset + 56..offset + 60].try_into().unwrap());
            let name_len =
                u32::from_le_bytes(buf[offset + 60..offset + 64].try_into().unwrap()) as usize;

            let name_start = offset + 94;
            if name_start + name_len <= iosb.information && name_len > 0 {
                let utf16: Vec<u16> = buf[name_start..name_start + name_len]
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let name = String::from_utf16_lossy(&utf16);
                if name != "." && name != ".." {
                    let is_reparse = (file_attrs & 0x0400) != 0;
                    if !is_reparse {
                        let is_dir = (file_attrs & 0x0010) != 0;
                        out.push(DirEntryRaw {
                            name,
                            is_dir,
                            attrs: dos_attrs_to_flags(file_attrs, is_dir),
                            size: if is_dir { 0 } else { end_of_file },
                            allocated: if is_dir { 0 } else { alloc_size },
                            modified_secs: filetime_to_unix(last_write),
                        });
                    }
                }
            }

            if next_offset == 0 {
                break;
            }
            offset += next_offset;
        }
    }

    unsafe {
        CloseHandle(handle);
    }
    out
}

#[cfg(not(target_os = "windows"))]
fn std_list_dir(path: &Path) -> Vec<DirEntryRaw> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(path) {
        for entry in rd.flatten() {
            if let Ok(ft) = entry.file_type() {
                if ft.is_symlink() {
                    continue;
                }
                let is_dir = ft.is_dir();
                let meta = entry.metadata().ok();
                let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                out.push(DirEntryRaw {
                    name: entry.file_name().to_string_lossy().to_string(),
                    is_dir,
                    attrs: if is_dir { ATTR_DIR } else { 0 },
                    size: if is_dir { 0 } else { size },
                    allocated: if is_dir { 0 } else { (size + 4095) & !4095 },
                    modified_secs: 0,
                });
            }
        }
    }
    out
}

fn compute_extensions(nodes: &[MftNode], name_arena: &str, theme: &FxTheme) -> Vec<ExtensionStat> {
    let mut map: HashMap<String, (u64, u64, u64)> = HashMap::new();
    for n in nodes {
        if n.is_dir() {
            continue;
        }
        let ext = if n.ext_len == 0 {
            String::new()
        } else {
            let end = n.name_offset as usize + n.name_len as usize;
            let start = end.saturating_sub(n.ext_len as usize);
            name_arena[start..end].to_ascii_lowercase()
        };
        let entry = map.entry(ext).or_insert((0, 0, 0));
        entry.0 = entry.0.saturating_add(n.size);
        entry.1 = entry.1.saturating_add(n.allocated);
        entry.2 += 1;
    }

    let mut list: Vec<ExtensionStat> = map
        .into_iter()
        .map(|(ext, (bytes, alloc, count))| {
            let display_ext = if ext.is_empty() {
                "(no ext)".to_string()
            } else {
                format!(".{}", ext)
            };
            ExtensionStat {
                color: theme.extension_color(&ext),
                ext: display_ext,
                total_bytes: bytes,
                allocated_bytes: alloc,
                file_count: count,
            }
        })
        .collect();
    list.sort_unstable_by(|a, b| b.allocated_bytes.cmp(&a.allocated_bytes));
    list
}

/// Computes extension statistics scoped to a specific subtree `scope_root`.
pub fn compute_scoped_extensions(
    arena: &MftArena,
    scope_root: u32,
    theme: &FxTheme,
) -> Vec<ExtensionStat> {
    if scope_root == arena.root {
        return arena.extensions.clone();
    }
    let mut map: HashMap<String, (u64, u64, u64)> = HashMap::new();
    let mut stack = vec![scope_root];
    while let Some(id) = stack.pop() {
        let n = &arena.nodes[id as usize];
        if n.is_dir() {
            for &cid in arena.children(id) {
                stack.push(cid);
            }
        } else {
            let ext = arena.node_ext(id).to_ascii_lowercase();
            let entry = map.entry(ext).or_insert((0, 0, 0));
            entry.0 = entry.0.saturating_add(n.size);
            entry.1 = entry.1.saturating_add(n.allocated);
            entry.2 += 1;
        }
    }
    let mut list: Vec<ExtensionStat> = map
        .into_iter()
        .map(|(ext, (bytes, alloc, count))| {
            let display_ext = if ext.is_empty() {
                "(no ext)".to_string()
            } else {
                format!(".{}", ext)
            };
            ExtensionStat {
                color: theme.extension_color(&ext),
                ext: display_ext,
                total_bytes: bytes,
                allocated_bytes: alloc,
                file_count: count,
            }
        })
        .collect();
    list.sort_unstable_by(|a, b| b.allocated_bytes.cmp(&a.allocated_bytes));
    list
}
