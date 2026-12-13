mod agenda;
mod appbar;
mod apps;
mod desktop;
mod dock;
mod kumidoro;
mod mcp;
mod media;
mod modes;
mod settings;
mod stats;
mod taskbar;
mod updater;

use std::{thread, time::Duration};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, RunEvent, WebviewWindow};
use windows::Win32::Foundation::HWND;

use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

const MODE_KEYS: [(Code, modes::Mode); 3] = [
    (Code::Digit1, modes::Mode::Koodaus),
    (Code::Digit2, modes::Mode::Fokus),
    (Code::Digit3, modes::Mode::Vapaa),
];

fn mode_shortcut(code: Code) -> Shortcut {
    Shortcut::new(
        Some(Modifiers::CONTROL | Modifiers::SHIFT | Modifiers::ALT),
        code,
    )
}

pub(crate) const BAR_HEIGHT: f64 = 32.0;

/// Give the screen back to Windows: release the top bar's reserved space and show the taskbar.
pub(crate) fn cleanup(app: &AppHandle) {
    if let Some(bar) = app.get_webview_window("topbar") {
        if let Ok(h) = bar.hwnd() {
            appbar::remove(HWND(h.0));
        }
    }
    taskbar::show();
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

/// Reserve the top edge and move the bar there.
fn place(bar: &WebviewWindow) -> tauri::Result<()> {
    let mon = bar.primary_monitor()?.expect("no monitor");
    let pos = mon.position();
    let height = (BAR_HEIGHT * mon.scale_factor()) as i32;
    let hwnd = HWND(bar.hwnd()?.0);
    let rc = appbar::register(hwnd, pos.x, pos.y, mon.size().width as i32, height);
    appbar::show_no_activate(hwnd);
    bar.set_position(PhysicalPosition::new(rc.x, rc.y))?;
    bar.set_size(PhysicalSize::new(rc.w as u32, rc.h as u32))?;
    Ok(())
}

fn drifted(bar: &WebviewWindow) -> bool {
    let (Ok(Some(mon)), Ok(p)) = (bar.primary_monitor(), bar.outer_position()) else {
        return false;
    };
    p.x != mon.position().x || p.y != mon.position().y
}

/// Explorer restarts and taskbar state changes reshuffle appbars; put things back.
fn watchdog(bar: WebviewWindow) {
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_millis(500));
            let taskbar_back = taskbar::is_visible();
            if taskbar_back {
                taskbar::hide();
                thread::sleep(Duration::from_millis(300));
            }
            if taskbar_back || drifted(&bar) {
                let _ = place(&bar);
            }
        }
    });
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let target = MODE_KEYS
                        .iter()
                        .find(|(code, _)| shortcut == &mode_shortcut(*code))
                        .map(|(_, mode)| *mode);
                    if let Some(mode) = target {
                        modes::set(app, mode, false);
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            media::now_playing,
            media::media_action,
            apps::dock_items,
            apps::dock_activate,
            dock::dock_resize,
            desktop::projects,
            desktop::open_project,
            agenda::agenda,
            kumidoro::kumidoro_start,
            kumidoro::kumidoro_pause,
            kumidoro::kumidoro_resume,
            kumidoro::kumidoro_stop,
            kumidoro::kumidoro_status,
            modes::mode_get,
            modes::mode_set,
            modes::mode_next,
            quit
        ])
        .setup(|app| {
            let bar = app
                .get_webview_window("topbar")
                .expect("topbar window missing");
            let dock_win = app.get_webview_window("dock").expect("dock window missing");

            taskbar::hide();
            taskbar::guard();
            thread::sleep(Duration::from_millis(300));
            appbar::no_activate(HWND(bar.hwnd()?.0));
            place(&bar)?;

            watchdog(bar);
            dock::start(dock_win)?;
            desktop::start(
                app.get_webview_window("desktop")
                    .expect("desktop window missing"),
            )?;
            media::start(app.handle().clone());
            stats::start(app.handle().clone());
            agenda::start(app.handle().clone());
            kumidoro::start_loop(app.handle().clone());
            mcp::start(app.handle().clone());
            modes::restore(app.handle());
            for (code, _) in MODE_KEYS {
                app.global_shortcut().register(mode_shortcut(code))?;
            }
            #[cfg(not(debug_assertions))]
            {
                use tauri_plugin_autostart::ManagerExt;
                let _ = app.autolaunch().enable();
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = updater::install_if_available(handle).await {
                        eprintln!("update check failed: {e}");
                    }
                });
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build kumishell")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                cleanup(app);
            }
        });
}
