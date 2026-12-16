use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Health alert state machine levels (PRD FR-07.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HealthLevel {
    Normal,
    Advisory,
    BreakRecommended,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HysteresisInput {
    pub temp_celsius: Option<f32>,
    pub throttling_detected: bool,
    pub ram_avail_mb: u64,
    pub pagefile_delta_mb: i64,
}

// PRD FR-07.2 calibrated thresholds for Ryzen 5 6600H + 13.7 GB usable RAM:
const ADVISORY_TEMP_MIN_C: f32 = 86.0;
const BREAK_TEMP_MIN_C: f32 = 93.0;
const RECOVERY_TEMP_MAX_C: f32 = 82.0;

const NORMAL_RAM_MIN_MB: u64 = 2048; // 2.0 GB
const ADVISORY_RAM_MAX_MB: u64 = 1843; // 1.8 GB
const BREAK_RAM_MAX_MB: u64 = 1024; // 1.0 GB
const RECOVERY_RAM_MIN_MB: u64 = 2253; // 2.2 GB

const ADVISORY_TEMP_SECS: u64 = 90;
const ADVISORY_RAM_SECS: u64 = 20;
const BREAK_TEMP_SECS: u64 = 45;
const BREAK_RAM_SECS: u64 = 15;
const RECOVERY_SECS: u64 = 30;

/// Non-aggressive hysteresis state machine preventing thermal/RAM alert spam.
#[derive(Debug)]
pub struct HysteresisEngine {
    level: HealthLevel,
    advisory_temp_since: Option<Instant>,
    advisory_ram_since: Option<Instant>,
    break_temp_since: Option<Instant>,
    break_ram_since: Option<Instant>,
    recovery_since: Option<Instant>,
}

impl Default for HysteresisEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl HysteresisEngine {
    pub fn new() -> Self {
        Self {
            level: HealthLevel::Normal,
            advisory_temp_since: None,
            advisory_ram_since: None,
            break_temp_since: None,
            break_ram_since: None,
            recovery_since: None,
        }
    }

    pub fn current_level(&self) -> HealthLevel {
        self.level
    }

    /// Evaluates a new hardware sample at `now` and returns the updated `HealthLevel`.
    pub fn update(&mut self, input: &HysteresisInput, now: Instant) -> HealthLevel {
        let is_break_temp = input
            .temp_celsius
            .map(|t| t >= BREAK_TEMP_MIN_C)
            .unwrap_or(false)
            || input.throttling_detected;
        let is_break_ram = input.ram_avail_mb < BREAK_RAM_MAX_MB && input.pagefile_delta_mb > 0;

        let is_advisory_temp = input
            .temp_celsius
            .map(|t| (ADVISORY_TEMP_MIN_C..BREAK_TEMP_MIN_C).contains(&t))
            .unwrap_or(false);
        let is_advisory_ram = input.ram_avail_mb < ADVISORY_RAM_MAX_MB;

        let break_temp_sustained =
            track_sustained(&mut self.break_temp_since, is_break_temp, now, BREAK_TEMP_SECS);
        let break_ram_sustained =
            track_sustained(&mut self.break_ram_since, is_break_ram, now, BREAK_RAM_SECS);

        let advisory_temp_sustained = track_sustained(
            &mut self.advisory_temp_since,
            is_advisory_temp || is_break_temp,
            now,
            ADVISORY_TEMP_SECS,
        );
        let advisory_ram_sustained = track_sustained(
            &mut self.advisory_ram_since,
            is_advisory_ram,
            now,
            ADVISORY_RAM_SECS,
        );

        let temp_recovered = input
            .temp_celsius
            .map(|t| t < RECOVERY_TEMP_MAX_C)
            .unwrap_or(!input.throttling_detected);
        let ram_recovered = input.ram_avail_mb >= RECOVERY_RAM_MIN_MB;
        let recovery_sustained = track_sustained(
            &mut self.recovery_since,
            temp_recovered && ram_recovered,
            now,
            RECOVERY_SECS,
        );

        // State transitions
        if break_temp_sustained || break_ram_sustained {
            self.level = HealthLevel::BreakRecommended;
            self.recovery_since = None;
        } else if self.level == HealthLevel::Normal {
            if advisory_temp_sustained || advisory_ram_sustained {
                self.level = HealthLevel::Advisory;
                self.recovery_since = None;
            } else {
                // Keep Normal if temp < 86C and RAM >= 2.0GB
                let _ = NORMAL_RAM_MIN_MB;
            }
        } else if recovery_sustained {
            self.level = HealthLevel::Normal;
        }

        self.level
    }
}

fn track_sustained(
    since: &mut Option<Instant>,
    condition_active: bool,
    now: Instant,
    required_secs: u64,
) -> bool {
    if condition_active {
        let start = *since.get_or_insert(now);
        now.saturating_duration_since(start) >= Duration::from_secs(required_secs)
    } else {
        *since = None;
        false
    }
}
