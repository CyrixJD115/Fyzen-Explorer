//! The picture while Fyzen unpacks: its emblem, as far as the work is done. Drawn
//! by hand into a window with an alpha channel, since Qt is still in the box.
use std::{ffi::c_void, ptr, time::Instant};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM},
        Graphics::Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC,
            CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetMonitorInfoW, HBITMAP, HDC, MONITOR_DEFAULTTOPRIMARY,
            MONITORINFO, MonitorFromPoint, SelectObject,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, SetProcessDpiAwarenessContext},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, IDC_APPSTARTING, LoadCursorW, LoadIconW,
                MB_ICONERROR, MB_OK, MSG, MessageBoxW, PM_REMOVE, PeekMessageW, RegisterClassW, SPI_GETCLIENTAREAANIMATION,
                SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, ShowWindow, SystemParametersInfoW, TranslateMessage, ULW_ALPHA,
                UpdateLayeredWindow, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{BOOL, PCWSTR, w},
};

/// Both frames are twice as large as the picture at 100 %.
const WIDTH: usize = 880;
const HEIGHT: usize = 560;
static FRAMES: &[u8] = include_bytes!("splash.zst");

pub struct Splash {
    window: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    pixels: *mut u32,
    size: (usize, usize),
    at: POINT,
    plan: Vec<u32>,
    full: Vec<u32>,
    begun: Instant,
    shown: f32,
    /// Windows can be told to leave out animations.
    still: bool,
}

unsafe extern "system" fn proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: passes on what came.
    unsafe { DefWindowProcW(window, message, w, l) }
}
pub fn complain(text: &str) {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the text ends with a zero.
    unsafe { MessageBoxW(None, PCWSTR(text.as_ptr()), w!("Fyzen Explorer"), MB_OK | MB_ICONERROR) };
}
/// Average the pixels below each new one, with their transparency.
fn scaled(from: &[u8], size: (usize, usize)) -> Vec<u32> {
    let mut out = Vec::with_capacity(size.0 * size.1);
    let span = |i: usize, new: usize, old: usize| {
        let (a, b) = (i * old / new, ((i + 1) * old).div_ceil(new));
        a..b.max(a + 1).min(old)
    };
    for y in 0..size.1 {
        for x in 0..size.0 {
            let (mut sum, mut n) = ([0u32; 4], 0);
            for v in span(y, size.1, HEIGHT) {
                for u in span(x, size.0, WIDTH) {
                    let p = &from[(v * WIDTH + u) * 4..][..4];
                    let alpha = u32::from(p[3]);
                    for c in 0..3 {
                        sum[c] += u32::from(p[c]) * alpha / 255;
                    }
                    sum[3] += alpha;
                    n += 1;
                }
            }
            out.push(sum[0] / n | sum[1] / n << 8 | sum[2] / n << 16 | sum[3] / n << 24);
        }
    }
    out
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = (t.clamp(0.0, 1.0) * 256.0) as u32;
    let part = |s: u32| ((a >> s & 255) * (256 - t) + (b >> s & 255) * t) >> 8 << s;
    part(0) | part(8) | part(16) | part(24)
}
/// The same number for the same cell, between 0 and 1.
fn chance(x: usize, y: usize) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    ((h ^ h >> 13) & 0xFFFF) as f32 / 65535.0
}

