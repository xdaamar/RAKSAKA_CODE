use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{LineTo, MoveToEx, SelectObject, HDC, HPEN};

use crate::theme::{colors, ThemeResources};
use crate::widgets::{draw_card, draw_text_line};

/// Draw a lightweight ring-buffer sparkline graph in GDI (zero heap allocations).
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
    draw_card(hdc, &rect, theme.brush_card, theme.brush_border);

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
    if samples.len() < 2 || plot.right <= plot.left || plot.bottom <= plot.top {
        return;
    }

    let plot_w = (plot.right - plot.left) as f32;
    let plot_h = (plot.bottom - plot.top) as f32;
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
