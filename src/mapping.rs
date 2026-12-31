//! Mapping validation, report -> config conversion and Kanata config generation.

use std::fs;
use std::path::Path;

use crate::model::*;
use crate::paths;
use crate::util;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetDef {
    pub name: String,
    pub label: String,
    pub display: String,
    pub token: String,
    pub vk: u16,
    pub modifier: bool,
}

/// Full ANSI 104-key catalog plus extended F13..F24.
/// Tuple: (name, keycap label, display text, Kanata token, Windows VK, is_modifier).
const TARGET_TABLE: &[(&str, &str, &str, &str, u16, bool)] = &[
    // Extended function keys
    ("F13", "F13", "F13", "f13", 0x7C, false),
    ("F14", "F14", "F14", "f14", 0x7D, false),
    ("F15", "F15", "F15", "f15", 0x7E, false),
    ("F16", "F16", "F16", "f16", 0x7F, false),
    ("F17", "F17", "F17", "f17", 0x80, false),
    ("F18", "F18", "F18", "f18", 0x81, false),
    ("F19", "F19", "F19", "f19", 0x82, false),
    ("F20", "F20", "F20", "f20", 0x83, false),
    ("F21", "F21", "F21", "f21", 0x84, false),
    ("F22", "F22", "F22", "f22", 0x85, false),
    ("F23", "F23", "F23", "f23", 0x86, false),
    ("F24", "F24", "F24", "f24", 0x87, false),
    // Top row
    ("Esc", "Esc", "Esc", "esc", 0x1B, false),
    ("F1", "F1", "F1", "f1", 0x70, false),
    ("F2", "F2", "F2", "f2", 0x71, false),
    ("F3", "F3", "F3", "f3", 0x72, false),
    ("F4", "F4", "F4", "f4", 0x73, false),
    ("F5", "F5", "F5", "f5", 0x74, false),
    ("F6", "F6", "F6", "f6", 0x75, false),
    ("F7", "F7", "F7", "f7", 0x76, false),
    ("F8", "F8", "F8", "f8", 0x77, false),
    ("F9", "F9", "F9", "f9", 0x78, false),
    ("F10", "F10", "F10", "f10", 0x79, false),
    ("F11", "F11", "F11", "f11", 0x7A, false),
    ("F12", "F12", "F12", "f12", 0x7B, false),
    ("PrtSc", "PrtSc", "PrtSc", "prtsc", 0x2C, false),
    ("ScrLk", "ScrLk", "ScrLk", "slck", 0x91, false),
    ("Pause", "Pause", "Pause", "pause", 0x13, false),
    // Main block
    ("Grv", "`", "`", "grv", 0xC0, false),
    ("1", "1", "1", "1", 0x31, false),
    ("2", "2", "2", "2", 0x32, false),
    ("3", "3", "3", "3", 0x33, false),
    ("4", "4", "4", "4", 0x34, false),
    ("5", "5", "5", "5", 0x35, false),
    ("6", "6", "6", "6", 0x36, false),
    ("7", "7", "7", "7", 0x37, false),
    ("8", "8", "8", "8", 0x38, false),
    ("9", "9", "9", "9", 0x39, false),
    ("0", "0", "0", "0", 0x30, false),
    ("Minus", "-", "-", "min", 0xBD, false),
    ("Equal", "=", "=", "eql", 0xBB, false),
    ("Backspace", "Backspace", "Backspace", "bspc", 0x08, false),
    ("Tab", "Tab", "Tab", "tab", 0x09, false),
    ("Q", "Q", "Q", "q", 0x51, false),
    ("W", "W", "W", "w", 0x57, false),
    ("E", "E", "E", "e", 0x45, false),
    ("R", "R", "R", "r", 0x52, false),
    ("T", "T", "T", "t", 0x54, false),
    ("Y", "Y", "Y", "y", 0x59, false),
    ("U", "U", "U", "u", 0x55, false),
    ("I", "I", "I", "i", 0x49, false),
    ("O", "O", "O", "o", 0x4F, false),
    ("P", "P", "P", "p", 0x50, false),
    ("LBracket", "[", "[", "lbrc", 0xDB, false),
    ("RBracket", "]", "]", "rbrc", 0xDD, false),
    ("Backslash", "\\", "\\", "bksl", 0xDC, false),
    ("CapsLock", "Caps", "CapsLock", "caps", 0x14, false),
    ("A", "A", "A", "a", 0x41, false),
    ("S", "S", "S", "s", 0x53, false),
    ("D", "D", "D", "d", 0x44, false),
    ("F", "F", "F", "f", 0x46, false),
    ("G", "G", "G", "g", 0x47, false),
    ("H", "H", "H", "h", 0x48, false),
    ("J", "J", "J", "j", 0x4A, false),
    ("K", "K", "K", "k", 0x4B, false),
    ("L", "L", "L", "l", 0x4C, false),
    ("Semicolon", ";", ";", "scln", 0xBA, false),
    ("Quote", "'", "'", "apos", 0xDE, false),
    ("Enter", "Enter", "Enter", "ret", 0x0D, false),
    ("LShift", "Shift", "LShift", "lsft", 0xA0, true),
    ("Z", "Z", "Z", "z", 0x5A, false),
    ("X", "X", "X", "x", 0x58, false),
    ("C", "C", "C", "c", 0x43, false),
    ("V", "V", "V", "v", 0x56, false),
    ("B", "B", "B", "b", 0x42, false),
    ("N", "N", "N", "n", 0x4E, false),
    ("M", "M", "M", "m", 0x4D, false),
    ("Comma", ",", ",", "comm", 0xBC, false),
    ("Period", ".", ".", "Period", 0xBE, false),
    ("Slash", "/", "/", "Slash", 0xBF, false),
    ("RShift", "Shift", "RShift", "rsft", 0xA1, true),
    ("LCtrl", "Ctrl", "Ctrl", "lctl", 0xA2, true),
    ("LWin", "Win", "Win", "lmet", 0x5B, true),
    ("LAlt", "LAlt", "LAlt", "lalt", 0xA4, true),
    ("Space", "Space", "Space", "spc", 0x20, false),
    ("RAlt", "Alt", "RAlt", "ralt", 0xA5, true),
    ("RWin", "Win", "RWin", "rmet", 0x5C, true),
    ("Menu", "Menu", "Menu", "menu", 0x5D, false),
    ("RCtrl", "Ctrl", "RCtrl", "rctl", 0xA3, true),
    // Navigation cluster
    ("Insert", "Ins", "Insert", "ins", 0x2D, false),
    ("Home", "Home", "Home", "home", 0x24, false),
    ("PageUp", "PgUp", "PageUp", "pgup", 0x21, false),
    ("Delete", "Del", "Delete", "del", 0x2E, false),
    ("End", "End", "End", "end", 0x23, false),
    ("PageDown", "PgDn", "PageDown", "pgdn", 0x22, false),
    ("Up", "↑", "Up", "up", 0x26, false),
    ("Left", "←", "Left", "left", 0x25, false),
    ("Down", "↓", "Down", "down", 0x28, false),
    ("Right", "→", "Right", "right", 0x27, false),
    // Numpad
    ("NumLock", "Num", "NumLock", "nlck", 0x90, false),
    ("NumpadDivide", "/", "Num /", "kp/", 0x6F, false),
    ("NumpadMultiply", "*", "Num *", "kp*", 0x6A, false),
    ("NumpadSubtract", "-", "Num -", "kp-", 0x6D, false),
    ("Numpad7", "7", "Num 7", "kp7", 0x67, false),
    ("Numpad8", "8", "Num 8", "kp8", 0x68, false),
    ("Numpad9", "9", "Num 9", "kp9", 0x69, false),
    ("NumpadAdd", "+", "Num +", "kp+", 0x6B, false),
    ("Numpad4", "4", "Num 4", "kp4", 0x64, false),
    ("Numpad5", "5", "Num 5", "kp5", 0x65, false),
    ("Numpad6", "6", "Num 6", "kp6", 0x66, false),
    ("Numpad1", "1", "Num 1", "kp1", 0x61, false),
    ("Numpad2", "2", "Num 2", "kp2", 0x62, false),
    ("Numpad3", "3", "Num 3", "kp3", 0x63, false),
    ("NumpadEnter", "Enter", "Num Enter", "kprt", 0x0D, false),
    ("Numpad0", "0", "Num 0", "kp0", 0x60, false),
    ("NumpadDecimal", ".", "Num .", "kp.", 0x6E, false),
];

