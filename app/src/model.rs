use chrono::{DateTime, Local, TimeZone};
use eframe::egui::Color32;
use std::path::PathBuf;

pub const INVALID_NODE: u32 = u32::MAX;

pub const ATTR_DIR: u8 = 1 << 0;
pub const ATTR_READONLY: u8 = 1 << 1;
pub const ATTR_HIDDEN: u8 = 1 << 2;
pub const ATTR_SYSTEM: u8 = 1 << 3;
pub const ATTR_ARCHIVE: u8 = 1 << 4;
pub const ATTR_COMPRESSED: u8 = 1 << 5;
pub const ATTR_ENCRYPTED: u8 = 1 << 6;

/// Cache-friendly, zero-heap-allocation node stored in `MftArena::nodes`.
#[derive(Clone, Copy, Debug)]
pub struct MftNode {
    pub parent: u32,
    pub name_offset: u32,
    pub name_len: u16,
    pub ext_len: u8,
    pub attrs: u8,
    pub size: u64,
    pub allocated: u64,
    pub file_count: u64,
    pub dir_count: u64,
    pub modified_secs: i64,
    pub children_start: u32,
    pub children_len: u32,
}

impl MftNode {
    #[inline]
    pub fn is_dir(&self) -> bool {
        (self.attrs & ATTR_DIR) != 0
    }
}

#[derive(Clone, Debug)]
pub struct ExtensionStat {
    pub ext: String,
    pub color: Color32,
    pub total_bytes: u64,
    pub allocated_bytes: u64,
    pub file_count: u64,
}

#[derive(Clone, Debug)]
pub struct DriveInfo {
    pub root: String,
    pub label: String,
    pub fs_type: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
}

impl DriveInfo {
    pub fn display_name(&self) -> String {
        let letter = self.root.trim_end_matches('\\');
        if self.label.is_empty() {
            format!("{} ({})", letter, format_bytes(self.total_bytes))
        } else {
            format!("{} {} ({})", letter, self.label, format_bytes(self.total_bytes))
        }
    }
}

/// Immutable in-memory arena holding 1.45M+ file records with zero per-file String allocations.
#[derive(Debug)]
pub struct MftArena {
    pub nodes: Vec<MftNode>,
    pub name_arena: String,
    pub children_pool: Vec<u32>,
    pub root: u32,
    pub root_path: PathBuf,
    pub volume_label: String,
    pub fs_type: String,
    pub volume_total_bytes: u64,
    pub volume_free_bytes: u64,
    pub volume_used_bytes: u64,
    pub total_files: u64,
    pub total_dirs: u64,
    pub total_size: u64,
    pub total_allocated: u64,
    pub scan_duration_secs: f64,
    pub scan_method: String,
    pub extensions: Vec<ExtensionStat>,
}

impl MftArena {
    #[inline]
    pub fn node_name(&self, id: u32) -> &str {
        let n = &self.nodes[id as usize];
        let start = n.name_offset as usize;
        let end = start + n.name_len as usize;
        &self.name_arena[start..end]
    }

    /// Returns lowercase/raw extension without the leading dot, or `""` if none.
    #[inline]
    pub fn node_ext(&self, id: u32) -> &str {
        let n = &self.nodes[id as usize];
        if n.ext_len == 0 || n.is_dir() {
            return "";
        }
        let end = n.name_offset as usize + n.name_len as usize;
        let start = end.saturating_sub(n.ext_len as usize);
        &self.name_arena[start..end]
    }

    /// $O(1)$ slice lookup of pre-sorted child node indices.
    #[inline]
    pub fn children(&self, id: u32) -> &[u32] {
        let n = &self.nodes[id as usize];
        if n.children_len == 0 {
            return &[];
        }
        let start = n.children_start as usize;
        let end = start + n.children_len as usize;
        &self.children_pool[start..end]
    }

    pub fn node_path(&self, id: u32) -> PathBuf {
        let mut parts = Vec::new();
        let mut cur = id;
        while cur != INVALID_NODE && (cur as usize) < self.nodes.len() {
            if cur == self.root {
                break;
            }
            parts.push(self.node_name(cur));
            cur = self.nodes[cur as usize].parent;
        }
        let mut path = self.root_path.clone();
        for part in parts.iter().rev() {
            path.push(part);
        }
        path
    }

