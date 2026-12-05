//! Captures part of a window as an image (for "Save PNG").
//!
//! gpui renders with DirectX; `PrintWindow` with `PW_RENDERFULLCONTENT` asks
//! DWM for the composed client area. If that comes back blank (some drivers),
//! the region is copied from the screen instead; the app is in front when the
//! user clicks the button, so that shows the same pixels.

use gpui::{Bounds, Pixels, Window};
use image::RgbaImage;

#[cfg(windows)]
pub fn capture(window: &Window, region: Bounds<Pixels>) -> Result<RgbaImage, String> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, ClientToScreen, CreateCompatibleBitmap,
            CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits,
            ReleaseDC, SRCCOPY, SelectObject,
        },
        Storage::Xps::PrintWindow,
        UI::WindowsAndMessaging::GetClientRect,
    };

    const PW_CLIENTONLY: u32 = 0x1;
    const PW_RENDERFULLCONTENT: u32 = 0x2;

    let handle = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return Err("not a Win32 window".into());
    };
    let hwnd = handle.hwnd.get() as HWND;
    let scale = window.scale_factor();

    // SAFETY: plain GDI calls on our own window; every handle created here is
    // released before returning.
    unsafe {
        let mut client = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetClientRect(hwnd, &mut client) == 0 {
            return Err("could not read the window size".into());
        }
        let (width, height) = (client.right - client.left, client.bottom - client.top);
        if width <= 0 || height <= 0 {
            return Err("the window is minimised".into());
        }
        let window_dc = GetDC(hwnd);
        let memory_dc = CreateCompatibleDC(window_dc);
        let bitmap = CreateCompatibleBitmap(window_dc, width, height);
        let previous = SelectObject(memory_dc, bitmap);

        let read = |pixels: &mut Vec<u8>| -> bool {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            pixels.resize((width * height * 4) as usize, 0);
            GetDIBits(
                memory_dc,
                bitmap,
                0,
                height as u32,
                pixels.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            ) != 0
        };

        let mut pixels = Vec::new();
        let printed = PrintWindow(hwnd, memory_dc, PW_CLIENTONLY | PW_RENDERFULLCONTENT) != 0;
        let mut ok = printed && read(&mut pixels);
        if !ok
            || pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[..3] == [0, 0, 0])
        {
            // Fall back to the screen.
            let screen = GetDC(std::ptr::null_mut());
            let mut origin = POINT { x: 0, y: 0 };
            ClientToScreen(hwnd, &mut origin);
            BitBlt(
                memory_dc, 0, 0, width, height, screen, origin.x, origin.y, SRCCOPY,
            );
            ReleaseDC(std::ptr::null_mut(), screen);
            ok = read(&mut pixels);
        }

        SelectObject(memory_dc, previous);
        DeleteObject(bitmap);
        DeleteDC(memory_dc);
        ReleaseDC(hwnd, window_dc);
        if !ok {
            return Err("could not read the window contents".into());
        }

        let px = |v: Pixels, max: i32| ((f32::from(v) * scale).round() as i32).clamp(0, max);
        let (x0, x1) = (px(region.left(), width), px(region.right(), width));
        let (y0, y1) = (px(region.top(), height), px(region.bottom(), height));
        if x1 <= x0 || y1 <= y0 {
            return Err("the graph is outside the window".into());
        }
        let mut image = RgbaImage::new((x1 - x0) as u32, (y1 - y0) as u32);
        for (y, row) in (y0..y1).enumerate() {
            for (x, col) in (x0..x1).enumerate() {
                let i = ((row * width + col) * 4) as usize;
                let (b, g, r) = (pixels[i], pixels[i + 1], pixels[i + 2]);
                image.put_pixel(x as u32, y as u32, image::Rgba([r, g, b, 255]));
            }
        }
        Ok(image)
    }
}

#[cfg(not(windows))]
pub fn capture(_: &Window, _: Bounds<Pixels>) -> Result<RgbaImage, String> {
    Err("PNG export is only available on Windows".into())
}