pub fn target_defs() -> Vec<TargetDef> {
    TARGET_TABLE
        .iter()
        .map(|(name, label, display, token, vk, modifier)| TargetDef {
            name: (*name).to_string(),
            label: (*label).to_string(),
            display: (*display).to_string(),
            token: (*token).to_string(),
            vk: *vk,
            modifier: *modifier,
        })
        .collect()
}

pub fn find_target(name: &str) -> Option<TargetDef> {
    let key = name.trim();
    target_defs().into_iter().find(|d| {
        d.name.eq_ignore_ascii_case(key) || d.display.eq_ignore_ascii_case(key)
    })
}

fn canonical_target_key(def: &TargetDef) -> TargetKey {
    TargetKey {
        name: def.name.clone(),
        label: def.label.clone(),
        display: def.display.clone(),
        token: def.token.clone(),
        vk: def.vk,
        modifier: def.modifier,
    }
}

pub fn target_options() -> Vec<TargetOption> {
    target_defs()
        .into_iter()
        // Extended F13..F24 are kept in the catalog only for legacy saved configs;
        // they are no longer offered in the key picker.
        .filter(|d| !matches!(d.name.as_str(), "F13" | "F14" | "F15" | "F16" | "F17" | "F18" | "F19" | "F20" | "F21" | "F22" | "F23" | "F24"))
        .map(|d| TargetOption {
            name: d.name,
            label: d.label,
            display: d.display,
            token: d.token,
            vk: d.vk,
            modifier: d.modifier,
        })
        .collect()
}

