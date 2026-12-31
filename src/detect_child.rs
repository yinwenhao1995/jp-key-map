//! Elevated detection child (`--detect <token>`): reads raw Interception scan
//! codes from the built-in keyboard only, validates 5 keys x 3 presses, and
//! writes report/status files that the parent UI polls.

use std::collections::HashSet;
use std::ffi::c_void;
use std::fs;
use std::os::raw::{c_int, c_uint, c_ulong};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

use crate::mapping::{describe_scan, TARGETS};
use crate::model::*;
use crate::paths;
use crate::util;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct InterceptionKeyStroke {
    code: u16,
    state: u16,
    information: u32,
}

type FnCreateContext = unsafe extern "system" fn() -> *mut c_void;
type FnDestroyContext = unsafe extern "system" fn(*mut c_void);
type FnSetFilter = unsafe extern "system" fn(*mut c_void, *const c_void, u16);
type FnWaitTimeout = unsafe extern "system" fn(*mut c_void, c_ulong) -> c_int;
type FnReceive = unsafe extern "system" fn(*mut c_void, c_int, *mut InterceptionKeyStroke, c_uint) -> c_int;
type FnSend = unsafe extern "system" fn(*mut c_void, c_int, *const InterceptionKeyStroke, c_uint) -> c_int;
type FnGetHwId = unsafe extern "system" fn(*mut c_void, c_int, *mut c_void, c_uint) -> c_uint;

struct Api {
    create_context: FnCreateContext,
    destroy_context: FnDestroyContext,
    set_filter: FnSetFilter,
    wait_timeout: FnWaitTimeout,
    receive: FnReceive,
    send: FnSend,
    get_hw_id: FnGetHwId,
    is_keyboard_ptr: *const c_void,
}

unsafe fn sym<T: Copy>(h: HMODULE, name: &[u8]) -> Result<T, String> {
    let p = GetProcAddress(h, name.as_ptr());
    match p {
        Some(f) => Ok(std::mem::transmute_copy(&f)),
        None => Err(format!(
            "interception.dll 缺少导出函数 {}",
            String::from_utf8_lossy(&name[..name.len().saturating_sub(1)])
        )),
    }
}

fn load_api() -> Result<(HMODULE, Api), String> {
    if !Path::new(paths::interception_dll()).exists() {
        return Err(format!("未找到 interception.dll：{}", paths::interception_dll()));
    }
    let wide: Vec<u16> = paths::interception_dll()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let h = unsafe { LoadLibraryW(wide.as_ptr()) };
    if h.is_null() {
        return Err(format!("加载 interception.dll 失败：{}", paths::interception_dll()));
    }
    let res = (|| -> Result<Api, String> {
        unsafe {
            let is_kb_fn =
                sym::<unsafe extern "system" fn(c_int) -> c_int>(h, b"interception_is_keyboard\0")?;
            Ok(Api {
                create_context: sym(h, b"interception_create_context\0")?,
                destroy_context: sym(h, b"interception_destroy_context\0")?,
                set_filter: sym(h, b"interception_set_filter\0")?,
                wait_timeout: sym(h, b"interception_wait_with_timeout\0")?,
                receive: sym(h, b"interception_receive\0")?,
                send: sym(h, b"interception_send\0")?,
                get_hw_id: sym(h, b"interception_get_hardware_id\0")?,
                is_keyboard_ptr: is_kb_fn as *const c_void,
            })
        }
    })();
    match res {
        Ok(api) => Ok((h, api)),
        Err(e) => {
            unsafe { FreeLibrary(h) };
            Err(e)
        }
    }
}

struct PartialKey {
    code: u16,
    ext_flags: u16,
    presses: u32,
    releases: u32,
    records: Vec<KeyEventRec>,
}

struct Engine {
    token: String,
    devices: Vec<DeviceInfo>,
    target_device: i32,
    init_error: Option<String>,
    capture_ready: bool,
    state: String, // idle | running | error | done
    run_id: String,
    error: Option<String>,
    keys: Vec<DetectedKey>,
    current: Option<PartialKey>,
    down_set: HashSet<(u16, u16)>,
    run_events: Vec<KeyEventRec>,
    seq: u64,
}

