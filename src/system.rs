//! Windows system helpers: elevation, registry probes, process/task control.

use std::fs::{self, OpenOptions};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::model::{CloseCheck, MappingConfig, OpResult, Status, TaskStatus};
use crate::paths;
use crate::settings;
use crate::util;

const KB_CLASS_KEY: &str =
    r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e96b-e325-11ce-bfc1-08002be10318}";
const MOUSE_CLASS_KEY: &str =
    r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e96f-e325-11ce-bfc1-08002be10318}";

/// 生成注册开机自动映射计划任务的 PowerShell 脚本，任务名由用户设置决定。
pub fn task_kanata_setup_script(task_name: &str) -> String {
    format!(
        r#"
$ErrorActionPreference = 'Stop'
$action = New-ScheduledTaskAction -Execute '{exe}' -Argument '--op run-kanata' -WorkingDirectory '{base}'
$trigger = New-ScheduledTaskTrigger -AtStartup
$principal = New-ScheduledTaskPrincipal -UserId 'NT AUTHORITY\SYSTEM' -LogonType ServiceAccount -RunLevel Highest
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -StartWhenAvailable
Register-ScheduledTask -TaskName '{task}' -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
"#,
        exe = ps_quote(paths::installed_exe()),
        base = ps_quote(paths::base_dir()),
        task = ps_quote(task_name)
    )
}

pub fn is_admin() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

pub fn run_capture(program: &str, args: &[&str]) -> (i32, String, String) {
    match util::hidden_command(program).args(args).output() {
        Ok(out) => (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        ),
        Err(e) => (-2, String::new(), e.to_string()),
    }
}

pub fn run_capture_owned(program: &str, args: &[String]) -> (i32, String, String) {
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    run_capture(program, &refs)
}

/// `reg query <key> /v <value>` -> value data (trimmed) or None.
pub fn reg_query(key: &str, value: &str) -> Option<String> {
    let (code, out, _) = run_capture("reg.exe", &["query", key, "/v", value]);
    if code != 0 {
        return None;
    }
    for line in out.lines() {
        let t = line.trim();
        if t.len() < value.len() {
            continue;
        }
        if !t[..value.len()].eq_ignore_ascii_case(value) {
            continue;
        }
        let rest = &t[value.len()..];
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let rest = rest.trim_start();
        // Strip the registry type token, e.g. REG_MULTI_SZ / REG_SZ.
        let mut parts = rest.splitn(2, char::is_whitespace);
        let first = parts.next().unwrap_or("");
        if first.to_ascii_uppercase().starts_with("REG_") {
            return Some(parts.next().unwrap_or("").trim().to_string());
        }
        return Some(rest.trim().to_string());
    }
    None
}

pub fn reg_key_exists(key: &str) -> bool {
    run_capture("reg.exe", &["query", key]).0 == 0
}

pub fn upper_filters_has(class_key: &str, needle: &str) -> bool {
    match reg_query(class_key, "UpperFilters") {
        Some(v) => v.to_ascii_lowercase().contains(&needle.to_ascii_lowercase()),
        None => false,
    }
}

fn drivers_present() -> bool {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let kb = format!(r"{}\System32\drivers\keyboard.sys", root);
    let ms = format!(r"{}\System32\drivers\mouse.sys", root);
    Path::new(&kb).exists() && Path::new(&ms).exists()
}

/// (installed, running)
pub fn driver_state() -> (bool, bool) {
    let installed = upper_filters_has(KB_CLASS_KEY, "keyboard")
        && upper_filters_has(MOUSE_CLASS_KEY, "mouse")
        && drivers_present();
    if !installed {
        return (false, false);
    }
    let (_, kb_out, _) = run_capture("sc.exe", &["query", "keyboard"]);
    let (_, ms_out, _) = run_capture("sc.exe", &["query", "mouse"]);
    let running = kb_out.to_ascii_uppercase().contains("RUNNING")
        && ms_out.to_ascii_uppercase().contains("RUNNING");
    (installed, running)
}

pub fn find_processes(exe_name: &str) -> Vec<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut pids = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return pids;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let name = util::wide_to_string(&entry.szExeFile);
                if name.eq_ignore_ascii_case(exe_name) {
                    pids.push(entry.th32ProcessID);
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    pids
}

pub fn kanata_pid() -> Option<u32> {
    find_processes("kanata_wintercept.exe").into_iter().next()
}

pub fn task_exists(name: &str) -> bool {
    let (code, _, _) = run_capture("schtasks.exe", &["/Query", "/TN", name]);
    code == 0
}

pub fn stop_task(name: &str) {
    let _ = run_capture("schtasks.exe", &["/End", "/TN", name]);
}