pub fn name_for_vk(vk: u16) -> String {
    target_defs()
        .into_iter()
        .find(|d| d.vk == vk && d.name != "NumpadEnter")
        .map(|d| d.display)
        .unwrap_or_else(|| format!("VK 0x{:02X}", vk))
}

fn modifier_rank(name: &str) -> u8 {
    match name {
        "LCtrl" => 10,
        "RCtrl" => 11,
        "LAlt" => 20,
        "RAlt" => 21,
        "LShift" => 30,
        "RShift" => 31,
        "LWin" => 40,
        "RWin" => 41,
        _ => 100,
    }
}

/// Resolve, de-duplicate, cap and order one slot's selected output keys.
/// Modifiers are pressed first in a stable order; other keys keep selection order.
pub fn canonicalize_targets(keys: &[TargetKey]) -> Result<Vec<TargetKey>, String> {
    if keys.is_empty() {
        return Err("至少选择 1 个输出按键".into());
    }
    if keys.len() > 8 {
        return Err("一次最多选择 8 个输出按键".into());
    }
    let mut out: Vec<TargetKey> = Vec::new();
    for k in keys {
        let def = find_target(&k.name)
            .ok_or_else(|| format!("不支持的输出按键「{}」", k.name))?;
        if out.iter().any(|x| x.name == def.name) {
            return Err(format!("输出按键「{}」被重复选择", def.display));
        }
        out.push(canonical_target_key(&def));
    }
    out.sort_by_key(|k| modifier_rank(&k.name));
    Ok(out)
}

pub fn canonicalize_target_names(names: &[String]) -> Result<Vec<TargetKey>, String> {
    let keys: Vec<TargetKey> = names
        .iter()
        .map(|n| TargetKey {
            name: n.clone(),
            label: String::new(),
            display: String::new(),
            token: String::new(),
            vk: 0,
            modifier: false,
        })
        .collect();
    canonicalize_targets(&keys)
}

pub fn target_label(keys: &[TargetKey]) -> String {
    keys.iter()
        .map(|k| k.display.as_str())
        .collect::<Vec<_>>()
        .join(" + ")
}

/// Normalize a slot: use target_keys when present, otherwise migrate old single-target format.
fn slot_keys(slot: &MappingSlot) -> Result<Vec<TargetKey>, String> {
    if !slot.target_keys.is_empty() {
        let keys = canonicalize_targets(&slot.target_keys)?;
        for (src, dst) in slot.target_keys.iter().zip(keys.iter()) {
            let _ = (src, dst);
        }
        Ok(keys)
    } else {
        let def = find_target(&slot.target)
            .ok_or_else(|| format!("第 {} 个槽位的目标键「{}」不在支持列表中", slot.order, slot.target))?;
        Ok(vec![canonical_target_key(&def)])
    }
}

