use raksaka_core::events::{AuditStatus, ToolApprovalCard};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    IntersectClipRect, RestoreDC, SaveDC, DT_LEFT, DT_NOPREFIX, DT_PATH_ELLIPSIS, DT_SINGLELINE,
    DT_VCENTER, HDC,
};

use crate::app_state::{AppState, BubbleBlock, BubbleRole, ChatBubble, HitAction, HitTarget};
use crate::theme::{banner_target_rect, colors, ThemeResources};
use crate::widgets::{
    draw_brutalist_card, draw_button, draw_card, draw_disabled_button, draw_text_centered,
    draw_text_line, draw_text_line_flags, draw_text_wrapped, fill_rect, measure_button_width,
    measure_text_wrapped,
};

pub fn draw_chat_viewport(
    hdc: HDC,
    viewport: RECT,
    state: &AppState,
    theme: &ThemeResources,
    chat_hits: &mut Vec<HitTarget>,
    chrome_hits: &mut Vec<HitTarget>,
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

    if state.bubbles.is_empty() && state.pending_approval.is_none() {
        draw_empty_home_state(hdc, viewport, state, theme, chrome_hits);
        unsafe {
            let _ = RestoreDC(hdc, saved);
        }
        return;
    }

    let pad_x = 18;
    let content_w = (viewport.right - viewport.left - pad_x * 2).max(200);
    let viewport_h = (viewport.bottom - viewport.top).max(40);

    // Measure total content height first so auto-scroll and max_scroll are exact.
    let mut total_content_h = 14;
    for (idx, bubble) in state.bubbles.iter().enumerate() {
        let is_active_last = idx + 1 == state.bubbles.len()
            && bubble.role == BubbleRole::Assistant
            && !matches!(
                state.lifecycle,
                raksaka_core::events::AgentLifecycleState::Idle
                    | raksaka_core::events::AgentLifecycleState::PausedForBreak
            );
        total_content_h += measure_bubble_height(hdc, content_w, state, bubble, is_active_last, theme) + 12;
    }
    if let Some(card) = &state.pending_approval {
        let diff_h = measure_text_wrapped(hdc, content_w - 24, &card.command_or_diff, theme.font_code);
        total_content_h += 92 + diff_h + 12;
    }
    let max_scroll = (total_content_h - viewport_h).max(0);
    state.chat_max_scroll.set(max_scroll);
    let scroll = if state.chat_auto_scroll {
        max_scroll
    } else {
        state.chat_scroll_offset.clamp(0, max_scroll)
    };

    let mut y = viewport.top + 14 - scroll;

    let total_bubbles = state.bubbles.len();
    for (idx, bubble) in state.bubbles.iter().enumerate() {
        let is_active_last = idx + 1 == total_bubbles
            && bubble.role == BubbleRole::Assistant
            && !matches!(
                state.lifecycle,
                raksaka_core::events::AgentLifecycleState::Idle
                    | raksaka_core::events::AgentLifecycleState::PausedForBreak
            );
        let h = draw_bubble(
            hdc,
            viewport.left + pad_x,
            y,
            content_w,
            viewport,
            state,
            bubble,
            is_active_last,
            theme,
            chat_hits,
        );
        y += h + 12;
    }

    if let Some(card) = &state.pending_approval {
        draw_approval_card(
            hdc,
            viewport.left + pad_x,
            y,
            content_w,
            viewport,
            card,
            theme,
            chat_hits,
        );
    }

    unsafe {
        let _ = RestoreDC(hdc, saved);
    }
}

fn push_clipped_hit(viewport: RECT, rect: RECT, action: HitAction, hits: &mut Vec<HitTarget>) {
    if rect.bottom <= viewport.top || rect.top >= viewport.bottom {
        return;
    }
    let clipped = RECT {
        left: rect.left.max(viewport.left),
        top: rect.top.max(viewport.top),
        right: rect.right.min(viewport.right),
        bottom: rect.bottom.min(viewport.bottom),
    };
    if clipped.right > clipped.left && clipped.bottom > clipped.top {
        hits.push(HitTarget {
            rect: clipped,
            action,
        });
    }
}

