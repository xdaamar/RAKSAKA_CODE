use raksaka_core::events::{AgentLifecycleState, PaceMode};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{DT_LEFT, DT_NOPREFIX, DT_PATH_ELLIPSIS, DT_SINGLELINE, DT_VCENTER, HDC};

use crate::app_state::{AppState, HitAction, HitTarget};
use crate::theme::{banner_target_rect, colors, ThemeResources};
use crate::widgets::chat_view::draw_chat_viewport;
use crate::widgets::status_strip::HEADER_TOTAL_HEIGHT;
use crate::widgets::{
    draw_button, draw_card, draw_text_centered, draw_text_line, draw_text_line_flags,
    measure_button_width,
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
        top: HEADER_TOTAL_HEIGHT,
        right: width,
        bottom: chat_bottom.max(HEADER_TOTAL_HEIGHT + 40),
    };
    draw_chat_viewport(hdc, chat_rect, state, theme, chat_hits, chrome_hits);

    // Modern OpenCode-style Bottom Composer Card
    draw_card(hdc, &comp_card, theme.brush_composer, theme.brush_border);

    let bar_y = comp_card.bottom - 34;
    let bar_h = 26;
    let mut lx = comp_card.left + 12;

    let img_lbl = "+ Gambar";
    let img_w = measure_button_width(hdc, theme.font_ui_small, img_lbl, 10);
    draw_button(
        hdc,
        RECT { left: lx, top: bar_y, right: lx + img_w, bottom: bar_y + bar_h },
        img_lbl,
        theme.brush_card,
        theme.brush_border,
        colors::INLINE_CODE,
        theme,
        HitAction::ImportImage,
        chrome_hits,
    );
    lx += img_w + 8;

    let think_lbl = if state.thinking_visible_global {
        "Thinking: Show"
    } else {
        "Thinking: Hide"
    };
    let think_w = measure_button_width(hdc, theme.font_ui_small, think_lbl, 10);
    draw_button(
        hdc,
        RECT { left: lx, top: bar_y, right: lx + think_w, bottom: bar_y + bar_h },
        think_lbl,
        theme.brush_card,
        theme.brush_border,
        colors::TEXT_SECONDARY,
        theme,
        HitAction::ToggleThinkingGlobal,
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
        theme.brush_card,
        theme.brush_border,
        colors::ACCENT_BLUE,
        theme,
        HitAction::TogglePaceMode,
        chrome_hits,
    );
    lx += pace_w + 8;

    let undo_lbl = "↩ Undo";
    let undo_w = measure_button_width(hdc, theme.font_ui_small, undo_lbl, 10);
    draw_button(
        hdc,
        RECT { left: lx, top: bar_y, right: lx + undo_w, bottom: bar_y + bar_h },
        undo_lbl,
        theme.brush_card,
        theme.brush_border,
        colors::TEXT_PRIMARY,
        theme,
        HitAction::UndoTurn,
        chrome_hits,
    );

    // Right-aligned context-aware primary controls
    let mut rx = comp_card.right - 12;
    let send_lbl = "Kirim (Enter)";
    let send_w = measure_button_width(hdc, theme.font_ui_small, send_lbl, 12);
    draw_button(
        hdc,
        RECT { left: rx - send_w, top: bar_y, right: rx, bottom: bar_y + bar_h },
        send_lbl,
        theme.brush_card,
        theme.brush_green,
        colors::ACCENT_GREEN,
        theme,
        HitAction::SendPrompt,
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
            theme.brush_card,
            theme.brush_green,
            colors::ACCENT_GREEN,
            theme,
            HitAction::Resume,
            chrome_hits,
        );
        rx -= res_w + 8;

        let unl_lbl = "Unload Model";
        let unl_w = measure_button_width(hdc, theme.font_ui_small, unl_lbl, 10);
        draw_button(
            hdc,
            RECT { left: rx - unl_w, top: bar_y, right: rx, bottom: bar_y + bar_h },
            unl_lbl,
            theme.brush_card,
            theme.brush_yellow,
            colors::ACCENT_YELLOW,
            theme,
            HitAction::UnloadModel,
            chrome_hits,
        );
    } else if state.lifecycle != AgentLifecycleState::Idle {
        let pause_lbl = "⏸ Pause / Break";
        let pause_w = measure_button_width(hdc, theme.font_ui_small, pause_lbl, 10);
        draw_button(
            hdc,
            RECT { left: rx - pause_w, top: bar_y, right: rx, bottom: bar_y + bar_h },
            pause_lbl,
            theme.brush_card,
            theme.brush_yellow,
            colors::ACCENT_YELLOW,
            theme,
            HitAction::PauseBreak,
            chrome_hits,
        );
    }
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
    draw_card(hdc, &card, theme.brush_card, theme.brush_border);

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
        chrome_hits,
    );
}