pub fn delete_task(name: &str) {
    stop_task(name);
    let _ = run_capture("schtasks.exe", &["/Delete", "/TN", name, "/F"]);
}

pub fn delete_legacy_tasks() -> Vec<String> {
    let mut removed = Vec::new();
    for name in paths::LEGACY_TASKS {
        if task_exists(name) {
            delete_task(name);
            removed.push(name.to_string());
        }
    }
    removed
}

pub fn kill_kanata() -> Result<(), String> {
    for _ in 0..3 {
        let _ = run_capture("taskkill.exe", &["/F", "/IM", "kanata_wintercept.exe"]);
        std::thread::sleep(Duration::from_millis(400));
        if find_processes("kanata_wintercept.exe").is_empty() {
            let _ = fs::remove_file(paths::pid_file());
            return Ok(());
        }
    }
    Err("无法结束 kanata_wintercept.exe 进程（可能权限不足）".into())
}

/// Spawn Kanata detached with hidden console and log redirection.
pub fn spawn_kanata_detached() -> Result<u32, String> {
    if !Path::new(paths::kanata_exe()).exists() {
        return Err(format!("未找到 Kanata 程序：{}", paths::kanata_exe()));
    }
    if !Path::new(paths::kanata_cfg()).exists() {
        return Err(format!("未找到 Kanata 配置：{}", paths::kanata_cfg()));
    }
    let out = OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths::out_log())
        .map_err(|e| format!("打开 Kanata 输出日志失败：{}", e))?;
    let err = OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths::err_log())
        .map_err(|e| format!("打开 Kanata 错误日志失败：{}", e))?;
    let child = util::hidden_command(paths::kanata_exe())
        .arg("-c")
        .arg(paths::kanata_cfg())
        .arg("--no-wait")
        .current_dir(Path::new(paths::kanata_exe()).parent().unwrap_or(Path::new(paths::base_dir())))
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .spawn()
        .map_err(|e| format!("启动 Kanata 失败：{}", e))?;
    let pid = child.id();
    let _ = fs::write(paths::pid_file(), pid.to_string());
    // Dropping Child does not kill the process on Windows.
    drop(child);
    Ok(pid)
}

/// 计划任务探测结果。
#[derive(Clone, Debug, Default)]
pub struct TaskProbe {
    pub found: bool,
    pub enabled: bool,
    pub running: bool,
    pub state: String,
    pub execute: String,
    pub arguments: String,
    /// 动作是否指向当前安装的 JpKeyMap.exe --op run-kanata
    pub action_ok: bool,
    /// 是否为本程序（含旧版程序名）创建的开机映射任务
    pub own_action: bool,
    pub error: Option<String>,
}

fn normalize_exe_path(s: &str) -> String {
    s.trim()
        .trim_matches('"')
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_string()
}

fn args_run_kanata(arguments: &str) -> bool {
    let lower = arguments.to_ascii_lowercase();
    lower.contains("--op") && lower.contains("run-kanata")
}

fn action_is_own(execute: &str, arguments: &str) -> bool {
    let exe_name = Path::new(execute.trim().trim_matches('"'))
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let exe_ok = exe_name.eq_ignore_ascii_case("JpKeyMap.exe")
        || exe_name.eq_ignore_ascii_case("G83JisRemap.exe");
    exe_ok && args_run_kanata(arguments)
}

fn action_matches_install(execute: &str, arguments: &str) -> bool {
    let expected = paths::installed_exe();
    normalize_exe_path(execute).eq_ignore_ascii_case(&normalize_exe_path(expected))
        && args_run_kanata(arguments)
}

