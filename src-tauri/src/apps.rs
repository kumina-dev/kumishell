use serde::Serialize;
use std::ffi::c_void;
use std::path::Path;
use std::process::Command;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetWindow, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_MINIMIZE,
    SW_RESTORE, SetForegroundWindow, ShowWindow, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PWSTR};

use crate::dock;
use crate::icons::{self, Source};

#[derive(Serialize)]
pub struct DockItem {
    id: String,
    name: String,
    icon: Option<String>,
    pinned: bool,
    running: bool,
}

struct AppWindow {
    hwnd: HWND,
    /// Lowercase file name, used as the dock id.
    exe: String,
    path: String,
}

const IGNORED_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];

fn pins() -> Vec<crate::settings::Pin> {
    crate::settings::get().pins
}

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let list = &mut *(lparam.0 as *mut Vec<HWND>);
        list.push(hwnd);
    }
    true.into()
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

fn is_app_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) == 0 {
            return false;
        }
        if GetWindow(hwnd, GW_OWNER).is_ok() {
            return false;
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return false;
        }
    }
    !IGNORED_CLASSES.contains(&class_name(hwnd).as_str())
}

/// The window's process id and full exe path.
fn exe_path(hwnd: HWND) -> Option<(u32, String)> {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let res = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        res.ok()?;
        Some((pid, String::from_utf16_lossy(&buf[..len as usize])))
    }
}

fn app_windows() -> Vec<AppWindow> {
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut all as *mut Vec<HWND> as isize));
    }
    let own = std::process::id();
    all.into_iter()
        .filter(|&h| is_app_window(h))
        .filter_map(|h| {
            let (pid, path) = exe_path(h)?;
            let exe = Path::new(&path)
                .file_name()?
                .to_string_lossy()
                .to_lowercase();
            (pid != own).then_some(AppWindow { hwnd: h, exe, path })
        })
        .collect()
}

fn pretty(exe: &str) -> String {
    let stem = exe.trim_end_matches(".exe");
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => stem.to_string(),
    }
}

#[tauri::command]
pub fn dock_items() -> Vec<DockItem> {
    let wins = app_windows();
    let mut items: Vec<DockItem> = pins()
        .into_iter()
        .map(|p| {
            let exe = p.exe.to_lowercase();
            let win = wins.iter().find(|w| w.exe == exe);
            let icon = match p.icon_override() {
                Some(file) => icons::get(
                    &icons::key(&exe, Some(file)),
                    vec![Source::Image(file.into())],
                ),
                None => {
                    let mut sources: Vec<Source> = win
                        .map(|w| Source::Exe(w.path.clone()))
                        .into_iter()
                        .collect();
                    sources.push(Source::App(p.app_id.clone()));
                    icons::get(&icons::key(&exe, None), sources)
                }
            };
            DockItem {
                running: win.is_some(),
                id: exe,
                name: p.name,
                icon,
                pinned: true,
            }
        })
        .collect();

    let mut others: Vec<DockItem> = Vec::new();
    for w in &wins {
        if items.iter().chain(others.iter()).any(|i| i.id == w.exe) {
            continue;
        }
        others.push(DockItem {
            id: w.exe.clone(),
            name: pretty(&w.exe),
            icon: icons::get(&icons::key(&w.exe, None), vec![Source::Exe(w.path.clone())]),
            pinned: false,
            running: true,
        });
    }
    others.sort_by(|a, b| a.id.cmp(&b.id));
    items.extend(others);
    items
}

#[tauri::command]
pub fn dock_activate(id: String) {
    if let Some(w) = app_windows().iter().find(|w| w.exe == id) {
        unsafe {
            let minimized = IsIconic(w.hwnd).as_bool();
            if w.hwnd == dock::last_foreground() && !minimized {
                let _ = ShowWindow(w.hwnd, SW_MINIMIZE);
            } else {
                if minimized {
                    let _ = ShowWindow(w.hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(w.hwnd);
            }
        }
        return;
    }
    if let Some(p) = pins().into_iter().find(|p| p.exe.to_lowercase() == id) {
        let _ = Command::new("explorer.exe")
            .arg(format!("shell:AppsFolder\\{}", p.app_id))
            .spawn();
    }
}
