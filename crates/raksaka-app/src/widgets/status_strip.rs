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

pub const HEADER_TOTAL_HEIGHT: i32 = 44;

/// Draw modern single-row top bar: 4 pill tabs + workspace folder switcher + compact status pill.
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
        (ActiveTab::Training, "Models & Training"),
        (ActiveTab::Monitor, "Monitor"),
        (ActiveTab::RulesSkills, "Skills & Info"),
    ];

    let mut x = 12;
    for (tab, label) in tabs {
        let w = measure_button_width(hdc, theme.font_ui_small, label, 11);
        let rect = RECT {
            left: x,
            top: 8,
            right: x + w,
            bottom: HEADER_TOTAL_HEIGHT - 8,
        };
        let active = state.active_tab == tab;
        if active {
            draw_brutalist_card(
                hdc,
                &rect,
                theme.brush_composer,
                theme.brush_blue,
                2,
                2,
                theme,
            );
            let accent = RECT {
                left: rect.left + 2,
                top: rect.bottom - 3,
                right: rect.right - 2,
                bottom: rect.bottom,
            };
            fill_rect(hdc, &accent, theme.brush_blue);
            draw_text_centered(hdc, &rect, label, theme.font_ui_small, colors::TEXT_PRIMARY);
            hits.push(HitTarget {
                rect,
                action: HitAction::SelectTab(tab),
            });
        } else {
            let is_hov = state.hovered_action.as_ref() == Some(&HitAction::SelectTab(tab));
            let bg = if is_hov { theme.brush_button_hover } else { theme.brush_card };
            let border = if is_hov { theme.brush_blue } else { theme.brush_border };
            draw_brutalist_card(hdc, &rect, bg, border, 1, 0, theme);
            draw_text_centered(hdc, &rect, label, theme.font_ui_small, colors::TEXT_SECONDARY);
            hits.push(HitTarget {
                rect,
                action: HitAction::SelectTab(tab),
            });
        }
        x += w + 6;
    }

    // Workspace folder switcher pill
    let folder_name = state
        .workspace_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("workspace");
    let ws_label = format!("📁 {folder_name} ▾");
    let ws_w = measure_button_width(hdc, theme.font_ui_small, &ws_label, 10).min(180);
    let ws_rect = RECT {
        left: x + 4,
        top: 8,
        right: x + 4 + ws_w,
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
        state.hovered_action.as_ref(),
        hits,
    );
    let left_used = ws_rect.right + 12;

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

    let right_edge = (width - 14).max(left_used + 40);
    let status_rect = RECT {
        left: left_used,
        top: 0,
        right: right_edge,
        bottom: HEADER_TOTAL_HEIGHT,
    };
    draw_text_line_flags(
        hdc,
        &status_rect,
        &status_text,
        theme.font_ui_small,
        health_color,
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    let div = RECT {
        left: 0,
        top: HEADER_TOTAL_HEIGHT - 1,
        right: width,
        bottom: HEADER_TOTAL_HEIGHT,
    };
    fill_rect(hdc, &div, theme.brush_border);
}
