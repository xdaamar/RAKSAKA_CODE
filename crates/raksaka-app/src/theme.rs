use image::imageops::FilterType;
use image::ImageFormat;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    AlphaBlend, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePen, CreateSolidBrush,
    DeleteDC, DeleteObject, GetDC, GetDeviceCaps, ReleaseDC, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, FF_DONTCARE, FW_BOLD,
    FW_NORMAL, FW_SEMIBOLD, HBITMAP, HBRUSH, HDC, HFONT, HPEN, LOGPIXELSY, OUT_DEFAULT_PRECIS,
    PS_SOLID,
};

const BANNER_PNG_BYTES: &[u8] = include_bytes!("../../../assets/banner.png");
const VERIFIED_GREY_PNG: &[u8] = include_bytes!("../../../assets/icons/verified_grey.png");
const VERIFIED_BLUE_PNG: &[u8] = include_bytes!("../../../assets/icons/verified_blue.png");

/// Convert `#RRGGBB` components into Win32 `COLORREF` (`0x00BBGGRR`).
pub const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(((b as u32) << 16) | ((g as u32) << 8) | (r as u32))
}

/// Ergonomic Dark Slate palette (PRD FR-01.3).
pub mod colors {
    use super::{rgb, COLORREF};

    pub const BG_PRIMARY: COLORREF = rgb(0x0F, 0x11, 0x17); // #0F1117 (Calm Canvas)
    pub const BG_CARD: COLORREF = rgb(0x16, 0x19, 0x22); // #161922 (Card Surface)
    pub const BG_COMPOSER: COLORREF = rgb(0x16, 0x19, 0x22); // #161922 (Composer Surface)
    pub const BG_USER_BUBBLE: COLORREF = rgb(0x19, 0x1E, 0x2B); // #191E2B
    pub const BG_BUTTON: COLORREF = rgb(0x1D, 0x21, 0x30); // #1D2130 (Elevated Surface)
    pub const BG_BUTTON_HOVER: COLORREF = rgb(0x26, 0x2C, 0x3F); // #262C3F (Hover Surface)
    pub const BG_DISABLED: COLORREF = rgb(0x13, 0x16, 0x1F); // #13161F
    pub const BG_BADGE: COLORREF = rgb(0x1D, 0x21, 0x30); // #1D2130
    pub const BG_SHADOW: COLORREF = rgb(0x0F, 0x11, 0x17); // Unused (0px shadow)
    pub const BORDER: COLORREF = rgb(0x27, 0x2D, 0x3F); // #272D3F (1px Hairline Border)
    pub const BORDER_ELEVATED: COLORREF = rgb(0x2E, 0x36, 0x4D); // #2E364D
    pub const BORDER_DISABLED: COLORREF = rgb(0x20, 0x25, 0x35); // #202535
    pub const TEXT_PRIMARY: COLORREF = rgb(0xE8, 0xEC, 0xF4); // #E8ECF4 (Crisp Off-White)
    pub const TEXT_SECONDARY: COLORREF = rgb(0x94, 0xA3, 0xB8); // #94A3B8 (Calm Slate)
    pub const TEXT_DISABLED: COLORREF = rgb(0x5E, 0x68, 0x80); // #5E6880 (Muted)
    pub const TEXT_WHITE: COLORREF = rgb(0xF8, 0xFA, 0xFC); // #F8FAFC (On Indigo CTA)
    pub const BG_CODE: COLORREF = rgb(0x0B, 0x0D, 0x13); // #0B0D13

    // Calm Tastefully Colorful Accents
    pub const ACCENT_INDIGO: COLORREF = rgb(0x4F, 0x46, 0xE5); // #4F46E5 (Primary CTA)
    pub const ACCENT_INDIGO_HOVER: COLORREF = rgb(0x63, 0x66, 0xF1); // #6366F1 (Primary CTA Hover)
    pub const ACCENT_BLUE: COLORREF = rgb(0x60, 0xA5, 0xFA); // #60A5FA (Soft Sky)
    pub const ACCENT_GREEN: COLORREF = rgb(0x34, 0xD3, 0x99); // #34D399 (Soft Mint/Emerald)
    pub const ACCENT_VIOLET: COLORREF = rgb(0xA7, 0x8B, 0xFA); // #A78BFA (Soft Lavender)
    pub const ACCENT_YELLOW: COLORREF = rgb(0xFB, 0xBF, 0x24); // #FBBF24 (Warm Amber)
    pub const ACCENT_RED: COLORREF = rgb(0xFB, 0x71, 0x85); // #FB7185 (Soft Rose)
    pub const INLINE_CODE: COLORREF = rgb(0x7D, 0xD3, 0xFC); // #7DD3FC

