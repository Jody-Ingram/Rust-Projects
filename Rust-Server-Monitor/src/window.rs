/*
Script   : window.rs
Version  : 1.0
Date     : 12/18/2026
Author   : Jody Ingram
Notes    : Manages the native Windows application window, rendering, keyboard and mouse events, refresh timers and graphical resources using the Windows API.
*/

use crate::{App, view};
use std::{cell::RefCell, ptr::null};

type Handle = isize;
type Proc = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;
#[repr(C)]
struct Class {
    style: u32,
    callback: Proc,
    class_extra: i32,
    window_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu: *const u16,
    name: *const u16,
}
#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[repr(C)]
#[derive(Default)]
struct Paint {
    dc: Handle,
    erase: i32,
    rect: Rect,
    restore: i32,
    update: i32,
    reserved: [u8; 32],
}
#[repr(C)]
#[derive(Default)]
struct Msg {
    window: Handle,
    id: u32,
    w: usize,
    l: isize,
    time: u32,
    x: i32,
    y: i32,
    private: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn SetProcessDPIAware() -> i32;
    fn LoadCursorW(instance: Handle, id: usize) -> Handle;
    fn RegisterClassW(class: *const Class) -> u16;
    fn AdjustWindowRect(rect: *mut Rect, style: u32, menu: i32) -> i32;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        param: usize,
    ) -> Handle;
    fn ShowWindow(hwnd: Handle, mode: i32) -> i32;
    fn SetTimer(hwnd: Handle, id: usize, ms: u32, callback: usize) -> usize;
    fn GetMessageW(msg: *mut Msg, hwnd: Handle, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn DefWindowProcW(hwnd: Handle, id: u32, w: usize, l: isize) -> isize;
    fn BeginPaint(hwnd: Handle, data: *mut Paint) -> Handle;
    fn EndPaint(hwnd: Handle, data: *const Paint) -> i32;
    fn InvalidateRect(hwnd: Handle, rect: *const Rect, erase: i32) -> i32;
    fn FillRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
    fn DrawTextW(dc: Handle, s: *const u16, len: i32, r: *mut Rect, flags: u32) -> i32;
    fn DestroyWindow(hwnd: Handle) -> i32;
    fn PostQuitMessage(code: i32);
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc: Handle) -> Handle;
    fn CreateCompatibleBitmap(dc: Handle, w: i32, h: i32) -> Handle;
    fn SelectObject(dc: Handle, obj: Handle) -> Handle;
    fn DeleteObject(obj: Handle) -> i32;
    fn DeleteDC(dc: Handle) -> i32;
    fn CreateSolidBrush(color: u32) -> Handle;
    fn CreateFontW(
        height: i32,
        width: i32,
        angle: i32,
        orient: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        name: *const u16,
    ) -> Handle;
    fn SetBkMode(dc: Handle, mode: i32) -> i32;
    fn SetTextColor(dc: Handle, color: u32) -> u32;
    fn BitBlt(
        dest: Handle,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: Handle,
        sx: i32,
        sy: i32,
        op: u32,
    ) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
