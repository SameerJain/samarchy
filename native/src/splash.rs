//! A small native "please wait" card. The picker cannot draw until its themes and graphics
//! are ready, which can take seconds, so this fills the gap.
use std::{
    ptr::{null, null_mut},
    sync::mpsc,
    thread,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount64},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};

const CLASS: *const u16 = w!("SamarchySplash");
const SIZE: (i32, i32) = (340, 104);
const BAR: RECT = RECT {
    left: 24,
    top: 74,
    right: 316,
    bottom: 78,
};

const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    r | g << 8 | b << 16
}

/// Stays on screen until dropped.
pub struct Splash(usize, Option<thread::JoinHandle<()>>);

impl Splash {
    pub fn new(text: &str) -> Self {
        let title: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let (tx, rx) = mpsc::channel();
        // Its own thread keeps the bar moving while the caller works.
        let thread = thread::spawn(move || unsafe {
            let hwnd = create(&title);
            let _ = tx.send(hwnd as usize);
            let mut msg = MSG::default();
            while !hwnd.is_null() && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
        });
        Self(rx.recv().unwrap_or(0), Some(thread))
    }
}

impl Drop for Splash {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { PostMessageW(self.0 as HWND, WM_CLOSE, 0, 0) };
        }
        if let Some(thread) = self.1.take() {
            let _ = thread.join();
        }
    }
}

unsafe fn create(title: &[u16]) -> HWND {
    unsafe {
        // Must come before the first window, or the picker would be blurry on scaled screens.
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_APPSTARTING),
            hbrBackground: CreateSolidBrush(rgb(22, 25, 33)),
            lpszClassName: CLASS,
            ..Default::default()
        });
        let dpi = GetDpiForSystem() as i32;
        let (w, h) = (SIZE.0 * dpi / 96, SIZE.1 * dpi / 96);
        // The window title is the text, so screen readers get it too.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS,
            title.as_ptr(),
            WS_POPUP,
            (GetSystemMetrics(SM_CXSCREEN) - w) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - h) / 2,
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return hwnd;
        }
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&DWMWCP_ROUND as *const i32).cast(),
            4,
        );
        let mut animate = 1i32;
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animate).cast(), 0);
        if animate != 0 {
            SetTimer(hwnd, 1, 15, None);
        }
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        UpdateWindow(hwnd);
        hwnd
    }
}

/// Left and right edges of the moving part of the bar, `ms` into the animation.
fn segment(ms: u64) -> (i32, i32) {
    let t = (ms % 1600) as f32 / 1600.;
    let width = BAR.right - BAR.left;
    let x = BAR.left - 96 + (t * t * (3. - 2. * t) * (width + 96) as f32) as i32;
    (x.max(BAR.left), (x + 96).min(BAR.right))
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let dpi = GetDpiForWindow(hwnd) as i32;
        let area = |left, top, right, bottom| RECT {
            left: left * dpi / 96,
            top: top * dpi / 96,
            right: right * dpi / 96,
            bottom: bottom * dpi / 96,
        };
        let bar = area(BAR.left, BAR.top, BAR.right, BAR.bottom);
        match msg {
            WM_TIMER => {
                InvalidateRect(hwnd, &bar, 0);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                if ps.rcPaint.top < bar.top {
                    let icon = area(24, 22, 56, 54);
                    let size = icon.right - icon.left;
                    let image = LoadImageW(
                        GetModuleHandleW(null()),
                        1 as *const u16,
                        IMAGE_ICON,
                        size,
                        size,
                        LR_SHARED,
                    );
                    DrawIconEx(
                        dc,
                        icon.left,
                        icon.top,
                        image,
                        size,
                        size,
                        0,
                        null_mut(),
                        DI_NORMAL,
                    );
                    let mut text = [0; 128];
                    let len = GetWindowTextW(hwnd, text.as_mut_ptr(), 128);
                    let font = CreateFontW(
                        -17 * dpi / 96,
                        0,
                        0,
                        0,
                        FW_NORMAL as i32,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET as u32,
                        0,
                        0,
                        CLEARTYPE_QUALITY as u32,
                        0,
                        w!("Arial"),
                    );
                    let old = SelectObject(dc, font);
                    SetBkMode(dc, TRANSPARENT as i32);
                    SetTextColor(dc, rgb(231, 235, 245));
                    DrawTextW(
                        dc,
                        text.as_ptr(),
                        len,
                        &mut area(70, 22, 316, 54),
                        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );
                    SelectObject(dc, old);
                    DeleteObject(font);
                }
                let (left, right) = segment(GetTickCount64());
                // Drawn side by side, never on top of each other, so nothing flickers.
                for (from, to, color) in [
                    (BAR.left, left, rgb(42, 73, 105)),
                    (left, right, rgb(149, 202, 247)),
                    (right, BAR.right, rgb(42, 73, 105)),
                ] {
                    SetDCBrushColor(dc, color);
                    FillRect(
                        dc,
                        &area(from, BAR.top, to, BAR.bottom),
                        GetStockObject(DC_BRUSH),
                    );
                }
                EndPaint(hwnd, &ps);
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn card_shows_until_dropped() {
        let splash = Splash::new("Opening Samarchy…");
        let hwnd = splash.0 as HWND;
        assert_eq!(unsafe { IsWindowVisible(hwnd) }, 1);
        drop(splash);
        assert_eq!(unsafe { IsWindow(hwnd) }, 0);
    }
    #[test]
    fn moving_part_stays_inside_the_bar() {
        for ms in 0..1600 {
            let (left, right) = segment(ms);
            assert!(
                BAR.left <= left && left <= right && right <= BAR.right,
                "{ms}"
            );
        }
    }
}
