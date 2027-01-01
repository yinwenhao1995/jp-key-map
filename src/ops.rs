//! Elevated operations (`--op <name>`). Every op returns an OpResult that is
//! written to `logs\last-op.json` for the non-elevated UI process.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use crate::mapping;
use crate::model::{OpResult, PendingApply, PendingTask};
use crate::paths;
use crate::settings;
use crate::system;
use crate::util;

const KB_CLASS_KEY: &str =
    r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e96b-e325-11ce-bfc1-08002be10318}";
const MOUSE_CLASS_KEY: &str =
    r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e96f-e325-11ce-bfc1-08002be10318}";

fn result(op: &str, ok: bool, message: impl Into<String>, needs_reboot: bool) -> OpResult {
    OpResult {
        op: op.to_string(),
        ok,
        message: message.into(),
        needs_reboot,
        timestamp: util::now_str(),
    }
}

fn tail_log(path: &str, n: usize) -> String {
    match fs::read_to_string(path) {
        Ok(t) => util::tail_text(&t, n).trim().to_string(),
        Err(_) => String::new(),
    }
}

fn log_line(path: &str, msg: &str) {
    util::append_text(Path::new(path), &format!("[{}] {}\n", util::now_str(), msg));
}

fn reg_export(key: &str, file: &Path) -> bool {
    if let Some(parent) = file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let f = file.to_string_lossy().to_string();
    system::run_capture("reg.exe", &["export", key, &f, "/y"]).0 == 0
}

fn reg_import(file: &Path) -> (i32, String) {
    let f = file.to_string_lossy().to_string();
    let (code, out, err) = system::run_capture("reg.exe", &["import", &f]);
    (code, format!("{} {}", out.trim(), err.trim()).trim().to_string())
}

fn set_default_upper_filters() {
    let script = "$ErrorActionPreference='SilentlyContinue'; \
Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e96b-e325-11ce-bfc1-08002be10318}' -Name UpperFilters -Value @('kbdclass') -Type MultiString; \
Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e96f-e325-11ce-bfc1-08002be10318}' -Name UpperFilters -Value @('mouclass') -Type MultiString";
    let _ = util::hidden_command("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script,
        ])
        .output();
}

fn find_pre_backup(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let mut names: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let lower = name.to_ascii_lowercase();
            lower.starts_with(&prefix.to_ascii_lowercase())
                && lower.ends_with(".reg")
                && !lower.contains("after")
                && !lower.contains("before")
                && !lower.contains("rollback")
        })
        .collect();
    names.sort();
    names.into_iter().next()
}

fn kill_supervisor() {
    // 快路径：新版本守护启动时会把自身 PID 写入 logs\supervisor.pid，直接用 taskkill
    // 结束，避免每次停止映射都启动 PowerShell/WMI（耗时且拖慢任务切换）。
    let pid_path = paths::supervisor_pid();
    if let Ok(text) = fs::read_to_string(pid_path) {
        if let Ok(pid) = text.trim().parse::<u32>() {
            if system::find_processes("JpKeyMap.exe").contains(&pid) {
                let _ = system::run_capture("taskkill.exe", &["/F", "/PID", &pid.to_string()]);
                sleep(Duration::from_millis(300));
            }
            let _ = fs::remove_file(pid_path);
            return;
        }
    }
    // 兜底：旧版守护没有 PID 文件，按命令行定位 `--op run-kanata` 进程。
    let script = "Get-CimInstance Win32_Process -Filter \"Name='JpKeyMap.exe' OR Name='G83JisRemap.exe'\" | Where-Object { $_.CommandLine -match '--op\\s+run-kanata' -and $_.ProcessId -ne $PID } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }";
    let _ = util::hidden_command("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script,
        ])
        .output();
}

/// Stop scheduled-task supervisor (if any) and all kanata processes.
fn stop_mapping_internal(task_name: &str) -> Result<(), String> {
    if system::task_exists(task_name) {
        system::stop_task(task_name);
        sleep(Duration::from_millis(300));
    }
    kill_supervisor();
    let res = system::kill_kanata();
    let _ = fs::remove_file(paths::supervisor_pid());
    res
}