/// Default single-key target keys in detection order (user-confirmed):
/// 1 -> Delete, 2 -> Right Shift, 3 -> Left Alt, 4 -> Right Alt, 5 -> Right Win.
/// Tuple: (Kanata token, target name, Windows VK, output scan code).
pub const TARGETS: [(&str, &str, u16, u16); 5] = [
    ("del", "Delete", 0x2E, 0x53),
    ("rsft", "RShift", 0xA1, 0x36),
    ("lalt", "LAlt", 0xA4, 0x38),
    ("ralt", "RAlt", 0xA5, 0x138),
    ("rmet", "RWin", 0x5C, 0x15C),
];

/// Built-in keyboard hardware ID that must be the detection target.
pub const BUILTIN_HWID: &str = "ACPI\\MSFT0001";

/// Map a detected raw Interception scan code to the Kanata source key name.
/// Returns (kanata key token, needs the `katakana 241` local key quirk).
pub fn source_for_scan(code: u16) -> Option<(&'static str, bool)> {
    match code {
        0x70 => Some(("katakana", true)),
        0x73 => Some(("ro", false)),
        0x79 => Some(("henkan", false)),
        0x7B => Some(("muhenkan", false)),
        0x7D => Some(("¥", false)),
        _ => None,
    }
}

pub fn describe_scan(code: u16, ext_flags: u16) -> String {
    let mut prefix = String::new();
    if ext_flags & 0x02 != 0 {
        prefix.push_str("E0+");
    }
    if ext_flags & 0x04 != 0 {
        prefix.push_str("E1+");
    }
    format!("{}0x{:02X}", prefix, code)
}

pub fn decode_hex(hex: &str) -> Result<Vec<u8>, String> {
    if hex.len() % 2 != 0 || !hex.is_ascii() {
        return Err("硬件 ID 十六进制数据格式无效".into());
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    let bytes = hex.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let s = std::str::from_utf8(&bytes[i..i + 2]).map_err(|_| "硬件 ID 十六进制数据格式无效".to_string())?;
        let b = u8::from_str_radix(s, 16).map_err(|_| "硬件 ID 十六进制数据格式无效".to_string())?;
        out.push(b);
        i += 2;
    }
    Ok(out)
}

fn hwid_contains_builtin(report: &DetectReport) -> bool {
    if report
        .target_device
        .hardware_ids
        .iter()
        .any(|id| id.eq_ignore_ascii_case(BUILTIN_HWID))
    {
        return true;
    }
    if let Ok(bytes) = decode_hex(&report.target_device.hardware_id_hex) {
        let text = util::decode_utf16le(&bytes);
        if text.to_ascii_uppercase().contains("ACPI\\MSFT0001") {
            return true;
        }
    }
    false
}

/// Strictly validate a detection report before allowing it to become a mapping.
pub fn validate_report(report: &DetectReport) -> Result<(), String> {
    if report.status != "ok" {
        return Err("检测报告状态不是成功（status != ok）".into());
    }
    if report.unique_key_count != 5 || report.keys.len() != 5 {
        return Err(format!(
            "检测报告必须恰好包含 5 个唯一按键（实际 {} 个），已停止，不会生成映射。",
            report.keys.len()
        ));
    }
    if !hwid_contains_builtin(report) {
        return Err(format!(
            "检测目标不是内置键盘 {}，已拒绝生成映射。",
            BUILTIN_HWID
        ));
    }
    let hwid = decode_hex(&report.target_device.hardware_id_hex)?;
    if hwid.is_empty() || hwid.len() > 1024 {
        return Err("内置键盘硬件 ID 数据为空或超过 1024 字节".into());
    }
    let mut seen: Vec<(u16, u16)> = Vec::new();
    for (i, k) in report.keys.iter().enumerate() {
        let expect_order = (i + 1) as u32;
        if k.order != expect_order {
            return Err(format!("检测报告顺序异常：第 {} 项的 order 为 {}", expect_order, k.order));
        }
        // `k.target` in the report only records the default suggestion at detection
        // time; it is never a preset requirement. Any target is chosen by the user.
        if k.press_count != 3 || k.release_count != 3 {
            return Err(format!(
                "第 {} 个键的按下/释放次数必须均为 3（实际 {}/{}）",
                expect_order, k.press_count, k.release_count
            ));
        }
        if k.e0 || k.e1 || k.ext_flags & 0x06 != 0 {
            return Err(format!(
                "第 {} 个键带有 E0/E1 扩展前缀，当前版本不支持的扫描码组合",
                expect_order
            ));
        }
        if source_for_scan(k.code).is_none() {
            return Err(format!(
                "第 {} 个键的扫描码 {} 不在已支持的日文键盘特殊键范围内，无法生成映射",
                expect_order, k.display
            ));
        }
        if seen.contains(&(k.code, k.ext_flags)) {
            return Err("5 个按键的扫描码出现重复，已停止。".into());
        }
        seen.push((k.code, k.ext_flags));
    }
    Ok(())
}