impl Engine {
    fn new() -> Self {
        Engine {
            token: String::new(),
            devices: Vec::new(),
            target_device: 0,
            init_error: None,
            capture_ready: false,
            state: "idle".into(),
            run_id: String::new(),
            error: None,
            keys: Vec::new(),
            current: None,
            down_set: HashSet::new(),
            run_events: Vec::new(),
            seq: 0,
        }
    }

    fn phase(&self) -> &'static str {
        if self.state == "running" {
            "running"
        } else if self.state == "error" || self.init_error.is_some() {
            "error"
        } else if self.state == "done" {
            "done"
        } else if self.capture_ready {
            "ready"
        } else {
            "starting"
        }
    }

    fn summaries(&self) -> Vec<DetectKeySummary> {
        self.keys
            .iter()
            .map(|k| DetectKeySummary {
                order: k.order,
                target: k.target.clone(),
                code: k.code,
                code_hex: k.code_hex.clone(),
                display: k.display.clone(),
                press_count: k.press_count,
                release_count: k.release_count,
            })
            .collect()
    }

    fn current_info(&self) -> Option<DetectCurrent> {
        self.current.as_ref().map(|c| DetectCurrent {
            code: c.code,
            code_hex: format!("0x{:02X}", c.code),
            display: describe_scan(c.code, c.ext_flags),
            ext_flags: c.ext_flags,
            presses: c.presses,
            releases: c.releases,
        })
    }

    fn status(&self) -> DetectStatusFile {
        let cur = self.current.as_ref();
        DetectStatusFile {
            token: self.token.clone(),
            phase: self.phase().to_string(),
            devices: self.devices.clone(),
            target_device: self.target_device,
            init_error: self.init_error.clone(),
            state: self.state.clone(),
            run_id: self.run_id.clone(),
            error: self.error.clone(),
            completed: self.summaries(),
            current: self.current_info(),
            presses: cur.map(|c| c.presses).unwrap_or(0),
            releases: cur.map(|c| c.releases).unwrap_or(0),
            updated_at: util::now_str(),
        }
    }

    fn write_status(&self) {
        if let Ok(text) = serde_json::to_string_pretty(&self.status()) {
            let _ = util::write_text_atomic(Path::new(paths::detect_status()), &text);
        }
    }

    fn fail(&mut self, message: String) {
        self.state = "error".into();
        self.error = Some(message.clone());
        self.write_status();
        let err = DetectionErrorFile {
            token: self.token.clone(),
            run_id: self.run_id.clone(),
            status: "error".into(),
            error: message,
            completed_keys: self.keys.clone(),
            ended_at: util::now_str(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&err) {
            let _ = util::write_text_atomic(Path::new(paths::detect_error_json()), &text);
        }
    }

    fn append_event_log(&self, rec: &KeyEventRec) {
        if let Ok(line) = serde_json::to_string(rec) {
            util::append_text(Path::new(paths::detect_events()), &format!("{}\n", line));
        }
    }

    fn handle_stroke(&mut self, code: u16, state: u16, information: u32) {
        let down = (state & 0x01) == 0;
        let ext_flags = state & 0x06;
        let key_id = (code, ext_flags);
        let mut repeat = false;
        if down {
            if self.down_set.contains(&key_id) {
                repeat = true;
            } else {
                self.down_set.insert(key_id);
            }
        } else {
            self.down_set.remove(&key_id);
        }
        if self.state != "running" {
            return;
        }
        let seq = self.seq;
        self.seq += 1;
        let rec = KeyEventRec {
            seq,
            ts: util::now_str(),
            device: self.target_device,
            code,
            code_hex: format!("0x{:02X}", code),
            state,
            state_hex: format!("0x{:04X}", state),
            down,
            up: !down,
            repeat,
            e0: state & 0x02 != 0,
            e1: state & 0x04 != 0,
            information,
            step: self.keys.len() + 1,
        };
        self.append_event_log(&rec);
        self.run_events.push(rec.clone());

        if down {
            if repeat {
                // Auto-repeat while held: recorded in the event log but not counted.
                return;
            }
            if self.current.is_none() {
                let dup = self
                    .keys
                    .iter()
                    .find(|p| p.code == code && p.ext_flags == ext_flags)
                    .map(|p| p.order);
                if let Some(ord) = dup {
                    let msg = format!(
                        "第 {} 步检测到的扫描码 {} 与已完成的第 {} 个键重复；5 个按键必须互不相同。请点击【重新开始】。",
                        self.keys.len() + 1,
                        describe_scan(code, ext_flags),
                        ord
                    );
                    self.fail(msg);
                    return;
                }
                self.current = Some(PartialKey {
                    code,
                    ext_flags,
                    presses: 1,
                    releases: 0,
                    records: vec![rec],
                });
            } else {
                let matches = {
                    let c = self.current.as_ref().unwrap();
                    c.code == code && c.ext_flags == ext_flags
                };
                if matches {
                    let c = self.current.as_mut().unwrap();
                    c.presses += 1;
                    c.records.push(rec);
                    if c.presses > 3 {
                        let cur_desc = describe_scan(code, ext_flags);
                        self.fail(format!(
                            "第 {} 个键按下了超过 3 次（当前键 {}）；请点击【重新开始】。",
                            self.keys.len() + 1,
                            cur_desc
                        ));
                        return;
                    }
                } else {
                    let (cur_code, cur_ext) = {
                        let c = self.current.as_ref().unwrap();
                        (c.code, c.ext_flags)
                    };
                    let msg = format!(
                        "第 {} 步只应按同一个键，但检测到另一个扫描码 {}（当前键 {}）。请点击【重新开始】。",
                        self.keys.len() + 1,
                        describe_scan(code, ext_flags),
                        describe_scan(cur_code, cur_ext)
                    );
                    self.fail(msg);
                    return;
                }
            }
            self.write_status();
        } else {
            // Release
            let mut finished = false;
            if let Some(c) = self.current.as_mut() {
                if c.code == code && c.ext_flags == ext_flags {
                    c.releases += 1;
                    c.records.push(rec);
                    finished = c.presses >= 3 && c.releases >= 3;
                }
            }
            if finished {
                self.finish_current();
            } else {
                self.write_status();
            }
        }
    }

    fn finish_current(&mut self) {
        let cur = match self.current.take() {
            Some(c) => c,
            None => return,
        };
        let order = (self.keys.len() + 1) as u32;
        let target = TARGETS
            .get((order - 1) as usize)
            .map(|t| t.1.to_string())
            .unwrap_or_default();
        let press_records: Vec<KeyEventRec> = cur
            .records
            .iter()
            .filter(|r| r.down && !r.repeat)
            .cloned()
            .collect();
        let release_records: Vec<KeyEventRec> =
            cur.records.iter().filter(|r| r.up).cloned().collect();
        let key = DetectedKey {
            order,
            target,
            code: cur.code,
            code_hex: format!("0x{:02X}", cur.code),
            display: describe_scan(cur.code, cur.ext_flags),
            ext_flags: cur.ext_flags,
            e0: cur.ext_flags & 0x02 != 0,
            e1: cur.ext_flags & 0x04 != 0,
            press_count: press_records.len() as u32,
            release_count: release_records.len() as u32,
            press_records,
            release_records,
        };
        self.keys.push(key);
        if self.keys.len() == 5 {
            self.complete();
        } else {
            self.write_status();
        }
    }

    fn complete(&mut self) {
        self.state = "done".into();
        self.write_report();
        self.write_status();
        crate::detect_child::STOP.store(true, Ordering::SeqCst);
    }

    fn write_report(&self) {
        let builtin = self
            .devices
            .iter()
            .find(|d| d.device == self.target_device)
            .cloned();
        let excluded: Vec<DeviceInfo> = self
            .devices
            .iter()
            .filter(|d| d.device != self.target_device)
            .cloned()
            .collect();
        let report = DetectReport {
            tool: "JpKeyMap special key detector (Interception raw scan codes, Rust GUI)".into(),
            token: self.token.clone(),
            run_id: self.run_id.clone(),
            completed_at: util::now_str(),
            status: "ok".into(),
            target_device: TargetDevice {
                interception_device: self.target_device,
                hardware_ids: builtin
                    .as_ref()
                    .map(|d| d.hardware_ids.clone())
                    .unwrap_or_default(),
                hardware_id_hex: builtin
                    .as_ref()
                    .map(|d| d.hardware_id_hex.clone())
                    .unwrap_or_default(),
                windows_pnp_instance_id: r"ACPI\MSFT0001\4&6D717&0".into(),
                note: "Built-in PS/2 keyboard. Only strokes from this device were counted.".into(),
            },
            excluded_devices: excluded,
            unique_key_count: self.keys.len(),
            keys: self.keys.clone(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&report) {
            let _ = util::write_text_atomic(Path::new(paths::detect_report_json()), &text);
        }
        // Human-readable report
        let mut lines: Vec<String> = Vec::new();
        lines.push("日文键盘 内置键盘 5 个特殊按键 检测报告".into());
        lines.push("============================================================".into());
        lines.push(format!("检测完成时间: {}", report.completed_at));
        lines.push(format!("运行 ID: {}", report.run_id));
        lines.push(format!("Interception 设备: #{}", self.target_device));
        lines.push(format!(
            "硬件 ID: {}",
            report.target_device.hardware_ids.join(" | ")
        ));
        lines.push("Windows 设备实例 ID: ACPI\\MSFT0001\\4&6D717&0".into());
        if !report.excluded_devices.is_empty() {
            let ex = report
                .excluded_devices
                .iter()
                .map(|d| {
                    format!(
                        "#{} {}",
                        d.device,
                        d.hardware_ids.first().cloned().unwrap_or_default()
                    )
                })
                .collect::<Vec<_>>()
                .join("; ");
            lines.push(format!("已排除设备: {}", ex));
        } else {
            lines.push("已排除设备: (无)".into());
        }
        lines.push(String::new());
        lines.push(format!(
            "检测结果: {} 个唯一按键（每个键按下 3 次 / 释放 3 次）",
            report.keys.len()
        ));
        lines.push("------------------------------------------------------------".into());
        for k in &report.keys {
            lines.push(format!(
                "[{}] {} (code=0x{:02X} = {}) -> {}",
                k.order, k.display, k.code, k.code, k.target
            ));
            lines.push(format!(
                "    按下次数: {}  释放次数: {}  E0={} E1={}",
                k.press_count, k.release_count, k.e0, k.e1
            ));
            lines.push(format!(
                "    按下记录: {}",
                k.press_records
                    .iter()
                    .map(|r| format!("{} (state=0x{:04X}, info=0x{:08X})", r.ts, r.state, r.information))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            lines.push(format!(
                "    释放记录: {}",
                k.release_records
                    .iter()
                    .map(|r| format!("{} (state=0x{:04X}, info=0x{:08X})", r.ts, r.state, r.information))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        lines.push(String::new());
        lines.push(format!(
            "原始事件总数（含重复）: {}，明细见 detect-events.jsonl / detect-report.json",
            self.run_events.len()
        ));
        let _ = util::write_text_atomic(Path::new(paths::detect_report_txt()), &(lines.join("\n") + "\n"));
    }
}

static ENGINE: OnceLock<Mutex<Engine>> = OnceLock::new();
static STOP: AtomicBool = AtomicBool::new(false);

fn engine() -> &'static Mutex<Engine> {
    ENGINE.get_or_init(|| Mutex::new(Engine::new()))
}

fn lock_engine() -> std::sync::MutexGuard<'static, Engine> {
    match engine().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

/// Called from the `--detect` child in Tauri setup, before the UI loads.
pub fn init(token: String) -> Result<(), String> {
    path::local_dir_create();
    STOP.store(false, Ordering::SeqCst);
    {
        let mut g = lock_engine();
        *g = Engine::new();
        g.token = token.clone();
        g.write_status();
    }
    std::thread::Builder::new()
        .name("interception-capture".into())
        .spawn(move || capture_loop(token))
        .map_err(|e| format!("启动检测线程失败：{}", e))?;
    Ok(())
}

mod path {
    pub fn local_dir_create() {
        let _ = std::fs::create_dir_all(crate::paths::logs_dir());
    }
}

fn set_init_error(msg: String) {
    util::append_text(
        Path::new(paths::detect_error_log()),
        &format!("[{}] {}\n", util::now_str(), msg),
    );
    let mut g = lock_engine();
    g.init_error = Some(msg.clone());
    g.error = Some(msg);
    g.write_status();
}

fn parse_hwids(raw: &[u8]) -> Vec<String> {
    let text = util::decode_utf16le(raw);
    text.split('\u{0}')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

fn capture_loop(token: String) {
    let (hmod, api) = match load_api() {
        Ok(v) => v,
        Err(e) => {
            set_init_error(e);
            return;
        }
    };
    unsafe {
        let ctx = (api.create_context)();
        if ctx.is_null() {
            set_init_error("interception_create_context() 失败：请确认以管理员运行且驱动已加载。".into());
            FreeLibrary(hmod);
            return;
        }
        let mut devices: Vec<DeviceInfo> = Vec::new();
        let mut builtin: Option<i32> = None;
        for dev in 1..=10 {
            let mut buf = [0u8; 1024];
            let n = (api.get_hw_id)(ctx, dev, buf.as_mut_ptr() as *mut c_void, 1024);
            if n == 0 {
                continue;
            }
            let raw = &buf[..(n as usize).min(1024)];
            let ids = parse_hwids(raw);
            let joined = ids.join(" | ");
            let info = DeviceInfo {
                device: dev,
                hwid_len: n,
                hardware_ids: ids,
                hardware_id_hex: util::bytes_to_hex(raw),
            };
            if builtin.is_none() && (joined.contains("MSFT0001") || joined.contains("ACPI\\")) {
                builtin = Some(dev);
            }
            devices.push(info);
        }
        let builtin = match builtin {
            Some(d) => d,
            None => {
                let list = serde_json::to_string(&devices).unwrap_or_default();
                set_init_error(format!(
                    "未在 Interception 设备中找到内置键盘 ACPI\\MSFT0001。设备列表：{}",
                    list
                ));
                (api.destroy_context)(ctx);
                FreeLibrary(hmod);
                return;
            }
        };
        (api.set_filter)(ctx, api.is_keyboard_ptr, 0xFFFF);
        {
            let mut g = lock_engine();
            g.devices = devices;
            g.target_device = builtin;
            g.capture_ready = true;
            g.write_status();
        }
        let _ = token;
        let mut buf: [InterceptionKeyStroke; 32] = [InterceptionKeyStroke::default(); 32];
        while !STOP.load(Ordering::SeqCst) {
            let dev = (api.wait_timeout)(ctx, 40);
            if dev <= 0 {
                continue;
            }
            let n = (api.receive)(ctx, dev, buf.as_mut_ptr(), 32);
            if n <= 0 {
                continue;
            }
            // Always pass every stroke through unchanged first.
            (api.send)(ctx, dev, buf.as_ptr(), n as c_uint);
            if dev != builtin {
                continue;
            }
            for stroke in buf.iter().take(n as usize) {
                let mut g = lock_engine();
                g.handle_stroke(stroke.code, stroke.state, stroke.information);
            }
        }
        (api.destroy_context)(ctx);
        FreeLibrary(hmod);
    }
}

/// Start (or restart) a detection run in the child process.
pub fn start() -> Result<(), String> {
    let mut g = lock_engine();
    if !g.capture_ready {
        return Err("Interception 捕获尚未就绪，无法开始检测。".into());
    }
    if g.state == "done" {
        return Err("本轮检测已完成。".into());
    }
    g.keys.clear();
    g.current = None;
    g.run_events.clear();
    g.error = None;
    g.seq = 0;
    g.down_set.clear();
    g.state = "running".into();
    g.run_id = g.token.clone();
    g.write_status();
    Ok(())
}

pub fn view() -> DetectView {
    let g = lock_engine();
    DetectView {
        token: g.token.clone(),
        phase: g.phase().to_string(),
        devices: g.devices.clone(),
        target_device: g.target_device,
        init_error: g.init_error.clone(),
        state: g.state.clone(),
        run_id: g.run_id.clone(),
        error: g.error.clone(),
        completed: g.summaries(),
        current: g.current_info(),
        presses: g.current.as_ref().map(|c| c.presses).unwrap_or(0),
        releases: g.current.as_ref().map(|c| c.releases).unwrap_or(0),
    }
}

/// Read the child-written status file and (when the run is done) the report.
pub fn read_poll(token: &str) -> DetectPollResult {
    let mut res = DetectPollResult {
        found: false,
        status: None,
        report: None,
    };
    let text = match fs::read_to_string(paths::detect_status()) {
        Ok(t) => t,
        Err(_) => return res,
    };
    let status: DetectStatusFile = match serde_json::from_str(&text) {
        Ok(s) => s,
        Err(_) => return res,
    };
    if status.token != token {
        return res;
    }
    res.found = true;
    if status.phase == "done" {
        if let Ok(rt) = fs::read_to_string(paths::detect_report_json()) {
            if let Ok(report) = serde_json::from_str::<DetectReport>(&rt) {
                if report.token == token {
                    res.report = Some(report);
                }
            }
        }
    }
    res.status = Some(status);
    res
}