/// Start Kanata via the scheduled task if it exists, else directly.
fn start_mapping_internal(task_name: &str) -> Result<u32, String> {
    let (installed, running) = system::driver_state();
    if !installed {
        return Err("Interception 驱动尚未安装，无法启动映射。请先安装驱动并重启。".into());
    }
    if !running {
        return Err("Interception 驱动已安装但尚未生效（需要重启电脑）。请重启后再启动映射。".into());
    }
    if !Path::new(paths::kanata_exe()).exists() || !Path::new(paths::kanata_cfg()).exists() {
        return Err("未找到 Kanata 程序或配置，请先保存并应用映射配置。".into());
    }
    if system::task_exists(task_name) {
        let (code, out, err) = system::run_capture("schtasks.exe", &["/Run", "/TN", task_name]);
        if code != 0 {
            return Err(format!(
                "启动计划任务失败（退出码 {}）：{} {}",
                code,
                out.trim(),
                err.trim()
            ));
        }
        // 任务计划程序在冷启动/系统繁忙时拉起 SYSTEM 守护可能明显变慢，
        // 这里给足 90 秒等待时间，避免刚注册成功就误报“启动失败”。
        for _ in 0..180 {
            sleep(Duration::from_millis(500));
            if let Some(pid) = system::kanata_pid() {
                sleep(Duration::from_millis(1200));
                if system::kanata_pid() == Some(pid) {
                    return Ok(pid);
                }
            }
        }
        return Err(format!(
            "已请求计划任务启动映射，但 90 秒内未检测到稳定的 Kanata 进程。请稍后点击【重新设置 / 启动映射】重试，或查看 supervisor 日志：{}；Kanata 错误日志：{}",
            tail_log(paths::supervisor_log(), 500),
            tail_log(paths::err_log(), 500)
        ));
    }
    let pid = system::spawn_kanata_detached()?;
    sleep(Duration::from_millis(1500));
    match system::kanata_pid() {
        Some(p) if p == pid => Ok(pid),
        _ => Err(format!(
            "Kanata 启动后立即退出。错误日志：{}",
            tail_log(paths::err_log(), 800)
        )),
    }
}

fn op_install_driver() -> Result<OpResult, String> {
    let (installed, running) = system::driver_state();
    if installed && running {
        return Ok(result("install-driver", true, "Interception 驱动已安装并正在运行。", false));
    }
    if installed && !running {
        return Ok(result(
            "install-driver",
            true,
            "Interception 驱动已安装，但尚未生效。请立即重启电脑，重启后再继续。",
            true,
        ));
    }
    if !Path::new(paths::interception_installer()).exists() {
        return Err(format!(
            "未找到 Interception 安装器：{}",
            paths::interception_installer()
        ));
    }
    log_line(paths::install_log(), "install-interception.exe /install");
    let (code, out, err) = system::run_capture(paths::interception_installer(), &["/install"]);
    log_line(
        paths::install_log(),
        &format!("exit={} stdout={} stderr={}", code, out.trim(), err.trim()),
    );
    if code != 0 {
        return Ok(result(
            "install-driver",
            false,
            format!("Interception 安装器返回错误码 {}：{} {}", code, out.trim(), err.trim()),
            false,
        ));
    }
    // Export the post-install snapshot.
    let backup = Path::new(paths::backup_dir());
    let _ = fs::create_dir_all(backup);
    reg_export(KB_CLASS_KEY, &backup.join("KeyboardClass-after-install.reg"));
    reg_export(MOUSE_CLASS_KEY, &backup.join("MouseClass-after-install.reg"));
    reg_export(
        r"HKLM\SYSTEM\CurrentControlSet\Services\keyboard",
        &backup.join("Service-keyboard-after-install.reg"),
    );
    reg_export(
        r"HKLM\SYSTEM\CurrentControlSet\Services\mouse",
        &backup.join("Service-mouse-after-install.reg"),
    );
    let (installed2, running2) = system::driver_state();
    if !installed2 {
        return Ok(result(
            "install-driver",
            false,
            "安装器已返回成功，但未检测到键盘/鼠标类 UpperFilters 中的 Interception 过滤驱动，请检查 install.log。",
            false,
        ));
    }
    let msg = if running2 {
        "Interception 驱动已安装并正在运行。".to_string()
    } else {
        "Interception 驱动安装成功。必须重启电脑后驱动才会生效；重启后再继续检测与映射。".to_string()
    };
    Ok(result("install-driver", true, msg, !running2))
}

