use raksaka_core::events::{AgentLifecycleState, PaceMode};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_PATH_ELLIPSIS, DT_SINGLELINE, DT_VCENTER, HDC,
};

use crate::app_state::{format_bytes, ActiveTab, AppState, HitAction, HitTarget};
use crate::theme::{banner_target_rect, colors, ThemeResources};
use crate::widgets::chat_view::draw_chat_viewport;
use crate::widgets::status_strip::HEADER_TOTAL_HEIGHT;
use crate::widgets::{
    draw_brutalist_card, draw_button, draw_card, draw_disabled_button, draw_text_centered,
    draw_text_line, draw_text_line_flags, measure_button_width,
};

pub const COMPOSER_CARD_HEIGHT: i32 = 104;

pub fn composer_card_rect(width: i32, height: i32) -> RECT {
    RECT {
        left: 16,
        top: (height - COMPOSER_CARD_HEIGHT - 12).max(HEADER_TOTAL_HEIGHT + 60),
        right: (width - 16).max(240),
        bottom: height - 12,
    }
}

pub fn input_edit_rect(width: i32, height: i32) -> RECT {
    let card = composer_card_rect(width, height);
    RECT {
        left: card.left + 12,
        top: card.top + 8,
        right: (card.right - 12).max(card.left + 120),
        bottom: (card.bottom - 40).max(card.top + 36),
    }
}

pub fn onboarding_card_rect(width: i32, height: i32) -> RECT {
    let card_w = (width - 64).clamp(360, 560);
    let card_h = 370;
    let x = (width - card_w) / 2;
    let y = HEADER_TOTAL_HEIGHT + ((height - HEADER_TOTAL_HEIGHT - card_h).max(20) / 2);
    RECT {
        left: x,
        top: y,
        right: x + card_w,
        bottom: y + card_h,
    }
}

pub fn onboarding_name_edit_rect(width: i32, height: i32) -> RECT {
    let card = onboarding_card_rect(width, height);
    RECT {
        left: card.left + 24,
        top: card.top + 195,
        right: card.right - 24,
        bottom: card.top + 225,
    }
}

