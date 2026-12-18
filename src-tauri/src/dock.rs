use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::{
    thread,
    time::{Duration, Instant},
};
use tauri::{LogicalSize, PhysicalPosition, WebviewWindow};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetCursorPos, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId,
    IsWindowVisible, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow,
};
use windows::core::w;

/// The window is the dock itself, so the acrylic backdrop and rounded corners fit it.
const DOCK_HEIGHT: f64 = 64.0;
const DOCK_MARGIN: f64 = 6.0;
const HIDE_DELAY: Duration = Duration::from_millis(400);

/// Last foreground window that isn't ours, so a click can tell "focused app" from "the dock".
static LAST_FG: AtomicIsize = AtomicIsize::new(0);

pub fn last_foreground() -> HWND {
    HWND(LAST_FG.load(Ordering::Relaxed) as *mut c_void)
}

fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}

/// Whether one of our context menus is open. "#32768" is the window class of every Win32 popup menu.
fn menu_open(own_pid: u32) -> bool {
    unsafe {
        FindWindowW(w!("#32768"), None)
            .is_ok_and(|m| IsWindowVisible(m).as_bool() && pid_of(m) == own_pid)
    }
}

pub fn start(dock: WebviewWindow) -> tauri::Result<()> {
    let raw = dock.hwnd()?.0 as isize;
    if let Err(e) = window_vibrancy::apply_acrylic(&dock, None) {
        eprintln!("dock acrylic failed: {e}");
    }
    unsafe {
        let _ = DwmSetWindowAttribute(
            HWND(raw as *mut c_void),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &DWMWCP_ROUND as *const _ as *const c_void,
            std::mem::size_of_val(&DWMWCP_ROUND) as u32,
        );
    }
    let mon = dock.primary_monitor()?.expect("no monitor");
    let bottom = mon.position().y + mon.size().height as i32;
    let own_pid = std::process::id();

    thread::spawn(move || {
        let hwnd = HWND(raw as *mut c_void);
        let mut visible = false;
        let mut away_since: Option<Instant> = None;

        loop {
            thread::sleep(Duration::from_millis(60));
            unsafe {
                let fg = GetForegroundWindow();
                if !fg.is_invalid() && pid_of(fg) != own_pid {
                    LAST_FG.store(fg.0 as isize, Ordering::Relaxed);
                }

                let mut pt = POINT::default();
                if GetCursorPos(&mut pt).is_err() {
                    continue;
                }

                if !visible {
                    if pt.y >= bottom - 2 {
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        visible = true;
                        away_since = None;
                    }
                    continue;
                }

                let mut rc = RECT::default();
                let _ = GetWindowRect(hwnd, &mut rc);
                let near = pt.x >= rc.left - 24 && pt.x <= rc.right + 24 && pt.y >= rc.top - 24;

                if near || menu_open(own_pid) {
                    away_since = None;
                } else if away_since.get_or_insert_with(Instant::now).elapsed() > HIDE_DELAY {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    visible = false;
                    away_since = None;
                }
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn dock_resize(window: WebviewWindow, width: f64) -> Result<(), String> {
    let place = || -> tauri::Result<()> {
        let mon = window.primary_monitor()?.expect("no monitor");
        let scale = mon.scale_factor();
        window.set_size(LogicalSize::new(width, DOCK_HEIGHT))?;
        let w = (width * scale) as i32;
        let h = (DOCK_HEIGHT * scale) as i32;
        let x = mon.position().x + (mon.size().width as i32 - w) / 2;
        let y = mon.position().y + mon.size().height as i32 - h - (DOCK_MARGIN * scale) as i32;
        window.set_position(PhysicalPosition::new(x, y))
    };
    place().map_err(|e| e.to_string())
}
