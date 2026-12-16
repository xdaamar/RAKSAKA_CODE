use raksaka_core::events::{HealthLevel, TempSource};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HDC;

use crate::app_state::{ActiveTab, AppState, HitAction, HitTarget};
use crate::theme::{colors, ThemeResources};
use crate::widgets::{color_for_health, draw_card, draw_text_line, fill_rect};

pub const STATUS_STRIP_HEIGHT: i32 = 34;
pub const TAB_BAR_HEIGHT: i32 = 34;
pub const HEADER_TOTAL_HEIGHT: i32 = STATUS_STRIP_HEIGHT + TAB_BAR_HEIGHT;

/// Draw the persistent Top Status Strip (FR-01.2) and 3-tab navigation bar (FR-01.1).
pub fn draw_header(
    hdc: HDC,
    width: i32,
    state: &AppState,
    theme: &ThemeResources,
    hits: &mut Vec<HitTarget>,
) {
    // 1. Top Status Strip
    let strip_rect = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: STATUS_STRIP_HEIGHT,
    };
    fill_rect(hdc, &strip_rect, theme.brush_card);

    let health_label = match state.hardware.health_level {
        HealthLevel::Normal => "● Normal",
        HealthLevel::Advisory => "● Advisory",
        HealthLevel::BreakRecommended => "● Break",
    };
    let health_color = color_for_health(state.hardware.health_level);

    let health_rect = RECT {
        left: 12,
        top: 0,
        right: 110,
        bottom: STATUS_STRIP_HEIGHT,
    };
    draw_text_line(
        hdc,
        &health_rect,
        health_label,
        theme.font_ui_bold,
        health_color,
        true,
    );

    let ram_used_gb = state.hardware.ram_used_mb as f64 / 1024.0;
    let ram_usable_gb = (state.hardware.ram_usable_mb.max(1) as f64) / 1024.0;
    let temp_str = match (state.hardware.temp_celsius, state.hardware.temp_source) {
        (Some(t), TempSource::LoadClockProxy) => format!("{t:.0}°C Est."),
        (Some(t), _) => format!("{t:.0}°C"),
        (None, _) => "--°C Est.".to_string(),
    };
    let vision_mark = if state.model_vision_supported {
        "Vision ✓"
    } else {
        "Vision ✗"
    };
    let ctx_used_k = state.hardware.ctx_used as f64 / 1000.0;
    let ctx_lim_k = state.hardware.ctx_limit as f64 / 1000.0;

    let status_text = format!(
        "|  RAM: {:.1}/{:.1} GB  |  Temp: {}  |  Model: {} ({})  |  Ctx: {:.1}k/{:.0}k  |  {:.1} t/s  |  Raksaka: {:.1} MB",
        ram_used_gb,
        ram_usable_gb,
        temp_str,
        state.model_name,
        vision_mark,
        ctx_used_k,
        ctx_lim_k,
        state.hardware.tokens_per_sec,
        state.hardware.raksaka_rss_kb as f64 / 1024.0
    );

    let info_rect = RECT {
        left: 112,
        top: 0,
        right: width - 12,
        bottom: STATUS_STRIP_HEIGHT,
    };
    draw_text_line(
        hdc,
        &info_rect,
        &status_text,
        theme.font_ui_small,
        colors::TEXT_SECONDARY,
        true,
    );

    // Divider line
    let div = RECT {
        left: 0,
        top: STATUS_STRIP_HEIGHT - 1,
        right: width,
        bottom: STATUS_STRIP_HEIGHT,
    };
    fill_rect(hdc, &div, theme.brush_border);

    // 2. Tab Navigation Bar
    let tab_bar = RECT {
        left: 0,
        top: STATUS_STRIP_HEIGHT,
        right: width,
        bottom: HEADER_TOTAL_HEIGHT,
    };
    fill_rect(hdc, &tab_bar, theme.brush_bg);

    let tabs = [
        (ActiveTab::Workspace, "1: Workspace"),
        (ActiveTab::Monitor, "2: Monitor & Logs"),
        (ActiveTab::RulesSkills, "3: Rules & Skills"),
    ];

    let mut x = 12;
    for (tab, label) in tabs {
        let tab_w = 165;
        let rect = RECT {
            left: x,
            top: STATUS_STRIP_HEIGHT + 4,
            right: x + tab_w,
            bottom: HEADER_TOTAL_HEIGHT - 2,
        };
        let active = state.active_tab == tab;
        let bg = if active {
            theme.brush_card
        } else {
            theme.brush_bg
        };
        let fg = if active {
            colors::TEXT_PRIMARY
        } else {
            colors::TEXT_SECONDARY
        };
        draw_card(hdc, &rect, bg, theme.brush_border);
        if active {
            let indicator = RECT {
                left: rect.left,
                top: rect.bottom - 2,
                right: rect.right,
                bottom: rect.bottom,
            };
            fill_rect(hdc, &indicator, theme.brush_blue);
        }
        let inner = RECT {
            left: rect.left + 12,
            top: rect.top,
            right: rect.right - 8,
            bottom: rect.bottom,
        };
        draw_text_line(hdc, &inner, label, theme.font_ui_small, fg, true);
        hits.push(HitTarget {
            rect,
            action: HitAction::SelectTab(tab),
        });
        x += tab_w + 8;
    }

    let tab_div = RECT {
        left: 0,
        top: HEADER_TOTAL_HEIGHT - 1,
        right: width,
        bottom: HEADER_TOTAL_HEIGHT,
    };
    fill_rect(hdc, &tab_div, theme.brush_border);
}
