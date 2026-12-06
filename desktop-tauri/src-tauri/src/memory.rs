//! Real Windows & WebView2 memory management for Wavly Desktop.
//! Keeps the 100% original Wavly React/Glass UI intact while:
//! 1. Putting WebView2 into official Microsoft `COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW` mode
//!    via `ICoreWebView2_19::SetMemoryUsageTargetLevel`.
//! 2. Disabling unused WebView2 chrome/features via `ICoreWebView2Settings`.
//! 3. Trimming stale cold Working Set pages of `wavly-desktop.exe` and its own child
//!    `msedgewebview2.exe` process tree via `SetProcessWorkingSetSize` when settling,
//!    unfocusing, or idling — zero polling CPU overhead.

use tauri::WebviewWindow;

#[cfg(windows)]
mod win_mem {
    use super::*;
    use std::collections::{HashMap, HashSet, VecDeque};
    use std::mem::size_of;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    };
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Memory::{
        SetProcessWorkingSetSizeEx, SETPROCESSWORKINGSETSIZEEX_FLAGS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
    };
    use windows_core::Interface;

    /// Applies official WebView2 low-memory target level and trims unused UI features.
    pub fn apply_webview_low_memory(window: &WebviewWindow) {
        let _ = window.with_webview(|wv| unsafe {
            let Ok(core) = wv.controller().CoreWebView2() else {
                return;
            };
            if let Ok(settings) = core.Settings() {
                let _ = settings.SetIsStatusBarEnabled(false);
                let _ = settings.SetIsBuiltInErrorPageEnabled(false);
                #[cfg(not(debug_assertions))]
                {
                    let _ = settings.SetAreDevToolsEnabled(false);
                }
            }
            if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                let _ = core19.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
            }
        });
    }

    /// Collects the PID of this Wavly process plus all descendant child processes
    /// (specifically this app's own `msedgewebview2.exe` subtree — never touching other apps).
    fn collect_descendant_pids(root_pid: u32) -> Vec<u32> {
        let mut children_map: HashMap<u32, Vec<u32>> = HashMap::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return vec![root_pid];
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    children_map
                        .entry(entry.th32ParentProcessID)
                        .or_default()
                        .push(entry.th32ProcessID);
                    if Process32NextW(snap, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }

        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();
        let mut out = Vec::new();
        visited.insert(root_pid);
        queue.push_back(root_pid);

        while let Some(pid) = queue.pop_front() {
            out.push(pid);
            if let Some(kids) = children_map.get(&pid) {
                for &kid in kids {
                    if visited.insert(kid) {
                        queue.push_back(kid);
                    }
                }
            }
        }
        out
    }

    /// Releases cold, unused working set pages for Wavly and its WebView2 child tree back to Windows.
    pub fn trim_process_tree() {
        let self_pid = std::process::id();
        let pids = collect_descendant_pids(self_pid);
        for pid in pids {
            unsafe {
                if let Ok(handle) = OpenProcess(
                    PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION,
                    false,
                    pid,
                ) {
                    let _ = SetProcessWorkingSetSizeEx(
                        handle,
                        usize::MAX,
                        usize::MAX,
                        SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
                    );
                    let _ = CloseHandle(handle);
                }
            }
        }
    }
}

pub fn apply_webview_low_memory(window: &WebviewWindow) {
    #[cfg(windows)]
    win_mem::apply_webview_low_memory(window);
    #[cfg(not(windows))]
    let _ = window;
}

pub fn trim_process_tree() {
    #[cfg(windows)]
    win_mem::trim_process_tree();
}
