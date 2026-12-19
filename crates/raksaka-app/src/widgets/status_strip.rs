use raksaka_core::events::{HealthLevel, TempSource};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    DT_END_ELLIPSIS, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, HDC,
};

use crate::app_state::{ActiveTab, AppState, HitAction, HitTarget};
use crate::theme::{colors, ThemeResources};
use crate::widgets::{
    color_for_health, draw_brutalist_card, draw_button, draw_text_centered, draw_text_line_flags,
    fill_rect, measure_button_width,
};

pub const HEADER_TOTAL_HEIGHT: i32 = 46;

/// Draw bold Neo-Brutalist top bar: 4 colorful solid active tabs + Cyber Cyan workspace pill + telemetry micro-pill.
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
        (ActiveTab::Workspace, "Workspace", theme.brush_lime, colors::TEXT_DARK),
        (ActiveTab::Training, "Models & Training", theme.brush_violet, colors::TEXT_WHITE),
        (ActiveTab::Monitor, "Monitor", theme.brush_blue, colors::TEXT_DARK),
        (ActiveTab::RulesSkills, "Skills & Info", theme.brush_yellow, colors::TEXT_DARK),
    ];

    let mut x = 12;
    for (tab, label, active_bg, active_fg) in tabs {
        let w = measure_button_width(hdc, theme.font_ui_small_bold, label, 12);
        let rect = RECT {
            left: x,
            top: 7,
            right: x + w,
            bottom: HEADER_TOTAL_HEIGHT - 10,
        };
        let active = state.active_tab == tab;
        if active {
            draw_brutalist_card(
                hdc,
                &rect,
                active_bg,
                theme.brush_black,
                2,
                3,
                theme,
            );
            draw_text_centered(hdc, &rect, label, theme.font_ui_small_bold, active_fg);
            hits.push(HitTarget {
                rect,
                action: HitAction::SelectTab(tab),
            });
        } else {
            let is_hov = state.hovered_action.as_ref() == Some(&HitAction::SelectTab(tab));
            let bg = if is_hov { theme.brush_button_hover } else { theme.brush_button };
            let border = if is_hov { theme.brush_blue } else { theme.brush_border };
            draw_brutalist_card(hdc, &rect, bg, border, 2, 0, theme);
            draw_text_centered(
                hdc,
                &rect,
                label,
                theme.font_ui_small_bold,
                if is_hov { colors::TEXT_PRIMARY } else { colors::TEXT_SECONDARY },
            );
            hits.push(HitTarget {
                rect,
                action: HitAction::SelectTab(tab),
            });
        }
        x += w + 8;
    }

    // Workspace folder switcher pill (Cyber Cyan solid Neo-Brutalist pill)
    let folder_name = state
        .workspace_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("workspace");
    let ws_label = format!("📁 {folder_name} ▾");
    let ws_w = measure_button_width(hdc, theme.font_ui_small_bold, &ws_label, 12).min(185);
    let ws_rect = RECT {
        left: x + 4,
        top: 7,
        right: x + 4 + ws_w,
        bottom: HEADER_TOTAL_HEIGHT - 10,
    };
    draw_button(
        hdc,
        ws_rect,
        &ws_label,
        theme.brush_blue,
        theme.brush_black,
        colors::TEXT_DARK,
        theme,
        HitAction::PickWorkspaceFolder,
        state.hovered_action.as_ref(),
        hits,
    );
    let left_used = ws_rect.right + 14;

    // Compact right-aligned status pill with DT_RIGHT | DT_END_ELLIPSIS
    let health_label = match state.hardware.health_level {
        HealthLevel::Normal => "● Normal",
        HealthLevel::Advisory => "● Advisory",
        HealthLevel::BreakRecommended => "● Break",
    };
    let health_color = color_for_health(state.hardware.health_level);

    let ram_used_gb = state.hardware.ram_used_mb as f64 / 1024.0;
    let ram_usable_gb = (state.hardware.ram_usable_mb.max(1) as f64) / 1024.0;
    let temp_part = match (state.hardware.temp_celsius, state.hardware.temp_source) {
        (Some(t), TempSource::LoadClockProxy) => format!(" · {t:.0}°C~"),
        (Some(t), _) => format!(" · {t:.0}°C"),
        (None, _) => String::new(),
    };
    let vision_str = if state.model_vision_supported { "V✓" } else { "V✗" };
    let live_prefix = if state.lifecycle == raksaka_core::events::AgentLifecycleState::LoadingModel {
        format!("{} Memuat model{} · ", state.spinner_char(), state.dots())
    } else if state.hardware.is_llm_busy {
        let delta_mb = state.hardware.ram_used_mb.saturating_sub(state.hardware.baseline_ram_mb);
        format!(
            "{} LIVE (+{}MB · {:.1}t/s) · ",
            state.spinner_char(),
            delta_mb,
            state.hardware.tokens_per_sec
        )
    } else {
        String::new()
    };
    let status_text = format!(
        "{live_prefix}{health_label} · {ram_used_gb:.1}/{ram_usable_gb:.1}GB{temp_part} · {:.1}MB ({vision_str})",
        state.hardware.raksaka_rss_kb as f64 / 1024.0,
    );

    let right_edge = (width - 12).max(left_used + 40);
    let pill_w = measure_button_width(hdc, theme.font_ui_small_bold, &status_text, 10)
        .min((right_edge - left_used).max(40));
    let pill_rect = RECT {
        left: (right_edge - pill_w).max(left_used),
        top: 7,
        right: right_edge,
        bottom: HEADER_TOTAL_HEIGHT - 10,
    };
    let pill_border = match state.hardware.health_level {
        HealthLevel::Normal => theme.brush_lime,
        HealthLevel::Advisory => theme.brush_yellow,
        HealthLevel::BreakRecommended => theme.brush_red,
    };
    draw_brutalist_card(
        hdc,
        &pill_rect,
        theme.brush_bg,
        pill_border,
        2,
        0,
        theme,
    );
    let status_text_rect = RECT {
        left: pill_rect.left + 8,
        top: pill_rect.top,
        right: pill_rect.right - 8,
        bottom: pill_rect.bottom,
    };
    draw_text_line_flags(
        hdc,
        &status_text_rect,
        &status_text,
        theme.font_ui_small_bold,
        health_color,
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    let div = RECT {
        left: 0,
        top: HEADER_TOTAL_HEIGHT - 2,
        right: width,
        bottom: HEADER_TOTAL_HEIGHT,
    };
    fill_rect(hdc, &div, theme.brush_black);
}
