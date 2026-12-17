use serde::{Deserialize, Serialize};

#[cfg(windows)]
use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
#[cfg(windows)]
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    PROCESS_VM_READ,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
};

pub const HEAVY_PROCESS_MIN_RSS_MB: u64 = 80;

const PROTECTED_PROCESSES: &[&str] = &[
    "system",
    "idle",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "dwm.exe",
    "winlogon.exe",
    "fontdrvhost.exe",
    "explorer.exe",
    "conhost.exe",
    "sihost.exe",
    "taskhostw.exe",
    "ctfmon.exe",
    "searchindexer.exe",
    "msmpeng.exe",
    "securityhealthservice.exe",
    "audiodg.exe",
    "ollama.exe",
    "ollama_llama_server.exe",
    "raksaka.exe",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeavyProcessInfo {
    pub pid: u32,
    pub name: String,
    pub rss_mb: u64,
}

/// Returns true if `name` is a critical Windows OS, security, Ollama, or Raksaka process
/// that must never be advised for closure or terminated.
pub fn is_protected_process_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    PROTECTED_PROCESSES.contains(&lower.as_str())
}

/// Filters out protected processes & processes `< 80 MB`, sorts descending by `rss_mb`,
/// and truncates to `limit`.
pub fn sort_and_limit_processes(
    processes: Vec<HeavyProcessInfo>,
    limit: usize,
) -> Vec<HeavyProcessInfo> {
    let mut filtered: Vec<HeavyProcessInfo> = processes
        .into_iter()
        .filter(|p| p.rss_mb >= HEAVY_PROCESS_MIN_RSS_MB && !is_protected_process_name(&p.name))
        .collect();
    filtered.sort_by(|a, b| b.rss_mb.cmp(&a.rss_mb).then_with(|| a.pid.cmp(&b.pid)));
    filtered.truncate(limit);
    filtered
}

/// Scans running Windows processes and returns up to `limit` heavy user applications (`>= 80 MB`),
/// sorted descending by RSS, strictly excluding critical Windows OS, Ollama, and Raksaka processes.
pub fn scan_heavy_user_processes(limit: usize) -> Vec<HeavyProcessInfo> {
    #[cfg(windows)]
    {
        scan_heavy_user_processes_windows(limit)
    }
    #[cfg(not(windows))]
    {
        let _ = limit;
        Vec::new()
    }
}

#[cfg(windows)]
fn scan_heavy_user_processes_windows(limit: usize) -> Vec<HeavyProcessInfo> {
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };

    let mut found = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    if unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok() {
        loop {
            let pid = entry.th32ProcessID;
            if pid > 4 {
                let name_len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe_name = String::from_utf16_lossy(&entry.szExeFile[..name_len]);

                if !is_protected_process_name(&exe_name) {
                    if let Ok(handle) = unsafe {
                        OpenProcess(
                            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                            false,
                            pid,
                        )
                    } {
                        let mut pmc = PROCESS_MEMORY_COUNTERS_EX {
                            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                            ..Default::default()
                        };
                        if unsafe {
                            GetProcessMemoryInfo(
                                handle,
                                (&mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                                pmc.cb,
                            )
                        }
                        .is_ok()
                        {
                            let rss_mb = (pmc.WorkingSetSize as u64) / (1024 * 1024);
                            if rss_mb >= HEAVY_PROCESS_MIN_RSS_MB {
                                found.push(HeavyProcessInfo {
                                    pid,
                                    name: exe_name,
                                    rss_mb,
                                });
                            }
                        }
                        let _ = unsafe { CloseHandle(handle) };
                    }
                }
            }

            if unsafe { Process32NextW(snapshot, &mut entry) }.is_err() {
                break;
            }
        }
    }

    let _ = unsafe { CloseHandle(snapshot) };
    sort_and_limit_processes(found, limit)
}

#[cfg(windows)]
fn lookup_process_name_by_pid(target_pid: u32) -> Option<String> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?;
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    let mut result = None;
    if unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok() {
        loop {
            if entry.th32ProcessID == target_pid {
                let name_len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                result = Some(String::from_utf16_lossy(&entry.szExeFile[..name_len]));
                break;
            }
            if unsafe { Process32NextW(snapshot, &mut entry) }.is_err() {
                break;
            }
        }
    }
    let _ = unsafe { CloseHandle(snapshot) };
    result
}

#[cfg(windows)]
fn check_pid_safe_to_close(pid: u32) -> Result<(), String> {
    if pid <= 4 {
        return Err("Refused: cannot close Windows kernel/system PID".into());
    }
    if pid == std::process::id() {
        return Err("Refused: cannot close raksaka.exe itself".into());
    }
    if let Some(name) = lookup_process_name_by_pid(pid) {
        if is_protected_process_name(&name) {
            return Err(format!("Refused: '{name}' is a protected critical process"));
        }
    }
    Ok(())
}

/// Enumerates top-level windows belonging to `pid` and posts `WM_CLOSE`.
/// Refuses critical protected processes. Returns `Ok(true)` if at least one `WM_CLOSE` was posted.
pub fn close_process_gracefully(pid: u32) -> Result<bool, String> {
    #[cfg(windows)]
    {
        check_pid_safe_to_close(pid)?;

        struct EnumCtx {
            target_pid: u32,
            posted: bool,
        }

        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &mut *(lparam.0 as *mut EnumCtx);
            let mut win_pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
            if win_pid == ctx.target_pid && PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok()
            {
                ctx.posted = true;
            }
            BOOL(1)
        }

        let mut ctx = EnumCtx {
            target_pid: pid,
            posted: false,
        };
        let _ = unsafe { EnumWindows(Some(enum_cb), LPARAM((&mut ctx as *mut EnumCtx) as isize)) };
        Ok(ctx.posted)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Err("Not supported on non-Windows platforms".into())
    }
}

/// Force-terminates a user process by `pid` (only after explicit user confirmation).
/// Refuses critical protected processes.
pub fn force_terminate_process(pid: u32) -> Result<(), String> {
    #[cfg(windows)]
    {
        check_pid_safe_to_close(pid)?;

        let handle = unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) }
            .map_err(|e| format!("Failed to open process {pid}: {e}"))?;
        let res = unsafe { TerminateProcess(handle, 1) };
        let _ = unsafe { CloseHandle(handle) };
        res.map_err(|e| format!("Failed to terminate process {pid}: {e}"))
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Err("Not supported on non-Windows platforms".into())
    }
}
