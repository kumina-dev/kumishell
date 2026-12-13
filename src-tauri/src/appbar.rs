use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::Shell::{
    ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, ShowWindow, GWL_EXSTYLE, SW_SHOWNOACTIVATE, WM_USER,
    WS_EX_NOACTIVATE,
};

pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: WM_USER + 1,
        ..Default::default()
    }
}

pub fn register(hwnd: HWND, x: i32, y: i32, width: i32, height: i32) -> Rect {
    let mut abd = data(hwnd);
    unsafe {
        SHAppBarMessage(ABM_NEW, &mut abd);
        abd.uEdge = ABE_TOP;
        abd.rc = RECT {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        };
        SHAppBarMessage(ABM_QUERYPOS, &mut abd);
        abd.rc.bottom = abd.rc.top + height;
        SHAppBarMessage(ABM_SETPOS, &mut abd);
    }
    Rect {
        x: abd.rc.left,
        y: abd.rc.top,
        w: abd.rc.right - abd.rc.left,
        h: abd.rc.bottom - abd.rc.top,
    }
}

pub fn remove(hwnd: HWND) {
    let mut abd = data(hwnd);
    unsafe {
        SHAppBarMessage(ABM_REMOVE, &mut abd);
    }
}

/// Clicks still work, but the window never takes focus from what you're typing in.
pub fn no_activate(hwnd: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE.0 as isize);
    }
}

pub fn show_no_activate(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}
