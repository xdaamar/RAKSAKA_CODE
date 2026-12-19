use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HDC};

use crate::app_state::{AppState, HitAction, HitTarget};
use crate::theme::{colors, ThemeResources};
use crate::widgets::status_strip::HEADER_TOTAL_HEIGHT;
use crate::widgets::{
    draw_brutalist_card, draw_button, draw_card, draw_disabled_button, draw_solid_badge,
    draw_status_badge, draw_text_line, draw_text_line_flags, measure_button_width,
};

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

    // 1. Profile & Calibration Card
    let cal_rect = RECT {
        left: pad,
        top: y,
        right: width - pad,
        bottom: y + 112,
    };
    draw_brutalist_card(hdc, &cal_rect, theme.brush_card, theme.brush_border, 1, 0, theme);

    draw_text_line_flags(
        hdc,
        &RECT {
            left: cal_rect.left + 12,
            top: cal_rect.top + 6,
            right: cal_rect.right - 14,
            bottom: cal_rect.top + 28,
        },
        &format!(
            "Profil & Brain Calibration — User: {}  |  Model: {} → {}",
            state.user_name, state.base_model, state.model_name
        ),
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    let chg_lbl = "Ganti Folder";
    let chg_w = measure_button_width(hdc, theme.font_ui_small, chg_lbl, 8);
    let ws_line = format!("Workspace aktif: {}", state.workspace_path.display());
    draw_text_line(
        hdc,
        &RECT {
            left: cal_rect.left + 12,
            top: cal_rect.top + 30,
            right: cal_rect.right - chg_w - 20,
            bottom: cal_rect.top + 48,
        },
        &ws_line,
        theme.font_ui_small,
        colors::INLINE_CODE,
        false,
    );
    draw_button(
        hdc,
        RECT {
            left: cal_rect.right - chg_w - 12,
            top: cal_rect.top + 28,
            right: cal_rect.right - 12,
            bottom: cal_rect.top + 49,
        },
        chg_lbl,
        theme.brush_bg,
        theme.brush_border,
        colors::INLINE_CODE,
        theme,
        HitAction::PickWorkspaceFolder,
        state.hovered_action.as_ref(),
        hits,
    );

    let cal_msg = state.calibration_status.as_deref().unwrap_or(
        "Status: Siap kalibrasi 1-klik (0 MB duplikasi GGUF, KV-Cache 0ms, wajib header SKILL YANG DIPAKAI:).",
    );
    let cal_color = if state.calibration_failed {
        colors::ACCENT_RED
    } else if !state.needs_calibration {
        colors::ACCENT_GREEN
    } else {
        colors::TEXT_SECONDARY
    };
    draw_text_line(
        hdc,
        &RECT {
            left: cal_rect.left + 12,
            top: cal_rect.top + 50,
            right: cal_rect.right - 12,
            bottom: cal_rect.top + 68,
        },
        cal_msg,
        theme.font_ui_small,
        cal_color,
        false,
    );

    // Interactive action bar in Profile & Calibration card (all auto-measured)
    let btn_y = cal_rect.top + 74;
    let btn_h = 28;
    let mut bx = cal_rect.left + 12;

    let name_lbl = "Ganti Nama";
    let name_w = measure_button_width(hdc, theme.font_ui_small, name_lbl, 10);
    draw_button(
        hdc,
        RECT { left: bx, top: btn_y, right: bx + name_w, bottom: btn_y + btn_h },
        name_lbl,
        theme.brush_bg,
        theme.brush_border,
        colors::TEXT_PRIMARY,
        theme,
        HitAction::EditUserProfile,
        state.hovered_action.as_ref(),
        hits,
    );
    bx += name_w + 8;

    let cal_lbl = if state.calibrating_active {
        format!("{} Kalibrasi{}", state.spinner_char(), state.dots())
    } else {
        "⚡ 1-Click Calibrate & Bake".to_string()
    };
    let cal_w = measure_button_width(hdc, theme.font_ui_small, &cal_lbl, 12);
    let cal_btn_rect = RECT { left: bx, top: btn_y, right: bx + cal_w, bottom: btn_y + btn_h };
    if state.calibrating_active {
        draw_disabled_button(hdc, cal_btn_rect, &cal_lbl, theme);
    } else {
        draw_button(
            hdc,
            cal_btn_rect,
            &cal_lbl,
            theme.brush_indigo,
            theme.brush_indigo,
            colors::TEXT_WHITE,
            theme,
            HitAction::RunCalibration,
            state.hovered_action.as_ref(),
            hits,
        );
    }
    bx += cal_w + 8;

    let reprobe_lbl = "Cek Ulang CLI";
    let reprobe_w = measure_button_width(hdc, theme.font_ui_small, reprobe_lbl, 10);
    draw_button(
        hdc,
        RECT { left: bx, top: btn_y, right: bx + reprobe_w, bottom: btn_y + btn_h },
        reprobe_lbl,
        theme.brush_sky_bg,
        theme.brush_sky_border,
        colors::ACCENT_BLUE,
        theme,
        HitAction::ReprobeSkills,
        state.hovered_action.as_ref(),
        hits,
    );
    bx += reprobe_w + 8;

    if state.opt_env_optimized {
        let opt_lbl = "✓ Env Ollama Optimal";
        let opt_w = measure_button_width(hdc, theme.font_ui_small, opt_lbl, 10);
        draw_solid_badge(
            hdc,
            RECT { left: bx, top: btn_y, right: bx + opt_w, bottom: btn_y + btn_h },
            opt_lbl,
            theme.brush_mint_bg,
            theme.brush_mint_border,
            colors::ACCENT_GREEN,
            theme,
        );
        bx += opt_w + 8;
    } else {
        let opt_lbl = "⚡ Terapkan Optimasi Ollama";
        let opt_w = measure_button_width(hdc, theme.font_ui_small, opt_lbl, 10);
        draw_button(
            hdc,
            RECT { left: bx, top: btn_y, right: bx + opt_w, bottom: btn_y + btn_h },
            opt_lbl,
            theme.brush_indigo,
            theme.brush_indigo,
            colors::TEXT_WHITE,
            theme,
            HitAction::ApplyOllamaEnvOptimization,
            state.hovered_action.as_ref(),
            hits,
        );
        bx += opt_w + 8;
    }

    let env_lbl = "Salin Env";
    let env_w = measure_button_width(hdc, theme.font_ui_small, env_lbl, 10);
    draw_button(
        hdc,
        RECT { left: bx, top: btn_y, right: bx + env_w, bottom: btn_y + btn_h },
        env_lbl,
        theme.brush_bg,
        theme.brush_border,
        colors::INLINE_CODE,
        theme,
        HitAction::CopyOllamaEnv,
        state.hovered_action.as_ref(),
        hits,
    );
    y += 124;

    // 2. 9 Default MECE Micro-Skills Interactive List
    let list_rect = RECT {
        left: pad,
        top: y,
        right: width - pad,
        bottom: (height - 14).max(y + 120),
    };
    draw_brutalist_card(hdc, &list_rect, theme.brush_card, theme.brush_border, 1, 0, theme);

    let repair_lbl = if state.cli_repair_active {
        format!("{} Memperbaiki CLI{}", state.spinner_char(), state.dots())
    } else {
        "⚡ Perbaiki Missing CLI".to_string()
    };
    let repair_w = measure_button_width(hdc, theme.font_ui_small, &repair_lbl, 10);
    draw_text_line(
        hdc,
        &RECT {
            left: list_rect.left + 12,
            top: list_rect.top + 10,
            right: list_rect.right - repair_w - 20,
            bottom: list_rect.top + 32,
        },
        "13 Default MECE Micro-Skills (Max <= 2 Skill & <= 6 Tool per Turn)",
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
        false,
    );
    let has_missing_cli = state
        .skills
        .iter()
        .any(|s| !s.cli_available && s.id != "visual-inspector");
    let repair_rect = RECT {
        left: list_rect.right - repair_w - 12,
        top: list_rect.top + 7,
        right: list_rect.right - 12,
        bottom: list_rect.top + 33,
    };
    if state.cli_repair_active || !has_missing_cli {
        draw_disabled_button(hdc, repair_rect, &repair_lbl, theme);
    } else {
        draw_button(
            hdc,
            repair_rect,
            &repair_lbl,
            theme.brush_amber_bg,
            theme.brush_amber_border,
            colors::ACCENT_YELLOW,
            theme,
            HitAction::RepairMissingClis,
            state.hovered_action.as_ref(),
            hits,
        );
    }

    let mut sy = list_rect.top + 38;
    let row_h = 31;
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
                right: row_rect.left + 165,
                bottom: row_rect.bottom,
            },
            &skill.id,
            theme.font_ui_bold,
            colors::INLINE_CODE,
            true,
        );

        let toggle_lbl = if skill.enabled { "ON" } else { "OFF" };
        let toggle_w = measure_button_width(hdc, theme.font_ui_small, toggle_lbl, 12);
        let cli_lbl = if skill.status_label.is_empty() {
            if skill.cli_available { "Ready" } else { "Missing CLI" }
        } else {
            skill.status_label.as_str()
        };
        let cli_w = measure_button_width(hdc, theme.font_ui_small, cli_lbl, 10);

        draw_text_line(
            hdc,
            &RECT {
                left: row_rect.left + 170,
                top: row_rect.top,
                right: row_rect.right - toggle_w - cli_w - 28,
                bottom: row_rect.bottom,
            },
            &skill.domain,
            theme.font_ui_small,
            colors::TEXT_SECONDARY,
            true,
        );

        let cli_rect = RECT {
            left: row_rect.right - toggle_w - cli_w - 20,
            top: row_rect.top + 4,
            right: row_rect.right - toggle_w - 20,
            bottom: row_rect.bottom - 4,
        };
        if cli_lbl.eq_ignore_ascii_case("Ready") {
            draw_solid_badge(
                hdc,
                cli_rect,
                cli_lbl,
                theme.brush_mint_bg,
                theme.brush_mint_border,
                colors::ACCENT_GREEN,
                theme,
            );
        } else if cli_lbl.eq_ignore_ascii_case("No Vision") {
            draw_status_badge(hdc, cli_rect, cli_lbl, colors::TEXT_SECONDARY, theme);
        } else {
            draw_solid_badge(
                hdc,
                cli_rect,
                cli_lbl,
                theme.brush_amber_bg,
                theme.brush_amber_border,
                colors::ACCENT_YELLOW,
                theme,
            );
        }

        draw_button(
            hdc,
            RECT {
                left: row_rect.right - toggle_w - 10,
                top: row_rect.top + 3,
                right: row_rect.right - 10,
                bottom: row_rect.bottom - 3,
            },
            toggle_lbl,
            if skill.enabled { theme.brush_sky_bg } else { theme.brush_button },
            if skill.enabled { theme.brush_sky_border } else { theme.brush_border },
            if skill.enabled { colors::ACCENT_BLUE } else { colors::TEXT_SECONDARY },
            theme,
            HitAction::ToggleSkill(skill.id.clone()),
            state.hovered_action.as_ref(),
            hits,
        );

        sy += row_h;
    }
}