fn op_apply() -> Result<OpResult, String> {
    let pending_path = paths::pending_path();
    let text = fs::read_to_string(&pending_path)
        .map_err(|_| "未找到待应用的映射配置，请从界面重新点击【保存配置并启用映射】。".to_string())?;
    let pending: PendingApply =
        serde_json::from_str(&text).map_err(|e| format!("解析待应用配置失败：{}", e))?;
    let cfg = pending.config;
    let ktext = mapping::generate_kanata_config(&cfg)?;
    let _ = fs::create_dir_all(paths::config_dir());
    util::write_text_atomic(Path::new(paths::kanata_cfg()), &ktext)?;
    let cfg_text = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    util::write_text_atomic(Path::new(paths::app_config()), &cfg_text)?;
    log_line(
        paths::install_log(),
        &format!("applied mapping config to {} (updated_at={})", paths::kanata_cfg(), cfg.updated_at),
    );

    // 停止现有映射，并读取当前配置的开机映射任务名。
    let task_name = settings::task_name();
    let _ = stop_mapping_internal(&task_name);

    let mut autostart_note = String::new();
    if pending.enable_mapping_task {
        match system::register_autostart(&task_name) {
            Ok(notes) => {
                autostart_note = format!("；已设置开机自动映射任务（{}）", notes.join("，"))
            }
            Err(e) => {
                let _ = fs::remove_file(&pending_path);
                return Ok(result(
                    "apply",
                    false,
                    format!("配置已保存，但设置开机自动映射任务失败：{}", e),
                    false,
                ));
            }
        }
    }

    let (installed, running) = system::driver_state();
    if !installed || !running {
        let why = if !installed {
            "Interception 驱动尚未安装"
        } else {
            "Interception 驱动尚未生效（需要重启）"
        };
        let _ = fs::remove_file(&pending_path);
        return Ok(result(
            "apply",
            true,
            format!("配置已保存到 {}，但{}，映射未启动。请先安装驱动并重启，之后可点击【启动映射】。", paths::kanata_cfg(), why),
            installed && !running,
        ));
    }

    match start_mapping_internal(&task_name) {
        Ok(pid) => {
            let _ = fs::remove_file(&pending_path);
            let msg = format!(
                "配置已保存到 {} 并已启动映射（Kanata PID {}，仅内置键盘 ACPI\\MSFT0001 生效）{}。",
                paths::kanata_cfg(), pid, autostart_note
            );
            Ok(result("apply", true, msg, false))
        }
        Err(e) => {
            let _ = fs::remove_file(&pending_path);
            Ok(result(
                "apply",
                false,
                format!("配置已保存，但启动映射失败：{}", e),
                false,
            ))
        }
    }
}

fn op_start_kanata() -> Result<OpResult, String> {
    if system::kanata_pid().is_some() {
        return Ok(result(
            "start-kanata",
            true,
            format!(
                "映射已在运行中（Kanata PID {}）。",
                system::kanata_pid().unwrap_or(0)
            ),
            false,
        ));
    }
    if !Path::new(paths::kanata_cfg()).exists() || !Path::new(paths::app_config()).exists() {
        return Ok(result(
            "start-kanata",
            false,
            "尚未保存映射配置。请先到【检测映射】页完成检测并点击【保存配置并启用映射】。",
            false,
        ));
    }
    let task_name = settings::task_name();
    match start_mapping_internal(&task_name) {
        Ok(pid) => Ok(result(
            "start-kanata",
            true,
            format!("映射已启动（Kanata PID {}），仅内置键盘生效。", pid),
            false,
        )),
        Err(e) => Ok(result("start-kanata", false, format!("启动映射失败：{}", e), false)),
    }
}

fn op_stop_kanata() -> Result<OpResult, String> {
    let task_name = settings::task_name();
    stop_mapping_internal(&task_name)?;
    Ok(result(
        "stop-kanata",
        true,
        format!("已停止映射（包括后台守护进程）。开机自动映射任务「{}」仍保留；如需彻底移除，请点击【移除开机映射任务】。", task_name),
        false,
    ))
}

/// 读取界面提交的自定义任务名。
fn read_pending_task() -> Result<String, String> {
    let text = fs::read_to_string(paths::pending_task_path())
        .map_err(|_| "未找到待设置的任务名称，请从界面重新提交。".to_string())?;
    let pending: PendingTask =
        serde_json::from_str(&text).map_err(|e| format!("解析待设置任务名失败：{}", e))?;
    settings::validate_task_name(&pending.task_name)
}

