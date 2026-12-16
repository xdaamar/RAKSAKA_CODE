pub mod charts;
pub mod chat_view;
pub mod status_strip;

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    DrawTextW, FillRect, FrameRect, SelectObject, SetBkMode, SetTextColor, DT_CALCRECT,
    DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, HBRUSH, HDC, HFONT,
    TRANSPARENT,
};

use crate::app_state::{HitAction, HitTarget};
use crate::theme::{colors, wide, ThemeResources};

pub fn fill_rect(hdc: HDC, rect: &RECT, brush: HBRUSH) {
    unsafe {
        let _ = FillRect(hdc, rect, brush);
    }
}

pub fn draw_card(hdc: HDC, rect: &RECT, fill: HBRUSH, border: HBRUSH) {
    unsafe {
        let _ = FillRect(hdc, rect, fill);
        let _ = FrameRect(hdc, rect, border);
    }
}

pub fn draw_text_line(
    hdc: HDC,
    rect: &RECT,
    text: &str,
    font: HFONT,
    color: COLORREF,
    center_v: bool,
) {
    unsafe {
        let old_font = SelectObject(hdc, font);
        let _ = SetBkMode(hdc, TRANSPARENT);
        let _ = SetTextColor(hdc, color);
        let mut r = *rect;
        let mut w = wide(text);
        let len = w.len() - 1;
        let mut flags = DT_LEFT | DT_SINGLELINE | DT_NOPREFIX;
        if center_v {
            flags |= DT_VCENTER;
        }
        let _ = DrawTextW(hdc, &mut w[..len], &mut r, flags);
        SelectObject(hdc, old_font);
    }
}

pub fn draw_text_wrapped(
    hdc: HDC,
    rect: &RECT,
    text: &str,
    font: HFONT,
    color: COLORREF,
) -> i32 {
    unsafe {
        let old_font = SelectObject(hdc, font);
        let _ = SetBkMode(hdc, TRANSPARENT);
        let _ = SetTextColor(hdc, color);
        let mut r = *rect;
        let mut w = wide(text);
        let len = w.len() - 1;
        let h = DrawTextW(
            hdc,
            &mut w[..len],
            &mut r,
            DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
        );
        SelectObject(hdc, old_font);
        h
    }
}

pub fn measure_text_wrapped(hdc: HDC, width: i32, text: &str, font: HFONT) -> i32 {
    if text.is_empty() {
        return 18;
    }
    unsafe {
        let old_font = SelectObject(hdc, font);
        let mut r = RECT {
            left: 0,
            top: 0,
            right: width.max(40),
            bottom: 0,
        };
        let mut w = wide(text);
        let len = w.len() - 1;
        let h = DrawTextW(
            hdc,
            &mut w[..len],
            &mut r,
            DT_CALCRECT | DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
        );
        SelectObject(hdc, old_font);
        h.max(18)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_button(
    hdc: HDC,
    rect: RECT,
    label: &str,
    bg_brush: HBRUSH,
    border_brush: HBRUSH,
    text_color: COLORREF,
    theme: &ThemeResources,
    action: HitAction,
    hits: &mut Vec<HitTarget>,
) {
    draw_card(hdc, &rect, bg_brush, border_brush);
    let inner = RECT {
        left: rect.left + 8,
        top: rect.top,
        right: rect.right - 6,
        bottom: rect.bottom,
    };
    draw_text_line(hdc, &inner, label, theme.font_ui_small, text_color, true);
    hits.push(HitTarget { rect, action });
}

pub fn color_for_health(level: raksaka_core::events::HealthLevel) -> COLORREF {
    match level {
        raksaka_core::events::HealthLevel::Normal => colors::ACCENT_GREEN,
        raksaka_core::events::HealthLevel::Advisory => colors::ACCENT_YELLOW,
        raksaka_core::events::HealthLevel::BreakRecommended => colors::ACCENT_RED,
    }
}
