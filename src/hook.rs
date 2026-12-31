//! Verification keyboard hook: a WH_KEYBOARD_LL hook in the UI process that
//! records keyboard events seen at the Win32 level. It never swallows or
//! injects events, so verification cannot alter keyboard behaviour.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, KillTimer, PostThreadMessageW, SetTimer,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
};

use crate::paths;
use crate::state::{self, HookEvent};
use crate::util;

static HOOK_READY: AtomicBool = AtomicBool::new(false);
static HOOK_TID: AtomicU32 = AtomicU32::new(0);
static SEQ: AtomicU64 = AtomicU64::new(0);
static STARTED: OnceLock<()> = OnceLock::new();

pub fn is_hook_ready() -> bool {
    HOOK_READY.load(Ordering::SeqCst)
}

pub fn reset_seq() {
    SEQ.store(0, Ordering::SeqCst);
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 {
        let w = wparam as u32;
        let down = if w == WM_KEYDOWN || w == WM_SYSKEYDOWN {
            Some(true)
        } else if w == WM_KEYUP || w == WM_SYSKEYUP {
            Some(false)
        } else {
            None
        };
        if let Some(is_down) = down {
            let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
            let seq = SEQ.fetch_add(1, Ordering::SeqCst);
            let vk = kb.vkCode as u16;
            state::push_hook_event(HookEvent {
                seq,
                ts: util::now_str(),
                vk,
                scan: kb.scanCode as u16,
                flags: kb.flags,
                down: is_down,
                target: crate::mapping::name_for_vk(vk),
                phase: String::new(),
            });
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

fn hook_thread() {
    unsafe {
        let hmod = GetModuleHandleW(std::ptr::null());
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), hmod, 0);
        if hook.is_null() {
            util::append_text(
                Path::new(paths::ops_log()),
                &format!("[{}] hook install failed\n", util::now_str()),
            );
            return;
        }
        HOOK_TID.store(GetCurrentThreadId(), Ordering::SeqCst);
        HOOK_READY.store(true, Ordering::SeqCst);
        util::append_text(
            Path::new(paths::ops_log()),
            &format!("[{}] keyboard hook ready\n", util::now_str()),
        );
        SetTimer(std::ptr::null_mut(), 0, 250, None);
        let mut msg: MSG = std::mem::zeroed();
        loop {
            let r = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if r <= 0 {
                break;
            }
            if msg.message == WM_TIMER {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        KillTimer(std::ptr::null_mut(), 0);
        UnhookWindowsHookEx(hook);
        HOOK_READY.store(false, Ordering::SeqCst);
    }
}

pub fn start() {
    let _ = STARTED.get_or_init(|| {
        let _ = std::thread::Builder::new()
            .name("verify-kbd-hook".into())
            .spawn(hook_thread);
    });
}

pub fn stop() {
    let tid = HOOK_TID.swap(0, Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            PostThreadMessageW(tid, WM_QUIT, 0, 0);
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(150));
    HOOK_READY.store(false, Ordering::SeqCst);
}