fn draw_empty_home_state(
    hdc: HDC,
    viewport: RECT,
    state: &AppState,
    theme: &ThemeResources,
    chrome_hits: &mut Vec<HitTarget>,
) {
    let vp_w = (viewport.right - viewport.left).max(240);
    let mut y = viewport.top + 18;

    // 1. Centered transparent RAKSAKA CODE banner image
    if let Some(banner) = &theme.banner {
        let target = banner_target_rect(
            RECT {
                left: viewport.left,
                top: y,
                right: viewport.right,
                bottom: viewport.bottom,
            },
            banner.width,
            banner.height,
        );
        banner.draw_at(
            hdc,
            target.left,
            target.top,
            target.right - target.left,
            target.bottom - target.top,
        );
        y = target.bottom + 10;
    }

    // 2. Personalized greeting + Clickable OpenCode-style Workspace Switcher + Verified Badge
    let greeting = format!("Halo, {}!", state.user_name);
    draw_text_centered(
        hdc,
        &RECT {
            left: viewport.left + 20,
            top: y,
            right: viewport.right - 20,
            bottom: y + 22,
        },
        &greeting,
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
    );
    y += 26;

    let ws_lbl = format!("📁 Workspace: {} · Ganti ▾", state.workspace_path.display());
    let ws_w = measure_button_width(hdc, theme.font_ui_small, &ws_lbl, 12).min((vp_w - 40).max(200));
    let ws_x = viewport.left + ((vp_w - ws_w) / 2).max(16);
    let ws_rect = RECT {
        left: ws_x,
        top: y,
        right: ws_x + ws_w,
        bottom: y + 26,
    };
    draw_card(hdc, &ws_rect, theme.brush_card, theme.brush_border);
    draw_text_line_flags(
        hdc,
        &RECT {
            left: ws_rect.left + 10,
            top: ws_rect.top,
            right: ws_rect.right - 10,
            bottom: ws_rect.bottom,
        },
        &ws_lbl,
        theme.font_ui_small,
        colors::INLINE_CODE,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_PATH_ELLIPSIS | DT_NOPREFIX,
    );
    chrome_hits.push(HitTarget {
        rect: ws_rect,
        action: HitAction::PickWorkspaceFolder,
    });
    y += 32;

    let badge_lbl = if state.active_is_trained {
        format!("Model terkalibrasi & siap digunakan ({})", state.model_name)
    } else {
        "Model belum ditraining — Buka halaman Training →".to_string()
    };
    let badge_w = measure_button_width(hdc, theme.font_ui_small, &badge_lbl, 12) + 22;
    let badge_x = viewport.left + ((vp_w - badge_w) / 2).max(16);
    let badge_rect = RECT {
        left: badge_x,
        top: y,
        right: badge_x + badge_w,
        bottom: y + 28,
    };
    draw_card(
        hdc,
        &badge_rect,
        theme.brush_card,
        if state.active_is_trained { theme.brush_blue } else { theme.brush_border },
    );
    let icon_w = theme.draw_verified_badge(
        hdc,
        badge_rect.left + 8,
        badge_rect.top + 6,
        state.active_is_trained,
    );
    draw_text_line(
        hdc,
        &RECT {
            left: badge_rect.left + 14 + icon_w,
            top: badge_rect.top,
            right: badge_rect.right - 8,
            bottom: badge_rect.bottom,
        },
        &badge_lbl,
        theme.font_ui_small,
        if state.active_is_trained { colors::ACCENT_BLUE } else { colors::TEXT_SECONDARY },
        true,
    );
    if !state.active_is_trained {
        chrome_hits.push(HitTarget {
            rect: badge_rect,
            action: HitAction::SelectTab(crate::app_state::ActiveTab::Training),
        });
    }
    y += 38;

    // 3. Calibration Banner (stays visible if needs_calibration or calibration_failed)
    if state.needs_calibration || state.calibration_failed {
        let card_w = (vp_w - 64).clamp(320, 720);
        let card_x = viewport.left + (vp_w - card_w) / 2;
        let fallback_msg = format!(
            "Model '{}' belum dikalibrasi. Klik tombol di kanan untuk bake 1-klik (0 MB duplikasi):",
            state.model_name
        );
        let msg = state.calibration_status.as_deref().unwrap_or(&fallback_msg);
        let btn_lbl = if state.calibrating_active {
            format!("{} Kalibrasi{}", state.spinner_char(), state.dots())
        } else {
            "⚡ 1-Click Calibrate & Bake".to_string()
        };
        let btn_w = measure_button_width(hdc, theme.font_ui_small, &btn_lbl, 12);
        let text_w = (card_w - btn_w - 36).max(140);
        let msg_h = measure_text_wrapped(hdc, text_w, msg, theme.font_ui_small);
        let card_h = (msg_h + 20).max(46);

        let card_rect = RECT {
            left: card_x,
            top: y,
            right: card_x + card_w,
            bottom: y + card_h,
        };
        let border = if state.calibration_failed {
            theme.brush_red
        } else {
            theme.brush_blue
        };
        let msg_color = if state.calibration_failed {
            colors::ACCENT_RED
        } else {
            colors::TEXT_PRIMARY
        };
        draw_brutalist_card(hdc, &card_rect, theme.brush_card, border, 3, 4, theme);
        draw_text_wrapped(
            hdc,
            &RECT {
                left: card_rect.left + 12,
                top: card_rect.top + 10,
                right: card_rect.right - btn_w - 22,
                bottom: card_rect.bottom - 8,
            },
            msg,
            theme.font_ui_small,
            msg_color,
        );
        let btn_rect = RECT {
            left: card_rect.right - btn_w - 10,
            top: card_rect.top + (card_h - 28) / 2,
            right: card_rect.right - 10,
            bottom: card_rect.top + (card_h - 28) / 2 + 28,
        };
        if state.calibrating_active {
            draw_disabled_button(hdc, btn_rect, &btn_lbl, theme);
        } else {
            draw_button(
                hdc,
                btn_rect,
                &btn_lbl,
                theme.brush_lime,
                theme.brush_black,
                colors::TEXT_DARK,
                theme,
                HitAction::RunCalibration,
                state.hovered_action.as_ref(),
                chrome_hits,
            );
        }
        y += card_h + 14;
    }

    // 4. 3 Clickable Quick-Start Prompt Chips
    let chips: [(&str, &str); 3] = [
        ("🔍 Cek struktur workspace ini", "Tolong cek struktur file dan kondisi project di workspace ini."),
        ("🛡 Audit keamanan kode (SAST)", "Lakukan audit keamanan defensif pada kode utama di workspace ini."),
        ("🧪 Jalankan test & cek error", "Cek apakah ada warning atau error build/test di workspace ini."),
    ];

    let widths: Vec<i32> = chips
        .iter()
        .map(|(lbl, _)| measure_button_width(hdc, theme.font_ui_small, lbl, 12))
        .collect();
    let total_w: i32 = widths.iter().sum::<i32>() + 16;
    let mut cx = viewport.left + ((vp_w - total_w) / 2).max(16);

    for ((lbl, prompt), w) in chips.iter().zip(widths.iter()) {
        if cx + *w > viewport.right - 12 {
            break;
        }
        let chip_rect = RECT {
            left: cx,
            top: y,
            right: cx + *w,
            bottom: y + 28,
        };
        draw_button(
            hdc,
            chip_rect,
            lbl,
            theme.brush_card,
            theme.brush_border,
            colors::INLINE_CODE,
            theme,
            HitAction::QuickPrompt(prompt),
            state.hovered_action.as_ref(),
            chrome_hits,
        );
        cx += *w + 8;
    }
}

