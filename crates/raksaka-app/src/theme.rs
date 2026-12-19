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

    pub const BG_PRIMARY: COLORREF = rgb(0x0D, 0x0F, 0x14); // #0D0F14
    pub const BG_CARD: COLORREF = rgb(0x16, 0x1A, 0x23); // #161A23
    pub const BG_COMPOSER: COLORREF = rgb(0x16, 0x1B, 0x26); // #161B26
    pub const BG_USER_BUBBLE: COLORREF = rgb(0x19, 0x21, 0x30);
    pub const BG_BUTTON: COLORREF = rgb(0x1D, 0x22, 0x30); // #1D2230
    pub const BG_BUTTON_HOVER: COLORREF = rgb(0x2A, 0x32, 0x45); // #2A3245
    pub const BG_DISABLED: COLORREF = rgb(0x1D, 0x22, 0x30); // #1D2230
    pub const BG_BADGE: COLORREF = rgb(0x14, 0x18, 0x21); // #141821
    pub const BG_SHADOW: COLORREF = rgb(0x00, 0x00, 0x00); // #000000 (Pure Black Hard Shadow)
    pub const BORDER: COLORREF = rgb(0x2E, 0x37, 0x48); // #2E3748
    pub const BORDER_DARK: COLORREF = rgb(0x09, 0x09, 0x0B); // #09090B (Jet Black Border)
    pub const BORDER_DISABLED: COLORREF = rgb(0x26, 0x2C, 0x3D); // #262C3D
    pub const TEXT_PRIMARY: COLORREF = rgb(0xE6, 0xEA, 0xF0); // #E6EAF0
    pub const TEXT_SECONDARY: COLORREF = rgb(0x94, 0xA3, 0xB8); // #94A3B8
    pub const TEXT_DISABLED: COLORREF = rgb(0x52, 0x5A, 0x65); // #525A65
    pub const TEXT_DARK: COLORREF = rgb(0x09, 0x09, 0x0B); // #09090B (Jet Black on vibrant fills)
    pub const TEXT_WHITE: COLORREF = rgb(0xFF, 0xFF, 0xFF); // #FFFFFF (Crisp White on violet/red)
    pub const BG_CODE: COLORREF = rgb(0x09, 0x0B, 0x0F); // #090B0F
    pub const ACCENT_LIME: COLORREF = rgb(0xA3, 0xE6, 0x35); // #A3E635 (Acid Lime)
    pub const ACCENT_GREEN: COLORREF = rgb(0x22, 0xC5, 0x5E); // #22C55E (Acid Emerald)
    pub const ACCENT_YELLOW: COLORREF = rgb(0xFA, 0xCC, 0x15); // #FACC15 (Vibrant Yellow)
    pub const ACCENT_RED: COLORREF = rgb(0xF4, 0x3F, 0x5E); // #F43F5E (Hot Coral/Red)
    pub const ACCENT_CORAL: COLORREF = rgb(0xFB, 0x71, 0x85); // #FB7185 (Hot Coral)
    pub const ACCENT_BLUE: COLORREF = rgb(0x38, 0xBD, 0xF8); // #38BDF8 (Cyber Cyan)
    pub const ACCENT_VIOLET: COLORREF = rgb(0xA8, 0x55, 0xF7); // #A855F7 (Electric Violet)
    pub const INLINE_CODE: COLORREF = rgb(0x7D, 0xD3, 0xFC); // #7DD3FC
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
    pub brush_black: HBRUSH,
    pub brush_border_disabled: HBRUSH,
    pub brush_lime: HBRUSH,
    pub brush_green: HBRUSH,
    pub brush_yellow: HBRUSH,
    pub brush_red: HBRUSH,
    pub brush_coral: HBRUSH,
    pub brush_blue: HBRUSH,
    pub brush_violet: HBRUSH,

    pub pen_border: HPEN,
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
                brush_black: CreateSolidBrush(colors::BORDER_DARK),
                brush_border_disabled: CreateSolidBrush(colors::BORDER_DISABLED),
                brush_lime: CreateSolidBrush(colors::ACCENT_LIME),
                brush_green: CreateSolidBrush(colors::ACCENT_GREEN),
                brush_yellow: CreateSolidBrush(colors::ACCENT_YELLOW),
                brush_red: CreateSolidBrush(colors::ACCENT_RED),
                brush_coral: CreateSolidBrush(colors::ACCENT_CORAL),
                brush_blue: CreateSolidBrush(colors::ACCENT_BLUE),
                brush_violet: CreateSolidBrush(colors::ACCENT_VIOLET),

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
            let _ = DeleteObject(self.brush_black);
            let _ = DeleteObject(self.brush_border_disabled);
            let _ = DeleteObject(self.brush_lime);
            let _ = DeleteObject(self.brush_green);
            let _ = DeleteObject(self.brush_yellow);
            let _ = DeleteObject(self.brush_red);
            let _ = DeleteObject(self.brush_coral);
            let _ = DeleteObject(self.brush_blue);
            let _ = DeleteObject(self.brush_violet);

            let _ = DeleteObject(self.pen_border);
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
        assert_eq!(colors::BG_PRIMARY.0, 0x00140F0D);
        assert_eq!(colors::ACCENT_GREEN.0, 0x005EC522);
        assert_eq!(colors::ACCENT_RED.0, 0x005E3FF4);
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
