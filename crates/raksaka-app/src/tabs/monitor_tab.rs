use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HDC;

use crate::app_state::AppState;
use crate::theme::{colors, ThemeResources};
use crate::widgets::charts::draw_sparkline;
use crate::widgets::status_strip::HEADER_TOTAL_HEIGHT;
use crate::widgets::{draw_card, draw_text_line};

pub fn draw_monitor_tab(hdc: HDC, width: i32, height: i32, state: &AppState, theme: &ThemeResources) {
    let top_y = HEADER_TOTAL_HEIGHT + 12;
    let pad = 14;
    let col_w = ((width - pad * 4) / 3).max(160);
    let chart_h = 110;

    let ram_samples: Vec<f32> = state
        .telemetry_history
        .iter()
        .map(|s| s.ram_used_mb as f32)
        .collect();
    let cpu_samples: Vec<f32> = state
        .telemetry_history
        .iter()
        .map(|s| s.cpu_percent)
        .collect();
    let tps_samples: Vec<f32> = state
        .telemetry_history
        .iter()
        .map(|s| s.tokens_per_sec)
        .collect();

    draw_sparkline(
        hdc,
        RECT { left: pad, top: top_y, right: pad + col_w, bottom: top_y + chart_h },
        "RAM Terpakai",
        &format!("{:.1} GB", state.hardware.ram_used_mb as f64 / 1024.0),
        &ram_samples,
        state.hardware.ram_usable_mb.max(1) as f32,
        theme.pen_green,
        theme,
    );

    draw_sparkline(
        hdc,
        RECT {
            left: pad * 2 + col_w,
            top: top_y,
            right: pad * 2 + col_w * 2,
            bottom: top_y + chart_h,
        },
        "CPU Load",
        &format!("{:.1}%", state.hardware.cpu_percent),
        &cpu_samples,
        100.0,
        theme.pen_yellow,
        theme,
    );

    draw_sparkline(
        hdc,
        RECT {
            left: pad * 3 + col_w * 2,
            top: top_y,
            right: width - pad,
            bottom: top_y + chart_h,
        },
        "Kecepatan LLM",
        &format!("{:.1} t/s", state.hardware.tokens_per_sec),
        &tps_samples,
        60.0,
        theme.pen_blue,
        theme,
    );

    // Structured Diagnostics Logs (max 500 in ring buffer)
    let log_top = top_y + chart_h + 14;
    let log_rect = RECT {
        left: pad,
        top: log_top,
        right: width - pad,
        bottom: (height - 14).max(log_top + 80),
    };
    draw_card(hdc, &log_rect, theme.brush_code, theme.brush_border);

    draw_text_line(
        hdc,
        &RECT {
            left: log_rect.left + 10,
            top: log_rect.top + 6,
            right: log_rect.right - 10,
            bottom: log_rect.top + 26,
        },
        &format!(
            "Structured Diagnostics Log ({}/500 entri ring-buffer)",
            state.logs.len()
        ),
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
        false,
    );

    let mut ly = log_rect.top + 30;
    let row_h = 18;
    for entry in state.logs.iter().rev() {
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
