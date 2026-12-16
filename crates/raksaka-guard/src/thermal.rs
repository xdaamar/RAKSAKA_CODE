use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::win_memory::CpuClockSnapshot;

/// Source of the thermal reading (FR-07.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TempSource {
    WmiAcpi,
    LibreHardwareMonitor,
    LoadClockProxy,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThermalReading {
    pub temp_celsius: Option<f32>,
    pub source: TempSource,
    pub throttling_detected: bool,
}

/// Evaluates Tier-3 Load+Clock throttling proxy cleanly without fabricating a °C value.
pub fn evaluate_load_clock_proxy(cpu: &CpuClockSnapshot) -> ThermalReading {
    let clock_drop = match (cpu.current_mhz, cpu.max_mhz) {
        (Some(cur), Some(max)) if max > 0 => (cur as f32) < (max as f32 * 0.85),
        _ => false,
    };
    let throttling_detected = cpu.cpu_percent > 85.0 && clock_drop;
    ThermalReading {
        temp_celsius: None,
        source: TempSource::LoadClockProxy,
        throttling_detected,
    }
}

/// 3-Tier Thermal Sensor:
/// 1. WMI `root\wmi` -> `MSAcpi_ThermalZoneTemperature`
/// 2. Optional LibreHardwareMonitor local HTTP (`127.0.0.1:8085/data.json`)
/// 3. Honest `LoadClockProxy` fallback
pub struct ThermalSensor {
    lhm_addr: SocketAddr,
}

impl Default for ThermalSensor {
    fn default() -> Self {
        Self {
            lhm_addr: SocketAddr::from(([127, 0, 0, 1], 8085)),
        }
    }
}

impl ThermalSensor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sample(&self, cpu: &CpuClockSnapshot) -> ThermalReading {
        if let Some(temp_c) = query_wmi_acpi_temp_c() {
            return ThermalReading {
                temp_celsius: Some(temp_c),
                source: TempSource::WmiAcpi,
                throttling_detected: temp_c >= 93.0,
            };
        }

        if let Some(temp_c) = query_lhm_http_temp_c(self.lhm_addr) {
            return ThermalReading {
                temp_celsius: Some(temp_c),
                source: TempSource::LibreHardwareMonitor,
                throttling_detected: temp_c >= 93.0,
            };
        }

        evaluate_load_clock_proxy(cpu)
    }
}

/// Converts WMI `MSAcpi_ThermalZoneTemperature` (tenths of Kelvin) to Celsius.
pub fn tenths_kelvin_to_celsius(raw: u32) -> Option<f32> {
    let c = (raw as f32 / 10.0) - 273.15;
    if (0.0..=125.0).contains(&c) {
        Some(c)
    } else {
        None
    }
}

#[cfg(windows)]
struct ComInitGuard {
    should_uninit: bool,
}

#[cfg(windows)]
impl ComInitGuard {
    fn new_multithreaded() -> Self {
        use windows::Win32::Foundation::{S_FALSE, S_OK};
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            should_uninit: hr == S_OK || hr == S_FALSE,
        }
    }
}

#[cfg(windows)]
impl Drop for ComInitGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }
}

#[cfg(windows)]
fn query_wmi_acpi_temp_c() -> Option<f32> {
    use windows::core::{BSTR, VARIANT};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, EOAC_NONE,
        RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
    };
    const RPC_C_AUTHN_WINNT: u32 = 10;
    const RPC_C_AUTHZ_NONE: u32 = 0;
    use windows::Win32::System::Wmi::{
        IWbemLocator, WbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY,
        WBEM_INFINITE,
    };

    let _com_guard = ComInitGuard::new_multithreaded();

    unsafe {

        let locator: IWbemLocator =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let services = locator
            .ConnectServer(
                &BSTR::from("ROOT\\WMI"),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )
            .ok()?;

        let _ = CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        );

        let enumerator = services
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from("SELECT CurrentTemperature FROM MSAcpi_ThermalZoneTemperature"),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .ok()?;

        let mut objs = [None; 1];
        let mut returned = 0u32;
        let hr = enumerator.Next(WBEM_INFINITE, &mut objs, &mut returned);
        if hr.is_ok() && returned > 0 {
            if let Some(obj) = objs[0].take() {
                let mut val = VARIANT::default();
                if obj
                    .Get(&BSTR::from("CurrentTemperature"), 0, &mut val, None, None)
                    .is_ok()
                {
                    if let Ok(raw) = u32::try_from(&val) {
                        return tenths_kelvin_to_celsius(raw);
                    }
                }
            }
        }
        None
    }
}

#[cfg(not(windows))]
fn query_wmi_acpi_temp_c() -> Option<f32> {
    None
}

fn query_lhm_http_temp_c(addr: SocketAddr) -> Option<f32> {
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(50)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(80)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(50)));

    stream
        .write_all(b"GET /data.json HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .ok()?;

    let mut buf = Vec::with_capacity(8192);
    stream.read_to_end(&mut buf).ok()?;
    let raw = String::from_utf8_lossy(&buf);
    let body = raw.split("\r\n\r\n").nth(1)?;
    parse_lhm_cpu_temp_from_json(body)
}

/// Extracts the highest plausible CPU temperature from LibreHardwareMonitor `data.json`.
pub fn parse_lhm_cpu_temp_from_json(json_str: &str) -> Option<f32> {
    let v: serde_json::Value = serde_json::from_str(json_str).ok()?;
    let mut best: Option<f32> = None;
    collect_lhm_temps(&v, false, &mut best);
    best
}

fn collect_lhm_temps(node: &serde_json::Value, in_cpu_branch: bool, best: &mut Option<f32>) {
    let text = node.get("Text").and_then(|t| t.as_str()).unwrap_or("");
    let lower = text.to_ascii_lowercase();
    let is_cpu = in_cpu_branch
        || lower.contains("ryzen")
        || lower.contains("intel")
        || lower.contains("cpu")
        || lower.contains("tctl")
        || lower.contains("package");

    if is_cpu {
        if let Some(val_str) = node.get("Value").and_then(|v| v.as_str()) {
            // LHM formats values like "74.5 °C" or "74,5 °C"
            if val_str.contains("°C") || lower.contains("temp") || lower.contains("tctl") {
                if let Some(num_token) = val_str.split_whitespace().next() {
                    let normalized = num_token.replace(',', ".");
                    if let Ok(temp) = normalized.parse::<f32>() {
                        if (15.0..=125.0).contains(&temp) {
                            *best = Some(match *best {
                                Some(prev) => prev.max(temp),
                                None => temp,
                            });
                        }
                    }
                }
            }
        }
    }

    if let Some(children) = node.get("Children").and_then(|c| c.as_array()) {
        for child in children {
            collect_lhm_temps(child, is_cpu, best);
        }
    }
}
