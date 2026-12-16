use windows::core::PCWSTR;
use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, GetDC, GetDeviceCaps, ReleaseDC,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE,
    FW_BOLD, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HFONT, HPEN, LOGPIXELSY, OUT_DEFAULT_PRECIS,
    PS_SOLID,
};

/// Convert `#RRGGBB` components into Win32 `COLORREF` (`0x00BBGGRR`).
pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(((b as u32) << 16) | ((g as u32) << 8) | (r as u32))
}

/// Ergonomic Dark Slate palette (PRD FR-01.3).
pub mod colors {
    use super::{rgb, COLORREF};

    pub const BG_PRIMARY: COLORREF = rgb(0x12, 0x14, 0x17); // #121417
    pub const BG_CARD: COLORREF = rgb(0x1A, 0x1D, 0x22); // #1A1D22
    pub const BG_USER_BUBBLE: COLORREF = rgb(0x1F, 0x25, 0x2E); // subtle tint for user bubble
    pub const BORDER: COLORREF = rgb(0x2A, 0x2F, 0x37); // #2A2F37
    pub const TEXT_PRIMARY: COLORREF = rgb(0xE6, 0xEA, 0xF0); // #E6EAF0
    pub const TEXT_SECONDARY: COLORREF = rgb(0x8B, 0x94, 0x9E); // #8B949E
    pub const BG_CODE: COLORREF = rgb(0x0D, 0x0F, 0x12); // #0D0F12
    pub const ACCENT_GREEN: COLORREF = rgb(0x3F, 0xB9, 0x50); // #3FB950
    pub const ACCENT_YELLOW: COLORREF = rgb(0xD2, 0x99, 0x22); // #D29922
    pub const ACCENT_RED: COLORREF = rgb(0xF8, 0x51, 0x49); // #F85149
    pub const ACCENT_BLUE: COLORREF = rgb(0x58, 0xA6, 0xFF); // #58A6FF
    pub const INLINE_CODE: COLORREF = rgb(0x9C, 0xDC, 0xFE); // #9CDCFE
}

/// Owned GDI brushes, pens, and fonts for zero-leak Dark Slate rendering.
pub struct ThemeResources {
    pub brush_bg: HBRUSH,
    pub brush_card: HBRUSH,
    pub brush_user_bubble: HBRUSH,
    pub brush_code: HBRUSH,
    pub brush_border: HBRUSH,
    pub brush_green: HBRUSH,
    pub brush_yellow: HBRUSH,
    pub brush_red: HBRUSH,
    pub brush_blue: HBRUSH,

    pub pen_border: HPEN,
    pub pen_green: HPEN,
    pub pen_yellow: HPEN,
    pub pen_red: HPEN,
    pub pen_blue: HPEN,

    pub font_ui: HFONT,       // Segoe UI 10.5pt
    pub font_ui_bold: HFONT,  // Segoe UI 10.5pt Bold
    pub font_ui_small: HFONT, // Segoe UI 9pt
    pub font_code: HFONT,     // Cascadia Mono / Consolas 10pt
}

impl ThemeResources {
    pub fn new() -> Self {
        unsafe {
            let hdc = GetDC(None);
            let dpi_y = if !hdc.is_invalid() {
                let d = GetDeviceCaps(hdc, LOGPIXELSY);
                ReleaseDC(None, hdc);
                if d > 0 { d } else { 96 }
            } else {
                96
            };

            let h_ui = -((10.5_f32 * dpi_y as f32 / 72.0).round() as i32);
            let h_small = -((9.0_f32 * dpi_y as f32 / 72.0).round() as i32);
            let h_code = -((10.0_f32 * dpi_y as f32 / 72.0).round() as i32);

            let segoe = wide("Segoe UI");
            let cascadia = wide("Cascadia Mono");
            let consolas = wide("Consolas");

            let font_code = CreateFontW(
                h_code,
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                CLEARTYPE_QUALITY.0 as u32,
                DEFAULT_PITCH.0 as u32 | FF_DONTCARE.0 as u32,
                PCWSTR(cascadia.as_ptr()),
            );
            let font_code = if font_code.is_invalid() {
                CreateFontW(
                    h_code,
                    0,
                    0,
                    0,
                    FW_NORMAL.0 as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.0 as u32,
                    OUT_DEFAULT_PRECIS.0 as u32,
                    CLIP_DEFAULT_PRECIS.0 as u32,
                    CLEARTYPE_QUALITY.0 as u32,
                    DEFAULT_PITCH.0 as u32 | FF_DONTCARE.0 as u32,
                    PCWSTR(consolas.as_ptr()),
                )
            } else {
                font_code
            };

            Self {
                brush_bg: CreateSolidBrush(colors::BG_PRIMARY),
                brush_card: CreateSolidBrush(colors::BG_CARD),
                brush_user_bubble: CreateSolidBrush(colors::BG_USER_BUBBLE),
                brush_code: CreateSolidBrush(colors::BG_CODE),
                brush_border: CreateSolidBrush(colors::BORDER),
                brush_green: CreateSolidBrush(colors::ACCENT_GREEN),
                brush_yellow: CreateSolidBrush(colors::ACCENT_YELLOW),
                brush_red: CreateSolidBrush(colors::ACCENT_RED),
                brush_blue: CreateSolidBrush(colors::ACCENT_BLUE),

                pen_border: CreatePen(PS_SOLID, 1, colors::BORDER),
                pen_green: CreatePen(PS_SOLID, 1, colors::ACCENT_GREEN),
                pen_yellow: CreatePen(PS_SOLID, 1, colors::ACCENT_YELLOW),
                pen_red: CreatePen(PS_SOLID, 1, colors::ACCENT_RED),
                pen_blue: CreatePen(PS_SOLID, 1, colors::ACCENT_BLUE),

                font_ui: CreateFontW(
                    h_ui,
                    0,
                    0,
                    0,
                    FW_NORMAL.0 as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.0 as u32,
                    OUT_DEFAULT_PRECIS.0 as u32,
                    CLIP_DEFAULT_PRECIS.0 as u32,
                    CLEARTYPE_QUALITY.0 as u32,
                    DEFAULT_PITCH.0 as u32 | FF_DONTCARE.0 as u32,
                    PCWSTR(segoe.as_ptr()),
                ),
                font_ui_bold: CreateFontW(
                    h_ui,
                    0,
                    0,
                    0,
                    FW_BOLD.0 as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.0 as u32,
                    OUT_DEFAULT_PRECIS.0 as u32,
                    CLIP_DEFAULT_PRECIS.0 as u32,
                    CLEARTYPE_QUALITY.0 as u32,
                    DEFAULT_PITCH.0 as u32 | FF_DONTCARE.0 as u32,
                    PCWSTR(segoe.as_ptr()),
                ),
                font_ui_small: CreateFontW(
                    h_small,
                    0,
                    0,
                    0,
                    FW_SEMIBOLD.0 as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.0 as u32,
                    OUT_DEFAULT_PRECIS.0 as u32,
                    CLIP_DEFAULT_PRECIS.0 as u32,
                    CLEARTYPE_QUALITY.0 as u32,
                    DEFAULT_PITCH.0 as u32 | FF_DONTCARE.0 as u32,
                    PCWSTR(segoe.as_ptr()),
                ),
                font_code,
            }
        }
    }
}

