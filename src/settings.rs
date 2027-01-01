//! 应用级设置（独立于映射配置）：开机自动映射任务名称等。

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::paths;
use crate::util;

/// 默认计划任务名称（与历史版本保持一致）。
pub const DEFAULT_TASK_NAME: &str = "JpKeyMap-Kanata";
/// 任务名称最大字符数。
pub const MAX_TASK_NAME_CHARS: usize = 64;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_task_name")]
    pub task_name: String,
}

fn default_version() -> u32 {
    1
}

fn default_task_name() -> String {
    DEFAULT_TASK_NAME.to_string()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            version: 1,
            task_name: default_task_name(),
        }
    }
}

fn allowed_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '(' | ')' | '（' | '）')
}

/// 校验并规范化（去除首尾空白）计划任务名称。
///
/// 名称会直接用于 `Register-ScheduledTask -TaskName` 与 `schtasks /TN`，
/// 因此只允许中文、字母、数字、空格以及少量安全符号，避免命令注入和非法任务名。
pub fn validate_task_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("任务名称不能为空".into());
    }
    if name.chars().count() > MAX_TASK_NAME_CHARS {
        return Err(format!("任务名称不能超过 {} 个字符", MAX_TASK_NAME_CHARS));
    }
    if name == "." || name == ".." || name.ends_with('.') {
        return Err("任务名称不能为 . 或 ..，也不能以点（.）结尾".into());
    }
    if let Some(ch) = name.chars().find(|c| !allowed_char(*c)) {
        return Err(format!(
            "任务名称包含不支持的字符「{}」。仅支持中文、英文字母、数字、空格及 - _ . ( )",
            ch
        ));
    }
    if paths::LEGACY_TASKS
        .iter()
        .any(|t| t.eq_ignore_ascii_case(name))
    {
        return Err(format!("任务名称「{}」是旧版保留名称，请换一个名称", name));
    }
    Ok(name.to_string())
}

/// 解析设置文件内容；任务名无效或缺失时回退默认值。
pub fn parse_settings_text(text: &str) -> AppSettings {
    let mut s = serde_json::from_str::<AppSettings>(text).unwrap_or_default();
    s.version = 1;
    match validate_task_name(&s.task_name) {
        Ok(name) => s.task_name = name,
        Err(_) => s.task_name = DEFAULT_TASK_NAME.to_string(),
    }
    s
}

/// 读取设置；文件缺失或损坏时使用默认设置。
pub fn load() -> AppSettings {
    match fs::read_to_string(paths::app_settings()) {
        Ok(text) => parse_settings_text(&text),
        Err(_) => AppSettings::default(),
    }
}

/// 当前生效的开机自动映射任务名称。
pub fn task_name() -> String {
    load().task_name
}

/// 保存任务名称到 `config\settings.json`。
pub fn save_task_name(name: &str) -> Result<AppSettings, String> {
    let clean = validate_task_name(name)?;
    let settings = AppSettings {
        version: 1,
        task_name: clean,
    };
    let mut text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    text.push('\n');
    util::write_text_atomic(Path::new(paths::app_settings()), &text)?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_name_defaults_and_validation() {
        assert_eq!(AppSettings::default().task_name, DEFAULT_TASK_NAME);
        assert_eq!(validate_task_name("  My Task-01  ").unwrap(), "My Task-01");
        assert_eq!(
            validate_task_name("日文键盘映射 开机任务").unwrap(),
            "日文键盘映射 开机任务"
        );
        assert!(validate_task_name("").is_err());
        assert!(validate_task_name("   ").is_err());
        assert!(validate_task_name("bad\\name").is_err());
        assert!(validate_task_name("bad/name").is_err());
        assert!(validate_task_name("bad'name").is_err());
        assert!(validate_task_name("bad$name").is_err());
        assert!(validate_task_name("trailing.").is_err());
        assert!(validate_task_name(&"a".repeat(MAX_TASK_NAME_CHARS + 1)).is_err());
        assert!(validate_task_name("G83JisRemap-Kanata").is_err());
        assert_eq!(
            validate_task_name("g83remap-kanata").unwrap_err(),
            "任务名称「g83remap-kanata」是旧版保留名称，请换一个名称"
        );
    }

    #[test]
    fn settings_json_parses_and_falls_back() {
        let parsed = parse_settings_text(r#"{"version":1,"taskName":" 我的任务 "}"#);
        assert_eq!(parsed.task_name, "我的任务");
        let missing = parse_settings_text("{}");
        assert_eq!(missing.task_name, DEFAULT_TASK_NAME);
        let invalid = parse_settings_text(r#"{"taskName":"bad\\name"}"#);
        assert_eq!(invalid.task_name, DEFAULT_TASK_NAME);
        let broken = parse_settings_text("not json");
        assert_eq!(broken.task_name, DEFAULT_TASK_NAME);
        let missing_field = parse_settings_text(r#"{"version":1}"#);
        assert_eq!(missing_field.task_name, DEFAULT_TASK_NAME);
    }
}
