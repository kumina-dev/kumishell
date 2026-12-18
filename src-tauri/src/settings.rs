use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock, RwLock};
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    pub name: String,
    /// AppUserModelID; when set, the app is launched through it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
    /// Full exe path, or just the file name for pins from older versions.
    pub exe: String,
    /// Optional path to an image (exe, ico, png) to use instead of the exe's own icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

impl Pin {
    /// Dock id: the exe's lowercase file name, which is how running windows are matched.
    pub fn id(&self) -> String {
        Path::new(&self.exe)
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    }

    /// The exe's full path, if known.
    pub fn launch_path(&self) -> Option<String> {
        Path::new(&self.exe).is_absolute().then(|| self.exe.clone())
    }

    /// The icon override, if it is a real path. Bare names left over from the old Papirus
    /// icon set (like "utilities-terminal") are ignored.
    pub fn icon_override(&self) -> Option<&str> {
        self.icon.as_deref().filter(|p| Path::new(p).is_absolute())
    }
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
                    app_id: Some("Microsoft.Windows.Explorer".into()),
                    exe: "explorer.exe".into(),
                    icon: None,
                },
                Pin {
                    name: "Terminal".into(),
                    app_id: Some("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into()),
                    exe: "windowsterminal.exe".into(),
                    icon: None,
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

pub(crate) fn dir() -> PathBuf {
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
static APP: OnceLock<AppHandle> = OnceLock::new();

/// Lets `update` tell every window about changes.
pub fn init(app: AppHandle) {
    let _ = APP.set(app);
}

pub fn get() -> Settings {
    SETTINGS.read().unwrap().clone()
}

pub fn update(f: impl FnOnce(&mut Settings)) -> Settings {
    let s = {
        let mut s = SETTINGS.write().unwrap();
        f(&mut s);
        let _ = save(&s);
        s.clone()
    };
    if let Some(app) = APP.get() {
        let _ = app.emit("settings", &s);
    }
    s
}

/// `s` with the top-level keys of `patch` replaced. Empty strings clear optional text fields.
fn merge(s: &Settings, patch: Map<String, Value>) -> serde_json::Result<Settings> {
    let mut v = serde_json::to_value(s)?;
    for (key, value) in patch {
        let value = match value {
            Value::String(t) if t.trim().is_empty() => Value::Null,
            Value::String(t) => Value::String(t.trim().to_string()),
            other => other,
        };
        v[key] = value;
    }
    let mut next: Settings = serde_json::from_value(v)?;
    next.focus_minutes = next.focus_minutes.max(1);
    next.break_minutes = next.break_minutes.max(1);
    Ok(next)
}

#[tauri::command]
pub fn settings_get() -> Settings {
    get()
}

/// Change only the given settings, then apply them where they are used.
#[tauri::command]
pub fn settings_patch(patch: Map<String, Value>) -> Result<Settings, String> {
    let before = get();
    let next = merge(&before, patch).map_err(|e| e.to_string())?;
    let s = update(|s| *s = next);
    if (s.focus_minutes, s.break_minutes) != (before.focus_minutes, before.break_minutes) {
        crate::kumidoro::apply_durations(s.focus_minutes, s.break_minutes);
    }
    if (&s.linear_api_key, &s.calendar_ics) != (&before.linear_api_key, &before.calendar_ics) {
        if let Some(app) = APP.get() {
            crate::agenda::refresh_now(app.clone());
        }
    }
    Ok(s)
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
        assert_eq!(s.pins[0].app_id.as_deref(), Some("MSEdge"));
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
    fn id_is_lowercase_file_name_for_names_and_paths() {
        let pins: Vec<Pin> = serde_json::from_str(
            r#"[
                { "name": "Edge", "exe": "msedge.exe" },
                { "name": "Code", "exe": "C:\\Apps\\VS Code\\Code.exe" }
            ]"#,
        )
        .unwrap();
        assert_eq!(pins[0].id(), "msedge.exe");
        assert_eq!(pins[1].id(), "code.exe");
    }

    #[test]
    fn only_full_paths_are_launched_directly() {
        let pins: Vec<Pin> = serde_json::from_str(
            r#"[
                { "name": "Edge", "exe": "msedge.exe" },
                { "name": "Code", "exe": "C:\\Apps\\Code.exe" }
            ]"#,
        )
        .unwrap();
        assert_eq!(pins[0].launch_path(), None);
        assert_eq!(pins[1].launch_path().as_deref(), Some("C:\\Apps\\Code.exe"));
        assert_eq!(pins[0].app_id, None);
    }

    #[test]
    fn papirus_icon_names_are_ignored() {
        let pins: Vec<Pin> = serde_json::from_str(
            r#"[{ "name": "Edge", "appId": "MSEdge", "exe": "msedge.exe", "icon": "microsoft-edge" }]"#,
        )
        .unwrap();
        assert_eq!(pins[0].icon_override(), None);
    }

    #[test]
    fn icon_path_is_used_as_override() {
        let pins: Vec<Pin> = serde_json::from_str(
            r#"[{ "name": "Edge", "appId": "MSEdge", "exe": "msedge.exe", "icon": "C:\\icons\\edge.ico" }]"#,
        )
        .unwrap();
        assert_eq!(pins[0].icon_override(), Some("C:\\icons\\edge.ico"));
    }

    #[test]
    fn pin_without_icon_is_written_without_icon() {
        let v = serde_json::to_value(&Settings::default().pins[0]).unwrap();
        assert!(v.get("icon").is_none());
    }

    fn patch(json: &str) -> Map<String, Value> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn patch_changes_only_given_keys() {
        let mut s = Settings::default();
        s.projects = vec!["a".into()];
        let next = merge(&s, patch(r#"{ "linearApiKey": "lin_x" }"#)).unwrap();
        assert_eq!(next.linear_api_key.as_deref(), Some("lin_x"));
        assert_eq!(next.projects, vec!["a"]);
        assert_eq!(next.pins, s.pins);
    }

    #[test]
    fn patch_with_empty_text_clears_it() {
        let mut s = Settings::default();
        s.calendar_ics = Some("https://cal".into());
        let next = merge(&s, patch(r#"{ "calendarIcs": "  " }"#)).unwrap();
        assert_eq!(next.calendar_ics, None);
    }

    #[test]
    fn patch_trims_text() {
        let next = merge(
            &Settings::default(),
            patch(r#"{ "linearApiKey": " lin_x \n" }"#),
        )
        .unwrap();
        assert_eq!(next.linear_api_key.as_deref(), Some("lin_x"));
    }

    #[test]
    fn patch_keeps_durations_at_least_one_minute() {
        let next = merge(
            &Settings::default(),
            patch(r#"{ "focusMinutes": 0, "breakMinutes": 0 }"#),
        )
        .unwrap();
        assert_eq!((next.focus_minutes, next.break_minutes), (1, 1));
    }

    #[test]
    fn patch_with_wrong_type_is_rejected() {
        assert!(merge(&Settings::default(), patch(r#"{ "focusMinutes": "lots" }"#)).is_err());
    }

    #[test]
    fn file_uses_camel_case_keys() {
        let v = serde_json::to_value(Settings::default()).unwrap();
        assert!(v.get("focusMinutes").is_some());
        assert!(v.get("linearApiKey").is_some());
    }
}