impl Default for ThemeResources {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ThemeResources {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.brush_bg);
            let _ = DeleteObject(self.brush_card);
            let _ = DeleteObject(self.brush_user_bubble);
            let _ = DeleteObject(self.brush_code);
            let _ = DeleteObject(self.brush_border);
            let _ = DeleteObject(self.brush_green);
            let _ = DeleteObject(self.brush_yellow);
            let _ = DeleteObject(self.brush_red);
            let _ = DeleteObject(self.brush_blue);

            let _ = DeleteObject(self.pen_border);
            let _ = DeleteObject(self.pen_green);
            let _ = DeleteObject(self.pen_yellow);
            let _ = DeleteObject(self.pen_red);
            let _ = DeleteObject(self.pen_blue);

            let _ = DeleteObject(self.font_ui);
            let _ = DeleteObject(self.font_ui_bold);
            let _ = DeleteObject(self.font_ui_small);
            let _ = DeleteObject(self.font_code);
        }
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Crisp, background-free ASCII art banner for the initial Workspace dashboard.
pub const WELCOME_ASCII_BANNER: &str = concat!(
    "          .    *       .        *       .      *      .         *      .\n",
    "     .       *    .        .       *       .      .      *         .      *\n",
    "        .       `   *        .        `       *        .      `    .\n",
    "   /\\   /\\  /\\   /\\  /\\ /\\  /\\   /\\  /\\   /\\  /\\ /\\  /\\   /\\\n",
    "  /  \\_/  \\/  \\_/  \\/ // / /  \\_/  \\/  \\_/  \\/ // / /  \\_/  \\   ____  ___  ___  ____\n",
    "  |  _   | |  _   | | / /  |  ____/ |  _   | | / /  |  _   |   / ___|/ _ \\|   \\| ___|\n",
    "  | |_) /  | |_|  | |  /   | |____  | |_|  | |  /   | |_|  |  | |   | | | | |) | _|\n",
    "  |  _ <   |  _   | |  \\   \\___   \\ |  _   | |  \\   |  _   |  | |___| |_| | |) | |__\n",
    "  |_| \\_\\  |_| |__| |_\\_\\  /______/ |_| |__| |_\\_\\  |_| |__|   \\____|\\___/|___/|____|\n",
    "  \\/   \\/  \\/   \\/  \\/ \\/  \\/   \\/  \\/   \\/  \\/ \\/  \\/   \\/     '--'  '--' '--' '--'\n",
    "   \\   /    \\   /    \\ /    \\   /    \\   /    \\ /    \\   /       /|    ||   ||   |/\n",
    "    `-'      `-'      '      `-'      `-'      '      `-'       `-'    `'   `'   '\n",
    "          *      .        *       .       *      .        *      .        *\n",
    "     .        *       .       .       *      .       *       .        .\n",
    "        `   .      *      .       `   .      *      .       `   .\n",
    "             Local-First AI Coding & Defensive Security Agent"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rgb_to_colorref_layout() {
        assert_eq!(colors::BG_PRIMARY.0, 0x00171412);
        assert_eq!(colors::ACCENT_GREEN.0, 0x0050B93F);
        assert_eq!(colors::ACCENT_RED.0, 0x004951F8);
    }

    #[test]
    fn test_welcome_ascii_banner_dimensions() {
        let lines: Vec<&str> = WELCOME_ASCII_BANNER.lines().collect();
        assert!((16..=24).contains(&lines.len()), "lines: {}", lines.len());
        let max_w = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        assert!((78..=90).contains(&max_w), "max_w: {max_w}");
    }
}
