//! Win32 宿主后端（仅 `cfg(windows)` 编译）：Win32 只做窗口宿主，
//! 所有可见元素由 `render::render_shell` 产出的指令自绘（GDI 双缓冲阶段；
//! Direct2D/DirectWrite/DirectComposition + Mica 为 P2 替换项）。
//!
//! 注意：本模块在 Linux 云主机上未参与编译，尚未通过 Windows 真机验收。

#![allow(non_snake_case)]

use super::render::{render_shell, Align, DrawCmd};
use super::state::{Dispatch, ShellState};
use std::ffi::c_void;

type HWND = *mut c_void;
type HINSTANCE = *mut c_void;
type HDC = *mut c_void;
type HBRUSH = *mut c_void;
type HFONT = *mut c_void;
type HGLOBAL = *mut c_void;

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const SW_SHOW: i32 = 5;
const WM_PAINT: u32 = 0x000F;
const WM_SIZE: u32 = 0x0005;
const WM_DESTROY: u32 = 0x0002;
const WM_DPICHANGED: u32 = 0x02E0;
const WM_KEYDOWN: u32 = 0x0100;
const CS_HREDRAW: u32 = 0x0002;
const CS_VREDRAW: u32 = 0x0001;
const VK_F5: usize = 0x74;
const IDC_ARROW: usize = 32512;
const MB_ICONINFORMATION: u32 = 0x40;
const TRANSPARENT: i32 = 1;
const DT_LEFT: u32 = 0x0;
const DT_CENTER: u32 = 0x1;
const DT_RIGHT: u32 = 0x2;
const DT_VCENTER: u32 = 0x4;
const DT_SINGLELINE: u32 = 0x20;

#[repr(C)]
struct WNDCLASSW {
    style: u32,
    lpfnWndProc: Option<unsafe extern "system" fn(HWND, u32, usize, isize) -> isize>,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: *mut c_void,
    hCursor: *mut c_void,
    hbrBackground: HBRUSH,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: u32,
    wParam: usize,
    lParam: isize,
    time: u32,
    pt: POINT,
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: HDC,
    fErase: i32,
    rcPaint: [i32; 4],
    fRestore: i32,
    fIncUpdate: i32,
    rgbReserved: [u8; 32],
}

#[repr(C)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct BITMAPINFOHEADER {
    biSize: u32,
    biWidth: i32,
    biHeight: i32,
    biPlanes: u16,
    biBitCount: u16,
    biCompression: u32,
    biSizeImage: u32,
    biXPelsPerMeter: i32,
    biYPelsPerMeter: i32,
    biClrUsed: u32,
    biClrImportant: u32,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> u16;
    fn CreateWindowExW(
        dwExStyle: u32,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: u32,
        x: i32,
        y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: *mut c_void,
        hInstance: HINSTANCE,
        lpParam: *mut c_void,
    ) -> HWND;
    fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> i32;
    fn UpdateWindow(hWnd: HWND) -> i32;
    fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: u32, wMsgFilterMax: u32) -> i32;
    fn TranslateMessage(lpMsg: *const MSG) -> i32;
    fn DispatchMessageW(lpMsg: *const MSG) -> isize;
    fn DefWindowProcW(hWnd: HWND, msg: u32, wParam: usize, lParam: isize) -> isize;
    fn BeginPaint(hWnd: HWND, lpPaint: *mut PAINTSTRUCT) -> HDC;
    fn EndPaint(hWnd: HWND, lpPaint: *const PAINTSTRUCT) -> i32;
    fn GetClientRect(hWnd: HWND, lpRect: *mut RECT) -> i32;
    fn FillRect(hdc: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
    fn InvalidateRect(hWnd: HWND, lpRect: *const RECT, bErase: i32) -> i32;
    fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: *const u16) -> *mut c_void;
    fn GetDpiForWindow(hWnd: HWND) -> u32;
    fn PostQuitMessage(nExitCode: i32);
    fn MessageBoxW(hWnd: HWND, lpText: *const u16, lpCaption: *const u16, uType: u32) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: HDC) -> HDC;
    fn CreateCompatibleBitmap(hdc: HDC, cx: i32, cy: i32) -> *mut c_void;
    fn SelectObject(hdc: HDC, h: *mut c_void) -> *mut c_void;
    fn DeleteObject(h: *mut c_void) -> i32;
    fn DeleteDC(hdc: HDC) -> i32;
    fn BitBlt(
        hdcDest: HDC,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdcSrc: HDC,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
    fn CreateSolidBrush(color: u32) -> HBRUSH;
    fn CreateFontW(
        cHeight: i32,
        cWidth: i32,
        cEscapement: i32,
        cOrientation: i32,
        cWeight: i32,
        bItalic: u32,
        bUnderline: u32,
        bStrikeOut: u32,
        iCharSet: u32,
        iOutPrecision: u32,
        iClipPrecision: u32,
        iQuality: u32,
        iPitchAndFamily: u32,
        pszFaceName: *const u16,
    ) -> HFONT;
    fn SetTextColor(hdc: HDC, color: u32) -> u32;
    fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    fn DrawTextW(hdc: HDC, lpchText: *const u16, cchText: i32, lprc: *mut RECT, format: u32)
        -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: HWND,
        dwAttribute: u32,
        pvAttribute: *const c_void,
        cbAttribute: u32,
    ) -> i32;
}

const SRCCOPY: u32 = 0x00CC_0020;
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn colorref(rgba: u32) -> u32 {
    let r = (rgba >> 24) & 0xFF;
    let g = (rgba >> 16) & 0xFF;
    let b = (rgba >> 8) & 0xFF;
    r | (g << 8) | (b << 16)
}

