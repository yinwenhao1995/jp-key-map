//! Shared data structures (JSON DTOs, config, report, status).

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct KeyEventRec {
    pub seq: u64,
    pub ts: String,
    pub device: i32,
    pub code: u16,
    pub code_hex: String,
    pub state: u16,
    pub state_hex: String,
    pub down: bool,
    pub up: bool,
    pub repeat: bool,
    pub e0: bool,
    pub e1: bool,
    pub information: u32,
    pub step: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DetectedKey {
    pub order: u32,
    pub target: String,
    pub code: u16,
    pub code_hex: String,
    pub display: String,
    pub ext_flags: u16,
    pub e0: bool,
    pub e1: bool,
    pub press_count: u32,
    pub release_count: u32,
    pub press_records: Vec<KeyEventRec>,
    pub release_records: Vec<KeyEventRec>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub device: i32,
    pub hwid_len: u32,
    pub hardware_ids: Vec<String>,
    pub hardware_id_hex: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TargetDevice {
    pub interception_device: i32,
    pub hardware_ids: Vec<String>,
    pub hardware_id_hex: String,
    pub windows_pnp_instance_id: String,
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DetectReport {
    pub tool: String,
    pub token: String,
    pub run_id: String,
    pub completed_at: String,
    pub status: String,
    pub target_device: TargetDevice,
    pub excluded_devices: Vec<DeviceInfo>,
    pub unique_key_count: usize,
    pub keys: Vec<DetectedKey>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DetectCurrent {
    pub code: u16,
    pub code_hex: String,
    pub display: String,
    pub ext_flags: u16,
    pub presses: u32,
    pub releases: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DetectKeySummary {
    pub order: u32,
    pub target: String,
    pub code: u16,
    pub code_hex: String,
    pub display: String,
    pub press_count: u32,
    pub release_count: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DetectStatusFile {
    pub token: String,
    /// starting | ready | running | error | done
    pub phase: String,
    pub devices: Vec<DeviceInfo>,
    pub target_device: i32,
    pub init_error: Option<String>,
    pub state: String,
    pub run_id: String,
    pub error: Option<String>,
    pub completed: Vec<DetectKeySummary>,
    pub current: Option<DetectCurrent>,
    pub presses: u32,
    pub releases: u32,
    pub updated_at: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DetectView {
    pub token: String,
    pub phase: String,
    pub devices: Vec<DeviceInfo>,
    pub target_device: i32,
    pub init_error: Option<String>,
    pub state: String,
    pub run_id: String,
    pub error: Option<String>,
    pub completed: Vec<DetectKeySummary>,
    pub current: Option<DetectCurrent>,
    pub presses: u32,
    pub releases: u32,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DetectPollResult {
    pub found: bool,
    pub status: Option<DetectStatusFile>,
    pub report: Option<DetectReport>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DetectionErrorFile {
    pub token: String,
    pub run_id: String,
    pub status: String,
    pub error: String,
    pub completed_keys: Vec<DetectedKey>,
    pub ended_at: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TargetKey {
    pub name: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub display: String,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub vk: u16,
    #[serde(default)]
    pub modifier: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MappingSlot {
    pub order: u32,
    pub scan_code: u16,
    pub scan_hex: String,
    pub kanata_key: String,
    pub display: String,
    /// Human readable output, e.g. "F13" or "Ctrl + Shift + Esc".
    pub target: String,
    /// Selected output keys in press order (modifiers first). 1..=8 keys.
    #[serde(default)]
    pub target_keys: Vec<TargetKey>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MappingConfig {
    pub version: u32,
    pub device_name: String,
    pub device_hwid: Vec<String>,
    pub hardware_id_hex: String,
    pub slots: Vec<MappingSlot>,
    pub updated_at: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TargetOption {
    pub name: String,
    pub label: String,
    pub display: String,
    pub token: String,
    pub vk: u16,
    pub modifier: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PendingApply {
    pub config: MappingConfig,
    pub enable_autostart: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct OpResult {
    pub op: String,
    pub ok: bool,
    pub message: String,
    pub needs_reboot: bool,
    pub timestamp: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub admin: bool,
    pub driver_installed: bool,
    pub driver_running: bool,
    pub needs_reboot: bool,
    pub kanata_running: bool,
    pub kanata_pid: Option<u32>,
    pub autostart_enabled: bool,
    pub legacy_task_present: bool,
    pub mapping: Option<MappingConfig>,
    pub hook_ready: bool,
    pub last_op: Option<OpResult>,
    pub config_path: String,
    pub kanata_path: String,
    pub driver_installer_present: bool,
    pub base_dir: String,
    pub config_exists: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LogFileInfo {
    pub name: String,
    pub size: u64,
    pub modified_ms: u64,
}