/// 设置（或更新）开机自动映射任务：保存自定义任务名、按新名称注册并启动映射。
fn op_set_task() -> Result<OpResult, String> {
    let pending_path = paths::pending_task_path();
    let new_name = read_pending_task()?;
    let old_name = settings::task_name();
    let renamed = old_name != new_name;
    log_line(
        paths::install_log(),
        &format!(
            "set-task begin: old={} new={} renamed={}",
            old_name, new_name, renamed
        ),
    );

    // 若同名任务已存在且不属于本程序，拒绝覆盖，并且不做任何改动。
    let probe_new = system::probe_task(&new_name);
    if probe_new.found && !probe_new.own_action {
        let _ = fs::remove_file(&pending_path);
        return Err(format!(
            "计划任务「{}」已存在且不是本程序创建的任务，请更换任务名称。",
            new_name
        ));
    }
    let new_existed_before = probe_new.found;

    let cfg_ready =
        Path::new(paths::kanata_cfg()).exists() && Path::new(paths::app_config()).exists();
    let (installed, running) = system::driver_state();
    let can_start = cfg_ready && installed && running;

    if !renamed {
        // 同名且任务已启用、动作正确、正在运行，映射进程也在：无需打断。
        if probe_new.found
            && probe_new.enabled
            && probe_new.action_ok
            && probe_new.running
            && system::kanata_pid().is_some()
        {
            let _ = fs::remove_file(&pending_path);
            return Ok(result(
                "set-task",
                true,
                format!(
                    "开机自动映射任务「{}」已设置成功，映射与后台守护运行中（Kanata PID {}），无需重启。",
                    new_name,
                    system::kanata_pid().unwrap_or(0)
                ),
                false,
            ));
        }
        // 同名但不健康或未运行：先停止现有映射，再按同名重新注册并启动。
        let _ = stop_mapping_internal(&new_name);
        let mut notes = match system::register_autostart(&new_name) {
            Ok(n) => n,
            Err(e) => {
                let mut recovery = String::new();
                if can_start && system::task_exists(&new_name) {
                    match start_mapping_internal(&new_name) {
                        Ok(pid) => {
                            recovery = format!("已重新启动原任务映射（Kanata PID {}）", pid)
                        }
                        Err(e2) => recovery = format!("恢复原映射失败：{}", e2),
                    }
                }
                let _ = fs::remove_file(&pending_path);
                let suffix = if recovery.is_empty() {
                    String::new()
                } else {
                    format!("（{}）", recovery)
                };
                return Err(format!("设置开机自动映射任务失败：{}{}", e, suffix));
            }
        };
        if let Err(e) = settings::save_task_name(&new_name) {
            let _ = fs::remove_file(&pending_path);
            return Err(format!("保存任务名称失败：{}", e));
        }
        if can_start {
            match start_mapping_internal(&new_name) {
                Ok(pid) => notes.push(format!(
                    "已通过计划任务启动后台守护与映射（Kanata PID {}）",
                    pid
                )),
                Err(e) => notes.push(format!(
                    "但通过计划任务启动映射失败：{}；任务已注册，可稍后点击【重新设置 / 启动映射】重试",
                    e
                )),
            }
        } else if !cfg_ready {
            notes.push("尚未保存映射配置，开机任务将在配置保存后生效".into());
        } else {
            notes.push("驱动尚未生效，重启后开机任务才会生效".into());
        }
        let _ = fs::remove_file(&pending_path);
        log_line(paths::install_log(), &format!("set mapping task: {}", new_name));
        return Ok(result("set-task", true, notes.join("；"), false));
    }

    // 改名：先在旧映射仍运行时注册新任务；注册失败不会中断当前映射。
    let mut notes = match system::register_autostart(&new_name) {
        Ok(n) => n,
        Err(e) => {
            let _ = fs::remove_file(&pending_path);
            log_line(
                paths::install_log(),
                &format!("set-task register failed: {}", e),
            );
            return Err(format!(
                "设置开机自动映射任务失败：{}（当前映射与旧任务未受影响）",
                e
            ));
        }
    };
    // 保存任务名；失败则回滚刚创建的新任务，旧映射保持运行。
    if let Err(e) = settings::save_task_name(&new_name) {
        if !new_existed_before {
            system::delete_task(&new_name);
        }
        let _ = fs::remove_file(&pending_path);
        return Err(format!(
            "保存任务名称失败：{}（当前映射与旧任务未受影响）",
            e
        ));
    }

    // 旧映射一直保持到新任务注册并保存完成，之后才停止并清理旧任务。
    let stop_res = stop_mapping_internal(&old_name);
    system::delete_task(&old_name);
    let old_left = system::task_exists(&old_name);
    if let Err(e) = stop_res {
        notes.push(format!("停止旧映射时出现问题：{}", e));
    }
    if old_left {
        notes.push(format!(
            "警告：旧任务「{}」未能删除，请在任务计划程序中手动删除",
            old_name
        ));
    }

    if can_start {
        match start_mapping_internal(&new_name) {
            Ok(pid) => notes.push(format!(
                "已通过计划任务启动后台守护与映射（Kanata PID {}）",
                pid
            )),
            Err(e) => notes.push(format!(
                "但通过计划任务启动映射失败：{}；任务已注册，可稍后点击【重新设置 / 启动映射】重试",
                e
            )),
        }
    } else if !cfg_ready {
        notes.push("尚未保存映射配置，开机任务将在配置保存后生效".into());
    } else {
        notes.push("驱动尚未生效，重启后开机任务才会生效".into());
    }
    let _ = fs::remove_file(&pending_path);
    log_line(paths::install_log(), &format!("set mapping task: {}", new_name));
    Ok(result("set-task", true, notes.join("；"), false))
}

