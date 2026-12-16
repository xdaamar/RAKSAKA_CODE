use raksaka_core::events::{AuditStatus, ToolApprovalCard};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{IntersectClipRect, RestoreDC, SaveDC, HDC};

use crate::app_state::{AppState, BubbleBlock, BubbleRole, ChatBubble, HitAction, HitTarget};
use crate::theme::{colors, ThemeResources, WELCOME_ASCII_BANNER};
use crate::widgets::{
    draw_button, draw_card, draw_text_line, draw_text_wrapped, measure_text_wrapped,
};

pub fn draw_chat_viewport(
    hdc: HDC,
    viewport: RECT,
    state: &AppState,
    theme: &ThemeResources,
    hits: &mut Vec<HitTarget>,
) {
    let saved = unsafe { SaveDC(hdc) };
    unsafe {
        let _ = IntersectClipRect(
            hdc,
            viewport.left,
            viewport.top,
            viewport.right,
            viewport.bottom,
        );
    }

    let pad_x = 14;
    let content_w = (viewport.right - viewport.left - pad_x * 2).max(200);
    let mut y = viewport.top + 10 - state.chat_scroll_offset;

    if state.bubbles.is_empty() && state.pending_approval.is_none() {
        draw_welcome_banner(hdc, viewport, theme);
        unsafe {
            let _ = RestoreDC(hdc, saved);
        }
        return;
    }

    for bubble in &state.bubbles {
        let h = draw_bubble(
            hdc,
            viewport.left + pad_x,
            y,
            content_w,
            viewport.top,
            viewport.bottom,
            bubble,
            theme,
            hits,
        );
        y += h + 10;
    }

    if let Some(card) = &state.pending_approval {
        let h = draw_approval_card(
            hdc,
            viewport.left + pad_x,
            y,
            content_w,
            card,
            theme,
            hits,
        );
        let _ = h;
    }

    unsafe {
        let _ = RestoreDC(hdc, saved);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_bubble(
    hdc: HDC,
    x: i32,
    y: i32,
    w: i32,
    clip_top: i32,
    clip_bottom: i32,
    bubble: &ChatBubble,
    theme: &ThemeResources,
    hits: &mut Vec<HitTarget>,
) -> i32 {
    let inner_pad = 12;
    let text_w = (w - inner_pad * 2).max(120);

    // Measure height first
    let mut total_h = 26; // header row
    if bubble.think.has_thinking() {
        total_h += 26;
        if bubble.think_vis.is_visible() {
            total_h += measure_text_wrapped(hdc, text_w, bubble.think.thinking_text(), theme.font_ui_small) + 10;
        }
    }
    if bubble.image_attachment.is_some() {
        total_h += 22;
    }
    for block in &bubble.blocks {
        total_h += match block {
            BubbleBlock::PlainText(s) => {
                measure_text_wrapped(hdc, text_w, s.trim_end(), theme.font_ui) + 6
            }
            BubbleBlock::Heading(h) => {
                measure_text_wrapped(hdc, text_w, h, theme.font_ui_bold) + 8
            }
            BubbleBlock::Bullet(b) => measure_text_wrapped(hdc, text_w, b, theme.font_ui) + 4,
            BubbleBlock::CodeBox { raw_code, .. } => {
                let code_h = measure_text_wrapped(hdc, text_w - 16, raw_code, theme.font_code);
                28 + code_h + 14
            }
        };
    }
    total_h += 10;

    if y + total_h < clip_top || y > clip_bottom {
        return total_h;
    }

    let card_rect = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + total_h,
    };
    let bg = match bubble.role {
        BubbleRole::User => theme.brush_user_bubble,
        BubbleRole::Assistant | BubbleRole::SystemNotice => theme.brush_card,
    };
    draw_card(hdc, &card_rect, bg, theme.brush_border);

    let mut cy = y + 8;
    let (role_label, role_color) = match bubble.role {
        BubbleRole::User => ("Tuan Damar", colors::ACCENT_BLUE),
        BubbleRole::Assistant => ("Raksaka", colors::ACCENT_GREEN),
        BubbleRole::SystemNotice => ("Sistem", colors::TEXT_SECONDARY),
    };
    let role_rect = RECT {
        left: x + inner_pad,
        top: cy,
        right: x + 160,
        bottom: cy + 18,
    };
    draw_text_line(hdc, &role_rect, role_label, theme.font_ui_bold, role_color, false);

    if let Some(audit) = &bubble.audit_result {
        let (badge, badge_color) = match audit.status {
            AuditStatus::Verified => (
                "[✓ Terverifikasi Engine]".to_string(),
                colors::ACCENT_GREEN,
            ),
            AuditStatus::Mismatch | AuditStatus::MissingHeader => (
                format!("[⚠ Aktual Engine: {}]", audit.actual_by_engine.join(", ")),
                colors::ACCENT_YELLOW,
            ),
        };
        let badge_rect = RECT {
            left: x + 165,
            top: cy,
            right: x + w - inner_pad,
            bottom: cy + 18,
        };
        draw_text_line(hdc, &badge_rect, &badge, theme.font_ui_small, badge_color, false);
    }
    cy += 22;

    if let Some(img) = &bubble.image_attachment {
        let img_rect = RECT {
            left: x + inner_pad,
            top: cy,
            right: x + w - inner_pad,
            bottom: cy + 18,
        };
        let name = img.file_name().and_then(|n| n.to_str()).unwrap_or("gambar");
        draw_text_line(
            hdc,
            &img_rect,
            &format!("🖼 Lampiran: {name}"),
            theme.font_ui_small,
            colors::INLINE_CODE,
            false,
        );
        cy += 22;
    }

    if bubble.think.has_thinking() {
        let visible = bubble.think_vis.is_visible();
        let pill_rect = RECT {
            left: x + inner_pad,
            top: cy,
            right: x + w - inner_pad,
            bottom: cy + 22,
        };
        let pill_text = bubble.think.pill_label(visible);
        draw_button(
            hdc,
            pill_rect,
            &pill_text,
            theme.brush_bg,
            theme.brush_border,
            colors::TEXT_SECONDARY,
            theme,
            HitAction::ToggleThinkingMessage(bubble.id),
            hits,
        );
        cy += 26;

        if visible {
            let think_h = measure_text_wrapped(
                hdc,
                text_w,
                bubble.think.thinking_text(),
                theme.font_ui_small,
            );
            let think_rect = RECT {
                left: x + inner_pad + 6,
                top: cy,
                right: x + w - inner_pad,
                bottom: cy + think_h,
            };
            draw_text_wrapped(
                hdc,
                &think_rect,
                bubble.think.thinking_text(),
                theme.font_ui_small,
                colors::TEXT_SECONDARY,
            );
            cy += think_h + 10;
        }
    }

    for (idx, block) in bubble.blocks.iter().enumerate() {
        match block {
            BubbleBlock::PlainText(s) => {
                let txt = s.trim_end();
                if txt.is_empty() {
                    continue;
                }
                let bh = measure_text_wrapped(hdc, text_w, txt, theme.font_ui);
                let r = RECT {
                    left: x + inner_pad,
                    top: cy,
                    right: x + w - inner_pad,
                    bottom: cy + bh,
                };
                draw_text_wrapped(hdc, &r, txt, theme.font_ui, colors::TEXT_PRIMARY);
                cy += bh + 6;
            }
            BubbleBlock::Heading(h) => {
                let bh = measure_text_wrapped(hdc, text_w, h, theme.font_ui_bold);
                let r = RECT {
                    left: x + inner_pad,
                    top: cy,
                    right: x + w - inner_pad,
                    bottom: cy + bh,
                };
                draw_text_wrapped(hdc, &r, h, theme.font_ui_bold, colors::TEXT_PRIMARY);
                cy += bh + 8;
            }
            BubbleBlock::Bullet(b) => {
                let bh = measure_text_wrapped(hdc, text_w, b, theme.font_ui);
                let r = RECT {
                    left: x + inner_pad,
                    top: cy,
                    right: x + w - inner_pad,
                    bottom: cy + bh,
                };
                draw_text_wrapped(hdc, &r, b, theme.font_ui, colors::TEXT_PRIMARY);
                cy += bh + 4;
            }
            BubbleBlock::CodeBox { lang, raw_code } => {
                let code_h = measure_text_wrapped(hdc, text_w - 16, raw_code, theme.font_code);
                let box_h = 28 + code_h + 10;
                let box_rect = RECT {
                    left: x + inner_pad,
                    top: cy,
                    right: x + w - inner_pad,
                    bottom: cy + box_h,
                };
                draw_card(hdc, &box_rect, theme.brush_code, theme.brush_border);

                let lang_rect = RECT {
                    left: box_rect.left + 8,
                    top: box_rect.top + 4,
                    right: box_rect.right - 110,
                    bottom: box_rect.top + 22,
                };
                let lang_label = if lang.is_empty() { "code" } else { lang.as_str() };
                draw_text_line(
                    hdc,
                    &lang_rect,
                    lang_label,
                    theme.font_ui_small,
                    colors::TEXT_SECONDARY,
                    true,
                );

                let copy_rect = RECT {
                    left: box_rect.right - 98,
                    top: box_rect.top + 3,
                    right: box_rect.right - 6,
                    bottom: box_rect.top + 23,
                };
                draw_button(
                    hdc,
                    copy_rect,
                    "[Salin Kode]",
                    theme.brush_card,
                    theme.brush_border,
                    colors::INLINE_CODE,
                    theme,
                    HitAction::CopyCode {
                        bubble_id: bubble.id,
                        block_idx: idx,
                    },
                    hits,
                );

                let code_rect = RECT {
                    left: box_rect.left + 8,
                    top: box_rect.top + 28,
                    right: box_rect.right - 8,
                    bottom: box_rect.bottom - 6,
                };
                draw_text_wrapped(
                    hdc,
                    &code_rect,
                    raw_code,
                    theme.font_code,
                    colors::INLINE_CODE,
                );
                cy += box_h + 8;
            }
        }
    }

    total_h
}

fn draw_approval_card(
    hdc: HDC,
    x: i32,
    y: i32,
    w: i32,
    card: &ToolApprovalCard,
    theme: &ThemeResources,
    hits: &mut Vec<HitTarget>,
) -> i32 {
    let diff_h = measure_text_wrapped(hdc, w - 24, &card.command_or_diff, theme.font_code);
    let total_h = 88 + diff_h;
    let rect = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + total_h,
    };
    draw_card(hdc, &rect, theme.brush_card, theme.brush_yellow);

    let title_rect = RECT {
        left: x + 12,
        top: y + 8,
        right: x + w - 12,
        bottom: y + 28,
    };
    draw_text_line(
        hdc,
        &title_rect,
        &format!("⚠ Persetujuan Diperlukan: {} — {}", card.tool_name, card.summary),
        theme.font_ui_bold,
        colors::ACCENT_YELLOW,
        false,
    );

    let diff_rect = RECT {
        left: x + 12,
        top: y + 32,
        right: x + w - 12,
        bottom: y + 32 + diff_h,
    };
    draw_text_wrapped(
        hdc,
        &diff_rect,
        &card.command_or_diff,
        theme.font_code,
        colors::TEXT_PRIMARY,
    );

    let btn_y = y + total_h - 36;
    let approve_rect = RECT {
        left: x + 12,
        top: btn_y,
        right: x + 150,
        bottom: btn_y + 26,
    };
    draw_button(
        hdc,
        approve_rect,
        "[✓ Setujui Sekali]",
        theme.brush_bg,
        theme.brush_green,
        colors::ACCENT_GREEN,
        theme,
        HitAction::ApproveTool {
            call_id: card.call_id.clone(),
            approved: true,
        },
        hits,
    );

    let reject_rect = RECT {
        left: x + 162,
        top: btn_y,
        right: x + 250,
        bottom: btn_y + 26,
    };
    draw_button(
        hdc,
        reject_rect,
        "[✗ Tolak]",
        theme.brush_bg,
        theme.brush_red,
        colors::ACCENT_RED,
        theme,
        HitAction::ApproveTool {
            call_id: card.call_id.clone(),
            approved: false,
        },
        hits,
    );

    total_h
}

