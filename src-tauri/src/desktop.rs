use std::ffi::c_void;
use std::path::PathBuf;
use std::process::Command;
use std::{thread, time::Duration};
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, HWND_BOTTOM, IsIconic, IsWindowVisible, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

fn to_bottom(hwnd: HWND) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_BOTTOM),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn start(win: WebviewWindow) -> tauri::Result<()> {
    let raw = win.hwnd()?.0 as isize;
    let hwnd = HWND(raw as *mut c_void);

    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize,
        );
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }

    let mon = win.primary_monitor()?.expect("no monitor");
    let bar = (crate::BAR_HEIGHT * mon.scale_factor()) as u32;
    win.set_position(PhysicalPosition::new(
        mon.position().x,
        mon.position().y + bar as i32,
    ))?;
    win.set_size(PhysicalSize::new(mon.size().width, mon.size().height - bar))?;
    to_bottom(hwnd);

    // Clicks and Win+D can pull it up or hide it; keep it at the bottom.
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_millis(250));
            let hwnd = HWND(raw as *mut c_void);
            unsafe {
                if IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
            }
            to_bottom(hwnd);
        }
    });
    Ok(())
}

#[tauri::command]
pub fn projects() -> Vec<String> {
    crate::settings::get().projects
}

#[tauri::command]
pub fn open_project(name: String) {
    if !projects().contains(&name) {
        return;
    }
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let code = PathBuf::from(local)
        .join("Programs")
        .join("Microsoft VS Code")
        .join("Code.exe");
    let _ = Command::new(code)
        .arg(PathBuf::from(home).join("Projects").join(name))
        .spawn();
}