/// 移除当前名称与旧版的开机自动映射任务，并停止映射。
fn op_remove_task() -> Result<OpResult, String> {
    let task_name = settings::task_name();
    let mut notes = Vec::new();
    let had_task = system::task_exists(&task_name);
    let had_kanata = system::kanata_pid().is_some();
    if had_task || had_kanata {
        let stop_res = stop_mapping_internal(&task_name);
        if had_kanata {
            notes.push("已停止映射进程与后台守护".to_string());
        }
        if let Err(e) = stop_res {
            notes.push(format!("停止映射时出现问题：{}", e));
        }
    }
    notes.extend(system::unregister_autostart(&task_name));
    if notes.is_empty() {
        notes.push("当前没有开机自动映射任务，无需操作".to_string());
    }
    let _ = fs::remove_file(paths::pending_task_path());
    log_line(paths::install_log(), &format!("removed mapping task: {}", task_name));
    Ok(result("remove-task", true, notes.join("；"), false))
}

fn op_rollback() -> Result<OpResult, String> {
    let mut steps: Vec<String> = Vec::new();
    let task_name = settings::task_name();
    log_line(paths::rollback_log(), "===== rollback start =====");

    // 0) Save current state before changing anything.
    let ts = util::now_compact();
    let backup_dir = Path::new(paths::backup_dir());
    let snap_dir = backup_dir.join(format!("rollback-{}", ts));
    let _ = fs::create_dir_all(&snap_dir);
    if Path::new(paths::kanata_cfg()).exists() {
        let _ = fs::copy(paths::kanata_cfg(), snap_dir.join("kanata.kbd"));
    }
    if Path::new(paths::app_config()).exists() {
        let _ = fs::copy(paths::app_config(), snap_dir.join("config.json"));
    }
    if Path::new(paths::app_settings()).exists() {
        let _ = fs::copy(paths::app_settings(), snap_dir.join("settings.json"));
    }
    reg_export(KB_CLASS_KEY, &backup_dir.join("KeyboardClass-before-rollback.reg"));
    reg_export(MOUSE_CLASS_KEY, &backup_dir.join("MouseClass-before-rollback.reg"));
    reg_export(
        r"HKLM\SYSTEM\CurrentControlSet\Services\keyboard",
        &backup_dir.join("Service-keyboard-before-rollback.reg"),
    );
    reg_export(
        r"HKLM\SYSTEM\CurrentControlSet\Services\mouse",
        &backup_dir.join("Service-mouse-before-rollback.reg"),
    );
    steps.push(format!("已导出回滚前快照到 {}", snap_dir.display()));

    // 1) Stop supervisor + Kanata, delete the configured task and legacy tasks.
    let stop_res = stop_mapping_internal(&task_name);
    let tasks_notes = system::unregister_autostart(&task_name);
    match stop_res {
        Ok(()) => steps.push("已停止 Kanata 前端与后台守护".to_string()),
        Err(e) => steps.push(format!("停止 Kanata 进程时出现问题：{}", e)),
    }
    steps.extend(tasks_notes);
    let _ = fs::remove_file(paths::pending_path());
    let _ = fs::remove_file(paths::pending_task_path());

    // 2) Uninstall Interception driver if it is/was installed.
    let (installed, _running) = system::driver_state();
    let installer_present = Path::new(paths::interception_installer()).exists();
    let mut driver_was_installed = installed;
    if !driver_was_installed {
        // Also treat leftover services/drivers as installed state for reboot requirement.
        driver_was_installed = system::reg_key_exists(r"HKLM\SYSTEM\CurrentControlSet\Services\keyboard")
            || system::reg_key_exists(r"HKLM\SYSTEM\CurrentControlSet\Services\mouse");
    }
    let mut uninstall_ok = true;
    if installed && installer_present {
        log_line(paths::rollback_log(), "install-interception.exe /uninstall");
        let (code, out, err) = system::run_capture(paths::interception_installer(), &["/uninstall"]);
        let line = format!("uninstall exit={} stdout={} stderr={}", code, out.trim(), err.trim());
        log_line(paths::rollback_log(), &line);
        if code == 0 {
            steps.push("已执行 Interception 驱动卸载程序".to_string());
        } else {
            uninstall_ok = false;
            steps.push(format!("Interception 卸载程序返回错误码 {}（将继续清理注册表过滤项）", code));
        }
    } else if installed {
        uninstall_ok = false;
        steps.push("未找到 Interception 卸载程序，将只恢复注册表过滤项".to_string());
    } else {
        steps.push("未检测到 Interception 驱动处于安装状态，跳过卸载程序".to_string());
    }

    // 3) Restore pre-install registry snapshots (or clean UpperFilters as fallback).
    let mut restored = true;
    for (prefix, label) in [("KeyboardClass-", "keyboard class"), ("MouseClass-", "mouse class")] {
        if let Some(backup_file) = find_pre_backup(backup_dir, prefix) {
            let (code, detail) = reg_import(&backup_file);
            let line = format!("import {} ({}): exit={} {}", backup_file.display(), label, code, detail);
            log_line(paths::rollback_log(), &line);
            if code == 0 {
                steps.push(format!("已从 {} 恢复键盘布局/类注册表（{}）", backup_file.file_name().unwrap_or_default().to_string_lossy(), label));
            } else {
                restored = false;
                steps.push(format!("恢复 {} 失败（退出码 {}），改用默认过滤项", label, code));
            }
        } else {
            restored = false;
            steps.push(format!("未找到安装前 {} 备份，改用默认过滤项", label));
        }
    }
    if !restored
        || system::upper_filters_has(KB_CLASS_KEY, "keyboard")
        || system::upper_filters_has(MOUSE_CLASS_KEY, "mouse")
    {
        set_default_upper_filters();
        steps.push("已将键盘/鼠标类 UpperFilters 重置为 Windows 默认值（kbdclass / mouclass）".to_string());
    }
    let kb_clean = !system::upper_filters_has(KB_CLASS_KEY, "keyboard");
    let ms_clean = !system::upper_filters_has(MOUSE_CLASS_KEY, "mouse");
    if !(kb_clean && ms_clean) {
        log_line(paths::rollback_log(), "WARNING: UpperFilters still contains interception filter after cleanup");
        steps.push("警告：清理后 UpperFilters 中仍检测到 Interception 过滤项，请查看 rollback.log".to_string());
    } else {
        steps.push("已确认键盘/鼠标类 UpperFilters 不再包含 Interception 过滤项".to_string());
    }

    // 4) Remove leftover Interception service keys if the uninstaller left them behind.
    for svc in ["keyboard", "mouse"] {
        let key = format!(r"HKLM\SYSTEM\CurrentControlSet\Services\{}", svc);
        if system::reg_key_exists(&key) {
            let (code, out, err) = system::run_capture("sc.exe", &["delete", svc]);
            log_line(
                paths::rollback_log(),
                &format!("sc delete {} exit={} {} {}", svc, code, out.trim(), err.trim()),
            );
            if code == 0 {
                steps.push(format!("已删除残留的 {} 驱动服务（重启后彻底移除）", svc));
            } else {
                steps.push(format!("残留的 {} 驱动服务删除命令返回 {}（将在重启时清理）", svc, code));
            }
        }
    }

    // 5) Final status checks.
    let (installed_after, _running_after) = system::driver_state();
    let kanata_after = system::kanata_pid().is_some();
    let leftover_tasks: Vec<String> = std::iter::once(task_name.clone())
        .chain(paths::LEGACY_TASKS.iter().map(|s| s.to_string()))
        .filter(|n| system::task_exists(n))
        .collect();
    let task_after = !leftover_tasks.is_empty();
    if kanata_after {
        steps.push("警告：回滚后仍检测到 Kanata 进程，请手动结束 kanata_wintercept.exe".to_string());
    }
    if task_after {
        steps.push(format!(
            "警告：回滚后仍检测到开机计划任务，请手动删除 {}",
            leftover_tasks.join("、")
        ));
    }
    if installed_after {
        steps.push("提示：注册表/文件中仍可见驱动残留（可能已标记重启删除），请重启完成清理".to_string());
    }
    let needs_reboot = driver_was_installed || installed_after || !uninstall_ok;
    let msg = format!(
        "回滚完成。{}。{}",
        steps.join("；"),
        if needs_reboot {
            "请立即重启电脑：重启后内置键盘将恢复为原始功能，Interception 驱动不再加载。"
        } else {
            "未检测到已安装的驱动，当前无需重启。"
        }
    );
    log_line(paths::rollback_log(), &format!("rollback end needs_reboot={} ok={}", needs_reboot, uninstall_ok && kb_clean && ms_clean));
    let ok = uninstall_ok && kb_clean && ms_clean && !kanata_after && !task_after;
    Ok(result("rollback", ok, msg, needs_reboot))
}