pub fn build_mapping(report: &DetectReport) -> Result<MappingConfig, String> {
    validate_report(report)?;
    let mut slots = Vec::new();
    for (i, k) in report.keys.iter().enumerate() {
        let (kanata_key, _) = source_for_scan(k.code).ok_or_else(|| "不支持的扫描码".to_string())?;
        let def = find_target(TARGETS[i].1).ok_or_else(|| "默认目标键缺失".to_string())?;
        let target_key = canonical_target_key(&def);
        slots.push(MappingSlot {
            order: (i + 1) as u32,
            scan_code: k.code,
            scan_hex: format!("0x{:02X}", k.code),
            kanata_key: kanata_key.to_string(),
            display: format!("0x{:02X}", k.code),
            target: target_key.display.clone(),
            target_keys: vec![target_key],
        });
    }
    Ok(MappingConfig {
        version: 2,
        device_name: format!("Built-in PS/2 Keyboard ({})", BUILTIN_HWID),
        device_hwid: report.target_device.hardware_ids.clone(),
        hardware_id_hex: report.target_device.hardware_id_hex.to_ascii_lowercase(),
        slots,
        updated_at: util::now_str(),
    })
}

/// Validate a mapping config that may have come from the pending file.
pub fn validate_mapping_config(cfg: &MappingConfig) -> Result<(), String> {
    if cfg.slots.len() != 5 {
        return Err("映射配置必须包含 5 个按键".into());
    }
    let bytes = decode_hex(&cfg.hardware_id_hex)?;
    if bytes.is_empty() || bytes.len() > 1024 {
        return Err("硬件 ID 数据无效".into());
    }
    let text = util::decode_utf16le(&bytes).to_ascii_uppercase();
    if !text.contains("ACPI\\MSFT0001") {
        return Err("映射配置的硬件 ID 不含内置键盘 ACPI\\MSFT0001，已拒绝应用".into());
    }
    let mut seen = Vec::new();
    for (i, slot) in cfg.slots.iter().enumerate() {
        if slot.order != (i + 1) as u32 {
            return Err("映射槽位顺序异常".into());
        }
        let (key, _) = source_for_scan(slot.scan_code)
            .ok_or_else(|| format!("第 {} 个槽位的扫描码 0x{:02X} 不受支持", i + 1, slot.scan_code))?;
        if key != slot.kanata_key {
            return Err(format!("第 {} 个槽位的 Kanata 键名与扫描码不匹配", i + 1));
        }
        if seen.contains(&slot.scan_code) {
            return Err("映射配置中存在重复扫描码".into());
        }
        seen.push(slot.scan_code);
        let keys = slot_keys(slot).map_err(|e| format!("第 {} 个槽位：{}", i + 1, e))?;
        if !slot.target_keys.is_empty() {
            for (provided, canonical) in slot.target_keys.iter().zip(keys.iter()) {
                if provided.token != canonical.token || provided.vk != canonical.vk {
                    return Err(format!("第 {} 个槽位的输出按键数据与按键目录不一致", i + 1));
                }
            }
        }
    }
    Ok(())
}

fn normalized_slot(slot: &MappingSlot) -> Result<MappingSlot, String> {
    let keys = slot_keys(slot)?;
    let mut normalized = slot.clone();
    normalized.target = target_label(&keys);
    normalized.target_keys = keys;
    Ok(normalized)
}