fn measure_bubble_height(
    hdc: HDC,
    w: i32,
    state: &AppState,
    bubble: &ChatBubble,
    is_active_last: bool,
    theme: &ThemeResources,
) -> i32 {
    let inner_pad = 14;
    let text_w = (w - inner_pad * 2).max(120);
    let show_think_pill = bubble.think.has_thinking()
        || (is_active_last
            && state.lifecycle == raksaka_core::events::AgentLifecycleState::StreamingThinking);

    let mut total_h = 38;
    if show_think_pill {
        total_h += 30;
        if bubble.think_vis.is_visible() && bubble.think.has_thinking() {
            total_h += measure_text_wrapped(
                hdc,
                text_w - 18,
                bubble.think.thinking_text(),
                theme.font_ui_small,
            ) + 18;
        }
    }
    if bubble.image_attachment.is_some() {
        total_h += 24;
    }
    for block in &bubble.blocks {
        total_h += match block {
            BubbleBlock::PlainText(s) => {
                let txt = s.trim_end();
                if txt.is_empty() {
                    0
                } else {
                    measure_text_wrapped(hdc, text_w, txt, theme.font_ui) + 8
                }
            }
            BubbleBlock::Heading(h) => {
                measure_text_wrapped(hdc, text_w, h, theme.font_ui_bold) + 10
            }
            BubbleBlock::Bullet(b) => measure_text_wrapped(hdc, text_w, b, theme.font_ui) + 6,
            BubbleBlock::CodeBox { raw_code, .. } => {
                let code_h = measure_text_wrapped(hdc, text_w - 16, raw_code, theme.font_code);
                30 + code_h + 18
            }
            BubbleBlock::ToolPill { .. } => 26,
        };
    }
    if is_active_last {
        total_h += 24;
    }
    total_h + 16
}