fn dispatch(op: &str) -> Result<OpResult, String> {
    match op {
        "install-driver" => op_install_driver(),
        "apply" => op_apply(),
        "start-kanata" => op_start_kanata(),
        "stop-kanata" => op_stop_kanata(),
        "set-task" => op_set_task(),
        "remove-task" => op_remove_task(),
        "rollback" => op_rollback(),
        "noop" => Ok(result("noop", true, "OK", false)),
        _ => Err(format!("未知操作：{}", op)),
    }
}

/// Run an op (already elevated) and persist its OpResult.
pub fn run(op: &str) -> OpResult {
    if !system::is_admin() {
        let r = result(op, false, "该操作需要管理员权限（UAC 未授权）。", false);
        system::log_op(op, false, &r.message);
        return r;
    }
    let r = match dispatch(op) {
        Ok(r) => r,
        Err(e) => result(op, false, e, false),
    };
    system::log_op(&r.op, r.ok, &r.message);
    system::write_last_op(&r);
    r
}

/// Supervisor loop executed as SYSTEM by the scheduled task (`--op run-kanata`).
pub fn run_kanata_supervisor() -> ! {
    let _ = fs::write(paths::supervisor_pid(), std::process::id().to_string());
    log_line(paths::supervisor_log(), "supervisor started");
    loop {
        if system::kanata_pid().is_some() {
            sleep(Duration::from_millis(1500));
            continue;
        }
        let (installed, running) = system::driver_state();
        if !installed || !running {
            sleep(Duration::from_millis(3000));
            continue;
        }
        if !Path::new(paths::kanata_cfg()).exists() || !Path::new(paths::kanata_exe()).exists() {
            log_line(paths::supervisor_log(), "kanata exe or config missing; waiting");
            sleep(Duration::from_millis(5000));
            continue;
        }
        match system::spawn_kanata_detached() {
            Ok(pid) => {
                log_line(paths::supervisor_log(), &format!("spawned kanata pid={}", pid));
                loop {
                    sleep(Duration::from_millis(2000));
                    if system::kanata_pid().is_none() {
                        log_line(
                            paths::supervisor_log(),
                            &format!("kanata pid={} exited; errlog tail: {}", pid, tail_log(paths::err_log(), 400)),
                        );
                        sleep(Duration::from_millis(1500));
                        break;
                    }
                }
            }
            Err(e) => {
                log_line(paths::supervisor_log(), &format!("spawn failed: {}", e));
                sleep(Duration::from_millis(3000));
            }
        }
    }
}
