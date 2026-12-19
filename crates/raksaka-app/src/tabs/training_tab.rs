use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HDC};

use crate::app_state::{AppState, HitAction, HitTarget};
use crate::theme::{colors, ThemeResources};
use crate::widgets::charts::draw_btop_segmented_bar;
use crate::widgets::status_strip::HEADER_TOTAL_HEIGHT;
use crate::widgets::{
    draw_brutalist_card, draw_button, draw_card, draw_disabled_button, draw_solid_badge,
    draw_text_line, draw_text_line_flags, measure_button_width,
};

pub fn draw_training_tab(
    hdc: HDC,
    width: i32,
    height: i32,
    state: &AppState,
    theme: &ThemeResources,
    hits: &mut Vec<HitTarget>,
) {
    let pad = 14;
    let top_y = HEADER_TOTAL_HEIGHT + 12;
    let body_h = (height - top_y - 12).max(240);
    let total_w = (width - pad * 2).max(400);
    let left_w = (total_w * 42 / 100).max(260);
    let right_x = pad + left_w + 12;
    let right_w = (width - pad - right_x).max(280);

    // =========================================================================
    // LEFT COLUMN (~42%): Detected Local Models Roster
    // =========================================================================
    let roster_rect = RECT {
        left: pad,
        top: top_y,
        right: pad + left_w,
        bottom: top_y + body_h,
    };
    draw_brutalist_card(hdc, &roster_rect, theme.brush_card, theme.brush_border, 1, 0, theme);

    let ref_lbl = if state.models_scanning {
        format!("{} Memindai{}", state.spinner_char(), state.dots())
    } else {
        "Refresh Scan".to_string()
    };
    let ref_w = measure_button_width(hdc, theme.font_ui_small, &ref_lbl, 10);
    draw_text_line(
        hdc,
        &RECT {
            left: roster_rect.left + 12,
            top: roster_rect.top + 10,
            right: roster_rect.right - ref_w - 18,
            bottom: roster_rect.top + 30,
        },
        "Model Lokal Terdeteksi",
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
        false,
    );
    let ref_rect = RECT {
        left: roster_rect.right - ref_w - 10,
        top: roster_rect.top + 8,
        right: roster_rect.right - 10,
        bottom: roster_rect.top + 32,
    };
    if state.models_scanning {
        draw_disabled_button(hdc, ref_rect, &ref_lbl, theme);
    } else {
        draw_button(
            hdc,
            ref_rect,
            &ref_lbl,
            theme.brush_sky_bg,
            theme.brush_sky_border,
            colors::ACCENT_BLUE,
            theme,
            HitAction::RefreshModels,
            state.hovered_action.as_ref(),
            hits,
        );
    }

    let prov_summary = if state.active_providers.is_empty() {
        "Provider aktif: Memindai Ollama / LM Studio / llama.cpp...".to_string()
    } else {
        format!("Provider aktif: {}", state.active_providers.join(" · "))
    };
    draw_text_line_flags(
        hdc,
        &RECT {
            left: roster_rect.left + 12,
            top: roster_rect.top + 34,
            right: roster_rect.right - 12,
            bottom: roster_rect.top + 52,
        },
        &prov_summary,
        theme.font_ui_small,
        colors::TEXT_SECONDARY,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    let mut my = roster_rect.top + 58;
    let card_h = 74;
    if state.discovered_models.is_empty() {
        draw_text_line(
            hdc,
            &RECT {
                left: roster_rect.left + 12,
                top: my + 8,
                right: roster_rect.right - 12,
                bottom: my + 30,
            },
            "Belum ada model lokal terdeteksi. Klik [Refresh Scan].",
            theme.font_ui_small,
            colors::TEXT_SECONDARY,
            false,
        );
    } else {
        for (idx, m) in state.discovered_models.iter().enumerate() {
            if my + card_h > roster_rect.bottom - 8 {
                break;
            }
            let is_active = m.id == state.base_model && m.provider == state.active_provider;
            let is_target = idx == state.training_target_idx;
            let card = RECT {
                left: roster_rect.left + 10,
                top: my,
                right: roster_rect.right - 10,
                bottom: my + card_h - 6,
            };
            let border = if is_active {
                theme.brush_green
            } else if is_target {
                theme.brush_blue
            } else {
                theme.brush_border
            };
            draw_brutalist_card(hdc, &card, theme.brush_bg, border, 2, 2, theme);

            let badge_w = theme.draw_verified_badge(hdc, card.left + 8, card.top + 8, m.is_trained);
            draw_text_line_flags(
                hdc,
                &RECT {
                    left: card.left + 12 + badge_w,
                    top: card.top + 6,
                    right: card.right - 10,
                    bottom: card.top + 26,
                },
                &m.id,
                theme.font_ui_bold,
                colors::TEXT_PRIMARY,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );

            let size_str = m
                .size_gb
                .map(|g| format!("{g:.1} GB"))
                .unwrap_or_else(|| "ukuran ?".to_string());
            let stale_tag = if m.is_stale { " · Perlu Re-Training" } else { "" };
            let meta = format!("{} · {} · {}{}", m.provider, size_str, m.ram_fit, stale_tag);
            let meta_col = if m.ram_fit.contains("Risiko") || m.is_stale {
                colors::ACCENT_YELLOW
            } else {
                colors::TEXT_SECONDARY
            };
            draw_text_line_flags(
                hdc,
                &RECT {
                    left: card.left + 10,
                    top: card.top + 26,
                    right: card.right - 10,
                    bottom: card.top + 42,
                },
                &meta,
                theme.font_ui_small,
                meta_col,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );

            let act_lbl = if is_active { "✓ Aktif" } else { "Pilih Aktif" };
            let act_w = measure_button_width(hdc, theme.font_ui_small, act_lbl, 8);
            let act_rect = RECT {
                left: card.left + 10,
                top: card.bottom - 24,
                right: card.left + 10 + act_w,
                bottom: card.bottom - 4,
            };
            if is_active {
                draw_solid_badge(
                    hdc,
                    act_rect,
                    act_lbl,
                    theme.brush_mint_bg,
                    theme.brush_mint_border,
                    colors::ACCENT_GREEN,
                    theme,
                );
            } else {
                draw_button(
                    hdc,
                    act_rect,
                    act_lbl,
                    theme.brush_button,
                    theme.brush_border,
                    colors::TEXT_PRIMARY,
                    theme,
                    HitAction::SelectModel(idx),
                    state.hovered_action.as_ref(),
                    hits,
                );
            }

            let tgt_lbl = if is_target { "● Target Training" } else { "Target Training" };
            let tgt_w = measure_button_width(hdc, theme.font_ui_small, tgt_lbl, 8);
            let tgt_rect = RECT {
                left: card.left + 16 + act_w,
                top: card.bottom - 24,
                right: card.left + 16 + act_w + tgt_w,
                bottom: card.bottom - 4,
            };
            if is_target {
                draw_solid_badge(
                    hdc,
                    tgt_rect,
                    tgt_lbl,
                    theme.brush_violet_bg,
                    theme.brush_violet_border,
                    colors::ACCENT_VIOLET,
                    theme,
                );
            } else {
                draw_button(
                    hdc,
                    tgt_rect,
                    tgt_lbl,
                    theme.brush_card,
                    theme.brush_border,
                    colors::INLINE_CODE,
                    theme,
                    HitAction::SelectTrainingTarget(idx),
                    state.hovered_action.as_ref(),
                    hits,
                );
            }

            my += card_h;
        }
    }

    // =========================================================================
    // RIGHT COLUMN TOP (~44%): System Stability & Process RAM Advisor
    // =========================================================================
    let top_panel_h = (body_h * 44 / 100).max(150);
    let adv_rect = RECT {
        left: right_x,
        top: top_y,
        right: right_x + right_w,
        bottom: top_y + top_panel_h,
    };
    draw_brutalist_card(hdc, &adv_rect, theme.brush_card, theme.brush_border, 1, 0, theme);

    let scan_lbl = "Scan Proses";
    let scan_w = measure_button_width(hdc, theme.font_ui_small, scan_lbl, 10);
    draw_text_line(
        hdc,
        &RECT {
            left: adv_rect.left + 12,
            top: adv_rect.top + 8,
            right: adv_rect.right - scan_w - 18,
            bottom: adv_rect.top + 28,
        },
        "Stabilitas Sistem & Process RAM Advisor",
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
        false,
    );
    draw_button(
        hdc,
        RECT {
            left: adv_rect.right - scan_w - 10,
            top: adv_rect.top + 6,
            right: adv_rect.right - 10,
            bottom: adv_rect.top + 30,
        },
        scan_lbl,
        theme.brush_sky_bg,
        theme.brush_sky_border,
        colors::ACCENT_BLUE,
        theme,
        HitAction::RefreshProcesses,
        state.hovered_action.as_ref(),
        hits,
    );

    let ram_ratio =
        state.hardware.ram_used_mb as f32 / state.hardware.ram_usable_mb.max(1) as f32;
    draw_btop_segmented_bar(
        hdc,
        RECT {
            left: adv_rect.left + 10,
            top: adv_rect.top + 32,
            right: adv_rect.right - 10,
            bottom: adv_rect.top + 74,
        },
        "HEADROOM RAM",
        &format!(
            "Tersedia {:.1} / {:.1} GB",
            state.hardware.ram_avail_mb as f64 / 1024.0,
            state.hardware.ram_usable_mb as f64 / 1024.0
        ),
        ram_ratio,
        theme,
    );

    draw_text_line_flags(
        hdc,
        &RECT {
            left: adv_rect.left + 12,
            top: adv_rect.top + 77,
            right: adv_rect.right - 12,
            bottom: adv_rect.top + 95,
        },
        &state.process_advisor_recommendation,
        theme.font_ui_small,
        colors::ACCENT_YELLOW,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    let mut py = adv_rect.top + 99;
    let prow_h = 28;
    for proc_item in &state.heavy_processes {
        if py + prow_h > adv_rect.bottom - 6 {
            break;
        }
        let prow = RECT {
            left: adv_rect.left + 10,
            top: py,
            right: adv_rect.right - 10,
            bottom: py + prow_h - 2,
        };

        if proc_item.is_pinned_llm {
            draw_brutalist_card(hdc, &prow, theme.brush_bg, theme.brush_blue, 2, 0, theme);
            let badge_lbl = "📌 Proses LLM (Dilindungi)";
            let badge_w = measure_button_width(hdc, theme.font_ui_small, badge_lbl, 8);

            draw_text_line_flags(
                hdc,
                &RECT {
                    left: prow.left + 8,
                    top: prow.top,
                    right: prow.right - badge_w - 14,
                    bottom: prow.bottom,
                },
                &format!(
                    "📌 {} (PID {}) — {} MB",
                    proc_item.name, proc_item.pid, proc_item.rss_mb
                ),
                theme.font_code,
                colors::INLINE_CODE,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );

            let badge_rect = RECT {
                left: prow.right - badge_w - 6,
                top: prow.top + 2,
                right: prow.right - 6,
                bottom: prow.bottom - 2,
            };
            draw_solid_badge(
                hdc,
                badge_rect,
                badge_lbl,
                theme.brush_amber_bg,
                theme.brush_amber_border,
                colors::ACCENT_YELLOW,
                theme,
            );
        } else {
            draw_card(hdc, &prow, theme.brush_bg, theme.brush_border);

            let kill_lbl = "Paksa Tutup";
            let kill_w = measure_button_width(hdc, theme.font_ui_small, kill_lbl, 8);
            let safe_lbl = "Tutup Aman";
            let safe_w = measure_button_width(hdc, theme.font_ui_small, safe_lbl, 8);

            draw_text_line_flags(
                hdc,
                &RECT {
                    left: prow.left + 8,
                    top: prow.top,
                    right: prow.right - safe_w - kill_w - 20,
                    bottom: prow.bottom,
                },
                &format!(
                    "{} (PID {}) — {} MB",
                    proc_item.name, proc_item.pid, proc_item.rss_mb
                ),
                theme.font_code,
                colors::TEXT_PRIMARY,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );

            draw_button(
                hdc,
                RECT {
                    left: prow.right - kill_w - safe_w - 12,
                    top: prow.top + 2,
                    right: prow.right - kill_w - 12,
                    bottom: prow.bottom - 2,
                },
                safe_lbl,
                theme.brush_card,
                theme.brush_border,
                colors::ACCENT_GREEN,
                theme,
                HitAction::CloseProcessSafe(proc_item.pid),
                state.hovered_action.as_ref(),
                hits,
            );
            draw_button(
                hdc,
                RECT {
                    left: prow.right - kill_w - 6,
                    top: prow.top + 2,
                    right: prow.right - 6,
                    bottom: prow.bottom - 2,
                },
                kill_lbl,
                theme.brush_card,
                theme.brush_red,
                colors::ACCENT_RED,
                theme,
                HitAction::ForceKillProcess {
                    pid: proc_item.pid,
                    name: proc_item.name.clone(),
                },
                state.hovered_action.as_ref(),
                hits,
            );
        }

        py += prow_h;
    }

    // =========================================================================
    // RIGHT COLUMN BOTTOM (~56%): 5-Stage Training Console
    // =========================================================================
    let train_top = adv_rect.bottom + 10;
    let train_rect = RECT {
        left: right_x,
        top: train_top,
        right: right_x + right_w,
        bottom: top_y + body_h,
    };
    draw_brutalist_card(hdc, &train_rect, theme.brush_card, theme.brush_border, 2, 2, theme);

    let target_model = state
        .discovered_models
        .get(state.training_target_idx)
        .map(|m| format!("{} ({})", m.id, m.provider))
        .unwrap_or_else(|| format!("{} ({})", state.base_model, state.active_provider));

    draw_text_line_flags(
        hdc,
        &RECT {
            left: train_rect.left + 12,
            top: train_rect.top + 6,
            right: train_rect.right - 12,
            bottom: train_rect.top + 24,
        },
        &format!("5-Stage Training Console — Target: {target_model} · User: {}", state.user_name),
        theme.font_ui_bold,
        colors::TEXT_PRIMARY,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
    let opt_summary = format!(
        "Tier: {} · KV: {} · Ctx: {} · Keep: {} · Threads: {} · Batch: {} · KeepAlive: {}",
        state.opt_tier,
        state.opt_kv_quant,
        state.opt_num_ctx,
        state.opt_num_keep,
        state.opt_num_thread,
        state.opt_num_batch,
        state.opt_keep_alive,
    );
    draw_text_line_flags(
        hdc,
        &RECT {
            left: train_rect.left + 12,
            top: train_rect.top + 24,
            right: train_rect.right - 12,
            bottom: train_rect.top + 40,
        },
        &opt_summary,
        theme.font_ui_small,
        colors::INLINE_CODE,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    let (act_lbl, act_bg, act_border, act_col, act) = if state.training_in_progress {
        (
            "✕ Batalkan Training",
            theme.brush_rose_bg,
            theme.brush_rose_border,
            colors::ACCENT_RED,
            HitAction::CancelTraining,
        )
    } else {
        (
            "⚡ Mulai Training & Kalibrasi",
            theme.brush_indigo,
            theme.brush_indigo,
            colors::TEXT_WHITE,
            HitAction::StartTraining,
        )
    };
    let act_w = measure_button_width(hdc, theme.font_ui_small, act_lbl, 14);
    draw_button(
        hdc,
        RECT {
            left: train_rect.left + 12,
            top: train_rect.top + 48,
            right: train_rect.left + 12 + act_w,
            bottom: train_rect.top + 76,
        },
        act_lbl,
        act_bg,
        act_border,
        act_col,
        theme,
        act,
        state.hovered_action.as_ref(),
        hits,
    );

    let dots = if state.training_in_progress {
        state.dots()
    } else {
        ""
    };

    draw_btop_segmented_bar(
        hdc,
        RECT {
            left: train_rect.left + 20 + act_w,
            top: train_rect.top + 44,
            right: train_rect.right - 10,
            bottom: train_rect.top + 86,
        },
        "PROGRESS",
        &format!("{}% · {}{}", state.training_percent, state.training_stage, dots),
        state.training_percent as f32 / 100.0,
        theme,
    );

    let log_box = RECT {
        left: train_rect.left + 10,
        top: train_rect.top + 92,
        right: train_rect.right - 10,
        bottom: train_rect.bottom - 10,
    };
    draw_card(hdc, &log_box, theme.brush_code, theme.brush_border);

    let mut ly = log_box.top + 8;
    let row_h = 18;
    if state.training_in_progress && ly + row_h <= log_box.bottom - 6 {
        draw_text_line_flags(
            hdc,
            &RECT {
                left: log_box.left + 8,
                top: ly,
                right: log_box.right - 8,
                bottom: ly + row_h,
            },
            &format!("{} Sedang memproses ({}){}", state.spinner_char(), state.training_stage, dots),
            theme.font_code,
            colors::ACCENT_YELLOW,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        ly += row_h;
    }

    for line in state.training_logs.iter().rev() {
        if ly + row_h > log_box.bottom - 6 {
            break;
        }
        let line_color = if line.contains("[SELESAI") {
            colors::ACCENT_GREEN
        } else if line.contains("[GAGAL") || line.contains("ERROR") {
            colors::ACCENT_RED
        } else {
            colors::TEXT_PRIMARY
        };
        draw_text_line_flags(
            hdc,
            &RECT {
                left: log_box.left + 8,
                top: ly,
                right: log_box.right - 8,
                bottom: ly + row_h,
            },
            line,
            theme.font_code,
            line_color,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        ly += row_h;
    }
}
