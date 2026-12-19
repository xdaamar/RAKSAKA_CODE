pub mod charts;
pub mod chat_view;
pub mod status_strip;

use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    DrawTextW, FillRect, FrameRect, GetTextExtentPoint32W, RoundRect, SelectObject, SetBkMode,
    SetTextColor, DT_CALCRECT, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    DT_WORDBREAK, HBRUSH, HDC, HFONT, TRANSPARENT,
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

/// Pure-GDI smooth rounded rectangle with 1px hairline border (0px shadow, zero extra RAM).
pub fn draw_rounded_card(
    hdc: HDC,
    rect: &RECT,
    bg: HBRUSH,
    border: HBRUSH,
    radius_px: i32,
    theme: &ThemeResources,
) {
    unsafe {
        let pen = theme.pen_for_brush(border);
        let old_brush = SelectObject(hdc, bg);
        let old_pen = SelectObject(hdc, pen);
        let diameter = (radius_px * 2).max(2);
        let _ = RoundRect(
            hdc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            diameter,
            diameter,
        );
        SelectObject(hdc, old_pen);
        SelectObject(hdc, old_brush);
    }
}

/// Smooth 10px-rounded card with 1px hairline border (no harsh offset shadows).
pub fn draw_brutalist_card(
    hdc: HDC,
    rect: &RECT,
    bg: HBRUSH,
    border: HBRUSH,
    _border_px: i32,
    _shadow_px: i32,
    theme: &ThemeResources,
) {
    draw_rounded_card(hdc, rect, bg, border, 10, theme);
}

/// Measure exact pixel width of a button label using `GetTextExtentPoint32W` + horizontal padding.
pub fn measure_button_width(hdc: HDC, font: HFONT, label: &str, min_pad: i32) -> i32 {
    unsafe {
        let old_font = SelectObject(hdc, font);
        let w = wide(label);
        let mut sz = SIZE::default();
        let ok = GetTextExtentPoint32W(hdc, &w[..w.len() - 1], &mut sz).as_bool();
        SelectObject(hdc, old_font);
        if ok {
            sz.cx + min_pad * 2
        } else {
            (label.chars().count() as i32 * 8) + min_pad * 2
        }
    }
}

pub fn draw_text_line_flags(
    hdc: HDC,
    rect: &RECT,
    text: &str,
    font: HFONT,
    color: COLORREF,
    flags: windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT,
) {
    unsafe {
        let old_font = SelectObject(hdc, font);
        let _ = SetBkMode(hdc, TRANSPARENT);
        let _ = SetTextColor(hdc, color);
        let mut r = *rect;
        let mut w = wide(text);
        let len = w.len() - 1;
        let _ = DrawTextW(hdc, &mut w[..len], &mut r, flags);
        SelectObject(hdc, old_font);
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

pub fn draw_text_centered(hdc: HDC, rect: &RECT, text: &str, font: HFONT, color: COLORREF) {
    unsafe {
        let old_font = SelectObject(hdc, font);
        let _ = SetBkMode(hdc, TRANSPARENT);
        let _ = SetTextColor(hdc, color);
        let mut r = *rect;
        let mut w = wide(text);
        let len = w.len() - 1;
        let _ = DrawTextW(
            hdc,
            &mut w[..len],
            &mut r,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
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
    hovered_action: Option<&HitAction>,
    hits: &mut Vec<HitTarget>,
) {
    let is_hovered = hovered_action == Some(&action);
    let is_neutral = bg_brush == theme.brush_bg
        || bg_brush == theme.brush_card
        || bg_brush == theme.brush_button;
    let fill = if is_hovered && is_neutral {
        theme.brush_button_hover
    } else if is_hovered && bg_brush == theme.brush_indigo {
        theme.brush_indigo_hover
    } else if is_neutral {
        theme.brush_button
    } else {
        bg_brush
    };
    let border = if is_hovered && border_brush == theme.brush_border {
        theme.brush_blue
    } else {
        border_brush
    };
    draw_rounded_card(hdc, &rect, fill, border, 8, theme);
    draw_text_centered(hdc, &rect, label, theme.font_ui_small, text_color);
    hits.push(HitTarget { rect, action });
}

/// Non-interactive dimmed button (8px rounded, 1px hairline border, no HitTarget).
pub fn draw_disabled_button(hdc: HDC, rect: RECT, label: &str, theme: &ThemeResources) {
    draw_rounded_card(
        hdc,
        &rect,
        theme.brush_disabled,
        theme.brush_border_disabled,
        8,
        theme,
    );
    draw_text_centered(hdc, &rect, label, theme.font_ui_small, colors::TEXT_DISABLED);
}

/// Calm 6px-rounded pastel badge (1px hairline border, 0px shadow, no HitTarget).
pub fn draw_solid_badge(
    hdc: HDC,
    rect: RECT,
    label: &str,
    bg_brush: HBRUSH,
    border_brush: HBRUSH,
    text_color: COLORREF,
    theme: &ThemeResources,
) {
    draw_rounded_card(hdc, &rect, bg_brush, border_brush, 6, theme);
    draw_text_centered(hdc, &rect, label, theme.font_ui_small, text_color);
}

/// Flat non-clickable 6px-rounded status badge (no HitTarget).
pub fn draw_status_badge(
    hdc: HDC,
    rect: RECT,
    label: &str,
    text_color: COLORREF,
    theme: &ThemeResources,
) {
    draw_rounded_card(hdc, &rect, theme.brush_badge, theme.brush_border, 6, theme);
    draw_text_centered(hdc, &rect, label, theme.font_ui_small, text_color);
}

pub fn color_for_health(level: raksaka_core::events::HealthLevel) -> COLORREF {
    match level {
        raksaka_core::events::HealthLevel::Normal => colors::ACCENT_GREEN,
        raksaka_core::events::HealthLevel::Advisory => colors::ACCENT_YELLOW,
        raksaka_core::events::HealthLevel::BreakRecommended => colors::ACCENT_RED,
    }
}