// GDI stores red in the low byte, the reverse of HTML color notation.
fn color(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}
pub struct Canvas(Handle);
impl Canvas {
    pub fn rect(&self, x: i32, y: i32, w: i32, h: i32, rgb: u32) {
        // SAFETY: the DC is valid for this frame. FillRect borrows our brush.
        unsafe {
            let brush = CreateSolidBrush(color(rgb));
            FillRect(
                self.0,
                &Rect {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                brush,
            );
            DeleteObject(brush);
        }
    }
    pub fn text(&self, width: i32, x: i32, y: i32, size: i32, rgb: u32, s: &str) {
        let data = wide(s);
        // SAFETY: restore the original font before freeing the temporary font.
        unsafe {
            let font = CreateFontW(
                -size,
                0,
                0,
                0,
                if size > 20 { 600 } else { 500 },
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                wide("Segoe UI").as_ptr(),
            );
            let old = SelectObject(self.0, font);
            SetTextColor(self.0, color(rgb));
            DrawTextW(
                self.0,
                data.as_ptr(),
                -1,
                &mut Rect {
                    left: x,
                    top: y,
                    right: x + width,
                    bottom: y + size + 7,
                },
                0x8820,
            );
            SelectObject(self.0, old);
            DeleteObject(font);
        }
    }
}

thread_local! {static APP: RefCell<App> = RefCell::new(App::new());}

unsafe extern "system" fn events(hwnd: Handle, id: u32, w: usize, l: isize) -> isize {
    // Windows passes a live window handle and message-specific parameters.
    unsafe {
        match id {
            0x000f => {
                // WM_PAINT. Draw off screen, then copy once to prevent flicker.
                let mut paint = Paint::default();
                let screen = BeginPaint(hwnd, &mut paint);
                let dc = CreateCompatibleDC(screen);
                let bitmap = CreateCompatibleBitmap(screen, 994, 652);
                let old = SelectObject(dc, bitmap);
                SetBkMode(dc, 1);
                APP.with_borrow(|app| view::draw(&Canvas(dc), app));
                BitBlt(screen, 0, 0, 994, 652, dc, 0, 0, 0x00CC0020);
                SelectObject(dc, old);
                DeleteObject(bitmap);
                DeleteDC(dc);
                EndPaint(hwnd, &paint);
            }
            0x0113 => {
                // WM_TIMER
                APP.with_borrow_mut(App::tick);
                InvalidateRect(hwnd, null(), 0);
            }
            0x0201 => {
                APP.with_borrow_mut(|a| a.click(l as i16 as i32, (l >> 16) as i16 as i32));
                InvalidateRect(hwnd, null(), 0);
            }
            0x020a => {
                APP.with_borrow_mut(|a| a.scroll(if (w >> 16) as i16 > 0 { -3 } else { 3 }));
                InvalidateRect(hwnd, null(), 0);
            }
            0x0100 => {
                if w == 27 {
                    DestroyWindow(hwnd);
                    return 0;
                }
                if l & (1 << 30) == 0 || matches!(w, 33 | 34 | 38 | 40) {
                    APP.with_borrow_mut(|a| a.key(w));
                }
                InvalidateRect(hwnd, null(), 0);
            }
            2 => PostQuitMessage(0), // WM_DESTROY
            _ => return DefWindowProcW(hwnd, id, w, l),
        }
    }
    0
}

pub fn run() {
    // Both UTF-16 strings and the callback remain valid for the message loop.
    unsafe {
        SetProcessDPIAware();
        let name = wide("Rust Server Monitor");
        let instance = GetModuleHandleW(null());
        let class = Class {
            style: 0,
            callback: events,
            class_extra: 0,
            window_extra: 0,
            instance,
            icon: 0,
            cursor: LoadCursorW(0, 32512),
            background: 0,
            menu: null(),
            name: name.as_ptr(),
        };
        assert_ne!(RegisterClassW(&class), 0);
        let style = 0x00CA0000; // caption, system menu, minimize
        let mut r = Rect {
            right: 994,
            bottom: 652,
            ..Default::default()
        };
        AdjustWindowRect(&mut r, style, 0);
        let hwnd = CreateWindowExW(
            0,
            name.as_ptr(),
            name.as_ptr(),
            style,
            i32::MIN,
            0,
            r.right - r.left,
            r.bottom - r.top,
            0,
            0,
            instance,
            0,
        );
        assert_ne!(hwnd, 0);
        APP.with(|_| {});
        assert_ne!(SetTimer(hwnd, 1, 1000, 0), 0);
        ShowWindow(hwnd, 1);
        let mut msg = Msg::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: isize,
        verb: usize,
        path: *const u16,
        args: usize,
        dir: usize,
        show: i32,
    ) -> isize;
}
pub fn open(path: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let p: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe { ShellExecuteW(0, 0, p.as_ptr(), 0, 0, 1) > 32 }
}
#[test]
fn paint_dashboard() {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(hwnd: Handle) -> Handle;
        fn ReleaseDC(hwnd: Handle, dc: Handle) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn GetDIBits(
            dc: Handle,
            bmp: Handle,
            start: u32,
            count: u32,
            buf: *mut u8,
            info: *mut u32,
            mode: u32,
        ) -> i32;
    }
    unsafe {
        let screen = GetDC(0);
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, 994, 652);
        let old = SelectObject(dc, bmp);
        SetBkMode(dc, 1);
        view::draw(&Canvas(dc), &crate::example());
        SelectObject(dc, old);
        let mut info = [40, 994, (-652i32) as u32, 0x200001, 0, 0, 0, 0, 0, 0, 0];
        let mut buf = vec![0u8; 994 * 652 * 4];
        let lines = GetDIBits(dc, bmp, 0, 652, buf.as_mut_ptr(), info.as_mut_ptr(), 0);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(0, screen);
        assert_eq!(lines, 652);
        assert_eq!(&buf[4 * (994 * 30 + 840)..][..3], &[0xbf, 0xe5, 0x56]);
        if let Some(path) = std::env::var_os("RSM_TEST_PIXELS") {
            std::fs::write(path, buf).unwrap()
        }
    }
}
