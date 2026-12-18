use serde::Serialize;
use std::ffi::c_void;
use std::path::Path;
use std::process::Command;
use tauri::menu::{Menu, MenuItem};
use tauri::{AppHandle, WebviewWindow};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, IEnumShellItems, IShellItem, SHCreateItemFromParsingName, SIGDN,
    SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetWindow, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_MINIMIZE,
    SW_RESTORE, SetForegroundWindow, ShowWindow, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, HSTRING, PWSTR};

use crate::dock;
use crate::icons::{self, Source};
use crate::settings::{self, Pin};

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
    pid: u32,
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

fn pins() -> Vec<Pin> {
    settings::get().pins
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
            (pid != own).then_some(AppWindow {
                hwnd: h,
                pid,
                exe,
                path,
            })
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
            let exe = p.id();
            let win = wins.iter().find(|w| w.exe == exe);
            let icon = match p.icon_override() {
                Some(file) => icons::get(
                    &icons::key(&exe, Some(file)),
                    vec![Source::Image(file.into())],
                ),
                None => {
                    let path = win.map(|w| w.path.clone()).or(p.launch_path());
                    let mut sources: Vec<Source> = path.map(Source::Exe).into_iter().collect();
                    if let Some(id) = &p.app_id {
                        sources.push(Source::App(id.clone()));
                    }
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
    if let Some(p) = pins().into_iter().find(|p| p.id() == id) {
        launch(&p);
    }
}

/// Start a pin that isn't running: by AUMID when it has one, otherwise by its exe.
fn launch(p: &Pin) {
    let started = match &p.app_id {
        Some(aumid) => Command::new("explorer.exe")
            .arg(format!("shell:AppsFolder\\{aumid}"))
            .spawn(),
        None => {
            let mut cmd = Command::new(&p.exe);
            if let Some(dir) = p
                .launch_path()
                .as_deref()
                .and_then(|e| Path::new(e).parent())
            {
                cmd.current_dir(dir);
            }
            cmd.spawn()
        }
    };
    if let Err(e) = started {
        eprintln!("launching {} failed: {e}", p.exe);
    }
}

fn launchable(aumid: &str) -> bool {
    let item = HSTRING::from(format!("shell:AppsFolder\\{aumid}"));
    !aumid.is_empty()
        && unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&item, None) }.is_ok()
}

/// The AUMID the window sets on itself. Most unpackaged apps set it process-wide instead,
/// where other processes can't read it.
fn window_aumid(hwnd: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        Some(store.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string())
    }
}

/// The AUMID of a packaged (Store) app's process.
fn package_aumid(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let res = GetApplicationUserModelId(handle, &mut len, Some(PWSTR(buf.as_mut_ptr())));
        let _ = CloseHandle(handle);
        res.ok().ok()?;
        // `len` counts the terminating null.
        Some(String::from_utf16_lossy(
            &buf[..len.saturating_sub(1) as usize],
        ))
    }
}

