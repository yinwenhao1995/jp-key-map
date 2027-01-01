//! Tauri commands exposed to the UI.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::Manager;

use crate::detect_child;
use crate::hook;
use crate::mapping;
use crate::model::*;
use crate::paths;
use crate::settings;
use crate::state::{self, HookEvent, VerifySummary};
use crate::system;
use crate::util;

async fn elevated(op: &'static str) -> Result<OpResult, String> {
    tauri::async_runtime::spawn_blocking(move || system::run_elevated(op))
        .await
        .map_err(|e| format!("后台任务异常：{}", e))?
}

#[tauri::command]
pub async fn get_status() -> Result<Status, String> {
    tauri::async_runtime::spawn_blocking(system::status)
        .await
        .map_err(|e| format!("后台任务异常：{}", e))
}

#[tauri::command]
pub async fn install_driver() -> Result<OpResult, String> {
    elevated("install-driver").await
}

#[tauri::command]
pub async fn launch_detection() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let exe = std::env::current_exe().map_err(|e| format!("无法定位程序路径：{}", e))?;
        let exe_s = exe.to_string_lossy().to_string().replace('\'', "''");
        let token = util::now_token();
        let script = format!(
            "Get-CimInstance Win32_Process -Filter \"Name='JpKeyMap.exe' OR Name='G83JisRemap.exe'\" | Where-Object {{ $_.CommandLine -match '--detect' }} | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }}; Start-Sleep -Milliseconds 300; try {{ Start-Process -FilePath '{}' -ArgumentList '--detect','{}' -Verb RunAs -ErrorAction Stop; exit 0 }} catch {{ exit 999 }}",
            exe_s, token
        );
        let out = util::hidden_command("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &script,
            ])
            .output()
            .map_err(|e| format!("启动检测窗口失败：{}", e))?;
        if out.status.code() == Some(0) {
            Ok(token)
        } else {
            Err("管理员授权被取消或提权失败（请在弹出的 UAC 窗口点击“是”）。".into())
        }
    })
    .await
    .map_err(|e| format!("后台任务异常：{}", e))?
}

#[tauri::command]
pub fn poll_detection(token: String) -> DetectPollResult {
    detect_child::read_poll(&token)
}

#[tauri::command]
pub fn get_report() -> Result<Option<DetectReport>, String> {
    mapping::read_report()
}

#[tauri::command]
pub fn get_target_options() -> Vec<TargetOption> {
    mapping::target_options()
}

#[tauri::command]
pub async fn apply_mapping(
    enable_mapping_task: bool,
    mapping: Option<MappingConfig>,
) -> Result<OpResult, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<OpResult, String> {
        let report = mapping::read_report()?
            .ok_or_else(|| "未找到检测报告，请先完成内置键盘特殊按键检测。".to_string())?;
        let mut cfg = mapping::merge_user_mapping(&report, mapping.as_ref())?;
        cfg.updated_at = util::now_str();
        paths::ensure_local_dir();
        let pending = PendingApply {
            config: cfg,
            enable_mapping_task,
        };
        let text = serde_json::to_string_pretty(&pending).map_err(|e| e.to_string())?;
        util::write_text_atomic(&paths::pending_path(), &text)?;
        paths::ui_log("apply_mapping: invoking elevated apply");
        system::run_elevated("apply")
    })
    .await
    .map_err(|e| format!("后台任务异常：{}", e))?
}

/// 设置（或更新）开机自动映射任务，任务名由界面输入并持久化到 `settings.json`。
#[tauri::command]
pub async fn set_mapping_task(task_name: String) -> Result<OpResult, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<OpResult, String> {
        let clean = settings::validate_task_name(&task_name)?;
        paths::ensure_local_dir();
        let text = serde_json::to_string_pretty(&PendingTask { task_name: clean })
            .map_err(|e| e.to_string())?;
        util::write_text_atomic(&paths::pending_task_path(), &text)?;
        paths::ui_log("set_mapping_task: invoking elevated set-task");
        system::run_elevated("set-task")
    })
    .await
    .map_err(|e| format!("后台任务异常：{}", e))?
}