    // Soft Tinted Surfaces & Borders
    pub const TINT_TAB_BG: COLORREF = rgb(0x1D, 0x25, 0x3B); // #1D253B (Active Tab)
    pub const TINT_SKY_BG: COLORREF = rgb(0x16, 0x22, 0x35); // #162235
    pub const TINT_SKY_BORDER: COLORREF = rgb(0x28, 0x42, 0x6B); // #28426B
    pub const TINT_MINT_BG: COLORREF = rgb(0x13, 0x26, 0x21); // #132621
    pub const TINT_MINT_BORDER: COLORREF = rgb(0x1F, 0x4A, 0x3E); // #1F4A3E
    pub const TINT_VIOLET_BG: COLORREF = rgb(0x20, 0x1B, 0x33); // #201B33
    pub const TINT_VIOLET_BORDER: COLORREF = rgb(0x3B, 0x31, 0x66); // #3B3166
    pub const TINT_AMBER_BG: COLORREF = rgb(0x26, 0x20, 0x15); // #262015
    pub const TINT_AMBER_BORDER: COLORREF = rgb(0x4D, 0x3D, 0x1E); // #4D3D1E
    pub const TINT_ROSE_BG: COLORREF = rgb(0x2A, 0x17, 0x1E); // #2A171E
    pub const TINT_ROSE_BORDER: COLORREF = rgb(0x54, 0x29, 0x38); // #542938
}

/// Pre-decoded 32bpp premultiplied-alpha DIB for Win32 `AlphaBlend`.
pub struct PremultipliedDib {
    pub hbitmap: HBITMAP,
    pub width: i32,
    pub height: i32,
}

impl PremultipliedDib {
    pub fn from_png(bytes: &[u8], target_w: u32, target_h: u32) -> Option<Self> {
        let img = image::load_from_memory_with_format(bytes, ImageFormat::Png).ok()?;
        let resized = img
            .resize_exact(target_w, target_h, FilterType::Lanczos3)
            .to_rgba8();

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: target_w as i32,
                biHeight: -(target_h as i32), // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let hbitmap = unsafe {
            CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0).ok()?
        };
        if bits_ptr.is_null() {
            unsafe {
                let _ = DeleteObject(hbitmap);
            }
            return None;
        }

        let pixel_count = (target_w * target_h) as usize;
        let dst = unsafe { std::slice::from_raw_parts_mut(bits_ptr as *mut u8, pixel_count * 4) };
        let (dst_chunks, _) = dst.as_chunks_mut::<4>();
        for (src_px, dst_px) in resized.pixels().zip(dst_chunks.iter_mut()) {
            let [r, g, b, a] = src_px.0;
            let a_u16 = a as u16;
            dst_px[0] = ((b as u16 * a_u16 + 127) / 255) as u8;
            dst_px[1] = ((g as u16 * a_u16 + 127) / 255) as u8;
            dst_px[2] = ((r as u16 * a_u16 + 127) / 255) as u8;
            dst_px[3] = a;
        }

        Some(Self {
            hbitmap,
            width: target_w as i32,
            height: target_h as i32,
        })
    }

    pub fn draw_at(&self, hdc: HDC, x: i32, y: i32, draw_w: i32, draw_h: i32) {
        unsafe {
            let src_dc = CreateCompatibleDC(hdc);
            if src_dc.is_invalid() {
                return;
            }
            let old_bmp = SelectObject(src_dc, self.hbitmap);
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = AlphaBlend(
                hdc,
                x,
                y,
                draw_w,
                draw_h,
                src_dc,
                0,
                0,
                self.width,
                self.height,
                blend,
            );
            SelectObject(src_dc, old_bmp);
            let _ = DeleteDC(src_dc);
        }
    }
}

