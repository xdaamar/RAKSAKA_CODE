use raksaka_core::events::{HealthLevel, TempSource};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HDC;

use crate::app_state::{ActiveTab, AppState, HitAction, HitTarget};
use crate::theme::{colors, ThemeResources};
use crate::widgets::{
    color_for_health, draw_button, draw_card, draw_text_centered, draw_text_line, fill_rect,
    measure_button_width,
};

pub const HEADER_TOTAL_HEIGHT: i32 = 44;

/// Draw modern single-row top bar: 3 pill tabs + workspace folder switcher + compact status pill.
pub fn draw_header(
    hdc: HDC,
    width: i32,
    state: &AppState,
    theme: &ThemeResources,
    hits: &mut Vec<HitTarget>,
) {
    let header_rect = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: HEADER_TOTAL_HEIGHT,
    };
    fill_rect(hdc, &header_rect, theme.brush_card);

    let tabs = [
        (ActiveTab::Workspace, "Workspace"),
        (ActiveTab::Monitor, "Monitor"),
        (ActiveTab::RulesSkills, "Brain & Skills"),
    ];

    let mut x = 12;
    for (tab, label) in tabs {
        let w = measure_button_width(hdc, theme.font_ui_small, label, 12);
        let rect = RECT {
            left: x,
            top: 8,
            right: x + w,
            bottom: HEADER_TOTAL_HEIGHT - 8,
        };
        let active = state.active_tab == tab;
        let bg = if active { theme.brush_bg } else { theme.brush_card };
        let border = if active { theme.brush_blue } else { theme.brush_border };
        let fg = if active { colors::TEXT_PRIMARY } else { colors::TEXT_SECONDARY };
        draw_card(hdc, &rect, bg, border);
        draw_text_centered(hdc, &rect, label, theme.font_ui_small, fg);
        hits.push(HitTarget {
            rect,
            action: HitAction::SelectTab(tab),
        });
        x += w + 6;
    }

    // Workspace folder switcher pill
    let folder_name = state
        .workspace_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("workspace");
    let ws_label = format!("📁 {folder_name}");
    let ws_w = measure_button_width(hdc, theme.font_ui_small, &ws_label, 10).min(200);
    let ws_rect = RECT {
        left: x + 6,
        top: 8,
        right: x + 6 + ws_w,
        bottom: HEADER_TOTAL_HEIGHT - 8,
    };
    draw_button(
        hdc,
        ws_rect,
        &ws_label,
        theme.brush_bg,
        theme.brush_border,
        colors::INLINE_CODE,
        theme,
        HitAction::PickWorkspaceFolder,
        hits,
    );
    x += ws_w + 14;

    // Compact live status strip on the right
    let health_label = match state.hardware.health_level {
        HealthLevel::Normal => "● Normal",
        HealthLevel::Advisory => "● Advisory",
        HealthLevel::BreakRecommended => "● Break",
    };
    let health_color = color_for_health(state.hardware.health_level);

    let ram_used_gb = state.hardware.ram_used_mb as f64 / 1024.0;
    let ram_usable_gb = (state.hardware.ram_usable_mb.max(1) as f64) / 1024.0;
    let temp_str = match (state.hardware.temp_celsius, state.hardware.temp_source) {
        (Some(t), TempSource::LoadClockProxy) => format!("{t:.0}°C~"),
        (Some(t), _) => format!("{t:.0}°C"),
        (None, _) => "--°C".to_string(),
    };

    let vision_str = if state.model_vision_supported { "V✓" } else { "V✗" };
    let status_text = format!(
        "RAM {:.1}/{:.1}GB · {} · {} ({}) · {:.1}MB · {:.1}t/s",
        ram_used_gb,
        ram_usable_gb,
        temp_str,
        state.model_name,
        vision_str,
        state.hardware.raksaka_rss_kb as f64 / 1024.0,
        state.hardware.tokens_per_sec,
    );

    let status_w = measure_button_width(hdc, theme.font_ui_small, &status_text, 6);
    let health_w = measure_button_width(hdc, theme.font_ui_small, health_label, 6);
    let right_edge = (width - 12).max(x + 80);

    if right_edge - status_w - health_w > x {
        let h_rect = RECT {
            left: right_edge - status_w - health_w,
            top: 0,
            right: right_edge - status_w,
            bottom: HEADER_TOTAL_HEIGHT,
        };
        draw_text_line(hdc, &h_rect, health_label, theme.font_ui_small, health_color, true);
        let s_rect = RECT {
            left: right_edge - status_w,
            top: 0,
            right: right_edge,
            bottom: HEADER_TOTAL_HEIGHT,
        };
        draw_text_line(hdc, &s_rect, &status_text, theme.font_ui_small, colors::TEXT_SECONDARY, true);
    } else {
        let h_rect = RECT {
            left: (right_edge - health_w).max(x),
            top: 0,
            right: right_edge,
            bottom: HEADER_TOTAL_HEIGHT,
        };
        draw_text_line(hdc, &h_rect, health_label, theme.font_ui_small, health_color, true);
    }

    let div = RECT {
        left: 0,
        top: HEADER_TOTAL_HEIGHT - 1,
        right: width,
        bottom: HEADER_TOTAL_HEIGHT,
    };
    fill_rect(hdc, &div, theme.brush_border);
}