/// 查询指定名称的计划任务状态（需要管理员权限）。
///
/// 任务不存在时不视为错误；只有 PowerShell 查询本身失败才设置 `error`。
pub fn probe_task(name: &str) -> TaskProbe {
    let mut probe = TaskProbe::default();
    if !is_admin() {
        probe.error = Some("需要以管理员身份运行本程序才能查询计划任务".into());
        return probe;
    }
    let script = format!(
        r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ErrorActionPreference='Stop'; $t=$null; $err=$null; try {{ $t = Get-ScheduledTask -TaskName '{name}' -ErrorAction Stop }} catch {{ $err = [string]$_.Exception.Message }}; if ($null -eq $t) {{ [pscustomobject]@{{found=$false; error=$err}} | ConvertTo-Json -Compress }} else {{ $a = @($t.Actions)[0]; [pscustomobject]@{{found=$true; state=[string]$t.State; enabled=[bool]$t.Settings.Enabled; execute=[string]$a.Execute; arguments=[string]$a.Arguments}} | ConvertTo-Json -Compress }}"#,
        name = ps_quote(name)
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
            script.as_str(),
        ])
        .output();
    let parsed: Option<serde_json::Value> = match out {
        Ok(o) if o.status.success() => serde_json::from_slice::<serde_json::Value>(&o.stdout).ok(),
        Ok(o) => {
            let stderr = String::from_utf8_lossy(&o.stderr);
            probe.error = Some(format!(
                "查询计划任务失败：{}",
                util::tail_text(stderr.trim(), 300)
            ));
            None
        }
        Err(e) => {
            probe.error = Some(format!("调用 PowerShell 查询计划任务失败：{}", e));
            None
        }
    };
    let Some(v) = parsed else {
        if probe.error.is_none() {
            probe.error = Some("查询计划任务失败（PowerShell 未返回有效结果）".into());
        }
        return probe;
    };
    let found = v.get("found").and_then(|x| x.as_bool()).unwrap_or(false);
    if !found {
        let err = v
            .get("error")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        // 任务不存在时本地化 PowerShell 会抛 “No MSFT_ScheduledTask objects found …”，
        // 这不算查询故障，不展示给用户。
        if !err.is_empty() && !err.contains("MSFT_ScheduledTask") {
            probe.error = Some(err);
        }
        return probe;
    }
    probe.found = true;
    probe.state = v
        .get("state")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    probe.enabled = v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
    probe.execute = v
        .get("execute")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    probe.arguments = v
        .get("arguments")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    probe.running = probe.state.eq_ignore_ascii_case("Running");
    probe.own_action = action_is_own(&probe.execute, &probe.arguments);
    probe.action_ok = action_matches_install(&probe.execute, &probe.arguments);
    probe
}

/// 注册（或更新）开机自动映射计划任务。`task_name` 由用户设置提供。
pub fn register_autostart(task_name: &str) -> Result<Vec<String>, String> {
    let name = settings::validate_task_name(task_name)?;
    // 同名任务若不属于本程序，拒绝覆盖，避免误改其他计划任务。
    let existing = probe_task(&name);
    if existing.found && !existing.own_action {
        return Err(format!(
            "计划任务「{}」已存在且不是本程序创建的任务，请更换任务名称。",
            name
        ));
    }
    let mut notes = Vec::new();
    let removed = delete_legacy_tasks();
    if !removed.is_empty() {
        notes.push(format!("已清理旧版计划任务：{}", removed.join("、")));
    }
    let script = task_kanata_setup_script(&name);
    let out = util::hidden_command("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script.as_str(),
        ])
        .output()
        .map_err(|e| format!("调用 PowerShell 注册计划任务失败：{}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        return Err(format!(
            "注册开机自动映射任务失败：{} {}",
            util::tail_text(&stdout, 600),
            util::tail_text(&err, 600)
        )
        .trim()
        .to_string());
    }
    if !task_exists(&name) {
        return Err(format!("计划任务「{}」注册命令已执行，但未查询到任务", name));
    }
    let after = probe_task(&name);
    if !after.found || !after.action_ok {
        return Err(format!(
            "计划任务「{}」已注册，但动作校验未通过（{} {}）",
            name, after.execute, after.arguments
        ));
    }
    notes.push(format!("已注册开机自动映射任务 {}", name));
    Ok(notes)
}

/// 删除指定名称的开机自动映射计划任务，同时清理旧版任务名。
pub fn unregister_autostart(task_name: &str) -> Vec<String> {
    let mut notes = Vec::new();
    if task_exists(task_name) {
        delete_task(task_name);
        if task_exists(task_name) {
            notes.push(format!(
                "尝试删除计划任务 {}，但任务仍然存在（可能权限不足）",
                task_name
            ));
        } else {
            notes.push(format!("已删除计划任务 {}", task_name));
        }
    } else {
        notes.push(format!("计划任务 {} 不存在，跳过删除", task_name));
    }
    let removed = delete_legacy_tasks();
    if !removed.is_empty() {
        notes.push(format!("已清理旧版计划任务：{}", removed.join("、")));
    }
    notes
}

pub fn read_last_op() -> Option<OpResult> {
    let text = fs::read_to_string(paths::last_op()).ok()?;
    serde_json::from_str::<OpResult>(&text).ok()
}

pub fn write_last_op(res: &OpResult) {
    if let Ok(text) = serde_json::to_string_pretty(res) {
        let _ = util::write_text_atomic(Path::new(paths::last_op()), &text);
    }
}

pub fn log_op(op: &str, ok: bool, message: &str) {
    let line = format!(
        "[{}] op={} ok={} message={}\n",
        util::now_str(),
        op,
        ok,
        message.replace(['\r', '\n'], " ")
    );
    util::append_text(Path::new(paths::ops_log()), &line);
}