fn shell_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    unsafe {
        let p = item.GetDisplayName(kind).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

/// Every app in the Start menu as (display name, AUMID).
fn start_menu_apps() -> Vec<(String, String)> {
    let mut out = Vec::new();
    unsafe {
        let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(
            &HSTRING::from("shell:AppsFolder"),
            None,
        ) else {
            return out;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else {
            return out;
        };
        loop {
            let mut batch = [None];
            let mut fetched = 0;
            if items.Next(&mut batch, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(item) = batch[0].take() else { break };
            if let (Some(name), Some(id)) = (
                shell_name(&item, SIGDN_NORMALDISPLAY),
                shell_name(&item, SIGDN_PARENTRELATIVEPARSING),
            ) {
                out.push((name, id));
            }
        }
    }
    out
}

/// The Start menu app whose name is the exe's name, like "Discord" for discord.exe. A guess,
/// but the only way to find the AUMID of apps like Discord whose exe moves on every update.
fn match_by_name(apps: &[(String, String)], exe: &str) -> Option<String> {
    let stem = exe.to_lowercase();
    let stem = stem.trim_end_matches(".exe");
    apps.iter()
        .find(|(name, _)| name.to_lowercase() == stem)
        .map(|(_, id)| id.clone())
}

/// The best AUMID for a running app, or None to launch it by its exe. Some Start menu
/// entries use the exe path as their id; that adds nothing over the exe, so it is skipped.
fn aumid(w: &AppWindow) -> Option<String> {
    window_aumid(w.hwnd)
        .filter(|id| launchable(id))
        .or_else(|| package_aumid(w.pid))
        .or_else(|| match_by_name(&start_menu_apps(), &w.exe).filter(|id| launchable(id)))
        .filter(|id| !id.eq_ignore_ascii_case(&w.path))
}

/// Pin a running app, remembering its AUMID (if any) and full exe path.
pub fn pin(id: &str) {
    let Some(w) = app_windows().into_iter().find(|w| w.exe == id) else {
        return;
    };
    let pin = Pin {
        name: pretty(&w.exe),
        app_id: aumid(&w),
        exe: w.path,
        icon: None,
    };
    settings::update(|s| {
        if !s.pins.iter().any(|p| p.id() == id) {
            s.pins.push(pin);
        }
    });
}

pub fn unpin(id: &str) {
    settings::update(|s| s.pins.retain(|p| p.id() != id));
}

/// Put pins in the order of `ids`. Pins missing from `ids` keep their relative order at the end.
fn reorder(pins: &mut [Pin], ids: &[String]) {
    pins.sort_by_key(|p| {
        ids.iter()
            .position(|id| *id == p.id())
            .unwrap_or(usize::MAX)
    });
}

#[tauri::command]
pub fn dock_reorder(ids: Vec<String>) {
    settings::update(|s| reorder(&mut s.pins, &ids));
}

#[tauri::command]
pub async fn dock_menu(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    pinned: bool,
) -> Result<(), String> {
    let show = || -> tauri::Result<()> {
        let item = if pinned {
            MenuItem::with_id(&app, format!("unpin:{id}"), "Irrota", true, None::<&str>)?
        } else {
            MenuItem::with_id(&app, format!("pin:{id}"), "Kiinnitä", true, None::<&str>)?
        };
        window.popup_menu(&Menu::with_items(&app, &[&item])?)
    };
    show().map_err(|e| e.to_string())
}

/// Handles the dock menu's items; other menus' events are ignored.
pub fn on_menu_event(id: &str) {
    if let Some(app) = id.strip_prefix("pin:") {
        pin(app);
    } else if let Some(app) = id.strip_prefix("unpin:") {
        unpin(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps() -> Vec<(String, String)> {
        vec![
            ("Discord".into(), "com.squirrel.Discord.Discord".into()),
            (
                "Visual Studio Code".into(),
                "Microsoft.VisualStudioCode".into(),
            ),
        ]
    }

    #[test]
    fn start_menu_name_matches_exe_case_insensitively() {
        assert_eq!(
            match_by_name(&apps(), "discord.exe").as_deref(),
            Some("com.squirrel.Discord.Discord")
        );
    }

    fn pin(exe: &str) -> Pin {
        Pin {
            name: exe.into(),
            app_id: None,
            exe: exe.into(),
            icon: None,
        }
    }

    fn ids(pins: &[Pin]) -> Vec<String> {
        pins.iter().map(Pin::id).collect()
    }

    #[test]
    fn reorder_follows_given_ids() {
        let mut pins = vec![pin("a.exe"), pin("b.exe"), pin("c.exe")];
        reorder(&mut pins, &["c.exe".into(), "a.exe".into(), "b.exe".into()]);
        assert_eq!(ids(&pins), ["c.exe", "a.exe", "b.exe"]);
    }

    #[test]
    fn reorder_keeps_unknown_pins_at_the_end() {
        let mut pins = vec![
            pin("a.exe"),
            pin("b.exe"),
            pin("C:\\x\\C.exe"),
            pin("d.exe"),
        ];
        reorder(&mut pins, &["c.exe".into(), "a.exe".into()]);
        assert_eq!(ids(&pins), ["c.exe", "a.exe", "b.exe", "d.exe"]);
    }

    #[test]
    fn start_menu_name_must_match_exactly() {
        assert_eq!(match_by_name(&apps(), "code.exe"), None);
    }
}
