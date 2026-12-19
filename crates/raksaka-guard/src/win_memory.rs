use serde::{Deserialize, Serialize};

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, FILETIME};
#[cfg(windows)]
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
#[cfg(windows)]
use windows::Win32::System::Power::{CallNtPowerInformation, ProcessorInformation};
#[cfg(windows)]
use windows::Win32::System::ProcessStatus::{
    GetPerformanceInfo, GetProcessMemoryInfo, PERFORMANCE_INFORMATION, PROCESS_MEMORY_COUNTERS_EX,
};
#[cfg(windows)]
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, GetSystemInfo, GlobalMemoryStatusEx, RelationProcessorCore,
    MEMORYSTATUSEX, SYSTEM_INFO, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// Windows memory & process RSS snapshot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemorySnapshot {
    pub ram_used_mb: u64,
    pub ram_usable_mb: u64,
    pub ram_avail_mb: u64,
    pub commit_total_mb: u64,
    pub commit_limit_mb: u64,
    pub pagefile_delta_mb: i64,
    pub raksaka_rss_kb: u64,
    pub ollama_rss_mb: u64,
}

/// CPU utilization and clock speed snapshot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct CpuClockSnapshot {
    pub cpu_percent: f32,
    pub current_mhz: Option<u32>,
    pub max_mhz: Option<u32>,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessorPowerInformation {
    number: u32,
    max_mhz: u32,
    current_mhz: u32,
    mhz_limit: u32,
    max_idle_state: u32,
    current_idle_state: u32,
}

/// Stateful sampler for Windows memory, pagefile delta, process RSS, CPU%, and clock speed.
#[derive(Debug, Default)]
pub struct WinTelemetrySampler {
    prev_commit_mb: Option<u64>,
    prev_idle_ticks: u64,
    prev_kernel_ticks: u64,
    prev_user_ticks: u64,
    has_prev_cpu: bool,
}

impl WinTelemetrySampler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Samples physical RAM (`GlobalMemoryStatusEx`), commit charge (`GetPerformanceInfo`),
    /// `raksaka.exe` private working set, and `ollama.exe` / `ollama_llama_server.exe` RSS.
    pub fn sample_memory(&mut self) -> MemorySnapshot {
        #[cfg(windows)]
        {
            self.sample_memory_windows()
        }
        #[cfg(not(windows))]
        {
            MemorySnapshot::default()
        }
    }

    /// Samples CPU utilization % (`GetSystemTimes` delta) and processor MHz (`CallNtPowerInformation`).
    pub fn sample_cpu_and_clock(&mut self) -> CpuClockSnapshot {
        #[cfg(windows)]
        {
            self.sample_cpu_and_clock_windows()
        }
        #[cfg(not(windows))]
        {
            CpuClockSnapshot::default()
        }
    }

    #[cfg(windows)]
    fn sample_memory_windows(&mut self) -> MemorySnapshot {
        let mut snap = MemorySnapshot::default();

        // 1. GlobalMemoryStatusEx
        let mut mem_status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut mem_status) }.is_ok() {
            const MB: u64 = 1024 * 1024;
            snap.ram_usable_mb = mem_status.ullTotalPhys / MB;
            snap.ram_avail_mb = mem_status.ullAvailPhys / MB;
            snap.ram_used_mb = snap.ram_usable_mb.saturating_sub(snap.ram_avail_mb);
        }

        // 2. PERFORMANCE_INFORMATION (commit / pagefile delta)
        let mut perf = PERFORMANCE_INFORMATION {
            cb: std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32,
            ..Default::default()
        };
        if unsafe { GetPerformanceInfo(&mut perf, perf.cb) }.is_ok() {
            let page_size = perf.PageSize as u64;
            let commit_total_mb = (perf.CommitTotal as u64 * page_size) / (1024 * 1024);
            let commit_limit_mb = (perf.CommitLimit as u64 * page_size) / (1024 * 1024);
            snap.commit_total_mb = commit_total_mb;
            snap.commit_limit_mb = commit_limit_mb;
            snap.pagefile_delta_mb = match self.prev_commit_mb {
                Some(prev) => commit_total_mb as i64 - prev as i64,
                None => 0,
            };
            self.prev_commit_mb = Some(commit_total_mb);
        }

        // 3. GetProcessMemoryInfo for current process (raksaka.exe)
        let mut pmc = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let current_proc = unsafe { GetCurrentProcess() };
        if unsafe {
            GetProcessMemoryInfo(
                current_proc,
                (&mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                pmc.cb,
            )
        }
        .is_ok()
        {
            // PrivateUsage reflects private committed bytes; WorkingSetSize is total WS.
            // Use PrivateUsage when non-zero, falling back to WorkingSetSize.
            let private_bytes = if pmc.PrivateUsage > 0 {
                pmc.PrivateUsage
            } else {
                pmc.WorkingSetSize
            };
            snap.raksaka_rss_kb = (private_bytes as u64) / 1024;
        }

        // 4. Sum RSS of ollama.exe and ollama_llama_server.exe
        snap.ollama_rss_mb = sample_ollama_rss_mb();

        snap
    }

    #[cfg(windows)]
    fn sample_cpu_and_clock_windows(&mut self) -> CpuClockSnapshot {
        let mut cpu_percent = 0.0f32;
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();

        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_ok() {
            let idle_t = filetime_to_u64(idle);
            let kernel_t = filetime_to_u64(kernel);
            let user_t = filetime_to_u64(user);

            if self.has_prev_cpu {
                let d_idle = idle_t.saturating_sub(self.prev_idle_ticks);
                let d_kernel = kernel_t.saturating_sub(self.prev_kernel_ticks);
                let d_user = user_t.saturating_sub(self.prev_user_ticks);
                // Note: kernel time in GetSystemTimes includes idle time.
                let total = d_kernel.saturating_add(d_user);
                if total > 0 {
                    let busy = total.saturating_sub(d_idle);
                    cpu_percent = ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32;
                }
            }

            self.prev_idle_ticks = idle_t;
            self.prev_kernel_ticks = kernel_t;
            self.prev_user_ticks = user_t;
            self.has_prev_cpu = true;
        }

        let (current_mhz, max_mhz) = query_cpu_mhz();

        CpuClockSnapshot {
            cpu_percent,
            current_mhz,
            max_mhz,
        }
    }
}