fn normalize_config(mut cfg: MappingConfig) -> Result<MappingConfig, String> {
    cfg.version = 2;
    let mut slots = Vec::new();
    for slot in &cfg.slots {
        slots.push(normalized_slot(slot)?);
    }
    cfg.slots = slots;
    validate_mapping_config(&cfg)?;
    Ok(cfg)
}

/// Merge user-edited targets onto a trusted report-derived mapping.
/// Device identity, source scan codes and source key tokens always come from the report.
pub fn merge_user_mapping(
    report: &DetectReport,
    user: Option<&MappingConfig>,
) -> Result<MappingConfig, String> {
    let mut base = build_mapping(report)?;
    if let Some(u) = user {
        validate_mapping_config(u)?;
        for (i, slot) in base.slots.iter_mut().enumerate() {
            let us = &u.slots[i];
            if us.scan_code != slot.scan_code || us.kanata_key != slot.kanata_key || us.order != slot.order {
                return Err(format!("第 {} 个槽位的来源扫描码与检测报告不一致，已拒绝", i + 1));
            }
            let keys = slot_keys(us).map_err(|e| format!("第 {} 个槽位：{}", i + 1, e))?;
            slot.target = target_label(&keys);
            slot.target_keys = keys;
        }
    }
    Ok(base)
}

fn action_for_keys(keys: &[TargetKey]) -> Result<String, String> {
    if keys.is_empty() {
        return Err("输出按键为空".into());
    }
    let tokens = keys.iter().map(|k| k.token.as_str()).collect::<Vec<_>>().join(" ");
    if keys.len() == 1 {
        Ok(tokens)
    } else {
        // Press modifiers/keys in order, release in reverse order (modifiers released last).
        Ok(format!("(multi {} reverse-release-order)", tokens))
    }
}

