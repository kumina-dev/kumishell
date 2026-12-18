use std::ffi::c_void;
use tauri::WebviewWindow;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    DesktopWallpaper, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IDesktopWallpaper,
    IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

fn take(p: PWSTR) -> Option<String> {
    let s = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0 as *const c_void)) };
    s.filter(|s| !s.is_empty())
}

/// Run `f` on a fresh single-threaded COM apartment, as the shell's dialogs require.
fn with_sta<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let out = f();
        unsafe { CoUninitialize() };
        out
    })
    .join()
    .expect("wallpaper thread panicked")
}

fn wallpaper() -> Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

/// The current wallpaper: the shared one, or the first monitor's when they differ.
fn current() -> Option<String> {
    let wp = wallpaper().ok()?;
    unsafe {
        if let Some(path) = wp.GetWallpaper(PCWSTR::null()).ok().and_then(take) {
            return Some(path);
        }
        let monitor = take(wp.GetMonitorDevicePathAt(0).ok()?)?;
        take(wp.GetWallpaper(&HSTRING::from(monitor)).ok()?)
    }
}

/// Ask for an image file. None when the user cancels.
fn pick(owner: HWND) -> Result<Option<String>> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
        dialog.SetTitle(w!("Valitse taustakuva"))?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
            pszName: w!("Kuvat"),
            pszSpec: w!("*.jpg;*.jpeg;*.png;*.bmp;*.webp;*.jfif"),
        }])?;
        match dialog.Show(Some(owner)) {
            Ok(()) => {}
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            Err(e) => return Err(e),
        }
        Ok(take(dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?))
    }
}

/// Set the same wallpaper on every monitor. Windows stores it, so it stays without kumishell.
fn set(path: &str) -> Result<()> {
    unsafe { wallpaper()?.SetWallpaper(PCWSTR::null(), &HSTRING::from(path)) }
}

#[tauri::command]
pub async fn wallpaper_get() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| with_sta(current))
        .await
        .ok()
        .flatten()
}

/// Let the user pick an image and make it the wallpaper. Returns the new path, or None if cancelled.
#[tauri::command]
pub async fn wallpaper_pick(window: WebviewWindow) -> std::result::Result<Option<String>, String> {
    let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    tauri::async_runtime::spawn_blocking(move || {
        with_sta(move || -> Result<Option<String>> {
            let Some(path) = pick(HWND(owner as *mut c_void))? else {
                return Ok(None);
            };
            set(&path)?;
            Ok(Some(path))
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}