/// Returns the number of physical CPU cores (excluding SMT/Hyper-Threading logical threads),
/// clamped to `2..=32` (so e.g. Ryzen 5 6600H 6C/12T returns `6`).
pub fn physical_core_count() -> u32 {
    #[cfg(windows)]
    {
        if let Some(cores) = query_physical_cores_windows() {
            return cores.clamp(2, 32);
        }
    }
    let logical = std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(4);
    (logical / 2).clamp(2, 32)
}

#[cfg(windows)]
fn query_physical_cores_windows() -> Option<u32> {
    let mut len: u32 = 0;
    // First call retrieves the required buffer size in bytes.
    let _ = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len) };
    if len == 0 {
        return None;
    }

    let mut buf = vec![0u8; len as usize];
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            Some(buf.as_mut_ptr().cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()),
            &mut len,
        )
    };
    if ok.is_err() {
        return None;
    }

    let mut cores: u32 = 0;
    let mut offset: usize = 0;
    let total = len as usize;
    while offset + 8 <= total {
        let relationship = i32::from_le_bytes(buf[offset..offset + 4].try_into().ok()?);
        let size = u32::from_le_bytes(buf[offset + 4..offset + 8].try_into().ok()?) as usize;
        if size < 8 || offset + size > total {
            break;
        }
        if relationship == RelationProcessorCore.0 {
            cores += 1;
        }
        offset = offset.saturating_add(size);
    }

    if cores > 0 {
        Some(cores)
    } else {
        None
    }
}

#[cfg(windows)]
fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

#[cfg(windows)]
fn query_cpu_mhz() -> (Option<u32>, Option<u32>) {
    let mut sys_info = SYSTEM_INFO::default();
    unsafe { GetSystemInfo(&mut sys_info) };
    let num_cpus = (sys_info.dwNumberOfProcessors as usize).max(1);
    let mut buf = vec![ProcessorPowerInformation::default(); num_cpus];
    let buf_size = (buf.len() * std::mem::size_of::<ProcessorPowerInformation>()) as u32;

    let status = unsafe {
        CallNtPowerInformation(
            ProcessorInformation,
            None,
            0,
            Some(buf.as_mut_ptr().cast()),
            buf_size,
        )
    };
    if status.0 == 0 && !buf.is_empty() {
        let sum_cur: u64 = buf.iter().map(|p| p.current_mhz as u64).sum();
        let max_mhz = buf.iter().map(|p| p.max_mhz).max().unwrap_or(0);
        let avg_cur = (sum_cur / buf.len() as u64) as u32;
        (
            if avg_cur > 0 { Some(avg_cur) } else { None },
            if max_mhz > 0 { Some(max_mhz) } else { None },
        )
    } else {
        (None, None)
    }
}

#[cfg(windows)]
fn sample_ollama_rss_mb() -> u64 {
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return 0;
    };

    let mut total_bytes: u64 = 0;
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    if unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok() {
        loop {
            let name_len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let exe_name = String::from_utf16_lossy(&entry.szExeFile[..name_len]);
            let lower = exe_name.to_ascii_lowercase();

            if lower == "ollama.exe" || lower == "ollama_llama_server.exe" {
                if let Ok(proc_handle) =
                    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, entry.th32ProcessID) }
                {
                    let mut pmc = PROCESS_MEMORY_COUNTERS_EX {
                        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                        ..Default::default()
                    };
                    if unsafe {
                        GetProcessMemoryInfo(
                            proc_handle,
                            (&mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                            pmc.cb,
                        )
                    }
                    .is_ok()
                    {
                        total_bytes = total_bytes.saturating_add(pmc.WorkingSetSize as u64);
                    }
                    let _ = unsafe { CloseHandle(proc_handle) };
                }
            }

            if unsafe { Process32NextW(snapshot, &mut entry) }.is_err() {
                break;
            }
        }
    }

    let _ = unsafe { CloseHandle(snapshot) };
    total_bytes / (1024 * 1024)
}