impl Drop for PremultipliedDib {
    fn drop(&mut self) {
        unsafe {
            if !self.hbitmap.is_invalid() {
                let _ = DeleteObject(self.hbitmap);
            }
        }
    }
}

/// Owned GDI brushes, pens, fonts, and decoded DIBs for zero-leak Dark Slate rendering.
pub struct ThemeResources {
    pub brush_bg: HBRUSH,
    pub brush_card: HBRUSH,
    pub brush_composer: HBRUSH,
    pub brush_user_bubble: HBRUSH,
    pub brush_button: HBRUSH,
    pub brush_button_hover: HBRUSH,
    pub brush_disabled: HBRUSH,
    pub brush_badge: HBRUSH,
    pub brush_shadow: HBRUSH,
    pub brush_code: HBRUSH,
    pub brush_border: HBRUSH,
    pub brush_border_elevated: HBRUSH,
    pub brush_border_disabled: HBRUSH,
    pub brush_indigo: HBRUSH,
    pub brush_indigo_hover: HBRUSH,
    pub brush_tab_active: HBRUSH,
    pub brush_sky_bg: HBRUSH,
    pub brush_sky_border: HBRUSH,
    pub brush_mint_bg: HBRUSH,
    pub brush_mint_border: HBRUSH,
    pub brush_violet_bg: HBRUSH,
    pub brush_violet_border: HBRUSH,
    pub brush_amber_bg: HBRUSH,
    pub brush_amber_border: HBRUSH,
    pub brush_rose_bg: HBRUSH,
    pub brush_rose_border: HBRUSH,
    pub brush_green: HBRUSH,
    pub brush_yellow: HBRUSH,
    pub brush_red: HBRUSH,
    pub brush_blue: HBRUSH,
    pub brush_violet: HBRUSH,

    pub pen_border: HPEN,
    pub pen_border_elevated: HPEN,
    pub pen_border_disabled: HPEN,
    pub pen_indigo: HPEN,
    pub pen_sky_border: HPEN,
    pub pen_mint_border: HPEN,
    pub pen_violet_border: HPEN,
    pub pen_amber_border: HPEN,
    pub pen_rose_border: HPEN,
    pub pen_green: HPEN,
    pub pen_yellow: HPEN,
    pub pen_red: HPEN,
    pub pen_blue: HPEN,

    pub font_ui: HFONT,            // Segoe UI 10.5pt
    pub font_ui_bold: HFONT,       // Segoe UI 10.5pt Bold
    pub font_ui_small: HFONT,      // Segoe UI 9pt Semibold
    pub font_ui_small_bold: HFONT, // Segoe UI 9pt Bold
    pub font_code: HFONT,          // Cascadia Mono / Consolas 10pt

    pub banner: Option<PremultipliedDib>,
    pub icon_verified_grey: Option<PremultipliedDib>,
    pub icon_verified_blue: Option<PremultipliedDib>,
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
            let badge_px = ((16.0_f32 * dpi_y as f32) / 96.0).round().max(16.0) as u32;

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
                brush_composer: CreateSolidBrush(colors::BG_COMPOSER),
                brush_user_bubble: CreateSolidBrush(colors::BG_USER_BUBBLE),
                brush_button: CreateSolidBrush(colors::BG_BUTTON),
                brush_button_hover: CreateSolidBrush(colors::BG_BUTTON_HOVER),
                brush_disabled: CreateSolidBrush(colors::BG_DISABLED),
                brush_badge: CreateSolidBrush(colors::BG_BADGE),
                brush_shadow: CreateSolidBrush(colors::BG_SHADOW),
                brush_code: CreateSolidBrush(colors::BG_CODE),
                brush_border: CreateSolidBrush(colors::BORDER),
                brush_border_elevated: CreateSolidBrush(colors::BORDER_ELEVATED),
                brush_border_disabled: CreateSolidBrush(colors::BORDER_DISABLED),
                brush_indigo: CreateSolidBrush(colors::ACCENT_INDIGO),
                brush_indigo_hover: CreateSolidBrush(colors::ACCENT_INDIGO_HOVER),
                brush_tab_active: CreateSolidBrush(colors::TINT_TAB_BG),
                brush_sky_bg: CreateSolidBrush(colors::TINT_SKY_BG),
                brush_sky_border: CreateSolidBrush(colors::TINT_SKY_BORDER),
                brush_mint_bg: CreateSolidBrush(colors::TINT_MINT_BG),
                brush_mint_border: CreateSolidBrush(colors::TINT_MINT_BORDER),
                brush_violet_bg: CreateSolidBrush(colors::TINT_VIOLET_BG),
                brush_violet_border: CreateSolidBrush(colors::TINT_VIOLET_BORDER),
                brush_amber_bg: CreateSolidBrush(colors::TINT_AMBER_BG),
                brush_amber_border: CreateSolidBrush(colors::TINT_AMBER_BORDER),
                brush_rose_bg: CreateSolidBrush(colors::TINT_ROSE_BG),
                brush_rose_border: CreateSolidBrush(colors::TINT_ROSE_BORDER),
                brush_green: CreateSolidBrush(colors::ACCENT_GREEN),
                brush_yellow: CreateSolidBrush(colors::ACCENT_YELLOW),
                brush_red: CreateSolidBrush(colors::ACCENT_RED),
                brush_blue: CreateSolidBrush(colors::ACCENT_BLUE),
                brush_violet: CreateSolidBrush(colors::ACCENT_VIOLET),

