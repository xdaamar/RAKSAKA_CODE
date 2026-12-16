//! Windows 11 hardware guardian, thermal hysteresis, memory telemetry, and orphan reaper.

pub mod hysteresis;
pub mod orphan_reaper;
pub mod thermal;
pub mod win_memory;

pub use hysteresis::{HealthLevel, HysteresisEngine, HysteresisInput};
pub use orphan_reaper::{reap_agent_browser, reap_agent_browser_with_bin, ReapResult};
pub use thermal::{
    evaluate_load_clock_proxy, parse_lhm_cpu_temp_from_json, tenths_kelvin_to_celsius, TempSource,
    ThermalReading, ThermalSensor,
};
pub use win_memory::{CpuClockSnapshot, MemorySnapshot, WinTelemetrySampler};

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn windows_memory_sampler_reads_real_system_metrics() {
        let mut sampler = WinTelemetrySampler::new();
        let mem = sampler.sample_memory();
        assert!(mem.ram_usable_mb > 0, "expected usable RAM > 0 MB");
        assert!(mem.raksaka_rss_kb > 0, "expected current process RSS > 0 KB");
        assert_eq!(mem.pagefile_delta_mb, 0, "first sample delta should be 0");

        let _cpu = sampler.sample_cpu_and_clock();
    }

    #[test]
    fn thermal_tiers_parse_and_proxy_honestly() {
        // Tier 1 conversion: 3482 tenths of Kelvin = 348.2 K = 75.05 C
        let c = tenths_kelvin_to_celsius(3482).expect("valid temp");
        assert!((c - 75.05).abs() < 0.1);
        assert!(tenths_kelvin_to_celsius(5000).is_none());

        // Tier 2 LibreHardwareMonitor JSON parsing
        let lhm_json = r#"{
            "Text": "AMD Ryzen 5 6600H",
            "Children": [
                {
                    "Text": "Temperatures",
                    "Children": [
                        { "Text": "Core (Tctl/Tdie)", "Value": "81.4 °C" }
                    ]
                }
            ]
        }"#;
        let lhm_c = parse_lhm_cpu_temp_from_json(lhm_json).expect("lhm temp");
        assert!((lhm_c - 81.4).abs() < 0.05);

        // Tier 3 LoadClockProxy never fabricates °C
        let proxy = evaluate_load_clock_proxy(&CpuClockSnapshot {
            cpu_percent: 92.0,
            current_mhz: Some(2100),
            max_mhz: Some(3300),
        });
        assert_eq!(proxy.source, TempSource::LoadClockProxy);
        assert!(proxy.temp_celsius.is_none());
        assert!(proxy.throttling_detected);
    }

    #[test]
    fn hysteresis_state_machine_respects_sustained_windows_and_recovery() {
        let mut engine = HysteresisEngine::new();
        let t0 = Instant::now();

        // Brief spike at 88C for 30s should stay Normal (< 90s)
        let spike = HysteresisInput {
            temp_celsius: Some(88.0),
            throttling_detected: false,
            ram_avail_mb: 4096,
            pagefile_delta_mb: 0,
        };
        assert_eq!(engine.update(&spike, t0), HealthLevel::Normal);
        assert_eq!(
            engine.update(&spike, t0 + Duration::from_secs(30)),
            HealthLevel::Normal
        );

        // Sustained 88C for >= 90s triggers Advisory
        assert_eq!(
            engine.update(&spike, t0 + Duration::from_secs(90)),
            HealthLevel::Advisory
        );

        // Drop to 80C + 2.5GB RAM for 10s stays Advisory (recovery needs 30s)
        let cool = HysteresisInput {
            temp_celsius: Some(80.0),
            throttling_detected: false,
            ram_avail_mb: 2560,
            pagefile_delta_mb: 0,
        };
        assert_eq!(
            engine.update(&cool, t0 + Duration::from_secs(100)),
            HealthLevel::Advisory
        );
        assert_eq!(
            engine.update(&cool, t0 + Duration::from_secs(130)),
            HealthLevel::Normal
        );

        // RAM < 1.0 GB + swap thrash for >= 15s triggers BreakRecommended
        let ram_crit = HysteresisInput {
            temp_celsius: Some(78.0),
            throttling_detected: false,
            ram_avail_mb: 900,
            pagefile_delta_mb: 128,
        };
        assert_eq!(
            engine.update(&ram_crit, t0 + Duration::from_secs(140)),
            HealthLevel::Normal
        );
        assert_eq!(
            engine.update(&ram_crit, t0 + Duration::from_secs(155)),
            HealthLevel::BreakRecommended
        );
    }

    #[test]
    fn orphan_reaper_handles_missing_binary_gracefully() {
        let res = reap_agent_browser_with_bin("nonexistent-agent-browser-binary-xyz");
        assert!(!res.command_invoked);
        assert!(res.exited_cleanly);
    }
}