impl Splash {
    pub fn open() -> Option<Self> {
        let frames = zstd::decode_all(FRAMES).ok()?;
        let half = WIDTH * HEIGHT * 4;
        if frames.len() != half * 2 {
            return None;
        }
        // SAFETY: every structure is filled in as its call demands, and what is
        // made here is released in drop.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let scale = f64::from(GetDpiForSystem()) / 192.0;
            let scale = scale.clamp(0.5, 1.0);
            let size = ((WIDTH as f64 * scale) as usize, (HEIGHT as f64 * scale) as usize);
            let mut cursor = POINT::default();
            let _ = GetCursorPos(&mut cursor);
            let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(MonitorFromPoint(cursor, MONITOR_DEFAULTTOPRIMARY), &mut screen).as_bool() {
                return None;
            }
            let r = screen.rcWork;
            let at = POINT { x: (r.left + r.right - size.0 as i32) / 2, y: (r.top + r.bottom - size.1 as i32) / 2 };
            let instance = GetModuleHandleW(None).ok()?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_APPSTARTING).ok()?,
                hIcon: LoadIconW(Some(instance.into()), PCWSTR(ptr::without_provenance(1))).unwrap_or_default(),
                lpszClassName: w!("FyzenSplash"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let window = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST, w!("FyzenSplash"), w!("Fyzen Explorer"), WS_POPUP,
                at.x, at.y, size.0 as i32, size.1 as i32, None, None, Some(instance.into()), None,
            )
            .ok()?;
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size.0 as i32,
                    biHeight: -(size.1 as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = CreateCompatibleDC(None);
            let mut pixels: *mut c_void = ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut pixels, None, 0);
            let Some(bitmap) = bitmap.ok().filter(|_| !pixels.is_null()) else {
                let _ = DestroyWindow(window);
                let _ = DeleteDC(dc);
                return None;
            };
            SelectObject(dc, bitmap.into());
            let mut moves = BOOL(1);
            let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut moves).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
            let mut splash = Self {
                window, dc, bitmap, pixels: pixels.cast(), size, at,
                plan: scaled(&frames[..half], size), full: scaled(&frames[half..], size),
                begun: Instant::now(), shown: 0.0, still: !moves.as_bool(),
            };
            splash.draw(0.0);
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            Some(splash)
        }
    }
    pub fn show(&mut self, done: f32) {
        // Follow the work smoothly, and never run ahead of it.
        self.shown += (done.clamp(0.0, 1.0) - self.shown) * if self.still { 1.0 } else { 0.2 };
        let age = self.begun.elapsed().as_secs_f32();
        self.draw(if self.still { 1.0 } else { (age / 0.18).min(1.0) });
    }
    /// All of it, for long enough to be seen.
    pub fn finish(&mut self) {
        for _ in 0..if self.still { 0 } else { 14 } {
            self.show(1.0);
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        self.shown = 1.0;
        self.draw(1.0);
    }
    pub fn close(mut self) {
        for step in (0..if self.still { 0 } else { 10 }).rev() {
            self.draw(step as f32 / 10.0);
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
    }
    fn draw(&mut self, opacity: f32) {
        let (width, height) = self.size;
        let unit = width as f32 / 440.0;
        let cell = (6.0 * unit) as usize;
        // SAFETY: the bitmap has exactly this many pixels and only this thread
        // writes to them.
        let out = unsafe { std::slice::from_raw_parts_mut(self.pixels, width * height) };
        out.copy_from_slice(&self.plan);
        // The emblem lies in this square. It is written from the bottom up.
        let (left, top, side) = ((156.0 * unit) as usize, (36.0 * unit) as usize, (128.0 * unit) as usize);
        for y in top..(top + side).min(height) {
            for x in left..(left + side).min(width) {
                let (cx, cy) = ((x - left) / cell, (y - top) / cell);
                let from_bottom = 1.0 - (cy * cell) as f32 / side as f32;
                let turn = from_bottom * 0.78 + chance(cx, cy) * 0.22;
                let part = (self.shown * 1.12 - turn) / 0.08;
                if part > 0.0 {
                    let i = y * width + x;
                    out[i] = mix(self.plan[i], self.full[i], part);
                    if part < 1.0 && self.shown < 1.0 {
                        // The cell being written lights up.
                        out[i] = mix(out[i], 0xFF9A_FFFF, 0.45 * (1.0 - part));
                    }
                }
            }
        }
        const SEGMENTS: usize = 40;
        let (bar, step) = ((70.0 * unit) as usize, 7.5 * unit);
        for s in 0..SEGMENTS {
            let x0 = bar + (s as f32 * step) as usize;
            let on = (self.shown * SEGMENTS as f32 - s as f32).clamp(0.0, 1.0);
            let light = mix(0xFF00_E0F0, 0xFF48_8DF8, s as f32 / SEGMENTS as f32);
            for y in (222.0 * unit) as usize..(232.0 * unit) as usize {
                for x in x0..x0 + (step - 2.0 * unit) as usize {
                    let i = y * width + x;
                    out[i] = mix(mix(out[i], light, 0.13), light, on);
                }
            }
        }
        let size = SIZE { cx: width as i32, cy: height as i32 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (opacity * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        // SAFETY: all of these live until the end of the call.
        unsafe {
            let _ = UpdateLayeredWindow(self.window, None, Some(&self.at), Some(&size), Some(self.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}
impl Drop for Splash {
    fn drop(&mut self) {
        // SAFETY: these are ours, and nothing uses them any more.
        unsafe {
            let _ = DestroyWindow(self.window);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}