#[allow(clippy::too_many_arguments)]
fn draw_bubble(
    hdc: HDC,
    x: i32,
    y: i32,
    w: i32,
    viewport: RECT,
    state: &AppState,
    bubble: &ChatBubble,
    is_active_last: bool,
    theme: &ThemeResources,
    hits: &mut Vec<HitTarget>,
) -> i32 {
    let inner_pad = 14;
    let text_w = (w - inner_pad * 2).max(120);
    let show_think_pill = bubble.think.has_thinking()
        || (is_active_last
            && state.lifecycle == raksaka_core::events::AgentLifecycleState::StreamingThinking);

    let total_h = measure_bubble_height(hdc, w, state, bubble, is_active_last, theme);

    if y + total_h < viewport.top || y > viewport.bottom {
        return total_h;
    }

    let card_rect = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + total_h,
    };
    let (bg, left_accent) = match bubble.role {
        BubbleRole::User => (theme.brush_user_bubble, theme.brush_blue),
        BubbleRole::Assistant => (theme.brush_card, theme.brush_lime),
        BubbleRole::SystemNotice => (theme.brush_card, theme.brush_yellow),
    };
    draw_brutalist_card(hdc, &card_rect, bg, theme.brush_border, 2, 4, theme);
    let accent_bar = RECT {
        left: card_rect.left + 2,
        top: card_rect.top + 2,
        right: card_rect.left + 8,
        bottom: card_rect.bottom - 2,
    };
    fill_rect(hdc, &accent_bar, left_accent);

    let mut cy = y + 12;
    let (role_label, role_bg, role_fg) = match bubble.role {
        BubbleRole::User => ("USER", theme.brush_blue, colors::TEXT_DARK),
        BubbleRole::Assistant => ("RAKSAKA", theme.brush_lime, colors::TEXT_DARK),
        BubbleRole::SystemNotice => ("SISTEM", theme.brush_yellow, colors::TEXT_DARK),
    };
    let role_w = measure_button_width(hdc, theme.font_ui_small_bold, role_label, 10);
    let role_rect = RECT {
        left: x + inner_pad,
        top: cy,
        right: x + inner_pad + role_w,
        bottom: cy + 20,
    };
    crate::widgets::draw_solid_badge(
        hdc,
        role_rect,
        role_label,
        role_bg,
        theme.brush_black,
        role_fg,
        theme,
    );

    if let Some(audit) = &bubble.audit_result {
        let actual_str = if audit.actual_by_engine.is_empty() {
            "Direct".to_string()
        } else {
            audit.actual_by_engine.join(", ")
        };
        let (badge, badge_color) = match audit.status {
            AuditStatus::Verified => (
                format!("Skills: {actual_str}  [✓ Verified]"),
                colors::ACCENT_GREEN,
            ),
            AuditStatus::Mismatch | AuditStatus::MissingHeader => (
                format!("[⚠ Aktual: {actual_str}]"),
                colors::ACCENT_YELLOW,
            ),
        };
        draw_text_line(
            hdc,
            &RECT {
                left: x + inner_pad + role_w + 10,
                top: cy,
                right: x + w - inner_pad,
                bottom: cy + 20,
            },
            &badge,
            theme.font_ui_small,
            badge_color,
            false,
        );
    }
    cy += 24;

    if let Some(img) = &bubble.image_attachment {
        let name = img.file_name().and_then(|n| n.to_str()).unwrap_or("gambar");
        draw_text_line(
            hdc,
            &RECT {
                left: x + inner_pad,
                top: cy,
                right: x + w - inner_pad,
                bottom: cy + 18,
            },
            &format!("🖼 Lampiran: {name}"),
            theme.font_ui_small,
            colors::INLINE_CODE,
            false,
        );
        cy += 24;
    }

    if show_think_pill {
        let visible = bubble.think_vis.is_visible();
        let secs = bubble.think.elapsed_ms() as f64 / 1000.0;
        let tok = bubble.think.token_count();
        let pill_text = if is_active_last
            && state.lifecycle == raksaka_core::events::AgentLifecycleState::StreamingThinking
        {
            let toggle = if visible { "Sembunyikan" } else { "Tampilkan" };
            format!(
                "{} Thinking{} ({secs:.1}s · {tok} tok)  [{toggle}]",
                state.spinner_char(),
                state.dots()
            )
        } else if visible {
            format!("▾ Thought for {secs:.1}s ({tok} tok)  [Sembunyikan]")
        } else {
            format!("▸ Thought for {secs:.1}s ({tok} tok)  [Lihat]")
        };

        let pill_rect = RECT {
            left: x + inner_pad,
            top: cy,
            right: x + w - inner_pad,
            bottom: cy + 24,
        };
        draw_brutalist_card(
            hdc,
            &pill_rect,
            theme.brush_yellow,
            theme.brush_black,
            2,
            3,
            theme,
        );
        draw_text_line(
            hdc,
            &RECT {
                left: pill_rect.left + 10,
                top: pill_rect.top,
                right: pill_rect.right - 8,
                bottom: pill_rect.bottom,
            },
            &pill_text,
            theme.font_ui_small_bold,
            colors::TEXT_DARK,
            true,
        );
        push_clipped_hit(
            viewport,
            pill_rect,
            HitAction::ToggleThinkingMessage(bubble.id),
            hits,
        );
        cy += 30;

        if visible && bubble.think.has_thinking() {
            let think_h = measure_text_wrapped(
                hdc,
                text_w - 16,
                bubble.think.thinking_text(),
                theme.font_ui_small,
            );
            let box_rect = RECT {
                left: x + inner_pad,
                top: cy,
                right: x + w - inner_pad,
                bottom: cy + think_h + 10,
            };
            draw_card(hdc, &box_rect, theme.brush_composer, theme.brush_border);
            let accent = RECT {
                left: box_rect.left,
                top: box_rect.top,
                right: box_rect.left + 3,
                bottom: box_rect.bottom,
            };
            crate::widgets::fill_rect(hdc, &accent, theme.brush_blue);
            draw_text_wrapped(
                hdc,
                &RECT {
                    left: box_rect.left + 12,
                    top: box_rect.top + 5,
                    right: box_rect.right - 8,
                    bottom: box_rect.bottom - 5,
                },
                bubble.think.thinking_text(),
                theme.font_ui_small,
                colors::TEXT_SECONDARY,
            );
            cy += think_h + 16;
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
                draw_text_wrapped(
                    hdc,
                    &RECT {
                        left: x + inner_pad,
                        top: cy,
                        right: x + w - inner_pad,
                        bottom: cy + bh,
                    },
                    txt,
                    theme.font_ui,
                    colors::TEXT_PRIMARY,
                );
                cy += bh + 6;
            }
            BubbleBlock::Heading(h) => {
                let bh = measure_text_wrapped(hdc, text_w, h, theme.font_ui_bold);
                draw_text_wrapped(
                    hdc,
                    &RECT {
                        left: x + inner_pad,
                        top: cy,
                        right: x + w - inner_pad,
                        bottom: cy + bh,
                    },
                    h,
                    theme.font_ui_bold,
                    colors::TEXT_PRIMARY,
                );
                cy += bh + 8;
            }
            BubbleBlock::Bullet(b) => {
                let bh = measure_text_wrapped(hdc, text_w, b, theme.font_ui);
                draw_text_wrapped(
                    hdc,
                    &RECT {
                        left: x + inner_pad,
                        top: cy,
                        right: x + w - inner_pad,
                        bottom: cy + bh,
                    },
                    b,
                    theme.font_ui,
                    colors::TEXT_PRIMARY,
                );
                cy += bh + 4;
            }
            BubbleBlock::ToolPill {
                tool_name,
                summary,
                success,
            } => {
                let pill_rect = RECT {
                    left: x + inner_pad,
                    top: cy,
                    right: x + w - inner_pad,
                    bottom: cy + 22,
                };
                let (border, fg, icon) = if *success {
                    (theme.brush_green, colors::ACCENT_GREEN, "✓")
                } else {
                    (theme.brush_red, colors::ACCENT_RED, "✗")
                };
                draw_card(hdc, &pill_rect, theme.brush_code, border);
                draw_text_line(
                    hdc,
                    &RECT {
                        left: pill_rect.left + 8,
                        top: pill_rect.top,
                        right: pill_rect.right - 8,
                        bottom: pill_rect.bottom,
                    },
                    &format!("[Tool {icon}] {tool_name}: {summary}"),
                    theme.font_ui_small,
                    fg,
                    true,
                );
                cy += 26;
            }
            BubbleBlock::CodeBox { lang, raw_code } => {
                let code_h = measure_text_wrapped(hdc, text_w - 16, raw_code, theme.font_code);
                let box_h = 30 + code_h + 10;
                let box_rect = RECT {
                    left: x + inner_pad,
                    top: cy,
                    right: x + w - inner_pad,
                    bottom: cy + box_h,
                };
                draw_card(hdc, &box_rect, theme.brush_code, theme.brush_border);

                let copy_lbl = "[Salin Kode]";
                let copy_w = measure_button_width(hdc, theme.font_ui_small, copy_lbl, 8);
                let lang_label = if lang.is_empty() { "code" } else { lang.as_str() };
                draw_text_line(
                    hdc,
                    &RECT {
                        left: box_rect.left + 8,
                        top: box_rect.top + 4,
                        right: box_rect.right - copy_w - 14,
                        bottom: box_rect.top + 24,
                    },
                    lang_label,
                    theme.font_ui_small,
                    colors::TEXT_SECONDARY,
                    true,
                );

                let copy_rect = RECT {
                    left: box_rect.right - copy_w - 6,
                    top: box_rect.top + 3,
                    right: box_rect.right - 6,
                    bottom: box_rect.top + 25,
                };
                draw_card(hdc, &copy_rect, theme.brush_card, theme.brush_border);
                draw_text_centered(hdc, &copy_rect, copy_lbl, theme.font_ui_small, colors::INLINE_CODE);
                push_clipped_hit(
                    viewport,
                    copy_rect,
                    HitAction::CopyCode {
                        bubble_id: bubble.id,
                        block_idx: idx,
                    },
                    hits,
                );

                draw_text_wrapped(
                    hdc,
                    &RECT {
                        left: box_rect.left + 8,
                        top: box_rect.top + 30,
                        right: box_rect.right - 8,
                        bottom: box_rect.bottom - 6,
                    },
                    raw_code,
                    theme.font_code,
                    colors::INLINE_CODE,
                );
                cy += box_h + 8;
            }
        }
    }

    if is_active_last {
        let spin = state.spinner_char();
        let dots = state.dots();
        let status_msg = if !state.processing_stage_label.is_empty()
            && state.lifecycle != raksaka_core::events::AgentLifecycleState::AwaitingApproval
        {
            format!("{spin} {}{dots}", state.processing_stage_label)
        } else {
            match state.lifecycle {
                raksaka_core::events::AgentLifecycleState::RoutingSkills => {
                    format!("{spin} Memilih skill{dots}")
                }
                raksaka_core::events::AgentLifecycleState::LoadingModel => {
                    format!("{spin} Memuat model ke RAM (tunggu sebentar){dots}")
                }
                raksaka_core::events::AgentLifecycleState::StreamingThinking => {
                    format!("{spin} Sedang berpikir{dots}")
                }
                raksaka_core::events::AgentLifecycleState::ExecutingTool => {
                    format!("{spin} Menjalankan tool{dots}")
                }
                raksaka_core::events::AgentLifecycleState::StreamingAnswer => {
                    format!("{spin} Menulis jawaban{dots}")
                }
                raksaka_core::events::AgentLifecycleState::AwaitingApproval => {
                    "⏸ Menunggu persetujuan tool...".to_string()
                }
                _ => format!("{spin} Memproses{dots}"),
            }
        };
        draw_text_line(
            hdc,
            &RECT {
                left: x + inner_pad,
                top: cy,
                right: x + w - inner_pad,
                bottom: cy + 20,
            },
            &status_msg,
            theme.font_ui_small,
            colors::ACCENT_YELLOW,
            true,
        );
    }

    total_h
}

