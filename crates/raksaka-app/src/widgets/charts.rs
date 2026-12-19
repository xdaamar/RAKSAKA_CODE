use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    FillRect, LineTo, MoveToEx, SelectObject, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
    DT_SINGLELINE, DT_VCENTER, HDC, HPEN,
};

use crate::theme::{colors, ThemeResources};
use crate::widgets::{
    draw_brutalist_card, draw_card, draw_text_line, draw_text_line_flags, measure_button_width,
};

/// Draw a Kali/`btop`-style segmented vertical-block progress bar.
pub fn draw_btop_segmented_bar(
    hdc: HDC,
    rect: RECT,
    label: &str,
    value_text: &str,
    ratio: f32,
    theme: &ThemeResources,
) {
    crate::widgets::draw_rounded_card(hdc, &rect, theme.brush_bg, theme.brush_border, 8, theme);

    let clamped = ratio.clamp(0.0, 1.0);
    let inner_total_w = (rect.right - rect.left - 16).max(60);
    let measured_lbl = measure_button_width(hdc, theme.font_ui_small, label, 0);
    let lbl_w = measured_lbl.min((inner_total_w * 42) / 100);

    let label_rect = RECT {
        left: rect.left + 8,
        top: rect.top + 2,
        right: rect.left + 8 + lbl_w,
        bottom: rect.top + 22,
    };
    draw_text_line_flags(
        hdc,
        &label_rect,
        label,
        theme.font_ui_small,
        colors::TEXT_SECONDARY,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    let val_color = if clamped >= 0.85 {
        colors::ACCENT_RED
    } else if clamped >= 0.65 {
        colors::ACCENT_YELLOW
    } else {
        colors::ACCENT_GREEN
    };
    let val_rect = RECT {
        left: label_rect.right + 6,
        top: rect.top + 2,
        right: rect.right - 8,
        bottom: rect.top + 22,
    };
    draw_text_line_flags(
        hdc,
        &val_rect,
        value_text,
        theme.font_code,
        val_color,
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    // Segmented neon blocks track
    let track = RECT {
        left: rect.left + 8,
        top: rect.top + 24,
        right: rect.right - 8,
        bottom: rect.bottom - 5,
    };
    draw_card(hdc, &track, theme.brush_code, theme.brush_border);

    let inner_w = (track.right - track.left - 4).max(10);
    let segments = 24;
    let gap = 2;
    let seg_w = ((inner_w - gap * (segments - 1)) / segments).max(2);
    let active_count = ((clamped * segments as f32).round() as i32).clamp(0, segments);

    for i in 0..active_count {
        let sx = track.left + 2 + i * (seg_w + gap);
        let seg_rect = RECT {
            left: sx,
            top: track.top + 2,
            right: (sx + seg_w).min(track.right - 2),
            bottom: track.bottom - 2,
        };
        let seg_ratio = (i + 1) as f32 / segments as f32;
        let brush = if seg_ratio >= 0.85 {
            theme.brush_red
        } else if seg_ratio >= 0.65 {
            theme.brush_yellow
        } else if seg_ratio >= 0.35 {
            theme.brush_green
        } else {
            theme.brush_blue
        };
        unsafe {
            let _ = FillRect(hdc, &seg_rect, brush);
        }
    }
}

/// Draw a lightweight ring-buffer sparkline graph in GDI with `btop`-style gridlines.
#[allow(clippy::too_many_arguments)]
pub fn draw_sparkline(
    hdc: HDC,
    rect: RECT,
    title: &str,
    current_value: &str,
    samples: &[f32],
    max_val: f32,
    pen: HPEN,
    theme: &ThemeResources,
) {
    draw_brutalist_card(hdc, &rect, theme.brush_card, theme.brush_border, 2, 2, theme);

    let title_rect = RECT {
        left: rect.left + 10,
        top: rect.top + 6,
        right: rect.right - 10,
        bottom: rect.top + 24,
    };
    draw_text_line(
        hdc,
        &title_rect,
        &format!("{title}: {current_value}"),
        theme.font_ui_small,
        colors::TEXT_PRIMARY,
        false,
    );

    let plot = RECT {
        left: rect.left + 10,
        top: rect.top + 28,
        right: rect.right - 10,
        bottom: rect.bottom - 8,
    };
    if plot.right <= plot.left || plot.bottom <= plot.top {
        return;
    }

    let plot_w = (plot.right - plot.left) as f32;
    let plot_h = (plot.bottom - plot.top) as f32;

    // Subtle btop-style horizontal & vertical gridlines
    unsafe {
        let old_pen = SelectObject(hdc, theme.pen_border);
        for frac in [0.25_f32, 0.5, 0.75] {
            let gy = plot.bottom - (frac * plot_h) as i32;
            let _ = MoveToEx(hdc, plot.left, gy, None);
            let _ = LineTo(hdc, plot.right, gy);
        }
        for frac in [0.25_f32, 0.5, 0.75] {
            let gx = plot.left + (frac * plot_w) as i32;
            let _ = MoveToEx(hdc, gx, plot.top, None);
            let _ = LineTo(hdc, gx, plot.bottom);
        }
        SelectObject(hdc, old_pen);
    }

    if samples.len() < 2 {
        return;
    }

    let denom = max_val.max(1.0);
    let step_x = plot_w / (samples.len() - 1) as f32;

    unsafe {
        let old_pen = SelectObject(hdc, pen);
        for (i, &val) in samples.iter().enumerate() {
            let clamped = (val / denom).clamp(0.0, 1.0);
            let px = plot.left + (i as f32 * step_x) as i32;
            let py = plot.bottom - (clamped * plot_h) as i32;
            if i == 0 {
                let _ = MoveToEx(hdc, px, py, None);
            } else {
                let _ = LineTo(hdc, px, py);
            }
        }
        SelectObject(hdc, old_pen);
    }
}
