//! Portable install paths: program/data files live next to the executable.
//!
//! `JpKeyMap.exe` resolves every resource (Kanata, Interception, config, logs,
//! backups) relative to its own directory, so the whole folder can be moved to
//! another drive or unpacked from the release zip without editing paths.

use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

use crate::util;

/// Program/data directory: the folder containing the running executable.
pub fn app_dir() -> &'static str {
    static DIR: OnceLock<String> = OnceLock::new();
    DIR.get_or_init(|| {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .filter(|d| !d.as_os_str().is_empty())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData\JpKeyMap"))
            .to_string_lossy()
            .trim_end_matches('\\')
            .to_string()
    })
    .as_str()
}

fn app_path(rel: &str) -> String {
    if rel.is_empty() {
        app_dir().to_string()
    } else {
        format!("{}\\{}", app_dir(), rel)
    }
}

macro_rules! path_fn {
    ($name:ident, $rel:expr) => {
        pub fn $name() -> &'static str {
            static CELL: OnceLock<String> = OnceLock::new();
            CELL.get_or_init(|| app_path($rel)).as_str()
        }
    };
}

path_fn!(base_dir, "");
path_fn!(logs_dir, "logs");
path_fn!(backup_dir, "backup");
path_fn!(config_dir, "config");
path_fn!(interception_dir, "Interception");
path_fn!(interception_dll, "Interception\\library\\x64\\interception.dll");
path_fn!(
    interception_installer,
    "Interception\\command line installer\\install-interception.exe"
);
path_fn!(kanata_exe, "bin\\kanata_wintercept.exe");
path_fn!(kanata_cfg, "config\\kanata.kbd");
path_fn!(kanata_cfg_tmp, "config\\kanata.kbd.new");
path_fn!(app_config, "config\\config.json");
/// 应用级设置（例如自定义的开机自动映射任务名）。
path_fn!(app_settings, "config\\settings.json");
/// Pre-rename config file name, read as a fallback when `config.json` is absent.
path_fn!(legacy_app_config, "config\\g83-config.json");
path_fn!(installed_exe, "JpKeyMap.exe");

/// 历史版本使用过的计划任务名，注册/清理时一并处理。
pub const LEGACY_TASKS: [&str; 3] = ["G83JisRemap-Kanata", "G83键盘映射", "G83Remap-Kanata"];

path_fn!(out_log, "logs\\kanata-run.out.log");
path_fn!(err_log, "logs\\kanata-run.err.log");
path_fn!(pid_file, "logs\\kanata.pid");
path_fn!(supervisor_log, "logs\\kanata-supervisor.log");
/// 后台守护（`--op run-kanata`）写入自身 PID，便于快速停止而不必调用 WMI。
path_fn!(supervisor_pid, "logs\\supervisor.pid");
path_fn!(ops_log, "logs\\ops.log");
path_fn!(last_op, "logs\\last-op.json");
path_fn!(install_log, "logs\\install.log");
path_fn!(rollback_log, "logs\\rollback.log");
path_fn!(detect_status, "logs\\detect-status.json");
path_fn!(detect_report_json, "logs\\detect-report.json");
path_fn!(detect_report_txt, "logs\\detect-report.txt");
path_fn!(detect_events, "logs\\detect-events.jsonl");
path_fn!(detect_error_log, "logs\\detect-error.log");
path_fn!(detect_error_json, "logs\\detect-error.json");

pub fn local_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| {
        let profile = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\Users\\Public".into());
        format!("{}\\AppData\\Local", profile)
    });
    PathBuf::from(base).join("JpKeyMap")
}

pub fn pending_path() -> PathBuf {
    local_dir().join("pending-mapping.json")
}

/// 提权设置开机映射任务时传递自定义任务名的临时文件。
pub fn pending_task_path() -> PathBuf {
    local_dir().join("pending-task.json")
}

pub fn ensure_local_dir() {
    let _ = fs::create_dir_all(local_dir());
}

pub fn ui_log(msg: &str) {
    ensure_local_dir();
    let line = format!("[{}] {}\n", util::now_str(), msg);
    util::append_text(&local_dir().join("ui.log"), &line);
}