fn ps_quote(s: &str) -> String {
    s.replace('\'', "''")
}

/// Run this executable elevated with `--op <op>` and wait for completion.
/// The elevated child writes `logs\last-op.json`.
pub fn run_elevated(op: &str) -> Result<OpResult, String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法定位当前程序路径：{}", e))?;
    let exe_s = exe.to_string_lossy().to_string();
    let (code, stderr) = if is_admin() {
        // Already elevated: run the op directly as a hidden child process instead of
        // re-requesting UAC (a redundant RunAs prompt would otherwise appear).
        let out = util::hidden_command(&exe_s)
            .args(["--op", op])
            .output()
            .map_err(|e| format!("启动操作进程失败：{}", e))?;
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    } else {
        let script = format!(
            "$ErrorActionPreference='Stop'; try {{ $p = Start-Process -FilePath '{}' -ArgumentList '--op {}' -Verb RunAs -PassThru -WindowStyle Hidden -ErrorAction Stop; $p.WaitForExit(); exit $p.ExitCode }} catch {{ exit 999 }}",
            ps_quote(&exe_s),
            op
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
            .map_err(|e| format!("启动管理员授权进程失败：{}", e))?;
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    };
    if code == 999 {
        return Err("管理员授权被取消或提权失败（请在弹出的 UAC 窗口点击“是”）。".into());
    }
    if let Some(last) = read_last_op() {
        if last.op == op {
            if last.ok {
                return Ok(last);
            } else {
                return Err(last.message);
            }
        }
    }
    Err(format!(
        "操作 {} 未返回结果（退出码 {}）。{}",
        op,
        code,
        util::tail_text(stderr.trim(), 500)
    ))
}

pub fn close_check() -> CloseCheck {
    let admin = is_admin();
    let pids = find_processes("kanata_wintercept.exe");
    let task_name = settings::task_name();
    let mut cc = CloseCheck {
        admin,
        task_name: task_name.clone(),
        task_found: false,
        task_enabled: false,
        task_running: false,
        task_action_ok: false,
        task_ok: false,
        task_state: String::new(),
        task_error: None,
        kanata_running: !pids.is_empty(),
        kanata_pid: pids.first().copied(),
    };
    if !admin {
        cc.task_error = Some("需要以管理员身份运行本程序才能查询计划任务".into());
        return cc;
    }
    let probe = probe_task(&task_name);
    cc.task_found = probe.found;
    cc.task_enabled = probe.enabled;
    cc.task_action_ok = probe.action_ok;
    cc.task_running = probe.running;
    cc.task_state = probe.state;
    cc.task_ok = probe.found && probe.enabled && probe.action_ok;
    cc.task_error = probe.error;
    cc
}

pub fn status() -> Status {
    let admin = is_admin();
    let (driver_installed, driver_running) = driver_state();
    let kanata_pids = find_processes("kanata_wintercept.exe");
    let kanata_running = !kanata_pids.is_empty();
    let mapping: Option<MappingConfig> = crate::mapping::read_mapping_config();
    let task_name = settings::task_name();
    let probe = probe_task(&task_name);
    let task = TaskStatus {
        name: task_name.clone(),
        found: probe.found,
        enabled: probe.enabled,
        running: probe.running,
        action_ok: probe.action_ok,
        ok: probe.found && probe.enabled && probe.action_ok,
        state: probe.state,
        error: probe.error,
    };
    Status {
        admin,
        driver_installed,
        driver_running,
        needs_reboot: driver_installed && !driver_running,
        kanata_running,
        kanata_pid: kanata_pids.first().copied(),
        autostart_enabled: task.ok,
        task_name,
        task,
        legacy_task_present: admin && paths::LEGACY_TASKS.iter().any(|n| task_exists(n)),
        config_exists: mapping.is_some(),
        mapping,
        hook_ready: crate::hook::is_hook_ready(),
        last_op: read_last_op(),
        config_path: paths::app_config().to_string(),
        kanata_path: paths::kanata_cfg().to_string(),
        driver_installer_present: Path::new(paths::interception_installer()).exists(),
        base_dir: paths::base_dir().to_string(),
    }
}

/// Spawn `cmd /C`? Not used; provided for symlink-free access checks.
pub fn file_exists(p: &str) -> bool {
    Path::new(p).exists()
}

/// Simple hidden command runner returning Output.
pub fn output_of(mut cmd: Command, stdin_null: bool) -> Result<std::process::Output, String> {
    if stdin_null {
        cmd.stdin(Stdio::null());
    }
    cmd.output().map_err(|e| e.to_string())
}
