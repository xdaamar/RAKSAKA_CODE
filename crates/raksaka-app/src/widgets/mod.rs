pub mod charts;
pub mod chat_view;
pub mod status_strip;

use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    DrawTextW, FillRect, FrameRect, GetTextExtentPoint32W, SelectObject, SetBkMode, SetTextColor,
    DT_CALCRECT, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK,
    HBRUSH, HDC, HFONT, TRANSPARENT,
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

/// Pure-GDI Dark Neo-Brutalist card with optional hard offset shadow and crisp 1px/2px border.
pub fn draw_brutalist_card(
    hdc: HDC,
    rect: &RECT,
    bg: HBRUSH,
    border: HBRUSH,
    border_px: i32,
    shadow_px: i32,
    theme: &ThemeResources,
) {
    unsafe {
        if shadow_px > 0 {
            let shadow = RECT {
                left: rect.left + shadow_px,
                top: rect.top + shadow_px,
                right: rect.right + shadow_px,
                bottom: rect.bottom + shadow_px,
            };
            let _ = FillRect(hdc, &shadow, theme.brush_shadow);
        }
        let _ = FillRect(hdc, rect, bg);
        if border_px >= 1 {
            let _ = FrameRect(hdc, rect, border);
        }
        if border_px >= 2 && rect.right - rect.left > 2 && rect.bottom - rect.top > 2 {
            let inner = RECT {
                left: rect.left + 1,
                top: rect.top + 1,
                right: rect.right - 1,
                bottom: rect.bottom - 1,
            };
            let _ = FrameRect(hdc, &inner, border);
        }
        if border_px >= 3 && rect.right - rect.left > 4 && rect.bottom - rect.top > 4 {
            let inner2 = RECT {
                left: rect.left + 2,
                top: rect.top + 2,
                right: rect.right - 2,
                bottom: rect.bottom - 2,
            };
            let _ = FrameRect(hdc, &inner2, border);
        }
    }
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
    let (draw_rect, shadow_px) = if is_hovered {
        (
            RECT {
                left: rect.left + 2,
                top: rect.top + 2,
                right: rect.right + 2,
                bottom: rect.bottom + 2,
            },
            2,
        )
    } else {
        (rect, 4)
    };
    draw_brutalist_card(hdc, &draw_rect, fill, border, 2, shadow_px, theme);
    draw_text_centered(
        hdc,
        &draw_rect,
        label,
        theme.font_ui_small_bold,
        text_color,
    );
    hits.push(HitTarget { rect, action });
}

/// Non-interactive dimmed button (flat #1D2230, 0px shadow, no HitTarget).
pub fn draw_disabled_button(hdc: HDC, rect: RECT, label: &str, theme: &ThemeResources) {
    draw_brutalist_card(
        hdc,
        &rect,
        theme.brush_disabled,
        theme.brush_border_disabled,
        1,
        0,
        theme,
    );
    draw_text_centered(hdc, &rect, label, theme.font_ui_small, colors::TEXT_DISABLED);
}

/// Solid colorful Neo-Brutalist badge (2px crisp border, 0px shadow, no HitTarget).
pub fn draw_solid_badge(
    hdc: HDC,
    rect: RECT,
    label: &str,
    bg_brush: HBRUSH,
    border_brush: HBRUSH,
    text_color: COLORREF,
    theme: &ThemeResources,
) {
    draw_brutalist_card(hdc, &rect, bg_brush, border_brush, 2, 0, theme);
    draw_text_centered(hdc, &rect, label, theme.font_ui_small_bold, text_color);
}

/// Flat non-clickable status badge (no raised button border, no HitTarget).
pub fn draw_status_badge(
    hdc: HDC,
    rect: RECT,
    label: &str,
    text_color: COLORREF,
    theme: &ThemeResources,
) {
    draw_brutalist_card(
        hdc,
        &rect,
        theme.brush_badge,
        theme.brush_border,
        2,
        0,
        theme,
    );
    draw_text_centered(hdc, &rect, label, theme.font_ui_small_bold, text_color);
}

pub fn color_for_health(level: raksaka_core::events::HealthLevel) -> COLORREF {
    match level {
        raksaka_core::events::HealthLevel::Normal => colors::ACCENT_GREEN,
        raksaka_core::events::HealthLevel::Advisory => colors::ACCENT_YELLOW,
        raksaka_core::events::HealthLevel::BreakRecommended => colors::ACCENT_RED,
    }
}