/// Generate the Kanata wintercept config text.
pub fn generate_kanata_config(cfg: &MappingConfig) -> Result<String, String> {
    validate_mapping_config(cfg)?;
    let bytes = decode_hex(&cfg.hardware_id_hex)?;
    let hwid_list = bytes
        .iter()
        .map(|b| b.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let mut out = String::new();
    out.push_str(";; ============================================================\n");
    out.push_str(";; Built-in Japanese keyboard remap (wintercept backend)\n");
    out.push_str(";; Generated by JpKeyMap (Rust GUI). Do not edit by hand.\n");
    out.push_str(&format!(";; Generated at: {}\n", cfg.updated_at));
    out.push_str(";;\n");
    out.push_str(";; Only the built-in PS/2 keyboard is intercepted (hardware IDs:\n");
    out.push_str(";; ACPI\\VEN_MSFT&DEV_0001 / ACPI\\MSFT0001 / *MSFT0001).\n");
    out.push_str(";; Other keyboards (external USB, FakerInput virtual keyboard, etc.)\n");
    out.push_str(";; are not in this allow-list and are passed through untouched.\n");
    out.push_str(";;\n");
    out.push_str(";; Special-key mappings (one source scan code -> one key or key combination):\n");
    for s in &cfg.slots {
        let keys = slot_keys(s)?;
        out.push_str(&format!(
            ";;   key {}: scan {} ({}) -> {}   [{}]\n",
            s.order,
            s.scan_hex,
            s.kanata_key,
            target_label(&keys),
            action_for_keys(&keys)?
        ));
    }
    out.push_str(";; ============================================================\n");
    out.push_str("(defcfg\n");
    out.push_str("  process-unmapped-keys no\n");
    out.push_str("  windows-interception-keyboard-hwids (\n");
    out.push_str(&format!("    \"{}\"\n", hwid_list));
    out.push_str("  )\n");
    out.push_str(")\n\n");
    if cfg.slots.iter().any(|s| s.kanata_key == "katakana") {
        out.push_str(";; Windows quirk: Kanata's built-in name \"katakana\" maps to KEY_HANGEUL on\n");
        out.push_str(";; Windows, while the Interception backend delivers scan 0x70 as\n");
        out.push_str(";; KEY_KATAKANA. Bind the name to 241 (0xF1 = VK_DBE_KATAKANA) explicitly.\n");
        out.push_str("(deflocalkeys-wintercept\n");
        out.push_str("  katakana 241\n");
        out.push_str(")\n\n");
    }
    out.push_str("(defsrc\n");
    for s in &cfg.slots {
        out.push_str(&format!("  {}\n", s.kanata_key));
    }
    out.push_str(")\n\n");
    out.push_str("(deflayer base\n");
    for s in &cfg.slots {
        let keys = slot_keys(s)?;
        out.push_str(&format!("  {}\n", action_for_keys(&keys)?));
    }
    out.push_str(")\n");
    Ok(out)
}

pub fn read_mapping_config() -> Option<MappingConfig> {
    let text = fs::read_to_string(paths::app_config())
        .or_else(|_| fs::read_to_string(paths::legacy_app_config()))
        .ok()?;
    let cfg = serde_json::from_str::<MappingConfig>(&text).ok()?;
    normalize_config(cfg).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builtin_hex() -> String {
        let text: Vec<u16> = "ACPI\\MSFT0001\0".encode_utf16().collect();
        let mut out = String::new();
        for u in text {
            for b in u.to_le_bytes() {
                out.push_str(&format!("{:02x}", b));
            }
        }
        out
    }

    fn sample_cfg() -> MappingConfig {
        let scans = [0x7Du16, 0x73, 0x7B, 0x79, 0x70];
        let slots = scans
            .iter()
            .enumerate()
            .map(|(i, code)| {
                let def = find_target(TARGETS[i].1).unwrap();
                let (kanata_key, _) = source_for_scan(*code).unwrap();
                MappingSlot {
                    order: (i + 1) as u32,
                    scan_code: *code,
                    scan_hex: format!("0x{:02X}", code),
                    kanata_key: kanata_key.to_string(),
                    display: format!("0x{:02X}", code),
                    target: def.display.clone(),
                    target_keys: vec![canonical_target_key(&def)],
                }
            })
            .collect();
        MappingConfig {
            version: 2,
            device_name: "test".into(),
            device_hwid: vec!["ACPI\\MSFT0001".into()],
            hardware_id_hex: builtin_hex(),
            slots,
            updated_at: "test".into(),
        }
    }

    fn set_target(cfg: &mut MappingConfig, slot: usize, names: &[&str]) {
        let owned: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        let keys = canonicalize_target_names(&owned).unwrap();
        cfg.slots[slot].target = target_label(&keys);
        cfg.slots[slot].target_keys = keys;
    }

    #[test]
    fn catalog_is_consistent() {
        let defs = target_defs();
        assert_eq!(defs.len(), 116);
        let ans = defs.iter().filter(|d| !d.name.starts_with("F1") || !matches!(d.name.as_str(), "F13" | "F14" | "F15" | "F16" | "F17" | "F18" | "F19")).count();
        let _ = ans;
        assert_eq!(find_target("F13").unwrap().vk, 0x7C);
        assert_eq!(find_target("f17").unwrap().token, "f17");
        assert_eq!(find_target("CapsLock").unwrap().token, "caps");
        assert_eq!(find_target("Enter").unwrap().vk, 0x0D);
        assert_eq!(find_target("A").unwrap().vk, 0x41);
        assert_eq!(find_target("LCtrl").unwrap().modifier, true);
        assert_eq!(find_target("Numpad0").unwrap().display, "Num 0");
        assert_eq!(find_target("NumpadEnter").unwrap().vk, 0x0D);
        assert!(find_target("NotAKey").is_none());
        let mut names = std::collections::HashSet::new();
        for d in &defs {
            assert!(names.insert(d.name.clone()), "duplicate target name {}", d.name);
            assert!(d.token.is_ascii(), "token must be ASCII: {}", d.token);
        }
    }

    #[test]
    fn canonical_order_puts_modifiers_first_and_releases_reverse() {
        let keys = canonicalize_target_names(&[
            "Esc".into(),
            "LShift".into(),
            "LCtrl".into(),
            "LAlt".into(),
            "LWin".into(),
        ])
        .unwrap();
        let names: Vec<&str> = keys.iter().map(|k| k.name.as_str()).collect();
        assert_eq!(names, vec!["LCtrl", "LAlt", "LShift", "LWin", "Esc"]);
        assert_eq!(target_label(&keys), "Ctrl + LAlt + LShift + Win + Esc");
    }

    #[test]
    fn custom_targets_and_combinations_generate_config() {
        let mut cfg = sample_cfg();
        set_target(&mut cfg, 0, &["A"]);
        set_target(&mut cfg, 1, &["CapsLock"]);
        set_target(&mut cfg, 2, &["LCtrl", "LShift", "Esc"]);
        set_target(&mut cfg, 3, &["Numpad0", "RAlt"]);
        set_target(&mut cfg, 4, &["LWin"]);
        let text = generate_kanata_config(&cfg).unwrap();
        assert!(text.contains("  a\n  caps\n  (multi lctl lsft esc reverse-release-order)\n  (multi ralt kp0 reverse-release-order)\n  lmet\n"));
        assert!(!text.contains("defchordsv2"));
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-kanata-combo.kbd");
        std::fs::write(out, text).unwrap();
    }

    #[test]
    fn invalid_target_sets_are_rejected() {
        let mut cfg = sample_cfg();
        let lctrl = find_target("LCtrl").unwrap();
        let a = find_target("A").unwrap();
        let esc = find_target("Esc").unwrap();
        cfg.slots[0].target_keys = vec![
            canonical_target_key(&lctrl),
            canonical_target_key(&lctrl),
        ];
        cfg.slots[0].target = "Ctrl + Ctrl".into();
        assert!(validate_mapping_config(&cfg).is_err());
        cfg.slots[0].target_keys = vec![canonical_target_key(&a), canonical_target_key(&esc)];
        cfg.slots[0].target = "A + Esc".into();
        assert!(validate_mapping_config(&cfg).is_ok());
        cfg.slots[0].target_keys = vec![canonical_target_key(&a); 9];
        cfg.slots[0].target = "A".into();
        assert!(validate_mapping_config(&cfg).is_err());
        cfg.slots[0].target_keys.clear();
        cfg.slots[0].target = "NotAKey".into();
        assert!(validate_mapping_config(&cfg).is_err());
    }

    #[test]
    fn legacy_single_target_config_is_migrated() {
        let mut cfg = sample_cfg();
        for s in &mut cfg.slots {
            s.target_keys.clear();
        }
        cfg.version = 1;
        assert!(validate_mapping_config(&cfg).is_ok());
        let norm = normalize_config(cfg).unwrap();
        assert_eq!(norm.version, 2);
        assert_eq!(norm.slots[0].target_keys.len(), 1);
        assert_eq!(norm.slots[0].target_keys[0].name, "Delete");
    }

    #[test]
    fn all_target_tokens_are_written_for_check() {
        let defs = target_defs();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("token-check");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (ci, chunk) in defs.chunks(5).enumerate() {
            let mut cfg = sample_cfg();
            for (i, def) in chunk.iter().enumerate() {
                let key = canonical_target_key(def);
                cfg.slots[i].target = key.display.clone();
                cfg.slots[i].target_keys = vec![key];
            }
            let text = generate_kanata_config(&cfg).unwrap();
            std::fs::write(dir.join(format!("tok-{:02}.kbd", ci)), text).unwrap();
        }
        // Also write every modifier paired with every non-modifier for chord syntax checks.
        let mods: Vec<&str> = vec!["LCtrl", "RCtrl", "LAlt", "RAlt", "LShift", "RShift", "LWin", "RWin"];
        let normals: Vec<String> = defs.iter().filter(|d| !d.modifier && d.name != "NumpadEnter").map(|d| d.name.clone()).collect();
        for (mi, m) in mods.iter().enumerate() {
            for (ci, chunk) in normals.chunks(5).enumerate() {
                let mut cfg = sample_cfg();
                for (i, normal) in chunk.iter().enumerate() {
                    set_target(&mut cfg, i, &[m, normal.as_str()]);
                }
                let text = generate_kanata_config(&cfg).unwrap();
                std::fs::write(dir.join(format!("combo-{:02}-{:02}.kbd", mi, ci)), text).unwrap();
            }
        }
    }
}

pub fn read_report() -> Result<Option<DetectReport>, String> {
    let p = Path::new(paths::detect_report_json());
    if !p.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(p).map_err(|e| format!("读取检测报告失败：{}", e))?;
    match serde_json::from_str::<DetectReport>(&text) {
        Ok(r) => Ok(Some(r)),
        Err(e) => Err(format!("解析检测报告失败：{}", e)),
    }
}
