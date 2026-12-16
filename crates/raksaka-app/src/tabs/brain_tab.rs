use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HDC;

use crate::app_state::{AppState, HitAction, HitTarget};
use crate::theme::{colors, ThemeResources};
use crate::widgets::status_strip::HEADER_TOTAL_HEIGHT;
use crate::widgets::{draw_button, draw_card, draw_text_line, measure_button_width};

pub fn draw_brain_tab(
    hdc: HDC,
    width: i32,
    height: i32,
    state: &AppState,
    theme: &ThemeResources,
    hits: &mut Vec<HitTarget>,
) {
    let pad = 16;
    let mut y = HEADER_TOTAL_HEIGHT + 12;

    // 1. Calibration & Profile Card
    let cal_rect = RECT {
        left: pad,
        top: y,
        right: width - pad,
        bottom: y + 78,
    };
    draw_card(hdc, &cal_rect, theme.brush_card, theme.brush_border);
    let cal_lbl = "⚡ 1-Click Calibrate & Bake";
    let cal_w = measure_button_width(hdc, theme.font_ui_small, cal_lbl, 12);

    draw_text_line(
        hdc,
        &RECT {
            left: cal_rect.left + 12,
            top: cal_rect.top + 8,
            right: cal_rect.right - cal_w - 20,
            bottom: cal_rect.top + 28,
        },
        &format!(
            "Global Constitution & Brain Calibration ({} → {})",
            state.base_model, state.model_name
        ),
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
        false,
    );
    let cal_msg = state.calibration_status.clone().unwrap_or_else(|| {
        format!(
            "User: {} · Workspace: {} · Wajib header SKILL YANG DIPAKAI:",
            state.user_name,
            state.workspace_path.display()
        )
    });
    let cal_color = if state.calibration_failed {
        colors::ACCENT_RED
    } else {
        colors::TEXT_SECONDARY
    };
    draw_text_line(
        hdc,
        &RECT {
            left: cal_rect.left + 12,
            top: cal_rect.top + 36,
            right: cal_rect.right - cal_w - 20,
            bottom: cal_rect.top + 58,
        },
        &cal_msg,
        theme.font_ui_small,
        cal_color,
        false,
    );
    draw_button(
        hdc,
        RECT {
            left: cal_rect.right - cal_w - 12,
            top: cal_rect.top + 22,
            right: cal_rect.right - 12,
            bottom: cal_rect.top + 52,
        },
        cal_lbl,
        theme.brush_bg,
        theme.brush_green,
        colors::ACCENT_GREEN,
        theme,
        HitAction::RunCalibration,
        hits,
    );
    y += 90;

    // 2. 9 Default MECE Micro-Skills Manager
    let list_rect = RECT {
        left: pad,
        top: y,
        right: width - pad,
        bottom: (height - 14).max(y + 120),
    };
    draw_card(hdc, &list_rect, theme.brush_card, theme.brush_border);

    let reprobe_lbl = "Cek Ulang CLI";
    let reprobe_w = measure_button_width(hdc, theme.font_ui_small, reprobe_lbl, 10);
    draw_text_line(
        hdc,
        &RECT {
            left: list_rect.left + 12,
            top: list_rect.top + 10,
            right: list_rect.right - reprobe_w - 20,
            bottom: list_rect.top + 32,
        },
        "9 Default MECE Micro-Skills (Max <= 2 Skill & <= 6 Tool per Turn)",
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
        false,
    );
    draw_button(
        hdc,
        RECT {
            left: list_rect.right - reprobe_w - 12,
            top: list_rect.top + 8,
            right: list_rect.right - 12,
            bottom: list_rect.top + 32,
        },
        reprobe_lbl,
        theme.brush_bg,
        theme.brush_border,
        colors::ACCENT_BLUE,
        theme,
        HitAction::ReprobeSkills,
        hits,
    );

    let mut sy = list_rect.top + 42;
    let row_h = 34;
    for skill in &state.skills {
        if sy + row_h > list_rect.bottom - 8 {
            break;
        }
        let row_rect = RECT {
            left: list_rect.left + 12,
            top: sy,
            right: list_rect.right - 12,
            bottom: sy + row_h - 4,
        };
        draw_card(hdc, &row_rect, theme.brush_bg, theme.brush_border);

        draw_text_line(
            hdc,
            &RECT {
                left: row_rect.left + 10,
                top: row_rect.top,
                right: row_rect.left + 170,
                bottom: row_rect.bottom,
            },
            &skill.id,
            theme.font_ui_bold,
            colors::INLINE_CODE,
            true,
        );
        draw_text_line(
            hdc,
            &RECT {
                left: row_rect.left + 175,
                top: row_rect.top,
                right: row_rect.right - 220,
                bottom: row_rect.bottom,
            },
            &skill.domain,
            theme.font_ui_small,
            colors::TEXT_SECONDARY,
            true,
        );

        let cli_lbl = if skill.cli_available { "CLI ✓" } else { "Missing CLI" };
        let cli_col = if skill.cli_available { colors::ACCENT_GREEN } else { colors::ACCENT_YELLOW };
        draw_text_line(
            hdc,
            &RECT {
                left: row_rect.right - 210,
                top: row_rect.top,
                right: row_rect.right - 105,
                bottom: row_rect.bottom,
            },
            cli_lbl,
            theme.font_ui_small,
            cli_col,
            true,
        );

        let toggle_lbl = if skill.enabled { "Aktif" } else { "Nonaktif" };
        let toggle_w = measure_button_width(hdc, theme.font_ui_small, toggle_lbl, 10);
        let toggle_col = if skill.enabled { colors::ACCENT_GREEN } else { colors::TEXT_SECONDARY };
        draw_button(
            hdc,
            RECT {
                left: row_rect.right - toggle_w - 6,
                top: row_rect.top + 3,
                right: row_rect.right - 6,
                bottom: row_rect.bottom - 3,
            },
            toggle_lbl,
            theme.brush_card,
            theme.brush_border,
            toggle_col,
            theme,
            HitAction::ToggleSkill(skill.id.clone()),
            hits,
        );

        sy += row_h;
    }
}