                pen_border: CreatePen(PS_SOLID, 1, colors::BORDER),
                pen_border_elevated: CreatePen(PS_SOLID, 1, colors::BORDER_ELEVATED),
                pen_border_disabled: CreatePen(PS_SOLID, 1, colors::BORDER_DISABLED),
                pen_indigo: CreatePen(PS_SOLID, 1, colors::ACCENT_INDIGO),
                pen_sky_border: CreatePen(PS_SOLID, 1, colors::TINT_SKY_BORDER),
                pen_mint_border: CreatePen(PS_SOLID, 1, colors::TINT_MINT_BORDER),
                pen_violet_border: CreatePen(PS_SOLID, 1, colors::TINT_VIOLET_BORDER),
                pen_amber_border: CreatePen(PS_SOLID, 1, colors::TINT_AMBER_BORDER),
                pen_rose_border: CreatePen(PS_SOLID, 1, colors::TINT_ROSE_BORDER),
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
                font_ui_small_bold: CreateFontW(
                    h_small,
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
                font_code,
                banner: PremultipliedDib::from_png(BANNER_PNG_BYTES, 440, 195),
                icon_verified_grey: PremultipliedDib::from_png(VERIFIED_GREY_PNG, badge_px, badge_px),
                icon_verified_blue: PremultipliedDib::from_png(VERIFIED_BLUE_PNG, badge_px, badge_px),
            }
        }
    }

    pub fn pen_for_brush(&self, border_brush: HBRUSH) -> HPEN {
        if border_brush == self.brush_border_elevated {
            self.pen_border_elevated
        } else if border_brush == self.brush_border_disabled {
            self.pen_border_disabled
        } else if border_brush == self.brush_indigo || border_brush == self.brush_indigo_hover {
            self.pen_indigo
        } else if border_brush == self.brush_sky_border {
            self.pen_sky_border
        } else if border_brush == self.brush_mint_border {
            self.pen_mint_border
        } else if border_brush == self.brush_violet_border || border_brush == self.brush_violet {
            self.pen_violet_border
        } else if border_brush == self.brush_amber_border {
            self.pen_amber_border
        } else if border_brush == self.brush_rose_border {
            self.pen_rose_border
        } else if border_brush == self.brush_green {
            self.pen_green
        } else if border_brush == self.brush_yellow {
            self.pen_yellow
        } else if border_brush == self.brush_red {
            self.pen_red
        } else if border_brush == self.brush_blue {
            self.pen_blue
        } else {
            self.pen_border
        }
    }

    pub fn draw_verified_badge(&self, hdc: HDC, x: i32, y: i32, is_trained: bool) -> i32 {
        let opt = if is_trained {
            &self.icon_verified_blue
        } else {
            &self.icon_verified_grey
        };
        if let Some(dib) = opt {
            dib.draw_at(hdc, x, y, dib.width, dib.height);
            dib.width
        } else {
            16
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
            let _ = DeleteObject(self.brush_composer);
            let _ = DeleteObject(self.brush_user_bubble);
            let _ = DeleteObject(self.brush_button);
            let _ = DeleteObject(self.brush_button_hover);
            let _ = DeleteObject(self.brush_disabled);
            let _ = DeleteObject(self.brush_badge);
            let _ = DeleteObject(self.brush_shadow);
            let _ = DeleteObject(self.brush_code);
            let _ = DeleteObject(self.brush_border);
            let _ = DeleteObject(self.brush_border_elevated);
            let _ = DeleteObject(self.brush_border_disabled);
            let _ = DeleteObject(self.brush_indigo);
            let _ = DeleteObject(self.brush_indigo_hover);
            let _ = DeleteObject(self.brush_tab_active);
            let _ = DeleteObject(self.brush_sky_bg);
            let _ = DeleteObject(self.brush_sky_border);
            let _ = DeleteObject(self.brush_mint_bg);
            let _ = DeleteObject(self.brush_mint_border);
            let _ = DeleteObject(self.brush_violet_bg);
            let _ = DeleteObject(self.brush_violet_border);
            let _ = DeleteObject(self.brush_amber_bg);
            let _ = DeleteObject(self.brush_amber_border);
            let _ = DeleteObject(self.brush_rose_bg);
            let _ = DeleteObject(self.brush_rose_border);
            let _ = DeleteObject(self.brush_green);
            let _ = DeleteObject(self.brush_yellow);
            let _ = DeleteObject(self.brush_red);
            let _ = DeleteObject(self.brush_blue);
            let _ = DeleteObject(self.brush_violet);

            let _ = DeleteObject(self.pen_border);
            let _ = DeleteObject(self.pen_border_elevated);
            let _ = DeleteObject(self.pen_border_disabled);
            let _ = DeleteObject(self.pen_indigo);
            let _ = DeleteObject(self.pen_sky_border);
            let _ = DeleteObject(self.pen_mint_border);
            let _ = DeleteObject(self.pen_violet_border);
            let _ = DeleteObject(self.pen_amber_border);
            let _ = DeleteObject(self.pen_rose_border);
            let _ = DeleteObject(self.pen_green);
            let _ = DeleteObject(self.pen_yellow);
            let _ = DeleteObject(self.pen_red);
            let _ = DeleteObject(self.pen_blue);

            let _ = DeleteObject(self.font_ui);
            let _ = DeleteObject(self.font_ui_bold);
            let _ = DeleteObject(self.font_ui_small);
            let _ = DeleteObject(self.font_ui_small_bold);
            let _ = DeleteObject(self.font_code);
        }
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn banner_target_rect(area: RECT, bmp_w: i32, bmp_h: i32) -> RECT {
    let avail_w = (area.right - area.left - 32).max(160);
    let scale = (avail_w as f32 / bmp_w as f32).min(1.0);
    let draw_w = ((bmp_w as f32) * scale).round() as i32;
    let draw_h = ((bmp_h as f32) * scale).round() as i32;
    let x = area.left + ((area.right - area.left - draw_w) / 2);
    let y = area.top;
    RECT {
        left: x,
        top: y,
        right: x + draw_w,
        bottom: y + draw_h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rgb_to_colorref_layout() {
        assert_eq!(colors::BG_PRIMARY.0, 0x0017110F);
        assert_eq!(colors::ACCENT_GREEN.0, 0x0099D334);
        assert_eq!(colors::ACCENT_RED.0, 0x008571FB);
    }

    #[test]
    fn test_banner_and_verified_icons_decode() {
        let bmp = PremultipliedDib::from_png(BANNER_PNG_BYTES, 440, 195).expect("banner.png");
        assert_eq!((bmp.width, bmp.height), (440, 195));
        let grey = PremultipliedDib::from_png(VERIFIED_GREY_PNG, 16, 16).expect("verified_grey.png");
        let blue = PremultipliedDib::from_png(VERIFIED_BLUE_PNG, 16, 16).expect("verified_blue.png");
        assert_eq!((grey.width, grey.height), (16, 16));
        assert_eq!((blue.width, blue.height), (16, 16));
    }
}
