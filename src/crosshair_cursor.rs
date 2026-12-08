use crate::bgra_image::BYTES_PER_PIXEL;
use crate::screen_capture::DibSection;
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, GetCursor, HCURSOR, HICON, ICONINFO, IDC_ARROW, LoadCursorW, SetCursor,
};
use windows::core::{Error, Result};

const BASE_CURSOR_SIZE: u32 = 32;
const BASE_DPI: u32 = 96;

pub struct CrosshairCursor(HCURSOR);

impl CrosshairCursor {
    pub fn create(dpi: u32) -> Result<Self> {
        let size = crosshair_size_for_dpi(dpi);
        let pixels = crosshair_pixels(size);
        let mask_bits = monochrome_mask(&pixels.bgra, size);

        let mut color = DibSection::create(size, size)?;
        color.pixels_mut().copy_from_slice(&pixels.bgra);

        let mask = unsafe { CreateBitmap(size as i32, size as i32, 1, 1, Some(mask_bits.as_ptr().cast())) };
        if mask.is_invalid() {
            return Err(Error::from_thread());
        }

        let icon_info = ICONINFO {
            fIcon: false.into(),
            xHotspot: pixels.hotspot,
            yHotspot: pixels.hotspot,
            hbmMask: mask,
            hbmColor: color.bitmap(),
        };
        let icon_result = unsafe { CreateIconIndirect(&icon_info) };
        unsafe {
            let _ = DeleteObject(mask.into());
        }
        let icon = icon_result?;
        Ok(Self(HCURSOR(icon.0)))
    }

    pub fn handle(&self) -> HCURSOR {
        self.0
    }
}

impl Drop for CrosshairCursor {
    fn drop(&mut self) {
        unsafe {
            if GetCursor() == self.0 {
                let fallback = LoadCursorW(None, IDC_ARROW).ok();
                SetCursor(fallback);
            }
            let _ = DestroyIcon(HICON(self.0.0));
        }
    }
}

struct CrosshairPixels {
    hotspot: u32,
    bgra: Vec<u8>,
}

fn crosshair_size_for_dpi(dpi: u32) -> u32 {
    (BASE_CURSOR_SIZE * dpi / BASE_DPI).max(BASE_CURSOR_SIZE)
}

fn crosshair_pixels(size: u32) -> CrosshairPixels {
    let scale = (size / BASE_CURSOR_SIZE).max(1) as i32;
    let center = (size / 2) as i32;
    let arm_end = center - 1;
    let gap = 3 * scale;
    let core_half = scale - 1;
    let halo_half = core_half + scale;

    let mut bgra = vec![0u8; size as usize * size as usize * BYTES_PER_PIXEL];
    for y in 0..size as i32 {
        for x in 0..size as i32 {
            let dx = (x - center).abs();
            let dy = (y - center).abs();

            let is_core = (dx <= core_half && gap < dy && dy <= arm_end - scale)
                || (dy <= core_half && gap < dx && dx <= arm_end - scale);
            let is_halo = !is_core
                && ((dx <= halo_half && gap - scale < dy && dy <= arm_end)
                    || (dy <= halo_half && gap - scale < dx && dx <= arm_end));

            if is_core || is_halo {
                let offset = ((y as u32 * size + x as u32) as usize) * BYTES_PER_PIXEL;
                let color = if is_core { [0, 0, 0, 255] } else { [255, 255, 255, 255] };
                bgra[offset..offset + BYTES_PER_PIXEL].copy_from_slice(&color);
            }
        }
    }

    CrosshairPixels {
        hotspot: center as u32,
        bgra,
    }
}

fn monochrome_mask(bgra: &[u8], size: u32) -> Vec<u8> {
    let row_bytes = (size as usize).div_ceil(16) * 2;
    let mut mask = vec![0u8; row_bytes * size as usize];
    for y in 0..size as usize {
        for x in 0..size as usize {
            let alpha = bgra[(y * size as usize + x) * BYTES_PER_PIXEL + 3];
            if alpha == 0 {
                mask[y * row_bytes + (x / 8)] |= 0x80 >> (x % 8);
            }
        }
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel_at(pixels: &CrosshairPixels, size: u32, x: u32, y: u32) -> &[u8] {
        let offset = (y as usize * size as usize + x as usize) * BYTES_PER_PIXEL;
        &pixels.bgra[offset..offset + BYTES_PER_PIXEL]
    }

    #[test]
    fn crosshair_size_scales_with_dpi() {
        assert_eq!(crosshair_size_for_dpi(96), 32);
        assert_eq!(crosshair_size_for_dpi(144), 48);
        assert_eq!(crosshair_size_for_dpi(192), 64);
        assert_eq!(crosshair_size_for_dpi(0), 32);
    }

    #[test]
    fn crosshair_has_transparent_center_black_core_and_white_halo() {
        let size = 32;
        let pixels = crosshair_pixels(size);
        assert_eq!(pixels.hotspot, 16);
        assert_eq!(pixel_at(&pixels, size, 16, 16)[3], 0);
        assert_eq!(pixel_at(&pixels, size, 16, 6), [0, 0, 0, 255]);
        assert_eq!(pixel_at(&pixels, size, 15, 6), [255, 255, 255, 255]);
        assert_eq!(pixel_at(&pixels, size, 17, 6), [255, 255, 255, 255]);
        assert_eq!(pixel_at(&pixels, size, 6, 16), [0, 0, 0, 255]);
        assert_eq!(pixel_at(&pixels, size, 0, 0)[3], 0);
    }

    #[test]
    fn crosshair_cursor_is_created_for_common_dpis() {
        for dpi in [96, 144] {
            let cursor = CrosshairCursor::create(dpi).unwrap();
            assert!(!cursor.handle().is_invalid());
        }
    }
}