#[allow(clippy::too_many_arguments)]
fn draw_approval_card(
    hdc: HDC,
    x: i32,
    y: i32,
    w: i32,
    viewport: RECT,
    card: &ToolApprovalCard,
    theme: &ThemeResources,
    hits: &mut Vec<HitTarget>,
) -> i32 {
    let diff_h = measure_text_wrapped(hdc, w - 24, &card.command_or_diff, theme.font_code);
    let total_h = 90 + diff_h;
    if y + total_h < viewport.top || y > viewport.bottom {
        return total_h;
    }

    let rect = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + total_h,
    };
    draw_brutalist_card(hdc, &rect, theme.brush_card, theme.brush_yellow, 3, 4, theme);

    draw_text_line(
        hdc,
        &RECT {
            left: x + 12,
            top: y + 8,
            right: x + w - 12,
            bottom: y + 28,
        },
        &format!("⚠ Persetujuan Diperlukan: {} — {}", card.tool_name, card.summary),
        theme.font_ui_bold,
        colors::ACCENT_YELLOW,
        false,
    );

    draw_text_wrapped(
        hdc,
        &RECT {
            left: x + 12,
            top: y + 32,
            right: x + w - 12,
            bottom: y + 32 + diff_h,
        },
        &card.command_or_diff,
        theme.font_code,
        colors::TEXT_PRIMARY,
    );

    let btn_y = y + total_h - 36;
    let app_lbl = "[✓ Setujui Sekali]";
    let app_w = measure_button_width(hdc, theme.font_ui_small, app_lbl, 10);
    let approve_rect = RECT {
        left: x + 12,
        top: btn_y,
        right: x + 12 + app_w,
        bottom: btn_y + 26,
    };
    draw_card(hdc, &approve_rect, theme.brush_bg, theme.brush_green);
    draw_text_centered(hdc, &approve_rect, app_lbl, theme.font_ui_small, colors::ACCENT_GREEN);
    push_clipped_hit(
        viewport,
        approve_rect,
        HitAction::ApproveTool {
            call_id: card.call_id.clone(),
            approved: true,
        },
        hits,
    );

    let rej_lbl = "[✗ Tolak]";
    let rej_w = measure_button_width(hdc, theme.font_ui_small, rej_lbl, 10);
    let reject_rect = RECT {
        left: approve_rect.right + 10,
        top: btn_y,
        right: approve_rect.right + 10 + rej_w,
        bottom: btn_y + 26,
    };
    draw_card(hdc, &reject_rect, theme.brush_bg, theme.brush_red);
    draw_text_centered(hdc, &reject_rect, rej_lbl, theme.font_ui_small, colors::ACCENT_RED);
    push_clipped_hit(
        viewport,
        reject_rect,
        HitAction::ApproveTool {
            call_id: card.call_id.clone(),
            approved: false,
        },
        hits,
    );

    total_h
}
