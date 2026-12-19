use raksaka_core::events::{HealthLevel, TempSource};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HDC;

use crate::app_state::{AppState, HitAction, HitTarget, LogFilter};
use crate::theme::{colors, ThemeResources};
use crate::widgets::charts::{draw_btop_segmented_bar, draw_sparkline};
use crate::widgets::status_strip::HEADER_TOTAL_HEIGHT;
use crate::widgets::{
    color_for_health, draw_brutalist_card, draw_button, draw_disabled_button, draw_text_line,
    measure_button_width,
};

pub fn draw_monitor_tab(
    hdc: HDC,
    width: i32,
    height: i32,
    state: &AppState,
    theme: &ThemeResources,
    hits: &mut Vec<HitTarget>,
) {
    let pad = 14;
    let mut y = HEADER_TOTAL_HEIGHT + 10;

    // 1. Hardware Guardian Notification Banner
    let banner_h = 48;
    let banner_rect = RECT {
        left: pad,
        top: y,
        right: width - pad,
        bottom: y + banner_h,
    };
    let (guard_border, guard_title, guard_desc) = if state.hardware.is_llm_busy {
        let delta_mb = state.hardware.ram_used_mb.saturating_sub(state.hardware.baseline_ram_mb);
        let delta_str = if delta_mb >= 1024 {
            format!("+{:.2} GB", delta_mb as f64 / 1024.0)
        } else {
            format!("+{delta_mb} MB")
        };
        (
            theme.brush_blue,
            format!("{} LIVE — LLM Sedang Bekerja", state.spinner_char()),
            format!(
                "Inferensi aktif · Delta RAM: {delta_str} dari baseline · Speed: {:.1} t/s · Ctx: {}/{}",
                state.hardware.tokens_per_sec, state.hardware.ctx_used, state.hardware.ctx_limit
            ),
        )
    } else {
        match state.hardware.health_level {
            HealthLevel::Normal => (
                theme.brush_green,
                "● HARDWARE GUARDIAN: NORMAL".to_string(),
                "Suhu & RAM dalam batas aman. Sistem siap beban coding lokal.".to_string(),
            ),
            HealthLevel::Advisory => (
                theme.brush_yellow,
                "● HARDWARE GUARDIAN: ADVISORY".to_string(),
                state.health_alert.as_ref().map_or_else(
                    || "Beban thermal/RAM meningkat. Pertimbangkan jeda singkat.".to_string(),
                    |a| a.message.clone(),
                ),
            ),
            HealthLevel::BreakRecommended => (
                theme.brush_red,
                "● HARDWARE GUARDIAN: BREAK RECOMMENDED".to_string(),
                state.health_alert.as_ref().map_or_else(
                    || "Thermal/RAM kritis! Klik [Pause & Break] atau [Unload Model].".to_string(),
                    |a| a.message.clone(),
                ),
            ),
        }
    };
    draw_brutalist_card(hdc, &banner_rect, theme.brush_card, guard_border, 1, 0, theme);

    let pause_lbl = "⏸ Pause & Break";
    let pause_w = measure_button_width(hdc, theme.font_ui_small, pause_lbl, 10);
    let unload_lbl = "🧊 Unload Model";
    let unload_w = measure_button_width(hdc, theme.font_ui_small, unload_lbl, 10);

    let text_right = banner_rect.right - pause_w - unload_w - 30;
    let title_color = if state.hardware.is_llm_busy {
        colors::ACCENT_BLUE
    } else {
        color_for_health(state.hardware.health_level)
    };
    draw_text_line(
        hdc,
        &RECT {
            left: banner_rect.left + 12,
            top: banner_rect.top + 3,
            right: text_right,
            bottom: banner_rect.top + 25,
        },
        &guard_title,
        theme.font_ui_bold,
        title_color,
        false,
    );
    draw_text_line(
        hdc,
        &RECT {
            left: banner_rect.left + 12,
            top: banner_rect.top + 25,
            right: text_right,
            bottom: banner_rect.bottom - 3,
        },
        &guard_desc,
        theme.font_ui_small,
        colors::TEXT_SECONDARY,
        false,
    );

    let pause_rect = RECT {
        left: banner_rect.right - unload_w - pause_w - 20,
        top: banner_rect.top + 9,
        right: banner_rect.right - unload_w - 20,
        bottom: banner_rect.bottom - 9,
    };
    if matches!(
        state.lifecycle,
        raksaka_core::events::AgentLifecycleState::Idle
            | raksaka_core::events::AgentLifecycleState::PausedForBreak
    ) {
        draw_disabled_button(hdc, pause_rect, pause_lbl, theme);
    } else {
        draw_button(
            hdc,
            pause_rect,
            pause_lbl,
            theme.brush_amber_bg,
            theme.brush_amber_border,
            colors::ACCENT_YELLOW,
            theme,
            HitAction::PauseBreak,
            state.hovered_action.as_ref(),
            hits,
        );
    }
    draw_button(
        hdc,
        RECT {
            left: banner_rect.right - unload_w - 10,
            top: banner_rect.top + 9,
            right: banner_rect.right - 10,
            bottom: banner_rect.bottom - 9,
        },
        unload_lbl,
        theme.brush_rose_bg,
        theme.brush_rose_border,
        colors::ACCENT_RED,
        theme,
        HitAction::UnloadModel,
        state.hovered_action.as_ref(),
        hits,
    );
    y += banner_h + 10;

    // 2. Middle Split: Left = 6 btop Segmented Bars, Right = Dual Sparkline Graphs
    let split_w = width - pad * 2;
    let left_w = (split_w * 52 / 100).max(280);
    let right_x = pad + left_w + 12;
    let right_w = (width - pad - right_x).max(220);

    let bar_h = 38;
    let bar_gap = 6;
    let hw = &state.hardware;

    let ram_ratio = hw.ram_used_mb as f32 / hw.ram_usable_mb.max(1) as f32;
    let swap_ratio = (hw.pagefile_delta_mb.max(0) as f32 / 4096.0).clamp(0.0, 1.0);
    let temp_val = hw.temp_celsius.unwrap_or(0.0);
    let temp_ratio = (temp_val / 100.0).clamp(0.0, 1.0);
    let temp_src = match hw.temp_source {
        TempSource::WmiAcpi => "Sensor °C",
        TempSource::LibreHardwareMonitor => "LHM °C",
        TempSource::LoadClockProxy => "Est. Load",
    };
    let ctx_ratio = hw.ctx_used as f32 / hw.ctx_limit.max(1) as f32;
    let app_mb = hw.raksaka_rss_kb as f32 / 1024.0;
    let app_ratio = (app_mb / 15.0).clamp(0.0, 1.0);

    let bars = [
        ("CPU LOAD", format!("{:.1}%", hw.cpu_percent), hw.cpu_percent / 100.0),
        (
            "SYSTEM RAM",
            format!("{:.1} / {:.1} GB", hw.ram_used_mb as f64 / 1024.0, hw.ram_usable_mb as f64 / 1024.0),
            ram_ratio,
        ),
        (
            "SWAP / PAGEFILE",
            format!("{:+} MB delta", hw.pagefile_delta_mb),
            swap_ratio,
        ),
        (
            "THERMAL",
            format!("{temp_val:.1}°C ({temp_src})"),
            temp_ratio,
        ),
        (
            "CONTEXT WINDOW",
            format!("{} / {} tok", hw.ctx_used, hw.ctx_limit),
            ctx_ratio,
        ),
        (
            "RAKSAKA APP RAM",
            format!("{app_mb:.2} / 15.0 MB"),
            app_ratio,
        ),
    ];

    for (i, (lbl, val, ratio)) in bars.iter().enumerate() {
        let by = y + (i as i32) * (bar_h + bar_gap);
        draw_btop_segmented_bar(
            hdc,
            RECT {
                left: pad,
                top: by,
                right: pad + left_w,
                bottom: by + bar_h,
            },
            lbl,
            val,
            *ratio,
            theme,
        );
    }

    let left_total_h = (bars.len() as i32) * (bar_h + bar_gap) - bar_gap;
    let badge_h = 30;
    let chart_h = ((left_total_h - badge_h - 14) / 2).max(76);

    let ram_samples: Vec<f32> = state
        .telemetry_history
        .iter()
        .map(|s| (s.ram_used_mb as f32 / s.ram_usable_mb.max(1) as f32) * 100.0)
        .collect();
    let cpu_samples: Vec<f32> = state
        .telemetry_history
        .iter()
        .map(|s| s.temp_celsius.unwrap_or(s.cpu_percent))
        .collect();

    draw_sparkline(
        hdc,
        RECT {
            left: right_x,
            top: y,
            right: right_x + right_w,
            bottom: y + chart_h,
        },
        "RAM % (6m Ring)",
        &format!("{:.1}%", ram_ratio * 100.0),
        &ram_samples,
        100.0,
        theme.pen_green,
        theme,
    );

    draw_sparkline(
        hdc,
        RECT {
            left: right_x,
            top: y + chart_h + 8,
            right: right_x + right_w,
            bottom: y + chart_h * 2 + 8,
        },
        "CPU / Thermal (6m Ring)",
        &format!("{temp_val:.0}°C · {:.0}%", hw.cpu_percent),
        &cpu_samples,
        100.0,
        theme.pen_yellow,
        theme,
    );

    let badge_y = y + chart_h * 2 + 14;
    let half_rw = (right_w - 8) / 2;
    let rss_rect = RECT {
        left: right_x,
        top: badge_y,
        right: right_x + half_rw,
        bottom: badge_y + badge_h,
    };
    draw_brutalist_card(hdc, &rss_rect, theme.brush_card, theme.brush_sky_border, 1, 0, theme);
    draw_text_line(
        hdc,
        &RECT { left: rss_rect.left + 8, top: rss_rect.top, right: rss_rect.right - 6, bottom: rss_rect.bottom },
        &format!("OLLAMA RSS: {} MB", hw.ollama_rss_mb),
        theme.font_code,
        colors::INLINE_CODE,
        true,
    );

    let tps_rect = RECT {
        left: right_x + half_rw + 8,
        top: badge_y,
        right: right_x + right_w,
        bottom: badge_y + badge_h,
    };
    draw_brutalist_card(hdc, &tps_rect, theme.brush_card, theme.brush_mint_border, 1, 0, theme);
    draw_text_line(
        hdc,
        &RECT { left: tps_rect.left + 8, top: tps_rect.top, right: tps_rect.right - 6, bottom: tps_rect.bottom },
        &format!("SPEED: {:.1} t/s", hw.tokens_per_sec),
        theme.font_code,
        colors::ACCENT_GREEN,
        true,
    );

    // 3. Bottom: Live Diagnostics Log Feed with Filter Pills & Clear Logs
    let log_top = y + left_total_h + 12;
    let log_rect = RECT {
        left: pad,
        top: log_top,
        right: width - pad,
        bottom: (height - 12).max(log_top + 80),
    };
    draw_brutalist_card(hdc, &log_rect, theme.brush_code, theme.brush_border, 1, 0, theme);

    let filters = [
        (LogFilter::All, "All"),
        (LogFilter::WarnAlert, "Warn/Alert"),
        (LogFilter::Vision, "Vision"),
        (LogFilter::Guard, "Guard"),
        (LogFilter::Audit, "Audit"),
    ];
    let mut fx = log_rect.left + 10;
    let fy = log_rect.top + 6;
    for (f, lbl) in filters {
        let fw = measure_button_width(hdc, theme.font_ui_small, lbl, 10);
        let active = state.log_filter == f;
        draw_button(
            hdc,
            RECT { left: fx, top: fy, right: fx + fw, bottom: fy + 24 },
            lbl,
            if active { theme.brush_sky_bg } else { theme.brush_button },
            if active { theme.brush_sky_border } else { theme.brush_border },
            if active { colors::ACCENT_BLUE } else { colors::TEXT_SECONDARY },
            theme,
            HitAction::SetLogFilter(f),
            state.hovered_action.as_ref(),
            hits,
        );
        fx += fw + 6;
    }

    let clr_lbl = "Clear Logs";
    let clr_w = measure_button_width(hdc, theme.font_ui_small, clr_lbl, 10);
    let clr_rect = RECT {
        left: log_rect.right - clr_w - 10,
        top: fy,
        right: log_rect.right - 10,
        bottom: fy + 24,
    };
    if state.logs.is_empty() {
        draw_disabled_button(hdc, clr_rect, clr_lbl, theme);
    } else {
        draw_button(
            hdc,
            clr_rect,
            clr_lbl,
            theme.brush_card,
            theme.brush_border,
            colors::ACCENT_RED,
            theme,
            HitAction::ClearLogs,
            state.hovered_action.as_ref(),
            hits,
        );
    }

    let mut ly = log_rect.top + 36;
    let row_h = 22;
    for entry in state.logs.iter().rev().filter(|e| state.log_filter.matches(e)) {
        if ly + row_h > log_rect.bottom - 6 {
            break;
        }
        let color = match entry.level.as_str() {
            "ERROR" | "ALERT" => colors::ACCENT_RED,
            "WARN" => colors::ACCENT_YELLOW,
            _ => colors::TEXT_SECONDARY,
        };
        let line = format!(
            "[{}][{}][{}] {}",
            entry.timestamp, entry.level, entry.tag, entry.message
        );
        draw_text_line(
            hdc,
            &RECT {
                left: log_rect.left + 10,
                top: ly,
                right: log_rect.right - 10,
                bottom: ly + row_h,
            },
            &line,
            theme.font_code,
            color,
            false,
        );
        ly += row_h;
    }
}
