//! In-process shared state for live keyboard-hook events and verification windows.

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

use serde::Serialize;

use crate::paths;
use crate::util;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookEvent {
    pub seq: u64,
    pub ts: String,
    pub vk: u16,
    pub scan: u16,
    pub flags: u32,
    pub down: bool,
    pub target: String,
    pub phase: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyCount {
    pub target: String,
    pub down: u32,
    pub up: u32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifySummary {
    pub started_at: String,
    pub ended_at: String,
    pub keys: Vec<KeyCount>,
    pub total_events: u32,
}

struct Shared {
    events: VecDeque<HookEvent>,
    recording: bool,
    window_start: Option<usize>,
    window_started_at: String,
}

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();

fn shared() -> &'static Mutex<Shared> {
    SHARED.get_or_init(|| {
        Mutex::new(Shared {
            events: VecDeque::new(),
            recording: false,
            window_start: None,
            window_started_at: String::new(),
        })
    })
}

pub fn push_hook_event(mut ev: HookEvent) {
    let mut s = match shared().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    ev.phase = if s.recording { "window".into() } else { "idle".into() };
    let line = serde_json::json!({
        "seq": ev.seq,
        "ts": ev.ts,
        "vk": ev.vk,
        "vkHex": format!("0x{:02X}", ev.vk),
        "scan": ev.scan,
        "scanHex": format!("0x{:02X}", ev.scan),
        "flags": ev.flags,
        "down": ev.down,
        "target": ev.target,
        "phase": ev.phase,
    });
    util::append_text(
        &std::path::Path::new(paths::detect_events()).with_file_name("verify-events.jsonl"),
        &format!("{}\n", line),
    );
    if s.events.len() >= 400 {
        s.events.pop_front();
        if let Some(start) = s.window_start.as_mut() {
            *start = start.saturating_sub(1);
        }
    }
    s.events.push_back(ev);
}

pub fn snapshot() -> Vec<HookEvent> {
    let s = match shared().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    s.events.iter().cloned().collect()
}

pub fn begin_window() -> String {
    let mut s = match shared().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    s.recording = true;
    s.window_start = Some(s.events.len());
    s.window_started_at = util::now_str();
    s.window_started_at.clone()
}

pub fn end_window(targets: &[(String, u16)]) -> VerifySummary {
    let mut s = match shared().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    s.recording = false;
    let ended = util::now_str();
    let start = s.window_start.take().unwrap_or(s.events.len()).min(s.events.len());
    let mut counts: Vec<KeyCount> = targets
        .iter()
        .map(|(name, _)| KeyCount {
            target: name.clone(),
            down: 0,
            up: 0,
        })
        .collect();
    let mut total = 0u32;
    for ev in s.events.iter().skip(start) {
        if ev.phase == "window" {
            if let Some((idx, _)) = targets.iter().enumerate().find(|(_, (_, vk))| *vk == ev.vk) {
                total += 1;
                if ev.down {
                    counts[idx].down += 1;
                } else {
                    counts[idx].up += 1;
                }
            }
        }
    }
    VerifySummary {
        started_at: s.window_started_at.clone(),
        ended_at: ended,
        keys: counts,
        total_events: total,
    }
}