struct Host {
    state: ShellState,
    dpi: u32,
}

thread_local! {
    static HOST: std::cell::RefCell<Host> = std::cell::RefCell::new(Host { state: ShellState::new(), dpi: 96 });
}

fn paint(hwnd: HWND, hdc: HDC, w: i32, h: i32) {
    HOST.with(|cell| {
        let host = cell.borrow();
        let scale = host.dpi as f32 / 96.0;
        let cmds = render_shell(&host.state, w, h, scale, host.state.theme_dark);
        unsafe {
            let mem = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, w.max(1), h.max(1));
            let old = SelectObject(mem, bmp);
            for cmd in &cmds {
                match cmd {
                    DrawCmd::FillRect { rect, color, .. } => {
                        let brush = CreateSolidBrush(colorref(*color));
                        let rc = RECT {
                            left: rect.x,
                            top: rect.y,
                            right: rect.right(),
                            bottom: rect.bottom(),
                        };
                        FillRect(mem, &rc, brush);
                        DeleteObject(brush as *mut c_void);
                    }
                    DrawCmd::StrokeRect { rect, color, .. } => {
                        // 1px 逻辑线宽描边（GDI 阶段用 4 条填充边近似；D2D 阶段改圆角描边）
                        let brush = CreateSolidBrush(colorref(*color));
                        let t = scale.max(1.0) as i32;
                        for rc in [
                            RECT {
                                left: rect.x,
                                top: rect.y,
                                right: rect.right(),
                                bottom: rect.y + t,
                            },
                            RECT {
                                left: rect.x,
                                top: rect.bottom() - t,
                                right: rect.right(),
                                bottom: rect.bottom(),
                            },
                            RECT {
                                left: rect.x,
                                top: rect.y,
                                right: rect.x + t,
                                bottom: rect.bottom(),
                            },
                            RECT {
                                left: rect.right() - t,
                                top: rect.y,
                                right: rect.right(),
                                bottom: rect.bottom(),
                            },
                        ] {
                            FillRect(mem, &rc, brush);
                        }
                        DeleteObject(brush as *mut c_void);
                    }
                    DrawCmd::Text {
                        rect,
                        text,
                        size,
                        color,
                        weight,
                        align,
                    } => {
                        let face = wide("Segoe UI Variable Text");
                        let font = CreateFontW(
                            -(*size as i32),
                            0,
                            0,
                            0,
                            *weight as i32,
                            0,
                            0,
                            0,
                            1,
                            0,
                            0,
                            5,
                            0,
                            face.as_ptr(),
                        );
                        let prev = SelectObject(mem, font as *mut c_void);
                        SetBkMode(mem, TRANSPARENT);
                        SetTextColor(mem, colorref(*color));
                        let buf: Vec<u16> = text.encode_utf16().collect();
                        let mut rc = RECT {
                            left: rect.x,
                            top: rect.y,
                            right: rect.right(),
                            bottom: rect.bottom(),
                        };
                        let fmt = DT_SINGLELINE
                            | DT_VCENTER
                            | match align {
                                Align::Left => DT_LEFT,
                                Align::Center => DT_CENTER,
                                Align::Right => DT_RIGHT,
                            };
                        DrawTextW(mem, buf.as_ptr(), buf.len() as i32, &mut rc, fmt);
                        SelectObject(mem, prev);
                        DeleteObject(font as *mut c_void);
                    }
                    DrawCmd::PushClip { .. } | DrawCmd::PopClip => {}
                }
            }
            BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
        }
    });
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_SIZE => {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_DPICHANGED => {
            HOST.with(|c| c.borrow_mut().dpi = GetDpiForWindow(hwnd).max(96));
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_KEYDOWN if wparam == VK_F5 => {
            let msg = HOST.with(|c| {
                let mut h = c.borrow_mut();
                let out = h.state.dispatch(crate::idm::IDM_FILE_NEW);
                match out {
                    Dispatch::Handled(s) | Dispatch::NeedsDialog(s) => s.to_owned(),
                    _ => String::new(),
                }
            });
            if !msg.is_empty() {
                let t = wide(&msg);
                let cap = wide("RNpp");
                MessageBoxW(hwnd, t.as_ptr(), cap.as_ptr(), MB_ICONINFORMATION);
            }
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            GetClientRect(hwnd, &mut rc);
            paint(hwnd, hdc, rc.right - rc.left, rc.bottom - rc.top);
            EndPaint(hwnd, &ps);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// 启动 Win32 宿主消息循环（由 `rnpp-gui` 二进制在 Windows 上调用）。
pub fn run(initial_dark: bool) -> Result<(), String> {
    unsafe {
        let hinstance = std::ptr::null_mut();
        let class_name = wide("RNppShellHost");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW as *const u16),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 {
            return Err("RegisterClassW failed".into());
        }
        let title = wide("RNpp");
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            100,
            100,
            1280,
            800,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            return Err("CreateWindowExW failed".into());
        }
        HOST.with(|c| {
            let mut h = c.borrow_mut();
            h.state.theme_dark = initial_dark;
            h.dpi = GetDpiForWindow(hwnd).max(96);
            h.state.dispatch(crate::idm::IDM_FILE_NEW);
        });
        let dark: i32 = if initial_dark { 1 } else { 0 };
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}

// 保留给后续事件驱动阶段的导出符号占位（避免未使用告警）。
#[allow(dead_code)]
fn _unused(_: HGLOBAL) {}
