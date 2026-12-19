use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    IntersectClipRect, RestoreDC, SaveDC, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, HDC,
};

use crate::app_state::{AppState, HitAction, HitTarget};
use crate::theme::{colors, ThemeResources};
use crate::widgets::status_strip::HEADER_TOTAL_HEIGHT;
use crate::widgets::{
    draw_brutalist_card, draw_button, draw_disabled_button, draw_rounded_card, draw_solid_badge,
    draw_status_badge, draw_text_line, draw_text_line_flags, measure_button_width,
};

const GITHUB_CARD_TOP: i32 = HEADER_TOTAL_HEIGHT + 12 + 122;
const GITHUB_INSTALL_BTN_W: i32 = 136;

/// Exact screen rect for the native Win32 GitHub skill input inside the Skills & Info tab.
pub fn github_skill_edit_rect(width: i32) -> RECT {
    let pad = 16;
    let card_left = pad;
    let card_right = (width - pad).max(card_left + 320);
    let box_left = card_left + 12;
    let box_right = (card_right - 12 - GITHUB_INSTALL_BTN_W - 10).max(box_left + 120);
    RECT {
        left: box_left + 8,
        top: GITHUB_CARD_TOP + 34,
        right: box_right - 8,
        bottom: GITHUB_CARD_TOP + 54,
    }
}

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
    y += 122;

    // 2. GitHub Skill Installer Card (10px rounded)
    let gh_rect = RECT {
        left: pad,
        top: y,
        right: (width - pad).max(pad + 320),
        bottom: y + 96,
    };
    draw_brutalist_card(hdc, &gh_rect, theme.brush_card, theme.brush_border, 1, 0, theme);

    let gh_title = "Install Skill dari GitHub (Auto-aktif di Mode Thinking)";
    let title_w = measure_button_width(hdc, theme.font_ui_bold, gh_title, 4);
    draw_text_line_flags(
        hdc,
        &RECT {
            left: gh_rect.left + 12,
            top: gh_rect.top + 6,
            right: (gh_rect.left + 12 + title_w).min(gh_rect.right - 12),
            bottom: gh_rect.top + 26,
        },
        gh_title,
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    if let Some((ok, status_msg)) = &state.github_skill_status {
        let status_left = (gh_rect.left + 20 + title_w).min(gh_rect.right - 80);
        if gh_rect.right - 12 > status_left + 40 {
            draw_text_line_flags(
                hdc,
                &RECT {
                    left: status_left,
                    top: gh_rect.top + 6,
                    right: gh_rect.right - 12,
                    bottom: gh_rect.top + 26,
                },
                status_msg,
                theme.font_ui_small,
                if *ok { colors::ACCENT_GREEN } else { colors::ACCENT_RED },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
    }

    let edit_inner = github_skill_edit_rect(width);
    let input_box = RECT {
        left: edit_inner.left - 8,
        top: edit_inner.top - 4,
        right: edit_inner.right + 8,
        bottom: edit_inner.bottom + 4,
    };
    draw_rounded_card(
        hdc,
        &input_box,
        theme.brush_bg,
        theme.brush_border_elevated,
        8,
        theme,
    );

    let inst_lbl = if state.github_skill_installing {
        format!("{} Menginstall{}", state.spinner_char(), state.dots())
    } else {
        "+ Install Skill".to_string()
    };
    let inst_rect = RECT {
        left: input_box.right + 10,
        top: input_box.top,
        right: gh_rect.right - 12,
        bottom: input_box.bottom,
    };
    if state.github_skill_installing {
        draw_disabled_button(hdc, inst_rect, &inst_lbl, theme);
    } else {
        draw_button(
            hdc,
            inst_rect,
            &inst_lbl,
            theme.brush_indigo,
            theme.brush_indigo,
            colors::TEXT_WHITE,
            theme,
            HitAction::InstallGithubSkill,
            state.hovered_action.as_ref(),
            hits,
        );
    }

    // 3 Quick 1-click preset pills
    let py = gh_rect.top + 64;
    let ph = 24;
    let mut px = gh_rect.left + 12;
    let quick_lbl = "Cepat 1-Klik:";
    let quick_w = measure_button_width(hdc, theme.font_ui_small, quick_lbl, 4);
    draw_text_line(
        hdc,
        &RECT {
            left: px,
            top: py,
            right: px + quick_w,
            bottom: py + ph,
        },
        quick_lbl,
        theme.font_ui_small,
        colors::TEXT_SECONDARY,
        true,
    );
    px += quick_w + 8;

    let presets = [
        ("vercel-labs/agent-browser", theme.brush_sky_bg, theme.brush_sky_border, colors::ACCENT_BLUE),
        ("anthropics/skills", theme.brush_violet_bg, theme.brush_violet_border, colors::ACCENT_VIOLET),
        ("obra/superpowers", theme.brush_mint_bg, theme.brush_mint_border, colors::ACCENT_GREEN),
    ];
    for (repo, bg, border, fg) in presets {
        let pw = measure_button_width(hdc, theme.font_ui_small, repo, 10);
        if px + pw > gh_rect.right - 12 {
            break;
        }
        let prect = RECT {
            left: px,
            top: py,
            right: px + pw,
            bottom: py + ph,
        };
        if state.github_skill_installing {
            draw_disabled_button(hdc, prect, repo, theme);
        } else {
            draw_button(
                hdc,
                prect,
                repo,
                bg,
                border,
                fg,
                theme,
                HitAction::InstallGithubPreset(repo),
                state.hovered_action.as_ref(),
                hits,
            );
        }
        px += pw + 8;
    }
    y += 106;

    // 3. Scrollable 19+ MECE Micro-Skills Interactive List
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
    let skills_header = format!(
        "{} MECE Micro-Skills (On-Demand di Mode Thinking)",
        state.skills.len()
    );
    draw_text_line_flags(
        hdc,
        &RECT {
            left: list_rect.left + 12,
            top: list_rect.top + 10,
            right: list_rect.right - repair_w - 20,
            bottom: list_rect.top + 32,
        },
        &skills_header,
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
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

    let list_top = list_rect.top + 40;
    let list_bottom = (list_rect.bottom - 8).max(list_top + 32);
    let viewport_h = list_bottom - list_top;
    let row_h = 31;
    let total_h = state.skills.len() as i32 * row_h;
    let max_scroll = (total_h - viewport_h).max(0);
    state.skills_max_scroll.set(max_scroll);
    let scroll = state.skills_scroll_offset.clamp(0, max_scroll);

    let saved = unsafe { SaveDC(hdc) };
    unsafe {
        let _ = IntersectClipRect(
            hdc,
            list_rect.left + 8,
            list_top,
            list_rect.right - 8,
            list_bottom,
        );
    }

    let row_right_pad = if max_scroll > 0 { 16 } else { 12 };
    for (idx, skill) in state.skills.iter().enumerate() {
        let sy = list_top - scroll + (idx as i32) * row_h;
        if sy + row_h < list_top || sy > list_bottom {
            continue;
        }
        let row_rect = RECT {
            left: list_rect.left + 12,
            top: sy,
            right: list_rect.right - row_right_pad,
            bottom: sy + row_h - 4,
        };
        draw_rounded_card(hdc, &row_rect, theme.brush_bg, theme.brush_border, 8, theme);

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

        let toggle_btn_rect = RECT {
            left: row_rect.right - toggle_w - 10,
            top: row_rect.top + 3,
            right: row_rect.right - 10,
            bottom: row_rect.bottom - 3,
        };
        let mut row_hits = Vec::new();
        draw_button(
            hdc,
            toggle_btn_rect,
            toggle_lbl,
            if skill.enabled { theme.brush_sky_bg } else { theme.brush_button },
            if skill.enabled { theme.brush_sky_border } else { theme.brush_border },
            if skill.enabled { colors::ACCENT_BLUE } else { colors::TEXT_SECONDARY },
            theme,
            HitAction::ToggleSkill(skill.id.clone()),
            state.hovered_action.as_ref(),
            &mut row_hits,
        );
        for mut h in row_hits {
            if h.rect.bottom > list_top && h.rect.top < list_bottom {
                h.rect.top = h.rect.top.max(list_top);
                h.rect.bottom = h.rect.bottom.min(list_bottom);
                hits.push(h);
            }
        }
    }

    if saved > 0 {
        unsafe {
            let _ = RestoreDC(hdc, saved);
        }
    }

    if max_scroll > 0 && total_h > viewport_h {
        let thumb_h = ((viewport_h * viewport_h) / total_h).clamp(24, viewport_h);
        let thumb_y = list_top + ((viewport_h - thumb_h) * scroll) / max_scroll.max(1);
        let thumb_rect = RECT {
            left: list_rect.right - 8,
            top: thumb_y,
            right: list_rect.right - 4,
            bottom: thumb_y + thumb_h,
        };
        draw_rounded_card(
            hdc,
            &thumb_rect,
            theme.brush_border_elevated,
            theme.brush_border_elevated,
            2,
            theme,
        );
    }
}