fn draw_welcome_banner(hdc: HDC, viewport: RECT, theme: &ThemeResources) {
    let pad_x = 24;
    let text_w = (viewport.right - viewport.left - pad_x * 2).max(200);
    let banner_h = measure_text_wrapped(hdc, text_w, WELCOME_ASCII_BANNER, theme.font_code);
    let avail_h = (viewport.bottom - viewport.top).max(100);
    let top_y = viewport.top + ((avail_h - banner_h - 44).max(16) / 2);

    let banner_rect = RECT {
        left: viewport.left + pad_x,
        top: top_y,
        right: viewport.right - pad_x,
        bottom: top_y + banner_h + 4,
    };
    draw_text_wrapped(
        hdc,
        &banner_rect,
        WELCOME_ASCII_BANNER,
        theme.font_code,
        colors::ACCENT_RED,
    );

    let quick_start = "Siap membantu Tuan Damar — tulis perintah di bawah (Enter kirim · Shift+Enter baris baru · Ctrl+V / Drag & Drop gambar · Ctrl+P Pause).";
    let qs_rect = RECT {
        left: viewport.left + pad_x,
        top: banner_rect.bottom + 10,
        right: viewport.right - pad_x,
        bottom: banner_rect.bottom + 36,
    };
    draw_text_wrapped(
        hdc,
        &qs_rect,
        quick_start,
        theme.font_ui_small,
        colors::TEXT_SECONDARY,
    );
}
