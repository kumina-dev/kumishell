use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{LazyLock, RwLock};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    pub name: String,
    pub app_id: String,
    pub exe: String,
    pub icon: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub pins: Vec<Pin>,
    pub projects: Vec<String>,
    pub linear_api_key: Option<String>,
    pub calendar_ics: Option<String>,
    pub focus_minutes: u64,
    pub break_minutes: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            pins: vec![
                Pin {
                    name: "File Explorer".into(),
                    app_id: "Microsoft.Windows.Explorer".into(),
                    exe: "explorer.exe".into(),
                    icon: "system-file-manager".into(),
                },
                Pin {
                    name: "Terminal".into(),
                    app_id: "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into(),
                    exe: "windowsterminal.exe".into(),
                    icon: "utilities-terminal".into(),
                },
            ],
            projects: vec![],
            linear_api_key: None,
            calendar_ics: None,
            focus_minutes: 60,
            break_minutes: 15,
        }
    }
}

const LEGACY: [&str; 4] = [
    "secrets.json",
    "kumidoro.json",
    "pins.json",
    "projects.json",
];

fn dir() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("kumishell")
}

fn path() -> PathBuf {
    dir().join("settings.json")
}

/// Build settings from the old one-file-per-thing layout. Missing or broken parts fall back to defaults.
fn migrate(
    secrets: Option<&str>,
    kumidoro: Option<&str>,
    pins: Option<&str>,
    projects: Option<&str>,
) -> Settings {
    let mut s = Settings::default();
    let json = |text: Option<&str>| text.and_then(|t| serde_json::from_str::<Value>(t).ok());

    if let Some(v) = json(secrets) {
        s.linear_api_key = v["linearApiKey"].as_str().map(Into::into);
        s.calendar_ics = v["calendarIcs"].as_str().map(Into::into);
    }
    if let Some(v) = json(kumidoro) {
        if let Some(f) = v["focusMinutes"].as_u64() {
            s.focus_minutes = f;
        }
        if let Some(b) = v["breakMinutes"].as_u64() {
            s.break_minutes = b;
        }
    }
    if let Some(p) = pins.and_then(|t| serde_json::from_str(t).ok()) {
        s.pins = p;
    }
    if let Some(p) = projects.and_then(|t| serde_json::from_str(t).ok()) {
        s.projects = p;
    }
    s
}

fn save(s: &Settings) -> std::io::Result<()> {
    std::fs::create_dir_all(dir())?;
    let json = serde_json::to_string_pretty(s).map_err(std::io::Error::other)?;
    std::fs::write(path(), json)
}

fn load() -> Settings {
    if let Ok(text) = std::fs::read_to_string(path()) {
        return match serde_json::from_str(&text) {
            Ok(s) => s,
            Err(e) => {
                // Never silently overwrite a file the user may have hand-edited.
                eprintln!("settings.json is invalid ({e}), moved to settings.broken.json");
                let _ = std::fs::rename(path(), dir().join("settings.broken.json"));
                Settings::default()
            }
        };
    }
    let [secrets, kumidoro, pins, projects] =
        LEGACY.map(|name| std::fs::read_to_string(dir().join(name)).ok());
    let s = migrate(
        secrets.as_deref(),
        kumidoro.as_deref(),
        pins.as_deref(),
        projects.as_deref(),
    );
    if save(&s).is_ok() {
        for name in LEGACY {
            let _ = std::fs::remove_file(dir().join(name));
        }
    }
    s
}

static SETTINGS: LazyLock<RwLock<Settings>> = LazyLock::new(|| RwLock::new(load()));

pub fn get() -> Settings {
    SETTINGS.read().unwrap().clone()
}

pub fn update(f: impl FnOnce(&mut Settings)) -> Settings {
    let mut s = SETTINGS.write().unwrap();
    f(&mut s);
    let _ = save(&s);
    s.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_to_migrate_gives_defaults() {
        assert_eq!(migrate(None, None, None, None), Settings::default());
    }

    #[test]
    fn migrates_every_legacy_file() {
        let s = migrate(
            Some(r#"{ "linearApiKey": "lin_x", "calendarIcs": "https://cal/x.ics" }"#),
            Some(r#"{ "focusMinutes": 50, "breakMinutes": 10 }"#),
            Some(
                r#"[{ "name": "Edge", "appId": "MSEdge", "exe": "msedge.exe", "icon": "microsoft-edge" }]"#,
            ),
            Some(r#"["kuiske"]"#),
        );
        assert_eq!(s.linear_api_key.as_deref(), Some("lin_x"));
        assert_eq!(s.calendar_ics.as_deref(), Some("https://cal/x.ics"));
        assert_eq!((s.focus_minutes, s.break_minutes), (50, 10));
        assert_eq!(s.pins.len(), 1);
        assert_eq!(s.pins[0].app_id, "MSEdge");
        assert_eq!(s.projects, vec!["kuiske"]);
    }

    #[test]
    fn broken_legacy_file_only_loses_its_own_part() {
        let s = migrate(
            Some("{ not json"),
            Some(r#"{ "breakMinutes": 5 }"#),
            None,
            Some("nope"),
        );
        assert_eq!(s.linear_api_key, None);
        assert_eq!(s.break_minutes, 5);
        assert_eq!(s.projects, Vec::<String>::new());
        assert_eq!(s.pins, Settings::default().pins);
    }

    #[test]
    fn partial_settings_fill_in_defaults() {
        let s: Settings = serde_json::from_str(r#"{ "projects": ["a"] }"#).unwrap();
        assert_eq!(s.projects, vec!["a"]);
        assert_eq!(s.focus_minutes, 60);
        assert_eq!(s.pins, Settings::default().pins);
    }

    #[test]
    fn roundtrip_keeps_everything() {
        let s = migrate(
            Some(r#"{ "linearApiKey": "k" }"#),
            None,
            None,
            Some(r#"["p"]"#),
        );
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn file_uses_camel_case_keys() {
        let v = serde_json::to_value(Settings::default()).unwrap();
        assert!(v.get("focusMinutes").is_some());
        assert!(v.get("linearApiKey").is_some());
    }
}
