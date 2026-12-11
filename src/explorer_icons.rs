//! System file-type icons, without touching the document or its network path.
//! https://learn.microsoft.com/windows/win32/api/shellapi/nf-shellapi-shgetfileinfow
use parking_lot::Mutex;
use std::{collections::HashMap, io::Cursor, sync::OnceLock};
use windows::{
    core::PCWSTR,
    Win32::{
        Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
            BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
        },
        Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL},
        System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
        UI::{
            Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_USEFILEATTRIBUTES},
            WindowsAndMessaging::{DestroyIcon, DrawIconEx, DI_NORMAL, HICON},
        },
    },
};
static CACHE: OnceLock<Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();
struct Icon(HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}
struct Dib {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
}
impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.dc);
        }
    }
}
impl Dib {
    unsafe fn new() -> Result<Self, String> {
        let dc = CreateCompatibleDC(None);
        if dc.0.is_null() {
            return Err("Không tạo được bộ vẽ icon.".into());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 32,
                biHeight: -32,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) => b,
            Err(e) => {
                let _ = DeleteDC(dc);
                return Err(e.to_string());
            }
        };
        let old = SelectObject(dc, bitmap);
        Ok(Self {
            dc,
            bitmap,
            old,
            bits: bits.cast(),
        })
    }
    unsafe fn draw(&self, icon: HICON, background: u8) -> Result<Vec<u8>, String> {
        std::ptr::write_bytes(self.bits, background, 32 * 32 * 4);
        DrawIconEx(self.dc, 0, 0, icon, 32, 32, 0, None, DI_NORMAL).map_err(|e| e.to_string())?;
        Ok(std::slice::from_raw_parts(self.bits, 32 * 32 * 4).to_vec())
    }
}
pub fn png(extension: &str, folder: bool) -> Result<Vec<u8>, String> {
    let ext = extension.trim_start_matches('.').to_ascii_lowercase();
    let ext = if ext.len() <= 24 && ext.chars().all(|c| c.is_ascii_alphanumeric()) {
        ext
    } else {
        String::new()
    };
    let cache_key = if folder {
        "folder".to_owned()
    } else {
        format!("file.{ext}")
    };
    let mut cache = CACHE.get_or_init(Default::default).lock();
    if let Some(bytes) = cache.get(&cache_key) {
        return Ok(bytes.clone());
    }
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
    let result = (|| unsafe {
        let name = crate::win_fs::to_wide(&cache_key);
        let mut info = SHFILEINFOW::default();
        if SHGetFileInfoW(
            PCWSTR(name.as_ptr()),
            if folder {
                FILE_ATTRIBUTE_DIRECTORY
            } else {
                FILE_ATTRIBUTE_NORMAL
            },
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_USEFILEATTRIBUTES,
        ) == 0
            || info.hIcon.0.is_null()
        {
            return Err("Chưa lấy được icon Windows.".into());
        }
        let icon = Icon(info.hIcon);
        let dib = Dib::new()?;
        // Derive transparency from black/white renders, including legacy mask icons.
        let black = dib.draw(icon.0, 0)?;
        let white = dib.draw(icon.0, 255)?;
        let mut rgba = vec![0u8; 32 * 32 * 4];
        for (i, pixel) in rgba.chunks_exact_mut(4).enumerate() {
            let j = i * 4;
            let delta = (0..3)
                .map(|c| white[j + c].saturating_sub(black[j + c]))
                .max()
                .unwrap_or(255);
            let alpha = 255 - delta;
            pixel[3] = alpha;
            if alpha > 0 {
                for c in 0..3 {
                    pixel[c] = ((black[j + 2 - c] as u32 * 255) / (alpha as u32)).min(255) as u8;
                }
            }
        }
        let image = image::RgbaImage::from_raw(32, 32, rgba).ok_or("Icon không hợp lệ.")?;
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(bytes.into_inner())
    })();
    if com {
        unsafe {
            CoUninitialize();
        }
    }
    if let Ok(bytes) = &result {
        if cache.len() >= 256 {
            cache.clear();
        }
        cache.insert(cache_key, bytes.clone());
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_folder_icons_are_transparent_cached_png() {
        let bytes = png("", true).unwrap();
        let image = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(image.dimensions(), (32, 32));
        assert!(image.pixels().any(|p| p.0[3] == 0));
        assert!(image.pixels().any(|p| p.0[3] > 0));
        assert_eq!(png("", true).unwrap(), bytes);
        assert!(png("pdf", false).is_ok());
    }
}
