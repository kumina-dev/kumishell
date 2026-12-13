use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};

use crate::kumidoro;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const HIGH_PERFORMANCE: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Koodaus,
    Fokus,
    Vapaa,
}

impl Mode {
    pub fn next(self) -> Self {
        match self {
            Mode::Koodaus => Mode::Fokus,
            Mode::Fokus => Mode::Vapaa,
            Mode::Vapaa => Mode::Koodaus,
        }
    }
}

#[derive(PartialEq, Debug)]
pub enum Action {
    StartKumidoro,
    StopKumidoro,
    CloseDiscord,
    Power(&'static str),
}

/// What switching to `to` should do. `restoring` means applying the saved mode at startup.
pub fn actions(from: Option<Mode>, to: Mode, restoring: bool) -> Vec<Action> {
    if from == Some(to) && !restoring {
        return vec![];
    }
    let mut out = Vec::new();
    match to {
        Mode::Koodaus | Mode::Fokus => {
            out.push(Action::Power(HIGH_PERFORMANCE));
            if !restoring {
                out.push(Action::StartKumidoro);
            }
            if to == Mode::Fokus {
                out.push(Action::CloseDiscord);
            }
        }
        Mode::Vapaa => {
            out.push(Action::Power(BALANCED));
            out.push(Action::StopKumidoro);
        }
    }
    out
}

fn run(action: Action) {
    match action {
        Action::StartKumidoro => {
            if kumidoro::is_idle() {
                kumidoro::start(None, None);
            }
        }
        Action::StopKumidoro => kumidoro::stop(),
        Action::CloseDiscord => {
            let _ = Command::new("taskkill")
                .args(["/IM", "Discord.exe", "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
        Action::Power(guid) => {
            let _ = Command::new("powercfg")
                .args(["/setactive", guid])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
    }
}

static CURRENT: Mutex<Option<Mode>> = Mutex::new(None);

fn path() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default())
        .join("kumishell")
        .join("mode.json")
}

fn load() -> Option<Mode> {
    serde_json::from_str(&std::fs::read_to_string(path()).ok()?).ok()
}

fn save(mode: Mode) {
    let p = path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_string(&mode) {
        let _ = std::fs::write(p, json);
    }
}

pub fn current() -> Mode {
    CURRENT.lock().unwrap().unwrap_or(Mode::Vapaa)
}

pub fn set(app: &AppHandle, to: Mode, restoring: bool) {
    let from = CURRENT.lock().unwrap().replace(to);
    for action in actions(from, to, restoring) {
        run(action);
    }
    if !restoring {
        save(to);
    }
    kumidoro::emit(app);
    let _ = app.emit("mode", to);
}

pub fn restore(app: &AppHandle) {
    set(app, load().unwrap_or(Mode::Vapaa), true);
}

#[tauri::command]
pub fn mode_get() -> Mode {
    current()
}

#[tauri::command]
pub fn mode_set(app: AppHandle, mode: Mode) {
    set(&app, mode, false);
}

#[tauri::command]
pub fn mode_next(app: AppHandle) {
    set(&app, current().next(), false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_mode_does_nothing() {
        assert!(actions(Some(Mode::Koodaus), Mode::Koodaus, false).is_empty());
    }

    #[test]
    fn fokus_closes_discord_and_starts_timer() {
        let a = actions(Some(Mode::Vapaa), Mode::Fokus, false);
        assert!(a.contains(&Action::Power(HIGH_PERFORMANCE)));
        assert!(a.contains(&Action::StartKumidoro));
        assert!(a.contains(&Action::CloseDiscord));
    }

    #[test]
    fn koodaus_keeps_discord() {
        let a = actions(Some(Mode::Vapaa), Mode::Koodaus, false);
        assert!(!a.contains(&Action::CloseDiscord));
        assert!(a.contains(&Action::StartKumidoro));
    }

    #[test]
    fn vapaa_stops_timer_and_saves_power() {
        let a = actions(Some(Mode::Koodaus), Mode::Vapaa, false);
        assert_eq!(a, vec![Action::Power(BALANCED), Action::StopKumidoro]);
    }

    #[test]
    fn restoring_never_starts_a_session() {
        for mode in [Mode::Koodaus, Mode::Fokus] {
            assert!(!actions(None, mode, true).contains(&Action::StartKumidoro));
        }
    }

    #[test]
    fn restoring_applies_even_without_previous_mode() {
        assert!(!actions(None, Mode::Koodaus, true).is_empty());
    }

    #[test]
    fn next_cycles_through_all() {
        assert_eq!(Mode::Koodaus.next().next().next(), Mode::Koodaus);
    }

    #[test]
    fn saved_format_is_lowercase() {
        assert_eq!(serde_json::to_string(&Mode::Fokus).unwrap(), "\"fokus\"");
    }
}
