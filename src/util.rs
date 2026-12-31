//! Time formatting, atomic file helpers and hidden process helpers.

use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn local_now_sys() -> SYSTEMTIME {
    unsafe {
        let mut st: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut st);
        st
    }
}

/// `YYYY-MM-DD HH:MM:SS.mmm` (local time)
pub fn now_str() -> String {
    let s = local_now_sys();
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        s.wYear, s.wMonth, s.wDay, s.wHour, s.wMinute, s.wSecond, s.wMilliseconds
    )
}

/// `YYYYMMDD-HHMMSS` (local time)
pub fn now_compact() -> String {
    let s = local_now_sys();
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        s.wYear, s.wMonth, s.wDay, s.wHour, s.wMinute, s.wSecond
    )
}

/// `YYYYMMDD-HHMMSS-mmm` (local time, used for unique run tokens)
pub fn now_token() -> String {
    let s = local_now_sys();
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}",
        s.wYear, s.wMonth, s.wDay, s.wHour, s.wMinute, s.wSecond, s.wMilliseconds
    )
}

/// `HH:MM:SS.mmm` (local time)
pub fn now_time() -> String {
    let s = local_now_sys();
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        s.wHour, s.wMinute, s.wSecond, s.wMilliseconds
    )
}

pub fn hidden_command<S: AsRef<OsStr>>(program: S) -> Command {
    let mut c = Command::new(program);
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

pub fn write_text_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension().and_then(|e| e.to_str()).unwrap_or("dat")
    ));
    fs::write(&tmp, text.as_bytes()).map_err(|e| format!("写入 {} 失败：{}", tmp.display(), e))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("替换 {} 失败：{}", path.display(), e)
    })
}

pub fn append_text(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(text.as_bytes());
    }
}

pub fn tail_text(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        text.to_string()
    } else {
        chars[chars.len() - max_chars..].iter().collect()
    }
}

pub fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

pub fn decode_utf16le(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i + 1 < bytes.len() {
        units.push(u16::from_le_bytes([bytes[i], bytes[i + 1]]));
        i += 2;
    }
    String::from_utf16_lossy(&units)
}

pub fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}
