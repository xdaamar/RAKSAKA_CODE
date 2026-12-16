use raksaka_core::events::{AgentLifecycleState, PaceMode};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HDC;

use crate::app_state::{AppState, HitAction, HitTarget};
use crate::theme::{colors, ThemeResources};
use crate::widgets::chat_view::draw_chat_viewport;
use crate::widgets::status_strip::HEADER_TOTAL_HEIGHT;
use crate::widgets::{draw_button, draw_card, draw_text_line};

pub const TOOLBAR_HEIGHT: i32 = 38;
pub const INPUT_BAR_HEIGHT: i32 = 76;

pub fn input_edit_rect(width: i32, height: i32) -> RECT {
    RECT {
        left: 14,
        top: height - INPUT_BAR_HEIGHT + 8,
        right: (width - 120).max(200),
        bottom: height - 10,
    }
}

pub fn draw_workspace_tab(
    hdc: HDC,
    width: i32,
    height: i32,
    state: &AppState,
    theme: &ThemeResources,
    hits: &mut Vec<HitTarget>,
) {
    let mut top_y = HEADER_TOTAL_HEIGHT;

    // Toolbar
    let toolbar_rect = RECT {
        left: 0,
        top: top_y,
        right: width,
        bottom: top_y + TOOLBAR_HEIGHT,
    };
    draw_card(hdc, &toolbar_rect, theme.brush_card, theme.brush_border);

    let mut x = 12;
    let btn_y = top_y + 6;
    let btn_h = 26;

    let think_lbl = if state.thinking_visible_global {
        "👁 Thinking: Show"
    } else {
        "👁 Thinking: Hide"
    };
    draw_button(
        hdc,
        RECT { left: x, top: btn_y, right: x + 130, bottom: btn_y + btn_h },
        think_lbl,
        theme.brush_bg,
        theme.brush_border,
        colors::TEXT_PRIMARY,
        theme,
        HitAction::ToggleThinkingGlobal,
        hits,
    );
    x += 138;

    let pace_lbl = match state.pace_mode {
        PaceMode::Fast => "⚡ Pace: Fast",
        PaceMode::Deep => "🧠 Pace: Deep",
    };
    draw_button(
        hdc,
        RECT { left: x, top: btn_y, right: x + 115, bottom: btn_y + btn_h },
        pace_lbl,
        theme.brush_bg,
        theme.brush_border,
        colors::ACCENT_BLUE,
        theme,
        HitAction::TogglePaceMode,
        hits,
    );
    x += 123;

    if state.lifecycle == AgentLifecycleState::PausedForBreak {
        draw_button(
            hdc,
            RECT { left: x, top: btn_y, right: x + 95, bottom: btn_y + btn_h },
            "▶ Resume",
            theme.brush_bg,
            theme.brush_green,
            colors::ACCENT_GREEN,
            theme,
            HitAction::Resume,
            hits,
        );
        x += 103;
        draw_button(
            hdc,
            RECT { left: x, top: btn_y, right: x + 135, bottom: btn_y + btn_h },
            "🧊 Unload Model",
            theme.brush_bg,
            theme.brush_yellow,
            colors::ACCENT_YELLOW,
            theme,
            HitAction::UnloadModel,
            hits,
        );
        x += 143;
    } else {
        draw_button(
            hdc,
            RECT { left: x, top: btn_y, right: x + 125, bottom: btn_y + btn_h },
            "⏸ Pause / Break",
            theme.brush_bg,
            theme.brush_yellow,
            colors::ACCENT_YELLOW,
            theme,
            HitAction::PauseBreak,
            hits,
        );
        x += 133;
    }

    draw_button(
        hdc,
        RECT { left: x, top: btn_y, right: x + 125, bottom: btn_y + btn_h },
        "↩ Undo Last Turn",
        theme.brush_bg,
        theme.brush_border,
        colors::TEXT_PRIMARY,
        theme,
        HitAction::UndoTurn,
        hits,
    );
    x += 133;

    draw_button(
        hdc,
        RECT { left: x, top: btn_y, right: x + 95, bottom: btn_y + btn_h },
        "🖼 Gambar",
        theme.brush_bg,
        theme.brush_border,
        colors::INLINE_CODE,
        theme,
        HitAction::ImportImage,
        hits,
    );

    top_y += TOOLBAR_HEIGHT;

    // Optional onboarding calibration banner (FR-03.1)
    if state.needs_calibration {
        let banner_h = 38;
        let banner = RECT {
            left: 12,
            top: top_y + 6,
            right: width - 12,
            bottom: top_y + 6 + banner_h,
        };
        draw_card(hdc, &banner, theme.brush_card, theme.brush_blue);
        draw_text_line(
            hdc,
            &RECT {
                left: banner.left + 12,
                top: banner.top,
                right: banner.right - 230,
                bottom: banner.bottom,
            },
            "Model terkalibrasi 'raksaka-qwen3.5:9b' belum terdeteksi. Jalankan kalibrasi 1-klik (0 MB duplikasi):",
            theme.font_ui_small,
            colors::TEXT_PRIMARY,
            true,
        );
        draw_button(
            hdc,
            RECT {
                left: banner.right - 220,
                top: banner.top + 6,
                right: banner.right - 10,
                bottom: banner.bottom - 6,
            },
            "⚡ 1-Click Calibrate & Bake Brain",
            theme.brush_bg,
            theme.brush_green,
            colors::ACCENT_GREEN,
            theme,
            HitAction::RunCalibration,
            hits,
        );
        top_y += banner_h + 10;
    }

    // Optional pending image chip or toast
    let mut bottom_reserved = INPUT_BAR_HEIGHT;
    if let Some(img) = &state.pending_image {
        bottom_reserved += 26;
        let chip_y = height - bottom_reserved + 2;
        let name = img.file_name().and_then(|n| n.to_str()).unwrap_or("image");
        draw_text_line(
            hdc,
            &RECT { left: 14, top: chip_y, right: width - 110, bottom: chip_y + 22 },
            &format!("📎 Gambar siap dikirim: {name} (Ctrl+V / Drag & Drop aktif)"),
            theme.font_ui_small,
            colors::INLINE_CODE,
            true,
        );
        draw_button(
            hdc,
            RECT { left: width - 98, top: chip_y, right: width - 14, bottom: chip_y + 22 },
            "[Hapus]",
            theme.brush_card,
            theme.brush_border,
            colors::ACCENT_RED,
            theme,
            HitAction::ClearImage,
            hits,
        );
    } else if let Some(toast) = &state.toast_message {
        bottom_reserved += 24;
        let ty = height - bottom_reserved + 2;
        draw_text_line(
            hdc,
            &RECT { left: 14, top: ty, right: width - 14, bottom: ty + 20 },
            toast,
            theme.font_ui_small,
            colors::ACCENT_YELLOW,
            true,
        );
    }

    // Chat Viewport
    let chat_rect = RECT {
        left: 0,
        top: top_y,
        right: width,
        bottom: (height - bottom_reserved).max(top_y + 40),
    };
    draw_chat_viewport(hdc, chat_rect, state, theme, hits);

    // Send Button next to EDIT box
    let edit_r = input_edit_rect(width, height);
    let send_rect = RECT {
        left: edit_r.right + 10,
        top: edit_r.top,
        right: width - 14,
        bottom: edit_r.bottom,
    };
    draw_button(
        hdc,
        send_rect,
        "Kirim (Enter)",
        theme.brush_card,
        theme.brush_green,
        colors::ACCENT_GREEN,
        theme,
        HitAction::SendPrompt,
        hits,
    );
}