    pub fn ancestors(&self, id: u32) -> Vec<u32> {
        let mut chain = Vec::new();
        let mut cur = id;
        while cur != INVALID_NODE && (cur as usize) < self.nodes.len() {
            chain.push(cur);
            if cur == self.root {
                break;
            }
            cur = self.nodes[cur as usize].parent;
        }
        chain.reverse();
        chain
    }
}

/// Computes extension length (bytes after the last `.`, if valid and <= 24 bytes).
#[inline]
pub fn compute_ext_len(name: &str, is_dir: bool) -> u8 {
    if is_dir {
        return 0;
    }
    if let Some(dot) = name.rfind('.') {
        if dot > 0 && dot + 1 < name.len() {
            let ext_bytes = name.len() - (dot + 1);
            if ext_bytes <= 24 {
                return ext_bytes as u8;
            }
        }
    }
    0
}

#[inline]
pub fn dos_attrs_to_flags(dos_attrs: u32, is_dir: bool) -> u8 {
    let mut f = if is_dir { ATTR_DIR } else { 0 };
    if (dos_attrs & 0x0001) != 0 {
        f |= ATTR_READONLY;
    }
    if (dos_attrs & 0x0002) != 0 {
        f |= ATTR_HIDDEN;
    }
    if (dos_attrs & 0x0004) != 0 {
        f |= ATTR_SYSTEM;
    }
    if (dos_attrs & 0x0020) != 0 {
        f |= ATTR_ARCHIVE;
    }
    if (dos_attrs & 0x0800) != 0 {
        f |= ATTR_COMPRESSED;
    }
    if (dos_attrs & 0x4000) != 0 {
        f |= ATTR_ENCRYPTED;
    }
    f
}

pub fn format_attributes(attrs: u8) -> String {
    let mut s = String::with_capacity(6);
    if (attrs & ATTR_READONLY) != 0 {
        s.push('R');
    }
    if (attrs & ATTR_HIDDEN) != 0 {
        s.push('H');
    }
    if (attrs & ATTR_SYSTEM) != 0 {
        s.push('S');
    }
    if (attrs & ATTR_ARCHIVE) != 0 {
        s.push('A');
    }
    if (attrs & ATTR_COMPRESSED) != 0 {
        s.push('C');
    }
    if (attrs & ATTR_ENCRYPTED) != 0 {
        s.push('E');
    }
    if s.is_empty() {
        s.push('—');
    }
    s
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;

    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

pub fn format_count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn format_timestamp(secs: i64) -> String {
    if secs <= 0 {
        return String::from("—");
    }
    if let Some(dt) = DateTime::from_timestamp(secs, 0) {
        let local_dt = Local.from_utc_datetime(&dt.naive_utc());
        local_dt.format("%Y-%m-%d %H:%M").to_string()
    } else {
        String::from("—")
    }
}

/// Case-insensitive comma-separated wildcard (`*` and `?`) or substring search.
/// Example: `"*.rs, *.exe"` matches any `.rs` or `.exe` file.
pub fn matches_query(query: &str, text: &str) -> bool {
    let q = query.trim();
    if q.is_empty() {
        return true;
    }
    let t_low = text.to_lowercase();
    let mut any_token = false;
    for raw_part in q.split(',') {
        let part = raw_part.trim();
        if part.is_empty() {
            continue;
        }
        any_token = true;
        let p_low = part.to_lowercase();
        if p_low.contains('*') || p_low.contains('?') {
            if wildcard_match(&p_low, &t_low) {
                return true;
            }
        } else if t_low.contains(&p_low) {
            return true;
        }
    }
    !any_token
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_bytes_and_counts() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_count(1234567), "1,234,567");
    }

    #[test]
    fn matches_comma_wildcards_and_substrings() {
        assert!(matches_query("", "anything.txt"));
        assert!(matches_query("main", "src/Main.rs"));
        assert!(matches_query("*.rs, *.exe", "treemap.rs"));
        assert!(matches_query("*.rs, *.exe", "fxtree.exe"));
        assert!(!matches_query("*.rs, *.exe", "treemap.txt"));
        assert!(matches_query("file_?.bin", "file_1.bin"));
    }
}