/// 移除开机自动映射任务；若配置与驱动就绪，则以手动模式重新启动映射。
#[tauri::command]
pub async fn remove_mapping_task() -> Result<OpResult, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<OpResult, String> {
        let rm = system::run_elevated("remove-task")?;
        let mut message = rm.message.clone();
        let mut ok = rm.ok;
        let cfg_ready =
            Path::new(paths::kanata_cfg()).exists() && Path::new(paths::app_config()).exists();
        let (installed, running) = system::driver_state();
        if cfg_ready && installed && running {
            match system::run_elevated("start-kanata") {
                Ok(st) => {
                    message.push_str("；");
                    message.push_str(&st.message);
                    ok = ok && st.ok;
                }
                Err(e) => {
                    ok = false;
                    message.push_str(&format!("；移除开机映射任务后，以手动模式启动映射失败：{}", e));
                }
            }
        }
        Ok(OpResult {
            op: "remove-task".into(),
            ok,
            message,
            needs_reboot: false,
            timestamp: util::now_str(),
        })
    })
    .await
    .map_err(|e| format!("后台任务异常：{}", e))?
}

#[tauri::command]
pub async fn start_mapping() -> Result<OpResult, String> {
    elevated("start-kanata").await
}

#[tauri::command]
pub async fn stop_mapping() -> Result<OpResult, String> {
    elevated("stop-kanata").await
}

#[tauri::command]
pub async fn rollback_all() -> Result<OpResult, String> {
    elevated("rollback").await
}

#[tauri::command]
pub fn verify_begin() -> String {
    state::begin_window()
}

#[tauri::command]
pub fn verify_end() -> VerifySummary {
    let mut targets: Vec<(String, u16)> = Vec::new();
    if let Some(cfg) = mapping::read_mapping_config() {
        let mut add = |name: &str, vk: u16| {
            if !targets.iter().any(|(_, v)| *v == vk) {
                targets.push((name.to_string(), vk));
            }
        };
        for s in &cfg.slots {
            for k in &s.target_keys {
                add(&k.display, k.vk);
            }
        }
    }
    if targets.is_empty() {
        for t in &mapping::TARGETS {
            targets.push((t.1.to_string(), t.2));
        }
    }
    state::end_window(&targets)
}

#[tauri::command]
pub fn hook_snapshot() -> Vec<HookEvent> {
    state::snapshot()
}

#[tauri::command]
pub fn detect_view() -> DetectView {
    detect_child::view()
}

#[tauri::command]
pub fn detect_start() -> Result<(), String> {
    detect_child::start()
}

#[tauri::command]
pub async fn get_close_check() -> Result<CloseCheck, String> {
    tauri::async_runtime::spawn_blocking(system::close_check)
        .await
        .map_err(|e| format!("后台任务异常：{}", e))
}

#[tauri::command]
pub fn exit_app(app: tauri::AppHandle) {
    crate::hook::stop();
    app.exit(0);
}

#[tauri::command]
pub fn get_logs() -> Vec<LogFileInfo> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(paths::logs_dir()) {
        for e in rd.filter_map(|e| e.ok()) {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let meta = match e.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let modified_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let name = e.file_name().to_string_lossy().to_string();
            out.push(LogFileInfo {
                name,
                size: meta.len(),
                modified_ms,
            });
        }
    }
    out.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));
    out
}

#[tauri::command]
pub fn read_log(name: String) -> Result<String, String> {
    if name.is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
        || name.contains(':')
    {
        return Err("无效的日志文件名".into());
    }
    let p = Path::new(paths::logs_dir()).join(&name);
    let meta = fs::metadata(&p).map_err(|e| format!("读取日志失败：{}", e))?;
    if meta.len() > 8 * 1024 * 1024 {
        return Err("日志文件超过 8MB，请直接在资源管理器中查看。".into());
    }
    let bytes = fs::read(&p).map_err(|e| format!("读取日志失败：{}", e))?;
    let text = String::from_utf8_lossy(&bytes).to_string();
    Ok(util::tail_text(&text, 120_000))
}

#[tauri::command]
pub fn open_folder(which: String) -> Result<(), String> {
    let target = match which.as_str() {
        "base" => paths::base_dir().to_string(),
        "logs" => paths::logs_dir().to_string(),
        "backup" => paths::backup_dir().to_string(),
        "config" => paths::config_dir().to_string(),
        _ => paths::base_dir().to_string(),
    };
    if !Path::new(&target).exists() {
        return Err(format!("目录不存在：{}", target));
    }
    std::process::Command::new("explorer.exe")
        .arg(&target)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("打开资源管理器失败：{}", e))
}

/// Called from the `--detect` child's setup: init the detection engine and
/// (optionally) focus the window.
pub fn detect_mode_init(app: &tauri::AppHandle, token: String) -> Result<(), String> {
    detect_child::init(token)?;
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_always_on_top(true);
        let _ = win.set_focus();
    }
    Ok(())
}

#[allow(dead_code)]
fn _keep_imports() {
    let _ = Duration::from_secs(1);
    let _ = SystemTime::now();
    let _ = hook::is_hook_ready();
}