pub fn draw_workspace_tab(
    hdc: HDC,
    width: i32,
    height: i32,
    state: &AppState,
    theme: &ThemeResources,
    chat_hits: &mut Vec<HitTarget>,
    chrome_hits: &mut Vec<HitTarget>,
) {
    if state.onboarding_required {
        draw_onboarding_screen(hdc, width, height, state, theme, chrome_hits);
        return;
    }

    let comp_card = composer_card_rect(width, height);
    let mut chat_bottom = comp_card.top - 8;

    // Pending image chip or ToastNotice banner just above the composer card
    if let Some(img) = &state.pending_image {
        let chip_y = comp_card.top - 30;
        chat_bottom = chip_y - 6;
        let name = img.file_name().and_then(|n| n.to_str()).unwrap_or("image");
        let rm_lbl = "[Hapus]";
        let rm_w = measure_button_width(hdc, theme.font_ui_small, rm_lbl, 8);
        draw_text_line(
            hdc,
            &RECT {
                left: 18,
                top: chip_y,
                right: width - rm_w - 26,
                bottom: chip_y + 24,
            },
            &format!("🖼 Lampiran gambar: {name}"),
            theme.font_ui_small,
            colors::INLINE_CODE,
            true,
        );
        draw_button(
            hdc,
            RECT {
                left: width - rm_w - 16,
                top: chip_y,
                right: width - 16,
                bottom: chip_y + 24,
            },
            rm_lbl,
            theme.brush_card,
            theme.brush_border,
            colors::ACCENT_RED,
            theme,
            HitAction::ClearImage,
            state.hovered_action.as_ref(),
            chrome_hits,
        );
    } else if let Some(toast) = &state.toast_message {
        let ty = comp_card.top - 28;
        chat_bottom = ty - 6;
        let toast_color = match state.toast_level.as_str() {
            "ERROR" | "ALERT" => colors::ACCENT_RED,
            "WARN" => colors::ACCENT_YELLOW,
            _ => colors::ACCENT_GREEN,
        };
        draw_text_line(
            hdc,
            &RECT {
                left: 18,
                top: ty,
                right: width - 18,
                bottom: ty + 22,
            },
            toast,
            theme.font_ui_small,
            toast_color,
            true,
        );
    }

    // Chat Viewport (or Empty Home State)
    let chat_rect = RECT {
        left: 0,
        top: HEADER_TOTAL_HEIGHT + 6,
        right: width,
        bottom: chat_bottom.max(HEADER_TOTAL_HEIGHT + 46),
    };
    draw_chat_viewport(hdc, chat_rect, state, theme, chat_hits, chrome_hits);

    // Calm 10px-rounded Bottom Composer Card with 1px hairline border
    draw_brutalist_card(
        hdc,
        &comp_card,
        theme.brush_composer,
        theme.brush_border_elevated,
        1,
        0,
        theme,
    );

    let bar_y = comp_card.bottom - 35;
    let bar_h = 26;
    let mut lx = comp_card.left + 12;

    let img_lbl = "+ Gambar";
    let img_w = measure_button_width(hdc, theme.font_ui_small, img_lbl, 10);
    draw_button(
        hdc,
        RECT { left: lx, top: bar_y, right: lx + img_w, bottom: bar_y + bar_h },
        img_lbl,
        theme.brush_sky_bg,
        theme.brush_sky_border,
        colors::ACCENT_BLUE,
        theme,
        HitAction::ImportImage,
        state.hovered_action.as_ref(),
        chrome_hits,
    );
    lx += img_w + 8;

    let think_lbl = if state.thinking_enabled {
        "🧠 Thinking: ON"
    } else {
        "🧠 Thinking: OFF"
    };
    let think_w = measure_button_width(hdc, theme.font_ui_small, think_lbl, 10);
    draw_button(
        hdc,
        RECT { left: lx, top: bar_y, right: lx + think_w, bottom: bar_y + bar_h },
        think_lbl,
        if state.thinking_enabled { theme.brush_violet_bg } else { theme.brush_button },
        if state.thinking_enabled { theme.brush_violet_border } else { theme.brush_border },
        if state.thinking_enabled { colors::ACCENT_VIOLET } else { colors::TEXT_SECONDARY },
        theme,
        HitAction::ToggleThinkingEnabled,
        state.hovered_action.as_ref(),
        chrome_hits,
    );
    lx += think_w + 8;

    let pace_lbl = match state.pace_mode {
        PaceMode::Fast => "Mode: Fast",
        PaceMode::Deep => "Mode: Deep",
    };
    let pace_w = measure_button_width(hdc, theme.font_ui_small, pace_lbl, 10);
    draw_button(
        hdc,
        RECT { left: lx, top: bar_y, right: lx + pace_w, bottom: bar_y + bar_h },
        pace_lbl,
        theme.brush_button,
        theme.brush_border,
        colors::TEXT_PRIMARY,
        theme,
        HitAction::TogglePaceMode,
        state.hovered_action.as_ref(),
        chrome_hits,
    );
    lx += pace_w + 8;

    let undo_lbl = "↩ Undo";
    let undo_w = measure_button_width(hdc, theme.font_ui_small, undo_lbl, 10);
    draw_button(
        hdc,
        RECT { left: lx, top: bar_y, right: lx + undo_w, bottom: bar_y + bar_h },
        undo_lbl,
        theme.brush_rose_bg,
        theme.brush_rose_border,
        colors::ACCENT_RED,
        theme,
        HitAction::UndoTurn,
        state.hovered_action.as_ref(),
        chrome_hits,
    );
    lx += undo_w + 8;

    // Session Manager Popover Trigger & New Session Button
    let sess_lbl = format!("💬 Sesi ({}) ▾", state.sessions.len());
    let sess_w = measure_button_width(hdc, theme.font_ui_small, &sess_lbl, 10);
    draw_button(
        hdc,
        RECT { left: lx, top: bar_y, right: lx + sess_w, bottom: bar_y + bar_h },
        &sess_lbl,
        if state.session_panel_open { theme.brush_violet_bg } else { theme.brush_button },
        if state.session_panel_open { theme.brush_violet_border } else { theme.brush_border },
        if state.session_panel_open { colors::ACCENT_VIOLET } else { colors::TEXT_PRIMARY },
        theme,
        HitAction::ToggleSessionPanel,
        state.hovered_action.as_ref(),
        chrome_hits,
    );
    lx += sess_w + 6;

    let new_sess_lbl = "+ Sesi Baru";
    let new_sess_w = measure_button_width(hdc, theme.font_ui_small, new_sess_lbl, 8);
    draw_button(
        hdc,
        RECT { left: lx, top: bar_y, right: lx + new_sess_w, bottom: bar_y + bar_h },
        new_sess_lbl,
        theme.brush_mint_bg,
        theme.brush_mint_border,
        colors::ACCENT_GREEN,
        theme,
        HitAction::NewSession,
        state.hovered_action.as_ref(),
        chrome_hits,
    );
    lx += new_sess_w + 8;

    // Clickable Model Selector Pill with Verified Grey/Blue Icon
    let model_lbl = format!("{} ({}) ▾", state.model_name, state.active_provider);
    let model_w = (measure_button_width(hdc, theme.font_ui_small, &model_lbl, 10) + 22).min(240);
    let model_rect = RECT {
        left: lx,
        top: bar_y,
        right: (lx + model_w).min(comp_card.right - 130),
        bottom: bar_y + bar_h,
    };
    if model_rect.right > model_rect.left + 60 {
        draw_card(
            hdc,
            &model_rect,
            theme.brush_card,
            if state.model_picker_open { theme.brush_blue } else { theme.brush_border },
        );
        let badge_w = theme.draw_verified_badge(
            hdc,
            model_rect.left + 6,
            model_rect.top + 5,
            state.active_is_trained,
        );
        draw_text_line_flags(
            hdc,
            &RECT {
                left: model_rect.left + 10 + badge_w,
                top: model_rect.top,
                right: model_rect.right - 6,
                bottom: model_rect.bottom,
            },
            &model_lbl,
            theme.font_ui_small,
            colors::TEXT_PRIMARY,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        chrome_hits.push(HitTarget {
            rect: model_rect,
            action: HitAction::ToggleModelPicker,
        });
    }

    // Right-aligned context-aware primary controls
    let mut rx = comp_card.right - 12;
    let send_lbl = "Kirim (Enter)";
    let send_w = measure_button_width(hdc, theme.font_ui_small, send_lbl, 14);
    draw_button(
        hdc,
        RECT { left: rx - send_w, top: bar_y, right: rx, bottom: bar_y + bar_h },
        send_lbl,
        theme.brush_indigo,
        theme.brush_indigo,
        colors::TEXT_WHITE,
        theme,
        HitAction::SendPrompt,
        state.hovered_action.as_ref(),
        chrome_hits,
    );
    rx -= send_w + 8;

    if state.lifecycle == AgentLifecycleState::PausedForBreak {
        let res_lbl = "▶ Resume";
        let res_w = measure_button_width(hdc, theme.font_ui_small, res_lbl, 10);
        draw_button(
            hdc,
            RECT { left: rx - res_w, top: bar_y, right: rx, bottom: bar_y + bar_h },
            res_lbl,
            theme.brush_indigo,
            theme.brush_indigo,
            colors::TEXT_WHITE,
            theme,
            HitAction::Resume,
            state.hovered_action.as_ref(),
            chrome_hits,
        );
        rx -= res_w + 8;

        let unl_lbl = "Unload Model";
        let unl_w = measure_button_width(hdc, theme.font_ui_small, unl_lbl, 10);
        draw_button(
            hdc,
            RECT { left: rx - unl_w, top: bar_y, right: rx, bottom: bar_y + bar_h },
            unl_lbl,
            theme.brush_amber_bg,
            theme.brush_amber_border,
            colors::ACCENT_YELLOW,
            theme,
            HitAction::UnloadModel,
            state.hovered_action.as_ref(),
            chrome_hits,
        );
    } else if state.lifecycle != AgentLifecycleState::Idle {
        let pause_lbl = "⏸ Pause / Break";
        let pause_w = measure_button_width(hdc, theme.font_ui_small, pause_lbl, 10);
        draw_button(
            hdc,
            RECT { left: rx - pause_w, top: bar_y, right: rx, bottom: bar_y + bar_h },
            pause_lbl,
            theme.brush_amber_bg,
            theme.brush_amber_border,
            colors::ACCENT_YELLOW,
            theme,
            HitAction::PauseBreak,
            state.hovered_action.as_ref(),
            chrome_hits,
        );
    }

    if state.model_picker_open {
        draw_model_picker_popover(hdc, comp_card, state, theme, chrome_hits);
    } else if state.session_panel_open {
        draw_session_manager_popover(hdc, comp_card, state, theme, chrome_hits);
    }
}

fn draw_session_manager_popover(
    hdc: HDC,
    comp_card: RECT,
    state: &AppState,
    theme: &ThemeResources,
    chrome_hits: &mut Vec<HitTarget>,
) {
    let pop_w = (comp_card.right - comp_card.left).min(640);
    let rows = state.sessions.len().clamp(1, 7) as i32;
    let pop_h = 44 + rows * 38 + 42;
    let pop = RECT {
        left: comp_card.left + 12,
        top: (comp_card.top - pop_h - 6).max(HEADER_TOTAL_HEIGHT + 8),
        right: comp_card.left + 12 + pop_w,
        bottom: comp_card.top - 6,
    };
    draw_brutalist_card(hdc, &pop, theme.brush_card, theme.brush_border_elevated, 1, 0, theme);

    let new_lbl = "+ Sesi Baru";
    let new_w = measure_button_width(hdc, theme.font_ui_small, new_lbl, 10);
    draw_text_line(
        hdc,
        &RECT {
            left: pop.left + 12,
            top: pop.top + 8,
            right: pop.right - new_w - 18,
            bottom: pop.top + 28,
        },
        "Riwayat Sesi Chat Lokal (SQLite)",
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
        false,
    );
    draw_button(
        hdc,
        RECT {
            left: pop.right - new_w - 10,
            top: pop.top + 6,
            right: pop.right - 10,
            bottom: pop.top + 30,
        },
        new_lbl,
        theme.brush_bg,
        theme.brush_green,
        colors::ACCENT_GREEN,
        theme,
        HitAction::NewSession,
        state.hovered_action.as_ref(),
        chrome_hits,
    );

    let mut ry = pop.top + 38;
    if state.sessions.is_empty() {
        draw_text_line(
            hdc,
            &RECT {
                left: pop.left + 12,
                top: ry,
                right: pop.right - 12,
                bottom: ry + 28,
            },
            "Belum ada sesi tersimpan. Mulai chat untuk membuat sesi otomatis.",
            theme.font_ui_small,
            colors::TEXT_SECONDARY,
            true,
        );
    } else {
        for sess in state.sessions.iter().take(7) {
            let row = RECT {
                left: pop.left + 10,
                top: ry,
                right: pop.right - 10,
                bottom: ry + 34,
            };
            let is_active = sess.id == state.session_id;
            draw_card(
                hdc,
                &row,
                theme.brush_bg,
                if is_active { theme.brush_green } else { theme.brush_border },
            );

            let del_lbl = "🗑 Hapus";
            let del_w = measure_button_width(hdc, theme.font_ui_small, del_lbl, 8);
            let open_lbl = if is_active { "Aktif" } else { "Buka" };
            let open_w = measure_button_width(hdc, theme.font_ui_small, open_lbl, 8);
            let size_str = format_bytes(sess.size_bytes);

            let title_short: String = sess.title.chars().take(36).collect();
            let ws_name = std::path::Path::new(&sess.workspace_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("workspace");
            let label = format!(
                "{}  ·  {}  ·  {} pesan  ·  {}",
                title_short, ws_name, sess.message_count, size_str
            );
            draw_text_line_flags(
                hdc,
                &RECT {
                    left: row.left + 8,
                    top: row.top,
                    right: row.right - del_w - open_w - 22,
                    bottom: row.bottom,
                },
                &label,
                theme.font_ui_small,
                if is_active { colors::ACCENT_GREEN } else { colors::TEXT_PRIMARY },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );

            if !is_active {
                draw_button(
                    hdc,
                    RECT {
                        left: row.right - del_w - open_w - 14,
                        top: row.top + 4,
                        right: row.right - del_w - 14,
                        bottom: row.bottom - 4,
                    },
                    open_lbl,
                    theme.brush_card,
                    theme.brush_border,
                    colors::ACCENT_BLUE,
                    theme,
                    HitAction::LoadSession(sess.id.clone()),
                    state.hovered_action.as_ref(),
                    chrome_hits,
                );
            }

            draw_button(
                hdc,
                RECT {
                    left: row.right - del_w - 6,
                    top: row.top + 4,
                    right: row.right - 6,
                    bottom: row.bottom - 4,
                },
                del_lbl,
                theme.brush_card,
                theme.brush_red,
                colors::ACCENT_RED,
                theme,
                HitAction::DeleteSession {
                    id: sess.id.clone(),
                    title: title_short,
                    size_bytes: sess.size_bytes,
                },
                state.hovered_action.as_ref(),
                chrome_hits,
            );

            ry += 38;
        }
    }

    let folder_lbl = "📂 Buka Folder Data";
    let folder_w = measure_button_width(hdc, theme.font_ui_small, folder_lbl, 10);
    draw_text_line(
        hdc,
        &RECT {
            left: pop.left + 12,
            top: pop.bottom - 34,
            right: pop.right - folder_w - 18,
            bottom: pop.bottom - 6,
        },
        &format!("Total ukuran sesi: {}", format_bytes(state.total_sessions_size_bytes)),
        theme.font_ui_small,
        colors::TEXT_SECONDARY,
        true,
    );
    draw_button(
        hdc,
        RECT {
            left: pop.right - folder_w - 10,
            top: pop.bottom - 34,
            right: pop.right - 10,
            bottom: pop.bottom - 6,
        },
        folder_lbl,
        theme.brush_bg,
        theme.brush_border,
        colors::INLINE_CODE,
        theme,
        HitAction::OpenSessionsFolder,
        state.hovered_action.as_ref(),
        chrome_hits,
    );
}

fn draw_model_picker_popover(
    hdc: HDC,
    comp_card: RECT,
    state: &AppState,
    theme: &ThemeResources,
    chrome_hits: &mut Vec<HitTarget>,
) {
    let pop_w = (comp_card.right - comp_card.left).min(520);
    let rows = state.discovered_models.len().clamp(1, 6) as i32;
    let pop_h = 44 + rows * 34 + 38;
    let pop = RECT {
        left: comp_card.left + 12,
        top: (comp_card.top - pop_h - 6).max(HEADER_TOTAL_HEIGHT + 8),
        right: comp_card.left + 12 + pop_w,
        bottom: comp_card.top - 6,
    };
    draw_brutalist_card(hdc, &pop, theme.brush_card, theme.brush_border_elevated, 1, 0, theme);

    let ref_lbl = if state.models_scanning {
        format!("{} Memindai{}", state.spinner_char(), state.dots())
    } else {
        "Refresh".to_string()
    };
    let ref_w = measure_button_width(hdc, theme.font_ui_small, &ref_lbl, 10);
    draw_text_line(
        hdc,
        &RECT { left: pop.left + 12, top: pop.top + 8, right: pop.right - ref_w - 18, bottom: pop.top + 28 },
        "Pilih Model Lokal Aktif",
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
        false,
    );
    let ref_rect = RECT {
        left: pop.right - ref_w - 10,
        top: pop.top + 6,
        right: pop.right - 10,
        bottom: pop.top + 30,
    };
    if state.models_scanning {
        draw_disabled_button(hdc, ref_rect, &ref_lbl, theme);
    } else {
        draw_button(
            hdc,
            ref_rect,
            &ref_lbl,
            theme.brush_bg,
            theme.brush_border,
            colors::ACCENT_BLUE,
            theme,
            HitAction::RefreshModels,
            state.hovered_action.as_ref(),
            chrome_hits,
        );
    }

    let mut ry = pop.top + 38;
    if state.discovered_models.is_empty() {
        draw_text_line(
            hdc,
            &RECT { left: pop.left + 12, top: ry, right: pop.right - 12, bottom: ry + 26 },
            "Belum ada model terdeteksi. Klik [Refresh].",
            theme.font_ui_small,
            colors::TEXT_SECONDARY,
            true,
        );
    } else {
        for (idx, m) in state.discovered_models.iter().take(6).enumerate() {
            let row = RECT { left: pop.left + 10, top: ry, right: pop.right - 10, bottom: ry + 30 };
            let is_active = m.id == state.base_model && m.provider == state.active_provider;
            draw_card(
                hdc,
                &row,
                theme.brush_bg,
                if is_active { theme.brush_green } else { theme.brush_border },
            );
            let bw = theme.draw_verified_badge(hdc, row.left + 8, row.top + 7, m.is_trained);
            let size_str = m.size_gb.map(|g| format!("{g:.1}GB")).unwrap_or_else(|| "?GB".to_string());
            let label = format!("{}  ·  {}  ·  {}  ·  {}", m.id, m.provider, size_str, m.ram_fit);
            draw_text_line_flags(
                hdc,
                &RECT { left: row.left + 14 + bw, top: row.top, right: row.right - 8, bottom: row.bottom },
                &label,
                theme.font_ui_small,
                if is_active { colors::ACCENT_GREEN } else { colors::TEXT_PRIMARY },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            chrome_hits.push(HitTarget {
                rect: row,
                action: HitAction::SelectModel(idx),
            });
            ry += 34;
        }
    }

    let trn_lbl = "Buka Models & Training →";
    let trn_w = measure_button_width(hdc, theme.font_ui_small, trn_lbl, 12);
    draw_button(
        hdc,
        RECT {
            left: pop.right - trn_w - 10,
            top: pop.bottom - 32,
            right: pop.right - 10,
            bottom: pop.bottom - 6,
        },
        trn_lbl,
        theme.brush_bg,
        theme.brush_blue,
        colors::ACCENT_BLUE,
        theme,
        HitAction::SelectTab(ActiveTab::Training),
        state.hovered_action.as_ref(),
        chrome_hits,
    );
}

fn draw_onboarding_screen(
    hdc: HDC,
    width: i32,
    height: i32,
    state: &AppState,
    theme: &ThemeResources,
    chrome_hits: &mut Vec<HitTarget>,
) {
    let card = onboarding_card_rect(width, height);
    draw_brutalist_card(hdc, &card, theme.brush_card, theme.brush_border, 2, 3, theme);

    if let Some(banner) = &theme.banner {
        let target = banner_target_rect(
            RECT {
                left: card.left + 40,
                top: card.top + 14,
                right: card.right - 40,
                bottom: card.top + 150,
            },
            280,
            124,
        );
        banner.draw_at(
            hdc,
            target.left,
            target.top,
            target.right - target.left,
            target.bottom - target.top,
        );
    }

    draw_text_centered(
        hdc,
        &RECT {
            left: card.left + 20,
            top: card.top + 144,
            right: card.right - 20,
            bottom: card.top + 168,
        },
        "Selamat datang di Raksaka Code — Setup Awal",
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
    );

    draw_text_line(
        hdc,
        &RECT {
            left: card.left + 24,
            top: card.top + 172,
            right: card.right - 24,
            bottom: card.top + 192,
        },
        "Nama Panggilan Anda (dipakai asisten):",
        theme.font_ui_small,
        colors::TEXT_SECONDARY,
        false,
    );

    // EDIT box sits at onboarding_name_edit_rect (top+195 .. top+225)
    draw_text_line(
        hdc,
        &RECT {
            left: card.left + 24,
            top: card.top + 238,
            right: card.right - 24,
            bottom: card.top + 258,
        },
        "Folder Workspace Proyek:",
        theme.font_ui_small,
        colors::TEXT_SECONDARY,
        false,
    );

    let pick_lbl = "Pilih Folder...";
    let pick_w = measure_button_width(hdc, theme.font_ui_small, pick_lbl, 10);
    let ws_box = RECT {
        left: card.left + 24,
        top: card.top + 262,
        right: card.right - pick_w - 34,
        bottom: card.top + 292,
    };
    draw_card(hdc, &ws_box, theme.brush_bg, theme.brush_border);
    let ws_str = state.workspace_path.to_string_lossy();
    draw_text_line_flags(
        hdc,
        &RECT {
            left: ws_box.left + 8,
            top: ws_box.top,
            right: ws_box.right - 8,
            bottom: ws_box.bottom,
        },
        &ws_str,
        theme.font_ui_small,
        colors::INLINE_CODE,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_PATH_ELLIPSIS | DT_NOPREFIX,
    );

    draw_button(
        hdc,
        RECT {
            left: card.right - pick_w - 24,
            top: card.top + 262,
            right: card.right - 24,
            bottom: card.top + 292,
        },
        pick_lbl,
        theme.brush_bg,
        theme.brush_border,
        colors::TEXT_PRIMARY,
        theme,
        HitAction::PickWorkspaceFolder,
        state.hovered_action.as_ref(),
        chrome_hits,
    );

    let start_lbl = "Mulai Raksaka Code →";
    let start_w = measure_button_width(hdc, theme.font_ui_small, start_lbl, 18);
    let start_x = card.left + ((card.right - card.left - start_w) / 2);
    draw_button(
        hdc,
        RECT {
            left: start_x,
            top: card.top + 314,
            right: start_x + start_w,
            bottom: card.top + 348,
        },
        start_lbl,
        theme.brush_bg,
        theme.brush_green,
        colors::ACCENT_GREEN,
        theme,
        HitAction::CompleteOnboarding,
        state.hovered_action.as_ref(),
        chrome_hits,
    );
}
