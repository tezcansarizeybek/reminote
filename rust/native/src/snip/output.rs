use super::*;
use std::{fs::File, path::Path};
fn unique(dir: &Path, stamp: &str) -> std::io::Result<File> {
    for i in 0u64.. {
        let suffix = if i == 0 {
            String::new()
        } else {
            format!(" ({i})")
        };
        match File::create_new(dir.join(format!("Reminote {stamp}{suffix}.png"))) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            result => return result,
        }
    }
    unreachable!()
}
pub(super) fn save(img: &RgbaImage) -> Result<()> {
    let dir = dirs::picture_dir().ok_or("Pictures")?;
    std::fs::create_dir_all(&dir)?;
    let stamp = chrono::Local::now().format("%Y-%m-%d %H.%M.%S").to_string();
    let mut file = unique(&dir, &stamp)?;
    img.write_to(&mut file, image::ImageFormat::Png)?;
    Ok(())
}
pub(super) fn copy(img: &RgbaImage) -> Result<()> {
    arboard::Clipboard::new()?.set_image(arboard::ImageData {
        width: img.width() as usize,
        height: img.height() as usize,
        bytes: std::borrow::Cow::Borrowed(img.as_raw()),
    })?;
    Ok(())
}
#[cfg(test)]
#[test]
fn collisions() -> Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "snip-{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_micros()
    ));
    std::fs::create_dir(&dir)?;
    let stamp = "2026-12-31 14.05.09";
    unique(&dir, stamp)?.set_len(5)?;
    drop(unique(&dir, stamp)?);
    assert_eq!(
        dir.join("Reminote 2026-12-31 14.05.09.png")
            .metadata()?
            .len(),
        5
    );
    assert!(dir.join("Reminote 2026-12-31 14.05.09 (1).png").exists());
    std::fs::remove_dir_all(dir)?;
    Ok(())
}
pub(super) fn windows(overlay: &Overlay) -> Vec<Rect> {
    #[cfg(windows)]
    {
        use windows_sys::{
            Win32::{
                Foundation::{HWND, LPARAM, RECT},
                UI::WindowsAndMessaging::*,
            },
            core::BOOL,
        };
        unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
            let mut r = RECT::default();
            unsafe {
                if IsWindowVisible(hwnd) != 0
                    && IsIconic(hwnd) == 0
                    && GetWindowRect(hwnd, &mut r) != 0
                    && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT == 0
                {
                    (*(data as *mut Vec<Rect>)).push(Rect::from_min_max(
                        pos2(r.left as f32, r.top as f32),
                        pos2(r.right as f32, r.bottom as f32),
                    ));
                }
            }
            1
        }
        let mut all: Vec<Rect> = vec![];
        unsafe {
            EnumWindows(Some(collect), &raw mut all as LPARAM);
        }
        let s = &overlay.screen;
        let limit = bounds(&s.picture);
        all.into_iter()
            .map(|r| r.translate(vec2(-s.x as f32, -s.y as f32)).intersect(limit))
            .filter(Rect::is_positive)
            .collect()
    }
    #[cfg(not(windows))]
    {
        let _ = overlay;
        vec![]
    }
}
